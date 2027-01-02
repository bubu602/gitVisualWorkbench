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
        assert!(matches!(c.call(5,Action::Open(pb::Open{directory:ordinary.path().to_str().unwrap().into(),trusted:true, terminal_return:None})),Reply::Repository(_)));
        assert!(matches!(c.call(6,request("sha1",true)),Reply::Failure(f) if f.code==pb::ErrorCode::Unsupported as i32));
        assert_eq!(fs::read(ordinary.path().join(".git/config")).unwrap(),ordinary_config);c.finish();
    }
    #[test]
    fn selected_direct_generated_local_remote_read_requires_fresh_consent_and_stable_config(){
        let exe=exe();
        if !pin_matches(&exe){
            let source=tempfile::tempdir().unwrap();git(&exe,source.path(),&["init","-q","-b","main"]);
            git(&exe,source.path(),&["remote","add","origin","file:///tmp/gitdock-owned-remote-0123456789abcdef/receiver.git"]);
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:source.path().to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("open ordinary source")};
            assert!(matches!(c.call(4,Action::LiveRemotePrepare(pb::LiveRemotePrepare{tree_id:repo.tree_id,remote_name:"origin".into(),previously_observed_oid:String::new()})),Reply::Failure(f) if f.code==pb::ErrorCode::Unsupported as i32));c.finish();return;
        }
        for format in ["sha1","sha256"]{
            let mut producer=Client::new(&exe);
            let Reply::OwnedRemotePlan(p)=producer.call(7,prepare(format))else{panic!("prepare generated receiver")};
            let fixture=Fixture::new(&p);producer.finish();
            let source=tempfile::tempdir().unwrap();let dir=source.path();
            git(&exe,dir,&["init","-q","-b","main",&format!("--object-format={format}")]);
            let url=format!("file://{}",fixture.receiver().display());
            git(&exe,dir,&["remote","add","origin",&url]);
            let cfg=dir.join(".git/config");let before=fs::read(&cfg).unwrap();
            let mut c=Client::new(&exe);
            let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("open ordinary source")};
            let plan=|c:&mut Client|->pb::LiveRemotePlan{
                let r=c.call(4,Action::LiveRemotePrepare(pb::LiveRemotePrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),previously_observed_oid:String::new()}));
                let Reply::LiveRemotePlan(p)=r else{panic!("live preflight: {r:?}")};p
            };
            let request=|p:&pb::LiveRemotePlan,yes:bool,old:&str|Action::LiveRemoteRead(pb::LiveRemoteRead{
                tree_id:repo.tree_id.clone(),remote_name:"origin".into(),challenge:p.challenge.clone(),explicitly_consented:yes,previously_observed_oid:old.into(),workspace_id:p.workspace_id.clone()});
            let a=plan(&mut c);assert_eq!(a.workspace_id,p.workspace_id);assert_eq!(a.challenge.len(),32);
            assert!(matches!(c.call(5,request(&a,false,"")),Reply::Failure(_)));
            assert!(matches!(c.call(6,request(&a,true,"")),Reply::Failure(_)));
            let a=plan(&mut c);let receipt_id=c.1;
            assert!(matches!(c.call(4,Action::Cancel(pb::Cancel{target_request_id:receipt_id})),Reply::Cancel(v) if v.target_request_id==receipt_id&&v.accepted));
            assert!(matches!(c.call(5,request(&a,true,"")),Reply::Failure(_)));
            let a=plan(&mut c);assert_ne!(c.1,receipt_id);
            assert!(matches!(c.call(4,Action::Cancel(pb::Cancel{target_request_id:receipt_id})),Reply::Cancel(v) if v.target_request_id==receipt_id&&!v.accepted));
            let Reply::LiveRemoteObservation(empty)=c.call(5,request(&a,true,""))else{panic!("empty receiver")};
            assert!(empty.receiver_empty&&empty.source_config_unchanged&&!empty.network_used&&empty.observed_main_oid.is_empty());
            let a=plan(&mut c);
            git(&exe,dir,&["config","user.name","config changed after consent preflight"]);
            assert!(matches!(c.call(5,request(&a,true,"")),Reply::Failure(f) if f.code==pb::ErrorCode::StaleContext as i32));
            fs::write(&cfg,&before).unwrap();
            // A fresh owned transfer cannot be resumed from disconnected prepare.
            // Generate a distinct completed receiver to exercise actual live nonempty refs.
            let mut complete=Client::new(&exe);let Reply::OwnedRemotePlan(done_plan)=complete.call(7,prepare(format))else{panic!("completed fixture plan")};
            let completed_fixture=Fixture::new(&done_plan);
            assert!(matches!(complete.call(7,Action::OwnedRemoteConfirm(confirm(&done_plan))),Reply::OwnedRemoteStatus(o) if o.completed));complete.finish();
            let url=format!("file://{}",completed_fixture.receiver().display());git(&exe,dir,&["remote","set-url","origin",&url]);
            let a=plan(&mut c);let selected_before=fs::read(&cfg).unwrap();
            let different="1".repeat(done_plan.candidate_oid.len());
            let Reply::LiveRemoteObservation(observed)=c.call(5,request(&a,true,&different))else{panic!("actual live refs")};
            assert!(!observed.receiver_empty&&observed.source_config_unchanged&&observed.snapshot_changed&&!observed.network_used);
            assert_eq!(observed.observed_head_oid,done_plan.candidate_oid);assert_eq!(observed.observed_main_oid,done_plan.candidate_oid);
            assert_eq!(fs::read(&cfg).unwrap(),selected_before);assert!(!dir.join(".git/refs/remotes/origin").exists());
            assert!(matches!(c.call(6,request(&a,true,"")),Reply::Failure(_)));
            // All unsupported endpoints/config shapes must fail without access.
            for invalid in ["https://example.invalid/path","https://secret@example.invalid/path","file:///etc/passwd","ext::malicious","file:///tmp/gitdock-owned-remote-../../receiver.git"]{
                git(&exe,dir,&["remote","set-url","origin",invalid]);assert!(matches!(c.call(4,Action::LiveRemotePrepare(pb::LiveRemotePrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),previously_observed_oid:String::new()})),Reply::Failure(_)));
            }
            git(&exe,dir,&["remote","set-url","origin",&url]);git(&exe,dir,&["config","--add","remote.origin.url",&url]);
            assert!(matches!(c.call(4,Action::LiveRemotePrepare(pb::LiveRemotePrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),previously_observed_oid:String::new()})),Reply::Failure(_)));
            fs::write(&cfg,&selected_before).unwrap();git(&exe,dir,&["config","include.path","/nonexistent-private-config"]);
            assert!(matches!(c.call(4,Action::LiveRemotePrepare(pb::LiveRemotePrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),previously_observed_oid:String::new()})),Reply::Failure(_)));
            c.finish();
        }
    }
    #[test]
    fn selected_local_fetch_preview_transfers_actual_pack_only_to_private_receiver(){
        let exe=exe();if !pin_matches(&exe){return;}
        fn seal(root:&Path)->Vec<(PathBuf,Vec<u8>)>{
            fn walk(root:&Path,path:&Path,out:&mut Vec<(PathBuf,Vec<u8>)>){
                for e in fs::read_dir(path).unwrap(){let e=e.unwrap();let p=e.path();if p.is_dir(){walk(root,&p,out);}else if p.is_file(){out.push((p.strip_prefix(root).unwrap().to_owned(),fs::read(p).unwrap()));}}
            }
            let mut out=vec![];walk(root,root,&mut out);out.sort_by(|a,b|a.0.cmp(&b.0));out
        }
        for format in ["sha1","sha256"]{
            let mut producer=Client::new(&exe);let Reply::OwnedRemotePlan(p)=producer.call(7,prepare(format))else{panic!("receiver plan")};
            let fixture=Fixture::new(&p);assert!(matches!(producer.call(7,Action::OwnedRemoteConfirm(confirm(&p))),Reply::OwnedRemoteStatus(v) if v.completed));producer.finish();
            let source=tempfile::tempdir().unwrap();let dir=source.path();
            git(&exe,dir,&["init","-q","-b","main",&format!("--object-format={format}")]);
            fs::write(dir.join("draft.txt"),b"local content").unwrap();fs::write(dir.join("local.txt"),b"local only").unwrap();
            git(&exe,dir,&["add","--","draft.txt","local.txt"]);git(&exe,dir,&["-c","user.name=Local Test","-c","user.email=local@example.invalid","commit","-qm","local"]);
            let url=format!("file://{}",fixture.receiver().display());git(&exe,dir,&["remote","add","origin",&url]);
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("open source")};
            let live=|c:&mut Client|->pb::LiveRemoteObservation{
                let Reply::LiveRemotePlan(plan)=c.call(4,Action::LiveRemotePrepare(pb::LiveRemotePrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),previously_observed_oid:String::new()}))else{panic!("preflight")};
                let Reply::LiveRemoteObservation(o)=c.call(5,Action::LiveRemoteRead(pb::LiveRemoteRead{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),challenge:plan.challenge,explicitly_consented:true,previously_observed_oid:String::new(),workspace_id:plan.workspace_id}))else{panic!("advertisement")};
                assert_eq!(o.fetch_challenge.len(),32);assert_eq!(o.local_head_oid,repo.head_oid);o
            };
            let fetch=|o:&pb::LiveRemoteObservation,yes:bool|Action::LiveFetchPreview(pb::LiveFetchPreview{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),workspace_id:o.workspace_id.clone(),challenge:o.fetch_challenge.clone(),explicitly_consented:yes,reviewed_remote_oid:o.observed_main_oid.clone(),reviewed_local_oid:o.local_head_oid.clone()});
            let o=live(&mut c);let old_offer=c.1;let guard_before=seal(dir);let receiver_before=seal(&fixture.receiver());
            assert!(matches!(c.call(5,Action::Cancel(pb::Cancel{target_request_id:old_offer})),Reply::Cancel(v) if v.target_request_id==old_offer&&v.accepted));
            assert!(matches!(c.call(6,fetch(&o,true)),Reply::Failure(_)));assert_eq!(seal(dir),guard_before);assert_eq!(seal(&fixture.receiver()),receiver_before);
            let o=live(&mut c);assert!(matches!(c.call(6,fetch(&o,false)),Reply::Failure(_)));assert!(matches!(c.call(7,fetch(&o,true)),Reply::Failure(_)));
            let o=live(&mut c);let before=seal(dir);let remote_before=seal(&fixture.receiver());
            assert!(matches!(c.call(5,Action::Cancel(pb::Cancel{target_request_id:old_offer})),Reply::Cancel(v) if v.target_request_id==old_offer&&!v.accepted));
            let result=c.call(6,fetch(&o,true));
            let Reply::LiveFetchObservation(v)=result else{panic!("preview: {result:?}")};
            assert_eq!((v.local_oid,v.remote_oid),(repo.head_oid.clone(),p.candidate_oid.clone()));
            assert_eq!((v.added,v.removed,v.modified,v.unchanged),(0,1,1,0));
            assert_eq!((v.local_author.as_str(),v.remote_author.as_str()),("Local Test","GitDock Owned"));
            assert!(!v.author_same&&v.private_receiver_verified&&v.source_config_unchanged&&v.source_head_unchanged&&!v.network_used&&v.pack_bytes>0);
            assert_ne!(v.local_tree_oid,v.remote_tree_oid);assert_eq!(seal(dir),before);assert_eq!(seal(&fixture.receiver()),remote_before);
            assert!(matches!(c.call(7,fetch(&o,true)),Reply::Failure(_)));
            let o=live(&mut c);git(&exe,dir,&["config","user.name","changed since live read"]);
            assert!(matches!(c.call(6,fetch(&o,true)),Reply::Failure(f) if f.code==pb::ErrorCode::StaleContext as i32));
            git(&exe,dir,&["config","--unset","user.name"]);
            let o=live(&mut c);
            let tree=String::from_utf8(git(&exe,&fixture.receiver(),&["rev-parse",&format!("{}^{{tree}}",p.candidate_oid)])).unwrap().trim().to_owned();
            let advanced=String::from_utf8(git(&exe,&fixture.receiver(),&["-c","user.name=Generated advance","-c","user.email=advance@example.invalid","commit-tree",&tree,"-p",&p.candidate_oid,"-m","advance"])).unwrap().trim().to_owned();
            git(&exe,&fixture.receiver(),&["update-ref","refs/heads/main",&advanced,&p.candidate_oid]);
            assert!(matches!(c.call(6,fetch(&o,true)),Reply::Failure(f) if f.code==pb::ErrorCode::StaleContext as i32));
            c.finish();
        }
    }
    #[test]
    fn ordinary_open_owned_fetch_profile_only_publishes_tracking_after_durable_confirmation(){
        let exe=exe();if !pin_matches(&exe){return;}
        fn seal(root:&Path)->Vec<(PathBuf,Vec<u8>)>{
            fn walk(root:&Path,path:&Path,out:&mut Vec<(PathBuf,Vec<u8>)>){
                for e in fs::read_dir(path).unwrap(){let p=e.unwrap().path();if p.is_dir(){walk(root,&p,out);}else if p.is_file()&&!p.ends_with("refs/remotes/owned/main"){out.push((p.strip_prefix(root).unwrap().to_owned(),fs::read(p).unwrap()));}}
            }let mut out=vec![];walk(root,root,&mut out);out.sort_by(|a,b|a.0.cmp(&b.0));out
        }
        for format in ["sha1","sha256"]{
            let mut producer=Client::new(&exe);
            let Reply::OwnedRemotePlan(base)=producer.call(7,Action::OwnedFetchProfile(pb::OwnedFetchProfile{object_format:format.into(),explicitly_create_owned:true}))else{panic!("profile")};
            let fixture=Fixture::new(&base);let source=fixture.source();
            assert!(matches!(producer.call(7,Action::OwnedRemoteConfirm(confirm(&base))),Reply::OwnedRemoteStatus(v) if v.completed));producer.finish();
            let before=seal(&source);let receiver=seal(&fixture.receiver());
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:source.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary profile open")};
            assert!(matches!(c.call(4,Action::OwnedFetchProfile(pb::OwnedFetchProfile{object_format:format.into(),explicitly_create_owned:true})),Reply::Failure(_)));
            let Reply::LiveRemotePlan(p)=c.call(4,Action::LiveRemotePrepare(pb::LiveRemotePrepare{tree_id:repo.tree_id.clone(),remote_name:"owned".into(),previously_observed_oid:String::new()}))else{panic!("live preflight")};
            let Reply::LiveRemoteObservation(o)=c.call(5,Action::LiveRemoteRead(pb::LiveRemoteRead{tree_id:repo.tree_id.clone(),remote_name:"owned".into(),challenge:p.challenge,explicitly_consented:true,previously_observed_oid:String::new(),workspace_id:p.workspace_id}))else{panic!("live actual")};
            let Reply::LiveFetchObservation(f)=c.call(6,Action::LiveFetchPreview(pb::LiveFetchPreview{tree_id:repo.tree_id.clone(),remote_name:"owned".into(),workspace_id:o.workspace_id,challenge:o.fetch_challenge,explicitly_consented:true,reviewed_remote_oid:o.observed_main_oid,reviewed_local_oid:o.local_head_oid}))else{panic!("actual fetch preflight")};
            assert!(f.private_receiver_verified&&f.publication_challenge.len()==32&&f.local_oid==f.remote_oid);
            let prep=pb::LiveFetchPublishPrepare{tree_id:repo.tree_id.clone(),workspace_id:base.workspace_id.clone(),challenge:f.publication_challenge,explicitly_review:true};
            let Reply::LiveFetchPublication(plan)=c.call(7,Action::LiveFetchPublishPrepare(prep))else{panic!("publication plan")};
            assert!(plan.plan_ready&&plan.absence_backed_up&&plan.challenge.len()==32&&plan.candidate_oid==base.candidate_oid);
            assert!(!source.join(".git/refs/remotes/owned/main").exists());assert!(fixture.0.join("fetch-publication-enrollment").exists());
            // Separate confirmation after exact durable absence backup.
            let confirm=pb::LiveFetchPublishConfirm{tree_id:repo.tree_id.clone(),workspace_id:base.workspace_id.clone(),plan_id:plan.plan_id.clone(),receipt_digest:plan.receipt_digest.clone(),challenge:plan.challenge,explicitly_confirmed:true};
            let result=c.call(8,Action::LiveFetchPublishConfirm(confirm.clone()));let Reply::LiveFetchPublication(done)=result else{panic!("publication {result:?}")};
            assert!(done.completed&&done.absence_backed_up&&done.other_source_bytes_unchanged&&done.receiver_unchanged&&!done.plan_ready&&!done.unknown);
            assert_eq!(fs::read_to_string(source.join(".git/refs/remotes/owned/main")).unwrap().trim(),base.candidate_oid);
            assert_eq!(seal(&source),before);assert_eq!(seal(&fixture.receiver()),receiver);
            assert!(matches!(c.call(9,Action::LiveFetchPublishConfirm(confirm)),Reply::Failure(_)));c.finish();
            let mut c=Client::new(&exe);let Reply::Repository(reopened)=c.call(3,Action::Open(pb::Open{directory:source.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("reopen profile")};
            let check=pb::LiveFetchPublishRecheck{tree_id:reopened.tree_id.clone(),workspace_id:base.workspace_id.clone(),plan_id:plan.plan_id.clone()};
            let Reply::LiveFetchPublication(readback)=c.call(4,Action::LiveFetchPublishRecheck(check.clone()))else{panic!("restart readback")};
            assert!(readback.completed&&readback.task_id==done.task_id&&readback.sequence==done.sequence);
            // Mutate only the disposable fixture to verify readback never replays.
            git(&exe,&source,&["update-ref","-d","refs/remotes/owned/main",&base.candidate_oid]);
            let Reply::LiveFetchPublication(changed)=c.call(5,Action::LiveFetchPublishRecheck(check))else{panic!("changed readback")};
            assert!(changed.unknown&&!changed.completed);assert!(!source.join(".git/refs/remotes/owned/main").exists());c.finish();
        }
    }
    #[test]
    fn selected_ordinary_source_native_lock_no_replace_and_vault_consent(){
        let exe=exe();if !pin_matches(&exe){return;}
        fn seal(root:&Path)->Vec<(PathBuf,Vec<u8>)>{
            fn walk(root:&Path,path:&Path,out:&mut Vec<(PathBuf,Vec<u8>)>){
                for e in fs::read_dir(path).unwrap(){let p=e.unwrap().path();if p.is_dir(){walk(root,&p,out);}else if p.is_file()&&!p.ends_with("refs/remotes/origin/main"){out.push((p.strip_prefix(root).unwrap().to_owned(),fs::read(p).unwrap()));}}
            }let mut out=vec![];walk(root,root,&mut out);out.sort_by(|a,b|a.0.cmp(&b.0));out
        }
        for format in ["sha1","sha256"]{
            let mut producer=Client::new(&exe);let Reply::OwnedRemotePlan(base)=producer.call(7,prepare(format))else{panic!("receiver")};let fixture=Fixture::new(&base);
            assert!(matches!(producer.call(7,Action::OwnedRemoteConfirm(confirm(&base))),Reply::OwnedRemoteStatus(v) if v.completed));producer.finish();
            // Ordinary selected source has no app-owned marker/enrollment.
            // A normal offline clone of the disposable fixture supplies the
            // existing object closure without involving the product mutation.
            let temp=tempfile::tempdir().unwrap();let source=temp.path().join("ordinary");
            fs::create_dir(&source).unwrap();git(&exe,&source,&["init","-q","-b","main",&format!("--object-format={format}")]);
            let pack=Command::new(&exe).current_dir(fixture.receiver()).args(["pack-objects","--stdout","--revs"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
            let mut pack=pack;pack.stdin.take().unwrap().write_all(format!("{}\n",base.candidate_oid).as_bytes()).unwrap();let out=pack.wait_with_output().unwrap();assert!(out.status.success());
            let mut index=Command::new(&exe).current_dir(&source).args(["index-pack","--stdin","--strict"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();index.stdin.take().unwrap().write_all(&out.stdout).unwrap();assert!(index.wait().unwrap().success());
            git(&exe,&source,&["update-ref","refs/heads/main",&base.candidate_oid]);
            git(&exe,&source,&["config","core.logAllRefUpdates","false"]);
            git(&exe,&source,&["remote","add","origin",&format!("file://{}",fixture.receiver().display())]);
            let before=seal(&source);let receiver=seal(&fixture.receiver());
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:source.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("open ordinary")};
            let offer=|c:&mut Client|->pb::OrdinaryTrackingPrepare{
                let Reply::LiveRemotePlan(p)=c.call(4,Action::LiveRemotePrepare(pb::LiveRemotePrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),previously_observed_oid:String::new()}))else{panic!("preflight")};
                let Reply::LiveRemoteObservation(o)=c.call(5,Action::LiveRemoteRead(pb::LiveRemoteRead{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),challenge:p.challenge,explicitly_consented:true,previously_observed_oid:String::new(),workspace_id:p.workspace_id}))else{panic!("actual live")};
                let Reply::LiveFetchObservation(f)=c.call(6,Action::LiveFetchPreview(pb::LiveFetchPreview{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),workspace_id:o.workspace_id,challenge:o.fetch_challenge,explicitly_consented:true,reviewed_remote_oid:o.observed_main_oid,reviewed_local_oid:o.local_head_oid}))else{panic!("actual private fetch")};
                assert!(f.publication_challenge.is_empty());assert_eq!(f.ordinary_publication_challenge.len(),32);
                pb::OrdinaryTrackingPrepare{tree_id:repo.tree_id.clone(),workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),challenge:f.ordinary_publication_challenge,explicitly_review:true,explicitly_approve_vault:true}
            };
            let mut denied=offer(&mut c);denied.explicitly_approve_vault=false;
            assert!(matches!(c.call(7,Action::OrdinaryTrackingPrepare(denied)),Reply::Failure(_)));
            assert!(!source.join(".git/refs/remotes/origin/main").exists());
            let prep=offer(&mut c);let result=c.call(7,Action::OrdinaryTrackingPrepare(prep));
            let Reply::OrdinaryTrackingPublication(p)=result else{panic!("publication prepare: {result:?}")};assert!(p.plan_ready&&p.absence_backed_up&&p.challenge.len()==32);
            assert!(!source.join(".git/refs/remotes/origin/main").exists());
            let q=pb::OrdinaryTrackingConfirm{tree_id:repo.tree_id.clone(),workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),explicitly_confirmed:true};
            let result=c.call(8,Action::OrdinaryTrackingConfirm(q.clone()));let Reply::OrdinaryTrackingPublication(done)=result else{panic!("publication: {result:?}")};
            assert!(done.completed&&done.only_tracking_written_by_core&&done.receiver_unchanged&&done.source_config_head_verified&&!done.unknown);
            assert_eq!(fs::read_to_string(source.join(".git/refs/remotes/origin/main")).unwrap().trim(),base.candidate_oid);
            assert!(!source.join(".git/refs/remotes/origin/main.lock").exists());assert_eq!(seal(&source),before);assert_eq!(seal(&fixture.receiver()),receiver);
            assert!(matches!(c.call(9,Action::OrdinaryTrackingConfirm(q)),Reply::Failure(_)));c.finish();
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:source.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("restart")};
            let q=pb::OrdinaryTrackingRecheck{tree_id:repo.tree_id,workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),plan_id:p.plan_id};
            let Reply::OrdinaryTrackingPublication(v)=c.call(4,Action::OrdinaryTrackingRecheck(q.clone()))else{panic!("readback")};assert!(v.completed&&v.task_id==done.task_id);
            // Native Git deletes only the disposable ref; core must not replay.
            git(&exe,&source,&["update-ref","-d","refs/remotes/origin/main",&base.candidate_oid]);
            let Reply::OrdinaryTrackingPublication(v)=c.call(5,Action::OrdinaryTrackingRecheck(q))else{panic!("changed readback")};assert!(v.unknown&&!v.completed);assert!(!source.join(".git/refs/remotes/origin/main").exists());c.finish();
        }
    }
    #[test]
    fn ordinary_existing_tracking_fast_forward_only_exact_old_backup_and_cas(){
        let exe=exe();if !pin_matches(&exe){return;}
        fn seal(root:&Path)->Vec<(PathBuf,Vec<u8>)>{
            fn walk(root:&Path,path:&Path,out:&mut Vec<(PathBuf,Vec<u8>)>){
                for e in fs::read_dir(path).unwrap(){let p=e.unwrap().path();if p.is_dir(){walk(root,&p,out);}else if p.is_file()&&!p.ends_with("refs/remotes/origin/main"){out.push((p.strip_prefix(root).unwrap().to_owned(),fs::read(p).unwrap()));}}
            }let mut out=vec![];walk(root,root,&mut out);out.sort_by(|a,b|a.0.cmp(&b.0));out
        }
        for format in ["sha1","sha256"]{
            let mut producer=Client::new(&exe);let Reply::OwnedRemotePlan(base)=producer.call(7,prepare(format))else{panic!("receiver")};let fixture=Fixture::new(&base);
            assert!(matches!(producer.call(7,Action::OwnedRemoteConfirm(confirm(&base))),Reply::OwnedRemoteStatus(v) if v.completed));producer.finish();
            let receiver=fixture.receiver();
            let tree=String::from_utf8(git(&exe,&receiver,&["rev-parse",&format!("{}^{{tree}}",base.candidate_oid)])).unwrap().trim().to_owned();
            let advanced=String::from_utf8(git(&exe,&receiver,&["-c","user.name=Generated advance","-c","user.email=advance@example.invalid","commit-tree",&tree,"-p",&base.candidate_oid,"-m","advance"])).unwrap().trim().to_owned();
            git(&exe,&receiver,&["update-ref","refs/heads/main",&advanced,&base.candidate_oid]);
            let make_source=|dir:&Path,nonff:bool|{
                git(&exe,dir,&["init","-q","-b","main",&format!("--object-format={format}")]);git(&exe,dir,&["config","core.logAllRefUpdates","false"]);
                let mut p=Command::new(&exe).current_dir(&receiver).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["pack-objects","--stdout","--revs"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();p.stdin.take().unwrap().write_all(format!("{advanced}\n").as_bytes()).unwrap();let out=p.wait_with_output().unwrap();assert!(out.status.success());
                let mut p=Command::new(&exe).current_dir(dir).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["index-pack","--stdin","--strict"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();p.stdin.take().unwrap().write_all(&out.stdout).unwrap();assert!(p.wait().unwrap().success());
                git(&exe,dir,&["update-ref","refs/heads/main",&advanced]);
                let old=if nonff{String::from_utf8(git(&exe,dir,&["-c","user.name=Unrelated","-c","user.email=unrelated@example.invalid","commit-tree",&tree,"-m","unrelated root"])).unwrap().trim().to_owned()}else{base.candidate_oid.clone()};
                git(&exe,dir,&["update-ref","refs/remotes/origin/main",&old]);git(&exe,dir,&["remote","add","origin",&format!("file://{}",receiver.display())]);old
            };
            let offer=|c:&mut Client,repo:&pb::Repository|->pb::OrdinaryTrackingPrepare{
                let Reply::LiveRemotePlan(p)=c.call(4,Action::LiveRemotePrepare(pb::LiveRemotePrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),previously_observed_oid:String::new()}))else{panic!("live preflight")};
                let Reply::LiveRemoteObservation(o)=c.call(5,Action::LiveRemoteRead(pb::LiveRemoteRead{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),challenge:p.challenge,explicitly_consented:true,previously_observed_oid:String::new(),workspace_id:p.workspace_id}))else{panic!("actual advanced tip")};assert_eq!(o.observed_main_oid,advanced);
                let Reply::LiveFetchObservation(f)=c.call(6,Action::LiveFetchPreview(pb::LiveFetchPreview{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),workspace_id:o.workspace_id,challenge:o.fetch_challenge,explicitly_consented:true,reviewed_remote_oid:o.observed_main_oid,reviewed_local_oid:o.local_head_oid}))else{panic!("actual private fetch")};
                pb::OrdinaryTrackingPrepare{tree_id:repo.tree_id.clone(),workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),challenge:f.ordinary_publication_challenge,explicitly_review:true,explicitly_approve_vault:true}
            };
            let source=tempfile::tempdir().unwrap();let old=make_source(source.path(),false);let before=seal(source.path());let remote_before=seal(&receiver);
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:source.path().to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary open")};
            let q=offer(&mut c,&repo);let result=c.call(7,Action::OrdinaryTrackingPrepare(q));
            let Reply::OrdinaryTrackingPublication(plan)=result else{panic!("FF plan: {result:?}")};
            assert!(plan.plan_ready&&plan.exact_old_ref_backed_up&&!plan.absence_backed_up&&plan.fast_forward_verified&&plan.expected_old_oid==old&&plan.candidate_oid==advanced);
            let backup=fixture.0.join("gitdock-task-store-v1").join(format!("backup-{}.bin",plan.plan_id.iter().map(|b|format!("{b:02x}")).collect::<String>()));
            assert!(fs::read_to_string(backup).unwrap().ends_with(&format!("exact-old-ref-bytes:\n{old}\n")));
            let q=pb::OrdinaryTrackingConfirm{tree_id:repo.tree_id.clone(),workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),plan_id:plan.plan_id.clone(),receipt_digest:plan.receipt_digest.clone(),challenge:plan.challenge.clone(),explicitly_confirmed:true};
            let result=c.call(8,Action::OrdinaryTrackingConfirm(q.clone()));let Reply::OrdinaryTrackingPublication(done)=result else{panic!("FF confirm: {result:?}")};
            assert!(done.completed&&done.fast_forward_verified&&done.expected_old_oid==old&&done.observed_tracking_oid==advanced);
            assert_eq!(fs::read_to_string(source.path().join(".git/refs/remotes/origin/main")).unwrap().trim(),advanced);assert_eq!(seal(source.path()),before);assert_eq!(seal(&receiver),remote_before);
            assert!(matches!(c.call(9,Action::OrdinaryTrackingConfirm(q)),Reply::Failure(_)));c.finish();
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:source.path().to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("reopen")};
            let Reply::OrdinaryTrackingPublication(v)=c.call(4,Action::OrdinaryTrackingRecheck(pb::OrdinaryTrackingRecheck{tree_id:repo.tree_id,workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),plan_id:plan.plan_id.clone()}))else{panic!("FF durable recheck")};assert!(v.completed&&v.task_id==done.task_id);c.finish();
            if format=="sha1"{
                let divergent=tempfile::tempdir().unwrap();let old=make_source(divergent.path(),true);let mut c=Client::new(&exe);
                let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:divergent.path().to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("nonff source")};
                let q=offer(&mut c,&repo);assert!(matches!(c.call(7,Action::OrdinaryTrackingPrepare(q)),Reply::Failure(f) if f.code==pb::ErrorCode::Unsupported as i32));
                assert_eq!(fs::read_to_string(divergent.path().join(".git/refs/remotes/origin/main")).unwrap().trim(),old);c.finish();
                let stale=tempfile::tempdir().unwrap();let old=make_source(stale.path(),false);let mut c=Client::new(&exe);
                let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:stale.path().to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("stale source")};
                let p=offer(&mut c,&repo);let Reply::OrdinaryTrackingPublication(plan)=c.call(7,Action::OrdinaryTrackingPrepare(p))else{panic!("stale plan")};
                git(&exe,stale.path(),&["update-ref","refs/remotes/origin/main",&advanced,&old]);
                let q=pb::OrdinaryTrackingConfirm{tree_id:repo.tree_id,workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),plan_id:plan.plan_id,receipt_digest:plan.receipt_digest,challenge:plan.challenge,explicitly_confirmed:true};
                assert!(matches!(c.call(8,Action::OrdinaryTrackingConfirm(q)),Reply::Failure(f) if f.code==pb::ErrorCode::StaleContext as i32));
                assert_eq!(fs::read_to_string(stale.path().join(".git/refs/remotes/origin/main")).unwrap().trim(),advanced);c.finish();
            }
        }
    }
    fn receiver_import_fixture_source(exe:&Path,dir:&Path,format:&str,fixture:&Fixture,base:&pb::OwnedRemotePlan)->String{
        let receiver=fixture.receiver();git(exe,dir,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);git(exe,dir,&["config","core.logAllRefUpdates","false"]);
        let mut pack=Command::new(exe).current_dir(&receiver).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["pack-objects","--stdout","--revs"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();pack.stdin.take().unwrap().write_all(format!("{}\n",base.candidate_oid).as_bytes()).unwrap();let out=pack.wait_with_output().unwrap();assert!(out.status.success());
        let mut index=Command::new(exe).current_dir(dir).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["index-pack","--stdin","--strict"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();index.stdin.take().unwrap().write_all(&out.stdout).unwrap();assert!(index.wait().unwrap().success());
        git(exe,dir,&["update-ref","refs/heads/main",&base.candidate_oid]);git(exe,dir,&["reset","--hard","HEAD"]);
        fs::write(dir.join("new.txt"),b"actual new committed source object\n").unwrap();git(exe,dir,&["add","new.txt"]);git(exe,dir,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit","-qm","new candidate"]);
        fs::write(dir.join("draft.txt"),b"ordinary local uncommitted bytes remain\n").unwrap();git(exe,dir,&["remote","add","origin",&format!("file://{}",receiver.display())]);
        String::from_utf8(git(exe,dir,&["rev-parse","HEAD"])).unwrap().trim().to_owned()
    }
    fn ri_seal(root:&Path,excluded:&[PathBuf])->Vec<(PathBuf,Vec<u8>)>{
        fn walk(root:&Path,p:&Path,excluded:&[PathBuf],out:&mut Vec<(PathBuf,Vec<u8>)>){for e in fs::read_dir(p).unwrap(){let p=e.unwrap().path();let rel=p.strip_prefix(root).unwrap().to_owned();if excluded.contains(&rel){continue;}let m=fs::symlink_metadata(&p).unwrap();assert!(!m.file_type().is_symlink());if m.is_dir(){walk(root,&p,excluded,out);}else if m.is_file(){out.push((rel,fs::read(&p).unwrap()));}else{panic!("fixture entry");}}}
        let mut out=vec![];walk(root,root,excluded,&mut out);out.sort_by(|a,b|a.0.cmp(&b.0));out
    }
    fn ri_prepare(c:&mut Client,repo:&pb::Repository)->pb::OrdinaryReceiverImportPlan{
        let r=c.call(4,Action::OrdinaryReceiverImportPrepare(pb::OrdinaryReceiverImportPrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),explicitly_review:true,explicitly_approve_vault:true}));
        let Reply::OrdinaryReceiverImportPlan(p)=r else{panic!("actual receiver material review: {r:?}")};
        assert!(p.actual_candidate_missing&&p.durable_material_and_absence_verified&&p.receiver_main_absent&&p.source_index_verified&&p.challenge.len()==32&&p.pack_bytes>0&&p.index_bytes>0);p
    }
    fn ri_confirm(p:&pb::OrdinaryReceiverImportPlan,explicit:bool)->pb::OrdinaryReceiverImportConfirm{
        pb::OrdinaryReceiverImportConfirm{tree_id:p.tree_id.clone(),remote_name:p.remote_name.clone(),workspace_id:p.workspace_id.clone(),plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),explicitly_confirmed:explicit}
    }
    fn ri_recheck(repo:&pb::Repository,p:&pb::OrdinaryReceiverImportPlan)->pb::OrdinaryReceiverImportRecheck{
        pb::OrdinaryReceiverImportRecheck{tree_id:repo.tree_id.clone(),remote_name:p.remote_name.clone(),workspace_id:p.workspace_id.clone(),plan_id:p.plan_id.clone()}
    }
    #[test]
    fn ordinary_receiver_missing_closure_material_only_then_fresh_ref_consent_dual_format(){
        let exe=exe();if !pin_matches(&exe){return;}
        for format in ["sha1","sha256"]{
            let mut producer=Client::new(&exe);let Reply::OwnedRemotePlan(base)=producer.call(7,prepare(format))else{panic!("generated receiver plan")};let fixture=Fixture::new(&base);
            assert!(matches!(producer.call(7,Action::OwnedRemoteConfirm(confirm(&base))),Reply::OwnedRemoteStatus(v) if v.completed));producer.finish();
            let source=tempfile::tempdir().unwrap();let dir=source.path();let receiver=fixture.receiver();let candidate=receiver_import_fixture_source(&exe,dir,format,&fixture,&base);assert_ne!(candidate,base.candidate_oid);
            let source_before=ri_seal(dir,&[]);let enrolled_source=ri_seal(&fixture.source(),&[]);let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary source")};
            let request=pb::OrdinaryReceiverImportPrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),explicitly_review:true,explicitly_approve_vault:true};
            let present=ri_seal(&receiver,&[]);assert!(matches!(c.call(4,Action::OrdinaryReceiverImportPrepare(request.clone())),Reply::Failure(_)));assert_eq!(ri_seal(&receiver,&[]),present);
            // Fixture-only external deletion after prior actual controlled
            // publication creates the intended absent-ref receiver scene.
            git(&exe,&receiver,&["update-ref","-d","refs/heads/main",&base.candidate_oid]);let receiver_before=ri_seal(&receiver,&[]);assert!(fixture.tip().is_none());
            assert!(matches!(c.call(4,Action::OrdinaryLocalPublishPrepare(pb::OrdinaryLocalPublishPrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),explicitly_review:true,explicitly_approve_vault:true})),Reply::Failure(_)));
            let mut no=request.clone();no.explicitly_approve_vault=false;assert!(matches!(c.call(4,Action::OrdinaryReceiverImportPrepare(no)),Reply::Failure(_)));
            let p=ri_prepare(&mut c,&repo);assert!(matches!(c.call(5,Action::OrdinaryReceiverImportConfirm(ri_confirm(&p,false))),Reply::Failure(_)));assert!(matches!(c.call(5,Action::OrdinaryReceiverImportConfirm(ri_confirm(&p,true))),Reply::Failure(_)));
            let p=ri_prepare(&mut c,&repo);let id=c.1;assert!(matches!(c.call(5,Action::Cancel(pb::Cancel{target_request_id:id})),Reply::Cancel(v) if v.accepted));assert!(matches!(c.call(5,Action::OrdinaryReceiverImportConfirm(ri_confirm(&p,true))),Reply::Failure(_)));
            assert_eq!(ri_seal(dir,&[]),source_before);assert_eq!(ri_seal(&receiver,&[]),receiver_before);
            let p=ri_prepare(&mut c,&repo);let cfg=fs::read(dir.join(".git/config")).unwrap();git(&exe,dir,&["config","user.name","External fixture"]);let changed=ri_seal(dir,&[]);
            assert!(matches!(c.call(5,Action::OrdinaryReceiverImportConfirm(ri_confirm(&p,true))),Reply::Failure(_)));assert_eq!(ri_seal(dir,&[]),changed);assert_eq!(ri_seal(&receiver,&[]),receiver_before);fs::write(dir.join(".git/config"),cfg).unwrap();assert_eq!(ri_seal(dir,&[]),source_before);
            let p=ri_prepare(&mut c,&repo);assert_eq!(p.candidate_oid,candidate);
            let pack=PathBuf::from("objects/pack").join(&p.pack_filename);let index=PathBuf::from("objects/pack").join(&p.index_filename);
            assert!(!receiver.join(&pack).exists()&&!receiver.join(&index).exists());let r=c.call(5,Action::OrdinaryReceiverImportConfirm(ri_confirm(&p,true)));
            let Reply::OrdinaryReceiverImportObservation(done)=r else{panic!("actual material-only publication: {r:?}")};
            assert!(done.completed&&!done.unknown&&done.pack_present_verified&&done.index_present_verified&&done.receiver_closure_verified&&done.receiver_remaining_catalog_verified&&done.receiver_main_absent&&done.source_verified);
            assert!(!done.source_write_performed&&!done.reference_written&&!done.network_used&&!done.replay_performed);assert!(fixture.tip().is_none());
            assert_eq!(fs::metadata(receiver.join(&pack)).unwrap().len(),p.pack_bytes);assert_eq!(fs::metadata(receiver.join(&index)).unwrap().len(),p.index_bytes);
            assert_eq!(ri_seal(&receiver,&[pack.clone(),index.clone()]),receiver_before);assert_eq!(ri_seal(dir,&[]),source_before);
            assert!(matches!(c.call(6,Action::OrdinaryReceiverImportConfirm(ri_confirm(&p,true))),Reply::Failure(_)));c.finish();
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary reopen")};
            let Reply::OrdinaryReceiverImportObservation(v)=c.call(4,Action::OrdinaryReceiverImportRecheck(ri_recheck(&repo,&p)))else{panic!("actual material readback")};assert!(v.completed&&v.task_id==done.task_id&&v.receiver_main_absent&&v.receiver_closure_verified);
            let before_ref=ri_seal(&receiver,&[]);assert!(fixture.tip().is_none());
            // The successful material receipt is not a ref authorization.
            // A fresh, independent explicit review + confirm is required.
            let Reply::OrdinaryLocalPublishPlan(t)=c.call(5,Action::OrdinaryLocalPublishPrepare(pb::OrdinaryLocalPublishPrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),explicitly_review:true,explicitly_approve_vault:true}))else{panic!("fresh ref-only review after imported closure")};
            assert_eq!(t.candidate_oid,candidate);assert!(t.receiver_absence_verified&&t.receiver_objects_already_verified);assert_eq!(ri_seal(&receiver,&[]),before_ref);assert!(fixture.tip().is_none());
            let query=pb::OrdinaryLocalPublishConfirm{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),workspace_id:t.workspace_id.clone(),plan_id:t.plan_id.clone(),receipt_digest:t.receipt_digest.clone(),challenge:t.challenge.clone(),explicitly_confirmed:true};
            let Reply::OrdinaryLocalPublishObservation(v)=c.call(6,Action::OrdinaryLocalPublishConfirm(query))else{panic!("fresh separately authorized ref publication")};
            assert!(v.completed&&v.native_receiver_verified&&!v.object_import_performed);assert_eq!(v.actual_remote_oid,candidate);assert_ne!(v.task_id,done.task_id);assert_eq!(fixture.tip().as_deref(),Some(candidate.as_str()));
            let except=[pack,index,PathBuf::from("refs/heads/main")];assert_eq!(ri_seal(&receiver,&except),receiver_before);assert_eq!(ri_seal(dir,&[]),source_before);assert_eq!(ri_seal(&fixture.source(),&[]),enrolled_source);c.finish();
        }
    }
    #[test]
    fn ordinary_receiver_import_partial_after_first_link_is_durable_unknown_no_replay(){
        let exe=exe();if !pin_matches(&exe){return;}
        let mut producer=Client::new(&exe);let Reply::OwnedRemotePlan(base)=producer.call(7,prepare("sha1"))else{panic!("receiver plan")};let fixture=Fixture::new(&base);assert!(matches!(producer.call(7,Action::OwnedRemoteConfirm(confirm(&base))),Reply::OwnedRemoteStatus(v) if v.completed));producer.finish();
        let source=tempfile::tempdir().unwrap();let dir=source.path();let receiver=fixture.receiver();let _candidate=receiver_import_fixture_source(&exe,dir,"sha1",&fixture,&base);git(&exe,&receiver,&["update-ref","-d","refs/heads/main",&base.candidate_oid]);
        let source_before=ri_seal(dir,&[]);let receiver_before=ri_seal(&receiver,&[]);
        let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary")};let p=ri_prepare(&mut c,&repo);
        let pack=PathBuf::from("objects/pack").join(&p.pack_filename);let index=PathBuf::from("objects/pack").join(&p.index_filename);let q=ri_confirm(&p,true);
        c.send(5,Action::OrdinaryReceiverImportConfirm(q.clone()));let until=Instant::now()+Duration::from_secs(120);
        while !receiver.join(&pack).exists(){assert!(Instant::now()<until,"actual first immutable pack link missing");std::thread::sleep(Duration::from_millis(2));}
        c.lose();assert!(receiver.join(&pack).exists()&&!receiver.join(&index).exists(),"must observe first-link interruption");assert!(fixture.tip().is_none());
        let exact=fs::read(receiver.join(&pack)).unwrap();let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("reopen partial")};assert!(matches!(c.call(4,Action::OrdinaryReceiverImportConfirm(q)),Reply::Failure(_)));
        let Reply::OrdinaryReceiverImportObservation(v)=c.call(5,Action::OrdinaryReceiverImportRecheck(ri_recheck(&repo,&p)))else{panic!("actual partial receiver observation")};
        assert!(v.unknown&&!v.completed&&v.pack_present_verified&&!v.index_present_verified&&!v.receiver_closure_verified&&v.receiver_main_absent&&v.receiver_remaining_catalog_verified&&v.source_verified);assert!(!v.reference_written&&!v.replay_performed);
        assert!(matches!(c.call(6,Action::OrdinaryLocalPublishPrepare(pb::OrdinaryLocalPublishPrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),explicitly_review:true,explicitly_approve_vault:true})),Reply::Failure(_)));
        assert_eq!(fs::read(receiver.join(&pack)).unwrap(),exact);assert!(!receiver.join(&index).exists());assert!(fixture.tip().is_none());assert_eq!(ri_seal(dir,&[]),source_before);assert_eq!(ri_seal(&receiver,&[pack]),receiver_before);c.finish();
        let db=rusqlite::Connection::open_with_flags(fixture.0.join("tasks.sqlite"),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();let state:String=db.query_row("SELECT state FROM task WHERE id=?1",[v.task_id],|r|r.get(0)).unwrap();assert_eq!(state,"unknown");let claims:i64=db.query_row("SELECT count(*) FROM task_event WHERE task_id=?1 AND state='running'",[v.task_id],|r|r.get(0)).unwrap();assert_eq!(claims,1);drop(db);
        // Independent ordinary source with the ORIGINAL receiver candidate:
        // its complete closure pre-existed the orphaned new pack. A ref-only
        // create must still refuse the unrelated incomplete material catalog,
        // not accidentally pass simply because this different OID is present.
        assert_eq!(git(&exe,&receiver,&["cat-file","-t",&base.candidate_oid]),b"commit\n");
        let other=tempfile::tempdir().unwrap();let other_dir=other.path();
        git(&exe,other_dir,&["init","-q","--template=","-b","main","--object-format=sha1"]);git(&exe,other_dir,&["config","core.logAllRefUpdates","false"]);
        let mut original=Command::new(&exe).current_dir(&fixture.source()).env_clear().env("HOME",other_dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["pack-objects","--stdout","--revs"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();original.stdin.take().unwrap().write_all(format!("{}\n",base.candidate_oid).as_bytes()).unwrap();let original=original.wait_with_output().unwrap();assert!(original.status.success());
        let mut idx=Command::new(&exe).current_dir(other_dir).env_clear().env("HOME",other_dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["index-pack","--stdin","--strict"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();idx.stdin.take().unwrap().write_all(&original.stdout).unwrap();assert!(idx.wait().unwrap().success());
        git(&exe,other_dir,&["update-ref","refs/heads/main",&base.candidate_oid]);git(&exe,other_dir,&["reset","--hard","HEAD"]);git(&exe,other_dir,&["remote","add","origin",&format!("file://{}",receiver.display())]);
        let other_before=ri_seal(other_dir,&[]);let partial_before=ri_seal(&receiver,&[]);let mut c=Client::new(&exe);
        let Reply::Repository(other_repo)=c.call(3,Action::Open(pb::Open{directory:other_dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("other ordinary candidate")};
        let response=c.call(4,Action::OrdinaryLocalPublishPrepare(pb::OrdinaryLocalPublishPrepare{tree_id:other_repo.tree_id,remote_name:"origin".into(),explicitly_review:true,explicitly_approve_vault:true}));
        assert!(matches!(&response,Reply::Failure(f) if f.code==pb::ErrorCode::Unsupported as i32&&f.message.contains("不完整 pack/idx")),"explicit incomplete catalog refusal: {response:?}");
        assert_eq!(ri_seal(other_dir,&[]),other_before);assert_eq!(ri_seal(&receiver,&[]),partial_before);assert!(fixture.tip().is_none());c.finish();
    }
    #[test]
    fn ordinary_local_create_only_existing_receiver_closure_dual_format_no_replay(){
        let exe=exe();if !pin_matches(&exe){return;}
        fn seal(root:&Path,excluded:&[PathBuf])->Vec<(PathBuf,Vec<u8>)>{
            fn walk(root:&Path,p:&Path,excluded:&[PathBuf],out:&mut Vec<(PathBuf,Vec<u8>)>){for e in fs::read_dir(p).unwrap(){let p=e.unwrap().path();let rel=p.strip_prefix(root).unwrap().to_owned();if excluded.contains(&rel){continue;}let m=fs::symlink_metadata(&p).unwrap();assert!(!m.file_type().is_symlink());if m.is_dir(){walk(root,&p,excluded,out);}else if m.is_file(){out.push((rel,fs::read(&p).unwrap()));}else{panic!("fixture entry");}}}let mut out=vec![];walk(root,root,excluded,&mut out);out.sort_by(|a,b|a.0.cmp(&b.0));out
        }
        use pb::OrdinaryLocalPublishResult as R;
        for format in ["sha1","sha256"]{
            let mut producer=Client::new(&exe);let Reply::OwnedRemotePlan(base)=producer.call(7,prepare(format))else{panic!("enrolled generated receiver")};let fixture=Fixture::new(&base);
            assert!(matches!(producer.call(7,Action::OwnedRemoteConfirm(confirm(&base))),Reply::OwnedRemoteStatus(v) if v.completed));producer.finish();
            let receiver=fixture.receiver();let enrolled_source=seal(&fixture.source(),&[]);let source=tempfile::tempdir().unwrap();let dir=source.path();
            git(&exe,dir,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);git(&exe,dir,&["config","core.logAllRefUpdates","false"]);
            let mut pack=Command::new(&exe).current_dir(&receiver).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["pack-objects","--stdout","--revs"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();pack.stdin.take().unwrap().write_all(format!("{}\n",base.candidate_oid).as_bytes()).unwrap();let out=pack.wait_with_output().unwrap();assert!(out.status.success());
            let mut index=Command::new(&exe).current_dir(dir).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["index-pack","--stdin","--strict"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();index.stdin.take().unwrap().write_all(&out.stdout).unwrap();assert!(index.wait().unwrap().success());
            git(&exe,dir,&["update-ref","refs/heads/main",&base.candidate_oid]);git(&exe,dir,&["reset","--hard","HEAD"]);git(&exe,dir,&["remote","add","origin",&format!("file://{}",receiver.display())]);fs::write(dir.join("draft.txt"),b"local unsent worktree bytes\n").unwrap();
            let local_before=seal(dir,&[]);let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("normal ordinary source")};
            let review=pb::OrdinaryLocalPublishPrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),explicitly_review:true,explicitly_approve_vault:true};
            let mut no=review.clone();no.explicitly_approve_vault=false;assert!(matches!(c.call(4,Action::OrdinaryLocalPublishPrepare(no)),Reply::Failure(_)));
            let present=seal(&receiver,&[]);assert!(matches!(c.call(4,Action::OrdinaryLocalPublishPrepare(review.clone())),Reply::Failure(_)));assert_eq!(seal(&receiver,&[]),present);assert_eq!(seal(dir,&[]),local_before);
            // External fixture actor removes the generated receiver main, but
            // the immutable candidate closure remains there. This is not a
            // general first-object upload or ordinary user remote deletion.
            git(&exe,&receiver,&["update-ref","-d","refs/heads/main",&base.candidate_oid]);assert!(fixture.tip().is_none());
            let allowed=[PathBuf::from("refs/heads/main")];let remote_other=seal(&receiver,&allowed);
            let prepare=|c:&mut Client|{
                let r=c.call(5,Action::OrdinaryLocalPublishPrepare(review.clone()));let Reply::OrdinaryLocalPublishPlan(p)=r else{panic!("actual narrow local create review: {r:?}")};
                assert!(p.receiver_absence_verified&&p.receiver_objects_already_verified&&p.source_index_verified&&p.durable_absence_backed_up);
                assert_eq!(p.target_ref,"refs/heads/main");assert_eq!(p.candidate_oid,base.candidate_oid);assert_eq!(p.challenge.len(),32);
                p
            };
            let confirm=|p:&pb::OrdinaryLocalPublishPlan,v|pb::OrdinaryLocalPublishConfirm{tree_id:p.tree_id.clone(),remote_name:p.remote_name.clone(),workspace_id:p.workspace_id.clone(),plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),explicitly_confirmed:v};
            let p=prepare(&mut c);let before=seal(&receiver,&[]);assert!(matches!(c.call(6,Action::OrdinaryLocalPublishConfirm(confirm(&p,false))),Reply::Failure(_)));assert!(matches!(c.call(6,Action::OrdinaryLocalPublishConfirm(confirm(&p,true))),Reply::Failure(_)));assert_eq!(seal(&receiver,&[]),before);
            let p=prepare(&mut c);let prior=c.1;assert!(matches!(c.call(6,Action::Cancel(pb::Cancel{target_request_id:prior})),Reply::Cancel(v) if v.accepted));assert!(matches!(c.call(6,Action::OrdinaryLocalPublishConfirm(confirm(&p,true))),Reply::Failure(_)));
            let p=prepare(&mut c);let old_config=fs::read(dir.join(".git/config")).unwrap();git(&exe,dir,&["config","user.name","External fixture change"]);let changed=seal(dir,&[]);
            assert!(matches!(c.call(6,Action::OrdinaryLocalPublishConfirm(confirm(&p,true))),Reply::Failure(_)));assert_eq!(seal(dir,&[]),changed);assert_eq!(seal(&receiver,&[]),before);fs::write(dir.join(".git/config"),&old_config).unwrap();
            let p=prepare(&mut c);let old_index=fs::read(dir.join(".git/index")).unwrap();
            // Change the actual external actor's index membership without
            // writing any new object: reuse the already verified HEAD blob
            // at a distinct index-only path. Do not stage live draft bytes.
            let existing=String::from_utf8(git(&exe,dir,&["rev-parse","HEAD:draft.txt"])).unwrap().trim().to_owned();
            assert_eq!(git(&exe,dir,&["cat-file","-t",&existing]),b"blob\n");
            let except_index=[PathBuf::from(".git/index")];let old_other=seal(dir,&except_index);
            git(&exe,dir,&["update-index","--add","--cacheinfo",&format!("100644,{existing},fixture-index-only.txt")]);
            assert_ne!(fs::read(dir.join(".git/index")).unwrap(),old_index);
            assert_eq!(git(&exe,dir,&["ls-files","--stage","--","fixture-index-only.txt"]),format!("100644 {existing} 0\tfixture-index-only.txt\n").as_bytes());
            assert_eq!(seal(dir,&except_index),old_other);let changed=seal(dir,&[]);
            assert!(matches!(c.call(6,Action::OrdinaryLocalPublishConfirm(confirm(&p,true))),Reply::Failure(_)));assert_eq!(seal(dir,&[]),changed);assert_eq!(seal(&receiver,&[]),before);
            fs::write(dir.join(".git/index"),&old_index).unwrap();assert_eq!(fs::read(dir.join(".git/index")).unwrap(),old_index);assert_eq!(seal(dir,&[]),local_before);
            let p=prepare(&mut c);git(&exe,&receiver,&["update-ref","refs/heads/main",&base.candidate_oid]);let present=seal(&receiver,&[]);
            assert!(matches!(c.call(6,Action::OrdinaryLocalPublishConfirm(confirm(&p,true))),Reply::Failure(_)));assert_eq!(seal(&receiver,&[]),present);git(&exe,&receiver,&["update-ref","-d","refs/heads/main",&base.candidate_oid]);assert_eq!(seal(&receiver,&allowed),remote_other);
            assert_eq!(seal(dir,&[]),local_before);
            // An actual different ordinary source commit exists only locally.
            // This lane cannot import it into the controlled receiver.
            let tree=String::from_utf8(git(&exe,dir,&["rev-parse",&format!("{}^{{tree}}",base.candidate_oid)])).unwrap().trim().to_owned();
            let local_only=String::from_utf8(git(&exe,dir,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit-tree",&tree,"-p",&base.candidate_oid,"-m","local-only candidate"])).unwrap().trim().to_owned();
            git(&exe,dir,&["update-ref","refs/heads/main",&local_only,&base.candidate_oid]);let Reply::Repository(reopened)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("local-only HEAD")};assert_eq!(reopened.tree_id,repo.tree_id);
            let before_missing=seal(dir,&[]);assert!(matches!(c.call(4,Action::OrdinaryLocalPublishPrepare(review.clone())),Reply::Failure(_)));assert_eq!(seal(dir,&[]),before_missing);assert_eq!(seal(&receiver,&allowed),remote_other);assert!(fixture.tip().is_none());
            git(&exe,dir,&["update-ref","refs/heads/main",&base.candidate_oid,&local_only]);
            let Reply::Repository(reopened)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("original HEAD reopen")};assert_eq!(reopened.tree_id,repo.tree_id);
            let local_before=seal(dir,&[]);
            let p=prepare(&mut c);let command=confirm(&p,true);let query=|repo:&pb::Repository|pb::OrdinaryLocalPublishRecheck{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),workspace_id:p.workspace_id.clone(),plan_id:p.plan_id.clone()};
            if format=="sha1"{
                // Lose the actual terminal response only after the new fixed
                // reference appears. Reopening can verify outcome, never send.
                c.send(6,Action::OrdinaryLocalPublishConfirm(command.clone()));let until=Instant::now()+Duration::from_secs(120);
                while fixture.tip().as_deref()!=Some(base.candidate_oid.as_str()){assert!(Instant::now()<until,"receiver ref publication missing");std::thread::sleep(Duration::from_millis(5));}
                c.lose();
            }else{
                let r=c.call(6,Action::OrdinaryLocalPublishConfirm(command.clone()));let Reply::OrdinaryLocalPublishObservation(v)=r else{panic!("actual create: {r:?}")};assert!(v.completed&&v.source_verified&&v.native_receiver_verified&&!v.object_import_performed);assert_eq!(v.state,R::Match as i32);c.finish();
            }
            assert_eq!(seal(dir,&[]),local_before);assert_eq!(seal(&receiver,&allowed),remote_other);assert_eq!(fixture.tip().as_deref(),Some(base.candidate_oid.as_str()));
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary reopen")};
            assert!(matches!(c.call(4,Action::OrdinaryLocalPublishConfirm(command)),Reply::Failure(_)));
            let Reply::OrdinaryLocalPublishObservation(v)=c.call(5,Action::OrdinaryLocalPublishRecheck(query(&repo)))else{panic!("native actual lost-response recheck")};
            assert!(v.completed&&v.source_verified&&v.native_receiver_verified&&!v.unknown&&!v.source_write_performed&&!v.network_used&&!v.object_import_performed&&!v.replay_performed);assert_eq!(v.state,R::Match as i32);assert_eq!(v.actual_remote_oid,base.candidate_oid);
            let r=fs::metadata(receiver.join("refs/heads/main")).unwrap();let exact=(r.dev(),r.ino(),r.mtime(),r.mtime_nsec());
            let Reply::OrdinaryLocalPublishObservation(repeated)=c.call(6,Action::OrdinaryLocalPublishRecheck(query(&repo)))else{panic!("repeated read-only observation")};assert_eq!((repeated.task_id,repeated.sequence),(v.task_id,v.sequence));let r=fs::metadata(receiver.join("refs/heads/main")).unwrap();assert_eq!((r.dev(),r.ino(),r.mtime(),r.mtime_nsec()),exact);
            git(&exe,&receiver,&["update-ref","-d","refs/heads/main",&base.candidate_oid]);let Reply::OrdinaryLocalPublishObservation(absent)=c.call(7,Action::OrdinaryLocalPublishRecheck(query(&repo)))else{panic!("actual target now absent")};assert_eq!(absent.state,R::Absent as i32);assert!(!absent.completed&&absent.unknown);assert!(fixture.tip().is_none());
            assert_eq!(seal(dir,&[]),local_before);assert_eq!(seal(&receiver,&allowed),remote_other);assert_eq!(seal(&fixture.source(),&[]),enrolled_source);c.finish();
            let db=rusqlite::Connection::open_with_flags(fixture.0.join("tasks.sqlite"),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();let claims:i64=db.query_row("SELECT count(*) FROM task_event WHERE task_id=?1 AND state='running'",[v.task_id],|r|r.get(0)).unwrap();assert_eq!(claims,1);
        }
    }
    #[test]
    fn ordinary_present_candidate_different_head_ref_only_dual_format(){
        let exe=exe();if !pin_matches(&exe){return;}
        fn seal(root:&Path)->Vec<(PathBuf,Vec<u8>)>{
            fn walk(root:&Path,path:&Path,out:&mut Vec<(PathBuf,Vec<u8>)>){
                for e in fs::read_dir(path).unwrap(){let p=e.unwrap().path();if p.is_dir(){walk(root,&p,out);}else if p.is_file()&&!p.ends_with("refs/remotes/origin/main"){out.push((p.strip_prefix(root).unwrap().to_owned(),fs::read(p).unwrap()));}}
            }let mut out=vec![];walk(root,root,&mut out);out.sort_by(|a,b|a.0.cmp(&b.0));out
        }
        for format in ["sha1","sha256"]{
            let mut producer=Client::new(&exe);let Reply::OwnedRemotePlan(base)=producer.call(7,prepare(format))else{panic!("receiver")};let fixture=Fixture::new(&base);
            assert!(matches!(producer.call(7,Action::OwnedRemoteConfirm(confirm(&base))),Reply::OwnedRemoteStatus(v) if v.completed));producer.finish();
            let receiver=fixture.receiver();
            let tree=String::from_utf8(git(&exe,&receiver,&["rev-parse",&format!("{}^{{tree}}",base.candidate_oid)])).unwrap().trim().to_owned();
            let advanced=String::from_utf8(git(&exe,&receiver,&["-c","user.name=Generated advance","-c","user.email=advance@example.invalid","commit-tree",&tree,"-p",&base.candidate_oid,"-m","advance"])).unwrap().trim().to_owned();
            git(&exe,&receiver,&["update-ref","refs/heads/main",&advanced,&base.candidate_oid]);
            let source=tempfile::tempdir().unwrap();let dir=source.path();
            git(&exe,dir,&["init","-q","-b","main",&format!("--object-format={format}")]);git(&exe,dir,&["config","core.logAllRefUpdates","false"]);
            let mut pack=Command::new(&exe).current_dir(&receiver).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["pack-objects","--stdout","--revs"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
            pack.stdin.take().unwrap().write_all(format!("{advanced}\n").as_bytes()).unwrap();let out=pack.wait_with_output().unwrap();assert!(out.status.success());
            let mut index=Command::new(&exe).current_dir(dir).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["index-pack","--stdin","--strict"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
            index.stdin.take().unwrap().write_all(&out.stdout).unwrap();assert!(index.wait().unwrap().success());
            // HEAD is pinned to the old commit, not the candidate. The exact
            // candidate closure is already present in source native objects.
            git(&exe,dir,&["update-ref","refs/heads/main",&base.candidate_oid]);
            if format=="sha256"{git(&exe,dir,&["update-ref","refs/remotes/origin/main",&base.candidate_oid]);}
            git(&exe,dir,&["remote","add","origin",&format!("file://{}",receiver.display())]);
            let before=seal(dir);let remote_before=seal(&receiver);
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary open")};
            let Reply::LiveRemotePlan(p)=c.call(4,Action::LiveRemotePrepare(pb::LiveRemotePrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),previously_observed_oid:String::new()}))else{panic!("live preflight")};
            let Reply::LiveRemoteObservation(o)=c.call(5,Action::LiveRemoteRead(pb::LiveRemoteRead{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),challenge:p.challenge,explicitly_consented:true,previously_observed_oid:String::new(),workspace_id:p.workspace_id}))else{panic!("actual advanced tip")};
            let Reply::LiveFetchObservation(f)=c.call(6,Action::LiveFetchPreview(pb::LiveFetchPreview{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),workspace_id:o.workspace_id,challenge:o.fetch_challenge,explicitly_consented:true,reviewed_remote_oid:o.observed_main_oid,reviewed_local_oid:o.local_head_oid}))else{panic!("actual private fetch")};
            assert_eq!(f.local_oid,base.candidate_oid);assert_eq!(f.remote_oid,advanced);assert_eq!(f.ordinary_publication_challenge.len(),32);assert!(f.import_challenge.is_empty()&&f.publication_challenge.is_empty());
            let result=c.call(7,Action::OrdinaryTrackingPrepare(pb::OrdinaryTrackingPrepare{tree_id:repo.tree_id.clone(),workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),challenge:f.ordinary_publication_challenge,explicitly_review:true,explicitly_approve_vault:true}));
            let Reply::OrdinaryTrackingPublication(plan)=result else{panic!("different HEAD prepare: {result:?}")};
            assert!(plan.plan_ready&&plan.exact_old_ref_backed_up&&plan.source_head_oid==base.candidate_oid&&plan.candidate_oid==advanced);
            assert_eq!(plan.absence_backed_up,format=="sha1");assert_eq!(plan.fast_forward_verified,format=="sha256");
            assert_eq!(seal(dir),before);
            let q=pb::OrdinaryTrackingConfirm{tree_id:repo.tree_id.clone(),workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),plan_id:plan.plan_id.clone(),receipt_digest:plan.receipt_digest.clone(),challenge:plan.challenge,explicitly_confirmed:true};
            let result=c.call(8,Action::OrdinaryTrackingConfirm(q.clone()));let Reply::OrdinaryTrackingPublication(done)=result else{panic!("different HEAD confirm: {result:?}")};
            assert!(done.completed&&done.only_tracking_written_by_core&&done.source_config_head_verified&&done.receiver_unchanged&&done.source_head_oid==base.candidate_oid&&done.observed_tracking_oid==advanced);
            assert_eq!(fs::read_to_string(dir.join(".git/refs/remotes/origin/main")).unwrap().trim(),advanced);assert_eq!(seal(dir),before);assert_eq!(seal(&receiver),remote_before);
            assert!(!dir.join(".git/refs/remotes/origin/main.lock").exists());assert!(matches!(c.call(9,Action::OrdinaryTrackingConfirm(q)),Reply::Failure(_)));c.finish();
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("restart")};
            let check=pb::OrdinaryTrackingRecheck{tree_id:repo.tree_id,workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),plan_id:plan.plan_id};
            let Reply::OrdinaryTrackingPublication(v)=c.call(4,Action::OrdinaryTrackingRecheck(check.clone()))else{panic!("recheck")};assert!(v.completed&&v.task_id==done.task_id&&v.source_head_oid==base.candidate_oid);
            git(&exe,dir,&["update-ref","refs/heads/main",&advanced,&base.candidate_oid]);
            let Reply::OrdinaryTrackingPublication(v)=c.call(5,Action::OrdinaryTrackingRecheck(check))else{panic!("changed HEAD readback")};assert!(v.unknown&&!v.completed);assert_eq!(fs::read_to_string(dir.join(".git/refs/remotes/origin/main")).unwrap().trim(),advanced);c.finish();
        }
    }
    #[test]
    fn receipt_bound_actual_ls_remote_result_match_changed_absent_unknown_dual_format(){
        let exe=exe();if !pin_matches(&exe){return;}
        fn seal(root:&Path)->Vec<(PathBuf,Vec<u8>)>{
            fn walk(root:&Path,path:&Path,out:&mut Vec<(PathBuf,Vec<u8>)>){
                for e in fs::read_dir(path).unwrap(){let p=e.unwrap().path();if p.is_dir(){walk(root,&p,out);}else if p.is_file(){out.push((p.strip_prefix(root).unwrap().to_owned(),fs::read(p).unwrap()));}}
            }let mut out=vec![];walk(root,root,&mut out);out.sort_by(|a,b|a.0.cmp(&b.0));out
        }
        for format in ["sha1","sha256"]{
            let mut c=Client::new(&exe);let Reply::OwnedRemotePlan(base)=c.call(7,prepare(format))else{panic!("receiver")};let fixture=Fixture::new(&base);
            let q=pb::OwnedRemoteResultQuery{workspace_id:base.workspace_id.clone(),plan_id:base.plan_id.clone(),explicitly_read:true};
            assert!(matches!(c.call(7,Action::OwnedRemoteResultQuery(q.clone())),Reply::Failure(_))); // no durable sent task yet
            let Reply::OwnedRemoteStatus(sent)=c.call(7,Action::OwnedRemoteConfirm(confirm(&base)))else{panic!("transfer")};assert!(sent.completed);
            let receiver=fixture.receiver();let source=fixture.source();let src=seal(&source);let db=fs::read(fixture.0.join("tasks.sqlite")).unwrap();
            let check=|c:&mut Client,expected:pb::OwnedRemoteResultState,observed:&str|{
                let before=seal(&receiver);let result=c.call(8,Action::OwnedRemoteResultQuery(q.clone()));let Reply::OwnedRemoteResultObservation(v)=result else{panic!("actual ls-remote: {result:?}")};
                assert_eq!(v.state,expected as i32,"unexpected remote state {v:?}");assert_eq!(v.observed_oid,observed);assert_eq!(v.expected_oid,base.candidate_oid);
                assert_eq!(v.workspace_id,base.workspace_id);assert_eq!(v.plan_id,base.plan_id);assert_eq!((v.task_id,v.sequence),(sent.task_id,sent.sequence));assert_eq!(v.object_format,format);assert_eq!(v.target_ref,"refs/heads/main");
                assert!(v.queried_unix_ms>0&&!v.network_used&&!v.remote_write_performed&&!v.replay_performed);
                assert_eq!(v.native_read_verified,expected!=pb::OwnedRemoteResultState::Unknown);
                assert_eq!(seal(&receiver),before);assert_eq!(seal(&source),src);assert_eq!(fs::read(fixture.0.join("tasks.sqlite")).unwrap(),db);
            };
            let mut no=q.clone();no.explicitly_read=false;assert!(matches!(c.call(8,Action::OwnedRemoteResultQuery(no)),Reply::Failure(_)));
            let mut unrelated=q.clone();unrelated.plan_id=vec![42;32];assert!(matches!(c.call(8,Action::OwnedRemoteResultQuery(unrelated)),Reply::Failure(_)));
            check(&mut c,pb::OwnedRemoteResultState::Match,&base.candidate_oid);c.finish();
            let tree=String::from_utf8(git(&exe,&receiver,&["rev-parse",&format!("{}^{{tree}}",base.candidate_oid)])).unwrap().trim().to_owned();
            let advanced=String::from_utf8(git(&exe,&receiver,&["-c","user.name=Generated advance","-c","user.email=advance@example.invalid","commit-tree",&tree,"-p",&base.candidate_oid,"-m","advance"])).unwrap().trim().to_owned();
            git(&exe,&receiver,&["update-ref","refs/heads/main",&advanced,&base.candidate_oid]);
            let mut c=Client::new(&exe);check(&mut c,pb::OwnedRemoteResultState::Changed,&advanced);
            git(&exe,&receiver,&["update-ref","-d","refs/heads/main",&advanced]);check(&mut c,pb::OwnedRemoteResultState::Absent,"");
            // Genuine changed receiver trust conditions; no fabricated timeout,
            // a failed secure live observation is Unknown, never absent.
            let config=receiver.join("config");let mut raw=fs::read(&config).unwrap();raw.extend(b"\n[include]\n\tpath = /nonexistent-gitdock-generated-fixture\n");fs::write(&config,&raw).unwrap();
            check(&mut c,pb::OwnedRemoteResultState::Unknown,"");
            c.finish();
        }
    }
    #[test]
    fn receipt_bound_actual_nonff_divergence_and_private_policy_rejection_dual_format(){
        let exe=exe();if !pin_matches(&exe){return;}
        fn seal(root:&Path)->Vec<(PathBuf,Vec<u8>)>{
            fn walk(root:&Path,path:&Path,out:&mut Vec<(PathBuf,Vec<u8>)>){
                for e in fs::read_dir(path).unwrap(){let p=e.unwrap().path();if p.is_dir(){walk(root,&p,out);}else if p.is_file(){out.push((p.strip_prefix(root).unwrap().to_owned(),fs::read(p).unwrap()));}}
            }let mut out=vec![];walk(root,root,&mut out);out.sort_by(|a,b|a.0.cmp(&b.0));out
        }
        for format in ["sha1","sha256"]{
            let mut producer=Client::new(&exe);let Reply::OwnedRemotePlan(base)=producer.call(7,prepare(format))else{panic!("receiver")};let fixture=Fixture::new(&base);
            let Reply::OwnedRemoteStatus(sent)=producer.call(7,Action::OwnedRemoteConfirm(confirm(&base)))else{panic!("transfer")};assert!(sent.completed);producer.finish();
            let receiver=fixture.receiver();let source=fixture.source();let source_before=seal(&source);
            let tree=String::from_utf8(git(&exe,&receiver,&["rev-parse",&format!("{}^{{tree}}",base.candidate_oid)])).unwrap().trim().to_owned();
            let mut args=vec!["-c","user.name=Generated advance","-c","user.email=advance@example.invalid","commit-tree",&tree,"-m","advance"];
            if format=="sha1"{args.extend(["-p",&base.candidate_oid]);}
            let advanced=String::from_utf8(git(&exe,&receiver,&args)).unwrap().trim().to_owned();
            git(&exe,&receiver,&["update-ref","refs/heads/main",&advanced,&base.candidate_oid]);
            let before=seal(&receiver);let db=fs::read(fixture.0.join("tasks.sqlite")).unwrap();
            let mut c=Client::new(&exe);
            let q=pb::OwnedRemoteResultQuery{workspace_id:base.workspace_id.clone(),plan_id:base.plan_id.clone(),explicitly_read:true};
            let Reply::OwnedRemoteResultObservation(live)=c.call(8,Action::OwnedRemoteResultQuery(q))else{panic!("actual target")};
            assert_eq!(live.state,pb::OwnedRemoteResultState::Changed as i32);assert_eq!(live.observed_oid,advanced);
            let q=pb::OwnedProtectedReviewQuery{workspace_id:base.workspace_id.clone(),plan_id:base.plan_id.clone(),reviewed_remote_oid:live.observed_oid.clone(),explicitly_review_private_policy:true};
            let mut stale=q.clone();stale.reviewed_remote_oid=base.candidate_oid.clone();assert!(matches!(c.call(9,Action::OwnedProtectedReview(stale)),Reply::Failure(_)));
            let mut denied=q.clone();denied.explicitly_review_private_policy=false;assert!(matches!(c.call(9,Action::OwnedProtectedReview(denied)),Reply::Failure(_)));
            let result=c.call(9,Action::OwnedProtectedReview(q));let Reply::OwnedProtectedReviewObservation(v)=result else{panic!("actual protected review: {result:?}")};
            assert_eq!((v.task_id,v.sequence),(sent.task_id,sent.sequence));assert_eq!(v.expected_oid,base.candidate_oid);assert_eq!(v.observed_remote_oid,advanced);
            assert_eq!(v.remote_only_commits,1);assert_eq!(v.candidate_only_commits,if format=="sha1"{0}else{1});
            assert!(v.actual_non_fast_forward_verified&&v.generated_policy_rejected&&v.new_branch_absent_verified&&v.enrolled_source_unchanged&&v.enrolled_receiver_unchanged&&v.task_unchanged);
            assert!(!v.external_policy_verified&&!v.remote_write_performed&&!v.network_used);assert_eq!(v.sanitized_rejection,"non-fast-forward");assert_eq!(v.new_branch_preview,"refs/heads/gitdock-review");
            assert_eq!(seal(&source),source_before);assert_eq!(seal(&receiver),before);assert_eq!(fs::read(fixture.0.join("tasks.sqlite")).unwrap(),db);
            assert!(!receiver.join("refs/heads/gitdock-review").exists());c.finish();
        }
    }
    #[test]
    fn ordinary_association_readiness_private_native_binding_cancel_and_changed_dual_format(){
        let exe=exe();if !pin_matches(&exe){return;}
        fn seal(root:&Path)->Vec<(PathBuf,Vec<u8>)>{
            fn walk(root:&Path,p:&Path,out:&mut Vec<(PathBuf,Vec<u8>)>){for e in fs::read_dir(p).unwrap(){let p=e.unwrap().path();if p.is_dir(){walk(root,&p,out);}else if p.is_file(){out.push((p.strip_prefix(root).unwrap().to_owned(),fs::read(p).unwrap()));}}}let mut out=vec![];walk(root,root,&mut out);out.sort_by(|a,b|a.0.cmp(&b.0));out
        }
        for format in ["sha1","sha256"]{
            let mut producer=Client::new(&exe);let Reply::OwnedRemotePlan(base)=producer.call(7,prepare(format))else{panic!("receiver")};let fixture=Fixture::new(&base);
            assert!(matches!(producer.call(7,Action::OwnedRemoteConfirm(confirm(&base))),Reply::OwnedRemoteStatus(v) if v.completed));producer.finish();
            let receiver=fixture.receiver();let source=tempfile::tempdir().unwrap();let dir=source.path();
            git(&exe,dir,&["init","-q","-b","main",&format!("--object-format={format}")]);git(&exe,dir,&["config","core.logAllRefUpdates","false"]);
            let mut pack=Command::new(&exe).current_dir(&receiver).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["pack-objects","--stdout","--revs"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();pack.stdin.take().unwrap().write_all(format!("{}\n",base.candidate_oid).as_bytes()).unwrap();let out=pack.wait_with_output().unwrap();assert!(out.status.success());
            let mut index=Command::new(&exe).current_dir(dir).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["index-pack","--stdin","--strict"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();index.stdin.take().unwrap().write_all(&out.stdout).unwrap();assert!(index.wait().unwrap().success());
            git(&exe,dir,&["update-ref","refs/heads/main",&base.candidate_oid]);git(&exe,dir,&["reset","--hard","HEAD"]);git(&exe,dir,&["remote","add","origin",&format!("file://{}",receiver.display())]);git(&exe,dir,&["update-ref","refs/remotes/origin/main",&base.candidate_oid]);
            let before=seal(dir);let remote_before=seal(&receiver);
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary open")};
            let prepare=|c:&mut Client|{let result=c.call(4,Action::OrdinaryAssociationPrepare(pb::OrdinaryAssociationPrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into()}));let Reply::OrdinaryAssociationPlan(p)=result else{panic!("association preflight: {result:?}")};p};
            let read=|p:&pb::OrdinaryAssociationPlan,consent|pb::OrdinaryAssociationRead{tree_id:p.tree_id.clone(),remote_name:p.remote_name.clone(),receipt_id:p.receipt_id.clone(),explicitly_read_local_remote:consent};
            let p=prepare(&mut c);assert!(p.association_absent&&p.profile_verified&&p.receipt_id.len()==32);assert_eq!(p.tracking_oid,base.candidate_oid);assert_eq!(p.local_oid,base.candidate_oid);
            let q=read(&p,true);let result=c.call(5,Action::OrdinaryAssociationRead(q.clone()));let Reply::OrdinaryAssociationObservation(v)=result else{panic!("actual private candidate: {result:?}")};
            use pb::OrdinaryAssociationResultState as State;
            assert_eq!(v.state,State::Match as i32);assert!(v.native_candidate_verified&&v.native_remote_verified&&v.exact_old_config_unchanged&&v.receipt_consumed);assert!(!v.setting_available&&!v.source_write_performed&&!v.network_used);assert_eq!(v.actual_remote_oid,base.candidate_oid);
            assert_eq!(seal(dir),before);assert_eq!(seal(&receiver),remote_before);assert!(matches!(c.call(6,Action::OrdinaryAssociationRead(q)),Reply::Failure(_)));
            let p=prepare(&mut c);assert!(matches!(c.call(5,Action::OrdinaryAssociationRead(read(&p,false))),Reply::Failure(_)));assert!(matches!(c.call(6,Action::OrdinaryAssociationRead(read(&p,true))),Reply::Failure(_)));
            let p=prepare(&mut c);let plan_request=c.1;assert!(matches!(c.call(5,Action::Cancel(pb::Cancel{target_request_id:plan_request})),Reply::Cancel(v) if v.target_request_id==plan_request&&v.accepted));assert!(matches!(c.call(6,Action::OrdinaryAssociationRead(read(&p,true))),Reply::Failure(_)));

            let p=prepare(&mut c);assert!(matches!(c.call(5,Action::RemoteConfig(pb::RemoteConfigQuery{tree_id:repo.tree_id.clone(),first_commit:None})),Reply::RemoteConfig(_)));assert!(matches!(c.call(6,Action::OrdinaryAssociationRead(read(&p,true))),Reply::Failure(_)));
            let p=prepare(&mut c);let old_conf=fs::read(dir.join(".git/config")).unwrap();git(&exe,dir,&["config","branch.main.remote","origin"]);let changed_source=seal(dir);
            assert!(matches!(c.call(5,Action::OrdinaryAssociationRead(read(&p,true))),Reply::Failure(f) if f.code==pb::ErrorCode::StaleContext as i32));assert_eq!(seal(dir),changed_source);let p=prepare(&mut c);assert!(!p.association_absent&&p.receipt_id.is_empty());fs::write(dir.join(".git/config"),old_conf).unwrap();
            let p=prepare(&mut c);
            let tree=String::from_utf8(git(&exe,&receiver,&["rev-parse",&format!("{}^{{tree}}",base.candidate_oid)])).unwrap().trim().to_owned();let advanced=String::from_utf8(git(&exe,&receiver,&["-c","user.name=External fixture","-c","user.email=external@example.invalid","commit-tree",&tree,"-p",&base.candidate_oid,"-m","external advance"])).unwrap().trim().to_owned();
            git(&exe,&receiver,&["update-ref","refs/heads/main",&advanced,&base.candidate_oid]);let receiver_changed=seal(&receiver);let before=seal(dir);
            let Reply::OrdinaryAssociationObservation(v)=c.call(5,Action::OrdinaryAssociationRead(read(&p,true)))else{panic!("actual receiver changed")};assert_eq!(v.state,State::Diverged as i32);assert_eq!(v.actual_remote_oid,advanced);assert!(!v.native_candidate_verified&&!v.setting_available&&v.native_remote_verified);
            assert_eq!(seal(dir),before);assert_eq!(seal(&receiver),receiver_changed);
            git(&exe,&receiver,&["update-ref","-d","refs/heads/main",&advanced]);let p=prepare(&mut c);let Reply::OrdinaryAssociationObservation(v)=c.call(5,Action::OrdinaryAssociationRead(read(&p,true)))else{panic!("actual absent remote")};assert_eq!(v.state,State::RemoteAbsent as i32);assert!(v.native_remote_verified&&!v.native_candidate_verified&&!v.setting_available);assert_eq!(seal(dir),before);
            git(&exe,dir,&["config","remote.origin.url","https://unverified.invalid/never-query"]);assert!(matches!(c.call(6,Action::OrdinaryAssociationPrepare(pb::OrdinaryAssociationPrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into()})),Reply::Failure(_)));c.finish();
        }
    }
    #[test]
    fn ordinary_upstream_actual_binding_sync_local_edit_stale_and_changed_dual_format(){
        let exe=exe();if !pin_matches(&exe){return;}
        fn seal(root:&Path)->Vec<(PathBuf,Vec<u8>)>{
            fn walk(root:&Path,path:&Path,out:&mut Vec<(PathBuf,Vec<u8>)>){
                for e in fs::read_dir(path).unwrap(){let p=e.unwrap().path();if p.is_dir(){walk(root,&p,out);}else if p.is_file(){out.push((p.strip_prefix(root).unwrap().to_owned(),fs::read(p).unwrap()));}}
            }let mut out=vec![];walk(root,root,&mut out);out.sort_by(|a,b|a.0.cmp(&b.0));out
        }
        for format in ["sha1","sha256"]{
            let mut producer=Client::new(&exe);let Reply::OwnedRemotePlan(base)=producer.call(7,prepare(format))else{panic!("receiver")};let fixture=Fixture::new(&base);
            assert!(matches!(producer.call(7,Action::OwnedRemoteConfirm(confirm(&base))),Reply::OwnedRemoteStatus(v) if v.completed));producer.finish();
            let receiver=fixture.receiver();let source=tempfile::tempdir().unwrap();let dir=source.path();
            // Ordinary user-selected source, standard reflogs, no enrollment.
            git(&exe,dir,&["init","-q","-b","main",&format!("--object-format={format}")]);
            git(&exe,dir,&["config","core.autocrlf","false"]);
            let mut pack=Command::new(&exe).current_dir(&receiver).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["pack-objects","--stdout","--revs"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
            pack.stdin.take().unwrap().write_all(format!("{}\n",base.candidate_oid).as_bytes()).unwrap();let out=pack.wait_with_output().unwrap();assert!(out.status.success());
            let mut index=Command::new(&exe).current_dir(dir).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["index-pack","--stdin","--strict"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
            index.stdin.take().unwrap().write_all(&out.stdout).unwrap();assert!(index.wait().unwrap().success());
            git(&exe,dir,&["update-ref","refs/heads/main",&base.candidate_oid]);
            git(&exe,dir,&["reset","--hard","HEAD"]);
            git(&exe,dir,&["remote","add","origin",&format!("file://{}",receiver.display())]);
            git(&exe,dir,&["update-ref","refs/remotes/origin/main",&base.candidate_oid]);
            git(&exe,dir,&["config","branch.main.remote","origin"]);git(&exe,dir,&["config","branch.main.merge","refs/heads/main"]);
            fs::write(dir.join("draft.txt"),b"ordinary local un-staged edit\n").unwrap();
            let mut c=Client::new(&exe);let Reply::Repository(mut repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("open ordinary")};
            let prepare=|c:&mut Client,repo:&pb::Repository|{
                let r=c.call(4,Action::OrdinaryUpstreamPrepare(pb::OrdinaryUpstreamPrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into()}));
                let Reply::OrdinaryUpstreamPlan(p)=r else{panic!("upstream prepare: {r:?}")};p
            };
            let read=|p:&pb::OrdinaryUpstreamPlan,keys:Vec<Vec<u8>>|pb::OrdinaryUpstreamRead{tree_id:p.tree_id.clone(),remote_name:p.remote_name.clone(),receipt_id:p.receipt_id.clone(),explicitly_read_local_remote:true,explicitly_read_selected_edits:!keys.is_empty(),edit_path_keys:keys};
            let before=seal(dir);let remote_before=seal(&receiver);
            let p=prepare(&mut c,&repo);
            assert_eq!(p.binding,pb::OrdinaryUpstreamBindingState::Ready as i32);assert_eq!(p.local_branch,"refs/heads/main");assert_eq!(p.tracking_ref,"refs/remotes/origin/main");assert_eq!(p.local_head_oid,base.candidate_oid);assert_eq!(p.tracking_oid,base.candidate_oid);
            assert_eq!(p.receipt_id.len(),32);assert!(p.edits_available);
            let key=p.edit_candidates.iter().find(|k|k.path_key==b"draft.txt").expect("actual tracked edit candidate").path_key.clone();
            let q=read(&p,vec![key]);let result=c.call(5,Action::OrdinaryUpstreamRead(q.clone()));
            let Reply::OrdinaryUpstreamObservation(v)=result else{panic!("actual upstream: {result:?}")};
            assert_eq!(v.state,pb::OrdinaryUpstreamResultState::Synced as i32);assert!(v.native_remote_verified&&v.local_graph_verified&&v.staged_count_known&&v.source_config_head_tracking_verified&&v.native_upstream_binding_verified&&v.receipt_consumed);
            assert_eq!((v.ahead,v.behind,v.staged_count),(0,0,0));assert_eq!(v.actual_remote_oid,base.candidate_oid);assert!(v.queried_unix_ms>0&&!v.network_used&&!v.source_write_performed);
            assert_eq!(v.selected_edits.len(),1);assert_eq!(v.selected_edits[0].raw_evidence,pb::OrdinaryRawEvidence::Different as i32);
            assert_eq!(seal(dir),before);assert_eq!(seal(&receiver),remote_before);assert!(matches!(c.call(6,Action::OrdinaryUpstreamRead(q)),Reply::Failure(_)));
            // Target selection and configuration are one-shot and cannot
            // accidentally reuse prior success after a different selection.
            let p=prepare(&mut c,&repo);let mut wrong=read(&p,vec![]);wrong.remote_name="other".into();
            assert!(matches!(c.call(5,Action::OrdinaryUpstreamRead(wrong)),Reply::Failure(_)));
            assert!(matches!(c.call(5,Action::OrdinaryUpstreamRead(read(&p,vec![]))),Reply::Failure(_)));
            let p=prepare(&mut c,&repo);let mut denied=read(&p,vec![]);denied.explicitly_read_local_remote=false;assert!(matches!(c.call(5,Action::OrdinaryUpstreamRead(denied)),Reply::Failure(_)));
            let p=prepare(&mut c,&repo);let plan_request=c.1;assert!(matches!(c.call(5,Action::Cancel(pb::Cancel{target_request_id:plan_request})),Reply::Cancel(v) if v.target_request_id==plan_request&&v.accepted));assert!(matches!(c.call(6,Action::OrdinaryUpstreamRead(read(&p,vec![]))),Reply::Failure(_)));

            let p=prepare(&mut c,&repo);assert!(matches!(c.call(5,Action::RemoteConfig(pb::RemoteConfigQuery{tree_id:repo.tree_id.clone(),first_commit:None})),Reply::RemoteConfig(_)));
            assert!(matches!(c.call(5,Action::OrdinaryUpstreamRead(read(&p,vec![]))),Reply::Failure(_)));
            // In-flight selection change: explicit cancellation must retire
            // the running read and its one-shot authority, not return a stale
            // synchronized observation to the next selection.
            let p=prepare(&mut c,&repo);let request=read(&p,vec![]);
            let operation_id=c.send(5,Action::OrdinaryUpstreamRead(request.clone()));
            let cancel_id=c.send(6,Action::Cancel(pb::Cancel{target_request_id:operation_id}));
            let(mut accepted,mut canceled)=(false,false);
            for _ in 0..2{
                let out=c.0.stdout.as_mut().unwrap();let mut len=[0;4];out.read_exact(&mut len).unwrap();let n=u32::from_be_bytes(len) as usize;
                assert!((1..=1024*1024).contains(&n));let mut bytes=vec![0;n];out.read_exact(&mut bytes).unwrap();let response=Response::decode(bytes.as_slice()).unwrap();
                if response.request_id==cancel_id{accepted=matches!(response.result,Some(Reply::Cancel(v)) if v.target_request_id==operation_id&&v.accepted);}
                else if response.request_id==operation_id{canceled=matches!(response.result,Some(Reply::Failure(v)) if v.code==pb::ErrorCode::Canceled as i32);}
                else{panic!("unrelated response");}
            }
            assert!(accepted&&canceled);assert!(matches!(c.call(6,Action::OrdinaryUpstreamRead(request)),Reply::Failure(_)));
            assert_eq!(seal(dir),before);assert_eq!(seal(&receiver),remote_before);
            let p=prepare(&mut c,&repo);git(&exe,dir,&["config","--unset","branch.main.remote"]);
            assert!(matches!(c.call(5,Action::OrdinaryUpstreamRead(read(&p,vec![]))),Reply::Failure(_)));
            let p=prepare(&mut c,&repo);assert_eq!(p.binding,pb::OrdinaryUpstreamBindingState::AssociationMissing as i32);assert!(p.receipt_id.is_empty());
            git(&exe,dir,&["config","branch.main.remote","origin"]);
            let p=prepare(&mut c,&repo);git(&exe,dir,&["update-ref","-d","refs/remotes/origin/main",&base.candidate_oid]);
            assert!(matches!(c.call(5,Action::OrdinaryUpstreamRead(read(&p,vec![]))),Reply::Failure(_)));
            let p=prepare(&mut c,&repo);assert_eq!(p.binding,pb::OrdinaryUpstreamBindingState::TrackingUnavailable as i32);assert!(p.receipt_id.is_empty());
            git(&exe,dir,&["update-ref","refs/remotes/origin/main",&base.candidate_oid]);
            let p=prepare(&mut c,&repo);
            let tree=String::from_utf8(git(&exe,&receiver,&["rev-parse",&format!("{}^{{tree}}",base.candidate_oid)])).unwrap().trim().to_owned();
            let advanced=String::from_utf8(git(&exe,&receiver,&["-c","user.name=Generated advance","-c","user.email=advance@example.invalid","commit-tree",&tree,"-p",&base.candidate_oid,"-m","advance"])).unwrap().trim().to_owned();
            git(&exe,&receiver,&["update-ref","refs/heads/main",&advanced,&base.candidate_oid]);
            let local_before=seal(dir);let remote_before=seal(&receiver);
            let result=c.call(5,Action::OrdinaryUpstreamRead(read(&p,vec![])));
            let Reply::OrdinaryUpstreamObservation(v)=result else{panic!("actual changed upstream: {result:?}")};
            assert_eq!(v.state,pb::OrdinaryUpstreamResultState::TargetChanged as i32);assert_eq!(v.actual_remote_oid,advanced);assert_eq!(v.tracking_oid,base.candidate_oid);
            assert_eq!((v.ahead,v.behind),(0,0));assert!(v.native_remote_verified&&v.local_graph_verified);
            assert_eq!(seal(dir),local_before);assert_eq!(seal(&receiver),remote_before);
            git(&exe,&receiver,&["update-ref","-d","refs/heads/main",&advanced]);
            let p=prepare(&mut c,&repo);let Reply::OrdinaryUpstreamObservation(v)=c.call(5,Action::OrdinaryUpstreamRead(read(&p,vec![])))else{panic!("actual absent")};
            assert_eq!(v.state,pb::OrdinaryUpstreamResultState::TargetAbsent as i32);assert!(v.native_remote_verified&&v.actual_remote_oid.is_empty());
            git(&exe,&receiver,&["update-ref","refs/heads/main",&base.candidate_oid]);
            // Genuine local commit ahead, stable matching remote/tracking tip.
            git(&exe,dir,&["add","draft.txt"]);git(&exe,dir,&["-c","user.name=Local","-c","user.email=local@example.invalid","commit","-qm","local edit"]);
            let Reply::Repository(reopened)=c.call(6,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("reopen ordinary")};repo=reopened;
            let p=prepare(&mut c,&repo);let Reply::OrdinaryUpstreamObservation(v)=c.call(7,Action::OrdinaryUpstreamRead(read(&p,vec![])))else{panic!("actual unsynced")};
            assert_eq!(v.state,pb::OrdinaryUpstreamResultState::Unsynced as i32);assert_eq!((v.ahead,v.behind),(1,0));assert_ne!(v.local_head_oid,v.actual_remote_oid);
            git(&exe,dir,&["config","remote.origin.url","https://unverified.invalid/fake"]);
            let p=prepare(&mut c,&repo);assert_eq!(p.binding,pb::OrdinaryUpstreamBindingState::TargetUnsupported as i32);assert!(p.receipt_id.is_empty());
            c.finish();
        }
    }
    fn import_fixture_source(exe:&Path,dir:&Path,format:&str,fixture:&Fixture,base:&pb::OwnedRemotePlan,existing:bool)->(String,String){
        git(exe,dir,&["init","-q","-b","main",&format!("--object-format={format}")]);git(exe,dir,&["config","core.logAllRefUpdates","false"]);
        let candidate=if existing{
            let mut p=Command::new(exe).current_dir(fixture.receiver()).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["pack-objects","--stdout","--revs"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();p.stdin.take().unwrap().write_all(format!("{}\n",base.candidate_oid).as_bytes()).unwrap();let out=p.wait_with_output().unwrap();assert!(out.status.success());
            let mut p=Command::new(exe).current_dir(dir).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["index-pack","--stdin","--strict"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();p.stdin.take().unwrap().write_all(&out.stdout).unwrap();assert!(p.wait().unwrap().success());
            git(exe,dir,&["update-ref","refs/heads/main",&base.candidate_oid]);git(exe,dir,&["update-ref","refs/remotes/origin/main",&base.candidate_oid]);
            let tree=String::from_utf8(git(exe,&fixture.receiver(),&["rev-parse",&format!("{}^{{tree}}",base.candidate_oid)])).unwrap().trim().to_owned();
            let advanced=String::from_utf8(git(exe,&fixture.receiver(),&["-c","user.name=Generated advance","-c","user.email=advance@example.invalid","commit-tree",&tree,"-p",&base.candidate_oid,"-m","advance"])).unwrap().trim().to_owned();
            git(exe,&fixture.receiver(),&["update-ref","refs/heads/main",&advanced,&base.candidate_oid]);advanced
        }else{
            fs::write(dir.join("local.txt"),b"local remains different").unwrap();git(exe,dir,&["add","local.txt"]);git(exe,dir,&["-c","user.name=Local","-c","user.email=local@example.invalid","commit","-qm","local"]);base.candidate_oid.clone()
        };
        git(exe,dir,&["remote","add","origin",&format!("file://{}",fixture.receiver().display())]);
        let head=String::from_utf8(git(exe,dir,&["rev-parse","HEAD"])).unwrap().trim().to_owned();(head,candidate)
    }
    fn import_plan(c:&mut Client,repo:&pb::Repository,expected:&str,workspace:&str)->pb::ControlledImportPublication{
        let Reply::LiveRemotePlan(p)=c.call(4,Action::LiveRemotePrepare(pb::LiveRemotePrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),previously_observed_oid:String::new()}))else{panic!("live preflight")};
        let Reply::LiveRemoteObservation(o)=c.call(5,Action::LiveRemoteRead(pb::LiveRemoteRead{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),challenge:p.challenge,explicitly_consented:true,previously_observed_oid:String::new(),workspace_id:p.workspace_id}))else{panic!("native advertisement")};assert_eq!(o.observed_main_oid,expected);
        let Reply::LiveFetchObservation(f)=c.call(6,Action::LiveFetchPreview(pb::LiveFetchPreview{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),workspace_id:o.workspace_id,challenge:o.fetch_challenge,explicitly_consented:true,reviewed_remote_oid:o.observed_main_oid,reviewed_local_oid:o.local_head_oid}))else{panic!("private transfer")};
        assert_eq!(f.import_challenge.len(),32);assert!(f.publication_challenge.is_empty()&&f.ordinary_publication_challenge.is_empty());
        let result=c.call(7,Action::ControlledImportPrepare(pb::ControlledImportPrepare{tree_id:repo.tree_id.clone(),workspace_id:workspace.into(),remote_name:"origin".into(),challenge:f.import_challenge,explicitly_review:true,explicitly_approve_vault:true}));
        let Reply::ControlledImportPublication(plan)=result else{panic!("durable import plan: {result:?}")};
        assert!(plan.plan_ready&&plan.exact_backup_and_material&&plan.pack_bytes>0&&plan.index_bytes>0&&plan.challenge.len()==32);plan
    }
    fn import_confirmation(repo:&pb::Repository,plan:&pb::ControlledImportPublication)->pb::ControlledImportConfirm{
        pb::ControlledImportConfirm{tree_id:repo.tree_id.clone(),workspace_id:plan.workspace_id.clone(),remote_name:plan.remote_name.clone(),plan_id:plan.plan_id.clone(),receipt_digest:plan.receipt_digest.clone(),challenge:plan.challenge.clone(),explicitly_confirmed:true}
    }
    #[test]
    fn controlled_missing_object_import_actual_pair_then_native_tracking_cas_in_both_formats(){
        let exe=exe();if !pin_matches(&exe){return;}
        fn seal(root:&Path,excluded:&[PathBuf])->Vec<(PathBuf,Vec<u8>)>{
            fn walk(root:&Path,path:&Path,excluded:&[PathBuf],out:&mut Vec<(PathBuf,Vec<u8>)>){
                for e in fs::read_dir(path).unwrap(){let p=e.unwrap().path();if p.is_dir(){walk(root,&p,excluded,out);}else if p.is_file(){let rel=p.strip_prefix(root).unwrap().to_owned();if !excluded.contains(&rel){out.push((rel,fs::read(p).unwrap()));}}}
            }let mut out=vec![];walk(root,root,excluded,&mut out);out.sort_by(|a,b|a.0.cmp(&b.0));out
        }
        for format in ["sha1","sha256"]{
            let mut producer=Client::new(&exe);let Reply::OwnedRemotePlan(base)=producer.call(7,prepare(format))else{panic!("receiver plan")};let fixture=Fixture::new(&base);
            assert!(matches!(producer.call(7,Action::OwnedRemoteConfirm(confirm(&base))),Reply::OwnedRemoteStatus(v) if v.completed));producer.finish();
            let source=tempfile::tempdir().unwrap();let existing=format=="sha256";let (head,candidate)=import_fixture_source(&exe,source.path(),format,&fixture,&base,existing);
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:source.path().to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary open")};
            let before=seal(source.path(),&[PathBuf::from(".git/refs/remotes/origin/main")]);let remote_before=seal(&fixture.receiver(),&[]);
            let plan=import_plan(&mut c,&repo,&candidate,&base.workspace_id);
            assert_eq!(plan.source_head_oid,head);assert_eq!(plan.candidate_oid,candidate);assert_eq!(plan.fast_forward_verified,existing);
            if existing{assert_eq!(plan.expected_old_oid,base.candidate_oid);}else{assert!(plan.expected_old_oid.is_empty());}
            let pack=PathBuf::from(".git/objects/pack").join(&plan.pack_filename);let index=PathBuf::from(".git/objects/pack").join(&plan.index_filename);
            assert!(!source.path().join(&pack).exists()&&!source.path().join(&index).exists());
            let q=import_confirmation(&repo,&plan);let result=c.call(8,Action::ControlledImportConfirm(q.clone()));
            let Reply::ControlledImportPublication(done)=result else{panic!("import confirm: {result:?}")};
            assert!(done.completed&&done.pack_present_verified&&done.index_present_verified&&done.source_object_closure_verified&&done.source_config_head_verified&&done.receiver_unchanged&&!done.unknown);
            assert_eq!(done.observed_tracking_oid,candidate);assert_eq!(fs::metadata(source.path().join(&pack)).unwrap().len(),plan.pack_bytes);assert_eq!(fs::metadata(source.path().join(&index)).unwrap().len(),plan.index_bytes);
            assert_eq!(fs::read_to_string(source.path().join(".git/refs/remotes/origin/main")).unwrap().trim(),candidate);
            assert_eq!(String::from_utf8(git(&exe,source.path(),&["rev-parse","HEAD"])).unwrap().trim(),head);
            assert_eq!(seal(source.path(),&[pack,index,PathBuf::from(".git/refs/remotes/origin/main")]),before);assert_eq!(seal(&fixture.receiver(),&[]),remote_before);
            assert!(matches!(c.call(9,Action::ControlledImportConfirm(q)),Reply::Failure(_)));c.finish();
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:source.path().to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("restart")};
            let Reply::ControlledImportPublication(v)=c.call(4,Action::ControlledImportRecheck(pb::ControlledImportRecheck{tree_id:repo.tree_id,workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),plan_id:plan.plan_id}))else{panic!("readback")};
            assert!(v.completed&&v.task_id==done.task_id&&v.source_object_closure_verified);c.finish();
        }
    }
    // FLOW-04: one normal selected ordinary source, one product-enrolled local
    // receiver, one external fixture actor. No production push is authorized.
    #[test]
    fn flow04_divergence_old_confirmation_refuses_and_fresh_comparison_dual_format(){
        let exe=exe();if !pin_matches(&exe){return;}
        fn seal(root:&Path,excluded:&[PathBuf])->Vec<(PathBuf,Vec<u8>)>{
            fn walk(root:&Path,p:&Path,excluded:&[PathBuf],out:&mut Vec<(PathBuf,Vec<u8>)>){
                for e in fs::read_dir(p).unwrap(){let p=e.unwrap().path();let rel=p.strip_prefix(root).unwrap().to_owned();if excluded.contains(&rel){continue;}let m=fs::symlink_metadata(&p).unwrap();assert!(!m.file_type().is_symlink());if m.is_dir(){walk(root,&p,excluded,out);}else if m.is_file(){out.push((rel,fs::read(&p).unwrap()));}else{panic!("unexpected fixture entry");}}
            }let mut result=vec![];walk(root,root,excluded,&mut result);result.sort_by(|a,b|a.0.cmp(&b.0));result
        }
        fn oid(raw:Vec<u8>)->String{String::from_utf8(raw).unwrap().trim().to_owned()}
        for format in ["sha1","sha256"]{
            let mut producer=Client::new(&exe);let Reply::OwnedRemotePlan(base)=producer.call(7,prepare(format))else{panic!("receiver plan")};let fixture=Fixture::new(&base);
            assert!(matches!(producer.call(7,Action::OwnedRemoteConfirm(confirm(&base))),Reply::OwnedRemoteStatus(v) if v.completed));producer.finish();
            let source=tempfile::tempdir().unwrap();let dir=source.path();let receiver=fixture.receiver();
            let (common,reviewed)=import_fixture_source(&exe,dir,format,&fixture,&base,true);assert_eq!(common,base.candidate_oid);
            // Distinct changes and actual diverged commits on opposite sides.
            // Checkout only in this generated fixture; never on an existing user repository.
            git(&exe,dir,&["reset","--hard",&common]);fs::write(dir.join("local-only.txt"),b"local-only commit\n").unwrap();git(&exe,dir,&["add","local-only.txt"]);git(&exe,dir,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit","-qm","local change"]);
            let local=oid(git(&exe,dir,&["rev-parse","HEAD"]));assert_ne!(local,reviewed);
            git(&exe,dir,&["config","branch.main.remote","origin"]);git(&exe,dir,&["config","branch.main.merge","refs/heads/main"]);
            let source_before=seal(dir,&[]);let receiver_before=seal(&receiver,&[]);
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary source")};
            let review=|tree:&str,old:&str|Action::RemoteReview(pb::RemoteReviewQuery{tree_id:tree.into(),remote_name:"origin".into(),previously_observed_oid:old.into()});
            let Reply::RemoteReview(initial)=c.call(3,review(&repo.tree_id,""))else{panic!("local remote review")};
            assert!(initial.refs_known&&initial.graph_known&&initial.ahead==1&&initial.behind==0);assert_eq!(initial.observed_upstream_oid,common);assert_eq!(initial.head_oid,local);
            let old=import_plan(&mut c,&repo,&reviewed,&base.workspace_id);assert_eq!(old.source_head_oid,local);assert_eq!(old.expected_old_oid,common);assert_eq!(old.candidate_oid,reviewed);assert!(old.fast_forward_verified);
            let confirmation=import_confirmation(&repo,&old);assert_eq!(seal(dir,&[]),source_before);assert_eq!(seal(&receiver,&[]),receiver_before);
            // External fixture actor advances the receiver after the exact
            // reviewed plan was issued. This commit has real existing ancestry.
            let tree=oid(git(&exe,&receiver,&["rev-parse",&format!("{reviewed}^{{tree}}") ]));
            let updated=oid(git(&exe,&receiver,&["-c","user.name=External fixture actor","-c","user.email=actor@example.invalid","commit-tree",&tree,"-p",&reviewed,"-m","external advance"]));
            git(&exe,&receiver,&["update-ref","refs/heads/main",&updated,&reviewed]);assert_ne!(updated,reviewed);let receiver_updated=seal(&receiver,&[]);assert_ne!(receiver_before,receiver_updated);
            let answer=c.call(8,Action::ControlledImportConfirm(confirmation.clone()));
            assert!(matches!(&answer,Reply::Failure(f) if f.code==pb::ErrorCode::StaleContext as i32),"old exact confirm: {answer:?}");
            assert_eq!(seal(dir,&[]),source_before);assert_eq!(seal(&receiver,&[]),receiver_updated);
            assert!(matches!(c.call(9,Action::ControlledImportConfirm(confirmation.clone())),Reply::Failure(_)));
            let Reply::LiveRemotePlan(p)=c.call(10,Action::LiveRemotePrepare(pb::LiveRemotePrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),previously_observed_oid:reviewed.clone()}))else{panic!("renewed live review")};
            let Reply::LiveRemoteObservation(observed)=c.call(11,Action::LiveRemoteRead(pb::LiveRemoteRead{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),challenge:p.challenge,explicitly_consented:true,previously_observed_oid:reviewed.clone(),workspace_id:p.workspace_id}))else{panic!("renewed actual native advertisement")};
            assert!(observed.snapshot_changed&&!observed.network_used);assert_eq!(observed.observed_main_oid,updated);assert_eq!(observed.local_head_oid,local);
            let Reply::LiveFetchObservation(f)=c.call(12,Action::LiveFetchPreview(pb::LiveFetchPreview{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),workspace_id:observed.workspace_id,challenge:observed.fetch_challenge,explicitly_consented:true,reviewed_remote_oid:observed.observed_main_oid,reviewed_local_oid:observed.local_head_oid}))else{panic!("renewed private actual fetch")};
            assert!(f.private_receiver_verified&&!f.network_used&&f.import_challenge.len()==32);assert_eq!(f.remote_oid,updated);assert_eq!(f.local_oid,local);
            let result=c.call(13,Action::ControlledImportPrepare(pb::ControlledImportPrepare{tree_id:repo.tree_id.clone(),workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),challenge:f.import_challenge,explicitly_review:true,explicitly_approve_vault:true}));
            let Reply::ControlledImportPublication(fresh)=result else{panic!("renewed durable import plan: {result:?}")};
            assert!(fresh.plan_ready&&fresh.exact_backup_and_material&&fresh.fast_forward_verified);assert_ne!(fresh.plan_id,old.plan_id);assert_ne!(fresh.challenge,old.challenge);assert_eq!(fresh.expected_old_oid,common);assert_eq!(fresh.source_head_oid,local);
            assert!(!dir.join(".git/objects/pack").join(&fresh.pack_filename).exists());assert!(!dir.join(".git/objects/pack").join(&fresh.index_filename).exists());
            assert_eq!(seal(dir,&[]),source_before);assert_eq!(seal(&receiver,&[]),receiver_updated);
            let result=c.call(14,Action::ControlledImportConfirm(import_confirmation(&repo,&fresh)));let Reply::ControlledImportPublication(done)=result else{panic!("fresh confirmation: {result:?}")};
            assert!(done.completed&&done.source_object_closure_verified&&done.receiver_unchanged&&!done.unknown);assert_eq!(done.observed_tracking_oid,updated);
            let permitted=[PathBuf::from(".git/objects/pack").join(&fresh.pack_filename),PathBuf::from(".git/objects/pack").join(&fresh.index_filename),PathBuf::from(".git/refs/remotes/origin/main")];
            let old_source_without_tracking=source_before.iter().filter(|(p,_)|!permitted.contains(p)).cloned().collect::<Vec<_>>();
            assert_eq!(seal(dir,&permitted),old_source_without_tracking);assert_eq!(seal(&receiver,&[]),receiver_updated);
            assert_eq!(oid(git(&exe,dir,&["rev-parse","HEAD"])),local);assert_eq!(oid(git(&exe,dir,&["rev-parse","refs/remotes/origin/main"])),updated);assert_eq!(oid(git(&exe,&receiver,&["rev-parse","refs/heads/main"])),updated);
            c.finish();let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("reopen actual source")};
            let comparison_before=seal(dir,&[]);
            let Reply::RemoteReview(r)=c.call(4,review(&repo.tree_id,&common))else{panic!("fresh remote review")};assert!(r.snapshot_changed&&r.graph_known&&r.ahead==1&&r.behind==2);assert_eq!(r.merge_base_oid,common);assert_eq!(r.observed_upstream_oid,updated);
            let range=|start:&str,end:&str|Action::RevisionRange(pb::RevisionRangeQuery{tree_id:repo.tree_id.clone(),start:start.into(),end:end.into(),limit:10,..Default::default()});
            let Reply::RevisionRange(left)=c.call(5,range(&updated,&local))else{panic!("local-exclusive range")};assert_eq!(left.status,"ok");assert!(!left.more);assert_eq!(left.rows.iter().map(|v|v.oid.as_str()).collect::<Vec<_>>(),vec![local.as_str()]);
            let Reply::RevisionRange(right)=c.call(6,range(&local,&updated))else{panic!("remote-exclusive range")};assert_eq!(right.status,"ok");assert!(!right.more);assert_eq!(right.rows.iter().map(|v|v.oid.as_str()).collect::<Vec<_>>(),vec![updated.as_str(),reviewed.as_str()]);
            // No local branch is invented for the remote-only commit to make
            // an integration preview pass. The existing strategy gate accepts
            // local branch tips only, so explicit refusal is the honest boundary.
            let result=c.call(7,Action::MergeStrategy(pb::MergeStrategyQuery{tree_id:repo.tree_id.clone(),target_oid:local.clone(),source_oids:vec![updated.clone()],mode:pb::MergeStrategyMode::MergeStrategyOrt as i32,subtree_prefix:String::new()}));
            assert!(matches!(result,Reply::Failure(f) if f.code==pb::ErrorCode::InvalidRequest as i32));
            assert_eq!(seal(dir,&[]),comparison_before);assert_eq!(seal(&receiver,&[]),receiver_updated);c.finish();
        }
    }
    #[test]
    fn controlled_import_interruption_after_first_pack_link_stays_unknown_without_replay(){
        let exe=exe();if !pin_matches(&exe){return;}
        let mut producer=Client::new(&exe);let Reply::OwnedRemotePlan(base)=producer.call(7,prepare("sha1"))else{panic!("receiver")};let fixture=Fixture::new(&base);
        assert!(matches!(producer.call(7,Action::OwnedRemoteConfirm(confirm(&base))),Reply::OwnedRemoteStatus(v) if v.completed));producer.finish();
        let source=tempfile::tempdir().unwrap();let (_,candidate)=import_fixture_source(&exe,source.path(),"sha1",&fixture,&base,false);
        let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:source.path().to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary")};
        let plan=import_plan(&mut c,&repo,&candidate,&base.workspace_id);let pack=source.path().join(".git/objects/pack").join(&plan.pack_filename);let index=source.path().join(".git/objects/pack").join(&plan.index_filename);
        let q=import_confirmation(&repo,&plan);c.send(8,Action::ControlledImportConfirm(q.clone()));
        let until=Instant::now()+Duration::from_secs(120);
        while !pack.exists(){assert!(Instant::now()<until,"first durable pack link not observed");std::thread::sleep(Duration::from_millis(5));}
        // Fixed pack-then-index boundary includes independent receiver ref
        // verification. Kill the actual normal core as soon as pack appears.
        c.lose();assert!(pack.exists());assert!(!index.exists(),"source index linked before observed interruption");assert!(!source.path().join(".git/refs/remotes/origin/main").exists());
        let exact=fs::read(&pack).unwrap();
        let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:source.path().to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("restart partial")};
        assert!(matches!(c.call(4,Action::ControlledImportConfirm(q)),Reply::Failure(_)));
        let Reply::ControlledImportPublication(v)=c.call(5,Action::ControlledImportRecheck(pb::ControlledImportRecheck{tree_id:repo.tree_id,workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),plan_id:plan.plan_id}))else{panic!("partial readback")};
        assert!(v.unknown&&!v.completed&&v.pack_present_verified&&!v.index_present_verified&&!v.source_object_closure_verified);assert_eq!(fs::read(&pack).unwrap(),exact);assert!(!index.exists());assert!(!source.path().join(".git/refs/remotes/origin/main").exists());c.finish();
    }
    #[test]
    fn controlled_import_explicit_cancel_after_pack_link_returns_typed_unknown(){
        let exe=exe();if !pin_matches(&exe){return;}
        let mut producer=Client::new(&exe);let Reply::OwnedRemotePlan(base)=producer.call(7,prepare("sha1"))else{panic!("receiver")};let fixture=Fixture::new(&base);
        assert!(matches!(producer.call(7,Action::OwnedRemoteConfirm(confirm(&base))),Reply::OwnedRemoteStatus(v) if v.completed));producer.finish();
        let source=tempfile::tempdir().unwrap();let (_,candidate)=import_fixture_source(&exe,source.path(),"sha1",&fixture,&base,false);
        let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:source.path().to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary")};
        let plan=import_plan(&mut c,&repo,&candidate,&base.workspace_id);
        let pack=source.path().join(".git/objects/pack").join(&plan.pack_filename);let index=source.path().join(".git/objects/pack").join(&plan.index_filename);
        let q=import_confirmation(&repo,&plan);let operation_id=c.send(8,Action::ControlledImportConfirm(q));
        let until=Instant::now()+Duration::from_secs(120);
        while !pack.exists(){assert!(Instant::now()<until,"first pack link not observed");std::thread::sleep(Duration::from_millis(2));}
        assert!(!index.exists(),"explicit cancel must target first-link boundary");
        let cancel_id=c.send(8,Action::Cancel(pb::Cancel{target_request_id:operation_id}));
        let mut accepted=false;let mut terminal=None;
        for _ in 0..2{
            let out=c.0.stdout.as_mut().unwrap();let mut len=[0;4];out.read_exact(&mut len).unwrap();let n=u32::from_be_bytes(len) as usize;assert!((1..=1024*1024).contains(&n));
            let mut bytes=vec![0;n];out.read_exact(&mut bytes).unwrap();let response=Response::decode(bytes.as_slice()).unwrap();
            if response.request_id==cancel_id{assert!(matches!(response.result,Some(Reply::Cancel(v)) if v.target_request_id==operation_id&&v.accepted));accepted=true;}
            else if response.request_id==operation_id{terminal=response.result;}else{panic!("unrelated response");}
        }
        assert!(accepted);
        let Some(Reply::ControlledImportPublication(terminal))=terminal else{panic!("claimed explicit cancellation must retain typed terminal publication result")};
        assert!(terminal.unknown&&!terminal.completed&&terminal.pack_present_verified&&!terminal.index_present_verified&&!terminal.source_object_closure_verified);
        assert!(pack.exists()&&!index.exists()&&!source.path().join(".git/refs/remotes/origin/main").exists());
        let exact=fs::read(&pack).unwrap();
        let Reply::ControlledImportPublication(check)=c.call(9,Action::ControlledImportRecheck(pb::ControlledImportRecheck{tree_id:repo.tree_id,workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),plan_id:plan.plan_id}))else{panic!("read-only recheck")};
        assert!(check.unknown&&!check.completed&&check.pack_present_verified&&!check.index_present_verified&&check.task_id==terminal.task_id);
        assert_eq!(fs::read(&pack).unwrap(),exact);assert!(!index.exists());c.finish();
    }
    #[test]
    fn patch_request_gd088_actual_local_receiver_mismatch_even_when_tracking_matches_both_formats(){
        use pb::PatchReceiverState as State;
        let exe=exe();if !pin_matches(&exe){return;}
        fn seal(root:&Path)->Vec<(PathBuf,Vec<u8>)>{
            fn walk(root:&Path,path:&Path,out:&mut Vec<(PathBuf,Vec<u8>)>){
                for e in fs::read_dir(path).unwrap(){let p=e.unwrap().path();if p.is_dir(){walk(root,&p,out);}else if p.is_file(){out.push((p.strip_prefix(root).unwrap().to_owned(),fs::read(p).unwrap()));}}
            }let mut out=vec![];walk(root,root,&mut out);out.sort_by(|a,b|a.0.cmp(&b.0));out
        }
        for format in ["sha1","sha256"]{
            let mut producer=Client::new(&exe);let Reply::OwnedRemotePlan(plan)=producer.call(7,prepare(format))else{panic!("actual controlled receiver")};
            let fixture=Fixture::new(&plan);
            assert!(matches!(producer.call(7,Action::OwnedRemoteConfirm(confirm(&plan))),Reply::OwnedRemoteStatus(v) if v.completed));producer.finish();
            let dir=tempfile::tempdir().unwrap();let p=dir.path();
            git(&exe,p,&["init","-q","-b","main",&format!("--object-format={format}")]);
            git(&exe,p,&["config","user.name","Fixture"]);git(&exe,p,&["config","user.email","fixture@example.invalid"]);
            fs::write(p.join("f"),b"base\n").unwrap();git(&exe,p,&["add","f"]);git(&exe,p,&["commit","-qm","base"]);
            let base=String::from_utf8(git(&exe,p,&["rev-parse","HEAD"])).unwrap().trim().to_owned();
            fs::write(p.join("f"),b"expected unpublished tip\n").unwrap();git(&exe,p,&["commit","-qam","expected update"]);
            let tip=String::from_utf8(git(&exe,p,&["rev-parse","HEAD"])).unwrap().trim().to_owned();assert_ne!(tip,plan.candidate_oid);
            git(&exe,p,&["remote","add","origin",&format!("file://{}",fixture.receiver().display())]);
            // Local record says expected published; actual native receiver
            // deliberately has the different independently verified commit.
            git(&exe,p,&["update-ref","refs/remotes/origin/main",&tip]);
            let mut c=Client::new(&exe);let Reply::Repository(r)=c.call(3,Action::Open(pb::Open{directory:p.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("open")};
            let before=seal(p);let receiver_before=seal(&fixture.receiver());
            let q=pb::PatchExportQuery{tree_id:r.tree_id.clone(),base_oid:base,tip_oid:tip.clone(),request_summary:true,remote_ref:"refs/remotes/origin/main".into(),..Default::default()};
            let Reply::PatchExport(v)=c.call(4,Action::PatchExport(q.clone()))else{panic!("unconsented local summary")};
            assert_eq!(v.receiver_state,State::PatchReceiverNotRequested as i32);assert!(v.receiver_main_oid.is_empty());assert!(v.local_tracking_matches);
            assert!(v.summary.contains("DRAFT ONLY:")&&!v.summary.contains("Local controlled receiver main:"));
            let q=pb::PatchExportQuery{explicitly_read_local_receiver:true,..q};
            let reply=c.call(5,Action::PatchExport(q.clone()));let Reply::PatchExport(v)=reply else{panic!("actual controlled receiver mismatch: {reply:?}")};
            assert_eq!(v.query,Some(q.clone()));assert_eq!(v.receiver_state,State::PatchReceiverMismatch as i32);assert_eq!(v.receiver_main_oid,plan.candidate_oid);assert!(v.receiver_observed_unix_ms>0);
            assert!(v.local_tracking_matches);assert_eq!(v.observed_remote_oid,tip);assert!(v.files.is_empty());
            assert!(v.summary.contains(&format!("MISMATCH: observed {}",plan.candidate_oid))&&v.summary.contains("not ready to send")&&v.summary.contains("expected update"));
            assert!(!v.summary.contains("file://")&&!v.summary.contains(&fixture.0.to_string_lossy().to_string()));assert_eq!(fixture.tip().as_deref(),Some(plan.candidate_oid.as_str()));
            assert_eq!(seal(p),before);assert_eq!(seal(&fixture.receiver()),receiver_before);
            assert!(matches!(c.call(6,Action::PatchExport(pb::PatchExportQuery{remote_ref:"refs/remotes/origin/other".into(),..q.clone()})),Reply::Failure(f) if f.code==pb::ErrorCode::InvalidRequest as i32));
            assert!(matches!(c.call(6,Action::PatchExport(pb::PatchExportQuery{tree_id:"wrong".into(),..q.clone()})),Reply::Failure(f) if f.code==pb::ErrorCode::StaleContext as i32));
            assert_eq!(seal(p),before);assert_eq!(seal(&fixture.receiver()),receiver_before);c.finish();
        }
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
            assert!(matches!(c.call(12,Action::Open(pb::Open{directory:source.to_str().unwrap().into(),trusted:true, terminal_return:None})),Reply::Repository(_)));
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
    // FLOW-02 on a real generated controlled receiver. Publication is the
    // existing app-owned absent-only receiver CAS, not an ordinary push.
    // The ordinary checkout uses this same exact candidate and endpoint;
    // its config association is read-only pending an ordinary atomic writer.
    #[test]
    fn flow02_actual_lost_publication_receipt_tracking_and_ordinary_association_dual_format(){
        let exe=exe();if !pin_matches(&exe){return;}
        fn seal(root:&Path,excluded:&[PathBuf])->Vec<(PathBuf,Vec<u8>)>{
            fn walk(root:&Path,p:&Path,excluded:&[PathBuf],out:&mut Vec<(PathBuf,Vec<u8>)>){for e in fs::read_dir(p).unwrap(){let p=e.unwrap().path();let rel=p.strip_prefix(root).unwrap().to_owned();if excluded.contains(&rel){continue;}let m=fs::symlink_metadata(&p).unwrap();assert!(!m.file_type().is_symlink());if m.is_dir(){walk(root,&p,excluded,out);}else if m.is_file(){out.push((rel,fs::read(&p).unwrap()));}else{panic!("unexpected fixture entry");}}}
            let mut out=vec![];walk(root,root,excluded,&mut out);out.sort_by(|a,b|a.0.cmp(&b.0));out
        }
        fn oid(bytes:Vec<u8>)->String{String::from_utf8(bytes).unwrap().trim().to_owned()}
        fn ref_identity(path:&Path)->(u64,u64,i64,i64){let m=fs::metadata(path).unwrap();(m.dev(),m.ino(),m.mtime(),m.mtime_nsec())}
        use pb::{OwnedRemoteResultState as R,OrdinaryAssociationResultState as A,OrdinaryUpstreamResultState as U};
        for format in ["sha1","sha256"]{
            let mut sender=Client::new(&exe);let Reply::OwnedRemotePlan(base)=sender.call(7,prepare(format))else{panic!("initial owned publication plan")};let fixture=Fixture::new(&base);
            assert!(base.independent_receiver_verified&&base.pack_bytes>0);assert!(fixture.tip().is_none());
            let sending_source=fixture.source();let receiver=fixture.receiver();let sent_source_before=seal(&sending_source,&[]);
            assert!(!sending_source.join(".git/refs/remotes/owned/main").exists());let previous_config=fs::read(sending_source.join(".git/config")).unwrap();
            let confirmation=confirm(&base);
            // One actual approved send; deliberately do not receive its reply.
            // Kill the actual client/core at the observed receiver CAS boundary.
            sender.send(7,Action::OwnedRemoteConfirm(confirmation.clone()));
            let until=Instant::now()+Duration::from_secs(90);
            while fixture.tip().as_deref()!=Some(base.candidate_oid.as_str()){assert!(Instant::now()<until,"actual receiver first CAS not seen");std::thread::sleep(Duration::from_millis(10));}
            sender.lose();
            let receiver_after=seal(&receiver,&[]);let ref_after=ref_identity(&receiver.join("refs/heads/main"));
            assert_eq!(seal(&sending_source,&[]),sent_source_before);
            let mut c=Client::new(&exe);assert!(matches!(c.call(8,Action::OwnedRemoteConfirm(confirmation.clone())),Reply::Failure(_)));
            let query=pb::OwnedRemoteResultQuery{workspace_id:base.workspace_id.clone(),plan_id:base.plan_id.clone(),explicitly_read:true};
            let Reply::OwnedRemoteResultObservation(matched)=c.call(9,Action::OwnedRemoteResultQuery(query.clone()))else{panic!("actual server result after lost receipt")};
            assert_eq!(matched.state,R::Match as i32);assert_eq!(matched.observed_oid,base.candidate_oid);assert!(matched.native_read_verified&&!matched.remote_write_performed&&!matched.replay_performed&&!matched.network_used);
            assert_eq!(seal(&receiver,&[]),receiver_after);assert_eq!(ref_identity(&receiver.join("refs/heads/main")),ref_after);
            let Reply::OwnedRemoteStatus(recovered)=c.call(10,recheck(&base))else{panic!("separate receipt reconciliation")};
            assert!(recovered.completed&&recovered.remote_read_verified&&recovered.verified_source_unchanged&&!recovered.upstream_configured);assert_eq!(recovered.task_id,matched.task_id);
            let mut check=base.plan_id.clone();check[0]^=1;
            assert!(matches!(c.call(11,Action::OwnedRemoteResultQuery(pb::OwnedRemoteResultQuery{workspace_id:base.workspace_id.clone(),plan_id:check,explicitly_read:true})),Reply::Failure(_)));
            assert!(matches!(c.call(12,Action::OwnedRemoteConfirm(confirmation)),Reply::Failure(_)));c.finish();
            // The publication ledger has one actual task and one claim;
            // the readback did not submit a second transfer.
            let db=rusqlite::Connection::open_with_flags(fixture.0.join("tasks.sqlite"),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
            let count:i64=db.query_row("SELECT count(*) FROM task",[],|r|r.get(0)).unwrap();assert_eq!(count,1);
            let count:i64=db.query_row("SELECT count(*) FROM task_event WHERE task_id=?1 AND state='running'",[recovered.task_id],|r|r.get(0)).unwrap();assert_eq!(count,1);
            let state:String=db.query_row("SELECT state FROM task WHERE id=?1",[recovered.task_id],|r|r.get(0)).unwrap();assert_eq!(state,"completed");drop(db);
            assert_eq!(seal(&receiver,&[]),receiver_after);assert_eq!(ref_identity(&receiver.join("refs/heads/main")),ref_after);assert_eq!(seal(&sending_source,&[]),sent_source_before);
            assert_eq!(fs::read(sending_source.join(".git/config")).unwrap(),previous_config);
            // The same published commit and registered local endpoint are
            // selected in an independent ordinary checkout. Its initial
            // objects are provisioned by the fixture actor from the original
            // source, not another receiver write. No upstream or tracking.
            let temp=tempfile::tempdir().unwrap();let dir=temp.path();
            git(&exe,dir,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);git(&exe,dir,&["config","core.logAllRefUpdates","false"]);
            let mut pack=Command::new(&exe).current_dir(&sending_source).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["pack-objects","--stdout","--revs"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();pack.stdin.take().unwrap().write_all(format!("{}\n",base.candidate_oid).as_bytes()).unwrap();let out=pack.wait_with_output().unwrap();assert!(out.status.success());
            let mut index=Command::new(&exe).current_dir(dir).env_clear().env("HOME",dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").args(["index-pack","--stdin","--strict"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();index.stdin.take().unwrap().write_all(&out.stdout).unwrap();assert!(index.wait().unwrap().success());
            git(&exe,dir,&["update-ref","refs/heads/main",&base.candidate_oid]);git(&exe,dir,&["reset","--hard","HEAD"]);git(&exe,dir,&["remote","add","origin",&format!("file://{}",receiver.display())]);
            fs::write(dir.join("draft.txt"),b"actual ordinary unsent local edit\n").unwrap();
            let work=fs::read(dir.join("draft.txt")).unwrap();let config=fs::read(dir.join(".git/config")).unwrap();
            let exclude_tracking=[PathBuf::from(".git/refs/remotes/origin/main")];let local_before=seal(dir,&exclude_tracking);
            let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary open")};
            let Reply::LiveRemotePlan(p)=c.call(4,Action::LiveRemotePrepare(pb::LiveRemotePrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),previously_observed_oid:matched.observed_oid.clone()}))else{panic!("explicit ordinary live preflight")};
            let Reply::LiveRemoteObservation(o)=c.call(5,Action::LiveRemoteRead(pb::LiveRemoteRead{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),challenge:p.challenge,explicitly_consented:true,previously_observed_oid:matched.observed_oid.clone(),workspace_id:p.workspace_id}))else{panic!("only actual enrolled endpoint observation")};
            assert!(!o.snapshot_changed&&!o.network_used);assert_eq!(o.observed_main_oid,base.candidate_oid);assert_eq!(o.local_head_oid,base.candidate_oid);
            let Reply::LiveFetchObservation(f)=c.call(6,Action::LiveFetchPreview(pb::LiveFetchPreview{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),workspace_id:o.workspace_id,challenge:o.fetch_challenge,explicitly_consented:true,reviewed_remote_oid:o.observed_main_oid,reviewed_local_oid:o.local_head_oid}))else{panic!("actual private fetch")};
            assert!(f.private_receiver_verified&&!f.network_used&&f.ordinary_publication_challenge.len()==32);
            let Reply::OrdinaryTrackingPublication(t)=c.call(7,Action::OrdinaryTrackingPrepare(pb::OrdinaryTrackingPrepare{tree_id:repo.tree_id.clone(),workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),challenge:f.ordinary_publication_challenge,explicitly_review:true,explicitly_approve_vault:true}))else{panic!("durable separate tracking write review")};
            assert!(t.plan_ready&&t.absence_backed_up&&t.exact_old_ref_backed_up);assert!(!dir.join(".git/refs/remotes/origin/main").exists());
            let tracking_confirm=pb::OrdinaryTrackingConfirm{tree_id:repo.tree_id.clone(),workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),plan_id:t.plan_id.clone(),receipt_digest:t.receipt_digest,challenge:t.challenge,explicitly_confirmed:true};
            let Reply::OrdinaryTrackingPublication(done)=c.call(8,Action::OrdinaryTrackingConfirm(tracking_confirm.clone()))else{panic!("actual separately authorized tracking CAS")};
            assert!(done.completed&&done.only_tracking_written_by_core&&done.source_config_head_verified&&done.receiver_unchanged);assert_eq!(done.observed_tracking_oid,base.candidate_oid);
            assert_eq!(seal(dir,&exclude_tracking),local_before);assert_eq!(seal(&receiver,&[]),receiver_after);assert_eq!(ref_identity(&receiver.join("refs/heads/main")),ref_after);
            assert!(matches!(c.call(9,Action::OrdinaryTrackingConfirm(tracking_confirm)),Reply::Failure(_)));
            c.finish();let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary tracking reopen")};
            let Reply::OrdinaryTrackingPublication(v)=c.call(4,Action::OrdinaryTrackingRecheck(pb::OrdinaryTrackingRecheck{tree_id:repo.tree_id.clone(),workspace_id:base.workspace_id.clone(),remote_name:"origin".into(),plan_id:t.plan_id}))else{panic!("separate actual tracking readback")};assert!(v.completed&&v.task_id==done.task_id);
            let before_association=seal(dir,&[]);
            let association=|c:&mut Client|{let Reply::OrdinaryAssociationPlan(p)=c.call(5,Action::OrdinaryAssociationPrepare(pb::OrdinaryAssociationPrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into()}))else{panic!("ordinary selected local association")};assert!(p.association_absent&&p.profile_verified);pb::OrdinaryAssociationRead{tree_id:p.tree_id,remote_name:p.remote_name,receipt_id:p.receipt_id,explicitly_read_local_remote:true}};
            let plan=association(&mut c);let mut decline=plan.clone();decline.explicitly_read_local_remote=false;assert!(matches!(c.call(6,Action::OrdinaryAssociationRead(decline)),Reply::Failure(_)));assert!(matches!(c.call(6,Action::OrdinaryAssociationRead(plan)),Reply::Failure(_)));
            let plan=association(&mut c);let Reply::OrdinaryAssociationObservation(v)=c.call(6,Action::OrdinaryAssociationRead(plan))else{panic!("ordinary exact three-way match")};
            assert_eq!(v.state,A::Match as i32);assert!(v.native_candidate_verified&&v.native_remote_verified&&v.exact_old_config_unchanged&&!v.setting_available&&!v.source_write_performed);
            assert_eq!(seal(dir,&[]),before_association);assert_eq!(fs::read(dir.join(".git/config")).unwrap(),config);assert_eq!(fs::read(dir.join("draft.txt")).unwrap(),work);c.finish();
            // Ordinary config writes are intentionally unavailable. The
            // independent test actor now establishes exactly the candidate
            // association solely to prove GD228's ordinary native readback.
            // This action is NOT product GD227 config save evidence.
            git(&exe,dir,&["config","branch.main.remote","origin"]);git(&exe,dir,&["config","branch.main.merge","refs/heads/main"]);
            // GD228's optional actual raw-byte edit comparison needs the
            // already verified explicit no-autocrlf profile; this too is
            // generated actor setup, not a product configuration write.
            git(&exe,dir,&["config","core.autocrlf","false"]);
            let local_final=seal(dir,&[]);let mut c=Client::new(&exe);let Reply::Repository(repo)=c.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary configured reopen")};
            let upstream=|c:&mut Client|{let Reply::OrdinaryUpstreamPlan(p)=c.call(4,Action::OrdinaryUpstreamPrepare(pb::OrdinaryUpstreamPrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into()}))else{panic!("actual post-association upstream")};assert_eq!(p.binding,pb::OrdinaryUpstreamBindingState::Ready as i32);assert_eq!(p.local_head_oid,base.candidate_oid);assert_eq!(p.tracking_oid,base.candidate_oid);assert!(p.edit_candidates.iter().any(|x|x.path_key==b"draft.txt"));pb::OrdinaryUpstreamRead{tree_id:p.tree_id,remote_name:p.remote_name,receipt_id:p.receipt_id,explicitly_read_local_remote:true,edit_path_keys:vec![b"draft.txt".to_vec()],explicitly_read_selected_edits:true}};
            let request=upstream(&mut c);let Reply::OrdinaryUpstreamObservation(v)=c.call(5,Action::OrdinaryUpstreamRead(request))else{panic!("actual synced and unsent local bytes")};
            assert_eq!(v.state,U::Synced as i32);assert!(v.native_remote_verified&&v.native_upstream_binding_verified&&v.local_graph_verified&&v.staged_count_known);assert_eq!((v.ahead,v.behind,v.staged_count),(0,0,0));assert_eq!(v.selected_edits[0].raw_evidence,pb::OrdinaryRawEvidence::Different as i32);assert_eq!(seal(dir,&[]),local_final);assert_eq!(seal(&receiver,&[]),receiver_after);assert_eq!(ref_identity(&receiver.join("refs/heads/main")),ref_after);c.finish();
            // Exceptional branches after the stable success: actual receiver
            // changes are exclusively generated external fixture actor edits.
            let tree=oid(git(&exe,&receiver,&["rev-parse",&format!("{}^{{tree}}",base.candidate_oid)]));
            let advanced=oid(git(&exe,&receiver,&["-c","user.name=External fixture","-c","user.email=advance@example.invalid","commit-tree",&tree,"-p",&base.candidate_oid,"-m","external advance"]));
            git(&exe,&receiver,&["update-ref","refs/heads/main",&advanced,&base.candidate_oid]);
            let changed=seal(&receiver,&[]);let mut readback=Client::new(&exe);
            let Reply::OwnedRemoteResultObservation(v)=readback.call(7,Action::OwnedRemoteResultQuery(query.clone()))else{panic!("remote advanced actual query")};assert_eq!(v.state,R::Changed as i32);assert_eq!(v.observed_oid,advanced);assert_eq!(v.task_id,recovered.task_id);assert!(!v.remote_write_performed&&!v.replay_performed);assert_eq!(seal(&receiver,&[]),changed);readback.finish();
            let mut ordinary=Client::new(&exe);let Reply::Repository(repo2)=ordinary.call(3,Action::Open(pb::Open{directory:dir.to_str().unwrap().into(),trusted:true, terminal_return:None}))else{panic!("ordinary changed reopened")};assert_eq!(repo2.tree_id,repo.tree_id);
            let request=upstream(&mut ordinary);let Reply::OrdinaryUpstreamObservation(v)=ordinary.call(5,Action::OrdinaryUpstreamRead(request))else{panic!("changed ordinary status")};assert_eq!(v.state,U::TargetChanged as i32);assert_eq!(v.actual_remote_oid,advanced);assert_eq!(v.tracking_oid,base.candidate_oid);ordinary.finish();
            // Unsafe receiver metadata is genuinely unverifiable (not
            // simulated timeout); GD226 must report Unknown, never cache Match.
            let cfg=receiver.join("config");let orig=fs::read(&cfg).unwrap();let mut unsafe_cfg=orig.clone();unsafe_cfg.extend(b"\n[include]\n\tpath = /nonexistent-gitdock-generated-fixture\n");fs::write(&cfg,&unsafe_cfg).unwrap();let unknown_before=seal(&receiver,&[]);
            let mut reader=Client::new(&exe);let Reply::OwnedRemoteResultObservation(v)=reader.call(7,Action::OwnedRemoteResultQuery(query.clone()))else{panic!("actual unknown receiver")};assert_eq!(v.state,R::Unknown as i32);assert!(!v.native_read_verified&&v.observed_oid.is_empty()&&!v.remote_write_performed&&!v.replay_performed);assert_eq!(seal(&receiver,&[]),unknown_before);reader.finish();
            fs::write(&cfg,&orig).unwrap();git(&exe,&receiver,&["update-ref","-d","refs/heads/main",&advanced]);let absent=seal(&receiver,&[]);
            let mut reader=Client::new(&exe);let Reply::OwnedRemoteResultObservation(v)=reader.call(7,Action::OwnedRemoteResultQuery(query))else{panic!("actual absent receiver")};assert_eq!(v.state,R::Absent as i32);assert!(v.native_read_verified&&v.observed_oid.is_empty()&&!v.remote_write_performed&&!v.replay_performed);assert_eq!(v.task_id,recovered.task_id);assert_eq!(seal(&receiver,&[]),absent);reader.finish();
            assert_eq!(seal(dir,&[]),local_final);assert_eq!(fs::read(dir.join("draft.txt")).unwrap(),work);assert_eq!(seal(&sending_source,&[]),sent_source_before);
            let db=rusqlite::Connection::open_with_flags(fixture.0.join("tasks.sqlite"),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
            let count:i64=db.query_row("SELECT count(*) FROM task_event WHERE task_id=?1 AND state='running'",[recovered.task_id],|r|r.get(0)).unwrap();assert_eq!(count,1);let count:i64=db.query_row("SELECT count(*) FROM task WHERE id=?1 AND state='completed'",[recovered.task_id],|r|r.get(0)).unwrap();assert_eq!(count,1);
        }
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
            assert!(matches!(c.call(14,Action::Open(pb::Open{directory:source.to_str().unwrap().into(),trusted:true, terminal_return:None})),Reply::Repository(_)));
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
