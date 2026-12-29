//! First-commit and lost-receipt rehearsal. Only this test creates/writes
//! disposable repositories. There is no application commit or hook API.
use gitdock_core::task_ledger::{Confirmation,Intent,Key,Ledger,Outcome,State};
use sha2::{Digest,Sha256};
use std::{fs,path::{Path,PathBuf},process::{Command,Output,Stdio}};

const MESSAGE:&str="fixture first commit";
const FILE:&str="document.txt";
const STAGED:&[u8]=b"staged fixture\n";
const LIVE:&[u8]=b"unstaged fixture\n";
const LOOSE:&[u8]=b"untracked fixture\n";
const DATE:&str="2026-12-29T00:00:00+00:00";

fn digest(parts:&[&[u8]])->Key{
    let mut d=Sha256::new();for v in parts{d.update((v.len() as u64).to_be_bytes());d.update(v);}Key(d.finalize().into())
}
fn run(repo:&Path,args:&[&str])->Output{
    let mut c=Command::new("git");
    for (name,_) in std::env::vars_os(){if name.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){c.env_remove(name);}}
    c.current_dir(repo).env("HOME",repo).env("XDG_CONFIG_HOME",repo)
        .env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
        .env("GIT_TERMINAL_PROMPT","0").env("GIT_ALLOW_PROTOCOL","").env("GIT_OPTIONAL_LOCKS","0")
        .env("GIT_AUTHOR_DATE",DATE).env("GIT_COMMITTER_DATE",DATE)
        .args(["--no-pager","-c","core.autocrlf=false","-c","maintenance.auto=false","-c","gc.auto=0"])
        .args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).output().unwrap()
}
fn git(repo:&Path,args:&[&str])->Vec<u8>{let o=run(repo,args);assert!(o.status.success(),"fixture Git command failed: {:?}",args);o.stdout}
fn line(value:Vec<u8>)->String{String::from_utf8(value).unwrap().trim().into()}
fn head(repo:&Path)->Option<String>{let r=run(repo,&["rev-parse","--verify","--quiet","HEAD^{commit}"]);r.status.success().then(||line(r.stdout))}
fn index(repo:&Path)->Vec<u8>{git(repo,&["ls-files","--stage","-z"])}
struct Scene{_root:tempfile::TempDir,repo:PathBuf,db:PathBuf,format:String}
impl Scene{
    fn new(format:&str)->Self{
        let mut b=tempfile::Builder::new();b.prefix("gitdock-commit-receipt-");
        #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;b.permissions(fs::Permissions::from_mode(0o700));}
        let root=b.tempdir().unwrap();let repo=root.path().join("source");fs::create_dir(&repo).unwrap();
        git(&repo,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
        git(&repo,&["config","--local","user.useConfigOnly","true"]);
        git(&repo,&["config","--local","commit.gpgsign","false"]);
        fs::write(repo.join(FILE),STAGED).unwrap();git(&repo,&["add","--",FILE]);
        fs::write(repo.join(FILE),LIVE).unwrap();fs::write(repo.join("loose.txt"),LOOSE).unwrap();
        assert!(head(&repo).is_none());
        let db=root.path().join("ledger.sqlite");drop(Ledger::create_private(&db).unwrap());
        Scene{_root:root,repo,db,format:format.into()}
    }
    fn identity(&self){git(&self.repo,&["config","--local","user.name","Fixture"]);git(&self.repo,&["config","--local","user.email","fixture@example.invalid"]);}
    fn assert_live(&self){assert_eq!(fs::read(self.repo.join(FILE)).unwrap(),LIVE);assert_eq!(fs::read(self.repo.join("loose.txt")).unwrap(),LOOSE);assert!(!self.repo.join(".git/index.lock").exists());}
    fn confirmation(&self,scenario:&str,index:&[u8],expected:&str)->Confirmation{
        let fp=digest(&[self.format.as_bytes(),index,expected.as_bytes(),MESSAGE.as_bytes()]);
        Confirmation{plan:digest(&[b"plan",scenario.as_bytes(),&fp.0]),dedup:digest(&[b"dedup",scenario.as_bytes(),&fp.0]),fingerprint:fp,
            repository:digest(&[b"repository",self.format.as_bytes()]),intent:Intent::Commit,
            resources:vec![digest(&[b"index",self.format.as_bytes()]),digest(&[b"ref",self.format.as_bytes()])]}
    }
}

#[test]
fn first_commit_lost_receipt_reconciles_exact_tree_and_does_not_replay(){
    for format in ["sha1","sha256"]{
        let s=Scene::new(format);s.identity();let original=index(&s.repo);
        // Predict exact commit bytes in fixture object database first. This
        // is NOT a production preview: write-tree/commit-tree write objects.
        let tree=line(git(&s.repo,&["write-tree"]));
        let expected=line(git(&s.repo,&["commit-tree",&tree,"-m",MESSAGE]));
        assert_eq!(expected.len(),if format=="sha256"{64}else{40});assert!(head(&s.repo).is_none());
        let confirmation=s.confirmation("lost",&original,&expected);
        let mut ledger=Ledger::open_private(&s.db).unwrap();
        let submitted=ledger.submit(&confirmation).unwrap();let running=ledger.claim(submitted.ticket.unwrap()).unwrap();let id=running.task_id();
        assert_eq!(index(&s.repo),original);assert!(head(&s.repo).is_none());
        let mut attempts=0;attempts+=1;
        // Simulate discarded exit/receipt; actual Git still creates HEAD.
        let output=run(&s.repo,&["commit","-qm",MESSAGE]);assert!(output.status.success());
        assert_eq!(ledger.record_outcome(running,Outcome::Unknown).unwrap().state,State::Unknown);drop(ledger);
        let mut ledger=Ledger::open_private(&s.db).unwrap();let replay=ledger.submit(&confirmation).unwrap();
        assert!(replay.ticket.is_none());assert_eq!(replay.task.id,id);assert_eq!(replay.task.state,State::Unknown);
        assert_eq!(head(&s.repo).as_deref(),Some(expected.as_str()));
        assert_eq!(line(git(&s.repo,&["rev-parse","HEAD^{tree}"])),tree);
        assert_eq!(line(git(&s.repo,&["rev-list","--parents","-n","1","HEAD"])),expected);
        assert_eq!(git(&s.repo,&["show",&format!("HEAD:{FILE}")]),STAGED);
        assert_eq!(index(&s.repo),original);s.assert_live();
        let evidence=digest(&[expected.as_bytes(),tree.as_bytes(),&original]);
        let done=ledger.reconcile_after_verification(replay.task,Outcome::Completed(evidence)).unwrap();
        assert_eq!(done.state,State::Completed);assert!(ledger.submit(&confirmation).unwrap().ticket.is_none());assert_eq!(attempts,1);
    }
}

#[test]
fn missing_identity_hook_and_signer_failure_do_not_publish_or_replay(){
    for format in ["sha1","sha256"]{
        let s=Scene::new(format);let original=index(&s.repo);
        for scenario in ["identity","hook","signer"]{
            // Hooks are created only in this fixture, used as a deterministic
            // failure, and removed before the signer test. No bypass of hooks.
            if scenario=="hook"{
                s.identity();let hooks=s.repo.join(".git/hooks");fs::create_dir_all(&hooks).unwrap();
                let hook=hooks.join("pre-commit");fs::write(&hook,b"#!/bin/sh\nexit 1\n").unwrap();
                #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;fs::set_permissions(&hook,fs::Permissions::from_mode(0o700)).unwrap();}
            }else if scenario=="signer"{fs::remove_file(s.repo.join(".git/hooks/pre-commit")).unwrap();}
            let confirmation=s.confirmation(scenario,&original,"");let mut ledger=Ledger::open_private(&s.db).unwrap();
            let submitted=ledger.submit(&confirmation).unwrap();let active=ledger.claim(submitted.ticket.unwrap()).unwrap();
            let missing_program=s.repo.join("fixture-nonexistent-signer");assert!(!missing_program.exists());
            let signer=format!("gpg.program={}",missing_program.display());
            let args=if scenario=="signer"{vec!["-c",signer.as_str(),"commit","-S","-m",MESSAGE]}else{vec!["commit","-m",MESSAGE]};
            let outcome=run(&s.repo,&args);assert!(!outcome.status.success(),"{scenario} unexpectedly committed");
            assert!(head(&s.repo).is_none());assert_eq!(index(&s.repo),original);s.assert_live();
            let failed=ledger.record_outcome(active,Outcome::Failed(digest(&[scenario.as_bytes(),&original]))).unwrap();
            assert_eq!(failed.state,State::Failed);let replay=ledger.submit(&confirmation).unwrap();
            assert!(replay.ticket.is_none());assert_eq!(replay.task.id,failed.id);
        }
    }
}

#[test]
fn first_ref_compare_and_set_rejects_a_concurrent_winner(){
    for format in ["sha1","sha256"]{
        let s=Scene::new(format);s.identity();let original=index(&s.repo);
        let tree=line(git(&s.repo,&["write-tree"]));
        let candidate=line(git(&s.repo,&["commit-tree",&tree,"-m",MESSAGE]));
        let other=line(git(&s.repo,&["commit-tree",&tree,"-m","external fixture commit"]));
        let zero="0".repeat(candidate.len());assert_ne!(candidate,other);
        let confirmation=s.confirmation("compare-and-set",&original,&candidate);
        let mut ledger=Ledger::open_private(&s.db).unwrap();
        let result=ledger.submit(&confirmation).unwrap();let active=ledger.claim(result.ticket.unwrap()).unwrap();
        // Another process wins the ref, once. The original expected-zero
        // CAS must not replace it, regardless of the same candidate tree.
        git(&s.repo,&["update-ref","refs/heads/main",&other,&zero]);
        let rejected=run(&s.repo,&["update-ref","refs/heads/main",&candidate,&zero]);
        assert!(!rejected.status.success());assert_eq!(head(&s.repo).as_deref(),Some(other.as_str()));
        assert_eq!(index(&s.repo),original);s.assert_live();
        let failed=ledger.record_outcome(active,Outcome::Failed(digest(&[other.as_bytes(),&original]))).unwrap();
        assert_eq!(failed.state,State::Failed);assert!(ledger.submit(&confirmation).unwrap().ticket.is_none());
    }
}
