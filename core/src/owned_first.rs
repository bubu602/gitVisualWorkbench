//! First actual normal-binary write capability, strictly for a newly generated
//! application-owned temporary workspace. No Open/user path, shell, runtime
//! enable flag, named external repository or retry path. A build-pinned Git
//! executable is a bootstrap attestation; normal production package builds
//! without an installation pin fail closed. Unix files backend only.
use crate::{pb,git::{Cancel,failure}};
pub type Result<T>=std::result::Result<T,pb::Failure>;
fn denied()->pb::Failure{failure(pb::ErrorCode::Unsupported,"应用自有提交能力尚未通过当前安装的安全登记；普通仓库仍为只读")}
// This snapshot is a read-only process-local observer, never an execution token.
// Only a verified exact request can select it; historical phase is not process liveness.
#[derive(Clone,Default)]
pub struct NavProgressObserver(std::sync::Arc<std::sync::Mutex<Option<pb::OwnedNavProgress>>>);
impl NavProgressObserver{
    fn publish(&self,value:pb::OwnedNavProgress)->Result<()>{
        let mut slot=self.0.lock().map_err(|_|denied())?;
        if let Some(old)=slot.as_ref(){
            if old.workspace_id!=value.workspace_id||old.operation!=value.operation||old.plan_id!=value.plan_id||
               old.receipt_digest!=value.receipt_digest||old.task_id!=value.task_id||
               old.sequence>value.sequence||(value.active_observer&&old.durable_phase>value.durable_phase){return Err(denied());}
        }
        *slot=Some(value);Ok(())
    }
    pub fn read(&self,q:&pb::OwnedNavProgressQuery)->Result<pb::OwnedNavProgress>{
        let slot=self.0.lock().map_err(|_|denied())?;
        let v=slot.as_ref().ok_or_else(||failure(pb::ErrorCode::Busy,"持久认领尚未核验"))?;
        if v.workspace_id!=q.workspace_id||v.operation!=q.operation||v.plan_id!=q.plan_id||v.receipt_digest!=q.receipt_digest||
           q.task_id<0||(q.task_id!=0&&v.task_id!=q.task_id){return Err(failure(pb::ErrorCode::StaleContext,"所选任务回执不一致"));}
        let mut out=v.clone();out.readback_fresh=false;Ok(out)
    }
}
#[cfg(not(unix))]
pub struct Session;
#[cfg(not(unix))]
impl Session{
    pub async fn prepare(_:std::path::PathBuf,_:pb::OwnedFirstPlanRequest,_:u64,_:Cancel)->Result<(pb::OwnedFirstPlan,Self)>{Err(denied())}
    pub async fn confirm(self,_:pb::OwnedFirstConfirmRequest,_:u64,_:Cancel)->(Result<pb::OwnedFirstStatus>,Self){(Err(denied()),self)}
    pub async fn recover(_:pb::OwnedFirstRecoverRequest,_:Cancel)->Result<pb::OwnedFirstStatus>{Err(denied())}
}

#[cfg(target_os="linux")]
pub(crate) use unix::ordinary::index_sha1;

