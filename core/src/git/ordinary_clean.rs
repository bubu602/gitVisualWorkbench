//! Actual ordinary selected untracked review. No deletion or publication API.
use super::*;
use crate::pb::{OrdinaryCleanReviewQuery,OrdinaryCleanReview,OrdinaryCleanBackupQuery,OrdinaryCleanBackup,OrdinaryCleanRecheckQuery,OrdinaryCleanRecheck,OrdinaryCleanCancelQuery,OrdinaryCleanCanceled};
#[cfg(not(target_os="linux"))]
pub(super) struct Session;
#[cfg(target_os="linux")]
use super::ordinary_untrack::linux::clean_review as linux;
#[cfg(target_os="linux")]
pub(super) use linux::CleanSession as Session;
fn denied()->Failure{failure(ErrorCode::Unsupported,"当前平台/安全条件不支持实际清理复核；没有删除操作")}
fn stale()->Failure{failure(ErrorCode::StaleContext,"清理工作树或计划已变化；请重新复核")}
impl Git{
    pub async fn ordinary_clean_review(&self,ctx:&mut Context,q:&OrdinaryCleanReviewQuery,cancel:Cancel)->Result<OrdinaryCleanReview>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            let identity=preview_context_identity(ctx)?;if ctx.opened_identity!=Some(identity)||!q.explicitly_scan_and_read{return Err(stale());}
            let repo=ctx.repo.clone();let head=ctx.head_ref_raw.clone();let exe=self.exe.clone();let q=q.clone();
            let (review,s)=tokio::task::spawn_blocking(move||linux::CleanSession::review(repo,identity,head,exe,q,cancel)).await.map_err(|_|failed())??;
            ctx.ordinary_clean=Some(Arc::new(std::sync::Mutex::new(s)));Ok(review)
        }
    }
    pub async fn ordinary_clean_backup(&self,ctx:&Context,q:&OrdinaryCleanBackupQuery,cancel:Cancel)->Result<OrdinaryCleanBackup>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let s=ctx.ordinary_clean.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||s.lock().map_err(|_|failed())?.backup(q,cancel)).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_clean_recheck(&self,ctx:&Context,q:&OrdinaryCleanRecheckQuery,cancel:Cancel)->Result<OrdinaryCleanRecheck>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let s=ctx.ordinary_clean.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||s.lock().map_err(|_|failed())?.recheck(q,cancel)).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_clean_cancel(&self,ctx:&Context,q:&OrdinaryCleanCancelQuery,cancel:Cancel)->Result<OrdinaryCleanCanceled>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let s=ctx.ordinary_clean.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||s.lock().map_err(|_|failed())?.cancel(q,cancel)).await.map_err(|_|failed())?
        }
    }
}

impl Git {
    pub async fn ordinary_batch_status(&self,ctx:&Context,q:&crate::pb::OrdinaryBatchStatusQuery,cancel:Cancel)->Result<crate::pb::OrdinaryBatchStatus>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(failure(ErrorCode::Unsupported,"当前平台不支持直接仓库原始工作区检查"))}
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            let identity=preview_context_identity(ctx)?;
            if ctx.opened_identity!=Some(identity)||q.head_oid!=ctx.repo.head_oid||!q.explicitly_read_selected_repository{return Err(stale());}
            let repo=ctx.repo.clone();let head=ctx.head_ref_raw.clone();let exe=self.exe.clone();let q=q.clone();
            tokio::task::spawn_blocking(move||linux::batch_status(repo,identity,head,exe,q,cancel)).await.map_err(|_|failed())?
        }
    }
}
