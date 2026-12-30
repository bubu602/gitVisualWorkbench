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
