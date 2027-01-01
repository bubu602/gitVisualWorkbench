use super::*;
use gitdock_core::pb::{HistoricalChangesQuery, VersionQuery};

#[test]
fn history_fallback_gd066_no_reachable_tag_native_abbreviation_both_formats() {
    for fmt in ["sha1", "sha256"] {
        let d = workspace_fixture(fmt);
        let p = d.path();
        std::fs::write(p.join("tracked.txt"), b"base\n").unwrap();
        git(p, &["add", "--", "tracked.txt"]);
        git(p, &["commit", "-qm", "base"]);
        std::fs::write(p.join("tracked.txt"), b"tip\n").unwrap();
        git(p, &["commit", "-qam", "tip"]);
        let tip = oid(p);
        std::fs::write(p.join("tracked.txt"), b"uncommitted\n").unwrap();
        let mut c = Client::new();c.hello();
        let Reply::Repository(repo) = c.open(p, true) else { panic!("actual open") };
        let q = |annotated_only, force_long| VersionQuery {
            tree_id: repo.tree_id.clone(), oid: tip.clone(), annotated_only, force_long
        };
        let assert_no_tag = |c: &mut Client, annotated_only, force_long| {
            let native = if annotated_only {
                git(p, &["describe", "--long", "--always", "--abbrev=12", &tip])
            } else {
                git(p, &["describe", "--long", "--always", "--abbrev=12", "--tags", &tip])
            };
            let expected = String::from_utf8(native).unwrap().trim().to_owned();
            assert!(expected.len() >= 12 && tip.starts_with(&expected));
            let reply = c.call(Action::VersionDescription(q(annotated_only, force_long)));
            let Reply::VersionDescription(v) = reply else { panic!("actual missing-tag result: {reply:?}") };
            assert_eq!(v.tree_id, repo.tree_id);
            assert_eq!(v.oid, tip);
            assert_eq!(v.abbreviation, expected);
            assert!(v.description.is_empty() && v.tag.is_empty());
            assert_eq!(v.distance, 0);
            assert_eq!((v.annotated_only, v.force_long), (annotated_only, force_long));
        };
        let before = snapshot(p);
        assert!(git(p, &["tag", "--list"]).is_empty());
        for annotated_only in [false, true] {
            for force_long in [false, true] { assert_no_tag(&mut c, annotated_only, force_long); }
        }
        assert_unchanged(&before, p);
        // Real existing tag on an unrelated root is not reachable from the
        // selected tip. The independent fixture actor creates it; the
        // product must continue to return no tag, not distance zero/tag.
        let tree = String::from_utf8(git(p, &["rev-parse", "HEAD^{tree}"])).unwrap().trim().to_owned();
        let unrelated = String::from_utf8(git(p, &["commit-tree", &tree, "-m", "unrelated"])).unwrap().trim().to_owned();
        git(p, &["tag", "-a", "v-unreachable", &unrelated, "-m", "annotated elsewhere"]);
        assert!(!git(p, &["tag", "--list", "v-unreachable"]).is_empty());
        let before = snapshot(p);
        for annotated_only in [false, true] {
            for force_long in [false, true] { assert_no_tag(&mut c, annotated_only, force_long); }
        }
        assert_unchanged(&before, p);
        c.close_cleanly();assert_unchanged(&before, p);
    }
}

