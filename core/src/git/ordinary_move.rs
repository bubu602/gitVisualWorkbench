//! Actual ordinary selected-file private native move, no source write gate.
use super::*;
use crate::pb::{OrdinaryMoveReviewQuery,OrdinaryMoveReview,OrdinaryMoveBackupQuery,OrdinaryMoveBackup,OrdinaryMoveRecheckQuery,OrdinaryMoveRecheck};
#[cfg(target_os="linux")]
use super::ordinary_untrack::linux::move_review as linux;
#[cfg(target_os="linux")] pub(super) use linux::MoveSession as Session;
#[cfg(not(target_os="linux"))] pub(super) struct Session;
impl Context{pub fn discard_ordinary_move(&mut self){self.ordinary_move=None;}}
fn stale()->Failure{failure(ErrorCode::StaleContext,"移动预演选中源或目标目录已变化；没有实际移动")}
impl Git{
    pub async fn ordinary_move_review(&self,ctx:&mut Context,q:&OrdinaryMoveReviewQuery,c:Cancel)->Result<OrdinaryMoveReview>{
        ctx.discard_ordinary_move();
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;let id=preview_context_identity(ctx)?;if ctx.opened_identity!=Some(id){return Err(stale());}
            let repo=ctx.repo.clone();let raw_head=ctx.head_ref_raw.clone();let exe=self.exe.clone();let q=q.clone();
            let (v,s)=tokio::task::spawn_blocking(move||linux::MoveSession::review(repo,id,raw_head,exe,q,c)).await.map_err(|_|failed())??;
            ctx.ordinary_move=Some(Arc::new(std::sync::Mutex::new(s)));Ok(v)
        }
        #[cfg(not(target_os="linux"))]{let _=(q,c);Err(unsupported())}
    }
    pub async fn ordinary_move_backup(&self,ctx:&Context,q:&OrdinaryMoveBackupQuery,c:Cancel)->Result<OrdinaryMoveBackup>{
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let s=ctx.ordinary_move.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||s.lock().map_err(|_|failed())?.backup(q,c)).await.map_err(|_|failed())?
        }
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,c);Err(unsupported())}
    }
    pub async fn ordinary_move_recheck(&self,ctx:&mut Context,q:&OrdinaryMoveRecheckQuery,c:Cancel)->Result<OrdinaryMoveRecheck>{
        #[cfg(target_os="linux")]{
            super::config_overview::direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let s=ctx.ordinary_move.take().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||s.lock().map_err(|_|failed())?.recheck(q,c)).await.map_err(|_|failed())?
        }
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,c);Err(unsupported())}
    }
}
