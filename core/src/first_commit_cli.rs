//! Internal files-backend publication gate. Not wired to IPC or a user repo.
//! Assumes a trusted Git executable, trusted enrolled repository, isolated
//! process environment and independently verified candidate already imported.
//! No capability to create a confirmation, import objects or replay receipts.
//! A caller must retain its own index/resource lease across this operation.
use crate::{first_commit::CommitStamp, index_transaction::{Error, Publication, Result}, process_isolation::{self, Isolation}};
use sha2::{Digest,Sha256};
use std::{fs,io::Read,os::unix::fs::MetadataExt,path::{Path,PathBuf},process::Stdio,time::Duration};
use tokio::{io::{AsyncReadExt,AsyncWriteExt},process::{Child,Command},time::timeout};

const LIMIT:u64=16*1024*1024;
const WAIT:Duration=Duration::from_secs(10);
type Identity=(u64,u64);
fn directory(p:&Path)->Result<Identity>{
    let m=fs::symlink_metadata(p).map_err(|_|Error::Unverified)?;
    if !m.is_dir(){return Err(Error::Unsupported);}
    Ok((m.dev(),m.ino()))
}
fn regular(p:&Path)->Result<(Identity,Vec<u8>)>{
    use std::os::unix::fs::OpenOptionsExt;
    let mut f=fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(p).map_err(|_|Error::Unverified)?;
    let m=f.metadata().map_err(|_|Error::Unverified)?;
    if !m.is_file()||m.nlink()!=1||m.len()>LIMIT{return Err(Error::Unsupported);}
    let mut bytes=Vec::new();(&mut f).take(LIMIT+1).read_to_end(&mut bytes).map_err(|_|Error::Unverified)?;
    let n=fs::symlink_metadata(p).map_err(|_|Error::Unverified)?;
    if bytes.len() as u64>LIMIT||!n.is_file()||(m.dev(),m.ino())!=(n.dev(),n.ino())||m.len()!=n.len()||
        m.mtime()!=n.mtime()||m.mtime_nsec()!=n.mtime_nsec()||m.ctime()!=n.ctime()||m.ctime_nsec()!=n.ctime_nsec(){return Err(Error::Stale);}
    Ok(((m.dev(),m.ino()),bytes))
}

#[derive(Clone,PartialEq,Eq)]
struct Snapshot{
    root:Identity, common:Identity, heads:Identity, objects:Identity,
    config:[u8;32], index:Identity,index_digest:[u8;32], head:Vec<u8>,
}
impl Snapshot{
    fn read(root:&Path)->Result<Self>{
        let g=root.join(".git");
        let (index,raw)=regular(&g.join("index"))?;
        let (_,config)=regular(&g.join("config"))?;
        // This initial gate supports ordinary local files-backend repositories.
        // It does not yet establish complete eligibility (hooks/filters/etc).
        if g.join("reftable").exists()||g.join("commondir").exists()||g.join("worktrees").exists()||g.join("objects/info/alternates").exists(){
            return Err(Error::Unsupported);
        }
        let (_,head)=regular(&g.join("HEAD"))?;
        Ok(Self{root:directory(root)?,common:directory(&g)?,heads:directory(&g.join("refs/heads"))?,
            objects:directory(&g.join("objects"))?,config:Sha256::digest(config).into(),
            index,index_digest:Sha256::digest(raw).into(),head})
    }
}

fn absent(p:&Path)->Result<()>{
    match fs::symlink_metadata(p){Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),Ok(_)=>Err(Error::Busy),Err(_)=>Err(Error::Unverified)}
}
fn leaf(name:&str)->Result<()>{
    if name.is_empty()||name.len()>80||name.starts_with('-')||name.starts_with('.')||name.ends_with('.')||
        name.contains("..")||name.to_ascii_lowercase().ends_with(".lock")||
        !name.bytes().all(|c|c.is_ascii_alphanumeric()||b"-_.".contains(&c)){return Err(Error::Unsupported);}
    Ok(())
}