#[cfg(unix)]
mod unix{
    use super::*;
    pub(super) mod stage { include!("owned_stage.rs"); }
    #[cfg(target_os="linux")]
    pub(super) mod ordinary { include!("ordinary_first.rs"); }
    use crate::{backup_archive::{Archive,write_archive},backup_manifest::{self as bm,Manifest,ContentRef,IndexEntry,WorktreeEntry,EntryKind,ObjectFormat,Platform,UNBORN_VERSION},
        first_commit::{self as fc,CommitStamp,Image},first_commit_cli::{IndexLease,AbsentCreate},index_transaction::{Error,Publication,Result as TxResult},
        task_ledger::{Key,Ledger,State,Task},task_store::{Store,RecordSpec,Kind},unborn_restore::{UnbornImage,UnbornRestoreTarget,restore_unborn},process_isolation};
    use sha2::{Digest,Sha256};
    use std::{collections::BTreeMap,fs,io::{Read,Write,Cursor},os::unix::fs::{MetadataExt,PermissionsExt,OpenOptionsExt},
        path::{Path,PathBuf},process::Stdio,time::{Duration,SystemTime,UNIX_EPOCH}};
    use tokio::{io::{AsyncReadExt,AsyncWriteExt},process::Command,time::timeout};
    const FILE:&str="draft.txt";
    const AUTHOR:&str="GitDock Owned Workspace <owned@example.invalid>";
    const MAX_TEXT:usize=64*1024;
    const MAX_OUTPUT:usize=4*1024*1024;
    const PREFIX:&str="gitdock-owned-first-";
    const MIN_PIN:&str=match option_env!("GITDOCK_OWNED_GIT_SHA256"){Some(v)=>v,None=>""};
    fn invalid()->pb::Failure{failure(pb::ErrorCode::InvalidRequest,"应用自有工作区请求未通过核验")}
    fn unverified()->pb::Failure{failure(pb::ErrorCode::StaleContext,"应用自有工作区或备份已变化；未重放任务")}
    fn map(e:Error)->pb::Failure{failure(match e{Error::Canceled=>pb::ErrorCode::Canceled,Error::Busy=>pb::ErrorCode::Busy,Error::Stale|Error::Unverified=>pb::ErrorCode::StaleContext,
        Error::Unsupported=>pb::ErrorCode::Unsupported,_=>pb::ErrorCode::InvalidRequest},"应用自有提交事务未通过核验")}
    fn tx<T>(r:Result<T>)->TxResult<T>{r.map_err(|_|Error::Unverified)}
    fn key(b:&[u8])->Key{Key(Sha256::digest(b).into())}
    fn hex(b:&[u8])->String{b.iter().map(|b|format!("{b:02x}")).collect()}
    fn content(b:&[u8])->ContentRef{ContentRef{digest:key(b).0.to_vec(),length:b.len() as u64}}
    fn private_dir(path:&Path)->Result<()>{
        let m=fs::symlink_metadata(path).map_err(|_|unverified())?;
        if !m.is_dir()||m.uid()!=unsafe{libc::geteuid()}||m.mode()&0o777!=0o700{return Err(unverified());}Ok(())
    }
    fn make_dir(path:&Path)->Result<()>{
        fs::create_dir(path).map_err(|_|unverified())?;fs::set_permissions(path,fs::Permissions::from_mode(0o700)).map_err(|_|unverified())?;
        private_dir(path)
    }
    fn regular(path:&Path,limit:u64)->Result<Vec<u8>>{
        let mut f=fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(path).map_err(|_|unverified())?;
        let m=f.metadata().map_err(|_|unverified())?;
        if !m.is_file()||m.nlink()!=1||m.len()>limit{return Err(unverified());}
        let mut bytes=Vec::new();(&mut f).take(limit+1).read_to_end(&mut bytes).map_err(|_|unverified())?;
        let n=fs::symlink_metadata(path).map_err(|_|unverified())?;
        if !n.is_file()||(n.dev(),n.ino(),n.len(),n.mtime(),n.mtime_nsec())!=(m.dev(),m.ino(),m.len(),m.mtime(),m.mtime_nsec())||bytes.len() as u64>limit{return Err(unverified());}Ok(bytes)
    }
    fn dir_key(p:&Path)->Result<Key>{
        let m=fs::symlink_metadata(p).map_err(|_|unverified())?;if !m.is_dir(){return Err(unverified());}
        let mut d=Sha256::new();d.update(b"gitdock-owned-directory-v1");d.update(p.as_os_str().as_encoded_bytes());d.update(m.dev().to_be_bytes());d.update(m.ino().to_be_bytes());Ok(Key(d.finalize().into()))
    }
    fn root_dir()->Result<PathBuf>{Path::new("/tmp").canonicalize().map_err(|_|denied())}
    fn format(s:&str)->Result<ObjectFormat>{match s{"sha1"=>Ok(ObjectFormat::Sha1),"sha256"=>Ok(ObjectFormat::Sha256),_=>Err(invalid())}}
    fn format_text(f:ObjectFormat)->&'static str{if f==ObjectFormat::Sha1{"sha1"}else{"sha256"}}
    fn name_valid(id:&str)->bool{id.len()==16&&id.bytes().all(|b|b.is_ascii_alphanumeric())}
    fn line(bytes:Vec<u8>)->Result<String>{String::from_utf8(bytes.strip_suffix(b"\n").ok_or_else(unverified)?.to_vec()).map_err(|_|unverified())}
    #[derive(Clone)]
    struct Native{exe:PathBuf,home:PathBuf}
    impl Native{
        fn check_pin()->Result<()>{
            if MIN_PIN.len()!=64||!MIN_PIN.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(denied());}Ok(())
        }
        fn install(source:&Path,root:&Path)->Result<Self>{
            Self::check_pin()?;
            let canonical=source.canonicalize().map_err(|_|denied())?;
            // Copy the bytes of the exact build-attested executable into the
            // private root. Never execute the caller's path after enrollment.
            let mut source=fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(&canonical).map_err(|_|denied())?;
            let m=source.metadata().map_err(|_|denied())?;if !m.is_file()||m.len()>64*1024*1024{return Err(denied());}
            let mut bytes=Vec::new();(&mut source).take(64*1024*1024+1).read_to_end(&mut bytes).map_err(|_|denied())?;
            if hex(&key(&bytes).0)!=MIN_PIN{return Err(denied());}
            let exe=root.join("pinned-git");let mut file=fs::OpenOptions::new().write(true).create_new(true).mode(0o500).open(&exe).map_err(|_|unverified())?;
            file.write_all(&bytes).and_then(|_|file.sync_all()).map_err(|_|unverified())?;drop(file);
            let home=root.join("home");make_dir(&home)?;
            let n=Self{exe,home};n.attest()?;Ok(n)
        }
        fn attest(&self)->Result<()>{
            Self::check_pin()?;private_dir(&self.home)?;
            let m=fs::symlink_metadata(&self.exe).map_err(|_|unverified())?;
            if !m.is_file()||m.uid()!=unsafe{libc::geteuid()}||m.mode()&0o777!=0o500||
                hex(&key(&regular(&self.exe,64*1024*1024)?).0)!=MIN_PIN{return Err(denied());}Ok(())
        }
        fn run(&self,repo:&Path,args:&[&str],input:Option<&[u8]>,cancel:&Cancel)->Result<Vec<u8>>{
            self.attest()?;if *cancel.borrow(){return Err(failure(pb::ErrorCode::Canceled,"查询已取消"));}
            // Spawn a fixed builtin in an isolated process group with an empty
            // environment. Only generated object IDs and enum format/name
            // reach the fixed command arrays; no user args or shell.
            let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|unverified())?;
            let bytes=rt.block_on(async{
                let mut cmd=Command::new(&self.exe);
                cmd.current_dir(repo).env_clear().env("HOME",&self.home).env("XDG_CONFIG_HOME",&self.home)
                    .env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_ALLOW_PROTOCOL","")
                    .env("GIT_TERMINAL_PROMPT","0").env("GIT_OPTIONAL_LOCKS","0").env("LC_ALL","C")
                    .args(["--no-pager","-c","core.autocrlf=false","-c","maintenance.auto=false","-c","gc.auto=0"])
                    .args(args).stdin(if input.is_some(){Stdio::piped()}else{Stdio::null()}).stdout(Stdio::piped()).stderr(Stdio::null());
                let (mut child,mut isolation)=process_isolation::spawn(cmd).await.map_err(|_|unverified())?;
                let mut output=child.stdout.take().ok_or_else(unverified)?;
                let mut stdin=child.stdin.take();
                let work=async{
                    let mut out=Vec::new();
                    let (write,read)=tokio::join!(async{if let (Some(data),Some(mut pipe))=(input,stdin.take()){pipe.write_all(data).await.map_err(|_|unverified())?;}Ok::<_,pb::Failure>(())},
                        async{(&mut output).take(MAX_OUTPUT as u64+1).read_to_end(&mut out).await.map_err(|_|unverified())?;Ok::<_,pb::Failure>(())});
                    write?;read?;if out.len()>MAX_OUTPUT{return Err(unverified());}
                    let status=isolation.wait(&mut child).await.map_err(|_|unverified())?;
                    if !status.success(){return Err(unverified());}Ok(out)
                };
                timeout(Duration::from_secs(15),work).await.map_err(|_|unverified())?
            })?;
            self.attest()?;if *cancel.borrow(){return Err(failure(pb::ErrorCode::Canceled,"查询已取消"));}Ok(bytes)
        }
        fn init(&self,path:&Path,fmt:ObjectFormat,cancel:&Cancel)->Result<()>{
            make_dir(path)?;
            self.run(path,&["init","-q","--template=","-b","main",&format!("--object-format={}",format_text(fmt))],None,cancel)?;Ok(())
        }
    }
    fn owned_metadata_tree(root:&Path)->Result<()>{
        fn walk(p:&Path,device:u64,depth:u8,count:&mut usize)->Result<()>{
            *count+=1;if *count>256||depth>12{return Err(unverified());}
            let m=fs::symlink_metadata(p).map_err(|_|unverified())?;
            if m.dev()!=device||m.uid()!=unsafe{libc::geteuid()}||m.mode()&0o022!=0{return Err(unverified());}
            if m.is_dir(){
                for entry in fs::read_dir(p).map_err(|_|unverified())?{walk(&entry.map_err(|_|unverified())?.path(),device,depth+1,count)?;}
            }else if !m.is_file()||m.nlink()!=1{return Err(unverified());}
            Ok(())
        }
        let m=fs::symlink_metadata(root).map_err(|_|unverified())?;
        walk(root,m.dev(),0,&mut 0)
    }
    #[derive(Clone)]
    struct Source{root:PathBuf,repository:Key,tree:Key,objects:Key,heads:Key,config:Key,format:ObjectFormat}
    impl Source{
        fn enroll(root:PathBuf,format:ObjectFormat)->Result<Self>{
            let g=root.join(".git");
            Ok(Self{repository:dir_key(&g)?,tree:dir_key(&root)?,objects:dir_key(&g.join("objects"))?,heads:dir_key(&g.join("refs/heads"))?,
                config:key(&regular(&g.join("config"),64*1024)?),root,format})
        }
        fn check(&self)->Result<()>{self.check_at(b"ref: refs/heads/main\n")}
        fn check_at(&self,expected_head:&[u8])->Result<()>{self.check_structure()?;
            if regular(&self.root.join(".git/HEAD"),1024)?!=expected_head{return Err(unverified());}Ok(())}
        fn check_structure(&self)->Result<()>{
            private_dir(&self.root)?;let g=self.root.join(".git");owned_metadata_tree(&g)?;
            if dir_key(&g)?!=self.repository||dir_key(&self.root)?!=self.tree||dir_key(&g.join("objects"))?!=self.objects||
                dir_key(&g.join("refs/heads"))?!=self.heads||key(&regular(&g.join("config"),64*1024)?)!=self.config{return Err(unverified());}
            for f in ["commondir","worktrees","reftable","objects/info/alternates","info/attributes","config.worktree","packed-refs","MERGE_HEAD","CHERRY_PICK_HEAD","REVERT_HEAD","sequencer","rebase-merge","rebase-apply"]{
                if !matches!(fs::symlink_metadata(g.join(f)),Err(e) if e.kind()==std::io::ErrorKind::NotFound){return Err(unverified());}
            }
            match fs::symlink_metadata(g.join("hooks")){
                Ok(m) if m.is_dir()=>{if fs::read_dir(g.join("hooks")).map_err(|_|unverified())?.next().is_some(){return Err(unverified());}},
                Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(),_=>return Err(unverified()),
            }
            let paths=fs::read_dir(&self.root).map_err(|_|unverified())?.map(|e|e.map(|e|e.file_name())).collect::<std::io::Result<Vec<_>>>().map_err(|_|unverified())?;
            if paths.len()!=2||!paths.iter().any(|p|p==FILE)||!paths.iter().any(|p|p==".git"){return Err(unverified());}
            Ok(())
        }
    }
    type Contents=BTreeMap<Vec<u8>,Vec<u8>>;
    fn observe(n:&Native,s:&Source,cancel:&Cancel)->Result<(Image,Contents)>{
        s.check()?;let root=&s.root;let g=root.join(".git");
        let index_before=regular(&g.join("index"),1024*1024)?;
        let raw=n.run(root,&["ls-files","--stage","-z"],None,cancel)?;
        let row=std::str::from_utf8(raw.strip_suffix(b"\0").ok_or_else(unverified)?).map_err(|_|unverified())?;
        let fields=row.split_whitespace().collect::<Vec<_>>();if fields.len()!=4||fields[0]!="100644"||fields[2]!="0"||fields[3]!=FILE{return Err(unverified());}
        let oid=fields[1];if oid.len()!=if s.format==ObjectFormat::Sha1{40}else{64}||!oid.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(unverified());}
        let staged=n.run(root,&["cat-file","blob",oid],None,cancel)?;
        let live=regular(&root.join(FILE),MAX_TEXT as u64)?;
        let refs=n.run(root,&["for-each-ref","--format=%(refname) %(objectname)"],None,cancel)?;
        let (head,refs,commit)=if refs.is_empty(){(Vec::new(),Vec::new(),None)}else{
            let row=line(refs)?;let (name,oid)=row.split_once(' ').ok_or_else(unverified)?;
            if name!="refs/heads/main"||oid.contains(' ')||!oid.bytes().all(|b|b.is_ascii_hexdigit()){return Err(unverified());}
            let stamp=stamp(n,root,oid,cancel)?;let head=oid.as_bytes().to_vec();
            (head.clone(),vec![bm::RefState{name:name.as_bytes().to_vec(),oid:head}],Some(stamp))
        };
        let catalog=Manifest{version:if head.is_empty(){UNBORN_VERSION}else{1},object_format:s.format as i32,platform:Platform::Unix as i32,
            head_oid:head.clone(),target_oid:head,head_ref:b"refs/heads/main".to_vec(),refs,
            index:vec![IndexEntry{path_key:FILE.as_bytes().to_vec(),mode:0o100644,oid:oid.as_bytes().to_vec(),blob:Some(content(&staged))}],
            worktree:vec![WorktreeEntry{path_key:FILE.as_bytes().to_vec(),kind:EntryKind::Regular as i32,mode:0o644,content:Some(content(&live))}],..Default::default()};
        let mode=fs::symlink_metadata(root.join(FILE)).map_err(|_|unverified())?.mode()&0o777;if mode!=0o644{return Err(unverified());}
        s.check()?;if regular(&g.join("index"),1024*1024)?!=index_before||regular(&root.join(FILE),MAX_TEXT as u64)?!=live{return Err(unverified());}
        let objects=BTreeMap::from([(key(&staged).0.to_vec(),staged),(key(&live).0.to_vec(),live)]);
        Ok((Image{repository:s.repository,tree:s.tree,safeguards:s.config,index_image:key(&index_before),catalog,commit},objects))
    }
    fn stamp(n:&Native,repo:&Path,oid:&str,cancel:&Cancel)->Result<CommitStamp>{
        let raw=n.run(repo,&["cat-file","commit",oid],None,cancel)?;
        let split=raw.windows(2).position(|w|w==b"\n\n").ok_or_else(unverified)?;
        let tree=raw.split(|b|*b==b'\n').next().and_then(|b|b.strip_prefix(b"tree ")).ok_or_else(unverified)?.to_vec();
        let parents=raw[..split].split(|b|*b==b'\n').filter(|l|l.starts_with(b"parent ")).count() as u32;
        Ok(CommitStamp{oid:oid.as_bytes().to_vec(),tree_oid:tree,payload_digest:key(&raw),message_digest:key(&raw[split+2..]),parents})
    }
    struct Destination<'a>{native:&'a Native,source:Source,cancel:Cancel}
    impl UnbornRestoreTarget for Destination<'_>{
        fn identity(&self)->TxResult<(Key,Key)>{Ok((tx(dir_key(&self.source.root.join(".git")))?,tx(dir_key(&self.source.root))?))}
        fn add_index(&mut self,e:&IndexEntry,b:&[u8])->TxResult<()>{
            if e.path_key!=FILE.as_bytes()||e.mode!=0o100644{return Err(Error::Unsupported);}
            let oid=tx(line(tx(self.native.run(&self.source.root,&["hash-object","-w","--stdin"],Some(b),&self.cancel))?))?;
            if oid.as_bytes()!=e.oid{return Err(Error::Unverified);}
            tx(self.native.run(&self.source.root,&["update-index","--add","--cacheinfo",&format!("100644,{oid},{FILE}")],None,&self.cancel))?;Ok(())
        }
        fn create_worktree(&mut self,e:&WorktreeEntry,b:Option<&[u8]>)->TxResult<()>{
            if e.path_key!=FILE.as_bytes()||e.kind()!=EntryKind::Regular||e.mode!=0o644{return Err(Error::Unsupported);}
            let p=self.source.root.join(FILE);
            let mut f=fs::OpenOptions::new().create_new(true).write(true).mode(0o644).open(&p).map_err(|_|Error::Unverified)?;
            f.write_all(b.ok_or(Error::Invalid)?).map_err(|_|Error::Unverified)?;
            fs::set_permissions(p,fs::Permissions::from_mode(0o644)).map_err(|_|Error::Unverified)?;Ok(())
        }
        fn read_back(self)->TxResult<UnbornImage>{
            let (i,_)=tx(observe(self.native,&self.source,&self.cancel))?;
            tx(self.native.run(&self.source.root,&["fsck","--full","--strict"],None,&self.cancel))?;
            Ok(UnbornImage{repository:i.repository,tree:i.tree,catalog:i.catalog})
        }
    }
    #[derive(Clone,Copy)]struct Records{backup:RecordSpec,receipt:RecordSpec}
    fn spec(kind:Kind,id:Key,b:&[u8])->RecordSpec{RecordSpec{kind,id,len:b.len() as u64,digest:key(b)}}
    pub struct Session{
        id:String,native:Native,source:Source,stamp:CommitStamp,pack:Vec<u8>,
        prepared:Option<fc::Prepared>,receipt:fc::Receipt,store:Store,ledger:Option<Ledger>,records:Records,challenge:[u8;32],generation:u64,task:Option<i64>,
    }
    struct Guard<'a>{s:&'a Session,cancel:Cancel}
    impl fc::RecoveryGuard for Guard<'_>{
        fn verify_backup(&self,r:&fc::Receipt)->TxResult<fc::CheckedBackup>{r.recheck_backup(self.s.store.read(self.s.records.backup,||*self.cancel.borrow()).map_err(|_|Error::Unverified)?,||*self.cancel.borrow())}
        fn observe_after_stop(&self,_:Task)->TxResult<Image>{if self.s.source.root.join(".git/index.lock").exists()||self.s.source.root.join(".git/HEAD.lock").exists(){return Err(Error::Busy);}
            Ok(tx(observe(&self.s.native,&self.s.source,&self.cancel))?.0)}
    }
    struct Publisher<'a>{guard:Guard<'a>,lease:IndexLease,before:Key}
    impl fc::LockedFirstCommit for Publisher<'_>{
        fn observe(&self)->TxResult<Image>{Ok(tx(observe(&self.guard.s.native,&self.guard.s.source,&self.guard.cancel))?.0)}
        fn verify_backup(&self,r:&fc::Receipt)->TxResult<fc::CheckedBackup>{fc::RecoveryGuard::verify_backup(&self.guard,r)}
        fn prepare(&mut self,c:&CommitStamp)->TxResult<()>{
            if c!=&self.guard.s.stamp||self.observe()?.fingerprint()?!=self.before{return Err(Error::Stale);}Ok(())
        }
        fn publish(self)->Publication{
            let s=self.guard.s;let cancel=&self.guard.cancel;
            if *cancel.borrow()||s.native.run(&s.source.root,&["unpack-objects"],Some(&s.pack),cancel).is_err(){return Publication::Unknown;}
            let oid=match std::str::from_utf8(&s.stamp.oid){Ok(v)=>v,Err(_)=>return Publication::Unknown};
            if stamp(&s.native,&s.source.root,oid,cancel).ok().as_ref()!=Some(&s.stamp){return Publication::Unknown;}
            let tree=match std::str::from_utf8(&s.stamp.tree_oid){Ok(v)=>v,Err(_)=>return Publication::Unknown};
            let expected=s.native.run(&s.source.root,&["ls-tree","-r","-z",tree],None,cancel);
            let actual=s.native.run(&s.source.root,&["ls-files","--stage","-z"],None,cancel);
            let (Ok(expected),Ok(actual))=(expected,actual)else{return Publication::Unknown};
            let Ok(text)=std::str::from_utf8(&expected)else{return Publication::Unknown};
            let fields=text.trim_end_matches('\0').split_whitespace().collect::<Vec<_>>();
            if fields.len()!=4||fields[0]!="100644"||fields[1]!="blob"||fields[3]!=FILE||
                actual!=format!("{} {} 0\t{}\0",fields[0],fields[2],FILE).as_bytes(){return Publication::Unknown;}
            if s.native.attest().is_err(){return Publication::Unknown;}
            let rt=match tokio::runtime::Builder::new_current_thread().enable_all().build(){Ok(v)=>v,Err(_)=>return Publication::Unknown};
            // The guard's complete source observation is synchronous and
            // opens its own runtime. Recheck it just before native prepare;
            // the prepared gate then pins physical HEAD, refs, config and index.
            if self.observe().and_then(|i|i.fingerprint())!=Ok(self.before)||*cancel.borrow(){return Publication::Unknown;}
            let result=rt.block_on(async{
                let Ok(pin)=AbsentCreate::pin(&s.source.root,&s.native.exe,"main",&s.stamp,&self.lease)else{return Publication::Unknown;};
                let Ok(p)=pin.prepare().await else{return Publication::Unknown;};
                let n=s.native.clone();let src=s.source.clone();let check=cancel.clone();let before=self.before;
                let reread=tokio::task::spawn_blocking(move||observe(&n,&src,&check).ok().and_then(|(i,_)|i.fingerprint().ok())).await.ok().flatten();
                if reread!=Some(before)||*cancel.borrow(){p.abort().await;return Publication::Unknown;}
                p.commit().await
            });
            if s.native.attest().is_err(){Publication::Unknown}else{result}
        }
    }
    struct Enrollment{root:Key,source:Source,registration:Key,records:Records}
    const ENROLL:&[u8]=b"GDOE\x01";
    impl Enrollment{
        fn save(&self,root:&Path)->Result<()>{
            let mut data=ENROLL.to_vec();data.push(if self.source.format==ObjectFormat::Sha1{1}else{2});
            for v in [self.root,self.source.repository,self.source.tree,self.source.objects,self.source.heads,self.source.config,self.registration,self.records.backup.id]{data.extend(v.0);}
            for r in [self.records.backup,self.records.receipt]{data.extend(r.len.to_be_bytes());data.extend(r.digest.0);}
            let mut file=fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(root.join("enrollment")).map_err(|_|unverified())?;
            file.write_all(&data).and_then(|_|file.sync_all()).map_err(|_|unverified())?;
            fs::File::open(root).and_then(|f|f.sync_all()).map_err(|_|unverified())
        }
        fn open(root:&Path)->Result<Self>{Self::open_at(root,b"ref: refs/heads/main\n")}
        fn open_at(root:&Path,expected_head:&[u8])->Result<Self>{Self::open_impl(root,Some(expected_head))}
        fn open_structure(root:&Path)->Result<Self>{Self::open_impl(root,None)}
        fn open_impl(root:&Path,expected_head:Option<&[u8]>)->Result<Self>{
            private_dir(root)?;let bytes=regular(&root.join("enrollment"),1024)?;
            let data=bytes.strip_prefix(ENROLL).ok_or_else(unverified)?;
            if data.len()!=1+8*32+2*40{return Err(unverified());}
            let fmt=match data[0]{1=>ObjectFormat::Sha1,2=>ObjectFormat::Sha256,_=>return Err(unverified())};
            let mut keys=data[1..257].chunks_exact(32);let mut get=||keys.next().and_then(|b|b.try_into().ok()).map(Key).ok_or_else(unverified);
            let root_id=get()?;let repository=get()?;let tree=get()?;let objects=get()?;let heads=get()?;let config=get()?;let registration=get()?;let plan=get()?;
            let mut records=data[257..].chunks_exact(40);let mut record=|kind|->Result<RecordSpec>{
                let r=records.next().ok_or_else(unverified)?;
                Ok(RecordSpec{kind,id:plan,len:u64::from_be_bytes(r[..8].try_into().map_err(|_|unverified())?),digest:Key(r[8..].try_into().map_err(|_|unverified())?)})
            };
            let backup=record(Kind::Backup)?;let receipt=record(Kind::Receipt)?;
            if root_id!=dir_key(root)?{return Err(unverified());}
            let source=Source{root:root.join("source"),repository,tree,objects,heads,config,format:fmt};if let Some(head)=expected_head{source.check_at(head)?;}else{source.check_structure()?;}
            Ok(Self{root:root_id,source,registration,records:Records{backup,receipt}})
        }
    }
    fn status(id:String,plan:Key,t:Task,oid:String)->pb::OwnedFirstStatus{
        use pb::FirstCommitTaskState as S;
        let state=match t.state{State::Queued=>S::Queued,State::Running=>S::Running,State::CancelRequested=>S::CancelRequested,State::Paused=>S::Paused,
            State::Partial=>S::Partial,State::Unknown=>S::Unknown,State::Completed=>S::Completed,State::Failed=>S::Failed,State::Canceled=>S::Canceled,State::Abandoned=>S::Abandoned};
        pb::OwnedFirstStatus{workspace_id:id,plan_id:plan.0.to_vec(),task_id:t.id,sequence:t.sequence,state:state as i32,verified_commit_oid:oid}
    }
    impl Session{
        pub async fn prepare(exe:PathBuf,q:pb::OwnedFirstPlanRequest,generation:u64,cancel:Cancel)->Result<(pb::OwnedFirstPlan,Self)>{
            tokio::task::spawn_blocking(move||Self::prepare_sync(exe,q,generation,cancel)).await.map_err(|_|unverified())?
        }
        fn prepare_sync(exe:PathBuf,q:pb::OwnedFirstPlanRequest,generation:u64,cancel:Cancel)->Result<(pb::OwnedFirstPlan,Self)>{
            Native::check_pin()?;
            if !q.explicitly_create_owned||generation==0||q.draft_text.is_empty()||q.draft_text.len()>MAX_TEXT||q.draft_text.as_bytes().contains(&0){return Err(invalid());}
            crate::commit_review::validate_message(&q.message)?;
            let fmt=format(&q.object_format)?;
            let parent=root_dir()?;let temp=tempfile::Builder::new().prefix(PREFIX).rand_bytes(16).permissions(fs::Permissions::from_mode(0o700)).tempdir_in(parent).map_err(|_|unverified())?;
            let root=temp.path().canonicalize().map_err(|_|unverified())?;
            let id=root.file_name().and_then(|n|n.to_str()).and_then(|n|n.strip_prefix(PREFIX)).ok_or_else(unverified)?.to_owned();
            if !name_valid(&id){return Err(unverified());}
            private_dir(&root)?;let native=Native::install(&exe,&root)?;
            let source_path=root.join("source");let candidate_path=root.join("candidate");let restore_path=root.join("independent-restore");let vault=root.join("vault");
            native.init(&source_path,fmt,&cancel)?;make_dir(&vault)?;
            let path=source_path.join(FILE);
            let mut file=fs::OpenOptions::new().create_new(true).write(true).mode(0o644).open(&path).map_err(|_|unverified())?;
            file.write_all(q.draft_text.as_bytes()).and_then(|_|file.sync_all()).map_err(|_|unverified())?;
            fs::set_permissions(&path,fs::Permissions::from_mode(0o644)).map_err(|_|unverified())?;
            drop(file);
            // This is creation of a new, explicitly requested app-owned
            // workspace, not modification of a previously opened repo.
            native.run(&source_path,&["add","--",FILE],None,&cancel)?;
            let source=Source::enroll(source_path,fmt)?;let (before,contents)=observe(&native,&source,&cancel)?;
            if before.commit.is_some()||before.catalog.index.len()!=1{return Err(unverified());}
            native.init(&candidate_path,fmt,&cancel)?;
            let entry=&before.catalog.index[0];let bytes=contents.get(&entry.blob.as_ref().ok_or_else(unverified)?.digest).ok_or_else(unverified)?;
            let oid=line(native.run(&candidate_path,&["hash-object","-w","--stdin"],Some(bytes),&cancel)?)?;
            if oid.as_bytes()!=entry.oid{return Err(unverified());}
            native.run(&candidate_path,&["update-index","--add","--cacheinfo",&format!("100644,{oid},{FILE}")],None,&cancel)?;
            let tree=line(native.run(&candidate_path,&["write-tree"],None,&cancel)?)?;
            let time=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_|unverified())?.as_secs();
            let payload=format!("tree {tree}\nauthor {AUTHOR} {time} +0000\ncommitter {AUTHOR} {time} +0000\n\n{}",q.message);
            let candidate=line(native.run(&candidate_path,&["hash-object","-w","-t","commit","--stdin"],Some(payload.as_bytes()),&cancel)?)?;
            let stamp=stamp(&native,&candidate_path,&candidate,&cancel)?;
            let pack=native.run(&candidate_path,&["pack-objects","--stdout","--revs"],Some(format!("{candidate}\n").as_bytes()),&cancel)?;
            let review=fc::Review::prepare(&before,&q.message,stamp.clone()).map_err(map)?;
            let manifest=review.manifest(&before).map_err(map)?;let mut archive=Cursor::new(Vec::new());
            let report=write_archive(&mut archive,&manifest,|r|contents.get(&r.digest).cloned().map(Cursor::new).ok_or_else(||std::io::Error::other("missing owned content")),||*cancel.borrow()).map_err(|e|map(e.into()))?;
            let plan=Key(manifest.plan_key.as_slice().try_into().map_err(|_|unverified())?);
            let store=Store::create(&vault,&[&source.root,&candidate_path]).map_err(|_|unverified())?;
            let archive_bytes=archive.into_inner();let backup=spec(Kind::Backup,plan,&archive_bytes);
            store.publish(backup,Cursor::new(archive_bytes),||*cancel.borrow()).map_err(|_|unverified())?;
            let mut archive=Archive::open(store.read(backup,||*cancel.borrow()).map_err(|_|unverified())?,||*cancel.borrow()).map_err(|e|map(e.into()))?;
            let restored=restore_unborn(&mut archive,report.manifest_digest,|f,_,_|{
                tx(native.init(&restore_path,f,&cancel))?;
                Ok(Destination{source:tx(Source::enroll(restore_path.clone(),f))?,native:&native,cancel:cancel.clone()})
            },||*cancel.borrow()).map_err(map)?;
            let prepared=review.verify(&before,&restored,&mut archive,||*cancel.borrow()).map_err(map)?;
            let receipt=prepared.receipt().clone();let bytes=receipt.encode();let stored=spec(Kind::Receipt,plan,&bytes);
            store.publish(stored,Cursor::new(bytes),||*cancel.borrow()).map_err(|_|unverified())?;
            let ledger=Ledger::create_private(&vault.join("tasks.sqlite")).map_err(|_|unverified())?;
            let records=Records{backup,receipt:stored};
            Enrollment{root:dir_key(&root)?,source:source.clone(),registration:store.registration(),records}.save(&root)?;
            let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|unverified())?;
            if *cancel.borrow()||observe(&native,&source,&cancel)?.0.fingerprint().map_err(map)?!=before.fingerprint().map_err(map)?{return Err(unverified());}
            fs::File::open(root.parent().ok_or_else(unverified)?).and_then(|f|f.sync_all()).map_err(|_|unverified())?;
            let kept=temp.into_path();if kept!=root{return Err(unverified());}
            let response=pb::OwnedFirstPlan{workspace_id:id.clone(),plan_id:plan.0.to_vec(),receipt_digest:stored.digest.0.to_vec(),challenge:challenge.to_vec(),
                candidate_oid:candidate,tree_oid:tree,staged_lines:q.draft_text.as_bytes().split_inclusive(|b|*b==b'\n').count() as u32,author:AUTHOR.into(),independently_restored:true};
            Ok((response,Self{id,native,source,stamp,pack,prepared:Some(prepared),receipt,store,ledger:Some(ledger),records,challenge,generation,task:None}))
        }
        pub async fn confirm(self,q:pb::OwnedFirstConfirmRequest,generation:u64,cancel:Cancel)->(Result<pb::OwnedFirstStatus>,Self){
            // A blocking operation must not borrow an async worker runtime.
            // It owns all transaction state until termination.
            tokio::task::spawn_blocking(move||{
                let mut s=self;let result=s.confirm_sync(q,generation,cancel);(result,s)
            }).await.expect("owned worker panicked; no replay")
        }
        fn confirm_sync(&mut self,q:pb::OwnedFirstConfirmRequest,generation:u64,cancel:Cancel)->Result<pb::OwnedFirstStatus>{
            if generation!=self.generation||q.workspace_id!=self.id||q.plan_id!=self.receipt.plan_key().0||
                q.receipt_digest!=self.records.receipt.digest.0||q.challenge!=self.challenge||!q.explicitly_confirmed{return Err(invalid());}
            let mut ledger=self.ledger.take().ok_or_else(unverified)?;
            let result=(||{
                if let Some(id)=self.task{
                    let task=ledger.get(id).map_err(|_|unverified())?;
                    let oid=if task.state==State::Completed{verified_oid(&self.receipt,&self.store,self.records.backup,&self.native,&self.source,&cancel)?}else{String::new()};
                    return Ok(status(self.id.clone(),self.receipt.plan_key(),task,oid));
                }
                let mut stored=Vec::new();self.store.read(self.records.receipt,||*cancel.borrow()).map_err(|_|unverified())?.read_to_end(&mut stored).map_err(|_|unverified())?;
                let prepared=self.prepared.take().ok_or_else(unverified)?;
                let (task,pending)=prepared.confirm(&mut ledger,&stored).map_err(map)?;self.task=Some(task.id);
                let before=observe(&self.native,&self.source,&cancel)?.0.fingerprint().map_err(map)?;
                let task=if let Some(pending)=pending{
                    let active=pending.claim(&mut ledger).map_err(map)?;
                    active.execute(&mut ledger,||Ok(Publisher{guard:Guard{s:self,cancel:cancel.clone()},lease:IndexLease::acquire(&self.source.root)?,before}),
                        ||Ok(tx(observe(&self.native,&self.source,&cancel))?.0)).map_err(map)?
                }else{task};
                let oid=if task.state==State::Completed{verified_oid(&self.receipt,&self.store,self.records.backup,&self.native,&self.source,&cancel)?}else{String::new()};
                Ok(status(self.id.clone(),self.receipt.plan_key(),task,oid))
            })();
            self.ledger=Some(ledger);result
        }
        pub async fn recover(q:pb::OwnedFirstRecoverRequest,cancel:Cancel)->Result<pb::OwnedFirstStatus>{
            tokio::task::spawn_blocking(move||recover_sync(q,cancel)).await.map_err(|_|unverified())?
        }
    }
    fn verified_oid(r:&fc::Receipt,store:&Store,backup:RecordSpec,n:&Native,source:&Source,cancel:&Cancel)->Result<String>{
        r.recheck_backup(store.read(backup,||*cancel.borrow()).map_err(|_|unverified())?,||*cancel.borrow()).map_err(map)?;
        let i=observe(n,source,cancel)?.0;
        if !r.matches_completed_image(&i).map_err(map)?{return Err(unverified());}
        String::from_utf8(i.catalog.head_oid).map_err(|_|unverified())
    }
    struct Recovered<'a>{source:&'a Source,native:&'a Native,store:&'a Store,backup:RecordSpec,cancel:Cancel}
    impl fc::RecoveryGuard for Recovered<'_>{
        fn verify_backup(&self,r:&fc::Receipt)->TxResult<fc::CheckedBackup>{r.recheck_backup(self.store.read(self.backup,||*self.cancel.borrow()).map_err(|_|Error::Unverified)?,||*self.cancel.borrow())}
        fn observe_after_stop(&self,_:Task)->TxResult<Image>{
            for p in [".git/index.lock",".git/HEAD.lock",".git/refs/heads/main.lock"]{
                if !matches!(fs::symlink_metadata(self.source.root.join(p)),Err(e) if e.kind()==std::io::ErrorKind::NotFound){return Err(Error::Busy);}
            }
            Ok(tx(observe(self.native,self.source,&self.cancel))?.0)
        }
    }
    fn recover_sync(q:pb::OwnedFirstRecoverRequest,cancel:Cancel)->Result<pb::OwnedFirstStatus>{
        Native::check_pin()?;if !name_valid(&q.workspace_id){return Err(invalid());}
        let root=root_dir()?.join(format!("{PREFIX}{}",q.workspace_id));
        let e=Enrollment::open(&root)?;
        let n=Native{exe:root.join("pinned-git"),home:root.join("home")};n.attest()?;
        let vault=root.join("vault");
        let store=Store::open(&vault,&[&e.source.root],e.registration).map_err(|_|unverified())?;
        let mut ledger=Ledger::open_private(&vault.join("tasks.sqlite")).map_err(|_|unverified())?;
        let mut stored=Vec::new();store.read(e.records.receipt,||*cancel.borrow()).map_err(|_|unverified())?.read_to_end(&mut stored).map_err(|_|unverified())?;
        let (r,mut task)=fc::Receipt::load_record(&ledger,&stored).map_err(map)?;
        // Exclusive Store open establishes prior coordinator is gone; actual
        // Git lock files still block recovery. Never claim or submit here.
        if matches!(task.state,State::Running|State::CancelRequested|State::Unknown|State::Partial){
            task=r.reconcile(&mut ledger,task.id,&Recovered{source:&e.source,native:&n,store:&store,backup:e.records.backup,cancel:cancel.clone()}).map_err(map)?;
        }
        let oid=if task.state==State::Completed{verified_oid(&r,&store,e.records.backup,&n,&e.source,&cancel)?}else{String::new()};
        Ok(status(q.workspace_id,r.plan_key(),task,oid))
    }
}
#[cfg(unix)]
pub use unix::Session;

