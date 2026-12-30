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

    #[test]
    fn real_owned_selected_content_stage_and_recovery(){
        let exe=exe();let actual=hash(&exe);if option_env!("GITDOCK_OWNED_GIT_SHA256")!=Some(actual.as_str()){return;}
        for format in ["sha1","sha256"]{
            let mut c=Client::new(&exe);
            let Reply::OwnedFirstPlan(first)=c.call(7,Action::OwnedFirstPlan(pb::OwnedFirstPlanRequest{draft_text:"one\ntwo\nthree\n".into(),message:"first".into(),object_format:format.into(),explicitly_create_owned:true}))else{panic!("first plan")};
            let root=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-owned-first-{}",first.workspace_id));
            let _cleanup=Cleanup(root.clone());let src=root.join("source");
            let Reply::OwnedFirstConfirm(done)=c.call(7,Action::OwnedFirstConfirm(pb::OwnedFirstConfirmRequest{workspace_id:first.workspace_id.clone(),plan_id:first.plan_id,receipt_digest:first.receipt_digest,challenge:first.challenge,explicitly_confirmed:true}))else{panic!("first commit")};
            assert_eq!(done.state,pb::FirstCommitTaskState::Completed as i32);
            let head=done.verified_commit_oid;let id=first.workspace_id;let first_index=fs::read(src.join(".git/index")).unwrap();
            let mut q=pb::OwnedChangePlanRequest{workspace_id:id.clone(),proposed_text:"ONE\ntwo\nTHREE\n".into(),preview_only:true,..Default::default()};
            let Reply::OwnedChangePlan(preview)=c.call(8,Action::OwnedChangePlan(q.clone()))else{panic!("stage preview")};
            assert_eq!(preview.edits.len(),4);assert!(preview.preview_only&&preview.worktree_unchanged);
            q.preview_only=false;q.explicitly_stage_selected=true;q.preview_seal=preview.preview_seal;q.selected=preview.edits.into_iter().take(2).collect();
            let mut invalid_preview=q.clone();invalid_preview.proposed_text.push_str("extra\n");assert!(matches!(c.call(8,Action::OwnedChangePlan(invalid_preview)),Reply::Failure(_)));
            let reply=c.call(8,Action::OwnedChangePlan(q));let Reply::OwnedChangePlan(plan)=reply else{panic!("stage plan {reply:?}")};
            assert!(plan.independently_restored&&plan.worktree_unchanged);assert_eq!(plan.selected_edits,2);
            assert_eq!(git(&exe,&src,&["show",":draft.txt"]),b"one\ntwo\nthree\n");
            let confirm=pb::OwnedChangeConfirmRequest{workspace_id:id.clone(),plan_id:plan.plan_id,receipt_digest:plan.receipt_digest,challenge:plan.challenge,explicitly_confirmed:true,..Default::default()};
            let mut wrong=confirm.clone();wrong.challenge[0]^=1;assert!(matches!(c.call(8,Action::OwnedChangeConfirm(wrong)),Reply::Failure(_)));assert!(matches!(c.call(9,Action::OwnedChangeConfirm(confirm.clone())),Reply::Failure(_)));
            let reply=c.call(8,Action::OwnedChangeConfirm(confirm.clone()));let Reply::OwnedChangeConfirm(staged)=reply else{panic!("stage confirm {reply:?}")};
            assert_eq!(staged.state,pb::FirstCommitTaskState::Completed as i32);assert_eq!(staged.verified_staged_oid,plan.candidate_oid);
            let exact_raw=fs::read_dir(root.join("stage-vault/gitdock-task-store-v1")).unwrap().filter_map(|e|e.ok()).filter(|e|e.file_name().to_string_lossy().starts_with("backup-")).map(|e|fs::read(e.path()).unwrap()).any(|b|b==first_index);assert!(exact_raw);
            assert_eq!(git(&exe,&src,&["show",":draft.txt"]),b"ONE\ntwo\nthree\n");assert_eq!(fs::read(src.join("draft.txt")).unwrap(),b"one\ntwo\nthree\n");
            assert_eq!(git(&exe,&src,&["rev-parse","HEAD"]),format!("{head}\n").as_bytes());
            assert!(matches!(c.call(8,Action::OwnedChangeConfirm(confirm)),Reply::OwnedChangeConfirm(s) if s.task_id==staged.task_id));
            drop(c);let mut c=Client::new(&exe);
            let reply=c.call(9,Action::OwnedChangeConfirm(pb::OwnedChangeConfirmRequest{workspace_id:id.clone(),recover_only:true,..Default::default()}));
            let Reply::OwnedChangeConfirm(rec)=reply else{panic!("recovery {reply:?}")};assert_eq!(rec.task_id,staged.task_id);assert_eq!(rec.verified_staged_oid,staged.verified_staged_oid);
            let index=fs::read(src.join(".git/index")).unwrap();
            let reply=c.call(10,Action::OwnedChangePlan(pb::OwnedChangePlanRequest{workspace_id:id.clone(),commit_message:"second selected draft".into(),..Default::default()}));
            let Reply::OwnedChangePlan(born)=reply else{panic!("born plan {reply:?}")};
            assert!(born.commit&&born.independently_restored&&born.worktree_unchanged);assert_eq!(born.expected_old_oid,head);
            let confirm=pb::OwnedChangeConfirmRequest{workspace_id:id.clone(),plan_id:born.plan_id,receipt_digest:born.receipt_digest,challenge:born.challenge,explicitly_confirmed:true,commit:true,..Default::default()};
            let reply=c.call(10,Action::OwnedChangeConfirm(confirm.clone()));let Reply::OwnedChangeConfirm(committed)=reply else{panic!("born confirm {reply:?}")};
            assert_eq!(committed.state,pb::FirstCommitTaskState::Completed as i32);assert_eq!(committed.verified_commit_oid,born.candidate_oid);
            let exact_raw=fs::read_dir(root.join("born-vault/gitdock-task-store-v1")).unwrap().filter_map(|e|e.ok()).filter(|e|e.file_name().to_string_lossy().starts_with("backup-")).map(|e|fs::read(e.path()).unwrap()).any(|b|b==index);assert!(exact_raw);
            assert_eq!(git(&exe,&src,&["rev-parse","HEAD^"]),format!("{head}\n").as_bytes());assert_eq!(git(&exe,&src,&["show","HEAD:draft.txt"]),b"ONE\ntwo\nthree\n");
            assert_eq!(git(&exe,&src,&["rev-list","--count","HEAD"]),b"2\n");assert_eq!(fs::read(src.join(".git/index")).unwrap(),index);assert_eq!(fs::read(src.join("draft.txt")).unwrap(),b"one\ntwo\nthree\n");
            assert!(matches!(c.call(10,Action::OwnedChangeConfirm(confirm)),Reply::OwnedChangeConfirm(s) if s.task_id==committed.task_id));
            drop(c);let mut c=Client::new(&exe);
            let reply=c.call(11,Action::OwnedChangeConfirm(pb::OwnedChangeConfirmRequest{workspace_id:id.clone(),recover_only:true,commit:true,..Default::default()}));
            let Reply::OwnedChangeConfirm(recovered)=reply else{panic!("born recovery {reply:?}")};assert_eq!(recovered.task_id,committed.task_id);assert_eq!(recovered.verified_commit_oid,born.candidate_oid);

            // Completed app-owned born lineage grants only a new non-current
            // ref pointing at exact verified HEAD, then a distinct ref-only
            // rename. Neither operation changes HEAD, the raw index or file.
            assert!(matches!(c.call(12,Action::OwnedBranchPlan(pb::OwnedBranchPlanRequest{workspace_id:id.clone(),new_name:"main".into(),explicit_ref_only:true,..Default::default()})),Reply::Failure(_)));
            let reply=c.call(12,Action::OwnedBranchPlan(pb::OwnedBranchPlanRequest{workspace_id:id.clone(),new_name:"topic".into(),explicit_ref_only:true,..Default::default()}));
            let Reply::OwnedBranchPlan(branch)=reply else{panic!("branch plan {reply:?}")};
            assert!(branch.independently_restored&&branch.ref_only_no_reflog&&!branch.rename);assert_eq!(branch.target_oid,committed.verified_commit_oid);
            let confirm=pb::OwnedBranchConfirmRequest{workspace_id:id.clone(),plan_id:branch.plan_id,receipt_digest:branch.receipt_digest,challenge:branch.challenge,explicitly_confirmed:true,..Default::default()};
            let mut wrong=confirm.clone();wrong.challenge[0]^=1;assert!(matches!(c.call(12,Action::OwnedBranchConfirm(wrong)),Reply::Failure(_)));
            let reply=c.call(12,Action::OwnedBranchConfirm(confirm.clone()));let Reply::OwnedBranchConfirm(created)=reply else{panic!("branch confirm {reply:?}")};
            assert_eq!(created.state,pb::FirstCommitTaskState::Completed as i32);assert_eq!(created.verified_branch,"topic");
            assert_eq!(git(&exe,&src,&["rev-parse","topic"]),format!("{}\n",committed.verified_commit_oid).as_bytes());
            assert!(!src.join(".git/logs/refs/heads/topic").exists());assert_eq!(git(&exe,&src,&["symbolic-ref","HEAD"]),b"refs/heads/main\n");
            assert_eq!(fs::read(src.join(".git/index")).unwrap(),index);assert_eq!(fs::read(src.join("draft.txt")).unwrap(),b"one\ntwo\nthree\n");
            assert!(matches!(c.call(12,Action::OwnedBranchConfirm(confirm)),Reply::OwnedBranchConfirm(t) if t.task_id==created.task_id));
            drop(c);let mut c=Client::new(&exe);
            let reply=c.call(13,Action::OwnedBranchRecover(pb::OwnedBranchRecoverRequest{workspace_id:id.clone(),rename:false}));
            let Reply::OwnedBranchRecover(rec)=reply else{panic!("create recovery {reply:?}")};assert_eq!(rec.task_id,created.task_id);
            assert!(matches!(c.call(14,Action::OwnedBranchPlan(pb::OwnedBranchPlanRequest{workspace_id:id.clone(),rename:true,old_name:"main".into(),new_name:"bad".into(),explicit_ref_only:true})),Reply::Failure(_)));
            let reply=c.call(14,Action::OwnedBranchPlan(pb::OwnedBranchPlanRequest{workspace_id:id.clone(),rename:true,old_name:"topic".into(),new_name:"moved".into(),explicit_ref_only:true}));
            let Reply::OwnedBranchPlan(rename)=reply else{panic!("rename plan {reply:?}")};assert!(rename.rename&&rename.independently_restored&&rename.ref_only_no_reflog);
            assert_eq!(rename.target_oid,committed.verified_commit_oid);assert!(src.join(".git/refs/heads/topic").is_file());assert!(!src.join(".git/refs/heads/moved").exists());
            let confirm=pb::OwnedBranchConfirmRequest{workspace_id:id.clone(),rename:true,plan_id:rename.plan_id,receipt_digest:rename.receipt_digest,challenge:rename.challenge,explicitly_confirmed:true};
            let reply=c.call(14,Action::OwnedBranchConfirm(confirm.clone()));let Reply::OwnedBranchConfirm(moved)=reply else{panic!("rename confirm {reply:?}")};
            assert_eq!(moved.state,pb::FirstCommitTaskState::Completed as i32);assert_eq!(moved.verified_branch,"moved");
            assert!(!src.join(".git/refs/heads/topic").exists());assert!(!src.join(".git/logs/refs/heads/moved").exists());
            assert_eq!(git(&exe,&src,&["rev-parse","moved"]),format!("{}\n",committed.verified_commit_oid).as_bytes());
            assert_eq!(git(&exe,&src,&["symbolic-ref","HEAD"]),b"refs/heads/main\n");assert_eq!(fs::read(src.join(".git/index")).unwrap(),index);
            assert!(matches!(c.call(14,Action::OwnedBranchConfirm(confirm)),Reply::OwnedBranchConfirm(t) if t.task_id==moved.task_id));
            drop(c);let mut c=Client::new(&exe);
            let reply=c.call(15,Action::OwnedBranchRecover(pb::OwnedBranchRecoverRequest{workspace_id:id.clone(),rename:true}));
            let Reply::OwnedBranchRecover(rec)=reply else{panic!("rename recovery {reply:?}")};assert_eq!(rec.task_id,moved.task_id);assert_eq!(rec.verified_branch,"moved");
            assert!(matches!(c.call(15,Action::OwnedBranchRecover(pb::OwnedBranchRecoverRequest{workspace_id:id.clone(),rename:false})),Reply::Failure(_)));
            // The earlier intermediate stage state must not be called current
            // after a later exact commit. No attempt can replay publication.
            assert!(matches!(c.call(11,Action::OwnedChangeConfirm(pb::OwnedChangeConfirmRequest{workspace_id:id.clone(),recover_only:true,..Default::default()})),Reply::Failure(_)));
            let raw=fs::read_dir(root.join("born-vault/gitdock-task-store-v1")).unwrap().filter_map(|e|e.ok()).find(|e|e.file_name().to_string_lossy().starts_with("backup-")&&fs::read(e.path()).unwrap()==index).unwrap().path();
            use std::os::unix::fs::PermissionsExt;fs::set_permissions(&raw,fs::Permissions::from_mode(0o600)).unwrap();let mut damaged=index.clone();damaged[4]^=1;fs::write(&raw,damaged).unwrap();
            assert!(matches!(c.call(11,Action::OwnedChangeConfirm(pb::OwnedChangeConfirmRequest{workspace_id:id.clone(),recover_only:true,commit:true,..Default::default()})),Reply::Failure(_)));
            assert_eq!(git(&exe,&src,&["rev-list","--count","HEAD"]),b"2\n");assert_eq!(fs::read(src.join(".git/index")).unwrap(),index);
            assert!(matches!(c.call(12,Action::Open(pb::Open{directory:src.to_str().unwrap().into(),trusted:true})),Reply::Repository(_)));
            assert!(matches!(c.call(16,Action::OwnedBranchPlan(pb::OwnedBranchPlanRequest{workspace_id:id.clone(),new_name:"blocked".into(),explicit_ref_only:true,..Default::default()})),Reply::Failure(_)));
            assert!(matches!(c.call(17,Action::OwnedChangePlan(pb::OwnedChangePlanRequest{workspace_id:id,proposed_text:"blocked".into(),preview_only:true,..Default::default()})),Reply::Failure(_)));
        }
    }

}