// Existing logs must never be treated as a disposable side effect of
// native ref verification. Capture bounded exact bytes and physical identity.
#[derive(Clone,PartialEq,Eq)]
pub(crate) struct RefLogSnapshot{head:Option<(Identity,Vec<u8>)>,main:Option<(Identity,Vec<u8>)>}
fn optional_log(path:&Path)->Result<Option<(Identity,Vec<u8>)>>{
    match fs::symlink_metadata(path){Ok(_)=>Ok(Some(regular(path)?)),Err(e)if e.kind()==std::io::ErrorKind::NotFound=>Ok(None),Err(_)=>Err(Error::Unverified)}
}
fn log_binding(v:&Option<(Identity,Vec<u8>)>)->Vec<u8>{
    let mut b=Vec::new();
    if let Some((id,raw))=v{b.push(1);b.extend(id.0.to_be_bytes());b.extend(id.1.to_be_bytes());b.extend((raw.len() as u64).to_be_bytes());b.extend(Sha256::digest(raw));}
    else{b.resize(57,0);}b
}
impl RefLogSnapshot{
    pub(crate) fn read(root:&Path)->Result<Self>{
        let g=root.join(".git");Ok(Self{head:optional_log(&g.join("logs/HEAD"))?,main:optional_log(&g.join("logs/refs/heads/main"))?})
    }
    pub(crate) fn same(&self,root:&Path)->Result<()>{if Self::read(root)?!=*self{return Err(Error::Stale);}Ok(())}
    // This small app-owned lineage and strict no-log ordinary profile must
    // not continue from a known invalid live-tip reflog (including the
    // native verify-main zero-new-oid defect). Older unknown/corrupt logs
    // are preserved and refused, not silently repaired.
    pub(crate) fn valid_tip(&self,oid:&str)->bool{
        let valid=|log:&Option<(Identity,Vec<u8>)>|{
            let Some((_,raw))=log else{return true;};
            let Some(body)=raw.strip_suffix(b"\n")else{return false;};
            let mut last=None;
            for row in body.split(|b|*b==b'\n'){
                let mut f=row.splitn(3,|b|*b==b' ');
                let Some(old)=f.next()else{return false;};let Some(new)=f.next()else{return false;};
                let hex=|v:&[u8]|v.len()==oid.len()&&v.iter().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(b));
                if !hex(old)||!hex(new)||new.iter().all(|b|*b==b'0')||f.next().is_none(){return false;}
                last=Some(new);
            }
            last==Some(oid.as_bytes())
        };
        matches!(oid.len(),40|64)&&valid(&self.head)&&valid(&self.main)
    }
    pub(crate) fn head_binding(&self)->Vec<u8>{log_binding(&self.head)}
    pub(crate) fn main_binding(&self)->Vec<u8>{log_binding(&self.main)}
    pub(crate) fn seal(&self)->[u8;32]{Sha256::digest([self.head_binding(),self.main_binding()].concat()).into()}
    pub(crate) fn check_head_after(&self,root:&Path,oid:&str)->Result<()>{
        let after=Self::read(root)?;
        if self.main!=after.main||!after.valid_tip(oid)||!after.head_matches_after(&self.head_binding(),oid){return Err(Error::Stale);}Ok(())
    }
    pub(crate) fn head_matches_after(&self,before:&[u8],oid:&str)->bool{
        if before.len()!=57{return false;}
        if before[0]==0{return before.iter().all(|b|*b==0)&&self.head.is_none();}
        if before[0]!=1{return false;}
        let Some((id,raw))=&self.head else{return false;};
        let len=match <[u8;8]>::try_from(&before[17..25]){Ok(v)=>u64::from_be_bytes(v),Err(_)=>return false};
        let Ok(len)=usize::try_from(len)else{return false;};
        if len>raw.len()||id.0.to_be_bytes()!=before[1..9]||id.1.to_be_bytes()!=before[9..17]||Sha256::digest(&raw[..len]).as_slice()!=&before[25..57]{return false;}
        let line=&raw[len..];let prefix=format!("{oid} {oid} GitDock Owned <owned@example.invalid> ");
        let Some(date)=line.strip_prefix(prefix.as_bytes()).and_then(|x|x.strip_suffix(b"\tGitDock same-tip navigation\n"))else{return false;};
        let mut fields=date.split(|b|*b==b' ');let Some(seconds)=fields.next()else{return false;};let Some(zone)=fields.next()else{return false;};
        !seconds.is_empty()&&seconds.iter().all(|b|b.is_ascii_digit())&&zone.len()==5&&(zone[0]==b'+'||zone[0]==b'-')&&zone[1..].iter().all(|b|b.is_ascii_digit())&&fields.next().is_none()
    }

}
/// Index exclusion for the trusted, enrolled files backend. Never acquires
/// an existing lock. Held open through ref publication; Drop only removes the
/// same empty lock under the same repository identity. Hostile same-user
/// pathname replacement is outside this intermediate gate's trust boundary.
pub(crate) struct IndexLease{
    root:PathBuf, common:Identity, identity:Identity, _handle:fs::File,
}
impl IndexLease{
    pub(crate) fn acquire(root:&Path)->Result<Self>{
        let g=root.join(".git");let common=directory(&g)?;
        let lock=g.join("index.lock");
        let handle=fs::OpenOptions::new().create_new(true).write(true).open(&lock)
            .map_err(|e|if e.kind()==std::io::ErrorKind::AlreadyExists{Error::Busy}else{Error::Unverified})?;
        let m=handle.metadata().map_err(|_|Error::Unverified)?;
        Ok(Self{root:root.into(),common,identity:(m.dev(),m.ino()),_handle:handle})
    }
    fn verify(&self)->Result<()>{
        if directory(&self.root.join(".git"))?!=self.common{return Err(Error::Stale);}
        let (id,bytes)=regular(&self.root.join(".git/index.lock"))?;
        if id!=self.identity||!bytes.is_empty(){return Err(Error::Stale);}Ok(())
    }
}
impl Drop for IndexLease{
    fn drop(&mut self){
        if self.verify().is_ok(){let _=fs::remove_file(self.root.join(".git/index.lock"));}
    }
}
/// Trusted prepublication state. The caller must separately verify the full
/// manifest, index tree, restored candidate and persisted receipt; this gate
/// additionally pins physical identities and exact HEAD/index bytes.
pub(crate) struct AbsentCreate<'a>{
    root:PathBuf, executable:PathBuf, branch:String, oid:String, before:Snapshot, identity:Option<(String,String)>,
    lease:&'a IndexLease,
}
impl<'a> AbsentCreate<'a>{
    pub(crate) fn pin(root:&Path,executable:&Path,branch:&str,candidate:&CommitStamp,lease:&'a IndexLease)->Result<Self>{
        leaf(branch)?;
        if !root.is_absolute()||!executable.is_absolute()||fs::canonicalize(root).map_err(|_|Error::Unverified)?!=root{return Err(Error::Unsupported);}
        let format=match candidate.oid.len(){40=>crate::backup_manifest::ObjectFormat::Sha1,64=>crate::backup_manifest::ObjectFormat::Sha256,_=>return Err(Error::Invalid)};
        candidate.validate(format)?;if candidate.parents!=0{return Err(Error::Unsupported);}
        let before=Snapshot::read(root)?;
        if before.head!=format!("ref: refs/heads/{branch}\n").as_bytes(){return Err(Error::Stale);}
        let g=root.join(".git");if lease.root!=root{return Err(Error::Stale);}lease.verify()?;
        // Require an index lease supplied by the outer typed coordinator;
        // identity is checked again after ref prepare. This primitive never
        // creates or deletes source lock files.
        absent(&g.join("HEAD.lock"))?;
        absent(&g.join("refs/heads").join(format!("{branch}.lock")))?;
        absent(&g.join("refs/heads").join(branch))?;
        Ok(Self{root:root.into(),executable:executable.into(),branch:branch.into(),oid:String::from_utf8(candidate.oid.clone()).map_err(|_|Error::Invalid)?,before,identity:None,lease})
    }
    pub(crate) fn explicit_reflog_identity(mut self,name:&str,email:&str)->Result<Self>{
        if name.is_empty()||name.len()>80||name.trim()!=name||!name.bytes().all(|b|b.is_ascii_alphanumeric()||b" ._-'".contains(&b))||
            email.len()>128||email.split('@').count()!=2||email.starts_with('@')||email.ends_with('@')||!email.bytes().all(|b|b.is_ascii_alphanumeric()||b"._+-@".contains(&b)){return Err(Error::Invalid);}
        self.identity=Some((name.into(),email.into()));Ok(self)
    }
    fn recheck(&self)->Result<()>{
        self.lease.verify()?;if Snapshot::read(&self.root)?!=self.before{return Err(Error::Stale);}
        Ok(())
    }
    pub(crate) async fn prepare(self)->Result<PreparedCreate<'a>>{
        self.recheck()?;
        let mut cmd=Command::new(&self.executable);
        cmd.env_clear().env("HOME",&self.root).env("LC_ALL","C").env("GIT_CONFIG_NOSYSTEM","1")
            .env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_TERMINAL_PROMPT","0").env("GIT_ALLOW_PROTOCOL","")
            .current_dir(&self.root).args(["--no-pager","-c","maintenance.auto=false","-c","gc.auto=0","-c","core.hooksPath=/dev/null","update-ref","--stdin"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        if let Some((name,email))=&self.identity{cmd.env("GIT_COMMITTER_NAME",name).env("GIT_COMMITTER_EMAIL",email).env("GIT_AUTHOR_NAME",name).env("GIT_AUTHOR_EMAIL",email);}
        let (child,isolation)=process_isolation::spawn(cmd).await.map_err(|_|Error::Unverified)?;
        let mut tx=PreparedCreate{pinned:self,child,isolation,locks:None};
        let command=format!("start\noption no-deref\ncreate refs/heads/{} {}\nprepare\n",tx.pinned.branch,tx.pinned.oid);
        let prepared=tx.exchange(&command,b"start: ok\nprepare: ok\n").await;
        if prepared.is_err(){tx.abort().await;return Err(Error::Unverified);}
        let checks=(||{
            tx.pinned.recheck()?;
            // Git's files backend locks HEAD as part of updating its referent.
            // Never assume that behaviour: prove both locks actually exist,
            // and only then read pinned symbolic HEAD, index and identity.
            let g=tx.pinned.root.join(".git");
            let head=regular(&g.join("HEAD.lock"))?.0;
            let branch=regular(&g.join("refs/heads").join(format!("{}.lock",tx.pinned.branch)))?.0;
            tx.pinned.recheck()?;
            Ok((head,branch))
        })();
        match checks{Ok(locks)=>{tx.locks=Some(locks);Ok(tx)},Err(e)=>{tx.abort().await;Err(e)}}
    }
}
pub(crate) struct PreparedCreate<'a>{pinned:AbsentCreate<'a>,isolation:Isolation,child:Child,locks:Option<(Identity,Identity)>}
impl PreparedCreate<'_>{
    async fn exchange(&mut self,command:&str,expected:&[u8])->Result<()>{
        timeout(WAIT,async{
            self.child.stdin.as_mut().ok_or(Error::Unverified)?.write_all(command.as_bytes()).await.map_err(|_|Error::Unverified)?;
            let mut out=vec![0;expected.len()];
            self.child.stdout.as_mut().ok_or(Error::Unverified)?.read_exact(&mut out).await.map_err(|_|Error::Unverified)?;
            if out!=expected{return Err(Error::Unverified);}Ok(())
        }).await.map_err(|_|Error::Unverified)?
    }
    async fn stop(&mut self)->bool{
        self.child.stdin.take();
        match timeout(WAIT,self.isolation.wait(&mut self.child)).await{Ok(Ok(s))=>s.success(),_=>{let _=self.isolation.stop();false}}
    }
    pub(crate) async fn abort(mut self){
        let _=self.exchange("abort\n",b"abort: ok\n").await;self.stop().await;
    }
    pub(crate) fn verify_locks(&self)->Result<()>{
        self.pinned.recheck()?;
        let g=self.pinned.root.join(".git");
        let seen=(regular(&g.join("HEAD.lock"))?.0,regular(&g.join("refs/heads").join(format!("{}.lock",self.pinned.branch)))?.0);
        if Some(seen)!=self.locks{return Err(Error::Stale);}Ok(())
    }
    /// The outer coordinator must recheck backup, ledger cancellation and all
    /// observed logical layers here BEFORE calling commit. Any lost response
    /// after sending commit is Unknown; never retry or delete locks.
    pub(crate) async fn commit(mut self)->Publication{
        if self.verify_locks().is_err(){self.abort().await;return Publication::Unknown;}
        let response=self.exchange("commit\n",b"commit: ok\n").await;
        let stopped=self.stop().await;
        if response.is_ok()&&stopped{Publication::Published}else{Publication::Unknown}
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::task_ledger::Key;
    use std::{io::Write,process::{Command as SyncCommand,Output}};
    struct Fixture{lease:IndexLease,temp:tempfile::TempDir,git:PathBuf,stamp:CommitStamp,pack:Vec<u8>}
    fn exe()->PathBuf{
        std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|p|p.join("git"))
            .find(|p|p.is_absolute()&&p.is_file()).unwrap()
    }
    fn run(git:&Path,root:&Path,args:&[&str],input:&[u8])->Output{
        let mut cmd=SyncCommand::new(git);
        cmd.current_dir(root).env_clear().env("HOME",root).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null")
            .env("GIT_ALLOW_PROTOCOL","").args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut p=cmd.spawn().unwrap();
        if !input.is_empty(){p.stdin.as_mut().unwrap().write_all(input).unwrap();}
        p.wait_with_output().unwrap()
    }
    fn ok(git:&Path,r:&Path,a:&[&str],i:&[u8])->Vec<u8>{
        let o=run(git,r,a,i);assert!(o.status.success(),"{:?}: {}",a,String::from_utf8_lossy(&o.stderr));o.stdout
    }
    impl Fixture{
        fn new(format:&str)->Self{Self::create(format,true)}
        fn create(format:&str,import:bool)->Self{
            let git=exe();let temp=tempfile::tempdir().unwrap();let root=temp.path();
            ok(&git,root,&["init","-q","--template=","-b","main",&format!("--object-format={format}")],b"");
            fs::write(root.join("tracked"),b"staged\n").unwrap();
            ok(&git,root,&["add","--","tracked"],b"");
            fs::write(root.join("tracked"),b"dirty\n").unwrap();
            let original=fs::read(root.join(".git/index")).unwrap();
            // Copy complete staged tree into a distinct independently initialized
            // repository, build its first commit there, and import exact objects
            // with native Git plumbing. This candidate initialization is fixture
            // setup, NOT yet a production object-publication coordinator.
            let scratch=tempfile::tempdir().unwrap();let d=scratch.path();
            ok(&git,d,&["init","-q","--template=","-b","main",&format!("--object-format={format}")],b"");
            let entries=ok(&git,root,&["ls-files","--stage","-z"],b"");
            let mut blobs=entries.split(|b|*b==0).filter(|s|!s.is_empty());
            let entry=String::from_utf8(blobs.next().unwrap().to_vec()).unwrap();
            assert!(blobs.next().is_none());
            let old=entry.split_whitespace().nth(1).unwrap();
            let bytes=ok(&git,root,&["cat-file","blob",old],b"");
            let new=ok(&git,d,&["hash-object","-w","--stdin"],&bytes);
            assert_eq!(new.strip_suffix(b"\n").unwrap(),old.as_bytes());
            ok(&git,d,&["update-index","--add","--cacheinfo",&format!("100644,{old},tracked")],b"");
            let tree=String::from_utf8(ok(&git,d,&["write-tree"],b"")).unwrap().trim_end().to_owned();
            let payload=format!("tree {tree}\nauthor Fixture <f@example.invalid> 1600000000 +0000\ncommitter Fixture <f@example.invalid> 1600000000 +0000\n\nfirst\n");
            let oid=String::from_utf8(ok(&git,d,&["hash-object","-w","-t","commit","--stdin"],payload.as_bytes())).unwrap().trim_end().to_owned();
            let pack=ok(&git,d,&["pack-objects","--stdout","--revs"],format!("{oid}\n").as_bytes());
            if import{ok(&git,root,&["unpack-objects"],&pack);}
            assert_eq!(fs::read(root.join(".git/index")).unwrap(),original);
            if import{assert_eq!(ok(&git,root,&["cat-file","commit",&oid],b""),payload.as_bytes());}
            // Index lease in this fixture only. Production adapter must own
            // capability-pinned lock creation, exclusive resource coordination,
            // and safe removal of its own index lock.
            let lease=IndexLease::acquire(&fs::canonicalize(root).unwrap()).unwrap();
            let stamp=CommitStamp{oid:oid.into_bytes(),tree_oid:tree.into_bytes(),
                payload_digest:Key(Sha256::digest(payload.as_bytes()).into()),message_digest:Key(Sha256::digest(b"first\n").into()),parents:0};
            Fixture{lease,temp,git,stamp,pack}
        }
        fn root(&self)->&Path{self.temp.path()}
        fn pin(&self)->Result<AbsentCreate<'_>>{AbsentCreate::pin(&fs::canonicalize(self.root()).unwrap(),&self.git,"main",&self.stamp,&self.lease)}
        fn head(&self)->Output{run(&self.git,self.root(),&["rev-parse","--verify","HEAD"],b"")}
    }
    #[tokio::test]
    async fn prepared_git_transaction_locks_symbolic_head_and_ref_then_commits(){
        for format in ["sha1","sha256"]{
            let f=Fixture::new(format);let original=fs::read(f.root().join(".git/index")).unwrap();
            let p=f.pin().unwrap().prepare().await.unwrap();
            assert!(p.verify_locks().is_ok());
            assert!(matches!(IndexLease::acquire(&fs::canonicalize(f.root()).unwrap()),Err(Error::Busy)));
            assert!(!run(&f.git,f.root(),&["symbolic-ref","HEAD","refs/heads/other"],b"").status.success());
            let oid=std::str::from_utf8(&f.stamp.oid).unwrap();
            assert!(!run(&f.git,f.root(),&["update-ref","refs/heads/main",oid,""],b"").status.success());
            assert!(matches!(p.commit().await,Publication::Published));
            assert_eq!(f.head().stdout.strip_suffix(b"\n").unwrap(),f.stamp.oid);
            assert_eq!(fs::read(f.root().join(".git/index")).unwrap(),original);
            assert_eq!(fs::read(f.root().join("tracked")).unwrap(),b"dirty\n");
            assert!(f.pin().is_err());
        }
    }
    #[tokio::test]
    async fn stale_or_competing_head_aborts_without_overwriting(){
        for format in ["sha1","sha256"]{for fault in ["winner","head","symbolic-target","stale-index","abort","foreign-lock"]{
            let f=Fixture::new(format);let pin=f.pin().unwrap();
            if fault=="winner"{
                ok(&f.git,f.root(),&["update-ref","refs/heads/main",std::str::from_utf8(&f.stamp.oid).unwrap(),""],b"");
                assert!(pin.prepare().await.is_err());assert!(f.head().status.success());continue;
            }
            if fault=="head"{
                ok(&f.git,f.root(),&["symbolic-ref","HEAD","refs/heads/other"],b"");
                assert!(pin.prepare().await.is_err());assert!(!f.head().status.success());continue;
            }
            if fault=="symbolic-target"{
                ok(&f.git,f.root(),&["symbolic-ref","refs/heads/main","refs/heads/else"],b"");
                assert!(pin.prepare().await.is_err());assert!(!f.head().status.success());
                assert_eq!(ok(&f.git,f.root(),&["symbolic-ref","refs/heads/main"],b""),b"refs/heads/else\n");
                continue;
            }
            if fault=="foreign-lock"{
                let lock=f.root().join(".git/HEAD.lock");fs::write(&lock,b"foreign").unwrap();
                assert!(pin.prepare().await.is_err());assert_eq!(fs::read(lock).unwrap(),b"foreign");continue;
            }
            let p=pin.prepare().await.unwrap();
            if fault=="stale-index"{
                // Deliberate abnormal external modification inside fixture.
                fs::write(f.root().join(".git/index"),b"changed").unwrap();
                assert!(matches!(p.commit().await,Publication::Unknown));
            }else{p.abort().await;}
            assert!(!f.head().status.success());
            assert!(!f.root().join(".git/HEAD.lock").exists());
        }}
    }

    // Adapter rehearsal through the existing first_commit state machine,
    // durable store, independently rebuilt archive and real Git ref gate.
    use crate::{backup_archive::{Archive,write_archive},backup_manifest as bm,first_commit as fc,
        task_ledger::{Ledger,Task},task_store::{Store,RecordSpec,Kind},
        unborn_restore::{UnbornImage,UnbornRestoreTarget,restore_unborn}};
    use std::{io::Cursor,collections::BTreeMap,os::unix::fs::PermissionsExt};
    fn identity(root:&Path)->(Key,Key){
        fn key(id:Identity)->Key{let mut d=Sha256::new();d.update(id.0.to_be_bytes());d.update(id.1.to_be_bytes());Key(d.finalize().into())}
        (key(directory(&root.join(".git")).unwrap()),key(directory(root).unwrap()))
    }
    fn key(bytes:&[u8])->Key{Key(Sha256::digest(bytes).into())}
    fn content(bytes:&[u8])->bm::ContentRef{bm::ContentRef{length:bytes.len() as u64,digest:key(bytes).0.to_vec()}}
    fn capture(git:&Path,root:&Path)->(fc::Image,BTreeMap<Vec<u8>,Vec<u8>>){
        let (repository,tree)=identity(root);
        let format=ok(git,root,&["rev-parse","--show-object-format"],b"");
        let object_format=if format==b"sha1\n"{bm::ObjectFormat::Sha1}else{assert_eq!(format,b"sha256\n");bm::ObjectFormat::Sha256};
        let head_ref=ok(git,root,&["symbolic-ref","HEAD"],b"");assert_eq!(head_ref,b"refs/heads/main\n");
        let h=run(git,root,&["rev-parse","--verify","HEAD"],b"");
        let head_oid=if h.status.success(){h.stdout.strip_suffix(b"\n").unwrap().to_vec()}else{vec![]};
        let refs=ok(git,root,&["for-each-ref","--format=%(refname) %(objectname)"],b"");
        let refs=if head_oid.is_empty(){assert!(refs.is_empty());vec![]}else{
            assert_eq!(refs,[b"refs/heads/main ".as_slice(),&head_oid,b"\n"].concat());
            vec![bm::RefState{name:b"refs/heads/main".to_vec(),oid:head_oid.clone()}]
        };
        let rows=ok(git,root,&["ls-files","--stage","-z"],b"");let row=std::str::from_utf8(rows.strip_suffix(b"\0").unwrap()).unwrap();
        let parts:Vec<_>=row.split_whitespace().collect();assert_eq!(parts.len(),4);assert_eq!((parts[0],parts[2],parts[3]),("100644","0","tracked"));
        let blob=ok(git,root,&["cat-file","blob",parts[1]],b"");
        let live=fs::read(root.join("tracked")).unwrap();
        let mode=fs::metadata(root.join("tracked")).unwrap().permissions().mode()&0o777;
        let manifest=bm::Manifest{version:if head_oid.is_empty(){bm::UNBORN_VERSION}else{1},object_format:object_format as i32,
            platform:bm::Platform::Unix as i32,head_oid:head_oid.clone(),target_oid:head_oid.clone(),head_ref:b"refs/heads/main".to_vec(),refs,
            index:vec![bm::IndexEntry{path_key:b"tracked".to_vec(),mode:0o100644,oid:parts[1].as_bytes().to_vec(),blob:Some(content(&blob))}],
            worktree:vec![bm::WorktreeEntry{path_key:b"tracked".to_vec(),kind:bm::EntryKind::Regular as i32,mode,content:Some(content(&live))}],..Default::default()};
        let commit=if head_oid.is_empty(){None}else{let raw=ok(git,root,&["cat-file","commit",std::str::from_utf8(&head_oid).unwrap()],b"");
            let split=raw.windows(2).position(|b|b==b"\n\n").unwrap();
            let tree_oid=raw.split(|b|*b==b'\n').next().unwrap().strip_prefix(b"tree ").unwrap().to_vec();
            let parents=raw[..split].split(|b|*b==b'\n').filter(|l|l.starts_with(b"parent ")).count() as u32;
            Some(CommitStamp{oid:head_oid,tree_oid,payload_digest:key(&raw),message_digest:key(&raw[split+2..]),parents})};
        let objects=BTreeMap::from([(key(&blob).0.to_vec(),blob),(key(&live).0.to_vec(),live)]);
        (fc::Image{repository,tree,safeguards:key(&fs::read(root.join(".git/config")).unwrap()),index_image:key(&fs::read(root.join(".git/index")).unwrap()),catalog:manifest,commit},objects)
    }
    struct Restore{git:PathBuf,temp:tempfile::TempDir}
    impl UnbornRestoreTarget for Restore{
        fn identity(&self)->Result<(Key,Key)>{Ok(identity(self.temp.path()))}
        fn add_index(&mut self,e:&bm::IndexEntry,data:&[u8])->Result<()>{
            let id=ok(&self.git,self.temp.path(),&["hash-object","-w","--stdin"],data);assert_eq!(id.strip_suffix(b"\n").unwrap(),e.oid);
            let id=std::str::from_utf8(&e.oid).unwrap();
            ok(&self.git,self.temp.path(),&["update-index","--add","--cacheinfo",&format!("100644,{id},tracked")],b"");Ok(())
        }
        fn create_worktree(&mut self,e:&bm::WorktreeEntry,data:Option<&[u8]>)->Result<()>{
            assert_eq!(e.path_key,b"tracked");let p=self.temp.path().join("tracked");fs::write(&p,data.unwrap()).unwrap();
            fs::set_permissions(p,fs::Permissions::from_mode(e.mode)).unwrap();Ok(())
        }
        fn read_back(self)->Result<UnbornImage>{let (i,_)=capture(&self.git,self.temp.path());Ok(UnbornImage{repository:i.repository,tree:i.tree,catalog:i.catalog})}
    }
    fn spec(kind:Kind,id:Key,bytes:&[u8])->RecordSpec{RecordSpec{kind,id,len:bytes.len() as u64,digest:key(bytes)}}
    struct Guard<'a>{f:&'a Fixture,store:&'a Store,archive:RecordSpec}
    impl fc::RecoveryGuard for Guard<'_>{
        fn verify_backup(&self,r:&fc::Receipt)->Result<fc::CheckedBackup>{r.recheck_backup(self.store.read(self.archive,||false).map_err(|_|Error::Unverified)?,||false)}
        fn observe_after_stop(&self,_:Task)->Result<fc::Image>{Ok(capture(&self.f.git,self.f.root()).0)}
    }
    struct Publisher<'a>{guard:Guard<'a>,expected:Key,loss:bool}
    impl fc::LockedFirstCommit for Publisher<'_>{
        fn observe(&self)->Result<fc::Image>{Ok(capture(&self.guard.f.git,self.guard.f.root()).0)}
        fn verify_backup(&self,r:&fc::Receipt)->Result<fc::CheckedBackup>{fc::RecoveryGuard::verify_backup(&self.guard,r)}
        fn prepare(&mut self,c:&CommitStamp)->Result<()>{
            // Active has already claimed the permit and verified archive and
            // before-image. Import objects from the reviewed independent pack
            // at publication time, not merely for preview.
            assert!(c==&self.guard.f.stamp);
            if self.observe()?.fingerprint()?!=self.expected{return Err(Error::Stale);}
            Ok(())
        }
        fn publish(self)->Publication{
            let f=self.guard.f;
            let output=run(&f.git,f.root(),&["unpack-objects"],&f.pack);
            if !output.status.success(){return Publication::Unknown;}
            let oid=std::str::from_utf8(&f.stamp.oid).unwrap();
            let raw=ok(&f.git,f.root(),&["cat-file","commit",oid],b"");
            assert_eq!(key(&raw),f.stamp.payload_digest);
            let head=ok(&f.git,f.root(),&["ls-tree","-r","-z",std::str::from_utf8(&f.stamp.tree_oid).unwrap()],b"");
            let index=ok(&f.git,f.root(),&["ls-files","--stage","-z"],b"");
            let line=std::str::from_utf8(&head).unwrap();
            let parts:Vec<_>=line.trim_end_matches('\0').split_whitespace().collect();
            assert_eq!(format!("{} {} 0\t{}\0",parts[0],parts[2],parts[3]).as_bytes(),index);
            let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            rt.block_on(async{
                let Ok(pin)=f.pin() else{return Publication::Unknown;};
                let Ok(p)=pin.prepare().await else{return Publication::Unknown;};
                if self.observe().and_then(|i|i.fingerprint())!=Ok(self.expected){p.abort().await;return Publication::Unknown;}
                let outcome=p.commit().await;
                if self.loss{Publication::Unknown}else{outcome}
            })
        }
    }
    fn wire<M:prost::Message+Default>(m:M)->M{
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async{
            let (mut output,mut input)=tokio::io::duplex(64);
            let (_,decoded)=tokio::join!(crate::framing::write(&mut output,&m),crate::framing::read(&mut input));
            decoded.unwrap().unwrap()
        })
    }
    #[test]
    fn actual_gate_claims_durable_receipt_and_reconciles_lost_completion(){
        for format in ["sha1","sha256"]{
            let f=Fixture::create(format,false);
            let (source,objects)=capture(&f.git,f.root());let expected=source.fingerprint().unwrap();
            let rv=fc::Review::prepare(&source,"first\n",f.stamp.clone()).unwrap();
            let manifest=rv.manifest(&source).unwrap();let mut archive=Cursor::new(Vec::new());
            let report=write_archive(&mut archive,&manifest,|r|Ok(Cursor::new(objects.get(&r.digest).unwrap().clone())),||false).unwrap();
            let vault=tempfile::tempdir().unwrap();let root=fs::canonicalize(vault.path()).unwrap();
            fs::set_permissions(&root,fs::Permissions::from_mode(0o700)).unwrap();
            let store=Store::create(&root,&[f.root()]).unwrap();
            let plan=Key(manifest.plan_key.as_slice().try_into().unwrap());
            let bytes=archive.into_inner();let backup=spec(Kind::Backup,plan,&bytes);
            store.publish(backup,Cursor::new(bytes),||false).unwrap();
            let mut archive=Archive::open(store.read(backup,||false).unwrap(),||false).unwrap();
            let restored=restore_unborn(&mut archive,report.manifest_digest,|fmt,_,_|{
                let temp=tempfile::tempdir().unwrap();let name=if fmt==bm::ObjectFormat::Sha1{"sha1"}else{"sha256"};
                ok(&f.git,temp.path(),&["init","-q","--template=","-b","main",&format!("--object-format={name}")],b"");
                Ok(Restore{git:f.git.clone(),temp})
            },||false).unwrap();
            let prepared=rv.verify(&source,&restored,&mut archive,||false).unwrap();
            let receipt=prepared.receipt().clone();let bytes=receipt.encode();let stored=spec(Kind::Receipt,plan,&bytes);
            store.publish(stored,Cursor::new(&bytes),||false).unwrap();
            let db=root.join("ledger.sqlite");let mut ledger=Ledger::create_private(&db).unwrap();
            // Actual wire frames over a private duplex stream. Neither side
            // obtains a raw execution ticket from serialization.
            use crate::{first_commit_ipc::Session,pb::{self,request::Action,response::Result as Reply}};
            let mut session=Session::prepared(7,prepared).unwrap();
            let guard=Guard{f:&f,store:&store,archive:backup};
            let deny=|_:fc::Active,_:&mut Ledger|->Result<Task>{panic!("unauthorized request reached execution")};
            let request=|id,generation,action|pb::Request{request_id:id,generation,action:Some(action)};
            let call=|s:&mut Session,r:pb::Request,l:&mut Ledger,run:bool|{
                let r=wire(r);
                let response=if run{s.dispatch(r,l,&store,stored,|active,ledger|active.execute(ledger,||Ok(Publisher{
                    guard:Guard{f:&f,store:&store,archive:backup},expected,loss:true}),||panic!("lost receipt")),&guard)}
                else{s.dispatch(r,l,&store,stored,deny,&guard)};
                wire(response).result.unwrap()
            };
            let plan=match call(&mut session,request(1,7,Action::FirstCommitReview(pb::FirstCommitReviewRequest{})),&mut ledger,false){
                Reply::FirstCommitReview(plan)=>plan,_=>panic!("no bound review")};
            assert!(plan.independently_restored);
            let confirm=pb::FirstCommitConfirmRequest{plan_id:plan.plan_id.clone(),receipt_digest:plan.receipt_digest.clone(),
                challenge:plan.challenge,explicitly_confirmed:true};
            let mut bad=confirm.clone();bad.explicitly_confirmed=false;
            assert!(matches!(call(&mut session,request(2,7,Action::FirstCommitConfirm(bad)),&mut ledger,false),Reply::Failure(_)));
            let mut forged=confirm.clone();forged.receipt_digest[0]^=1;
            assert!(matches!(call(&mut session,request(3,7,Action::FirstCommitConfirm(forged)),&mut ledger,false),Reply::Failure(_)));
            assert!(matches!(call(&mut session,request(4,6,Action::FirstCommitConfirm(confirm.clone())),&mut ledger,false),Reply::Failure(_)));
            assert!(!f.head().status.success());assert!(ledger.unresolved(source.repository,0,10).unwrap().is_empty());
            let task=match call(&mut session,request(5,7,Action::FirstCommitConfirm(confirm.clone())),&mut ledger,true){
                Reply::FirstCommitConfirm(t)=>t,_=>panic!("confirmation failed")};
            assert_eq!(task.state,pb::FirstCommitTaskState::Unknown as i32);
            assert!(matches!(call(&mut session,request(5,7,Action::FirstCommitConfirm(confirm.clone())),&mut ledger,false),Reply::Failure(_)));
            assert!(matches!(call(&mut session,request(6,7,Action::FirstCommitConfirm(confirm.clone())),&mut ledger,false),Reply::FirstCommitConfirm(t) if t.task_id==task.task_id));
            drop(session);drop(guard);drop(ledger);
            let registration=store.registration();drop(store);let store=Store::open(&root,&[f.root()],registration).unwrap();
            let mut ledger=Ledger::open_private(&db).unwrap();let unresolved=ledger.unresolved(source.repository,0,10).unwrap();
            let mut session=Session::recovery(8,&ledger,&unresolved[0],&store,stored).unwrap();
            let guard=Guard{f:&f,store:&store,archive:backup};
            let query=pb::FirstCommitTaskRequest{plan_id:confirm.plan_id.clone()};
            let check=|s:&mut Session,r:pb::Request,l:&mut Ledger|wire(s.dispatch(wire(r),l,&store,stored,deny,&guard)).result.unwrap();
            assert!(matches!(check(&mut session,request(1,8,Action::FirstCommitConfirm(confirm)),&mut ledger),Reply::Failure(_)));
            assert!(matches!(check(&mut session,request(2,8,Action::FirstCommitStatus(query.clone())),&mut ledger),Reply::FirstCommitStatus(t) if t.state==pb::FirstCommitTaskState::Unknown as i32));
            assert!(matches!(check(&mut session,request(3,8,Action::FirstCommitReconcile(query.clone())),&mut ledger),Reply::FirstCommitReconcile(t) if t.state==pb::FirstCommitTaskState::Completed as i32));
            assert!(matches!(check(&mut session,request(4,8,Action::FirstCommitStatus(query)),&mut ledger),Reply::FirstCommitStatus(t) if t.state==pb::FirstCommitTaskState::Completed as i32));
            let now=capture(&f.git,f.root()).0;
            assert_eq!(now.index_image,source.index_image);
            assert_eq!(now.catalog.worktree,source.catalog.worktree);
            assert_eq!(now.catalog.head_oid,f.stamp.oid);
        }
    }
}

