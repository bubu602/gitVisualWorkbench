//! All Git mutations in this test occur in directories allocated by TempDir.
//! No user path or production GitDock write API is involved.
mod support;
use gitdock_core::selection::{Binding, Blob, DisplayKind, EditId, Error, Intent, LineEnding, Side, Snapshot};
use std::{io::Write, path::Path, process::{Command, Output, Stdio}};

fn text(bytes: &[u8]) -> Blob { Blob::Regular { mode: 0o100644, bytes: bytes.to_vec() } }
fn binding(intent: Intent, path: &str) -> Binding {
    Binding { repository: "test-only".into(), snapshot: "snapshot-1".into(), generation: 1,
        path_key: path.as_bytes().to_vec(), intent }
}
fn run(cwd: &Path, args: &[&str], input: Option<&[u8]>) -> Output {
    let mut command = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") { command.env_remove(key); }
    }
    command.current_dir(cwd).env("LC_ALL", "C").env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
        .env("GIT_OPTIONAL_LOCKS", "0").env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ALLOW_PROTOCOL", "")
        .args(["--no-pager", "-c", "core.autocrlf=false", "-c", "core.safecrlf=false",
            "-c", "core.quotePath=true", "-c", "core.fsmonitor=false",
            "-c", "maintenance.auto=false", "-c", "gc.auto=0",
            "-c", "diff.algorithm=myers", "-c", "diff.indentHeuristic=false"])
        .args(args).stdout(Stdio::piped()).stderr(Stdio::piped())
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
    let mut child = command.spawn().expect("git fixture spawn");
    if let Some(bytes) = input { child.stdin.take().unwrap().write_all(bytes).unwrap(); }
    child.wait_with_output().expect("git fixture result")
}
fn git(cwd: &Path, args: &[&str], input: Option<&[u8]>) -> Vec<u8> {
    let output = run(cwd, args, input);
    assert!(output.status.success(), "fixture git command {:?}: {}", args, String::from_utf8_lossy(&output.stderr));
    output.stdout
}
fn bytes(blob: &Blob) -> &[u8] {
    match blob { Blob::Missing => &[], Blob::Regular { bytes, .. } => bytes }
}
fn set_path(root: &Path, path: &str, blob: &Blob) {
    let p = root.join(path);
    match blob {
        Blob::Missing => if p.exists() { std::fs::remove_file(p).unwrap(); },
        Blob::Regular { bytes, .. } => std::fs::write(p, bytes).unwrap(),
    }
}
fn diff(root: &Path, old: &Blob, new: &Blob) -> Vec<u8> {
    std::fs::write(root.join("old"), bytes(old)).unwrap();
    std::fs::write(root.join("new"), bytes(new)).unwrap();
    let result = run(root, &["diff", "--no-index", "--no-ext-diff", "--no-textconv",
        "--no-color", "--unified=0", "--src-prefix=a/", "--dst-prefix=b/", "--", "old", "new"], None);
    assert_eq!(result.status.code(), Some(1), "{:?}", String::from_utf8_lossy(&result.stderr));
    result.stdout
}
fn init(root: &Path, format: &str, path: &str, old: &Blob) {
    std::fs::create_dir(root).unwrap();
    git(root, &["init", "-q", "-b", "main", &format!("--object-format={format}")], None);
    set_path(root, path, old);
    if *old != Blob::Missing { git(root, &["add", "--", path], None); }
}
fn check_case(old: Blob, new: Blob, expected: Blob, intent: Intent,
    selected: impl Fn(EditId) -> bool, format: &str, path: &str) {
    let temp = support::TempDir::new().unwrap();
    let source = temp.path().join("source");
    std::fs::create_dir(&source).unwrap();
    let comparison = diff(&source, &old, &new);
    let binding = binding(intent, path);
    let snapshot = Snapshot::parse(binding.clone(), old.clone(), new.clone(), &comparison).unwrap();
    let ids: Vec<_> = snapshot.edit_ids().filter(|id| selected(*id)).collect();
    let plan = snapshot.plan(&binding, &old, &new, &ids).unwrap();
    assert_eq!(plan.result, expected);
    assert_eq!(plan.binding, binding);

    // Build a regular Git patch from the computed bytes in a DISPOSABLE repo.
    // The future write transaction is not implemented by this test.
    let generate = temp.path().join("generate");
    let verify = temp.path().join("verify");
    init(&generate, format, path, &old);
    init(&verify, format, path, &old);
    set_path(&generate, path, &expected);
    if old == Blob::Missing { git(&generate, &["add", "-N", "--", path], None); }
    // Unstage must never modify the worktree; use distinct bytes in that case.
    let worktree = if intent == Intent::Unstage { text(b"independent worktree\n") } else { new.clone() };
    set_path(&verify, path, &worktree);
    let patch = git(&generate, &["diff", "--no-ext-diff", "--no-textconv", "--no-color",
        "--full-index", "--", path], None);
    assert!(!patch.is_empty());
    let index_path = verify.join(".git").join("index");
    let before_index = std::fs::read(&index_path).ok();
    git(&verify, &["apply", "--cached", "--check"], Some(&patch));
    assert_eq!(std::fs::read(&index_path).ok(), before_index);
    git(&verify, &["apply", "--cached"], Some(&patch));
    if expected == Blob::Missing {
        assert!(git(&verify, &["ls-files", "-z", "--", path], None).is_empty());
    } else {
        assert_eq!(git(&verify, &["show", &format!(":{path}")], None), bytes(&expected));
    }
    if worktree == Blob::Missing { assert!(!verify.join(path).exists()); }
    else { assert_eq!(std::fs::read(verify.join(path)).unwrap(), bytes(&worktree)); }
}
#[test]
fn real_git_index_verifies_unborn_crlf_eof_deletion_and_unstage() {
    check_case(Blob::Missing, text(b"a\nb\nc\nd\ne\nf\ng\n"), text(b"a\nb\nc\nd\ne\n"),
        Intent::Stage, |id| id.side == Side::Add && id.ordinal < 5, "sha1", "中文 space.txt");
    check_case(text(b"a\r\nb\r\nc\r\n"), text(b"a\r\nB\r\nc\r\nD\r\n"),
        text(b"a\r\nB\r\nc\r\n"), Intent::Stage, |id| id.hunk == 0, "sha1", "中文 space.txt");
    check_case(text(b"old\nkeep\nlast"), text(b"new\nkeep\nlast+"),
        text(b"new\nkeep\nlast"), Intent::Stage, |id| id.hunk == 0, "sha256", "中文 space.txt");
    check_case(text(b"a\nb\nc\n"), text(b"a\nc\n"), text(b"a\nc\n"),
        Intent::Stage, |_| true, "sha1", "中文 space.txt");
    check_case(text(b"a\nb\n"), Blob::Missing, Blob::Missing,
        Intent::Stage, |_| true, "sha256", "中文 space.txt");
    check_case(text(b"staged\nkeep\nnew\n"), text(b"head\nkeep\n"),
        text(b"head\nkeep\nnew\n"), Intent::Unstage, |id| id.hunk == 0, "sha1", "中文 space.txt");
    check_case(text(b"a\nb\n"), Blob::Missing, text(b"b\n"),
        Intent::Stage, |id| id.ordinal == 0, "sha1", "中文 space.txt");
    #[cfg(unix)]
    check_case(text(b"a\n"), text(b"b\n"), text(b"b\n"),
        Intent::Stage, |_| true, "sha1", "line\nbreak\tfile.txt");
}

