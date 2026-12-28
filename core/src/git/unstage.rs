//! Index -> HEAD only. Each page and draft uses a fresh private capture.
//! No worktree file reads, user patches, stored content or write operations.
use super::*;
use crate::pb::{unstage_edit, UnstageDraft, UnstageDraftQuery, UnstageRecheckQuery, UnstageRechecked};
use crate::selection::{Binding, Blob, EditId, Intent, Side, Snapshot};
use crate::worktree_policy::{check_attributes, PolicyError, ATTRS, MAX_ATTR_BYTES};
use std::collections::BTreeSet;

#[derive(Clone)]
pub(super) struct Cursor {
    generation: u64,
    snapshot: String,
    shown: u32,
    total: u32,
    suspended: bool,
}

impl Context {
    /// Keep only the immutable comparison token and page bounds after BUSY.
    /// No draft or continuation can use the cursor until explicit recheck.
    pub fn suspend_unstage(&mut self) {
        if let Some(cursor) = self.unstage.as_mut() { cursor.suspended = true; }
    }
}

fn stale() -> Failure {
    failure(ErrorCode::StaleContext, "选行草稿已过期，请重新读取暂存差异并选择")
}

fn reverse_change(mut change: StagedFile) -> StagedFile {
    use StagedChangeKind::*;
    std::mem::swap(&mut change.old_oid, &mut change.new_oid);
    std::mem::swap(&mut change.old_mode, &mut change.new_mode);
    change.kind = match change.kind() {
        StagedAdded => StagedDeleted,
        StagedDeleted => StagedAdded,
        kind => kind,
    } as i32;
    change
}

// Bind the actual hunk partition as well as both objects, path, private
// index observation, directory identities and the first request of this view.
fn token(cap: &StagedCapture, key: &[u8], generation: u64, diff: &ObjectDiff) -> String {
    let mut digest = Sha256::new();
    digest.update(b"gitdock-index-to-head-v1");
    digest.update(generation.to_be_bytes());
    digest.update(cap.list.snapshot_id.as_bytes());
    for (dev, ino) in cap.identity {
        digest.update(dev.to_be_bytes());
        digest.update(ino.to_be_bytes());
    }
    digest.update((key.len() as u64).to_be_bytes());
    digest.update(key);
    if let ObjectDiff::Text { patch, .. } = diff {
        digest.update(patch);
    }
    format!("{:x}", digest.finalize())
}

impl Git {
    // Check both committed and staged attributes, including conversions.
    // Never ask Git to evaluate the live worktree's attributes or filters.
    pub(super) async fn unstage_attributes(&self, private: &Path, key: &[u8], head: &str,
        cancel: &Cancel) -> Result<bool> {
        let mut sources = vec!["--cached".to_owned()];
        if !head.is_empty() {
            sources.push(format!("--source={head}"));
        }
        for source in sources {
            let mut args = vec!["-c".into(), "core.ignorecase=false".into(),
                "check-attr".into(), source, "-z".into(), "--stdin".into()];
            args.extend(ATTRS.iter().map(|a| String::from_utf8_lossy(a).into_owned()));
            let mut input = key.to_vec();
            input.push(0);
            let (code, attrs) = self.run_child(self.command(Some(private), &args), Some(input),
                cancel.clone(), Duration::from_secs(15), true, None, MAX_ATTR_BYTES).await?;
            if code != Some(0) { return Err(failed()); }
            match check_attributes(key, &attrs) {
                Ok(()) => (),
                Err(PolicyError::Unsupported) => return Ok(false),
                Err(PolicyError::Limit) => return Err(limited()),
                Err(PolicyError::Malformed) => return Err(failed()),
            }
        }
        Ok(true)
    }

    async fn unstage_diff(&self, ctx: &Context, cap: &StagedCapture, change: &StagedFile,
        cancel: Cancel) -> Result<ObjectDiff> {
        Self::verify_private_index_state(cap, &cancel).await?;
        Self::check_info_attributes(cap.scratch.path())?;
        self.object_diff(ctx, cap.scratch.path(), change, DiffAttributes::Unstage, cancel).await
    }

