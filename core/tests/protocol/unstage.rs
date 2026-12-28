//! Exercise the actual private-pipe endpoint. Only a separate disposable
//! repository installs the independently checked partial result.
use super::*;
use super::{open_workspace as open, workspace_fixture as init};
use gitdock_core::pb::{unstage_edit::Side, FilePreview, FilePreviewLine, PreviewLineKind,
    StagedList, StagedPreviewQuery, UnstageDraft, UnstageDraftQuery, UnstageEdit, UnstageRecheckQuery};

fn query(list: &StagedList, path: &str, limit: u32) -> StagedPreviewQuery {
    StagedPreviewQuery {
        tree_id: list.tree_id.clone(), staged_snapshot_id: list.snapshot_id.clone(),
        path_key: path.as_bytes().to_vec(), limit, ..Default::default()
    }
}

fn page(c: &mut Client, q: &StagedPreviewQuery) -> FilePreview {
    let reply = c.call(Action::UnstagePreview(q.clone()));
    let Reply::UnstagePreview(preview) = reply else { panic!("reverse preview: {reply:?}") };
    assert_eq!(preview.staged_snapshot_id, q.staged_snapshot_id);
    let p = preview.page.unwrap();
    assert_eq!(p.tree_id, q.tree_id);
    assert_eq!(p.change.as_ref().unwrap().path_key, q.path_key);
    assert!(!p.cached_page && p.base_oid.is_empty());
    assert_eq!(p.offset, q.offset);
    p
}

fn draft(q: &StagedPreviewQuery, p: &FilePreview, lines: &[FilePreviewLine]) -> UnstageDraftQuery {
    UnstageDraftQuery {
        tree_id: q.tree_id.clone(), staged_snapshot_id: q.staged_snapshot_id.clone(),
        path_key: q.path_key.clone(), snapshot_id: p.snapshot_id.clone(),
        selected: lines.iter().map(|line| UnstageEdit {
            hunk: line.hunk, ordinal: line.ordinal,
            side: if line.added { Side::RestoreHead } else { Side::RemoveIndex } as i32,
        }).collect(),
    }
}

fn verify(c: &mut Client, q: &UnstageDraftQuery) -> UnstageDraft {
    let reply = c.call(Action::UnstageDraft(q.clone()));
    let Reply::UnstageDraft(d) = reply else { panic!("draft: {reply:?}") };
    assert_eq!(d.selection.as_ref(), Some(q));
    d
}

fn reject(c: &mut Client, q: UnstageDraftQuery, code: ErrorCode) {
    let reply = c.call(Action::UnstageDraft(q));
    assert!(matches!(reply, Reply::Failure(f) if f.code == code as i32));
}

