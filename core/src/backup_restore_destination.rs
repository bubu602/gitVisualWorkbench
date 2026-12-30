//! New-directory restoration publication. Reconstruct/verify in application
//! private space first, then copy exact regular-file/directory catalog into
//! a fresh owner-only sibling via anchored capabilities. Linux renameat2
//! RENAME_NOREPLACE is the only publication primitive. Never overwrite,
//! delete partial output, or run Git in a user-selected destination.
use crate::{git::{Cancel,failure},pb::{ErrorCode,DurableRestoreFailurePhase as Phase}};
use sha2::{Digest,Sha256};
use std::{path::{Path,PathBuf},collections::BTreeMap};
type Result<T>=std::result::Result<T,crate::pb::Failure>;
fn invalid()->crate::pb::Failure{failure(ErrorCode::InvalidRequest,"恢复目录不满足安全的新目录条件")}
fn changed()->crate::pb::Failure{failure(ErrorCode::StaleContext,"恢复目录、备份或已打开仓库身份已变化")}
fn failed()->crate::pb::Failure{failure(ErrorCode::GitFailed,"新目录恢复复制或回读失败")}
fn unsupported()->crate::pb::Failure{failure(ErrorCode::Unsupported,"当前平台不支持原子不可覆盖的新目录恢复")}
fn hex(bytes:&[u8])->String{bytes.iter().map(|x|format!("{x:02x}")).collect()}
#[derive(Debug,Clone,PartialEq,Eq)]
pub(crate) enum Entry{Directory,File{size:u64,mode:u32,digest:[u8;32]}}
pub(crate) type Catalog=BTreeMap<String,Entry>;
pub(crate) struct Publication{pub(crate) created:bool,pub(crate) verified:bool,pub(crate) staging_path:String,pub(crate) staging_identity_verified:bool,pub(crate) failure_phase:Phase,pub(crate) failure_relative_path:String}
#[cfg(target_os="linux")]
mod native{
    use super::*;
    use cap_fs_ext::{DirExt,FollowSymlinks,MetadataExt as CapExt,OpenOptionsFollowExt};
    use cap_std::fs::{Dir,DirBuilder,DirBuilderExt,Metadata,OpenOptions,OpenOptionsExt};
    use std::{ffi::CString,io::{Read,Write},os::{fd::AsRawFd,unix::fs::{MetadataExt as StdExt,PermissionsExt}}};
    type Id=(u64,u64);
    const FILE_MAX:u64=64*1024*1024;
    const TOTAL_MAX:u64=96*1024*1024;
    const MAX_ENTRIES:usize=10000;
    fn cap_id(m:&Metadata)->Id{(CapExt::dev(m),CapExt::ino(m))}
    fn std_id(m:&std::fs::Metadata)->Id{(StdExt::dev(m),StdExt::ino(m))}
    fn component(s:&str)->bool{!s.is_empty()&&s.len()<=120&&s!="."&&s!=".."&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))}
    fn known_mismatch(expected:&Catalog,observed:&Catalog)->String{
        if observed.keys().any(|k|!expected.contains_key(k)){return String::new();}
        let mut differences=expected.iter().filter(|(k,v)|observed.get(*k)!=Some(*v));
        let Some((key,_))=differences.next() else{return String::new();};
        if differences.next().is_some()||key.len()>512||!key.split('/').all(component){return String::new();}key.clone()
    }
    fn leaf_ok(s:&str)->bool{
        let lower=s.to_ascii_lowercase();let stem=lower.split('.').next().unwrap_or("");
        component(s)&&s.len()<=80&&!s.starts_with(['.','-'])&&!s.ends_with('.')&&!s.contains("..")&&!matches!(stem,"con"|"prn"|"aux"|"nul")&&
        !(stem.len()==4&&(stem.starts_with("com")||stem.starts_with("lpt"))&&stem.as_bytes()[3].is_ascii_digit())
    }
    fn check_cancel(c:&Cancel)->Result<()>{if *c.borrow(){Err(failure(ErrorCode::Canceled,"恢复已取消；已有私有临时目录保留"))}else{Ok(())}}
    fn dir_id(d:&Dir)->Result<Id>{Ok(cap_id(&d.dir_metadata().map_err(|_|changed())?))}
    fn owner_safe(d:&Dir)->Result<()>{
        let m=d.try_clone().map_err(|_|changed())?.into_std_file().metadata().map_err(|_|changed())?;
        if !m.is_dir()||m.uid()!=unsafe{libc::geteuid()}||m.permissions().mode()&0o022!=0{return Err(changed());}Ok(())
    }
    fn sync_dir(d:&Dir,id:Id)->Result<()>{
        let mut opts=OpenOptions::new();opts.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_DIRECTORY|libc::O_NONBLOCK);
        let f=d.open_with(".",&opts).map_err(|_|failed())?.into_std();let m=f.metadata().map_err(|_|failed())?;
        if !m.is_dir()||std_id(&m)!=id{return Err(changed());}f.sync_all().map_err(|_|failed())
    }
    fn check_absent(d:&Dir,leaf:&str,c:&Cancel)->Result<()>{
        check_cancel(c)?;
        match d.symlink_metadata(leaf){Ok(_)=>return Err(invalid()),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(),_=>return Err(invalid())}
        for(i,e) in d.entries().map_err(|_|invalid())?.enumerate(){
            if i>=MAX_ENTRIES{return Err(invalid());}check_cancel(c)?;
            if e.map_err(|_|invalid())?.file_name().to_string_lossy().eq_ignore_ascii_case(leaf){return Err(invalid());}
        }Ok(())
    }
    fn check_final_name(d:&Dir,leaf:&str,id:Id)->Result<()>{
        let m=d.symlink_metadata(leaf).map_err(|_|changed())?;if !m.is_dir()||cap_id(&m)!=id{return Err(changed());}
        for(i,e) in d.entries().map_err(|_|changed())?.enumerate(){
            if i>=MAX_ENTRIES{return Err(changed());}let name=e.map_err(|_|changed())?.file_name();
            if name.to_string_lossy().eq_ignore_ascii_case(leaf)&&name.as_os_str()!=leaf{return Err(changed());}
        }Ok(())
    }
    fn safe_dir(parent:&Dir,name:&str,id:Id,mount:u64)->Result<Dir>{
        let d=parent.open_dir_nofollow(name).map_err(|_|changed())?;
        if dir_id(&d)?!=id||crate::worktree_capture::dir_mount(&d)?!=mount{return Err(changed());}Ok(d)
    }
    fn read_regular(dir:&Dir,name:&str,before:&Metadata)->Result<std::fs::File>{
        if !before.is_file()||CapExt::nlink(before)!=1||before.len()>FILE_MAX{return Err(unsupported());}
        let mut o=OpenOptions::new();o.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
        let f=dir.open_with(name,&o).map_err(|_|changed())?.into_std();let m=f.metadata().map_err(|_|changed())?;
        if !m.is_file()||StdExt::nlink(&m)!=1||std_id(&m)!=cap_id(before)||m.len()!=before.len(){return Err(changed());}Ok(f)
    }
    fn walk(src:&Dir,dst:Option<&Dir>,prefix:&str,depth:usize,mount:u64,dst_mount:u64,cat:&mut Catalog,total:&mut u64,c:&Cancel)->Result<()>{
        check_cancel(c)?;if depth>16{return Err(unsupported());}
        for entry in src.entries().map_err(|_|changed())?{
            check_cancel(c)?;if cat.len()>=MAX_ENTRIES{return Err(unsupported());}
            let entry=entry.map_err(|_|changed())?;let name=entry.file_name().into_string().map_err(|_|unsupported())?;
            if !component(&name){return Err(unsupported());}
            let key=if prefix.is_empty(){name.clone()}else{format!("{prefix}/{name}")};
            if key.len()>8192||key.eq_ignore_ascii_case(".git/objects/info/alternates"){return Err(unsupported());}
            let before=src.symlink_metadata(&name).map_err(|_|changed())?;
            let identity=cap_id(&before);
            if before.is_dir(){
                let child=safe_dir(src,&name,identity,mount)?;
                let out=if let Some(dest)=dst{
                    dest.create_dir_with(&name,DirBuilder::new().mode(0o700)).map_err(|_|failed())?;
                    let md=dest.symlink_metadata(&name).map_err(|_|failed())?;
                    if !md.is_dir(){return Err(changed());}
                    Some(safe_dir(dest,&name,cap_id(&md),dst_mount)?)
                }else{None};
                if cat.insert(key.clone(),Entry::Directory).is_some(){return Err(changed());}
                walk(&child,out.as_ref(),&key,depth+1,mount,dst_mount,cat,total,c)?;
                if cap_id(&src.symlink_metadata(&name).map_err(|_|changed())?)!=identity{return Err(changed());}
                if let Some(out)=out{sync_dir(&out,dir_id(&out)?)?;}
            }else if before.is_file(){
                let mut f=read_regular(src,&name,&before)?;
                let opened=f.metadata().map_err(|_|changed())?;
                let mode=opened.permissions().mode()&0o7777;if mode>0o777{return Err(unsupported());}
                *total=total.checked_add(opened.len()).ok_or_else(unsupported)?;if *total>TOTAL_MAX{return Err(unsupported());}
                let mut target=if let Some(dest)=dst{
                    let mut opt=OpenOptions::new();opt.write(true).create_new(true).follow(FollowSymlinks::No).mode(0o600).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
                    Some(dest.open_with(&name,&opt).map_err(|_|failed())?.into_std())
                }else{None};
                let mut hasher=Sha256::new();let mut left=opened.len();let mut buf=vec![0;32*1024];
                while left>0{
                    check_cancel(c)?;let lim=left.min(buf.len() as u64) as usize;let n=f.read(&mut buf[..lim]).map_err(|_|changed())?;
                    if n==0{return Err(changed());}hasher.update(&buf[..n]);if let Some(w)=target.as_mut(){w.write_all(&buf[..n]).map_err(|_|failed())?;}left-=n as u64;
                }
                if f.read(&mut [0;1]).map_err(|_|changed())?!=0{return Err(changed());}
                let after=f.metadata().map_err(|_|changed())?;let named=src.symlink_metadata(&name).map_err(|_|changed())?;
                if std_id(&after)!=identity||cap_id(&named)!=identity||after.len()!=opened.len()||named.len()!=opened.len()||after.modified().ok()!=opened.modified().ok()||StdExt::nlink(&after)!=1||CapExt::nlink(&named)!=1{return Err(changed());}
                if let Some(w)=target.take(){
                    w.set_permissions(std::fs::Permissions::from_mode(mode)).map_err(|_|failed())?;w.sync_all().map_err(|_|failed())?;
                    let md=w.metadata().map_err(|_|failed())?;if md.len()!=opened.len()||md.permissions().mode()&0o7777!=mode||StdExt::nlink(&md)!=1{return Err(changed());}
                    let name_md=dst.ok_or_else(failed)?.symlink_metadata(&name).map_err(|_|changed())?;
                    if cap_id(&name_md)!=std_id(&md)||CapExt::nlink(&name_md)!=1{return Err(changed());}
                }
                if cat.insert(key,Entry::File{size:opened.len(),mode,digest:hasher.finalize().into()}).is_some(){return Err(changed());}
            }else{return Err(unsupported());}
        }Ok(())
    }
    pub(crate) fn catalog(path:&Path,c:&Cancel)->Result<Catalog>{
        let root=crate::worktree_capture::open_root(path)?;let mount=crate::worktree_capture::dir_mount(&root)?;
        let mut result=Catalog::new();let mut total=0;walk(&root,None,"",0,mount,0,&mut result,&mut total,c)?;Ok(result)
    }
    pub(crate) struct DirectoryDestination{parent:PathBuf,leaf:String,dir:Dir,id:Id,mount:u64,stamp:[i64;4],roots:Vec<(PathBuf,Id,u64)>}
    impl DirectoryDestination{
        pub(crate) fn prepare(parent:&str,leaf:&str,roots:&[PathBuf],archive:&str,c:&Cancel)->Result<Self>{
            if !leaf_ok(leaf)||parent.len()>8192{return Err(invalid());}
            let parent=PathBuf::from(parent);
            if !parent.is_absolute()||parent.canonicalize().map_err(|_|invalid())?!=parent{return Err(invalid());}
            let path=parent.join(leaf);let archive=Path::new(archive).canonicalize().map_err(|_|invalid())?;
            if archive.starts_with(&path)||path.starts_with(&archive){return Err(invalid());}
            let dir=crate::worktree_capture::open_root(&parent)?;let id=dir_id(&dir)?;let mount=crate::worktree_capture::dir_mount(&dir)?;
            owner_safe(&dir)?;let mut excluded=vec![];
            for r in roots{let r=r.canonicalize().map_err(|_|invalid())?;
                if path.starts_with(&r)||r.starts_with(&path){return Err(invalid());}
                let d=crate::worktree_capture::open_root(&r)?;let rid=dir_id(&d)?;let rm=crate::worktree_capture::dir_mount(&d)?;
                if id==rid||id.0==rid.0&&mount!=rm{return Err(invalid());}excluded.push((r,rid,rm));
            }
            check_absent(&dir,leaf,c)?;
            if fs2::available_space(&parent).map_err(|_|invalid())?<TOTAL_MAX+32*1024*1024{return Err(invalid());}
            let m=dir.try_clone().map_err(|_|changed())?.into_std_file().metadata().map_err(|_|changed())?;
            let stamp=[m.mtime(),m.mtime_nsec(),m.ctime(),m.ctime_nsec()];
            let value=Self{parent,leaf:leaf.into(),dir,id,mount,stamp,roots:excluded};value.recheck(c,true)?;Ok(value)
        }
        pub(crate) fn path(&self)->String{self.parent.join(&self.leaf).to_string_lossy().into_owned()}
        pub(crate) fn identity_token(&self)->String{
            let mut h=Sha256::new();h.update(b"gitdock/new-restore-target/v1");h.update(self.parent.as_os_str().as_encoded_bytes());h.update(self.leaf.as_bytes());
            for n in [self.id.0,self.id.1,self.mount]{h.update(n.to_be_bytes());}for n in self.stamp{h.update(n.to_be_bytes());}for(r,id,m)in &self.roots{h.update(r.as_os_str().as_encoded_bytes());for v in [id.0,id.1,*m]{h.update(v.to_be_bytes());}}
            hex(&h.finalize())
        }
        fn recheck(&self,c:&Cancel,absent:bool)->Result<()>{
            if self.parent.canonicalize().map_err(|_|changed())?!=self.parent||dir_id(&self.dir)?!=self.id{return Err(changed());}owner_safe(&self.dir)?;
            let fresh=crate::worktree_capture::open_root(&self.parent)?;if dir_id(&fresh)?!=self.id||crate::worktree_capture::dir_mount(&fresh)?!=self.mount{return Err(changed());}
            for (root,id,mount) in &self.roots{let d=crate::worktree_capture::open_root(root)?;if dir_id(&d)?!=*id||crate::worktree_capture::dir_mount(&d)?!=*mount{return Err(changed());}}
            if absent{check_absent(&self.dir,&self.leaf,c)?;}Ok(())
        }
        fn current_stamp(&self)->Result<[i64;4]>{
            let m=self.dir.try_clone().map_err(|_|changed())?.into_std_file().metadata().map_err(|_|changed())?;
            if dir_id(&self.dir)?!=self.id{return Err(changed());}
            Ok([m.mtime(),m.mtime_nsec(),m.ctime(),m.ctime_nsec()])
        }
        fn require_stamp(&self,expected:[i64;4])->Result<()>{
            if self.current_stamp()?!=expected{return Err(changed());}Ok(())
        }
        pub(crate) fn publish(&self,private:&Path,expected:&Catalog,c:&Cancel,before_publish:impl FnOnce()->Result<()>)->Result<Publication>{
            self.recheck(c,true)?;
            // No own entries have been created yet: exact preview-time
            // parent stamp must still hold after the private reconstruction.
            self.require_stamp(self.stamp)?;
            let mut nonce=[0u8;16];std::fs::File::open("/dev/urandom").map_err(|_|failed())?.read_exact(&mut nonce).map_err(|_|failed())?;
            let stage=format!(".gitdock-restore-{}",hex(&nonce));
            // Recheck just before allocating the unique sibling. The
            // directory's own creation necessarily changes the parent stamp.
            self.require_stamp(self.stamp)?;check_cancel(c)?;
            self.dir.create_dir_with(&stage,DirBuilder::new().mode(0o700)).map_err(|_|failed())?;
            let stage_path=self.parent.join(&stage).to_string_lossy().into_owned();
            // From this point, all failures preserve the allocated staging
            // directory. Report it explicitly; never recursively delete it.
            let mut stage_identity=None;let mut phase=Phase::StagingIdentity;let mut failure_path=String::new();
            let prepared=(||{
                // Copying nested entries changes the staging tree, not its
                // parent. Reject any later unrelated parent changes as well
                // as a late target occupation. Kernel no-replace remains
                // the final guard against a concurrent target creator.
                let stage_parent_stamp=self.current_stamp()?;
                let md=self.dir.symlink_metadata(&stage).map_err(|_|changed())?;if !md.is_dir(){return Err(changed());}
                let stage_id=cap_id(&md);let dst=safe_dir(&self.dir,&stage,stage_id,self.mount)?;owner_safe(&dst)?;stage_identity=Some((stage_id,dst.try_clone().map_err(|_|changed())?));
                phase=Phase::Copy;let src=crate::worktree_capture::open_root(private)?;let src_mount=crate::worktree_capture::dir_mount(&src)?;
                let mut copied=Catalog::new();let mut total=0;walk(&src,Some(&dst),"",0,src_mount,self.mount,&mut copied,&mut total,c)?;
                phase=Phase::CopiedCatalog;if &copied!=expected{failure_path=known_mismatch(expected,&copied);return Err(changed());}
                phase=Phase::StagingSync;sync_dir(&dst,stage_id)?;sync_dir(&self.dir,self.id)?;
                phase=Phase::StagingReadback;let mut observed=Catalog::new();let mut total=0;walk(&dst,None,"",0,self.mount,0,&mut observed,&mut total,c)?;
                if &observed!=expected{failure_path=known_mismatch(expected,&observed);return Err(changed());}
                phase=Phase::Prepublication;before_publish()?;self.recheck(c,true)?;
                check_final_name(&self.dir,&stage,stage_id)?;
                self.require_stamp(stage_parent_stamp)?;
                check_cancel(c)?;
                let old=CString::new(stage.as_bytes()).map_err(|_|invalid())?;let new=CString::new(self.leaf.as_bytes()).map_err(|_|invalid())?;
                phase=Phase::Publication;let rc=unsafe{libc::syscall(libc::SYS_renameat2,self.dir.as_raw_fd(),old.as_ptr(),self.dir.as_raw_fd(),new.as_ptr(),libc::RENAME_NOREPLACE)};
                if rc!=0{
                    // A filesystem error can leave publication uncertain.
                    // If the final name already identifies our stage, report
                    // created-but-unverified rather than claiming no output.
                    match self.dir.symlink_metadata(&self.leaf){
                        Ok(m) if m.is_dir()&&cap_id(&m)==stage_id=>return Ok(Publication{created:true,verified:false,staging_path:String::new(),staging_identity_verified:false,failure_phase:Phase::Publication,failure_relative_path:String::new()}),
                        _=>return Err(failed()),
                    }
                }
                // Native no-replace rename reached its final name. Complete
                // durability/readback even on cancellation; no auto retry.
                let verified=(||{
                    self.recheck(c,false)?;check_final_name(&self.dir,&self.leaf,stage_id)?;sync_dir(&self.dir,self.id)?;
                    let final_dir=safe_dir(&self.dir,&self.leaf,stage_id,self.mount)?;owner_safe(&final_dir)?;
                    let (_tx,never)=tokio::sync::watch::channel(false);
                    let mut actual=Catalog::new();let mut total=0;walk(&final_dir,None,"",0,self.mount,0,&mut actual,&mut total,&never)?;
                    if &actual!=expected{return Err(changed());}
                    check_final_name(&self.dir,&self.leaf,stage_id)?;self.recheck(c,false)?;Ok(())
                })().is_ok();
                Ok(Publication{created:true,verified,staging_path:String::new(),staging_identity_verified:false,failure_phase:if verified{Phase::Unspecified}else{Phase::FinalReadback},failure_relative_path:String::new()})
            })();
            match prepared{Ok(v)=>Ok(v),Err(_)=>{
                let (_tx,never)=tokio::sync::watch::channel(false);
                let retained=stage_identity.as_ref().is_some_and(|(id,held)|(||{
                    let id=*id;if dir_id(held)?!=id||crate::worktree_capture::dir_mount(held)?!=self.mount{return Err(changed());}
                    self.recheck(&never,false)?;
                    check_final_name(&self.dir,&stage,id)?;
                    let d=safe_dir(&self.dir,&stage,id,self.mount)?;owner_safe(&d)?;
                    check_final_name(&self.dir,&stage,id)?;self.recheck(&never,false)?;Ok::<(),crate::pb::Failure>(())
                })().is_ok());
                Ok(Publication{created:false,verified:false,staging_path:if retained{stage_path}else{String::new()},
                    staging_identity_verified:retained,failure_phase:phase,failure_relative_path:if retained{failure_path}else{String::new()}})
            }}
        }
    }
}
#[cfg(target_os="linux")] pub(crate) use native::{DirectoryDestination,catalog};
#[cfg(not(target_os="linux"))]
pub(crate) struct DirectoryDestination;
#[cfg(not(target_os="linux"))]
impl DirectoryDestination{
    pub(crate) fn prepare(_: &str,_:&str,_:&[PathBuf],_:&str,_:&Cancel)->Result<Self>{Err(unsupported())}
    pub(crate) fn path(&self)->String{String::new()}
    pub(crate) fn identity_token(&self)->String{String::new()}
    pub(crate) fn publish(&self,_:&Path,_:&Catalog,_:&Cancel,_:impl FnOnce()->Result<()>)->Result<Publication>{Err(unsupported())}
}
#[cfg(not(target_os="linux"))] pub(crate) fn catalog(_:&Path,_:&Cancel)->Result<Catalog>{Err(unsupported())}

