//! Direct Linux pinned ordinary paused rebase existing-stage index-only gate.
use super::*;
use crate::pb::{OrdinaryConflictIndexReviewQuery,OrdinaryConflictIndexReview,OrdinaryConflictIndexBackupQuery,OrdinaryConflictIndexBackup,
 OrdinaryConflictIndexConfirmQuery,OrdinaryConflictIndexStatusQuery,OrdinaryConflictIndexStatus,OrdinaryManualConflictReviewQuery,OrdinaryManualConflictReview,OrdinaryManualConflictConfirmQuery,OrdinaryManualConflictStatus};
#[cfg(not(target_os="linux"))]pub(super) struct Session;
#[cfg(target_os="linux")]pub(super) use super::ordinary_untrack::linux::conflict_publish::ConflictSession as Session;
fn denied()->Failure{failure(ErrorCode::Unsupported,"当前平台或严格暂停变基条件不支持实际索引解决；未写入")}
fn stale()->Failure{failure(ErrorCode::StaleContext,"实际变基现场或确认已变化")}
impl Context{pub fn discard_ordinary_conflict_index(&mut self){self.ordinary_conflict_index=None;}}
impl Git{
    pub async fn ordinary_conflict_index_review(&self,ctx:&mut Context,q:&OrdinaryConflictIndexReviewQuery,cancel:Cancel)->Result<OrdinaryConflictIndexReview>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            ctx.discard_ordinary_conflict_index();super::config_overview::direct_context(ctx,&q.tree_id)?;
            let identity=preview_context_identity(ctx)?;if ctx.opened_identity!=Some(identity)||!q.explicitly_read_selected{return Err(stale());}
            let repo=ctx.repo.clone();let head=ctx.head_ref_raw.clone();let exe=self.exe.clone();let q=q.clone();
            let (v,s)=tokio::task::spawn_blocking(move||Session::review(repo,identity,head,exe,q,cancel)).await.map_err(|_|failed())??;
            ctx.ordinary_conflict_index=Some(Arc::new(std::sync::Mutex::new(s)));Ok(v)
        }
    }
    pub async fn ordinary_conflict_index_backup(&self,ctx:&Context,q:&OrdinaryConflictIndexBackupQuery,cancel:Cancel)->Result<OrdinaryConflictIndexBackup>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let s=ctx.ordinary_conflict_index.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||{let mut s=s.lock().map_err(|_|failed())?;if s.is_manual(){return Err(stale());}s.backup(q,cancel)}).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_conflict_index_confirm(&self,ctx:&Context,q:&OrdinaryConflictIndexConfirmQuery,cancel:Cancel)->Result<OrdinaryConflictIndexStatus>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let s=ctx.ordinary_conflict_index.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||{let mut s=s.lock().map_err(|_|failed())?;if s.is_manual(){return Err(stale());}s.confirm(q,cancel)}).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_conflict_index_status(&self,ctx:&Context,q:&OrdinaryConflictIndexStatusQuery,cancel:Cancel)->Result<OrdinaryConflictIndexStatus>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let s=ctx.ordinary_conflict_index.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||{let mut s=s.lock().map_err(|_|failed())?;if s.is_manual(){return Err(stale());}s.status(q,cancel)}).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_manual_conflict_review(&self,ctx:&mut Context,q:&OrdinaryManualConflictReviewQuery,cancel:Cancel)->Result<OrdinaryManualConflictReview>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            ctx.discard_ordinary_conflict_index();super::config_overview::direct_context(ctx,&q.tree_id)?;
            let identity=preview_context_identity(ctx)?;if ctx.opened_identity!=Some(identity)||!q.explicitly_read_selected{return Err(stale());}
            let repo=ctx.repo.clone();let head=ctx.head_ref_raw.clone();let exe=self.exe.clone();let q=q.clone();
            let (v,s)=tokio::task::spawn_blocking(move||Session::review_manual(repo,identity,head,exe,q,cancel)).await.map_err(|_|failed())??;
            ctx.ordinary_conflict_index=Some(Arc::new(std::sync::Mutex::new(s)));Ok(v)
        }
    }
    pub async fn ordinary_manual_conflict_backup(&self,ctx:&Context,q:&OrdinaryConflictIndexBackupQuery,cancel:Cancel)->Result<OrdinaryConflictIndexBackup>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let s=ctx.ordinary_conflict_index.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||{let mut s=s.lock().map_err(|_|failed())?;if !s.is_manual(){return Err(stale());}s.backup(q,cancel)}).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_manual_conflict_confirm(&self,ctx:&Context,q:&OrdinaryManualConflictConfirmQuery,cancel:Cancel)->Result<OrdinaryManualConflictStatus>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            if !q.explicitly_publish_new_blob{return Err(failure(ErrorCode::InvalidRequest,"必须独立明确授权发布手工稿新对象"));}
            let s=ctx.ordinary_conflict_index.clone().ok_or_else(stale)?;
            let q=OrdinaryConflictIndexConfirmQuery{tree_id:q.tree_id.clone(),plan_id:q.plan_id.clone(),receipt_digest:q.receipt_digest.clone(),challenge:q.challenge.clone(),explicitly_confirmed:q.explicitly_confirmed,explicitly_recheck_selected:q.explicitly_recheck_selected};
            tokio::task::spawn_blocking(move||{let mut s=s.lock().map_err(|_|failed())?;if !s.is_manual(){return Err(stale());}let v=s.confirm(q,cancel)?;Ok(s.manual_status(v))}).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_manual_conflict_status(&self,ctx:&Context,q:&OrdinaryConflictIndexStatusQuery,cancel:Cancel)->Result<OrdinaryManualConflictStatus>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let s=ctx.ordinary_conflict_index.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||{let s=s.lock().map_err(|_|failed())?;if !s.is_manual(){return Err(stale());}let v=s.status(q,cancel)?;Ok(s.manual_status(v))}).await.map_err(|_|failed())?
        }
    }

}