// Separate native expected-old gate for the future app-owned born commit.
// No caller is wired in the normal binary until a complete born-archive
// independent restore and durable receipt proves all logical layers.
#[allow(dead_code)]
pub(crate) struct BornUpdate<'a>{
    root:PathBuf,executable:PathBuf,branch:String,old:String,next:String,before:Snapshot,
    old_ref:(Identity,Vec<u8>),identity:Option<(String,String)>,lease:&'a IndexLease,
}
#[allow(dead_code)]
impl<'a> BornUpdate<'a>{
    /// Caller must independently verify object identity and restore the full
    /// born DAG and all layers before pinning. No arbitrary ref target or
    /// detached HEAD. Payload must bind one exact parent and staged tree.
    pub(crate) fn pin(root:&Path,executable:&Path,branch:&str,old:&CommitStamp,candidate:&CommitStamp,raw_candidate:&[u8],lease:&'a IndexLease)->Result<Self>{
        Self::pin_profile(root,executable,branch,old,candidate,raw_candidate,None,lease)
    }
    pub(crate) fn pin_amend(root:&Path,executable:&Path,branch:&str,old:&CommitStamp,candidate:&CommitStamp,raw_candidate:&[u8],raw_old:&[u8],lease:&'a IndexLease)->Result<Self>{
        Self::pin_profile(root,executable,branch,old,candidate,raw_candidate,Some(raw_old),lease)
    }
    fn pin_profile(root:&Path,executable:&Path,branch:&str,old:&CommitStamp,candidate:&CommitStamp,raw_candidate:&[u8],raw_old:Option<&[u8]>,lease:&'a IndexLease)->Result<Self>{
        leaf(branch)?;
        if !root.is_absolute()||!executable.is_absolute()||fs::canonicalize(root).map_err(|_|Error::Unverified)?!=root{return Err(Error::Unsupported);}
        let fmt=match old.oid.len(){40=>crate::backup_manifest::ObjectFormat::Sha1,64=>crate::backup_manifest::ObjectFormat::Sha256,_=>return Err(Error::Invalid)};
        old.validate(fmt)?;candidate.validate(fmt)?;
        if let Some(raw_old)=raw_old{crate::born_commit::verify_amend(raw_old,old,raw_candidate,candidate)?;}else{
        if candidate.parents!=1||candidate.oid==old.oid||raw_candidate.len()>LIMIT as usize||
            candidate.payload_digest.0!=<[u8;32]>::from(Sha256::digest(raw_candidate)){return Err(Error::Unverified);}
        let split=raw_candidate.windows(2).position(|b|b==b"\n\n").ok_or(Error::Unverified)?;
        let head=&raw_candidate[..split];let message=&raw_candidate[split+2..];
        if candidate.message_digest.0!=<[u8;32]>::from(Sha256::digest(message)){return Err(Error::Unverified);}
        let mut lines=head.split(|b|*b==b'\n');let mut tree=b"tree ".to_vec();tree.extend_from_slice(&candidate.tree_oid);
        if lines.next()!=Some(tree.as_slice()){return Err(Error::Unverified);}
        let mut parent=b"parent ".to_vec();parent.extend_from_slice(&old.oid);
        if lines.next()!=Some(parent.as_slice())||lines.any(|b|b.starts_with(b"parent ")||b.starts_with(b"tree ")){return Err(Error::Unverified);}
        }
        let before=Snapshot::read(root)?;
        if before.head!=format!("ref: refs/heads/{branch}\n").as_bytes()||lease.root!=root{return Err(Error::Stale);}
        lease.verify()?;let g=root.join(".git");
        absent(&g.join("HEAD.lock"))?;absent(&g.join("refs/heads").join(format!("{branch}.lock")))?;
        let old_ref=regular(&g.join("refs/heads").join(branch))?;
        let mut expected=old.oid.clone();expected.push(b'\n');if old_ref.1!=expected{return Err(Error::Stale);}
        Ok(Self{root:root.into(),executable:executable.into(),branch:branch.into(),old:String::from_utf8(old.oid.clone()).map_err(|_|Error::Invalid)?,
            next:String::from_utf8(candidate.oid.clone()).map_err(|_|Error::Invalid)?,before,old_ref,identity:None,lease})
    }
    pub(crate) fn explicit_reflog_identity(mut self,name:&str,email:&str)->Result<Self>{
        if name.is_empty()||name.len()>80||name.trim()!=name||!name.bytes().all(|b|b.is_ascii_alphanumeric()||b" ._-'".contains(&b))||
            email.len()>128||email.split('@').count()!=2||email.starts_with('@')||email.ends_with('@')||!email.bytes().all(|b|b.is_ascii_alphanumeric()||b"._+-@".contains(&b)){return Err(Error::Invalid);}
        self.identity=Some((name.into(),email.into()));Ok(self)
    }
    fn recheck(&self)->Result<()>{
        self.lease.verify()?;
        if Snapshot::read(&self.root)?!=self.before||regular(&self.root.join(".git/refs/heads").join(&self.branch))?!=self.old_ref{return Err(Error::Stale);}Ok(())
    }
    pub(crate) async fn prepare(self)->Result<PreparedBorn<'a>>{
        self.recheck()?;
        let mut cmd=Command::new(&self.executable);
        cmd.env_clear().env("HOME",&self.root).env("LC_ALL","C").env("GIT_CONFIG_NOSYSTEM","1")
            .env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_TERMINAL_PROMPT","0").env("GIT_ALLOW_PROTOCOL","")
            .current_dir(&self.root).args(["--no-pager","-c","maintenance.auto=false","-c","gc.auto=0","-c","core.hooksPath=/dev/null","update-ref","--stdin"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        if let Some((name,email))=&self.identity{cmd.env("GIT_COMMITTER_NAME",name).env("GIT_COMMITTER_EMAIL",email).env("GIT_AUTHOR_NAME",name).env("GIT_AUTHOR_EMAIL",email);}
        let (child,isolation)=process_isolation::spawn(cmd).await.map_err(|_|Error::Unverified)?;
        let mut t=PreparedBorn{pinned:self,child,isolation,locks:None};
        let command=format!("start\noption no-deref\nupdate refs/heads/{} {} {}\nprepare\n",t.pinned.branch,t.pinned.next,t.pinned.old);
        if t.exchange(&command,b"start: ok\nprepare: ok\n").await.is_err(){t.abort().await;return Err(Error::Unverified);}
        let checks=(||{t.pinned.recheck()?;let g=t.pinned.root.join(".git");
            let head=regular(&g.join("HEAD.lock"))?.0;let r=regular(&g.join("refs/heads").join(format!("{}.lock",t.pinned.branch)))?.0;
            t.pinned.recheck()?;Ok((head,r))})();
        match checks{Ok(locks)=>{t.locks=Some(locks);Ok(t)},Err(e)=>{t.abort().await;Err(e)}}
    }
}
#[allow(dead_code)]
pub(crate) struct PreparedBorn<'a>{pinned:BornUpdate<'a>,child:Child,isolation:Isolation,locks:Option<(Identity,Identity)>}
#[allow(dead_code)]
impl PreparedBorn<'_>{
    async fn exchange(&mut self,command:&str,expected:&[u8])->Result<()>{
        timeout(WAIT,async{
            self.child.stdin.as_mut().ok_or(Error::Unverified)?.write_all(command.as_bytes()).await.map_err(|_|Error::Unverified)?;
            let mut out=vec![0;expected.len()];self.child.stdout.as_mut().ok_or(Error::Unverified)?.read_exact(&mut out).await.map_err(|_|Error::Unverified)?;
            if out!=expected{return Err(Error::Unverified);}Ok(())
        }).await.map_err(|_|Error::Unverified)?
    }
    async fn stop(&mut self)->bool{
        self.child.stdin.take();match timeout(WAIT,self.isolation.wait(&mut self.child)).await{Ok(Ok(s))=>s.success(),_=>{let _=self.isolation.stop();false}}
    }
    pub(crate) async fn abort(mut self){let _=self.exchange("abort\n",b"abort: ok\n").await;self.stop().await;}
    pub(crate) fn verify_locks(&self)->Result<()>{
        self.pinned.recheck()?;let g=self.pinned.root.join(".git");
        let r=(regular(&g.join("HEAD.lock"))?.0,regular(&g.join("refs/heads").join(format!("{}.lock",self.pinned.branch)))?.0);
        if Some(r)!=self.locks{return Err(Error::Stale);}Ok(())
    }
    pub(crate) async fn commit(mut self)->Publication{
        if self.verify_locks().is_err(){self.abort().await;return Publication::Unknown;}
        let response=self.exchange("commit\n",b"commit: ok\n").await;let stopped=self.stop().await;
        if response.is_ok()&&stopped{Publication::Published}else{Publication::Unknown}
    }
}