#[cfg(all(test,target_os="linux"))]
mod tests{
    use super::*;
    #[test]
    fn late_occupation_retains_stage_but_never_replaces_external_target(){
        let source=tempfile::tempdir().unwrap();let private=tempfile::tempdir().unwrap();let out=tempfile::tempdir().unwrap();
        let arc=source.path().join("backup.gda");std::fs::write(&arc,b"fixture").unwrap();std::fs::write(private.path().join("data"),b"verified content").unwrap();
        let parent=out.path().canonicalize().unwrap();let final_path=parent.join("restored");let (_tx,c)=tokio::sync::watch::channel(false);
        let dest=DirectoryDestination::prepare(parent.to_str().unwrap(),"restored",&[source.path().to_path_buf()],arc.to_str().unwrap(),&c).unwrap();
        let cat=catalog(private.path(),&c).unwrap();
        let p=dest.publish(private.path(),&cat,&c,||{std::fs::create_dir(&final_path).unwrap();std::fs::write(final_path.join("sentinel"),b"external").unwrap();Ok(())}).unwrap();
        assert!(!p.created&&!p.verified&&p.staging_identity_verified);assert_eq!(p.failure_phase,Phase::Prepublication);assert!(p.failure_relative_path.is_empty());assert_eq!(std::fs::read(final_path.join("sentinel")).unwrap(),b"external");
        assert_eq!(std::fs::read(Path::new(&p.staging_path).join("data")).unwrap(),b"verified content");
    }
    #[test]
    fn changed_parent_before_staging_refuses_without_allocating(){
        let source=tempfile::tempdir().unwrap();let private=tempfile::tempdir().unwrap();let out=tempfile::tempdir().unwrap();
        let arc=source.path().join("backup.gda");std::fs::write(&arc,b"fixture").unwrap();std::fs::write(private.path().join("data"),b"verified content").unwrap();
        let parent=out.path().canonicalize().unwrap();let (_tx,c)=tokio::sync::watch::channel(false);
        let dest=DirectoryDestination::prepare(parent.to_str().unwrap(),"restored",&[source.path().to_path_buf()],arc.to_str().unwrap(),&c).unwrap();
        let cat=catalog(private.path(),&c).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(10));
        std::fs::write(parent.join("unrelated"),b"external").unwrap();
        assert!(dest.publish(private.path(),&cat,&c,||Ok(())).is_err());
        assert_eq!(std::fs::read_dir(&parent).unwrap().count(),1);
        assert_eq!(std::fs::read(parent.join("unrelated")).unwrap(),b"external");
    }
    #[test]
    fn late_unrelated_parent_change_preserves_only_verified_staging(){
        let source=tempfile::tempdir().unwrap();let private=tempfile::tempdir().unwrap();let out=tempfile::tempdir().unwrap();
        let arc=source.path().join("backup.gda");std::fs::write(&arc,b"fixture").unwrap();std::fs::write(private.path().join("data"),b"verified content").unwrap();
        let parent=out.path().canonicalize().unwrap();let (_tx,c)=tokio::sync::watch::channel(false);
        let dest=DirectoryDestination::prepare(parent.to_str().unwrap(),"restored",&[source.path().to_path_buf()],arc.to_str().unwrap(),&c).unwrap();
        let cat=catalog(private.path(),&c).unwrap();
        let p=dest.publish(private.path(),&cat,&c,||{
            std::thread::sleep(std::time::Duration::from_millis(10));
            std::fs::write(parent.join("unrelated"),b"external").unwrap();Ok(())
        }).unwrap();
        assert!(!p.created&&!p.verified&&!parent.join("restored").exists());
        assert_eq!(std::fs::read(parent.join("unrelated")).unwrap(),b"external");
        assert_eq!(std::fs::read(Path::new(&p.staging_path).join("data")).unwrap(),b"verified content");
    }
    #[test]
    fn cancel_after_staging_reports_preserved_path_without_publication(){
        let source=tempfile::tempdir().unwrap();let private=tempfile::tempdir().unwrap();let out=tempfile::tempdir().unwrap();
        let arc=source.path().join("backup.gda");std::fs::write(&arc,b"fixture").unwrap();std::fs::write(private.path().join("data"),b"verified content").unwrap();
        let parent=out.path().canonicalize().unwrap();let (tx,c)=tokio::sync::watch::channel(false);
        let dest=DirectoryDestination::prepare(parent.to_str().unwrap(),"restored",&[source.path().to_path_buf()],arc.to_str().unwrap(),&c).unwrap();
        let cat=catalog(private.path(),&c).unwrap();
        let p=dest.publish(private.path(),&cat,&c,||{tx.send(true).unwrap();Ok(())}).unwrap();
        assert!(!p.created&&!p.verified&&!parent.join("restored").exists());
        assert_eq!(std::fs::read(Path::new(&p.staging_path).join("data")).unwrap(),b"verified content");
    }

    #[test]
    fn replaced_stage_name_never_reported_as_retained_identity(){
        let source=tempfile::tempdir().unwrap();let private=tempfile::tempdir().unwrap();let out=tempfile::tempdir().unwrap();
        let arc=source.path().join("backup.gda");std::fs::write(&arc,b"fixture").unwrap();std::fs::write(private.path().join("data"),b"verified content").unwrap();
        let parent=out.path().canonicalize().unwrap();let (_tx,c)=tokio::sync::watch::channel(false);
        let dest=DirectoryDestination::prepare(parent.to_str().unwrap(),"restored",&[source.path().to_path_buf()],arc.to_str().unwrap(),&c).unwrap();
        let cat=catalog(private.path(),&c).unwrap();
        let p=dest.publish(private.path(),&cat,&c,||{
            let original=std::fs::read_dir(&parent).unwrap().next().unwrap().unwrap().path();
            assert!(original.file_name().unwrap().to_str().unwrap().starts_with(".gitdock-restore-"));
            // Independent disposable fixture actor only: keep original
            // directory and replace its name with a different inode.
            std::fs::rename(&original,parent.join("fixture-retained-original")).unwrap();
            std::fs::create_dir(&original).unwrap();
            std::fs::write(original.join("external"),b"not our stage").unwrap();Ok(())
        }).unwrap();
        assert!(!p.created&&!p.verified&&!p.staging_identity_verified);
        assert!(p.staging_path.is_empty()&&p.failure_relative_path.is_empty());
        assert_eq!(p.failure_phase,Phase::Prepublication);assert!(!parent.join("restored").exists());
        assert_eq!(std::fs::read(parent.join("fixture-retained-original/data")).unwrap(),b"verified content");
        assert_eq!(std::fs::read(&arc).unwrap(),b"fixture");
    }

}
