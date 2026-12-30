//! Read-only existing-repository structural preflight. No enrollment record,
//! executable call, backup, lock, authorization token, or source mutation.
use crate::{git::{Cancel,failure},pb};
type R<T>=Result<T,pb::Failure>;
// The only opt-in hook policy this build can audit. Never accepts arbitrary
// user script bytes, interpreted arguments, commands or a custom hooksPath.
#[cfg(target_os="linux")]
pub(crate) const AUDITED_COMMIT_MSG:&[u8]=b"#!/bin/sh\nIFS= read -r title < \"$1\" || [ -n \"$title\" ] || exit 2\ncase \"$title\" in\n  'chore: '*) exit 0 ;;\n  *) printf '%s\\n' 'summary-prefix-required' >&2; exit 1 ;;\nesac\n";

fn stale()->pb::Failure{failure(pb::ErrorCode::StaleContext,"仓库身份或观察状态已变化；请重新打开")}
fn canceled()->pb::Failure{failure(pb::ErrorCode::Canceled,"查询已取消")}
fn report(q:pb::EnrollmentPreflightQuery,repo:&pb::Repository,issue:&str,count:u32,index:bool)->pb::EnrollmentPreflight{
    pb::EnrollmentPreflight{tree_id:q.tree_id,object_format:repo.object_format.clone(),head_kind:if repo.head_oid.is_empty(){"unborn".into()}else{"born".into()},
        metadata_entries:count,index_present:index,structural_candidate:issue.is_empty(),write_authorized:false,
        blockers:if issue.is_empty(){Vec::new()}else{vec![issue.into()]},
        pending:vec!["installation_attestation".into(),"durable_enrollment".into(),"worktree_index_object_backup".into(),"independent_restore".into(),
            "external_writer_and_atomic_cas".into(),"durable_receipt_and_readback".into(),"platform_security_review".into()]}
}
pub fn preflight(q:pb::EnrollmentPreflightQuery,repo:pb::Repository,identity:[(u64,u64);3],raw_head:String,cancel:&Cancel)->R<pb::EnrollmentPreflight>{
    if *cancel.borrow(){return Err(canceled());}if q.tree_id!=repo.tree_id{return Err(stale());}
    if repo.bare||repo.shallow||!repo.sequence.is_empty()||repo.git_dir!=repo.common_dir||identity[1]!=identity[2]{
        return Ok(report(q,&repo,"unsupported_repository_topology",0,false));}
    if raw_head.is_empty(){return Ok(report(q,&repo,"detached_head",0,false));}
    #[cfg(target_os="linux")]
    {return linux::run(q,repo,identity,raw_head,false,cancel);}
    #[cfg(not(target_os="linux"))]
    {Ok(report(q,&repo,"unsupported_platform",0,false))}
}
// Separate internal detached-preservation structural observation. The public
// enrollment_preflight still explicitly refuses detached HEAD and grants no write.
#[cfg(target_os="linux")]
pub(crate) fn preflight_detached(repo:pb::Repository,identity:[(u64,u64);3],cancel:&Cancel)->R<pb::EnrollmentPreflight>{
    let q=pb::EnrollmentPreflightQuery{tree_id:repo.tree_id.clone()};if *cancel.borrow(){return Err(canceled());}
    if repo.bare||repo.shallow||!repo.sequence.is_empty()||repo.git_dir!=repo.common_dir||identity[1]!=identity[2]||!repo.head_ref.is_empty()||!crate::git::is_oid(&repo.head_oid,if repo.object_format=="sha1"{40}else if repo.object_format=="sha256"{64}else{0})||repo.head_oid.is_empty(){return Ok(report(q,&repo,"unsupported_detached_topology",0,false));}
    linux::run(q,repo,identity,String::new(),false,cancel)
}
// Internal-only exact policy profile. Public preflight remains hook-refusing.
#[cfg(target_os="linux")]
pub(crate) fn preflight_audited_commit_msg(repo:pb::Repository,identity:[(u64,u64);3],cancel:&Cancel)->R<pb::EnrollmentPreflight>{
    let q=pb::EnrollmentPreflightQuery{tree_id:repo.tree_id.clone()};if *cancel.borrow(){return Err(canceled());}
    if repo.bare||repo.shallow||!repo.sequence.is_empty()||repo.git_dir!=repo.common_dir||identity[1]!=identity[2]||!repo.head_oid.is_empty()||repo.head_ref!="refs/heads/main"{return Ok(report(q,&repo,"unsupported_hook_profile",0,false));}
    linux::run(q,repo,identity,"refs/heads/main".into(),true,cancel)
}
// Presence-only capability: cannot execute a script, supply an interpreter,
// authorize source ref publication, or weaken generic hook refusal.
#[cfg(target_os="linux")]
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct AuditedHookPresence {dir:(u64,u64),leaf:[u64;9],digest:[u8;32]}
#[cfg(target_os="linux")]
impl AuditedHookPresence{
    pub(crate) fn capture(repo:&pb::Repository,identity:[(u64,u64);3],cancel:&Cancel)->R<Self>{linux::capture_audited_presence(repo,identity,cancel).map_err(|_|stale())}
    pub(crate) fn same(&self,repo:&pb::Repository,identity:[(u64,u64);3],cancel:&Cancel)->R<()>{if Self::capture(repo,identity,cancel)?!=*self{return Err(stale());}Ok(())}
    pub(crate) fn binding(&self)->Vec<u8>{let mut b=b"gitdock/audited-hook-presence/v1\0".to_vec();b.extend(self.dir.0.to_be_bytes());b.extend(self.dir.1.to_be_bytes());for n in self.leaf{b.extend(n.to_be_bytes());}b.extend(self.digest);b}
}
#[cfg(target_os="linux")]
mod linux{
    use super::*;
    use cap_fs_ext::{DirExt,FollowSymlinks,OpenOptionsFollowExt};
    use cap_std::{ambient_authority,fs::{Dir,Metadata,MetadataExt,OpenOptions,OpenOptionsExt}};
    use sha2::{Digest,Sha256};
    use std::{fs,io::{Read,ErrorKind},os::fd::AsRawFd,path::Path};
    type S<T>=Result<T,&'static str>;
    const MAX:usize=8192;
    type Fingerprint=[u8;32];
    fn id(m:&Metadata)->(u64,u64){(m.dev(),m.ino())}
    fn check(m:&Metadata,device:u64)->bool{m.dev()==device&&m.uid()==unsafe{libc::geteuid()}&&m.mode()&0o022==0&&
        (m.is_dir()||(m.is_file()&&m.nlink()==1))}
    fn stamp(m:&Metadata)->[u64;9]{[m.dev(),m.ino(),m.mode() as u64,m.uid() as u64,m.nlink(),m.len(),m.mtime() as u64,m.mtime_nsec() as u64,m.ctime_nsec() as u64]}
    fn add(d:&mut Sha256,b:&[u8]){d.update((b.len() as u64).to_be_bytes());d.update(b);}
    fn md(d:&mut Sha256,m:&Metadata){for v in stamp(m){d.update(v.to_be_bytes());}d.update(m.ctime().to_be_bytes());}
    fn mount(f:&fs::File)->S<u64>{let mut s=std::mem::MaybeUninit::<libc::statx>::zeroed();let rc=unsafe{libc::statx(f.as_raw_fd(),b"\0".as_ptr().cast(),libc::AT_EMPTY_PATH|libc::AT_STATX_SYNC_AS_STAT,libc::STATX_MNT_ID,s.as_mut_ptr())};
        if rc!=0{return Err("mount_identity_unverified");}let s=unsafe{s.assume_init()};if s.stx_mask&libc::STATX_MNT_ID==0{return Err("mount_identity_unverified");}Ok(s.stx_mnt_id)}
    fn dir_mount(d:&Dir)->S<u64>{mount(&d.try_clone().map_err(|_|"metadata_unverified")?.into_std_file())}
    fn open_root(path:&Path)->S<Dir>{if path.canonicalize().map_err(|_|"metadata_unverified")?!=path{return Err("metadata_unverified");}
        let p=Dir::open_ambient_dir(path.parent().ok_or("metadata_unverified")?,ambient_authority()).map_err(|_|"metadata_unverified")?;
        p.open_dir_nofollow(path.file_name().ok_or("metadata_unverified")?).map_err(|_|"metadata_unverified")}
    fn file(d:&Dir,name:&Path,m:&Metadata,dev:u64,mnt:u64)->S<cap_std::fs::File>{
        if !m.is_file()||!check(m,dev){return Err("linked_or_foreign_metadata");}
        let mut o=OpenOptions::new();o.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
        let f=d.open_with(name,&o).map_err(|_|"metadata_unverified")?;let actual=f.metadata().map_err(|_|"metadata_unverified")?;
        if !check(&actual,dev)||stamp(&actual)!=stamp(m)||mount(&f.try_clone().map_err(|_|"metadata_unverified")?.into_std())?!=mnt{return Err("linked_or_foreign_metadata");}Ok(f)
    }
    fn read(d:&Dir,name:&Path,dev:u64,mnt:u64,limit:u64)->S<Option<Vec<u8>>>{
        let m=match d.symlink_metadata(name){Ok(v)=>v,Err(e)if e.kind()==ErrorKind::NotFound=>return Ok(None),_=>return Err("metadata_unverified")};
        if m.len()>limit{return Err("observation_budget_exceeded");}
        let mut f=file(d,name,&m,dev,mnt)?;let mut b=Vec::new();(&mut f).take(limit+1).read_to_end(&mut b).map_err(|_|"metadata_unverified")?;
        if b.len() as u64!=m.len()||stamp(&f.metadata().map_err(|_|"metadata_unverified")?)!=stamp(&m)||
            stamp(&d.symlink_metadata(name).map_err(|_|"metadata_unverified")?)!=stamp(&m){return Err("metadata_changed");}Ok(Some(b))
    }
    fn dir(d:&Dir,name:&Path,dev:u64,mnt:u64)->S<Dir>{
        let m=d.symlink_metadata(name).map_err(|_|"metadata_unverified")?;
        if !m.is_dir()||!check(&m,dev){return Err("linked_or_foreign_metadata");}
        let child=d.open_dir_nofollow(name).map_err(|_|"linked_or_foreign_metadata")?;
        if stamp(&child.dir_metadata().map_err(|_|"metadata_unverified")?)!=stamp(&m)||dir_mount(&child)?!=mnt{return Err("linked_or_foreign_metadata");}Ok(child)
    }
    fn walk(root:&Dir,depth:usize,count:&mut usize,d:&mut Sha256,dev:u64,mnt:u64,cancel:&Cancel)->S<()>{
        if depth>16{return Err("observation_budget_exceeded");}
        let before=root.dir_metadata().map_err(|_|"metadata_unverified")?;md(d,&before);
        let mut names=Vec::new();for e in root.entries().map_err(|_|"metadata_unverified")?{
            if *cancel.borrow(){return Err("canceled");}*count+=1;if *count>MAX{return Err("observation_budget_exceeded");}
            names.push(e.map_err(|_|"metadata_unverified")?.file_name());}
        names.sort();for name in names{
            let raw=name.as_encoded_bytes();if raw.ends_with(b".lock"){return Err("external_lock_present");}
            if raw.starts_with(b"sharedindex.")||raw.ends_with(b".promisor"){return Err("unsupported_index_or_object_store");}
            let name=Path::new(&name);let m=root.symlink_metadata(name).map_err(|_|"metadata_unverified")?;
            if !check(&m,dev){return Err("linked_or_foreign_metadata");}add(d,raw);md(d,&m);
            if m.is_dir(){walk(&dir(root,name,dev,mnt)?,depth+1,count,d,dev,mnt,cancel)?;}
            else{let _=file(root,name,&m,dev,mnt)?;}
        }
        if stamp(&root.dir_metadata().map_err(|_|"metadata_unverified")?)!=stamp(&before){return Err("metadata_changed");}Ok(())
    }
    // Strict minimal grammar, not a Git config evaluator. No includes, aliases,
    // credentials, hook paths, filters, remotes, arbitrary extension, or config
    // values leave the core. Ordinary repositories may intentionally fail.
    fn minimal_config(bytes:&[u8],fmt:&str)->bool{
        let Ok(s)=std::str::from_utf8(bytes)else{return false;};let mut section="";let mut seen=std::collections::BTreeSet::new();
        for line in s.lines(){let l=line.trim();if l.is_empty(){continue;}if l=="[core]"{section="core";continue;}if l=="[extensions]"{section="extensions";continue;}
            let Some((k,v))=l.split_once('=')else{return false;};let k=k.trim();let v=v.trim();
            if !seen.insert((section,k)){return false;}
            if !match (section,k,v){("core","repositoryformatversion","0")=>fmt=="sha1",("core","repositoryformatversion","1")=>fmt=="sha256",
                ("core","filemode","true"|"false")|("core","bare","false")|("core","logallrefupdates","true")|("core","autocrlf","false")|
                ("core","ignorecase","false")=>true,("extensions","objectformat","sha256")=>fmt=="sha256",_=>false}{return false;}
        }
        seen.contains(&("core","repositoryformatversion"))&&seen.contains(&("core","bare"))&&(fmt!="sha256"||seen.contains(&("extensions","objectformat")))
    }
    fn present(d:&Dir,path:&str)->S<bool>{match d.symlink_metadata(path){Ok(_)=>Ok(true),Err(e)if e.kind()==ErrorKind::NotFound=>Ok(false),_=>Err("metadata_unverified")}}
    pub(super) fn capture_audited_presence(repo:&pb::Repository,identity:[(u64,u64);3],cancel:&Cancel)->S<AuditedHookPresence>{
        if *cancel.borrow()||repo.bare||repo.shallow||!repo.head_oid.is_empty()||repo.head_ref!="refs/heads/main"||repo.git_dir!=repo.common_dir||identity[1]!=identity[2]{return Err("unsupported_hook_profile");}
        let root=open_root(Path::new(&repo.root))?;let rm=root.dir_metadata().map_err(|_|"metadata_unverified")?;let dev=rm.dev();let mnt=dir_mount(&root)?;
        if !check(&rm,dev)||id(&rm)!=identity[0]||Path::new(&repo.git_dir)!=Path::new(&repo.root).join(".git"){return Err("metadata_changed");}
        let git=dir(&root,Path::new(".git"),dev,mnt)?;if id(&git.dir_metadata().map_err(|_|"metadata_unverified")?)!=identity[1]{return Err("metadata_changed");}
        for (i,e) in git.entries().map_err(|_|"metadata_unverified")?.enumerate(){if i>=MAX||*cancel.borrow(){return Err("metadata_unverified");}let name=e.map_err(|_|"metadata_unverified")?.file_name();if name.as_encoded_bytes().eq_ignore_ascii_case(b"hooks")&&name!="hooks"{return Err("unsupported_hook_profile");}}
        let h=dir(&git,Path::new("hooks"),dev,mnt)?;let hm=h.dir_metadata().map_err(|_|"metadata_unverified")?;let mut entries=h.entries().map_err(|_|"metadata_unverified")?;
        if entries.next().ok_or("unsupported_hook_profile")?.map_err(|_|"metadata_unverified")?.file_name()!="commit-msg"||entries.next().is_some(){return Err("unsupported_hook_profile");}
        let leaf=h.symlink_metadata("commit-msg").map_err(|_|"metadata_unverified")?;
        if !check(&leaf,dev)||!leaf.is_file()||leaf.mode()&0o7777!=0o700||read(&h,Path::new("commit-msg"),dev,mnt,1024)?.as_deref()!=Some(AUDITED_COMMIT_MSG){return Err("unsupported_hook_profile");}
        if stamp(&h.symlink_metadata("commit-msg").map_err(|_|"metadata_unverified")?)!=stamp(&leaf)||id(&git.symlink_metadata("hooks").map_err(|_|"metadata_unverified")?)!=id(&hm){return Err("metadata_changed");}
        Ok(AuditedHookPresence{dir:id(&hm),leaf:stamp(&leaf),digest:Sha256::digest(AUDITED_COMMIT_MSG).into()})
    }
    fn observe(repo:&pb::Repository,identity:[(u64,u64);3],head:&str,audited:bool,cancel:&Cancel)->S<(Fingerprint,u32,bool)>{
        let root=open_root(Path::new(&repo.root))?;
        let rm=root.dir_metadata().map_err(|_|"metadata_unverified")?;let dev=rm.dev();let mnt=dir_mount(&root)?;
        if !check(&rm,dev)||id(&rm)!=identity[0]||Path::new(&repo.git_dir)!=Path::new(&repo.root).join(".git"){return Err("metadata_changed");}
        let git=dir(&root,Path::new(".git"),dev,mnt)?;if id(&git.dir_metadata().map_err(|_|"metadata_unverified")?)!=identity[1]{return Err("metadata_changed");}
        let mut d=Sha256::new();md(&mut d,&rm);let mut count=0;
        walk(&git,0,&mut count,&mut d,dev,mnt,cancel)?;
        for p in ["commondir","worktrees","reftable","objects/info/alternates","info/attributes","config.worktree","packed-refs","shallow",
          "MERGE_HEAD","CHERRY_PICK_HEAD","REVERT_HEAD","sequencer","rebase-merge","rebase-apply","modules","refs/replace","info/grafts","info/sparse-checkout"]{
            if present(&git,p)?{return Err("unsupported_metadata_feature");}}
        if present(&git,"hooks")?{let h=dir(&git,Path::new("hooks"),dev,mnt)?;
            let mut entries=h.entries().map_err(|_|"metadata_unverified")?;
            if audited{let entry=entries.next().ok_or("unsupported_hook_profile")?.map_err(|_|"metadata_unverified")?;if entry.file_name()!="commit-msg"||entries.next().is_some(){return Err("unsupported_hook_profile");}
                let meta=h.symlink_metadata("commit-msg").map_err(|_|"metadata_unverified")?;
                if !meta.is_file()||meta.mode()&0o7777!=0o700||read(&h,Path::new("commit-msg"),dev,mnt,1024)?.as_deref()!=Some(AUDITED_COMMIT_MSG){return Err("unsupported_hook_profile");}
            }else if entries.next().is_some(){return Err("hooks_present");}
        }else if audited{return Err("unsupported_hook_profile");}
        let detached=head.is_empty();if !detached&&(!head.starts_with("refs/heads/")||head.split('/').any(|p|p.is_empty()||p=="."||p==".."||!p.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'_'|b'-'|b'.')))){return Err("unsupported_head_name");}
        let actual=read(&git,Path::new("HEAD"),dev,mnt,1024)?.ok_or("metadata_unverified")?;
        let expected=if detached{format!("{}\n",repo.head_oid)}else{format!("ref: {head}\n")};if actual!=expected.as_bytes(){return Err("metadata_changed");}add(&mut d,&actual);
        let cfg=read(&git,Path::new("config"),dev,mnt,64*1024)?.ok_or("metadata_unverified")?;
        if !minimal_config(&cfg,&repo.object_format){return Err("unsupported_local_configuration");}add(&mut d,&cfg);
        let index=read(&git,Path::new("index"),dev,mnt,32*1024*1024)?;
        if let Some(i)=&index{if i.len()<12||!i.starts_with(b"DIRC"){return Err("unsupported_index_or_object_store");}add(&mut d,i);}
        else{add(&mut d,b"absent index");}
        if !detached{let mut reference=git.try_clone().map_err(|_|"metadata_unverified")?;let parts=head.split('/').collect::<Vec<_>>();
        for p in &parts[..parts.len()-1]{if !present(&reference,p)?{return Err("unsupported_metadata_feature");} reference=dir(&reference,Path::new(p),dev,mnt)?;}
        let oid=read(&reference,Path::new(parts.last().unwrap()),dev,mnt,128)?;
        if repo.head_oid.is_empty(){if oid.is_some(){return Err("metadata_changed");}}
        else if oid.as_deref()!=Some(format!("{}\n",repo.head_oid).as_bytes()){return Err("metadata_changed");}
        add(&mut d,&oid.unwrap_or_default());}Ok((d.finalize().into(),count as u32,index.is_some()))
    }
    pub(super) fn run(q:pb::EnrollmentPreflightQuery,repo:pb::Repository,identity:[(u64,u64);3],head:String,audited:bool,cancel:&Cancel)->R<pb::EnrollmentPreflight>{
        let a=observe(&repo,identity,&head,audited,cancel);if *cancel.borrow(){return Err(canceled());}
        let b=observe(&repo,identity,&head,audited,cancel);if *cancel.borrow(){return Err(canceled());}
        match (a,b){
            (Ok(a),Ok(b))if a==b=>Ok(report(q,&repo,"",a.1,a.2)),
            (Err(a),Err(b))if a==b=>Ok(report(q,&repo,a,0,false)),
            _=>Err(stale())
        }
    }
}