#[test]
fn partial_unstage_across_pages_matches_disposable_index_without_touching_dirty_bytes() {
    let name = "中文 [literal] space.txt";
    let head = b"head\r\nkeep\nlast";
    let index = b"staged\r\nkeep\npassword=fixture\nlast changed";
    let expected = b"head\r\nkeep\npassword=fixture\nlast changed";
    let live = b"private live bytes\n";
    for format in ["sha1", "sha256"] {
        let source = init(format);
        let rehearsal = init(format);
        for dir in [source.path(), rehearsal.path()] {
            std::fs::write(dir.join(name), head).unwrap();
            git(dir, &["add", "--", "."]);
            git(dir, &["commit", "-qm", "head"]);
            std::fs::write(dir.join(name), index).unwrap();
            git(dir, &["add", "--", "."]);
            std::fs::write(dir.join(name), live).unwrap();
        }
        let dir = source.path();
        std::fs::write(dir.join(".gitattributes"), b"* filter=fixture\n").unwrap();
        git(dir, &["config", "filter.fixture.clean", "echo unexpected > filter-ran"]);
        let before = snapshot(dir);
        let cache = TempDir::new().unwrap();
        let (mut c, list) = open(dir, cache.path());
        let q = query(&list, name, 1);
        let Reply::StagedPreview(fwd) = c.call(Action::StagedPreview(q.clone())) else { panic!() };
        let forward = fwd.page.unwrap();
        let first = page(&mut c, &q);
        assert_eq!(first.oid, list.head_oid);
        assert_ne!(first.snapshot_id, forward.snapshot_id);
        assert_eq!(first.change.as_ref().unwrap().old_oid, list.files[0].new_oid);
        assert_eq!(first.change.as_ref().unwrap().new_oid, list.files[0].old_oid);
        assert_eq!(first.lines[0].display_text, "staged");
        assert!(!first.lines[0].added);
        let mut unseen = draft(&q, &first, &first.lines);
        unseen.selected[0].side = Side::RestoreHead as i32;
        reject(&mut c, unseen, ErrorCode::InvalidRequest);
        let tail = page(&mut c, &StagedPreviewQuery {
            offset: first.next_offset, limit: 200, snapshot_id: first.snapshot_id.clone(), ..q.clone()
        });
        assert_eq!(tail.snapshot_id, first.snapshot_id);
        assert!(tail.lines[0].added && tail.lines[0].display_text == "head");
        assert!(tail.lines.iter().any(|l| l.kind == PreviewLineKind::PreviewMasked as i32 &&
            l.display_text.is_empty()));
        let lines = [first.lines.as_slice(), tail.lines.as_slice()].concat();
        let choose = draft(&q, &first, &lines[..2]);
        let d = verify(&mut c, &choose);
        assert_eq!((d.result_mode, d.result_bytes, d.result_lines), (0o100644, expected.len() as u32, 4));
        let all = verify(&mut c, &draft(&q, &first, &lines));
        assert_eq!(all.result_oid, list.files[0].old_oid);
        assert_unchanged(&before, dir);
        assert!(!dir.join("filter-ran").exists());

        // Materialize ONLY the known expected bytes in a different TempDir.
        // The returned OID must identify those bytes in this object format.
        let other = rehearsal.path();
        std::fs::write(other.join("expected"), expected).unwrap();
        let actual = git(other, &["hash-object", "-w", "--no-filters", "expected"]);
        assert_eq!(String::from_utf8(actual).unwrap().trim(), d.result_oid);
        let tip = oid(other);
        git(other, &["update-index", "--cacheinfo", "100644", &d.result_oid, name]);
        assert_eq!(git(other, &["show", &format!(":{name}")]), expected);
        assert_eq!(oid(other), tip);
        assert_eq!(std::fs::read(other.join(name)).unwrap(), live);

        let lock = dir.join(".git/index.lock");
        std::fs::write(&lock, b"external").unwrap();
        reject(&mut c, choose.clone(), ErrorCode::Busy);
        assert_eq!(std::fs::read(&lock).unwrap(), b"external");
        std::fs::remove_file(lock).unwrap();
        reject(&mut c, choose, ErrorCode::StaleContext);
        assert_unchanged(&before, dir);
        c.close_cleanly();
        assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0);
    }
}

#[test]
fn busy_index_preserves_only_a_recheckable_comparison_and_never_replays_the_draft() {
    let source = init("sha1");
    let dir = source.path();
    std::fs::write(dir.join("a"), b"head\nkeep\n").unwrap();
    git(dir, &["add", "a"]);
    git(dir, &["commit", "-qm", "initial"]);
    std::fs::write(dir.join("a"), b"index\nkeep\n").unwrap();
    git(dir, &["add", "a"]);
    std::fs::write(dir.join("a"), b"untouched worktree\n").unwrap();
    let before = snapshot(dir);
    let cache = TempDir::new().unwrap();
    let (mut c, list) = open(dir, cache.path());
    let q = query(&list, "a", 1);
    let first = page(&mut c, &q);
    assert_eq!((first.next_offset, first.total_edits), (1, 2));
    let mut more = StagedPreviewQuery {
        snapshot_id: first.snapshot_id.clone(), offset: first.next_offset, ..q.clone()
    };
    let mut recheck = UnstageRecheckQuery {
        tree_id: q.tree_id.clone(), staged_snapshot_id: q.staged_snapshot_id.clone(),
        path_key: q.path_key.clone(), previous_snapshot_id: first.snapshot_id.clone(),
        shown: first.next_offset, total: first.total_edits,
    };
    let lock = dir.join(".git/index.lock");
    std::fs::write(&lock, b"another writer").unwrap();
    for action in [Action::UnstagePreview(more.clone()), Action::UnstageRecheck(recheck.clone())] {
        assert!(matches!(c.call(action), Reply::Failure(f) if f.code == ErrorCode::Busy as i32));
        assert_eq!(std::fs::read(&lock).unwrap(), b"another writer");
    }
    std::fs::remove_file(&lock).unwrap();
    let Reply::UnstageRechecked(rebound) = c.call(Action::UnstageRecheck(recheck.clone()))
        else { panic!("expected rechecked cursor") };
    assert_eq!(rebound.previous.as_ref(), Some(&recheck));
    assert_ne!(rebound.snapshot_id, first.snapshot_id);
    more.snapshot_id = rebound.snapshot_id;
    let tail = page(&mut c, &more);
    assert_eq!(tail.snapshot_id, more.snapshot_id);
    assert_eq!(tail.lines[0].display_text, "head");
    let both = [first.lines.as_slice(), tail.lines.as_slice()].concat();
    let selected = draft(&q, &tail, &both);
    assert_eq!(verify(&mut c, &selected).result_oid, list.files[0].old_oid);
    assert_unchanged(&before, dir);

    // A busy draft can recover too, but even an unrelated index change makes
    // the original comparison ineligible. A failed recheck retires it.
    recheck.shown = tail.next_offset;
    recheck.previous_snapshot_id = tail.snapshot_id;
    std::fs::write(&lock, b"another writer").unwrap();
    reject(&mut c, selected.clone(), ErrorCode::Busy);
    assert_eq!(std::fs::read(&lock).unwrap(), b"another writer");
    std::fs::remove_file(&lock).unwrap();
    std::fs::write(dir.join("b"), b"unrelated\n").unwrap();
    git(dir, &["add", "b"]);
    let changed = snapshot(dir);
    assert!(matches!(c.call(Action::UnstageRecheck(recheck)),
        Reply::Failure(f) if f.code == ErrorCode::StaleContext as i32));
    reject(&mut c, selected, ErrorCode::StaleContext);
    assert_unchanged(&changed, dir);
    c.close_cleanly();
    assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0);
}

