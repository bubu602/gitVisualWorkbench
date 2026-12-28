//! Exercise the real inherited pipes with a stock, unregistered Git.
use super::*;
use gitdock_core::pb::{IndexExceptionKind, StagedList, TrackedQuery, WorktreePreviewQuery, WorktreeStatusQuery};
use std::fs;

fn query(list: &StagedList) -> TrackedQuery {
    TrackedQuery {
        tree_id: list.tree_id.clone(), staged_snapshot_id: list.snapshot_id.clone(),
        include_untracked: false, use_repository_ignores: false,
    }
}

#[test]
fn tracked_inventory_is_index_only_and_refuses_unapproved_live_reads() {
    for format in ["sha1", "sha256"] {
        let source = workspace_fixture(format);
        let dir = source.path();
        let name = "中文 [literal].txt";
        for path in [name, "staged.txt", "excluded.txt", "gone.txt"] {
            fs::write(dir.join(path), b"base\n").unwrap();
        }
        git(dir, &["add", "--", "."]);
        git(dir, &["commit", "-qm", "base"]);
        git(dir, &["update-index", "--assume-unchanged", "excluded.txt"]);
        fs::write(dir.join("staged.txt"), b"only index\n").unwrap();
        fs::remove_file(dir.join("gone.txt")).unwrap();
        git(dir, &["add", "--", "staged.txt", "gone.txt"]);
        fs::write(dir.join("staged.txt"), b"private unstaged bytes").unwrap();
        fs::write(dir.join("gone.txt"), b"untracked replacement").unwrap();
        fs::write(dir.join(name), b"live-only change").unwrap();
        fs::write(dir.join("never-listed"), b"private untracked bytes").unwrap();
        fs::write(dir.join(".gitattributes"), b"* filter=fixture\n").unwrap();
        git(dir, &["config", "filter.fixture.clean", "echo unexpected > filter-ran"]);
        let before = snapshot(dir);
        let cache = TempDir::new().unwrap();
        let (mut c, staged) = open_workspace(dir, cache.path());
        let q = query(&staged);
        let reply = c.call(Action::Tracked(q.clone()));
        let Reply::Tracked(list) = reply else { panic!("inventory rejected: {reply:?}") };
        assert_eq!(list.tree_id, q.tree_id);
        assert_eq!(list.staged_snapshot_id, q.staged_snapshot_id);
        assert_eq!(list.files.len(), 2);
        assert_eq!(list.excluded_paths, 1);
        assert_eq!(list.exceptions.len(), 1);
        assert_eq!(list.exceptions[0].path_key, b"excluded.txt");
        assert_eq!(list.exceptions[0].kind(), IndexExceptionKind::IndexAssumeUnchanged);
        assert_eq!(list.status_limit, 0);
        assert!(!list.preview_available && !list.untracked_available && !list.untracked_checked);
        assert!(list.untracked.is_empty());
        assert_eq!(list.files[0].path_key, b"staged.txt");
        assert_eq!(list.files[0].mode, 0o100644);
        assert_eq!(list.files[0].oid, staged.files.iter().find(|f| f.path_key == b"staged.txt").unwrap().new_oid);
        assert_eq!(list.files[1].display_path, name);
        assert_eq!(list.files[1].path_key, name.as_bytes());
        assert_eq!(list.files[1].oid.len(), if format == "sha256" { 64 } else { 40 });

        let page = WorktreePreviewQuery {
            tree_id: q.tree_id.clone(), staged_snapshot_id: q.staged_snapshot_id.clone(),
            path_key: name.as_bytes().to_vec(), inventory_request_id: c.id,
            selection_id: 1, limit: 200, offset: 0,
        };
        let batch = WorktreeStatusQuery {
            tree_id: q.tree_id.clone(), staged_snapshot_id: q.staged_snapshot_id.clone(),
            inventory_request_id: c.id, selection_id: 2,
            path_keys: vec![name.as_bytes().to_vec(), b"staged.txt".to_vec()],
        };
        for action in [Action::WorktreeStatus(batch), Action::WorktreePreview(page.clone()),
            Action::WorktreePreview(WorktreePreviewQuery { path_key: b"never-listed".to_vec(), ..page }),
            Action::Tracked(TrackedQuery { include_untracked: true, use_repository_ignores: true, ..q.clone() }),
            Action::Tracked(TrackedQuery { include_untracked: true, ..q.clone() })] {
            assert!(matches!(c.call(action), Reply::Failure(f) if f.code == ErrorCode::Unsupported as i32));
        }
        assert!(!dir.join("filter-ran").exists());
        assert_unchanged(&before, dir);
        c.close_cleanly();
        assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
    }
}

