//! Metadata-only regression, no git help/man/browser/viewer invocation.
use super::*;
use gitdock_core::pb::{NativeHelpQuery,NativeManualViewerState as State,NativeManualViewerScope as Scope,NativeManualViewerReason as Reason};
fn request(capture:bool)->Action{
    Action::NativeHelp(NativeHelpQuery{topic:"status".into(),explicitly_read_builtin_usage:true,capture_manual_viewer_capability:capture})
}
#[cfg(not(target_os="linux"))]
#[test]
fn selected_manual_viewer_other_platform_unknown_without_execution(){
    let mut c=Client::new();c.hello();let Reply::NativeHelp(v)=c.call(request(true))else{panic!("actual native concise help")};
    assert!(v.builtin_listed&&!v.viewer_invoked&&!v.full_manual_verified);let o=v.manual_viewer_observation.expect("typed capability");
    assert_eq!(o.state,State::NativeManualViewerUnknown as i32);assert_eq!(o.reason,Reason::NativeManualReasonUnsupportedPlatform as i32);assert_eq!(o.scope,Scope::NativeManualScopeUnspecified as i32);
    assert!(!o.viewer_execution_attempted&&!o.entire_lookup_observed&&o.selected_git_sha256.is_empty()&&o.lookup_scope_sha256.is_empty());c.close_cleanly();
}
#[cfg(target_os="linux")]
mod linux{
    use super::*;
    use sha2::{Digest,Sha256};
    use std::{ffi::OsStr,fs,os::unix::fs::{PermissionsExt,symlink}};
    fn private_client(scratch:&Path,path:Option<&OsStr>,override_present:bool)->Client{
        let mut cmd=Command::new(env!("CARGO_BIN_EXE_gitdock-core"));
        cmd.env("TMPDIR",scratch).env("TMP",scratch).env("TEMP",scratch).env_remove("GIT_MAN_VIEWER");
        if let Some(path)=path{cmd.env("PATH",path);}else{cmd.env_remove("PATH");}
        if override_present{cmd.env("GIT_MAN_VIEWER","unsupported-fixture-viewer");}
        let child=cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();let mut c=Client{child,id:0};c.hello();c
    }
    fn fixed_oracle(private:&Path,bin:&Path,arg:&str)->Vec<u8>{
        let config=private.join("oracle-empty-config");let absent=private.join("oracle-no-repo");
        if !config.exists(){fs::OpenOptions::new().write(true).create_new(true).open(&config).unwrap();}assert_eq!(fs::metadata(&config).unwrap().len(),0);
        let mut cmd=Command::new(executable());for (key,_) in std::env::vars_os(){if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(key);}}
        let out=cmd.current_dir(private).env("PATH",bin).env("LC_ALL","C").env("LANG","C").env("LANGUAGE","C").env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",&config).env("GIT_DIR",&absent).env("HOME",private).env("XDG_CONFIG_HOME",private).env("USERPROFILE",private).arg(arg).stdin(Stdio::null()).output().unwrap();
        assert!(out.status.success()&&out.stderr.is_empty()&&!absent.exists());out.stdout
    }
    fn unknown(c:&mut Client,reason:Reason){
        let Reply::NativeHelp(v)=c.call(request(true))else{panic!("actual readonly native help")};assert!(v.builtin_listed&&!v.viewer_invoked&&!v.full_manual_verified);
        let o=v.manual_viewer_observation.expect("typed unknown");assert_eq!(o.state,State::NativeManualViewerUnknown as i32);assert_eq!(o.reason,reason as i32);assert_eq!(o.scope,Scope::NativeManualScopeIsolatedLinuxDefaultManLookup as i32);
        assert!(o.configured_viewers_excluded&&!o.viewer_execution_attempted&&!o.entire_lookup_observed&&o.selected_git_sha256.is_empty()&&o.lookup_scope_sha256.is_empty()&&o.search_directories_checked==0);
    }
    #[test]
    fn selected_default_manual_viewer_actual_isolated_lookup_no_execution_both_formats(){
        let private=TempDir::new().unwrap();let root=private.path().canonicalize().unwrap();let bin=root.join("fixture-bin");let scratch=root.join("fixture-core-temp");fs::create_dir(&bin).unwrap();fs::create_dir(&scratch).unwrap();
        let actual=executable();let git_digest=Sha256::digest(fs::read(&actual).unwrap()).to_vec();
        let version=fixed_oracle(&root,&bin,"--version");let version=std::str::from_utf8(version.strip_suffix(b"\n").unwrap()).unwrap();
        let exec=fixed_oracle(&root,&bin,"--exec-path");let exec=PathBuf::from(std::str::from_utf8(exec.strip_suffix(b"\n").unwrap()).unwrap());assert!(exec.is_absolute()&&exec.is_dir());
        // This is an actual absent basename in the real selected Git's
        // prepended exec path and in our new empty controlled PATH, not a
        // mocked native process or a claim about the host's global viewers.
        assert!(matches!(fs::symlink_metadata(exec.join("man")),Err(e) if e.kind()==std::io::ErrorKind::NotFound),"real Git exec path has a man entry; absent fixture cannot claim missing");
        assert!(matches!(fs::symlink_metadata(bin.join("man")),Err(e) if e.kind()==std::io::ErrorKind::NotFound));
        let fixtures:[TempDir;2]=[workspace_fixture("sha1"),workspace_fixture("sha256")];
        for fixture in &fixtures{git(fixture.path(),&["commit","--allow-empty","-qm","base"]);git(fixture.path(),&["config","--local","man.viewer","fixture-not-inspected"]);git(fixture.path(),&["config","--local","man.fixture-not-inspected.cmd","!echo forbidden-viewer"]);}
        let seals:Vec<_>=fixtures.iter().map(|f|snapshot(f.path())).collect();let mut c=private_client(&scratch,Some(bin.as_os_str()),false);
        let Reply::NativeHelp(legacy)=c.call(request(false))else{panic!("actual legacy native usage")};assert!(legacy.manual_viewer_observation.is_none());
        let Reply::NativeHelp(mut v)=c.call(request(true))else{panic!("actual opt-in native usage")};assert!(v.builtin_listed&&!v.viewer_invoked&&!v.full_manual_verified&&v.git_version==version);
        let absent=v.manual_viewer_observation.take().expect("actual no-entry observation");assert_eq!(absent.state,State::NativeManualViewerAbsentObserved as i32);assert_eq!(absent.reason,Reason::NativeManualReasonAllEntriesAbsent as i32);assert_eq!(absent.scope,Scope::NativeManualScopeIsolatedLinuxDefaultManLookup as i32);assert_eq!(absent.selected_git_sha256,git_digest);assert!(absent.configured_viewers_excluded&&!absent.viewer_execution_attempted&&absent.entire_lookup_observed&&absent.search_directories_checked==2&&absent.lookup_scope_sha256.len()==32);
        // The opt-in receipt is additive; ordinary concise reply is exactly
        // the same, no new viewer or config invocation.
        assert_eq!(legacy.encode_to_vec(),v.encode_to_vec());
        let candidate=bin.join("man");let canary=root.join("viewer-must-not-run");let canary_text=canary.to_str().unwrap();assert!(!canary_text.contains('\''));
        // Deliberate private synthetic executable *candidate*, not actual
        // man or a functioning viewer, and NEVER invoked. It would leave a
        // real canary if any code accidentally executed it.
        let payload=format!("#!/bin/sh\nprintf forbidden > '{}'\n",canary_text);fs::write(&candidate,&payload).unwrap();fs::set_permissions(&candidate,fs::Permissions::from_mode(0o700)).unwrap();
        let Reply::NativeHelp(v)=c.call(request(true))else{panic!("actual candidate metadata")};let found=v.manual_viewer_observation.expect("candidate receipt");
        assert_eq!(found.state,State::NativeManualViewerExecutableCandidateObserved as i32);assert_eq!(found.reason,Reason::NativeManualReasonExecutableCandidate as i32);assert_eq!(found.selected_git_sha256,git_digest);assert!(found.configured_viewers_excluded&&!found.viewer_execution_attempted&&!found.entire_lookup_observed&&found.search_directories_checked==2&&found.lookup_scope_sha256.len()==32&&found.lookup_scope_sha256!=absent.lookup_scope_sha256);assert!(!v.viewer_invoked&&!v.full_manual_verified&&!canary.exists());assert_eq!(fs::read(&candidate).unwrap().as_slice(),payload.as_bytes());
        fs::set_permissions(&candidate,fs::Permissions::from_mode(0o600)).unwrap();unknown(&mut c,Reason::NativeManualReasonCandidateAccessUnverified);fs::remove_file(&candidate).unwrap();symlink(&canary,&candidate).unwrap();unknown(&mut c,Reason::NativeManualReasonCandidateAmbiguous);fs::remove_file(&candidate).unwrap();assert!(!canary.exists());c.close_cleanly();
        let mut missing=private_client(&scratch,Some(root.join("missing-directory").as_os_str()),false);unknown(&mut missing,Reason::NativeManualReasonDirectoryUnverified);missing.close_cleanly();
        let mut malformed=private_client(&scratch,Some(OsStr::new("relative")),false);unknown(&mut malformed,Reason::NativeManualReasonPathUnavailableOrMalformed);malformed.close_cleanly();let mut absent_path=private_client(&scratch,None,false);unknown(&mut absent_path,Reason::NativeManualReasonPathUnavailableOrMalformed);absent_path.close_cleanly();
        let mut configured=private_client(&scratch,Some(bin.as_os_str()),true);unknown(&mut configured,Reason::NativeManualReasonAmbientViewerOverrideExcluded);configured.close_cleanly();
        for (f,before) in fixtures.iter().zip(seals.iter()){
            // Native capability is unavailable with an opened repository;
            // no local user config or arbitrary configured viewer is read.
            let mut opened=Client::new();opened.hello();assert!(matches!(opened.open(f.path(),true),Reply::Repository(_)));assert!(matches!(opened.call(request(true)),Reply::Failure(_)));opened.close_cleanly();assert_unchanged(before,f.path());
        }
        assert!(!canary.exists());
    }
}