#[test]
fn refuses_stale_binding_bytes_invalid_ids_and_unsafe_eof() {
    let temp = support::TempDir::new().unwrap();
    let old = text(b"old");
    let new = text(b"new");
    let bind = binding(Intent::Stage, "file");
    let patch = diff(temp.path(), &old, &new);
    let snap = Snapshot::parse(bind.clone(), old.clone(), new.clone(), &patch).unwrap();
    let all: Vec<_> = snap.edit_ids().collect();
    let add = all.iter().copied().find(|id| id.side == Side::Add).unwrap();
    assert_eq!(snap.plan(&bind, &old, &new, &[add]), Err(Error::Unsupported));
    assert_eq!(snap.plan(&bind, &old, &new, &[add, add]), Err(Error::InvalidSelection));
    assert_eq!(snap.plan(&bind, &old, &new, &[EditId { ordinal: 900, ..add }]), Err(Error::InvalidSelection));
    assert_eq!(snap.plan(&bind, &old, &new, &[]), Err(Error::InvalidSelection));
    assert_eq!(snap.plan(&bind, &old, &text(b"changed"), &all), Err(Error::Stale));
    assert_eq!(snap.plan(&bind, &text(b"changed"), &new, &all), Err(Error::Stale));
    let mut other = bind.clone(); other.generation += 1;
    assert_eq!(snap.plan(&other, &old, &new, &all), Err(Error::Stale));
    other = bind.clone(); other.path_key = b"other".to_vec();
    assert_eq!(snap.plan(&other, &old, &new, &all), Err(Error::Stale));
    other = bind.clone(); other.intent = Intent::Unstage;
    assert_eq!(snap.plan(&other, &old, &new, &all), Err(Error::Stale));
    assert_eq!(snap.plan(&bind, &old, &new, &all).unwrap().result, new);
}

