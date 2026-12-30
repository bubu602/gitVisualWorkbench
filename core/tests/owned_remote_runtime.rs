//! Exact normal binary, explicitly generated private source/receiver only.
//! Runtime env cannot enable the compile-time executable pin.
#[cfg(target_os="linux")]
mod linux {
    use gitdock_core::pb::{self,request::Action,response::Result as Reply,Request,Response};
    use prost::Message;
    use sha2::{Digest,Sha256};
    use std::{fs,io::{Read,Write},os::unix::fs::MetadataExt,path::{Path,PathBuf},process::{Child,Command,Stdio},time::{Duration,Instant}};
    const BODY:&[u8]=b"generated transfer fixture\n";
    fn exe()->PathBuf{std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|p|p.join("git")).find(|p|p.is_file()).unwrap().canonicalize().unwrap()}
    fn hash(p:&Path)->String{Sha256::digest(fs::read(p).unwrap()).iter().map(|b|format!("{b:02x}")).collect()}
    struct Client(Child,u64);
    impl Client{
        fn new(exe:&Path)->Self{
            let mut c=Self(Command::new(env!("CARGO_BIN_EXE_gitdock-core")).env("GITDOCK_OWNED_GIT_SHA256","runtime-cannot-enable")
                .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap(),0);
            assert!(matches!(c.call(1,Action::Hello(pb::Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(h) if h.read_only));c
        }
        fn send(&mut self,generation:u64,action:Action)->u64{
            self.1+=1;let id=self.1;let bytes=Request{request_id:id,generation,action:Some(action)}.encode_to_vec();
            let input=self.0.stdin.as_mut().unwrap();input.write_all(&(bytes.len() as u32).to_be_bytes()).unwrap();input.write_all(&bytes).unwrap();input.flush().unwrap();id
        }
        fn call(&mut self,generation:u64,action:Action)->Reply{
            let id=self.send(generation,action);
            let output=self.0.stdout.as_mut().unwrap();let mut len=[0;4];output.read_exact(&mut len).unwrap();let n=u32::from_be_bytes(len) as usize;assert!((1..=1024*1024).contains(&n));
            let mut bytes=vec![0;n];output.read_exact(&mut bytes).unwrap();let r=Response::decode(bytes.as_slice()).unwrap();assert_eq!((r.request_id,r.generation),(id,generation));r.result.unwrap()
        }
        fn finish(mut self){self.0.stdin.take();let start=Instant::now();loop{if let Some(status)=self.0.try_wait().unwrap(){assert!(status.success());break;}assert!(start.elapsed()<Duration::from_secs(15));std::thread::sleep(Duration::from_millis(20));}}
        fn lose(mut self){let _=self.0.kill();let _=self.0.wait();}
    }
    impl Drop for Client{fn drop(&mut self){self.0.stdin.take();let _=self.0.kill();let _=self.0.wait();}}
    #[test]
    fn generated_receive_pack_policy_and_stale_tip_are_observed_in_both_formats(){
        let executable=exe();let pin=option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("");
        let mut c=Client::new(&executable);
        let request=|format:&str,explicitly_create_fixture|Action::OwnedPolicyProbe(pb::OwnedPolicyProbe{object_format:format.into(),explicitly_create_fixture});
        assert!(matches!(c.call(2,request("sha1",false)),Reply::Failure(_)));
        assert!(matches!(c.call(2,request("sha512",true)),Reply::Failure(_)));
        if pin.is_empty()||pin!=hash(&executable){
            assert!(matches!(c.call(3,request("sha1",true)),Reply::Failure(f) if f.code==pb::ErrorCode::Unsupported as i32));
            assert!(std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_none());return;
        }
        for format in ["sha1","sha256"]{
            let result=c.call(4,request(format,true));
            let Reply::OwnedPolicyObservation(o)=result else{panic!("generated policy probe: {result:?}")};
            assert_eq!(o.object_format,format);
            assert!(o.initial_transfer_verified&&o.fast_forward_verified&&o.non_fast_forward_rejected&&o.stale_expected_tip_rejected&&o.source_unchanged_during_attempts&&o.new_branch_absent_verified);
            assert!(!o.external_auth_verified);assert_eq!(o.observed_tip,o.advanced_tip);assert_ne!(o.reviewed_tip,o.advanced_tip);assert_ne!(o.divergent_candidate,o.advanced_tip);
            assert_eq!(o.new_branch_preview,"refs/heads/gitdock-review");
        }
        let ordinary=tempfile::tempdir().unwrap();
        git(&executable,ordinary.path(),&["init","-q","-b","main"]);
        let ordinary_config=fs::read(ordinary.path().join(".git/config")).unwrap();
        assert!(matches!(c.call(5,Action::Open(pb::Open{directory:ordinary.path().to_str().unwrap().into(),trusted:true})),Reply::Repository(_)));
        assert!(matches!(c.call(6,request("sha1",true)),Reply::Failure(f) if f.code==pb::ErrorCode::Unsupported as i32));
        assert_eq!(fs::read(ordinary.path().join(".git/config")).unwrap(),ordinary_config);c.finish();
    }
    struct Fixture(PathBuf);
    impl Fixture{
        fn new(p:&pb::OwnedRemotePlan)->Self{
            assert_eq!(p.workspace_id.len(),16);assert!(p.workspace_id.bytes().all(|b|b.is_ascii_alphanumeric()));
            let root=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-owned-remote-{}",p.workspace_id));
            let m=fs::symlink_metadata(&root).unwrap();assert!(m.is_dir()&&m.uid()==unsafe{libc::geteuid()}&&m.mode()&0o777==0o700);
            assert!(root.join("enrollment").is_file());Self(root)
        }
        fn source(&self)->PathBuf{self.0.join("source")}
        fn receiver(&self)->PathBuf{self.0.join("receiver.git")}
        fn tip(&self)->Option<String>{fs::read_to_string(self.receiver().join("refs/heads/main")).ok().map(|s|s.trim().to_owned())}
    }
    impl Drop for Fixture{fn drop(&mut self){if self.0.file_name().and_then(|s|s.to_str()).is_some_and(|s|s.starts_with("gitdock-owned-remote-"))&&
        fs::symlink_metadata(&self.0).is_ok_and(|m|m.is_dir()&&m.uid()==unsafe{libc::geteuid()}&&m.mode()&0o777==0o700)&&self.0.join("enrollment").is_file(){let _=fs::remove_dir_all(&self.0);}}}
    fn git(exe:&Path,root:&Path,args:&[&str])->Vec<u8>{
        let o=Command::new(exe).current_dir(root).env_clear().env("HOME",root).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null")
            .env("GIT_ALLOW_PROTOCOL","").args(["-c","maintenance.auto=false","-c","gc.auto=0"]).args(args).output().unwrap();assert!(o.status.success());o.stdout
    }
    fn prepare(format:&str)->Action{Action::OwnedRemotePrepare(pb::OwnedRemotePrepare{object_format:format.into(),explicitly_create_owned:true})}
    fn confirm(p:&pb::OwnedRemotePlan)->pb::OwnedRemoteConfirm{pb::OwnedRemoteConfirm{plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),explicitly_confirmed:true,workspace_id:p.workspace_id.clone()}}
    fn recheck(p:&pb::OwnedRemotePlan)->Action{Action::OwnedRemoteRecheck(pb::OwnedRemoteRecheck{plan_id:p.plan_id.clone(),workspace_id:p.workspace_id.clone()})}
    fn pin_matches(exe:&Path)->bool{
        let actual=hash(exe);let pinned=option_env!("GITDOCK_OWNED_GIT_SHA256")==Some(actual.as_str());
        if std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_some(){assert!(pinned,"exact compiled pin required");}pinned
    }
    #[test]fn normal_binary_owned_remote_transfer_and_restart_without_replay_or_fail_closed(){
        let exe=exe();let pinned=pin_matches(&exe);
        for format in ["sha1","sha256"]{
            let mut c=Client::new(&exe);
            assert!(matches!(c.call(3,Action::OwnedRemotePrepare(pb::OwnedRemotePrepare{object_format:format.into(),explicitly_create_owned:false})),Reply::Failure(_)));
            let result=c.call(7,prepare(format));
            if !pinned{assert!(matches!(result,Reply::Failure(f) if f.code==pb::ErrorCode::Unsupported as i32));continue;}
            let Reply::OwnedRemotePlan(p)=result else{panic!("pinned plan refused: {result:?}")};
            let fixture=Fixture::new(&p);assert!(p.independent_receiver_verified&&p.pack_bytes>0&&p.pack_bytes<=4*1024*1024);
            assert_eq!((p.plan_id.len(),p.receipt_digest.len(),p.challenge.len()),(32,32,32));
            assert_eq!(p.candidate_oid.len(),if format=="sha256"{64}else{40});assert_eq!(p.object_format,format);
            assert!(fixture.tip().is_none());let source=fixture.source();let index=fs::read(source.join(".git/index")).unwrap();let loose=fs::read(source.join("loose.txt")).unwrap();
            let q=confirm(&p);let mut bad=q.clone();bad.challenge[0]^=1;
            assert!(matches!(c.call(7,Action::OwnedRemoteConfirm(bad)),Reply::Failure(_)));
            assert!(matches!(c.call(8,Action::OwnedRemoteConfirm(q.clone())),Reply::Failure(_)));assert!(fixture.tip().is_none());
            let Reply::OwnedRemoteStatus(done)=c.call(7,Action::OwnedRemoteConfirm(q.clone()))else{panic!("confirm")};
            assert!(done.completed&&done.remote_read_verified&&done.verified_source_unchanged&&!done.unknown&&!done.upstream_configured);
            assert_eq!(done.observed_remote_oid,p.candidate_oid);assert_eq!(fixture.tip().as_deref(),Some(p.candidate_oid.as_str()));
            assert_eq!(git(&exe,&fixture.receiver(),&["show","refs/heads/main:draft.txt"]),BODY);
            assert_eq!(fs::read(source.join(".git/index")).unwrap(),index);assert_eq!(fs::read(source.join("loose.txt")).unwrap(),loose);
            assert!(matches!(c.call(7,Action::OwnedRemoteConfirm(q.clone())),Reply::OwnedRemoteStatus(t) if t.task_id==done.task_id&&t.sequence==done.sequence&&t.completed));
            c.finish();
            let mut c=Client::new(&exe);
            assert!(matches!(c.call(9,Action::OwnedRemoteConfirm(q)),Reply::Failure(_)));
            let Reply::OwnedRemoteStatus(recovered)=c.call(10,recheck(&p))else{panic!("restart recovery")};
            assert_eq!((recovered.task_id,recovered.sequence),(done.task_id,done.sequence));assert!(recovered.completed&&recovered.verified_source_unchanged);
            assert!(matches!(c.call(11,Action::OwnedRemoteRecheck(pb::OwnedRemoteRecheck{plan_id:p.plan_id.clone(),workspace_id:"../../user-repo".into()})),Reply::Failure(_)));
            assert!(matches!(c.call(12,Action::Open(pb::Open{directory:source.to_str().unwrap().into(),trusted:true})),Reply::Repository(_)));
            assert!(matches!(c.call(13,prepare(format)),Reply::Failure(_)));
            assert!(matches!(c.call(14,recheck(&p)),Reply::Failure(_)));c.finish();
        }
    }
    #[test]fn actual_normal_core_interruption_after_receiver_cas_rechecks_without_second_transfer(){
        let exe=exe();if !pin_matches(&exe){return;}
        let mut c=Client::new(&exe);let Reply::OwnedRemotePlan(p)=c.call(7,prepare("sha1"))else{panic!("plan")};
        let fixture=Fixture::new(&p);let q=confirm(&p);let source=fixture.source();
        let before=fs::read(source.join(".git/index")).unwrap();c.send(7,Action::OwnedRemoteConfirm(q.clone()));
        let until=Instant::now()+Duration::from_secs(90);
        while fixture.tip().as_deref()!=Some(p.candidate_oid.as_str()){assert!(Instant::now()<until,"actual receiver CAS was not observed");std::thread::sleep(Duration::from_millis(30));}
        c.lose();
        let mut c=Client::new(&exe);
        assert!(matches!(c.call(8,Action::OwnedRemoteConfirm(q)),Reply::Failure(_)));
        let Reply::OwnedRemoteStatus(a)=c.call(9,recheck(&p))else{panic!("readback")};
        assert!(a.completed&&a.remote_read_verified&&a.verified_source_unchanged);assert_eq!(a.observed_remote_oid,p.candidate_oid);
        let Reply::OwnedRemoteStatus(b)=c.call(10,recheck(&p))else{panic!("second readback")};assert_eq!((a.task_id,a.sequence),(b.task_id,b.sequence));
        assert_eq!(fs::read(source.join(".git/index")).unwrap(),before);assert_eq!(fixture.tip().as_deref(),Some(p.candidate_oid.as_str()));c.finish();
    }
    #[test]fn owned_upstream_is_separately_confirmed_backed_up_and_read_back_in_both_formats(){
        let exe=exe();if !pin_matches(&exe){return;}
        for format in ["sha1","sha256"]{
            let mut c=Client::new(&exe);
            let Reply::OwnedRemotePlan(p)=c.call(7,prepare(format))else{panic!("base plan")};
            let fixture=Fixture::new(&p);let source=fixture.source();let gitdir=source.join(".git");
            let old_config=fs::read(gitdir.join("config")).unwrap();let index=fs::read(gitdir.join("index")).unwrap();let loose=fs::read(source.join("loose.txt")).unwrap();
            let request=pb::OwnedUpstreamPrepare{workspace_id:p.workspace_id.clone(),remote_plan_id:p.plan_id.clone(),explicitly_review:true};
            assert!(matches!(c.call(8,Action::OwnedUpstreamPrepare(request.clone())),Reply::Failure(_)));
            let Reply::OwnedRemoteStatus(base)=c.call(7,Action::OwnedRemoteConfirm(confirm(&p)))else{panic!("base transfer")};assert!(base.completed);
            let mut no=request.clone();no.explicitly_review=false;assert!(matches!(c.call(9,Action::OwnedUpstreamPrepare(no)),Reply::Failure(_)));
            let Reply::OwnedUpstreamPlan(u)=c.call(10,Action::OwnedUpstreamPrepare(request))else{panic!("upstream plan")};
            assert_eq!(u.candidate_oid,p.candidate_oid);assert!(u.exact_old_config_backed_up);assert_eq!(u.tracking_ref,"refs/remotes/owned/main");
            assert_eq!(fs::read(gitdir.join("config")).unwrap(),old_config);assert!(!gitdir.join("refs/remotes/owned/main").exists());
            let q=pb::OwnedUpstreamConfirm{workspace_id:u.workspace_id.clone(),remote_plan_id:u.remote_plan_id.clone(),plan_id:u.plan_id.clone(),receipt_digest:u.receipt_digest.clone(),challenge:u.challenge.clone(),explicitly_confirmed:true};
            let mut bad=q.clone();bad.challenge[0]^=1;assert!(matches!(c.call(10,Action::OwnedUpstreamConfirm(bad)),Reply::Failure(_)));
            assert!(matches!(c.call(11,Action::OwnedUpstreamConfirm(q.clone())),Reply::Failure(_)));
            // Another writer's exact fixture lock must remain untouched.
            let lock=gitdir.join("config.lock");fs::write(&lock,b"fixture-held-lock").unwrap();
            assert!(matches!(c.call(10,Action::OwnedUpstreamConfirm(q.clone())),Reply::Failure(_)));
            assert_eq!(fs::read(&lock).unwrap(),b"fixture-held-lock");assert_eq!(fs::read(gitdir.join("config")).unwrap(),old_config);assert!(!gitdir.join("refs/remotes/owned/main").exists());
            fs::remove_file(lock).unwrap();
            let Reply::OwnedUpstreamStatus(done)=c.call(10,Action::OwnedUpstreamConfirm(q.clone()))else{panic!("upstream confirm")};
            assert!(done.completed&&done.config_verified&&done.binding_verified&&done.source_other_bytes_unchanged&&done.counts_verified);
            assert_eq!((done.ahead,done.behind),(0,0));assert_eq!(done.observed_tracking_oid,p.candidate_oid);assert_eq!(done.observed_receiver_oid,p.candidate_oid);
            assert_eq!(git(&exe,&source,&["rev-parse","--symbolic-full-name","@{u}"]),b"refs/remotes/owned/main\n");
            assert_eq!(String::from_utf8(git(&exe,&source,&["rev-parse","--verify","@{u}"])).unwrap().trim(),p.candidate_oid);
            assert_eq!(git(&exe,&source,&["rev-list","--left-right","--count","HEAD...@{u}"]),b"0\t0\n");
            let changed=fs::read(gitdir.join("config")).unwrap();assert!(changed.starts_with(&old_config));assert_ne!(old_config,changed);
            let meta=fs::metadata(gitdir.join("config")).unwrap();
            assert!(matches!(c.call(10,Action::OwnedUpstreamConfirm(q.clone())),Reply::OwnedUpstreamStatus(s) if s.task_id==done.task_id&&s.sequence==done.sequence&&s.completed));
            assert_eq!(fs::metadata(gitdir.join("config")).unwrap().ino(),meta.ino());
            assert_eq!(fs::read(gitdir.join("index")).unwrap(),index);assert_eq!(fs::read(source.join("loose.txt")).unwrap(),loose);
            c.finish();let mut c=Client::new(&exe);
            assert!(matches!(c.call(12,Action::OwnedUpstreamConfirm(q)),Reply::Failure(_)));
            let query=pb::OwnedUpstreamRecheck{workspace_id:u.workspace_id.clone(),remote_plan_id:u.remote_plan_id.clone(),plan_id:u.plan_id.clone()};
            let Reply::OwnedUpstreamStatus(recovered)=c.call(13,Action::OwnedUpstreamRecheck(query.clone()))else{panic!("restart")};
            assert!(recovered.completed&&recovered.binding_verified);assert_eq!((recovered.task_id,recovered.sequence),(done.task_id,done.sequence));
            assert_eq!(fs::read(gitdir.join("config")).unwrap(),changed);assert_eq!(fixture.tip().as_deref(),Some(p.candidate_oid.as_str()));
            assert!(matches!(c.call(14,Action::Open(pb::Open{directory:source.to_str().unwrap().into(),trusted:true})),Reply::Repository(_)));
            assert!(matches!(c.call(15,Action::OwnedUpstreamRecheck(query)),Reply::Failure(_)));c.finish();
        }
    }

    #[test]fn owned_local_capability_explicitly_refuses_external_auth_protection_and_force(){
        let exe=exe();let mut c=Client::new(&exe);
        for kind in [1,2,3]{
            assert!(matches!(c.call(3,Action::OwnedRemoteExternalCapability(pb::OwnedRemoteExternalCapability{kind})),Reply::Failure(f) if f.code==pb::ErrorCode::Unsupported as i32));
        }
        c.finish();
    }

}
