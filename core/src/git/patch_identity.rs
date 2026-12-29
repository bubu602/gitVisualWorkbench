use super::*;
use crate::pb::{PatchEquivalence, PatchEquivalenceQuery, PatchIdentity, PatchIdentityQuery};

const STEP_TIMEOUT: Duration = Duration::from_secs(8);

impl Git {
    // Read parents from the private object graph. A missing parent fails
    // rather than turning a shallow boundary into a root commit.
    async fn fixed_patch(
        &self, ctx: &Context, private: &Path, oid: &str, cancel: &Cancel,
    ) -> Result<PatchIdentity> {
        let meta = self.query(private, &[
            "log", "-1", "--format=%H %P", "--no-notes", "--no-decorate", oid, "--",
        ], cancel).await?;
        let mut fields = std::str::from_utf8(&meta).map_err(|_| failed())?.split_ascii_whitespace();
        if fields.next() != Some(oid) { return Err(invalid()); }
        let parent = fields.next().unwrap_or("");
        if fields.next().is_some() {
            return Err(failure(ErrorCode::Unsupported, "合并提交有多个父提交，无法确定唯一补丁"));
        }
        if !parent.is_empty() && !is_oid(parent, ctx.oid_len) { return Err(failed()); }

        let attr = format!("--attr-source={oid}");
        let diff = |options: &[&str]| -> Vec<String> {
            let base = if parent.is_empty() { "--root" } else { parent };
            [attr.as_str(), "diff-tree", "-r", "--no-commit-id", "--no-renames",
             "--no-ext-diff", "--no-textconv", "--no-color"]
                .into_iter().chain(options.iter().copied()).chain([base, oid, "--"])
                .map(str::to_owned).collect()
        };
        let raw = self.run_index_command(private, &diff(&["--raw", "-z", "--no-abbrev"]),
            None, cancel.clone(), None, STEP_TIMEOUT).await?;
        let (_, objects) = parse_raw(&raw, ctx.oid_len)?;
        if objects.is_empty() { return Err(failure(ErrorCode::Unsupported, "空提交没有补丁标识")); }
        let ids = objects.iter().map(|id| format!("{id}\n")).collect::<String>().into_bytes();
        let sizes = self.run_index_command(private,
            &["cat-file".into(), "--batch-check=%(objecttype) %(objectsize)".into()],
            Some(ids), cancel.clone(), None, STEP_TIMEOUT).await?;
        if !within_blob_budget(&sizes, objects.len()) { return Err(limited()); }

        // Only a bounded in-memory patch passes between the isolated programs.
        // No raw bytes, paths, stdout or stderr go into a protocol reply.
        let patch = self.run_index_command(private,
            &diff(&["-p", "--binary", "--full-index", "--diff-algorithm=myers"]),
            None, cancel.clone(), None, STEP_TIMEOUT).await?;
        let out = self.run_index_command(private, &["patch-id".into(), "--stable".into()],
            Some(patch), cancel.clone(), None, STEP_TIMEOUT).await?;
        let record = line(&out)?;
        let (id, source) = record.split_once(' ').ok_or_else(failed)?;
        if !is_oid(id, ctx.oid_len) || source.len() != ctx.oid_len || !source.bytes().all(|b| b == b'0') {
            return Err(failed());
        }
        Ok(PatchIdentity {
            tree_id: ctx.repo.tree_id.clone(), oid: oid.into(), parent_oid: parent.into(), stable_id: id.into(),
        })
    }

    pub async fn patch_identity(&self, ctx: &Context, q: &PatchIdentityQuery, cancel: Cancel) -> Result<PatchIdentity> {
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        if !is_oid(&q.oid, ctx.oid_len) { return Err(invalid()); }
        let view = self.private_object_view(ctx, &cancel).await?;
        let result = Box::pin(self.fixed_patch(ctx, view.path(), &q.oid, &cancel)).await?;
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        Ok(result)
    }

    pub async fn patch_equivalence(&self, ctx: &Context, q: &PatchEquivalenceQuery, cancel: Cancel) -> Result<PatchEquivalence> {
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        if !is_oid(&q.left_oid, ctx.oid_len) || !is_oid(&q.right_oid, ctx.oid_len) { return Err(invalid()); }
        let view = self.private_object_view(ctx, &cancel).await?;
        let left = Box::pin(self.fixed_patch(ctx, view.path(), &q.left_oid, &cancel)).await?;
        let right = if q.right_oid == q.left_oid { left.clone() } else {
            Box::pin(self.fixed_patch(ctx, view.path(), &q.right_oid, &cancel)).await?
        };
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        Ok(PatchEquivalence {
            equivalent: left.stable_id == right.stable_id, left: Some(left), right: Some(right),
        })
    }
}