#[test]
fn inventory_preserves_rename_pairs_and_all_conflict_stages_as_metadata() {
    use IndexExceptionKind::*;
    for format in ["sha1", "sha256"] {
        let source = workspace_fixture(format);
        let dir = source.path();
        for path in ["original name", "conflict", "type", "skip"] {
            fs::write(dir.join(path), format!("base of {path}\n")).unwrap();
        }
        git(dir, &["add", "--", "."]);
        git(dir, &["commit", "-qm", "base"]);
        let head = oid(dir);
        let blob = |key: &str| String::from_utf8(git(dir, &["rev-parse", &format!("HEAD:{key}")]))
            .unwrap().trim().to_owned();
        let ids = [blob("conflict"), blob("type"), blob("skip")];
        git(dir, &["mv", "--", "original name", "新名字"]);
        git(dir, &["update-index", "--skip-worktree", "--", "skip"]);
        git(dir, &["update-index", "--add", "--cacheinfo", &format!("160000,{head},module")]);
        git(dir, &["update-index", "--add", "--cacheinfo", &format!("120000,{},type", ids[0])]);
        fs::write(dir.join("intent"), b"private untracked bytes\n").unwrap();
        git(dir, &["add", "-N", "--", "intent"]);
        git(dir, &["update-index", "--force-remove", "--", "conflict"]);
        let mut update = Command::new(executable());
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") { update.env_remove(key); }
        }
        let mut child = update.current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_ATTR_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
            .args(["update-index", "--index-info"]).stdin(Stdio::piped()).spawn().unwrap();
        let mut input = child.stdin.take().unwrap();
        for (i, id) in ids.iter().enumerate() {
            writeln!(input, "100644 {id} {}\tconflict", i + 1).unwrap();
        }
        drop(input);
        assert!(child.wait().unwrap().success());
        let before = snapshot(dir);
        let cache = TempDir::new().unwrap();
        let (mut c, staged) = open_workspace(dir, cache.path());
        let reply = c.call(Action::Tracked(query(&staged)));
        let Reply::Tracked(list) = reply else { panic!("metadata rejected: {reply:?}") };
        assert_eq!(list.files.len(), 1);
        assert_eq!(list.files[0].path_key, "新名字".as_bytes());
        assert_eq!(list.renames.len(), 1);
        assert_eq!(list.renames[0].old_key, b"original name");
        assert_eq!(list.renames[0].new_key, "新名字".as_bytes());
        assert_eq!(list.excluded_paths, 5);
        assert_eq!(list.exceptions.iter().map(|f| f.kind()).collect::<Vec<_>>(),
            [IndexConflict, IndexIntentToAdd, IndexSubmodule, IndexSkipWorktree, IndexSymlink]);
        let conflict = &list.exceptions[0];
        assert_eq!(conflict.path_key, b"conflict");
        assert_eq!(conflict.stages.len(), 3);
        for (i, entry) in conflict.stages.iter().enumerate() {
            assert_eq!(entry.stage as usize, i + 1);
            assert_eq!(entry.oid, ids[i]);
            assert_eq!(entry.mode, 0o100644);
        }
        assert_eq!(list.exceptions[2].stages[0].oid, head);
        assert!(staged.files.iter().any(|row| row.kind() == StagedChangeKind::StagedUnmerged));
        assert!(staged.files.iter().any(|row| row.kind() == StagedChangeKind::StagedTypeChanged));
        assert!(!list.preview_available && !list.untracked_available && !list.repository_ignores_checked);
        assert_unchanged(&before, dir);
        c.close_cleanly();
        assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
    }
}

#[test]
fn empty_inventory_and_lock_or_changed_index_cannot_be_misreported() {
    let source = workspace_fixture("sha1");
    let dir = source.path();
    let cache = TempDir::new().unwrap();
    fs::write(dir.join("untracked"), b"content").unwrap();
    let (mut c, staged) = open_workspace(dir, cache.path());
    let q = query(&staged);
    let before = snapshot(dir);
    assert!(matches!(c.call(Action::Tracked(q.clone())),
        Reply::Tracked(list) if list.files.is_empty() && !list.untracked_checked));
    assert_unchanged(&before, dir);
    let lock = dir.join(".git/index.lock");
    fs::write(&lock, b"external").unwrap();
    assert!(matches!(c.call(Action::Tracked(q.clone())),
        Reply::Failure(f) if f.code == ErrorCode::Busy as i32));
    assert_eq!(fs::read(&lock).unwrap(), b"external");
    fs::remove_file(lock).unwrap();
    git(dir, &["add", "--", "untracked"]);
    let changed = snapshot(dir);
    for (request, code) in [
        (TrackedQuery { staged_snapshot_id: String::new(), ..q.clone() }, ErrorCode::InvalidRequest),
        (TrackedQuery { use_repository_ignores: true, ..q.clone() }, ErrorCode::InvalidRequest),
        (TrackedQuery { tree_id: "different".into(), ..q.clone() }, ErrorCode::StaleContext),
        (q, ErrorCode::StaleContext),
    ] {
        assert!(matches!(c.call(Action::Tracked(request)), Reply::Failure(f) if f.code == code as i32));
    }
    assert_unchanged(&changed, dir);
    c.close_cleanly();
    assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
}
