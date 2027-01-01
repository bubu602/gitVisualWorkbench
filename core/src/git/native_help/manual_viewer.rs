//! Metadata-only capability in the exact isolated explicit MAN-format scope.
//! Upstream Git's MAN fallback with no configured viewers is the fixed `man`
//! basename, after prepending its actual exec path to the inherited PATH.
//! This is not a probe of the user's actual configuration or a viewer launch.
use super::*;
use crate::pb::{NativeManualViewerObservation as Observation,NativeManualViewerState as State,
    NativeManualViewerScope as Scope,NativeManualViewerReason as Reason};

pub(super) fn not_listed()->Observation{
    Observation{state:State::NativeManualViewerUnknown as i32,reason:Reason::NativeManualReasonTopicNotListed as i32,..Default::default()}
}
#[cfg(not(target_os="linux"))]
impl Git{
    pub(super) async fn observe_manual_viewer<F>(&self,_isolated:&F,_config:&Path,_absent:&Path,_cancel:Cancel)->Result<Observation>
        where F:Fn(&[String])->Command+Sync{
        Ok(Observation{state:State::NativeManualViewerUnknown as i32,reason:Reason::NativeManualReasonUnsupportedPlatform as i32,..Default::default()})
    }
}

#[cfg(target_os="linux")]
mod linux{
    use super::*;
    use std::{ffi::{OsStr,CString},fs::{File,Metadata,OpenOptions},io::Read,
        os::fd::{AsRawFd,FromRawFd},os::unix::{ffi::OsStrExt,fs::{MetadataExt,OpenOptionsExt}},path::Component};
    type Checked<T>=std::result::Result<T,Reason>;
    const MAX_DIRS:usize=32;
    const MAX_PATH_BYTES:usize=8192;
    const MAX_COMPONENT_BYTES:usize=4096;
    const MAX_EXECUTABLE_BYTES:u64=128*1024*1024;
    const META_TIME:Duration=Duration::from_secs(4);
    const NATIVE_TIME:Duration=Duration::from_secs(4);
    fn unknown(reason:Reason)->Observation{
        Observation{state:State::NativeManualViewerUnknown as i32,scope:Scope::NativeManualScopeIsolatedLinuxDefaultManLookup as i32,
            reason:reason as i32,configured_viewers_excluded:true,..Default::default()}
    }
    fn budget(start:Instant,cancel:&Cancel)->Checked<()> {
        if *cancel.borrow()||start.elapsed()>META_TIME{Err(Reason::NativeManualReasonBudgetExceeded)}else{Ok(())}
    }
    fn stamp(m:&Metadata)->Vec<u8>{
        // Exclude access time: metadata/content observation can itself update
        // it. Identity and observable modifications must agree twice.
        let values=[m.dev(),m.ino(),m.mode() as u64,m.uid() as u64,m.gid() as u64,m.nlink(),m.size(),m.mtime() as u64,m.mtime_nsec() as u64,m.ctime() as u64,m.ctime_nsec() as u64];
        values.into_iter().flat_map(u64::to_be_bytes).collect()
    }
    #[derive(PartialEq,Eq)]
    struct Identity{digest:Vec<u8>,stamp:Vec<u8>}
    fn selected_identity(exe:&Path,cancel:&Cancel)->Checked<Identity>{
        let bad=||Reason::NativeManualReasonGitIdentityUnverified;
        let start=Instant::now();budget(start,cancel)?;
        if !exe.is_absolute()||exe.canonicalize().map_err(|_|bad())?!=exe{return Err(bad());}
        // This is the already explicitly trusted Git executable, not the
        // viewer candidate. Bound content hashing, no follow or device read.
        let name=CString::new(exe.as_os_str().as_bytes()).map_err(|_|bad())?;
        let fd=unsafe{libc::open(name.as_ptr(),libc::O_PATH|libc::O_NOFOLLOW|libc::O_CLOEXEC)};if fd<0{return Err(bad());}
        // O_PATH cannot open a device for I/O. Verify regular metadata before
        // reading our own retained FD; do not reopen an arbitrary raced path.
        let pinned=unsafe{File::from_raw_fd(fd)};let first=pinned.metadata().map_err(|_|bad())?;
        if !first.is_file()||first.len()==0||first.len()>MAX_EXECUTABLE_BYTES||stamp(&std::fs::symlink_metadata(exe).map_err(|_|bad())?)!=stamp(&first){return Err(bad());}
        let initial=stamp(&first);let mut file=OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK|libc::O_CLOEXEC).open(format!("/proc/self/fd/{}",pinned.as_raw_fd())).map_err(|_|bad())?;
        if stamp(&file.metadata().map_err(|_|bad())?)!=initial{return Err(bad());}
        let mut hash=Sha256::new();let mut bytes=0u64;let mut buf=[0u8;64*1024];
        loop{budget(start,cancel)?;let n=Read::read(&mut file,&mut buf).map_err(|_|bad())?;if n==0{break;}bytes=bytes.checked_add(n as u64).ok_or_else(bad)?;if bytes>MAX_EXECUTABLE_BYTES||bytes>first.len(){return Err(bad());}hash.update(&buf[..n]);}
        budget(start,cancel)?;
        if bytes!=first.len()||stamp(&file.metadata().map_err(|_|bad())?)!=initial||stamp(&pinned.metadata().map_err(|_|bad())?)!=initial||stamp(&std::fs::symlink_metadata(exe).map_err(|_|bad())?)!=initial||exe.canonicalize().map_err(|_|bad())?!=exe{return Err(bad());}
        Ok(Identity{digest:hash.finalize().to_vec(),stamp:initial})
    }
    fn safe_absolute(path:&Path)->bool{
        let raw=path.as_os_str().as_bytes();!raw.is_empty()&&raw.len()<=MAX_COMPONENT_BYTES&&path.is_absolute()&&std::str::from_utf8(raw).is_ok()&&raw.iter().all(|b|*b>=0x20&&*b!=0x7f&&*b!=b':')&&path.components().all(|component|matches!(component,Component::RootDir|Component::Normal(_)))
    }
    fn parse_exec_path(raw:&[u8])->Checked<PathBuf>{
        let raw=raw.strip_suffix(b"\n").ok_or(Reason::NativeManualReasonExecPathUnverified)?;
        let path=PathBuf::from(OsStr::from_bytes(raw));if safe_absolute(&path){Ok(path)}else{Err(Reason::NativeManualReasonExecPathUnverified)}
    }
    fn parse_search_path(raw:&OsStr,exec:&Path)->Checked<Vec<PathBuf>>{
        let bytes=raw.as_bytes();if bytes.is_empty()||bytes.len()>MAX_PATH_BYTES||!safe_absolute(exec){return Err(Reason::NativeManualReasonPathUnavailableOrMalformed);}
        let mut dirs=vec![exec.to_owned()];for dir in std::env::split_paths(raw){if dirs.len()>=MAX_DIRS||!safe_absolute(&dir){return Err(Reason::NativeManualReasonPathUnavailableOrMalformed);}dirs.push(dir);}
        if dirs.len()<2{return Err(Reason::NativeManualReasonPathUnavailableOrMalformed);}Ok(dirs)
    }
    fn private_scope(config:&Path,absent:&Path)->Checked<Vec<u8>>{
        let bad=||Reason::NativeManualReasonIsolationUnverified;
        let root=config.parent().ok_or_else(bad)?;
        let root_meta=std::fs::symlink_metadata(root).map_err(|_|bad())?;
        let meta=std::fs::symlink_metadata(config).map_err(|_|bad())?;
        if !root_meta.is_dir()||root.canonicalize().map_err(|_|bad())?!=root||!meta.is_file()||meta.len()!=0||Some(root)!=absent.parent()||!config.is_absolute()||!matches!(std::fs::symlink_metadata(absent),Err(e) if e.kind()==std::io::ErrorKind::NotFound){return Err(bad());}
        let mut evidence=stamp(&root_meta);evidence.extend(stamp(&meta));Ok(evidence)
    }
    fn add(hash:&mut Sha256,value:&[u8]){hash.update((value.len() as u64).to_be_bytes());hash.update(value);}
    #[derive(PartialEq,Eq)]
    struct Scan{state:State,reason:Reason,checked:u32,entire:bool,digest:Vec<u8>}
    fn scan(dirs:&[PathBuf],path:&OsStr,exe:&Path,version:&str,identity:&Identity,private_config:&[u8],cancel:&Cancel)->Checked<Scan>{
        let start=Instant::now();let mut digest=Sha256::new();digest.update(b"GitDock isolated Linux MAN lookup metadata v1\0");
        for field in [exe.as_os_str().as_bytes(),version.as_bytes(),identity.digest.as_slice(),identity.stamp.as_slice(),path.as_bytes(),private_config]{add(&mut digest,field);}
        // Commit to the exact ordered search scope even when an executable
        // candidate is found before the end. Do not export any path strings.
        add(&mut digest,&(dirs.len() as u64).to_be_bytes());for dir in dirs{add(&mut digest,dir.as_os_str().as_bytes());}
        let mut checked=0u32;
        for dir in dirs{
            budget(start,cancel)?;let bad=||Reason::NativeManualReasonDirectoryUnverified;
            let canonical=dir.canonicalize().map_err(|_|bad())?;if !safe_absolute(&canonical){return Err(bad());}
            let handle=OpenOptions::new().read(true).custom_flags(libc::O_DIRECTORY|libc::O_NOFOLLOW|libc::O_CLOEXEC).open(&canonical).map_err(|_|bad())?;
            let before=handle.metadata().map_err(|_|bad())?;if !before.is_dir(){return Err(bad());}let mark=stamp(&before);
            if stamp(&std::fs::symlink_metadata(&canonical).map_err(|_|bad())?)!=mark||dir.canonicalize().map_err(|_|bad())?!=canonical{return Err(bad());}
            add(&mut digest,canonical.as_os_str().as_bytes());add(&mut digest,&mark);checked+=1;
            // Only this one fixed basename, relative to the pinned directory.
            // O_PATH observes metadata without reading or executing candidate
            // code, including a symlink itself (which stays Unknown).
            let fd=unsafe{libc::openat(handle.as_raw_fd(),b"man\0".as_ptr().cast(),libc::O_PATH|libc::O_NOFOLLOW|libc::O_CLOEXEC)};
            let mut found=false;
            if fd<0{
                if std::io::Error::last_os_error().raw_os_error()!=Some(libc::ENOENT){return Err(Reason::NativeManualReasonCandidateAccessUnverified);}
                add(&mut digest,b"absent");
            }else{
                // SAFETY: the nonnegative FD is newly owned; File closes it.
                let candidate=unsafe{File::from_raw_fd(fd)};let meta=candidate.metadata().map_err(|_|Reason::NativeManualReasonCandidateAccessUnverified)?;
                if !meta.is_file(){return Err(Reason::NativeManualReasonCandidateAmbiguous);}
                // Effective execute access of this same held entry, not a
                // shell, exec, loader check, signature or functioning viewer
                // assertion. Unknown on unsupported kernel/access/ACL result.
                let access=unsafe{libc::syscall(libc::SYS_faccessat2,candidate.as_raw_fd(),b"\0".as_ptr().cast::<libc::c_char>(),libc::X_OK,libc::AT_EMPTY_PATH|libc::AT_EACCESS)};
                if access!=0{return Err(Reason::NativeManualReasonCandidateAccessUnverified);}
                let candidate_stamp=stamp(&meta);if stamp(&candidate.metadata().map_err(|_|Reason::NativeManualReasonCandidateAccessUnverified)?)!=candidate_stamp{return Err(Reason::NativeManualReasonObservationChanged);}
                add(&mut digest,b"executable candidate only");add(&mut digest,&candidate_stamp);found=true;
            }
            if stamp(&handle.metadata().map_err(|_|bad())?)!=mark||stamp(&std::fs::symlink_metadata(&canonical).map_err(|_|bad())?)!=mark||dir.canonicalize().map_err(|_|bad())?!=canonical{return Err(Reason::NativeManualReasonObservationChanged);}
            budget(start,cancel)?;
            if found{return Ok(Scan{state:State::NativeManualViewerExecutableCandidateObserved,reason:Reason::NativeManualReasonExecutableCandidate,checked,entire:false,digest:digest.finalize().to_vec()});}
        }
        Ok(Scan{state:State::NativeManualViewerAbsentObserved,reason:Reason::NativeManualReasonAllEntriesAbsent,checked,entire:true,digest:digest.finalize().to_vec()})
    }
    impl Git{
        async fn viewer_native_value<F>(&self,isolated:&F,path:&OsStr,arg:&str,cancel:Cancel)->Result<Option<Vec<u8>>>
            where F:Fn(&[String])->Command+Sync{
            let args=[arg.to_owned()];let mut command=isolated(&args);command.env("PATH",path);
            match self.run_child_diagnostic(command,None,cancel.clone(),NATIVE_TIME,true,None,8192,false).await{
                Ok((Some(0),out,err)) if err.is_empty()=>Ok(Some(out)),Ok(_)=>Ok(None),Err(e) if e.code==ErrorCode::Canceled as i32||*cancel.borrow()=>Err(canceled()),Err(_)=>Ok(None)
            }
        }
        pub(in super::super) async fn observe_manual_viewer<F>(&self,isolated:&F,config:&Path,absent:&Path,cancel:Cancel)->Result<Observation>
            where F:Fn(&[String])->Command+Sync{
            if *cancel.borrow(){return Err(canceled());}
            // We never inspect a configured viewer command or its value.
            // The selected no-repo sanitized runner excludes that override;
            // if present in ambient scope, do not extrapolate its behavior.
            if std::env::var_os("GIT_MAN_VIEWER").is_some(){return Ok(unknown(Reason::NativeManualReasonAmbientViewerOverrideExcluded));}
            let Some(path)=std::env::var_os("PATH") else{return Ok(unknown(Reason::NativeManualReasonPathUnavailableOrMalformed));};
            let private_config=match private_scope(config,absent){Ok(v)=>v,Err(reason)=>return Ok(unknown(reason))};
            if parse_search_path(&path,Path::new("/")).is_err(){return Ok(unknown(Reason::NativeManualReasonPathUnavailableOrMalformed));}
            let identity=match selected_identity(&self.exe,&cancel){Ok(v)=>v,Err(reason)=>{if *cancel.borrow(){return Err(canceled());}return Ok(unknown(reason));}};
            let first_version=self.viewer_native_value(isolated,&path,"--version",cancel.clone()).await?;
            if first_version.as_deref().and_then(|b|b.strip_suffix(b"\n"))!=Some(self.version.as_bytes()){return Ok(unknown(Reason::NativeManualReasonGitIdentityUnverified));}
            let first_exec=self.viewer_native_value(isolated,&path,"--exec-path",cancel.clone()).await?;
            let Some(first_exec)=first_exec else{return Ok(unknown(Reason::NativeManualReasonExecPathUnverified));};
            let exec=match parse_exec_path(&first_exec){Ok(v)=>v,Err(reason)=>return Ok(unknown(reason))};
            let dirs=match parse_search_path(&path,&exec){Ok(v)=>v,Err(reason)=>return Ok(unknown(reason))};
            if private_scope(config,absent).ok().as_ref()!=Some(&private_config){return Ok(unknown(Reason::NativeManualReasonObservationChanged));}
            let first=match scan(&dirs,&path,&self.exe,&self.version,&identity,&private_config,&cancel){Ok(v)=>v,Err(reason)=>{if *cancel.borrow(){return Err(canceled());}return Ok(unknown(reason));}};
            let second_version=self.viewer_native_value(isolated,&path,"--version",cancel.clone()).await?;
            let second_exec=self.viewer_native_value(isolated,&path,"--exec-path",cancel.clone()).await?;
            if second_version!=first_version||second_exec.as_deref()!=Some(first_exec.as_slice())||std::env::var_os("PATH").as_ref()!=Some(&path)||std::env::var_os("GIT_MAN_VIEWER").is_some(){return Ok(unknown(Reason::NativeManualReasonObservationChanged));}
            let second=match scan(&dirs,&path,&self.exe,&self.version,&identity,&private_config,&cancel){Ok(v)=>v,Err(_)=>{if *cancel.borrow(){return Err(canceled());}return Ok(unknown(Reason::NativeManualReasonObservationChanged));}};
            let after=match selected_identity(&self.exe,&cancel){Ok(v)=>v,Err(_)=>{if *cancel.borrow(){return Err(canceled());}return Ok(unknown(Reason::NativeManualReasonObservationChanged));}};
            if first!=second||identity!=after||private_scope(config,absent).ok().as_ref()!=Some(&private_config)||std::env::var_os("PATH").as_ref()!=Some(&path)||std::env::var_os("GIT_MAN_VIEWER").is_some(){return Ok(unknown(Reason::NativeManualReasonObservationChanged));}
            if *cancel.borrow(){return Err(canceled());}
            Ok(Observation{scope:Scope::NativeManualScopeIsolatedLinuxDefaultManLookup as i32,state:first.state as i32,reason:first.reason as i32,selected_git_sha256:identity.digest,lookup_scope_sha256:first.digest,search_directories_checked:first.checked,configured_viewers_excluded:true,viewer_execution_attempted:false,entire_lookup_observed:first.entire})
        }
    }
    #[cfg(test)]
    mod tests{
        use super::*;
        #[test]fn malformed_scope_is_never_a_missing_viewer(){
            for raw in [b"relative".as_slice(),b"/tmp\n/else\n",b"/tmp:other\n",b"/tmp/../else\n",b"/tmp\0bad\n",b"/tmp\nextra\n"]{assert!(parse_exec_path(raw).is_err());}
            for raw in ["","relative","/tmp:",":/tmp","/tmp:relative","/tmp/../other"]{assert!(parse_search_path(OsStr::new(raw),Path::new("/usr/lib/git-core")).is_err());}
            let d=parse_exec_path(b"/usr/lib/git-core\n").unwrap();assert_eq!(parse_search_path(OsStr::new("/tmp/private/bin"),&d).unwrap(),vec![d,PathBuf::from("/tmp/private/bin")]);
        }
    }
}