#[cfg(unix)]
pub use unix::stage::ChangeSession as StageSession;
#[cfg(not(unix))]
pub struct StageSession;
#[cfg(not(unix))]
impl StageSession{
    pub async fn prepare(_:pb::OwnedChangePlanRequest,_:u64,_:Cancel)->Result<(pb::OwnedChangePlan,Option<Self>)>{Err(denied())}
    pub async fn confirm(self,_:pb::OwnedChangeConfirmRequest,_:u64,_:Cancel)->(Result<pb::OwnedChangeStatus>,Self){(Err(denied()),self)}
    pub async fn recover(_:pb::OwnedChangeConfirmRequest,_:Cancel)->Result<pb::OwnedChangeStatus>{Err(denied())}
}

#[cfg(unix)]
pub use unix::stage::branch::BranchSession;
#[cfg(not(unix))]
pub struct BranchSession;
#[cfg(not(unix))]
impl BranchSession{
    pub async fn prepare(_:pb::OwnedBranchPlanRequest,_:u64,_:Cancel)->Result<(pb::OwnedBranchPlan,Self)>{Err(denied())}
    pub async fn confirm(self,_:pb::OwnedBranchConfirmRequest,_:u64,_:Cancel)->(Result<pb::OwnedBranchStatus>,Self){(Err(denied()),self)}
    pub async fn recover(_:pb::OwnedBranchRecoverRequest,_:Cancel)->Result<pb::OwnedBranchStatus>{Err(denied())}
}

