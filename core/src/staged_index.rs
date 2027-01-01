//! Snapshot the source index as data only. The Git subprocess must never
//! interpret it in the source Git directory: reading a split index freshens
//! sharedindex.* there, even with GIT_OPTIONAL_LOCKS=0.
use crate::{git::{self, Cancel}, pb::{ErrorCode, Failure}};
use cap_fs_ext::{FollowSymlinks, MetadataExt as CapMetadataExt, OpenOptionsFollowExt};
use cap_std::{ambient_authority, fs::{Dir, Metadata, OpenOptions}};
use sha2::{Digest, Sha256};
use std::{fs, io::{Read, Write}, path::Path};

const MAX_INDEX: u64 = 32 * 1024 * 1024;
type Result<T> = std::result::Result<T, Failure>;
fn failed() -> Failure { git::failure(ErrorCode::GitFailed, "无法安全读取索引快照；原仓库未交给 Git 读取索引") }
fn stale() -> Failure { git::failure(ErrorCode::StaleContext, "索引读取期间发生变化，请刷新") }
fn unsupported() -> Failure { git::failure(ErrorCode::Unsupported, "不支持索引链接、特殊文件或当前索引格式") }
fn limited() -> Failure { git::failure(ErrorCode::ResourceLimit, "索引快照超过 32 MiB 安全预算") }

fn regular(m: &Metadata) -> bool { m.is_file() && CapMetadataExt::nlink(m) == 1 }
fn same(a: &Metadata, b: &Metadata) -> bool {
    regular(a) && regular(b) && a.len() == b.len() &&
        CapMetadataExt::dev(a) == CapMetadataExt::dev(b) &&
        CapMetadataExt::ino(a) == CapMetadataExt::ino(b) &&
        a.modified().ok().zip(b.modified().ok()).is_some_and(|(x,y)| x==y)
}
fn plain(m: &fs::Metadata) -> bool {
    if !m.is_file() || m.file_type().is_symlink() { return false; }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 { return false; }
    }
    true
}
fn check_cancel(cancel: &Cancel) -> Result<()> {
    if *cancel.borrow() { Err(git::failure(ErrorCode::Canceled,"查询已取消")) } else { Ok(()) }
}

/// Read bounded bytes via a directory capability and a non-following file
/// handle. A destination, if any, is the freshly allocated private Git
/// directory's fixed index filename (never a user destination).
/// Return None only for a genuinely absent index. The digest is an
/// observation, not a transaction lock or permission.
pub(crate) fn capture(git_dir: &Path, destination: Option<&Path>, cancel: &Cancel)
    -> Result<Option<[u8;32]>> {
    Ok(capture_physical(git_dir,destination,cancel)?.map(|s|s.digest))
}

