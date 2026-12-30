use super::*;
use crate::{backup_manifest::{self,Platform},task_store::{Store,RecordSpec,Kind},task_ledger::Key,
    first_commit_cli::{IndexLease,PreparedStage},index_transaction::Publication,
    worktree_capture::{Reader,AttributeAbsence,Body,ObservationSeal}};
use cap_fs_ext::{DirExt,FollowSymlinks,OpenOptionsFollowExt};
use cap_std::{ambient_authority,fs::{Dir,Metadata,MetadataExt as CapMetadataExt,OpenOptions,OpenOptionsExt}};
use std::{collections::BTreeSet,fs,io::{Read,Write,Cursor,ErrorKind},os::{fd::AsRawFd,unix::fs::{MetadataExt,OpenOptionsExt as StdOpenOptionsExt,PermissionsExt}},time::Duration};
use crate::pb::{OrdinaryUntrackPhase as P,EnrollmentPreflightQuery};
const PIN:&str=match option_env!("GITDOCK_OWNED_GIT_SHA256"){Some(v)=>v,None=>""};
const INDEX_CAP:usize=16*1024*1024;
const FILE_CAP:usize=4*1024*1024;
const MAX_RECORDS:usize=512;
const MAX_METADATA:usize=8192;
const BACKUP_CAP:usize=INDEX_CAP+FILE_CAP+8192;
const OUTPUT_CAP:usize=4*1024*1024;
type Id=(u64,u64);
fn h(bytes:&[u8])->Key{Key(Sha256::digest(bytes).into())}
fn key(domain:&[u8],pieces:&[&[u8]])->Key{
    let mut d=Sha256::new();d.update(b"gitdock/ordinary-untrack/v1");d.update(domain);
    for p in pieces{d.update((p.len() as u64).to_be_bytes());d.update(p);}Key(d.finalize().into())
}
fn hex(bytes:&[u8])->String{bytes.iter().map(|b|format!("{b:02x}")).collect()}
fn canceled_check(c:&Cancel)->Result<()>{if *c.borrow(){Err(canceled())}else{Ok(())}}
fn tx<T>(r:crate::index_transaction::Result<T>)->Result<T>{r.map_err(|e|match e{crate::index_transaction::Error::Busy=>failure(ErrorCode::Busy,"索引或引用锁已占用"),crate::index_transaction::Error::Canceled=>canceled(),_=>stale()})}
fn id(m:&Metadata)->Id{(CapMetadataExt::dev(m),CapMetadataExt::ino(m))}
fn owner(m:&Metadata,dev:u64)->bool{m.dev()==dev&&m.uid()==unsafe{libc::geteuid()}&&m.mode()&0o022==0&&(m.is_dir()||m.is_file()&&m.nlink()==1)}
fn stamp(m:&Metadata)->[u64;10]{[m.dev(),m.ino(),m.mode() as u64,m.uid() as u64,m.nlink(),m.len(),m.mtime() as u64,m.mtime_nsec() as u64,m.ctime() as u64,m.ctime_nsec() as u64]}
fn mount(f:&fs::File)->Result<u64>{
    let mut s=std::mem::MaybeUninit::<libc::statx>::zeroed();
    let rc=unsafe{libc::statx(f.as_raw_fd(),b"\0".as_ptr().cast(),libc::AT_EMPTY_PATH|libc::AT_STATX_SYNC_AS_STAT,libc::STATX_MNT_ID,s.as_mut_ptr())};
    if rc!=0{return Err(denied());}let s=unsafe{s.assume_init()};if s.stx_mask&libc::STATX_MNT_ID==0{return Err(denied());}Ok(s.stx_mnt_id)
}
fn dir_mount(d:&Dir)->Result<u64>{mount(&d.try_clone().map_err(|_|stale())?.into_std_file())}
fn open_root(path:&Path)->Result<Dir>{
    if !path.is_absolute()||path.canonicalize().map_err(|_|stale())?!=path{return Err(stale());}
    let parent=Dir::open_ambient_dir(path.parent().ok_or_else(denied)?,ambient_authority()).map_err(|_|stale())?;
    parent.open_dir_nofollow(path.file_name().ok_or_else(denied)?).map_err(|_|stale())
}
fn open_child(d:&Dir,path:&Path,dev:u64,mnt:u64)->Result<Dir>{
    let m=d.symlink_metadata(path).map_err(|_|stale())?;
    if !m.is_dir()||!owner(&m,dev){return Err(denied());}
    let opened=d.open_dir_nofollow(path).map_err(|_|stale())?;let actual=opened.dir_metadata().map_err(|_|stale())?;
    if stamp(&actual)!=stamp(&m)||dir_mount(&opened)?!=mnt{return Err(stale());}Ok(opened)
}
fn open_file(d:&Dir,path:&Path,m:&Metadata,dev:u64,mnt:u64)->Result<cap_std::fs::File>{
    if !m.is_file()||!owner(m,dev){return Err(denied());}
    let mut opts=OpenOptions::new();opts.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
    let f=d.open_with(path,&opts).map_err(|_|stale())?;
    let a=f.metadata().map_err(|_|stale())?;
    if stamp(&a)!=stamp(m)||mount(&f.try_clone().map_err(|_|stale())?.into_std())?!=mnt{return Err(stale());}Ok(f)
}
fn read_file(d:&Dir,path:&Path,dev:u64,mnt:u64,cap:usize)->Result<(Metadata,Vec<u8>)>{
    let m=d.symlink_metadata(path).map_err(|_|stale())?;
    if m.len()>cap as u64{return Err(limited());}
    let mut f=open_file(d,path,&m,dev,mnt)?;let mut data=Vec::new();(&mut f).take(cap as u64+1).read_to_end(&mut data).map_err(|_|stale())?;
    if data.len() as u64!=m.len()||stamp(&f.metadata().map_err(|_|stale())?)!=stamp(&m)||
        stamp(&d.symlink_metadata(path).map_err(|_|stale())?)!=stamp(&m){return Err(stale());}Ok((m,data))
}
fn write_new(path:&Path,bytes:&[u8],mode:u32)->Result<()>{
    let mut f=fs::OpenOptions::new().write(true).create_new(true).mode(mode).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(path).map_err(|_|stale())?;
    f.write_all(bytes).and_then(|_|f.sync_all()).map_err(|_|stale())?;
    fs::set_permissions(path,fs::Permissions::from_mode(mode)).map_err(|_|stale())
}
fn private_dir(path:&Path)->Result<()>{let m=fs::symlink_metadata(path).map_err(|_|stale())?;
    if !m.is_dir()||m.uid()!=unsafe{libc::geteuid()}||m.mode()&0o777!=0o700{return Err(stale());}Ok(())}