#[cfg(test)]
mod born_gate_tests{
    use super::*;
    use crate::task_ledger::Key;
    use std::{io::Write,process::Command};
    fn git(exe:&Path,root:&Path,args:&[&str],input:&[u8])->Vec<u8>{
        let mut child=Command::new(exe).current_dir(root).env_clear().env("HOME",root).env("GIT_CONFIG_NOSYSTEM","1")
            .env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_ALLOW_PROTOCOL","").args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        child.stdin.as_mut().unwrap().write_all(input).unwrap();let o=child.wait_with_output().unwrap();assert!(o.status.success(),"{args:?}: {}",String::from_utf8_lossy(&o.stderr));o.stdout
    }
    fn string(b:Vec<u8>)->String{String::from_utf8(b).unwrap().trim_end().into()}
    fn stamp(oid:&str,tree:&str,raw:&[u8],parents:u32)->CommitStamp{
        let n=raw.windows(2).position(|x|x==b"\n\n").unwrap();
        CommitStamp{oid:oid.as_bytes().to_vec(),tree_oid:tree.as_bytes().to_vec(),payload_digest:Key(Sha256::digest(raw).into()),message_digest:Key(Sha256::digest(&raw[n+2..]).into()),parents}
    }
    #[tokio::test]
    async fn exact_old_ref_and_candidate_parent_preserve_external_winner_and_staged_tree(){
        let exe=std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|p|p.join("git")).find(|p|p.is_absolute()&&p.is_file()).unwrap().canonicalize().unwrap();
        for fmt in ["sha1","sha256"]{
            let t=tempfile::tempdir().unwrap();let canonical=t.path().canonicalize().unwrap();let r=canonical.as_path();
            let scratch=tempfile::tempdir().unwrap();let scratch_root=scratch.path().canonicalize().unwrap();let p=scratch_root.as_path();
            // macOS TMPDIR may be under the /var -> /private/var alias.
            // The native production gate intentionally requires a canonical
            // physical path; normalize the generated fixture, not the gate.
            let init=format!("--object-format={fmt}");
            for path in [r,p]{git(&exe,path,&["init","-q","--template=","-b","main",&init],b"");}
            fs::write(r.join("draft"),b"first\n").unwrap();git(&exe,r,&["add","draft"],b"");
            git(&exe,r,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit","-qm","first"],b"");
            let old=string(git(&exe,r,&["rev-parse","HEAD"],b""));let old_tree=string(git(&exe,r,&["rev-parse","HEAD^{tree}"],b""));
            let old_raw=git(&exe,r,&["cat-file","commit",&old],b"");let old_stamp=stamp(&old,&old_tree,&old_raw,0);
            // Copy real born objects to independent private scratch; restore
            // exact old commit and tree and independently build new staged tree.
            let pack=git(&exe,r,&["pack-objects","--stdout","--revs"],format!("{old}\n").as_bytes());
            git(&exe,p,&["unpack-objects"],&pack);assert_eq!(git(&exe,p,&["cat-file","commit",&old],b""),old_raw);
            git(&exe,p,&["update-ref","refs/heads/main",&old],b"");
            assert_eq!(git(&exe,p,&["show","HEAD:draft"],b""),b"first\n");
            fs::write(r.join("draft"),b"second\n").unwrap();git(&exe,r,&["add","draft"],b"");
            fs::write(r.join("draft"),b"unstaged\n").unwrap();
            let index=fs::read(r.join(".git/index")).unwrap();let blob=string(git(&exe,r,&["rev-parse",":draft"],b""));
            let bytes=git(&exe,r,&["cat-file","blob",&blob],b"");assert_eq!(bytes,b"second\n");
            assert_eq!(string(git(&exe,p,&["hash-object","-w","--stdin"],&bytes)),blob);
            git(&exe,p,&["update-index","--add","--cacheinfo",&format!("100644,{blob},draft")],b"");
            let tree=string(git(&exe,p,&["write-tree"],b""));
            let raw=format!("tree {tree}\nparent {old}\nauthor Fixture <fixture@example.invalid> 1600000000 +0000\ncommitter Fixture <fixture@example.invalid> 1600000000 +0000\n\nsecond\n");
            let next=string(git(&exe,p,&["hash-object","-w","-t","commit","--stdin"],raw.as_bytes()));let candidate=stamp(&next,&tree,raw.as_bytes(),1);
            let pack=git(&exe,p,&["pack-objects","--stdout","--revs"],format!("{next}\n").as_bytes());git(&exe,r,&["unpack-objects"],&pack);
            assert_eq!(git(&exe,r,&["cat-file","commit",&next],b""),raw.as_bytes());
            let lease=IndexLease::acquire(r).unwrap();
            let mut forged=raw.clone();forged.push('x');assert!(BornUpdate::pin(r,&exe,"main",&old_stamp,&candidate,forged.as_bytes(),&lease).is_err());
            let alias_parent=tempfile::tempdir().unwrap();let alias=alias_parent.path().canonicalize().unwrap().join("repo-alias");
            std::os::unix::fs::symlink(r,&alias).unwrap();
            assert!(matches!(BornUpdate::pin(&alias,&exe,"main",&old_stamp,&candidate,raw.as_bytes(),&lease),Err(Error::Unsupported)));
            let gate=BornUpdate::pin(r,&exe,"main",&old_stamp,&candidate,raw.as_bytes(),&lease).unwrap();
            // Native concurrent winner between pin and prepare is preserved.
            let winner=string(git(&exe,r,&["hash-object","-w","-t","commit","--stdin"],format!("{raw}winner\n").as_bytes()));
            git(&exe,r,&["update-ref","refs/heads/main",&winner,&old],b"");
            assert!(gate.prepare().await.is_err());assert_eq!(string(git(&exe,r,&["rev-parse","HEAD"],b"")),winner);
            git(&exe,r,&["update-ref","refs/heads/main",&old,&winner],b"");
            let prepared=BornUpdate::pin(r,&exe,"main",&old_stamp,&candidate,raw.as_bytes(),&lease).unwrap().prepare().await.unwrap();
            assert!(r.join(".git/HEAD.lock").is_file());assert!(r.join(".git/refs/heads/main.lock").is_file());assert!(r.join(".git/index.lock").is_file());
            prepared.verify_locks().unwrap();assert!(matches!(prepared.commit().await,Publication::Published));drop(lease);
            assert_eq!(string(git(&exe,r,&["rev-parse","HEAD"],b"")),next);
            assert_eq!(string(git(&exe,r,&["rev-parse","HEAD^"],b"")),old);
            assert_eq!(git(&exe,r,&["show","HEAD:draft"],b""),b"second\n");
            assert_eq!(fs::read(r.join("draft")).unwrap(),b"unstaged\n");assert_eq!(fs::read(r.join(".git/index")).unwrap(),index);
            let lease=IndexLease::acquire(r).unwrap();assert!(BornUpdate::pin(r,&exe,"main",&old_stamp,&candidate,raw.as_bytes(),&lease).is_err());
        }
    }
}

