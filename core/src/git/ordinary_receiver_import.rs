//! GD224 controlled selected committed source -> generated receiver material only.
//! Separate from actual ref creation, no ordinary executable transport.
use super::*;
use crate::pb::{OrdinaryReceiverImportPrepare,OrdinaryReceiverImportConfirm,OrdinaryReceiverImportRecheck,OrdinaryReceiverImportPlan,OrdinaryReceiverImportObservation,LocalConfigQuery};
use crate::worktree_capture::LocalConfigObservation;
use super::config_overview::{direct_context,live_endpoint,review_remote_name};
pub(super) struct ReceiverImportDraft{plan:OrdinaryReceiverImportPlan,config:LocalConfigObservation,identity:[(u64,u64);3],index:[u8;32],head:String}
impl Context{pub fn discard_ordinary_receiver_import(&mut self){self.ordinary_receiver_import=None;}}
fn stale_receiver_import()->Failure{failure(ErrorCode::StaleContext,"所选接收器导入候选、对象缺失或仓库上下文已变化；不会重放")}
impl Git{
    pub async fn ordinary_receiver_import_prepare(&self,ctx:&mut Context,q:&OrdinaryReceiverImportPrepare,cancel:Cancel)->Result<OrdinaryReceiverImportPlan>{
        ctx.discard_ordinary_receiver_import();
        if !q.explicitly_review||!q.explicitly_approve_vault||!review_remote_name(&q.remote_name)||!is_oid(&ctx.repo.head_oid,ctx.oid_len){return Err(invalid());}
        direct_context(ctx,&q.tree_id)?;
        let identity=repository_identity(&ctx.repo)?;if ctx.opened_identity!=Some(identity){return Err(stale_receiver_import());}
        let config=LocalConfigObservation::capture(Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir),&cancel)?;
        let raw=Box::pin(self.direct_config_records(ctx,&LocalConfigQuery{tree_id:q.tree_id.clone()},&cancel)).await?;
        let target=crate::owned_remote::LiveTarget::prepare(self.exe.clone(),live_endpoint(&raw,&q.remote_name)?,cancel.clone()).await?;
        let workspace=target.workspace_id().to_owned();
        Box::pin(self.ordinary_source_profile(ctx,&q.tree_id,&q.remote_name,&workspace,&cancel)).await?;
        let cap=Box::pin(self.capture_staged(ctx,&q.tree_id,cancel.clone())).await?;if cap.identity!=identity{return Err(stale_receiver_import());}
        Self::verify_private_index_copy(&cap,&cancel).await?;let index=cap.digest.ok_or_else(unsupported)?;
        let candidate=ctx.repo.head_oid.clone();let pack=Box::pin(self.ordinary_pack(ctx,&candidate,&cancel)).await?;
        let digest=Sha256::digest(config.bytes()?).into();config.recheck(&cancel)?;
        self.verify_staged_capture(ctx,&cap,&cancel).await?;
        let mut plan=crate::owned_remote::ordinary_receiver_import_prepare(self.exe.clone(),ctx.repo.root.clone(),workspace,q.remote_name.clone(),candidate.clone(),digest,index,pack,cancel.clone()).await?;
        plan.tree_id=q.tree_id.clone();config.recheck(&cancel)?;self.verify_staged_capture(ctx,&cap,&cancel).await?;
        ctx.ordinary_receiver_import=Some(Arc::new(ReceiverImportDraft{plan:plan.clone(),config,identity,index,head:candidate}));Ok(plan)
    }
    pub async fn ordinary_receiver_import_confirm(&self,ctx:&mut Context,q:&OrdinaryReceiverImportConfirm,cancel:Cancel)->Result<OrdinaryReceiverImportObservation>{
        let draft=ctx.ordinary_receiver_import.take().ok_or_else(stale_receiver_import)?;let p=&draft.plan;
        if !q.explicitly_confirmed||q.tree_id!=p.tree_id||q.remote_name!=p.remote_name||q.workspace_id!=p.workspace_id||q.plan_id!=p.plan_id||q.receipt_digest!=p.receipt_digest||q.challenge!=p.challenge||q.challenge.len()!=32{return Err(stale_receiver_import());}
        Box::pin(self.ordinary_source_profile(ctx,&q.tree_id,&q.remote_name,&q.workspace_id,&cancel)).await?;
        draft.config.recheck(&cancel)?;let cap=Box::pin(self.capture_staged(ctx,&q.tree_id,cancel.clone())).await?;
        if cap.identity!=draft.identity||cap.digest!=Some(draft.index)||cap.list.head_oid!=draft.head{return Err(stale_receiver_import());}
        Self::verify_private_index_copy(&cap,&cancel).await?;self.verify_staged_capture(ctx,&cap,&cancel).await?;draft.config.recheck(&cancel)?;
        crate::owned_remote::ordinary_receiver_import_confirm(self.exe.clone(),ctx.repo.root.clone(),q.clone(),cancel).await
    }
    pub async fn ordinary_receiver_import_recheck(&self,ctx:&Context,q:&OrdinaryReceiverImportRecheck,cancel:Cancel)->Result<OrdinaryReceiverImportObservation>{
        if q.plan_id.len()!=32{return Err(invalid());}
        Box::pin(self.ordinary_source_profile(ctx,&q.tree_id,&q.remote_name,&q.workspace_id,&cancel)).await?;
        crate::owned_remote::ordinary_receiver_import_recheck(self.exe.clone(),ctx.repo.root.clone(),q.clone(),cancel).await
    }
}
