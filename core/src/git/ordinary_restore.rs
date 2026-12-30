// Narrow missing-only GD026; no replacement of occupied paths.
use super::*;
use crate::pb::{OrdinaryRestoreReviewQuery,OrdinaryRestoreReview,OrdinaryRestoreBackupQuery,OrdinaryRestoreBackup,
    OrdinaryRestoreConfirmQuery,OrdinaryRestoreStatusQuery,OrdinaryRestoreStatus};

fn denied()->Failure{failure(ErrorCode::Unsupported,"普通缺失文件恢复事务当前安装、平台或安全条件不受支持；未写入")}
fn stale()->Failure{failure(ErrorCode::StaleContext,"真实工作树、索引、备份或计划变化；禁止执行旧确认")}
fn bad()->Failure{failure(ErrorCode::InvalidRequest,"普通缺失文件恢复请求未通过明确选择或确认")}
#[cfg(not(target_os="linux"))]
pub(super) struct Session;
#[cfg(target_os="linux")]
use super::ordinary_untrack::linux::restore_publish as linux;
#[cfg(target_os="linux")]
pub(super) use linux::RestoreSession as Session;

impl Context{
    pub fn discard_ordinary_restore(&mut self){self.ordinary_restore=None;}
}
impl Git{
    pub async fn ordinary_restore_review(&self,ctx:&mut Context,q:&OrdinaryRestoreReviewQuery,cancel:Cancel)->Result<OrdinaryRestoreReview>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")] {
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            let identity=preview_context_identity(ctx)?;
            if ctx.opened_identity!=Some(identity)||!q.explicitly_read_selected{return Err(stale());}
            let repo=ctx.repo.clone();let head=ctx.head_ref_raw.clone();let exe=self.exe.clone();let q=q.clone();
            let (review,session)=tokio::task::spawn_blocking(move||linux::RestoreSession::review(repo,identity,head,exe,q,cancel)).await.map_err(|_|failed())??;
            ctx.ordinary_restore=Some(Arc::new(std::sync::Mutex::new(session)));Ok(review)
        }
    }
    pub async fn ordinary_restore_backup(&self,ctx:&Context,q:&OrdinaryRestoreBackupQuery,cancel:Cancel)->Result<OrdinaryRestoreBackup>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")] {
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let session=ctx.ordinary_restore.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||session.lock().map_err(|_|failed())?.backup(q,cancel)).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_restore_confirm(&self,ctx:&Context,q:&OrdinaryRestoreConfirmQuery,cancel:Cancel)->Result<OrdinaryRestoreStatus>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")] {
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let session=ctx.ordinary_restore.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||session.lock().map_err(|_|failed())?.confirm(q,cancel)).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_restore_status(&self,ctx:&Context,q:&OrdinaryRestoreStatusQuery,cancel:Cancel)->Result<OrdinaryRestoreStatus>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")] {
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let session=ctx.ordinary_restore.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||session.lock().map_err(|_|failed())?.status(q,cancel)).await.map_err(|_|failed())?
        }
    }
}