// Stage publication in a private, expressly enrolled owned repository only.
// Git supplies the exact candidate index bytes from independent storage. The
// application writes no index semantics; it exclusively publishes that image
// via Git's native index.lock convention under prepared native ref verification.
pub(crate) struct PreparedStage<'a>{
    root:PathBuf,branch:String,old_ref:(Identity,Vec<u8>),other:Option<(String,Identity,Vec<u8>,Option<Identity>)>,before:Snapshot,lease:&'a IndexLease,
    child:Child,isolation:Isolation,locks:Option<(Identity,Identity)>,
}
impl<'a> PreparedStage<'a>{
    pub(crate) async fn pin(root:&Path,executable:&Path,branch:&str,old:&str,lease:&'a IndexLease)->Result<Self>{
        Self::pin_profile(root,executable,branch,old,None,lease).await
    }
    /// Specialized detached paused-rebase index-only gate. The only native
    /// ref operation is a verify-only prepared transaction. Always abort it;
    /// never commit a ref, attach HEAD, continue the sequence or touch logs.
    pub(crate) async fn pin_detached_rebase(root:&Path,executable:&Path,branch:&str,head:&str,old:&str,lease:&'a IndexLease)->Result<Self>{
        leaf(branch)?;
        if !root.is_absolute()||!executable.is_absolute()||lease.root!=root||fs::canonicalize(root).map_err(|_|Error::Unverified)?!=root||
            !matches!(head.len(),40|64)||old.len()!=head.len()||![head,old].iter().all(|oid|oid.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))){return Err(Error::Unsupported);}
        let before=Snapshot::read(root)?;let g=root.join(".git");
        if before.head!=format!("{head}\n").as_bytes(){return Err(Error::Stale);}
        lease.verify()?;absent(&g.join("HEAD.lock"))?;absent(&g.join("refs/heads").join(format!("{branch}.lock")))?;
        let old_ref=regular(&g.join("refs/heads").join(branch))?;
        if old_ref.1!=format!("{old}\n").as_bytes(){return Err(Error::Stale);}
        let mut cmd=Command::new(executable);
        cmd.env_clear().env("HOME",root).env("LC_ALL","C").env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null")
            .env("GIT_TERMINAL_PROMPT","0").env("GIT_ALLOW_PROTOCOL","").current_dir(root)
            .args(["--no-pager","-c","maintenance.auto=false","-c","gc.auto=0","-c","core.hooksPath=/dev/null","update-ref","--stdin"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let(child,isolation)=process_isolation::spawn(cmd).await.map_err(|_|Error::Unverified)?;
        let mut t=Self{root:root.into(),branch:branch.into(),old_ref,other:None,before,lease,child,isolation,locks:None};
        let q=format!("start\noption no-deref\nverify HEAD {head}\noption no-deref\nverify refs/heads/{branch} {old}\nprepare\n");
        if t.exchange(&q,b"start: ok\nprepare: ok\n").await.is_err(){t.abort().await;return Err(Error::Unverified);}
        match t.lock_id(){Ok(locks)=>{t.locks=Some(locks);if t.verify().is_ok(){Ok(t)}else{t.abort().await;Err(Error::Stale)}},
            Err(e)=>{t.abort().await;Err(e)}}
    }
    async fn pin_profile(root:&Path,executable:&Path,branch:&str,old:&str,other:Option<&str>,lease:&'a IndexLease)->Result<Self>{
        if let Some(name)=other{leaf(name)?;if name.eq_ignore_ascii_case(branch){return Err(Error::Unsupported);}}
        leaf(branch)?;if !root.is_absolute()||!executable.is_absolute()||lease.root!=root||fs::canonicalize(root).map_err(|_|Error::Unverified)?!=root||
            !matches!(old.len(),40|64)||!old.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(Error::Unsupported);}
        let before=Snapshot::read(root)?;let g=root.join(".git");
        if before.head!=format!("ref: refs/heads/{branch}\n").as_bytes(){return Err(Error::Stale);}
        lease.verify()?;absent(&g.join("HEAD.lock"))?;absent(&g.join("refs/heads").join(format!("{branch}.lock")))?;
        let old_ref=regular(&g.join("refs/heads").join(branch))?;
        if old_ref.1!=format!("{old}\n").as_bytes(){return Err(Error::Stale);}
        let other_ref=if let Some(name)=other{
            let p=g.join("refs/heads").join(name);let (id,b)=regular(&p)?;if b!=format!("{old}\n").as_bytes(){return Err(Error::Stale);}
            absent(&g.join("refs/heads").join(format!("{name}.lock")))?;Some((name.to_owned(),id,b,None))
        }else{None};
        let mut cmd=Command::new(executable);
        cmd.env_clear().env("HOME",root).env("LC_ALL","C").env("GIT_CONFIG_NOSYSTEM","1")
            .env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_TERMINAL_PROMPT","0").env("GIT_ALLOW_PROTOCOL","")
            .current_dir(root).args(["--no-pager","-c","maintenance.auto=false","-c","gc.auto=0","-c","core.hooksPath=/dev/null","update-ref","--stdin"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let (child,isolation)=process_isolation::spawn(cmd).await.map_err(|_|Error::Unverified)?;
        let mut t=Self{root:root.into(),branch:branch.into(),old_ref,other:other_ref,before,lease,child,isolation,locks:None};
        let mut q=format!("start\noption no-deref\nverify refs/heads/{branch} {old}\n");
        if let Some(name)=other{q.push_str(&format!("option no-deref\nverify refs/heads/{name} {old}\n"));}q.push_str("prepare\n");
        if t.exchange(&q,b"start: ok\nprepare: ok\n").await.is_err(){t.abort().await;return Err(Error::Unverified);}
        if let Some(name)=other{
            let id=match regular(&g.join("refs/heads").join(format!("{name}.lock"))){Ok((id,_))=>id,Err(e)=>{t.abort().await;return Err(e);}};
            if let Some((_,_,_,lock))=&mut t.other{*lock=Some(id);}
        }
        let locks=t.lock_id();match locks{
            Ok(locks)=>{t.locks=Some(locks);if t.verify().is_ok(){Ok(t)}else{t.abort().await;Err(Error::Stale)}},
            Err(e)=>{t.abort().await;Err(e)}}
    }
    async fn exchange(&mut self,command:&str,expected:&[u8])->Result<()>{
        timeout(WAIT,async{self.child.stdin.as_mut().ok_or(Error::Unverified)?.write_all(command.as_bytes()).await.map_err(|_|Error::Unverified)?;
            let mut out=vec![0;expected.len()];self.child.stdout.as_mut().ok_or(Error::Unverified)?.read_exact(&mut out).await.map_err(|_|Error::Unverified)?;
            if out!=expected{return Err(Error::Unverified);}Ok(())}).await.map_err(|_|Error::Unverified)?
    }
    fn lock_id(&self)->Result<(Identity,Identity)>{
        let g=self.root.join(".git");Ok((regular(&g.join("HEAD.lock"))?.0,regular(&g.join("refs/heads").join(format!("{}.lock",self.branch)))?.0))
    }
    fn source_same(&self)->Result<()>{
        if Snapshot::read(&self.root)?!=self.before||regular(&self.root.join(".git/refs/heads").join(&self.branch))?!=self.old_ref||
            Some(self.lock_id()?)!=self.locks{return Err(Error::Stale);}
        if let Some((name,id,bytes,lock))=&self.other{
            let g=self.root.join(".git/refs/heads");let actual=regular(&g.join(name))?;
            if actual.0!=*id||actual.1!=*bytes||Some(regular(&g.join(format!("{name}.lock")))?.0)!=*lock{return Err(Error::Stale);}
        }Ok(())
    }
    pub(crate) fn verify(&self)->Result<()>{self.lease.verify()?;self.source_same()}
    async fn stop(&mut self)->bool{self.child.stdin.take();match timeout(WAIT,self.isolation.wait(&mut self.child)).await{Ok(Ok(s))=>s.success(),_=>{let _=self.isolation.stop();false}}}
    async fn finish(&mut self)->bool{let ok=self.exchange("abort\n",b"abort: ok\n").await.is_ok();self.stop().await&&ok}
    pub(crate) async fn abort(mut self){let _=self.finish().await;}
    pub(crate) async fn abort_verified(mut self)->bool{self.finish().await}
    pub(crate) async fn publish(mut self,bytes:&[u8],expected:[u8;32])->Publication{
        use std::io::Write;
        if self.verify().is_err()||bytes.len()>LIMIT as usize||bytes.len()<12||!bytes.starts_with(b"DIRC")||
            <[u8;32]>::from(Sha256::digest(bytes))!=expected{self.abort().await;return Publication::Rejected;}
        let mut handle=&self.lease._handle;
        // Persist the complete independently built native index under the
        // already-owned exclusive lock, then verify exact file identity.
        if handle.write_all(bytes).and_then(|_|handle.sync_all()).is_err(){self.abort().await;return Publication::Unknown;}
        let g=self.root.join(".git");let lock=g.join("index.lock");
        let exact=regular(&lock).ok().is_some_and(|(id,b)|id==self.lease.identity&&b==bytes);
        if !exact||self.source_same().is_err(){self.abort().await;return Publication::Unknown;}
        if fs::rename(&lock,g.join("index")).is_err()||fs::File::open(&g).and_then(|f|f.sync_all()).is_err(){
            self.abort().await;return Publication::Unknown;}
        let ok=self.finish().await;
        if ok&&regular(&g.join("index")).ok().is_some_and(|(id,b)|id==self.lease.identity&&b==bytes){Publication::Published}else{Publication::Unknown}
    }
}

// App-owned ref-only create/rename gate. Current main stays verified and
// pinned. No reflog/tracking migration is attempted; refuse existing logs,
// do not create new logs, and never accept current branch or arbitrary ref.
pub(crate) struct PreparedBranchRefs<'a>{
    root:PathBuf,main_ref:(Identity,Vec<u8>),old_ref:Option<(String,Identity,Vec<u8>)>,new:String,
    before:Snapshot,lease:&'a IndexLease,main_guard:PreparedStage<'a>,logs:RefLogSnapshot,child:Child,isolation:Isolation,locks:Vec<(PathBuf,Identity)>,
}
impl<'a> PreparedBranchRefs<'a>{
    pub(crate) async fn pin(root:&Path,executable:&Path,main:&str,old:Option<&str>,new:&str,target:&str,lease:&'a IndexLease)->Result<Self>{
        Self::pin_scope(root,executable,main,old,new,target,false,lease).await
    }
    // Caller must independently prove the exact older ancestor and chosen
    // reflog row from the current strict source/GDA before this gate.
    pub(crate) async fn pin_historical(root:&Path,executable:&Path,main:&str,new:&str,target:&str,lease:&'a IndexLease)->Result<Self>{
        Self::pin_scope(root,executable,main,None,new,target,true,lease).await
    }
    async fn pin_scope(root:&Path,executable:&Path,main:&str,old:Option<&str>,new:&str,target:&str,historical:bool,lease:&'a IndexLease)->Result<Self>{
        leaf(new)?;if new.eq_ignore_ascii_case("main"){return Err(Error::Unsupported);}
        if let Some(o)=old{leaf(o)?;if o.eq_ignore_ascii_case("main")||o.eq_ignore_ascii_case(new){return Err(Error::Unsupported);}}
        if !root.is_absolute()||!executable.is_absolute()||lease.root!=root||fs::canonicalize(root).map_err(|_|Error::Unverified)?!=root||
            (if historical{old.is_some()||main==target||target.len()!=main.len()||target.bytes().all(|b|b==b'0')||!target.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}else{main!=target})||!matches!(main.len(),40|64)||!main.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(Error::Unsupported);}
        let before=Snapshot::read(root)?;if before.head!=b"ref: refs/heads/main\n"{return Err(Error::Stale);}lease.verify()?;
        let g=root.join(".git");let main_ref=regular(&g.join("refs/heads/main"))?;
        if main_ref.1!=format!("{main}\n").as_bytes(){return Err(Error::Stale);}
        absent(&g.join("packed-refs.lock"))?;absent(&g.join("HEAD.lock"))?;absent(&g.join("refs/heads/main.lock"))?;absent(&g.join("refs/heads").join(new))?;
        absent(&g.join("refs/heads").join(format!("{new}.lock")))?;absent(&g.join("logs/refs/heads").join(new))?;
        let old_ref=if let Some(o)=old{
            absent(&g.join("refs/heads").join(format!("{o}.lock")))?;absent(&g.join("logs/refs/heads").join(o))?;
            let (id,b)=regular(&g.join("refs/heads").join(o))?;if b!=format!("{target}\n").as_bytes(){return Err(Error::Stale);}
            Some((o.to_owned(),id,b))}else{None};
        let logs=RefLogSnapshot::read(root)?;if !logs.valid_tip(main){return Err(Error::Unverified);}
        let mut main_guard=PreparedStage::pin(root,executable,"main",main,lease).await?;
        let mut cmd=Command::new(executable);
        cmd.env_clear().env("HOME",root).env("LC_ALL","C").env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null")
            .env("GIT_TERMINAL_PROMPT","0").env("GIT_ALLOW_PROTOCOL","").current_dir(root)
            .args(["--no-pager","-c","maintenance.auto=false","-c","gc.auto=0","-c","core.logAllRefUpdates=false","-c","core.hooksPath=/dev/null","update-ref","--stdin"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let (child,isolation)=match process_isolation::spawn(cmd).await{Ok(v)=>v,Err(_)=>{let _=main_guard.finish().await;return Err(Error::Unverified);}};
        let mut t=Self{root:root.into(),main_ref,old_ref,new:new.into(),before,lease,main_guard,logs,child,isolation,locks:Vec::new()};
        // main/HEAD is a separate native verify-only transaction, ALWAYS
        // aborted; committing a verify-main can append old-main -> zero.
        let mut q=format!("start\noption no-deref\ncreate refs/heads/{new} {target}\n");
        if let Some(o)=old{q.push_str(&format!("option no-deref\ndelete refs/heads/{o} {target}\n"));}
        q.push_str("prepare\n");
        if t.exchange(&q,b"start: ok\nprepare: ok\n").await.is_err(){t.abort().await;return Err(Error::Unverified);}
        let checks=(||{
            let mut paths=vec![g.join("refs/heads").join(format!("{new}.lock"))];
            if let Some(o)=old{paths.push(g.join("refs/heads").join(format!("{o}.lock")));paths.push(g.join("packed-refs.lock"));}
            for p in paths{let id=regular(&p)?.0;t.locks.push((p,id));}t.verify()?;Ok(())
        })();
        if let Err(e)=checks{t.abort().await;Err(e)}else{Ok(t)}
    }
    fn verify(&self)->Result<()>{
        self.lease.verify()?;self.main_guard.verify()?;self.logs.same(&self.root)?;let g=self.root.join(".git");
        if Snapshot::read(&self.root)?!=self.before||regular(&g.join("refs/heads/main"))?!=self.main_ref{return Err(Error::Stale);}
        absent(&g.join("refs/heads").join(&self.new))?;absent(&g.join("logs/refs/heads").join(&self.new))?;
        if let Some((o,id,b))=&self.old_ref{let expected=regular(&g.join("refs/heads").join(o))?;if expected.0!=*id||expected.1!=*b{return Err(Error::Stale);}
            absent(&g.join("logs/refs/heads").join(o))?;}
        if self.locks.len()!=if self.old_ref.is_some(){3}else{1}{return Err(Error::Unverified);}
        for (p,id) in &self.locks{if regular(p)?.0!=*id{return Err(Error::Stale);}}Ok(())
    }
    async fn exchange(&mut self,command:&str,expected:&[u8])->Result<()>{
        timeout(WAIT,async{
            self.child.stdin.as_mut().ok_or(Error::Unverified)?.write_all(command.as_bytes()).await.map_err(|_|Error::Unverified)?;
            let mut out=vec![0;expected.len()];self.child.stdout.as_mut().ok_or(Error::Unverified)?.read_exact(&mut out).await.map_err(|_|Error::Unverified)?;
            if out!=expected{return Err(Error::Unverified);}Ok(())}).await.map_err(|_|Error::Unverified)?
    }
    async fn stop(&mut self)->bool{self.child.stdin.take();match timeout(WAIT,self.isolation.wait(&mut self.child)).await{Ok(Ok(s))=>s.success(),_=>{let _=self.isolation.stop();false}}}
    pub(crate) async fn abort(mut self){let _=self.exchange("abort\n",b"abort: ok\n").await;self.stop().await;let _=self.main_guard.finish().await;}
    pub(crate) async fn commit(mut self)->Publication{
        if self.verify().is_err(){self.abort().await;return Publication::Unknown;}
        let result=self.exchange("commit\n",b"commit: ok\n").await;let stopped=self.stop().await;
        let guarded=self.main_guard.verify().is_ok()&&self.logs.same(&self.root).is_ok();
        let released=self.main_guard.finish().await;
        if result.is_ok()&&stopped&&guarded&&released&&self.logs.same(&self.root).is_ok(){Publication::Published}else{Publication::Unknown}
    }
}
// Separate strictly same-tip delete-only native CAS. No arbitrary target,
// no force, no existing reflogs, no packed refs, and no source index change.
pub(crate) struct PreparedBranchDelete<'a>{root:PathBuf,main_ref:(Identity,Vec<u8>),old:String,old_ref:(Identity,Vec<u8>),before:Snapshot,lease:&'a IndexLease,child:Child,isolation:Isolation,locks:Vec<(PathBuf,Identity)>}
impl<'a> PreparedBranchDelete<'a>{
    pub(crate) async fn pin(root:&Path,exe:&Path,main:&str,old:&str,expected:&str,lease:&'a IndexLease)->Result<Self>{
        leaf(old)?;if old.eq_ignore_ascii_case("main")||old.eq_ignore_ascii_case("HEAD")||main!=expected||!matches!(main.len(),40|64)||!main.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))||!root.is_absolute()||!exe.is_absolute()||lease.root!=root||fs::canonicalize(root).map_err(|_|Error::Unverified)?!=root{return Err(Error::Unsupported);}
        let before=Snapshot::read(root)?;if before.head!=b"ref: refs/heads/main\n"{return Err(Error::Stale);}lease.verify()?;let g=root.join(".git");
        let main_ref=regular(&g.join("refs/heads/main"))?;let old_ref=regular(&g.join("refs/heads").join(old))?;if main_ref.1!=format!("{main}\n").as_bytes()||old_ref.1!=format!("{expected}\n").as_bytes(){return Err(Error::Stale);}
        for p in [g.join("HEAD.lock"),g.join("packed-refs"),g.join("packed-refs.lock"),g.join("refs/heads/main.lock"),g.join("refs/heads").join(format!("{old}.lock")),g.join("logs/HEAD"),g.join("logs/refs/heads/main"),g.join("logs/refs/heads").join(old)]{absent(&p)?;}
        let mut cmd=Command::new(exe);cmd.env_clear().env("HOME",root).env("LC_ALL","C").env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_TERMINAL_PROMPT","0").env("GIT_ALLOW_PROTOCOL","").current_dir(root).args(["--no-pager","-c","maintenance.auto=false","-c","gc.auto=0","-c","core.logAllRefUpdates=false","-c","core.hooksPath=/dev/null","update-ref","--stdin"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let (child,isolation)=process_isolation::spawn(cmd).await.map_err(|_|Error::Unverified)?;let mut t=Self{root:root.into(),main_ref,old:old.into(),old_ref,before,lease,child,isolation,locks:Vec::new()};
        let q=format!("start\noption no-deref\nverify refs/heads/main {main}\noption no-deref\ndelete refs/heads/{old} {expected}\nprepare\n");if t.exchange(&q,b"start: ok\nprepare: ok\n").await.is_err(){t.abort().await;return Err(Error::Unverified);}
        let check=(||{for p in [g.join("HEAD.lock"),g.join("packed-refs.lock"),g.join("refs/heads/main.lock"),g.join("refs/heads").join(format!("{old}.lock"))]{let id=regular(&p)?.0;t.locks.push((p,id));}t.verify()})();if let Err(e)=check{t.abort().await;Err(e)}else{Ok(t)}
    }
    fn verify(&self)->Result<()>{self.lease.verify()?;let g=self.root.join(".git");if Snapshot::read(&self.root)?!=self.before||regular(&g.join("refs/heads/main"))?!=self.main_ref||regular(&g.join("refs/heads").join(&self.old))?!=self.old_ref||self.locks.len()!=4{return Err(Error::Stale);}for p in [g.join("packed-refs"),g.join("logs/HEAD"),g.join("logs/refs/heads/main"),g.join("logs/refs/heads").join(&self.old)]{absent(&p)?;}for (p,id) in &self.locks{if regular(p)?.0!=*id{return Err(Error::Stale);}}Ok(())}
    async fn exchange(&mut self,command:&str,expected:&[u8])->Result<()>{timeout(WAIT,async{self.child.stdin.as_mut().ok_or(Error::Unverified)?.write_all(command.as_bytes()).await.map_err(|_|Error::Unverified)?;let mut out=vec![0;expected.len()];self.child.stdout.as_mut().ok_or(Error::Unverified)?.read_exact(&mut out).await.map_err(|_|Error::Unverified)?;if out!=expected{return Err(Error::Unverified);}Ok(())}).await.map_err(|_|Error::Unverified)?}
    async fn stop(&mut self)->bool{self.child.stdin.take();match timeout(WAIT,self.isolation.wait(&mut self.child)).await{Ok(Ok(s))=>s.success(),_=>{let _=self.isolation.stop();false}}}
    pub(crate) async fn abort(mut self){let _=self.exchange("abort\n",b"abort: ok\n").await;self.stop().await;}
    pub(crate) async fn commit(mut self)->Publication{if self.verify().is_err(){self.abort().await;return Publication::Unknown;}let result=self.exchange("commit\n",b"commit: ok\n").await;let stopped=self.stop().await;if result.is_ok()&&stopped{Publication::Published}else{Publication::Unknown}}
}
// Separate atomic detached HEAD preservation native gate. Both resources
// appear in one prepared Git transaction with explicit expected old OID and
// absent new ref; optional existing main is independently pinned unchanged.
pub(crate) struct PreparedDetachedAttach<'a>{root:PathBuf,new:String,main:Option<(Identity,Vec<u8>)>,before:Snapshot,lease:&'a IndexLease,child:Child,isolation:Isolation,locks:Vec<(PathBuf,Identity)>}
impl<'a> PreparedDetachedAttach<'a>{
    pub(crate) async fn pin(root:&Path,exe:&Path,oid:&str,new:&str,main:Option<&str>,lease:&'a IndexLease)->Result<Self>{
        leaf(new)?;if new.eq_ignore_ascii_case("main")||new.eq_ignore_ascii_case("HEAD")||!matches!(oid.len(),40|64)||!oid.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))||main.is_some_and(|m|m==oid||m.len()!=oid.len()||!m.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)))||!root.is_absolute()||!exe.is_absolute()||lease.root!=root||fs::canonicalize(root).map_err(|_|Error::Unverified)?!=root{return Err(Error::Unsupported);}
        let before=Snapshot::read(root)?;if before.head!=format!("{oid}\n").as_bytes(){return Err(Error::Stale);}lease.verify()?;let g=root.join(".git");let main_ref=if let Some(main)=main{let r=regular(&g.join("refs/heads/main"))?;if r.1!=format!("{main}\n").as_bytes(){return Err(Error::Stale);}Some(r)}else{absent(&g.join("refs/heads/main"))?;None};
        for p in [g.join("HEAD.lock"),g.join("packed-refs"),g.join("packed-refs.lock"),g.join("refs/heads/main.lock"),g.join("refs/heads").join(new),g.join("refs/heads").join(format!("{new}.lock")),g.join("logs/HEAD"),g.join("logs/refs/heads/main"),g.join("logs/refs/heads").join(new)]{absent(&p)?;}
        let mut cmd=Command::new(exe);cmd.env_clear().env("HOME",root).env("LC_ALL","C").env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_TERMINAL_PROMPT","0").env("GIT_ALLOW_PROTOCOL","").current_dir(root).args(["--no-pager","-c","maintenance.auto=false","-c","gc.auto=0","-c","core.logAllRefUpdates=false","-c","core.hooksPath=/dev/null","update-ref","--stdin"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let (child,isolation)=process_isolation::spawn(cmd).await.map_err(|_|Error::Unverified)?;let mut t=Self{root:root.into(),new:new.into(),main:main_ref,before,lease,child,isolation,locks:Vec::new()};let mut q="start\n".to_owned();if let Some(main)=main{q.push_str(&format!("option no-deref\nverify refs/heads/main {main}\n"));}q.push_str(&format!("option no-deref\ncreate refs/heads/{new} {oid}\nsymref-update HEAD refs/heads/{new} oid {oid}\nprepare\n"));if t.exchange(&q,b"start: ok\nprepare: ok\n").await.is_err(){t.abort().await;return Err(Error::Unverified);}
        let checked=(||{let mut paths=vec![g.join("HEAD.lock"),g.join("refs/heads").join(format!("{new}.lock"))];if main.is_some(){paths.push(g.join("refs/heads/main.lock"));}for p in paths{let id=regular(&p)?.0;t.locks.push((p,id));}t.verify()})();if let Err(e)=checked{t.abort().await;Err(e)}else{Ok(t)}
    }
    fn verify(&self)->Result<()>{self.lease.verify()?;let g=self.root.join(".git");if Snapshot::read(&self.root)?!=self.before||self.locks.len()!=if self.main.is_some(){3}else{2}{return Err(Error::Stale);}if let Some(main)=&self.main{if regular(&g.join("refs/heads/main"))?!=*main{return Err(Error::Stale);}}else{absent(&g.join("refs/heads/main"))?;absent(&g.join("refs/heads/main.lock"))?;}for p in [g.join("packed-refs"),g.join("packed-refs.lock"),g.join("refs/heads").join(&self.new),g.join("logs/HEAD"),g.join("logs/refs/heads/main"),g.join("logs/refs/heads").join(&self.new)]{absent(&p)?;}for(p,id)in &self.locks{if regular(p)?.0!=*id{return Err(Error::Stale);}}Ok(())}
    async fn exchange(&mut self,command:&str,expected:&[u8])->Result<()>{timeout(WAIT,async{self.child.stdin.as_mut().ok_or(Error::Unverified)?.write_all(command.as_bytes()).await.map_err(|_|Error::Unverified)?;let mut out=vec![0;expected.len()];self.child.stdout.as_mut().ok_or(Error::Unverified)?.read_exact(&mut out).await.map_err(|_|Error::Unverified)?;if out!=expected{return Err(Error::Unverified);}Ok(())}).await.map_err(|_|Error::Unverified)?}
    async fn stop(&mut self)->bool{self.child.stdin.take();match timeout(WAIT,self.isolation.wait(&mut self.child)).await{Ok(Ok(s))=>s.success(),_=>{let _=self.isolation.stop();false}}}
    pub(crate) async fn abort(mut self){let _=self.exchange("abort\n",b"abort: ok\n").await;self.stop().await;}
    pub(crate) async fn commit(mut self)->Publication{if self.verify().is_err(){self.abort().await;return Publication::Unknown;}let r=self.exchange("commit\n",b"commit: ok\n").await;let stopped=self.stop().await;if r.is_ok()&&stopped{Publication::Published}else{Publication::Unknown}}
}
#[cfg(test)]
mod branch_gate_tests{
    use super::*;
    #[tokio::test]
    async fn noncurrent_ref_create_and_rename_native_dual_format_lock_gate(){
        let exe=std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|p|p.join("git")).find(|p|p.is_absolute()&&p.is_file()).unwrap().canonicalize().unwrap();
        for fmt in ["sha1","sha256"]{
            let temp=tempfile::tempdir().unwrap();let canonical=temp.path().canonicalize().unwrap();let root=canonical.as_path();
            // Use exactly the canonical generated root for both the index
            // lease and native ref transaction, including on macOS.
            let git=|a:&[&str]|{let o=std::process::Command::new(&exe).current_dir(root).env_clear().env("HOME",root).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(a).output().unwrap();assert!(o.status.success(),"{a:?}: {}",String::from_utf8_lossy(&o.stderr));o.stdout};
            git(&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);fs::write(root.join("draft"),b"content\n").unwrap();git(&["add","draft"]);
            git(&["-c","user.name=Fixture","-c","user.email=f@example.invalid","commit","-qm","first"]);
            let oid=String::from_utf8(git(&["rev-parse","HEAD"])).unwrap().trim_end().to_owned();let raw=fs::read(root.join(".git/index")).unwrap();let logs=RefLogSnapshot::read(root).unwrap();
            let lease=IndexLease::acquire(root).unwrap();
            assert!(PreparedBranchRefs::pin(root,&exe,&oid,None,"main",&oid,&lease).await.is_err());
            let alias_parent=tempfile::tempdir().unwrap();let alias=alias_parent.path().canonicalize().unwrap().join("repo-alias");
            std::os::unix::fs::symlink(root,&alias).unwrap();
            assert!(matches!(PreparedBranchRefs::pin(&alias,&exe,&oid,None,"topic",&oid,&lease).await,Err(Error::Unsupported)));
            let p=PreparedBranchRefs::pin(root,&exe,&oid,None,"topic",&oid,&lease).await.unwrap();
            for f in ["HEAD.lock","refs/heads/main.lock","refs/heads/topic.lock"]{assert!(root.join(".git").join(f).is_file());}
            assert!(matches!(p.commit().await,Publication::Published));assert!(logs.same(root).is_ok());
            assert!(!root.join(".git/logs/refs/heads/topic").exists());
            let p=PreparedBranchRefs::pin(root,&exe,&oid,Some("topic"),"new-topic",&oid,&lease).await.unwrap();
            for f in ["HEAD.lock","refs/heads/main.lock","refs/heads/topic.lock","refs/heads/new-topic.lock","packed-refs.lock"]{assert!(root.join(".git").join(f).is_file());}
            assert!(matches!(p.commit().await,Publication::Published));assert!(logs.same(root).is_ok());drop(lease);
            assert!(!root.join(".git/refs/heads/topic").exists());assert!(!root.join(".git/logs/refs/heads/new-topic").exists());
            assert_eq!(git(&["rev-parse","new-topic"]),format!("{oid}\n").as_bytes());assert_eq!(git(&["symbolic-ref","HEAD"]),b"refs/heads/main\n");
            assert_eq!(fs::read(root.join(".git/index")).unwrap(),raw);
        }
    }
}