// Native actual Git provider configured without the old command, not a
// fake protocol response. The scoped test-only wrapper delegates every
// actual Git argv unchanged except whatchanged (unavailable) and observes
// invocation of the two real compatibility commands. No production wrapper
// or helper launch is exposed; on other platforms the normal query remains
// covered by the real portable protocol and Qt tests.
#[cfg(unix)]
#[test]
fn history_fallback_gd070_unavailable_whatchanged_actual_log_and_diff_tree_both_formats() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    fn shell_quote(s: &str) -> String { format!("'{}'", s.replace('\'', "'\\''")) }
    for fmt in ["sha1", "sha256"] {
        let d = workspace_fixture(fmt);
        let p = d.path();
        std::fs::create_dir(p.join("src")).unwrap();
        std::fs::write(p.join("src/remove space.txt"), b"remove\n").unwrap();
        std::fs::write(p.join("src/keep.txt"), b"keep\n").unwrap();
        std::fs::write(p.join("outside.txt"), b"outside\n").unwrap();
        git(p, &["add", "--", "."]);git(p, &["commit", "-qm", "base"]);let base = oid(p);
        git(p, &["branch", "side"]);
        git(p, &["rm", "--", "src/remove space.txt", "outside.txt"]);
        git(p, &["commit", "-qm", "actual deletion"]);let deleted = oid(p);
        git(p, &["switch", "-q", "side"]);
        std::fs::write(p.join("src/keep.txt"), b"side\n").unwrap();
        git(p, &["commit", "-qam", "side edit"]);
        git(p, &["switch", "-q", "main"]);
        git(p, &["merge", "--no-ff", "-m", "merge", "side"]);let tip = oid(p);
        std::fs::write(p.join("src/keep.txt"), b"live\n").unwrap();

        let provider = TempDir::new().unwrap();
        let wrapper = provider.path().join("fixture-git");
        let trace = provider.path().join("actual-command-trace");
        let trace_arg = shell_quote(trace.to_str().unwrap());
        let actual_git = shell_quote(executable().to_str().unwrap());
        let body = format!(
            "#!/bin/sh\nfor a do\n case \"$a\" in\n whatchanged) printf '%s\\n' whatchanged >> {trace_arg}; exit 127;;\n log|diff-tree|--no-merges|--name-status|--max-count=3) printf '%s\\n' \"$a\" >> {trace_arg};;\n esac\ndone\nexec {actual_git} \"$@\"\n");
        // Do not create a writable executable descriptor in the parallel
        // Rust test process. A sibling fork can otherwise inherit it until
        // exec (despite close-on-exec), transiently preventing this launch.
        // The isolated writer exits before any direct/provider execution;
        // only its child ever opens the wrapper for writing. No retry.
        let wrote = Command::new("/bin/sh").args(["-c",
            "umask 077; set -C; printf '%s' \"$2\" > \"$1\"", "fixture-wrapper-writer"])
            .arg(&wrapper).arg(&body).status().unwrap();
        assert!(wrote.success(), "isolated fixture wrapper writer: {wrote}");
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o700)).unwrap();
        let original = std::fs::symlink_metadata(&wrapper).unwrap();
        assert!(original.file_type().is_file());
        let identity = (original.dev(), original.ino(), original.mode());
        let assert_wrapper = || {
            let observed = std::fs::symlink_metadata(&wrapper).unwrap();
            assert!(observed.file_type().is_file());
            assert_eq!((observed.dev(), observed.ino(), observed.mode()), identity);
            assert_eq!(observed.mode() & 0o7777, 0o700);
            assert_eq!(std::fs::read(&wrapper).unwrap(), body.as_bytes());
        };
        assert_wrapper();
        assert!(!trace.exists());
        // Actual provider refuses the old command; then observe a fresh
        // trace for the real protocol run. Nothing is written into source.
        let denied = Command::new(&wrapper).current_dir(p).args(["whatchanged", "-1", "HEAD"]).status().unwrap();
        assert_eq!(denied.code(), Some(127));
        assert_eq!(std::fs::read_to_string(&trace).unwrap(), "whatchanged\n");
        assert_wrapper();
        std::fs::write(&trace, b"").unwrap();
        let before = snapshot(p);
        let mut c = Client::new();
        assert!(matches!(c.call(Action::Hello(Hello { major: 1, git_executable: wrapper.to_str().unwrap().into() })),Reply::Hello(h) if h.read_only));
        let Reply::Repository(repo) = c.open(p, true) else { panic!("actual fallback open") };
        let q=HistoricalChangesQuery{tree_id:repo.tree_id.clone(),oid:tip.clone(),path:b"src".to_vec(),limit:3,deletions_only:true};
        let reply=c.call(Action::HistoricalChanges(q.clone()));
        let Reply::HistoricalChanges(v)=reply else{panic!("actual log-compatible result: {reply:?}")};
        assert_eq!(v.query.as_ref(),Some(&q));
        assert_eq!(v.rows.len(),1);let row=&v.rows[0];
        assert_eq!(row.commit_oid,deleted);assert_eq!(row.parent_oid,base);
        assert_eq!(row.path_key,b"src/remove space.txt");assert_eq!(row.status,"D");
        let actual=std::fs::read_to_string(&trace).unwrap();
        let calls=actual.lines().collect::<Vec<_>>();
        assert!(calls.contains(&"log")&&calls.contains(&"--no-merges")&&calls.contains(&"--max-count=3")&&calls.contains(&"diff-tree")&&calls.contains(&"--name-status"));
        assert!(!calls.contains(&"whatchanged"));
        assert_unchanged(&before,p);c.close_cleanly();assert_unchanged(&before,p);
        assert_wrapper();
    }
}
