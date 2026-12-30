//! Isolated plumbing rehearsals, not production commit/rename adapters. These
//! fixtures do not establish exclusion against arbitrary writers, apply hooks
//! or signing policy, rewrite branch config, or support linked worktrees.
use super::*;
use gitdock_core::{
    backup_manifest::Manifest,
    task_ledger::{Confirmation, Intent as WriteIntent, Outcome},
};
use prost::Message;

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8(line(bytes)).unwrap()
}
fn oid(root: &Path, rev: &str) -> String {
    text(git(root, &["rev-parse", "--verify", rev]))
}
fn catalog(i: &Image) -> Manifest {
    Manifest {
        version: 1,
        object_format: i.format as i32,
        platform: i.platform as i32,
        head_ref: i.head_ref.clone(),
        head_oid: i.head_oid.clone(),
        target_oid: i.head_oid.clone(),
        refs: i.refs.clone(),
        index: i.index.clone(),
        worktree: i.files.clone(),
        ..Default::default()
    }
}
fn seal(parts: &[&[u8]]) -> Key {
    let mut h = Sha256::new();
    h.update(b"fixture/ordinary-refs/v1");
    for part in parts {
        h.update((part.len() as u64).to_be_bytes());
        h.update(part);
    }
    Key(h.finalize().into())
}
fn state(i: &Image, layers: &Manifest) -> Key {
    seal(&[
        &i.repository.0,
        &i.tree.0,
        &i.safeguards.0,
        &i.index_image.0,
        &layers.encode_to_vec(),
    ])
}
fn before(i: &Image) -> Key {
    state(i, &catalog(i))
}
struct Proof {
    confirmation: Confirmation,
    restored: PathBuf,
}
fn prove(f: &Fixture, op: &[u8], target: &str, intent: WriteIntent) -> Proof {
    let i = observe(&f.source);
    let initial = before(&i);
    let mut expected = catalog(&i);
    match intent {
        WriteIntent::Commit => {
            expected.head_oid = target.as_bytes().to_vec();
            expected.target_oid = expected.head_oid.clone();
            expected
                .refs
                .iter_mut()
                .find(|r| r.name == expected.head_ref)
                .unwrap()
                .oid = expected.head_oid.clone();
        }
        WriteIntent::Branch => {
            assert!(!expected.refs.iter().any(|r| r.name == b"refs/heads/new"));
            let old = expected
                .refs
                .iter_mut()
                .find(|r| r.name == b"refs/heads/old")
                .unwrap();
            assert_ne!(old.name, expected.head_ref);
            assert_eq!(old.oid, target.as_bytes());
            old.name = b"refs/heads/new".to_vec();
            expected.refs.sort_by(|a, b| a.name.cmp(&b.name));
        }
        _ => unreachable!(),
    }
    let expected = state(&i, &expected);
    let plan = seal(&[op, &initial.0, target.as_bytes(), &expected.0]);
    let mut archive = f.backup_with(plan, |bundle| Manifest {
        repository_key: i.repository.0.to_vec(),
        plan_key: plan.0.to_vec(),
        fingerprint: initial.0.to_vec(),
        bundle: Some(bundle),
        ..catalog(&i)
    });
    let restored = f.vault.join("independent");
    let rebuilt = Fixture::restore(&mut archive, &restored);
    assert_ne!(rebuilt.image().repository, i.repository);
    assert_eq!(catalog(rebuilt.image()), catalog(&i));
    assert!(!restored.join(".git/objects/info/alternates").exists());
    git(&restored, &["fsck", "--full", "--strict"]);
    let archive_key = archive.verify(|| false).unwrap().manifest_digest;
    persist(&f.receipt_path(plan), &expected.0);
    let confirmation = Confirmation {
        plan,
        dedup: seal(&[&plan.0, &archive_key, &expected.0]),
        fingerprint: initial,
        repository: i.repository,
        intent,
        resources: vec![
            seal(&[b"fixture refs", &i.repository.0]),
            seal(&[b"fixture index", &i.tree.0]),
        ],
    };
    Proof {
        confirmation,
        restored,
    }
}
fn commit(root: &Path, tree: &str, parents: &[String], msg: &str) -> String {
    let mut payload = format!("tree {tree}\n");
    for p in parents {
        payload.push_str(&format!("parent {p}\n"));
    }
    payload.push_str(&format!("author Fixture <f@example.invalid> 1600000000 +0000\ncommitter Fixture <f@example.invalid> 1600000000 +0000\n\n{msg}\n"));
    text(run(
        root,
        &["hash-object", "-w", "-t", "commit", "--stdin"],
        Some(payload.as_bytes()),
        None,
    ))
}
fn parents(root: &Path, rev: &str) -> Vec<String> {
    text(git(root, &["rev-list", "--parents", "-n", "1", rev]))
        .split_whitespace()
        .skip(1)
        .map(str::to_owned)
        .collect()
}
// Write the tree using a disposable copy; write-tree is allowed to refresh
// index extensions. The reviewed source index must stay byte-for-byte intact.
fn staged_tree(repo: &Path, vault: &Path) -> String {
    let tmp = tempfile::tempdir_in(vault).unwrap();
    let copy = tmp.path().join("index");
    fs::copy(repo.join(".git/index"), &copy).unwrap();
    text(run(repo, &["write-tree"], None, Some(&copy)))
}
fn merge_tip(repo: &Path) -> String {
    let base = oid(repo, "HEAD");
    let tree = oid(repo, "HEAD^{tree}");
    let second = commit(repo, &tree, &[], "independent root");
    let tip = commit(repo, &tree, &[base.clone(), second], "two-parent baseline");
    git(repo, &["update-ref", "refs/heads/main", &tip, &base]);
    tip
}
fn checkout_gate(f: &Fixture, c: &Confirmation) -> bool {
    before(&observe(&f.source)) == c.fingerprint
}
// No public entry point: the captured command can only address this test's fixed ref names.
fn publish(f: &Fixture, transaction: &str) -> bool {
    f.publications.set(f.publications.get() + 1);
    git_output(
        &f.source,
        &["update-ref", "--stdin"],
        Some(transaction.as_bytes()),
        None,
    )
    .status
    .success()
}
fn transaction(cmd: &str) -> String {
    format!("start\n{cmd}prepare\ncommit\n")
}
fn lost(f: &Fixture, c: &Confirmation, l: &mut Ledger, a: task_ledger::Running) -> Task {
    let id = a.task_id();
    assert_eq!(
        l.record_outcome(a, Outcome::Unknown).unwrap().state,
        State::Unknown
    );
    let mut reopened = f.ledger();
    let d = reopened.submit(c).unwrap();
    assert!(d.ticket.is_none());
    assert_eq!(d.task.id, id);
    assert_eq!(
        reopened.verify_identity(id, c).unwrap().state,
        State::Unknown
    );
    d.task
}
// Recovery is observation-only. A mismatched or damaged expectation never
// completes the task, nor creates a fresh execution ticket.
fn reconcile(f: &Fixture, c: &Confirmation, l: &mut Ledger, t: Task) -> State {
    let seen = before(&observe(&f.source));
    let expected = fs::read(f.receipt_path(c.plan)).unwrap();
    let mut archive = Archive::open(File::open(f.archive_path(c.plan)).unwrap(), || false).unwrap();
    let archive_key = archive.verify(|| false).unwrap().manifest_digest;
    if expected == seen.0 && seal(&[&c.plan.0, &archive_key, &expected]) == c.dedup {
        l.reconcile_after_verification(t, Outcome::Completed(seen))
            .unwrap()
            .state
    } else {
        l.get(t.id).unwrap().state
    }
}
#[test]
fn ordinary_commit_and_merge_amend_restore_then_reconcile_without_replay() {
    for format in ["sha1", "sha256"] {
        for amend in [false, true] {
            let f = Fixture::new(format);
            let old = merge_tip(&f.source);
            let parent_ids = if amend {
                parents(&f.source, &old)
            } else {
                vec![old.clone()]
            };
            assert_eq!(parent_ids.len(), if amend { 2 } else { 1 });
            let tree = staged_tree(&f.source, &f.vault);
            let candidate = commit(&f.source, &tree, &parent_ids, "approved");
            let proof = prove(
                &f,
                if amend { b"amend" } else { b"commit" },
                &candidate,
                WriteIntent::Commit,
            );
            assert_eq!(staged_tree(&proof.restored, &f.vault), tree);
            let independent_parents = if amend {
                parents(&proof.restored, "HEAD")
            } else {
                vec![oid(&proof.restored, "HEAD")]
            };
            assert_eq!(
                commit(&proof.restored, &tree, &independent_parents, "approved"),
                candidate
            );
            let original = observe(&f.source);
            let c = &proof.confirmation;
            let mut ledger = f.ledger();
            let ticket = ledger.submit(c).unwrap().ticket.unwrap();
            let active = ledger.claim(ticket).unwrap();
            assert!(checkout_gate(&f, c));
            assert!(publish(
                &f,
                &transaction(&format!("update refs/heads/main {candidate} {old}\n"))
            ));
            let unknown = lost(&f, c, &mut ledger, active);
            drop(ledger);
            let now = observe(&f.source);
            assert_eq!(now.head_ref, original.head_ref);
            assert_eq!(now.head_oid, candidate.as_bytes());
            assert_eq!(parents(&f.source, "HEAD"), parent_ids);
            assert_eq!(oid(&f.source, "HEAD^{tree}"), tree);
            assert_eq!(
                now.refs,
                vec![RefState {
                    name: original.head_ref,
                    oid: candidate.as_bytes().to_vec()
                }]
            );
            assert_eq!(now.index, original.index);
            assert_eq!(now.index_image, original.index_image);
            assert_eq!(now.files, original.files);
            let mut reopened = f.ledger();
            assert_eq!(reconcile(&f, c, &mut reopened, unknown), State::Completed);
            assert!(reopened.submit(c).unwrap().ticket.is_none());
            assert_eq!(f.publications.get(), 1);
        }
    }
}