// Scoped app-owned tag / same-commit explicit HEAD change. Native transaction
// must actually hold HEAD and destination ref locks; an unrelated current
// branch may be externally changed but is never overwritten. Complete source
// state is freshly checked by caller under locks and after publication.
pub(crate) struct PreparedNavigation<'a>{
    root:PathBuf,before:Snapshot,lease:&'a IndexLease,tag_dir:Identity,refs:Vec<(PathBuf,Identity,Vec<u8>)>,
    absent:Option<PathBuf>,guard:Option<PreparedStage<'a>>,logs:RefLogSnapshot,head_update:Option<String>,child:Child,isolation:Isolation,locks:Vec<(PathBuf,Identity)>,
}
impl<'a> PreparedNavigation<'a>{
    // Ordinary single-main profile: only an absent lightweight tag for the
    // unchanged current commit. Never accept a caller-supplied arbitrary
    // object or existing tag, and never commit the verify-main transaction.
    pub(crate) async fn tag_current(root:&Path,exe:&Path,main:&str,tag:&str,lease:&'a IndexLease)->Result<Self>{
        leaf(tag)?;if tag.eq_ignore_ascii_case("main")||tag.eq_ignore_ascii_case("HEAD")||
            !matches!(main.len(),40|64)||!main.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(Error::Invalid);}
        let g=root.join(".git");let p=g.join("refs/tags").join(tag);
        for path in [g.join("packed-refs"),g.join("packed-refs.lock"),p.clone(),g.join("logs/refs/tags").join(tag)]{absent(&path)?;}
        let mut guard=PreparedStage::pin(root,exe,"main",main,lease).await?;
        let checks=vec![(g.join("refs/heads/main"),main.to_owned())];
        let q=format!("start\noption no-deref\ncreate refs/tags/{tag} {main}\nprepare\n");
        let locks=vec![g.join("refs/tags").join(format!("{tag}.lock"))];
        let mut result=match Self::pin(root,exe,b"ref: refs/heads/main\n",checks,Some(p),q,locks,lease,None).await{
            Ok(p)=>p,Err(e)=>{let _=guard.finish().await;return Err(e);}
        };
        result.guard=Some(guard);
        if let Err(e)=result.verify(){result.abort().await;return Err(e);}Ok(result)
    }

    pub(crate) async fn tag(root:&Path,exe:&Path,main:&str,other:&str,tag:&str,object:&str,lease:&'a IndexLease)->Result<Self>{
        leaf(other)?;leaf(tag)?;
        let valid=|x:&str|matches!(x.len(),40|64)&&x.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b));
        if other.eq_ignore_ascii_case("main")||!valid(main)||!valid(object)||main.len()!=object.len(){return Err(Error::Invalid);}
        let g=root.join(".git");let p=g.join("refs/tags").join(tag);
        absent(&p)?;absent(&g.join("logs/refs/tags").join(tag))?;
        let checks=vec![(g.join("refs/heads/main"),main.to_owned()),(g.join("refs/heads").join(other),main.to_owned())];
        absent(&g.join("logs/refs/heads").join(other))?;
        let q=format!("start\noption no-deref\ncreate refs/tags/{tag} {object}\nprepare\n");
        let locks=vec![g.join("refs/tags").join(format!("{tag}.lock"))];
        let mut guard=PreparedStage::pin_profile(root,exe,"main",main,Some(other),lease).await?;
        let mut result=match Self::pin(root,exe,b"ref: refs/heads/main\n",checks,Some(p),q,locks,lease,None).await{
            Ok(p)=>p,Err(e)=>{let _=guard.finish().await;return Err(e);}
        };
        result.guard=Some(guard);
        if let Err(e)=result.verify(){result.abort().await;return Err(e);}Ok(result)
    }
    pub(crate) async fn switch(root:&Path,exe:&Path,main:&str,other:&str,lease:&'a IndexLease)->Result<Self>{
        leaf(other)?;if other.eq_ignore_ascii_case("main")||!matches!(main.len(),40|64)||!main.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(Error::Invalid);}
        let g=root.join(".git");let checks=vec![(g.join("refs/heads/main"),main.to_owned()),(g.join("refs/heads").join(other),main.to_owned())];
        // Git files backend cannot verify the old HEAD referent in the same
        // transaction as symref-update HEAD (it would double-lock HEAD).
        // Exact old symbolic target CAS plus target ref lock, physical
        // old-ref re-observation, index exclusion, and same commit/tree
        // scope prevent working-layer overwrite. Readback catches divergence.
        let q=format!("start\noption no-deref\nverify refs/heads/{other} {main}\noption no-deref\nsymref-update HEAD refs/heads/{other} ref refs/heads/main\nprepare\n");
        let locks=vec![g.join("HEAD.lock"),g.join("refs/heads").join(format!("{other}.lock"))];
        absent(&g.join("logs/refs/heads").join(other))?;
        Self::pin(root,exe,b"ref: refs/heads/main\n",checks,None,q,locks,lease,Some(main.to_owned())).await
    }
    /// Ordinary single main and exact same-commit lightweight tag only.
    /// A cooperating update of current main conflicts with native HEAD.lock;
    /// exact old symbolic HEAD bytes and both direct refs are reobserved
    /// under those native locks. No checkout/index/worktree operation.
    pub(crate) async fn detach_current_tag(root:&Path,exe:&Path,main:&str,tag:&str,lease:&'a IndexLease)->Result<Self>{
        leaf(tag)?;if tag.eq_ignore_ascii_case("main")||tag.eq_ignore_ascii_case("HEAD")||
            !matches!(main.len(),40|64)||!main.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))||main.bytes().all(|b|b==b'0'){return Err(Error::Invalid);}
        let g=root.join(".git");let p=g.join("refs/tags").join(tag);
        for path in [g.join("packed-refs"),g.join("packed-refs.lock"),g.join("logs/HEAD"),g.join("logs/refs/heads/main"),g.join("logs/refs/tags").join(tag)]{absent(&path)?;}
        let checks=vec![(g.join("refs/heads/main"),main.to_owned()),(p,main.to_owned())];
        let q=format!("start\noption no-deref\nverify refs/tags/{tag} {main}\noption no-deref\nupdate HEAD {main} {main}\nprepare\n");
        let locks=vec![g.join("HEAD.lock"),g.join("refs/tags").join(format!("{tag}.lock"))];
        Self::pin(root,exe,b"ref: refs/heads/main\n",checks,None,q,locks,lease,Some(main.to_owned())).await
    }
    pub(crate) async fn detach(root:&Path,exe:&Path,main:&str,other:&str,tag:&str,tag_object:&str,lease:&'a IndexLease)->Result<Self>{
        leaf(other)?;leaf(tag)?;let valid=|x:&str|matches!(x.len(),40|64)&&x.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b));
        if other.eq_ignore_ascii_case("main")||!valid(main)||!valid(tag_object)||main.len()!=tag_object.len(){return Err(Error::Invalid);}
        let g=root.join(".git");let checks=vec![(g.join("refs/heads/main"),main.to_owned()),(g.join("refs/heads").join(other),main.to_owned()),(g.join("refs/tags").join(tag),tag_object.to_owned())];
        let q=format!("start\noption no-deref\nverify refs/heads/main {main}\noption no-deref\nverify refs/tags/{tag} {tag_object}\noption no-deref\nupdate HEAD {main} {main}\nprepare\n");
        let locks=vec![g.join("HEAD.lock"),g.join("refs/heads/main.lock"),g.join("refs/tags").join(format!("{tag}.lock"))];
        absent(&g.join("logs/refs/heads").join(other))?;absent(&g.join("logs/refs/tags").join(tag))?;
        Self::pin(root,exe,format!("ref: refs/heads/{other}\n").as_bytes(),checks,None,q,locks,lease,Some(main.to_owned())).await
    }
    async fn pin(root:&Path,exe:&Path,expected_head:&[u8],checks:Vec<(PathBuf,String)>,absent_ref:Option<PathBuf>,
        q:String,paths:Vec<PathBuf>,lease:&'a IndexLease,head_update:Option<String>)->Result<Self>{
        if !root.is_absolute()||!exe.is_absolute()||lease.root!=root||fs::canonicalize(root).map_err(|_|Error::Unverified)?!=root{return Err(Error::Unsupported);}
        lease.verify()?;let before=Snapshot::read(root)?;if before.head!=expected_head{return Err(Error::Stale);}
        let tag_dir=directory(&root.join(".git/refs/tags"))?;let logs=RefLogSnapshot::read(root)?;
        if !checks.first().is_some_and(|(_,oid)|logs.valid_tip(oid)){return Err(Error::Unverified);}let mut refs=Vec::new();
        for (p,oid) in checks{let (id,b)=regular(&p)?;if b!=format!("{oid}\n").as_bytes(){return Err(Error::Stale);}refs.push((p,id,b));}
        for p in &paths{absent(p)?;}
        let mut cmd=Command::new(exe);
        cmd.env_clear().env("HOME",root).env("LC_ALL","C").env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null")
            .env("GIT_TERMINAL_PROMPT","0").env("GIT_ALLOW_PROTOCOL","").current_dir(root)
            .args(["--no-pager","-c","maintenance.auto=false","-c","gc.auto=0","-c","core.logAllRefUpdates=false","-c","core.hooksPath=/dev/null","update-ref","--stdin"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        if head_update.is_some(){
            // Owned same-tip navigation has a fixed application identity and
            // explicit message. In strict ordinary no-log profile this creates
            // no new log because logAllRefUpdates stays false.
            cmd.args(["-m","GitDock same-tip navigation"]).env("GIT_COMMITTER_NAME","GitDock Owned").env("GIT_COMMITTER_EMAIL","owned@example.invalid")
                .env("GIT_AUTHOR_NAME","GitDock Owned").env("GIT_AUTHOR_EMAIL","owned@example.invalid");
        }
        let (child,isolation)=process_isolation::spawn(cmd).await.map_err(|_|Error::Unverified)?;
        let mut t=Self{root:root.into(),before,lease,tag_dir,refs,absent:absent_ref,guard:None,logs,head_update,child,isolation,locks:Vec::new()};
        if t.exchange(&q,b"start: ok\nprepare: ok\n").await.is_err(){t.abort().await;return Err(Error::Unverified);}
        let checks=(||{for p in paths{let id=regular(&p)?.0;t.locks.push((p,id));}t.verify()?;Ok(())})();
        if let Err(e)=checks{t.abort().await;Err(e)}else{Ok(t)}
    }
    fn verify(&self)->Result<()>{
        self.lease.verify()?;self.logs.same(&self.root)?;if let Some(g)=&self.guard{g.verify()?;}if Snapshot::read(&self.root)?!=self.before||directory(&self.root.join(".git/refs/tags"))?!=self.tag_dir{return Err(Error::Stale);}
        for (p,id,b) in &self.refs{let actual=regular(p)?;if actual.0!=*id||actual.1!=*b{return Err(Error::Stale);}}
        if let Some(p)=&self.absent{absent(p)?;}
        if self.locks.is_empty(){return Err(Error::Unverified);}
        for (p,id) in &self.locks{if regular(p)?.0!=*id{return Err(Error::Stale);}}Ok(())
    }
    async fn exchange(&mut self,command:&str,expected:&[u8])->Result<()>{
        timeout(WAIT,async{self.child.stdin.as_mut().ok_or(Error::Unverified)?.write_all(command.as_bytes()).await.map_err(|_|Error::Unverified)?;
            let mut out=vec![0;expected.len()];self.child.stdout.as_mut().ok_or(Error::Unverified)?.read_exact(&mut out).await.map_err(|_|Error::Unverified)?;
            if out!=expected{return Err(Error::Unverified);}Ok(())}).await.map_err(|_|Error::Unverified)?
    }
    // Historical progress witness only: exact native prepare ACK was already
    // checked by pin(), then locks and unreaped child are observed together.
    #[cfg(target_os="linux")]
    pub(crate) fn observe_prepared_child(&mut self)->Result<()>{
        self.verify()?;
        if !self.isolation.observe_unreaped_live(&self.child).map_err(|_|Error::Unverified)?{return Err(Error::Unverified);}
        self.verify()
    }
    async fn stop(&mut self)->bool{self.child.stdin.take();match timeout(WAIT,self.isolation.wait(&mut self.child)).await{Ok(Ok(s))=>s.success(),_=>{let _=self.isolation.stop();false}}}
    pub(crate) async fn abort(mut self){let _=self.exchange("abort\n",b"abort: ok\n").await;self.stop().await;if let Some(mut guard)=self.guard.take(){let _=guard.finish().await;}}
    pub(crate) async fn commit(mut self)->Publication{
        if self.verify().is_err(){self.abort().await;return Publication::Unknown;}
        let result=self.exchange("commit\n",b"commit: ok\n").await;let stopped=self.stop().await;
        let mut released=true;
        if let Some(mut guard)=self.guard.take(){let intact=guard.verify().is_ok()&&self.logs.same(&self.root).is_ok();released=guard.finish().await&&intact;}
        let log_ok=if let Some(oid)=&self.head_update{self.logs.check_head_after(&self.root,oid).is_ok()}else{self.logs.same(&self.root).is_ok()};
        if result.is_ok()&&stopped&&released&&log_ok{Publication::Published}else{Publication::Unknown}
    }
}

#[cfg(test)]
mod navigation_log_gate_tests{
    use super::*;
    // Primitive-only defense in depth: the production ordinary profile still
    // refuses any hook. A hook appearing after that profile was observed must
    // not run at the earlier native prepare/abort boundary either.
    #[tokio::test]
    async fn same_tip_navigation_never_invokes_reference_transaction_hook_both_formats(){
        use std::os::unix::fs::PermissionsExt;
        let exe=std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|p|p.join("git")).find(|p|p.is_absolute()&&p.is_file()).unwrap().canonicalize().unwrap();
        for fmt in ["sha1","sha256"]{
            let temp=tempfile::tempdir().unwrap();let root=temp.path().canonicalize().unwrap();
            let git=|a:&[&str]|{let o=std::process::Command::new(&exe).current_dir(&root).env_clear().env("HOME",&root).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(a).output().unwrap();assert!(o.status.success(),"{a:?}");o.stdout};
            git(&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);fs::write(root.join("draft"),b"content\n").unwrap();git(&["add","draft"]);git(&["-c","core.logAllRefUpdates=false","-c","user.name=Fixture","-c","user.email=f@example.invalid","commit","-qm","first"]);
            let oid=String::from_utf8(git(&["rev-parse","HEAD"])).unwrap().trim_end().to_owned();git(&["-c","core.logAllRefUpdates=false","tag","release",&oid]);
            let hookdir=root.join(".git/hooks");fs::create_dir_all(&hookdir).unwrap();let hook=hookdir.join("reference-transaction");
            fs::write(&hook,b"#!/bin/sh\nprintf '%s\\n' \"$1\" >> .git/reference-transaction-fixture-marker\n").unwrap();fs::set_permissions(&hook,fs::Permissions::from_mode(0o700)).unwrap();
            let marker=root.join(".git/reference-transaction-fixture-marker");
            // Independent native control proves the fixture hook is executable.
            git(&["-c","core.logAllRefUpdates=false","update-ref","refs/tags/probe",&oid]);assert!(fs::read(&marker).unwrap().split(|b|*b==b'\n').any(|line|line==b"prepared"));git(&["-c","core.logAllRefUpdates=false","update-ref","-d","refs/tags/probe",&oid]);fs::remove_file(&marker).unwrap();
            let raw=fs::read(root.join(".git/index")).unwrap();let lease=IndexLease::acquire(&root).unwrap();
            let mut guard=PreparedStage::pin(&root,&exe,"main",&oid,&lease).await.unwrap();assert!(!marker.exists());assert!(guard.finish().await);assert!(!marker.exists());
            let p=PreparedBranchRefs::pin(&root,&exe,&oid,None,"other",&oid,&lease).await.unwrap();assert!(!marker.exists());assert!(matches!(p.commit().await,Publication::Published));assert!(!marker.exists());
            let p=PreparedBranchRefs::pin(&root,&exe,&oid,Some("other"),"renamed",&oid,&lease).await.unwrap();assert!(matches!(p.commit().await,Publication::Published));assert!(!marker.exists());
            let p=PreparedBranchDelete::pin(&root,&exe,&oid,"renamed",&oid,&lease).await.unwrap();assert!(matches!(p.commit().await,Publication::Published));assert!(!marker.exists());
            let p=PreparedNavigation::tag_current(&root,&exe,&oid,"another-tag",&lease).await.unwrap();assert!(matches!(p.commit().await,Publication::Published));assert!(!marker.exists());
            let p=PreparedNavigation::detach_current_tag(&root,&exe,&oid,"release",&lease).await.unwrap();assert!(!marker.exists());p.abort().await;assert!(!marker.exists());
            let p=PreparedNavigation::detach_current_tag(&root,&exe,&oid,"release",&lease).await.unwrap();assert!(!marker.exists());assert!(matches!(p.commit().await,Publication::Published));assert!(!marker.exists());drop(lease);
            assert_eq!(fs::read(root.join(".git/index")).unwrap(),raw);assert_eq!(fs::read(root.join(".git/HEAD")).unwrap(),format!("{oid}\n").as_bytes());assert_eq!(fs::read(root.join(".git/refs/heads/main")).unwrap(),format!("{oid}\n").as_bytes());assert_eq!(fs::read(root.join(".git/refs/tags/release")).unwrap(),format!("{oid}\n").as_bytes());
        }
    }
    #[tokio::test]
    async fn tag_split_and_same_tip_navigation_have_exact_log_effects_both_formats(){
        let exe=std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|p|p.join("git")).find(|p|p.is_absolute()&&p.is_file()).unwrap().canonicalize().unwrap();
        for fmt in ["sha1","sha256"]{
            let temp=tempfile::tempdir().unwrap();let path=temp.path().canonicalize().unwrap();let root=path.as_path();
            let git=|a:&[&str]|{let o=std::process::Command::new(&exe).current_dir(root).env_clear().env("HOME",root).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(a).output().unwrap();assert!(o.status.success(),"{a:?}");o.stdout};
            git(&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);fs::write(root.join("draft"),b"content\n").unwrap();git(&["add","draft"]);
            git(&["-c","user.name=Fixture","-c","user.email=f@example.invalid","commit","-qm","first"]);
            let oid=String::from_utf8(git(&["rev-parse","HEAD"])).unwrap().trim_end().to_owned();let raw=fs::read(root.join(".git/index")).unwrap();
            let logs=RefLogSnapshot::read(root).unwrap();let lease=IndexLease::acquire(root).unwrap();
            let p=PreparedBranchRefs::pin(root,&exe,&oid,None,"other",&oid,&lease).await.unwrap();assert!(matches!(p.commit().await,Publication::Published));assert!(logs.same(root).is_ok());
            let p=PreparedNavigation::tag(root,&exe,&oid,"other","tag",&oid,&lease).await.unwrap();
            for f in ["HEAD.lock","refs/heads/main.lock","refs/heads/other.lock","refs/tags/tag.lock"]{assert!(root.join(".git").join(f).is_file());}
            assert!(matches!(p.commit().await,Publication::Published));assert!(logs.same(root).is_ok());assert_eq!(git(&["rev-parse","refs/tags/tag"]),format!("{oid}\n").as_bytes());
            let p=PreparedNavigation::switch(root,&exe,&oid,"other",&lease).await.unwrap();assert!(matches!(p.commit().await,Publication::Published));assert!(logs.check_head_after(root,&oid).is_ok());
            let switched=RefLogSnapshot::read(root).unwrap();assert_eq!(git(&["symbolic-ref","HEAD"]),b"refs/heads/other\n");
            let p=PreparedNavigation::detach(root,&exe,&oid,"other","tag",&oid,&lease).await.unwrap();assert!(matches!(p.commit().await,Publication::Published));assert!(switched.check_head_after(root,&oid).is_ok());drop(lease);
            assert_eq!(fs::read(root.join(".git/HEAD")).unwrap(),format!("{oid}\n").as_bytes());assert_eq!(fs::read(root.join(".git/index")).unwrap(),raw);
            assert!(!root.join(".git/logs/refs/heads/other").exists());assert!(!root.join(".git/logs/refs/tags/tag").exists());
            let p=root.join(".git/logs/HEAD");let mut log=fs::read(&p).unwrap();log.extend_from_slice(b"extra unexpected line\n");fs::write(p,log).unwrap();assert!(switched.check_head_after(root,&oid).is_err());
        }
    }
}

