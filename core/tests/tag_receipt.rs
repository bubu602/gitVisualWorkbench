//! Disposable fixture-only tag transaction rehearsal. No application API,
//! source adapter or production execute permission. Intent::Branch is used
//! solely as a fixture stand-in for shared ref-lock bookkeeping; the
//! production ledger currently has no Tag intent or tag backup profile.
use gitdock_core::task_ledger::{Confirmation,Intent,Key,Ledger,Outcome,State};
use sha2::{Digest,Sha256};
use std::{fs,io::Write,path::{Path,PathBuf},process::{Command,Output,Stdio}};
mod support;

fn digest(parts:&[&[u8]])->Key{
    let mut d=Sha256::new();d.update(b"gitdock/tag-fixture/v1/");
    for v in parts{d.update((v.len() as u64).to_be_bytes());d.update(v);}Key(d.finalize().into())
}
fn run(repo:&Path,args:&[&str],input:Option<&[u8]>)->Output{
    let mut c=Command::new("git");
    for (name,_) in std::env::vars_os(){if name.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){c.env_remove(name);}}
    c.current_dir(repo).env("HOME",repo).env("XDG_CONFIG_HOME",repo)
        .env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
        .env("GIT_TERMINAL_PROMPT","0").env("GIT_ALLOW_PROTOCOL","").env("GIT_OPTIONAL_LOCKS","0")
        .env("GIT_NO_LAZY_FETCH","1")
        .args(["--no-pager","--no-replace-objects","-c","core.autocrlf=false","-c","maintenance.auto=false","-c","gc.auto=0","-c","commit.gpgsign=false","-c","tag.gpgsign=false","-c","user.name=Fixture","-c","user.email=fixture@example.invalid"])
        .args(args).stdin(if input.is_some(){Stdio::piped()}else{Stdio::null()}).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child=c.spawn().unwrap();
    if let Some(bytes)=input{child.stdin.take().unwrap().write_all(bytes).unwrap();}
    child.wait_with_output().unwrap()
}
fn git(repo:&Path,args:&[&str],input:Option<&[u8]>)->Vec<u8>{
    let out=run(repo,args,input);assert!(out.status.success(),"fixture command failed: {:?}",args);out.stdout
}
fn line(v:Vec<u8>)->String{String::from_utf8(v).unwrap().trim().into()}
fn oid(repo:&Path,reference:&str)->String{line(git(repo,&["rev-parse","--verify",reference],None))}
fn exists(repo:&Path,reference:&str)->bool{
    run(repo,&["symbolic-ref","--quiet",reference],None).status.success()||
        run(repo,&["show-ref","--verify","--quiet",reference],None).status.success()
}
fn refs(repo:&Path)->Vec<u8>{git(repo,&["for-each-ref","--format=%(refname) %(objectname) %(symref)"],None)}
fn read(repo:&Path,file:&str)->Vec<u8>{fs::read(repo.join(file)).unwrap()}
fn init(repo:&Path,format:&str){
    fs::create_dir_all(repo).unwrap();
    git(repo,&["init","-q","--template=","-b","main",&format!("--object-format={format}")],None);
}
#[derive(Clone,PartialEq,Eq,Debug)]
struct Layers{head:Vec<u8>,index:Vec<u8>,work:Vec<u8>,untracked:Vec<u8>,refs:Vec<u8>}
impl Layers{
    fn observe(repo:&Path)->Self{Self{head:read(repo,".git/HEAD"),index:read(repo,".git/index"),work:read(repo,"file.txt"),untracked:read(repo,"loose.txt"),refs:refs(repo)}}
    fn fingerprint(&self)->Key{digest(&[&self.head,&self.index,&self.work,&self.untracked,&self.refs])}
    fn unaffected(&self,other:&Self){assert_eq!(self.head,other.head);assert_eq!(self.index,other.index);assert_eq!(self.work,other.work);assert_eq!(self.untracked,other.untracked);}
}
struct Scene{root:support::TempDir,repo:PathBuf,restore:PathBuf,format:String,target:String,other:String,before:Layers,backup:Key}
impl Scene{
    fn new(format:&str)->Self{
        let root=support::TempDir::new().unwrap();
        #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;fs::set_permissions(root.path(),fs::Permissions::from_mode(0o700)).unwrap();}
        let repo=root.path().join("source");init(&repo,format);
        fs::write(repo.join("file.txt"),b"committed fixture\n").unwrap();git(&repo,&["add","--","file.txt"],None);
        git(&repo,&["commit","-qm","base"],None);let other=oid(&repo,"HEAD");
        git(&repo,&["commit","-qm","target","--allow-empty"],None);let target=oid(&repo,"HEAD");
        fs::write(repo.join("file.txt"),b"staged fixture\n").unwrap();git(&repo,&["add","--","file.txt"],None);
        fs::write(repo.join("file.txt"),b"dirty fixture\n").unwrap();fs::write(repo.join("loose.txt"),b"untracked\n").unwrap();
        // Keep staged blob independently recoverable in this fixture:
        // branch/tag bundle cannot contain otherwise unreachable index blob.
        let before=Layers::observe(&repo);
        let bundle=root.path().join("backup.bundle");let bundle_path=bundle.to_str().unwrap();
        git(&repo,&["bundle","create",bundle_path,"--all"],None);
        assert_eq!(before,Layers::observe(&repo));
        let restore=root.path().join("independent");init(&restore,format);
        git(&restore,&["bundle","verify",bundle_path],None);
        git(&restore,&["bundle","unbundle",bundle_path],None);
        let staged=git(&repo,&["show",":file.txt"],None);
        let backed_staged=line(git(&restore,&["hash-object","-w","--stdin"],Some(&staged)));
        let index_stage=git(&repo,&["ls-files","--stage","--","file.txt"],None);
        assert!(String::from_utf8(index_stage).unwrap().contains(&backed_staged));
        git(&restore,&["update-ref","refs/heads/main",&target,&"0".repeat(target.len())],None);
        for (file,bytes) in [(".git/HEAD",&before.head),(".git/index",&before.index),("file.txt",&before.work),("loose.txt",&before.untracked)]{fs::write(restore.join(file),bytes).unwrap();}
        assert_eq!(before,Layers::observe(&restore));assert_eq!(oid(&restore,"HEAD"),target);assert_eq!(git(&restore,&["show",":file.txt"],None),staged);
        let backup=digest(&[&read(root.path(),"backup.bundle"),&before.fingerprint().0,&staged]);
        Self{root,repo,restore,format:format.into(),target,other,before,backup}
    }
    fn plan(&self,name:&str,annotated:bool)->Plan{
        // Fixture-controlled names, never input text.
        assert!(matches!(name,"refs/tags/light"|"refs/tags/annotated"|"refs/tags/race"|"refs/tags/symbolic"|"refs/tags/tampered"));
        assert!(!exists(&self.repo,name));let short=name.strip_prefix("refs/tags/").unwrap();
        let payload=annotated.then(||format!("object {}\ntype commit\ntag {short}\ntagger Fixture <fixture@example.invalid> 1798502400 +0000\n\nfixture annotation\n",self.target).into_bytes());
        // Candidate tag object is constructed in independent storage, not the
        // source. mktag validates the real target, creates unsigned tag bytes.
        let expected=if let Some(bytes)=&payload{line(git(&self.restore,&["mktag"],Some(bytes)))}else{self.target.clone()};
        let fingerprint=self.before.fingerprint();let payload_key=digest(&[payload.as_deref().unwrap_or(b"")]);
        let plan=digest(&[b"plan",self.format.as_bytes(),name.as_bytes(),self.target.as_bytes(),expected.as_bytes(),&payload_key.0,&self.backup.0,&fingerprint.0]);
        let repository=digest(&[b"fixture-repository",self.format.as_bytes()]);
        // Share a fixture ref lock. This intentionally does not register a
        // new production Intent or claim to be the application resource key.
        let confirmation=Confirmation{plan,dedup:digest(&[b"dedup",&plan.0]),fingerprint,repository,intent:Intent::Branch,
            resources:vec![digest(&[b"fixture-common-ref",&repository.0])]};
        let receipt= [&plan.0[..],&fingerprint.0,&self.backup.0,&payload_key.0].concat();
        let path=self.root.path().join(format!("{short}.receipt"));
        let mut stored=fs::OpenOptions::new().write(true).create_new(true).open(&path).unwrap();
        stored.write_all(&receipt).unwrap();stored.sync_all().unwrap();drop(stored);
        Plan{name:name.into(),expected,payload,confirmation,receipt,path}
    }
    fn ledger(&self)->Ledger{let db=self.root.path().join("ledger.sqlite");if db.exists(){Ledger::open_private(&db).unwrap()}else{Ledger::create_private(&db).unwrap()}}
}
struct Plan{name:String,expected:String,payload:Option<Vec<u8>>,confirmation:Confirmation,receipt:Vec<u8>,path:PathBuf}
impl Plan{
    fn verified(&self,scene:&Scene)->bool{
        let staged=git(&scene.repo,&["show",":file.txt"],None);
        fs::read(&self.path).ok().as_deref()==Some(self.receipt.as_slice())&&
            digest(&[&read(scene.root.path(),"backup.bundle"),&scene.before.fingerprint().0,&staged])==scene.backup&&
            Layers::observe(&scene.restore)==scene.before&&git(&scene.restore,&["show",":file.txt"],None)==staged&&
            oid(&scene.restore,"HEAD")==scene.target&&
            self.payload.as_ref().map(|bytes|git(&scene.restore,&["cat-file","tag",&self.expected],None)==*bytes).unwrap_or(true)&&
            Layers::observe(&scene.repo)==scene.before&&!exists(&scene.repo,&self.name)&&oid(&scene.repo,"HEAD")==scene.target
    }
    fn materialize(&self,scene:&Scene){
        if let Some(bytes)=&self.payload{
            let actual=line(git(&scene.repo,&["mktag"],Some(bytes)));assert_eq!(actual,self.expected);
        }
    }
    fn publish(&self,scene:&Scene)->bool{
        // An unresolved symbolic ref can be invisible to show-ref and
        // expected-zero alone need not prove literal absence. This guard
        // detects an existing symref, but is not an OS/backend atomic lock.
        if run(&scene.repo,&["symbolic-ref","--quiet",&self.name],None).status.success(){return false;}
        let zero="0".repeat(self.expected.len());
        run(&scene.repo,&["update-ref","--no-deref",&self.name,&self.expected,&zero],None).status.success()
    }
    fn exact_readback(&self,scene:&Scene)->Key{
        assert_eq!(oid(&scene.repo,&self.name),self.expected);
        assert_eq!(oid(&scene.repo,&format!("{}^{{commit}}",self.name)),scene.target);
        if let Some(bytes)=&self.payload{assert_eq!(git(&scene.repo,&["cat-file","tag",&self.expected],None),*bytes);}
        scene.before.unaffected(&Layers::observe(&scene.repo));
        let actual=refs(&scene.repo);let mut expected=String::from_utf8(scene.before.refs.clone()).unwrap().lines().map(str::to_owned).collect::<Vec<_>>();
        expected.push(format!("{} {} ",self.name,self.expected));expected.sort();
        assert_eq!(actual,format!("{}\n",expected.join("\n")).into_bytes());
        digest(&[&self.receipt,&actual,self.expected.as_bytes()])
    }
}

