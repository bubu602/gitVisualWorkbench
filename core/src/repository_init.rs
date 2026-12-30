//! GD-012: read-only bounded initialization preflight. Real mutation adapter
//! is compiled only into Linux tests, and owns an isolated fixture root.
//! A snapshot is NOT production write authorization or a filesystem lock.
use crate::{git::{self, Cancel}, pb::{ErrorCode,Failure,InitPreflight,InitPreflightQuery,InitPreflightState}};
type Result<T> = std::result::Result<T, Failure>;

fn invalid() -> Failure {git::failure(ErrorCode::InvalidRequest,"初始化参数无效")}
fn blocked() -> Failure {git::failure(ErrorCode::Unsupported,"该平台或目标类型尚未通过安全初始化验证")}
fn stale() -> Failure {git::failure(ErrorCode::StaleContext,"初始化目标或内容已改变；请重新预检")}
fn io_failed() -> Failure {git::failure(ErrorCode::GitFailed,"无法安全读取初始化目标")}
fn limited() -> Failure {git::failure(ErrorCode::ResourceLimit,"初始化目录超出安全预检预算")}
fn canceled() -> Failure {git::failure(ErrorCode::Canceled,"预检已取消")}
fn exists() -> Failure {git::failure(ErrorCode::StaleContext,"目标、祖先或子目录已有仓库标记；请打开现有仓库，不重新初始化")}

pub(crate) fn validate(q:&InitPreflightQuery)->Result<()> {
    if !q.trusted || !std::path::Path::new(&q.directory).is_absolute() || q.directory.len()>4096 ||
        q.branch.is_empty() || q.branch.len()>240 || q.branch.starts_with('-') ||
        q.branch.eq_ignore_ascii_case("HEAD") || q.branch.to_ascii_lowercase().starts_with("refs/") ||
        !q.branch.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-/".contains(&b)) ||
        !matches!(q.object_format.as_str(),"default"|"sha1"|"sha256") {return Err(invalid());}
    if !q.previous_snapshot_id.is_empty()&&!git::is_oid(&q.previous_snapshot_id,64){return Err(invalid());}
    if q.bare{return Err(blocked());}
    Ok(())
}
pub(crate) fn inspect(q:&InitPreflightQuery,cancel:&Cancel)->Result<InitPreflight>{
    validate(q)?;
    #[cfg(target_os="linux")]
    {
        let path=std::path::Path::new(&q.directory);
        let mut result=InitPreflight{directory:q.directory.clone(),branch:q.branch.clone(),object_format:q.object_format.clone(),
            read_only:true,production_create_available:false,previous_snapshot_id:q.previous_snapshot_id.clone(),..Default::default()};
        if q.previous_snapshot_id.is_empty(){
            if let Some(marker)=linux::existing_direct(path,cancel)?{
                result.state=InitPreflightState::InitPreflightExistingDirectMarker as i32;
                result.snapshot_id=marker.token;result.observed_head=marker.head;
                return Ok(result);
            }
        }
        let seal=match linux::observe(path,cancel,false){
            Ok(v)=>v,
            Err(e) if !q.previous_snapshot_id.is_empty()&&e.code!=ErrorCode::Canceled as i32=>{
                result.state=InitPreflightState::InitPreflightTargetConflict as i32;return Ok(result);
            },
            Err(e)=>return Err(e),
        };
        let token=seal.token(q);
        if !q.previous_snapshot_id.is_empty()&&q.previous_snapshot_id!=token{
            result.state=InitPreflightState::InitPreflightTargetConflict as i32;return Ok(result);
        }
        result.state=InitPreflightState::InitPreflightSourceObserved as i32;
        result.snapshot_id=token;result.files=seal.files;result.directories=seal.directories;result.total_bytes=seal.bytes;
        result.entries=seal.preview;result.preview_truncated=seal.preview_truncated;
        Ok(result)
    }
    #[cfg(not(target_os="linux"))]
    {let _=cancel;Err(blocked())}
}