// Strict ordinary first-stash ref publication. Reuse the same verified
// native abort-only main/HEAD guard as shared branch/tag safety. The second
// native process can commit ONLY the absent refs/stash creation, never a
// main verification update. No generic navigation gate is widened.
pub(crate) struct PreparedStash<'a>{
    root:PathBuf, before:Snapshot, lease:&'a IndexLease, guard:PreparedStage<'a>,
    logs:RefLogSnapshot, parents:(Identity,Identity), object:String, actor:String, message:String,
    child:Child,isolation:Isolation,lock:Option<Identity>,
}
impl<'a> PreparedStash<'a>{
    pub(crate) async fn pin(root:&Path,exe:&Path,main:&str,object:&str,name:&str,email:&str,message:&str,lease:&'a IndexLease)->Result<Self>{
        let oid=|v:&str|matches!(v.len(),40|64)&&v.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))&&v.bytes().any(|b|b!=b'0');
        if !root.is_absolute()||!exe.is_absolute()||lease.root!=root||fs::canonicalize(root).map_err(|_|Error::Unverified)?!=root||
            !oid(main)||!oid(object)||main.len()!=object.len()||main==object||name.is_empty()||name.len()>80||name.trim()!=name||
            !name.bytes().all(|b|b.is_ascii_alphanumeric()||b" ._-'".contains(&b))||email.len()>128||email.split('@').count()!=2||
            email.starts_with('@')||email.ends_with('@')||!email.bytes().all(|b|b.is_ascii_alphanumeric()||b"._+-@".contains(&b))||
            !message.starts_with("On main: ")||message.len()>300||message.bytes().any(|b|b<32||b==127)||message.as_bytes().windows(2).any(|b|b==b"  "){return Err(Error::Unsupported);}
        lease.verify()?;let before=Snapshot::read(root)?;
        if before.head!=b"ref: refs/heads/main\n"{return Err(Error::Stale);}
        let g=root.join(".git");let logs=RefLogSnapshot::read(root)?;
        if !logs.valid_tip(main){return Err(Error::Unverified);}
        let parents=(directory(&g.join("refs"))?,directory(&g.join("logs/refs"))?);
        for p in ["refs/stash","refs/stash.lock","logs/refs/stash"]{absent(&g.join(p))?;}
        // Main/HEAD verification always ABORTS, including if second process
        // cannot start or its stash lock cannot be demonstrated.
        let mut guard=PreparedStage::pin(root,exe,"main",main,lease).await?;
        let mut cmd=Command::new(exe);
        cmd.env_clear().env("HOME",root).env("LC_ALL","C").env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null")
            .env("GIT_TERMINAL_PROMPT","0").env("GIT_ALLOW_PROTOCOL","").current_dir(root)
            .env("GIT_COMMITTER_NAME",name).env("GIT_COMMITTER_EMAIL",email).env("GIT_AUTHOR_NAME",name).env("GIT_AUTHOR_EMAIL",email)
            .args(["--no-pager","-c","maintenance.auto=false","-c","gc.auto=0","-c","core.logAllRefUpdates=false","-c","core.hooksPath=/dev/null","update-ref","--stdin","--create-reflog","-m",message])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let (child,isolation)=match process_isolation::spawn(cmd).await{Ok(v)=>v,Err(_)=>{let _=guard.finish().await;return Err(Error::Unverified);}};
        let mut tx=Self{root:root.into(),before,lease,guard,logs,parents,object:object.into(),actor:format!("{name} <{email}>"),message:message.into(),child,isolation,lock:None};
        let q=format!("start\noption no-deref\ncreate refs/stash {object}\nprepare\n");
        if tx.exchange(&q,b"start: ok\nprepare: ok\n").await.is_err(){tx.abort().await;return Err(Error::Unverified);}
        let checks=(||{tx.lock=Some(regular(&g.join("refs/stash.lock"))?.0);tx.verify()})();
        if let Err(e)=checks{tx.abort().await;Err(e)}else{Ok(tx)}
    }
    fn guarded(&self)->Result<()>{
        self.lease.verify()?;self.guard.verify()?;self.logs.same(&self.root)?;
        let g=self.root.join(".git");
        if Snapshot::read(&self.root)?!=self.before||
            (directory(&g.join("refs"))?,directory(&g.join("logs/refs"))?)!=self.parents{return Err(Error::Stale);}
        Ok(())
    }
    pub(crate) fn verify(&self)->Result<()>{
        self.guarded()?;let g=self.root.join(".git");
        absent(&g.join("refs/stash"))?;absent(&g.join("logs/refs/stash"))?;
        if Some(regular(&g.join("refs/stash.lock"))?.0)!=self.lock{return Err(Error::Stale);}Ok(())
    }
    fn post(&self)->Result<()>{
        self.guarded()?;let g=self.root.join(".git");
        absent(&g.join("refs/stash.lock"))?;
        if regular(&g.join("refs/stash"))?.1!=format!("{}\n",self.object).as_bytes(){return Err(Error::Unverified);}
        let (_,raw)=regular(&g.join("logs/refs/stash"))?;
        if raw.len()>1024{return Err(Error::Unverified);}
        let prefix=format!("{} {} {} ","0".repeat(self.object.len()),self.object,self.actor);
        let suffix=format!("\t{}\n",self.message);
        let date=raw.strip_prefix(prefix.as_bytes()).and_then(|b|b.strip_suffix(suffix.as_bytes())).ok_or(Error::Unverified)?;
        let mut fields=date.split(|b|*b==b' ');let seconds=fields.next().ok_or(Error::Unverified)?;let zone=fields.next().ok_or(Error::Unverified)?;
        if seconds.is_empty()||!seconds.iter().all(|b|b.is_ascii_digit())||zone.len()!=5||
            !matches!(zone[0],b'+'|b'-')||!zone[1..].iter().all(|b|b.is_ascii_digit())||fields.next().is_some(){return Err(Error::Unverified);}
        Ok(())
    }
    async fn exchange(&mut self,command:&str,expected:&[u8])->Result<()>{
        timeout(WAIT,async{
            self.child.stdin.as_mut().ok_or(Error::Unverified)?.write_all(command.as_bytes()).await.map_err(|_|Error::Unverified)?;
            let mut out=vec![0;expected.len()];self.child.stdout.as_mut().ok_or(Error::Unverified)?.read_exact(&mut out).await.map_err(|_|Error::Unverified)?;
            if out!=expected{return Err(Error::Unverified);}Ok(())
        }).await.map_err(|_|Error::Unverified)?
    }
    async fn stop(&mut self)->bool{
        self.child.stdin.take();
        match timeout(WAIT,self.isolation.wait(&mut self.child)).await{Ok(Ok(s))=>s.success(),_=>{let _=self.isolation.stop();false}}
    }
    pub(crate) async fn abort(mut self){let _=self.exchange("abort\n",b"abort: ok\n").await;self.stop().await;let _=self.guard.finish().await;}
    pub(crate) async fn commit(mut self)->Publication{
        if self.verify().is_err(){self.abort().await;return Publication::Unknown;}
        let committed=self.exchange("commit\n",b"commit: ok\n").await.is_ok();let stopped=self.stop().await;
        // Verify the actual new ref/reflog while the independent main/HEAD
        // verification lock still exists. Only then release by native abort.
        let post=committed&&stopped&&self.post().is_ok();let released=self.guard.finish().await;
        if post&&released&&self.logs.same(&self.root).is_ok(){Publication::Published}else{Publication::Unknown}
    }
}