#[cfg(unix)]
pub use unix::stage::nav::NavSession;
#[cfg(not(unix))]
pub struct NavSession;
#[cfg(not(unix))]
impl NavSession{
    pub async fn prepare(_:pb::OwnedNavPlanRequest,_:u64,_:Cancel,_:bool)->Result<(pb::OwnedNavPlan,Self)>{Err(denied())}
    pub async fn confirm(self,_:pb::OwnedNavConfirmRequest,_:u64,_:Cancel,_:bool)->(Result<pb::OwnedNavStatus>,Self){(Err(denied()),self)}
    pub async fn recover(_:pb::OwnedNavRecoverRequest,_:Cancel,_:bool)->Result<pb::OwnedNavStatus>{Err(denied())}
    pub fn progress_observer(&self,_:&pb::OwnedNavConfirmRequest,_:u64)->Option<NavProgressObserver>{None}
    pub fn selected_progress(&self,_:&pb::OwnedNavProgressQuery)->Option<Result<pb::OwnedNavProgress>>{None}
    pub async fn progress(_:pb::OwnedNavProgressQuery,_:Cancel)->Result<pb::OwnedNavProgress>{Err(denied())}
}

#[cfg(unix)]
pub use unix::stage::revert::RevertSession;
#[cfg(not(unix))]
pub struct RevertSession;
#[cfg(not(unix))]
impl RevertSession{
    pub async fn prepare(_:pb::OwnedRevertPlanRequest,_:u64,_:Cancel)->Result<(pb::OwnedRevertPlan,Self)>{Err(denied())}
    pub async fn confirm(self,_:pb::OwnedRevertConfirmRequest,_:u64,_:Cancel)->(Result<pb::OwnedChangeStatus>,Self){(Err(denied()),self)}
    pub async fn recover(_:pb::OwnedRevertRecoverRequest,_:Cancel)->Result<pb::OwnedChangeStatus>{Err(denied())}
}