    async fn recheck_unstage(&self, ctx: &Context, cap: &StagedCapture, cancel: &Cancel) -> Result<()> {
        Self::verify_private_index_state(cap, cancel).await?;
        Self::check_info_attributes(cap.scratch.path())?;
        self.verify_staged_capture(ctx, cap, cancel).await?;
        Self::require_no_info_attributes(ctx)
    }

    pub async fn unstage_preview(&self, ctx: &mut Context, q: &StagedPreviewQuery,
        request_id: u64, cancel: Cancel) -> Result<StagedPreview> {
        Self::validate_staged_page(q)?;
        let generation = if q.offset == 0 {
            if !q.snapshot_id.is_empty() || request_id == 0 { return Err(invalid()); }
            request_id
        } else {
            let cursor = ctx.unstage.as_ref().ok_or_else(stale)?;
            if cursor.suspended || cursor.snapshot != q.snapshot_id || cursor.shown != q.offset { return Err(stale()); }
            cursor.generation
        };
        let (cap, forward) = self.staged_file(ctx, &q.tree_id, &q.staged_snapshot_id,
            &q.path_key, cancel.clone()).await?;
        let change = reverse_change(forward);
        let diff = self.unstage_diff(ctx, &cap, &change, cancel.clone()).await?;
        let snapshot_id = token(&cap, &q.path_key, generation, &diff);
        if q.offset != 0 && q.snapshot_id != snapshot_id { return Err(stale()); }
        let content = Self::present_diff(ctx, &change, &snapshot_id, diff)?;
        self.recheck_unstage(ctx, &cap, &cancel).await?;
        let page = FilePreview {
            tree_id: q.tree_id.clone(), oid: cap.list.head_oid.clone(), change: Some(change),
            snapshot_id, offset: q.offset, ..Default::default()
        };
        let reply = Self::staged_page(q, page, content)?;
        ctx.unstage = reply.page.as_ref().filter(|p| !p.metadata_only).map(|p| Cursor {
            generation, snapshot: p.snapshot_id.clone(), shown: p.next_offset, total: p.total_edits,
            suspended: false,
        });
        Ok(reply)
    }

    pub async fn unstage_recheck(&self, ctx: &mut Context, q: UnstageRecheckQuery, request_id: u64,
        cancel: Cancel) -> Result<UnstageRechecked> {
        let previous = ctx.unstage.as_ref().ok_or_else(stale)?;
        if !previous.suspended || request_id <= previous.generation ||
            q.previous_snapshot_id != previous.snapshot || q.shown != previous.shown ||
            q.total != previous.total || !is_oid(&q.staged_snapshot_id, 64) ||
            q.path_key.is_empty() || q.path_key.len() > 4096 || q.path_key.contains(&0) {
            return Err(stale());
        }
        let (cap, forward) = self.staged_file(ctx, &q.tree_id, &q.staged_snapshot_id,
            &q.path_key, cancel.clone()).await?;
        let change = reverse_change(forward);
        let diff = self.unstage_diff(ctx, &cap, &change, cancel.clone()).await?;
        if !matches!(diff, ObjectDiff::Text { .. }) ||
            token(&cap, &q.path_key, previous.generation, &diff) != previous.snapshot {
            return Err(stale());
        }
        let snapshot_id = token(&cap, &q.path_key, request_id, &diff);
        self.recheck_unstage(ctx, &cap, &cancel).await?;
        if *cancel.borrow() { return Err(canceled()); }
        ctx.unstage = Some(Cursor {
            generation: request_id, snapshot: snapshot_id.clone(), shown: q.shown, total: q.total,
            suspended: false,
        });
        Ok(UnstageRechecked { previous: Some(q), snapshot_id })
    }

