//! One all-or-nothing, bounded read of explicitly selected index members.
//! Only the final dispositions leave this module. No per-file content cache.
use super::*;
use crate::worktree_capture::{AttributeAbsence, Body, ObservationSeal, Reader};

pub(super) const MAX_PATHS: usize = 16;
const MAX_PAIR_BYTES: usize = 32 * 1024 * 1024;

fn check_time(started: Instant, cancel: &Cancel) -> Result<()> {
    if *cancel.borrow() { return Err(canceled()); }
    if started.elapsed() >= WORKTREE_PREVIEW_TTL { return Err(stale_worktree_preview()); }
    Ok(())
}

impl Inventory {
    fn validate_batch(&self, q: &WorktreeStatusQuery, generation: Option<u64>) -> Result<()> {
        if q.selection_id == 0 || q.inventory_request_id == 0 ||
            !is_oid(&q.staged_snapshot_id, 64) || q.path_keys.is_empty() {
            return Err(invalid());
        }
        if q.path_keys.len() > MAX_PATHS { return Err(limited()); }
        if q.inventory_request_id != self.request_id || q.tree_id != self.tree_id ||
            q.staged_snapshot_id != self.snapshot ||
            generation.is_some_and(|current| q.selection_id <= current) {
            return Err(stale_worktree_preview());
        }
        let mut seen = HashSet::new();
        for key in &q.path_keys {
            if key.is_empty() || key.len() > 4096 || key.contains(&0) || !seen.insert(key) {
                return Err(invalid());
            }
            if !self.keys.contains(key) { return Err(stale_worktree_preview()); }
        }
        Ok(())
    }
}

struct Target {
    key: Vec<u8>,
    reader: Reader,
    attributes: AttributeAbsence,
    seal: ObservationSeal,
    result: WorktreeDisposition,
}

struct Batch {
    started: Instant,
    cap: StagedCapture,
    config: CheckedLocalConfig,
    targets: Vec<Target>,
}

impl Batch {
    // The caller validates every key against the inventory before invoking
    // the installation provider. Recheck the original roots and index on
    // this side of the ambient and local configuration observations too.
    async fn collect(git: &Git, ctx: &Context, inventory: &Inventory, q: &WorktreeStatusQuery,
        started: Instant, cancel: Cancel) -> Result<Self> {
        check_time(started, &cancel)?;
        if ctx.repo.tree_id != inventory.tree_id || inventory.identity != preview_context_identity(ctx)? {
            return Err(stale_worktree_preview());
        }
        let scratch = Git::private_git_cache(ctx, None)?;
        let mut config = Box::pin(git.observe_worktree_local_config(ctx, &scratch, cancel.clone())).await?;
        let cap = Box::pin(git.capture_staged_with_cache(
            ctx, &inventory.tree_id, Some(scratch), cancel.clone(),
        )).await?;
        if cap.list.snapshot_id != inventory.snapshot || cap.identity != inventory.identity {
            return Err(stale_worktree_preview());
        }
        let mut remaining = MAX_PAIR_BYTES;
        let mut targets = Vec::with_capacity(q.path_keys.len());
        for key in &q.path_keys {
            check_time(started, &cancel)?;
            let candidate = Box::pin(git.observe_worktree_candidate_with_config(
                ctx, &cap, key, config, cancel.clone(),
            )).await?;
            let selection::Blob::Regular { bytes, .. } = &candidate.index_blob else {
                return Err(unsupported());
            };
            remaining = remaining.checked_sub(bytes.len()).ok_or_else(limited)?;
            check_time(started, &cancel)?;
            let CheckedWorktreeTarget { candidate, reader, live, disposition } =
                Box::pin(git.observe_worktree_target(ctx, &cap, candidate, cancel.clone())).await?;
            if let Body::Regular { bytes, .. } = &live.body {
                remaining = remaining.checked_sub(bytes.len()).ok_or_else(limited)?;
            }
            let result = match disposition {
                RawDisposition::Equal(_) => WorktreeDisposition::WorktreeEqualBytes,
                RawDisposition::Text(_) => WorktreeDisposition::WorktreeText,
                RawDisposition::Metadata(reason) => reason.disposition(),
            };
            // Move the same config observation into the next comparison.
            // Both content buffers go out of scope before the next key.
            config = candidate.config;
            targets.push(Target {
                key: candidate.key, reader, attributes: candidate.attributes, seal: live.seal(), result,
            });
        }
        check_time(started, &cancel)?;
        Ok(Self { started, cap, config, targets })
    }