#[test]
fn unstage_rejects_wrong_direction_cursor_selection_and_changed_index() {
    let source = init("sha1");
    let dir = source.path();
    std::fs::write(dir.join("a"), b"a\nb\nc\n").unwrap();
    std::fs::write(dir.join("b"), b"a\nb\nc\n").unwrap();
    git(dir, &["add", "--", "."]);
    let cache = TempDir::new().unwrap();
    let (mut c, list) = open(dir, cache.path());
    let q = query(&list, "a", 200);
    let Reply::StagedPreview(fwd) = c.call(Action::StagedPreview(q.clone())) else { panic!() };
    let forward = fwd.page.unwrap();
    let p = page(&mut c, &q);
    assert!(p.oid.is_empty() && p.lines.iter().all(|l| !l.added));
    assert_eq!(p.change.as_ref().unwrap().kind(), StagedChangeKind::StagedDeleted);
    let valid = draft(&q, &p, &p.lines[..1]);
    let before = snapshot(dir);
    let mut bad = valid.clone();
    bad.selected.clear();
    reject(&mut c, bad, ErrorCode::InvalidRequest);
    let mut bad = valid.clone();
    bad.selected.push(bad.selected[0]);
    reject(&mut c, bad, ErrorCode::InvalidRequest);
    for (hunk, side, ordinal) in [(0, 0, 0), (0, 99, 0), (10, 1, 0), (0, 1, 3)] {
        let mut bad = valid.clone();
        bad.selected[0] = UnstageEdit { hunk, side, ordinal };
        reject(&mut c, bad, ErrorCode::InvalidRequest);
    }
    let partial = verify(&mut c, &valid);
    assert_eq!((partial.result_bytes, partial.result_lines), (4, 2));
    let missing = verify(&mut c, &draft(&q, &p, &p.lines));
    assert!(missing.result_oid.is_empty() && missing.result_mode == 0 && missing.result_bytes == 0);
    reject(&mut c, draft(&q, &forward, &forward.lines), ErrorCode::StaleContext);
    let replacement = page(&mut c, &q);
    assert_ne!(replacement.snapshot_id, p.snapshot_id);
    reject(&mut c, valid.clone(), ErrorCode::StaleContext);
    let p = page(&mut c, &q);
    let mut other = draft(&q, &p, &p.lines);
    other.path_key = b"b".to_vec();
    reject(&mut c, other, ErrorCode::StaleContext);
    let p = page(&mut c, &q);
    assert_unchanged(&before, dir);
    std::fs::write(dir.join("b"), b"index changed elsewhere\n").unwrap();
    git(dir, &["add", "--", "b"]);
    let changed = snapshot(dir);
    reject(&mut c, draft(&q, &p, &p.lines), ErrorCode::StaleContext);
    assert_unchanged(&changed, dir);
    c.close_cleanly();
    assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0);
}

