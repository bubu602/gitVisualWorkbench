#![cfg(target_os="linux")]
use super::*;
use gitdock_core::pb::{RawWorktreePrepareQuery,OrdinaryStagePreviewQuery,OrdinaryStageBuildQuery,StageEdit,
    OrdinaryStagePublicationReviewQuery,OrdinaryStagePublicationReview,OrdinaryStagePublicationBackupQuery,OrdinaryStagePublicationBackup,
    OrdinaryStagePublicationConfirmQuery,OrdinaryStagePublicationStatusQuery,OrdinaryStagePublicationPhase as Phase,PreviewLineKind};
const FIRST5:&[u8]=b"export:\n  worker:\n    threads: 4\n    queue-size: 500\n    api-key: fixture-only\n";
fn native_hash(root:&Path,data:&[u8],write:bool)->String{
    let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
    cmd.current_dir(root).args(["hash-object","--no-filters","--stdin"]);if write{cmd.arg("-w");}
    let mut p=cmd.env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    p.stdin.take().unwrap().write_all(data).unwrap();let out=p.wait_with_output().unwrap();assert!(out.status.success());String::from_utf8(out.stdout).unwrap().trim().into()
}
fn fixture(fmt:&str,existing:bool)->(TempDir,String,Vec<u8>){
    let source=TempDir::new().unwrap();let r=source.path();
    git(r,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
    for(k,v)in[("core.autocrlf","false"),("core.ignorecase","false"),("core.filemode","true")]{git(r,&["config",k,v]);}
    std::fs::write(r.join("application.yml"),b"").unwrap();std::fs::write(r.join("other.txt"),b"retained\n").unwrap();
    git(r,&["add","--","application.yml","other.txt"]);
    git(r,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false","commit","-qm","fixture"]);
    let mut live=FIRST5.to_vec();live.extend_from_slice(b"    debug: true\n    trace: true\n");std::fs::write(r.join("application.yml"),&live).unwrap();
    let expected=native_hash(r,FIRST5,existing);(source,expected,live)
}
fn review(c:&mut Client,staged:&gitdock_core::pb::StagedList)->Action{
    let q=RawWorktreePrepareQuery{tree_id:staged.tree_id.clone(),staged_snapshot_id:staged.snapshot_id.clone(),path_key:b"application.yml".to_vec()};
    let Reply::RawWorktreePlan(raw)=c.call(Action::RawWorktreePrepare(q.clone()))else{panic!("raw prepare")};
    let Reply::OrdinaryStagePreview(p)=c.call(Action::OrdinaryStagePreview(OrdinaryStagePreviewQuery{selection:Some(q.clone()),raw_plan_id:raw.plan_id,confirm_private_preview:true}))else{panic!("stage preview")};
    assert_eq!(p.total_rows,7);assert_eq!(p.lines[4].kind(),PreviewLineKind::PreviewMasked);
    let selected=p.lines.iter().take(5).map(|r|StageEdit{hunk:r.hunk,added:r.added,ordinal:r.ordinal}).collect();
    Action::OrdinaryStagePublicationReview(OrdinaryStagePublicationReviewQuery{selection:Some(OrdinaryStageBuildQuery{selection:Some(q),
        session_id:p.session_id,total_rows:p.total_rows,selected,confirm_private_candidate:true,confirm_masked_rows:true}),explicitly_review_real_stage:true,explicitly_review_new_blob:false})
}
fn backup(c:&mut Client,v:&OrdinaryStagePublicationReview,vault:&TempDir)->OrdinaryStagePublicationBackup{
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(vault.path(),std::fs::Permissions::from_mode(0o700)).unwrap();let path=vault.path().canonicalize().unwrap();
    let r=c.call(Action::OrdinaryStagePublicationBackup(OrdinaryStagePublicationBackupQuery{tree_id:v.selection.as_ref().unwrap().tree_id.clone(),
        plan_id:v.plan_id.clone(),vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true}));
    let Reply::OrdinaryStagePublicationBackup(b)=r else{panic!("backup {r:?}")};assert!(b.independently_verified);b
}
fn confirm(b:&OrdinaryStagePublicationBackup,yes:bool)->Action{
    Action::OrdinaryStagePublicationConfirm(OrdinaryStagePublicationConfirmQuery{tree_id:b.tree_id.clone(),plan_id:b.plan_id.clone(),
        receipt_digest:b.receipt_digest.clone(),challenge:b.challenge.clone(),explicitly_confirmed:yes,explicitly_recheck_selected:true,explicitly_publish_new_blob:false})
}
fn pinned()->bool{
    let pin=option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("");
    if std::env::var("GITDOCK_REQUIRE_PINNED_OWNED_TEST").as_deref()==Ok("1"){assert_eq!(pin.len(),64);}pin.len()==64
}
#[test]
fn ordinary_stage_publication_real_existing_candidate_first_five_both_formats(){
    for fmt in ["sha1","sha256"]{
        let (source,expected,live)=fixture(fmt,true);let r=source.path();let cache=TempDir::new().unwrap();
        let(mut c,staged)=open_workspace(r,cache.path());let before=snapshot(r);
        let action=review(&mut c,&staged);let response=c.call(action.clone());
        if !pinned(){assert!(matches!(response,Reply::Failure(_)));assert_unchanged(&before,r);continue;}
        let Reply::OrdinaryStagePublicationReview(v)=response else{panic!("review {response:?}")};
        assert_eq!(v.candidate_oid,expected);assert_eq!(v.selected_edits,5);assert_eq!(v.unselected_edits,2);
        assert!(v.source_candidate_exists&&v.private_index_verified&&v.raw_only);assert_unchanged(&before,r);
        let vault=TempDir::new().unwrap();let b=backup(&mut c,&v,&vault);assert_unchanged(&before,r);
        let backup_bytes=std::fs::read(vault.path().join(&b.backup_relative_path)).unwrap();
        let old_raw=before.get(Path::new(".git/index")).unwrap().as_ref().unwrap();
        assert!(backup_bytes.windows(old_raw.len()).any(|w|w==old_raw.as_slice()));
        assert!(backup_bytes.windows(live.len()).any(|w|w==live.as_slice()));
        assert!(matches!(c.call(confirm(&b,false)),Reply::Failure(_)));assert_unchanged(&before,r);
        let response=c.call(confirm(&b,true));let Reply::OrdinaryStagePublicationConfirm(status)=response else{panic!("confirm {response:?}")};
        assert_eq!(status.phase,Phase::Completed as i32,"{status:?}");assert!(status.readback_verified&&status.durable_backup_verified&&status.working_file_retained&&status.index_only);
        assert_eq!(status.verified_candidate_oid,expected);
        let after=snapshot(r);assert_ne!(before,after);
        assert!(before.keys().chain(after.keys()).filter(|p|before.get(*p)!=after.get(*p)).all(|p|p.as_path()==Path::new(".git/index")));
        assert_eq!(git(r,&["show",":application.yml"]),FIRST5);assert_eq!(std::fs::read(r.join("application.yml")).unwrap(),live);assert_eq!(git(r,&["show",":other.txt"]),b"retained\n");
        assert!(matches!(c.call(confirm(&b,true)),Reply::Failure(_)));assert_unchanged(&after,r);
        let Reply::OrdinaryStagePublicationStatus(status)=c.call(Action::OrdinaryStagePublicationStatus(OrdinaryStagePublicationStatusQuery{tree_id:b.tree_id,plan_id:b.plan_id}))else{panic!("status")};
        assert_eq!(status.phase,Phase::Completed as i32);assert_unchanged(&after,r);
    }
}
#[test]
fn ordinary_stage_publication_missing_object_and_stale_lock_never_write(){
    if !pinned(){return;}
    for fmt in ["sha1","sha256"]{
        let (source,_,_)=fixture(fmt,false);let r=source.path();let cache=TempDir::new().unwrap();let(mut c,staged)=open_workspace(r,cache.path());
        let before=snapshot(r);let action=review(&mut c,&staged);let response=c.call(action.clone());
        assert!(matches!(response,Reply::Failure(f)if f.code==ErrorCode::Unsupported as i32));assert_unchanged(&before,r);
        assert!(matches!(c.call(action),Reply::Failure(_)));assert_unchanged(&before,r);
        c.close_cleanly();
        let (source,_,_)=fixture(fmt,true);let r=source.path();let cache=TempDir::new().unwrap();let(mut c,staged)=open_workspace(r,cache.path());
        let action=review(&mut c,&staged);let Action::OrdinaryStagePublicationReview(mut masked)=action.clone()else{panic!("review action")};
        masked.selection.as_mut().unwrap().confirm_masked_rows=false;let before=snapshot(r);
        assert!(matches!(c.call(Action::OrdinaryStagePublicationReview(masked)),Reply::Failure(f)if f.code==ErrorCode::TrustRequired as i32));
        assert!(matches!(c.call(action),Reply::Failure(_)));assert_unchanged(&before,r);
        let action=review(&mut c,&staged);let Action::OrdinaryStagePublicationReview(mut forged)=action.clone()else{panic!("review action")};
        forged.selection.as_mut().unwrap().selected[0].ordinal=999;
        assert!(matches!(c.call(Action::OrdinaryStagePublicationReview(forged)),Reply::Failure(_)));
        assert!(matches!(c.call(action),Reply::Failure(_)));assert_unchanged(&before,r);
        let action=review(&mut c,&staged);let response=c.call(action);let Reply::OrdinaryStagePublicationReview(v)=response else{panic!("review {response:?}")};
        let vault=TempDir::new().unwrap();let b=backup(&mut c,&v,&vault);std::fs::write(r.join(".git/index.lock"),b"outside lock").unwrap();
        let before=snapshot(r);assert!(matches!(c.call(confirm(&b,true)),Reply::Failure(_)));assert_unchanged(&before,r);
        std::fs::remove_file(r.join(".git/index.lock")).unwrap();let before=snapshot(r);
        assert!(matches!(c.call(confirm(&b,true)),Reply::Failure(_)));assert_unchanged(&before,r);
    }
}


fn new_review(c:&mut Client,staged:&gitdock_core::pb::StagedList)->Action{
    let Action::OrdinaryStagePublicationReview(mut q)=review(c,staged)else{panic!("review action")};q.explicitly_review_new_blob=true;Action::OrdinaryStagePublicationReview(q)
}
fn new_confirm(b:&OrdinaryStagePublicationBackup)->Action{
    let Action::OrdinaryStagePublicationConfirm(mut q)=confirm(b,true)else{panic!("confirm action")};q.explicitly_publish_new_blob=true;Action::OrdinaryStagePublicationConfirm(q)
}
fn loose_path(oid:&str)->PathBuf{Path::new(".git/objects").join(&oid[..2]).join(&oid[2..])}
#[test]
fn ordinary_stage_publication_new_native_blob_first_five_both_formats(){
    if !pinned(){return;}
    for fmt in ["sha1","sha256"]{
        let (source,expected,live)=fixture(fmt,false);let r=source.path();let object=loose_path(&expected);
        assert!(!r.join(&object).exists());
        // Cover the existing fanout path explicitly as well as the common
        // missing fanout case (SHA1 may exceptionally already have that prefix).
        if fmt=="sha256"{std::fs::create_dir_all(r.join(object.parent().unwrap())).unwrap();}
        let fanout_before=r.join(object.parent().unwrap()).exists();
        let cache=TempDir::new().unwrap();let(mut c,staged)=open_workspace(r,cache.path());let before=snapshot(r);
        let action=new_review(&mut c,&staged);let response=c.call(action.clone());
        let Reply::OrdinaryStagePublicationReview(v)=response else{panic!("new blob review {response:?}")};
        assert_eq!(v.candidate_oid,expected);assert_eq!(v.selected_edits,5);assert_eq!(v.unselected_edits,2);
        assert!(v.new_blob_required&&!v.source_candidate_exists&&v.private_index_verified&&v.raw_only);
        assert_unchanged(&before,r);assert_eq!(r.join(object.parent().unwrap()).exists(),fanout_before);
        let vault=TempDir::new().unwrap();let b=backup(&mut c,&v,&vault);assert_unchanged(&before,r);
        assert!(!r.join(&object).exists());assert_eq!(r.join(object.parent().unwrap()).exists(),fanout_before);
        let receipt=std::fs::read(vault.path().join(&b.receipt_relative_path)).unwrap();
        assert!(receipt.windows(expected.len()).any(|w|w==expected.as_bytes()));
        // Explicit final confirmation without the new-object permission
        // must refuse without even creating the fanout; a later fully
        // explicit confirmation can consume the reviewed backup once.
        assert!(matches!(c.call(confirm(&b,true)),Reply::Failure(_)));assert_unchanged(&before,r);
        assert_eq!(r.join(object.parent().unwrap()).exists(),fanout_before);
        let response=c.call(new_confirm(&b));let Reply::OrdinaryStagePublicationConfirm(status)=response else{panic!("new blob confirm {response:?}")};
        assert_eq!(status.phase,Phase::Completed as i32,"{status:?}");
        assert!(status.readback_verified&&status.durable_backup_verified&&status.working_file_retained&&!status.index_only&&status.new_blob_may_exist&&status.new_blob_verified);
        assert_eq!(status.verified_candidate_oid,expected);
        assert!(r.join(&object).is_file());let after=snapshot(r);
        let changed=before.keys().chain(after.keys()).filter(|p|before.get(*p)!=after.get(*p)).cloned().collect::<std::collections::BTreeSet<_>>();
        let mut expected_changed=[PathBuf::from(".git/index"),object.clone()].into_iter().collect::<std::collections::BTreeSet<_>>();
        if !fanout_before{expected_changed.insert(object.parent().unwrap().to_path_buf());}
        assert_eq!(changed,expected_changed);
        use std::os::unix::fs::MetadataExt;let m=std::fs::symlink_metadata(r.join(&object)).unwrap();assert_eq!(m.nlink(),1);assert_eq!(m.mode()&0o777,0o444);
        if !fanout_before{assert_eq!(std::fs::read_dir(r.join(object.parent().unwrap())).unwrap().count(),1);}
        assert_eq!(git(r,&["cat-file","blob",&expected]),FIRST5);assert_eq!(git(r,&["show",":application.yml"]),FIRST5);
        assert_eq!(std::fs::read(r.join("application.yml")).unwrap(),live);assert_eq!(git(r,&["show",":other.txt"]),b"retained\n");
        assert!(matches!(c.call(new_confirm(&b)),Reply::Failure(_)));assert_unchanged(&after,r);
        let Reply::OrdinaryStagePublicationStatus(status)=c.call(Action::OrdinaryStagePublicationStatus(OrdinaryStagePublicationStatusQuery{tree_id:b.tree_id,plan_id:b.plan_id}))else{panic!("status")};
        assert_eq!(status.phase,Phase::Completed as i32);assert!(status.new_blob_verified);assert_unchanged(&after,r);
    }
}
#[test]
fn ordinary_stage_publication_new_blob_external_winner_before_final_refuses_without_overwrite(){
    if !pinned(){return;}
    let (source,expected,_)=fixture("sha256",false);let r=source.path();let cache=TempDir::new().unwrap();
    let(mut c,staged)=open_workspace(r,cache.path());let before=snapshot(r);let q=new_review(&mut c,&staged);
    let Reply::OrdinaryStagePublicationReview(v)=c.call(q)else{panic!("review")};assert_unchanged(&before,r);
    let vault=TempDir::new().unwrap();let b=backup(&mut c,&v,&vault);assert_unchanged(&before,r);
    assert_eq!(native_hash(r,FIRST5,true),expected);let won=snapshot(r);assert_ne!(before,won);
    assert!(matches!(c.call(new_confirm(&b)),Reply::Failure(_)));assert_unchanged(&won,r);
    assert!(matches!(c.call(new_confirm(&b)),Reply::Failure(_)));assert_unchanged(&won,r);
}
#[test]
fn ordinary_stage_publication_new_blob_external_live_change_after_link_reports_unknown(){
    if !pinned(){return;}
    let (source,expected,_)=fixture("sha256",false);let r=source.path();let object=loose_path(&expected);
    std::fs::create_dir_all(r.join(object.parent().unwrap())).unwrap();let cache=TempDir::new().unwrap();
    let(mut c,staged)=open_workspace(r,cache.path());let q=new_review(&mut c,&staged);
    let Reply::OrdinaryStagePublicationReview(v)=c.call(q)else{panic!("review")};let vault=TempDir::new().unwrap();let b=backup(&mut c,&v,&vault);
    let old_index=std::fs::read(r.join(".git/index")).unwrap();let old_head=std::fs::read(r.join(".git/HEAD")).unwrap();
    let id=c.send(new_confirm(&b));let start=std::time::Instant::now();
    // Observe irreversible actual source object creation, not a fixture
    // hook/custom executable. Pinned native source verification and full
    // source rechecks follow the link before index CAS.
    while !r.join(&object).exists(){assert!(start.elapsed()<std::time::Duration::from_secs(120),"actual source loose object link not reached");std::thread::sleep(std::time::Duration::from_millis(1));}
    std::fs::write(r.join("application.yml"),b"outside change after object link\n").unwrap();
    let response=c.receive();assert_eq!(response.request_id,id);
    let status=match response.result{Some(Reply::OrdinaryStagePublicationConfirm(status))=>status,other=>panic!("confirmed result {other:?}")};
    assert_eq!(status.phase,Phase::Unknown as i32,"{status:?}");assert!(status.new_blob_may_exist&&!status.readback_verified&&!status.new_blob_verified);
    assert_eq!(std::fs::read(r.join(".git/index")).unwrap(),old_index);assert_eq!(std::fs::read(r.join(".git/HEAD")).unwrap(),old_head);
    assert_eq!(std::fs::read(r.join("application.yml")).unwrap(),b"outside change after object link\n");assert_eq!(git(r,&["cat-file","blob",&expected]),FIRST5);
    let after=snapshot(r);assert!(matches!(c.call(new_confirm(&b)),Reply::Failure(_)));assert_unchanged(&after,r);
}

#[test]
fn ordinary_stage_publication_new_blob_cancel_after_link_persists_terminal_unknown(){
    if !pinned(){return;}
    let (source,expected,live)=fixture("sha256",false);let r=source.path();let object=loose_path(&expected);
    std::fs::create_dir_all(r.join(object.parent().unwrap())).unwrap();let cache=TempDir::new().unwrap();let(mut c,staged)=open_workspace(r,cache.path());
    let q=new_review(&mut c,&staged);let Reply::OrdinaryStagePublicationReview(v)=c.call(q)else{panic!("review")};
    let vault=TempDir::new().unwrap();let b=backup(&mut c,&v,&vault);
    let prior=std::fs::read(r.join(".git/index")).unwrap();let id=c.send(new_confirm(&b));let start=std::time::Instant::now();
    while !r.join(&object).exists(){assert!(start.elapsed()<std::time::Duration::from_secs(120),"source object link did not occur");std::thread::sleep(std::time::Duration::from_millis(1));}
    let cid=c.send(Action::Cancel(gitdock_core::pb::Cancel{target_request_id:id}));
    let ack=c.receive();assert_eq!(ack.request_id,cid);assert!(matches!(ack.result,Some(Reply::Cancel(v))if v.accepted));
    let result=c.receive();assert_eq!(result.request_id,id);let Some(Reply::OrdinaryStagePublicationConfirm(terminal))=result.result else{panic!("typed canceled stage outcome")};
    assert_eq!(terminal.phase,Phase::Unknown as i32);assert!(!terminal.index_only&&terminal.new_blob_may_exist&&!terminal.new_blob_verified&&!terminal.readback_verified&&terminal.verified_candidate_oid.is_empty());
    // The dispatcher preserves the typed terminal outcome; separate explicit
    // readback proves the durable backup without resuming the consumed plan.
    let Reply::OrdinaryStagePublicationStatus(status)=c.call(Action::OrdinaryStagePublicationStatus(OrdinaryStagePublicationStatusQuery{tree_id:b.tree_id.clone(),plan_id:b.plan_id.clone()}))else{panic!("status")};
    assert_eq!(status.phase,Phase::Unknown as i32);assert!(status.durable_backup_verified&&status.new_blob_may_exist&&!status.readback_verified);
    assert_eq!(std::fs::read(r.join(".git/index")).unwrap(),prior);assert_eq!(std::fs::read(r.join("application.yml")).unwrap(),live);assert_eq!(git(r,&["cat-file","blob",&expected]),FIRST5);
    let records=vault.path().join("gitdock-task-store-v1");let terminal=std::fs::read_dir(records).unwrap().filter_map(|e|e.ok()).filter_map(|e|std::fs::read(e.path()).ok()).find(|b|b.starts_with(b"GDSPRESULT\x02")).expect("terminal record durable after cancellation");
    assert_eq!(terminal[b"GDSPRESULT\x02".len()+32],Phase::Unknown as u8);
    let after=snapshot(r);assert!(matches!(c.call(new_confirm(&b)),Reply::Failure(_)));assert_unchanged(&after,r);
}
