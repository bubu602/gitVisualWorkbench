//! Single-use actual ordinary stage review/backup/confirm. Distinct from
//! private candidate and separately enrolled owned stages.
use super::*;
use crate::pb::{OrdinaryStagePublicationReviewQuery,OrdinaryStagePublicationReview,OrdinaryStagePublicationBackupQuery,
    OrdinaryStagePublicationBackup,OrdinaryStagePublicationConfirmQuery,OrdinaryStagePublicationStatusQuery,OrdinaryStagePublicationStatus};
#[cfg(target_os="linux")]
pub(super) use super::ordinary_untrack::StageSession;
#[cfg(not(target_os="linux"))]
pub(super) struct StageSession;
fn denied()->Failure{failure(ErrorCode::Unsupported,"实际所选行暂存当前平台或安全条件不支持；未写入")}
fn stale()->Failure{failure(ErrorCode::StaleContext,"实际所选行暂存选择或计划已经变化")}
impl Context{
    pub fn discard_ordinary_stage_publication(&mut self){self.ordinary_stage_publication=None;}
}
impl Git{
    pub async fn ordinary_stage_publication_review(&self,ctx:&mut Context,q:&OrdinaryStagePublicationReviewQuery,c:Cancel)->Result<OrdinaryStagePublicationReview>{
        ctx.discard_ordinary_stage_publication();
        let plan=ctx.ordinary_stage_plan.clone();ctx.discard_ordinary_stage_plan();
        #[cfg(not(target_os="linux"))] {let _=(plan,q,c);return Err(denied());}
        #[cfg(target_os="linux")] {
            if !q.explicitly_review_real_stage{return Err(failure(ErrorCode::TrustRequired,"未明确授权实际暂存预检；旧选区已失效"));}
            let build=q.selection.as_ref().ok_or_else(invalid)?;
            if !build.confirm_private_candidate{return Err(failure(ErrorCode::TrustRequired,"未明确选择候选行"));}
            let plan=plan.ok_or_else(stale)?;
            // The strict child verifies a private immutable executable pin
            // before any actual-review native work. Recompute the exact IDs
            // from the same consumed StagePlan, not a second configured-Git
            // invocation or a preceding private response as authorization.
            let identity=preview_context_identity(ctx)?;
            if ctx.opened_identity!=Some(identity){return Err(stale());}
            let repo=ctx.repo.clone();let raw_head=ctx.head_ref_raw.clone();let exe=self.exe.clone();let build=build.clone();let allow_new=q.explicitly_review_new_blob;
            let (response,session)=tokio::task::spawn_blocking(move||StageSession::review(repo,identity,raw_head,exe,plan,build,allow_new,c)).await.map_err(|_|failed())??;
            ctx.ordinary_stage_publication=Some(Arc::new(std::sync::Mutex::new(session)));Ok(response)
        }
    }
    pub async fn ordinary_stage_publication_backup(&self,ctx:&Context,q:&OrdinaryStagePublicationBackupQuery,c:Cancel)->Result<OrdinaryStagePublicationBackup>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,c);Err(denied())}
        #[cfg(target_os="linux")] {
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let session=ctx.ordinary_stage_publication.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||session.lock().map_err(|_|failed())?.backup(q,c)).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_stage_publication_confirm(&self,ctx:&Context,q:&OrdinaryStagePublicationConfirmQuery,c:Cancel)->Result<OrdinaryStagePublicationStatus>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,c);Err(denied())}
        #[cfg(target_os="linux")] {
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
            let session=ctx.ordinary_stage_publication.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||session.lock().map_err(|_|failed())?.confirm(q,c)).await.map_err(|_|failed())?
        }
    }
    pub async fn ordinary_stage_publication_status(&self,ctx:&Context,q:&OrdinaryStagePublicationStatusQuery,c:Cancel)->Result<OrdinaryStagePublicationStatus>{
        #[cfg(not(target_os="linux"))] {let _=(ctx,q,c);Err(denied())}
        #[cfg(target_os="linux")] {
            let session=ctx.ordinary_stage_publication.clone().ok_or_else(stale)?;let q=q.clone();
            tokio::task::spawn_blocking(move||session.lock().map_err(|_|failed())?.status(q,c)).await.map_err(|_|failed())?
        }
    }
}