#[test]
fn stale_index_and_head_stop_before_publication_and_cas_protects_a_late_winner() {
    for format in ["sha1", "sha256"] {
        for change in ["head", "index", "concurrent"] {
            let f = Fixture::new(format);
            let old = oid(&f.source, "HEAD");
            let tree = staged_tree(&f.source, &f.vault);
            let candidate = commit(&f.source, &tree, &[old.clone()], "approved");
            let proof = prove(&f, b"commit", &candidate, WriteIntent::Commit);
            let mut l = f.ledger();
            let ticket = l.submit(&proof.confirmation).unwrap().ticket.unwrap();
            let active = l.claim(ticket).unwrap();
            assert!(checkout_gate(&f, &proof.confirmation));
            if change == "concurrent" {
                let other = commit(&f.source, &tree, &[old.clone()], "winner");
                git(&f.source, &["update-ref", "refs/heads/main", &other, &old]);
                assert!(!publish(
                    &f,
                    &transaction(&format!("update refs/heads/main {candidate} {old}\n"))
                ));
                assert_eq!(oid(&f.source, "HEAD"), other);
            } else if change == "head" {
                git(&f.source, &["update-ref", "refs/heads/other", &old, ""]);
                git(&f.source, &["symbolic-ref", "HEAD", "refs/heads/other"]);
            } else {
                git(&f.source, &["add", "--", FILE]);
            }
            assert!(!checkout_gate(&f, &proof.confirmation));
            if change != "concurrent" {
                assert_eq!(oid(&f.source, "HEAD"), old);
            }
            assert_eq!(
                l.record_outcome(active, Outcome::Failed(before(&observe(&f.source))))
                    .unwrap()
                    .state,
                State::Failed
            );
            assert!(l.submit(&proof.confirmation).unwrap().ticket.is_none());
            assert_eq!(f.publications.get(), usize::from(change == "concurrent"));
        }
    }
}

