//! Real process termination around durable Rust ledger boundaries. No Git,
//! user database, network or write API. The child only accepts a guarded
//! temporary fixture directory created by this test.
use gitdock_core::task_ledger::{Confirmation, Intent, Key, Ledger, Outcome, State};
use std::{path::PathBuf, process::{Child, Command, Stdio}, time::{Duration, Instant}};

fn confirmation(n:u8)->Confirmation {
    Confirmation { plan:Key([n;32]), dedup:Key([n+32;32]), fingerprint:Key([n+64;32]),
        repository:Key([255;32]),intent:Intent::Stage,resources:vec![Key([200;32])] }
}

/// Called only via exact filtered subprocess. The ordinary test harness has
/// no marker and exits immediately. It never accepts an arbitrary DB path.
#[test]
fn ledger_fixture_child() {
    let Some(directory)=std::env::var_os("GITDOCK_LEDGER_FIXTURE_DIR") else { return; };
    let supplied=PathBuf::from(directory);
    let root=supplied.canonicalize().unwrap();
    let temp=std::env::temp_dir().canonicalize().unwrap();
    let name=root.file_name().and_then(|v|v.to_str()).unwrap();
    assert_eq!(root.parent(),Some(temp.as_path()));
    assert!(name.starts_with("gitdock-ledger-test-"));
    assert_eq!(std::fs::read_to_string(root.join("fixture.guard")).unwrap(),name);
    let phase=std::env::var("GITDOCK_LEDGER_FIXTURE_PHASE").unwrap();
    let n=match phase.as_str() { "queued"=>1, "running"=>2, _=>panic!("unknown fixture phase") };
    let mut ledger=Ledger::open_private(&supplied.join("task.sqlite")).unwrap();
    let submitted=ledger.submit(&confirmation(n)).unwrap();
    let ticket=submitted.ticket.unwrap();
    if phase=="running" { let _running=ledger.claim(ticket).unwrap(); }
    else { drop(ticket); }
    std::fs::write(root.join("ready"),b"durable").unwrap();
    // Parent terminates this real process. No Drop-based ledger recovery.
    std::thread::sleep(Duration::from_secs(60));
    panic!("fixture parent did not terminate");
}

struct ChildGuard(Child);
impl Drop for ChildGuard {
    fn drop(&mut self) { let _=self.0.kill(); let _=self.0.wait(); }
}
fn kill_at(root:&std::path::Path, phase:&str) {
    let ready=root.join("ready");
    assert!(!ready.exists());
    let child=Command::new(std::env::current_exe().unwrap()).args(["--exact","ledger_fixture_child","--nocapture"])
        .env("GITDOCK_LEDGER_FIXTURE_DIR",root)
        .env("GITDOCK_LEDGER_FIXTURE_PHASE",phase)
        .stdin(Stdio::null()).stdout(Stdio::inherit()).stderr(Stdio::inherit()).spawn().unwrap();
    let mut child=ChildGuard(child);
    let start=Instant::now();
    while !ready.exists() {
        assert!(start.elapsed()<Duration::from_secs(15),"fixture child never reached durable boundary");
        assert!(child.0.try_wait().unwrap().is_none(),"fixture child exited before boundary");
        std::thread::sleep(Duration::from_millis(20));
    }
    child.0.kill().unwrap();
    assert!(!child.0.wait().unwrap().success());
    std::fs::remove_file(ready).unwrap();
}

#[test]
fn real_process_death_never_reissues_ticket_or_releases_unknown_resources() {
    let mut builder=tempfile::Builder::new();
    builder.prefix("gitdock-ledger-test-");
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; builder.permissions(std::fs::Permissions::from_mode(0o700)); }
    let root=builder.tempdir().unwrap();
    let name=root.path().file_name().unwrap().to_str().unwrap();
    std::fs::write(root.path().join("fixture.guard"),name).unwrap();
    let db=root.path().join("task.sqlite");
    drop(Ledger::create_private(&db).unwrap());
    kill_at(root.path(),"queued");
    let mut ledger=Ledger::open_private(&db).unwrap();
    let queued=ledger.submit(&confirmation(1)).unwrap();
    assert!(queued.ticket.is_none());
    assert_eq!(queued.task.state,State::Queued);
    ledger.abandon_queued(queued.task.id).unwrap();
    drop(ledger);
    kill_at(root.path(),"running");
    let mut ledger=Ledger::open_private(&db).unwrap();
    let running=ledger.submit(&confirmation(2)).unwrap();
    assert!(running.ticket.is_none());
    assert_eq!(running.task.state,State::Running);
    let unknown = ledger.reconcile_after_verification(running.task,Outcome::Unknown).unwrap();
    let contender=ledger.submit(&confirmation(3)).unwrap();
    assert!(ledger.claim(contender.ticket.unwrap()).is_err());
    assert!(ledger.submit(&confirmation(3)).unwrap().ticket.is_none());
    assert_eq!(ledger.get(running.task.id).unwrap().state,State::Unknown);
    // Test-only evidence reference standing for the full future real-world
    // process/repository verification. It is not actual Git proof.
    ledger.reconcile_after_verification(unknown,Outcome::Completed(Key([201;32]))).unwrap();
    let new=ledger.submit(&confirmation(4)).unwrap();
    assert!(ledger.claim(new.ticket.unwrap()).is_ok());
}
