#![cfg(target_os="linux")]
use super::*;
use gitdock_core::pb::{RawWorktreePrepareQuery,UnbornStagePreviewQuery,OrdinaryStageBuildQuery,StageEdit,
    OrdinaryStagePublicationReviewQuery,OrdinaryStagePublicationReview,OrdinaryStagePublicationBackupQuery,OrdinaryStagePublicationBackup,
    OrdinaryStagePublicationConfirmQuery,OrdinaryStagePublicationStatusQuery,OrdinaryStagePublicationPhase as Phase,PreviewLineKind};
const FIRST5:&[u8]=b"export:\n  worker:\n    threads: 4\n    queue-size: 500\n    api-key: unborn-fixture-only\n";
fn pinned()->bool{
    let pin=option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("");
    if std::env::var("GITDOCK_REQUIRE_PINNED_OWNED_TEST").as_deref()==Ok("1"){assert_eq!(pin.len(),64);}pin.len()==64
}
fn native_hash(root:&Path,bytes:&[u8])->String{
    let mut cmd=Command::new(executable());
    for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
    let mut p=cmd.current_dir(root).args(["-c","maintenance.auto=false","-c","gc.auto=0","hash-object","--no-filters","--stdin"]).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_OPTIONAL_LOCKS","0").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    p.stdin.take().unwrap().write_all(bytes).unwrap();let out=p.wait_with_output().unwrap();assert!(out.status.success());String::from_utf8(out.stdout).unwrap().trim().into()
}
fn fixture(fmt:&str,index:bool)->(TempDir,String,Vec<u8>){
    let src=TempDir::new().unwrap();let p=src.path();git(p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
    for(k,v)in[("core.autocrlf","false"),("core.ignorecase","false"),("core.filemode","true")]{git(p,&["config",k,v]);}
    std::fs::write(p.join(".gitignore"),b"build/\n").unwrap();
    std::fs::create_dir(p.join(".git/info")).unwrap();std::fs::write(p.join(".git/info/exclude"),b"local-secret\n").unwrap();
    let mut live=FIRST5.to_vec();live.extend_from_slice(b"    debug: true\n    trace: true\n");std::fs::write(p.join("application.yml"),&live).unwrap();
    if index{
        std::fs::write(p.join("other.txt"),b"retained index\n").unwrap();git(p,&["add","--",".gitignore","other.txt"]);
        std::fs::write(p.join("other.txt"),b"retained live\n").unwrap();
    }
    assert_eq!(p.join(".git/index").exists(),index);assert!(!p.join(".git/refs/heads/main").exists());assert!(!p.join(".git/logs").exists());
    let expected=native_hash(p,FIRST5);(src,expected,live)
}
fn query(staged:&gitdock_core::pb::StagedList)->RawWorktreePrepareQuery{
    RawWorktreePrepareQuery{tree_id:staged.tree_id.clone(),staged_snapshot_id:staged.snapshot_id.clone(),path_key:b"application.yml".to_vec()}
}
fn review(c:&mut Client,staged:&gitdock_core::pb::StagedList,index:bool)->Action{
    let q=query(staged);let reply=c.call(Action::UnbornStagePreview(UnbornStagePreviewQuery{selection:Some(q.clone()),explicitly_read_new_file:true}));
    let Reply::UnbornStagePreview(p)=reply else{panic!("unborn preview {reply:?}")};
    assert_eq!(p.total_rows,7);assert!(p.empty_base&&p.raw_only&&!p.execution_allowed);assert_eq!(p.index_present,index);
    assert_eq!(p.lines[4].kind(),PreviewLineKind::PreviewMasked);assert!(p.lines[4].display_text.is_empty());
    let selected=p.lines.iter().take(5).map(|r|StageEdit{hunk:r.hunk,added:r.added,ordinal:r.ordinal}).collect();
    Action::UnbornStageReview(OrdinaryStagePublicationReviewQuery{selection:Some(OrdinaryStageBuildQuery{selection:Some(q),session_id:p.session_id,total_rows:p.total_rows,selected,confirm_private_candidate:true,confirm_masked_rows:true}),explicitly_review_real_stage:true,explicitly_review_new_blob:true})
}
fn backup(c:&mut Client,v:&OrdinaryStagePublicationReview,vault:&TempDir)->OrdinaryStagePublicationBackup{
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(vault.path(),std::fs::Permissions::from_mode(0o700)).unwrap();
    let q=OrdinaryStagePublicationBackupQuery{tree_id:v.selection.as_ref().unwrap().tree_id.clone(),plan_id:v.plan_id.clone(),vault_directory:vault.path().canonicalize().unwrap().to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true};
    let r=c.call(Action::UnbornStageBackup(q));let Reply::UnbornStageBackup(b)=r else{panic!("unborn backup {r:?}")};assert!(b.independently_verified);b
}
fn confirm(b:&OrdinaryStagePublicationBackup,new_blob:bool)->Action{
    Action::UnbornStageConfirm(OrdinaryStagePublicationConfirmQuery{tree_id:b.tree_id.clone(),plan_id:b.plan_id.clone(),receipt_digest:b.receipt_digest.clone(),challenge:b.challenge.clone(),
        explicitly_confirmed:true,explicitly_recheck_selected:true,explicitly_publish_new_blob:new_blob})
}
fn object_path(oid:&str)->PathBuf{Path::new(".git/objects").join(&oid[..2]).join(&oid[2..])}
#[test]
fn unborn_stage_actual_first_five_of_seven_absent_and_existing_index_both_hashes(){
    for fmt in ["sha1","sha256"]{for index in [false,true]{
        let (source,expected,live)=fixture(fmt,index);let p=source.path();let cache=TempDir::new().unwrap();
        let(mut c,staged)=open_workspace(p,cache.path());let before=snapshot(p);let object=object_path(&expected);
        if !pinned(){assert!(matches!(c.call(Action::UnbornStagePreview(UnbornStagePreviewQuery{selection:Some(query(&staged)),explicitly_read_new_file:true})),Reply::Failure(_)));assert_unchanged(&before,p);continue;}
        let action=review(&mut c,&staged,index);let reply=c.call(action);let Reply::UnbornStageReview(x)=reply else{panic!("unborn review {reply:?}")};
        assert!(x.empty_base);assert_eq!(x.index_present,index);assert_eq!(x.result_lines,5);assert_eq!(x.other_index_records_verified,if index{2}else{0});
        assert_eq!(x.candidate_rows.len(),5);assert_eq!(x.candidate_rows[4].kind(),PreviewLineKind::PreviewMasked);
        let v=x.review.unwrap();assert!(v.head_oid.is_empty()&&v.old_index_oid.is_empty()&&v.new_blob_required&&v.private_index_verified);assert_eq!(v.candidate_oid,expected);assert_eq!(v.selected_edits,5);assert_eq!(v.unselected_edits,2);
        assert_unchanged(&before,p);
        let vault=TempDir::new().unwrap();let b=backup(&mut c,&v,&vault);assert_unchanged(&before,p);
        let bytes=std::fs::read(vault.path().join(&b.backup_relative_path)).unwrap();assert!(bytes.windows(live.len()).any(|w|w==live.as_slice()));
        if index{let old=before.get(Path::new(".git/index")).unwrap().as_ref().unwrap();assert!(bytes.windows(old.len()).any(|w|w==old.as_slice()));}
        assert!(matches!(c.call(confirm(&b,false)),Reply::Failure(_)));assert_unchanged(&before,p);
        let reply=c.call(confirm(&b,true));let Reply::UnbornStageConfirm(result)=reply else{panic!("unborn confirm {reply:?}")};
        assert_eq!(result.phase,Phase::Completed as i32,"{result:?}");
        assert!(result.durable_backup_verified&&result.readback_verified&&result.working_file_retained&&result.new_blob_may_exist&&result.new_blob_verified&&!result.index_only);
        assert_eq!(result.verified_candidate_oid,expected);
        assert_eq!(git(p,&["show",":application.yml"]),FIRST5);assert_eq!(std::fs::read(p.join("application.yml")).unwrap(),live);
        if index{assert_eq!(git(p,&["show",":other.txt"]),b"retained index\n");assert_eq!(std::fs::read(p.join("other.txt")).unwrap(),b"retained live\n");assert_eq!(git(p,&["show",":.gitignore"]),b"build/\n");}
        assert!(!p.join(".git/refs/heads/main").exists());assert!(!p.join(".git/logs").exists());assert_eq!(std::fs::read(p.join(".git/HEAD")).unwrap(),b"ref: refs/heads/main\n");
        let after=snapshot(p);let changed=before.keys().chain(after.keys()).filter(|k|before.get(*k)!=after.get(*k)).cloned().collect::<std::collections::BTreeSet<_>>();
        assert!(changed.iter().all(|k|k==Path::new(".git/index")||k==&object||k==object.parent().unwrap()),"{changed:?}");
        assert!(matches!(c.call(confirm(&b,true)),Reply::Failure(_)));assert_unchanged(&after,p);
        let Reply::UnbornStageStatus(status)=c.call(Action::UnbornStageStatus(OrdinaryStagePublicationStatusQuery{tree_id:b.tree_id,plan_id:b.plan_id}))else{panic!("status")};
        assert_eq!(status.phase,Phase::Completed as i32);assert_unchanged(&after,p);c.close_cleanly();
    }}
}
#[test]
fn unborn_stage_stale_index_mask_rules_and_lock_refuse_no_fallback(){
    if !pinned(){return;}
    for fmt in ["sha1","sha256"]{
        let (source,_,_)=fixture(fmt,false);let p=source.path();let cache=TempDir::new().unwrap();let(mut c,s)=open_workspace(p,cache.path());
        let action=review(&mut c,&s,false);let Action::UnbornStageReview(mut denied)=action.clone()else{panic!("review")};denied.selection.as_mut().unwrap().confirm_masked_rows=false;
        let before=snapshot(p);assert!(matches!(c.call(Action::UnbornStageReview(denied)),Reply::Failure(_)));assert_unchanged(&before,p);assert!(matches!(c.call(action),Reply::Failure(_)));
        let action=review(&mut c,&s,false);let Action::UnbornStageReview(mut forged)=action.clone()else{panic!("review")};forged.selection.as_mut().unwrap().selected[0].ordinal=999;
        assert!(matches!(c.call(Action::UnbornStageReview(forged)),Reply::Failure(_)));assert_unchanged(&before,p);assert!(matches!(c.call(action),Reply::Failure(_)));
        let action=review(&mut c,&s,false);git(p,&["add","--",".gitignore"]);let changed=snapshot(p);
        assert!(matches!(c.call(action),Reply::Failure(_)));assert_unchanged(&changed,p);c.close_cleanly();
        let(mut c,s)=open_workspace(p,cache.path());let action=review(&mut c,&s,true);std::fs::write(p.join(".gitignore"),b"application.yml\n").unwrap();let changed=snapshot(p);
        assert!(matches!(c.call(action),Reply::Failure(_)));assert_unchanged(&changed,p);
        std::fs::write(p.join(".gitignore"),b"build/\n").unwrap();
        let action=review(&mut c,&s,true);let reply=c.call(action);let Reply::UnbornStageReview(x)=reply else{panic!("review {reply:?}")};
        let vault=TempDir::new().unwrap();let b=backup(&mut c,&x.review.unwrap(),&vault);std::fs::write(p.join(".git/index.lock"),b"outside lock").unwrap();let locked=snapshot(p);
        assert!(matches!(c.call(confirm(&b,true)),Reply::Failure(_)));assert_unchanged(&locked,p);
        std::fs::remove_file(p.join(".git/index.lock")).unwrap();let unchanged=snapshot(p);assert!(matches!(c.call(confirm(&b,true)),Reply::Failure(_)));assert_unchanged(&unchanged,p);
        // An independently born HEAD retires the unborn selection; do not
        // reinterpret/replay it as a normal committed staging request.
        let action=review(&mut c,&s,true);git(p,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false","commit","-qm","external first"]);
        let born=snapshot(p);assert!(matches!(c.call(action),Reply::Failure(_)));assert_unchanged(&born,p);c.close_cleanly();
    }
}
#[test]
fn unborn_stage_cancel_after_actual_new_blob_preserves_unknown_and_absent_index(){
    if !pinned(){return;}
    for fmt in ["sha1","sha256"]{
    let (source,expected,live)=fixture(fmt,false);let p=source.path();let cache=TempDir::new().unwrap();let(mut c,s)=open_workspace(p,cache.path());
    let action=review(&mut c,&s,false);let reply=c.call(action);let Reply::UnbornStageReview(x)=reply else{panic!("review {reply:?}")};
    let vault=TempDir::new().unwrap();let b=backup(&mut c,&x.review.unwrap(),&vault);let object=object_path(&expected);
    let id=c.send(confirm(&b,true));let start=std::time::Instant::now();while !p.join(&object).exists(){assert!(start.elapsed()<std::time::Duration::from_secs(120));std::thread::sleep(std::time::Duration::from_millis(1));}
    let cancel=c.send(Action::Cancel(gitdock_core::pb::Cancel{target_request_id:id}));let ack=c.receive();assert_eq!(ack.request_id,cancel);assert!(matches!(ack.result,Some(Reply::Cancel(v))if v.accepted));
    let response=c.receive();assert_eq!(response.request_id,id);let Some(Reply::UnbornStageConfirm(status))=response.result else{panic!("typed terminal result {response:?}")};
    assert_eq!(status.phase,Phase::Unknown as i32,"{status:?}");assert!(status.new_blob_may_exist&&!status.readback_verified&&!status.new_blob_verified);
    assert!(!p.join(".git/index").exists());assert!(!p.join(".git/refs/heads/main").exists());assert!(!p.join(".git/logs").exists());
    assert_eq!(std::fs::read(p.join("application.yml")).unwrap(),live);assert_eq!(git(p,&["cat-file","blob",&expected]),FIRST5);
    let after=snapshot(p);assert!(matches!(c.call(confirm(&b,true)),Reply::Failure(_)));assert_unchanged(&after,p);c.close_cleanly();
    }
}

// FLOW-01 boundary integration: same real ordinary repository for each leg.
// The current strict profile cannot stage the dotfile and refuses a
// fourth root member. This is intentionally NOT original complete flow
// acceptance; the narrowed fixture now verifies 4 staged / 7 live and 21
// additions, but cannot claim actual hook execution or full 4-candidate UX. The narrowed three-file
// leg pre-stages only the shared rule using fixture Git, never a product fallback.
#[test]
fn unborn_stage_flow01_partial_real_chain_both_formats(){
    use gitdock_core::pb::{self,OrdinaryIgnoreCreatePrepare,OrdinaryIgnoreCreateConfirm,OrdinaryUnstageLinesPreviewQuery};
    use std::os::unix::fs::PermissionsExt;
    if !pinned(){return;}
    const README:&[u8]=b"# Fixture\n01\n02\n03\n04\n05\n06\n07\n08\n09\n10\n11\n12\n13\n14\n15\n";
    const RULE:&[u8]=b"/local.properties\n";
    const SECRET:&[u8]=b"unborn-fixture-only";
    fn no_secret<M:Message>(m:&M){assert!(!m.encode_to_vec().windows(SECRET.len()).any(|w|w==SECRET));}
    fn same_generation(c:&mut Client,generation:u64,action:Action)->Reply{
        c.id+=1;let id=c.id;let bytes=Request{request_id:id,generation,action:Some(action)}.encode_to_vec();
        let w=c.child.stdin.as_mut().unwrap();w.write_all(&(bytes.len() as u32).to_be_bytes()).unwrap();w.write_all(&bytes).unwrap();w.flush().unwrap();
        let r=c.receive();assert_eq!((r.request_id,r.generation),(id,generation));r.result.unwrap()
    }
    fn staged(c:&mut Client,tree:&str)->pb::StagedList{
        let r=c.call(Action::Staged(StagedQuery{tree_id:tree.into()}));let Reply::Staged(s)=r else{panic!("fresh staged summary {r:?}")};s
    }
    fn stage(c:&mut Client,staged:&pb::StagedList,path:&str,n:usize,total:usize,p:&Path,wanted:&[u8]){
        let q=RawWorktreePrepareQuery{tree_id:staged.tree_id.clone(),staged_snapshot_id:staged.snapshot_id.clone(),path_key:path.as_bytes().to_vec()};
        let r=c.call(Action::UnbornStagePreview(UnbornStagePreviewQuery{selection:Some(q.clone()),explicitly_read_new_file:true}));
        let Reply::UnbornStagePreview(preview)=r else{panic!("actual staged preview {r:?}")};assert_eq!(preview.total_rows as usize,total);no_secret(&preview);
        let selected=preview.lines.iter().take(n).map(|r|StageEdit{hunk:r.hunk,added:r.added,ordinal:r.ordinal}).collect();
        let before=snapshot(p);let r=c.call(Action::UnbornStageReview(OrdinaryStagePublicationReviewQuery{selection:Some(OrdinaryStageBuildQuery{selection:Some(q),session_id:preview.session_id,total_rows:preview.total_rows,selected,confirm_private_candidate:true,confirm_masked_rows:path=="application.yml"}),explicitly_review_real_stage:true,explicitly_review_new_blob:true}));
        let Reply::UnbornStageReview(v)=r else{panic!("actual staged review {r:?}")};assert_eq!(v.result_lines as usize,n);no_secret(&v);let v=v.review.unwrap();assert!(v.private_index_verified&&v.new_blob_required);assert_unchanged(&before,p);
        let vault=TempDir::new().unwrap();let b=backup(c,&v,&vault);assert_unchanged(&before,p);no_secret(&b);
        let Reply::UnbornStageConfirm(done)=c.call(confirm(&b,true))else{panic!("actual staging confirmation")};
        assert_eq!(done.phase,Phase::Completed as i32,"{done:?}");assert!(done.new_blob_verified&&done.readback_verified&&done.working_file_retained&&done.durable_backup_verified);no_secret(&done);
        assert_eq!(git(p,&["show",&format!(":{path}")]),wanted);assert!(!p.join(".git/refs/heads/main").exists());
    }
    for fmt in ["sha1","sha256"]{for fourth in [true,false]{
        let (source,_,live)=fixture(fmt,false);let p=source.path();std::fs::write(p.join("README.md"),README).unwrap();
        if fourth{std::fs::remove_file(p.join(".gitignore")).unwrap();std::fs::write(p.join("local.properties"),b"fixture local only\n").unwrap();}
        else{std::fs::write(p.join(".gitignore"),RULE).unwrap();}
        let cache=TempDir::new().unwrap();let(mut c,s)=open_workspace(p,cache.path());let tree=s.tree_id.clone();
        if fourth{
            // GD218 requires a physical source index. Establish it through
            // the real selected README staging route, not native fixture add.
            stage(&mut c,&s,"README.md",16,16,p,README);
            let vault=TempDir::new().unwrap();std::fs::set_permissions(vault.path(),std::fs::Permissions::from_mode(0o700)).unwrap();
            let before=snapshot(p);let r=c.call(Action::OrdinaryIgnoreCreatePrepare(OrdinaryIgnoreCreatePrepare{tree_id:tree.clone(),literal_path:"local.properties".into(),vault_path:vault.path().canonicalize().unwrap().to_str().unwrap().into(),explicitly_approve_vault:true,missing_shared_only:true}));
            let Reply::OrdinaryIgnoreCreatePrepare(plan)=r else{panic!("actual shared rule review {r:?}")};assert_eq!(plan.exact_rule,"/local.properties\n");assert!(!plan.selected_tracked&&plan.independent_absence_restore&&plan.private_match_verified);assert_unchanged(&before,p);
            let Reply::OrdinaryIgnoreCreateConfirm(done)=c.call(Action::OrdinaryIgnoreCreateConfirm(OrdinaryIgnoreCreateConfirm{tree_id:tree.clone(),plan_id:plan.plan_id,receipt_digest:plan.receipt_digest,challenge:plan.challenge,explicitly_confirmed:true,missing_shared_only:true}))else{panic!("actual shared rule creation")};
            assert_eq!(done.status,"completed");assert!(done.real_match_verified&&done.only_shared_rule_added);assert_eq!(std::fs::read(p.join(".gitignore")).unwrap(),RULE);
        }
        let s=staged(&mut c,&tree);let before=snapshot(p);
        assert!(matches!(c.call(Action::UnbornStagePreview(UnbornStagePreviewQuery{selection:Some(RawWorktreePrepareQuery{tree_id:tree.clone(),staged_snapshot_id:s.snapshot_id,path_key:b".gitignore".to_vec()}),explicitly_read_new_file:true})),Reply::Failure(_)));assert_unchanged(&before,p);
        // Explicit disposable test-preparation boundary, not product action.
        // The ordinary shared-rule writer only creates the file; it never stages it.
        git(p,&["add","--",".gitignore"]);c.close_cleanly();let(mut c,s)=open_workspace(p,cache.path());let tree=s.tree_id.clone();
        let s=if fourth{s}else{stage(&mut c,&s,"README.md",16,16,p,README);staged(&mut c,&tree)};
        stage(&mut c,&s,"application.yml",5,7,p,FIRST5);
        assert_eq!(std::fs::read(p.join("application.yml")).unwrap(),live);assert_eq!(git(p,&["ls-files","-z"]),b".gitignore\0README.md\0application.yml\0");
        let before=snapshot(p);let r=c.call(Action::OrdinaryUnstageLinesPreview(OrdinaryUnstageLinesPreviewQuery{tree_id:tree.clone(),path_key:b"application.yml".to_vec(),explicitly_read_selected:true}));
        assert!(matches!(r,Reply::Failure(_)),"unborn unstage must not fall back to a committed HEAD");assert_unchanged(&before,p);
        // Explicit new unborn-only route removes exactly the fifth staged row.
        let q=removal(&mut c,&tree);let Reply::UnbornUnstageReview(removal_plan)=c.call(Action::UnbornUnstageReview(q))else{panic!("flow actual selected removal")};assert_eq!(removal_plan.result_lines,4);let removal_vault=TempDir::new().unwrap();let receipt=removal_backup(&mut c,&removal_plan.review.unwrap(),&removal_vault);
        let Reply::UnbornUnstageConfirm(removed)=c.call(removal_confirm(&receipt,true))else{panic!("flow actual removal confirm")};assert_eq!(removed.phase,Phase::Completed as i32);assert!(removed.new_blob_verified&&removed.working_file_retained&&removed.readback_verified);assert_eq!(git(p,&["show",":application.yml"]),FIRST4);assert_eq!(std::fs::read(p.join("application.yml")).unwrap(),live);
        let before=snapshot(p);
        let mut q=pb::OrdinaryFirstMultiPlanRequest{tree_id:tree.clone(),path_keys:vec![b".gitignore".to_vec(),b"README.md".to_vec(),b"application.yml".to_vec()],author_name:"Fixture Author".into(),author_email:"fixture@example.invalid".into(),message:"first rejected title".into(),explicitly_all_staged:true,explicitly_private_backup:true,explicitly_preserve_live:true};
        let hook=p.join(".git/hooks/commit-msg");std::fs::create_dir(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook,b"#!/bin/sh\nprintf ran > HOOK_RAN\ntest \"$(cat \"$1\")\" != 'first rejected title'\n").unwrap();std::fs::set_permissions(&hook,std::fs::Permissions::from_mode(0o700)).unwrap();
        let guarded=snapshot(p);let r=c.call(Action::OrdinaryFirstMultiPlan(q.clone()));assert!(matches!(r,Reply::Failure(_)));assert_unchanged(&guarded,p);assert!(!p.join("HOOK_RAN").exists()&&!p.join(".git/refs/heads/main").exists());
        // Fixture operator removes unsupported hook explicitly. It was not run,
        // nor bypassed by the product. This is not corrected-hook execution.
        std::fs::remove_file(&hook).unwrap();std::fs::remove_dir(hook.parent().unwrap()).unwrap();assert_unchanged(&before,p);
        q.message="corrected fixture title".into();let plan_generation=c.id+1;let r=c.call(Action::OrdinaryFirstMultiPlan(q.clone()));
        if fourth{assert!(matches!(r,Reply::Failure(_)));assert_unchanged(&before,p);assert_eq!(std::fs::read(p.join("local.properties")).unwrap(),b"fixture local only\n");c.close_cleanly();continue;}
        let Reply::OrdinaryFirstMultiPlan(plan)=r else{panic!("narrowed actual multi plan {r:?}")};no_secret(&plan);assert!(plan.explicit_multi_scope&&plan.independently_restored&&plan.source_unchanged&&plan.publication_authorized);assert_eq!(plan.members.len(),3);assert_unchanged(&before,p);
        let selected=plan.members.iter().find(|m|m.path_key==b"application.yml").unwrap();assert!(selected.live_differs);assert_eq!(selected.staged_bytes,FIRST4.len() as u64);assert_eq!(selected.live_bytes,live.len() as u64);
        let raw=std::fs::read(p.join(".git/index")).unwrap();let confirm=pb::OrdinaryFirstConfirmRequest{tree_id:tree,vault_id:plan.vault_id.clone(),plan_id:plan.plan_id,receipt_digest:plan.receipt_digest,challenge:plan.challenge,explicitly_confirmed:true};
        let r=same_generation(&mut c,plan_generation,Action::OrdinaryFirstMultiConfirm(confirm.clone()));let Reply::OrdinaryFirstMultiConfirm(done)=r else{panic!("narrowed actual multi confirm {r:?}")};
        assert_eq!(done.state,pb::FirstCommitTaskState::Completed as i32,"{done:?}");assert_eq!(done.verified_commit_oid,plan.candidate_oid);no_secret(&done);
        assert_eq!(git(p,&["rev-list","--count","HEAD"]),b"1\n");assert_eq!(git(p,&["show","HEAD:application.yml"]),FIRST4);assert_eq!(git(p,&["show","HEAD:README.md"]),README);assert_eq!(git(p,&["show","HEAD:.gitignore"]),RULE);
        assert_eq!(git(p,&["ls-tree","--name-only","-z","HEAD"]),b".gitignore\0README.md\0application.yml\0");
        assert_eq!(git(p,&["show","--numstat","--format=","HEAD"]),b"1\t0\t.gitignore\n16\t0\tREADME.md\n4\t0\tapplication.yml\n");assert_eq!(std::fs::read(p.join("application.yml")).unwrap(),live);assert_eq!(std::fs::read(p.join(".git/index")).unwrap(),raw);
        assert_eq!(git(p,&["for-each-ref","--format=%(refname)"]),b"refs/heads/main\n");assert!(git(p,&["remote"]).is_empty());
        let after=snapshot(p);let r=same_generation(&mut c,plan_generation,Action::OrdinaryFirstMultiConfirm(confirm));assert!(matches!(r,Reply::OrdinaryFirstMultiConfirm(v)if v.task_id==done.task_id));assert_unchanged(&after,p);
        c.close_cleanly();let retained=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-first-{}",plan.vault_id));std::fs::remove_dir_all(retained).unwrap();
    }}
}

// Actual unborn 5→4 from the application's own prior 7→5 publication.
// No fixture object preload, no whole-file fallback, no source worktree edit.
const FIRST4:&[u8]=b"export:\n  worker:\n    threads: 4\n    queue-size: 500\n";
fn stage_five(c:&mut Client,s:&gitdock_core::pb::StagedList,vault:&TempDir){
    let action=review(c,s,true);let Reply::UnbornStageReview(x)=c.call(action)else{panic!("prior stage review")};let b=backup(c,&x.review.unwrap(),vault);
    let Reply::UnbornStageConfirm(done)=c.call(confirm(&b,true))else{panic!("prior stage publication")};assert_eq!(done.phase,Phase::Completed as i32);
}
fn removal(c:&mut Client,tree:&str)->OrdinaryStagePublicationReviewQuery{
    let Reply::Staged(s)=c.call(Action::Staged(StagedQuery{tree_id:tree.into()}))else{panic!("fresh staging")};let q=query(&s);
    let r=c.call(Action::UnbornUnstagePreview(gitdock_core::pb::UnbornUnstagePreviewQuery{selection:Some(q.clone()),explicitly_read_staged_and_live:true}));
    let Reply::UnbornUnstagePreview(p)=r else{panic!("actual removal preview {r:?}")};assert_eq!(p.total_rows,5);assert!(p.index_present&&p.empty_base&&p.raw_only&&!p.execution_allowed);assert_eq!(p.lines[4].kind(),PreviewLineKind::PreviewMasked);assert!(p.lines[4].display_text.is_empty());
    let row=&p.lines[4];let selected=vec![StageEdit{hunk:row.hunk,added:row.added,ordinal:row.ordinal}];
    OrdinaryStagePublicationReviewQuery{selection:Some(OrdinaryStageBuildQuery{selection:Some(q),session_id:p.session_id,total_rows:p.total_rows,selected,confirm_private_candidate:true,confirm_masked_rows:true}),explicitly_review_real_stage:true,explicitly_review_new_blob:true}
}
fn removal_backup(c:&mut Client,v:&OrdinaryStagePublicationReview,vault:&TempDir)->OrdinaryStagePublicationBackup{
    use std::os::unix::fs::PermissionsExt;std::fs::set_permissions(vault.path(),std::fs::Permissions::from_mode(0o700)).unwrap();
    let q=OrdinaryStagePublicationBackupQuery{tree_id:v.selection.as_ref().unwrap().tree_id.clone(),plan_id:v.plan_id.clone(),vault_directory:vault.path().canonicalize().unwrap().to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true};
    assert!(matches!(c.call(Action::UnbornStageBackup(q.clone())),Reply::Failure(_)));let r=c.call(Action::UnbornUnstageBackup(q));let Reply::UnbornUnstageBackup(b)=r else{panic!("removal backup {r:?}")};assert!(b.independently_verified);b
}
fn removal_confirm(b:&OrdinaryStagePublicationBackup,new_blob:bool)->Action{
    let Action::UnbornStageConfirm(q)=confirm(b,new_blob)else{unreachable!()};Action::UnbornUnstageConfirm(q)
}
#[test]
fn unborn_stage_selected_unstage_exact_four_of_five_both_hashes(){
    if !pinned(){return;}
    for fmt in ["sha1","sha256"]{
        let (source,old_oid,live)=fixture(fmt,true);let p=source.path();let cache=TempDir::new().unwrap();let(mut c,s)=open_workspace(p,cache.path());let tree=s.tree_id.clone();let stage_vault=TempDir::new().unwrap();stage_five(&mut c,&s,&stage_vault);
        let expected=native_hash(p,FIRST4);let object=object_path(&expected);assert!(!p.join(&object).exists());let before=snapshot(p);
        let mut q=removal(&mut c,&tree);q.selection.as_mut().unwrap().confirm_masked_rows=false;assert!(matches!(c.call(Action::UnbornUnstageReview(q)),Reply::Failure(_)));assert_unchanged(&before,p);
        let q=removal(&mut c,&tree);assert!(matches!(c.call(Action::UnbornStageReview(q.clone())),Reply::Failure(_)));assert!(matches!(c.call(Action::UnbornUnstageReview(q)),Reply::Failure(_)));assert_unchanged(&before,p);
        let q=removal(&mut c,&tree);let r=c.call(Action::UnbornUnstageReview(q));let Reply::UnbornUnstageReview(x)=r else{panic!("removal review {r:?}")};assert_eq!(x.result_lines,4);assert_eq!(x.other_index_records_verified,2);assert_eq!(x.candidate_rows.len(),4);
        let v=x.review.unwrap();assert_eq!(v.old_index_oid,old_oid);assert_eq!(v.candidate_oid,expected);assert_eq!(v.selected_edits,1);assert_eq!(v.unselected_edits,4);assert!(v.head_oid.is_empty()&&v.private_index_verified&&v.new_blob_required);assert_unchanged(&before,p);
        let vault=TempDir::new().unwrap();let b=removal_backup(&mut c,&v,&vault);assert_unchanged(&before,p);let bytes=std::fs::read(vault.path().join(&b.backup_relative_path)).unwrap();
        assert!(bytes.windows(FIRST5.len()).any(|w|w==FIRST5)&&bytes.windows(FIRST4.len()).any(|w|w==FIRST4)&&bytes.windows(live.len()).any(|w|w==live));let raw=before.get(Path::new(".git/index")).unwrap().as_ref().unwrap();assert!(bytes.windows(raw.len()).any(|w|w==raw));
        assert!(matches!(c.call(confirm(&b,true)),Reply::Failure(_)));assert!(matches!(c.call(removal_confirm(&b,false)),Reply::Failure(_)));assert_unchanged(&before,p);
        let r=c.call(removal_confirm(&b,true));let Reply::UnbornUnstageConfirm(done)=r else{panic!("actual removal confirm {r:?}")};assert_eq!(done.phase,Phase::Completed as i32,"{done:?}");assert!(done.new_blob_may_exist&&done.new_blob_verified&&done.working_file_retained&&done.readback_verified&&done.durable_backup_verified&&!done.index_only);assert_eq!(done.verified_candidate_oid,expected);
        assert_eq!(git(p,&["show",":application.yml"]),FIRST4);assert_eq!(git(p,&["cat-file","blob",&old_oid]),FIRST5);assert_eq!(std::fs::read(p.join("application.yml")).unwrap(),live);assert_eq!(git(p,&["show",":other.txt"]),b"retained index\n");assert_eq!(std::fs::read(p.join("other.txt")).unwrap(),b"retained live\n");assert_eq!(git(p,&["show",":.gitignore"]),b"build/\n");assert!(!p.join(".git/refs/heads/main").exists()&&!p.join(".git/logs").exists());
        let after=snapshot(p);assert!(before.keys().chain(after.keys()).filter(|k|before.get(*k)!=after.get(*k)).all(|k|k==Path::new(".git/index")||k==&object||k==object.parent().unwrap()));assert!(matches!(c.call(removal_confirm(&b,true)),Reply::Failure(_)));assert_unchanged(&after,p);
        let Reply::UnbornUnstageStatus(status)=c.call(Action::UnbornUnstageStatus(OrdinaryStagePublicationStatusQuery{tree_id:b.tree_id,plan_id:b.plan_id}))else{panic!("actual removal status")};assert_eq!(status.phase,Phase::Completed as i32);assert_unchanged(&after,p);c.close_cleanly();
    }
}
#[test]
fn unborn_stage_selected_unstage_rejects_stale_and_foreign_lock_both_hashes(){
    if !pinned(){return;}
    for fmt in ["sha1","sha256"]{
        let(source,_,live)=fixture(fmt,true);let p=source.path();let cache=TempDir::new().unwrap();let(mut c,s)=open_workspace(p,cache.path());let tree=s.tree_id.clone();let stage_vault=TempDir::new().unwrap();stage_five(&mut c,&s,&stage_vault);
        let q=removal(&mut c,&tree);let mut forged=q.clone();forged.selection.as_mut().unwrap().selected[0].ordinal=999;let before=snapshot(p);assert!(matches!(c.call(Action::UnbornUnstageReview(forged)),Reply::Failure(_)));assert_unchanged(&before,p);assert!(matches!(c.call(Action::UnbornUnstageReview(q)),Reply::Failure(_)));
        let q=removal(&mut c,&tree);std::fs::write(p.join("application.yml"),b"later edit\n").unwrap();let changed=snapshot(p);assert!(matches!(c.call(Action::UnbornUnstageReview(q)),Reply::Failure(_)));assert_unchanged(&changed,p);std::fs::write(p.join("application.yml"),&live).unwrap();
        let q=removal(&mut c,&tree);let Reply::UnbornUnstageReview(x)=c.call(Action::UnbornUnstageReview(q))else{panic!("fresh removal review")};let vault=TempDir::new().unwrap();let b=removal_backup(&mut c,&x.review.unwrap(),&vault);std::fs::write(p.join(".git/index.lock"),b"foreign lock").unwrap();let locked=snapshot(p);assert!(matches!(c.call(removal_confirm(&b,true)),Reply::Failure(_)));assert_unchanged(&locked,p);std::fs::remove_file(p.join(".git/index.lock")).unwrap();let after=snapshot(p);assert!(matches!(c.call(removal_confirm(&b,true)),Reply::Failure(_)));assert_unchanged(&after,p);c.close_cleanly();
    }
}
#[test]
fn unborn_stage_selected_unstage_cancel_after_object_is_unknown_both_hashes(){
    if !pinned(){return;}
    for fmt in ["sha1","sha256"]{
        let(source,_,live)=fixture(fmt,true);let p=source.path();let cache=TempDir::new().unwrap();let(mut c,s)=open_workspace(p,cache.path());let tree=s.tree_id.clone();let stage_vault=TempDir::new().unwrap();stage_five(&mut c,&s,&stage_vault);
        let before=snapshot(p);let expected=native_hash(p,FIRST4);let object=object_path(&expected);let q=removal(&mut c,&tree);let Reply::UnbornUnstageReview(x)=c.call(Action::UnbornUnstageReview(q))else{panic!("fresh removal review")};let vault=TempDir::new().unwrap();let b=removal_backup(&mut c,&x.review.unwrap(),&vault);
        let id=c.send(removal_confirm(&b,true));let start=std::time::Instant::now();while !p.join(&object).exists(){assert!(start.elapsed()<std::time::Duration::from_secs(120));std::thread::sleep(std::time::Duration::from_millis(1));}
        let cancel=c.send(Action::Cancel(Cancel{target_request_id:id}));let ack=c.receive();assert_eq!(ack.request_id,cancel);assert!(matches!(ack.result,Some(Reply::Cancel(v))if v.accepted));let response=c.receive();assert_eq!(response.request_id,id);let Some(Reply::UnbornUnstageConfirm(out))=response.result else{panic!("typed terminal {response:?}")};assert_eq!(out.phase,Phase::Unknown as i32);assert!(out.new_blob_may_exist&&!out.new_blob_verified&&!out.readback_verified);
        assert_eq!(git(p,&["show",":application.yml"]),FIRST5);assert_eq!(git(p,&["cat-file","blob",&expected]),FIRST4);assert_eq!(std::fs::read(p.join("application.yml")).unwrap(),live);assert!(!p.join(".git/refs/heads/main").exists()&&!p.join(".git/logs").exists());let after=snapshot(p);assert!(before.keys().chain(after.keys()).filter(|k|before.get(*k)!=after.get(*k)).all(|k|k==&object||k==object.parent().unwrap()));
        assert!(matches!(c.call(removal_confirm(&b,true)),Reply::Failure(_)));assert_unchanged(&after,p);c.close_cleanly();
    }
}

#[test]
fn unborn_shared_rule_actual_gd218_to_gd219_both_hashes_and_existing_index(){
    use gitdock_core::pb::{UnbornSharedRuleReviewQuery,OrdinaryIgnoreCreatePrepare,OrdinaryIgnoreCreateConfirm};
    use std::os::unix::fs::PermissionsExt;
    for fmt in ["sha1","sha256"]{
        let source=TempDir::new().unwrap();let p=source.path();git(p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
        for(k,v)in[("core.autocrlf","false"),("core.ignorecase","false"),("core.filemode","true")]{git(p,&["config",k,v]);}
        std::fs::write(p.join("local.properties"),b"local config\n").unwrap();std::fs::write(p.join("README.md"),b"first staged member\n").unwrap();git(p,&["add","README.md"]);
        let cache=TempDir::new().unwrap();let(mut c,s)=open_workspace(p,cache.path());let before=snapshot(p);let create_vault=TempDir::new().unwrap();std::fs::set_permissions(create_vault.path(),std::fs::Permissions::from_mode(0o700)).unwrap();
        let create=OrdinaryIgnoreCreatePrepare{tree_id:s.tree_id.clone(),literal_path:"local.properties".into(),vault_path:create_vault.path().canonicalize().unwrap().to_str().unwrap().into(),explicitly_approve_vault:true,missing_shared_only:true};
        let reply=c.call(Action::OrdinaryIgnoreCreatePrepare(create));if !pinned(){assert!(matches!(reply,Reply::Failure(_)));assert_unchanged(&before,p);continue;}
        let Reply::OrdinaryIgnoreCreatePrepare(plan)=reply else{panic!("actual GD218 create backup {reply:?}")};assert!(plan.private_match_verified&&plan.independent_absence_restore);
        let confirm_rule=OrdinaryIgnoreCreateConfirm{tree_id:s.tree_id.clone(),plan_id:plan.plan_id,receipt_digest:plan.receipt_digest,challenge:plan.challenge,explicitly_confirmed:true,missing_shared_only:true};
        let Reply::OrdinaryIgnoreCreateConfirm(result)=c.call(Action::OrdinaryIgnoreCreateConfirm(confirm_rule))else{panic!("actual GD218 create")};assert_eq!(result.status,"completed");assert!(result.real_match_verified&&result.only_shared_rule_added);
        let rule=b"/local.properties\n";assert_eq!(std::fs::read(p.join(".gitignore")).unwrap(),rule);assert_eq!(std::fs::metadata(p.join(".gitignore")).unwrap().permissions().mode()&0o777,0o600);
        let mut expected=before;expected.insert(PathBuf::from(".gitignore"),Some(rule.to_vec()));assert_unchanged(&expected,p);
        let Reply::Staged(s)=c.call(Action::Staged(StagedQuery{tree_id:s.tree_id}))else{panic!("fresh staged receipt")};
        let fixed=RawWorktreePrepareQuery{tree_id:s.tree_id.clone(),staged_snapshot_id:s.snapshot_id.clone(),path_key:b".gitignore".to_vec()};
        // Generic selected-new-file path stays blocked for all dotfiles.
        assert!(matches!(c.call(Action::UnbornStagePreview(UnbornStagePreviewQuery{selection:Some(fixed),explicitly_read_new_file:true})),Reply::Failure(_)));assert_unchanged(&expected,p);
        let req=UnbornSharedRuleReviewQuery{tree_id:s.tree_id.clone(),staged_snapshot_id:s.snapshot_id.clone(),literal_path:"local.properties".into(),explicitly_read_shared_rule:true,explicitly_review_new_blob:true};
        let mut bad=req.clone();bad.explicitly_read_shared_rule=false;assert!(matches!(c.call(Action::UnbornSharedRuleReview(bad)),Reply::Failure(_)));
        let mut bad=req.clone();bad.literal_path="README.md".into();assert!(matches!(c.call(Action::UnbornSharedRuleReview(bad)),Reply::Failure(_)));
        let mut bad=req.clone();bad.literal_path="*".into();assert!(matches!(c.call(Action::UnbornSharedRuleReview(bad)),Reply::Failure(_)));
        assert_unchanged(&expected,p);
        let reply=c.call(Action::UnbornSharedRuleReview(req.clone()));let Reply::UnbornSharedRuleReview(v)=reply else{panic!("actual shared rule {reply:?}")};assert!(v.actual_rule_verified&&v.private_match_verified&&v.shared_file_not_ignored&&!v.execution_allowed);assert_eq!(v.exact_rule.as_bytes(),rule);
        let candidate=v.candidate.unwrap();assert_eq!(candidate.result_lines,1);assert_eq!(candidate.other_index_records_verified,1);assert_eq!(candidate.result_bytes,rule.len() as u32);
        let review=candidate.review.unwrap();assert_eq!(review.selection.as_ref().unwrap().path_key,b".gitignore");assert_eq!(review.selected_edits,1);assert_eq!(review.unselected_edits,0);assert!(review.new_blob_required);let oid=native_hash(p,rule);assert_eq!(review.candidate_oid,oid);assert_unchanged(&expected,p);
        let stale_vault=TempDir::new().unwrap();
        // Existing removal authorization may never consume an exact shared-rule addition plan.
        std::fs::set_permissions(stale_vault.path(),std::fs::Permissions::from_mode(0o700)).unwrap();
        let wrong=OrdinaryStagePublicationBackupQuery{tree_id:s.tree_id.clone(),plan_id:review.plan_id.clone(),vault_directory:stale_vault.path().canonicalize().unwrap().to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true};
        assert!(matches!(c.call(Action::UnbornUnstageBackup(wrong)),Reply::Failure(_)));assert!(std::fs::read_dir(stale_vault.path()).unwrap().next().is_none());assert_unchanged(&expected,p);
        let b=backup(&mut c,&review,&stale_vault);let Action::UnbornStageConfirm(wrong)=confirm(&b,true)else{panic!("typed addition")};assert!(matches!(c.call(Action::UnbornUnstageConfirm(wrong)),Reply::Failure(_)));assert_unchanged(&expected,p);std::fs::write(p.join(".gitignore"),b"/README.md\n").unwrap();let changed=snapshot(p);assert!(matches!(c.call(confirm(&b,true)),Reply::Failure(_)));assert_unchanged(&changed,p);
        std::fs::write(p.join(".gitignore"),rule).unwrap();assert_unchanged(&expected,p);assert!(matches!(c.call(confirm(&b,true)),Reply::Failure(_)));
        let Reply::UnbornSharedRuleReview(v)=c.call(Action::UnbornSharedRuleReview(req.clone()))else{panic!("fresh shared candidate")};let review=v.candidate.unwrap().review.unwrap();let vault=TempDir::new().unwrap();let b=backup(&mut c,&review,&vault);
        let raw=std::fs::read(vault.path().join(&b.backup_relative_path)).unwrap();assert!(raw.windows(rule.len()).any(|w|w==rule));let original=expected.get(Path::new(".git/index")).unwrap().as_ref().unwrap();assert!(raw.windows(original.len()).any(|w|w==original.as_slice()));assert_unchanged(&expected,p);
        assert!(matches!(c.call(confirm(&b,false)),Reply::Failure(_)));assert_unchanged(&expected,p);
        let response=c.call(confirm(&b,true));let Reply::UnbornStageConfirm(v)=response else{panic!("actual shared rule publication {response:?}")};assert_eq!(v.phase,Phase::Completed as i32,"{v:?}");assert!(v.durable_backup_verified&&v.readback_verified&&v.working_file_retained&&v.new_blob_verified);assert_eq!(v.verified_candidate_oid,oid);
        assert_eq!(git(p,&["show",":.gitignore"]),rule);assert_eq!(git(p,&["show",":README.md"]),b"first staged member\n");assert_eq!(std::fs::read(p.join(".gitignore")).unwrap(),rule);assert_eq!(std::fs::metadata(p.join(".gitignore")).unwrap().permissions().mode()&0o777,0o600);
        let after=snapshot(p);let obj=object_path(&oid);let changed=expected.keys().chain(after.keys()).filter(|k|expected.get(*k)!=after.get(*k)).cloned().collect::<std::collections::BTreeSet<_>>();assert!(changed.iter().all(|k|k==Path::new(".git/index")||k==&obj||k==obj.parent().unwrap()),"{changed:?}");
        assert!(!p.join(".git/refs/heads/main").exists());assert!(matches!(c.call(confirm(&b,true)),Reply::Failure(_)));assert_unchanged(&after,p);
    }
}
#[test]
fn unborn_shared_rule_rejects_alias_ignored_unsafe_and_protected_mode_stale(){
    use gitdock_core::pb::UnbornSharedRuleReviewQuery;
    use std::os::unix::fs::PermissionsExt;
    if !pinned(){return;}
    for fmt in ["sha1","sha256"]{
        let (source,_,_)=fixture(fmt,false);let p=source.path();let cache=TempDir::new().unwrap();let(mut c,s)=open_workspace(p,cache.path());
        let req=UnbornSharedRuleReviewQuery{tree_id:s.tree_id.clone(),staged_snapshot_id:s.snapshot_id.clone(),literal_path:"local.properties".into(),explicitly_read_shared_rule:true,explicitly_review_new_blob:true};
        for (rule,mode) in [(b"/local.properties\r\n".as_slice(),0o600),(b"/local.properties\n!foo\n".as_slice(),0o600),(b"/local.properties\n".as_slice(),0o755)]{
            std::fs::write(p.join(".gitignore"),rule).unwrap();std::fs::set_permissions(p.join(".gitignore"),std::fs::Permissions::from_mode(mode)).unwrap();let before=snapshot(p);assert!(matches!(c.call(Action::UnbornSharedRuleReview(req.clone())),Reply::Failure(_)));assert_unchanged(&before,p);
        }
        std::fs::write(p.join(".gitignore"),b"/local.properties\n").unwrap();std::fs::set_permissions(p.join(".gitignore"),std::fs::Permissions::from_mode(0o600)).unwrap();
        std::fs::write(p.join(".GITIGNORE"),b"alias\n").unwrap();let before=snapshot(p);assert!(matches!(c.call(Action::UnbornSharedRuleReview(req.clone())),Reply::Failure(_)));assert_unchanged(&before,p);std::fs::remove_file(p.join(".GITIGNORE")).unwrap();
        std::fs::write(p.join(".git/info/exclude"),b".gitignore\n").unwrap();let before=snapshot(p);assert!(matches!(c.call(Action::UnbornSharedRuleReview(req.clone())),Reply::Failure(_)));assert_unchanged(&before,p);
        std::fs::write(p.join(".git/info/exclude"),b"local-secret\n").unwrap();let Reply::UnbornSharedRuleReview(v)=c.call(Action::UnbornSharedRuleReview(req))else{panic!("actual absent index exact rule")};let review=v.candidate.unwrap();assert!(!review.index_present);let vault=TempDir::new().unwrap();let b=backup(&mut c,&review.review.unwrap(),&vault);
        std::fs::set_permissions(p.join(".gitignore"),std::fs::Permissions::from_mode(0o644)).unwrap();let before=snapshot(p);assert!(matches!(c.call(confirm(&b,true)),Reply::Failure(_)));assert_unchanged(&before,p);assert!(!p.join(".git/index").exists());
    }
}

#[test]
fn ordinary_first_four_exact_ignored_member_and_mode_both_hashes(){exercise_first_four_then_followon(false);}
#[test]
fn ordinary_born_four_immediate_followon_both_hashes(){exercise_first_four_then_followon(true);}
fn exercise_first_four_then_followon(follow_on:bool){
    use gitdock_core::pb::{self,OrdinaryFirstFourPlanRequest,OrdinaryIgnoreCreatePrepare,OrdinaryIgnoreCreateConfirm,UnbornSharedRuleReviewQuery};
    use std::os::unix::fs::{PermissionsExt,MetadataExt};
    if !pinned(){return;}
    const RULE:&[u8]=b"/local.properties\n";
    const README:&[u8]=b"# Fixture\n01\n02\n03\n04\n05\n06\n07\n08\n09\n10\n11\n12\n13\n14\n15\n";
    const KEPT:&[u8]=b"fixture-only-private-ignored-content\n";
    fn same_gen(c:&mut Client,generation:u64,action:Action)->Reply{
        c.id+=1;let id=c.id;let bytes=Request{request_id:id,generation,action:Some(action)}.encode_to_vec();let w=c.child.stdin.as_mut().unwrap();w.write_all(&(bytes.len() as u32).to_be_bytes()).unwrap();w.write_all(&bytes).unwrap();w.flush().unwrap();let r=c.receive();assert_eq!((r.request_id,r.generation),(id,generation));r.result.unwrap()
    }
    for fmt in ["sha1","sha256"]{
        let(source,_,live)=fixture(fmt,false);let p=source.path();
        // Only disposable working bytes are prepared. All three staged
        // files now come from actual typed product transactions. README
        // first establishes the physical index required by GD218.
        std::fs::remove_file(p.join(".gitignore")).unwrap();std::fs::write(p.join("README.md"),README).unwrap();std::fs::write(p.join("local.properties"),KEPT).unwrap();std::fs::set_permissions(p.join("local.properties"),std::fs::Permissions::from_mode(0o600)).unwrap();
        let cache=TempDir::new().unwrap();let(mut c,s)=open_workspace(p,cache.path());let tree=s.tree_id.clone();let q=RawWorktreePrepareQuery{tree_id:tree.clone(),staged_snapshot_id:s.snapshot_id,path_key:b"README.md".to_vec()};
        let Reply::UnbornStagePreview(preview)=c.call(Action::UnbornStagePreview(UnbornStagePreviewQuery{selection:Some(q.clone()),explicitly_read_new_file:true}))else{panic!("actual README preview")};assert_eq!(preview.total_rows,16);assert!(!preview.index_present);
        let selected=preview.lines.iter().map(|r|StageEdit{hunk:r.hunk,added:r.added,ordinal:r.ordinal}).collect();let Reply::UnbornStageReview(x)=c.call(Action::UnbornStageReview(OrdinaryStagePublicationReviewQuery{selection:Some(OrdinaryStageBuildQuery{selection:Some(q),session_id:preview.session_id,total_rows:preview.total_rows,selected,confirm_private_candidate:true,confirm_masked_rows:false}),explicitly_review_real_stage:true,explicitly_review_new_blob:true}))else{panic!("actual README candidate")};
        let readme_vault=TempDir::new().unwrap();let b=backup(&mut c,&x.review.unwrap(),&readme_vault);let Reply::UnbornStageConfirm(done)=c.call(confirm(&b,true))else{panic!("actual README stage")};assert_eq!(done.phase,Phase::Completed as i32);assert_eq!(git(p,&["show",":README.md"]),README);
        let rule_vault=TempDir::new().unwrap();std::fs::set_permissions(rule_vault.path(),std::fs::Permissions::from_mode(0o700)).unwrap();let before_rule=snapshot(p);let Reply::OrdinaryIgnoreCreatePrepare(creation)=c.call(Action::OrdinaryIgnoreCreatePrepare(OrdinaryIgnoreCreatePrepare{tree_id:tree.clone(),literal_path:"local.properties".into(),vault_path:rule_vault.path().canonicalize().unwrap().to_str().unwrap().into(),explicitly_approve_vault:true,missing_shared_only:true}))else{panic!("actual GD218 rule backup")};assert!(creation.private_match_verified&&creation.independent_absence_restore);assert_unchanged(&before_rule,p);
        let Reply::OrdinaryIgnoreCreateConfirm(created)=c.call(Action::OrdinaryIgnoreCreateConfirm(OrdinaryIgnoreCreateConfirm{tree_id:tree.clone(),plan_id:creation.plan_id,receipt_digest:creation.receipt_digest,challenge:creation.challenge,explicitly_confirmed:true,missing_shared_only:true}))else{panic!("actual GD218 rule create")};assert_eq!(created.status,"completed");assert!(created.real_match_verified&&created.only_shared_rule_added);assert_eq!(std::fs::read(p.join(".gitignore")).unwrap(),RULE);assert_eq!(std::fs::metadata(p.join(".gitignore")).unwrap().mode()&0o777,0o600);
        let Reply::Staged(s)=c.call(Action::Staged(StagedQuery{tree_id:tree.clone()}))else{panic!("staged snapshot after rule create")};let Reply::UnbornSharedRuleReview(rule)=c.call(Action::UnbornSharedRuleReview(UnbornSharedRuleReviewQuery{tree_id:tree.clone(),staged_snapshot_id:s.snapshot_id,literal_path:"local.properties".into(),explicitly_read_shared_rule:true,explicitly_review_new_blob:true}))else{panic!("actual dedicated shared rule stage")};assert!(rule.actual_rule_verified&&rule.private_match_verified&&rule.shared_file_not_ignored);assert_eq!(rule.exact_rule.as_bytes(),RULE);
        let rule_stage_vault=TempDir::new().unwrap();let b=backup(&mut c,&rule.candidate.unwrap().review.unwrap(),&rule_stage_vault);let Reply::UnbornStageConfirm(published)=c.call(confirm(&b,true))else{panic!("actual rule index publication")};assert_eq!(published.phase,Phase::Completed as i32);assert!(published.new_blob_verified&&published.working_file_retained);assert_eq!(git(p,&["show",":.gitignore"]),RULE);assert_eq!(std::fs::metadata(p.join(".gitignore")).unwrap().mode()&0o777,0o600);
        let Reply::Staged(s)=c.call(Action::Staged(StagedQuery{tree_id:tree.clone()}))else{panic!("staged snapshot for config")};let stage_vault=TempDir::new().unwrap();stage_five(&mut c,&s,&stage_vault);
        let q=removal(&mut c,&tree);let Reply::UnbornUnstageReview(x)=c.call(Action::UnbornUnstageReview(q))else{panic!("actual selected removal")};let removal_vault=TempDir::new().unwrap();let b=removal_backup(&mut c,&x.review.unwrap(),&removal_vault);let Reply::UnbornUnstageConfirm(done)=c.call(removal_confirm(&b,true))else{panic!("actual four-line index")};assert_eq!(done.phase,Phase::Completed as i32);
        assert_eq!(git(p,&["show",":application.yml"]),FIRST4);let before=snapshot(p);let raw=std::fs::read(p.join(".git/index")).unwrap();let ignored=std::fs::metadata(p.join("local.properties")).unwrap();let shared=std::fs::metadata(p.join(".gitignore")).unwrap();
        let q=OrdinaryFirstFourPlanRequest{tree_id:tree.clone(),path_keys:vec![b"README.md".to_vec(),b".gitignore".to_vec(),b"application.yml".to_vec()],kept_path:b"local.properties".to_vec(),author_name:"Fixture Author".into(),author_email:"fixture@example.invalid".into(),message:"first four-root commit".into(),explicitly_all_staged:true,explicitly_private_backup:true,explicitly_preserve_live:true,explicitly_preserve_fourth:true};
        let mut wrong=q.clone();wrong.explicitly_preserve_fourth=false;assert!(matches!(c.call(Action::OrdinaryFirstFourPlan(wrong)),Reply::Failure(_)));let mut wrong=q.clone();wrong.kept_path=b"README.md".to_vec();assert!(matches!(c.call(Action::OrdinaryFirstFourPlan(wrong)),Reply::Failure(_)));
        assert!(matches!(c.call(Action::OrdinaryFirstMultiPlan(pb::OrdinaryFirstMultiPlanRequest{tree_id:tree.clone(),path_keys:q.path_keys.clone(),author_name:q.author_name.clone(),author_email:q.author_email.clone(),message:q.message.clone(),explicitly_all_staged:true,explicitly_private_backup:true,explicitly_preserve_live:true})),Reply::Failure(_)));assert_unchanged(&before,p);
        let hook=p.join(".git/hooks/commit-msg");std::fs::create_dir(hook.parent().unwrap()).unwrap();std::fs::write(&hook,b"#!/bin/sh\nprintf ran > HOOK_RAN\nexit 1\n").unwrap();std::fs::set_permissions(&hook,std::fs::Permissions::from_mode(0o700)).unwrap();let blocked=snapshot(p);assert!(matches!(c.call(Action::OrdinaryFirstFourPlan(q.clone())),Reply::Failure(_)));assert_unchanged(&blocked,p);assert!(!p.join("HOOK_RAN").exists());std::fs::remove_file(&hook).unwrap();std::fs::remove_dir(hook.parent().unwrap()).unwrap();assert_unchanged(&before,p);
        // First independently reviewed plan is invalidated by changed extra
        // bytes; no source ref/object publication and no old ticket replay.
        let g=c.id+1;let Reply::OrdinaryFirstFourPlan(plan)=c.call(Action::OrdinaryFirstFourPlan(q.clone()))else{panic!("actual four-root review")};let stale_vault=Path::new("/tmp").join(format!("gitdock-ordinary-first-{}",plan.vault_id));let command=pb::OrdinaryFirstConfirmRequest{tree_id:tree.clone(),vault_id:plan.vault_id,plan_id:plan.plan_id,receipt_digest:plan.receipt_digest,challenge:plan.challenge,explicitly_confirmed:true};
        std::fs::write(p.join("local.properties"),b"later extra contents\n").unwrap();let changed=snapshot(p);
        let first=same_gen(&mut c,g,Action::OrdinaryFirstFourConfirm(command.clone()));
        assert!(matches!(&first,Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32),"changed retained member must refuse: {first:?}");assert_unchanged(&changed,p);
        std::fs::write(p.join("local.properties"),KEPT).unwrap();
        // A durable task was already claimed and terminally failed. The
        // repeated confirm is status-only, not another execution attempt.
        // Restoring the old bytes never reauthorizes the original candidate.
        let repeated=same_gen(&mut c,g,Action::OrdinaryFirstFourConfirm(command.clone()));
        let Reply::OrdinaryFirstFourConfirm(terminal)=repeated else{panic!("old terminal task status: {repeated:?}")};
        assert_eq!(terminal.state,pb::FirstCommitTaskState::Failed as i32);assert!(terminal.task_id>0&&terminal.sequence>0&&terminal.verified_commit_oid.is_empty());
        assert_eq!(terminal.workspace_id,command.vault_id);assert_eq!(terminal.plan_id,command.plan_id);
        assert_unchanged(&before,p);assert!(!p.join(".git/refs/heads/main").exists());
        let again=same_gen(&mut c,g,Action::OrdinaryFirstFourConfirm(command));
        assert!(matches!(&again,Reply::OrdinaryFirstFourConfirm(v) if v==&terminal),"same status without replay: {again:?}");
        assert_unchanged(&before,p);c.close_cleanly();std::fs::remove_dir_all(stale_vault).unwrap();
        let(mut c,s)=open_workspace(p,cache.path());let tree=s.tree_id.clone();let mut q=q;q.tree_id=tree.clone();let g=c.id+1;let r=c.call(Action::OrdinaryFirstFourPlan(q));let Reply::OrdinaryFirstFourPlan(plan)=r else{panic!("fresh four-root review {r:?}")};assert!(plan.exact_fourth_verified&&plan.independently_restored&&plan.source_unchanged&&plan.publication_authorized);assert_eq!(plan.kept_path,b"local.properties");assert_eq!(plan.kept_bytes,KEPT.len() as u64);assert_eq!(plan.kept_mode,0o600);assert_eq!(plan.members.len(),3);assert!(!plan.encode_to_vec().windows(KEPT.len()).any(|w|w==KEPT));assert!(!plan.encode_to_vec().windows(b"unborn-fixture-only".len()).any(|w|w==b"unborn-fixture-only"));assert_unchanged(&before,p);
        let retained=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-first-{}",plan.vault_id));assert_eq!(std::fs::read(retained.join("independent-restore/local.properties")).unwrap(),KEPT);assert_eq!(std::fs::metadata(retained.join("independent-restore/local.properties")).unwrap().mode()&0o777,0o600);assert_eq!(std::fs::metadata(retained.join("independent-restore/.gitignore")).unwrap().mode()&0o777,0o600);assert_eq!(git(&retained.join("independent-restore"),&["ls-files","-z"]),b".gitignore\0README.md\0application.yml\0");assert_eq!(git(&retained.join("candidate"),&["ls-tree","--name-only","-z",&plan.tree_oid]),b".gitignore\0README.md\0application.yml\0");
        let confirm=pb::OrdinaryFirstConfirmRequest{tree_id:tree.clone(),vault_id:plan.vault_id.clone(),plan_id:plan.plan_id,receipt_digest:plan.receipt_digest,challenge:plan.challenge,explicitly_confirmed:true};assert!(matches!(same_gen(&mut c,g,Action::OrdinaryFirstMultiConfirm(confirm.clone())),Reply::Failure(_)));assert_unchanged(&before,p);
        let r=same_gen(&mut c,g,Action::OrdinaryFirstFourConfirm(confirm.clone()));let Reply::OrdinaryFirstFourConfirm(done)=r else{panic!("actual four-root publication {r:?}")};assert_eq!(done.state,pb::FirstCommitTaskState::Completed as i32);assert_eq!(done.verified_commit_oid,plan.candidate_oid);
        assert_eq!(git(p,&["rev-list","--count","HEAD"]),b"1\n");assert_eq!(git(p,&["show","--numstat","--format=","HEAD"]),b"1\t0\t.gitignore\n16\t0\tREADME.md\n4\t0\tapplication.yml\n");assert_eq!(git(p,&["show","HEAD:application.yml"]),FIRST4);assert_eq!(std::fs::read(p.join("application.yml")).unwrap(),live);assert_eq!(std::fs::read(p.join("local.properties")).unwrap(),KEPT);assert_eq!(std::fs::read(p.join(".git/index")).unwrap(),raw);let now=std::fs::metadata(p.join("local.properties")).unwrap();assert_eq!((now.dev(),now.ino(),now.mode()),(ignored.dev(),ignored.ino(),ignored.mode()));let now=std::fs::metadata(p.join(".gitignore")).unwrap();assert_eq!((now.dev(),now.ino(),now.mode()),(shared.dev(),shared.ino(),shared.mode()));assert!(git(p,&["remote"]).is_empty());
        let after=snapshot(p);assert!(matches!(same_gen(&mut c,g,Action::OrdinaryFirstFourConfirm(confirm)),Reply::OrdinaryFirstFourConfirm(v)if v.task_id==done.task_id));assert_unchanged(&after,p);c.close_cleanly();let(mut c,s)=open_workspace(p,cache.path());let first_vault_id=plan.vault_id.clone();let rec=pb::OrdinaryFirstRecoverRequest{tree_id:s.tree_id,vault_id:plan.vault_id};assert!(matches!(c.call(Action::OrdinaryFirstMultiRecover(rec.clone())),Reply::Failure(_)));let Reply::OrdinaryFirstFourRecover(result)=c.call(Action::OrdinaryFirstFourRecover(rec))else{panic!("actual four-root recovery")};assert_eq!(result.task_id,done.task_id);assert_eq!(result.verified_commit_oid,done.verified_commit_oid);assert_unchanged(&after,p);c.close_cleanly();
        if !follow_on{std::fs::remove_dir_all(retained).unwrap();continue;}
        // Disposable fixture prepares a new staged README delta; product
        // follow-on derives authority from the original completed GDOF04.
        let staged_readme=b"# Follow-on staged README\n";let live_readme=b"# Follow-on staged README\nlocal unstaged suffix\n";
        std::fs::write(p.join("README.md"),staged_readme).unwrap();git(p,&["add","--","README.md"]);std::fs::write(p.join("README.md"),live_readme).unwrap();
        let (mut c,s)=open_workspace(p,cache.path());let prev=done.verified_commit_oid.clone();let before=snapshot(p);let raw=std::fs::read(p.join(".git/index")).unwrap();
        let plan=pb::OrdinaryBornPlanRequest{tree_id:s.tree_id.clone(),expected_old_oid:prev.clone(),changed_path_keys:vec![b"README.md".to_vec()],author_name:"Fixture Author".into(),author_email:"fixture@example.invalid".into(),message:"four-root follow-on".into(),explicitly_all_staged_changes:true,explicitly_private_backup:true,explicitly_preserve_live:true};
        assert!(matches!(c.call(Action::OrdinaryBornPlan(plan.clone())),Reply::Failure(_)));assert_unchanged(&before,p);
        let req=pb::OrdinaryBornFourPlanRequest{tree_id:s.tree_id.clone(),plan:Some(plan),first_four_vault_id:first_vault_id.clone(),explicitly_preserve_fourth:true};
        let mut invalid=req.clone();invalid.explicitly_preserve_fourth=false;assert!(matches!(c.call(Action::OrdinaryBornFourPlan(invalid)),Reply::Failure(_)));
        let mut invalid=req.clone();invalid.first_four_vault_id="0000000000000000".into();assert!(matches!(c.call(Action::OrdinaryBornFourPlan(invalid)),Reply::Failure(_)));assert_unchanged(&before,p);
        std::fs::write(p.join("local.properties"),b"externally changed ignored bytes\n").unwrap();let changed=snapshot(p);assert!(matches!(c.call(Action::OrdinaryBornFourPlan(req.clone())),Reply::Failure(_)));assert_unchanged(&changed,p);std::fs::write(p.join("local.properties"),KEPT).unwrap();assert_unchanged(&before,p);
        let g=c.id+1;let reply=c.call(Action::OrdinaryBornFourPlan(req.clone()));let Reply::OrdinaryBornFourPlan(candidate)=reply else{panic!("actual follow-on candidate {reply:?}")};assert!(candidate.exact_fourth_verified&&candidate.independently_restored&&candidate.source_unchanged);assert_eq!(candidate.kept_path,b"local.properties");assert_eq!(candidate.kept_mode,0o600);assert_eq!(candidate.kept_bytes,KEPT.len() as u64);assert_eq!(candidate.expected_old_oid,prev);assert_eq!(candidate.changed_path_keys,vec![b"README.md".to_vec()]);assert_eq!(candidate.members.len(),3);assert!(!candidate.encode_to_vec().windows(KEPT.len()).any(|w|w==KEPT));assert_unchanged(&before,p);
        let follow_vault=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-born-four-{}",candidate.vault_id));assert_eq!(std::fs::read(follow_vault.join("independent-restore/local.properties")).unwrap(),KEPT);assert_eq!(std::fs::metadata(follow_vault.join("independent-restore/.gitignore")).unwrap().mode()&0o777,0o600);assert_eq!(std::fs::read(follow_vault.join("independent-restore/README.md")).unwrap(),live_readme);
        let confirm=pb::OrdinaryBornConfirmRequest{tree_id:s.tree_id.clone(),expected_old_oid:prev.clone(),vault_id:candidate.vault_id.clone(),plan_id:candidate.plan_id,receipt_digest:candidate.receipt_digest,challenge:candidate.challenge,explicitly_confirmed:true};
        let reply=same_gen(&mut c,g,Action::OrdinaryBornFourConfirm(confirm.clone()));let Reply::OrdinaryBornFourConfirm(result)=reply else{panic!("actual follow-on publication {reply:?}")};assert_eq!(result.state,pb::FirstCommitTaskState::Completed as i32);assert_eq!(result.verified_commit_oid,candidate.candidate_oid);assert_eq!(git(p,&["rev-list","--count","HEAD"]),b"2\n");assert_eq!(git(p,&["show","HEAD:README.md"]),staged_readme);assert_eq!(git(p,&["show","HEAD:.gitignore"]),RULE);assert_eq!(git(p,&["ls-tree","--name-only","-z","HEAD"]),b".gitignore\0README.md\0application.yml\0");assert_eq!(std::fs::read(p.join("README.md")).unwrap(),live_readme);assert_eq!(std::fs::read(p.join("local.properties")).unwrap(),KEPT);assert_eq!(std::fs::read(p.join(".git/index")).unwrap(),raw);
        let now=std::fs::metadata(p.join("local.properties")).unwrap();assert_eq!((now.dev(),now.ino(),now.mode()),(ignored.dev(),ignored.ino(),ignored.mode()));let now=std::fs::metadata(p.join(".gitignore")).unwrap();assert_eq!((now.dev(),now.ino(),now.mode()),(shared.dev(),shared.ino(),shared.mode()));
        let after=snapshot(p);assert!(matches!(same_gen(&mut c,g,Action::OrdinaryBornFourConfirm(confirm)),Reply::OrdinaryBornFourConfirm(v)if v.task_id==result.task_id));assert_unchanged(&after,p);c.close_cleanly();
        let (mut c,s)=open_workspace(p,cache.path());let recover=pb::OrdinaryBornRecoverRequest{tree_id:s.tree_id,vault_id:candidate.vault_id};assert!(matches!(c.call(Action::OrdinaryBornRecover(recover.clone())),Reply::Failure(_)));let Reply::OrdinaryBornFourRecover(v)=c.call(Action::OrdinaryBornFourRecover(recover))else{panic!("four-born recovery")};assert_eq!(v.verified_commit_oid,result.verified_commit_oid);assert_unchanged(&after,p);c.close_cleanly();
        std::fs::remove_dir_all(follow_vault).unwrap();std::fs::remove_dir_all(retained).unwrap();
    }
}

#[test]
fn ordinary_first_audited_commit_msg_reject_retry_both_hashes(){
    use gitdock_core::pb::{self,OrdinaryFirstHookPlanRequest,OrdinaryFirstHookConfirmRequest,OrdinaryFirstFourPlanRequest,OrdinaryIgnoreCreatePrepare,OrdinaryIgnoreCreateConfirm,UnbornSharedRuleReviewQuery};
    use std::os::unix::fs::{PermissionsExt,MetadataExt};
    let shell_pin=option_env!("GITDOCK_OWNED_HOOK_SH_SHA256").unwrap_or("");
    if std::env::var("GITDOCK_REQUIRE_PINNED_HOOK_TEST").as_deref()==Ok("1"){assert_eq!(shell_pin.len(),64);assert!(pinned());}
    if !pinned(){return;}
    const RULE:&[u8]=b"/local.properties\n";
    const README:&[u8]=b"# Fixture\n01\n02\n03\n04\n05\n06\n07\n08\n09\n10\n11\n12\n13\n14\n15\n";
    const KEPT:&[u8]=b"fixture-only-private-ignored-content\n";
    fn same_gen(c:&mut Client,generation:u64,action:Action)->Reply{
        c.id+=1;let id=c.id;let bytes=Request{request_id:id,generation,action:Some(action)}.encode_to_vec();let w=c.child.stdin.as_mut().unwrap();w.write_all(&(bytes.len() as u32).to_be_bytes()).unwrap();w.write_all(&bytes).unwrap();w.flush().unwrap();let r=c.receive();assert_eq!((r.request_id,r.generation),(id,generation));r.result.unwrap()
    }
    for fmt in ["sha1","sha256"]{
        let(source,_,live)=fixture(fmt,false);let p=source.path();
        // Only disposable working bytes are prepared. All three staged
        // files now come from actual typed product transactions. README
        // first establishes the physical index required by GD218.
        std::fs::remove_file(p.join(".gitignore")).unwrap();std::fs::write(p.join("README.md"),README).unwrap();std::fs::write(p.join("local.properties"),KEPT).unwrap();std::fs::set_permissions(p.join("local.properties"),std::fs::Permissions::from_mode(0o600)).unwrap();
        let cache=TempDir::new().unwrap();let(mut c,s)=open_workspace(p,cache.path());let tree=s.tree_id.clone();let q=RawWorktreePrepareQuery{tree_id:tree.clone(),staged_snapshot_id:s.snapshot_id,path_key:b"README.md".to_vec()};
        let Reply::UnbornStagePreview(preview)=c.call(Action::UnbornStagePreview(UnbornStagePreviewQuery{selection:Some(q.clone()),explicitly_read_new_file:true}))else{panic!("actual README preview")};assert_eq!(preview.total_rows,16);assert!(!preview.index_present);
        let selected=preview.lines.iter().map(|r|StageEdit{hunk:r.hunk,added:r.added,ordinal:r.ordinal}).collect();let Reply::UnbornStageReview(x)=c.call(Action::UnbornStageReview(OrdinaryStagePublicationReviewQuery{selection:Some(OrdinaryStageBuildQuery{selection:Some(q),session_id:preview.session_id,total_rows:preview.total_rows,selected,confirm_private_candidate:true,confirm_masked_rows:false}),explicitly_review_real_stage:true,explicitly_review_new_blob:true}))else{panic!("actual README candidate")};
        let readme_vault=TempDir::new().unwrap();let b=backup(&mut c,&x.review.unwrap(),&readme_vault);let Reply::UnbornStageConfirm(done)=c.call(confirm(&b,true))else{panic!("actual README stage")};assert_eq!(done.phase,Phase::Completed as i32);assert_eq!(git(p,&["show",":README.md"]),README);
        let rule_vault=TempDir::new().unwrap();std::fs::set_permissions(rule_vault.path(),std::fs::Permissions::from_mode(0o700)).unwrap();let before_rule=snapshot(p);let Reply::OrdinaryIgnoreCreatePrepare(creation)=c.call(Action::OrdinaryIgnoreCreatePrepare(OrdinaryIgnoreCreatePrepare{tree_id:tree.clone(),literal_path:"local.properties".into(),vault_path:rule_vault.path().canonicalize().unwrap().to_str().unwrap().into(),explicitly_approve_vault:true,missing_shared_only:true}))else{panic!("actual GD218 rule backup")};assert!(creation.private_match_verified&&creation.independent_absence_restore);assert_unchanged(&before_rule,p);
        let Reply::OrdinaryIgnoreCreateConfirm(created)=c.call(Action::OrdinaryIgnoreCreateConfirm(OrdinaryIgnoreCreateConfirm{tree_id:tree.clone(),plan_id:creation.plan_id,receipt_digest:creation.receipt_digest,challenge:creation.challenge,explicitly_confirmed:true,missing_shared_only:true}))else{panic!("actual GD218 rule create")};assert_eq!(created.status,"completed");assert!(created.real_match_verified&&created.only_shared_rule_added);assert_eq!(std::fs::read(p.join(".gitignore")).unwrap(),RULE);assert_eq!(std::fs::metadata(p.join(".gitignore")).unwrap().mode()&0o777,0o600);
        let Reply::Staged(s)=c.call(Action::Staged(StagedQuery{tree_id:tree.clone()}))else{panic!("staged snapshot after rule create")};let Reply::UnbornSharedRuleReview(rule)=c.call(Action::UnbornSharedRuleReview(UnbornSharedRuleReviewQuery{tree_id:tree.clone(),staged_snapshot_id:s.snapshot_id,literal_path:"local.properties".into(),explicitly_read_shared_rule:true,explicitly_review_new_blob:true}))else{panic!("actual dedicated shared rule stage")};assert!(rule.actual_rule_verified&&rule.private_match_verified&&rule.shared_file_not_ignored);assert_eq!(rule.exact_rule.as_bytes(),RULE);
        let rule_stage_vault=TempDir::new().unwrap();let b=backup(&mut c,&rule.candidate.unwrap().review.unwrap(),&rule_stage_vault);let Reply::UnbornStageConfirm(published)=c.call(confirm(&b,true))else{panic!("actual rule index publication")};assert_eq!(published.phase,Phase::Completed as i32);assert!(published.new_blob_verified&&published.working_file_retained);assert_eq!(git(p,&["show",":.gitignore"]),RULE);assert_eq!(std::fs::metadata(p.join(".gitignore")).unwrap().mode()&0o777,0o600);
        let Reply::Staged(s)=c.call(Action::Staged(StagedQuery{tree_id:tree.clone()}))else{panic!("staged snapshot for config")};let stage_vault=TempDir::new().unwrap();stage_five(&mut c,&s,&stage_vault);
        let q=removal(&mut c,&tree);let Reply::UnbornUnstageReview(x)=c.call(Action::UnbornUnstageReview(q))else{panic!("actual selected removal")};let removal_vault=TempDir::new().unwrap();let b=removal_backup(&mut c,&x.review.unwrap(),&removal_vault);let Reply::UnbornUnstageConfirm(done)=c.call(removal_confirm(&b,true))else{panic!("actual four-line index")};assert_eq!(done.phase,Phase::Completed as i32);
        assert_eq!(git(p,&["show",":application.yml"]),FIRST4);let before=snapshot(p);let raw=std::fs::read(p.join(".git/index")).unwrap();let ignored=std::fs::metadata(p.join("local.properties")).unwrap();let shared=std::fs::metadata(p.join(".gitignore")).unwrap();
        const HOOK:&[u8]=b"#!/bin/sh\nIFS= read -r title < \"$1\" || [ -n \"$title\" ] || exit 2\ncase \"$title\" in\n  'chore: '*) exit 0 ;;\n  *) printf '%s\\n' 'summary-prefix-required' >&2; exit 1 ;;\nesac\n";
        let hook=p.join(".git/hooks/commit-msg");std::fs::create_dir(hook.parent().unwrap()).unwrap();std::fs::write(&hook,HOOK).unwrap();std::fs::set_permissions(&hook,std::fs::Permissions::from_mode(0o700)).unwrap();
        let unchanged=snapshot(p);let mut scope=OrdinaryFirstFourPlanRequest{tree_id:tree.clone(),path_keys:vec![b"README.md".to_vec(),b".gitignore".to_vec(),b"application.yml".to_vec()],kept_path:b"local.properties".to_vec(),author_name:"Fixture Author".into(),author_email:"fixture@example.invalid".into(),message:"初始化导出服务".into(),explicitly_all_staged:true,explicitly_private_backup:true,explicitly_preserve_live:true,explicitly_preserve_fourth:true};
        assert!(matches!(c.call(Action::OrdinaryFirstFourPlan(scope.clone())),Reply::Failure(_)));assert_unchanged(&unchanged,p);
        let request=OrdinaryFirstHookPlanRequest{scope:Some(scope.clone()),explicitly_run_audited_commit_msg:true};
        if shell_pin.len()!=64{assert!(matches!(c.call(Action::OrdinaryFirstHookPlan(request)),Reply::Failure(_)));assert_unchanged(&unchanged,p);c.close_cleanly();continue;}
        // Mere hook presence and even valid-looking but nonidentical source
        // scripts never widen execution authority.
        let mut denied=request.clone();denied.explicitly_run_audited_commit_msg=false;assert!(matches!(c.call(Action::OrdinaryFirstHookPlan(denied)),Reply::Failure(_)));
        std::fs::write(&hook,b"#!/bin/sh\nprintf ran > HOOK_RAN\nexit 0\n").unwrap();let blocked=snapshot(p);assert!(matches!(c.call(Action::OrdinaryFirstHookPlan(request.clone())),Reply::Failure(_)));assert_unchanged(&blocked,p);assert!(!p.join("HOOK_RAN").exists());std::fs::write(&hook,HOOK).unwrap();assert_unchanged(&unchanged,p);
        let generation=c.id+1;let reply=c.call(Action::OrdinaryFirstHookPlan(request));let Reply::OrdinaryFirstHookPlan(x)=reply else{panic!("audited hook plan {reply:?}")};assert!(x.exact_policy_verified&&x.hook_run_pending&&x.hook_digest.len()==32&&x.interpreter_digest.len()==32);let plan=x.plan.unwrap();assert!(plan.exact_fourth_verified&&plan.independently_restored);assert_unchanged(&unchanged,p);
        let make=|p:&pb::OrdinaryFirstPlan|pb::OrdinaryFirstConfirmRequest{tree_id:tree.clone(),vault_id:p.vault_id.clone(),plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),explicitly_confirmed:true};
        let rejected_vault=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-first-{}",plan.vault_id));let confirm=make(&plan);
        assert!(matches!(same_gen(&mut c,generation,Action::OrdinaryFirstFourConfirm(confirm.clone())),Reply::Failure(_)));assert_unchanged(&unchanged,p);
        let mut denied=OrdinaryFirstHookConfirmRequest{confirmation:Some(confirm.clone()),explicitly_run_audited_commit_msg:false};assert!(matches!(same_gen(&mut c,generation,Action::OrdinaryFirstHookConfirm(denied.clone())),Reply::Failure(_)));assert_unchanged(&unchanged,p);denied.explicitly_run_audited_commit_msg=true;
        let reply=same_gen(&mut c,generation,Action::OrdinaryFirstHookConfirm(denied.clone()));let Reply::OrdinaryFirstHookConfirm(result)=reply else{panic!("actual native rejection {reply:?}")};assert!(result.hook_executed&&result.source_unchanged&&!result.publication_attempted&&!result.publication_unknown&&result.result.is_none());assert_eq!(result.hook_exit_code,1);assert_eq!(result.safe_reason,"summary-prefix-required");assert_unchanged(&unchanged,p);assert!(!p.join(".git/refs/heads/main").exists());
        let duplicate=same_gen(&mut c,generation,Action::OrdinaryFirstHookConfirm(denied));assert!(matches!(duplicate,Reply::OrdinaryFirstHookConfirm(v)if v==result));assert_unchanged(&unchanged,p);
        scope.message="chore: 初始化导出服务".into();let generation=c.id+1;let reply=c.call(Action::OrdinaryFirstHookPlan(OrdinaryFirstHookPlanRequest{scope:Some(scope),explicitly_run_audited_commit_msg:true}));let Reply::OrdinaryFirstHookPlan(x)=reply else{panic!("corrected fresh plan {reply:?}")};assert!(x.exact_policy_verified&&x.hook_run_pending);let plan=x.plan.unwrap();assert_unchanged(&unchanged,p);
        let retained=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-first-{}",plan.vault_id));let confirmation=OrdinaryFirstHookConfirmRequest{confirmation:Some(make(&plan)),explicitly_run_audited_commit_msg:true};
        let reply=same_gen(&mut c,generation,Action::OrdinaryFirstHookConfirm(confirmation.clone()));let Reply::OrdinaryFirstHookConfirm(out)=reply else{panic!("corrected actual native hook and commit {reply:?}")};assert!(out.hook_executed&&out.publication_attempted&&!out.publication_unknown&&out.safe_reason.is_empty());assert_eq!(out.hook_exit_code,0);let done=out.result.unwrap();assert_eq!(done.state,pb::FirstCommitTaskState::Completed as i32);assert_eq!(done.verified_commit_oid,plan.candidate_oid);
        assert_eq!(git(p,&["rev-list","--count","HEAD"]),b"1\n");assert_eq!(git(p,&["show","--numstat","--format=","HEAD"]),b"1\t0\t.gitignore\n16\t0\tREADME.md\n4\t0\tapplication.yml\n");assert_eq!(git(p,&["show","HEAD:application.yml"]),FIRST4);assert_eq!(std::fs::read(p.join("application.yml")).unwrap(),live);assert_eq!(std::fs::read(p.join("local.properties")).unwrap(),KEPT);assert_eq!(std::fs::read(p.join(".git/index")).unwrap(),raw);assert_eq!(std::fs::read(&hook).unwrap(),HOOK);let now=std::fs::metadata(p.join("local.properties")).unwrap();assert_eq!((now.dev(),now.ino(),now.mode()),(ignored.dev(),ignored.ino(),ignored.mode()));let now=std::fs::metadata(p.join(".gitignore")).unwrap();assert_eq!((now.dev(),now.ino(),now.mode()),(shared.dev(),shared.ino(),shared.mode()));assert!(git(p,&["remote"]).is_empty());
        let after=snapshot(p);assert!(matches!(same_gen(&mut c,generation,Action::OrdinaryFirstHookConfirm(confirmation)),Reply::OrdinaryFirstHookConfirm(v)if v.result.as_ref().is_some_and(|s|s.task_id==done.task_id)));assert_unchanged(&after,p);
        c.close_cleanly();let(mut c,s)=open_workspace(p,cache.path());let rec=pb::OrdinaryFirstRecoverRequest{tree_id:s.tree_id,vault_id:plan.vault_id};let Reply::OrdinaryFirstHookRecover(v)=c.call(Action::OrdinaryFirstHookRecover(rec))else{panic!("audited hook recovery")};assert_eq!(v.task_id,done.task_id);assert_eq!(v.verified_commit_oid,done.verified_commit_oid);assert_unchanged(&after,p);c.close_cleanly();std::fs::remove_dir_all(rejected_vault).unwrap();std::fs::remove_dir_all(retained).unwrap();
    }
}

#[test]
fn preinstalled_audited_hook_flow01_real_staging_reject_retry_both_hashes(){
    use gitdock_core::pb::{self,OrdinaryFirstHookPlanRequest,OrdinaryFirstHookConfirmRequest,OrdinaryFirstFourPlanRequest,OrdinaryIgnoreCreatePrepare,OrdinaryIgnoreCreateConfirm,UnbornSharedRuleReviewQuery};
    use std::os::unix::fs::{PermissionsExt,MetadataExt};
    let shell_pin=option_env!("GITDOCK_OWNED_HOOK_SH_SHA256").unwrap_or("");
    if std::env::var("GITDOCK_REQUIRE_PINNED_HOOK_TEST").as_deref()==Ok("1"){assert_eq!(shell_pin.len(),64);assert!(pinned());}
    if !pinned(){return;}
    const RULE:&[u8]=b"/local.properties\n";
    const README:&[u8]=b"# Fixture\n01\n02\n03\n04\n05\n06\n07\n08\n09\n10\n11\n12\n13\n14\n15\n";
    const KEPT:&[u8]=b"fixture-only-private-ignored-content\n";
    // Typed fixture helper translates the familiar nested operation payload;
    // the actual framed action and response are the new distinct wrapper.
    fn presence_call(c:&mut Client,action:Action)->Reply{
        use pb::{audited_unborn_operation::Action as A,audited_unborn_operation_result::Result as R};
        let action=match action{
            Action::UnbornStagePreview(v)=>A::StagePreview(v),Action::UnbornUnstagePreview(v)=>A::UnstagePreview(v),Action::UnbornStageReview(v)=>A::StageReview(v),Action::UnbornUnstageReview(v)=>A::UnstageReview(v),Action::UnbornSharedRuleReview(v)=>A::SharedRuleReview(v),Action::UnbornStageBackup(v)=>A::StageBackup(v),Action::UnbornUnstageBackup(v)=>A::UnstageBackup(v),Action::UnbornStageConfirm(v)=>A::StageConfirm(v),Action::UnbornUnstageConfirm(v)=>A::UnstageConfirm(v),Action::OrdinaryIgnoreCreatePrepare(v)=>A::IgnorePrepare(v),Action::OrdinaryIgnoreCreateConfirm(v)=>A::IgnoreConfirm(v),_=>panic!("fixture wrong scoped operation")};
        match c.call(Action::AuditedUnbornOperation(pb::AuditedUnbornOperation{explicitly_preserve_fixed_commit_msg:true,action:Some(action)})){
            Reply::AuditedUnbornOperation(v)=>{assert!(v.presence_only_profile);match v.result.unwrap(){R::StagePreview(v)=>Reply::UnbornStagePreview(v),R::UnstagePreview(v)=>Reply::UnbornUnstagePreview(v),R::StageReview(v)=>Reply::UnbornStageReview(v),R::UnstageReview(v)=>Reply::UnbornUnstageReview(v),R::SharedRuleReview(v)=>Reply::UnbornSharedRuleReview(v),R::StageBackup(v)=>Reply::UnbornStageBackup(v),R::UnstageBackup(v)=>Reply::UnbornUnstageBackup(v),R::StageConfirm(v)=>Reply::UnbornStageConfirm(v),R::UnstageConfirm(v)=>Reply::UnbornUnstageConfirm(v),R::IgnorePrepare(v)=>Reply::OrdinaryIgnoreCreatePrepare(v),R::IgnoreConfirm(v)=>Reply::OrdinaryIgnoreCreateConfirm(v),_=>panic!("fixture unexpected scope result")}},v=>v}
    }
    fn presence_backup(c:&mut Client,v:&OrdinaryStagePublicationReview,vault:&TempDir,removing:bool)->OrdinaryStagePublicationBackup{
        std::fs::set_permissions(vault.path(),std::fs::Permissions::from_mode(0o700)).unwrap();let q=OrdinaryStagePublicationBackupQuery{tree_id:v.selection.as_ref().unwrap().tree_id.clone(),plan_id:v.plan_id.clone(),vault_directory:vault.path().canonicalize().unwrap().to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true};
        let old=if removing{Action::UnbornUnstageBackup(q.clone())}else{Action::UnbornStageBackup(q.clone())};assert!(matches!(c.call(old),Reply::Failure(_)));let r=presence_call(c,if removing{Action::UnbornUnstageBackup(q)}else{Action::UnbornStageBackup(q)});match r{Reply::UnbornStageBackup(b)|Reply::UnbornUnstageBackup(b)=>{assert!(b.independently_verified);b},_=>panic!("audited backup {r:?}")}
    }
    fn same_gen(c:&mut Client,generation:u64,action:Action)->Reply{
        c.id+=1;let id=c.id;let bytes=Request{request_id:id,generation,action:Some(action)}.encode_to_vec();let w=c.child.stdin.as_mut().unwrap();w.write_all(&(bytes.len() as u32).to_be_bytes()).unwrap();w.write_all(&bytes).unwrap();w.flush().unwrap();let r=c.receive();assert_eq!((r.request_id,r.generation),(id,generation));r.result.unwrap()
    }
    for fmt in ["sha1","sha256"]{
        let(source,_,live)=fixture(fmt,false);let p=source.path();
        // Only disposable working bytes are prepared. All three staged
        // files now come from actual typed product transactions. README
        // first establishes the physical index required by GD218.
        std::fs::remove_file(p.join(".gitignore")).unwrap();std::fs::write(p.join("README.md"),README).unwrap();std::fs::write(p.join("local.properties"),KEPT).unwrap();std::fs::set_permissions(p.join("local.properties"),std::fs::Permissions::from_mode(0o600)).unwrap();
        const HOOK:&[u8]=b"#!/bin/sh\nIFS= read -r title < \"$1\" || [ -n \"$title\" ] || exit 2\ncase \"$title\" in\n  'chore: '*) exit 0 ;;\n  *) printf '%s\\n' 'summary-prefix-required' >&2; exit 1 ;;\nesac\n";
        let hook=p.join(".git/hooks/commit-msg");std::fs::create_dir(hook.parent().unwrap()).unwrap();std::fs::write(&hook,HOOK).unwrap();std::fs::set_permissions(&hook,std::fs::Permissions::from_mode(0o700)).unwrap();
        let hook_initial=std::fs::metadata(&hook).unwrap();
        let cache=TempDir::new().unwrap();let(mut c,s)=open_workspace(p,cache.path());let tree=s.tree_id.clone();let q=RawWorktreePrepareQuery{tree_id:tree.clone(),staged_snapshot_id:s.snapshot_id,path_key:b"README.md".to_vec()};
        let pristine=snapshot(p);let preview_query=UnbornStagePreviewQuery{selection:Some(q.clone()),explicitly_read_new_file:true};assert!(matches!(c.call(Action::UnbornStagePreview(preview_query.clone())),Reply::Failure(_)));assert_unchanged(&pristine,p);
        assert!(matches!(c.call(Action::AuditedUnbornOperation(pb::AuditedUnbornOperation{explicitly_preserve_fixed_commit_msg:false,action:Some(pb::audited_unborn_operation::Action::StagePreview(preview_query.clone()))})),Reply::Failure(_)));assert_unchanged(&pristine,p);
        // Exact preview is stale if the hook is replaced, even with a script
        // that tries to write a marker; it is never executed.
        let Reply::UnbornStagePreview(stale_preview)=presence_call(&mut c,Action::UnbornStagePreview(preview_query))else{panic!("preinstalled exact preview")};let selected=stale_preview.lines.iter().map(|r|StageEdit{hunk:r.hunk,added:r.added,ordinal:r.ordinal}).collect();let stale_query=OrdinaryStagePublicationReviewQuery{selection:Some(OrdinaryStageBuildQuery{selection:Some(q.clone()),session_id:stale_preview.session_id,total_rows:stale_preview.total_rows,selected,confirm_private_candidate:true,confirm_masked_rows:false}),explicitly_review_real_stage:true,explicitly_review_new_blob:true};
        std::fs::write(&hook,b"#!/bin/sh\nprintf ran > HOOK_RAN\nexit 0\n").unwrap();let changed=snapshot(p);assert!(matches!(presence_call(&mut c,Action::UnbornStageReview(stale_query)),Reply::Failure(_)));assert_unchanged(&changed,p);assert!(!p.join("HOOK_RAN").exists());std::fs::write(&hook,HOOK).unwrap();assert_unchanged(&pristine,p);
        let Reply::UnbornStagePreview(preview)=presence_call(&mut c,Action::UnbornStagePreview(UnbornStagePreviewQuery{selection:Some(q.clone()),explicitly_read_new_file:true}))else{panic!("actual README preview")};assert_eq!(preview.total_rows,16);assert!(!preview.index_present);
        let selected=preview.lines.iter().map(|r|StageEdit{hunk:r.hunk,added:r.added,ordinal:r.ordinal}).collect();let Reply::UnbornStageReview(x)=presence_call(&mut c,Action::UnbornStageReview(OrdinaryStagePublicationReviewQuery{selection:Some(OrdinaryStageBuildQuery{selection:Some(q),session_id:preview.session_id,total_rows:preview.total_rows,selected,confirm_private_candidate:true,confirm_masked_rows:false}),explicitly_review_real_stage:true,explicitly_review_new_blob:true}))else{panic!("actual README candidate")};
        let readme_vault=TempDir::new().unwrap();let b=presence_backup(&mut c,&x.review.unwrap(),&readme_vault,false);let Reply::UnbornStageConfirm(done)=presence_call(&mut c,confirm(&b,true))else{panic!("actual README stage")};assert_eq!(done.phase,Phase::Completed as i32);assert_eq!(git(p,&["show",":README.md"]),README);
        let rule_vault=TempDir::new().unwrap();std::fs::set_permissions(rule_vault.path(),std::fs::Permissions::from_mode(0o700)).unwrap();let before_rule=snapshot(p);let Reply::OrdinaryIgnoreCreatePrepare(creation)=presence_call(&mut c,Action::OrdinaryIgnoreCreatePrepare(OrdinaryIgnoreCreatePrepare{tree_id:tree.clone(),literal_path:"local.properties".into(),vault_path:rule_vault.path().canonicalize().unwrap().to_str().unwrap().into(),explicitly_approve_vault:true,missing_shared_only:true}))else{panic!("actual GD218 rule backup")};assert!(creation.private_match_verified&&creation.independent_absence_restore);assert_unchanged(&before_rule,p);
        let Reply::OrdinaryIgnoreCreateConfirm(created)=presence_call(&mut c,Action::OrdinaryIgnoreCreateConfirm(OrdinaryIgnoreCreateConfirm{tree_id:tree.clone(),plan_id:creation.plan_id,receipt_digest:creation.receipt_digest,challenge:creation.challenge,explicitly_confirmed:true,missing_shared_only:true}))else{panic!("actual GD218 rule create")};assert_eq!(created.status,"completed");assert!(created.real_match_verified&&created.only_shared_rule_added);assert_eq!(std::fs::read(p.join(".gitignore")).unwrap(),RULE);assert_eq!(std::fs::metadata(p.join(".gitignore")).unwrap().mode()&0o777,0o600);
        let Reply::Staged(s)=c.call(Action::Staged(StagedQuery{tree_id:tree.clone()}))else{panic!("staged snapshot after rule create")};let Reply::UnbornSharedRuleReview(rule)=presence_call(&mut c,Action::UnbornSharedRuleReview(UnbornSharedRuleReviewQuery{tree_id:tree.clone(),staged_snapshot_id:s.snapshot_id,literal_path:"local.properties".into(),explicitly_read_shared_rule:true,explicitly_review_new_blob:true}))else{panic!("actual dedicated shared rule stage")};assert!(rule.actual_rule_verified&&rule.private_match_verified&&rule.shared_file_not_ignored);assert_eq!(rule.exact_rule.as_bytes(),RULE);
        let rule_stage_vault=TempDir::new().unwrap();let b=presence_backup(&mut c,&rule.candidate.unwrap().review.unwrap(),&rule_stage_vault,false);let Reply::UnbornStageConfirm(published)=presence_call(&mut c,confirm(&b,true))else{panic!("actual rule index publication")};assert_eq!(published.phase,Phase::Completed as i32);assert!(published.new_blob_verified&&published.working_file_retained);assert_eq!(git(p,&["show",":.gitignore"]),RULE);assert_eq!(std::fs::metadata(p.join(".gitignore")).unwrap().mode()&0o777,0o600);
        let Reply::Staged(s)=c.call(Action::Staged(StagedQuery{tree_id:tree.clone()}))else{panic!("staged snapshot for config")};let stage_vault=TempDir::new().unwrap();let q=query(&s);let Reply::UnbornStagePreview(preview)=presence_call(&mut c,Action::UnbornStagePreview(UnbornStagePreviewQuery{selection:Some(q.clone()),explicitly_read_new_file:true}))else{panic!("audited config preview")};assert_eq!(preview.total_rows,7);assert_eq!(preview.lines[4].kind(),PreviewLineKind::PreviewMasked);let ids=preview.lines.iter().take(5).map(|r|StageEdit{hunk:r.hunk,added:r.added,ordinal:r.ordinal}).collect();let Reply::UnbornStageReview(x)=presence_call(&mut c,Action::UnbornStageReview(OrdinaryStagePublicationReviewQuery{selection:Some(OrdinaryStageBuildQuery{selection:Some(q),session_id:preview.session_id,total_rows:preview.total_rows,selected:ids,confirm_private_candidate:true,confirm_masked_rows:true}),explicitly_review_real_stage:true,explicitly_review_new_blob:true}))else{panic!("audited config five candidate")};let b=presence_backup(&mut c,&x.review.unwrap(),&stage_vault,false);let Reply::UnbornStageConfirm(done)=presence_call(&mut c,confirm(&b,true))else{panic!("audited config stage")};assert_eq!(done.phase,Phase::Completed as i32);assert_eq!(git(p,&["show",":application.yml"]),FIRST5);
        let Reply::Staged(s)=c.call(Action::Staged(StagedQuery{tree_id:tree.clone()}))else{panic!("fresh staged removal")};let q=query(&s);let Reply::UnbornUnstagePreview(preview)=presence_call(&mut c,Action::UnbornUnstagePreview(pb::UnbornUnstagePreviewQuery{selection:Some(q.clone()),explicitly_read_staged_and_live:true}))else{panic!("audited removal preview")};assert_eq!(preview.total_rows,5);let row=&preview.lines[4];assert_eq!(row.kind(),PreviewLineKind::PreviewMasked);let q=OrdinaryStagePublicationReviewQuery{selection:Some(OrdinaryStageBuildQuery{selection:Some(q),session_id:preview.session_id,total_rows:preview.total_rows,selected:vec![StageEdit{hunk:row.hunk,added:row.added,ordinal:row.ordinal}],confirm_private_candidate:true,confirm_masked_rows:true}),explicitly_review_real_stage:true,explicitly_review_new_blob:true};let Reply::UnbornUnstageReview(x)=presence_call(&mut c,Action::UnbornUnstageReview(q))else{panic!("actual selected removal")};let removal_vault=TempDir::new().unwrap();let b=presence_backup(&mut c,&x.review.unwrap(),&removal_vault,true);let Reply::UnbornUnstageConfirm(done)=presence_call(&mut c,removal_confirm(&b,true))else{panic!("actual four-line index")};assert_eq!(done.phase,Phase::Completed as i32);
        assert_eq!(git(p,&["show",":application.yml"]),FIRST4);let before=snapshot(p);let raw=std::fs::read(p.join(".git/index")).unwrap();let ignored=std::fs::metadata(p.join("local.properties")).unwrap();let shared=std::fs::metadata(p.join(".gitignore")).unwrap();

        assert_eq!(std::fs::read(&hook).unwrap(),HOOK);assert!(!p.join("HOOK_RAN").exists());let unchanged=snapshot(p);let mut scope=OrdinaryFirstFourPlanRequest{tree_id:tree.clone(),path_keys:vec![b"README.md".to_vec(),b".gitignore".to_vec(),b"application.yml".to_vec()],kept_path:b"local.properties".to_vec(),author_name:"Fixture Author".into(),author_email:"fixture@example.invalid".into(),message:"初始化导出服务".into(),explicitly_all_staged:true,explicitly_private_backup:true,explicitly_preserve_live:true,explicitly_preserve_fourth:true};
        assert!(matches!(c.call(Action::OrdinaryFirstFourPlan(scope.clone())),Reply::Failure(_)));assert_unchanged(&unchanged,p);
        let request=OrdinaryFirstHookPlanRequest{scope:Some(scope.clone()),explicitly_run_audited_commit_msg:true};
        if shell_pin.len()!=64{assert!(matches!(c.call(Action::OrdinaryFirstHookPlan(request)),Reply::Failure(_)));assert_unchanged(&unchanged,p);c.close_cleanly();continue;}
        // Mere hook presence and even valid-looking but nonidentical source
        // scripts never widen execution authority.
        let mut denied=request.clone();denied.explicitly_run_audited_commit_msg=false;assert!(matches!(c.call(Action::OrdinaryFirstHookPlan(denied)),Reply::Failure(_)));
        std::fs::write(&hook,b"#!/bin/sh\nprintf ran > HOOK_RAN\nexit 0\n").unwrap();let blocked=snapshot(p);assert!(matches!(c.call(Action::OrdinaryFirstHookPlan(request.clone())),Reply::Failure(_)));assert_unchanged(&blocked,p);assert!(!p.join("HOOK_RAN").exists());std::fs::write(&hook,HOOK).unwrap();assert_unchanged(&unchanged,p);
        let generation=c.id+1;let reply=c.call(Action::OrdinaryFirstHookPlan(request));let Reply::OrdinaryFirstHookPlan(x)=reply else{panic!("audited hook plan {reply:?}")};assert!(x.exact_policy_verified&&x.hook_run_pending&&x.hook_digest.len()==32&&x.interpreter_digest.len()==32);let plan=x.plan.unwrap();assert!(plan.exact_fourth_verified&&plan.independently_restored);assert_unchanged(&unchanged,p);
        let make=|p:&pb::OrdinaryFirstPlan|pb::OrdinaryFirstConfirmRequest{tree_id:tree.clone(),vault_id:p.vault_id.clone(),plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),explicitly_confirmed:true};
        let rejected_vault=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-first-{}",plan.vault_id));let confirm=make(&plan);
        assert!(matches!(same_gen(&mut c,generation,Action::OrdinaryFirstFourConfirm(confirm.clone())),Reply::Failure(_)));assert_unchanged(&unchanged,p);
        let mut denied=OrdinaryFirstHookConfirmRequest{confirmation:Some(confirm.clone()),explicitly_run_audited_commit_msg:false};assert!(matches!(same_gen(&mut c,generation,Action::OrdinaryFirstHookConfirm(denied.clone())),Reply::Failure(_)));assert_unchanged(&unchanged,p);denied.explicitly_run_audited_commit_msg=true;
        let reply=same_gen(&mut c,generation,Action::OrdinaryFirstHookConfirm(denied.clone()));let Reply::OrdinaryFirstHookConfirm(result)=reply else{panic!("actual native rejection {reply:?}")};assert!(result.hook_executed&&result.source_unchanged&&!result.publication_attempted&&!result.publication_unknown&&result.result.is_none());assert_eq!(result.hook_exit_code,1);assert_eq!(result.safe_reason,"summary-prefix-required");assert_unchanged(&unchanged,p);assert!(!p.join(".git/refs/heads/main").exists());
        let duplicate=same_gen(&mut c,generation,Action::OrdinaryFirstHookConfirm(denied));assert!(matches!(duplicate,Reply::OrdinaryFirstHookConfirm(v)if v==result));assert_unchanged(&unchanged,p);
        scope.message="chore: 初始化导出服务".into();let generation=c.id+1;let reply=c.call(Action::OrdinaryFirstHookPlan(OrdinaryFirstHookPlanRequest{scope:Some(scope),explicitly_run_audited_commit_msg:true}));let Reply::OrdinaryFirstHookPlan(x)=reply else{panic!("corrected fresh plan {reply:?}")};assert!(x.exact_policy_verified&&x.hook_run_pending);let plan=x.plan.unwrap();assert_unchanged(&unchanged,p);
        let retained=Path::new("/tmp").canonicalize().unwrap().join(format!("gitdock-ordinary-first-{}",plan.vault_id));let confirmation=OrdinaryFirstHookConfirmRequest{confirmation:Some(make(&plan)),explicitly_run_audited_commit_msg:true};
        let reply=same_gen(&mut c,generation,Action::OrdinaryFirstHookConfirm(confirmation.clone()));let Reply::OrdinaryFirstHookConfirm(out)=reply else{panic!("corrected actual native hook and commit {reply:?}")};assert!(out.hook_executed&&out.publication_attempted&&!out.publication_unknown&&out.safe_reason.is_empty());assert_eq!(out.hook_exit_code,0);let done=out.result.unwrap();assert_eq!(done.state,pb::FirstCommitTaskState::Completed as i32);assert_eq!(done.verified_commit_oid,plan.candidate_oid);
        assert_eq!(git(p,&["rev-list","--count","HEAD"]),b"1\n");assert_eq!(git(p,&["show","--numstat","--format=","HEAD"]),b"1\t0\t.gitignore\n16\t0\tREADME.md\n4\t0\tapplication.yml\n");assert_eq!(git(p,&["show","HEAD:application.yml"]),FIRST4);assert_eq!(std::fs::read(p.join("application.yml")).unwrap(),live);assert_eq!(std::fs::read(p.join("local.properties")).unwrap(),KEPT);assert_eq!(std::fs::read(p.join(".git/index")).unwrap(),raw);assert_eq!(std::fs::read(&hook).unwrap(),HOOK);let hook_now=std::fs::metadata(&hook).unwrap();assert_eq!((hook_now.dev(),hook_now.ino(),hook_now.mode()),(hook_initial.dev(),hook_initial.ino(),hook_initial.mode()));let now=std::fs::metadata(p.join("local.properties")).unwrap();assert_eq!((now.dev(),now.ino(),now.mode()),(ignored.dev(),ignored.ino(),ignored.mode()));let now=std::fs::metadata(p.join(".gitignore")).unwrap();assert_eq!((now.dev(),now.ino(),now.mode()),(shared.dev(),shared.ino(),shared.mode()));assert!(git(p,&["remote"]).is_empty());
        let after=snapshot(p);assert!(matches!(same_gen(&mut c,generation,Action::OrdinaryFirstHookConfirm(confirmation)),Reply::OrdinaryFirstHookConfirm(v)if v.result.as_ref().is_some_and(|s|s.task_id==done.task_id)));assert_unchanged(&after,p);
        c.close_cleanly();let(mut c,s)=open_workspace(p,cache.path());let rec=pb::OrdinaryFirstRecoverRequest{tree_id:s.tree_id,vault_id:plan.vault_id};let Reply::OrdinaryFirstHookRecover(v)=c.call(Action::OrdinaryFirstHookRecover(rec))else{panic!("audited hook recovery")};assert_eq!(v.task_id,done.task_id);assert_eq!(v.verified_commit_oid,done.verified_commit_oid);assert_unchanged(&after,p);c.close_cleanly();std::fs::remove_dir_all(rejected_vault).unwrap();std::fs::remove_dir_all(retained).unwrap();
    }
}