    pub async fn unstage_draft(&self, ctx: &Context, q: UnstageDraftQuery,
        cancel: Cancel) -> Result<UnstageDraft> {
        let cursor = ctx.unstage.as_ref().ok_or_else(stale)?;
        if cursor.suspended || q.snapshot_id != cursor.snapshot { return Err(stale()); }
        if !is_oid(&q.staged_snapshot_id, 64) || q.path_key.is_empty() || q.path_key.len() > 4096 ||
            q.path_key.contains(&0) || q.selected.is_empty() || q.selected.len() > cursor.shown as usize {
            return Err(invalid());
        }
        let mut selected = BTreeSet::new();
        for edit in &q.selected {
            let side = match edit.side() {
                unstage_edit::Side::RemoveIndex => Side::Remove,
                unstage_edit::Side::RestoreHead => Side::Add,
                _ => return Err(invalid()),
            };
            if !selected.insert(EditId { hunk: edit.hunk, side, ordinal: edit.ordinal }) {
                return Err(invalid());
            }
        }
        let (cap, forward) = self.staged_file(ctx, &q.tree_id, &q.staged_snapshot_id,
            &q.path_key, cancel.clone()).await?;
        let change = reverse_change(forward);
        let diff = self.unstage_diff(ctx, &cap, &change, cancel.clone()).await?;
        if token(&cap, &q.path_key, cursor.generation, &diff) != cursor.snapshot { return Err(stale()); }
        let ObjectDiff::Text { old, new, patch } = diff else { return Err(stale()); };
        let binding = Binding {
            repository: ctx.repo.tree_id.clone(), snapshot: cursor.snapshot.clone(),
            generation: cursor.generation, path_key: change.path_key.clone(), intent: Intent::Unstage,
        };
        let snapshot = Snapshot::parse(binding.clone(), old, new, &patch).map_err(|_| stale())?;
        drop(patch);
        let ids: Vec<_> = snapshot.edit_ids().take(cursor.shown as usize)
            .filter(|id| selected.contains(id)).collect();
        if ids.len() != selected.len() { return Err(invalid()); }

        // Re-read both complete layers. The cursor and displayed strings
        // are never a substitute for the planner's exact byte comparison.
        let private = cap.scratch.path();
        let index = self.preview_blob(private, change.old_mode, &change.old_oid, &cancel).await?;
        let head = self.preview_blob(private, change.new_mode, &change.new_oid, &cancel).await?;
        let plan = snapshot.plan(&binding, &index, &head, &ids).map_err(|e| match e {
            selection::Error::Stale => stale(),
            selection::Error::Limit => limited(),
            selection::Error::Canceled => canceled(),
            selection::Error::Unsupported => failure(ErrorCode::InvalidRequest,
                "所选行会与无末尾换行的内容拼接，请调整选区。"),
            selection::Error::NoChange => failure(ErrorCode::InvalidRequest, "所选行未产生变化，请调整选区。"),
            _ => invalid(),
        });
        // An editable rejection may keep this cursor. Do not retain it if
        // the repository changed while deriving the rejected combination.
        if plan.is_err() { self.recheck_unstage(ctx, &cap, &cancel).await?; }
        let mut draft = UnstageDraft { selection: Some(q), ..Default::default() };
        if let Blob::Regular { mode, bytes } = plan?.result {
            draft.result_mode = mode;
            draft.result_bytes = bytes.len() as u32;
            draft.result_lines = bytes.split_inclusive(|b| *b == b'\n').count() as u32;
            let (code, oid) = self.run_input(Some(private), &["hash-object".into(), "--stdin".into()],
                Some(bytes), cancel.clone()).await?;
            draft.result_oid = line(&oid)?;
            if code != Some(0) || !is_oid(&draft.result_oid, ctx.oid_len) { return Err(failed()); }
        }
        self.recheck_unstage(ctx, &cap, &cancel).await?;
        Ok(draft)
    }
}
