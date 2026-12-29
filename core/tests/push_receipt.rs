//! Lost-receipt rehearsal for a first publish. Only this test executable
//! talks to Git, and only inside freshly created temporary directories.
//! No user path, network remote, credential, hook or product push entry.
use gitdock_core::task_ledger::{
    Confirmation, Error, Intent, Key, Ledger, Outcome, State,
};
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const BRANCH: &str = "refs/heads/main";
const LOOSE: &[u8] = b"unstaged stays local\n";

fn digest(data: &[u8]) -> Key {
    Key(Sha256::digest(data).into())
}

fn hex_key(label: &str, format: &str) -> Key {
    digest(format!("{label}:{format}").as_bytes())
}

fn private_root() -> tempfile::TempDir {
    let mut builder = tempfile::Builder::new();
    builder.prefix("gitdock-push-receipt-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    builder.tempdir().unwrap()
}

fn git(root: &Path, args: &[&str]) -> Vec<u8> {
    git_status(root, args, true).1
}

fn git_status(root: &Path, args: &[&str], expect_ok: bool) -> (bool, Vec<u8>) {
    let mut cmd = Command::new("git");
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
            cmd.env_remove(name);
        }
    }
    let output = cmd
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_ATTR_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" })
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ALLOW_PROTOCOL", "file")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("HOME", root)
        .args([
            "--no-pager",
            "-c",
            "core.autocrlf=false",
            "-c",
            "core.filemode=false",
            "-c",
            "maintenance.auto=false",
            "-c",
            "gc.auto=0",
            "-c",
            "protocol.file.allow=always",
        ])
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    if expect_ok {
        assert!(
            output.status.success(),
            "fixture git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&output.stderr)
        );
    }
    (output.status.success(), output.stdout)
}

fn line(bytes: Vec<u8>) -> Vec<u8> {
    bytes.strip_suffix(b"\n").unwrap_or(&bytes).to_vec()
}

fn oid_text(oid: &[u8]) -> &str {
    std::str::from_utf8(oid).unwrap()
}

fn assert_full_oid(oid: &[u8], format: &str) {
    let expected = if format == "sha256" { 64 } else { 40 };
    assert_eq!(oid.len(), expected, "{format}");
    assert!(oid.iter().all(|b| b.is_ascii_hexdigit()));
}

/// Countable local publisher. A lost receipt still leaves the remote updated.
struct LocalRemote {
    publishes: Cell<u32>,
}

impl LocalRemote {
    fn new() -> Self {
        Self { publishes: Cell::new(0) }
    }

    fn publish_once(&self, source: &Path, remote: &Path) -> Result<Vec<u8>, ()> {
        assert!(remote.starts_with(source.parent().unwrap()));
        self.publishes.set(self.publishes.get() + 1);
        let url = format!("file://{}", remote.display());
        let (ok, _) = git_status(
            source,
            &["push", "--no-verify", &url, &format!("{BRANCH}:{BRANCH}")],
            false,
        );
        if !ok {
            return Err(());
        }
        // The server accepted the update. This adapter deliberately drops
        // the client receipt instead of treating the push exit as success.
        Err(())
    }

    fn count(&self) -> u32 {
        self.publishes.get()
    }
}

fn read_remote_oid(remote: &Path) -> Option<Vec<u8>> {
    if !remote.join("HEAD").is_file() {
        return None;
    }
    let (ok, stdout) = git_status(remote, &["rev-parse", "--verify", BRANCH], false);
    if !ok {
        return None;
    }
    let oid = line(stdout);
    if oid.is_empty() { None } else { Some(oid) }
}

fn upstream_configured(source: &Path) -> bool {
    git_status(
        source,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
        false,
    )
    .0
}

fn confirmation(format: &str, scenario: &str) -> Confirmation {
    Confirmation {
        plan: hex_key(&format!("plan-{scenario}"), format),
        dedup: hex_key(&format!("dedup-{scenario}"), format),
        fingerprint: hex_key(&format!("fingerprint-{scenario}"), format),
        repository: hex_key("repository", format),
        intent: Intent::Push,
        resources: vec![hex_key("remote-resource", format)],
    }
}

