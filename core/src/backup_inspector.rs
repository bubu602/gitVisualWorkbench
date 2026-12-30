//! Read-only inspection of explicitly selected existing backup files. An
//! archive checksum cannot prove source coverage, recovery, write permission,
//! or a durable destination. Never extracts content or runs Git.
use crate::{backup_archive::Archive,backup_manifest::{ObjectFormat,Error as ArchiveError},pb,
    git::{Cancel,failure}};
use cap_fs_ext::{MetadataExt as CapExt,FollowSymlinks,OpenOptionsFollowExt};
use cap_std::{ambient_authority,fs::{Dir,OpenOptions}};
use std::path::{Path,PathBuf};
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
struct Checked{
    report:pb::BackupInspection, refs:Vec<Vec<u8>>,
}
fn inspect(input:&pb::BackupInspectQuery,cancel:&Cancel)->Result<Checked>{
    if !input.explicitly_selected||input.archive_path.len()>8192{return Err(err());}
    let selected=Path::new(&input.archive_path);
    if !selected.is_absolute()||selected.extension().and_then(|x|x.to_str())!=Some("gda")||
        !std::fs::symlink_metadata(selected).map_err(|_|err())?.is_file(){return Err(err());}
    let path=selected.canonicalize().map_err(|_|err())?;
    let parent=path.parent().ok_or_else(err)?;let name=path.file_name().ok_or_else(err)?;
    let dir=Dir::open_ambient_dir(parent,ambient_authority()).map_err(|_|err())?;
    let initial=dir.symlink_metadata(name).map_err(|_|err())?;
    if !initial.is_file()||initial.len()>300*1024*1024||CapExt::nlink(&initial)!=1{return Err(err());}
    let mut options=OpenOptions::new();options.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]{use cap_std::fs::OpenOptionsExt;options.custom_flags(libc::O_NONBLOCK);}
    let file=dir.open_with(name,&options).map_err(|_|err())?;
    let actual=file.metadata().map_err(|_|err())?;
    if !actual.is_file()||file_identity(&actual)!=file_identity(&initial){return Err(err());}
    let mut archive=Archive::open(file.into_std(),||*cancel.borrow()).map_err(archive_err)?;
    let verified=archive.verify(||*cancel.borrow()).map_err(archive_err)?;
    let after=dir.symlink_metadata(name).map_err(|_|err())?;
    let reopen=Dir::open_ambient_dir(parent,ambient_authority()).map_err(|_|err())?;
    let reopened=reopen.symlink_metadata(name).map_err(|_|err())?;
    if !after.is_file()||!reopened.is_file()||file_identity(&initial)!=file_identity(&after)||
        file_identity(&initial)!=file_identity(&reopened)||initial.modified().ok()!=after.modified().ok()||
        initial.modified().ok()!=reopened.modified().ok()||selected.canonicalize().map_err(|_|err())?!=path||
        !std::fs::symlink_metadata(selected).map_err(|_|err())?.is_file()||*cancel.borrow(){return Err(err());}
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