    async fn finish(self, git: &Git, ctx: &Context, cancel: Cancel) -> Result<Vec<i32>> {
        let Self { started, cap, config, targets } = self;
        let identity = cap.identity;
        check_time(started, &cancel)?;
        Git::check_info_attributes(cap.scratch.path())?;
        Git::verify_private_index_copy(&cap, &cancel).await?;
        git.verify_staged_capture(ctx, &cap, &cancel).await?;
        let stop = cancel.clone();
        let (results, config) = tokio::task::spawn_blocking(move || {
            config.0.recheck(&stop)?;
            let mut results = Vec::with_capacity(targets.len());
            for target in targets {
                check_time(started, &stop)?;
                target.reader.require_bound_identity(identity)?;
                target.attributes.recheck(&stop)?;
                if target.reader.capture(&target.key, &stop)?.seal() != target.seal {
                    return Err(stale_worktree_preview());
                }
                target.attributes.recheck(&stop)?;
                results.push(target.result as i32);
            }
            Ok::<_, Failure>((results, config))
        }).await.map_err(|_| failed())??;
        Git::check_info_attributes(cap.scratch.path())?;
        Git::verify_private_index_copy(&cap, &cancel).await?;
        git.verify_staged_capture(ctx, &cap, &cancel).await?;
        let stop = cancel.clone();
        tokio::task::spawn_blocking(move || config.0.recheck(&stop)).await.map_err(|_| failed())??;
        check_time(started, &cancel)?;
        Ok(results)
    }
}