struct Scene {
    _root: tempfile::TempDir,
    source: PathBuf,
    remote: PathBuf,
    db: PathBuf,
    published: Vec<u8>,
    loose_before: Vec<u8>,
}

fn prepare(format: &str) -> Scene {
    let root = private_root();
    let source = root.path().join("source");
    let remote = root.path().join("remote.git");
    fs::create_dir(&source).unwrap();
    git(
        &source,
        &[
            "init",
            "--template=",
            "-q",
            "-b",
            "main",
            &format!("--object-format={format}"),
        ],
    );
    git(&source, &["config", "--local", "user.name", "Fixture"]);
    git(
        &source,
        &["config", "--local", "user.email", "fixture@example.invalid"],
    );
    git(&source, &["config", "--local", "commit.gpgsign", "false"]);
    fs::write(source.join("tracked.txt"), b"published content\n").unwrap();
    git(&source, &["add", "--", "tracked.txt"]);
    git(&source, &["commit", "-qm", "first"]);
    fs::write(source.join("loose.txt"), LOOSE).unwrap();
    fs::create_dir(&remote).unwrap();
    git(
        &remote,
        &[
            "init",
            "--bare",
            "--template=",
            "-q",
            &format!("--object-format={format}"),
        ],
    );
    let published = line(git(&source, &["rev-parse", "HEAD"]));
    assert_full_oid(&published, format);
    assert!(!upstream_configured(&source));
    let db = root.path().join("task.sqlite");
    drop(Ledger::create_private(&db).unwrap());
    Scene {
        _root: root,
        source,
        remote,
        db,
        published,
        loose_before: fs::read(source.join("loose.txt")).unwrap(),
    }
}

fn assert_local_untouched(scene: &Scene) {
    assert_eq!(fs::read(scene.source.join("loose.txt")).unwrap(), scene.loose_before);
    assert_eq!(fs::read(scene.source.join("loose.txt")).unwrap(), LOOSE);
    assert!(!scene.source.join(".git/index.lock").exists());
    assert!(!upstream_configured(&scene.source));
}

fn lose_receipt(scene: &Scene, remote: &LocalRemote, format: &str, scenario: &str) -> i64 {
    let mut ledger = Ledger::open_private(&scene.db).unwrap();
    let submitted = ledger.submit(&confirmation(format, scenario)).unwrap();
    let ticket = submitted.ticket.expect("first confirmation issues one permit");
    let running = ledger.claim(ticket).unwrap();
    let task_id = running.task_id();
    assert!(remote.publish_once(&scene.source, &scene.remote).is_err());
    assert_eq!(remote.count(), 1);
    assert_eq!(read_remote_oid(&scene.remote).as_deref(), Some(scene.published.as_slice()));
    let unknown = ledger.record_outcome(running, Outcome::Unknown).unwrap();
    assert_eq!(unknown.state, State::Unknown);
    let again = ledger.submit(&confirmation(format, scenario)).unwrap();
    assert!(again.ticket.is_none());
    assert_eq!(again.task.id, task_id);
    drop(ledger);
    task_id
}

fn reopen_and_query(scene: &Scene, task_id: i64, format: &str, scenario: &str) -> Ledger {
    let mut ledger = Ledger::open_private(&scene.db).unwrap();
    let unresolved = ledger
        .unresolved(hex_key("repository", format), 0, 10)
        .unwrap();
    assert_eq!(unresolved.len(), 1);
    assert_eq!(unresolved[0].task.id, task_id);
    assert_eq!(unresolved[0].task.state, State::Unknown);
    assert_eq!(unresolved[0].intent, Intent::Push);
    let again = ledger.submit(&confirmation(format, scenario)).unwrap();
    assert!(again.ticket.is_none());
    assert_eq!(again.task.state, State::Unknown);
    ledger
}

fn occupy_held(ledger: &mut Ledger, format: &str, scenario: &str) {
    let contender = Confirmation {
        plan: hex_key(&format!("other-plan-{scenario}"), format),
        dedup: hex_key(&format!("other-dedup-{scenario}"), format),
        fingerprint: hex_key(&format!("other-fingerprint-{scenario}"), format),
        repository: hex_key("repository", format),
        intent: Intent::Push,
        resources: vec![hex_key("remote-resource", format)],
    };
    let submitted = ledger.submit(&contender).unwrap();
    assert!(matches!(
        ledger.claim(submitted.ticket.unwrap()),
        Err(Error::Busy)
    ));
}

