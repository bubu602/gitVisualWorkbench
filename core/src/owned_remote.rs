//! Real generated local transfer foundation. Normal runtime is deliberately
//! installation-pinned, explicitly generated capability; unpinned/unsupported fail closed.
//! No user paths/remote URLs/commands enter the typed plan; no transport helpers
//! or network. Both normal and test lanes exercise pinned builtins, immutable receipts,
//! one-shot claims and target-ref CAS, then verifies actual receiver contents.
use crate::{pb,git::{Cancel,failure}};
pub type Result<T>=std::result::Result<T,pb::Failure>;
fn denied()->pb::Failure{failure(pb::ErrorCode::Unsupported,"应用自有远端能力未通过当前安装登记；普通仓库仍只读")}
// Bounded immutable commit facts used exclusively for tree-to-tree comparison.
// Author identity is compared internally; email and paths never enter IPC.
pub(crate) struct CommitSnapshot{
    pub tree:String,pub author:String,pub author_identity:Vec<u8>,
    pub entries:std::collections::BTreeMap<Vec<u8>,(String,String)>,
}
pub(crate) struct FetchSnapshot{pub pack_bytes:u64,pub commit:CommitSnapshot,pub(crate) material:PackMaterial}
pub(crate) struct PackMaterial{pub(crate) oid:String,pub(crate) pack:Vec<u8>,pub(crate) index:Vec<u8>}
pub(crate) fn commit_snapshot(commit:&[u8],tree_rows:&[u8],format:&str)->Result<CommitSnapshot>{
    let fail=||failure(pb::ErrorCode::Unsupported,"提交或树条目超出可安全比较的范围");
    let len=match format{"sha1"=>40,"sha256"=>64,_=>return Err(fail())};
    let valid_oid=|s:&[u8]|s.len()==len&&s.iter().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f'))&&s.iter().any(|b|*b!=b'0');
    if commit.len()>128*1024||tree_rows.len()>256*1024{return Err(fail());}
    let headers=commit.windows(2).position(|w|w==b"\n\n").ok_or_else(fail)?;
    let mut tree=None;let mut identity=None;
    for row in commit[..headers].split(|b|*b==b'\n'){
        if let Some(v)=row.strip_prefix(b"tree "){
            if tree.is_some()||!valid_oid(v){return Err(fail());}tree=Some(String::from_utf8(v.to_vec()).map_err(|_|fail())?);
        }
        if let Some(v)=row.strip_prefix(b"author "){
            if identity.is_some()||v.len()>2048{return Err(fail());}
            let close=v.iter().rposition(|b|*b==b'>').ok_or_else(fail)?;
            let open=v[..close].iter().rposition(|b|*b==b'<').ok_or_else(fail)?;
            if open==0||v[open-1]!=b' '||v.get(close+1)!=Some(&b' '){return Err(fail());}
            let raw_name=&v[..open-1];
            let name=std::str::from_utf8(raw_name).ok().filter(|n|!n.is_empty()&&n.len()<=160&&!n.contains("://")&&!n.contains('@')&&!n.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))).unwrap_or("[作者名称已隐藏]").to_owned();
            identity=Some((name,v[..=close].to_vec()));
        }
    }
    let tree=tree.ok_or_else(fail)?;let (author,author_identity)=identity.ok_or_else(fail)?;
    let mut entries=std::collections::BTreeMap::new();
    if !tree_rows.is_empty(){
        let body=tree_rows.strip_suffix(b"\0").ok_or_else(fail)?;
        for row in body.split(|b|*b==0){
            if entries.len()>=2000{return Err(fail());}
            let tab=row.iter().position(|b|*b==b'\t').ok_or_else(fail)?;
            let fields=row[..tab].split(|b|*b==b' ').collect::<Vec<_>>();let path=&row[tab+1..];
            if fields.len()!=3||!valid_oid(fields[2])||path.is_empty()||path.len()>4096||path.split(|b|*b==b'/').any(|s|s.is_empty()||s==b"."||s==b".."){return Err(fail());}
            if !matches!((fields[0],fields[1]),(b"100644"|b"100755"|b"120000",b"blob")|(b"160000",b"commit")){return Err(fail());}
            let mode=String::from_utf8(fields[0].to_vec()).map_err(|_|fail())?;let object=String::from_utf8(fields[2].to_vec()).map_err(|_|fail())?;
            if entries.insert(path.to_vec(),(mode,object)).is_some(){return Err(fail());}
        }
    }
    Ok(CommitSnapshot{tree,author,author_identity,entries})
}
#[cfg(not(target_os="linux"))]
pub async fn policy_probe(_:std::path::PathBuf,_:pb::OwnedPolicyProbe,_:Cancel)->Result<pb::OwnedPolicyObservation>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub(crate) struct LiveTarget;
#[cfg(not(target_os="linux"))]
impl LiveTarget{
    pub async fn check_install(_:std::path::PathBuf)->Result<()>{Err(denied())}
    pub async fn prepare(_:std::path::PathBuf,_:String,_:Cancel)->Result<Self>{Err(denied())}
    pub fn workspace_id(&self)->&str{""}
    pub async fn read(&self,_:std::path::PathBuf,_:Cancel)->Result<(String,Option<String>)>{Err(denied())}
    pub async fn fetch(&self,_:std::path::PathBuf,_:String,_:Cancel)->Result<FetchSnapshot>{Err(denied())}
}
#[cfg(not(target_os="linux"))]
pub(crate) async fn publication_prepare(_:std::path::PathBuf,_:String,_:String,_:String,_:Cancel)->Result<pb::LiveFetchPublication>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub(crate) async fn publication_confirm(_:std::path::PathBuf,_:String,_:pb::LiveFetchPublishConfirm,_:Cancel)->Result<pb::LiveFetchPublication>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub(crate) async fn publication_recheck(_:std::path::PathBuf,_:String,_:pb::LiveFetchPublishRecheck,_:Cancel)->Result<pb::LiveFetchPublication>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub(crate) async fn ordinary_receiver_import_prepare(_:std::path::PathBuf,_:String,_:String,_:String,_:String,_:[u8;32],_:[u8;32],_:Vec<u8>,_:Cancel)->Result<pb::OrdinaryReceiverImportPlan>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub(crate) async fn ordinary_receiver_import_confirm(_:std::path::PathBuf,_:String,_:pb::OrdinaryReceiverImportConfirm,_:Cancel)->Result<pb::OrdinaryReceiverImportObservation>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub(crate) async fn ordinary_receiver_import_recheck(_:std::path::PathBuf,_:String,_:pb::OrdinaryReceiverImportRecheck,_:Cancel)->Result<pb::OrdinaryReceiverImportObservation>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub(crate) async fn ordinary_local_publish_prepare(_:std::path::PathBuf,_:String,_:String,_:String,_:String,_:[u8;32],_:[u8;32],_:Vec<u8>,_:Cancel)->Result<pb::OrdinaryLocalPublishPlan>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub(crate) async fn ordinary_local_publish_confirm(_:std::path::PathBuf,_:String,_:pb::OrdinaryLocalPublishConfirm,_:Cancel)->Result<pb::OrdinaryLocalPublishObservation>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub(crate) async fn ordinary_local_publish_recheck(_:std::path::PathBuf,_:String,_:pb::OrdinaryLocalPublishRecheck,_:Cancel)->Result<pb::OrdinaryLocalPublishObservation>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub(crate) async fn ordinary_tracking_prepare(_:std::path::PathBuf,_:String,_:String,_:String,_:String,_:String,_:[u8;32],_:Vec<u8>,_:Cancel)->Result<pb::OrdinaryTrackingPublication>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub(crate) async fn ordinary_tracking_confirm(_:std::path::PathBuf,_:String,_:pb::OrdinaryTrackingConfirm,_:Vec<u8>,_:Cancel)->Result<pb::OrdinaryTrackingPublication>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub(crate) async fn ordinary_tracking_recheck(_:std::path::PathBuf,_:String,_:pb::OrdinaryTrackingRecheck,_:Cancel)->Result<pb::OrdinaryTrackingPublication>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub(crate) async fn controlled_import_prepare(_:std::path::PathBuf,_:String,_:String,_:String,_:String,_:String,_:[u8;32],_:PackMaterial,_:Cancel)->Result<pb::ControlledImportPublication>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub(crate) async fn controlled_import_confirm(_:std::path::PathBuf,_:String,_:pb::ControlledImportConfirm,_:Cancel)->Result<pb::ControlledImportPublication>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub(crate) async fn controlled_import_recheck(_:std::path::PathBuf,_:String,_:pb::ControlledImportRecheck,_:Cancel)->Result<pb::ControlledImportPublication>{Err(denied())}
#[cfg(not(target_os="linux"))]
pub struct Session;
#[cfg(not(target_os="linux"))]
impl Session {
    pub async fn prepare_profile(_:std::path::PathBuf,_:pb::OwnedFetchProfile,_:u64,_:Cancel)->Result<(pb::OwnedRemotePlan,Self)>{Err(denied())}
    pub async fn prepare(_:std::path::PathBuf,_:pb::OwnedRemotePrepare,_:u64,_:Cancel)->Result<(pb::OwnedRemotePlan,Self)>{Err(denied())}
    pub async fn confirm(self,_:pb::OwnedRemoteConfirm,_:u64,_:Cancel)->(Result<pb::OwnedRemoteStatus>,Self){(Err(denied()),self)}
    pub async fn recheck(self,_:pb::OwnedRemoteRecheck,_:u64,_:Cancel)->(Result<pb::OwnedRemoteStatus>,Self){(Err(denied()),self)}
    pub async fn recover(_:std::path::PathBuf,_:pb::OwnedRemoteRecheck,_:Cancel)->Result<pb::OwnedRemoteStatus>{Err(denied())}
    pub async fn result_query(self,_:pb::OwnedRemoteResultQuery,_:Cancel)->(Result<pb::OwnedRemoteResultObservation>,Self){(Err(denied()),self)}
    pub async fn result_query_recover(_:std::path::PathBuf,_:pb::OwnedRemoteResultQuery,_:Cancel)->Result<pb::OwnedRemoteResultObservation>{Err(denied())}
    pub async fn protected_review(self,_:pb::OwnedProtectedReviewQuery,_:Cancel)->(Result<pb::OwnedProtectedReviewObservation>,Self){(Err(denied()),self)}
    pub async fn protected_review_recover(_:std::path::PathBuf,_:pb::OwnedProtectedReviewQuery,_:Cancel)->Result<pb::OwnedProtectedReviewObservation>{Err(denied())}
    pub async fn upstream_prepare(self,_:pb::OwnedUpstreamPrepare,_:u64,_:Cancel)->(Result<pb::OwnedUpstreamPlan>,Self){(Err(denied()),self)}
    pub async fn upstream_prepare_recover(_:std::path::PathBuf,_:pb::OwnedUpstreamPrepare,_:u64,_:Cancel)->Result<(pb::OwnedUpstreamPlan,Self)>{Err(denied())}
    pub async fn upstream_confirm(self,_:pb::OwnedUpstreamConfirm,_:u64,_:Cancel)->(Result<pb::OwnedUpstreamStatus>,Self){(Err(denied()),self)}
    pub async fn upstream_recheck(self,_:pb::OwnedUpstreamRecheck,_:Cancel)->(Result<pb::OwnedUpstreamStatus>,Self){(Err(denied()),self)}
    pub async fn upstream_recover(_:std::path::PathBuf,_:pb::OwnedUpstreamRecheck,_:Cancel)->Result<pb::OwnedUpstreamStatus>{Err(denied())}
}
#[cfg(target_os="linux")]
mod linux {
use super::*;
use crate::{task_ledger::{self,Key,Ledger,State,Task,Confirmation,Intent,Outcome},
    task_store::{self,Store,RecordSpec,Kind},process_isolation};
use sha2::{Digest,Sha256};
use std::{fs,io::{Read,Write,Cursor},os::unix::fs::{MetadataExt,OpenOptionsExt,PermissionsExt},
    path::{Path,PathBuf},process::Stdio,time::Duration};
use tokio::{io::{AsyncReadExt,AsyncWriteExt},process::Command};
const REF:&str="refs/heads/main";
const TRACKING:&str="refs/remotes/owned/main";
const UPSTREAM_SUFFIX:&[u8]=b"[remote \"owned\"]\n\turl = ../receiver.git\n\tfetch = +refs/heads/main:refs/remotes/owned/main\n[branch \"main\"]\n\tremote = owned\n\tmerge = refs/heads/main\n";
fn fetch_profile_config(root:&Path)->Result<Vec<u8>>{
    let id=root.file_name().and_then(|s|s.to_str()).and_then(|s|s.strip_prefix(PREFIX)).filter(|s|valid_id(s)).ok_or_else(stale)?;
    if root!=root_parent()?.join(format!("{PREFIX}{id}")){return Err(stale());}
    Ok(format!("[remote \"owned\"]\n\turl = file:///tmp/{PREFIX}{id}/receiver.git\n\tfetch = +refs/heads/*:refs/remotes/owned/*\n").into_bytes())
}
const MAX_PACK:usize=4*1024*1024;
const MAX_EXE:usize=64*1024*1024;
const MAX_TREE:usize=16*1024*1024;
const PREFIX:&str="gitdock-owned-remote-";
const PIN:&str=match option_env!("GITDOCK_OWNED_GIT_SHA256"){Some(v)=>v,None=>""};
fn build_pin()->Result<Key>{
    if PIN.len()!=64||!PIN.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f')){return Err(denied());}
    let mut out=[0u8;32];for(i,x)in out.iter_mut().enumerate(){*x=u8::from_str_radix(&PIN[2*i..2*i+2],16).map_err(|_|denied())?;}Ok(Key(out))
}
fn valid_id(id:&str)->bool{id.len()==16&&id.bytes().all(|b|b.is_ascii_alphanumeric())}
fn root_parent()->Result<PathBuf>{Path::new("/tmp").canonicalize().map_err(|_|denied())}
fn digest_executable(exe:&Path)->Result<Key>{
    let exe=exe.canonicalize().map_err(|_|denied())?;
    let mut f=fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(exe).map_err(|_|denied())?;
    let m=f.metadata().map_err(|_|denied())?;if !m.is_file()||m.len()>MAX_EXE as u64{return Err(denied());}
    let mut bytes=Vec::new();(&mut f).take(MAX_EXE as u64+1).read_to_end(&mut bytes).map_err(|_|denied())?;
    if bytes.len()>MAX_EXE{return Err(denied());}Ok(key(&bytes))
}
fn invalid()->pb::Failure{failure(pb::ErrorCode::InvalidRequest,"自有远端演练参数或确认无效")}
fn stale()->pb::Failure{failure(pb::ErrorCode::StaleContext,"自有演练工作区或远端证据已变化；未重放")}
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
fn snapshot(root:&Path,receiver_metadata_only:bool,c:&Cancel)->Result<Key>{snapshot_mode(root,u8::from(receiver_metadata_only),c)}
fn source_unaffected(root:&Path,c:&Cancel)->Result<Key>{snapshot_mode(root,2,c)}
fn snapshot_mode(root:&Path,mode:u8,c:&Cancel)->Result<Key>{
    fn scan(path:&Path,root:&Path,mode:u8,device:u64,depth:u32,budget:&mut(usize,usize),h:&mut Sha256,c:&Cancel)->Result<()>{
        check(c)?;if depth>20{return Err(stale());}
        let m=fs::symlink_metadata(path).map_err(|_|stale())?;
        if !m.is_dir()||!owner_md(&m)||m.dev()!=device{return Err(stale());}
        let mut entries=fs::read_dir(path).map_err(|_|stale())?.collect::<std::io::Result<Vec<_>>>().map_err(|_|stale())?;
        entries.sort_by_key(|x|x.file_name());
        for e in entries{
            check(c)?;budget.0+=1;if budget.0>2048{return Err(stale());}
            let p=e.path();let rel=p.strip_prefix(root).map_err(|_|stale())?;let name=rel.to_str().ok_or_else(stale)?;
            let basename=e.file_name();let basename=basename.to_str().ok_or_else(stale)?;
            if basename.ends_with(".lock")||basename.starts_with("tmp_pack_")||basename.starts_with("tmp_idx_"){return Err(busy());}
            if mode==1&&(name=="objects"||name==REF)||mode==2&&(name==".git/config"||name==".git/refs/remotes")||mode==3&&name==".git/refs/remotes"||mode==4&&name==REF{continue;}
            // Git may never operate on symlinked, hard-linked or foreign files.
            let m=fs::symlink_metadata(&p).map_err(|_|stale())?;
            if !owner_md(&m)||m.dev()!=device{return Err(stale());}
            field(h,name.as_bytes());h.update((m.mode()&0o777).to_be_bytes());h.update(m.ino().to_be_bytes());
            if m.is_dir(){field(h,b"dir");scan(&p,root,mode,device,depth+1,budget,h,c)?;}
            else if m.is_file(){field(h,b"file");let data=regular(&p,MAX_PACK)?;budget.1+=data.len();if budget.1>MAX_TREE{return Err(stale());}field(h,&data);}
            else{return Err(stale());}
        }Ok(())
    }
    let mut h=Sha256::new();field(&mut h,b"gitdock/owned-remote-snapshot/v1");
    let device=fs::symlink_metadata(root).map_err(|_|stale())?.dev();
    scan(root,root,mode,device,0,&mut(0,0),&mut h,c)?;Ok(Key(h.finalize().into()))
}
fn oid(value:&str,format:&str)->bool{
    value.len()==if format=="sha256"{64}else{40}&&value.bytes().all(|b|b.is_ascii_digit()||matches!(b,b'a'..=b'f'))&&value.bytes().any(|b|b!=b'0')
}
fn line(bytes:Vec<u8>)->Result<String>{String::from_utf8(bytes.strip_suffix(b"\n").ok_or_else(stale)?.to_vec()).map_err(|_|stale())}
struct Native{exe:PathBuf,home:PathBuf,pin:Key,root:PathBuf,root_id:Key,no_external:bool,fetch_bin:Option<PathBuf>}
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
        let home=root.join("home");create_private(&home)?;let n=Self{exe,home,pin,root:root.to_owned(),root_id,no_external:false,fetch_bin:None};n.attest()?;Ok(n)
    }
    fn path(&self,repo:Repo)->PathBuf{self.root.join(match repo{Repo::Source=>"source",Repo::Receiver=>"receiver.git",Repo::Independent=>"independent.git"})}
    fn attest(&self)->Result<()>{
        if private(&self.root)?!=self.root_id{return Err(stale());}
        private(&self.home)?;
        if self.no_external&&fs::read_dir(&self.home).map_err(|_|stale())?.next().is_some(){return Err(stale());}
        let m=fs::symlink_metadata(&self.exe).map_err(|_|stale())?;
        if m.mode()&0o777!=0o500||key(&regular(&self.exe,MAX_EXE)?)!=self.pin{return Err(denied());}
        Ok(())
    }
    fn safe_layout(&self,repo:Repo,c:&Cancel)->Result<()>{
        let cwd=self.path(repo);private(&cwd)?;snapshot(&cwd,false,c)?;
        let gitdir=if matches!(repo,Repo::Source){cwd.join(".git")}else{cwd.clone()};
        let cfg=regular(&gitdir.join("config"),1024)?;
        let bare=if matches!(repo,Repo::Source){"false"}else{"true"};
        let simple=format!("[core]\n\trepositoryformatversion = 0\n\tfilemode = true\n\tbare = {bare}\n");
        let extended=format!("[core]\n\trepositoryformatversion = 1\n\tfilemode = true\n\tbare = {bare}\n[extensions]\n\tobjectformat = sha256\n");
        // Git 2.56 emits the same SHA-256 init fields in extensions-first
        // order; accept only these exact generated forms, no extra keys.
        let extensions_first=format!("[extensions]\n\tobjectformat = sha256\n[core]\n\trepositoryformatversion = 1\n\tfilemode = true\n\tbare = {bare}\n");
        let fetch_profile=if matches!(repo,Repo::Source){fetch_profile_config(&self.root).ok()}else{None};
        let core_cfg=if matches!(repo,Repo::Source){cfg.strip_suffix(UPSTREAM_SUFFIX).or_else(||fetch_profile.as_ref().and_then(|suffix|cfg.strip_suffix(suffix.as_slice()))).unwrap_or(&cfg)}else{&cfg};
        if core_cfg!=simple.as_bytes()&&core_cfg!=extended.as_bytes()&&core_cfg!=extensions_first.as_bytes(){return Err(stale());}
        if regular(&gitdir.join("HEAD"),128)?!=b"ref: refs/heads/main\n"{return Err(stale());}
        for p in ["commondir","worktrees","packed-refs","shallow","config.worktree","objects/info/alternates","objects/info/http-alternates","info/grafts","info/attributes","refs/replace","reftable","MERGE_HEAD","CHERRY_PICK_HEAD","REVERT_HEAD","sequencer","rebase-merge","rebase-apply"]{
            if !matches!(fs::symlink_metadata(gitdir.join(p)),Err(e) if e.kind()==std::io::ErrorKind::NotFound){return Err(stale());}
        }
        for p in ["objects","refs","refs/heads"]{dir_id(&gitdir.join(p))?;}
        for p in ["hooks","refs/tags","objects/info","info"]{
            match fs::symlink_metadata(gitdir.join(p)){
                Ok(m) if m.is_dir()=>{if fs::read_dir(gitdir.join(p)).map_err(|_|stale())?.next().is_some(){return Err(stale());}},
                Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(),_=>return Err(stale()),
            }
        }
        for e in fs::read_dir(gitdir.join("refs")).map_err(|_|stale())?{
            let name=e.map_err(|_|stale())?.file_name();if name!="heads"&&name!="tags"&&!(matches!(repo,Repo::Source)&&name=="remotes"){return Err(stale());}
        }
        for e in fs::read_dir(gitdir.join("refs/heads")).map_err(|_|stale())?{if e.map_err(|_|stale())?.file_name()!="main"{return Err(stale());}}
        if matches!(repo,Repo::Source) {
            let remotes=gitdir.join("refs/remotes");let owned=remotes.join("owned");
            for (dir,expected) in [(&remotes,"owned"),(&owned,"main")] {
                match fs::symlink_metadata(dir){
                    Ok(m) if m.is_dir()=>{for e in fs::read_dir(dir).map_err(|_|stale())?{if e.map_err(|_|stale())?.file_name()!=expected{return Err(stale());}}},
                    Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(),_=>return Err(stale()),
                }
            }
        }
        if matches!(repo,Repo::Source){for e in fs::read_dir(&cwd).map_err(|_|stale())?{let n=e.map_err(|_|stale())?.file_name();if n!=".git"&&n!="draft.txt"&&n!="loose.txt"{return Err(stale());}}}
        Ok(())
    }
    fn run(&self,repo:Repo,args:&[&str],input:Option<&[u8]>,cancel:&Cancel)->Result<Vec<u8>>{
        self.attest()?;check(cancel)?;let cwd=self.path(repo);let id=private(&cwd)?;
        let policy_receive=args.get(4)==Some(&"receive-pack");
        let policy_bin=self.root.join("policy-bin");
        // Modern Git strict fsck invokes the native "refs verify" builtin via
        // a child Git process, even with commit-graph/MIDX disabled. Supply
        // just a temporary, independently attested copy of this exact Git.
        // Never loosen the executable pin or disable reference verification.
        let fsck_child=if args==["fsck","--full","--strict"]{
            let temp=tempfile::Builder::new().prefix("gitdock-pinned-fsck-").permissions(fs::Permissions::from_mode(0o700)).tempdir_in(root_parent()?).map_err(|_|stale())?;
            private(temp.path())?;
            let bytes=regular(&self.exe,MAX_EXE)?;if key(&bytes)!=self.pin{return Err(denied());}
            let mut out=fs::OpenOptions::new().create_new(true).write(true).mode(0o500).custom_flags(libc::O_NOFOLLOW).open(temp.path().join("git")).map_err(|_|stale())?;
            out.write_all(&bytes).and_then(|_|out.sync_all()).map_err(|_|stale())?;drop(out);
            Some(temp)
        }else{None};
        let fsck_bin=fsck_child.as_ref().map(|d|d.path());
        let fetch_bin=if args==["upload-pack","--stateless-rpc","."]{Some(self.fetch_bin.as_ref().ok_or_else(denied)?)}else{None};
        let attest_policy=||->Result<()>{
            if policy_receive{
                private(&policy_bin)?;let git=policy_bin.join("git");
                if fs::symlink_metadata(&git).map_err(|_|stale())?.mode()&0o777!=0o500||key(&regular(&git,MAX_EXE)?)!=self.pin{return Err(denied());}
                if fs::read_dir(&policy_bin).map_err(|_|stale())?.count()!=1{return Err(stale());}
            }
            if let Some(bin)=fetch_bin.map(|p|p.as_path()).or(fsck_bin){
                private(bin)?;let git=bin.join("git");
                if fs::symlink_metadata(&git).map_err(|_|stale())?.mode()&0o777!=0o500||key(&regular(&git,MAX_EXE)?)!=self.pin{return Err(denied());}
                if fs::read_dir(bin).map_err(|_|stale())?.count()!=1{return Err(stale());}
            }Ok(())
        };
        attest_policy()?;
        if args.first()==Some(&"init"){if fs::read_dir(&cwd).map_err(|_|stale())?.next().is_some(){return Err(stale());}}else{self.safe_layout(repo,cancel)?;}
        let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|stale())?;
        let out=rt.block_on(async{
            let mut cmd=Command::new(&self.exe);
            cmd.current_dir(&cwd).env_clear().env("HOME",&self.home).env("XDG_CONFIG_HOME",&self.home)
                .env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_ALLOW_PROTOCOL","")
                .env("GIT_TERMINAL_PROMPT","0").env("GIT_OPTIONAL_LOCKS","0").env("LC_ALL","C")
                .args(["--no-pager","--no-replace-objects","-c","core.autocrlf=false","-c","core.fsmonitor=false","-c","core.hooksPath=/dev/null",
                    "-c","core.logAllRefUpdates=false","-c","core.fsync=all","-c","core.fsyncMethod=fsync","-c","maintenance.auto=false","-c","gc.auto=0","-c","receive.autogc=false","-c","commit.gpgsign=false","-c","user.name=GitDock Owned","-c","user.email=owned@example.invalid"])
                .stdin(if input.is_some(){Stdio::piped()}else{Stdio::null()}).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
            // These auxiliary indexes are not present in generated receivers.
            // Git fsck otherwise spawns commit-graph and multi-pack-index.
            if self.no_external{cmd.args(["-c","core.commitGraph=false","-c","core.multiPackIndex=false"]);}
            cmd.args(args);
            // receive-pack can spawn Git unpack/index subprocesses; resolve
            // those only through the independent pinned generated executable.
            if policy_receive{cmd.env("GIT_EXEC_PATH",&policy_bin).env("PATH",&policy_bin);}
            // Live advertisement has no helper; strict fsck and native pack
            // negotiation may resolve only their exact pinned Git companion.
            if self.no_external{cmd.env("GIT_EXEC_PATH",&self.home).env("PATH",&self.home);}
            if let Some(bin)=fetch_bin.map(|p|p.as_path()).or(fsck_bin){cmd.env("GIT_EXEC_PATH",bin).env("PATH",bin);}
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
        self.attest()?;attest_policy()?;if private(&cwd)?!=id{return Err(stale());}self.safe_layout(repo,cancel)?;check(cancel)?;Ok(out)
    }
    // Fixed actual git ls-remote over the enrolled receiver's own local file
    // transport, no caller URL, no custom program, no network and no writes.
    // Native Git's local upload-pack child can locate only two independently
    // attested names for the same pinned executable in a private temp directory.
    fn ls_remote_main(&self,format:&str,c:&Cancel)->Result<Option<String>>{
        self.attest()?;check(c)?;self.safe_layout(Repo::Receiver,c)?;
        let receiver=self.path(Repo::Receiver);let id=private(&receiver)?;
        let bin=tempfile::Builder::new().prefix("gitdock-pinned-ls-remote-").permissions(fs::Permissions::from_mode(0o700)).tempdir_in(root_parent()?).map_err(|_|stale())?;
        let bytes=regular(&self.exe,MAX_EXE)?;if key(&bytes)!=self.pin{return Err(denied());}
        for name in ["git","git-upload-pack"]{
            let mut f=fs::OpenOptions::new().create_new(true).write(true).mode(0o500).custom_flags(libc::O_NOFOLLOW).open(bin.path().join(name)).map_err(|_|stale())?;
            f.write_all(&bytes).and_then(|_|f.sync_all()).map_err(|_|stale())?;
        }
        let attest=||->Result<()>{
            private(bin.path())?;if fs::read_dir(bin.path()).map_err(|_|stale())?.count()!=2{return Err(stale());}
            for name in ["git","git-upload-pack"]{let p=bin.path().join(name);
                if fs::symlink_metadata(&p).map_err(|_|stale())?.mode()&0o777!=0o500||key(&regular(&p,MAX_EXE)?)!=self.pin{return Err(denied());}
            }Ok(())
        };
        attest()?;
        let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|stale())?;
        let (code,out)=rt.block_on(async{
            let mut cmd=Command::new(&self.exe);
            cmd.current_dir(&receiver).env_clear().env("HOME",&self.home).env("XDG_CONFIG_HOME",&self.home)
                .env("PATH",bin.path()).env("GIT_EXEC_PATH",bin.path()).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null")
                .env("GIT_ALLOW_PROTOCOL","file").env("GIT_TERMINAL_PROMPT","0").env("GIT_OPTIONAL_LOCKS","0").env("GIT_NO_LAZY_FETCH","1").env("LC_ALL","C")
                .args(["--no-pager","--no-replace-objects","--git-dir=.","-c","core.fsmonitor=false","-c","core.hooksPath=/dev/null",
                    "-c","protocol.version=0","-c","protocol.file.allow=always","ls-remote","--exit-code","--refs",".",REF])
                .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
            let (mut child,mut isolation)=process_isolation::spawn(cmd).await.map_err(|_|stale())?;
            let mut stdout=child.stdout.take().ok_or_else(stale)?;let mut watch=c.clone();
            let work=async{let mut out=Vec::new();(&mut stdout).take(129).read_to_end(&mut out).await.map_err(|_|stale())?;
                if out.len()>128{return Err(stale());}
                let status=isolation.wait(&mut child).await.map_err(|_|stale())?;Ok((status.code(),out))};
            let result=tokio::select!{biased;_=watch.changed()=>Err(canceled()),v=tokio::time::timeout(Duration::from_secs(15),work)=>v.unwrap_or_else(|_|Err(stale()))};
            if result.is_err(){let _=isolation.stop();let _=child.start_kill();let _=child.wait().await;}result
        })?;
        self.attest()?;attest()?;if private(&receiver)?!=id{return Err(stale());}self.safe_layout(Repo::Receiver,c)?;check(c)?;
        parse_ls_remote_main(code,&out,format)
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
fn parse_ls_remote_main(code:Option<i32>,out:&[u8],format:&str)->Result<Option<String>>{
    // Only explicit native exit 2 plus completely empty stdout is confirmed
    // absence. Timeout, transport errors, duplicate or malformed refs are not.
    if code==Some(2)&&out.is_empty(){return Ok(None);}
    if code!=Some(0){return Err(stale());}
    let row=std::str::from_utf8(out).map_err(|_|stale())?.strip_suffix('\n').ok_or_else(stale)?;
    let (tip,reference)=row.split_once('\t').ok_or_else(stale)?;
    if reference!=REF||!oid(tip,format){return Err(stale());}Ok(Some(tip.into()))
}
// A literal local receive-pack invocation has no transport helper or URL.
// Only fixed generated commits and a fixed ref are accepted by this private function.
fn receive(n:&Native,format:&str,old:&str,new:&str,pack:&[u8],c:&Cancel)->Result<Vec<String>>{
    if !(oid(old,format)||(old.len()==new.len()&&old.bytes().all(|b|b==b'0')))||!oid(new,format)||pack.is_empty()||pack.len()>MAX_PACK-512{return Err(invalid());}
    let request=format!("{old} {new} {REF}\0report-status object-format={format}\n");
    let mut bytes=format!("{:04x}",request.len()+4).into_bytes();bytes.extend(request.as_bytes());bytes.extend(b"0000");bytes.extend(pack);
    let response=n.run(Repo::Receiver,&["-c","receive.denyNonFastForwards=true","-c","receive.denyDeletes=true","receive-pack","--stateless-rpc","."],Some(&bytes),c)?;
    let mut rest=response.as_slice();let mut lines=vec![];
    loop{
        if rest.len()<4{return Err(stale());}
        let l=usize::from_str_radix(std::str::from_utf8(&rest[..4]).map_err(|_|stale())?,16).map_err(|_|stale())?;
        if l==0 {if rest.len()!=4{return Err(stale());}break;}
        if l<4||l>rest.len()||lines.len()>=8{return Err(stale());}
        lines.push(std::str::from_utf8(&rest[4..l]).map_err(|_|stale())?.to_owned());rest=&rest[l..];
    }
    if lines.first().map(String::as_str)!=Some("unpack ok\n"){return Err(stale());}Ok(lines)
}
pub async fn policy_probe(exe:PathBuf,q:pb::OwnedPolicyProbe,c:Cancel)->Result<pb::OwnedPolicyObservation>{
    tokio::task::spawn_blocking(move||{
        let format=q.object_format.as_str();if !q.explicitly_create_fixture||!matches!(format,"sha1"|"sha256"){return Err(invalid());}
        let pin=build_pin()?;let temp=tempfile::Builder::new().prefix("gitdock-owned-policy-").permissions(fs::Permissions::from_mode(0o700)).tempdir_in(root_parent()?).map_err(|_|stale())?;
        let n=Native::install(temp.path(),&exe,pin)?;
        let bin=n.root.join("policy-bin");create_private(&bin)?;
        let bytes=regular(&n.exe,MAX_EXE)?;if key(&bytes)!=pin{return Err(denied());}
        let mut child_git=fs::OpenOptions::new().create_new(true).write(true).mode(0o500).custom_flags(libc::O_NOFOLLOW).open(bin.join("git")).map_err(|_|stale())?;
        child_git.write_all(&bytes).and_then(|_|child_git.sync_all()).map_err(|_|stale())?;drop(child_git);
        n.init(Repo::Source,format,&c)?;n.init(Repo::Receiver,format,&c)?;
        let source=n.path(Repo::Source);let receiver=n.path(Repo::Receiver);
        let tree=line(n.run(Repo::Source,&["mktree"],Some(b""),&c)?)?;
        if !oid(&tree,format){return Err(stale());}
        let commit=|parent:Option<&str>,msg:&str|->Result<String>{
            let mut args=vec!["commit-tree",&tree,"-m",msg];if let Some(p)=parent{args.extend(["-p",p]);}
            let id=line(n.run(Repo::Source,&args,None,&c)?)?;if !oid(&id,format){return Err(stale());}Ok(id)
        };
        let initial=commit(None,"generated reviewed version")?;
        let advanced=commit(Some(&initial),"generated receiver advancement")?;
        let divergent=commit(Some(&initial),"generated divergent local version")?;
        let descendant=commit(Some(&advanced),"generated stale CAS candidate")?;
        let pack=|id:&str|n.run(Repo::Source,&["pack-objects","--stdout","--revs"],Some(format!("{id}\n").as_bytes()),&c);
        let initial_pack=pack(&initial)?;let advanced_pack=pack(&advanced)?;let divergent_pack=pack(&divergent)?;let descendant_pack=pack(&descendant)?;
        let zero="0".repeat(initial.len());
        n.run(Repo::Source,&["update-ref","--no-deref",REF,&divergent,&zero],None,&c)?;
        if line(n.run(Repo::Source,&["rev-parse","--verify",REF],None,&c)?)?!=divergent{return Err(stale());}
        n.run(Repo::Source,&["fsck","--full","--strict"],None,&c)?;
        let source_seal=snapshot(&source,false,&c)?;
        let success=|result:Vec<String>|result==vec!["unpack ok\n".to_owned(),format!("ok {REF}\n")];
        let check_tip=|expected:&str|->Result<()>{
            if n.read_ref(Repo::Receiver,format,&c)?.as_deref()!=Some(expected){return Err(stale());}
            n.run(Repo::Receiver,&["fsck","--full","--strict"],None,&c)?;
            if n.read_ref(Repo::Receiver,format,&c)?.as_deref()!=Some(expected)||snapshot(&source,false,&c)?!=source_seal{return Err(stale());}Ok(())
        };
        if !success(receive(&n,format,&zero,&initial,&initial_pack,&c)?){return Err(stale());}check_tip(&initial)?;
        if !success(receive(&n,format,&initial,&advanced,&advanced_pack,&c)?){return Err(stale());}check_tip(&advanced)?;
        let rejected=receive(&n,format,&advanced,&divergent,&divergent_pack,&c)?;
        if rejected!=vec!["unpack ok\n".to_owned(),format!("ng {REF} non-fast-forward\n")]{return Err(stale());}check_tip(&advanced)?;
        // Candidate is a descendant of current main, but expected old remains the
        // previously reviewed tip. The native receiver must reject stale CAS.
        let stale_result=receive(&n,format,&initial,&descendant,&descendant_pack,&c)?;
        // Git 2.56 reports the specific expected-old mismatch, while prior
        // native receivers report the same rejected update more generically.
        // In either case independently read the unchanged advanced tip.
        if stale_result!=vec!["unpack ok\n".to_owned(),format!("ng {REF} failed to update ref\n")]&&
           stale_result!=vec!["unpack ok\n".to_owned(),format!("ng {REF} incorrect old value provided\n")]{return Err(stale());}check_tip(&advanced)?;
        let preview="refs/heads/gitdock-review".to_owned();
        if !matches!(fs::symlink_metadata(receiver.join(&preview)),Err(e) if e.kind()==std::io::ErrorKind::NotFound){return Err(stale());}
        // No new branch is created and no force request is exposed.
        snapshot(&receiver,false,&c)?;check(&c)?;
        Ok(pb::OwnedPolicyObservation{object_format:format.into(),reviewed_tip:initial,advanced_tip:advanced.clone(),divergent_candidate:divergent,observed_tip:advanced,
            initial_transfer_verified:true,fast_forward_verified:true,non_fast_forward_rejected:true,stale_expected_tip_rejected:true,
            source_unchanged_during_attempts:true,new_branch_preview:preview,new_branch_absent_verified:true,external_auth_verified:false})
    }).await.map_err(|_|stale())?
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
    fn decode(bytes:&[u8])->Result<Self>{
        let data=bytes.strip_prefix(b"GITDOCK-OWNED-REMOTE-RECEIPT-V1\0").ok_or_else(stale)?;
        if data.len()<268||data.len()>512{return Err(stale());}
        let mut keys=data[..256].chunks_exact(32);
        let mut next=||keys.next().and_then(|x|x.try_into().ok()).map(Key).ok_or_else(stale);
        let source_id=next()?;let receiver_id=next()?;let receiver_objects=next()?;let receiver_heads=next()?;
        let source_seal=next()?;let receiver_before=next()?;let receiver_meta=next()?;let pack_digest=next()?;
        let pack_len=u64::from_be_bytes(data[256..264].try_into().map_err(|_|stale())?);
        let mut rest=&data[264..];
        let mut string=||->Result<String>{
            if rest.len()<2{return Err(stale());}
            let n=u16::from_be_bytes(rest[..2].try_into().map_err(|_|stale())?) as usize;rest=&rest[2..];
            if n>rest.len(){return Err(stale());}let value=std::str::from_utf8(&rest[..n]).map_err(|_|stale())?.to_owned();rest=&rest[n..];Ok(value)
        };
        let format=string()?;let candidate=string()?;
        if !rest.is_empty()||!matches!(format.as_str(),"sha1"|"sha256")||!oid(&candidate,&format)||pack_len==0||pack_len>MAX_PACK as u64{return Err(stale());}
        let r=Self{source_id,receiver_id,receiver_objects,receiver_heads,source_seal,receiver_before,receiver_meta,pack_digest,format,candidate,pack_len};
        if r.encode()!=bytes{return Err(stale());}Ok(r)
    }
    fn plan(&self)->Key{domain(b"gitdock/owned-remote-plan/v1",&self.encode())}
    fn confirmation(&self)->Confirmation{
        Confirmation{plan:self.plan(),dedup:domain(b"gitdock/owned-remote-once/v1",&self.plan().0),
            fingerprint:key(&self.encode()),repository:self.source_id,intent:Intent::Push,resources:vec![self.source_id,self.receiver_id]}
    }
    fn record(&self)->RecordSpec{let bytes=self.encode();RecordSpec{kind:Kind::Receipt,id:self.plan(),len:bytes.len() as u64,digest:key(&bytes)}}
}
struct Enrollment{root_id:Key,registration:Key,record:RecordSpec}
const ENROLL:&[u8]=b"GITDOCK-OWNED-REMOTE-ENROLLMENT-V1\0";
impl Enrollment {
    fn save(&self,root:&Path)->Result<()>{
        let mut data=ENROLL.to_vec();for k in [self.root_id,self.registration,self.record.id,self.record.digest]{data.extend(k.0);}
        data.extend(self.record.len.to_be_bytes());
        let mut file=fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(root.join("enrollment")).map_err(|_|stale())?;
        file.write_all(&data).and_then(|_|file.sync_all()).map_err(|_|stale())?;
        fs::File::open(root).and_then(|f|f.sync_all()).map_err(|_|stale())?;
        fs::File::open(root.parent().ok_or_else(stale)?).and_then(|f|f.sync_all()).map_err(|_|stale())
    }
    fn open(root:&Path)->Result<Self>{
        let root_id=private(root)?;let path=root.join("enrollment");if fs::symlink_metadata(&path).map_err(|_|stale())?.mode()&0o777!=0o600{return Err(stale());}let bytes=regular(&path,512)?;
        let data=bytes.strip_prefix(ENROLL).ok_or_else(stale)?;
        if data.len()!=136{return Err(stale());}
        let k=|i:usize|data[i..i+32].try_into().map(Key).map_err(|_|stale());
        if k(0)?!=root_id{return Err(stale());}
        let len=u64::from_be_bytes(data[128..].try_into().map_err(|_|stale())?);
        if len==0||len>512{return Err(stale());}
        Ok(Self{root_id,registration:k(32)?,record:RecordSpec{kind:Kind::Receipt,id:k(64)?,digest:k(96)?,len}})
    }
}
// Read-only companion for the explicitly selected, generated local profile.
#[derive(Clone)]
pub(crate) struct LiveTarget{workspace:String,root_id:Key,registration:Key,record:RecordSpec}
impl LiveTarget{
    pub async fn check_install(exe:PathBuf)->Result<()>{
        tokio::task::spawn_blocking(move||{let pin=build_pin()?;if digest_executable(&exe)?!=pin{return Err(denied());}Ok(())}).await.map_err(|_|stale())?
    }
    pub fn workspace_id(&self)->&str{&self.workspace}
    pub async fn prepare(exe:PathBuf,url:String,c:Cancel)->Result<Self>{
        tokio::task::spawn_blocking(move||{
            check(&c)?;
            // No generic path parsing/canonicalization of caller-supplied URLs.
            let id=url.strip_prefix("file:///tmp/gitdock-owned-remote-").and_then(|s|s.strip_suffix("/receiver.git")).filter(|s|valid_id(s)).ok_or_else(||failure(pb::ErrorCode::Unsupported,"实时读取仅支持已登记的应用自有本地接收器；HTTPS 等其他地址尚未通过安全验证"))?;
            let pin=build_pin()?;if digest_executable(&exe)?!=pin{return Err(denied());}
            let root=root_parent()?.join(format!("{PREFIX}{id}"));let e=Enrollment::open(&root)?;
            // No repository refs, object data or transport are read at preflight.
            Ok(Self{workspace:id.into(),root_id:e.root_id,registration:e.registration,record:e.record})
        }).await.map_err(|_|stale())?
    }
    pub async fn read(&self,exe:PathBuf,c:Cancel)->Result<(String,Option<String>)>{
        let (format,tip,_)=self.inspect(exe,None,c).await?;Ok((format,tip))
    }
    pub async fn fetch(&self,exe:PathBuf,expected:String,c:Cancel)->Result<FetchSnapshot>{
        let (_,_,fetched)=self.inspect(exe,Some(expected),c).await?;fetched.ok_or_else(stale)
    }
    async fn inspect(&self,exe:PathBuf,expected:Option<String>,c:Cancel)->Result<(String,Option<String>,Option<FetchSnapshot>)>{
        let target=self.clone();
        tokio::task::spawn_blocking(move||{
            check(&c)?;
            let pin=build_pin()?;if digest_executable(&exe)?!=pin{return Err(denied());}
            let root=root_parent()?.join(format!("{PREFIX}{}",target.workspace));let e=Enrollment::open(&root)?;
            if e.root_id!=target.root_id||e.registration!=target.registration||e.record.id!=target.record.id||e.record.digest!=target.record.digest||e.record.len!=target.record.len{return Err(stale());}
            let n=Native{exe:root.join("pinned-git"),home:root.join("home"),root:root.clone(),root_id:e.root_id,pin,no_external:true,fetch_bin:None};
            n.attest()?;
            let receiver=n.path(Repo::Receiver);let source=n.path(Repo::Source);let independent=n.path(Repo::Independent);
            for p in [&receiver,&source,&independent]{private(p)?;}
            // Obtain existing exclusive lease; never invoke the ledger, publish
            // receipt, acquire a write task, or create anything in either repo.
            let store=Store::open(&root,&[&source,&receiver,&independent],e.registration).map_err(store_err)?;
            let mut bytes=Vec::new();store.read(e.record,||*c.borrow()).map_err(store_err)?.read_to_end(&mut bytes).map_err(|_|stale())?;
            let receipt=Receipt::decode(&bytes)?;if receipt.plan()!=e.record.id||receipt.record().digest!=e.record.digest{return Err(stale());}
            let stable=||->Result<Key>{
                n.attest()?;n.safe_layout(Repo::Receiver,&c)?;
                for path in ["objects/pack/multi-pack-index","objects/info/commit-graph","objects/info/commit-graphs"]{
                    if !matches!(fs::symlink_metadata(receiver.join(path)),Err(e) if e.kind()==std::io::ErrorKind::NotFound){return Err(stale());}
                }
                if dir_id(&receiver)?!=receipt.receiver_id||dir_id(&receiver.join("objects"))?!=receipt.receiver_objects||dir_id(&receiver.join("refs/heads"))?!=receipt.receiver_heads||snapshot(&receiver,true,&c)?!=receipt.receiver_meta{return Err(stale());}
                snapshot(&receiver,false,&c)
            };
            let before=stable()?;
            let advertisement=||n.run(Repo::Receiver,&["upload-pack","--stateless-rpc","--advertise-refs","."],None,&c);
            let first=advertisement()?;
            let tip=parse_live_advertisement(&first,&receipt.format)?;
            // Independently resolve actual loose main and verify objects; no pack
            // download, ref update, negotiation or persistent operation.
            if n.read_ref(Repo::Receiver,&receipt.format,&c)?!=tip{return Err(stale());}
            if tip.is_some(){n.run(Repo::Receiver,&["fsck","--full","--strict"],None,&c)?;}
            let fetched=if let Some(id)=expected{
                if tip.as_deref()!=Some(id.as_str())||!oid(&id,&receipt.format){return Err(stale());}
                // Fresh isolated receiver; neither existing repository is an
                // alternate or pack destination. All temp contents auto-drop.
                let quarantine=tempfile::Builder::new().prefix("gitdock-owned-fetch-").permissions(fs::Permissions::from_mode(0o700)).tempdir_in(root_parent()?).map_err(|_|stale())?;
                let mut fresh=Native::install(quarantine.path(),&exe,pin)?;fresh.no_external=true;
                fresh.init(Repo::Receiver,&receipt.format,&c)?;
                let bin=fresh.root.join("fetch-bin");create_private(&bin)?;
                let bytes=regular(&fresh.exe,MAX_EXE)?;if key(&bytes)!=pin{return Err(denied());}
                let mut child=fs::OpenOptions::new().create_new(true).write(true).mode(0o500).custom_flags(libc::O_NOFOLLOW).open(bin.join("git")).map_err(|_|stale())?;
                child.write_all(&bytes).and_then(|_|child.sync_all()).map_err(|_|stale())?;drop(child);
                let serving=Native{exe:n.exe.clone(),home:n.home.clone(),root:n.root.clone(),root_id:n.root_id,pin,no_external:true,fetch_bin:Some(bin)};
                if stable()?!=before||advertisement()?!=first{return Err(stale());}
                let want=format!("want {id} no-progress object-format={}\n",receipt.format);
                let mut request=format!("{:04x}",want.len()+4).into_bytes();request.extend(want.as_bytes());request.extend(b"00000009done\n");
                let served=serving.run(Repo::Receiver,&["upload-pack","--stateless-rpc","."],Some(&request),&c)?;
                let pack=served.strip_prefix(b"0008NAK\n").filter(|v|v.starts_with(b"PACK")&&v.len()<=MAX_PACK).ok_or_else(stale)?;
                if advertisement()?!=first||stable()?!=before{return Err(stale());}
                let index_result=line(fresh.run(Repo::Receiver,&["-c","pack.writeReverseIndex=false","index-pack","--stdin","--strict"],Some(pack),&c)?)?;
                let pack_oid=index_result.strip_prefix("pack\t").filter(|id|oid(id,&receipt.format)).ok_or_else(stale)?.to_owned();
                let pack_dir=fresh.path(Repo::Receiver).join("objects/pack");
                let pack_bytes=regular(&pack_dir.join(format!("pack-{pack_oid}.pack")),MAX_PACK)?;
                let index_bytes=regular(&pack_dir.join(format!("pack-{pack_oid}.idx")),MAX_PACK)?;
                if pack_bytes!=pack||index_bytes.is_empty(){return Err(stale());}
                let zero="0".repeat(id.len());fresh.run(Repo::Receiver,&["update-ref","--no-deref",REF,&id,&zero],None,&c)?;
                if fresh.read_ref(Repo::Receiver,&receipt.format,&c)?.as_deref()!=Some(id.as_str()){return Err(stale());}
                fresh.run(Repo::Receiver,&["fsck","--full","--strict"],None,&c)?;
                let commit=fresh.run(Repo::Receiver,&["cat-file","commit",&id],None,&c)?;
                let rows=fresh.run(Repo::Receiver,&["ls-tree","-r","-z","--full-tree",&id],None,&c)?;
                let commit=commit_snapshot(&commit,&rows,&receipt.format)?;
                if fresh.read_ref(Repo::Receiver,&receipt.format,&c)?.as_deref()!=Some(id.as_str()){return Err(stale());}
                Some(FetchSnapshot{pack_bytes:pack.len() as u64,commit,material:PackMaterial{oid:pack_oid,pack:pack_bytes,index:index_bytes}})
            }else{None};
            if advertisement()?!=first||stable()?!=before{return Err(stale());}
            let current=Enrollment::open(&root)?;
            if current.root_id!=e.root_id||current.registration!=e.registration||current.record.id!=e.record.id||current.record.digest!=e.record.digest||current.record.len!=e.record.len{return Err(stale());}
            check(&c)?;Ok((receipt.format,tip,fetched))
        }).await.map_err(|_|stale())?
    }
}
// Only native generated main/HEAD and the native unborn capability row
// are valid; no arbitrary remote-supplied ref names or capability text leave core.
fn parse_live_advertisement(raw:&[u8],format:&str)->Result<Option<String>>{
    if raw.len()>4096{return Err(stale());}
    let mut rest=raw;let mut lines=vec![];
    loop{
        if rest.len()<4{return Err(stale());}
        let len=usize::from_str_radix(std::str::from_utf8(&rest[..4]).map_err(|_|stale())?,16).map_err(|_|stale())?;
        if len==0{if rest.len()!=4{return Err(stale());}break;}
        if len<4||len>rest.len()||lines.len()>=2{return Err(stale());}
        let row=std::str::from_utf8(&rest[4..len]).map_err(|_|stale())?.strip_suffix('\n').ok_or_else(stale)?;lines.push(row);rest=&rest[len..];
    }
    let (head,caps)=lines.first().and_then(|s|s.split_once('\0')).ok_or_else(stale)?;
    let expected_format=format!("object-format={format}");
    if !caps.split_ascii_whitespace().any(|s|s==expected_format){return Err(stale());}
    let (id,name)=head.split_once(' ').ok_or_else(stale)?;
    if lines.len()==1 && name=="capabilities^{}"&&id.len()==if format=="sha256"{64}else{40}&&id.bytes().all(|b|b==b'0'){return Ok(None);}
    if lines.len()!=2||name!="HEAD"||!oid(id,format)||lines[1]!=format!("{id} {REF}")||!caps.split_ascii_whitespace().any(|s|s=="symref=HEAD:refs/heads/main"){return Err(stale());}
    Ok(Some(id.into()))
}
const UP_ENROLL:&[u8]=b"GITDOCK-OWNED-UPSTREAM-ENROLLMENT-V1\0";
const UP_RECEIPT:&[u8]=b"GITDOCK-OWNED-UPSTREAM-RECEIPT-V1\0";
#[derive(Clone)]
struct UpstreamReceipt{base:Key,other:Key,before:Key,after:Key,config_len:u64,candidate:String}
impl UpstreamReceipt{
    fn encode(&self)->Vec<u8>{
        let mut out=UP_RECEIPT.to_vec();for k in [self.base,self.other,self.before,self.after]{out.extend(k.0);}
        out.extend(self.config_len.to_be_bytes());out.extend(self.candidate.as_bytes());out
    }
    fn decode(bytes:&[u8],base:&Receipt)->Result<Self>{
        let data=bytes.strip_prefix(UP_RECEIPT).ok_or_else(stale)?;
        if data.len()!=136+base.candidate.len(){return Err(stale());}
        let read=|i:usize|data[i..i+32].try_into().map(Key).map_err(|_|stale());
        let config_len=u64::from_be_bytes(data[128..136].try_into().map_err(|_|stale())?);
        let candidate=std::str::from_utf8(&data[136..]).map_err(|_|stale())?.to_owned();
        let r=Self{base:read(0)?,other:read(32)?,before:read(64)?,after:read(96)?,config_len,candidate};
        if r.base!=base.plan()||r.candidate!=base.candidate||config_len==0||config_len>1024||r.encode()!=bytes{return Err(stale());}Ok(r)
    }
    fn plan(&self)->Key{domain(b"gitdock/owned-upstream-plan/v1",&self.encode())}
    fn record(&self)->RecordSpec{let data=self.encode();RecordSpec{kind:Kind::Receipt,id:self.plan(),len:data.len() as u64,digest:key(&data)}}
    fn backup(&self)->RecordSpec{RecordSpec{kind:Kind::Backup,id:self.plan(),len:self.config_len,digest:self.before}}
    fn confirmation(&self,base:&Receipt)->Confirmation{
        Confirmation{plan:self.plan(),dedup:domain(b"gitdock/owned-upstream-once/v1",&self.plan().0),fingerprint:key(&self.encode()),repository:base.source_id,
            intent:Intent::Branch,resources:vec![base.source_id,base.receiver_id]}
    }
    fn publish_enrollment(&self,root:&Path)->Result<()>{
        let spec=self.record();let mut data=UP_ENROLL.to_vec();for k in [self.base,spec.id,spec.digest]{data.extend(k.0);}
        data.extend(spec.len.to_be_bytes());let mut file=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(root.join("upstream-enrollment")).map_err(|_|stale())?;
        file.write_all(&data).and_then(|_|file.sync_all()).map_err(|_|stale())?;fs::File::open(root).and_then(|f|f.sync_all()).map_err(|_|stale())
    }
    fn enrollment(root:&Path,base:&Receipt,expected:&[u8])->Result<RecordSpec>{
        let path=root.join("upstream-enrollment");if fs::symlink_metadata(&path).map_err(|_|stale())?.mode()&0o777!=0o600{return Err(stale());}
        let data=regular(&path,512)?;let b=data.strip_prefix(UP_ENROLL).ok_or_else(stale)?;
        if b.len()!=104||b[..32]!=base.plan().0||b[32..64]!=*expected{return Err(stale());}
        let id=Key(b[32..64].try_into().map_err(|_|stale())?);let digest=Key(b[64..96].try_into().map_err(|_|stale())?);
        let len=u64::from_be_bytes(b[96..].try_into().map_err(|_|stale())?);if len==0||len>512{return Err(stale());}
        Ok(RecordSpec{kind:Kind::Receipt,id,digest,len})
    }
}
struct UpstreamDraft{receipt:UpstreamReceipt,challenge:[u8;32],generation:u64,task:Option<i64>}
const FETCH_PUB_MAGIC:&[u8]=b"GITDOCK-FETCH-PUBLICATION-V1\0";
const FETCH_PUB_ENROLL:&[u8]=b"GITDOCK-FETCH-PUBLICATION-ENROLLED-V1\0";
const FETCH_OLD_ABSENT:&[u8]=b"GITDOCK-TRACKING-BACKUP-V1\nrefs/remotes/owned/main\nexpected=absent\n";
#[derive(Clone)]
struct FetchPublicationReceipt{base:Key,source_other:Key,receiver:Key,candidate:String}
impl FetchPublicationReceipt{
    fn encode(&self)->Vec<u8>{
        let mut b=FETCH_PUB_MAGIC.to_vec();for k in [self.base,self.source_other,self.receiver]{b.extend(k.0);}b.extend(self.candidate.as_bytes());b
    }
    fn decode(b:&[u8],base:&Receipt)->Result<Self>{
        let raw=b.strip_prefix(FETCH_PUB_MAGIC).ok_or_else(stale)?;
        if raw.len()!=96+base.candidate.len(){return Err(stale());}
        let at=|i:usize|raw[i..i+32].try_into().map(Key).map_err(|_|stale());
        let r=Self{base:at(0)?,source_other:at(32)?,receiver:at(64)?,candidate:std::str::from_utf8(&raw[96..]).map_err(|_|stale())?.into()};
        if r.base!=base.plan()||r.candidate!=base.candidate||r.encode()!=b{return Err(stale());}Ok(r)
    }
    fn plan(&self)->Key{domain(b"gitdock/fetch-publication-plan/v1",&self.encode())}
    fn record(&self)->RecordSpec{let b=self.encode();RecordSpec{kind:Kind::Receipt,id:self.plan(),len:b.len() as u64,digest:key(&b)}}
    fn backup(&self)->RecordSpec{RecordSpec{kind:Kind::Backup,id:self.plan(),len:FETCH_OLD_ABSENT.len() as u64,digest:key(FETCH_OLD_ABSENT)}}
    fn confirmation(&self,base:&Receipt)->Confirmation{Confirmation{plan:self.plan(),dedup:domain(b"gitdock/fetch-publication-once/v1",&self.plan().0),fingerprint:key(&self.encode()),repository:base.source_id,intent:Intent::Branch,resources:vec![base.source_id,base.receiver_id]}}
    fn save(&self,root:&Path)->Result<()>{
        let spec=self.record();let mut b=FETCH_PUB_ENROLL.to_vec();for k in [spec.id,spec.digest]{b.extend(k.0);}b.extend(spec.len.to_be_bytes());
        let mut f=fs::OpenOptions::new().create_new(true).write(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(root.join("fetch-publication-enrollment")).map_err(|_|stale())?;
        f.write_all(&b).and_then(|_|f.sync_all()).map_err(|_|stale())?;fs::File::open(root).and_then(|f|f.sync_all()).map_err(|_|stale())
    }
    fn load(s:&Session,plan:&[u8],c:&Cancel)->Result<Self>{
        let path=s.root.join("fetch-publication-enrollment");if fs::symlink_metadata(&path).map_err(|_|stale())?.mode()&0o777!=0o600{return Err(stale());}
        let bytes=regular(&path,512)?;let b=bytes.strip_prefix(FETCH_PUB_ENROLL).ok_or_else(stale)?;
        if b.len()!=72||b[..32]!=*plan{return Err(stale());}
        let spec=RecordSpec{kind:Kind::Receipt,id:Key(b[..32].try_into().map_err(|_|stale())?),digest:Key(b[32..64].try_into().map_err(|_|stale())?),len:u64::from_be_bytes(b[64..].try_into().map_err(|_|stale())?)};
        if spec.len==0||spec.len>512{return Err(stale());}
        let store=s.store.as_ref().ok_or_else(stale)?;let mut raw=Vec::new();store.read(spec,||*c.borrow()).map_err(store_err)?.read_to_end(&mut raw).map_err(|_|stale())?;
        let receipt=Self::decode(&raw,&s.receipt)?;if receipt.plan()!=spec.id||receipt.record().digest!=spec.digest{return Err(stale());}
        let mut backup=Vec::new();store.read(receipt.backup(),||*c.borrow()).map_err(store_err)?.read_to_end(&mut backup).map_err(|_|stale())?;
        if backup!=FETCH_OLD_ABSENT{return Err(stale());}Ok(receipt)
    }
}
// All publication authority originates in exact generated source enrollment,
// not a normal Open or an IPC path. The selected ordinary path must equal it.
fn publication_session(exe:&Path,source:&str,workspace:&str,c:&Cancel)->Result<Session>{
    if !valid_id(workspace){return Err(invalid());}
    let root=root_parent()?.join(format!("{PREFIX}{workspace}"));
    if Path::new(source)!=root.join("source"){return Err(denied());}
    let e=Enrollment::open(&root)?;
    let mut s=Session::open_recovery(exe,&pb::OwnedRemoteRecheck{workspace_id:workspace.into(),plan_id:e.record.id.0.to_vec()},c)?;
    s.native.no_external=true;
    if dir_id(&s.native.path(Repo::Source))?!=s.receipt.source_id||!s.config_bytes()?.ends_with(&fetch_profile_config(&root)?){return Err(denied());}
    let base=s.ledger.as_ref().ok_or_else(stale)?.verify_identity(s.task.ok_or_else(stale)?,&s.receipt.confirmation()).map_err(ledger_err)?;
    if base.state!=State::Completed{return Err(stale());}Ok(s)
}
fn publication_scene(s:&Session,r:&FetchPublicationReceipt,c:&Cancel)->Result<Option<String>>{
    let source=s.native.path(Repo::Source);let receiver=s.native.path(Repo::Receiver);
    s.native.safe_layout(Repo::Source,c)?;s.native.safe_layout(Repo::Receiver,c)?;
    if dir_id(&source)?!=s.receipt.source_id||dir_id(&receiver)?!=s.receipt.receiver_id||dir_id(&receiver.join("objects"))?!=s.receipt.receiver_objects||
       dir_id(&receiver.join("refs/heads"))?!=s.receipt.receiver_heads||snapshot_mode(&source,3,c)?!=r.source_other||snapshot(&receiver,false,c)?!=r.receiver||
       snapshot(&receiver,true,c)?!=s.receipt.receiver_meta{return Err(stale());}
    if line(s.native.run(Repo::Source,&["rev-parse","--verify","HEAD^{commit}"],None,c)?)?!=r.candidate||
        s.native.read_ref(Repo::Receiver,&s.receipt.format,c)?.as_deref()!=Some(r.candidate.as_str()){return Err(stale());}
    let tip=s.tracking(c)?;
    if tip.as_ref().is_some_and(|v|v!=&r.candidate){return Err(stale());}
    // Existing closure in source is a hard gate: no objects are copied here.
    s.native.run(Repo::Source,&["fsck","--full","--strict"],None,c)?;
    if snapshot_mode(&source,3,c)?!=r.source_other||snapshot(&receiver,false,c)?!=r.receiver||s.tracking(c)?!=tip{return Err(stale());}
    Ok(tip)
}
fn publication_status(s:&Session,r:&FetchPublicationReceipt,qtree:String,t:Task,observed:Result<Option<String>>)->pb::LiveFetchPublication{
    let verified=observed.is_ok();let tip=observed.ok().flatten().unwrap_or_default();let completed=t.state==State::Completed&&verified&&tip==r.candidate;
    pb::LiveFetchPublication{tree_id:qtree,workspace_id:s.id.clone(),plan_id:r.plan().0.to_vec(),receipt_digest:r.record().digest.0.to_vec(),candidate_oid:r.candidate.clone(),tracking_ref:TRACKING.into(),
      absence_backed_up:true,task_id:t.id,sequence:t.sequence,observed_tracking_oid:tip,completed,unknown:!completed,other_source_bytes_unchanged:verified,receiver_unchanged:verified,..Default::default()}
}
pub(crate) async fn publication_prepare(exe:PathBuf,source:String,workspace:String,candidate:String,c:Cancel)->Result<pb::LiveFetchPublication>{
    tokio::task::spawn_blocking(move||{
        let s=publication_session(&exe,&source,&workspace,&c)?;
        if candidate!=s.receipt.candidate||s.tracking(&c)?.is_some()||s.observe(&c)?.as_deref()!=Some(candidate.as_str())||
            !matches!(fs::symlink_metadata(s.root.join("fetch-publication-enrollment")),Err(e) if e.kind()==std::io::ErrorKind::NotFound){return Err(stale());}
        let r=FetchPublicationReceipt{base:s.receipt.plan(),source_other:snapshot_mode(&s.native.path(Repo::Source),3,&c)?,receiver:snapshot(&s.native.path(Repo::Receiver),false,&c)?,candidate};
        if publication_scene(&s,&r,&c)?.is_some(){return Err(stale());}
        let store=s.store.as_ref().ok_or_else(stale)?;
        store.publish(r.backup(),Cursor::new(FETCH_OLD_ABSENT),||*c.borrow()).map_err(store_err)?;
        store.publish(r.record(),Cursor::new(r.encode()),||*c.borrow()).map_err(store_err)?;r.save(&s.root)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|denied())?;
        check(&c)?;
        Ok(pb::LiveFetchPublication{workspace_id:workspace,plan_id:r.plan().0.to_vec(),receipt_digest:r.record().digest.0.to_vec(),challenge:challenge.to_vec(),candidate_oid:r.candidate.clone(),tracking_ref:TRACKING.into(),absence_backed_up:true,plan_ready:true,..Default::default()})
    }).await.map_err(|_|stale())?
}
pub(crate) async fn publication_confirm(exe:PathBuf,source:String,q:pb::LiveFetchPublishConfirm,c:Cancel)->Result<pb::LiveFetchPublication>{
    tokio::task::spawn_blocking(move||{
        if !q.explicitly_confirmed{return Err(invalid());}
        let mut s=publication_session(&exe,&source,&q.workspace_id,&c)?;
        let r=FetchPublicationReceipt::load(&s,&q.plan_id,&c)?;
        if q.receipt_digest!=r.record().digest.0||publication_scene(&s,&r,&c)?.is_some(){return Err(stale());}
        let confirm=r.confirmation(&s.receipt);let ledger=s.ledger.as_mut().ok_or_else(stale)?;
        let submitted=ledger.submit(&confirm).map_err(ledger_err)?;
        let Some(ticket)=submitted.ticket else{return Ok(publication_status(&s,&r,q.tree_id,submitted.task,publication_scene(&s,&r,&c)));};
        let running=ledger.claim(ticket).map_err(ledger_err)?;
        let result=(||{check(&c)?;
            if publication_scene(&s,&r,&c)?.is_some(){return Err(stale());}
            let zero="0".repeat(r.candidate.len());
            s.native.run(Repo::Source,&["update-ref","--no-deref",TRACKING,&r.candidate,&zero],None,&c)?;
            publication_scene(&s,&r,&c)
        })();
        let success=result.as_ref().is_ok_and(|tip|tip.as_deref()==Some(r.candidate.as_str()));
        let observed=if result.is_ok(){result}else{publication_scene(&s,&r,&c)};
        let outcome=if success{Outcome::Completed(domain(b"gitdock/fetch-publication-observed/v1",&r.encode()))}else{Outcome::Unknown};
        let task=s.ledger.as_mut().ok_or_else(stale)?.record_outcome(running,outcome).map_err(ledger_err)?;
        Ok(publication_status(&s,&r,q.tree_id,task,observed))
    }).await.map_err(|_|stale())?
}
pub(crate) async fn publication_recheck(exe:PathBuf,source:String,q:pb::LiveFetchPublishRecheck,c:Cancel)->Result<pb::LiveFetchPublication>{
    tokio::task::spawn_blocking(move||{
        let mut s=publication_session(&exe,&source,&q.workspace_id,&c)?;let r=FetchPublicationReceipt::load(&s,&q.plan_id,&c)?;
        let ledger=s.ledger.as_ref().ok_or_else(stale)?;
        let t=ledger.lookup_plan(s.receipt.source_id,r.plan()).map_err(ledger_err)?.ok_or_else(stale)?;
        let task=ledger.verify_identity(t.id,&r.confirmation(&s.receipt)).map_err(ledger_err)?;
        let observed=publication_scene(&s,&r,&c);
        let task=if observed.as_ref().is_ok_and(|tip|tip.as_deref()==Some(r.candidate.as_str()))&&matches!(task.state,State::Unknown|State::Running|State::CancelRequested|State::Partial|State::Paused){
            s.ledger.as_mut().ok_or_else(stale)?.reconcile_after_verification(task,Outcome::Completed(domain(b"gitdock/fetch-publication-observed/v1",&r.encode()))).map_err(ledger_err)?
        }else{task};
        Ok(publication_status(&s,&r,q.tree_id,task,observed))
    }).await.map_err(|_|stale())?
}
// Separate ordinary selected ref capability: no generic Native::run write
// authority to the ordinary repository; only anchored native lock + no-replace.
include!("ordinary_tracking.inc.rs");
include!("controlled_import.inc.rs");
include!("ordinary_local_publish.inc.rs");
include!("ordinary_receiver_import.inc.rs");
struct ConfigurationLock{path:PathBuf,id:(u64,u64),published:bool}
impl Drop for ConfigurationLock{
    fn drop(&mut self){
        if !self.published&&fs::symlink_metadata(&self.path).is_ok_and(|m|m.is_file()&&owner_md(&m)&&m.nlink()==1&&(m.dev(),m.ino())==self.id){
            let _=fs::remove_file(&self.path);
        }
    }
}
fn config_cas(gitdir:&Path,before:&[u8],after:&[u8],c:&Cancel)->Result<()>{
    check(c)?;let git_id=dir_id(gitdir)?;let config=gitdir.join("config");let path=gitdir.join("config.lock");
    let old=fs::symlink_metadata(&config).map_err(|_|stale())?;
    if regular(&config,1024)?!=before{return Err(stale());}
    let mut file=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(&path)
        .map_err(|e|if e.kind()==std::io::ErrorKind::AlreadyExists{busy()}else{stale()})?;
    let md=file.metadata().map_err(|_|stale())?;
    if !md.is_file()||!owner_md(&md)||md.nlink()!=1{return Err(stale());}
    let mut lock=ConfigurationLock{path,id:(md.dev(),md.ino()),published:false};
    let current=||->Result<()>{
        let now=fs::symlink_metadata(&config).map_err(|_|stale())?;
        let own=fs::symlink_metadata(&lock.path).map_err(|_|stale())?;
        if dir_id(gitdir)?!=git_id||!own.is_file()||own.nlink()!=1||(own.dev(),own.ino())!=lock.id||(now.dev(),now.ino(),now.mode())!=(old.dev(),old.ino(),old.mode())||regular(&config,1024)?!=before{return Err(stale());}Ok(())
    };
    current()?;file.write_all(after).map_err(|_|stale())?;
    file.set_permissions(fs::Permissions::from_mode(old.mode()&0o777)).and_then(|_|file.sync_all()).map_err(|_|stale())?;
    check(c)?;current()?;
    fs::rename(&lock.path,&config).map_err(|_|stale())?;lock.published=true;
    fs::File::open(gitdir).and_then(|f|f.sync_all()).map_err(|_|stale())?;
    if regular(&config,2048)?!=after{return Err(stale());}Ok(())
}
#[derive(Default)]
struct UpstreamObservation{receiver:String,tracking:String,config_verified:bool,binding:bool,other_unchanged:bool}
pub struct Session{
    _temp:Option<tempfile::TempDir>,root:PathBuf,id:String,native:Native,receipt:Receipt,pack:Option<Vec<u8>>,challenge:[u8;32],generation:u64,last_request:u64,
    store:Option<Store>,registration:Key,ledger:Option<Ledger>,task:Option<i64>,upstream:Option<UpstreamDraft>,
}
impl Session{
    pub async fn prepare(exe:PathBuf,q:pb::OwnedRemotePrepare,generation:u64,cancel:Cancel)->Result<(pb::OwnedRemotePlan,Self)>{
        tokio::task::spawn_blocking(move||{
            if !q.explicitly_create_owned{return Err(invalid());}
            let pin=build_pin()?;
            let session=Self::prepare_sync(&exe,pin,&q.object_format,generation,&cancel,true,false)?;
            Ok((session.plan(),session))
        }).await.map_err(|_|stale())?
    }
    pub async fn prepare_profile(exe:PathBuf,q:pb::OwnedFetchProfile,generation:u64,cancel:Cancel)->Result<(pb::OwnedRemotePlan,Self)>{
        tokio::task::spawn_blocking(move||{
            if !q.explicitly_create_owned{return Err(invalid());}
            let pin=build_pin()?;let session=Self::prepare_sync(&exe,pin,&q.object_format,generation,&cancel,true,true)?;
            Ok((session.plan(),session))
        }).await.map_err(|_|stale())?
    }
    fn prepare_sync(exe:&Path,pin:Key,format:&str,generation:u64,c:&Cancel,persist:bool,fetch_profile:bool)->Result<Self>{
        if !matches!(format,"sha1"|"sha256")||generation==0{return Err(invalid());}
        check(c)?;
        let temp=tempfile::Builder::new().prefix(PREFIX).rand_bytes(16).permissions(fs::Permissions::from_mode(0o700)).tempdir_in(root_parent()?).map_err(|_|stale())?;
        let root=temp.path().to_owned();let id=root.file_name().and_then(|s|s.to_str()).and_then(|s|s.strip_prefix(PREFIX)).filter(|s|valid_id(s)).ok_or_else(stale)?.to_owned();
        let native=Native::install(&root,exe,pin)?;
        native.init(Repo::Source,format,c)?;native.init(Repo::Receiver,format,c)?;native.init(Repo::Independent,format,c)?;
        let source=native.path(Repo::Source);let receiver=native.path(Repo::Receiver);let independent=native.path(Repo::Independent);
        if fetch_profile{
            let old=regular(&source.join(".git/config"),1024)?;let mut new=old.clone();new.extend(fetch_profile_config(&root)?);
            config_cas(&source.join(".git"),&old,&new,c)?;
        }
        let body=b"generated transfer fixture\n";
        for(name,bytes)in [("draft.txt",body.as_slice()),("loose.txt",b"untracked remains local\n".as_slice())]{
            let mut file=fs::OpenOptions::new().create_new(true).write(true).mode(0o644).custom_flags(libc::O_NOFOLLOW).open(source.join(name)).map_err(|_|stale())?;
            file.write_all(bytes).and_then(|_|file.sync_all()).map_err(|_|stale())?;
        }
        fs::File::open(&source).and_then(|f|f.sync_all()).map_err(|_|stale())?;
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
        let store=Store::create(&root,&[&source,&receiver,&independent]).map_err(store_err)?;
        store.publish(receipt.record(),Cursor::new(receipt.encode()),||*c.borrow()).map_err(store_err)?;let registration=store.registration();
        let ledger=Ledger::create_private(&root.join("tasks.sqlite")).map_err(ledger_err)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|denied())?;
        Enrollment{root_id:native.root_id,registration,record:receipt.record()}.save(&root)?;
        check(c)?;
        let keep=if persist{let kept=temp.into_path();if kept!=root{return Err(stale());}None}else{Some(temp)};
        Ok(Self{_temp:keep,root,id,native,receipt,pack:Some(pack),challenge,generation,last_request:0,store:Some(store),registration,ledger:Some(ledger),task:None,upstream:None})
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
            challenge:self.challenge.to_vec(),candidate_oid:self.receipt.candidate.clone(),pack_bytes:self.receipt.pack_len,independent_receiver_verified:true,object_format:self.receipt.format.clone(),workspace_id:self.id.clone()}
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
            observed_remote_oid:observed,verified_source_unchanged:verified,completed,unknown:!completed,upstream_configured:false,remote_read_verified:verified,workspace_id:self.id.clone(),sequence:t.sequence}
    }
    pub async fn confirm(self,q:pb::OwnedRemoteConfirm,generation:u64,cancel:Cancel)->(Result<pb::OwnedRemoteStatus>,Self){
        tokio::task::spawn_blocking(move||{let mut s=self;let result=if generation!=s.generation{Err(invalid())}else{s.confirm_sync(q,&cancel,false)};(result,s)}).await.expect("owned remote worker stopped; no replay")
    }
    fn confirm_sync(&mut self,q:pb::OwnedRemoteConfirm,c:&Cancel,lose_receipt:bool)->Result<pb::OwnedRemoteStatus>{
        if !q.explicitly_confirmed||q.workspace_id!=self.id||q.plan_id!=self.receipt.plan().0||q.receipt_digest!=self.receipt.record().digest.0||q.challenge!=self.challenge{return Err(invalid());}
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
    pub async fn recheck(self,q:pb::OwnedRemoteRecheck,generation:u64,cancel:Cancel)->(Result<pb::OwnedRemoteStatus>,Self){
        tokio::task::spawn_blocking(move||{let mut s=self;let result=if generation==0{Err(invalid())}else{s.recheck_sync(q,&cancel)};(result,s)}).await.expect("owned remote worker stopped; no replay")
    }
    fn recheck_sync(&mut self,q:pb::OwnedRemoteRecheck,c:&Cancel)->Result<pb::OwnedRemoteStatus>{
        if q.workspace_id!=self.id||q.plan_id!=self.receipt.plan().0{return Err(invalid());}
        self.verify_receipt(c)?;
        let id=self.task.ok_or_else(stale)?;let task=self.ledger.as_ref().ok_or_else(stale)?.get(id).map_err(ledger_err)?;
        let observed=self.observe(c);
        let task=match &observed{Ok(Some(value)) if value==&self.receipt.candidate&&matches!(task.state,State::Unknown|State::Running|State::CancelRequested|State::Partial|State::Paused)=>{
            let evidence=self.evidence(value);self.ledger.as_mut().ok_or_else(stale)?.reconcile_after_verification(task,Outcome::Completed(evidence)).map_err(ledger_err)?
        },_=>task};
        Ok(self.status(task,observed))
    }
    pub async fn result_query(self,q:pb::OwnedRemoteResultQuery,c:Cancel)->(Result<pb::OwnedRemoteResultObservation>,Self){
        tokio::task::spawn_blocking(move||{let result=self.result_query_sync(q,&c);(result,self)}).await.expect("owned remote read worker stopped")
    }
    pub async fn result_query_recover(exe:PathBuf,q:pb::OwnedRemoteResultQuery,c:Cancel)->Result<pb::OwnedRemoteResultObservation>{
        tokio::task::spawn_blocking(move||{
            if !q.explicitly_read{return Err(invalid());}
            let base=pb::OwnedRemoteRecheck{workspace_id:q.workspace_id.clone(),plan_id:q.plan_id.clone()};
            Self::open_recovery(&exe,&base,&c)?.result_query_sync(q,&c)
        }).await.map_err(|_|stale())?
    }
    fn result_query_sync(&self,q:pb::OwnedRemoteResultQuery,c:&Cancel)->Result<pb::OwnedRemoteResultObservation>{
        if !q.explicitly_read||q.workspace_id!=self.id||q.plan_id!=self.receipt.plan().0{return Err(invalid());}
        self.verify_receipt(c)?;
        let task=self.ledger.as_ref().ok_or_else(stale)?.verify_identity(self.task.ok_or_else(stale)?,&self.receipt.confirmation()).map_err(ledger_err)?;
        // Deliberately no task claim, outcome update or reconciliation. A
        // separate existing task recheck may use fresh evidence for GD227.
        let observe=||->Result<Option<String>>{
            let n=Native{exe:self.native.exe.clone(),home:self.native.home.clone(),root:self.native.root.clone(),root_id:self.native.root_id,pin:self.native.pin,no_external:true,fetch_bin:None};
            let receiver=n.path(Repo::Receiver);
            let stable=||->Result<Key>{
                n.attest()?;n.safe_layout(Repo::Receiver,c)?;
                for p in ["objects/pack/multi-pack-index","objects/info/commit-graph","objects/info/commit-graphs"]{
                    if !matches!(fs::symlink_metadata(receiver.join(p)),Err(e) if e.kind()==std::io::ErrorKind::NotFound){return Err(stale());}
                }
                if dir_id(&receiver)?!=self.receipt.receiver_id||dir_id(&receiver.join("objects"))?!=self.receipt.receiver_objects||
                    dir_id(&receiver.join("refs/heads"))?!=self.receipt.receiver_heads||snapshot(&receiver,true,c)?!=self.receipt.receiver_meta{return Err(stale());}
                snapshot(&receiver,false,c)
            };
            let before=stable()?;
            let tip=n.ls_remote_main(&self.receipt.format,c)?;
            // Independently verify server advertisement, actual ref and object
            // integrity rather than a cached source tracking ref.
            let ad=n.run(Repo::Receiver,&["upload-pack","--stateless-rpc","--advertise-refs","."],None,c)?;
            if parse_live_advertisement(&ad,&self.receipt.format)?!=tip||n.read_ref(Repo::Receiver,&self.receipt.format,c)?!=tip{return Err(stale());}
            if tip.is_some(){n.run(Repo::Receiver,&["fsck","--full","--strict"],None,c)?;}
            if n.ls_remote_main(&self.receipt.format,c)?!=tip||n.run(Repo::Receiver,&["upload-pack","--stateless-rpc","--advertise-refs","."],None,c)?!=ad||stable()?!=before{return Err(stale());}
            let enrollment=Enrollment::open(&self.root)?;
            let registered=self.receipt.record();
            if enrollment.root_id!=n.root_id||enrollment.registration!=self.registration||enrollment.record.id!=registered.id||
                enrollment.record.digest!=registered.digest||enrollment.record.len!=registered.len||enrollment.record.kind!=registered.kind{return Err(stale());}
            check(c)?;Ok(tip)
        };
        let observed=observe();
        check(c)?;
        let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|_|stale())?.as_millis();
        let queried_unix_ms=i64::try_from(now).map_err(|_|stale())?;
        let (state,observed_oid,verified)=match observed{
            Ok(Some(id)) if id==self.receipt.candidate=>(pb::OwnedRemoteResultState::Match,id,true),
            Ok(Some(id))=>(pb::OwnedRemoteResultState::Changed,id,true),
            Ok(None)=>(pb::OwnedRemoteResultState::Absent,String::new(),true),
            Err(_)=>(pb::OwnedRemoteResultState::Unknown,String::new(),false),
        };
        Ok(pb::OwnedRemoteResultObservation{plan_id:self.receipt.plan().0.to_vec(),workspace_id:self.id.clone(),task_id:task.id,sequence:task.sequence,
            object_format:self.receipt.format.clone(),target_ref:REF.into(),expected_oid:self.receipt.candidate.clone(),observed_oid,state:state as i32,queried_unix_ms,
            native_read_verified:verified,network_used:false,remote_write_performed:false,replay_performed:false})
    }
    pub async fn protected_review(self,q:pb::OwnedProtectedReviewQuery,c:Cancel)->(Result<pb::OwnedProtectedReviewObservation>,Self){
        tokio::task::spawn_blocking(move||{let result=self.protected_review_sync(q,&c);(result,self)}).await.expect("owned policy read worker stopped")
    }
    pub async fn protected_review_recover(exe:PathBuf,q:pb::OwnedProtectedReviewQuery,c:Cancel)->Result<pb::OwnedProtectedReviewObservation>{
        tokio::task::spawn_blocking(move||{
            if !q.explicitly_review_private_policy{return Err(invalid());}
            let base=pb::OwnedRemoteRecheck{workspace_id:q.workspace_id.clone(),plan_id:q.plan_id.clone()};
            Self::open_recovery(&exe,&base,&c)?.protected_review_sync(q,&c)
        }).await.map_err(|_|stale())?
    }
    fn protected_review_sync(&self,q:pb::OwnedProtectedReviewQuery,c:&Cancel)->Result<pb::OwnedProtectedReviewObservation>{
        if !q.explicitly_review_private_policy||q.workspace_id!=self.id||q.plan_id!=self.receipt.plan().0||!oid(&q.reviewed_remote_oid,&self.receipt.format){return Err(invalid());}
        let live_query=pb::OwnedRemoteResultQuery{workspace_id:q.workspace_id.clone(),plan_id:q.plan_id.clone(),explicitly_read:true};
        let live=self.result_query_sync(live_query.clone(),c)?;
        if live.state!=pb::OwnedRemoteResultState::Changed as i32||!live.native_read_verified||live.observed_oid!=q.reviewed_remote_oid{return Err(stale());}
        // Original source remains the exact generated plan source. Any changed
        // source or missing candidate closure is not a policy rehearsal permit.
        self.check_scene(c)?;
        let source=self.native.path(Repo::Source);let receiver=self.native.path(Repo::Receiver);
        let source_seal=snapshot(&source,false,c)?;let receiver_seal=snapshot(&receiver,false,c)?;
        let db_path=self.root.join("tasks.sqlite");let db_seal=key(&regular(&db_path,16*1024*1024)?);
        let n=Native{exe:self.native.exe.clone(),home:self.native.home.clone(),root:self.native.root.clone(),root_id:self.native.root_id,pin:self.native.pin,no_external:true,fetch_bin:None};
        let format=self.receipt.format.as_str();let candidate=self.receipt.candidate.as_str();let remote=live.observed_oid.as_str();
        if line(n.run(Repo::Source,&["rev-parse","--verify",REF],None,c)?)?!=candidate||n.read_ref(Repo::Receiver,format,c)?.as_deref()!=Some(remote){return Err(stale());}
        let source_pack=n.run(Repo::Source,&["pack-objects","--stdout","--revs"],Some(format!("{candidate}\n").as_bytes()),c)?;
        let remote_pack=n.run(Repo::Receiver,&["pack-objects","--stdout","--revs"],Some(format!("{remote}\n").as_bytes()),c)?;
        for pack in [&source_pack,&remote_pack]{if !pack.starts_with(b"PACK")||pack.len()>MAX_PACK-512{return Err(stale());}}
        if snapshot(&source,false,c)?!=source_seal||snapshot(&receiver,false,c)?!=receiver_seal{return Err(stale());}
        let tmp=tempfile::Builder::new().prefix("gitdock-owned-policy-review-").permissions(fs::Permissions::from_mode(0o700)).tempdir_in(root_parent()?).map_err(|_|stale())?;
        let mut fresh=Native::install(tmp.path(),&n.exe,n.pin)?;fresh.no_external=true;
        fresh.init(Repo::Independent,format,c)?;fresh.init(Repo::Receiver,format,c)?;
        for pack in [&source_pack,&remote_pack]{fresh.run(Repo::Independent,&["-c","pack.writeReverseIndex=false","index-pack","--stdin","--strict"],Some(pack),c)?;}
        let zero="0".repeat(candidate.len());
        fresh.run(Repo::Independent,&["update-ref","--no-deref",REF,candidate,&zero],None,c)?;
        fresh.run(Repo::Independent,&["fsck","--full","--strict"],None,c)?;
        for id in [candidate,remote]{if fresh.run(Repo::Independent,&["cat-file","-t",id],None,c)?!=b"commit\n"{return Err(stale());}}
        let range=format!("{remote}...{candidate}");
        let counts=line(fresh.run(Repo::Independent,&["rev-list","--left-right","--count",&range,"--"],None,c)?)?;
        let (left,right)=counts.split_once('\t').ok_or_else(stale)?;
        let left=left.parse::<u32>().map_err(|_|stale())?;let right=right.parse::<u32>().map_err(|_|stale())?;
        if left==0||left>100000||right>100000{return Err(failure(pb::ErrorCode::Unsupported,"实际目标尖端是候选的祖先或超出复核预算；没有非快进拒绝证据"));}
        // Fresh receiver gets actual observed remote closure, never the
        // enrolled target. Actual native receive-pack applies only the
        // generated deny-non-fast-forward policy in this disposable copy.
        fresh.run(Repo::Receiver,&["-c","pack.writeReverseIndex=false","index-pack","--stdin","--strict"],Some(&remote_pack),c)?;
        fresh.run(Repo::Receiver,&["update-ref","--no-deref",REF,remote,&zero],None,c)?;
        if fresh.read_ref(Repo::Receiver,format,c)?.as_deref()!=Some(remote){return Err(stale());}
        fresh.run(Repo::Receiver,&["fsck","--full","--strict"],None,c)?;
        let bin=fresh.root.join("policy-bin");create_private(&bin)?;
        let bytes=regular(&fresh.exe,MAX_EXE)?;if key(&bytes)!=fresh.pin{return Err(denied());}
        let mut child=fs::OpenOptions::new().create_new(true).write(true).mode(0o500).custom_flags(libc::O_NOFOLLOW).open(bin.join("git")).map_err(|_|stale())?;
        child.write_all(&bytes).and_then(|_|child.sync_all()).map_err(|_|stale())?;drop(child);
        // This is only the private generated receiver's fixed policy child;
        // its pinned PATH is independently attested by Native::run.
        fresh.no_external=false;
        let rejected=receive(&fresh,format,remote,candidate,&source_pack,c)?;
        fresh.no_external=true;
        if rejected!=vec!["unpack ok\n".to_owned(),format!("ng {REF} non-fast-forward\n")]{return Err(stale());}
        if fresh.read_ref(Repo::Receiver,format,c)?.as_deref()!=Some(remote){return Err(stale());}
        fresh.run(Repo::Receiver,&["fsck","--full","--strict"],None,c)?;
        let preview="refs/heads/gitdock-review";
        if fresh.read_ref(Repo::Receiver,format,c)?.as_deref()!=Some(remote)||
            !matches!(fs::symlink_metadata(receiver.join(preview)),Err(e) if e.kind()==std::io::ErrorKind::NotFound){return Err(stale());}
        let final_live=self.result_query_sync(live_query,c)?;
        self.check_scene(c)?;
        if final_live.state!=pb::OwnedRemoteResultState::Changed as i32||final_live.observed_oid!=remote||
            final_live.task_id!=live.task_id||final_live.sequence!=live.sequence||snapshot(&source,false,c)?!=source_seal||
            snapshot(&receiver,false,c)?!=receiver_seal||key(&regular(&db_path,16*1024*1024)?)!=db_seal{return Err(stale());}
        check(c)?;
        Ok(pb::OwnedProtectedReviewObservation{plan_id:self.receipt.plan().0.to_vec(),workspace_id:self.id.clone(),task_id:live.task_id,sequence:live.sequence,
            object_format:format.into(),target_ref:REF.into(),expected_oid:candidate.into(),observed_remote_oid:remote.into(),remote_only_commits:left,candidate_only_commits:right,
            actual_non_fast_forward_verified:true,generated_policy_rejected:true,sanitized_rejection:"non-fast-forward".into(),new_branch_preview:preview.into(),new_branch_absent_verified:true,
            enrolled_source_unchanged:true,enrolled_receiver_unchanged:true,task_unchanged:true,external_policy_verified:false,remote_write_performed:false,network_used:false})
    }
    pub async fn recover(exe:PathBuf,q:pb::OwnedRemoteRecheck,cancel:Cancel)->Result<pb::OwnedRemoteStatus>{
        tokio::task::spawn_blocking(move||Self::recover_sync(&exe,q,&cancel)).await.map_err(|_|stale())?
    }
    fn recover_sync(exe:&Path,q:pb::OwnedRemoteRecheck,c:&Cancel)->Result<pb::OwnedRemoteStatus>{
        let mut session=Self::open_recovery(exe,&q,c)?;session.recheck_sync(q,c)
    }
    fn open_recovery(exe:&Path,q:&pb::OwnedRemoteRecheck,c:&Cancel)->Result<Self>{
        Self::open_recovery_with_excluded(exe,q,c,None)
    }
    fn open_recovery_with_excluded(exe:&Path,q:&pb::OwnedRemoteRecheck,c:&Cancel,ordinary:Option<&Path>)->Result<Self>{
        let pin=build_pin()?;if digest_executable(exe)?!=pin{return Err(denied());}
        if !valid_id(&q.workspace_id)||q.plan_id.len()!=32{return Err(invalid());}
        let root=root_parent()?.join(format!("{PREFIX}{}",q.workspace_id));
        let enrollment=Enrollment::open(&root)?;
        if q.plan_id!=enrollment.record.id.0{return Err(stale());}
        let native=Native{exe:root.join("pinned-git"),home:root.join("home"),root:root.clone(),root_id:enrollment.root_id,pin,no_external:false,fetch_bin:None};
        native.attest()?;
        let source=native.path(Repo::Source);let receiver=native.path(Repo::Receiver);let independent=native.path(Repo::Independent);
        for p in [&source,&receiver,&independent]{private(p)?;}
        // Exclusive durable Store open plus Linux parent-death isolation and
        // absent Git lock files fence old executors; no task/ticket creation.
        let mut excluded=vec![source.as_path(),receiver.as_path(),independent.as_path()];if let Some(p)=ordinary{excluded.push(p);}
        let store=Store::open(&root,&excluded,enrollment.registration).map_err(store_err)?;
        let mut bytes=Vec::new();store.read(enrollment.record,||*c.borrow()).map_err(store_err)?.read_to_end(&mut bytes).map_err(|_|stale())?;
        let receipt=Receipt::decode(&bytes)?;let spec=receipt.record();
        if spec.id!=enrollment.record.id||spec.len!=enrollment.record.len||spec.digest!=enrollment.record.digest{return Err(stale());}
        let ledger=Ledger::open_private(&root.join("tasks.sqlite")).map_err(ledger_err)?;
        let task=ledger.lookup_plan(receipt.source_id,receipt.plan()).map_err(ledger_err)?.ok_or_else(stale)?;
        ledger.verify_identity(task.id,&receipt.confirmation()).map_err(ledger_err)?;
        Ok(Self{_temp:None,root,id:q.workspace_id.clone(),native,receipt,pack:None,challenge:[0;32],generation:0,last_request:0,store:Some(store),registration:enrollment.registration,ledger:Some(ledger),task:Some(task.id),upstream:None})
    }
    fn config_bytes(&self)->Result<Vec<u8>>{regular(&self.native.path(Repo::Source).join(".git/config"),2048)}
    fn tracking(&self,c:&Cancel)->Result<Option<String>>{
        check(c)?;let path=self.native.path(Repo::Source).join(".git").join(TRACKING);
        match fs::symlink_metadata(&path){Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(None),Err(_)=>Err(stale()),Ok(_)=>{
            let value=line(regular(&path,256)?)?;if !oid(&value,&self.receipt.format){return Err(stale());}Ok(Some(value))
        }}
    }
    fn upstream_material(&self,r:&UpstreamReceipt,c:&Cancel)->Result<(Vec<u8>,Vec<u8>)>{
        check(c)?;let store=self.store.as_ref().ok_or_else(stale)?;
        let mut receipt=Vec::new();store.read(r.record(),||*c.borrow()).map_err(store_err)?.read_to_end(&mut receipt).map_err(|_|stale())?;
        if receipt!=r.encode()||UpstreamReceipt::decode(&receipt,&self.receipt)?.plan()!=r.plan(){return Err(stale());}
        let mut before=Vec::new();store.read(r.backup(),||*c.borrow()).map_err(store_err)?.read_to_end(&mut before).map_err(|_|stale())?;
        let mut after=before.clone();after.extend(UPSTREAM_SUFFIX);
        if before.len() as u64!=r.config_len||key(&before)!=r.before||key(&after)!=r.after||before.ends_with(UPSTREAM_SUFFIX){return Err(stale());}Ok((before,after))
    }
    fn upstream_scene(&self,r:&UpstreamReceipt,c:&Cancel)->Result<UpstreamObservation>{
        self.native.attest()?;let source=self.native.path(Repo::Source);let receiver=self.native.path(Repo::Receiver);
        if dir_id(&source)?!=self.receipt.source_id||dir_id(&receiver)?!=self.receipt.receiver_id||
            dir_id(&receiver.join("objects"))?!=self.receipt.receiver_objects||dir_id(&receiver.join("refs/heads"))?!=self.receipt.receiver_heads||
            source_unaffected(&source,c)?!=r.other||snapshot(&receiver,true,c)?!=self.receipt.receiver_meta{return Err(stale());}
        // Full structural/no-link validation, including the excluded subtree.
        self.native.safe_layout(Repo::Source,c)?;self.native.safe_layout(Repo::Receiver,c)?;
        let receiver_oid=self.native.read_ref(Repo::Receiver,&self.receipt.format,c)?.unwrap_or_default();
        let tracking=self.tracking(c)?.unwrap_or_default();
        let (before,after)=self.upstream_material(r,c)?;
        let config=self.config_bytes()?;
        if config!=before&&config!=after{return Err(stale());}
        let config_verified=config==after;
        let mut observation=UpstreamObservation{receiver:receiver_oid,tracking,config_verified,binding:false,other_unchanged:true};
        if observation.config_verified&&observation.tracking==r.candidate&&observation.receiver==r.candidate{
            // Independent actual interpretation by Git, never by assuming the
            // planned config text or local tracking tip proves the upstream.
            let a=self.native.run(Repo::Source,&["rev-parse","--symbolic-full-name","@{u}"],None,c)?;
            let b=line(self.native.run(Repo::Source,&["rev-parse","--verify","@{u}"],None,c)?)?;
            let counts=self.native.run(Repo::Source,&["rev-list","--left-right","--count","HEAD...@{u}","--"],None,c)?;
            self.native.run(Repo::Receiver,&["fsck","--full","--strict"],None,c)?;
            if a==format!("{TRACKING}\n").as_bytes()&&b==r.candidate&&counts==b"0\t0\n"{
                observation.binding=true;
            }
        }
        if source_unaffected(&source,c)?!=r.other||snapshot(&receiver,true,c)?!=self.receipt.receiver_meta||
            self.config_bytes()?!=config||self.tracking(c)?.unwrap_or_default()!=observation.tracking||
            self.native.read_ref(Repo::Receiver,&self.receipt.format,c)?.unwrap_or_default()!=observation.receiver{return Err(stale());}
        Ok(observation)
    }
    pub async fn upstream_prepare(self,q:pb::OwnedUpstreamPrepare,generation:u64,cancel:Cancel)->(Result<pb::OwnedUpstreamPlan>,Self){
        tokio::task::spawn_blocking(move||{let mut s=self;let result=s.upstream_prepare_sync(q,generation,&cancel);(result,s)}).await.expect("owned upstream worker stopped; no replay")
    }
    pub async fn upstream_prepare_recover(exe:PathBuf,q:pb::OwnedUpstreamPrepare,generation:u64,cancel:Cancel)->Result<(pb::OwnedUpstreamPlan,Self)>{
        tokio::task::spawn_blocking(move||{
            let base=pb::OwnedRemoteRecheck{workspace_id:q.workspace_id.clone(),plan_id:q.remote_plan_id.clone()};
            let mut s=Self::open_recovery(&exe,&base,&cancel)?;
            let plan=s.upstream_prepare_sync(q,generation,&cancel)?;Ok((plan,s))
        }).await.map_err(|_|stale())?
    }
    fn upstream_prepare_sync(&mut self,q:pb::OwnedUpstreamPrepare,generation:u64,c:&Cancel)->Result<pb::OwnedUpstreamPlan>{
        if !q.explicitly_review||generation==0||q.workspace_id!=self.id||q.remote_plan_id!=self.receipt.plan().0{return Err(invalid());}
        if self.upstream.is_some()||!matches!(fs::symlink_metadata(self.root.join("upstream-enrollment")),Err(e) if e.kind()==std::io::ErrorKind::NotFound){return Err(stale());}
        self.verify_receipt(c)?;
        let task=self.ledger.as_ref().ok_or_else(stale)?.verify_identity(self.task.ok_or_else(stale)?,&self.receipt.confirmation()).map_err(ledger_err)?;
        if task.state!=State::Completed||self.observe(c)?.as_deref()!=Some(self.receipt.candidate.as_str())||self.tracking(c)?.is_some(){return Err(stale());}
        let config=self.config_bytes()?;if config.ends_with(UPSTREAM_SUFFIX)||config.ends_with(&fetch_profile_config(&self.root)?)||config.len()>1024{return Err(stale());}
        let mut after=config.clone();after.extend(UPSTREAM_SUFFIX);
        let receipt=UpstreamReceipt{base:self.receipt.plan(),other:source_unaffected(&self.native.path(Repo::Source),c)?,before:key(&config),after:key(&after),config_len:config.len() as u64,candidate:self.receipt.candidate.clone()};
        let store=self.store.as_ref().ok_or_else(stale)?;
        store.publish(receipt.backup(),Cursor::new(config),||*c.borrow()).map_err(store_err)?;
        store.publish(receipt.record(),Cursor::new(receipt.encode()),||*c.borrow()).map_err(store_err)?;
        receipt.publish_enrollment(&self.root)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|denied())?;
        check(c)?;
        let plan=pb::OwnedUpstreamPlan{workspace_id:self.id.clone(),remote_plan_id:receipt.base.0.to_vec(),plan_id:receipt.plan().0.to_vec(),
            receipt_digest:receipt.record().digest.0.to_vec(),challenge:challenge.to_vec(),candidate_oid:receipt.candidate.clone(),tracking_ref:TRACKING.into(),exact_old_config_backed_up:true};
        self.upstream=Some(UpstreamDraft{receipt,challenge,generation,task:None});Ok(plan)
    }
    fn upstream_status(&self,r:&UpstreamReceipt,task:Task,obs:Result<UpstreamObservation>)->pb::OwnedUpstreamStatus{
        let obs=obs.unwrap_or_default();let complete=task.state==State::Completed&&obs.binding;
        pb::OwnedUpstreamStatus{workspace_id:self.id.clone(),remote_plan_id:r.base.0.to_vec(),plan_id:r.plan().0.to_vec(),task_id:task.id,sequence:task.sequence,
            candidate_oid:r.candidate.clone(),observed_receiver_oid:obs.receiver,observed_tracking_oid:obs.tracking,config_verified:obs.config_verified,binding_verified:obs.binding,
            completed:complete,unknown:!complete,source_other_bytes_unchanged:obs.other_unchanged,counts_verified:obs.binding,ahead:0,behind:0}
    }
    fn upstream_evidence(r:&UpstreamReceipt)->Key{domain(b"gitdock/owned-upstream-observed/v1",&r.encode())}
    pub async fn upstream_confirm(self,q:pb::OwnedUpstreamConfirm,generation:u64,cancel:Cancel)->(Result<pb::OwnedUpstreamStatus>,Self){
        tokio::task::spawn_blocking(move||{let mut s=self;let result=s.upstream_confirm_sync(q,generation,&cancel);(result,s)}).await.expect("owned upstream worker stopped; no replay")
    }
    fn upstream_confirm_sync(&mut self,q:pb::OwnedUpstreamConfirm,generation:u64,c:&Cancel)->Result<pb::OwnedUpstreamStatus>{
        let draft=self.upstream.as_ref().ok_or_else(stale)?;
        if !q.explicitly_confirmed||generation!=draft.generation||q.workspace_id!=self.id||q.remote_plan_id!=draft.receipt.base.0||q.plan_id!=draft.receipt.plan().0||
            q.receipt_digest!=draft.receipt.record().digest.0||q.challenge!=draft.challenge{return Err(invalid());}
        let r=draft.receipt.clone();
        let (before,after)=self.upstream_material(&r,c)?;
        if let Some(id)=draft.task{
            let task=self.ledger.as_ref().ok_or_else(stale)?.verify_identity(id,&r.confirmation(&self.receipt)).map_err(ledger_err)?;
            return Ok(self.upstream_status(&r,task,self.upstream_scene(&r,c)));
        }
        let base=self.ledger.as_ref().ok_or_else(stale)?.verify_identity(self.task.ok_or_else(stale)?,&self.receipt.confirmation()).map_err(ledger_err)?;
        if base.state!=State::Completed||self.observe(c)?.as_deref()!=Some(r.candidate.as_str())||self.tracking(c)?.is_some()||self.config_bytes()?!=before{return Err(stale());}
        let ledger=self.ledger.as_mut().ok_or_else(stale)?;let submitted=ledger.submit(&r.confirmation(&self.receipt)).map_err(ledger_err)?;
        self.upstream.as_mut().ok_or_else(stale)?.task=Some(submitted.task.id);
        let Some(ticket)=submitted.ticket else{return Ok(self.upstream_status(&r,submitted.task,self.upstream_scene(&r,c)));};
        let running=ledger.claim(ticket).map_err(ledger_err)?;
        let execute=(||{
            check(c)?;
            let zero="0".repeat(r.candidate.len());
            // First bind only the fixed local tracking ref. If later local
            // config CAS cannot complete, retain the partial observation and
            // never replay or roll back a possibly changed ref.
            self.native.run(Repo::Source,&["update-ref","--no-deref",TRACKING,&r.candidate,&zero],None,c)?;
            let partial=self.upstream_scene(&r,c)?;
            if partial.receiver!=r.candidate||partial.tracking!=r.candidate||partial.config_verified{return Err(stale());}
            config_cas(&self.native.path(Repo::Source).join(".git"),&before,&after,c)?;
            self.upstream_scene(&r,c)
        })();
        let (observed,finished)=match execute{Ok(v)=>(Ok(v),true),Err(_)=>(self.upstream_scene(&r,c),false)};
        let outcome=if finished&&observed.as_ref().is_ok_and(|v|v.binding){Outcome::Completed(Self::upstream_evidence(&r))}else{Outcome::Unknown};
        let task=self.ledger.as_mut().ok_or_else(stale)?.record_outcome(running,outcome).map_err(ledger_err)?;
        Ok(self.upstream_status(&r,task,observed))
    }
    fn load_upstream(&mut self,q:&pb::OwnedUpstreamRecheck,c:&Cancel)->Result<()>{
        if q.workspace_id!=self.id||q.remote_plan_id!=self.receipt.plan().0||q.plan_id.len()!=32{return Err(invalid());}
        if self.upstream.is_some(){return Ok(());}
        let spec=UpstreamReceipt::enrollment(&self.root,&self.receipt,&q.plan_id)?;
        let mut bytes=Vec::new();self.store.as_ref().ok_or_else(stale)?.read(spec,||*c.borrow()).map_err(store_err)?.read_to_end(&mut bytes).map_err(|_|stale())?;
        let receipt=UpstreamReceipt::decode(&bytes,&self.receipt)?;let found=receipt.record();
        if found.id!=spec.id||found.digest!=spec.digest||found.len!=spec.len{return Err(stale());}
        let ledger=self.ledger.as_ref().ok_or_else(stale)?;
        let task=ledger.lookup_plan(self.receipt.source_id,receipt.plan()).map_err(ledger_err)?.ok_or_else(stale)?;
        ledger.verify_identity(task.id,&receipt.confirmation(&self.receipt)).map_err(ledger_err)?;
        self.upstream=Some(UpstreamDraft{receipt,challenge:[0;32],generation:0,task:Some(task.id)});
        Ok(())
    }
    pub async fn upstream_recheck(self,q:pb::OwnedUpstreamRecheck,cancel:Cancel)->(Result<pb::OwnedUpstreamStatus>,Self){
        tokio::task::spawn_blocking(move||{let mut s=self;let result=s.upstream_recheck_sync(q,&cancel);(result,s)}).await.expect("owned upstream worker stopped; no replay")
    }
    fn upstream_recheck_sync(&mut self,q:pb::OwnedUpstreamRecheck,c:&Cancel)->Result<pb::OwnedUpstreamStatus>{
        self.load_upstream(&q,c)?;
        let d=self.upstream.as_ref().ok_or_else(stale)?;let r=d.receipt.clone();
        if q.plan_id!=r.plan().0{return Err(invalid());}
        let task=self.ledger.as_ref().ok_or_else(stale)?.verify_identity(d.task.ok_or_else(stale)?,&r.confirmation(&self.receipt)).map_err(ledger_err)?;
        let observed=self.upstream_scene(&r,c);
        let task=if observed.as_ref().is_ok_and(|o|o.binding)&&matches!(task.state,State::Running|State::CancelRequested|State::Unknown|State::Partial|State::Paused){
            self.ledger.as_mut().ok_or_else(stale)?.reconcile_after_verification(task,Outcome::Completed(Self::upstream_evidence(&r))).map_err(ledger_err)?
        }else{task};
        Ok(self.upstream_status(&r,task,observed))
    }
    pub async fn upstream_recover(exe:PathBuf,q:pb::OwnedUpstreamRecheck,cancel:Cancel)->Result<pb::OwnedUpstreamStatus>{
        tokio::task::spawn_blocking(move||{
            let base=pb::OwnedRemoteRecheck{workspace_id:q.workspace_id.clone(),plan_id:q.remote_plan_id.clone()};
            let mut s=Self::open_recovery(&exe,&base,&cancel)?;s.upstream_recheck_sync(q,&cancel)
        }).await.map_err(|_|stale())?
    }
    #[cfg(test)]
    fn dispatch(&mut self,r:pb::Request,c:&Cancel,lose_receipt:bool)->pb::Response{
        use pb::{request::Action,response::Result as Reply};
        let result=(||{
            if r.generation!=self.generation||r.request_id==0||r.request_id<=self.last_request{return Err(stale());}
            self.last_request=r.request_id;
            match r.action{
                Some(Action::OwnedRemotePrepare(q)) if q.explicitly_create_owned&&q.object_format==self.receipt.format&&self.task.is_none()=>Ok(Reply::OwnedRemotePlan(self.plan())),
                Some(Action::OwnedRemoteConfirm(q))=>self.confirm_sync(q,c,lose_receipt).map(Reply::OwnedRemoteStatus),
                Some(Action::OwnedRemoteRecheck(q))=>self.recheck_sync(q,c).map(Reply::OwnedRemoteStatus),
                _=>Err(invalid())
            }
        })().unwrap_or_else(Reply::Failure);
        pb::Response{request_id:r.request_id,generation:r.generation,result:Some(result)}
    }
    #[cfg(test)]
    fn reopen_receipts(&mut self)->Result<()>{
        self.store.take();self.ledger.take();
        let source=self.native.path(Repo::Source);let receiver=self.native.path(Repo::Receiver);let independent=self.native.path(Repo::Independent);
        self.store=Some(Store::open(&self.root,&[&source,&receiver,&independent],self.registration).map_err(store_err)?);
        self.ledger=Some(Ledger::open_private(&self.root.join("tasks.sqlite")).map_err(ledger_err)?);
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
        (Session::prepare_sync(&exe,pin,format,7,&c,false,false).unwrap(),c,tx)
    }
    fn request(id:u64,action:Action)->pb::Request{pb::Request{request_id:id,generation:7,action:Some(action)}}
    fn plan(s:&mut Session,c:&Cancel,format:&str)->pb::OwnedRemotePlan{
        let Reply::OwnedRemotePlan(p)=s.dispatch(request(1,Action::OwnedRemotePrepare(pb::OwnedRemotePrepare{object_format:format.into(),explicitly_create_owned:true})),c,false).result.unwrap()else{panic!("plan")};
        assert!(p.independent_receiver_verified&&p.pack_bytes>0&&p.pack_bytes<=MAX_PACK as u64&&oid(&p.candidate_oid,format));p
    }
    fn confirm(p:&pb::OwnedRemotePlan)->Action{Action::OwnedRemoteConfirm(pb::OwnedRemoteConfirm{plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),explicitly_confirmed:true,workspace_id:p.workspace_id.clone()})}
    fn recheck(p:&pb::OwnedRemotePlan)->Action{Action::OwnedRemoteRecheck(pb::OwnedRemoteRecheck{plan_id:p.plan_id.clone(),workspace_id:p.workspace_id.clone()})}
    #[test]fn real_config_cas_preserves_other_lock_and_rejects_changed_old_value(){
        let root=tempfile::Builder::new().permissions(fs::Permissions::from_mode(0o700)).tempdir().unwrap();
        let config=root.path().join("config");let lock=root.path().join("config.lock");fs::write(&config,b"old").unwrap();
        let (_tx,c)=tokio::sync::watch::channel(false);
        fs::write(&lock,b"another writer").unwrap();
        assert!(matches!(config_cas(root.path(),b"old",b"planned",&c),Err(e) if e.code==pb::ErrorCode::Busy as i32));
        assert_eq!(fs::read(&lock).unwrap(),b"another writer");assert_eq!(fs::read(&config).unwrap(),b"old");fs::remove_file(&lock).unwrap();
        fs::write(&config,b"changed").unwrap();assert!(config_cas(root.path(),b"old",b"planned",&c).is_err());assert!(!lock.exists());assert_eq!(fs::read(&config).unwrap(),b"changed");
        config_cas(root.path(),b"changed",b"planned",&c).unwrap();assert_eq!(fs::read(&config).unwrap(),b"planned");assert!(!lock.exists());
    }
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

}
#[cfg(target_os="linux")]
pub use linux::{Session,policy_probe};
#[cfg(target_os="linux")]
pub(crate) use linux::{ordinary_receiver_import_prepare,ordinary_receiver_import_confirm,ordinary_receiver_import_recheck,ordinary_local_publish_prepare,ordinary_local_publish_confirm,ordinary_local_publish_recheck,LiveTarget,publication_prepare,publication_confirm,publication_recheck,ordinary_tracking_prepare,ordinary_tracking_confirm,ordinary_tracking_recheck,controlled_import_prepare,controlled_import_confirm,controlled_import_recheck};