fn make_dir(path:&Path)->Result<()>{fs::create_dir(path).map_err(|_|stale())?;fs::set_permissions(path,fs::Permissions::from_mode(0o700)).map_err(|_|stale())?;private_dir(path)}
fn private_read(path:&Path,cap:usize)->Result<Vec<u8>>{
    let mut f=fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(path).map_err(|_|stale())?;
    let m=f.metadata().map_err(|_|stale())?;if !m.is_file()||m.nlink()!=1||m.uid()!=unsafe{libc::geteuid()}||m.len()>cap as u64{return Err(stale());}
    let mut data=Vec::new();(&mut f).take(cap as u64+1).read_to_end(&mut data).map_err(|_|stale())?;
    let a=fs::symlink_metadata(path).map_err(|_|stale())?;
    if data.len() as u64!=m.len()||!a.is_file()||(a.dev(),a.ino(),a.len(),a.mtime(),a.mtime_nsec())!=(m.dev(),m.ino(),m.len(),m.mtime(),m.mtime_nsec()){return Err(stale());}Ok(data)
}
struct Native{exe:PathBuf,home:PathBuf}
impl Native{
    fn install(source:&Path,root:&Path)->Result<Self>{
        if PIN.len()!=64||!PIN.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(denied());}
        let canonical=source.canonicalize().map_err(|_|denied())?;
        let mut f=fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(&canonical).map_err(|_|denied())?;
        let m=f.metadata().map_err(|_|denied())?;
        if !m.is_file()||m.len()>64*1024*1024{return Err(denied());}
        let mut bytes=Vec::new();(&mut f).take(64*1024*1024+1).read_to_end(&mut bytes).map_err(|_|denied())?;
        if hex(&h(&bytes).0)!=PIN{return Err(denied());}
        let exe=root.join("pinned-git");write_new(&exe,&bytes,0o500)?;let home=root.join("home");make_dir(&home)?;
        let native=Self{exe,home};native.attest()?;Ok(native)
    }
    fn attest(&self)->Result<()>{
        private_dir(&self.home)?;let m=fs::symlink_metadata(&self.exe).map_err(|_|stale())?;
        if !m.is_file()||m.uid()!=unsafe{libc::geteuid()}||m.mode()&0o777!=0o500||hex(&h(&private_read(&self.exe,64*1024*1024)?).0)!=PIN{return Err(denied());}Ok(())
    }
    fn run(&self,repo:&Path,args:&[&str],input:Option<&[u8]>,cancel:&Cancel)->Result<Vec<u8>>{
        self.attest()?;canceled_check(cancel)?;
        let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|failed())?;
        let bytes=rt.block_on(async{
            let mut cmd=Command::new(&self.exe);
            cmd.current_dir(repo).env_clear().env("HOME",&self.home).env("XDG_CONFIG_HOME",&self.home)
                .env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_ATTR_NOSYSTEM","1")
                .env("GIT_ALLOW_PROTOCOL","").env("GIT_PROTOCOL_FROM_USER","0").env("GIT_NO_LAZY_FETCH","1")
                .env("GIT_TERMINAL_PROMPT","0").env("GIT_OPTIONAL_LOCKS","0").env("LC_ALL","C")
                .args(["--no-pager","--no-replace-objects","-c","core.autocrlf=false","-c","core.attributesFile=/dev/null","-c","core.excludesFile=/dev/null",
                    "-c","core.fsmonitor=false","-c","core.hooksPath=/dev/null","-c","maintenance.auto=false","-c","gc.auto=0","-c","core.ignorecase=false"])
                .args(args).stdin(if input.is_some(){Stdio::piped()}else{Stdio::null()}).stdout(Stdio::piped()).stderr(Stdio::null());
            let (mut child,mut isolation)=process_isolation::spawn(cmd).await.map_err(|_|failed())?;
            let mut out=child.stdout.take().ok_or_else(failed)?;let mut stdin=child.stdin.take();
            let mut token=cancel.clone();
            let work=async{
                let mut data=Vec::new();
                let (w,r)=tokio::join!(async{if let (Some(bytes),Some(mut pipe))=(input,stdin.take()){pipe.write_all(bytes).await.map_err(|_|failed())?;}Ok::<_,Failure>(())},
                    async{(&mut out).take(OUTPUT_CAP as u64+1).read_to_end(&mut data).await.map_err(|_|failed())?;Ok::<_,Failure>(())});
                w?;r?;if data.len()>OUTPUT_CAP{return Err(limited());}
                if !isolation.wait(&mut child).await.map_err(|_|failed())?.success(){return Err(failed());}Ok(data)
            };
            tokio::select!{biased;_ = token.changed()=>Err(canceled()),out=tokio::time::timeout(Duration::from_secs(15),work)=>out.map_err(|_|failed())?}
        })?;
        self.attest()?;canceled_check(cancel)?;Ok(bytes)
    }
    fn init(&self,root:&Path,fmt:&str,c:&Cancel)->Result<()>{
        make_dir(root)?;let arg=format!("--object-format={fmt}");
        self.run(root,&["init","-q","--template=","-b","main",&arg],None,c)?;Ok(())
    }
}
#[derive(Clone)]
struct Source{repo:Repository,identity:[Id;3],branch:String,head:String,path:Vec<u8>,path_str:String,format:String,oid_len:usize,audited_hook:Option<crate::enrollment_preflight::AuditedHookPresence>}
impl Source{
    fn root(&self)->&Path{Path::new(&self.repo.root)}
    fn git(&self)->PathBuf{self.root().join(".git")}
    fn ensure_open(&self)->Result<(Dir,Dir,u64,u64)>{
        if self.repo.bare||self.repo.shallow||self.repo.git_dir!=self.repo.common_dir||Path::new(&self.repo.git_dir)!=self.git(){return Err(denied());}
        let root=open_root(self.root())?;let md=root.dir_metadata().map_err(|_|stale())?;let dev=md.dev();let mnt=dir_mount(&root)?;
        if !owner(&md,dev)||id(&md)!=self.identity[0]||self.identity[1]!=self.identity[2]{return Err(stale());}
        let git=open_child(&root,Path::new(".git"),dev,mnt)?;
        if id(&git.dir_metadata().map_err(|_|stale())?)!=self.identity[1]{return Err(stale());}
        Ok((root,git,dev,mnt))
    }
    fn raw_index(&self)->Result<Vec<u8>>{
        let (_,g,dev,mnt)=self.ensure_open()?;
        if self.head.is_empty()&&matches!(g.symlink_metadata("index"),Err(e)if e.kind()==ErrorKind::NotFound){return Ok(vec![]);}
        let (m,b)=read_file(&g,Path::new("index"),dev,mnt,INDEX_CAP)?;
        // Existing native IndexLease uses 0666 masked by process umask.
        // Never silently widen an existing private index's permission bits.
        if m.mode()&0o777!=0o644{return Err(denied());}Ok(b)
    }
    fn unborn_index_identity(&self)->Result<Option<Id>>{
        if !self.head.is_empty(){return Err(denied());}
        let (_,g,dev,mnt)=self.ensure_open()?;
        for entry in g.entries().map_err(|_|stale())?{
            let name=entry.map_err(|_|stale())?.file_name();let raw=name.to_str().ok_or_else(denied)?;
            if raw.eq_ignore_ascii_case("index")&&raw!="index"{return Err(denied());}
        }
        match g.symlink_metadata("index"){
            Err(e)if e.kind()==ErrorKind::NotFound=>Ok(None),
            Ok(m)=>{if m.mode()&0o777!=0o644{return Err(denied());}let f=open_file(&g,Path::new("index"),&m,dev,mnt)?;Ok(Some(id(&f.metadata().map_err(|_|stale())?)))},
            _=>Err(stale()),
        }
    }
    fn structural(&self,allow_owned_locks:bool,c:&Cancel)->Result<Key>{
        self.structural_loose(allow_owned_locks,None,c)
    }
    // No exclusion for any existing caller. Only an actual anchored loose
    // publication can supply this private typed proof of one exact addition.
    fn structural_loose(&self,allow_owned_locks:bool,delta:Option<&stage_publish::loose::PublishedLoose>,c:&Cancel)->Result<Key>{
        let (root,g,dev,mnt)=self.ensure_open()?;let md=root.dir_metadata().map_err(|_|stale())?;
        let mut d=Sha256::new();d.update(b"gitdock-ordinary-untrack-structure");d.update(dev.to_be_bytes());d.update(mnt.to_be_bytes());
        for v in [md.dev(),md.ino(),md.mode() as u64,md.uid() as u64]{d.update(v.to_be_bytes());}
        let branch_lock=format!("refs/heads/{}.lock",self.branch);
        let mut count=0usize;
        let mut found_delta=false;
        self.walk(&g,"",dev,mnt,0,&mut count,&mut d,allow_owned_locks,&branch_lock,delta,&mut found_delta,c)?;
        if delta.is_some()!=found_delta{return Err(stale());}
        for forbidden in ["commondir","worktrees","reftable","objects/info/alternates","info/attributes","config.worktree","packed-refs","shallow",
            "MERGE_HEAD","CHERRY_PICK_HEAD","REVERT_HEAD","sequencer","rebase-merge","rebase-apply","modules","refs/replace","info/grafts","info/sparse-checkout","BISECT_LOG"]{
            match g.symlink_metadata(forbidden){Err(e) if e.kind()==ErrorKind::NotFound=>{},_=>return Err(denied())}
        }
        if let Some(hook)=&self.audited_hook{if !self.head.is_empty(){return Err(denied());}hook.same(&self.repo,self.identity,c)?;d.update(hook.binding());}
        else if let Ok(_)=g.symlink_metadata("hooks"){
            let hooks=open_child(&g,Path::new("hooks"),dev,mnt)?;
            if hooks.entries().map_err(|_|stale())?.next().is_some(){return Err(denied());}
        }
        let (_,config)=read_file(&g,Path::new("config"),dev,mnt,64*1024)?;
        self.minimal_config(&config)?;
        let (_,head)=read_file(&g,Path::new("HEAD"),dev,mnt,1024)?;
        if head!=format!("ref: refs/heads/{}\n",self.branch).as_bytes(){return Err(stale());}
        let refs=open_child(&g,Path::new("refs"),dev,mnt)?;let heads=open_child(&refs,Path::new("heads"),dev,mnt)?;
        let oid=if self.head.is_empty(){
            // Only the distinct unborn stage constructor produces this state.
            // No ref exists, including tags/remotes or historical reflogs.
            if self.branch!="main"||self.repo.head_ref!="refs/heads/main"||!self.repo.branches.is_empty(){return Err(denied());}
            for entry in g.entries().map_err(|_|stale())?{
                let name=entry.map_err(|_|stale())?.file_name();let name=name.to_str().ok_or_else(denied)?;
                for expected in ["HEAD","config","objects","refs","index","logs","ORIG_HEAD","FETCH_HEAD","packed-refs","HEAD.lock","index.lock"]{
                    if name.eq_ignore_ascii_case(expected)&&name!=expected{return Err(denied());}
                }
            }
            for r in ["logs","ORIG_HEAD","FETCH_HEAD"]{if !matches!(g.symlink_metadata(r),Err(e)if e.kind()==ErrorKind::NotFound){return Err(denied());}}
            let tags=open_child(&refs,Path::new("tags"),dev,mnt)?;
            if tags.entries().map_err(|_|stale())?.next().is_some(){return Err(denied());}
            for entry in refs.entries().map_err(|_|stale())?{let name=entry.map_err(|_|stale())?.file_name();if name!="heads"&&name!="tags"{return Err(denied());}}
            for entry in heads.entries().map_err(|_|stale())?{let name=entry.map_err(|_|stale())?.file_name();if !allow_owned_locks||name!="main.lock"{return Err(stale());}}
            vec![]
        }else{
            let (_,oid)=read_file(&heads,Path::new(&self.branch),dev,mnt,128)?;
            if oid!=format!("{}\n",self.head).as_bytes(){return Err(stale());}oid
        };
        for b in [config,head,oid]{d.update((b.len() as u64).to_be_bytes());d.update(b);}
        // Selected ancestor permissions must also be owner-controlled. No
        // broad worktree inventory or opening unselected files.
        let mut parent=root;
        let parts=self.path_str.split('/').collect::<Vec<_>>();
        for part in &parts[..parts.len()-1]{
            parent=open_child(&parent,Path::new(part),dev,mnt)?;
            let m=parent.dir_metadata().map_err(|_|stale())?;
            for v in [m.dev(),m.ino(),m.mode() as u64,m.uid() as u64]{d.update(v.to_be_bytes());}
        }
        canceled_check(c)?;Ok(Key(d.finalize().into()))
    }
    #[allow(clippy::too_many_arguments)]
    fn walk(&self,dir:&Dir,prefix:&str,dev:u64,mnt:u64,depth:usize,count:&mut usize,d:&mut Sha256,
        allow:bool,branch_lock:&str,delta:Option<&stage_publish::loose::PublishedLoose>,found_delta:&mut bool,c:&Cancel)->Result<()>{
        if depth>16{return Err(limited());}
        let md=dir.dir_metadata().map_err(|_|stale())?;
        for v in [md.dev(),md.ino(),md.mode() as u64,md.uid() as u64]{d.update(v.to_be_bytes());}
        let mut names=Vec::new();for item in dir.entries().map_err(|_|stale())?{
            canceled_check(c)?;*count+=1;if *count>MAX_METADATA{return Err(limited());}
            names.push(item.map_err(|_|stale())?.file_name());
        }
        names.sort();
        for name in names{
            let s=name.to_str().ok_or_else(denied)?;let path=if prefix.is_empty(){s.to_owned()}else{format!("{prefix}/{s}")};
            if self.head.is_empty()&&s.to_ascii_lowercase().ends_with(".lock")&&!s.ends_with(".lock"){return Err(denied());}
            if s.ends_with(".lock"){
                if allow&&(path=="index.lock"||path=="HEAD.lock"||path==branch_lock){
                    let m=dir.symlink_metadata(&name).map_err(|_|stale())?;let _=open_file(dir,Path::new(&name),&m,dev,mnt)?;continue;
                }return Err(failure(ErrorCode::Busy,"仓库存在外部锁；不会删除"));
            }
            if s.starts_with("sharedindex.")||s.ends_with(".promisor"){return Err(denied());}
            if let Some(delta)=delta{
                if delta.skip(dir,&path,&name,dev,mnt)?{
                    if *found_delta{return Err(stale());}*found_delta=true;continue;
                }
            }
            if self.head.is_empty()&&path=="index"{
                let m=dir.symlink_metadata(&name).map_err(|_|stale())?;
                if m.mode()&0o777!=0o644{return Err(denied());}let _=open_file(dir,Path::new(&name),&m,dev,mnt)?;
                continue;
            }
            d.update((path.len() as u64).to_be_bytes());d.update(path.as_bytes());
            let m=dir.symlink_metadata(&name).map_err(|_|stale())?;
            if !owner(&m,dev){return Err(denied());}
            if m.is_dir(){self.walk(&open_child(dir,Path::new(&name),dev,mnt)?,&path,dev,mnt,depth+1,count,d,allow,branch_lock,delta,found_delta,c)?;}
            else{
                let _=open_file(dir,Path::new(&name),&m,dev,mnt)?;
                if path=="index"{d.update(m.mode().to_be_bytes());d.update(m.uid().to_be_bytes());}
                else{for v in stamp(&m){d.update(v.to_be_bytes());}}
            }
        }
        // Directory timestamps are intentionally omitted from the inter-phase
        // fingerprint because our own normal lock names change them. Other
        // entries and identities remain bound. Repeated full checks surround
        // the publication, under normal cooperative Git lock semantics.
        Ok(())
    }
    fn minimal_config(&self,bytes:&[u8])->Result<()>{
        let s=std::str::from_utf8(bytes).map_err(|_|denied())?;let mut section="";let mut seen=std::collections::BTreeSet::new();
        for l in s.lines().map(str::trim).filter(|l|!l.is_empty()){
            if l=="[core]"{section="core";continue;}if l=="[extensions]"{section="extensions";continue;}
            let (k,v)=l.split_once('=').ok_or_else(denied)?;let k=k.trim();let v=v.trim();
            if !seen.insert((section,k))||!match(section,k,v){
                ("core","repositoryformatversion","0")=>self.format=="sha1",
                ("core","repositoryformatversion","1")=>self.format=="sha256",
                ("core","filemode","true")|("core","bare","false")|("core","logallrefupdates","true")|
                ("core","autocrlf","false")|("core","ignorecase","false")=>true,
                ("extensions","objectformat","sha256")=>self.format=="sha256",_=>false
            }{return Err(denied());}
        }
        if ![("core","repositoryformatversion"),("core","filemode"),("core","bare"),("core","autocrlf"),("core","ignorecase")].iter().all(|k|seen.contains(k))||
            self.format=="sha256"&&!seen.contains(&("extensions","objectformat")){return Err(denied());}Ok(())
    }
    fn live(&self,attributes:&AttributeAbsence,c:&Cancel)->Result<(Vec<u8>,ObservationSeal,u32)>{
        attributes.recheck(c)?;let reader=Reader::open(self.root(),&self.git(),&self.git())?;reader.require_bound_identity(self.identity)?;
        let live=reader.capture(&self.path,c)?;let seal=live.seal();
        let (bytes,mode,identity)=match live.body{Body::Regular{bytes,mode:Some(m),identity,..}=>(bytes,m,identity),_=>return Err(denied())};
        let m=fs::symlink_metadata(self.root().join(&self.path_str)).map_err(|_|stale())?;
        if !m.is_file()||m.uid()!=unsafe{libc::geteuid()}||m.nlink()!=1||(m.dev(),m.ino())!=identity||!matches!(mode,0o644|0o755)||m.mode()&0o7777!=mode{return Err(denied());}
        attributes.recheck(c)?;Ok((bytes,seal,mode))
    }
}
#[derive(Clone)]
struct Record{path:Vec<u8>,mode:u32,oid:String,bytes:Vec<u8>}
fn be32(data:&[u8])->Result<u32>{Ok(u32::from_be_bytes(data.try_into().map_err(|_|denied())?))}
fn parse_index(raw:&[u8],len:usize)->Result<Vec<Record>>{
    let width=len/2;
    if !matches!(width,20|32)||raw.len()>INDEX_CAP||raw.len()<12+width||&raw[..4]!=b"DIRC"||be32(&raw[4..8])?!=2{return Err(denied());}
    let count=be32(&raw[8..12])? as usize;if count>MAX_RECORDS{return Err(limited());}
    let end=raw.len()-width;if width==32&&Sha256::digest(&raw[..end]).as_slice()!=&raw[end..]{return Err(denied());}
    let mut pos:usize=12;let mut records:Vec<Record>=Vec::new();
    for _ in 0..count{
        let start=pos;let header=start.checked_add(42+width).ok_or_else(limited)?;if header>end{return Err(denied());}
        let mode=be32(&raw[start+24..start+28])?;if !matches!(mode,0o100644|0o100755){return Err(denied());}
        let oid=hex(&raw[start+40..start+40+width]);if !is_oid(&oid,len)||oid.bytes().all(|b|b==b'0'){return Err(denied());}
        let flags=u16::from_be_bytes(raw[start+40+width..header].try_into().map_err(|_|failed())?);
        if flags&0xf000!=0{return Err(denied());}
        let offset=raw[header..end].iter().position(|b|*b==0).ok_or_else(denied)?;
        let path=raw[header..header+offset].to_vec();
        if flags&0x0fff!=path.len().min(0xfff) as u16||backup_manifest::validate_path(&path,Platform::Unix).is_err()||
            records.last().is_some_and(|r|r.path>=path){return Err(denied());}
        let used=header+offset+1-start;let padded=(used+7)&!7;pos=start.checked_add(padded).ok_or_else(limited)?;
        if pos>end||raw[header+offset..pos].iter().any(|b|*b!=0){return Err(denied());}
        records.push(Record{path,mode,oid,bytes:raw[start..pos].to_vec()});
    }
    // Only the native optional cache-tree extension is in this first profile.
    let mut tree=false;
    while pos<end{
        if pos+8>end||&raw[pos..pos+4]!=b"TREE"||tree{return Err(denied());}
        tree=true;let size=be32(&raw[pos+4..pos+8])? as usize;pos=pos.checked_add(8+size).ok_or_else(limited)?;
        if pos>end{return Err(denied());}
    }
    Ok(records)
}
fn native_catalog(records:&[Record])->Vec<u8>{
    let mut out=Vec::new();
    for r in records{out.extend(format!("{:o} {} 0\t",r.mode,r.oid).as_bytes());out.extend(&r.path);out.push(0);}out
}
fn candidate_exact(before:&[Record],after:&[Record],key:&[u8])->bool{
    let retained=before.iter().filter(|r|r.path!=key).collect::<Vec<_>>();
    retained.len()+1==before.len()&&retained.len()==after.len()&&retained.iter().zip(after).all(|(a,b)|a.path==b.path&&a.bytes==b.bytes)
}

