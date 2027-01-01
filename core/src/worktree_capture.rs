//! P0-02 acquisition primitive: observe exactly one already-authorized raw
//! index path in a worktree. No Git execution, filters, copy, write, traversal
//! through links, or IPC endpoint. This is not a transaction certificate.
//! A future caller must establish exact index membership, HEAD/index identity,
//! configuration/attribute support and resource/cancel supervision first.
use crate::{backup_manifest::{self, Platform}, git::{self, Cancel}, pb::{ErrorCode, Failure}};
use cap_fs_ext::{DirExt, FollowSymlinks, MetadataExt as CapMetadataExt, OpenOptionsFollowExt};
use cap_std::{ambient_authority, fs::{Dir, Metadata, OpenOptions}};
use sha2::{Digest, Sha256};
use std::{ffi::{OsStr, OsString}, fmt, fs, io::Read, path::{Path, PathBuf}};

#[cfg(any(target_os = "linux", test))]
pub(crate) mod names;

const MAX_BYTES: u64=4*1024*1024;
const MAX_LOCAL_CONFIG_BYTES:u64=64*1024;
const MAX_ENTRIES_SCANNED: usize=50_000;
// Initial path-scoped attribute observation: a bounded root-to-parent
// chain, not recursive traversal of the worktree.
const MAX_ATTRIBUTE_DEPTH:usize=16;
type Result<T>=std::result::Result<T,Failure>;
type Identity=(u64,u64);
fn unsupported()->Failure{git::failure(ErrorCode::Unsupported,"工作区路径、链接、权限或文件类型暂不支持")}
fn stale()->Failure{git::failure(ErrorCode::StaleContext,"工作区观察期间发生变化，请重新读取")}
fn failed()->Failure{git::failure(ErrorCode::GitFailed,"无法安全采集工作区文件")}
fn limited()->Failure{git::failure(ErrorCode::ResourceLimit,"工作区文件或路径观察超过安全预算")}
fn check_cancel(cancel:&Cancel)->Result<()> {
    if *cancel.borrow(){Err(git::failure(ErrorCode::Canceled,"查询已取消"))}else{Ok(())}
}
fn id(m:&Metadata)->Identity {(CapMetadataExt::dev(m),CapMetadataExt::ino(m))}
pub(crate) fn plain(m:&fs::Metadata)->bool {
    if m.file_type().is_symlink(){return false;}
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes()&0x400!=0{return false;}
    }
    true
}
fn regular(m:&Metadata,root:Identity)->bool {
    m.is_file()&&CapMetadataExt::nlink(m)==1&&id(m).0==root.0
}
fn same(a:&Metadata,b:&Metadata,root:Identity)->bool {
    regular(a,root)&&regular(b,root)&&id(a)==id(b)&&a.len()==b.len()&&
        a.modified().ok().zip(b.modified().ok()).is_some_and(|(x,y)|x==y)
}
// Linux same-device bind mounts must not be mistaken for ordinary children.
// A missing mount ID is unsupported, never a fallback to device alone.
#[cfg(target_os="linux")]
pub(crate) fn mount_id(file:&fs::File)->Result<u64>{
    use std::os::fd::AsRawFd;
    let mut data=std::mem::MaybeUninit::<libc::statx>::zeroed();
    let rc=unsafe{libc::statx(file.as_raw_fd(),b"\0".as_ptr().cast(),libc::AT_EMPTY_PATH|libc::AT_STATX_SYNC_AS_STAT,
        libc::STATX_MNT_ID,data.as_mut_ptr())};
    if rc!=0{return Err(unsupported());}
    let data=unsafe{data.assume_init()};
    if data.stx_mask&libc::STATX_MNT_ID==0{return Err(unsupported());}
    Ok(data.stx_mnt_id)
}
#[cfg(not(target_os="linux"))]
pub(crate) fn mount_id(_file:&fs::File)->Result<u64>{Ok(0)}
pub(crate) fn dir_mount(dir:&Dir)->Result<u64>{mount_id(&dir.try_clone().map_err(|_|failed())?.into_std_file())}
/// Verify a no-follow-opened metadata file stays within one volume/mount.
pub(crate) fn same_volume_regular_file(parent:&Dir,file:&cap_std::fs::File)->Result<()>{
    let p=parent.dir_metadata().map_err(|_|failed())?;
    let f=file.metadata().map_err(|_|failed())?;
    let std=file.try_clone().map_err(|_|failed())?.into_std();
    if !regular(&f,id(&p))||dir_mount(parent)?!=mount_id(&std)?||!plain(&std.metadata().map_err(|_|failed())?){return Err(unsupported());}
    Ok(())
}
/// Check already no-follow-opened ref namespace children before enumeration.
pub(crate) fn same_volume_directory(parent:&Dir,child:&Dir)->Result<()>{
    let a=parent.dir_metadata().map_err(|_|failed())?;
    let b=child.dir_metadata().map_err(|_|failed())?;
    let std=child.try_clone().map_err(|_|failed())?.into_std_file();
    if !b.is_dir()||id(&a).0!=id(&b).0||dir_mount(parent)?!=dir_mount(child)?||!plain(&std.metadata().map_err(|_|failed())?){
        return Err(unsupported());
    }
    Ok(())
}


fn components(key:&[u8])->Result<Vec<OsString>>{
    let platform=if cfg!(windows){Platform::Windows}else{Platform::Unix};
    backup_manifest::validate_path(key,platform).map_err(|e|if e==backup_manifest::Error::Limit{limited()}else{unsupported()})?;
    let mut out=Vec::new();
    for part in key.split(|b|*b==b'/'){
        #[cfg(unix)]
        {use std::os::unix::ffi::OsStringExt;out.push(OsString::from_vec(part.to_vec()));}
        #[cfg(windows)]
        {
            // Reject potential DOS short-name aliases; the exact-name scan
            // below additionally rejects alternate spellings and case aliases.
            if part.contains(&b'~'){return Err(unsupported());}
            out.push(OsString::from(std::str::from_utf8(part).map_err(|_|unsupported())?));
        }
    }
    Ok(out)
}
fn exact_name(dir:&Dir,name:&OsStr,scan:&mut usize,cancel:&Cancel)->Result<bool>{
    // An OS may resolve alternate case, short name or Unicode normalization.
    // Require a literal directory entry with the exact requested raw name.
    // Budget the scan globally across all path components.
    for entry in dir.entries().map_err(|_|failed())?{
        check_cancel(cancel)?;
        *scan+=1;if *scan>MAX_ENTRIES_SCANNED{return Err(limited());}
        let entry=entry.map_err(|_|failed())?;
        if entry.file_name().as_os_str()==name{return Ok(true);}
    }
    Ok(false)
}
pub(crate) fn open_root(path:&Path)->Result<Dir>{
    if !path.is_absolute()||path.canonicalize().map_err(|_|stale())?!=path{return Err(stale());}
    // An entire volume as worktree is deliberately unsupported; we need a
    // parent capability from which to open the exact root without following.
    let name=path.file_name().ok_or_else(unsupported)?;
    let parent=Dir::open_ambient_dir(path.parent().ok_or_else(unsupported)?,ambient_authority()).map_err(|_|failed())?;
    let before=parent.symlink_metadata(name).map_err(|_|stale())?;
    if !before.is_dir(){return Err(unsupported());}
    let root=parent.open_dir_nofollow(name).map_err(|_|unsupported())?;
    let actual=root.dir_metadata().map_err(|_|failed())?;
    if !actual.is_dir()||id(&actual)!=id(&before)||
        !plain(&root.try_clone().map_err(|_|failed())?.into_std_file().metadata().map_err(|_|failed())?){return Err(stale());}
    Ok(root)
}

/// Internal content and identity only. Debug intentionally omits bytes, paths,
/// hashes, and OS identity. A missing path is not a present empty file.
#[derive(Clone,PartialEq,Eq)]
pub(crate) enum Body { Missing, Regular{bytes:Vec<u8>,digest:[u8;32],mode:Option<u32>,identity:Identity} }
#[derive(Clone,PartialEq,Eq)]
pub(crate) struct Observation { pub(crate) body:Body, key:Vec<u8>, chain:Vec<Identity>, missing_at:Option<usize> }
// Internal equality seal for a freshly recaptured observation. This drops
// the actual bytes (including credential-bearing config). Never serialize,
// log, expose or use these seals as a reusable filesystem authorization.
#[derive(PartialEq,Eq)]
pub(crate) struct ObservationSeal {
    key:Vec<u8>, chain:Vec<Identity>, missing_at:Option<usize>,
    regular:Option<([u8;32],u64,Option<u32>,Identity)>,
}
impl ObservationSeal {
    /// Only the already captured fixed direct config root may be compared
    /// to an independently opened physical metadata identity. No file
    /// bytes, hash, leaf identity or general filesystem capability escapes.
    pub(crate) fn matches_fixed_local_config_root(&self,expected:(u64,u64))->bool{
        self.key.as_slice()==b"config"&&self.chain.as_slice()==[expected]&&self.missing_at.is_none()&&self.regular.is_some()
    }
}
impl Observation {
    // Only the selected ordinary direct reference records are permitted to
    // produce an opaque equality digest. This is never write authorization.
    pub(crate) fn merge_direction_digest(&self)->Result<[u8;32]>{
        if self.key.as_slice()!=b"HEAD"&&!self.key.starts_with(b"refs/heads/"){return Err(unsupported());}
        let Body::Regular{bytes,digest,mode,identity}=&self.body else{return Err(stale());};
        if self.missing_at.is_some()||bytes.len()>512{return Err(unsupported());}
        let mut h=Sha256::new();h.update(b"gitdock/selected-merge-direct-ref/v1");
        h.update((self.key.len() as u64).to_be_bytes());h.update(&self.key);
        for (dev,ino) in &self.chain{h.update(dev.to_be_bytes());h.update(ino.to_be_bytes());}
        h.update(identity.0.to_be_bytes());h.update(identity.1.to_be_bytes());
        h.update(mode.unwrap_or(0).to_be_bytes());h.update(digest);Ok(h.finalize().into())
    }
    pub(crate) fn seal(&self)->ObservationSeal {
        ObservationSeal {
            key:self.key.clone(),chain:self.chain.clone(),missing_at:self.missing_at,
            regular:match &self.body{
                Body::Missing=>None,
                Body::Regular{bytes,digest,mode,identity}=>Some((*digest,bytes.len() as u64,*mode,*identity)),
            },
        }
    }
}
impl fmt::Debug for Observation {
    fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{
        let bytes=match &self.body{Body::Missing=>None,Body::Regular{bytes,..}=>Some(bytes.len())};
        f.debug_struct("Observation").field("byte_count",&bytes).field("depth",&self.chain.len()).finish_non_exhaustive()
    }
}