#[cfg(unix)]
pub use unix::stage::replay::ReplaySession;
#[cfg(not(unix))]
pub struct ReplaySession;
#[cfg(not(unix))]
impl ReplaySession{
    pub async fn prepare(_:pb::OwnedReplayPlanRequest,_:u64,_:Cancel)->Result<(pb::OwnedReplayPlan,Self)>{Err(denied())}
    pub async fn confirm(self,_:pb::OwnedReplayConfirmRequest,_:u64,_:Cancel)->(Result<pb::OwnedChangeStatus>,Self){(Err(denied()),self)}
    pub async fn recover(_:pb::OwnedReplayRecoverRequest,_:Cancel)->Result<pb::OwnedChangeStatus>{Err(denied())}
}
#[cfg(target_os="linux")]
pub use unix::ordinary::OrdinaryFirstSession;
#[cfg(not(target_os="linux"))]
pub struct OrdinaryFirstSession;
#[cfg(not(target_os="linux"))]
impl OrdinaryFirstSession{pub async fn prepare(_:std::path::PathBuf,_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryFirstPlanRequest,_:u64,_:Cancel)->Result<(pb::OrdinaryFirstPlan,Self)>{Err(denied())}}

#[cfg(not(target_os="linux"))]
impl OrdinaryFirstSession{pub async fn confirm(self,_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryFirstConfirmRequest,_:u64,_:Cancel)->(Result<pb::OwnedFirstStatus>,Self){(Err(denied()),self)}
pub async fn recover(_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryFirstRecoverRequest,_:Cancel)->Result<pb::OwnedFirstStatus>{Err(denied())}}

