//! Separate unborn selected-new-file IPC; never shares a born StageSession
//! authority slot. A fresh open, navigation, unrelated query or denial retires.
use super::*;
use crate::pb::{UnbornStagePreviewQuery,UnbornStagePreview,UnbornStageReview,UnbornSharedRuleReview,UnbornSharedRuleReviewQuery,OrdinaryStagePublicationReviewQuery,
    OrdinaryStagePublicationBackupQuery,OrdinaryStagePublicationBackup,OrdinaryStagePublicationConfirmQuery,OrdinaryStagePublicationStatusQuery,OrdinaryStagePublicationStatus};
fn stale()->Failure{failure(ErrorCode::StaleContext,"未出生新文件选区或源索引已变化；不回退整文件暂存")}
impl Context{
    pub fn discard_unborn_stage_preview(&mut self){self.unborn_stage_preview=None;}
    pub fn discard_unborn_stage_publication(&mut self){self.unborn_stage_publication=None;}
}
fn scope(ctx:&Context,tree:&str)->Result<[(u64,u64);3]>{
    if !ctx.repo.head_oid.is_empty()||ctx.repo.head_ref!="refs/heads/main"||ctx.head_ref_raw!="refs/heads/main"{return Err(stale());}
    super::config_overview::direct_context(ctx,tree)?;
    let identity=preview_context_identity(ctx)?;if ctx.opened_identity!=Some(identity){return Err(stale());}Ok(identity)
}
impl Git{
    pub async fn unborn_shared_rule_review(&self,ctx:&mut Context,q:&UnbornSharedRuleReviewQuery,id:u64,audited:bool,c:Cancel)->Result<UnbornSharedRuleReview>{
        ctx.discard_unborn_stage_preview();ctx.discard_unborn_stage_publication();
        #[cfg(not(target_os="linux"))]{let _=(q,id,audited,c);Err(unsupported())}
        #[cfg(target_os="linux")]{
            let identity=scope(ctx,&q.tree_id)?;let repo=ctx.repo.clone();let head=ctx.head_ref_raw.clone();let exe=self.exe.clone();let q=q.clone();
            let(v,s)=tokio::task::spawn_blocking(move||ordinary_untrack::StageSession::unborn_shared_rule_review(repo,identity,head,exe,q,id,audited,c)).await.map_err(|_|failed())??;
            if v.encoded_len()>crate::framing::MAX_FRAME-64{return Err(limited());}ctx.unborn_stage_publication=Some(Arc::new(std::sync::Mutex::new(s)));Ok(v)
        }
    }

    pub async fn unborn_stage_preview(&self,ctx:&mut Context,q:&UnbornStagePreviewQuery,id:u64,removing:bool,audited:bool,c:Cancel)->Result<UnbornStagePreview>{
        ctx.discard_unborn_stage_preview();ctx.discard_unborn_stage_publication();
        #[cfg(not(target_os="linux"))]{let _=(q,id,removing,audited,c);Err(unsupported())}
        #[cfg(target_os="linux")]{
            if !q.explicitly_read_new_file{return Err(failure(ErrorCode::TrustRequired,"未授权读取所选新文件及适用本地忽略规则"));}
            let selected=q.selection.as_ref().ok_or_else(invalid)?;let identity=scope(ctx,&selected.tree_id)?;
            let repo=ctx.repo.clone();let head=ctx.head_ref_raw.clone();let exe=self.exe.clone();let q=q.clone();
            let (v,p)=tokio::task::spawn_blocking(move||ordinary_untrack::StageSession::unborn_preview(repo,identity,head,exe,q,id,removing,audited,c)).await.map_err(|_|failed())??;
            if v.encoded_len()>crate::framing::MAX_FRAME-64{return Err(limited());}ctx.unborn_stage_preview=Some(Arc::new(p));Ok(v)
        }
    }
    pub async fn unborn_stage_review(&self,ctx:&mut Context,q:&OrdinaryStagePublicationReviewQuery,removing:bool,audited:bool,c:Cancel)->Result<UnbornStageReview>{
        let plan=ctx.unborn_stage_preview.take();ctx.discard_unborn_stage_publication();
        #[cfg(not(target_os="linux"))]{let _=(q,removing,audited,c,plan);Err(unsupported())}
        #[cfg(target_os="linux")]{
            let selected=q.selection.as_ref().and_then(|s|s.selection.as_ref()).ok_or_else(invalid)?;let identity=scope(ctx,&selected.tree_id)?;
            let repo=ctx.repo.clone();let head=ctx.head_ref_raw.clone();let exe=self.exe.clone();let q=q.clone();let plan=plan.ok_or_else(stale)?;
            let(v,s)=tokio::task::spawn_blocking(move||ordinary_untrack::StageSession::unborn_review(repo,identity,head,exe,plan,q,removing,audited,c)).await.map_err(|_|failed())??;
            if v.encoded_len()>crate::framing::MAX_FRAME-64{return Err(limited());}ctx.unborn_stage_publication=Some(Arc::new(std::sync::Mutex::new(s)));Ok(v)
        }
    }
    pub async fn unborn_stage_backup(&self,ctx:&Context,q:&OrdinaryStagePublicationBackupQuery,removing:bool,audited:bool,c:Cancel)->Result<OrdinaryStagePublicationBackup>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,c);Err(unsupported())}
        #[cfg(target_os="linux")]{scope(ctx,&q.tree_id)?;let s=ctx.unborn_stage_publication.clone().ok_or_else(stale)?;let q=q.clone();tokio::task::spawn_blocking(move||{let mut session=s.lock().map_err(|_|failed())?;if session.is_unborn_removal()!=removing||session.is_audited_hook_stage()!=audited{return Err(stale());}session.backup(q,c)}).await.map_err(|_|failed())?}
    }
    pub async fn unborn_stage_confirm(&self,ctx:&Context,q:&OrdinaryStagePublicationConfirmQuery,removing:bool,audited:bool,c:Cancel)->Result<OrdinaryStagePublicationStatus>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,c);Err(unsupported())}
        #[cfg(target_os="linux")]{scope(ctx,&q.tree_id)?;let s=ctx.unborn_stage_publication.clone().ok_or_else(stale)?;let q=q.clone();tokio::task::spawn_blocking(move||{let mut session=s.lock().map_err(|_|failed())?;if session.is_unborn_removal()!=removing||session.is_audited_hook_stage()!=audited{return Err(stale());}session.confirm(q,c)}).await.map_err(|_|failed())?}
    }
    pub async fn unborn_stage_status(&self,ctx:&Context,q:&OrdinaryStagePublicationStatusQuery,removing:bool,audited:bool,c:Cancel)->Result<OrdinaryStagePublicationStatus>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,c);Err(unsupported())}
        #[cfg(target_os="linux")]{let s=ctx.unborn_stage_publication.clone().ok_or_else(stale)?;let q=q.clone();tokio::task::spawn_blocking(move||{let mut session=s.lock().map_err(|_|failed())?;if session.is_unborn_removal()!=removing||session.is_audited_hook_stage()!=audited{return Err(stale());}session.status(q,c)}).await.map_err(|_|failed())?}
    }
}