#[test]
fn tag_candidates_backup_cas_and_lost_receipt_are_one_shot(){
    for format in ["sha1","sha256"]{for annotated in [false,true]{
        let s=Scene::new(format);let p=s.plan(if annotated{"refs/tags/annotated"}else{"refs/tags/light"},annotated);
        assert!(!exists(&s.restore,&p.name));assert!(!exists(&s.repo,&p.name));
        if annotated{assert!(!run(&s.repo,&["cat-file","-e",&p.expected],None).status.success());}
        let mut ledger=s.ledger();assert!(p.verified(&s));let submitted=ledger.submit(&p.confirmation).unwrap();
        let running=ledger.claim(submitted.ticket.unwrap()).unwrap();assert!(p.verified(&s));p.materialize(&s);assert!(p.verified(&s));assert!(p.publish(&s));
        assert_eq!(ledger.record_outcome(running,Outcome::Unknown).unwrap().state,State::Unknown);drop(ledger);
        let mut ledger=s.ledger();let duplicate=ledger.submit(&p.confirmation).unwrap();assert!(duplicate.ticket.is_none());
        let evidence=p.exact_readback(&s);assert_eq!(ledger.reconcile_after_verification(duplicate.task,Outcome::Completed(evidence)).unwrap().state,State::Completed);
        assert!(ledger.submit(&p.confirmation).unwrap().ticket.is_none());assert!(!p.publish(&s)); // zero-CAS cannot replay.
        assert_eq!(p.exact_readback(&s),evidence);
    }}
}

