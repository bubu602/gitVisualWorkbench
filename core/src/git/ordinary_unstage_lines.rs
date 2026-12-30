//! Narrow ordinary direct repository GD002 single-file unstage transaction. Linux/build-pinned
//! only; fixed HEAD blob, staged content and independent raw working bytes.
//! Source working files, objects and refs are never modified. Native Git
//! builds the candidate only in a private repo; source publication consumes
//! existing cooperative index/ref verify locks with expected-old checks.
use super::*;
use crate::pb::{OrdinaryUnstageLinesPreviewQuery,OrdinaryUnstageLinesPreview,OrdinaryUnstageLinesBuildQuery,OrdinaryUnstageLinesBuild,OrdinaryUnstageBackupQuery,OrdinaryUnstageBackup,
    OrdinaryUnstageConfirmQuery,OrdinaryUnstageStatusQuery,OrdinaryUnstageStatus};

fn denied()->Failure{failure(ErrorCode::Unsupported,"普通取消暂存事务当前安装、平台或安全条件不受支持；未写入")}
fn stale()->Failure{failure(ErrorCode::StaleContext,"真实工作树、索引、备份或计划变化；禁止执行旧确认")}
#[cfg(not(target_os="linux"))]
pub(super) struct Session;
#[cfg(target_os="linux")]
pub(super) use super::ordinary_untrack::LineSession as Session;

impl Context{pub fn discard_ordinary_unstage_lines(&mut self){self.ordinary_unstage_lines=None;}}
impl Git{
    pub async fn ordinary_unstage_lines_preview(&self,ctx:&mut Context,q:&OrdinaryUnstageLinesPreviewQuery,cancel:Cancel)->Result<OrdinaryUnstageLinesPreview>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")] {
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            let identity=preview_context_identity(ctx)?;
            if ctx.opened_identity!=Some(identity)||!q.explicitly_read_selected{return Err(stale());}
            let repo=ctx.repo.clone();let head=ctx.head_ref_raw.clone();let exe=self.exe.clone();let q=q.clone();
            let old=ctx.ordinary_unstage_lines.clone();
            let (review,session)=tokio::task::spawn_blocking(move||{
                if let Some(old)=old {old.lock().map_err(|_|failed())?.invalidate();}
                Session::preview(repo,identity,head,exe,q,cancel)
            }).await.map_err(|_|failed())??;
            ctx.ordinary_unstage_lines=Some(Arc::new(std::sync::Mutex::new(session)));Ok(review)
        }
    }
    pub async fn ordinary_unstage_lines_build(&self,ctx:&Context,q:&OrdinaryUnstageLinesBuildQuery,cancel:Cancel)->Result<OrdinaryUnstageLinesBuild>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")] {
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let session=ctx.ordinary_unstage_lines.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||session.lock().map_err(|_|failed())?.build(q,cancel)).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_unstage_lines_backup(&self,ctx:&Context,q:&OrdinaryUnstageBackupQuery,cancel:Cancel)->Result<OrdinaryUnstageBackup>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")] {
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let session=ctx.ordinary_unstage_lines.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||session.lock().map_err(|_|failed())?.backup(q,cancel)).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_unstage_lines_confirm(&self,ctx:&Context,q:&OrdinaryUnstageConfirmQuery,cancel:Cancel)->Result<OrdinaryUnstageStatus>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")] {
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let session=ctx.ordinary_unstage_lines.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||session.lock().map_err(|_|failed())?.confirm(q,cancel)).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_unstage_lines_status(&self,ctx:&Context,q:&OrdinaryUnstageStatusQuery,cancel:Cancel)->Result<OrdinaryUnstageStatus>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")] {
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let session=ctx.ordinary_unstage_lines.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||session.lock().map_err(|_|failed())?.status(q,cancel)).await.map_err(|_|failed())?
        }
    }
}
