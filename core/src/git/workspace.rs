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
    #[cfg(unix)]
    completed: Option<FlowSelection>,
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
            #[cfg(unix)]
            completed: None,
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
                generation: None, active: None, completed:None,
            })
        });
        #[cfg(not(unix))]
        let state = None;
        #[cfg(target_os="linux")]
        {
            // Only an invitation to a separate, explicit raw plan. No
            // workspace state or existing attested eligibility is changed.
            list.raw_selected_available=!list.preview_available&&!ctx.repo.bare&&ctx.repo.git_dir==ctx.repo.common_dir&&
                ctx.opened_identity==Some(cap.identity)&&!list.files.is_empty();
        }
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
            generation: state.generation, active: state.active.take(),completed:state.completed.take(),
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
        state.active = flow.active;state.completed=flow.completed;
        let reply = WorktreePreview {
            disposition: page.disposition as i32,
            selection: Some(q), next_offset: page.next_offset as u32, total_rows: page.total_rows as u32,
            lines: page.rows.into_iter().map(Self::display_row).collect(),
        };
        if reply.encoded_len() > crate::framing::MAX_FRAME - 64 { return Err(limited()); }
        Ok((reply, state))
    }
}

impl Git{
    #[cfg(not(unix))]
    pub async fn stage_candidate(&self,_:&Context,_:Option<WorkspaceRead>,_:crate::pb::StageCandidateQuery,_:Cancel)->Result<crate::pb::StageCandidate>{Err(unavailable())}
    #[cfg(unix)]
    pub async fn stage_candidate(&self,ctx:&Context,state:Option<WorkspaceRead>,q:crate::pb::StageCandidateQuery,cancel:Cancel)->Result<crate::pb::StageCandidate>{
        use crate::selection::{Binding,Blob,EditId,Intent,Side,Snapshot};
        use crate::worktree_capture::Body;
        // Reject before reading a worktree on every unregistered installation.
        let source=self.worktree_source.as_ref().ok_or_else(unavailable)?;
        let mut state=state.ok_or_else(stale_worktree_preview)?;
        let selected=q.selection.as_ref().ok_or_else(invalid)?;
        let completed=state.completed.take().ok_or_else(stale_worktree_preview)?;
        let accepted=&state.inventory;
        if selected.tree_id!=ctx.repo.tree_id||q.tree_id!=selected.tree_id||selected.tree_id!=accepted.tree_id||
            selected.staged_snapshot_id!=accepted.snapshot||selected.inventory_request_id!=accepted.request_id||
            selected.selection_id==0||state.generation!=Some(selected.selection_id)||selected.offset!=0||
            selected.limit as usize!=completed.limit||selected.path_key!=completed.key||selected.staged_snapshot_id!=completed.snapshot_id||
            !accepted.keys.contains(&selected.path_key)||accepted.identity!=preview_context_identity(ctx)?||
            q.total_rows as usize!=completed.next_offset||q.selected.is_empty()||q.selected.len()>completed.next_offset{
            return Err(stale_worktree_preview());
        }
        let request=WorktreePreviewRequest{tree_id:&selected.tree_id,staged_snapshot_id:&selected.staged_snapshot_id,key:&selected.path_key,
            generation:selected.selection_id,offset:0,limit:selected.limit as usize};
        let (preview,sources)=completed.session.active.ok_or_else(stale_worktree_preview)?;
        let active=preview.active.ok_or_else(stale_worktree_preview)?;
        active.check(ctx,&request,&cancel)?;
        self.recheck_preview_ambient(sources.clone(),&source.layout,cancel.clone()).await?;
        let (cap,comparison)=Box::pin(self.worktree_page_pair(ctx,&request,cancel.clone())).await?;
        let RawWorktreeComparison::Text(pair)=comparison else{return Err(stale_worktree_preview());};
        if pair.seal()!=active.seal||pair.mode!=RawModeEvidence::VerifiedUnix{return Err(stale_worktree_preview());}
        let binding=Binding{repository:ctx.repo.tree_id.clone(),snapshot:selected.staged_snapshot_id.clone(),generation:selected.selection_id,path_key:selected.path_key.clone(),intent:Intent::Stage};
        let edits=q.selected.iter().map(|e|EditId{hunk:e.hunk,side:if e.added{Side::Add}else{Side::Remove},ordinal:e.ordinal}).collect::<Vec<_>>();
        let compute=cancel.clone();let expected_rows=q.total_rows as usize;
        let (pair,mode,bytes)=tokio::task::spawn_blocking(move||{
            let Blob::Regular{mode,..}=&pair.candidate.index_blob else{return Err(unsupported());};
            let Body::Regular{bytes,..}=&pair.live.body else{return Err(unsupported());};
            let old=pair.candidate.index_blob.clone();let live=Blob::Regular{mode:*mode,bytes:bytes.clone()};
            let snap=Snapshot::from_raw(binding.clone(),old.clone(),live.clone(),||*compute.borrow()).map_err(stage_error)?;
            if snap.edit_ids().count()!=expected_rows{return Err(stale_worktree_preview());}
            let plan=snap.plan(&binding,&old,&live,&edits).map_err(stage_error)?;
            let Blob::Regular{mode,bytes}=plan.result else{return Err(unsupported());};
            pair.candidate.config.0.recheck(&compute)?;
            Ok::<_,Failure>((pair,mode,bytes))
        }).await.map_err(|_|failed())??;
        let result_bytes=bytes.len() as u32;let result_lines=bytes.split_inclusive(|b|*b==b'\n').count() as u32;
        let (sensitive_line_hints,more_line_hints)=crate::commit_review::sensitive_locations(&bytes);
        let (code,raw)=self.run_input(Some(cap.scratch.path()),&["hash-object".into(),"--stdin".into()],Some(bytes),cancel.clone()).await?;
        let candidate_oid=line(&raw)?;if code!=Some(0)||!is_oid(&candidate_oid,ctx.oid_len){return Err(failed());}
        Self::verify_private_index_copy(&cap,&cancel).await?;
        self.verify_staged_capture(ctx,&cap,&cancel).await?;
        let check=cancel.clone();
        tokio::task::spawn_blocking(move||{
            pair.reader.require_bound_identity(pair.candidate.identity)?;
            pair.reader.recheck(&pair.candidate.key,&pair.live,&check)?;
            pair.candidate.attributes.recheck(&check)?;
            pair.candidate.config.0.recheck(&check)
        }).await.map_err(|_|failed())??;
        self.recheck_preview_ambient(sources,&source.layout,cancel.clone()).await?;
        active.check(ctx,&request,&cancel)?;
        if accepted.identity!=preview_context_identity(ctx)?{return Err(stale_worktree_preview());}
        let unselected_edits=q.total_rows-q.selected.len() as u32;
        Ok(crate::pb::StageCandidate{selection:Some(q),candidate_oid,result_mode:mode,result_bytes,result_lines,
            unselected_edits,sensitive_line_hints,more_line_hints,execution_allowed:false})
    }
}
#[cfg(unix)]
fn stage_error(e:crate::selection::Error)->Failure{
    use crate::selection::Error as E;
    match e{E::Canceled=>canceled(),E::Limit=>limited(),E::Stale=>stale_worktree_preview(),
        E::NoChange|E::InvalidSelection=>failure(ErrorCode::InvalidRequest,"选区无效或没有变化，请重新选择"),
        _=>failure(ErrorCode::Unsupported,"选区不能组成受支持的字节精确候选，不会回退到整文件暂存")}
}