#[test]
fn ref_move_create_absent_and_delete_expected_are_one_transaction() {
    for format in ["sha1", "sha256"] {
        for race in ["none", "source", "destination", "after"] {
            let f = Fixture::new(format);
            let head = oid(&f.source, "HEAD");
            let tree = oid(&f.source, "HEAD^{tree}");
            let target = commit(&f.source, &tree, &[head.clone()], "old branch");
            let other = commit(&f.source, &tree, &[head.clone()], "competing writer");
            git(&f.source, &["update-ref", "refs/heads/old", &target, ""]);
            let proof = prove(&f, b"ref-move/old-to-new", &target, WriteIntent::Branch);
            let c = &proof.confirmation;
            let mut l = f.ledger();
            let ticket = l.submit(c).unwrap().ticket.unwrap();
            let active = l.claim(ticket).unwrap();
            assert!(checkout_gate(&f, c));
            let initial = observe(&f.source);
            if race == "source" {
                git(
                    &f.source,
                    &["update-ref", "refs/heads/old", &other, &target],
                );
            }
            if race == "destination" {
                git(&f.source, &["update-ref", "refs/heads/new", &other, ""]);
            }
            let ok = publish(
                &f,
                &transaction(&format!(
                    "create refs/heads/new {target}\ndelete refs/heads/old {target}\n"
                )),
            );
            assert_eq!(ok, matches!(race, "none" | "after"));
            let known = if ok {
                let unknown = lost(&f, c, &mut l, active);
                if race == "after" {
                    git(
                        &f.source,
                        &["update-ref", "refs/heads/new", &other, &target],
                    );
                }
                Some(unknown)
            } else {
                assert_eq!(
                    l.record_outcome(active, Outcome::Failed(before(&observe(&f.source))))
                        .unwrap()
                        .state,
                    State::Failed
                );
                None
            };
            let observed = observe(&f.source);
            assert_eq!(observed.head_ref, initial.head_ref);
            assert_eq!(observed.head_oid, initial.head_oid);
            assert_eq!(observed.index_image, initial.index_image);
            assert_eq!(observed.index, initial.index);
            assert_eq!(observed.files, initial.files);
            let refs: Vec<_> = observed
                .refs
                .iter()
                .map(|r| (r.name.as_slice(), r.oid.as_slice()))
                .collect();
            let mut expected = vec![(b"refs/heads/main".as_slice(), head.as_bytes())];
            if race != "source" {
                expected.push((
                    b"refs/heads/new",
                    if race == "none" {
                        target.as_bytes()
                    } else {
                        other.as_bytes()
                    },
                ));
            }
            if !ok {
                expected.push((
                    b"refs/heads/old",
                    if race == "source" {
                        other.as_bytes()
                    } else {
                        target.as_bytes()
                    },
                ));
            }
            assert_eq!(refs, expected);
            drop(l);
            let mut reopened = f.ledger();
            if let Some(task) = known {
                assert_eq!(
                    reconcile(&f, c, &mut reopened, task),
                    if race == "none" {
                        State::Completed
                    } else {
                        State::Unknown
                    }
                );
            }
            assert!(reopened.submit(c).unwrap().ticket.is_none());
            assert_eq!(f.publications.get(), 1);
        }
    }
}

