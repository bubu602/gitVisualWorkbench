use super::*;
use gitdock_core::pb::{OrdinaryUntrackReviewQuery,OrdinaryUntrackBackupQuery,OrdinaryUntrackConfirmQuery,OrdinaryUntrackStatusQuery,OrdinaryUntrackPhase as P};

fn fixture(format:&str)->TempDir{
    let d=TempDir::new().unwrap();let r=d.path();
    git(r,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
    for (k,v) in [("core.autocrlf","false"),("core.ignorecase","false"),("core.filemode","true")]{git(r,&["config",k,v]);}
    std::fs::write(r.join("selected.txt"),b"selected ordinary fixture\n").unwrap();
    std::fs::write(r.join("other.txt"),b"untouched ordinary fixture\n").unwrap();
    git(r,&["add","--","selected.txt","other.txt"]);
    git(r,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false","commit","-qm","fixture"]);
    d
}
fn private_vault()->TempDir{
    let d=TempDir::new().unwrap();
    #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;std::fs::set_permissions(d.path(),std::fs::Permissions::from_mode(0o700)).unwrap();}
    d
}
#[test]
fn ordinary_untrack_actual_pinned_review_backup_confirm_both_formats(){
    let pin=option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("");
    let require=std::env::var("GITDOCK_REQUIRE_PINNED_OWNED_TEST").as_deref()==Ok("1");
    if require{assert_eq!(pin.len(),64);}
    for fmt in ["sha1","sha256"]{
        let d=fixture(fmt);let dir=d.path();let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};let before=snapshot(dir);
        let review=Action::OrdinaryUntrackReview(OrdinaryUntrackReviewQuery{tree_id:repo.tree_id.clone(),path_key:b"selected.txt".to_vec(),explicitly_read_selected:true});
        let response=c.call(review);
        if pin.is_empty()||!cfg!(target_os="linux"){
            assert!(matches!(response,Reply::Failure(_)));assert_unchanged(&before,dir);continue;
        }
        let Reply::OrdinaryUntrackReview(v)=response else{panic!("review {response:?}")};
        assert!(v.raw_equal_head_index_live&&v.candidate_verified&&v.working_file_retained&&v.entries_before==2&&v.entries_after==1);
        assert_unchanged(&before,dir);
        let vault=private_vault();let path=vault.path().canonicalize().unwrap();
        let response=c.call(Action::OrdinaryUntrackBackup(OrdinaryUntrackBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),
            vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true}));
        let Reply::OrdinaryUntrackBackup(b)=response else{panic!("backup refusal: {response:?}")};
        assert!(b.independently_verified&&b.receipt_digest.len()==32&&b.challenge.len()==32&&path.join(&b.backup_relative_path).is_file()&&path.join(&b.receipt_relative_path).is_file());
        assert_unchanged(&before,dir);
        let backup_bytes=std::fs::read(path.join(&b.backup_relative_path)).unwrap();
        let old_index=before.get(Path::new(".git/index")).unwrap().as_ref().unwrap();
        assert!(backup_bytes.windows(old_index.len()).any(|w|w==old_index.as_slice()));
        assert!(backup_bytes.windows(b"selected ordinary fixture\n".len()).any(|w|w==b"selected ordinary fixture\n"));
        let confirm=|yes|Action::OrdinaryUntrackConfirm(OrdinaryUntrackConfirmQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),
            receipt_digest:b.receipt_digest.clone(),challenge:b.challenge.clone(),explicitly_confirmed:yes,explicitly_recheck_selected:true});
        assert!(matches!(c.call(confirm(false)),Reply::Failure(_)));assert_unchanged(&before,dir);
        let Reply::OrdinaryUntrackConfirm(s)=c.call(confirm(true))else{panic!("confirm")};
        assert_eq!(s.phase,P::Completed as i32,"{s:?}");assert!(s.durable_backup_verified&&s.readback_verified&&s.working_file_retained&&s.index_only);
        let after=snapshot(dir);let changed:Vec<_>=before.keys().chain(after.keys()).filter(|p|before.get(*p)!=after.get(*p)).collect();
        assert!(changed.iter().all(|p|p.as_path()==Path::new(".git/index")));assert_ne!(before,after);
        let index=git(dir,&["ls-files","--stage","-z"]);assert!(String::from_utf8_lossy(&index).contains("other.txt")&&!String::from_utf8_lossy(&index).contains("selected.txt"));
        assert_eq!(std::fs::read(dir.join("selected.txt")).unwrap(),b"selected ordinary fixture\n");
        assert!(matches!(c.call(confirm(true)),Reply::Failure(_)));assert_unchanged(&after,dir);
        let Reply::OrdinaryUntrackStatus(s)=c.call(Action::OrdinaryUntrackStatus(OrdinaryUntrackStatusQuery{tree_id:repo.tree_id,plan_id:v.plan_id}))else{panic!("status")};
        assert_eq!(s.phase,P::Completed as i32);assert!(s.durable_backup_verified);assert_unchanged(&after,dir);
    }
}
#[cfg(target_os="linux")]
#[test]
fn ordinary_untrack_pinned_divergence_lock_backup_and_stale_refuse(){
    if option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("").is_empty(){return;}
    let d=fixture("sha1");let dir=d.path();let mut c=Client::new();c.hello();
    let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
    let q=||Action::OrdinaryUntrackReview(OrdinaryUntrackReviewQuery{tree_id:repo.tree_id.clone(),path_key:b"selected.txt".to_vec(),explicitly_read_selected:true});
    std::fs::write(dir.join("selected.txt"),b"changed live").unwrap();let before=snapshot(dir);assert!(matches!(c.call(q()),Reply::Failure(_)));assert_unchanged(&before,dir);
    std::fs::write(dir.join("selected.txt"),b"selected ordinary fixture\n").unwrap();
    std::fs::write(dir.join(".gitattributes"),b"selected.txt text\n").unwrap();let before=snapshot(dir);assert!(matches!(c.call(q()),Reply::Failure(_)));assert_unchanged(&before,dir);
    std::fs::remove_file(dir.join(".gitattributes")).unwrap();
    let Reply::OrdinaryUntrackReview(v)=c.call(q())else{panic!("review")};
    let vault=private_vault();let path=vault.path().canonicalize().unwrap();
    let Reply::OrdinaryUntrackBackup(b)=c.call(Action::OrdinaryUntrackBackup(OrdinaryUntrackBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),
        vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true}))else{panic!("backup")};
    let confirm=||Action::OrdinaryUntrackConfirm(OrdinaryUntrackConfirmQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),receipt_digest:b.receipt_digest.clone(),
        challenge:b.challenge.clone(),explicitly_confirmed:true,explicitly_recheck_selected:true});
    std::fs::write(dir.join(".git/index.lock"),b"external lock").unwrap();let before=snapshot(dir);
    assert!(matches!(c.call(confirm()),Reply::Failure(_)));assert_unchanged(&before,dir);
    std::fs::remove_file(dir.join(".git/index.lock")).unwrap();
    // A consumed final confirmation cannot be repeated after lock release.
    assert!(matches!(c.call(confirm()),Reply::Failure(_)));
    assert!(path.join(b.backup_relative_path).is_file());
    // A fresh independent review/backup proves actual stale-index refusal.
    let Reply::OrdinaryUntrackReview(v)=c.call(q())else{panic!("review second")};
    let second=private_vault();let path=second.path().canonicalize().unwrap();
    let Reply::OrdinaryUntrackBackup(b)=c.call(Action::OrdinaryUntrackBackup(OrdinaryUntrackBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),
        vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true}))else{panic!("second backup")};
    let confirm=||Action::OrdinaryUntrackConfirm(OrdinaryUntrackConfirmQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),receipt_digest:b.receipt_digest.clone(),
        challenge:b.challenge.clone(),explicitly_confirmed:true,explicitly_recheck_selected:true});
    std::fs::write(dir.join("other.txt"),b"changed other").unwrap();git(dir,&["add","other.txt"]);
    let before=snapshot(dir);assert!(matches!(c.call(confirm()),Reply::Failure(_)));assert_unchanged(&before,dir);
    assert!(path.join(b.backup_relative_path).is_file());
    // A real damaged durable backup blocks a fresh normal-path transaction.
    git(dir,&["reset","--mixed","HEAD"]);
    let Reply::OrdinaryUntrackReview(v)=c.call(q())else{panic!("review before tamper")};
    let third=private_vault();let path=third.path().canonicalize().unwrap();
    let Reply::OrdinaryUntrackBackup(b)=c.call(Action::OrdinaryUntrackBackup(OrdinaryUntrackBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),
        vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true}))else{panic!("third backup")};
    let confirm=Action::OrdinaryUntrackConfirm(OrdinaryUntrackConfirmQuery{tree_id:repo.tree_id,plan_id:v.plan_id,receipt_digest:b.receipt_digest,
        challenge:b.challenge,explicitly_confirmed:true,explicitly_recheck_selected:true});
    std::fs::write(path.join(b.backup_relative_path),b"fixture damaged backup").unwrap();
    let before=snapshot(dir);assert!(matches!(c.call(confirm),Reply::Failure(_)));assert_unchanged(&before,dir);
}

