//! A private-index inventory and one optional, single-use worktree cursor.
//! No installation path, configuration, or approval travels over the wire.
use super::*;
use crate::pb::{IndexException, IndexStage, StagedRename, TrackedFile, TrackedList,
    TrackedQuery, WorktreePreview, WorktreePreviewQuery, WorktreeStatus, WorktreeStatusQuery};
use std::collections::HashMap;

#[cfg(any(unix, test))]
mod status;

#[cfg(unix)]
pub(super) struct ApprovedSource {
    pub(super) home: PathBuf,
    pub(super) layout: crate::worktree_capture::AttestedSystemLayout,
}

// Intentionally not Clone. The dispatcher moves this into one worker and
// restores it only after an uncanceled, successful request.
pub struct WorkspaceRead {
    #[cfg(unix)]
    inventory: Arc<Inventory>,
    #[cfg(unix)]
    generation: Option<u64>,
    #[cfg(unix)]
    active: Option<FlowSelection>,
}

impl WorkspaceRead {
    /// Preserve the ability to select another file after cancellation.
    /// Never copy the old page cursor or its observations into a retry.
    pub fn retire_page(&self, selection_id: u64) -> Self {
        #[cfg(not(unix))]
        let _ = selection_id;
        Self {
            #[cfg(unix)]
            inventory: self.inventory.clone(),
            #[cfg(unix)]
            generation: self.generation.max(Some(selection_id)),
            #[cfg(unix)]
            active: None,
        }
    }
}

#[cfg(any(unix, test))]
struct Inventory {
    request_id: u64,
    identity: [(u64, u64); 3],
    tree_id: String,
    snapshot: String,
    keys: HashSet<Vec<u8>>,
}

fn unavailable() -> Failure {
    failure(ErrorCode::Unsupported, "当前 Git 安装尚未通过工作树读取检查，未读取工作区文件。")
}

/// A second private, exact-match-only diff links existing rows for display.
/// Keep the original A/D keys and snapshot for all preview and draft actions.
fn rename_links(files: &[StagedFile], data: &[u8]) -> Result<Vec<StagedRename>> {
    if data.is_empty() { return Ok(Vec::new()); }
    let by_key: HashMap<_, _> = files.iter().map(|file| (file.path_key.as_slice(), file)).collect();
    let mut parts = data.strip_suffix(&[0]).ok_or_else(failed)?.split(|byte| *byte == 0);
    let mut seen = HashSet::new();
    let mut links = Vec::new();
    while let Some(status) = parts.next() {
        let from = parts.next().ok_or_else(failed)?;
        let to = parts.next().ok_or_else(failed)?;
        let old = by_key.get(from).ok_or_else(failed)?;
        let new = by_key.get(to).ok_or_else(failed)?;
        if status != b"R100" || !seen.insert(from) || !seen.insert(to) ||
            old.kind() != StagedChangeKind::StagedDeleted ||
            new.kind() != StagedChangeKind::StagedAdded ||
            old.old_oid != new.new_oid || old.old_mode & 0o170000 != new.new_mode & 0o170000 {
            return Err(failed());
        }
        links.push(StagedRename { old_key: from.to_vec(), new_key: to.to_vec() });
    }
    Ok(links)
}

#[cfg(target_os = "linux")]
struct NameSources {
    started: Instant,
    local: CheckedLocalConfig,
    ambient: Arc<crate::worktree_capture::AmbientSourceAbsence>,
}

impl Git {
    async fn staged_renames(&self, ctx: &Context, cap: &StagedCapture, cancel: Cancel)
        -> Result<Vec<StagedRename>> {
        if ctx.repo.head_oid.is_empty() ||
            !cap.list.files.iter().any(|f| f.kind() == StagedChangeKind::StagedAdded) ||
            !cap.list.files.iter().any(|f| f.kind() == StagedChangeKind::StagedDeleted) {
            return Ok(Vec::new());
        }
        Self::verify_private_index_copy(cap, &cancel).await?;
        let args = ["diff", "--cached", "--name-status", "-z", "--find-renames=100%",
            "--diff-filter=R", "--no-ext-diff", "--no-textconv", "--no-color",
            "--ita-invisible-in-index", "--ignore-submodules=dirty", &ctx.repo.head_oid, "--"]
            .map(str::to_owned);
        let (code, raw) = self.run_status(Some(cap.scratch.path()), &args, cancel.clone()).await?;
        if code != Some(0) { return Err(unsupported()); }
        let links = rename_links(&cap.list.files, &raw)?;
        Self::verify_private_index_copy(cap, &cancel).await?;
        self.verify_staged_capture(ctx, cap, &cancel).await?;
        Ok(links)
    }