pub(crate) fn verify_existing_marker(directory:&str,token:&str,cancel:&Cancel)->Result<()>{
    if !std::path::Path::new(directory).is_absolute()||directory.len()>4096||!git::is_oid(token,64){return Err(invalid());}
    #[cfg(target_os="linux")]
    {
        let observed=linux::existing_direct(std::path::Path::new(directory),cancel)?.ok_or_else(stale)?;
        if observed.token!=token{return Err(stale());}
        Ok(())
    }
    #[cfg(not(target_os="linux"))]
    {let _=cancel;Err(blocked())}
}

#[cfg(target_os="linux")]
mod linux{
    use super::*;
    use cap_fs_ext::{DirExt,FollowSymlinks,MetadataExt,OpenOptionsFollowExt};
    use cap_std::{ambient_authority,fs::{Dir,Metadata,OpenOptions,OpenOptionsExt}};
    use sha2::{Digest,Sha256};
    use std::{ffi::OsStr,io::Read,os::{fd::AsRawFd,unix::{ffi::OsStrExt,fs::MetadataExt as StdMetadataExt}},
        path::{Component,Path}};
    const MAX_ENTRIES:u32=4096;
    const MAX_BYTES:u64=16*1024*1024;
    const MAX_DEPTH:u32=32;
    type Id=(u64,u64);
    fn id(m:&Metadata)->Id{(m.dev(),m.ino())}
    fn mount(file:&std::fs::File)->Result<u64>{
        let mut s=std::mem::MaybeUninit::<libc::statx>::zeroed();
        if unsafe{libc::statx(file.as_raw_fd(),c"".as_ptr(),libc::AT_EMPTY_PATH|libc::AT_STATX_SYNC_AS_STAT,libc::STATX_MNT_ID,s.as_mut_ptr())}!=0{return Err(blocked());}
        let s=unsafe{s.assume_init()};
        if s.stx_mask&libc::STATX_MNT_ID==0{return Err(blocked());}Ok(s.stx_mnt_id)
    }
    fn check(c:&Cancel)->Result<()>{if *c.borrow(){Err(canceled())}else{Ok(())}}
    fn entries(dir:&Dir,c:&Cancel,budget:&mut u32)->Result<Vec<std::ffi::OsString>>{
        let mut names=Vec::new();
        for e in dir.entries().map_err(|_|io_failed())?{
            check(c)?; *budget+=1;if *budget>MAX_ENTRIES{return Err(limited());}
            names.push(e.map_err(|_|io_failed())?.file_name());
        }
        names.sort();Ok(names)
    }
    fn marker(names:&[std::ffi::OsString])->bool{
        let has=|n:&[u8]|names.iter().any(|x|x.as_bytes().eq_ignore_ascii_case(n));
        has(b".git")||(has(b"HEAD")&&has(b"objects")&&has(b"refs"))
    }
    fn hash(h:&mut Sha256,bytes:&[u8]){h.update((bytes.len() as u64).to_be_bytes());h.update(bytes);}
    fn identity(h:&mut Sha256,i:Id){h.update(i.0.to_be_bytes());h.update(i.1.to_be_bytes());}
    pub(super) struct Seal{pub files:u32,pub directories:u32,pub bytes:u64,seal:[u8;32],root:Id,chain:[u8;32],pub preview:Vec<crate::pb::InitPreviewEntry>,pub preview_truncated:bool}
    impl PartialEq for Seal{fn eq(&self,o:&Self)->bool{self.seal==o.seal&&self.root==o.root&&self.chain==o.chain&&self.files==o.files&&self.directories==o.directories&&self.bytes==o.bytes}}
    impl Eq for Seal{}
    impl Seal{pub(super) fn token(&self,q:&InitPreflightQuery)->String{
        let mut digest=Sha256::new();hash(&mut digest,b"gitdock/init-source-observation/v2");hash(&mut digest,&self.seal);
        hash(&mut digest,q.directory.as_bytes());hash(&mut digest,q.branch.as_bytes());hash(&mut digest,q.object_format.as_bytes());
        format!("{:x}",digest.finalize())
    }}
    #[derive(PartialEq,Eq)]
    pub(super) struct ExistingMarker{pub token:String,pub head:String}
    fn direct_marker_once(path:&Path,c:&Cancel)->Result<Option<ExistingMarker>>{
        let mut budget=0;let(dir,mut digest)=open_chain(path,c,&mut budget)?;
        let names=entries(&dir,c,&mut budget)?;
        let markers=names.iter().filter(|n|n.as_bytes().eq_ignore_ascii_case(b".git")).collect::<Vec<_>>();
        if markers.is_empty(){return Ok(None);}
        if markers.len()!=1||markers[0].as_bytes()!=b".git"||
            [b"HEAD".as_slice(),b"objects".as_slice(),b"refs".as_slice()].iter().all(|n|names.iter().any(|p|p.as_bytes().eq_ignore_ascii_case(n))){return Err(exists());}
        let root=id(&dir.dir_metadata().map_err(|_|io_failed())?);let root_mount=mount(&dir.try_clone().map_err(|_|io_failed())?.into_std_file())?;
        let meta=dir.symlink_metadata(".git").map_err(|_|stale())?;
        if !meta.is_dir()||id(&meta).0!=root.0{return Err(exists());}
        let git=dir.open_dir_nofollow(".git").map_err(|_|exists())?;
        if id(&git.dir_metadata().map_err(|_|io_failed())?)!=id(&meta)||mount(&git.try_clone().map_err(|_|io_failed())?.into_std_file())?!=root_mount{return Err(stale());}
        hash(&mut digest,b"direct-marker/v1");identity(&mut digest,root);identity(&mut digest,id(&meta));digest.update(root_mount.to_be_bytes());
        for name in ["objects","refs"]{
            let m=git.symlink_metadata(name).map_err(|_|exists())?;
            if !m.is_dir()||id(&m).0!=root.0{return Err(exists());}
            let child=git.open_dir_nofollow(name).map_err(|_|exists())?;
            if id(&child.dir_metadata().map_err(|_|io_failed())?)!=id(&m)||mount(&child.into_std_file())?!=root_mount{return Err(stale());}
            identity(&mut digest,id(&m));
        }
        let head=git.symlink_metadata("HEAD").map_err(|_|exists())?;
        if !head.is_file()||head.nlink()!=1||head.len()>1024||id(&head).0!=root.0{return Err(exists());}
        let mut options=OpenOptions::new();options.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
        let file=git.open_with("HEAD",&options).map_err(|_|exists())?.into_std();
        let pre=file.metadata().map_err(|_|io_failed())?;
        if !pre.is_file()||StdMetadataExt::nlink(&pre)!=1||(StdMetadataExt::dev(&pre),StdMetadataExt::ino(&pre))!=id(&head)||pre.len()!=head.len()||mount(&file)?!=root_mount{return Err(stale());}
        let mut bytes=Vec::new();(&file).take(1025).read_to_end(&mut bytes).map_err(|_|io_failed())?;
        let post=file.metadata().map_err(|_|io_failed())?;
        if bytes.len() as u64!=pre.len()||pre.ctime()!=post.ctime()||pre.ctime_nsec()!=post.ctime_nsec()||pre.mtime()!=post.mtime()||pre.mtime_nsec()!=post.mtime_nsec(){return Err(stale());}
        let raw=std::str::from_utf8(&bytes).map_err(|_|exists())?.strip_suffix('\n').ok_or_else(exists)?;
        if !(git::is_oid(raw,40)||git::is_oid(raw,64)||raw.strip_prefix("ref: refs/heads/").is_some_and(|v|!v.is_empty()&&v.len()<=240&&v.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-/".contains(&b)))){return Err(exists());}
        hash(&mut digest,&bytes);identity(&mut digest,id(&head));digest.update(pre.ctime().to_be_bytes());digest.update(pre.ctime_nsec().to_be_bytes());digest.update(pre.mtime().to_be_bytes());digest.update(pre.mtime_nsec().to_be_bytes());
        let token=format!("{:x}",digest.finalize());
        check(c)?;Ok(Some(ExistingMarker{token,head:raw.to_owned()}))
    }
    pub(super) fn existing_direct(path:&Path,c:&Cancel)->Result<Option<ExistingMarker>>{
        let first=direct_marker_once(path,c)?;let second=direct_marker_once(path,c)?;
        if first!=second{return Err(stale());}Ok(first)
    }
    fn open_chain(path:&Path,c:&Cancel,budget:&mut u32)->Result<(Dir,Sha256)>{
        // Reject lexical aliases (including trailing slashes, dot and dot-dot),
        // and every symlink by opening literal names relative to pinned fds.
        if path.canonicalize().map_err(|_|io_failed())?.as_os_str()!=path.as_os_str()||path.as_os_str().as_bytes().ends_with(b"/"){return Err(blocked());}
        let mut dir=Dir::open_ambient_dir("/",ambient_authority()).map_err(|_|io_failed())?;
        let mut digest=Sha256::new();hash(&mut digest,b"gitdock/init/v1");
        identity(&mut digest,id(&dir.dir_metadata().map_err(|_|io_failed())?));
        for part in path.components(){
            let Component::Normal(name)=part else{if part==Component::RootDir{continue;}return Err(blocked());};
            let names=entries(&dir,c,budget)?;
            if marker(&names){
                // An exact empty .git directory in an ancestor is not a Git
                // repository. Treat it as a bound observation, not a bypass:
                // aliases, files, links, malformed nonempty metadata, and bare
                // markers are all rejected. The selected root and descendants
                // never receive this exception.
                let bare_markers=[b"HEAD".as_slice(),b"objects".as_slice(),b"refs".as_slice()]
                    .iter().all(|n|names.iter().any(|p|p.as_bytes().eq_ignore_ascii_case(n)));
                let git_names:Vec<_>=names.iter().filter(|p|p.as_bytes().eq_ignore_ascii_case(b".git")).collect();
                if bare_markers||git_names.len()!=1||git_names[0].as_bytes()!=b".git"{return Err(exists());}
                let before=dir.symlink_metadata(".git").map_err(|_|stale())?;
                if !before.is_dir(){return Err(exists());}
                let empty=dir.open_dir_nofollow(".git").map_err(|_|exists())?;
                let actual=empty.dir_metadata().map_err(|_|io_failed())?;
                if id(&before)!=id(&actual)||!entries(&empty,c,budget)?.is_empty(){return Err(exists());}
                hash(&mut digest,b"ancestor-empty-marker");
                identity(&mut digest,id(&actual));
                digest.update(mount(&empty.into_std_file())?.to_be_bytes());
            }else{hash(&mut digest,b"ancestor-no-marker");}
            if !names.iter().any(|n|n==name){return Err(stale());}
            let before=dir.symlink_metadata(name).map_err(|_|stale())?;
            if !before.is_dir(){return Err(blocked());}
            dir=dir.open_dir_nofollow(name).map_err(|_|blocked())?;
            if id(&dir.dir_metadata().map_err(|_|io_failed())?)!=id(&before){return Err(stale());}
            hash(&mut digest,name.as_bytes());identity(&mut digest,id(&before));
            digest.update(mount(&dir.try_clone().map_err(|_|io_failed())?.into_std_file())?.to_be_bytes());
        }
        Ok((dir,digest))
    }
    fn walk(dir:&Dir,h:&mut Sha256,c:&Cancel,budget:&mut u32,seal:&mut Seal,depth:u32,root:Id,root_mount:u64,skip_root_git:bool)->Result<()>{
        if depth>MAX_DEPTH{return Err(limited());}
        let before=dir.dir_metadata().map_err(|_|io_failed())?;
        let mut names=entries(dir,c,budget)?;
        if skip_root_git&&depth==0{names.retain(|x|x!=OsStr::new(".git"));}
        if marker(&names){return Err(exists());}
        for name in names{
            check(c)?;hash(h,name.as_bytes());
            let meta=dir.symlink_metadata(&name).map_err(|_|stale())?;
            identity(h,id(&meta));
            if depth==0 {
                if seal.preview.len()<100 {
                    let display_name:String=name.to_string_lossy().chars().flat_map(|ch|
                        if ch.is_control()||matches!(ch,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'){
                            ch.escape_unicode().collect::<Vec<_>>()
                        }else{vec![ch]}).collect();
                    seal.preview.push(crate::pb::InitPreviewEntry{display_name,directory:meta.is_dir()});
                }else{seal.preview_truncated=true;}
            }
            if id(&meta).0!=root.0{return Err(blocked());}
            if meta.is_dir(){
                h.update(b"D");seal.directories+=1;
                let child=dir.open_dir_nofollow(&name).map_err(|_|blocked())?;
                if id(&child.dir_metadata().map_err(|_|io_failed())?)!=id(&meta)||
                    mount(&child.try_clone().map_err(|_|io_failed())?.into_std_file())?!=root_mount{return Err(stale());}
                walk(&child,h,c,budget,seal,depth+1,root,root_mount,false)?;
            }else if meta.is_file()&&meta.nlink()==1{
                h.update(b"F");seal.files+=1;
                seal.bytes=seal.bytes.checked_add(meta.len()).ok_or_else(limited)?;
                if seal.bytes>MAX_BYTES{return Err(limited());}
                let mut opts=OpenOptions::new();opts.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
                let file=dir.open_with(&name,&opts).map_err(|_|blocked())?.into_std();
                let pre=file.metadata().map_err(|_|io_failed())?;
                if !pre.is_file()||StdMetadataExt::nlink(&pre)!=1||(StdMetadataExt::dev(&pre),StdMetadataExt::ino(&pre))!=id(&meta)||pre.len()!=meta.len()||mount(&file)?!=root_mount{return Err(stale());}
                let mut bytes=Vec::new();(&file).take(meta.len()+1).read_to_end(&mut bytes).map_err(|_|io_failed())?;
                let post=file.metadata().map_err(|_|io_failed())?;
                if bytes.len() as u64!=meta.len()||pre.ctime()!=post.ctime()||pre.ctime_nsec()!=post.ctime_nsec()||
                    pre.mtime()!=post.mtime()||pre.mtime_nsec()!=post.mtime_nsec()||pre.mode()!=post.mode(){return Err(stale());}
                h.update(pre.mode().to_be_bytes());h.update(pre.mtime().to_be_bytes());h.update(pre.mtime_nsec().to_be_bytes());
                hash(h,&bytes);
            }else{return Err(blocked());}
        }
        let after=dir.dir_metadata().map_err(|_|io_failed())?;
        if id(&before)!=id(&after)||before.modified().map_err(|_|io_failed())?!=after.modified().map_err(|_|io_failed())?{return Err(stale());}
        h.update(b"E");Ok(())
    }
    pub(super) fn observe(path:&Path,c:&Cancel,skip_root_git:bool)->Result<Seal>{
        let mut budget=0;
        let (dir,mut h)=open_chain(path,c,&mut budget)?;
        let root=id(&dir.dir_metadata().map_err(|_|io_failed())?);
        let chain=h.clone().finalize();
        let root_file=dir.try_clone().map_err(|_|io_failed())?.into_std_file();
        // Query effective write/search permission without creating anything.
        if unsafe{libc::syscall(libc::SYS_faccessat2,root_file.as_raw_fd(),c"".as_ptr(),
            libc::W_OK|libc::X_OK,libc::AT_EMPTY_PATH|libc::AT_EACCESS)}!=0{return Err(blocked());}
        let root_mount=mount(&dir.try_clone().map_err(|_|io_failed())?.into_std_file())?;
        let mut seal=Seal{files:0,directories:0,bytes:0,seal:[0;32],root,chain:chain.into(),preview:Vec::new(),preview_truncated:false};
        walk(&dir,&mut h,c,&mut budget,&mut seal,0,root,root_mount,skip_root_git)?;
        // Reopen the full no-follow chain and compare directory inode after scan.
        let (again,again_chain)=open_chain(path,c,&mut budget)?;
        if again_chain.finalize()!=chain||id(&again.dir_metadata().map_err(|_|io_failed())?)!=root{return Err(stale());}
        seal.seal=h.finalize().into();Ok(seal)
    }

    #[cfg(test)]
    mod fixture;
}
