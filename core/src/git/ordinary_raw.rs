//! Narrow ordinary selected-file raw comparison. This is intentionally not
//! the attested Git status/preview endpoint. No effective ambient policy or
//! conversion equivalence is claimed, no Git child touches the live bytes,
//! and no raw result authorizes a write or bulk/status operation.
use super::*;
use crate::pb::{RawWorktreePrepareQuery,RawWorktreePlan,RawWorktreeReadQuery,RawWorktreeRead,RawWorktreeDisplayLine};
use crate::worktree_capture::ObservationSeal;
const FIRST_PAGE:usize=200;

// No content, output, live file handles, or raw config bytes persist here.
// Source observations are equality seals only; never IPC/write authorization.
pub(super) struct RawPlan{
    id:u64,started:Instant,selection:RawWorktreePrepareQuery,
    identity:[(u64,u64);3],index_oid:String,
    config:(u64,ObservationSeal),attributes:(u64,u64,Vec<ObservationSeal>),
}
impl Context{
    pub fn discard_ordinary_raw_plan(&mut self){self.ordinary_raw_plan=None;}
}
fn validate_selection(ctx:&Context,q:&RawWorktreePrepareQuery)->Result<[(u64,u64);3]>{
    if ctx.repo.bare||ctx.repo.git_dir!=ctx.repo.common_dir||Path::new(&ctx.repo.root).join(".git")!=Path::new(&ctx.repo.git_dir){return Err(unsupported());}
    if ctx.repo.tree_id!=q.tree_id{return Err(stale_worktree_preview());}
    let path=std::str::from_utf8(&q.path_key).map_err(|_|unsupported())?;
    if path.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')){return Err(unsupported());}
    super::private_index_ops::safe_path(&q.path_key)?;
    if !is_oid(&q.staged_snapshot_id,64){return Err(invalid());}
    // Narrow source object namespace: reject alternate chains, reftable,
    // symlinked object root/info paths, and non-direct metadata layout.
    // The ordinary raw endpoint never borrows an external object library.
    super::commit_note::paths(ctx,&q.tree_id)?;
    let identity=preview_context_identity(ctx)?;
    if ctx.opened_identity!=Some(identity){return Err(stale_worktree_preview());}
    Ok(identity)
}
impl Git{
    #[cfg(not(target_os="linux"))]
    pub async fn ordinary_raw_prepare(&self,_:&mut Context,_:&RawWorktreePrepareQuery,_:u64,_:Cancel)->Result<RawWorktreePlan>{Err(unsupported())}
    #[cfg(not(target_os="linux"))]
    pub async fn ordinary_raw_read(&self,_:&mut Context,_:&RawWorktreeReadQuery,_:Cancel)->Result<RawWorktreeRead>{Err(unsupported())}
    #[cfg(target_os="linux")]
    async fn raw_candidate_for_plan(&self,ctx:&Context,q:&RawWorktreePrepareQuery,identity:[(u64,u64);3],cancel:Cancel)->Result<(StagedCapture,CheckedWorktreeCandidate)>{
        if *cancel.borrow(){return Err(canceled());}
        // Same existing local-config/attribute policy; no live target bytes.
        let config_scratch=Self::private_git_cache(ctx,None)?;
        let config=Box::pin(self.observe_worktree_local_config(ctx,&config_scratch,cancel.clone())).await
            .map_err(|e|if e.code==ErrorCode::Unsupported as i32{failure(ErrorCode::Unsupported,"本地配置不符合受限原始字节比较条件（须明确 core.autocrlf=false，不能包含自定义转换或 include）；未读取所选工作树文件")}else{e})?;
        let cap=Box::pin(self.capture_staged_with_cache(ctx,&q.tree_id,Some(config_scratch),cancel.clone())).await?;
        if cap.identity!=identity||cap.list.snapshot_id!=q.staged_snapshot_id{return Err(stale_worktree_preview());}
        let candidate=Box::pin(self.observe_worktree_candidate_with_config(ctx,&cap,&q.path_key,config,cancel.clone())).await?;
        if candidate.identity!=identity||candidate.snapshot_id!=q.staged_snapshot_id||validate_selection(ctx,q)?!=identity{return Err(stale_worktree_preview());}
        Ok((cap,candidate))
    }
    #[cfg(target_os="linux")]
    pub async fn ordinary_raw_prepare(&self,ctx:&mut Context,q:&RawWorktreePrepareQuery,id:u64,cancel:Cancel)->Result<RawWorktreePlan>{
        ctx.discard_ordinary_raw_plan();
        if id==0{return Err(invalid());}
        let started=Instant::now();let identity=validate_selection(ctx,q)?;
        let (_cap,candidate)=Box::pin(self.raw_candidate_for_plan(ctx,q,identity,cancel.clone())).await?;
        if *cancel.borrow(){return Err(canceled());}
        if started.elapsed()>=WORKTREE_PREVIEW_TTL{return Err(stale_worktree_preview());}
        let plan=RawPlan{id,started,selection:q.clone(),identity,index_oid:candidate.index_oid.clone(),
            config:candidate.config.0.seal(),attributes:candidate.attributes.seal()};
        let out=RawWorktreePlan{selection:Some(q.clone()),plan_id:id,index_oid:plan.index_oid.clone(),raw_only:true,max_rows:FIRST_PAGE as u32};
        ctx.ordinary_raw_plan=Some(Arc::new(plan));Ok(out)
    }
    #[cfg(target_os="linux")]
    pub async fn ordinary_raw_read(&self,ctx:&mut Context,q:&RawWorktreeReadQuery,cancel:Cancel)->Result<RawWorktreeRead>{
        // Consume the plan even for denial, malformed request, stale source,
        // output resource failure or cancellation. Dispatcher also retires
        // its original copy before the worker begins.
        let plan=ctx.ordinary_raw_plan.take().ok_or_else(stale_worktree_preview)?;
        if !q.confirm_raw_read{return Err(failure(ErrorCode::TrustRequired,"未授权本次所选文件字节读取；预检已失效"));}
        let selection=q.selection.as_ref().ok_or_else(invalid)?;
        if q.plan_id!=plan.id||selection!=&plan.selection||plan.started.elapsed()>=WORKTREE_PREVIEW_TTL{return Err(stale_worktree_preview());}
        let identity=validate_selection(ctx,selection)?;
        if identity!=plan.identity{return Err(stale_worktree_preview());}
        let(cap,candidate)=Box::pin(self.raw_candidate_for_plan(ctx,selection,identity,cancel.clone())).await
            .map_err(|e|if e.code==ErrorCode::Unsupported as i32{stale_worktree_preview()}else{e})?;
        // Require config/attribute absence and exact index member evidence
        // to agree with the plan BEFORE reading the selected live file.
        if candidate.index_oid!=plan.index_oid||candidate.config.0.seal()!=plan.config||candidate.attributes.seal()!=plan.attributes||
            plan.started.elapsed()>=WORKTREE_PREVIEW_TTL{return Err(stale_worktree_preview());}
        let checked=Box::pin(self.observe_worktree_raw_comparison(ctx,&cap,candidate,cancel.clone())).await?;
        let mut result=RawWorktreeRead{selection:Some(selection.clone()),plan_id:plan.id,raw_only:true,..Default::default()};
        match checked.into_text(){
            Err(disposition)=>{
                Self::verify_private_index_copy(&cap,&cancel).await?;self.verify_staged_capture(ctx,&cap,&cancel).await?;
                result.disposition=disposition as i32;
            },
            Ok(pair)=>{
                let preview=Box::pin(self.preview_worktree_pair(ctx,&cap,pair,cancel.clone())).await?;
                result.disposition=WorktreeDisposition::WorktreeText as i32;result.total_rows=preview.len() as u32;
                result.lines=preview.page(0,FIRST_PAGE).map_err(|_|limited())?.iter().cloned().map(|row|{
                    let row=Self::display_row(row);
                    RawWorktreeDisplayLine{added:row.added,source_line:row.source_line,ending:row.ending,kind:row.kind,display_text:row.display_text,truncated:row.truncated,escaped_controls:row.escaped_controls}
                }).collect();
                result.truncated=result.total_rows>result.lines.len() as u32;
            }
        }
        if *cancel.borrow(){return Err(canceled());}
        if plan.started.elapsed()>=WORKTREE_PREVIEW_TTL||validate_selection(ctx,selection)?!=identity{return Err(stale_worktree_preview());}
        if result.encoded_len()>crate::framing::MAX_FRAME-64{return Err(limited());}
        Ok(result)
    }
}