    #[cfg(target_os = "linux")]
    async fn prepare_names(&self, ctx: &Context, cancel: Cancel)
        -> Result<(cache_lease::Cache, NameSources)> {
        let source = self.worktree_source.as_ref().ok_or_else(unavailable)?;
        let started = Instant::now();
        let ambient = self.capture_preview_ambient(&source.home, &source.layout, cancel.clone()).await?;
        let scratch = Self::private_git_cache(ctx, None)?;
        let local = self.observe_worktree_local_config(ctx, &scratch, cancel).await?;
        if !local.1.allow_name_inventory {
            return Err(failure(ErrorCode::Unsupported, "本地配置不支持安全枚举未跟踪路径。"));
        }
        Ok((scratch, NameSources { started, local, ambient }))
    }

    #[cfg(target_os = "linux")]
    async fn include_names(&self, ctx: &Context, cap: &StagedCapture, list: &mut TrackedList,
        sources: NameSources, use_ignores: bool, cancel: Cancel) -> Result<()> {
        let source = self.worktree_source.as_ref().ok_or_else(unavailable)?;
        // Dropping even one index entry could mislabel it as untracked.
        if list.excluded_paths != 0 || sources.started.elapsed() >= WORKTREE_PREVIEW_TTL {
            return Err(failure(ErrorCode::Unsupported, "索引包含无法核对的路径或观察已过期，未列出未跟踪文件。"));
        }
        self.recheck_preview_ambient(sources.ambient.clone(), &source.layout, cancel.clone()).await?;
        let keys = list.files.iter().map(|file| file.path_key.clone()).collect();
        let root = ctx.cwd.clone();
        let identity = cap.identity;
        let worker_cancel = cancel.clone();
        let (sources, names) = tokio::task::spawn_blocking(move || {
            let names = crate::worktree_capture::names::observe(&root, identity,
                &sources.local.0, &sources.ambient, &keys, use_ignores, &worker_cancel)?;
            Ok::<_, Failure>((sources, names))
        }).await.map_err(|_| failed())??;
        Self::verify_private_index_state(cap, &cancel).await?;
        self.verify_staged_capture(ctx, cap, &cancel).await?;
        self.recheck_preview_ambient(sources.ambient, &source.layout, cancel.clone()).await?;
        let worker_cancel = cancel.clone();
        tokio::task::spawn_blocking(move || sources.local.0.recheck(&worker_cancel))
            .await.map_err(|_| failed())??;
        if *cancel.borrow() { return Err(canceled()); }
        if sources.started.elapsed() >= WORKTREE_PREVIEW_TTL { return Err(stale_worktree_preview()); }
        list.untracked = names.into_iter().map(|key| crate::pb::UntrackedPath {
            display_path: path_display(&key), path_key: key,
        }).collect();
        list.untracked_checked = true;
        list.repository_ignores_checked = use_ignores;
        Ok(())
    }

    /// Index metadata only. An absent index is a valid empty inventory.
    pub async fn tracked(&self, ctx: &Context, q: TrackedQuery, request_id: u64,
        cancel: Cancel) -> Result<(TrackedList, Option<WorkspaceRead>)> {
        if request_id == 0 || !is_oid(&q.staged_snapshot_id, 64) ||
            (q.use_repository_ignores && !q.include_untracked) { return Err(invalid()); }
        if q.tree_id != ctx.repo.tree_id { return Err(stale_worktree_preview()); }
        #[cfg(not(target_os = "linux"))]
        if q.include_untracked { return Err(unavailable()); }
        #[cfg(target_os = "linux")]
        let (scratch, sources) = if q.include_untracked {
            let (scratch, sources) = self.prepare_names(ctx, cancel.clone()).await?;
            (Some(scratch), Some(sources))
        } else { (None, None) };
        #[cfg(not(target_os = "linux"))]
        let scratch = None;
        let cap = self.capture_staged_with_cache(ctx, &q.tree_id, scratch, cancel.clone()).await?;
        if cap.list.snapshot_id != q.staged_snapshot_id { return Err(stale_worktree_preview()); }
        let inventory = if cap.digest.is_some() {
            self.observe_tracked_inventory(ctx, &cap, cancel.clone()).await?
        } else {
            Self::verify_private_index_state(&cap, &cancel).await?;
            self.verify_staged_capture(ctx, &cap, &cancel).await?;
            TrackedIndexInventory {
                snapshot_id: cap.list.snapshot_id.clone(), candidates: Vec::new(), excluded: 0,
                exceptions: Vec::new(),
            }
        };
        let mut list = TrackedList {
            tree_id: q.tree_id, staged_snapshot_id: inventory.snapshot_id,
            excluded_paths: inventory.excluded,
            renames: self.staged_renames(ctx, &cap, cancel.clone()).await?,
            ..Default::default()
        };
        for item in inventory.candidates {
            if *cancel.borrow() { return Err(canceled()); }
            list.files.push(TrackedFile {
                display_path: path_display(&item.key), path_key: item.key,
                mode: item.member.mode, oid: String::from_utf8(item.member.oid).map_err(|_| failed())?,
            });
        }
        for item in inventory.exceptions {
            if *cancel.borrow() { return Err(canceled()); }
            let stages = item.stages.into_iter().map(|(stage, member)| Ok(IndexStage {
                stage: stage.into(), mode: member.mode,
                oid: String::from_utf8(member.oid).map_err(|_| failed())?,
            })).collect::<Result<_>>()?;
            list.exceptions.push(IndexException {
                display_path: path_display(&item.key), path_key: item.key,
                kind: item.kind as i32, stages,
            });
        }
        #[cfg(target_os = "linux")]
        {
            list.untracked_available = self.worktree_source.is_some() && list.excluded_paths == 0;
            if let Some(sources) = sources {
                self.include_names(ctx, &cap, &mut list, sources, q.use_repository_ignores, cancel.clone()).await?;
            }
        }
        #[cfg(unix)]
        let state = self.worktree_source.as_ref().and_then(|_| {
            let blocked: HashSet<_> = cap.list.files.iter().filter(|row| !matches!(row.kind(),
                StagedChangeKind::StagedAdded | StagedChangeKind::StagedModified))
                .map(|row| row.path_key.as_slice()).collect();
            let keys: HashSet<_> = list.files.iter().filter(|file| !blocked.contains(file.path_key.as_slice()))
                .map(|entry| entry.path_key.clone()).collect();
            if keys.is_empty() { return None; }
            list.preview_available = true;
            list.status_limit = status::MAX_PATHS as u32;
            Some(WorkspaceRead {
                inventory: Arc::new(Inventory {
                    request_id, identity: cap.identity, tree_id: list.tree_id.clone(),
                    snapshot: list.staged_snapshot_id.clone(), keys,
                }),
                generation: None, active: None,
            })
        });
        #[cfg(not(unix))]
        let state = None;
        // Never publish a truncated set as the accepted inventory.
        if list.encoded_len() > crate::framing::MAX_FRAME - 64 { return Err(limited()); }
        Ok((list, state))
    }