struct Original{structure:Key,raw:Vec<u8>,records:Vec<Record>,selected_oid:String,live:Vec<u8>,live_seal:ObservationSeal,live_mode:u32}
struct Backup{store:Store,backup:RecordSpec,receipt:RecordSpec,receipt_bytes:Vec<u8>,challenge:[u8;32]}
pub(in crate::git) struct Session{
    _scratch:tempfile::TempDir,native:Native,source:Source,original:Original,candidate:Vec<u8>,plan:Key,
    attributes:AttributeAbsence,backup:Option<Backup>,attempt_record:Option<RecordSpec>,result_record:Option<RecordSpec>,attempted:bool,phase:P,readback:bool,message:String,
}
fn record_spec(kind:Kind,id:Key,data:&[u8])->RecordSpec{RecordSpec{kind,id,len:data.len() as u64,digest:h(data)}}
fn backup_path(spec:RecordSpec)->String{format!("gitdock-task-store-v1/backup-{}.bin",hex(&spec.id.0))}
fn receipt_path(spec:RecordSpec)->String{format!("gitdock-task-store-v1/receipt-{}.bin",hex(&spec.id.0))}
fn read_record(store:&Store,spec:RecordSpec,c:&Cancel)->Result<Vec<u8>>{
    let mut stream=store.read(spec,||*c.borrow()).map_err(|_|stale())?;let mut data=Vec::new();
    (&mut stream).take(spec.len+1).read_to_end(&mut data).map_err(|_|stale())?;
    if data.len() as u64!=spec.len||h(&data)!=spec.digest{return Err(stale());}Ok(data)
}
fn put(store:&Store,spec:RecordSpec,bytes:Vec<u8>,c:&Cancel)->Result<()>{
    store.publish(spec,Cursor::new(bytes),||*c.borrow()).map_err(|_|stale())
}
fn field(buf:&mut Vec<u8>,v:&[u8]){buf.extend_from_slice(&(v.len() as u32).to_be_bytes());buf.extend(v);}
fn get<'a>(raw:&mut &'a [u8],max:usize)->Result<&'a [u8]>{
    if raw.len()<4{return Err(stale());}let n=be32(&raw[..4])? as usize;
    if n>max||n>raw.len()-4{return Err(stale());}let item=&raw[4..4+n];*raw=&raw[4+n..];Ok(item)
}
impl Session{
    fn check_input(repo:&Repository,identity:[Id;3],raw_head:&str,q:&OrdinaryUntrackReviewQuery,c:&Cancel)->Result<Source>{
        if q.tree_id!=repo.tree_id||!q.explicitly_read_selected||q.path_key.is_empty(){return Err(bad());}
        let branch=raw_head.strip_prefix("refs/heads/").ok_or_else(denied)?;
        if branch.is_empty()||branch.len()>80||branch.starts_with('-')||branch.starts_with('.')||branch.ends_with('.')||branch.contains("..")||
            branch.to_ascii_lowercase().ends_with(".lock")||!branch.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_.".contains(&b)){return Err(denied());}
        let oid_len=match repo.object_format.as_str(){"sha1"=>40,"sha256"=>64,_=>return Err(denied())};
        if !is_oid(&repo.head_oid,oid_len)||repo.bare||repo.shallow{return Err(denied());}
        backup_manifest::validate_path(&q.path_key,Platform::Unix).map_err(|_|denied())?;
        let path=std::str::from_utf8(&q.path_key).map_err(|_|denied())?;
        if path.len()>512||path.chars().any(char::is_control)||path.split('/').count()>16{return Err(denied());}
        let pre=crate::enrollment_preflight::preflight(EnrollmentPreflightQuery{tree_id:repo.tree_id.clone()},repo.clone(),identity,raw_head.into(),c)?;
        if !pre.structural_candidate||!pre.index_present{return Err(denied());}
        Ok(Source{repo:repo.clone(),identity,branch:branch.into(),head:repo.head_oid.clone(),path:q.path_key.clone(),path_str:path.into(),format:repo.object_format.clone(),oid_len,audited_hook:None})
    }
    fn candidate_repo(native:&Native,root:&Path,source:&Source,raw:&[u8],c:&Cancel)->Result<()>{
        native.init(root,&source.format,c)?;
        let path=source.git().join("objects");let s=path.to_str().ok_or_else(denied)?;
        if s.contains('\n')||s.contains('\r')||path.canonicalize().map_err(|_|stale())?!=path{return Err(denied());}
        write_new(&root.join(".git/objects/info/alternates"),format!("{s}\n").as_bytes(),0o600)?;
        write_new(&root.join(".git/refs/heads/main"),format!("{}\n",source.head).as_bytes(),0o600)?;
        write_new(&root.join(".git/index"),raw,0o600)?;
        if private_read(&root.join(".git/index"),INDEX_CAP)?!=raw{return Err(stale());}
        Ok(())
    }
    fn verify_catalog(native:&Native,repo:&Path,records:&[Record],c:&Cancel)->Result<()>{
        let actual=native.run(repo,&["ls-files","--stage","-z"],None,c)?;
        if actual!=native_catalog(records){return Err(stale());}Ok(())
    }
    fn verify_selected_blob(native:&Native,repo:&Path,source:&Source,record:&Record,c:&Cancel)->Result<Vec<u8>>{
        let result=native.run(repo,&["--literal-pathspecs","ls-tree","-z","--full-tree",&source.head,"--",&source.path_str],None,c)?;
        let mut expected=format!("{:o} blob {}\t",record.mode,record.oid).into_bytes();expected.extend(&record.path);expected.push(0);
        if result!=expected{return Err(failure(ErrorCode::StaleContext,"所选索引项与固定 HEAD 不一致；不强制移除"));}
        let raw=native.run(repo,&["cat-file","blob",&record.oid],None,c)?;
        if raw.len()>FILE_CAP{return Err(limited());}
        let actual=line(&native.run(repo,&["hash-object","--stdin"],Some(&raw),c)?)?;
        if actual!=record.oid{return Err(stale());}Ok(raw)
    }
    fn verify_no_attrs(native:&Native,repo:&Path,source:&Source,attributes:&AttributeAbsence,c:&Cancel)->Result<()>{
        for k in attributes.keys(){
            let path=std::str::from_utf8(k).map_err(|_|denied())?;
            if !native.run(repo,&["--literal-pathspecs","ls-files","--stage","-z","--",path],None,c)?.is_empty()||
                !native.run(repo,&["--literal-pathspecs","ls-tree","-z","--full-tree",&source.head,"--",path],None,c)?.is_empty(){return Err(denied());}
        }attributes.recheck(c)
    }
    fn source_fingerprint(&self)->Key{
        key(b"original",&[&self.original.structure.0,&h(&self.original.raw).0,&h(&self.original.live).0,
            &self.source.path,self.source.head.as_bytes(),self.original.selected_oid.as_bytes(),&self.original.live_mode.to_be_bytes()])
    }
    pub(super) fn review(repo:Repository,identity:[Id;3],raw_head:String,exe:PathBuf,q:OrdinaryUntrackReviewQuery,c:Cancel)->Result<(OrdinaryUntrackReview,Self)>{
        canceled_check(&c)?;
        if PIN.len()!=64{return Err(denied());}
        let source=Self::check_input(&repo,identity,&raw_head,&q,&c)?;
        let temp=std::env::temp_dir().canonicalize().map_err(|_|denied())?;
        if temp.starts_with(source.root()){return Err(denied());}
        let mut builder=tempfile::Builder::new();builder.prefix("gitdock-ordinary-untrack-").rand_bytes(16).permissions(fs::Permissions::from_mode(0o700));
        let scratch=builder.tempdir_in(&temp).map_err(|_|failed())?;private_dir(scratch.path())?;
        if scratch.path().starts_with(source.root())||source.root().starts_with(scratch.path()){return Err(denied());}
        let native=Native::install(&exe,scratch.path())?;
        let structure=source.structural(false,&c)?;let raw=source.raw_index()?;let records=parse_index(&raw,source.oid_len)?;
        let record=records.iter().find(|r|r.path==source.path).ok_or_else(denied)?;
        let cand=scratch.path().join("candidate");Self::candidate_repo(&native,&cand,&source,&raw,&c)?;
        Self::verify_catalog(&native,&cand,&records,&c)?;
        let selected=Self::verify_selected_blob(&native,&cand,&source,record,&c)?;
        // Verify all original index object types without extracting unrelated
        // object bytes. Candidate preserves every other raw index record.
        let mut ids=BTreeSet::new();for r in &records{ids.insert(r.oid.clone());}
        let input=ids.iter().map(|v|format!("{v}\n")).collect::<String>();
        let expected=ids.iter().map(|v|format!("{v} blob\n")).collect::<String>();
        if native.run(&cand,&["cat-file","--batch-check=%(objectname) %(objecttype)"],Some(input.as_bytes()),&c)?!=expected.as_bytes(){return Err(denied());}
        let attributes=AttributeAbsence::capture(source.root(),&source.git(),&source.git(),&source.path,&c)?;
        Self::verify_no_attrs(&native,&cand,&source,&attributes,&c)?;
        // This is the first selected live content read, only after the
        // explicitly authorized exact regular index/HEAD proof.
        let (live,live_seal,live_mode)=source.live(&attributes,&c)?;
        if live!=selected||(if live_mode==0o755{0o100755}else{0o100644})!=record.mode{return Err(failure(ErrorCode::InvalidRequest,"HEAD、索引与原始工作区字节或模式不一致；拒绝非强制移除"));}
        let selected_oid=record.oid.clone();
        let target=cand.join(&source.path_str);fs::create_dir_all(target.parent().ok_or_else(denied)?).map_err(|_|stale())?;
        write_new(&target,&live,live_mode)?;
        // Real native non-force, index-only removal in the independent repo.
        native.run(&cand,&["--literal-pathspecs","rm","--cached","--",&source.path_str],None,&c)?;
        let candidate=private_read(&cand.join(".git/index"),INDEX_CAP)?;let after=parse_index(&candidate,source.oid_len)?;
        if !candidate_exact(&records,&after,&source.path)||private_read(&target,FILE_CAP)?!=live{return Err(stale());}
        Self::verify_catalog(&native,&cand,&after,&c)?;
        if source.raw_index()?!=raw||source.structural(false,&c)?!=structure{return Err(stale());}
        let (again,seal,mode)=source.live(&attributes,&c)?;
        if again!=live||seal!=live_seal||mode!=live_mode{return Err(stale());}
        let before_count=records.len() as u32;let after_count=after.len() as u32;
        let plan=key(b"plan",&[scratch.path().as_os_str().as_encoded_bytes(),&structure.0,&h(&raw).0,&h(&candidate).0,&h(&live).0,&source.path,source.head.as_bytes()]);
        let review=OrdinaryUntrackReview{tree_id:q.tree_id,path_key:source.path.clone(),display_path:path_display(&source.path),plan_id:plan.0.to_vec(),
            head_oid:source.head.clone(),index_oid:selected_oid.clone(),entries_before:before_count,entries_after:after_count,
            raw_equal_head_index_live:true,candidate_verified:true,working_file_retained:true};
        Ok((review,Self{_scratch:scratch,native,source,original:Original{structure,raw,records,selected_oid,live,live_seal,live_mode},
            candidate,plan,attributes,backup:None,attempt_record:None,result_record:None,attempted:false,phase:P::Reviewed,readback:false,message:"预检已完成；未写入源仓库。".into()}))
    }
    fn verify_original(&self,allow_locks:bool,c:&Cancel)->Result<()>{
        self.native.attest()?;canceled_check(c)?;
        if self.source.structural(allow_locks,c)?!=self.original.structure||self.source.raw_index()?!=self.original.raw{return Err(stale());}
        let (bytes,seal,mode)=self.source.live(&self.attributes,c)?;
        if bytes!=self.original.live||seal!=self.original.live_seal||mode!=self.original.live_mode{return Err(stale());}
        if self.source.structural(allow_locks,c)?!=self.original.structure||self.source.raw_index()?!=self.original.raw{return Err(stale());}
        Ok(())
    }
    fn backup_bytes(&self)->Vec<u8>{
        let mut b=b"GDUXBACK\x01".to_vec();
        for v in [&self.plan.0[..],&self.source_fingerprint().0,&self.source.path,self.source.head.as_bytes(),self.original.selected_oid.as_bytes(),
            &self.original.live_mode.to_be_bytes(),&self.original.raw,&self.original.live]{field(&mut b,v);}
        b
    }
    fn verify_backup_bytes(&self,bytes:&[u8],independent:bool,c:&Cancel)->Result<()>{
        if bytes.len()>BACKUP_CAP{return Err(limited());}
        let mut data=bytes.strip_prefix(b"GDUXBACK\x01").ok_or_else(stale)?;
        if get(&mut data,32)?!=self.plan.0||get(&mut data,32)?!=self.source_fingerprint().0||get(&mut data,512)?!=self.source.path||
            get(&mut data,64)?!=self.source.head.as_bytes()||get(&mut data,64)?!=self.original.selected_oid.as_bytes()||
            get(&mut data,4)?!=self.original.live_mode.to_be_bytes(){return Err(stale());}
        let raw=get(&mut data,INDEX_CAP)?;let live=get(&mut data,FILE_CAP)?;
        if !data.is_empty()||raw!=self.original.raw||live!=self.original.live{return Err(stale());}
        let parsed=parse_index(raw,self.source.oid_len)?;
        if parsed.len()!=self.original.records.len()||parsed.iter().zip(&self.original.records).any(|(a,b)|a.bytes!=b.bytes){return Err(stale());}
        if independent{
            // New independent Git metadata with exact raw index and a
            // separate file readback. No source alternate is needed to
            // verify the original index catalog and the selected data hash.
            let verify=self._scratch.path().join("verify-backup");self.native.init(&verify,&self.source.format,c)?;
            write_new(&verify.join(".git/index"),raw,0o600)?;
            let file=verify.join("verified-selected-file");write_new(&file,live,self.original.live_mode)?;
            if private_read(&verify.join(".git/index"),INDEX_CAP)?!=raw||private_read(&file,FILE_CAP)?!=live{return Err(stale());}
            Self::verify_catalog(&self.native,&verify,&parsed,c)?;
            if line(&self.native.run(&verify,&["hash-object","--stdin"],Some(live),c)?)?!=self.original.selected_oid{return Err(stale());}
        }
        Ok(())
    }
    pub(super) fn backup(&mut self,q:OrdinaryUntrackBackupQuery,c:Cancel)->Result<OrdinaryUntrackBackup>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0||!q.explicitly_create_backup||!q.explicitly_recheck_selected||
            self.phase!=P::Reviewed||self.backup.is_some()||self.attempted{return Err(bad());}
        self.verify_original(false,&c)?;
        let vault=PathBuf::from(&q.vault_directory);
        if !vault.is_absolute()||vault.canonicalize().map_err(|_|stale())?!=vault||vault.starts_with(self.source.root())||
            self.source.root().starts_with(&vault)||vault.starts_with(self._scratch.path())||self._scratch.path().starts_with(&vault){return Err(denied());}
        private_dir(&vault)?;
        if fs::read_dir(&vault).map_err(|_|stale())?.next().is_some(){return Err(failure(ErrorCode::InvalidRequest,"请选择空的私有 0700 备份目录；不覆盖已有记录"));}
        let store=Store::create(&vault,&[self.source.root(),self._scratch.path()]).map_err(|_|stale())?;
        let bytes=self.backup_bytes();let backup=record_spec(Kind::Backup,key(b"backup",&[&self.plan.0]),&bytes);
        put(&store,backup,bytes,&c)?;
        let durable=read_record(&store,backup,&c)?;self.verify_backup_bytes(&durable,true,&c)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|failed())?;
        let mut receipt_bytes=b"GDUXRECEIPT\x01".to_vec();
        for v in [&self.plan.0[..],&self.source_fingerprint().0,&h(&self.original.raw).0,&h(&self.candidate).0,&backup.id.0,&backup.digest.0,&store.registration().0,&h(&challenge).0]{
            receipt_bytes.extend_from_slice(v);
        }
        let receipt=record_spec(Kind::Receipt,key(b"receipt",&[&self.plan.0]),&receipt_bytes);
        put(&store,receipt,receipt_bytes.clone(),&c)?;
        if read_record(&store,receipt,&c)?!=receipt_bytes{return Err(stale());}
        self.verify_original(false,&c)?;
        let relative=backup_path(backup);let receipt_relative=receipt_path(receipt);
        self.phase=P::BackedUp;self.message="独立备份与实际私有索引读回已验证；尚未授权写入。".into();
        self.backup=Some(Backup{store,backup,receipt,receipt_bytes,challenge});
        Ok(OrdinaryUntrackBackup{tree_id:q.tree_id,plan_id:self.plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),
            vault_directory:vault.to_str().ok_or_else(denied)?.into(),backup_relative_path:relative,receipt_relative_path:receipt_relative,
            backup_digest:backup.digest.0.to_vec(),independently_verified:true})
    }
    fn verify_durable(&self,c:&Cancel)->Result<()>{
        let b=self.backup.as_ref().ok_or_else(stale)?;
        if read_record(&b.store,b.receipt,c)?!=b.receipt_bytes{return Err(stale());}
        self.verify_backup_bytes(&read_record(&b.store,b.backup,c)?,false,c)
    }
    fn publish_once(&self,c:&Cancel)->Result<Publication>{
        self.verify_original(false,c)?;self.verify_durable(c)?;
        let lease=tx(IndexLease::acquire(self.source.root()))?;
        let lock=fs::symlink_metadata(self.source.git().join("index.lock")).map_err(|_|stale())?;
        if !lock.is_file()||lock.uid()!=unsafe{libc::geteuid()}||lock.mode()&0o777!=0o644||lock.nlink()!=1{return Err(denied());}
        let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|failed())?;
        let pinned=rt.block_on(PreparedStage::pin(self.source.root(),&self.native.exe,&self.source.branch,&self.source.head,&lease)).map_err(|_|stale())?;
        let check=(||{self.verify_original(true,c)?;self.verify_durable(c)?;self.native.attest()?;tx(pinned.verify())?;canceled_check(c)})();
        if let Err(e)=check{rt.block_on(pinned.abort());return Err(e);}
        // Existing native gate checks the pinned expected-old index, HEAD
        // and branch lock again immediately before writing/renaming index.lock.
        let outcome=rt.block_on(pinned.publish(&self.candidate,h(&self.candidate).0));
        drop(lease);Ok(outcome)
    }
    fn verify_published(&self,c:&Cancel)->Result<()>{
        if self.source.structural(false,c)?!=self.original.structure||self.source.raw_index()?!=self.candidate{return Err(stale());}
        let (live,seal,mode)=self.source.live(&self.attributes,c)?;
        if live!=self.original.live||seal!=self.original.live_seal||mode!=self.original.live_mode{return Err(stale());}
        if self.source.structural(false,c)?!=self.original.structure||self.source.raw_index()?!=self.candidate{return Err(stale());}
        self.verify_durable(c)?;Ok(())
    }
    pub(super) fn confirm(&mut self,q:OrdinaryUntrackConfirmQuery,c:Cancel)->Result<OrdinaryUntrackStatus>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0||!q.explicitly_confirmed||!q.explicitly_recheck_selected||self.phase!=P::BackedUp||self.attempted{return Err(bad());}
        let b=self.backup.as_ref().ok_or_else(stale)?;
        if q.receipt_digest!=b.receipt.digest.0||q.challenge!=b.challenge{return Err(bad());}
        // A matching explicit final confirmation is consumed even if fresh
        // evidence refuses it. A later retry requires a new review/backup.
        self.attempted=true;self.phase=P::Refused;self.message="确认已消耗；实际证据未通过则不再使用旧计划。".into();
        self.verify_durable(&c)?;self.verify_original(false,&c)?;
        // Persist an immutable one-shot attempt marker before any source lock
        // or publication. No recovery path consumes it as an execution permit.
        let mut attempt=b"GDUXATTEMPT\x01".to_vec();attempt.extend_from_slice(&self.plan.0);attempt.extend_from_slice(&b.receipt.digest.0);attempt.extend_from_slice(&h(&b.challenge).0);
        let spec=record_spec(Kind::Receipt,key(b"attempt",&[&self.plan.0]),&attempt);
        self.message="确认已消耗；尚未证实发布，禁止重试。".into();
        put(&b.store,spec,attempt.clone(),&c)?;if read_record(&b.store,spec,&c)?!=attempt{return Err(stale());}
        self.attempt_record=Some(spec);
        let result=self.publish_once(&c);
        match result{
            Ok(Publication::Published)=>{
                if self.verify_published(&c).is_ok(){self.phase=P::Completed;self.readback=true;self.message="实际索引单项删除已读回；工作文件、固定 HEAD 和其他索引记录未改变。".into();}
                else {self.phase=P::Unknown;self.message="索引发布后读回未证实；保留备份和尝试记录，不重试。".into();}
            },
            Ok(Publication::Unknown)=>{self.phase=P::Unknown;self.message="发布或停止状态未知；保留备份和尝试记录，不重试。".into();},
            Ok(Publication::Rejected)|Err(_)=>{self.phase=P::Refused;self.message="发布前核验拒绝；不尝试再次执行。备份保留。".into();}
        }
        let b=self.backup.as_ref().ok_or_else(stale)?;
        let mut record=b"GDUXRESULT\x01".to_vec();record.extend_from_slice(&self.plan.0);record.push(self.phase as u8);record.extend_from_slice(&h(&self.candidate).0);
        let spec=record_spec(Kind::Receipt,key(b"result",&[&self.plan.0]),&record);
        if put(&b.store,spec,record.clone(),&c).and_then(|_|read_record(&b.store,spec,&c)).ok()!=Some(record){
            self.phase=P::Unknown;self.readback=false;self.message="结果记录未确认持久化；禁止重试，需人工核对实际索引。".into();
        }else{self.result_record=Some(spec);}
        self.status(OrdinaryUntrackStatusQuery{tree_id:q.tree_id,plan_id:q.plan_id},c)
    }
    pub(super) fn status(&self,q:OrdinaryUntrackStatusQuery,c:Cancel)->Result<OrdinaryUntrackStatus>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0{return Err(bad());}
        let durable=self.backup.is_some()&&self.verify_durable(&c).is_ok();
        let records=self.backup.as_ref().is_some_and(|b|self.attempt_record.is_some_and(|r|read_record(&b.store,r,&c).is_ok())&&self.result_record.is_some_and(|r|read_record(&b.store,r,&c).is_ok()));
        let verified=self.readback&&durable&&records;
        let (phase,message)=if self.phase==P::Completed&&!verified{(P::Unknown,"原发布记录曾读回，但当前持久证据不可复核；禁止重试。".to_owned())}else{(self.phase,self.message.clone())};
        Ok(OrdinaryUntrackStatus{tree_id:q.tree_id,plan_id:q.plan_id,phase:phase as i32,durable_backup_verified:durable,
            readback_verified:verified,working_file_retained:verified&&self.phase==P::Completed,index_only:true,message})
    }
}

pub(in crate::git) mod restore_publish;
mod unstage_publish;
pub(in crate::git) use unstage_publish::UnstageSession;
// Independent selected-line stage specialization; existing untrack gate unchanged.
mod stage_publish;
pub(in crate::git) use stage_publish::{StageSession,UnbornPreviewPlan};
pub(in crate::git) mod clean_review;

pub(in crate::git) use unstage_publish::LineSession;

pub(in crate::git) mod file_delete_review;

pub(in crate::git) mod conflict_publish;

pub(in crate::git) mod move_review;
