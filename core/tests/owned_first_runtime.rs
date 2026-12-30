//! Normal (not cfg(test)) core subprocess. The actual write capability is
//! exercised only in a core-generated private disposable workspace, under
//! an exact build-time Git executable pin. Unpinned builds must refuse.
#[cfg(unix)]
mod unix{
    use gitdock_core::pb::{self,request::Action,response::Result as Reply,Request,Response};
    use prost::Message;
    use sha2::{Digest,Sha256};
    use std::{fs,io::{Read,Write},path::{Path,PathBuf},process::{Child,Command,Stdio},os::unix::fs::MetadataExt};
    const TEXT:&str="owned fixture material\nsecond line\n";
    fn exe()->PathBuf{std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|p|p.join("git")).find(|p|p.is_file()).unwrap().canonicalize().unwrap()}
    fn hash(p:&Path)->String{Sha256::digest(fs::read(p).unwrap()).iter().map(|b|format!("{b:02x}")).collect()}
    struct Client(Child,u64);
    impl Client{
        fn new(exe:&Path)->Self{
            // Wrong runtime pin must not enable or change the compiled gate.
            let mut c=Self(Command::new(env!("CARGO_BIN_EXE_gitdock-core")).env("GITDOCK_OWNED_GIT_SHA256","runtime-not-an-attestation")
                .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap(),0);
            assert!(matches!(c.call(1,Action::Hello(pb::Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(h) if h.read_only));c
        }
        fn call(&mut self,generation:u64,action:Action)->Reply{
            self.1+=1;let id=self.1;
            let bytes=Request{request_id:id,generation,action:Some(action)}.encode_to_vec();
            let input=self.0.stdin.as_mut().unwrap();input.write_all(&(bytes.len() as u32).to_be_bytes()).unwrap();input.write_all(&bytes).unwrap();input.flush().unwrap();
            let output=self.0.stdout.as_mut().unwrap();let mut len=[0;4];output.read_exact(&mut len).unwrap();let n=u32::from_be_bytes(len) as usize;assert!((1..=1024*1024).contains(&n));
            let mut result=vec![0;n];output.read_exact(&mut result).unwrap();let r=Response::decode(result.as_slice()).unwrap();
            assert_eq!((r.request_id,r.generation),(id,generation));r.result.unwrap()
        }
    }
    impl Drop for Client{fn drop(&mut self){self.0.stdin.take();let _=self.0.kill();let _=self.0.wait();}}
    fn git(exe:&Path,root:&Path,args:&[&str])->Vec<u8>{
        let o=Command::new(exe).current_dir(root).env_clear().env("HOME",root).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null")
            .env("GIT_ALLOW_PROTOCOL","").args(args).output().unwrap();assert!(o.status.success());o.stdout
    }
    struct Cleanup(PathBuf);
    impl Drop for Cleanup{fn drop(&mut self){
        let p=&self.0;
        if p.file_name().and_then(|n|n.to_str()).is_some_and(|n|n.starts_with("gitdock-owned-first-"))&&
            p.join("enrollment").is_file()&&fs::symlink_metadata(p).is_ok_and(|m|m.is_dir()&&m.uid()==unsafe{libc::geteuid()}&&m.mode()&0o777==0o700){
            let _=fs::remove_dir_all(p);
        }
    }}
    #[test]
    fn normal_binary_owned_plan_confirm_and_recover_or_fail_closed_without_pin(){
        let exe=exe();let actual=hash(&exe);
        let pin=option_env!("GITDOCK_OWNED_GIT_SHA256");
        if std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_some(){assert_eq!(pin,Some(actual.as_str()),"CI explicitly required real compile-time pinned owned transaction coverage");}
        for format in ["sha1","sha256"]{
            let mut c=Client::new(&exe);
            let request=pb::OwnedFirstPlanRequest{draft_text:TEXT.into(),message:"fixture first commit".into(),object_format:format.into(),explicitly_create_owned:true};
            let mut no=request.clone();no.explicitly_create_owned=false;
            assert!(matches!(c.call(5,Action::OwnedFirstPlan(no)),Reply::Failure(_)));
            let reply=c.call(7,Action::OwnedFirstPlan(request));
            if pin!=Some(actual.as_str()){
                assert!(matches!(reply,Reply::Failure(f) if f.code==pb::ErrorCode::Unsupported as i32));continue;
            }
            let Reply::OwnedFirstPlan(plan)=reply else{panic!("attested owned plan refused: {reply:?}")};
            assert!(plan.independently_restored);assert_eq!(plan.staged_lines,2);
            assert_eq!(plan.workspace_id.len(),16);assert!(plan.workspace_id.bytes().all(|b|b.is_ascii_alphanumeric()));
            let root=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-owned-first-{}",plan.workspace_id));
            let _cleanup=Cleanup(root.clone());let source=root.join("source");
            let index=fs::read(source.join(".git/index")).unwrap();assert!(git(&exe,&source,&["for-each-ref"]).is_empty());
            let q=pb::OwnedFirstConfirmRequest{workspace_id:plan.workspace_id.clone(),plan_id:plan.plan_id.clone(),receipt_digest:plan.receipt_digest,
                challenge:plan.challenge,explicitly_confirmed:true};
            let mut bad=q.clone();bad.challenge[0]^=1;
            assert!(matches!(c.call(7,Action::OwnedFirstConfirm(bad)),Reply::Failure(_)));
            assert!(matches!(c.call(8,Action::OwnedFirstConfirm(q.clone())),Reply::Failure(_)));
            assert!(git(&exe,&source,&["for-each-ref"]).is_empty());
            let Reply::OwnedFirstConfirm(done)=c.call(7,Action::OwnedFirstConfirm(q.clone()))else{panic!("owned commit did not complete")};
            assert_eq!(done.state,pb::FirstCommitTaskState::Completed as i32);assert_eq!(done.verified_commit_oid,plan.candidate_oid);
            assert!(matches!(c.call(7,Action::OwnedFirstConfirm(q)),Reply::OwnedFirstConfirm(t) if t.task_id==done.task_id));
            assert_eq!(git(&exe,&source,&["rev-list","--count","HEAD"]),b"1\n");
            assert_eq!(git(&exe,&source,&["show","HEAD:draft.txt"]),TEXT.as_bytes());assert_eq!(fs::read(source.join("draft.txt")).unwrap(),TEXT.as_bytes());
            assert_eq!(fs::read(source.join(".git/index")).unwrap(),index);
            drop(c);let mut c=Client::new(&exe);
            let Reply::OwnedFirstRecover(recovered)=c.call(9,Action::OwnedFirstRecover(pb::OwnedFirstRecoverRequest{workspace_id:plan.workspace_id.clone()}))else{panic!("restart recovery")};
            assert_eq!(recovered.task_id,done.task_id);assert_eq!(recovered.state,done.state);assert_eq!(recovered.verified_commit_oid,plan.candidate_oid);
            assert!(matches!(c.call(10,Action::OwnedFirstRecover(pb::OwnedFirstRecoverRequest{workspace_id:"../../user-repo".into()})),Reply::Failure(_)));
            // Opened ordinary repositories never enroll, even if path happens
            // to name a known application-owned source.
            assert!(matches!(c.call(11,Action::Open(pb::Open{directory:source.to_str().unwrap().into(),trusted:true})),Reply::Repository(_)));
            assert!(matches!(c.call(12,Action::OwnedFirstPlan(pb::OwnedFirstPlanRequest{draft_text:TEXT.into(),message:"blocked".into(),object_format:format.into(),explicitly_create_owned:true})),Reply::Failure(_)));
            assert_eq!(git(&exe,&source,&["rev-list","--count","HEAD"]),b"1\n");
        }
    }
    #[test]
    fn owned_enrollment_rejects_linked_git_metadata_and_foreign_index_lock(){
        let exe=exe();let actual=hash(&exe);let pin=option_env!("GITDOCK_OWNED_GIT_SHA256");
        if std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_some(){assert_eq!(pin,Some(actual.as_str()),"CI explicitly required pinned structural rejection coverage");}
        if pin!=Some(actual.as_str()){return;}
        for fault in ["link","foreign-lock"]{
            let mut c=Client::new(&exe);
            let Reply::OwnedFirstPlan(plan)=c.call(7,Action::OwnedFirstPlan(pb::OwnedFirstPlanRequest{draft_text:TEXT.into(),message:"fixture safety check".into(),
                object_format:"sha1".into(),explicitly_create_owned:true}))else{panic!("owned review")};
            let root=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-owned-first-{}",plan.workspace_id));
            let _cleanup=Cleanup(root.clone());let source=root.join("source");
            let external=tempfile::tempdir().unwrap();let marker=external.path().join("marker");fs::write(&marker,b"independent fixture").unwrap();
            if fault=="link"{std::os::unix::fs::symlink(external.path(),source.join(".git/logs")).unwrap();}
            else{fs::write(source.join(".git/index.lock"),b"foreign lock").unwrap();}
            let q=pb::OwnedFirstConfirmRequest{workspace_id:plan.workspace_id,plan_id:plan.plan_id,receipt_digest:plan.receipt_digest,challenge:plan.challenge,explicitly_confirmed:true};
            assert!(matches!(c.call(7,Action::OwnedFirstConfirm(q.clone())),Reply::Failure(_)));
            assert!(git(&exe,&source,&["for-each-ref"]).is_empty());assert_eq!(fs::read(&marker).unwrap(),b"independent fixture");
            if fault=="link"{
                assert!(fs::symlink_metadata(source.join(".git/logs")).unwrap().file_type().is_symlink());fs::remove_file(source.join(".git/logs")).unwrap();
            }else{
                assert_eq!(fs::read(source.join(".git/index.lock")).unwrap(),b"foreign lock");fs::remove_file(source.join(".git/index.lock")).unwrap();
            }
            // Removing the external obstruction does not grant a new
            // execution capability to the same confirmation.
            assert!(!matches!(c.call(7,Action::OwnedFirstConfirm(q)),Reply::OwnedFirstConfirm(t) if t.state==pb::FirstCommitTaskState::Completed as i32));
            assert!(git(&exe,&source,&["for-each-ref"]).is_empty());
        }
    }

}