#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct PhysicalSnapshot {
    pub digest:[u8;32], dev:u64, ino:u64, len:u64,
}
impl PhysicalSnapshot{
    /// Public opaque identity check for an observed index selection, not
    /// a write receipt. Equal raw bytes in another inode do not preserve it.
    pub(crate) fn identity_token(&self)->String{
        let mut h=Sha256::new();h.update(b"gitdock/index-physical-selection/v1");
        for v in [self.dev,self.ino,self.len]{h.update(v.to_be_bytes());}h.update(self.digest);
        format!("{:x}",h.finalize())
    }
}
pub(crate) fn capture_physical(git_dir:&Path,destination:Option<&Path>,cancel:&Cancel)
    -> Result<Option<PhysicalSnapshot>> {
    check_cancel(cancel)?;
    let root=Dir::open_ambient_dir(git_dir,ambient_authority()).map_err(|_| failed())?;
    capture_physical_in(&root,destination,cancel)
}
/// GD055: bind the source leaf to the physically opened Git directory.
pub(crate) fn capture_physical_bound(git_dir:&Path,expected:(u64,u64),destination:Option<&Path>,cancel:&Cancel)
    -> Result<Option<PhysicalSnapshot>> {
    check_cancel(cancel)?;
    let root=Dir::open_ambient_dir(git_dir,ambient_authority()).map_err(|_| failed())?;
    let md=root.dir_metadata().map_err(|_|failed())?;
    if !md.is_dir()||(CapMetadataExt::dev(&md),CapMetadataExt::ino(&md))!=expected{return Err(stale());}
    match root.symlink_metadata("index.lock"){
        Ok(_)=>return Err(git::failure(ErrorCode::Busy,"索引被占用，请重新读取")),
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(),
        Err(_)=>return Err(failed()),
    }
    let result=capture_physical_in(&root,destination,cancel)?;
    match root.symlink_metadata("index.lock"){
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(result),
        Ok(_)=>Err(stale()),
        Err(_)=>Err(failed()),
    }
}
fn capture_physical_in(root:&Dir,destination:Option<&Path>,cancel:&Cancel)->Result<Option<PhysicalSnapshot>> {
    let before=match root.symlink_metadata("index") {
        Ok(m)=>m,
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>return Ok(None),
        Err(_)=>return Err(failed()),
    };
    if !regular(&before) { return Err(unsupported()); }
    if before.len()>MAX_INDEX { return Err(limited()); }
    // An absent index is valid; a present zero-size/non-index file is not.
    if before.len()<12 { return Err(unsupported()); }
    let mut options=OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]
    {
        use cap_std::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
    }
    let mut file=root.open_with("index",&options).map_err(|_| failed())?;
    let opened=file.metadata().map_err(|_| failed())?;
    if !same(&before,&opened) { return Err(stale()); }
    if !plain(&file.try_clone().map_err(|_| failed())?.into_std().metadata().map_err(|_| failed())?) {
        return Err(unsupported());
    }
    let mut output=match destination {
        Some(path)=>{
            let mut options=fs::OpenOptions::new();
            options.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600).custom_flags(libc::O_NOFOLLOW|libc::O_NOCTTY);
            }
            Some(options.open(path).map_err(|_| failed())?)
        },
        None=>None,
    };
    let mut hasher=Sha256::new();
    let mut total=0u64;
    let mut buffer=[0u8;32*1024];
    loop {
        check_cancel(cancel)?;
        let n=file.read(&mut buffer).map_err(|_| failed())?;
        if n==0 { break; }
        total+=n as u64;
        if total>MAX_INDEX { return Err(limited()); }
        hasher.update(&buffer[..n]);
        if let Some(out)=output.as_mut() { out.write_all(&buffer[..n]).map_err(|_| failed())?; }
    }
    if total!=opened.len() || !same(&opened,&file.metadata().map_err(|_| failed())?) ||
        !same(&opened,&root.symlink_metadata("index").map_err(|_| stale())?) {
        return Err(stale());
    }
    check_cancel(cancel)?;
    if let Some(out)=output.as_mut() { out.flush().map_err(|_| failed())?; }
    Ok(Some(PhysicalSnapshot{digest:hasher.finalize().into(),dev:CapMetadataExt::dev(&opened),ino:CapMetadataExt::ino(&opened),len:opened.len()}))
}

