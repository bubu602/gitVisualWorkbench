//! Single exact native loose-object publication for strict selected-line stage.
//! The source name is derived from the independently computed Git blob OID.
//! No caller path, source Git hash-object -w, named temp, overwrite or cleanup.
use super::*;
use std::{ffi::CString,io::{Seek,SeekFrom},os::fd::FromRawFd};
const LOOSE_CAP:usize=FILE_CAP+64*1024;

struct ObjectAnchor{objects:Dir,fanout:Option<Dir>,dev:u64,mnt:u64,objects_id:Id,fanout_id:Option<Id>}
fn absent(dir:&Dir,name:&str)->Result<()>{match dir.symlink_metadata(name){Err(e)if e.kind()==ErrorKind::NotFound=>Ok(()),_=>Err(stale())}}
fn anchor(source:&Source,prefix:&str,leaf:&str)->Result<ObjectAnchor>{
    let (_,git,dev,mnt)=source.ensure_open()?;
    let objects=open_child(&git,Path::new("objects"),dev,mnt)?;
    let objects_id=id(&objects.dir_metadata().map_err(|_|stale())?);
    let fanout=match objects.symlink_metadata(prefix){
        Err(e)if e.kind()==ErrorKind::NotFound=>None,
        Ok(_)=>{let d=open_child(&objects,Path::new(prefix),dev,mnt)?;absent(&d,leaf)?;Some(d)},
        _=>return Err(stale())
    };
    let fanout_id=fanout.as_ref().map(|d|d.dir_metadata().map(|m|id(&m)).map_err(|_|stale())).transpose()?;
    Ok(ObjectAnchor{objects,fanout,dev,mnt,objects_id,fanout_id})
}
fn sync_dir(dir:&Dir)->Result<()>{
    let mut opts=OpenOptions::new();opts.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_DIRECTORY|libc::O_NONBLOCK);
    let f=dir.open_with(".",&opts).map_err(|_|stale())?.into_std();
    let m=f.metadata().map_err(|_|stale())?;if (m.dev(),m.ino())!=id(&dir.dir_metadata().map_err(|_|stale())?)||mount(&f)?!=dir_mount(dir)?{return Err(stale());}
    f.sync_all().map_err(|_|stale())
}
fn source_missing(n:&Native,verifier:&Path,oid:&str,c:&Cancel)->Result<()>{
    let input=format!("{oid}\n");let expected=format!("{oid} missing\n");
    if n.run(verifier,&["cat-file","--batch-check=%(objectname) %(objecttype)"],Some(input.as_bytes()),c)?!=expected.as_bytes(){return Err(stale());}Ok(())
}
fn source_blob(n:&Native,verifier:&Path,oid:&str,bytes:&[u8],c:&Cancel)->Result<()>{
    if n.run(verifier,&["cat-file","blob",oid],None,c)?!=bytes||native_hash(n,verifier,bytes,c)?!=oid{return Err(stale());}Ok(())
}
fn make_source_verifier(n:&Native,source:&Source,scratch:&Path,c:&Cancel)->Result<PathBuf>{
    let root=scratch.join("source-object-verifier");n.init(&root,&source.format,c)?;
    let path=source.git().join("objects");let s=path.to_str().ok_or_else(denied)?;
    if s.contains('\n')||s.contains('\r')||path.canonicalize().map_err(|_|stale())?!=path{return Err(stale());}
    write_new(&root.join(".git/objects/info/alternates"),format!("{s}\n").as_bytes(),0o600)?;
    // No object writes ever occur in this independent verifier. The candidate
    // private object library is deliberately not an alternate.
    Ok(root)
}
pub(in crate::git::ordinary_untrack::linux) struct NewLoose{
    pub(super) oid:String,prefix:String,leaf:String,compressed:Vec<u8>,digest:Key,
    objects_id:Id,fanout_before:Option<Id>,verifier:PathBuf,
}
impl NewLoose{
    pub(in crate::git::ordinary_untrack::linux) fn prepare(n:&Native,source:&Source,candidate_repo:&Path,scratch:&Path,oid:&str,bytes:&[u8],c:&Cancel)->Result<Self>{
        if !is_oid(oid,source.oid_len)||oid.bytes().all(|b|b==b'0'){return Err(denied());}
        let (prefix,leaf)=oid.split_at(2);let original=anchor(source,prefix,leaf)?;
        let verifier=make_source_verifier(n,source,scratch,c)?;source_missing(n,&verifier,oid,c)?;
        // Native compression happens in the independent private Git repo
        // only. Existing source alternate must not acquire this object.
        if line(&n.run(candidate_repo,&["hash-object","-w","--no-filters","--stdin"],Some(bytes),c)?)?!=oid||
            n.run(candidate_repo,&["cat-file","blob",oid],None,c)?!=bytes||native_hash(n,candidate_repo,bytes,c)?!=oid{return Err(stale());}
        let compressed=private_read(&candidate_repo.join(".git/objects").join(prefix).join(leaf),LOOSE_CAP)?;
        if compressed.is_empty(){return Err(stale());}let digest=h(&compressed);
        let result=Self{oid:oid.into(),prefix:prefix.into(),leaf:leaf.into(),compressed,digest,objects_id:original.objects_id,fanout_before:original.fanout_id,verifier};
        result.check_absent(n,source,candidate_repo,c)?;Ok(result)
    }
    pub(in crate::git::ordinary_untrack::linux) fn identity_bytes(&self)->Vec<u8>{
        let mut out=b"GDSLOOSE\x01".to_vec();field(&mut out,self.oid.as_bytes());out.extend_from_slice(&self.digest.0);
        out.extend_from_slice(&(self.compressed.len() as u64).to_be_bytes());for v in [self.objects_id.0,self.objects_id.1]{out.extend_from_slice(&v.to_be_bytes());}
        if let Some(id)=self.fanout_before{out.push(1);for v in [id.0,id.1]{out.extend_from_slice(&v.to_be_bytes());}}else{out.push(0);}out
    }
    fn check_private(&self,repo:&Path)->Result<()>{
        let bytes=private_read(&repo.join(".git/objects").join(&self.prefix).join(&self.leaf),LOOSE_CAP)?;
        if bytes!=self.compressed||h(&bytes)!=self.digest{return Err(stale());}Ok(())
    }
    pub(in crate::git::ordinary_untrack::linux) fn check_absent(&self,n:&Native,source:&Source,repo:&Path,c:&Cancel)->Result<()>{
        self.check_private(repo)?;let now=anchor(source,&self.prefix,&self.leaf)?;
        if now.objects_id!=self.objects_id||now.fanout_id!=self.fanout_before{return Err(stale());}
        source_missing(n,&self.verifier,&self.oid,c)
    }
    pub(in crate::git::ordinary_untrack::linux) fn verify_source(&self,n:&Native,bytes:&[u8],c:&Cancel)->Result<()>{source_blob(n,&self.verifier,&self.oid,bytes,c)}
    // Caller has already persisted a one-shot attempt and holds index/ref
    // locks. changed is a conservative irreversible/unknown marker.
    pub(in crate::git::ordinary_untrack::linux) fn publish(&self,n:&Native,source:&Source,repo:&Path,bytes:&[u8],changed:&mut bool,c:&Cancel)->Result<PublishedLoose>{
        self.check_absent(n,source,repo,c)?;
        let first=anchor(source,&self.prefix,&self.leaf)?;
        if first.objects_id!=self.objects_id||first.fanout_id!=self.fanout_before{return Err(stale());}
        // For a missing fanout, stage anonymous material under the same
        // mounted objects directory BEFORE making any persistent directory.
        let tmp_dir=first.fanout.as_ref().unwrap_or(&first.objects);
        let anon=stage_anonymous(tmp_dir,&self.compressed,self.digest,c)?;
        self.check_absent(n,source,repo,c)?;
        let current=anchor(source,&self.prefix,&self.leaf)?;
        if current.objects_id!=self.objects_id||current.fanout_id!=self.fanout_before{return Err(stale());}
        let created=current.fanout.is_none();let fanout=if let Some(d)=current.fanout{d}else{
            let name=CString::new(self.prefix.as_str()).map_err(|_|denied())?;canceled_check(c)?;
            // mkdirat is anchored and no-replace; an external winner is not
            // reused. If a later step fails, a directory may remain.
            *changed=true;
            if unsafe{libc::mkdirat(current.objects.as_raw_fd(),name.as_ptr(),0o755)}!=0{return Err(stale());}
            sync_dir(&current.objects)?;open_child(&current.objects,Path::new(&self.prefix),current.dev,current.mnt)?
        };
        let fanout_id=id(&fanout.dir_metadata().map_err(|_|stale())?);
        if self.fanout_before.is_some_and(|old|old!=fanout_id){return Err(stale());}
        if created&&fanout.entries().map_err(|_|stale())?.next().is_some(){return Err(stale());}
        absent(&fanout,&self.leaf)?;
        // Re-open the source objects/fanout binding immediately before link.
        let (_,g,dev,mnt)=source.ensure_open()?;let objects=open_child(&g,Path::new("objects"),dev,mnt)?;
        if id(&objects.dir_metadata().map_err(|_|stale())?)!=self.objects_id||
            id(&open_child(&objects,Path::new(&self.prefix),dev,mnt)?.dir_metadata().map_err(|_|stale())?)!=fanout_id{return Err(stale());}
        canceled_check(c)?;*changed=true;
        link_anonymous(&anon,&fanout,&self.leaf,c)?;
        let result=PublishedLoose{prefix:self.prefix.clone(),leaf:self.leaf.clone(),created,fanout_id,
            file_id:anon.id,digest:self.digest,len:self.compressed.len() as u64};
        result.verify_leaf(&fanout,dev,mnt)?;
        self.verify_source(n,bytes,c)?;
        Ok(result)
    }
}
struct Anonymous{file:fs::File,id:Id}
fn stage_anonymous(dir:&Dir,bytes:&[u8],digest:Key,c:&Cancel)->Result<Anonymous>{
    canceled_check(c)?;
    let fd=unsafe{libc::openat(dir.as_raw_fd(),b".\0".as_ptr().cast(),libc::O_TMPFILE|libc::O_RDWR|libc::O_CLOEXEC,0o600)};
    if fd<0{return Err(failure(ErrorCode::Unsupported,"当前对象目录不支持安全匿名文件；不会创建源对象"));}
    let mut file=unsafe{fs::File::from_raw_fd(fd)};let m=file.metadata().map_err(|_|stale())?;
    if !m.is_file()||m.uid()!=unsafe{libc::geteuid()}||m.nlink()!=0||m.dev()!=dir.dir_metadata().map_err(|_|stale())?.dev()||mount(&file)?!=dir_mount(dir)?{return Err(stale());}
    file.write_all(bytes).and_then(|_|file.set_permissions(fs::Permissions::from_mode(0o444))).and_then(|_|file.sync_all()).map_err(|_|stale())?;
    file.seek(SeekFrom::Start(0)).map_err(|_|stale())?;let mut actual=Vec::new();(&mut file).take(LOOSE_CAP as u64+1).read_to_end(&mut actual).map_err(|_|stale())?;
    if actual!=bytes||h(&actual)!=digest{return Err(stale());}canceled_check(c)?;Ok(Anonymous{file,id:(m.dev(),m.ino())})
}
fn link_anonymous(anon:&Anonymous,dir:&Dir,name:&str,c:&Cancel)->Result<()>{
    canceled_check(c)?;absent(dir,name)?;
    let target=CString::new(name).map_err(|_|denied())?;let m=anon.file.metadata().map_err(|_|stale())?;
    if (m.dev(),m.ino())!=anon.id||m.nlink()!=0||m.mode()&0o777!=0o444||mount(&anon.file)?!=dir_mount(dir)?{return Err(stale());}
    let mut rc=unsafe{libc::linkat(anon.file.as_raw_fd(),b"\0".as_ptr().cast(),dir.as_raw_fd(),target.as_ptr(),libc::AT_EMPTY_PATH)};
    if rc!=0&&matches!(std::io::Error::last_os_error().raw_os_error(),Some(libc::EPERM)|Some(libc::ENOENT)){
        // Exact live descriptor fallback only, no named source temp and no
        // fallback on EEXIST. Check the proc descriptor refers to our inode.
        absent(dir,name)?;
        let p=format!("/proc/self/fd/{}",anon.file.as_raw_fd());let actual=fs::metadata(&p).map_err(|_|stale())?;
        if (actual.dev(),actual.ino(),actual.mode(),actual.nlink())!=(m.dev(),m.ino(),m.mode(),0){return Err(stale());}
        let p=CString::new(p).map_err(|_|stale())?;
        rc=unsafe{libc::linkat(libc::AT_FDCWD,p.as_ptr(),dir.as_raw_fd(),target.as_ptr(),libc::AT_SYMLINK_FOLLOW)};
    }
    if rc!=0{return Err(stale());}
    // Irreversible point: no cleanup, no automatic retry.
    sync_dir(dir)?;let named=dir.symlink_metadata(name).map_err(|_|stale())?;
    if !named.is_file()||named.nlink()!=1||id(&named)!=anon.id{return Err(stale());}Ok(())
}
// Only created by successful anchored link; no IPC or generic constructor.
pub(in crate::git::ordinary_untrack::linux) struct PublishedLoose{
    prefix:String,leaf:String,created:bool,fanout_id:Id,file_id:Id,digest:Key,len:u64,
}
impl PublishedLoose{
    fn verify_leaf(&self,fanout:&Dir,dev:u64,mnt:u64)->Result<()>{
        if id(&fanout.dir_metadata().map_err(|_|stale())?)!=self.fanout_id||dir_mount(fanout)?!=mnt{return Err(stale());}
        let (m,bytes)=read_file(fanout,Path::new(&self.leaf),dev,mnt,LOOSE_CAP)?;
        if id(&m)!=self.file_id||m.mode()&0o777!=0o444||m.len()!=self.len||h(&bytes)!=self.digest{return Err(stale());}Ok(())
    }
    // Full original structural fingerprint is reused; omit only this exact
    // verified addition. A newly created fanout must contain exactly it.
    pub(in crate::git::ordinary_untrack::linux) fn skip(&self,parent:&Dir,path:&str,name:&std::ffi::OsStr,dev:u64,mnt:u64)->Result<bool>{
        let fanout=format!("objects/{}",self.prefix);let leaf=format!("{fanout}/{}",self.leaf);
        if self.created&&path==fanout{
            let d=open_child(parent,Path::new(name),dev,mnt)?;self.verify_leaf(&d,dev,mnt)?;
            let mut names=d.entries().map_err(|_|stale())?;let one=names.next().ok_or_else(stale)?.map_err(|_|stale())?;
            if one.file_name()!=std::ffi::OsStr::new(&self.leaf)||names.next().is_some(){return Err(stale());}return Ok(true);
        }
        if !self.created&&path==leaf{self.verify_leaf(parent,dev,mnt)?;return Ok(true);}Ok(false)
    }
}