#[test]
fn rejects_binary_big_modes_unknown_diff_and_mismatched_context() {
    let bind = binding(Intent::Stage, "file");
    let old = text(b"a\nkeep\nold\n");
    let new = text(b"a\nkeep\nnew\n");
    let temp = support::TempDir::new().unwrap();
    let patch = diff(temp.path(), &old, &new);
    let parse = |a: Blob, b: Blob, patch: &[u8]| Snapshot::parse(bind.clone(), a, b, patch).unwrap_err();
    assert_eq!(parse(text(b"a\0"), new.clone(), &patch), Error::Unsupported);
    assert_eq!(parse(text(&vec![b'x'; 4 * 1024 * 1024 + 1]), new.clone(), &patch), Error::Limit);
    assert_eq!(parse(text(&vec![b'x'; 64 * 1024 + 1]), new.clone(), &patch), Error::Limit);
    assert_eq!(parse(text(&b"x\n".repeat(100_001)), new.clone(), &patch), Error::Limit);
    assert_eq!(parse(old.clone(), Blob::Regular { mode: 0o100755, bytes: bytes(&new).to_vec() }, &patch), Error::Unsupported);
    assert_eq!(parse(old.clone(), Blob::Regular { mode: 0o120000, bytes: bytes(&new).to_vec() }, &patch), Error::Unsupported);
    assert_eq!(parse(Blob::Missing, text(b""), &[]), Error::Unsupported);
    assert_eq!(parse(old.clone(), new.clone(), &vec![b'x'; 512 * 1024 + 1]), Error::Limit);
    assert_eq!(parse(text(b"changed\nkeep\nold\n"), new.clone(), &patch), Error::InvalidDiff);
    assert_eq!(parse(old.clone(), text(b"a\nkeep\nelse\n"), &patch), Error::InvalidDiff);
    assert_eq!(parse(old.clone(), new.clone(), &patch[..patch.len() - 1]), Error::InvalidDiff);
    let mut unknown = patch.clone(); unknown.extend_from_slice(b"unrecognized\n");
    assert_eq!(parse(old.clone(), new.clone(), &unknown), Error::InvalidDiff);
    let mut bad_range = patch.clone();
    let at = bad_range.windows(5).position(|w| w == b"@@ -3").unwrap();
    bad_range[at + 4] = b'9';
    assert_eq!(parse(old, new, &bad_range), Error::InvalidDiff);
}