#[cfg(target_os="linux")]
#[test]
fn ordinary_untrack_failed_new_review_retires_prior_backed_up_confirmation(){
    if option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("").is_empty(){return;}
    for fmt in ["sha1","sha256"]{
        let d=fixture(fmt);let dir=d.path();let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let Reply::OrdinaryUntrackReview(v)=c.call(Action::OrdinaryUntrackReview(OrdinaryUntrackReviewQuery{
            tree_id:repo.tree_id.clone(),path_key:b"selected.txt".to_vec(),explicitly_read_selected:true}))else{panic!("review")};
        let vault=private_vault();let path=vault.path().canonicalize().unwrap();
        let Reply::OrdinaryUntrackBackup(b)=c.call(Action::OrdinaryUntrackBackup(OrdinaryUntrackBackupQuery{
            tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),vault_directory:path.to_str().unwrap().into(),
            explicitly_create_backup:true,explicitly_recheck_selected:true}))else{panic!("backup")};
        let before=snapshot(dir);
        // A new review fails, but must still retire the old authority.
        assert!(matches!(c.call(Action::OrdinaryUntrackReview(OrdinaryUntrackReviewQuery{
            tree_id:repo.tree_id.clone(),path_key:b"not-in-index".to_vec(),explicitly_read_selected:true})),Reply::Failure(_)));
        let response=c.call(Action::OrdinaryUntrackConfirm(OrdinaryUntrackConfirmQuery{
            tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),receipt_digest:b.receipt_digest,
            challenge:b.challenge,explicitly_confirmed:true,explicitly_recheck_selected:true}));
        assert!(matches!(response,Reply::Failure(f)if f.code==ErrorCode::StaleContext as i32));
        assert_unchanged(&before,dir);
        assert!(path.join(b.backup_relative_path).is_file());
    }
}
