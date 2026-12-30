//! Real generated local transfer foundation. Normal runtime is deliberately
//! not wired until installation attestation and hostile-path review pass.
//! No user paths/remote URLs/commands enter the typed plan; no transport helpers
//! or network. The test lane exercises pinned builtins, immutable receipts,
//! one-shot claims and target-ref CAS, then verifies actual receiver contents.
use crate::{pb,git::{Cancel,failure},task_ledger::{self,Key,Ledger,State,Task,Confirmation,Intent,Outcome},
    task_store::{self,Store,RecordSpec,Kind},process_isolation};
use sha2::{Digest,Sha256};
use std::{fs,io::{Read,Write,Cursor},os::unix::fs::{MetadataExt,OpenOptionsExt,PermissionsExt},
    path::{Path,PathBuf},process::Stdio,time::Duration};
use tokio::{io::{AsyncReadExt,AsyncWriteExt},process::Command};
const REF:&str="refs/heads/main";
const MAX_PACK:usize=4*1024*1024;
const MAX_EXE:usize=64*1024*1024;
const MAX_TREE:usize=16*1024*1024;
type Result<T>=std::result::Result<T,pb::Failure>;
fn invalid()->pb::Failure{failure(pb::ErrorCode::InvalidRequest,"自有远端演练参数或确认无效")}
fn stale()->pb::Failure{failure(pb::ErrorCode::StaleContext,"自有演练工作区或远端证据已变化；未重放")}
fn denied()->pb::Failure{failure(pb::ErrorCode::Unsupported,"自有远端能力尚未通过当前安装登记；普通仓库仍只读")}
fn busy()->pb::Failure{failure(pb::ErrorCode::Busy,"自有远端任务或资源正被占用")}
fn canceled()->pb::Failure{failure(pb::ErrorCode::Canceled,"演练已取消；如结果未知需只读核对")}
fn check(c:&Cancel)->Result<()>{if *c.borrow(){Err(canceled())}else{Ok(())}}
fn key(bytes:&[u8])->Key{Key(Sha256::digest(bytes).into())}
fn field(h:&mut Sha256,b:&[u8]){h.update((b.len() as u64).to_be_bytes());h.update(b);}
fn domain(name:&[u8],b:&[u8])->Key{let mut h=Sha256::new();field(&mut h,name);field(&mut h,b);Key(h.finalize().into())}
fn ledger_err(e:task_ledger::Error)->pb::Failure{match e{task_ledger::Error::Busy=>busy(),task_ledger::Error::Invalid=>invalid(),_=>stale()}}
fn store_err(e:task_store::Error)->pb::Failure{match e{task_store::Error::Busy=>busy(),task_store::Error::Canceled=>canceled(),_=>stale()}}
fn owner_md(m:&fs::Metadata)->bool{m.uid()==unsafe{libc::geteuid()}}
fn dir_id(path:&Path)->Result<Key>{
    let m=fs::symlink_metadata(path).map_err(|_|stale())?;
    if !m.is_dir()||!owner_md(&m){return Err(stale());}
    let mut h=Sha256::new();field(&mut h,b"gitdock/owned-remote-directory/v1");field(&mut h,path.as_os_str().as_encoded_bytes());
    h.update(m.dev().to_be_bytes());h.update(m.ino().to_be_bytes());Ok(Key(h.finalize().into()))
}
fn private(path:&Path)->Result<Key>{
    let m=fs::symlink_metadata(path).map_err(|_|stale())?;
    if !m.is_dir()||!owner_md(&m)||m.mode()&0o777!=0o700{return Err(stale());}
    dir_id(path)
}
fn create_private(path:&Path)->Result<()>{
    fs::create_dir(path).map_err(|_|stale())?;
    fs::set_permissions(path,fs::Permissions::from_mode(0o700)).map_err(|_|stale())?;private(path)?;Ok(())
}
fn regular(path:&Path,max:usize)->Result<Vec<u8>>{
    let mut f=fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(path).map_err(|_|stale())?;
    let a=f.metadata().map_err(|_|stale())?;
    if !a.is_file()||!owner_md(&a)||a.nlink()!=1||a.len()>max as u64{return Err(stale());}
    let mut out=Vec::new();(&mut f).take(max as u64+1).read_to_end(&mut out).map_err(|_|stale())?;
    let b=fs::symlink_metadata(path).map_err(|_|stale())?;
    if !b.is_file()||!owner_md(&b)||b.nlink()!=1||out.len()>max||
        (a.dev(),a.ino(),a.len(),a.mtime(),a.mtime_nsec(),a.ctime(),a.ctime_nsec())!=(b.dev(),b.ino(),b.len(),b.mtime(),b.mtime_nsec(),b.ctime(),b.ctime_nsec()){return Err(stale());}
    Ok(out)
}
fn snapshot(root:&Path,receiver_metadata_only:bool,c:&Cancel)->Result<Key>{
    fn scan(path:&Path,root:&Path,meta_only:bool,device:u64,depth:u32,budget:&mut(usize,usize),h:&mut Sha256,c:&Cancel)->Result<()>{
        check(c)?;if depth>20{return Err(stale());}
        let m=fs::symlink_metadata(path).map_err(|_|stale())?;
        if !m.is_dir()||!owner_md(&m)||m.dev()!=device{return Err(stale());}
        let mut entries=fs::read_dir(path).map_err(|_|stale())?.collect::<std::io::Result<Vec<_>>>().map_err(|_|stale())?;
        entries.sort_by_key(|x|x.file_name());
        for e in entries{
            check(c)?;budget.0+=1;if budget.0>2048{return Err(stale());}
            let p=e.path();let rel=p.strip_prefix(root).map_err(|_|stale())?;let name=rel.to_str().ok_or_else(stale)?;
            if meta_only&&(name=="objects"||name==REF){continue;}
            // Git may never operate on symlinked, hard-linked or foreign files.
            let m=fs::symlink_metadata(&p).map_err(|_|stale())?;
            if !owner_md(&m)||m.dev()!=device{return Err(stale());}
            field(h,name.as_bytes());h.update((m.mode()&0o777).to_be_bytes());h.update(m.ino().to_be_bytes());
            if m.is_dir(){field(h,b"dir");scan(&p,root,meta_only,device,depth+1,budget,h,c)?;}
            else if m.is_file(){field(h,b"file");let data=regular(&p,MAX_PACK)?;budget.1+=data.len();if budget.1>MAX_TREE{return Err(stale());}field(h,&data);}
            else{return Err(stale());}
        }Ok(())
    }
    let mut h=Sha256::new();field(&mut h,b"gitdock/owned-remote-snapshot/v1");
    let device=fs::symlink_metadata(root).map_err(|_|stale())?.dev();
    scan(root,root,receiver_metadata_only,device,0,&mut(0,0),&mut h,c)?;Ok(Key(h.finalize().into()))
}
fn oid(value:&str,format:&str)->bool{
    value.len()==if format=="sha256"{64}else{40}&&value.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f'))&&value.bytes().any(|b|b!=b'0')
}
fn line(bytes:Vec<u8>)->Result<String>{String::from_utf8(bytes.strip_suffix(b"\n").ok_or_else(stale)?.to_vec()).map_err(|_|stale())}
struct Native{exe:PathBuf,home:PathBuf,pin:Key,root:PathBuf,root_id:Key}
#[derive(Clone,Copy)]enum Repo{Source,Receiver,Independent}
impl Native{
    // Test fixture enrollment is private; a normal runtime must supply the
    // installation build pin, not compute a pin from a caller-chosen executable.
    fn install(root:&Path,source:&Path,pin:Key)->Result<Self>{
        let root_id=private(root)?;let source=source.canonicalize().map_err(|_|denied())?;
        let mut f=fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(source).map_err(|_|denied())?;
        let m=f.metadata().map_err(|_|denied())?;if !m.is_file()||m.len()>MAX_EXE as u64{return Err(denied());}
        let mut bytes=Vec::new();(&mut f).take(MAX_EXE as u64+1).read_to_end(&mut bytes).map_err(|_|denied())?;
        if bytes.len()>MAX_EXE||key(&bytes)!=pin{return Err(denied());}
        let exe=root.join("pinned-git");let mut out=fs::OpenOptions::new().write(true).create_new(true).mode(0o500).open(&exe).map_err(|_|stale())?;
        out.write_all(&bytes).and_then(|_|out.sync_all()).map_err(|_|stale())?;drop(out);
        let home=root.join("home");create_private(&home)?;let n=Self{exe,home,pin,root:root.to_owned(),root_id};n.attest()?;Ok(n)
    }
    fn path(&self,repo:Repo)->PathBuf{self.root.join(match repo{Repo::Source=>"source",Repo::Receiver=>"receiver.git",Repo::Independent=>"independent.git"})}
    fn attest(&self)->Result<()>{
        if private(&self.root)?!=self.root_id{return Err(stale());}
        private(&self.home)?;
        let m=fs::symlink_metadata(&self.exe).map_err(|_|stale())?;
        if m.mode()&0o777!=0o500||key(&regular(&self.exe,MAX_EXE)?)!=self.pin{return Err(denied());}
        Ok(())
    }
    fn run(&self,repo:Repo,args:&[&str],input:Option<&[u8]>,cancel:&Cancel)->Result<Vec<u8>>{
        self.attest()?;check(cancel)?;let cwd=self.path(repo);let id=private(&cwd)?;
        let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|stale())?;
        let out=rt.block_on(async{
            let mut cmd=Command::new(&self.exe);
            cmd.current_dir(&cwd).env_clear().env("HOME",&self.home).env("XDG_CONFIG_HOME",&self.home)
                .env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_ALLOW_PROTOCOL","")
                .env("GIT_TERMINAL_PROMPT","0").env("GIT_OPTIONAL_LOCKS","0").env("LC_ALL","C")
                .args(["--no-pager","--no-replace-objects","-c","core.autocrlf=false","-c","core.fsmonitor=false","-c","core.hooksPath=/dev/null",
                    "-c","core.logAllRefUpdates=false","-c","core.fsync=all","-c","core.fsyncMethod=fsync","-c","maintenance.auto=false","-c","gc.auto=0","-c","receive.autogc=false","-c","commit.gpgsign=false","-c","user.name=GitDock Owned","-c","user.email=owned@example.invalid"])
                .args(args).stdin(if input.is_some(){Stdio::piped()}else{Stdio::null()}).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
            let (mut child,mut isolation)=process_isolation::spawn(cmd).await.map_err(|_|stale())?;
            let mut stdout=child.stdout.take().ok_or_else(stale)?;let mut stdin=child.stdin.take();let mut watch=cancel.clone();
            let work=async{
                let mut out=Vec::new();
                let (write,read)=tokio::join!(async{if let(Some(bytes),Some(mut pipe))=(input,stdin.take()){pipe.write_all(bytes).await.map_err(|_|stale())?;pipe.shutdown().await.map_err(|_|stale())?;}Ok::<_,pb::Failure>(())},
                    async{(&mut stdout).take(MAX_PACK as u64+1).read_to_end(&mut out).await.map_err(|_|stale())?;Ok::<_,pb::Failure>(())});
                write?;read?;if out.len()>MAX_PACK{return Err(stale());}
                let status=isolation.wait(&mut child).await.map_err(|_|stale())?;if !status.success(){return Err(stale());}Ok(out)
            };
            let result=tokio::select!{biased;_=watch.changed()=>Err(canceled()),r=tokio::time::timeout(Duration::from_secs(15),work)=>r.unwrap_or_else(|_|Err(stale()))};
            if result.is_err(){let _=isolation.stop();let _=child.start_kill();let _=child.wait().await;}
            result
        })?;
        self.attest()?;if private(&cwd)?!=id{return Err(stale());}check(cancel)?;Ok(out)
    }
    fn init(&self,repo:Repo,format:&str,c:&Cancel)->Result<()>{
        let path=self.path(repo);create_private(&path)?;
        let f=format!("--object-format={format}");
        match repo{Repo::Source=>self.run(repo,&["init","-q","--template=","-b","main",&f],None,c)?,_=>self.run(repo,&["init","-q","--bare","--template=","-b","main",&f],None,c)?};
        Ok(())
    }
    fn read_ref(&self,repo:Repo,format:&str,c:&Cancel)->Result<Option<String>>{
        check(c)?;let root=self.path(repo);
        for p in ["packed-refs","objects/info/alternates","objects/info/http-alternates","config.worktree","commondir"]{
            match fs::symlink_metadata(root.join(p)){Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(),_=>return Err(stale())}
        }
        let path=root.join(REF);
        if let Err(e)=fs::symlink_metadata(&path){if e.kind()==std::io::ErrorKind::NotFound{return Ok(None);}return Err(stale());}
        let value=line(regular(&path,256)?)?;
        if !oid(&value,format)||self.run(repo,&["cat-file","-t",&value],None,c)?!=b"commit\n"{return Err(stale());}Ok(Some(value))
    }
}
#[derive(Clone)]struct Receipt{
    source_id:Key,receiver_id:Key,receiver_objects:Key,receiver_heads:Key,
    source_seal:Key,receiver_before:Key,receiver_meta:Key,pack_digest:Key,
    format:String,candidate:String,pack_len:u64,
}
impl Receipt{
    fn encode(&self)->Vec<u8>{
        let mut out=b"GITDOCK-OWNED-REMOTE-RECEIPT-V1\0".to_vec();
        for k in [self.source_id,self.receiver_id,self.receiver_objects,self.receiver_heads,self.source_seal,self.receiver_before,self.receiver_meta,self.pack_digest]{out.extend_from_slice(&k.0);}
        out.extend_from_slice(&self.pack_len.to_be_bytes());
        for s in [&self.format,&self.candidate]{out.extend_from_slice(&(s.len() as u16).to_be_bytes());out.extend_from_slice(s.as_bytes());}
        out
    }
    fn plan(&self)->Key{domain(b"gitdock/owned-remote-plan/v1",&self.encode())}
    fn confirmation(&self)->Confirmation{
        Confirmation{plan:self.plan(),dedup:domain(b"gitdock/owned-remote-once/v1",&self.plan().0),
            fingerprint:key(&self.encode()),repository:self.source_id,intent:Intent::Push,resources:vec![self.source_id,self.receiver_id]}
    }
    fn record(&self)->RecordSpec{let bytes=self.encode();RecordSpec{kind:Kind::Receipt,id:self.plan(),len:bytes.len() as u64,digest:key(&bytes)}}
}
struct Session{
    _root:tempfile::TempDir,native:Native,receipt:Receipt,pack:Option<Vec<u8>>,challenge:[u8;32],generation:u64,last_request:u64,
    store:Option<Store>,registration:Key,ledger:Option<Ledger>,task:Option<i64>,
}
impl Session{
    fn prepare(exe:&Path,pin:Key,format:&str,generation:u64,c:&Cancel)->Result<Self>{
        if !matches!(format,"sha1"|"sha256")||generation==0{return Err(invalid());}
        check(c)?;
        let root=tempfile::Builder::new().prefix("gitdock-owned-remote-").permissions(fs::Permissions::from_mode(0o700)).tempdir_in("/tmp").map_err(|_|stale())?;
        let native=Native::install(root.path(),exe,pin)?;
        native.init(Repo::Source,format,c)?;native.init(Repo::Receiver,format,c)?;native.init(Repo::Independent,format,c)?;
        let source=native.path(Repo::Source);let receiver=native.path(Repo::Receiver);let independent=native.path(Repo::Independent);
        let body=b"generated transfer fixture\n";fs::write(source.join("draft.txt"),body).map_err(|_|stale())?;fs::write(source.join("loose.txt"),b"untracked remains local\n").map_err(|_|stale())?;
        let blob=line(native.run(Repo::Source,&["hash-object","-w","--stdin"],Some(body),c)?)?;
        if !oid(&blob,format){return Err(stale());}
        native.run(Repo::Source,&["update-index","--add","--cacheinfo",&format!("100644,{blob},draft.txt")],None,c)?;
        let tree=line(native.run(Repo::Source,&["write-tree"],None,c)?)?;
        if !oid(&tree,format){return Err(stale());}
        let candidate=line(native.run(Repo::Source,&["commit-tree",&tree,"-m","Generated transfer fixture"],None,c)?)?;
        if !oid(&candidate,format){return Err(stale());}
        let zero="0".repeat(candidate.len());
        native.run(Repo::Source,&["update-ref",REF,&candidate,&zero],None,c)?;
        native.run(Repo::Source,&["fsck","--full","--strict"],None,c)?;
        let source_seal=snapshot(&source,false,c)?;
        let pack=native.run(Repo::Source,&["pack-objects","--stdout","--revs"],Some(format!("{candidate}\n").as_bytes()),c)?;
        if pack.is_empty()||pack.len()>MAX_PACK||snapshot(&source,false,c)?!=source_seal{return Err(stale());}
        native.run(Repo::Independent,&["index-pack","--stdin"],Some(&pack),c)?;
        native.run(Repo::Independent,&["update-ref",REF,&candidate,&zero],None,c)?;
        native.run(Repo::Independent,&["fsck","--full","--strict"],None,c)?;
        if native.read_ref(Repo::Independent,format,c)?.as_deref()!=Some(candidate.as_str())||native.read_ref(Repo::Receiver,format,c)?.is_some(){return Err(stale());}
        let receipt=Receipt{source_id:dir_id(&source)?,receiver_id:dir_id(&receiver)?,receiver_objects:dir_id(&receiver.join("objects"))?,receiver_heads:dir_id(&receiver.join("refs/heads"))?,
            source_seal,receiver_before:snapshot(&receiver,false,c)?,receiver_meta:snapshot(&receiver,true,c)?,pack_digest:key(&pack),format:format.into(),candidate,pack_len:pack.len() as u64};
        let store=Store::create(root.path(),&[&source,&receiver,&independent]).map_err(store_err)?;
        store.publish(receipt.record(),Cursor::new(receipt.encode()),||*c.borrow()).map_err(store_err)?;let registration=store.registration();
        let ledger=Ledger::create_private(&root.path().join("tasks.sqlite")).map_err(ledger_err)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|denied())?;
        Ok(Self{_root:root,native,receipt,pack:Some(pack),challenge,generation,last_request:0,store:Some(store),registration,ledger:Some(ledger),task:None})
    }
    fn verify_receipt(&self,c:&Cancel)->Result<()>{
        let mut bytes=Vec::new();self.store.as_ref().ok_or_else(stale)?.read(self.receipt.record(),||*c.borrow()).map_err(store_err)?.read_to_end(&mut bytes).map_err(|_|stale())?;
        if bytes!=self.receipt.encode(){return Err(stale());}Ok(())
    }
    fn check_scene(&self,c:&Cancel)->Result<()>{
        self.native.attest()?;let source=self.native.path(Repo::Source);let receiver=self.native.path(Repo::Receiver);
        if dir_id(&source)?!=self.receipt.source_id||dir_id(&receiver)?!=self.receipt.receiver_id||
            dir_id(&receiver.join("objects"))?!=self.receipt.receiver_objects||dir_id(&receiver.join("refs/heads"))?!=self.receipt.receiver_heads||
            snapshot(&source,false,c)?!=self.receipt.source_seal||snapshot(&receiver,true,c)?!=self.receipt.receiver_meta{return Err(stale());}
        // Validate generated receiver object paths as well, not only ref/config metadata.
        snapshot(&receiver,false,c)?;Ok(())
    }
    fn plan(&self)->pb::OwnedRemotePlan{
        pb::OwnedRemotePlan{plan_id:self.receipt.plan().0.to_vec(),receipt_digest:self.receipt.record().digest.0.to_vec(),
            challenge:self.challenge.to_vec(),candidate_oid:self.receipt.candidate.clone(),pack_bytes:self.receipt.pack_len,independent_receiver_verified:true,object_format:self.receipt.format.clone()}
    }
    fn observe(&self,c:&Cancel)->Result<Option<String>>{
        self.check_scene(c)?;
        let observed=self.native.read_ref(Repo::Receiver,&self.receipt.format,c)?;
        if observed.is_some(){self.native.run(Repo::Receiver,&["fsck","--full","--strict"],None,c)?;}
        self.check_scene(c)?;
        if self.native.read_ref(Repo::Receiver,&self.receipt.format,c)?!=observed{return Err(stale());}
        Ok(observed)
    }
    fn evidence(&self,observed:&str)->Key{domain(b"gitdock/owned-remote-observed/v1",&[self.receipt.encode(),observed.as_bytes().to_vec()].concat())}
    fn status(&self,t:Task,observed:Result<Option<String>>)->pb::OwnedRemoteStatus{
        let verified=observed.is_ok();let observed=observed.ok().flatten().unwrap_or_default();
        let completed=t.state==State::Completed&&verified&&observed==self.receipt.candidate;
        pb::OwnedRemoteStatus{plan_id:self.receipt.plan().0.to_vec(),task_id:t.id,candidate_oid:self.receipt.candidate.clone(),
            observed_remote_oid:observed,verified_source_unchanged:verified,completed,unknown:!completed,upstream_configured:false,remote_read_verified:verified}
    }
    fn confirm(&mut self,q:pb::OwnedRemoteConfirm,c:&Cancel,lose_receipt:bool)->Result<pb::OwnedRemoteStatus>{
        if !q.explicitly_confirmed||q.plan_id!=self.receipt.plan().0||q.receipt_digest!=self.receipt.record().digest.0||q.challenge!=self.challenge{return Err(invalid());}
        self.verify_receipt(c)?;
        if let Some(id)=self.task{let task=self.ledger.as_ref().ok_or_else(stale)?.get(id).map_err(ledger_err)?;return Ok(self.status(task,self.observe(c)));}
        self.check_scene(c)?;
        let receiver=self.native.path(Repo::Receiver);
        if snapshot(&receiver,false,c)?!=self.receipt.receiver_before||self.native.read_ref(Repo::Receiver,&self.receipt.format,c)?.is_some(){return Err(stale());}
        let pack=self.pack.as_ref().ok_or_else(stale)?;
        if pack.len() as u64!=self.receipt.pack_len||key(pack)!=self.receipt.pack_digest{return Err(stale());}
        let ledger=self.ledger.as_mut().ok_or_else(stale)?;let submission=ledger.submit(&self.receipt.confirmation()).map_err(ledger_err)?;
        let id=submission.task.id;self.task=Some(id);
        let Some(ticket)=submission.ticket else{return Ok(self.status(submission.task,self.observe(c)));};
        let running=ledger.claim(ticket).map_err(ledger_err)?;
        let pack=self.pack.take().ok_or_else(stale)?;
        let execute=(||{
            self.check_scene(c)?;
            self.native.run(Repo::Receiver,&["index-pack","--stdin"],Some(&pack),c)?;
            self.check_scene(c)?;
            let zero="0".repeat(self.receipt.candidate.len());
            // CAS is absent-only and fixed to the generated receiver's main.
            self.native.run(Repo::Receiver,&["update-ref",REF,&self.receipt.candidate,&zero],None,c)?;
            if lose_receipt{return Err(stale());}
            self.observe(c)
        })();
        let outcome=match &execute{Ok(Some(value)) if value==&self.receipt.candidate=>Outcome::Completed(self.evidence(value)),_=>Outcome::Unknown};
        let task=self.ledger.as_mut().ok_or_else(stale)?.record_outcome(running,outcome).map_err(ledger_err)?;
        Ok(self.status(task,execute))
    }
    fn recheck(&mut self,q:pb::OwnedRemoteRecheck,c:&Cancel)->Result<pb::OwnedRemoteStatus>{
        if q.plan_id!=self.receipt.plan().0{return Err(invalid());}
        self.verify_receipt(c)?;
        let id=self.task.ok_or_else(stale)?;let task=self.ledger.as_ref().ok_or_else(stale)?.get(id).map_err(ledger_err)?;
        let observed=self.observe(c);
        let task=match &observed{Ok(Some(value)) if value==&self.receipt.candidate&&task.state==State::Unknown=>{
            let evidence=self.evidence(value);self.ledger.as_mut().ok_or_else(stale)?.reconcile_after_verification(task,Outcome::Completed(evidence)).map_err(ledger_err)?
        },_=>task};
        Ok(self.status(task,observed))
    }
    fn dispatch(&mut self,r:pb::Request,c:&Cancel,lose_receipt:bool)->pb::Response{
        use pb::{request::Action,response::Result as Reply};
        let result=(||{
            if r.generation!=self.generation||r.request_id==0||r.request_id<=self.last_request{return Err(stale());}
            self.last_request=r.request_id;
            match r.action{
                Some(Action::OwnedRemotePrepare(q)) if q.object_format==self.receipt.format&&self.task.is_none()=>Ok(Reply::OwnedRemotePlan(self.plan())),
                Some(Action::OwnedRemoteConfirm(q))=>self.confirm(q,c,lose_receipt).map(Reply::OwnedRemoteStatus),
                Some(Action::OwnedRemoteRecheck(q))=>self.recheck(q,c).map(Reply::OwnedRemoteStatus),
                _=>Err(invalid())
            }
        })().unwrap_or_else(Reply::Failure);
        pb::Response{request_id:r.request_id,generation:r.generation,result:Some(result)}
    }
    fn reopen_receipts(&mut self)->Result<()>{
        self.store.take();self.ledger.take();
        let source=self.native.path(Repo::Source);let receiver=self.native.path(Repo::Receiver);let independent=self.native.path(Repo::Independent);
        self.store=Some(Store::open(self._root.path(),&[&source,&receiver,&independent],self.registration).map_err(store_err)?);
        self.ledger=Some(Ledger::open_private(&self._root.path().join("tasks.sqlite")).map_err(ledger_err)?);
        // This reopening path is readback only; it can never reconstruct the
        // one-shot pack or create a new write permit after a lost receipt.
        self.pack.take();Ok(())
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use pb::{request::Action,response::Result as Reply};
    fn fixture(format:&str)->(Session,Cancel,tokio::sync::watch::Sender<bool>){
        let git=std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|d|d.join("git")).find(|p|p.is_file()).unwrap();
        let exe=git.canonicalize().unwrap();let pin=key(&fs::read(&exe).unwrap());
        // Only this test-only enrollment calculates a fixture pin; runtime
        // pinning is a separate reviewed install-attestation requirement.
        let (tx,c)=tokio::sync::watch::channel(false);
        (Session::prepare(&exe,pin,format,7,&c).unwrap(),c,tx)
    }
    fn request(id:u64,action:Action)->pb::Request{pb::Request{request_id:id,generation:7,action:Some(action)}}
    fn plan(s:&mut Session,c:&Cancel,format:&str)->pb::OwnedRemotePlan{
        let Reply::OwnedRemotePlan(p)=s.dispatch(request(1,Action::OwnedRemotePrepare(pb::OwnedRemotePrepare{object_format:format.into()})),c,false).result.unwrap()else{panic!("plan")};
        assert!(p.independent_receiver_verified&&p.pack_bytes>0&&p.pack_bytes<=MAX_PACK as u64&&oid(&p.candidate_oid,format));p
    }
    fn confirm(p:&pb::OwnedRemotePlan)->Action{Action::OwnedRemoteConfirm(pb::OwnedRemoteConfirm{plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),explicitly_confirmed:true})}
    fn recheck(p:&pb::OwnedRemotePlan)->Action{Action::OwnedRemoteRecheck(pb::OwnedRemoteRecheck{plan_id:p.plan_id.clone()})}
    #[test]fn real_generated_owned_remote_transfer_one_shot_and_readback(){
        for format in ["sha1","sha256"]{
            let (mut s,c,_tx)=fixture(format);let p=plan(&mut s,&c,format);
            let mut bad=match confirm(&p){Action::OwnedRemoteConfirm(q)=>q,_=>unreachable!()};bad.explicitly_confirmed=false;
            assert!(matches!(s.dispatch(request(2,Action::OwnedRemoteConfirm(bad)),&c,false).result,Some(Reply::Failure(_))));
            assert!(s.task.is_none());assert!(s.native.read_ref(Repo::Receiver,format,&c).unwrap().is_none());
            let Reply::OwnedRemoteStatus(done)=s.dispatch(request(3,confirm(&p)),&c,false).result.unwrap()else{panic!("confirm")};
            assert!(done.completed&&done.remote_read_verified&&done.verified_source_unchanged&&!done.unknown&&!done.upstream_configured);
            assert_eq!(done.observed_remote_oid,p.candidate_oid);
            assert_eq!(s.native.read_ref(Repo::Receiver,format,&c).unwrap().as_deref(),Some(p.candidate_oid.as_str()));
            assert_eq!(fs::read(s.native.path(Repo::Source).join("loose.txt")).unwrap(),b"untracked remains local\n");
            let before=snapshot(&s.native.path(Repo::Receiver),false,&c).unwrap();
            let Reply::OwnedRemoteStatus(replayed)=s.dispatch(request(4,confirm(&p)),&c,false).result.unwrap()else{panic!("duplicate")};
            assert!(replayed.completed&&replayed.task_id==done.task_id&&s.pack.is_none());assert_eq!(snapshot(&s.native.path(Repo::Receiver),false,&c).unwrap(),before);
            assert!(matches!(s.dispatch(request(4,confirm(&p)),&c,false).result,Some(Reply::Failure(_))));
        }
    }
    #[test]fn lost_receipt_reopens_ledger_and_verifies_same_target_without_replay(){
        for format in ["sha1","sha256"]{
            let (mut s,c,_tx)=fixture(format);let p=plan(&mut s,&c,format);
            let Reply::OwnedRemoteStatus(unknown)=s.dispatch(request(2,confirm(&p)),&c,true).result.unwrap()else{panic!("unknown")};
            assert!(unknown.unknown&&!unknown.completed&&!unknown.remote_read_verified);
            assert_eq!(s.native.read_ref(Repo::Receiver,format,&c).unwrap().as_deref(),Some(p.candidate_oid.as_str()));
            assert_eq!(s.ledger.as_ref().unwrap().get(unknown.task_id).unwrap().state,State::Unknown);
            let before=snapshot(&s.native.path(Repo::Receiver),false,&c).unwrap();s.reopen_receipts().unwrap();
            let Reply::OwnedRemoteStatus(done)=s.dispatch(request(3,recheck(&p)),&c,false).result.unwrap()else{panic!("recheck")};
            assert!(done.completed&&done.task_id==unknown.task_id);assert_eq!(done.observed_remote_oid,p.candidate_oid);
            assert_eq!(snapshot(&s.native.path(Repo::Receiver),false,&c).unwrap(),before);
            let Reply::OwnedRemoteStatus(again)=s.dispatch(request(4,confirm(&p)),&c,false).result.unwrap()else{panic!("replay")};
            assert!(again.completed&&s.pack.is_none());assert_eq!(snapshot(&s.native.path(Repo::Receiver),false,&c).unwrap(),before);
        }
    }
    #[test]fn changed_receiver_before_confirmation_or_after_unknown_is_not_overwritten(){
        for format in ["sha1","sha256"]{
            let (mut s,c,_tx)=fixture(format);let p=plan(&mut s,&c,format);
            // Independent actor in this owned disposable fixture, never a
            // user-selected repository. Exact target CAS must no longer hold.
            s.native.run(Repo::Receiver,&["index-pack","--stdin"],s.pack.as_deref(),&c).unwrap();
            let zero="0".repeat(p.candidate_oid.len());s.native.run(Repo::Receiver,&["update-ref",REF,&p.candidate_oid,&zero],None,&c).unwrap();
            let before=snapshot(&s.native.path(Repo::Receiver),false,&c).unwrap();
            assert!(matches!(s.dispatch(request(2,confirm(&p)),&c,false).result,Some(Reply::Failure(_))));assert!(s.task.is_none());assert_eq!(snapshot(&s.native.path(Repo::Receiver),false,&c).unwrap(),before);

            let (mut s,c,_tx)=fixture(format);let p=plan(&mut s,&c,format);
            let Reply::OwnedRemoteStatus(unknown)=s.dispatch(request(2,confirm(&p)),&c,true).result.unwrap()else{panic!("unknown")};assert!(unknown.unknown);
            let tree=line(s.native.run(Repo::Receiver,&["rev-parse",&format!("{}^{{tree}}",p.candidate_oid)],None,&c).unwrap()).unwrap();
            let moved=line(s.native.run(Repo::Receiver,&["commit-tree",&tree,"-p",&p.candidate_oid,"-m","Another fixture change"],None,&c).unwrap()).unwrap();
            s.native.run(Repo::Receiver,&["update-ref",REF,&moved,&p.candidate_oid],None,&c).unwrap();
            let before=snapshot(&s.native.path(Repo::Receiver),false,&c).unwrap();s.reopen_receipts().unwrap();
            let Reply::OwnedRemoteStatus(rechecked)=s.dispatch(request(3,recheck(&p)),&c,false).result.unwrap()else{panic!("recheck moved")};
            assert!(rechecked.unknown&&rechecked.remote_read_verified&&!rechecked.completed);assert_eq!(rechecked.observed_remote_oid,moved);
            assert_eq!(s.ledger.as_ref().unwrap().get(unknown.task_id).unwrap().state,State::Unknown);
            assert_eq!(snapshot(&s.native.path(Repo::Receiver),false,&c).unwrap(),before);
        }
    }
}