// GD219 only: native expected-absent main ref reservation with either a
// missing index or one exact physical existing index. No ref transaction
// is committed. This is distinct from the born PreparedStage gate.
#[cfg(target_os="linux")]
#[derive(Clone,PartialEq,Eq)]
struct UnbornStageSnapshot{
    root:Identity,common:Identity,heads:Identity,objects:Identity,
    config:[u8;32],head:Vec<u8>,index:Option<(Identity,[u8;32])>,logs:RefLogSnapshot,
}
#[cfg(target_os="linux")]
impl UnbornStageSnapshot{
    fn read(root:&Path)->Result<Self>{
        let g=root.join(".git");
        for p in ["refs/heads/main","packed-refs","commondir","worktrees","reftable","objects/info/alternates"]{absent(&g.join(p))?;}
        let (_,head)=regular(&g.join("HEAD"))?;if head!=b"ref: refs/heads/main\n"{return Err(Error::Stale);}
        let (_,config)=regular(&g.join("config"))?;let logs=RefLogSnapshot::read(root)?;
        if logs.head.is_some()||logs.main.is_some(){return Err(Error::Unsupported);}
        let index=match fs::symlink_metadata(g.join("index")){
            Err(e)if e.kind()==std::io::ErrorKind::NotFound=>None,
            Ok(_)=>{let (id,raw)=regular(&g.join("index"))?;Some((id,Sha256::digest(raw).into()))},
            Err(_)=>return Err(Error::Unverified),
        };
        Ok(Self{root:directory(root)?,common:directory(&g)?,heads:directory(&g.join("refs/heads"))?,objects:directory(&g.join("objects"))?,
            config:Sha256::digest(config).into(),head,index,logs})
    }
}
#[cfg(target_os="linux")]
pub(crate) struct PreparedUnbornStage<'a>{
    root:PathBuf,before:UnbornStageSnapshot,lease:&'a IndexLease,child:Child,isolation:Isolation,locks:Option<(Identity,Identity)>,
}
#[cfg(target_os="linux")]
impl<'a> PreparedUnbornStage<'a>{
    pub(crate) async fn pin(root:&Path,exe:&Path,width:usize,expected_index:Option<(Identity,[u8;32])>,lease:&'a IndexLease)->Result<Self>{
        if !matches!(width,40|64)||!root.is_absolute()||!exe.is_absolute()||lease.root!=root||fs::canonicalize(root).map_err(|_|Error::Unverified)?!=root{return Err(Error::Unsupported);}
        let before=UnbornStageSnapshot::read(root)?;if before.index!=expected_index{return Err(Error::Stale);}
        lease.verify()?;let g=root.join(".git");absent(&g.join("HEAD.lock"))?;absent(&g.join("refs/heads/main.lock"))?;
        let mut cmd=Command::new(exe);cmd.env_clear().env("HOME",root).env("LC_ALL","C").env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null")
            .env("GIT_TERMINAL_PROMPT","0").env("GIT_ALLOW_PROTOCOL","").current_dir(root)
            .args(["--no-pager","-c","maintenance.auto=false","-c","gc.auto=0","-c","core.logAllRefUpdates=false","-c","core.hooksPath=/dev/null","update-ref","--stdin"])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let(child,isolation)=process_isolation::spawn(cmd).await.map_err(|_|Error::Unverified)?;
        let mut tx=Self{root:root.into(),before,lease,child,isolation,locks:None};
        let q=format!("start\noption no-deref\nverify refs/heads/main {}\nprepare\n","0".repeat(width));
        if tx.exchange(&q,b"start: ok\nprepare: ok\n").await.is_err(){tx.abort().await;return Err(Error::Unverified);}
        let locks=tx.lock_id();match locks{Ok(ids)=>{tx.locks=Some(ids);if tx.verify().is_ok(){Ok(tx)}else{tx.abort().await;Err(Error::Stale)}},Err(e)=>{tx.abort().await;Err(e)}}
    }
    async fn exchange(&mut self,q:&str,expected:&[u8])->Result<()>{
        timeout(WAIT,async{self.child.stdin.as_mut().ok_or(Error::Unverified)?.write_all(q.as_bytes()).await.map_err(|_|Error::Unverified)?;
            let mut out=vec![0;expected.len()];self.child.stdout.as_mut().ok_or(Error::Unverified)?.read_exact(&mut out).await.map_err(|_|Error::Unverified)?;
            if out!=expected{return Err(Error::Unverified);}Ok(())}).await.map_err(|_|Error::Unverified)?
    }
    fn lock_id(&self)->Result<(Identity,Identity)>{let g=self.root.join(".git");Ok((regular(&g.join("HEAD.lock"))?.0,regular(&g.join("refs/heads/main.lock"))?.0))}
    fn same(&self)->Result<()>{if UnbornStageSnapshot::read(&self.root)?!=self.before||Some(self.lock_id()?)!=self.locks{return Err(Error::Stale);}Ok(())}
    pub(crate) fn verify(&self)->Result<()>{self.lease.verify()?;self.same()}
    async fn finish(&mut self)->bool{
        let ok=self.exchange("abort\n",b"abort: ok\n").await.is_ok();self.child.stdin.take();
        let stopped=match timeout(WAIT,self.isolation.wait(&mut self.child)).await{Ok(Ok(s))=>s.success(),_=>{let _=self.isolation.stop();false}};
        ok&&stopped
    }
    pub(crate) async fn abort(mut self){let _=self.finish().await;}
    pub(crate) async fn publish(mut self,bytes:&[u8],expected:[u8;32])->Publication{
        use std::{io::Write,os::{fd::AsRawFd,unix::fs::OpenOptionsExt}};
        if self.verify().is_err()||bytes.len()>LIMIT as usize||bytes.len()<12||!bytes.starts_with(b"DIRC")||<[u8;32]>::from(Sha256::digest(bytes))!=expected{self.abort().await;return Publication::Rejected;}
        let mut handle=&self.lease._handle;
        if handle.write_all(bytes).and_then(|_|handle.sync_all()).is_err(){self.abort().await;return Publication::Unknown;}
        let g=self.root.join(".git");let lock=g.join("index.lock");
        if !regular(&lock).ok().is_some_and(|(id,b)|id==self.lease.identity&&b==bytes)||self.same().is_err(){self.abort().await;return Publication::Unknown;}
        let dir=match fs::OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY|libc::O_NOFOLLOW|libc::O_CLOEXEC).open(&g){
            Ok(d)if d.metadata().is_ok_and(|m|(m.dev(),m.ino())==self.before.common)=>d,
            _=>{self.abort().await;return Publication::Unknown;}
        };
        // Existing index: expected-old native cooperative lock CAS. Missing
        // index: atomic no-replace, never overwrite a competing new index.
        let flags=if self.before.index.is_none(){libc::RENAME_NOREPLACE}else{0};
        if self.same().is_err()||unsafe{libc::renameat2(dir.as_raw_fd(),c"index.lock".as_ptr(),dir.as_raw_fd(),c"index".as_ptr(),flags)}!=0||dir.sync_all().is_err(){
            self.abort().await;return Publication::Unknown;
        }
        let ok=self.finish().await;
        let mut after=self.before.clone();after.index=Some((self.lease.identity,expected));
        if ok&&UnbornStageSnapshot::read(&self.root).ok()==Some(after)&&regular(&g.join("index")).ok().is_some_and(|(id,b)|id==self.lease.identity&&b==bytes){
            Publication::Published
        }else{Publication::Unknown}
    }
}