// Metadata-only observation of an explicitly selected exact relative key.
// No content bytes are read, and the private equality seal is not a write
// permission, global inventory or proof of ignore/semantic Git status.
#[derive(Clone,Copy,PartialEq,Eq)]
pub(crate) enum EntryKind { Missing, Regular, Directory, Unsafe }
#[derive(PartialEq,Eq)]
pub(crate) struct EntryMetadata {
    pub(crate) kind:EntryKind, pub(crate) size:u64,
    key:Vec<u8>,chain:Vec<Identity>,missing_at:Option<usize>,
    leaf:Option<(Identity,u64,Option<fs::Permissions>,Option<std::time::SystemTime>)>,
}
/// Pin the already resolved worktree and both metadata roots. No filesystem
/// matching against displayed paths; use only an index-derived relative key.
/// Ordinary same-device directories are allowed, but metadata directories,
/// reparse points and (Linux) mount crossings are rejected.
pub(crate) struct Reader {root:PathBuf,root_id:Identity,mount:u64,protected:Vec<(PathBuf,Identity)>}
impl Reader {
    pub(crate) fn open(root:&Path,git_dir:&Path,common_dir:&Path)->Result<Self>{
        let dir=open_root(root)?;let root_id=id(&dir.dir_metadata().map_err(|_|failed())?);
        let mount=dir_mount(&dir)?;
        let mut protected:Vec<(PathBuf,Identity)>=Vec::new();
        for path in [git_dir,common_dir]{
            let d=open_root(path)?;let identity=id(&d.dir_metadata().map_err(|_|failed())?);
            if identity==root_id{return Err(unsupported());}
            if !protected.iter().any(|(p,_)|p.as_path()==path){protected.push((path.to_path_buf(),identity));}
        }
        Ok(Self{root:root.to_path_buf(),root_id,mount,protected})
    }
    pub(crate) fn fixed_metadata_root(path:&Path)->Result<Self>{
        let dir=open_root(path)?;let root_id=id(&dir.dir_metadata().map_err(|_|failed())?);
        Ok(Self{root:path.to_path_buf(),root_id,mount:dir_mount(&dir)?,protected:Vec::new()})
    }
    fn root_checked(&self)->Result<Dir>{
        let dir=open_root(&self.root)?;
        if id(&dir.dir_metadata().map_err(|_|failed())?)!=self.root_id||dir_mount(&dir)?!=self.mount{return Err(stale());}
        for (path,expected) in &self.protected{
            if id(&open_root(path)?.dir_metadata().map_err(|_|failed())?)!=*expected{return Err(stale());}
        }
        Ok(dir)
    }
    /// A future raw comparison must be pinned to the same ordinary root
    /// and single metadata identity as its verified staged capture.
    pub(crate) fn require_bound_identity(&self,expected:[(u64,u64);3])->Result<()>{
        if expected[1]!=expected[2]||self.root_id!=expected[0]||self.protected.len()!=1||
            self.protected[0].1!=expected[1]{return Err(stale());}
        self.root_checked()?;Ok(())
    }
    /// Read-only fixed metadata scope bound to an independently opened
    /// physical directory handle. No write, path rebinding or permission.
    pub(crate) fn require_fixed_root_identity(&self,expected:(u64,u64),mount:u64)->Result<()>{
        if !self.protected.is_empty()||self.root_id!=expected||self.mount!=mount{return Err(stale());}
        self.root_checked()?;Ok(())
    }
    /// Separate read-only linked scope. This never substitutes for the
    /// existing direct-only require_bound_identity used by write-capable
    /// candidates. Both distinct metadata identities must be protected.
    pub(crate) fn require_linked_read_identity(&self,expected:[(u64,u64);3])->Result<()>{
        if expected[1]==expected[2]||self.root_id!=expected[0]||self.protected.len()!=2||
            self.protected[0].1!=expected[1]||self.protected[1].1!=expected[2]{return Err(stale());}
        self.root_checked()?;Ok(())
    }
    // OS mount identity is part of an in-memory comparison seal, never a
    // substitute for invoking root_checked/require_bound_identity again.
    pub(crate) fn observed_mount(&self)->u64{self.mount}
    fn is_protected(&self,identity:Identity)->bool{self.protected.iter().any(|(_,x)|*x==identity)}
    fn metadata_once(&self,key:&[u8],parts:&[OsString],cancel:&Cancel)->Result<EntryMetadata>{
        check_cancel(cancel)?;
        let mut dir=self.root_checked()?;let mut chain=vec![self.root_id];let mut scan=0;
        for (i,name) in parts.iter().enumerate(){
            check_cancel(cancel)?;
            let before=match dir.symlink_metadata(name){
                Ok(m)=>m,
                Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(EntryMetadata{kind:EntryKind::Missing,size:0,key:key.to_vec(),chain,missing_at:Some(i),leaf:None}),
                Err(_)=>return Err(failed()),
            };
            let unsafe_entry=|chain:Vec<Identity>|EntryMetadata{kind:EntryKind::Unsafe,size:0,key:key.to_vec(),chain,missing_at:None,
                leaf:Some((id(&before),before.len(),None,None))};
            if !exact_name(&dir,name,&mut scan,cancel)?||self.is_protected(id(&before))||id(&before).0!=self.root_id.0{return Ok(unsafe_entry(chain));}
            if i+1!=parts.len(){
                if !before.is_dir(){return Ok(unsafe_entry(chain));}
                let child=dir.open_dir_nofollow(name).map_err(|_|unsupported())?;
                let actual=child.dir_metadata().map_err(|_|failed())?;
                if !actual.is_dir()||id(&before)!=id(&actual)||self.is_protected(id(&actual))||dir_mount(&child)?!=self.mount||
                    !plain(&child.try_clone().map_err(|_|failed())?.into_std_file().metadata().map_err(|_|failed())?){return Err(unsupported());}
                chain.push(id(&actual));dir=child;continue;
            }
            // Open handles only for metadata and identity; never read data.
            let (kind,opened,standard)=if before.is_dir(){
                let child=dir.open_dir_nofollow(name).map_err(|_|unsupported())?;
                let opened=child.dir_metadata().map_err(|_|failed())?;
                let standard=child.into_std_file();
                if !opened.is_dir(){return Err(stale());}
                (EntryKind::Directory,opened,standard)
            }else if regular(&before,self.root_id){
                let mut opts=OpenOptions::new();opts.read(true).follow(FollowSymlinks::No);
                #[cfg(unix)] {use cap_std::fs::OpenOptionsExt;opts.custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);}
                let f=dir.open_with(name,&opts).map_err(|_|unsupported())?;let opened=f.metadata().map_err(|_|failed())?;
                if !same(&before,&opened,self.root_id){return Err(stale());}
                (EntryKind::Regular,opened,f.into_std())
            }else{return Ok(unsafe_entry(chain));};
            let md=standard.metadata().map_err(|_|failed())?;
            if id(&opened)!=id(&before)||opened.len()!=before.len()||
                opened.modified().ok().zip(before.modified().ok()).is_none_or(|(a,b)|a!=b)||!plain(&md)||mount_id(&standard)?!=self.mount{return Err(stale());}
            let after=dir.symlink_metadata(name).map_err(|_|stale())?;
            if id(&after)!=id(&opened)||after.len()!=opened.len()||
                after.modified().ok().zip(opened.modified().ok()).is_none_or(|(a,b)|a!=b){return Err(stale());}
            return Ok(EntryMetadata{kind,size:if kind==EntryKind::Regular{opened.len()}else{0},key:key.to_vec(),chain,missing_at:None,
                leaf:Some((id(&opened),opened.len(),Some(md.permissions()),md.modified().ok()))});
        }
        Err(unsupported())
    }
    pub(crate) fn observe_entry_metadata(&self,key:&[u8],cancel:&Cancel)->Result<EntryMetadata>{
        let parts=components(key)?;let before=self.metadata_once(key,&parts,cancel)?;
        if before!=self.metadata_once(key,&parts,cancel)?{return Err(stale());}
        self.root_checked()?;check_cancel(cancel)?;Ok(before)
    }
    fn read_once(&self,key:&[u8],parts:&[OsString],byte_limit:u64,absent_only:bool,
        scan:&mut usize,cancel:&Cancel)->Result<Observation>{
        self.read_once_policy(key,parts,byte_limit,absent_only,false,scan,cancel)
    }
    fn read_once_policy(&self,key:&[u8],parts:&[OsString],byte_limit:u64,absent_only:bool,require_owner:bool,
        scan:&mut usize,cancel:&Cancel)->Result<Observation>{
        check_cancel(cancel)?;
        let mut dir=self.root_checked()?;let mut chain=vec![self.root_id];
        // The opt-in embedded-module profile binds actual opened handles;
        // existing ordinary read-only callers retain their existing policy.
        let owner=|m:&fs::Metadata|->Result<()>{
            if !require_owner{return Ok(());}
            #[cfg(target_os="linux")]{
                use std::os::unix::fs::MetadataExt;
                if m.uid()!=unsafe{libc::geteuid()}||m.mode()&0o022!=0{return Err(unsupported());}Ok(())
            }
            #[cfg(not(target_os="linux"))]{let _=m;Err(unsupported())}
        };
        if require_owner{owner(&dir.try_clone().map_err(|_|failed())?.into_std_file().metadata().map_err(|_|failed())?)?;}
        for (i,name) in parts.iter().enumerate(){
            check_cancel(cancel)?;
            let before=match dir.symlink_metadata(name){
                Ok(m)=>m,
                Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(Observation{body:Body::Missing,key:key.to_vec(),chain,missing_at:Some(i)}),
                Err(_)=>return Err(failed()),
            };
            // Absence-only observations must never open or read a present
            // attribute file, including an empty file, alias or special type.
            if absent_only&&i+1==parts.len(){return Err(unsupported());}
            if !exact_name(&dir,name,scan,cancel)?||self.is_protected(id(&before))||id(&before).0!=self.root_id.0{return Err(unsupported());}
            if i+1!=parts.len(){
                if !before.is_dir(){return Err(unsupported());}
                let child=dir.open_dir_nofollow(name).map_err(|_|unsupported())?;
                let actual=child.dir_metadata().map_err(|_|failed())?;
                if !actual.is_dir()||id(&before)!=id(&actual)||self.is_protected(id(&actual))||dir_mount(&child)?!=self.mount||
                    !plain(&child.try_clone().map_err(|_|failed())?.into_std_file().metadata().map_err(|_|failed())?){return Err(unsupported());}
                if require_owner{owner(&child.try_clone().map_err(|_|failed())?.into_std_file().metadata().map_err(|_|failed())?)?;}
                chain.push(id(&actual));dir=child;continue;
            }
            if !regular(&before,self.root_id){return Err(unsupported());}
            if before.len()>byte_limit{return Err(limited());}
            let mut opts=OpenOptions::new();opts.read(true).follow(FollowSymlinks::No);
            #[cfg(unix)]
            {use cap_std::fs::OpenOptionsExt;opts.custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);}
            let mut file=dir.open_with(name,&opts).map_err(|_|unsupported())?;
            let opened=file.metadata().map_err(|_|failed())?;
            if !same(&before,&opened,self.root_id){return Err(stale());}
            let standard=file.try_clone().map_err(|_|failed())?.into_std();
            let md=standard.metadata().map_err(|_|failed())?;
            if !plain(&md)||mount_id(&standard)?!=self.mount{return Err(unsupported());}
            owner(&md)?;
            #[cfg(unix)]
            let mode={use std::os::unix::fs::PermissionsExt;Some(md.permissions().mode()&0o7777)};
            #[cfg(windows)]
            let mode=None; // do not synthesize Git executable bits from NTFS
            let mut bytes=Vec::with_capacity(opened.len() as usize);let mut hash=Sha256::new();let mut buf=[0u8;32*1024];
            loop{
                check_cancel(cancel)?;
                let n=file.read(&mut buf).map_err(|_|failed())?;if n==0{break;}
                if bytes.len()+n>byte_limit as usize{return Err(limited());}
                bytes.extend_from_slice(&buf[..n]);hash.update(&buf[..n]);
            }
            if bytes.len() as u64!=opened.len()||!same(&opened,&file.metadata().map_err(|_|failed())?,self.root_id)||
                !same(&opened,&dir.symlink_metadata(name).map_err(|_|stale())?,self.root_id){return Err(stale());}
            if require_owner{let after=standard.metadata().map_err(|_|failed())?;owner(&after)?;if after.permissions()!=md.permissions(){return Err(stale());}}
            check_cancel(cancel)?;
            return Ok(Observation{body:Body::Regular{bytes,digest:hash.finalize().into(),mode,identity:id(&opened)},key:key.to_vec(),chain,missing_at:None});
        }
        Err(unsupported())
    }
    /// Double observation via freshly opened capabilities; compare exact
    /// bytes, identity, mode and parent IDs, not timestamps/digests alone.
    /// This detects common concurrent edits/replacements but cannot exclude
    /// external ABA or provide write-lock semantics. Reads may update atime.
    fn capture_with_limit(&self,key:&[u8],byte_limit:u64,cancel:&Cancel)->Result<Observation>{
        let parts=components(key)?;
        let mut scan=0;let first=self.read_once(key,&parts,byte_limit,false,&mut scan,cancel)?;
        let mut scan=0;let again=self.read_once(key,&parts,byte_limit,false,&mut scan,cancel)?;
        if first!=again{return Err(stale());}
        self.root_checked()?;check_cancel(cancel)?;Ok(first)
    }
    /// Narrow bounded read-only selected direct reference, all supported OS.
    pub(crate) fn capture_merge_direct_ref(&self,key:&[u8],cancel:&Cancel)->Result<Observation>{
        if key!=b"HEAD"&&!key.starts_with(b"refs/heads/"){return Err(unsupported());}
        self.capture_with_limit(key,512,cancel)
    }
    /// Specific Linux embedded-module read profile: actual opened root,
    /// intermediate dirs and leaf must be current-owner, not shared writable.
    /// The caller supplies the stricter per-object/total bound.
    #[cfg(target_os="linux")]
    pub(crate) fn capture_owned_bounded(&self,key:&[u8],byte_limit:u64,cancel:&Cancel)->Result<Observation>{
        let parts=components(key)?;let limit=byte_limit.min(MAX_BYTES);
        let mut scan=0;let first=self.read_once_policy(key,&parts,limit,false,true,&mut scan,cancel)?;
        let mut scan=0;let again=self.read_once_policy(key,&parts,limit,false,true,&mut scan,cancel)?;
        if first!=again{return Err(stale());}self.root_checked()?;check_cancel(cancel)?;Ok(first)
    }
    pub(crate) fn capture(&self,key:&[u8],cancel:&Cancel)->Result<Observation>{
        self.capture_with_limit(key,MAX_BYTES,cancel)
    }
    pub(crate) fn recheck(&self,key:&[u8],observed:&Observation,cancel:&Cancel)->Result<()> {
        if key!=observed.key.as_slice()||self.capture(key,cancel)?!=*observed{return Err(stale());}Ok(())
    }
}