#[test]
fn paged_preview_keeps_raw_ids_line_numbers_endings_and_masking() {
    let temp=support::TempDir::new().unwrap();
    let old=text(b"alpha \t\r\nkeep\npassword=fixture-before\r\nkeep2\nlast");
    let new=text(b"alpha\r\nkeep\npassword=fixture-after\r\nkeep2\nlast+");
    let bind=binding(Intent::Stage,"secret-path-fixture.txt");
    let patch=diff(temp.path(),&old,&new);
    let snapshot=Snapshot::parse(bind.clone(),old.clone(),new.clone(),&patch).unwrap();
    let ids:Vec<_>=snapshot.edit_ids().collect();
    let mut offset=0;
    let mut rows=Vec::new();
    while offset<ids.len() {
        let page=snapshot.preview(&bind,offset,1).unwrap();
        assert_eq!(page.binding,bind);
        assert_eq!(page.total_edits,ids.len());
        assert_eq!(page.offset,offset);
        assert_eq!(page.lines.len(),1);
        assert_eq!(page.next_offset,offset+1);
        rows.extend(page.lines);
        offset+=1;
    }
    assert_eq!(rows.iter().map(|r|r.id).collect::<Vec<_>>(),ids);
    assert_eq!(rows.len(),6);
    let all=snapshot.preview(&bind,0,200).unwrap();
    assert_eq!(all.lines,rows);
    assert!(snapshot.preview(&bind,ids.len(),1).unwrap().lines.is_empty());
    assert_eq!(snapshot.preview(&bind,0,201),Err(Error::Limit));
    let mut stale=bind.clone();stale.generation+=1;
    assert_eq!(snapshot.preview(&stale,0,1),Err(Error::Stale));
    for row in &rows[..2] {
        assert_eq!(row.source_line,1);
        assert_eq!(row.ending,LineEnding::CrLf);
        assert!(row.whitespace_only_hunk);
        assert_eq!(row.kind,DisplayKind::Text);
    }
    assert_eq!(rows[0].display_text.as_deref(),Some("alpha \\t"));
    assert!(rows[0].escaped_controls);
    for row in &rows[2..4] {
        assert_eq!(row.source_line,3);
        assert_eq!(row.kind,DisplayKind::Masked);
        assert!(row.display_text.is_none());
        assert!(!row.whitespace_only_hunk);
    }
    for row in &rows[4..] {
        assert_eq!(row.source_line,5);
        assert_eq!(row.ending,LineEnding::NoFinalNewline);
    }
    // A filtered view does not renumber or modify the underlying edit IDs.
    let visible:Vec<_>=rows.iter().filter(|r|!r.whitespace_only_hunk).map(|r|r.id).collect();
    assert_eq!(visible,ids[2..]);
    let plan=snapshot.plan(&bind,&old,&new,&ids).unwrap();
    assert_eq!(plan.result,new);
    let logged=format!("{snapshot:?} {plan:?} {all:?}");
    assert!(!logged.contains("fixture-before"));
    assert!(!logged.contains("fixture-after"));
    assert!(!logged.contains("secret-path-fixture"));
    assert!(!logged.contains("last+"));
}

#[test]
fn preview_masks_private_key_context_and_degrades_non_utf8_and_long_lines() {
    let temp=support::TempDir::new().unwrap();
    let bind=binding(Intent::Unstage,"fixture");
    let old=text(b"-----BEGIN PRIVATE KEY-----\nabcde\n-----END PRIVATE KEY-----\n");
    let new=text(b"-----BEGIN PRIVATE KEY-----\nchanged\n-----END PRIVATE KEY-----\n");
    let snapshot=Snapshot::parse(bind.clone(),old.clone(),new.clone(),&diff(temp.path(),&old,&new)).unwrap();
    assert!(snapshot.preview(&bind,0,10).unwrap().lines.iter().all(|r|r.kind==DisplayKind::Masked&&r.display_text.is_none()));
    let old=text(b"old\xff\nunchanged\n");
    let mut data=b"new\xff\nunchanged\n".to_vec();
    data.extend_from_slice(&vec![b'x';300]);data.push(b'\n');
    let new=text(&data);
    let snapshot=Snapshot::parse(bind.clone(),old.clone(),new.clone(),&diff(temp.path(),&old,&new)).unwrap();
    let rows=snapshot.preview(&bind,0,10).unwrap().lines;
    assert_eq!(rows.iter().filter(|r|r.kind==DisplayKind::NonUtf8&&r.display_text.is_none()).count(),2);
    let long=rows.iter().find(|r|r.truncated).unwrap();
    assert_eq!(long.display_text.as_ref().unwrap().chars().count(),240);
    let ids:Vec<_>=snapshot.edit_ids().collect();
    assert_eq!(snapshot.plan(&bind,&old,&new,&ids).unwrap().result,new);
}

#[test]
fn commit_preview_intent_never_produces_write_plan() {
    let temp=support::TempDir::new().unwrap();
    let old=text(b"old\n");let new=text(b"new\n");
    let bind=binding(Intent::ReadOnly,"fixture");
    let patch=diff(temp.path(),&old,&new);
    let snapshot=Snapshot::parse(bind.clone(),old.clone(),new.clone(),&patch).unwrap();
    let ids:Vec<_>=snapshot.edit_ids().collect();
    assert_eq!(snapshot.preview(&bind,0,200).unwrap().total_edits,2);
    assert_eq!(snapshot.plan(&bind,&old,&new,&ids),Err(Error::Unsupported));
}