fn stamp_commit(repo:&Path,oid:&str)->gitdock_core::first_commit::CommitStamp{
    let raw=git(repo,&["cat-file","commit",oid]);
    let split=raw.windows(2).position(|x|x==b"\n\n").unwrap();
    let tree=raw[..split].split(|b|*b==b'\n').next().unwrap().strip_prefix(b"tree ").unwrap().to_vec();
    gitdock_core::first_commit::CommitStamp{oid:oid.as_bytes().to_vec(),tree_oid:tree,payload_digest:digest(&raw),
        message_digest:digest(&raw[split+2..]),parents:parents(repo,oid).len() as u32}
}
fn born_image(repo:&Path)->gitdock_core::first_commit::Image{
    let i=observe(repo);let stamp=stamp_commit(repo,std::str::from_utf8(&i.head_oid).unwrap());
    gitdock_core::first_commit::Image{repository:i.repository,tree:i.tree,safeguards:i.safeguards,index_image:i.index_image,catalog:catalog(&i),commit:Some(stamp)}
}
struct BornRecovery<'a>(&'a Fixture);
impl gitdock_core::born_commit::RecoveryGuard for BornRecovery<'_>{
    fn verify_backup(&self,r:&gitdock_core::born_commit::Receipt)->Result<gitdock_core::born_commit::CheckedBackup>{
        r.recheck_backup(File::open(self.0.archive_path(r.plan_key())).unwrap(),||false)
    }
    fn verify_raw_index(&self,r:&gitdock_core::born_commit::Receipt)->Result<()>{r.verify_raw_index(&fs::read(self.0.vault.join("original.index")).unwrap())}
    fn observe_after_stop(&self,_:Task)->Result<gitdock_core::first_commit::Image>{Ok(born_image(&self.0.source))}
}
struct BornPublisher<'a>{fixture:&'a Fixture,plan:Key,old:String,candidate:String}
impl gitdock_core::born_commit::LockedBornCommit for BornPublisher<'_>{
    fn observe(&self)->Result<gitdock_core::first_commit::Image>{Ok(born_image(&self.fixture.source))}
    fn verify_backup(&self,r:&gitdock_core::born_commit::Receipt)->Result<gitdock_core::born_commit::CheckedBackup>{
        if r.plan_key()!=self.plan{return Err(Error::Stale);}
        r.recheck_backup(File::open(self.fixture.archive_path(self.plan)).unwrap(),||false)
    }
    fn verify_raw_index(&self,r:&gitdock_core::born_commit::Receipt)->Result<()>{r.verify_raw_index(&fs::read(self.fixture.vault.join("original.index")).unwrap())}
    fn prepare(&mut self,old:&gitdock_core::first_commit::CommitStamp,c:&gitdock_core::first_commit::CommitStamp)->Result<()>{
        if old!=&stamp_commit(&self.fixture.source,&self.old)||c!=&stamp_commit(&self.fixture.source,&self.candidate)||
            c.tree_oid!=staged_tree(&self.fixture.source,&self.fixture.vault).as_bytes(){return Err(Error::Stale);}Ok(())
    }
    fn publish(self)->Publication{
        // Deliberate lost response after actual one-shot native update on this
        // disposable fixture. Separate core native BornUpdate proves lock gate.
        assert!(publish(self.fixture,&transaction(&format!("update refs/heads/main {} {}\n",self.candidate,self.old))));
        Publication::Unknown
    }
}
#[test]
fn typed_born_receipt_binds_real_independent_restore_and_reconciles_lost_response(){
    use gitdock_core::born_commit::{Review as BornReview,Receipt as BornReceipt};
    for fmt in ["sha1","sha256"]{
        let f=Fixture::new(fmt);let old=oid(&f.source,"HEAD");let tree=staged_tree(&f.source,&f.vault);
        let candidate=commit(&f.source,&tree,&[old.clone()],"approved");
        let raw=git(&f.source,&["cat-file","commit",&candidate]);let stamp=stamp_commit(&f.source,&candidate);
        let initial=born_image(&f.source);let raw_index=fs::read(f.source.join(".git/index")).unwrap();persist(&f.vault.join("original.index"),&raw_index);let review=BornReview::prepare(&initial,"approved\n",tree.as_bytes(),stamp,&raw).unwrap();
        let plan=review.plan_key();let mut archive=f.backup_with(plan,|bundle|review.manifest(&initial,bundle).unwrap());
        let restored=f.vault.join("independently-restored");let proof=Fixture::restore(&mut archive,&restored);
        git(&restored,&["fsck","--full","--strict"]);
        let restore_stamp=stamp_commit(&restored,&old);let restore_tree=staged_tree(&restored,&f.vault);
        assert_eq!(commit(&restored,&restore_tree,&[old.clone()],"approved"),candidate);
        let prepared=review.verify(&initial,&proof,&restore_stamp,restore_tree.as_bytes(),&mut archive,||false).unwrap();
        let serialized=prepared.receipt().encode();persist(&f.receipt_path(plan),&serialized);
        let r=fs::read(f.receipt_path(plan)).unwrap();let mut ledger=f.ledger();let (_,pending)=prepared.confirm(&mut ledger,&r,&raw_index).unwrap();
        let active=pending.unwrap().claim(&mut ledger).unwrap();let id=active.task_id();
        let t=active.execute(&mut ledger,||Ok(BornPublisher{fixture:&f,plan,old,candidate}),||Ok(born_image(&f.source))).unwrap();
        assert_eq!(t.state,State::Unknown);drop(ledger);
        let mut ledger=f.ledger();let unresolved=f.unresolved(&ledger);
        let receipt=BornReceipt::load_unresolved(&ledger,&unresolved,&r).unwrap();
        let mut corrupt=r.clone();corrupt[5]^=1;assert!(BornReceipt::load_unresolved(&ledger,&unresolved,&corrupt).is_err());
        assert_eq!(receipt.reconcile(&mut ledger,id,&BornRecovery(&f)).unwrap().state,State::Completed);
        assert_eq!(f.publications.get(),1);assert!(receipt.reconcile(&mut ledger,id,&BornRecovery(&f)).is_err());
        let actual=born_image(&f.source);assert_eq!(actual.index_image,initial.index_image);assert_eq!(actual.catalog.index,initial.catalog.index);assert_eq!(actual.catalog.worktree,initial.catalog.worktree);
    }
}