impl Git {
    pub async fn audited_unborn_operation(&self,ctx:&mut Context,q:crate::pb::AuditedUnbornOperation,id:u64,generation:u64,c:Cancel)->Result<crate::pb::AuditedUnbornOperationResult>{
        use crate::pb::{audited_unborn_operation::Action as A,audited_unborn_operation_result::Result as R,AuditedUnbornOperationResult};
        if !q.explicitly_preserve_fixed_commit_msg{return Err(failure(ErrorCode::TrustRequired,"未明确授权只保留已审计固定钩子；不会执行钩子"));}
        let result=match q.action.ok_or_else(invalid)?{
            A::StagePreview(v)=>R::StagePreview(Box::pin(self.unborn_stage_preview(ctx,&v,id,false,true,c)).await?),
            A::UnstagePreview(v)=>{let v=UnbornStagePreviewQuery{selection:v.selection,explicitly_read_new_file:v.explicitly_read_staged_and_live};R::UnstagePreview(Box::pin(self.unborn_stage_preview(ctx,&v,id,true,true,c)).await?)},
            A::StageReview(v)=>R::StageReview(Box::pin(self.unborn_stage_review(ctx,&v,false,true,c)).await?),
            A::UnstageReview(v)=>R::UnstageReview(Box::pin(self.unborn_stage_review(ctx,&v,true,true,c)).await?),
            A::SharedRuleReview(v)=>R::SharedRuleReview(Box::pin(self.unborn_shared_rule_review(ctx,&v,id,true,c)).await?),
            A::StageBackup(v)=>R::StageBackup(Box::pin(self.unborn_stage_backup(ctx,&v,false,true,c)).await?),
            A::UnstageBackup(v)=>R::UnstageBackup(Box::pin(self.unborn_stage_backup(ctx,&v,true,true,c)).await?),
            A::StageConfirm(v)=>R::StageConfirm(Box::pin(self.unborn_stage_confirm(ctx,&v,false,true,c)).await?),
            A::UnstageConfirm(v)=>R::UnstageConfirm(Box::pin(self.unborn_stage_confirm(ctx,&v,true,true,c)).await?),
            A::StageStatus(v)=>R::StageStatus(Box::pin(self.unborn_stage_status(ctx,&v,false,true,c)).await?),
            A::UnstageStatus(v)=>R::UnstageStatus(Box::pin(self.unborn_stage_status(ctx,&v,true,true,c)).await?),
            A::IgnorePrepare(v)=>R::IgnorePrepare(Box::pin(self.ordinary_ignore_create_prepare(ctx,v,generation,true,c)).await?),
            A::IgnoreConfirm(v)=>R::IgnoreConfirm(Box::pin(self.ordinary_ignore_create_confirm(ctx,v,generation,true,c)).await?),
        };Ok(AuditedUnbornOperationResult{presence_only_profile:true,result:Some(result)})
    }
}