#[test]
fn unstage_handles_empty_blob_eof_deletions_and_attributes_on_either_layer() {
    let source = init("sha256");
    let dir = source.path();
    for name in ["a", "deleted", "head-attr", "index-attr", "binary"] {
        std::fs::write(dir.join(name), b"head").unwrap();
    }
    std::fs::write(dir.join(".gitattributes"), b"head-attr -diff\n").unwrap();
    git(dir, &["add", "--", "."]);
    git(dir, &["commit", "-qm", "base"]);
    std::fs::remove_file(dir.join("deleted")).unwrap();
    for name in ["a", "head-attr", "index-attr"] {
        std::fs::write(dir.join(name), b"staged").unwrap();
    }
    std::fs::write(dir.join(".gitattributes"), b"index-attr text\n").unwrap();
    std::fs::write(dir.join("binary"), b"\0").unwrap();
    git(dir, &["add", "--", "."]);
    let before = snapshot(dir);
    let cache = TempDir::new().unwrap();
    let (mut c, list) = open(dir, cache.path());
    let q = query(&list, "a", 200);
    let p = page(&mut c, &q);
    reject(&mut c, draft(&q, &p, &p.lines[1..]), ErrorCode::InvalidRequest);
    let empty = verify(&mut c, &draft(&q, &p, &p.lines[..1]));
    assert_eq!((empty.result_mode, empty.result_bytes, empty.result_lines), (0o100644, 0, 0));
    assert_eq!(empty.result_oid.len(), 64);
    let q = query(&list, "deleted", 200);
    let p = page(&mut c, &q);
    assert_eq!(p.change.as_ref().unwrap().kind(), StagedChangeKind::StagedAdded);
    assert!(p.lines[0].added);
    assert_eq!(verify(&mut c, &draft(&q, &p, &p.lines)).result_oid, p.change.unwrap().new_oid);
    for path in ["head-attr", "index-attr", "binary"] {
        let q = query(&list, path, 200);
        let p = page(&mut c, &q);
        assert!(p.metadata_only && p.lines.is_empty() && !p.notice.is_empty());
        reject(&mut c, draft(&q, &p, &[]), ErrorCode::StaleContext);
    }
    assert_unchanged(&before, dir);
    c.close_cleanly();
    assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0);
}

#[test]
fn unstage_retires_cursor_after_skipped_page_navigation_cancellation_and_head_change() {
    let source = init("sha1");
    let dir = source.path();
    git(dir, &["commit", "--allow-empty", "-qm", "base"]);
    std::fs::write(dir.join("file"), b"line\n".repeat(205)).unwrap();
    git(dir, &["add", "--", "."]);
    let cache = TempDir::new().unwrap();
    let (mut c, list) = open(dir, cache.path());
    let before = snapshot(dir);
    let q = query(&list, "file", 200);
    let p = page(&mut c, &q);
    assert_eq!((p.next_offset, p.total_edits), (200, 205));
    let skipped = StagedPreviewQuery { offset: 201, snapshot_id: p.snapshot_id.clone(), ..q.clone() };
    assert!(matches!(c.call(Action::UnstagePreview(skipped)),
        Reply::Failure(f) if f.code == ErrorCode::StaleContext as i32));
    reject(&mut c, draft(&q, &p, &p.lines), ErrorCode::StaleContext);

    let p = page(&mut c, &q);
    assert!(matches!(c.call(Action::StagedPreview(q.clone())), Reply::StagedPreview(_)));
    reject(&mut c, draft(&q, &p, &p.lines), ErrorCode::StaleContext);
    let p = page(&mut c, &q);
    let tail = page(&mut c, &StagedPreviewQuery {
        offset: 200, snapshot_id: p.snapshot_id.clone(), ..q.clone()
    });
    assert_eq!(tail.lines[0].ordinal, 200);
    let edits = [p.lines[0].clone(), tail.lines[4].clone()];
    let selected = draft(&q, &p, &edits);
    assert_eq!(verify(&mut c, &selected).result_lines, 203);
    let target = c.send(Action::UnstageDraft(selected.clone()));
    c.send(Action::Cancel(Cancel { target_request_id: target }));
    let replies = [c.receive(), c.receive()];
    if replies.iter().any(|r| matches!(&r.result, Some(Reply::Cancel(a)) if a.accepted)) {
        assert!(replies.iter().any(|r| r.request_id == target &&
            matches!(&r.result, Some(Reply::Failure(f)) if f.code == ErrorCode::Canceled as i32)));
        reject(&mut c, selected, ErrorCode::StaleContext);
    } else {
        assert!(replies.iter().any(|r| r.request_id == target && matches!(&r.result, Some(Reply::UnstageDraft(_)))));
    }
    assert_unchanged(&before, dir);
    let p = page(&mut c, &q);
    git(dir, &["commit", "-qm", "external change"]);
    let changed = snapshot(dir);
    reject(&mut c, draft(&q, &p, &p.lines), ErrorCode::StaleContext);
    c.close_cleanly();
    assert_unchanged(&changed, dir);
    assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(), 0);
}
