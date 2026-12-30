//! Narrow ordinary direct repository GD028 transaction. Linux/build-pinned
//! only; exact raw HEAD/index/live equality, no semantic status claim.
//! Source working files, objects and refs are never modified. Native Git
//! builds the candidate only in a private repo; source publication consumes
//! existing cooperative index/ref verify locks with expected-old checks.
use super::*;
use crate::pb::{OrdinaryUntrackReviewQuery,OrdinaryUntrackReview,OrdinaryUntrackBackupQuery,OrdinaryUntrackBackup,
    OrdinaryUntrackConfirmQuery,OrdinaryUntrackStatusQuery,OrdinaryUntrackStatus};

fn denied()->Failure{failure(ErrorCode::Unsupported,"普通移除跟踪事务当前安装、平台或安全条件不受支持；未写入")}
fn stale()->Failure{failure(ErrorCode::StaleContext,"真实工作树、索引、备份或计划变化；禁止执行旧确认")}
fn bad()->Failure{failure(ErrorCode::InvalidRequest,"普通移除跟踪请求未通过明确选择或确认")}
#[cfg(not(target_os="linux"))]
pub(super) struct Session;
#[cfg(target_os="linux")]
pub(super) mod linux;
#[cfg(target_os="linux")]
pub(super) use linux::{Session,StageSession,UnbornPreviewPlan};
#[cfg(not(target_os="linux"))]
pub(super) struct UnbornPreviewPlan;

impl Git{
    pub async fn ordinary_untrack_review(&self,ctx:&mut Context,q:&OrdinaryUntrackReviewQuery,cancel:Cancel)->Result<OrdinaryUntrackReview>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")] {
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            let identity=preview_context_identity(ctx)?;
            if ctx.opened_identity!=Some(identity)||!q.explicitly_read_selected{return Err(stale());}
            let repo=ctx.repo.clone();let head=ctx.head_ref_raw.clone();let exe=self.exe.clone();let q=q.clone();
            let (review,session)=tokio::task::spawn_blocking(move||linux::Session::review(repo,identity,head,exe,q,cancel)).await.map_err(|_|failed())??;
            ctx.ordinary_untrack=Some(Arc::new(std::sync::Mutex::new(session)));Ok(review)
        }
    }
    pub async fn ordinary_untrack_backup(&self,ctx:&Context,q:&OrdinaryUntrackBackupQuery,cancel:Cancel)->Result<OrdinaryUntrackBackup>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")] {
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let session=ctx.ordinary_untrack.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||session.lock().map_err(|_|failed())?.backup(q,cancel)).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_untrack_confirm(&self,ctx:&Context,q:&OrdinaryUntrackConfirmQuery,cancel:Cancel)->Result<OrdinaryUntrackStatus>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")] {
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let session=ctx.ordinary_untrack.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||session.lock().map_err(|_|failed())?.confirm(q,cancel)).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_untrack_status(&self,ctx:&Context,q:&OrdinaryUntrackStatusQuery,cancel:Cancel)->Result<OrdinaryUntrackStatus>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,cancel);Err(denied())}
        #[cfg(target_os="linux")] {
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let session=ctx.ordinary_untrack.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||session.lock().map_err(|_|failed())?.status(q,cancel)).await.map_err(|_|failed())?
        }
    }
}

#[cfg(target_os="linux")]
pub(super) use linux::UnstageSession;

#[cfg(target_os="linux")]
pub(super) use linux::LineSession;
