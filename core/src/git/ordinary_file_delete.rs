//! Actual ordinary selected tracked-file private deletion proof. No deletion or publication API.
use super::*;
use crate::pb::{OrdinaryFileDeleteReviewQuery,OrdinaryFileDeleteReview,OrdinaryFileDeleteBackupQuery,OrdinaryFileDeleteBackup,OrdinaryFileDeleteRecheckQuery,OrdinaryFileDeleteRecheck,OrdinaryFileDeleteCancelQuery,OrdinaryFileDeleteCanceled};
#[cfg(not(target_os="linux"))]
pub(super) struct Session;
#[cfg(target_os="linux")]
use super::ordinary_untrack::linux::file_delete_review as linux;
#[cfg(target_os="linux")]
pub(super) use linux::FileDeleteSession as Session;
fn denied()->Failure{failure(ErrorCode::Unsupported,"当前平台/安全条件不支持实际文件删除复核；没有删除操作")}
fn stale()->Failure{failure(ErrorCode::StaleContext,"文件删除工作树或计划已变化；请重新复核")}
impl Git{
    pub async fn ordinary_file_delete_review(&self,ctx:&mut Context,q:&OrdinaryFileDeleteReviewQuery,cancel:Cancel)->Result<OrdinaryFileDeleteReview>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            let identity=preview_context_identity(ctx)?;if ctx.opened_identity!=Some(identity)||!q.explicitly_read_selected{return Err(stale());}
            let repo=ctx.repo.clone();let head=ctx.head_ref_raw.clone();let exe=self.exe.clone();let q=q.clone();
            let (review,s)=tokio::task::spawn_blocking(move||linux::FileDeleteSession::review(repo,identity,head,exe,q,cancel)).await.map_err(|_|failed())??;
            ctx.ordinary_file_delete=Some(Arc::new(std::sync::Mutex::new(s)));Ok(review)
        }
    }
    pub async fn ordinary_file_delete_backup(&self,ctx:&Context,q:&OrdinaryFileDeleteBackupQuery,cancel:Cancel)->Result<OrdinaryFileDeleteBackup>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let s=ctx.ordinary_file_delete.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||s.lock().map_err(|_|failed())?.backup(q,cancel)).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_file_delete_recheck(&self,ctx:&Context,q:&OrdinaryFileDeleteRecheckQuery,cancel:Cancel)->Result<OrdinaryFileDeleteRecheck>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let s=ctx.ordinary_file_delete.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||s.lock().map_err(|_|failed())?.recheck(q,cancel)).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_file_delete_cancel(&self,ctx:&Context,q:&OrdinaryFileDeleteCancelQuery,cancel:Cancel)->Result<OrdinaryFileDeleteCanceled>{
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let s=ctx.ordinary_file_delete.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||s.lock().map_err(|_|failed())?.cancel(q,cancel)).await.map_err(|_|failed())?
        }
    }
}