/// First supported source-attribute profile: every applicable live
/// .gitattributes and local info/attributes is absent. A missing live
/// attribute file can fall back to the index; this evidence alone is not
/// policy success. The caller must independently verify exact private index
/// attribute sources, evaluate all relevant attrs and recheck this evidence.
/// Do not read, copy or interpret any present live attribute file.
pub(crate) struct AttributeAbsence {
    worktree:Reader, metadata:Reader,
    keys:Vec<Vec<u8>>, observations:Vec<Observation>,
}
impl AttributeAbsence {
    fn keys_for(key:&[u8])->Result<Vec<Vec<u8>>>{
        components(key)?;
        let parts=key.split(|b|*b==b'/').collect::<Vec<_>>();
        if parts.len()>MAX_ATTRIBUTE_DEPTH{return Err(limited());}
        if parts.last().is_some_and(|p|p.eq_ignore_ascii_case(b".gitattributes")){
            return Err(unsupported());
        }
        let mut keys=vec![b".gitattributes".to_vec()];let mut prefix=Vec::new();
        for part in &parts[..parts.len()-1]{
            prefix.extend_from_slice(part);prefix.push(b'/');
            let mut next=prefix.clone();next.extend_from_slice(b".gitattributes");
            components(&next)?;keys.push(next);
        }
        Ok(keys)
    }
    fn pass(worktree:&Reader,metadata:&Reader,keys:&[Vec<u8>],cancel:&Cancel)
        ->Result<Vec<Observation>>{
        // One shared scan budget per pass across all ancestors and metadata;
        // repeated deep paths cannot each consume a fresh directory budget.
        let mut scan=0;let mut observations=Vec::with_capacity(keys.len()+2);
        for key in keys{
            let parts=components(key)?;
            observations.push(worktree.read_once(key,&parts,0,true,&mut scan,cancel)?);
        }
        // Fixed metadata names only; no arbitrary .git content access.
        for key in [b"info/attributes".as_slice(),b"commondir"]{
            let parts=components(key)?;
            observations.push(metadata.read_once(key,&parts,0,true,&mut scan,cancel)?);
        }
        worktree.root_checked()?;metadata.root_checked()?;check_cancel(cancel)?;
        Ok(observations)
    }
    pub(crate) fn capture(root:&Path,git_dir:&Path,common_dir:&Path,key:&[u8],cancel:&Cancel)
        ->Result<Self>{
        if git_dir!=common_dir{return Err(unsupported());}
        let keys=Self::keys_for(key)?;
        let worktree=Reader::open(root,git_dir,common_dir)?;
        let dir=open_root(git_dir)?;
        let root_id=id(&dir.dir_metadata().map_err(|_|failed())?);
        let metadata=Reader{root:git_dir.to_path_buf(),root_id,mount:dir_mount(&dir)?,protected:Vec::new()};
        let observations=Self::pass(&worktree,&metadata,&keys,cancel)?;
        if Self::pass(&worktree,&metadata,&keys,cancel)?!=observations{return Err(stale());}
        Ok(Self{worktree,metadata,keys,observations})
    }
    pub(crate) fn seal(&self)->(u64,u64,Vec<ObservationSeal>){
        (self.worktree.mount,self.metadata.mount,self.observations.iter().map(Observation::seal).collect())
    }
    pub(crate) fn keys(&self)->&[Vec<u8>]{&self.keys}
    pub(crate) fn recheck(&self,cancel:&Cancel)->Result<()>{
        // An unsupported replacement after proven absence is stale evidence,
        // not a reason to fall back to reading the replacement.
        let pass=||Self::pass(&self.worktree,&self.metadata,&self.keys,cancel)
            .map_err(|e|if e.code==ErrorCode::Unsupported as i32{stale()}else{e});
        if pass()?!=self.observations||pass()?!=self.observations{return Err(stale());}
        Ok(())
    }
}

#[cfg(unix)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum XdgSelection {
    Unset,
    Empty,
    ExplicitDefault,
}

#[cfg(unix)]
fn ambient_override(name: &[u8]) -> bool {
    // Reject the presence of Git and loader overrides, including empty
    // values. This list describes our supported initial environment profile.
    // The installation still requires trusted loader and dependency state.
    [b"GIT_".as_slice(), b"LD_", b"DYLD_", b"_RLD", b"LDR_"]
        .iter().any(|prefix| name.get(..prefix.len())
            .is_some_and(|actual| actual.eq_ignore_ascii_case(prefix)))
        // glibc can load character-set conversion modules after startup.
        || [b"LIBPATH".as_slice(), b"SHLIB_PATH", b"GLIBC_TUNABLES", b"GCONV_PATH"]
            .iter().any(|key| name.eq_ignore_ascii_case(key))
}