#[cfg(unix)]
impl Git {
    pub async fn worktree_status(&self, ctx: &Context, state: Option<WorkspaceRead>,
        q: WorktreeStatusQuery, cancel: Cancel) -> Result<(WorktreeStatus, WorkspaceRead)> {
        let source = self.worktree_source.as_ref().ok_or_else(unavailable)?;
        let state = state.ok_or_else(stale_worktree_preview)?;
        let started = Instant::now();
        check_time(started, &cancel)?;
        state.inventory.validate_batch(&q, state.generation)?;
        if ctx.repo.tree_id != q.tree_id || state.inventory.identity != preview_context_identity(ctx)? {
            return Err(stale_worktree_preview());
        }
        let state = state.retire_page(q.selection_id);
        let ambient = self.capture_preview_ambient(&source.home, &source.layout, cancel.clone()).await?;
        let batch = Box::pin(Batch::collect(self, ctx, &state.inventory, &q, started, cancel.clone())).await?;
        self.recheck_preview_ambient(ambient.clone(), &source.layout, cancel.clone()).await?;
        let results = Box::pin(batch.finish(self, ctx, cancel.clone())).await?;
        self.recheck_preview_ambient(ambient, &source.layout, cancel.clone()).await?;
        if state.inventory.identity != preview_context_identity(ctx)? { return Err(stale_worktree_preview()); }
        check_time(started, &cancel)?;
        let reply = WorktreeStatus { selection: Some(q), results };
        if reply.encoded_len() > crate::framing::MAX_FRAME - 64 { return Err(limited()); }
        Ok((reply, state))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn query(inventory: &Inventory, names: &[&str]) -> WorktreeStatusQuery {
        WorktreeStatusQuery {
            tree_id: inventory.tree_id.clone(), staged_snapshot_id: inventory.snapshot.clone(),
            inventory_request_id: inventory.request_id, selection_id: 3,
            path_keys: names.iter().map(|name| name.as_bytes().to_vec()).collect(),
        }
    }

    #[test]
    fn status_selection_must_be_one_fresh_bounded_set() {
        let inventory = Inventory {
            request_id: 7, tree_id: "tree".into(), snapshot: "a".repeat(64), identity: [(1, 2); 3],
            keys: HashSet::from([b"first".to_vec(), b"second".to_vec()]),
        };
        let q = query(&inventory, &["second", "first"]);
        assert!(inventory.validate_batch(&q, Some(2)).is_ok());
        for older in [Some(3), Some(4)] {
            assert!(matches!(inventory.validate_batch(&q, older),
                Err(e) if e.code == ErrorCode::StaleContext as i32));
        }
        for bad in [
            query(&inventory, &[]), query(&inventory, &["first", "first"]),
            query(&inventory, &["first", "unknown"]), query(&inventory, &["first", ""]),
            query(&inventory, &["first\0"]), query(&inventory, &["second"; MAX_PATHS + 1]),
            WorktreeStatusQuery { tree_id: "other".into(), ..q.clone() },
            WorktreeStatusQuery { staged_snapshot_id: "b".repeat(64), ..q.clone() },
            WorktreeStatusQuery { inventory_request_id: 8, ..q.clone() },
            WorktreeStatusQuery { selection_id: 0, ..q.clone() },
        ] {
            assert!(inventory.validate_batch(&bad, None).is_err());
        }
        let (_, cancel) = watch::channel(false);
        assert!(matches!(check_time(Instant::now() - WORKTREE_PREVIEW_TTL, &cancel),
            Err(e) if e.code == ErrorCode::StaleContext as i32));
    }

    // This exercises the isolated collector directly in a disposable repo.
    // No IPC path, installation override or permission is added for tests.
    #[tokio::test]
    async fn status_compares_both_layers_and_rejects_a_late_change_to_any_member() {
        let exe = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|d| d.join(if cfg!(windows) { "git.exe" } else { "git" }))
            .find(|p| p.is_file()).unwrap().canonicalize().unwrap();
        let root = crate::test_repository::TempDir::new().unwrap();
        let dir = root.path();
        let setup = |args: &[&str]| {
            let mut cmd = std::process::Command::new(&exe);
            for (key, _) in std::env::vars_os() {
                if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") { cmd.env_remove(key); }
            }
            let output = cmd.current_dir(dir).args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"])
                .env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_ATTR_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
                .args(args).output().unwrap();
            assert!(output.status.success());
        };
        setup(&["init", "-q", "--template=", "-b", "main", "--object-format=sha256"]);
        for (key, value) in [("core.autocrlf", "false"), ("core.ignorecase", "false"),
            ("core.filemode", if cfg!(windows) { "false" } else { "true" })] {
            setup(&["config", "--local", "--replace-all", key, value]);
        }
        for key in ["both", "same", "binary", "missing"] {
            fs::write(dir.join(key), b"head\n").unwrap();
        }
        setup(&["add", "--", "."]);
        setup(&["-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
            "-c", "commit.gpgsign=false", "commit", "-qm", "fixture"]);
        fs::write(dir.join("both"), b"index\n").unwrap();
        setup(&["add", "--", "both"]);
        fs::write(dir.join("both"), b"private worktree bytes\n").unwrap();
        fs::write(dir.join("binary"), b"\0binary").unwrap();
        fs::remove_file(dir.join("missing")).unwrap();
        let index = fs::read(dir.join(".git/index")).unwrap();
        let (_sender, cancel) = watch::channel(false);
        let git = Git::probe(exe.to_str().unwrap(), cancel.clone()).await.unwrap();
        let ctx = git.open(dir.to_str().unwrap(), true, cancel.clone()).await.unwrap();
        let cap = Box::pin(git.capture_staged(&ctx, &ctx.repo.tree_id, cancel.clone())).await.unwrap();
        let files = Box::pin(git.observe_tracked_inventory(&ctx, &cap, cancel.clone())).await.unwrap();
        assert_eq!(cap.list.files.len(), 1);
        assert_eq!(cap.list.files[0].path_key, b"both");
        let inventory = Inventory {
            request_id: 10, identity: cap.identity, tree_id: cap.list.tree_id.clone(),
            snapshot: files.snapshot_id, keys: files.candidates.into_iter().map(|f| f.key).collect(),
        };
        drop(cap);
        let q = query(&inventory, &["same", "both", "missing", "binary"]);
        inventory.validate_batch(&q, None).unwrap();
        let collect = |q: WorktreeStatusQuery| {
            let (git, ctx, inventory, stop) = (&git, &ctx, &inventory, cancel.clone());
            async move { Box::pin(Batch::collect(git, ctx, inventory, &q, Instant::now(), stop)).await.unwrap() }
        };
        let batch = Box::pin(collect(q)).await;
        let result = Box::pin(batch.finish(&git, &ctx, cancel.clone())).await.unwrap();
        use WorktreeDisposition::*;
        assert_eq!(result, [WorktreeEqualBytes, WorktreeText, WorktreeMissingOrUnresolved, WorktreeBinary]
            .map(|v| v as i32));
        assert_eq!(fs::read(dir.join(".git/index")).unwrap(), index);
        assert_eq!(fs::read(dir.join("both")).unwrap(), b"private worktree bytes\n");
        assert!(!dir.join("missing").exists());
        let batch = Box::pin(collect(query(&inventory, &["same", "both"]))).await;
        fs::write(dir.join("same"), b"late\n").unwrap();
        assert!(matches!(Box::pin(batch.finish(&git, &ctx, cancel.clone())).await,
            Err(e) if e.code == ErrorCode::StaleContext as i32));
        let batch = Box::pin(collect(query(&inventory, &["missing"]))).await;
        fs::write(dir.join("missing"), b"appeared\n").unwrap();
        assert!(matches!(Box::pin(batch.finish(&git, &ctx, cancel.clone())).await,
            Err(e) if e.code == ErrorCode::StaleContext as i32));
        let (_, stopped) = watch::channel(true);
        let q = query(&inventory, &["both"]);
        assert!(matches!(Box::pin(Batch::collect(&git, &ctx, &inventory, &q, Instant::now(), stopped)).await,
            Err(e) if e.code == ErrorCode::Canceled as i32));
        assert_eq!(fs::read(dir.join(".git/index")).unwrap(), index);
    }
}