#[cfg(not(target_os="linux"))]
impl OrdinaryFirstSession{
    pub async fn prepare_multi(_:std::path::PathBuf,_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryFirstMultiPlanRequest,_:u64,_:Cancel)->Result<(pb::OrdinaryFirstPlan,Self)>{Err(denied())}
    pub async fn prepare_four(_:std::path::PathBuf,_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryFirstFourPlanRequest,_:u64,_:Cancel)->Result<(pb::OrdinaryFirstPlan,Self)>{Err(denied())}
    pub async fn prepare_hook(_:std::path::PathBuf,_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryFirstHookPlanRequest,_:u64,_:Cancel)->Result<(pb::OrdinaryFirstHookPlan,Self)>{Err(denied())}
    pub async fn confirm_hook(self,_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryFirstHookConfirmRequest,_:u64,_:Cancel)->(Result<pb::OrdinaryFirstHookResult>,Self){(Err(denied()),self)}
    pub async fn recover_hook(_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryFirstRecoverRequest,_:Cancel)->Result<pb::OwnedFirstStatus>{Err(denied())}
    pub async fn confirm_four(self,_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryFirstConfirmRequest,_:u64,_:Cancel)->(Result<pb::OwnedFirstStatus>,Self){(Err(denied()),self)}
    pub async fn recover_four(_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryFirstRecoverRequest,_:Cancel)->Result<pb::OwnedFirstStatus>{Err(denied())}
    pub async fn confirm_multi(self,_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryFirstConfirmRequest,_:u64,_:Cancel)->(Result<pb::OwnedFirstStatus>,Self){(Err(denied()),self)}
    pub async fn recover_multi(_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryFirstRecoverRequest,_:Cancel)->Result<pb::OwnedFirstStatus>{Err(denied())}
}

