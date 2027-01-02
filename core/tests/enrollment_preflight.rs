//! Existing repository preflight uses disposable real repositories only.
#[cfg(target_os="linux")]
mod linux{
    use gitdock_core::pb::{self,request::Action,response::Result as Reply,Request,Response};
    use prost::Message;
    use std::{fs,io::{Read,Write},path::{Path,PathBuf},process::{Child,Command,Stdio}};
    fn exe()->PathBuf{std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|p|p.join("git")).find(|p|p.is_file()).unwrap().canonicalize().unwrap()}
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

    fn preflight(c:&mut Client,tree:&str)->pb::EnrollmentPreflight{
        let r=c.call(7,Action::EnrollmentPreflight(pb::EnrollmentPreflightQuery{tree_id:tree.into()}));
        let Reply::EnrollmentPreflight(r)=r else{panic!("failed preflight {r:?}")};assert!(!r.write_authorized);assert_eq!(r.pending.len(),7);r
    }
    #[test]
    fn real_dual_format_preflight_never_grants_enrollment_or_touches_foreign_locks(){
        let exe=exe();
        for fmt in ["sha1","sha256"]{
            let root=tempfile::tempdir().unwrap();let p=root.path();
            git(&exe,p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
            fs::write(p.join("text"),b"fixture\n").unwrap();git(&exe,p,&["add","text"]);
            let index=fs::read(p.join(".git/index")).unwrap();let config=fs::read(p.join(".git/config")).unwrap();
            let mut c=Client::new(&exe);
            let Reply::Repository(repo)=c.call(7,Action::Open(pb::Open{directory:p.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("open")};
            let r=preflight(&mut c,&repo.tree_id);assert!(r.structural_candidate,"{r:?}");
            assert_eq!(r.head_kind,"unborn");assert_eq!(r.object_format,fmt);assert!(r.index_present);
            assert!(matches!(c.call(7,Action::OwnedFirstPlan(pb::OwnedFirstPlanRequest{draft_text:"blocked".into(),message:"blocked".into(),object_format:fmt.into(),explicitly_create_owned:true})),Reply::Failure(_)));
            fs::write(p.join(".git/index.lock"),b"foreign lock").unwrap();let r=preflight(&mut c,&repo.tree_id);
            assert!(!r.structural_candidate);assert_eq!(r.blockers,["external_lock_present"]);assert_eq!(fs::read(p.join(".git/index.lock")).unwrap(),b"foreign lock");fs::remove_file(p.join(".git/index.lock")).unwrap();
            let outside=tempfile::tempdir().unwrap();fs::write(outside.path().join("marker"),b"preserve").unwrap();
            std::os::unix::fs::symlink(outside.path(),p.join(".git/linked")).unwrap();
            let r=preflight(&mut c,&repo.tree_id);assert_eq!(r.blockers,["linked_or_foreign_metadata"]);assert_eq!(fs::read(outside.path().join("marker")).unwrap(),b"preserve");
            fs::remove_file(p.join(".git/linked")).unwrap();assert_eq!(fs::read(p.join(".git/index")).unwrap(),index);assert_eq!(fs::read(p.join(".git/config")).unwrap(),config);
            git(&exe,p,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit","-qm","fixture"]);
            let r=preflight(&mut c,&repo.tree_id);assert!(!r.structural_candidate);assert_eq!(r.blockers,["metadata_changed"]);
            let Reply::Repository(repo)=c.call(7,Action::Open(pb::Open{directory:p.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("reopen")};
            let r=preflight(&mut c,&repo.tree_id);assert!(r.structural_candidate,"{r:?}");assert_eq!(r.head_kind,"born");
            git(&exe,p,&["config","core.hooksPath","/unknown/hooks"]);
            assert_eq!(preflight(&mut c,&repo.tree_id).blockers,["unsupported_local_configuration"]);
            assert_eq!(git(&exe,p,&["rev-list","--count","HEAD"]),b"1\n");
        }
    }
}