#[test]
fn lost_receipt_same_target_completes_without_second_publish() {
    for format in ["sha1", "sha256"] {
        let scene = prepare(format);
        let remote = LocalRemote::new();
        let task_id = lose_receipt(&scene, &remote, format, "same");
        let mut ledger = reopen_and_query(&scene, task_id, format, "same");
        let observed = ledger.get(task_id).unwrap();
        let remote_oid = read_remote_oid(&scene.remote).expect("read-only remote query");
        assert_full_oid(&remote_oid, format);
        assert_eq!(remote_oid, scene.published);
        let evidence = digest(&remote_oid);
        let done = ledger
            .reconcile_after_verification(observed, Outcome::Completed(evidence))
            .unwrap();
        assert_eq!(done.state, State::Completed);
        assert_eq!(remote.count(), 1);
        let replay = ledger.submit(&confirmation(format, "same")).unwrap();
        assert!(replay.ticket.is_none());
        assert_eq!(replay.task.state, State::Completed);
        assert_local_untouched(&scene);
        assert_eq!(remote.count(), 1);
    }
}

#[test]
fn lost_receipt_moved_target_does_not_declare_success() {
    for format in ["sha1", "sha256"] {
        let scene = prepare(format);
        let remote = LocalRemote::new();
        let task_id = lose_receipt(&scene, &remote, format, "moved");
        // Another client advances the same local remote after the lost receipt.
        let other = scene.source.parent().unwrap().join("other");
        fs::create_dir(&other).unwrap();
        git(
            &other,
            &[
                "init",
                "--template=",
                "-q",
                "-b",
                "main",
                &format!("--object-format={format}"),
            ],
        );
        git(&other, &["config", "--local", "user.name", "Other"]);
        git(
            &other,
            &["config", "--local", "user.email", "other@example.invalid"],
        );
        git(&other, &["config", "--local", "commit.gpgsign", "false"]);
        let url = format!("file://{}", scene.remote.display());
        git(&other, &["fetch", &url, BRANCH]);
        git(&other, &["checkout", "-q", "FETCH_HEAD"]);
        fs::write(other.join("tracked.txt"), b"remote moved\n").unwrap();
        git(&other, &["add", "--", "tracked.txt"]);
        git(&other, &["commit", "-qm", "advance"]);
        git(&other, &["push", "--no-verify", &url, &format!("HEAD:{BRANCH}")]);
        let moved = line(git(&other, &["rev-parse", "HEAD"]));
        assert_ne!(moved, scene.published);

        let mut ledger = reopen_and_query(&scene, task_id, format, "moved");
        let remote_oid = read_remote_oid(&scene.remote).expect("read-only remote query");
        assert_full_oid(&remote_oid, format);
        assert_eq!(remote_oid, moved);
        assert_ne!(remote_oid, scene.published);
        let observed = ledger.get(task_id).unwrap();
        // A moved remote is not success. Keep the unknown occupancy.
        assert_eq!(observed.state, State::Unknown);
        occupy_held(&mut ledger, format, "moved");
        let replay = ledger.submit(&confirmation(format, "moved")).unwrap();
        assert!(replay.ticket.is_none());
        assert_eq!(remote.count(), 1);
        assert_local_untouched(&scene);
    }
}

#[test]
fn lost_receipt_unverifiable_target_keeps_unknown_occupancy() {
    for format in ["sha1", "sha256"] {
        let scene = prepare(format);
        let remote = LocalRemote::new();
        let task_id = lose_receipt(&scene, &remote, format, "missing");
        fs::rename(&scene.remote, scene.remote.with_extension("gone")).unwrap();
        assert!(read_remote_oid(&scene.remote).is_none());

        let mut ledger = reopen_and_query(&scene, task_id, format, "missing");
        let observed = ledger.get(task_id).unwrap();
        assert_eq!(observed.state, State::Unknown);
        occupy_held(&mut ledger, format, "missing");
        let replay = ledger.submit(&confirmation(format, "missing")).unwrap();
        assert!(replay.ticket.is_none());
        assert_eq!(remote.count(), 1);
        assert_local_untouched(&scene);
    }
}