#[cfg(target_os="linux")]
pub use unix::ordinary::born::OrdinaryBornSession;
#[cfg(not(target_os="linux"))]
pub struct OrdinaryBornSession;
#[cfg(not(target_os="linux"))]
impl OrdinaryBornSession{
    pub fn is_four(&self)->bool{false}
    pub async fn confirm_four(self,_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryBornConfirmRequest,_:u64,_:Cancel)->(Result<pb::OwnedFirstStatus>,Self){(Err(denied()),self)}
    pub async fn prepare_four(_:std::path::PathBuf,_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryBornFourPlanRequest,_:u64,_:Cancel)->Result<(pb::OrdinaryBornPlan,Self)>{Err(denied())}
    pub async fn recover_four(_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryBornRecoverRequest,_:Cancel)->Result<pb::OwnedFirstStatus>{Err(denied())}
    pub fn is_stash(&self)->bool{false}
    pub async fn prepare_stash(_:std::path::PathBuf,_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryStashKeepPlanRequest,_:u64,_:Cancel)->Result<(pb::OrdinaryBornPlan,Self)>{Err(denied())}
    pub async fn recover_stash(_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryBornRecoverRequest,_:Cancel)->Result<pb::OwnedFirstStatus>{Err(denied())}
    pub fn is_amend(&self)->bool{false}
    pub async fn prepare_amend(_:std::path::PathBuf,_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryAmendPlanRequest,_:u64,_:Cancel)->Result<(pb::OrdinaryBornPlan,Self)>{Err(denied())}
    pub async fn recover_amend(_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryBornRecoverRequest,_:Cancel)->Result<pb::OwnedFirstStatus>{Err(denied())}
    pub async fn prepare(_:std::path::PathBuf,_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryBornPlanRequest,_:u64,_:Cancel)->Result<(pb::OrdinaryBornPlan,Self)>{Err(denied())}
    pub async fn confirm(self,_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryBornConfirmRequest,_:u64,_:Cancel)->(Result<pb::OwnedFirstStatus>,Self){(Err(denied()),self)}
    pub async fn recover(_:pb::Repository,_:[(u64,u64);3],_:pb::OrdinaryBornRecoverRequest,_:Cancel)->Result<pb::OwnedFirstStatus>{Err(denied())}
}