/// POSIX user-scope absence for a caller-approved home directory. The
/// environment snapshot is supplied by the caller, never queried by Git.
/// System scope and the actual Git installation still need separate proof.
#[cfg(unix)]
pub(crate) struct UserSourceAbsence {
    reader: Reader,
    observations: [Observation; 3],
}

#[cfg(unix)]
impl UserSourceAbsence {
    fn check_environment(
        approved_home: &Path,
        environment: impl IntoIterator<Item = (OsString, OsString)>,
    ) -> Result<XdgSelection> {
        let mut home = None;
        let mut xdg = None;
        for (name, value) in environment {
            use std::os::unix::ffi::OsStrExt;
            let name = name.as_bytes();
            if ambient_override(name) {
                return Err(unsupported());
            }
            let slot = match name {
                b"HOME" => &mut home,
                b"XDG_CONFIG_HOME" => &mut xdg,
                _ => continue,
            };
            if slot.replace(value).is_some() {
                return Err(unsupported());
            }
        }
        if home.as_deref() != Some(approved_home.as_os_str()) {
            return Err(unsupported());
        }
        let default_xdg = approved_home.join(".config");
        match xdg.as_deref() {
            None => Ok(XdgSelection::Unset),
            Some(value) if value.is_empty() => Ok(XdgSelection::Empty),
            Some(value) if value == default_xdg.as_os_str() => Ok(XdgSelection::ExplicitDefault),
            Some(_) => Err(unsupported()),
        }
    }

    fn observe(reader: &Reader, cancel: &Cancel) -> Result<[Observation; 3]> {
        let mut scan = 0;
        let mut absent = |key: &[u8]| {
            reader.read_once(key, &components(key)?, 0, true, &mut scan, cancel)
        };
        // Check both potential global config sources, even if one exists.
        // Any present entry is rejected before opening its contents. The
        // default attributes path matters even with no global config file.
        let observations = [
            absent(b".gitconfig")?,
            absent(b".config/git/config")?,
            absent(b".config/git/attributes")?,
        ];
        reader.root_checked()?;
        check_cancel(cancel)?;
        Ok(observations)
    }

    pub(crate) fn capture(
        approved_home: &Path,
        environment: impl IntoIterator<Item = (OsString, OsString)>,
        cancel: &Cancel,
    ) -> Result<Self> {
        check_cancel(cancel)?;
        Self::check_environment(approved_home, environment)?;
        Self::capture_home(approved_home, cancel)
    }

    fn capture_home(approved_home: &Path, cancel: &Cancel) -> Result<Self> {
        let directory = open_root(approved_home)?;
        let reader = Reader {
            root: approved_home.to_path_buf(),
            root_id: id(&directory.dir_metadata().map_err(|_| failed())?),
            mount: dir_mount(&directory)?,
            protected: Vec::new(),
        };
        let observations = Self::observe(&reader, cancel)?;
        if Self::observe(&reader, cancel)? != observations {
            return Err(stale());
        }
        Ok(Self { reader, observations })
    }

    pub(crate) fn recheck(
        &self,
        environment: impl IntoIterator<Item = (OsString, OsString)>,
        cancel: &Cancel,
    ) -> Result<()> {
        check_cancel(cancel)?;
        Self::check_environment(&self.reader.root, environment).map_err(ambient_stale)?;
        self.recheck_home(cancel)
    }

    fn recheck_home(&self, cancel: &Cancel) -> Result<()> {
        let observe = || Self::observe(&self.reader, cancel).map_err(ambient_stale);
        if observe()? != self.observations || observe()? != self.observations {
            return Err(stale());
        }
        Ok(())
    }
}

/// Path evidence for a specific, independently attested POSIX Git install.
/// The profile must come from trusted build/installation metadata, including
/// the exact executable location, its digest and both literal system lookup
/// paths after Git's prefix expansion, before resolving filesystem aliases.
/// A profile may not replace a symlinked lookup path with its target.
/// Neither a version string, binary digest alone,
/// runtime prefix guess, nor output from ambient Git attests the mapping.
/// Fields stay private: there is no user/env/IPC supplied profile constructor.
/// Production profile registration and verification are future work.
#[cfg(unix)]
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct AttestedSystemLayout {
    executable: PathBuf,
    executable_sha256: [u8; 32],
    config: SystemSourcePath,
    attributes: SystemSourcePath,
}

// This constructor is compiled only into the Linux test harness. The
// Python fixture builder supplies its fresh install root and binary digest.
#[cfg(all(test, target_os = "linux"))]
impl AttestedSystemLayout {
    pub(crate) fn for_static_build_fixture(
        executable: PathBuf, digest: [u8; 32], config: &Path, attributes: &Path,
    ) -> Self {
        use std::os::unix::ffi::OsStrExt;

        fn source(path: &Path) -> SystemSourcePath {
            assert!(path.is_absolute());
            SystemSourcePath {
                anchor: path.parent().unwrap().to_path_buf(),
                key: path.file_name().unwrap().as_bytes().to_vec(),
            }
        }
        assert!(executable.is_absolute());
        Self {
            executable,
            executable_sha256: digest,
            config: source(config),
            attributes: source(attributes),
        }
    }
}

#[cfg(unix)]
#[derive(Clone, PartialEq, Eq)]
struct SystemSourcePath {
    anchor: PathBuf,
    key: Vec<u8>,
}

#[cfg(unix)]
impl SystemSourcePath {
    fn absolute_path(&self) -> Result<PathBuf> {
        let parts = components(&self.key)?;
        if parts.len() > MAX_ATTRIBUTE_DEPTH {
            return Err(limited());
        }
        if !self.anchor.is_absolute() {
            return Err(unsupported());
        }
        let mut path = self.anchor.clone();
        for part in parts {
            path.push(part);
        }
        Ok(path)
    }
}

// Read only the explicitly approved binary; keep no executable bytes in
// memory after hashing a chunk. This first profile excludes symlink,
// hardlink, privilege-bit and non-ordinary binaries. The bound does not
// change any of the existing worktree, config or attribute byte budgets.
#[cfg(unix)]
const MAX_SYSTEM_EXECUTABLE_BYTES: u64 = 64 * 1024 * 1024;

#[cfg(unix)]
#[derive(PartialEq, Eq)]
struct ExecutableSeal {
    identity: Identity,
    mode: u32,
    len: u64,
    digest: [u8; 32],
}

#[cfg(unix)]
fn open_system_anchor(path: &Path) -> Result<Reader> {
    let directory = open_root(path)?;
    Ok(Reader {
        root: path.to_path_buf(),
        root_id: id(&directory.dir_metadata().map_err(|_| failed())?),
        mount: dir_mount(&directory)?,
        protected: Vec::new(),
    })
}

#[cfg(unix)]
fn observe_system_executable(
    reader: &Reader,
    name: &OsStr,
    scan: &mut usize,
    cancel: &Cancel,
) -> Result<ExecutableSeal> {
    use cap_std::fs::OpenOptionsExt;
    use std::os::unix::fs::PermissionsExt;

    check_cancel(cancel)?;
    let directory = reader.root_checked()?;
    let before = directory.symlink_metadata(name).map_err(|_| stale())?;
    if !regular(&before, reader.root_id) ||
        !exact_name(&directory, name, scan, cancel)? {
        return Err(unsupported());
    }
    if before.len() == 0 {
        return Err(unsupported());
    }
    if before.len() > MAX_SYSTEM_EXECUTABLE_BYTES {
        return Err(limited());
    }
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
    let mut file = directory.open_with(name, &options).map_err(|_| unsupported())?;
    let opened = file.metadata().map_err(|_| failed())?;
    if !same(&before, &opened, reader.root_id) {
        return Err(stale());
    }
    let standard = file.try_clone().map_err(|_| failed())?.into_std();
    let metadata = standard.metadata().map_err(|_| failed())?;
    let mode = metadata.permissions().mode() & 0o7777;
    if !plain(&metadata) || mount_id(&standard)? != reader.mount ||
        mode & 0o111 == 0 || mode & 0o7000 != 0 {
        return Err(unsupported());
    }

    let mut digest = Sha256::new();
    let mut length = 0u64;
    let mut buffer = [0u8; 32 * 1024];
    loop {
        check_cancel(cancel)?;
        let count = file.read(&mut buffer).map_err(|_| failed())?;
        if count == 0 {
            break;
        }
        length += count as u64;
        if length > MAX_SYSTEM_EXECUTABLE_BYTES {
            return Err(limited());
        }
        digest.update(&buffer[..count]);
    }
    if length != opened.len() ||
        !same(&opened, &file.metadata().map_err(|_| failed())?, reader.root_id) ||
        !same(&opened, &directory.symlink_metadata(name).map_err(|_| stale())?, reader.root_id) ||
        standard.metadata().map_err(|_| failed())?.permissions().mode() & 0o7777 != mode {
        return Err(stale());
    }
    reader.root_checked()?;
    check_cancel(cancel)?;
    Ok(ExecutableSeal {
        identity: id(&opened), mode, len: length, digest: digest.finalize().into(),
    })
}

/// System config and attribute absence at separately attested locations.
/// Environment routing and trusted loader/dependency state need independent
/// verification before combining this evidence with user/local observations.
/// Unknown, moved or modified installations cannot acquire this evidence.
#[cfg(unix)]
pub(crate) struct SystemSourceAbsence {
    layout: AttestedSystemLayout,
    executable_parent: Reader,
    executable_name: OsString,
    config: Reader,
    attributes: Reader,
    observed: (ExecutableSeal, [Observation; 2]),
}

#[cfg(unix)]
impl SystemSourceAbsence {
    fn observe(
        layout: &AttestedSystemLayout,
        executable_parent: &Reader,
        executable_name: &OsStr,
        config: &Reader,
        attributes: &Reader,
        cancel: &Cancel,
    ) -> Result<(ExecutableSeal, [Observation; 2])> {
        let mut scan = 0;
        let observed = observe_system_executable(executable_parent, executable_name, &mut scan, cancel)?;
        if observed.digest != layout.executable_sha256 {
            return Err(unsupported());
        }
        let config_observation = config.read_once(
            &layout.config.key, &components(&layout.config.key)?, 0, true, &mut scan, cancel)?;
        let attribute_observation = attributes.read_once(
            &layout.attributes.key, &components(&layout.attributes.key)?, 0, true, &mut scan, cancel)?;
        executable_parent.root_checked()?;
        config.root_checked()?;
        attributes.root_checked()?;
        check_cancel(cancel)?;
        Ok((observed, [config_observation, attribute_observation]))
    }