// Git's v2 SHA-1 index trailer is a raw (not object-framed) SHA-1.
// This is format validation only. Transaction integrity uses SHA-256.
pub(crate) fn index_sha1(b:&[u8])->[u8;20]{
    let mut bytes=b.to_vec();bytes.push(0x80);while bytes.len()%64!=56{bytes.push(0);}bytes.extend((b.len() as u64*8).to_be_bytes());
    let mut h=[0x67452301u32,0xefcdab89,0x98badcfe,0x10325476,0xc3d2e1f0];
    for block in bytes.chunks_exact(64){
        let mut w=[0u32;80];for (i,part) in block.chunks_exact(4).enumerate(){w[i]=u32::from_be_bytes(part.try_into().expect("fixed word"));}
        for i in 16..80{w[i]=(w[i-3]^w[i-8]^w[i-14]^w[i-16]).rotate_left(1);}
        let [mut a,mut b,mut c,mut d,mut e]=h;
        for (i,v) in w.into_iter().enumerate(){
            let (f,k)=match i{0..=19=>((b&c)|(!b&d),0x5a827999),20..=39=>(b^c^d,0x6ed9eba1),40..=59=>((b&c)|(b&d)|(c&d),0x8f1bbcdc),_=>(b^c^d,0xca62c1d6)};
            let t=a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(v);
            e=d;d=c;c=b.rotate_left(30);b=a;a=t;
        }
        for (o,v) in h.iter_mut().zip([a,b,c,d,e]){*o=o.wrapping_add(v);}
    }
    let mut result=[0u8;20];for (i,v) in h.into_iter().enumerate(){result[i*4..i*4+4].copy_from_slice(&v.to_be_bytes());}result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_bounds_absence_and_exact_bytes() {
        let source=tempfile::tempdir().unwrap();
        let copy=tempfile::tempdir().unwrap();
        let (sender,cancel)=tokio::sync::watch::channel(false);
        let index=source.path().join("index");
        let output=copy.path().join("index");
        assert_eq!(capture(source.path(),None,&cancel).unwrap(),None);
        fs::write(&index,b"DIRC-fixture-data").unwrap();
        let hash=capture(source.path(),Some(&output),&cancel).unwrap();
        assert_eq!(fs::read(&output).unwrap(),fs::read(&index).unwrap());
        assert_eq!(capture(source.path(),None,&cancel).unwrap(),hash);
        assert!(capture(source.path(),Some(&output),&cancel).is_err());
        fs::write(&index,b"DIRC-other-bytes!").unwrap();
        assert_ne!(capture(source.path(),None,&cancel).unwrap(),hash);
        fs::OpenOptions::new().write(true).open(&index).unwrap().set_len(MAX_INDEX+1).unwrap();
        assert!(matches!(capture(source.path(),None,&cancel),Err(f) if f.code==ErrorCode::ResourceLimit as i32));
        sender.send(true).unwrap();
        assert!(matches!(capture(source.path(),None,&cancel),Err(f) if f.code==ErrorCode::Canceled as i32));
    }

    #[test]
    fn bound_capture_refuses_distinct_directory_and_lock() {
        let source=tempfile::tempdir().unwrap();let other=tempfile::tempdir().unwrap();let copy=tempfile::tempdir().unwrap();
        let index=source.path().join("index");let output=copy.path().join("index");let (_sender,cancel)=tokio::sync::watch::channel(false);
        fs::write(&index,b"same-index-fixture").unwrap();fs::write(other.path().join("index"),b"same-index-fixture").unwrap();
        let root=Dir::open_ambient_dir(source.path(),ambient_authority()).unwrap();let md=root.dir_metadata().unwrap();
        let expected=(CapMetadataExt::dev(&md),CapMetadataExt::ino(&md));
        assert!(matches!(capture_physical_bound(other.path(),expected,Some(&output),&cancel),Err(f) if f.code==ErrorCode::StaleContext as i32));assert!(!output.exists());
        fs::write(source.path().join("index.lock"),b"fixture lock").unwrap();
        assert!(matches!(capture_physical_bound(source.path(),expected,Some(&output),&cancel),Err(f) if f.code==ErrorCode::Busy as i32));assert!(!output.exists());
        fs::remove_file(source.path().join("index.lock")).unwrap();
        let selected=capture_physical_bound(source.path(),expected,Some(&output),&cancel).unwrap().unwrap();
        assert_eq!(capture_physical_bound(source.path(),expected,None,&cancel).unwrap(),Some(selected));assert_eq!(fs::read(output).unwrap(),fs::read(index).unwrap());
    }

    #[test]
    fn rejects_linked_source_index_without_opening_it() {
        let source=tempfile::tempdir().unwrap();
        let other=tempfile::tempdir().unwrap();
        let original=other.path().join("outside");
        fs::write(&original,b"outside-index-data").unwrap();
        let index=source.path().join("index");
        let (_sender,cancel)=tokio::sync::watch::channel(false);
        // The two temp roots use the same default volume. Hard links and
        // final symlinks must not be treated as normal repository indices.
        fs::hard_link(&original,&index).unwrap();
        assert!(matches!(capture(source.path(),None,&cancel),Err(f) if f.code==ErrorCode::Unsupported as i32));
        fs::remove_file(&index).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&original,&index).unwrap();
            assert!(matches!(capture(source.path(),None,&cancel),Err(f) if f.code==ErrorCode::Unsupported as i32));
        }
        assert_eq!(fs::read(&original).unwrap(),b"outside-index-data");
    }
}
