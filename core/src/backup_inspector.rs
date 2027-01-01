//! Read-only inspection of explicitly selected existing backup files. An
//! archive checksum cannot prove source coverage, recovery, write permission,
//! or a durable destination. Never extracts content or runs Git.
use crate::{backup_archive::Archive,backup_manifest::{ObjectFormat,Error as ArchiveError},pb,
    git::{Cancel,failure}};
use cap_fs_ext::{DirExt,MetadataExt as CapExt,FollowSymlinks,OpenOptionsFollowExt};
use cap_std::{ambient_authority,fs::{Dir,OpenOptions}};
use std::{path::{Path,PathBuf},io::{Read,Seek,SeekFrom}};
use sha2::{Digest,Sha256};
type Result<T>=std::result::Result<T,pb::Failure>;
fn err()->pb::Failure{failure(pb::ErrorCode::InvalidRequest,"备份文件或目标未通过只读核验")}
fn archive_err(e:ArchiveError)->pb::Failure{
    failure(match e{ArchiveError::Canceled=>pb::ErrorCode::Canceled,ArchiveError::Limit=>pb::ErrorCode::ResourceLimit,
        ArchiveError::Unsupported=>pb::ErrorCode::Unsupported,_=>pb::ErrorCode::InvalidRequest},"备份内容核验未通过")
}
fn canonical_directory(input:&str)->Result<PathBuf>{
    if input.is_empty()||input.len()>8192{return Err(err());}
    let path=PathBuf::from(input);
    if !path.is_absolute()||!std::fs::symlink_metadata(&path).map_err(|_|err())?.is_dir(){return Err(err());}
    path.canonicalize().map_err(|_|err())
}
fn file_identity(m:&cap_std::fs::Metadata)->(u64,u64,u64){
    (CapExt::dev(m),CapExt::ino(m),m.len())
}
// Exactly the desktop no-follow physical-file identity encoding. Check
// the actual independent handle before any archive bytes are parsed.
fn bound_changed()->pb::Failure{failure(pb::ErrorCode::StaleContext,"已选备份物理身份或清单变化，请重新选择")}
fn bound_identity(file:&std::fs::File)->Result<Vec<u8>>{
    #[cfg(unix)]{
        use std::os::unix::fs::MetadataExt as StdExt;
        let m:std::fs::Metadata=file.metadata().map_err(|_|bound_changed())?;
        if !m.is_file()||StdExt::nlink(&m)!=1||StdExt::ino(&m)==0||m.len()==0||m.len()>300*1024*1024{return Err(bound_changed());}
        Ok(format!("{}:{}:{}:{}:{}:{}:{}:{}:",StdExt::dev(&m),StdExt::ino(&m),m.len(),StdExt::mode(&m),StdExt::mtime(&m) as u64,StdExt::mtime_nsec(&m) as u64,StdExt::ctime(&m) as u64,StdExt::ctime_nsec(&m) as u64).into_bytes())
    }
    #[cfg(windows)]{
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle,GetFileInformationByHandleEx,GetFileType,BY_HANDLE_FILE_INFORMATION,FILE_ATTRIBUTE_DIRECTORY,FILE_ATTRIBUTE_REPARSE_POINT,FILE_TYPE_DISK};
        #[repr(C)]struct Id{volume:u64,id:[u8;16]}
        let h=file.as_raw_handle();let mut i:BY_HANDLE_FILE_INFORMATION=unsafe{std::mem::zeroed()};let mut id=Id{volume:0,id:[0;16]};
        if unsafe{GetFileType(h)}!=FILE_TYPE_DISK||unsafe{GetFileInformationByHandle(h,&mut i)}==0||
            unsafe{GetFileInformationByHandleEx(h,18,&mut id as *mut Id as *mut _,std::mem::size_of::<Id>() as u32)}==0||
            i.dwFileAttributes&(FILE_ATTRIBUTE_DIRECTORY|FILE_ATTRIBUTE_REPARSE_POINT)!=0||i.nNumberOfLinks!=1||id.volume==0||id.id==[0;16]{return Err(bound_changed());}
        let size=((i.nFileSizeHigh as u64)<<32)|i.nFileSizeLow as u64;if size==0||size>300*1024*1024{return Err(bound_changed());}
        let raw:String=id.id.iter().map(|b|format!("{:02x}",b)).collect();
        let created=((i.ftCreationTime.dwHighDateTime as u64)<<32)|i.ftCreationTime.dwLowDateTime as u64;
        let written=((i.ftLastWriteTime.dwHighDateTime as u64)<<32)|i.ftLastWriteTime.dwLowDateTime as u64;
        let index=((i.nFileIndexHigh as u64)<<32)|i.nFileIndexLow as u64;
        Ok(format!("{}:{}:{}:{}:{}:{}:{}:{}:",raw,id.volume,size,i.dwFileAttributes,created,written,i.dwVolumeSerialNumber,index).into_bytes())
    }
    #[cfg(not(any(unix,windows)))]{let _=file;Err(bound_changed())}
}
// Walk every ancestor without following a directory alias. The caller
// binds the complete chain observed before consent, not merely the last
// directory. Hold all native capabilities through every archive scan.
struct BoundParent{dir:Dir,_held:Vec<Dir>}
fn append_parent(dir:&Dir,chain:&mut Vec<u8>)->Result<()>{
    let file=dir.try_clone().map_err(|_|bound_changed())?.into_std_file();
    #[cfg(unix)]{
        use std::os::unix::fs::MetadataExt as StdExt;
        let m:std::fs::Metadata=file.metadata().map_err(|_|bound_changed())?;
        if !m.is_dir()||StdExt::ino(&m)==0{return Err(bound_changed());}
        chain.extend(format!("{}:{}:{}:",StdExt::dev(&m),StdExt::ino(&m),StdExt::mode(&m)).bytes());Ok(())
    }
    #[cfg(windows)]{
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{GetFileInformationByHandle,GetFileInformationByHandleEx,GetFileType,BY_HANDLE_FILE_INFORMATION,FILE_ATTRIBUTE_DIRECTORY,FILE_ATTRIBUTE_REPARSE_POINT,FILE_TYPE_DISK};
        #[repr(C)]struct Id{volume:u64,id:[u8;16]}
        let h=file.as_raw_handle();let mut i:BY_HANDLE_FILE_INFORMATION=unsafe{std::mem::zeroed()};let mut id=Id{volume:0,id:[0;16]};
        if unsafe{GetFileType(h)}!=FILE_TYPE_DISK||unsafe{GetFileInformationByHandle(h,&mut i)}==0||
            unsafe{GetFileInformationByHandleEx(h,18,&mut id as *mut Id as *mut _,std::mem::size_of::<Id>() as u32)}==0||
            i.dwFileAttributes&FILE_ATTRIBUTE_DIRECTORY==0||i.dwFileAttributes&FILE_ATTRIBUTE_REPARSE_POINT!=0||id.volume==0||id.id==[0;16]{return Err(bound_changed());}
        let raw:String=id.id.iter().map(|b|format!("{:02x}",b)).collect();
        chain.extend(format!("{}:{}:{}:",raw,id.volume,i.dwFileAttributes).bytes());Ok(())
    }
    #[cfg(not(any(unix,windows)))]{let _=(file,chain);Err(bound_changed())}
}
fn bound_parent(selected:&Path,expected:&[u8])->Result<BoundParent>{
    use std::path::Component;
    let raw=selected.to_str().ok_or_else(bound_changed)?;
    if raw.contains('\0')||raw.split(['/', '\\']).any(|c|c=="."||c==".."){return Err(bound_changed());}
    let parent=selected.parent().ok_or_else(bound_changed)?;
    #[cfg(unix)]
    let (root,mut components)={
        if raw.starts_with("//")||raw.contains('\\')||selected.canonicalize().map_err(|_|bound_changed())?.as_os_str()!=selected.as_os_str(){return Err(bound_changed());}
        let mut c=parent.components();if c.next()!=Some(Component::RootDir){return Err(bound_changed());}
        (PathBuf::from("/"),c)
    };
    #[cfg(windows)]
    let (root,mut components)={
        use std::path::Prefix;
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        let normalized=raw.replace('\\',"/");
        if normalized.starts_with("//")||normalized.len()<4||normalized.as_bytes()[1]!=b':'||normalized.as_bytes()[2]!=b'/'||normalized[2..].contains(':'){return Err(bound_changed());}
        let real=selected.canonicalize().map_err(|_|bound_changed())?;
        let real=real.to_str().ok_or_else(bound_changed)?.replace('\\',"/");
        if real.strip_prefix("//?/").unwrap_or(&real)!=normalized{return Err(bound_changed());}
        let mut c=parent.components();let Some(Component::Prefix(p))=c.next()else{return Err(bound_changed())};
        if !matches!(p.kind(),Prefix::Disk(_))||c.next()!=Some(Component::RootDir){return Err(bound_changed());}
        let root=PathBuf::from(&normalized[..3]);let wide:Vec<u16>=root.as_os_str().encode_wide().chain([0]).collect();
        if unsafe{GetDriveTypeW(wide.as_ptr())}!=3{return Err(bound_changed());}
        (root,c)
    };
    #[cfg(not(any(unix,windows)))]return Err(bound_changed());
    #[cfg(any(unix,windows))]{
        let mut dir=Dir::open_ambient_dir(root,ambient_authority()).map_err(|_|bound_changed())?;
        let mut held=Vec::new();let mut chain=Vec::new();append_parent(&dir,&mut chain)?;
        for component in &mut components{
            let Component::Normal(name)=component else{return Err(bound_changed())};
            if held.len()>=128{return Err(bound_changed());}
            let child=dir.open_dir_nofollow(name).map_err(|_|bound_changed())?;
            append_parent(&child,&mut chain)?;held.push(dir);dir=child;
        }
        if chain!=expected{return Err(bound_changed());}
        Ok(BoundParent{dir,_held:held})
    }
}
// The exact canonical manifest commits every content digest. Refuse a
// changed prefix before parsing or reading the rest of the archive.
fn bound_manifest(file:&mut std::fs::File,cancel:&Cancel)->Result<Vec<u8>>{
    if *cancel.borrow(){return Err(failure(pb::ErrorCode::Canceled,"备份核验已取消"));}
    file.seek(SeekFrom::Start(0)).map_err(|_|bound_changed())?;
    let mut header=[0u8;9];file.read_exact(&mut header).map_err(|_|bound_changed())?;
    if &header[..5]!=b"GDBA\x01"{return Err(bound_changed());}
    let mut length=u32::from_be_bytes(header[5..].try_into().map_err(|_|bound_changed())?) as usize;
    if length==0||length>crate::backup_manifest::MANIFEST_MAX{return Err(bound_changed());}
    let mut hash=Sha256::new();let mut chunk=[0u8;32768];
    while length>0{
        if *cancel.borrow(){return Err(failure(pb::ErrorCode::Canceled,"备份核验已取消"));}
        let n=length.min(chunk.len());file.read_exact(&mut chunk[..n]).map_err(|_|bound_changed())?;hash.update(&chunk[..n]);length-=n;
    }
    file.seek(SeekFrom::Start(0)).map_err(|_|bound_changed())?;Ok(hash.finalize().to_vec())
}
struct Checked{
    report:pb::BackupInspection, refs:Vec<Vec<u8>>,
}
fn inspect(input:&pb::BackupInspectQuery,cancel:&Cancel)->Result<Checked>{
    if !input.explicitly_selected||input.archive_path.len()>8192{return Err(err());}
    let bound=!input.expected_archive_identity.is_empty()||!input.expected_manifest_digest.is_empty()||!input.expected_archive_parent_identity.is_empty();
    if bound&&(input.expected_archive_identity.is_empty()||input.expected_archive_identity.len()>512||input.expected_manifest_digest.len()!=32||input.expected_archive_parent_identity.is_empty()||input.expected_archive_parent_identity.len()>32768){return Err(err());}
    let selected=Path::new(&input.archive_path);
    if !selected.is_absolute()||selected.extension().and_then(|x|x.to_str())!=Some("gda")||
        !std::fs::symlink_metadata(selected).map_err(|_|err())?.is_file(){return Err(err());}
    let path=selected.canonicalize().map_err(|_|err())?;
    let parent=path.parent().ok_or_else(err)?;let name=path.file_name().ok_or_else(err)?;
    let bound_dir=if bound{Some(bound_parent(selected,&input.expected_archive_parent_identity)?)}else{None};
    let dir=if let Some(held)=&bound_dir{held.dir.try_clone().map_err(|_|bound_changed())?}else{Dir::open_ambient_dir(parent,ambient_authority()).map_err(|_|err())?};
    let initial=dir.symlink_metadata(name).map_err(|_|err())?;
    if !initial.is_file()||initial.len()>300*1024*1024||CapExt::nlink(&initial)!=1{return Err(err());}
    let mut options=OpenOptions::new();options.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]{use cap_std::fs::OpenOptionsExt;options.custom_flags(libc::O_NONBLOCK);}
    let file=dir.open_with(name,&options).map_err(|_|err())?;
    let actual=file.metadata().map_err(|_|err())?;
    if !actual.is_file()||file_identity(&actual)!=file_identity(&initial){return Err(err());}
    let mut file=file.into_std();
    let held=if bound{
        if bound_identity(&file)?!=input.expected_archive_identity||bound_manifest(&mut file,cancel)?!=input.expected_manifest_digest||
            bound_identity(&file)?!=input.expected_archive_identity{return Err(bound_changed());}
        Some(file.try_clone().map_err(|_|bound_changed())?)
    }else{None};
    let mut archive=if bound{Archive::open_bound(file,input.expected_manifest_digest.as_slice().try_into().map_err(|_|bound_changed())?,||*cancel.borrow())}else{Archive::open(file,||*cancel.borrow())}.map_err(|e|if bound&&e==ArchiveError::Stale{bound_changed()}else{archive_err(e)})?;
    let verified=archive.verify(||*cancel.borrow()).map_err(|e|if bound&&e==ArchiveError::Stale{bound_changed()}else{archive_err(e)})?;
    if bound&&verified.manifest_digest.as_slice()!=input.expected_manifest_digest.as_slice(){return Err(bound_changed());}
    let after=dir.symlink_metadata(name).map_err(|_|err())?;
    let fresh_bound_dir=if bound{Some(bound_parent(selected,&input.expected_archive_parent_identity)?)}else{None};
    let reopen=if let Some(held)=&fresh_bound_dir{held.dir.try_clone().map_err(|_|bound_changed())?}else{Dir::open_ambient_dir(parent,ambient_authority()).map_err(|_|err())?};
    let reopened=reopen.symlink_metadata(name).map_err(|_|err())?;
    if !after.is_file()||!reopened.is_file()||file_identity(&initial)!=file_identity(&after)||
        file_identity(&initial)!=file_identity(&reopened)||initial.modified().ok()!=after.modified().ok()||
        initial.modified().ok()!=reopened.modified().ok()||selected.canonicalize().map_err(|_|err())?!=path||
        !std::fs::symlink_metadata(selected).map_err(|_|err())?.is_file()||*cancel.borrow(){return Err(err());}
    if let Some(mut held)=held{
        let mut reopened_file=reopen.open_with(name,&options).map_err(|_|bound_changed())?.into_std();
        if bound_identity(&held)?!=input.expected_archive_identity||bound_identity(&reopened_file)?!=input.expected_archive_identity||
            bound_manifest(&mut held,cancel)?!=input.expected_manifest_digest||bound_manifest(&mut reopened_file,cancel)?!=input.expected_manifest_digest||
            bound_identity(&held)?!=input.expected_archive_identity||bound_identity(&reopened_file)?!=input.expected_archive_identity{return Err(bound_changed());}
    }
    let m=archive.manifest();
    let object_format=match m.object_format(){ObjectFormat::Sha1=>"sha1",ObjectFormat::Sha256=>"sha256",_=>return Err(err())};
    Ok(Checked{report:pb::BackupInspection{tree_id:input.tree_id.clone(),manifest_digest:verified.manifest_digest.to_vec(),
        manifest_version:m.version,object_format:object_format.into(),ref_count:m.refs.len() as u32,index_count:m.index.len() as u32,
        worktree_count:m.worktree.len() as u32,worktree_file_count:m.worktree.iter().filter(|e|e.kind()==crate::backup_manifest::EntryKind::Regular).count() as u32,
        unique_content_count:verified.unique_objects as u32,verified_content_bytes:verified.total_bytes,
        history_bundle_present:m.bundle.is_some(),independent_restore_proven:false,source_match_proven:false,raw_index_present:m.raw_index.is_some()},
        refs:m.refs.iter().map(|r|r.name.clone()).collect()})
}
pub(crate) fn verify(q:&pb::BackupInspectQuery,cancel:&Cancel)->Result<pb::BackupInspection>{Ok(inspect(q,cancel)?.report)}
fn component(s:&str)->bool{
    if s.is_empty()||s.len()>80||s.starts_with('-')||s.starts_with('.')||s.ends_with('.')||s.contains("..")||
        s.to_ascii_lowercase().ends_with(".lock")||!s.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b)){return false;}
    let stem=s.split('.').next().unwrap_or("").to_ascii_uppercase();
    !(matches!(stem.as_str(),"CON"|"PRN"|"AUX"|"NUL")||
        (stem.len()==4&&(stem.starts_with("COM")||stem.starts_with("LPT"))&&stem.as_bytes()[3].is_ascii_digit()))
}
fn branch(s:&str)->bool{
    !s.eq_ignore_ascii_case("HEAD")&&!s.to_ascii_lowercase().starts_with("refs/")&&s.len()<=240&&s.split('/').count()<=16&&s.split('/').all(component)
}
fn collision(a:&[u8],b:&[u8])->bool{
    let a=a.to_ascii_lowercase();let b=b.to_ascii_lowercase();
    a==b||(a.starts_with(&b)&&a.get(b.len())==Some(&b'/'))||(b.starts_with(&a)&&b.get(a.len())==Some(&b'/'))
}
pub(crate) fn precheck(q:&pb::BackupRestorePrecheckQuery,source_roots:&[PathBuf],cancel:&Cancel)->Result<pb::BackupRestorePrecheck>{
    use pb::BackupTargetState as S;
    let input=q.backup.as_ref().ok_or_else(err)?;
    if q.tree_id!=input.tree_id||!q.explicitly_selected||!component(&q.target_leaf){return Err(err());}
    let checked=inspect(input,cancel)?;
    if q.expected_manifest_digest!=checked.report.manifest_digest{return Err(failure(pb::ErrorCode::StaleContext,"备份校验标识已变化，请重新检查"));}
    let parent=canonical_directory(&q.target_parent)?;
    let target=parent.join(&q.target_leaf);
    let backup=Path::new(&input.archive_path).canonicalize().map_err(|_|err())?;
    // Case-equivalent existing siblings conservatively count as occupied,
    // even on case-sensitive filesystems. No new directory is allocated.
    let dir=Dir::open_ambient_dir(&parent,ambient_authority()).map_err(|_|err())?;
    let parent_id=dir.dir_metadata().map_err(|_|err())?;
    let roots=source_roots.iter().map(|p|p.canonicalize().map_err(|_|err())).collect::<Result<Vec<_>>>()?;
    let mut state=if roots.iter().any(|p|target.starts_with(p)||p.starts_with(&target))||
        target.starts_with(&backup)||backup.starts_with(&target){S::Overlap}else{
        match dir.symlink_metadata(&q.target_leaf){Ok(_)=>S::Occupied,
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>S::AvailableObservation,_=>S::Unverified}
    };
    if state==S::AvailableObservation{
        for (count,entry) in dir.entries().map_err(|_|err())?.enumerate(){
            if count>=10_000||*cancel.borrow(){return Err(failure(pb::ErrorCode::ResourceLimit,"目标目录检查超出范围"));}
            let entry=entry.map_err(|_|err())?;let name=entry.file_name();
            if name.to_string_lossy().eq_ignore_ascii_case(&q.target_leaf){state=S::Occupied;break;}
        }
        let fresh=Dir::open_ambient_dir(&parent,ambient_authority()).map_err(|_|err())?;
        let metadata=fresh.dir_metadata().map_err(|_|err())?;
        if (CapExt::dev(&parent_id),CapExt::ino(&parent_id))!=(CapExt::dev(&metadata),CapExt::ino(&metadata)){return Err(err());}
        match fresh.symlink_metadata(&q.target_leaf){
            Ok(_)=>state=S::Occupied,
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
            Err(_)=>state=S::Unverified,
        }
    }
    let eligible=branch(&q.branch_name);
    let name=format!("refs/heads/{}",q.branch_name);
    let collision=eligible&&checked.refs.iter().any(|r|!r.is_ascii()||collision(r,name.as_bytes()));
    Ok(pb::BackupRestorePrecheck{backup:Some(checked.report),target_state:state as i32,branch_name_eligible:eligible,
        branch_collision_in_archive:collision,execution_allowed:false})
}