    pub(crate) fn capture(
        executable: &Path,
        layout: Option<&AttestedSystemLayout>,
        cancel: &Cancel,
    ) -> Result<Self> {
        check_cancel(cancel)?;
        let layout = layout.ok_or_else(unsupported)?;
        // Bind an exact installed path, including for relocatable Git.
        // No rebasing from the executable location or deriving defaults.
        if executable.as_os_str() != layout.executable.as_os_str() ||
            !executable.is_absolute() {
            return Err(unsupported());
        }
        let config_path = layout.config.absolute_path()?;
        let attribute_path = layout.attributes.absolute_path()?;
        if config_path == attribute_path || config_path == executable || attribute_path == executable {
            return Err(unsupported());
        }
        let executable_name = executable.file_name().ok_or_else(unsupported)?.to_os_string();
        let executable_parent = open_system_anchor(executable.parent().ok_or_else(unsupported)?)?;
        let config = open_system_anchor(&layout.config.anchor)?;
        let attributes = open_system_anchor(&layout.attributes.anchor)?;
        let observe = || Self::observe(layout, &executable_parent, &executable_name,
            &config, &attributes, cancel);
        let observed = observe()?;
        if observe()? != observed {
            return Err(stale());
        }
        Ok(Self {
            layout: layout.clone(), executable_parent, executable_name, config, attributes, observed,
        })
    }

    pub(crate) fn recheck(
        &self,
        executable: &Path,
        layout: Option<&AttestedSystemLayout>,
        cancel: &Cancel,
    ) -> Result<()> {
        check_cancel(cancel)?;
        if layout != Some(&self.layout) ||
            executable.as_os_str() != self.layout.executable.as_os_str() {
            return Err(stale());
        }
        let observe = || Self::observe(
            &self.layout, &self.executable_parent, &self.executable_name,
            &self.config, &self.attributes, cancel,
        ).map_err(|error| {
            if error.code == ErrorCode::Unsupported as i32 { stale() } else { error }
        });
        if observe()? != self.observed || observe()? != self.observed {
            return Err(stale());
        }
        Ok(())
    }
}

#[cfg(unix)]
fn ambient_stale(error: Failure) -> Failure {
    if error.code == ErrorCode::Unsupported as i32 { stale() } else { error }
}

/// Combined absence evidence for an approved home and an independently
/// attested Git installation. A trusted internal caller supplies a new
/// environment snapshot at each invocation of the sampler. Do not persist the
/// snapshot or expose its values. The filesystem checks use the same accepted
/// environment selection and recheck it at both ends of each observation.
/// This evidence still needs the repository-specific policy and observations.
#[cfg(unix)]
pub(crate) struct AmbientSourceAbsence {
    user: UserSourceAbsence,
    system: SystemSourceAbsence,
    xdg: XdgSelection,
}

#[cfg(unix)]
impl AmbientSourceAbsence {
    pub(crate) fn capture<I>(
        approved_home: &Path,
        executable: &Path,
        layout: Option<&AttestedSystemLayout>,
        mut sample: impl FnMut() -> I,
        cancel: &Cancel,
    ) -> Result<Self>
    where
        I: IntoIterator<Item = (OsString, OsString)>,
    {
        check_cancel(cancel)?;
        let layout = layout.ok_or_else(unsupported)?;
        if executable.as_os_str() != layout.executable.as_os_str() {
            return Err(unsupported());
        }
        let xdg = UserSourceAbsence::check_environment(approved_home, sample())?;
        let user = UserSourceAbsence::capture_home(approved_home, cancel)?;
        let system = SystemSourceAbsence::capture(executable, Some(layout), cancel)?;
        user.recheck_home(cancel)?;
        let proof = Self { user, system, xdg };
        proof.check_sample(sample(), cancel)?;
        Ok(proof)
    }

    fn check_sample(
        &self,
        environment: impl IntoIterator<Item = (OsString, OsString)>,
        cancel: &Cancel,
    ) -> Result<()> {
        check_cancel(cancel)?;
        let xdg = UserSourceAbsence::check_environment(&self.user.reader.root, environment)
            .map_err(ambient_stale)?;
        if xdg != self.xdg {
            return Err(stale());
        }
        check_cancel(cancel)
    }

    pub(crate) fn recheck<I>(
        &self,
        executable: &Path,
        layout: Option<&AttestedSystemLayout>,
        mut sample: impl FnMut() -> I,
        cancel: &Cancel,
    ) -> Result<()>
    where
        I: IntoIterator<Item = (OsString, OsString)>,
    {
        self.check_sample(sample(), cancel)?;
        self.user.recheck_home(cancel)?;
        self.system.recheck(executable, layout, cancel)?;
        self.user.recheck_home(cancel)?;
        self.check_sample(sample(), cancel)
    }
}

/// Observe only the fixed local config file in an already resolved, ordinary
/// Git metadata root. No arbitrary metadata paths, includes, Git invocation,
/// interpretation of effective config, or authorization. Source config may
/// contain credentials: keep its bytes internal and never format or persist
/// them in a report. A future caller must establish trust, recheck repo/index
/// identity and separately account for global/system/attribute configuration.
pub(crate) struct LocalConfigObservation {reader:Reader,observed:Observation,first_commit:Option<(Observation,Observation,Observation)>}

