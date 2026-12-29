//! GD-043: read-only impact evidence. No reset mode or execution action on IPC.
use super::*;
use crate::pb::{ResetRisk, ResetRiskPath, ResetRiskQuery};

impl Git {
    pub(super) async fn reset_guard(&self, ctx: &Context, cancel: &Cancel) -> Result<()> {
        if ctx.repo.bare || ctx.repo.head_oid.is_empty() || ctx.repo.shallow ||
            boolean(&self.query(&ctx.cwd, &["rev-parse", "--is-shallow-repository"], cancel).await?)? {
            return Err(failure(ErrorCode::Unsupported, "裸仓库、未出生 HEAD 或浅克隆不提供重置草稿"));
        }
        if !ctx.repo.sequence.is_empty() {
            return Err(failure(ErrorCode::Busy, "打开时已有 Git 操作，请完成后刷新"));
        }
        for name in ["MERGE_HEAD","CHERRY_PICK_HEAD","REVERT_HEAD","rebase-apply","rebase-merge","sequencer","BISECT_START","HEAD.lock"] {
            match std::fs::symlink_metadata(Path::new(&ctx.repo.git_dir).join(name)) {
                Ok(_) => return Err(failure(ErrorCode::Busy,"检测到进行中的 Git 操作或锁，不生成草稿")),
                Err(e) if e.kind()==std::io::ErrorKind::NotFound => (),
                Err(_) => return Err(failed()),
            }
        }
        Self::staged_lock_free(ctx)
    }

    pub(super) fn validate_reset_target(&self,ctx:&Context,q:&ResetRiskQuery)->Result<()> {
        if !is_oid(&q.target_oid,ctx.oid_len) { return Err(invalid()); }
        if q.head_oid != ctx.repo.head_oid { return Err(failure(ErrorCode::StaleContext,"HEAD 与打开时不符，请刷新")); }
        Ok(())
    }

    // Shared immutable impact calculation. The caller owns and rechecks the
    // same index/config observation; switch never nests the complete reset
    // workflow or captures a second potentially different index.
    pub(super) async fn reset_impact_from_capture(&self,ctx:&Context,q:&ResetRiskQuery,cap:&StagedCapture,cancel:&Cancel)->Result<ResetRisk>{
        if cap.list.files.iter().any(|p|p.kind==StagedChangeKind::StagedUnmerged as i32) {
            return Err(failure(ErrorCode::Unsupported,"索引含未合并条目，不生成重置草稿"));
        }
        let private=cap.scratch.path();
        // Exactly one full commit object, not tag peeling or revision expressions.
        if line(&self.query(private,&["cat-file","-t",&q.target_oid],cancel).await?)? != "commit" { return Err(invalid()); }
        self.verify_draft_delta_objects(private,&cap.list.files,cancel).await?;
        let raw=self.query(private,&["diff-tree","-r","--no-commit-id","--raw","-z","--no-abbrev","--no-renames",
            "--no-ext-diff","--no-textconv","--no-color",&q.head_oid,&q.target_oid,"--"],cancel).await?;
        let staged:HashSet<&[u8]>=cap.list.files.iter().map(|p|p.path_key.as_slice()).collect();
        let delta=parse_staged(&raw,ctx.oid_len)?;
        self.verify_draft_delta_objects(private,&delta,cancel).await?;
        let paths:Vec<_>=delta.into_iter().map(|p|ResetRiskPath {
            staged_overlap:staged.contains(p.path_key.as_slice()),path_key:p.path_key,display_path:p.display_path,change:p.kind,
        }).collect();
        let result=ResetRisk {tree_id:q.tree_id.clone(),head_oid:q.head_oid.clone(),target_oid:q.target_oid.clone(),
            overlap_count:paths.iter().filter(|p|p.staged_overlap).count() as u32,paths,staged_count:staged.len() as u32,
            staged_snapshot_id:cap.list.snapshot_id.clone(),worktree_inspected:false};
        if result.encoded_len()>900_000 { return Err(limited()); }
        Ok(result)
    }

    pub async fn reset_risk(&self,ctx:&Context,q:&ResetRiskQuery,cancel:Cancel)->Result<ResetRisk>{
        let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
        Box::pin(self.check_context(ctx,&q.tree_id,&cancel)).await?;
        self.validate_reset_target(ctx,q)?;
        Box::pin(self.reset_guard(ctx,&cancel)).await?;
        let cap=Box::pin(self.capture_staged(ctx,&q.tree_id,cancel.clone())).await?;
        let result=Box::pin(self.reset_impact_from_capture(ctx,q,&cap,&cancel)).await?;
        Box::pin(self.verify_staged_capture(ctx,&cap,&cancel)).await?;
        Box::pin(self.reset_guard(ctx,&cancel)).await?;
        config.recheck(&cancel).await?;
        Ok(result)
    }
}