#[test]
fn tag_race_symref_and_tampered_receipt_never_overwrite(){
    for format in ["sha1","sha256"]{
        let s=Scene::new(format);let p=s.plan("refs/tags/race",true);let mut ledger=s.ledger();
        let ticket=ledger.submit(&p.confirmation).unwrap().ticket.unwrap();let running=ledger.claim(ticket).unwrap();
        assert!(p.verified(&s));p.materialize(&s);
        // Another writer wins after preflight; never overwrite it.
        git(&s.repo,&["update-ref","--no-deref",&p.name,&s.other,&"0".repeat(s.other.len())],None);
        assert!(!p.publish(&s));assert_eq!(oid(&s.repo,&p.name),s.other);s.before.unaffected(&Layers::observe(&s.repo));
        let loser=ledger.record_outcome(running,Outcome::Failed(digest(&[b"rejected",s.other.as_bytes()]))).unwrap();
        assert_eq!(loser.state,State::Failed);assert!(ledger.submit(&p.confirmation).unwrap().ticket.is_none());
        let scene=Scene::new(format);let q=scene.plan("refs/tags/symbolic",false);
        git(&scene.repo,&["symbolic-ref",&q.name,"refs/heads/main"],None);
        assert!(!q.publish(&scene));assert_eq!(oid(&scene.repo,"HEAD"),scene.target);
        assert_eq!(line(git(&scene.repo,&["symbolic-ref",&q.name],None)),"refs/heads/main");
        let scene=Scene::new(format);let dangling=scene.plan("refs/tags/symbolic",false);
        git(&scene.repo,&["symbolic-ref",&dangling.name,"refs/heads/missing"],None);
        assert!(!run(&scene.repo,&["show-ref","--verify","--quiet",&dangling.name],None).status.success());
        assert!(!dangling.verified(&scene));assert!(!dangling.publish(&scene));
        assert_eq!(line(git(&scene.repo,&["symbolic-ref",&dangling.name],None)),"refs/heads/missing");
        assert_eq!(oid(&scene.repo,"HEAD"),scene.target);
        // Positive control: record real Git's zero-CAS behavior on the
        // dangling ref in this disposable scene only. Different versions
        // may refuse or replace it, so neither behavior is an application
        // guarantee. In both cases the referent remains absent.
        let raw=run(&scene.repo,&["update-ref","--no-deref",&dangling.name,&dangling.expected,&"0".repeat(dangling.expected.len())],None);
        println!("fixture dangling symref raw zero-CAS accepted: {}",raw.status.success());
        assert!(!exists(&scene.repo,"refs/heads/missing"));
        let scene=Scene::new(format);let bad=scene.plan("refs/tags/tampered",false);
        fs::write(&bad.path,b"tampered").unwrap();assert!(!bad.verified(&scene));assert!(!exists(&scene.repo,&bad.name));
        assert_eq!(scene.before,Layers::observe(&scene.repo));
        let scene=Scene::new(format);let damaged=scene.plan("refs/tags/tampered",true);
        fs::write(scene.restore.join("file.txt"),b"damaged independent backup").unwrap();
        assert!(!damaged.verified(&scene));assert!(!exists(&scene.repo,&damaged.name));
        assert_eq!(scene.before,Layers::observe(&scene.repo));
    }
}