impl LocalConfigObservation {
    fn guard(reader:&Reader,cancel:&Cancel)->Result<()>{
        check_cancel(cancel)?;
        let dir=reader.root_checked()?;
        for name in ["config.lock","config.worktree","commondir"]{
            match dir.symlink_metadata(name){
                Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
                Ok(_) if name=="config.lock"=>return Err(git::failure(ErrorCode::Busy,"Git 配置被占用；不会自动移除锁")),
                Ok(_)=>return Err(unsupported()),
                Err(_)=>return Err(failed()),
            }
        }
        Ok(())
    }
    pub(crate) fn capture(git_dir:&Path,common_dir:&Path,cancel:&Cancel)->Result<Self>{
        // Initial implementation excludes linked worktrees and per-worktree
        // configs entirely. Never infer defaults from an absent config.
        check_cancel(cancel)?;
        if git_dir!=common_dir{return Err(unsupported());}
        let dir=open_root(git_dir)?;
        let root_id=id(&dir.dir_metadata().map_err(|_|failed())?);
        let mount=dir_mount(&dir)?;
        // This capability and its generic reader stay private to this
        // wrapper. Only fixed "config" can be read through this API.
        let reader=Reader{root:git_dir.to_path_buf(),root_id,mount,protected:Vec::new()};
        Self::guard(&reader,cancel)?;
        let observed=reader.capture_with_limit(b"config",MAX_LOCAL_CONFIG_BYTES,cancel)?;
        if !matches!(&observed.body,Body::Regular{bytes,..} if !bytes.is_empty()){return Err(unsupported());}
        Self::guard(&reader,cancel)?;
        Ok(Self{reader,observed,first_commit:None})
    }
    // Opt-in GD223 direct-only observation. Match original native identity
    // while opening the fixed metadata root and while reading each leaf,
    // not merely canonical path before/after a separate capture.
    pub(crate) fn capture_first_commit(root:&Path,git_dir:&Path,common:&Path,expected:[Identity;3],
        config_identity:Identity,config_digest:&[u8],oid:&str,cancel:&Cancel)->Result<Self>{
        if !cfg!(target_os="linux")||git_dir!=common||git_dir!=root.join(".git").as_path()||expected[0]==expected[1]||expected[1]!=expected[2]||config_digest.len()!=32||!matches!(oid.len(),40|64)||!oid.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))||oid.bytes().all(|b|b==b'0'){return Err(unsupported());}
        check_cancel(cancel)?;
        let dir=open_root(git_dir)?;
        if id(&dir.dir_metadata().map_err(|_|failed())?)!=expected[1]||id(&open_root(root)?.dir_metadata().map_err(|_|failed())?)!=expected[0]{return Err(stale());}
        let reader=Reader{root:git_dir.to_path_buf(),root_id:expected[1],mount:dir_mount(&dir)?,protected:vec![(root.to_path_buf(),expected[0])]};
        Self::guard(&reader,cancel)?;
        let head=reader.capture_with_limit(b"HEAD",256,cancel)?;
        let branch=reader.capture_with_limit(b"refs/heads/main",256,cancel)?;
        if !matches!(&head.body,Body::Regular{bytes,..} if bytes==b"ref: refs/heads/main\n")||
           !matches!(&branch.body,Body::Regular{bytes,..} if bytes==format!("{oid}\n").as_bytes()){return Err(stale());}
        let observed=reader.capture_with_limit(b"config",MAX_LOCAL_CONFIG_BYTES,cancel)?;
        if !matches!(&observed.body,Body::Regular{bytes,digest,identity,..} if !bytes.is_empty()&&*identity==config_identity&&digest.as_slice()==config_digest){return Err(stale());}
        // Exact ordinary first commit must still be a loose local object.
        // Do not ask Git to follow the source object graph or alternates.
        let object_key=format!("objects/{}/{}",&oid[..2],&oid[2..]);
        let object=reader.capture_with_limit(object_key.as_bytes(),128*1024,cancel)?;
        if !matches!(&object.body,Body::Regular{bytes,..} if !bytes.is_empty()){return Err(stale());}
        let result=Self{reader,observed,first_commit:Some((head,branch,object))};
        result.recheck(cancel)?;Ok(result)
    }
    // Decode only the already bound private copy. Reject trailing data,
    // malformed size headers or expansion beyond the small commit budget.
    #[cfg(target_os="linux")]
    pub(crate) fn first_commit_bytes(&self)->Result<Vec<u8>>{
        use miniz_oxide::inflate::{TINFLStatus,core::{decompress,DecompressorOxide,inflate_flags}};
        let Some((_,_,object))=&self.first_commit else{return Err(unsupported());};
        let Body::Regular{bytes,..}=&object.body else{return Err(stale());};
        const MAX:usize=128*1024;
        let mut state=DecompressorOxide::new();let mut decoded=vec![0u8;MAX+64];
        let flags=inflate_flags::TINFL_FLAG_PARSE_ZLIB_HEADER|inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
        let(status,consumed,written)=decompress(&mut state,bytes,&mut decoded,0,flags);
        if status==TINFLStatus::HasMoreOutput{return Err(limited());}
        if status!=TINFLStatus::Done||consumed!=bytes.len()||written>decoded.len(){return Err(stale());}
        decoded.truncate(written);let split=decoded.iter().position(|b|*b==0).ok_or_else(stale)?;
        let length=std::str::from_utf8(decoded[..split].strip_prefix(b"commit ").ok_or_else(stale)?).map_err(|_|stale())?;
        if length.is_empty()||length.len()>6||(length.len()>1&&length.starts_with('0'))||!length.bytes().all(|b|b.is_ascii_digit()){return Err(stale());}
        let n=length.parse::<usize>().map_err(|_|stale())?;
        if n>MAX||decoded.len()-split-1!=n{return Err(stale());}Ok(decoded.split_off(split+1))
    }
    // The GD223 loose-object decoder is supported only by the Linux-bound
    // observation path. Other targets must not link the Linux-only crate or
    // acquire an alternate decoding/reading capability.
    #[cfg(not(target_os="linux"))]
    pub(crate) fn first_commit_bytes(&self)->Result<Vec<u8>>{Err(unsupported())}
    pub(crate) fn seal(&self)->(u64,ObservationSeal){
        (self.reader.mount,self.observed.seal())
    }
    pub(crate) fn bytes(&self)->Result<&[u8]>{
        match &self.observed.body{Body::Regular{bytes,..}=>Ok(bytes),Body::Missing=>Err(unsupported())}
    }
    pub(crate) fn recheck(&self,cancel:&Cancel)->Result<()>{
        Self::guard(&self.reader,cancel)?;
        let current=self.reader.capture_with_limit(b"config",MAX_LOCAL_CONFIG_BYTES,cancel)?;
        if current!=self.observed{return Err(stale());}
        if let Some((head,branch,object))=&self.first_commit{
            if &self.reader.capture_with_limit(b"HEAD",256,cancel)?!=head||
               &self.reader.capture_with_limit(b"refs/heads/main",256,cancel)?!=branch||
               &self.reader.capture_with_limit(&object.key,128*1024,cancel)?!=object{return Err(stale());}
        }
        Self::guard(&self.reader,cancel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture()->(tempfile::TempDir,PathBuf,Reader){
        let temp=tempfile::tempdir().unwrap();let root=temp.path().join("repo");
        fs::create_dir(&root).unwrap();fs::create_dir(root.join(".git")).unwrap();
        let root=root.canonicalize().unwrap();let reader=Reader::open(&root,&root.join(".git"),&root.join(".git")).unwrap();
        (temp,root,reader)
    }
    #[cfg(unix)]
    #[test]
    fn system_sources_bind_exact_attested_binary_and_independent_absence() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let bin = root.join("prefix/bin");
        let config_anchor = root.join("separate-config");
        let attributes_anchor = root.join("prefix/share");
        for directory in [&bin, &config_anchor, &attributes_anchor] {
            fs::create_dir_all(directory).unwrap();
        }
        let binary = bin.join("git");
        let contents = b"fixture binary identity, never executed";
        fs::write(&binary, contents).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();
        let layout = AttestedSystemLayout {
            executable: binary.clone(),
            executable_sha256: Sha256::digest(contents).into(),
            config: SystemSourcePath { anchor: config_anchor.clone(), key: b"settings/gitconfig".to_vec() },
            attributes: SystemSourcePath { anchor: attributes_anchor.clone(), key: b"git/attributes".to_vec() },
        };
        let (_sender, cancel) = tokio::sync::watch::channel(false);
        let capture = || SystemSourceAbsence::capture(&binary, Some(&layout), &cancel);
        let mtime = fs::metadata(&binary).unwrap().modified().unwrap();
        let proof = capture().unwrap();
        proof.recheck(&binary, Some(&layout), &cancel).unwrap();
        assert_eq!(fs::read(&binary).unwrap(), contents);
        assert_eq!(fs::metadata(&binary).unwrap().modified().unwrap(), mtime);

        assert!(matches!(SystemSourceAbsence::capture(&binary, None, &cancel),
            Err(f) if f.code == ErrorCode::Unsupported as i32));
        let relocated = bin.join("moved-git");
        fs::copy(&binary, &relocated).unwrap();
        assert!(matches!(SystemSourceAbsence::capture(&relocated, Some(&layout), &cancel),
            Err(f) if f.code == ErrorCode::Unsupported as i32));
        assert!(matches!(proof.recheck(&relocated, Some(&layout), &cancel),
            Err(f) if f.code == ErrorCode::StaleContext as i32));
        assert!(matches!(proof.recheck(&binary, None, &cancel),
            Err(f) if f.code == ErrorCode::StaleContext as i32));

        // Missing intermediate directories may be observed, but even an
        // empty new directory changes the original identity/missing position.
        fs::create_dir(config_anchor.join("settings")).unwrap();
        assert!(matches!(proof.recheck(&binary, Some(&layout), &cancel),
            Err(f) if f.code == ErrorCode::StaleContext as i32));
        fs::create_dir(attributes_anchor.join("git")).unwrap();
        let proof = capture().unwrap();
        for leaf in [config_anchor.join("settings/gitconfig"), attributes_anchor.join("git/attributes")] {
            fs::write(&leaf, b"").unwrap();
            let mtime = fs::metadata(&leaf).unwrap().modified().unwrap();
            assert!(matches!(capture(), Err(f) if f.code == ErrorCode::Unsupported as i32));
            assert!(matches!(proof.recheck(&binary, Some(&layout), &cancel),
                Err(f) if f.code == ErrorCode::StaleContext as i32));
            assert_eq!(fs::read(&leaf).unwrap(), b"");
            assert_eq!(fs::metadata(&leaf).unwrap().modified().unwrap(), mtime);
            fs::remove_file(&leaf).unwrap();
            symlink(root.join("missing-target"), &leaf).unwrap();
            assert!(matches!(capture(), Err(f) if f.code == ErrorCode::Unsupported as i32));
            fs::remove_file(leaf).unwrap();
        }
        fs::remove_dir(attributes_anchor.join("git")).unwrap();
        symlink(&config_anchor, attributes_anchor.join("git")).unwrap();
        assert!(matches!(capture(), Err(f) if f.code == ErrorCode::Unsupported as i32));
        fs::remove_file(attributes_anchor.join("git")).unwrap();
        fs::create_dir(attributes_anchor.join("git")).unwrap();

        // An altered mapping or executable digest must fail, even if all
        // alternative paths are absent or the binary still has execute bits.
        let proof = capture().unwrap();
        let mut wrong_layout = layout.clone();
        wrong_layout.config.key = b"settings/alternate".to_vec();
        assert!(matches!(proof.recheck(&binary, Some(&wrong_layout), &cancel),
            Err(f) if f.code == ErrorCode::StaleContext as i32));
        wrong_layout = layout.clone();
        wrong_layout.attributes = wrong_layout.config.clone();
        assert!(matches!(SystemSourceAbsence::capture(&binary, Some(&wrong_layout), &cancel),
            Err(f) if f.code == ErrorCode::Unsupported as i32));
        wrong_layout = layout.clone();
        wrong_layout.config.key = b"../outside".to_vec();
        assert!(matches!(SystemSourceAbsence::capture(&binary, Some(&wrong_layout), &cancel),
            Err(f) if f.code == ErrorCode::Unsupported as i32));
        // A layout must describe the literal lookup path; canonicalizing a
        // symlinked prefix to an existing target would miss alias changes.
        let alias = root.join("config-alias");
        symlink(&config_anchor, &alias).unwrap();
        wrong_layout = layout.clone();
        wrong_layout.config.anchor = alias;
        assert!(SystemSourceAbsence::capture(&binary, Some(&wrong_layout), &cancel).is_err());
        fs::write(&binary, vec![b'x'; contents.len()]).unwrap();
        assert!(matches!(capture(), Err(f) if f.code == ErrorCode::Unsupported as i32));
        assert!(matches!(proof.recheck(&binary, Some(&layout), &cancel),
            Err(f) if f.code == ErrorCode::StaleContext as i32));
        fs::write(&binary, contents).unwrap();

        let proof = capture().unwrap();
        fs::rename(&binary, bin.join("old-git")).unwrap();
        fs::copy(bin.join("old-git"), &binary).unwrap();
        assert!(matches!(proof.recheck(&binary, Some(&layout), &cancel),
            Err(f) if f.code == ErrorCode::StaleContext as i32));
        fs::hard_link(&binary, bin.join("extra-link")).unwrap();
        assert!(matches!(capture(), Err(f) if f.code == ErrorCode::Unsupported as i32));
        fs::remove_file(bin.join("extra-link")).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(matches!(capture(), Err(f) if f.code == ErrorCode::Unsupported as i32));
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o755)).unwrap();

        capture().unwrap();
        let file = fs::OpenOptions::new().write(true).open(&binary).unwrap();
        file.set_len(MAX_SYSTEM_EXECUTABLE_BYTES + 1).unwrap();
        drop(file);
        assert!(matches!(capture(), Err(f) if f.code == ErrorCode::ResourceLimit as i32));
        fs::write(&binary, contents).unwrap();

        // Replacing a source anchor with another ordinary directory is
        // stale even when the same relative paths are still absent.
        let proof = capture().unwrap();
        fs::rename(&attributes_anchor, root.join("old-share")).unwrap();
        fs::create_dir_all(attributes_anchor.join("git")).unwrap();
        assert!(matches!(proof.recheck(&binary, Some(&layout), &cancel),
            Err(f) if f.code == ErrorCode::StaleContext as i32));
        let proof = capture().unwrap();
        fs::rename(&binary, bin.join("real-git")).unwrap();
        symlink(bin.join("real-git"), &binary).unwrap();
        assert!(matches!(capture(), Err(f) if f.code == ErrorCode::Unsupported as i32));
        fs::remove_file(&binary).unwrap();
        fs::rename(bin.join("real-git"), &binary).unwrap();

        let (_sender, stopped) = tokio::sync::watch::channel(true);
        assert!(matches!(proof.recheck(&binary, Some(&layout), &stopped),
            Err(f) if f.code == ErrorCode::Canceled as i32));
    }

    #[cfg(unix)]
    #[test]
    fn ambient_sources_require_stable_environment_and_both_absence_scopes() {
        use std::os::unix::fs::PermissionsExt;
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().canonicalize().unwrap();
        let home = root.join("home");
        let system = root.join("system");
        fs::create_dir(&home).unwrap();
        fs::create_dir(&system).unwrap();
        let executable = root.join("git");
        let bytes = b"fixture executable identity";
        fs::write(&executable, bytes).unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
        let layout = AttestedSystemLayout {
            executable: executable.clone(),
            executable_sha256: Sha256::digest(bytes).into(),
            config: SystemSourcePath { anchor: system.clone(), key: b"gitconfig".to_vec() },
            attributes: SystemSourcePath { anchor: system.clone(), key: b"gitattributes".to_vec() },
        };
        let (_sender, cancel) = tokio::sync::watch::channel(false);
        let sample = || vec![("HOME".into(), home.clone().into_os_string())];
        let with_var = |name: &str, value: OsString| {
            let mut env = sample();
            env.push((name.into(), value));
            env
        };
        let capture = || AmbientSourceAbsence::capture(&home, &executable, Some(&layout), sample, &cancel);
        let mtime = fs::metadata(&executable).unwrap().modified().unwrap();
        let proof = capture().unwrap();
        proof.recheck(&executable, Some(&layout), sample, &cancel).unwrap();
        assert_eq!(fs::read(&executable).unwrap(), bytes);
        assert_eq!(fs::metadata(&executable).unwrap().modified().unwrap(), mtime);

        assert!(matches!(AmbientSourceAbsence::capture(&home, &executable, None, sample, &cancel),
            Err(f) if f.code == ErrorCode::Unsupported as i32));
        for key in ["GIT_CONFIG_COUNT", "LD_PRELOAD", "dyld_insert_libraries",
            "LIBPATH", "SHLIB_PATH", "GLIBC_TUNABLES", "GCONV_PATH", "gconv_path"] {
            let inject = || with_var(key, OsString::new());
            assert!(matches!(AmbientSourceAbsence::capture(&home, &executable, Some(&layout),
                inject, &cancel), Err(f) if f.code == ErrorCode::Unsupported as i32));
            assert!(matches!(proof.recheck(&executable, Some(&layout), inject, &cancel),
                Err(f) if f.code == ErrorCode::StaleContext as i32));
        }

        // An equivalent default XDG directory selected differently is a
        // change to the original snapshot, including during final sampling.
        let mut calls = 0;
        let changing = || {
            calls += 1;
            if calls == 1 { sample() } else {
                with_var("XDG_CONFIG_HOME", home.join(".config").into_os_string())
            }
        };
        assert!(matches!(AmbientSourceAbsence::capture(&home, &executable, Some(&layout),
            changing, &cancel), Err(f) if f.code == ErrorCode::StaleContext as i32));
        assert_eq!(calls, 2);
        for override_key in ["LD_LIBRARY_PATH", "GCONV_PATH"] {
            let mut calls = 0;
            assert!(matches!(proof.recheck(&executable, Some(&layout), || {
                calls += 1;
                if calls == 1 { sample() } else { with_var(override_key, OsString::new()) }
            }, &cancel), Err(f) if f.code == ErrorCode::StaleContext as i32));
            assert_eq!(calls, 2);
        }

        for path in [home.join(".gitconfig"), system.join("gitattributes")] {
            fs::write(&path, b"fixture").unwrap();
            let modified = fs::metadata(&path).unwrap().modified().unwrap();
            assert!(matches!(capture(), Err(f) if f.code == ErrorCode::Unsupported as i32));
            assert!(matches!(proof.recheck(&executable, Some(&layout), sample, &cancel),
                Err(f) if f.code == ErrorCode::StaleContext as i32));
            assert_eq!(fs::read(&path).unwrap(), b"fixture");
            assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), modified);
            fs::remove_file(path).unwrap();
        }
        let (_sender, stopped) = tokio::sync::watch::channel(true);
        assert!(matches!(proof.recheck(&executable, Some(&layout), sample, &stopped),
            Err(f) if f.code == ErrorCode::Canceled as i32));
    }

    #[cfg(unix)]
    #[test]
    fn user_sources_are_absence_only_and_rechecked_against_environment() {
        use std::os::unix::fs::symlink;
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let home = root.join("approved");
        let outside = root.join("outside");
        fs::create_dir(&home).unwrap();
        fs::create_dir(&outside).unwrap();
        let (_sender, cancel) = tokio::sync::watch::channel(false);
        let env = || vec![(OsString::from("HOME"), home.clone().into_os_string())];
        let capture = || UserSourceAbsence::capture(&home, env(), &cancel);
        let absent = capture().unwrap();
        absent.recheck(env(), &cancel).unwrap();

        fs::create_dir_all(home.join(".config/git")).unwrap();
        assert!(matches!(absent.recheck(env(), &cancel), Err(f) if f.code == ErrorCode::StaleContext as i32));
        let absent = capture().unwrap();
        for path in [".gitconfig", ".config/git/config", ".config/git/attributes"] {
            let leaf = home.join(path);
            fs::write(&leaf, b"").unwrap();
            let before = fs::metadata(&leaf).unwrap().modified().unwrap();
            assert!(matches!(capture(), Err(f) if f.code == ErrorCode::Unsupported as i32));
            assert!(matches!(absent.recheck(env(), &cancel), Err(f) if f.code == ErrorCode::StaleContext as i32));
            assert_eq!(fs::read(&leaf).unwrap(), b"");
            assert_eq!(fs::metadata(&leaf).unwrap().modified().unwrap(), before);
            fs::remove_file(leaf).unwrap();
        }
        let dangling_link = home.join(".gitconfig");
        symlink(outside.join("does-not-exist"), &dangling_link).unwrap();
        assert!(matches!(capture(), Err(f) if f.code == ErrorCode::Unsupported as i32));
        fs::remove_file(dangling_link).unwrap();
        fs::remove_dir_all(home.join(".config")).unwrap();
        symlink(&outside, home.join(".config")).unwrap();
        assert!(matches!(capture(), Err(f) if f.code == ErrorCode::Unsupported as i32));
        fs::remove_file(home.join(".config")).unwrap();

        for (name, value) in [
            ("GIT_CONFIG_GLOBAL", outside.as_os_str()),
            ("GIT_CONFIG_SYSTEM", outside.as_os_str()),
            ("GIT_CONFIG_COUNT", OsStr::new("0")),
            ("GIT_ATTR_NOSYSTEM", OsStr::new("0")),
            ("git_dir", OsStr::new("")),
            ("HOME", home.as_os_str()),
            ("XDG_CONFIG_HOME", outside.as_os_str()),
            ("XDG_CONFIG_HOME", OsStr::new("relative")),
        ] {
            let mut supplied = env();
            supplied.push((name.into(), value.into()));
            assert!(matches!(UserSourceAbsence::capture(&home, supplied.clone(), &cancel),
                Err(f) if f.code == ErrorCode::Unsupported as i32));
            assert!(matches!(absent.recheck(supplied, &cancel), Err(f) if f.code == ErrorCode::StaleContext as i32));
        }
        for value in [OsString::new(), home.join(".config").into_os_string()] {
            let mut supplied = env();
            supplied.push(("XDG_CONFIG_HOME".into(), value));
            UserSourceAbsence::capture(&home, supplied, &cancel).unwrap();
        }
        assert!(matches!(
            UserSourceAbsence::capture(&home, [("HOME".into(), outside.into_os_string())], &cancel),
            Err(f) if f.code == ErrorCode::Unsupported as i32
        ));
        let (_sender, stopped) = tokio::sync::watch::channel(true);
        assert!(matches!(absent.recheck(env(), &stopped), Err(f) if f.code == ErrorCode::Canceled as i32));
    }

    #[test]
    fn absent_attributes_are_path_scoped_bounded_and_rechecked(){
        let (_temp,root,_reader)=fixture();
        let metadata=root.join(".git");
        let (_sender,cancel)=tokio::sync::watch::channel(false);
        fs::create_dir_all(root.join("nested/deep")).unwrap();
        let key=b"nested/deep/file.txt";
        let capture=||AttributeAbsence::capture(&root,&metadata,&metadata,key,&cancel);
        let observed=capture().unwrap();
        assert_eq!(observed.keys(),&[b".gitattributes".to_vec(),
            b"nested/.gitattributes".to_vec(),b"nested/deep/.gitattributes".to_vec()]);
        observed.recheck(&cancel).unwrap();
        for relative in [".gitattributes","nested/.gitattributes","nested/deep/.gitattributes",".git/info/attributes"]{
            let path=root.join(relative);fs::create_dir_all(path.parent().unwrap()).unwrap();
            let baseline=capture().unwrap();
            // Even an empty live file may suppress index fallback.
            fs::write(&path,b"").unwrap();
            assert!(matches!(capture(),Err(f) if f.code==ErrorCode::Unsupported as i32));
            assert!(matches!(baseline.recheck(&cancel),Err(f) if f.code==ErrorCode::StaleContext as i32));
            assert!(path.is_file());fs::remove_file(&path).unwrap();
        }
        // Empty, unrelated directories/files are not materialized or read.
        fs::create_dir(root.join("unrelated")).unwrap();
        fs::write(root.join("unrelated/.gitattributes"),b"* text").unwrap();
        capture().unwrap();
        let baseline=capture().unwrap();
        fs::rename(root.join("nested/deep"),root.join("nested/previous")).unwrap();
        fs::create_dir(root.join("nested/deep")).unwrap();
        assert!(baseline.recheck(&cancel).is_err());
        assert!(AttributeAbsence::capture(&root,&metadata,&root,key,&cancel).is_err());
        assert!(AttributeAbsence::capture(&root,&metadata,&metadata,b".git/config",&cancel).is_err());
        assert!(AttributeAbsence::capture(&root,&metadata,&metadata,b".gitattributes",&cancel).is_err());
        let too_deep=format!("{}file.txt","nested/".repeat(MAX_ATTRIBUTE_DEPTH));
        assert!(matches!(AttributeAbsence::capture(&root,&metadata,&metadata,too_deep.as_bytes(),&cancel),
            Err(f) if f.code==ErrorCode::ResourceLimit as i32));
        #[cfg(unix)]
        {
            let target=root.join("unrelated/.gitattributes");
            std::os::unix::fs::symlink(&target,root.join(".gitattributes")).unwrap();
            assert!(capture().is_err());
            assert!(root.join(".gitattributes").symlink_metadata().unwrap().file_type().is_symlink());
            fs::remove_file(root.join(".gitattributes")).unwrap();
        }
    }

    #[test]
    fn local_config_fixed_path_bound_and_fail_closed(){
        let (_temp,root,_reader)=fixture();
        let git_dir=root.join(".git");
        let config=git_dir.join("config");
        let (sender,cancel)=tokio::sync::watch::channel(false);
        let capture=||LocalConfigObservation::capture(&git_dir,&git_dir,&cancel);
        assert!(capture().is_err());
        fs::write(&config,b"[core]\n autocrlf = false\n").unwrap();
        let before=fs::metadata(&config).unwrap().modified().unwrap();
        let observation=capture().unwrap();
        assert_eq!(observation.bytes().unwrap(),b"[core]\n autocrlf = false\n");
        observation.recheck(&cancel).unwrap();
        assert_eq!(fs::metadata(&config).unwrap().modified().unwrap(),before);
        assert!(LocalConfigObservation::capture(&git_dir,&root,&cancel).is_err());
        for name in ["config.lock","config.worktree","commondir"]{
            let sentinel=git_dir.join(name);fs::write(&sentinel,b"never delete").unwrap();
            let code=if name=="config.lock"{ErrorCode::Busy}else{ErrorCode::Unsupported};
            assert!(matches!(capture(),Err(f) if f.code==code as i32));
            assert!(matches!(observation.recheck(&cancel),Err(f) if f.code==code as i32));
            assert_eq!(fs::read(&sentinel).unwrap(),b"never delete");fs::remove_file(sentinel).unwrap();
        }
        fs::write(&config,b"[core]\n autocrlf = true \n").unwrap();
        fs::OpenOptions::new().write(true).open(&config).unwrap()
            .set_times(fs::FileTimes::new().set_modified(before)).unwrap();
        assert!(matches!(observation.recheck(&cancel),Err(f) if f.code==ErrorCode::StaleContext as i32));
        fs::OpenOptions::new().write(true).open(&config).unwrap().set_len(MAX_LOCAL_CONFIG_BYTES+1).unwrap();
        assert!(matches!(capture(),Err(f) if f.code==ErrorCode::ResourceLimit as i32));
        fs::remove_file(&config).unwrap();
        let outside=root.join("outside-config");fs::write(&outside,b"outside").unwrap();
        fs::hard_link(&outside,&config).unwrap();assert!(capture().is_err());
        fs::remove_file(&config).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside,&config).unwrap();assert!(capture().is_err());
            fs::remove_file(&config).unwrap();
        }
        assert_eq!(fs::read(&outside).unwrap(),b"outside");
        sender.send(true).unwrap();
        assert!(matches!(capture(),Err(f) if f.code==ErrorCode::Canceled as i32));
    }
    #[test]
    fn exact_bytes_missing_and_stale_recheck(){
        let (_temp,root,reader)=fixture();let (sender,cancel)=tokio::sync::watch::channel(false);
        let relative="中文 space/file.txt";let file=root.join(relative);fs::create_dir(file.parent().unwrap()).unwrap();
        let missing=reader.capture(relative.as_bytes(),&cancel).unwrap();assert!(matches!(&missing.body,Body::Missing));
        assert!(matches!(reader.recheck("中文 space/other-missing.txt".as_bytes(),&missing,&cancel),Err(f) if f.code==ErrorCode::StaleContext as i32));
        fs::write(&file,b"").unwrap();let empty=reader.capture(relative.as_bytes(),&cancel).unwrap();
        assert!(matches!(&empty.body,Body::Regular{bytes,..} if bytes.is_empty()));assert_ne!(empty,missing);
        assert!(reader.recheck(relative.as_bytes(),&missing,&cancel).is_err());
        fs::write(&file,b"secret fixture\r\nlast\xff").unwrap();let modified=fs::metadata(&file).unwrap().modified().unwrap();
        let before=reader.capture(relative.as_bytes(),&cancel).unwrap();
        let expected:[u8;32]=Sha256::digest(b"secret fixture\r\nlast\xff").into();
        assert!(matches!(&before.body,Body::Regular{bytes,digest,..} if bytes==b"secret fixture\r\nlast\xff" && *digest==expected));
        assert!(!format!("{before:?}").contains("secret fixture"));
        reader.recheck(relative.as_bytes(),&before,&cancel).unwrap();
        assert_eq!(fs::metadata(&file).unwrap().modified().unwrap(),modified);
        fs::write(&file,b"edited fixture\r\nlast\xff").unwrap();
        fs::OpenOptions::new().write(true).open(&file).unwrap().set_times(fs::FileTimes::new().set_modified(modified)).unwrap();
        assert!(matches!(reader.recheck(relative.as_bytes(),&before,&cancel),Err(f) if f.code==ErrorCode::StaleContext as i32));
        fs::OpenOptions::new().write(true).open(&file).unwrap().set_len(MAX_BYTES+1).unwrap();
        assert!(matches!(reader.capture(relative.as_bytes(),&cancel),Err(f) if f.code==ErrorCode::ResourceLimit as i32));
        sender.send(true).unwrap();assert!(matches!(reader.capture(relative.as_bytes(),&cancel),Err(f) if f.code==ErrorCode::Canceled as i32));
    }
    #[test]
    fn rejects_protected_links_types_and_budget(){
        let (_temp,root,reader)=fixture();let outside=tempfile::tempdir().unwrap();
        let sentinel=outside.path().join("sentinel");fs::write(&sentinel,b"outside fixture").unwrap();
        let (_sender,cancel)=tokio::sync::watch::channel(false);
        fs::hard_link(&sentinel,root.join("hard")).unwrap();
        assert!(matches!(reader.capture(b"hard",&cancel),Err(f) if f.code==ErrorCode::Unsupported as i32));
        assert_eq!(fs::read(&sentinel).unwrap(),b"outside fixture");
        for key in [b"../sentinel".as_slice(),b".git/config",b"nested/.Git/config",b"/root",b"x//y",b"x\\y",b"x:stream"]{
            assert!(reader.capture(key,&cancel).is_err());
        }
        fs::write(root.join("file"),b"not a directory").unwrap();fs::create_dir(root.join("dir")).unwrap();
        assert!(reader.capture(b"file/child",&cancel).is_err());assert!(reader.capture(b"dir",&cancel).is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            symlink(&sentinel,root.join("file-link")).unwrap();
            symlink(outside.path(),root.join("dir-link")).unwrap();
            symlink(root.join(".git"),root.join("metadata-link")).unwrap();
            assert!(reader.capture(b"file-link",&cancel).is_err());assert!(reader.capture(b"dir-link/sentinel",&cancel).is_err());
            assert!(reader.capture(b"metadata-link/config",&cancel).is_err());
            use std::os::unix::ffi::OsStrExt;
            let fifo=root.join("fifo");let c=std::ffi::CString::new(fifo.as_os_str().as_bytes()).unwrap();
            assert_eq!(unsafe{libc::mkfifo(c.as_ptr(),0o600)},0);
            assert!(reader.capture(b"fifo",&cancel).is_err());
            #[cfg(target_os="linux")]
            {let raw=OsStr::from_bytes(b"non-utf8-\xff");fs::write(root.join(raw),b"literal").unwrap();
             assert!(matches!(reader.capture(b"non-utf8-\xff",&cancel).unwrap().body,Body::Regular{bytes,..} if bytes==b"literal"));}
        }
        #[cfg(windows)]
        {
            for key in [b"CON.txt".as_slice(),b"name.",b"name ",b"GITDOC~1",b"non-utf8-\xff"]{assert!(reader.capture(key,&cancel).is_err());}
            fs::write(root.join("CaseSensitive.txt"),b"literal").unwrap();
            // On a case-insensitive volume the alias resolves but can't be
            // read as the original path; on case-sensitive it is absent.
            if let Ok(v)=reader.capture(b"casesensitive.txt",&cancel){assert!(matches!(v.body,Body::Missing));}
        }
        let dir=reader.root_checked().unwrap();let mut scanned=MAX_ENTRIES_SCANNED;
        assert!(matches!(exact_name(&dir,OsStr::new("file"),&mut scanned,&cancel),Err(f) if f.code==ErrorCode::ResourceLimit as i32));
    }
    #[test]
    fn replaced_parent_and_root_are_not_same_observation(){
        let (temp,root,reader)=fixture();let (_sender,cancel)=tokio::sync::watch::channel(false);
        fs::create_dir(root.join("sub")).unwrap();fs::write(root.join("sub/file"),b"same bytes").unwrap();
        let original=reader.capture(b"sub/file",&cancel).unwrap();
        fs::rename(root.join("sub"),root.join("old-sub")).unwrap();fs::create_dir(root.join("sub")).unwrap();
        fs::write(root.join("sub/file"),b"same bytes").unwrap();
        assert!(matches!(reader.recheck(b"sub/file",&original,&cancel),Err(f) if f.code==ErrorCode::StaleContext as i32));
        fs::rename(&root,temp.path().join("old-repo")).unwrap();fs::create_dir(&root).unwrap();fs::create_dir(root.join(".git")).unwrap();
        assert!(matches!(reader.capture(b"sub/file",&cancel),Err(f) if f.code==ErrorCode::StaleContext as i32));
    }
}