    #[cfg(not(unix))]
    pub async fn worktree_status(&self, _: &Context, _: Option<WorkspaceRead>,
        _: WorktreeStatusQuery, _: Cancel) -> Result<(WorktreeStatus, WorkspaceRead)> {
        Err(unavailable())
    }

    #[cfg(not(unix))]
    pub async fn worktree_preview(&self, _: &Context, _: Option<WorkspaceRead>,
        _: WorktreePreviewQuery, _: Cancel) -> Result<(WorktreePreview, WorkspaceRead)> {
        Err(unavailable())
    }

    #[cfg(unix)]
    pub async fn worktree_preview(&self, ctx: &Context, state: Option<WorkspaceRead>,
        q: WorktreePreviewQuery, cancel: Cancel) -> Result<(WorktreePreview, WorkspaceRead)> {
        // Reject even a well-formed, current index key before opening a
        // worktree or inspecting ambient sources on unregistered installs.
        let source = self.worktree_source.as_ref().ok_or_else(unavailable)?;
        let mut state = state.ok_or_else(stale_worktree_preview)?;
        if *cancel.borrow() { return Err(canceled()); }
        let request = WorktreePreviewRequest {
            tree_id: &q.tree_id, staged_snapshot_id: &q.staged_snapshot_id, key: &q.path_key,
            generation: q.selection_id, offset: q.offset as usize, limit: q.limit as usize,
        };
        request.validate()?;
        if q.selection_id == 0 { return Err(invalid()); }
        let accepted = &state.inventory;
        if q.inventory_request_id != accepted.request_id || q.tree_id != accepted.tree_id ||
            q.tree_id != ctx.repo.tree_id || q.staged_snapshot_id != accepted.snapshot ||
            !accepted.keys.contains(&q.path_key) || accepted.identity != preview_context_identity(ctx)? {
            return Err(stale_worktree_preview());
        }
        let mut flow = WorktreePreviewFlow {
            git: self, ctx, approved_home: &source.home,
            generation: state.generation, active: state.active.take(),
        };
        let page = if request.offset == 0 {
            Box::pin(flow.select(&request, Some(&source.layout), cancel.clone())).await?
        } else {
            let active = flow.active.as_ref().ok_or_else(stale_worktree_preview)?;
            if active.key != q.path_key || active.limit != request.limit {
                return Err(stale_worktree_preview());
            }
            Box::pin(flow.next(q.selection_id, request.offset, Some(&source.layout), cancel.clone())).await?
        };
        if accepted.identity != preview_context_identity(ctx)? { return Err(stale_worktree_preview()); }
        if *cancel.borrow() { return Err(canceled()); }
        state.generation = flow.generation;
        state.active = flow.active;
        let reply = WorktreePreview {
            disposition: page.disposition as i32,
            selection: Some(q), next_offset: page.next_offset as u32, total_rows: page.total_rows as u32,
            lines: page.rows.into_iter().map(Self::display_row).collect(),
        };
        if reply.encoded_len() > crate::framing::MAX_FRAME - 64 { return Err(limited()); }
        Ok((reply, state))
    }
}
