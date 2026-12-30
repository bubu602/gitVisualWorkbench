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
pub(crate) fn capture_physical(git_dir:&Path,destination:Option<&Path>,cancel:&Cancel)
    -> Result<Option<PhysicalSnapshot>> {
    check_cancel(cancel)?;
    let root=Dir::open_ambient_dir(git_dir,ambient_authority()).map_err(|_| failed())?;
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
