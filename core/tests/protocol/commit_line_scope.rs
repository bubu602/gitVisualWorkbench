use super::*;
use gitdock_core::pb::{CommitBlameQuery, CommitLineScopeQuery};

#[test]
fn commit_line_scope_gd061_gd062_actual_binary_empty_range_and_missing_object_both_formats() {
    for format in ["sha1", "sha256"] {
        let repo_dir = workspace_fixture(format);
        let p = repo_dir.path();
        let text = b"first\r\nsecond\nthird";
        let binary = b"raw\0bytes";
        let limited = vec![b'x'; 128 * 1024 + 1];
        for (path, bytes) in [("text.txt", text.as_slice()), ("binary.bin", binary.as_slice()), ("empty.txt", b"".as_slice()),
            ("large.txt", limited.as_slice()), ("absent-object.txt", b"unavailable fixture only".as_slice())] {
            std::fs::write(p.join(path), bytes).unwrap();
        }
        git(p, &["add", "--", "."]);
        git(p, &["commit", "-qm", "line scope base"]);
        let tip = oid(p);
        let object = |path: &str| -> String { String::from_utf8(git(p, &["rev-parse", &format!("{tip}:{path}")])).unwrap().trim().to_owned() };
        let a = object("text.txt");
        let b = object("binary.bin");
        let empty = object("empty.txt");
        let large = object("large.txt");
        let lost = object("absent-object.txt");
        // Actual missing committed blob is not a missing path or binary.
        // Fixture actor removes only its own unique loose object before
        // opening; product is never authorized to fetch or fill it.
        support::remove_fixture_loose(&repo_dir,&lost).unwrap();
        std::fs::write(p.join("text.txt"), b"index different").unwrap();
        git(p, &["add", "--", "text.txt"]);
        std::fs::write(p.join("text.txt"), b"live different\nextra\nextra\nextra\n").unwrap();
        let before = snapshot(p);
        let mut c = Client::new(); c.hello();
        let Reply::Repository(repo) = c.open(p, true) else { panic!("actual open") };
        let q = |path: &str, object: &str| CommitLineScopeQuery {
            tree_id: repo.tree_id.clone(), oid: tip.clone(), path_key: path.as_bytes().to_vec(), expected_blob_oid: object.into()
        };
        for (path, id, status, size, lines, verified) in [
            ("text.txt", a.as_str(), "text", text.len() as u64, 3, true),
            ("binary.bin", b.as_str(), "binary", binary.len() as u64, 0, true),
            ("empty.txt", empty.as_str(), "empty", 0, 0, true),
            ("large.txt", large.as_str(), "limited", limited.len() as u64, 0, false),
            ("absent-object.txt", lost.as_str(), "missing_object", 0, 0, false),
        ] {
            let expected = q(path, id);
            let reply = c.call(Action::CommitLineScope(expected.clone()));
            let Reply::CommitLineScope(v) = reply else { panic!("{path}: {reply:?}") };
            assert_eq!(v.query.as_ref(), Some(&expected));
            assert_eq!((v.status.as_str(), v.blob_oid.as_str(), v.mode), (status, id, 0o100644));
            assert_eq!((v.byte_size, v.total_lines, v.bytes_verified), (size, lines, verified));
            assert!(v.history_not_shallow);
            assert_eq!(v.display_path, path);
            assert_unchanged(&before, p);
        }
        let Reply::CommitLineScope(missing) = c.call(Action::CommitLineScope(q("not-committed.txt", ""))) else { panic!("actual absent path") };
        assert_eq!(missing.status, "missing_path"); assert!(missing.blob_oid.is_empty()); assert_eq!(missing.mode, 0);
        assert!(matches!(c.call(Action::CommitLineScope(q("text.txt", &b))), Reply::Failure(f) if f.code == ErrorCode::StaleContext as i32));
        let mut wrong = q("text.txt", &a); wrong.tree_id = "stale-tree".into();
        assert!(matches!(c.call(Action::CommitLineScope(wrong)), Reply::Failure(f) if f.code == ErrorCode::StaleContext as i32));
        let query = |path: &str, end| Action::CommitBlame(CommitBlameQuery {
            tree_id: repo.tree_id.clone(), oid: tip.clone(), path_key: path.as_bytes().to_vec(), start_line: 1, end_line: end, ..Default::default()
        });
        // Core remains an independent guard even if IPC client bypasses UI.
        assert!(matches!(c.call(query("text.txt",4)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(query("binary.bin",1)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        let Reply::CommitBlame(blame) = c.call(query("text.txt", 3)) else { panic!("valid actual range") };
        assert_eq!(blame.source_lines.iter().map(|v|v.text.as_str()).collect::<Vec<_>>(),["first","second","third"]);
        assert_eq!(blame.blocks.len(),1);assert_eq!(blame.blocks[0].origin_oid,tip);assert!(blame.blocks[0].previous.is_none());
        assert_unchanged(&before,p); c.close_cleanly();assert_unchanged(&before,p);
    }
}
