use super::*;
use gitdock_core::pb::{OrdinaryUnstageReviewQuery,OrdinaryUnstageBackupQuery,OrdinaryUnstageConfirmQuery,OrdinaryUnstageStatusQuery,OrdinaryUnstagePhase as P};

fn fixture(format:&str)->TempDir{
    let d=TempDir::new().unwrap();let r=d.path();
    git(r,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
    for (k,v) in [("core.autocrlf","false"),("core.ignorecase","false"),("core.filemode","true")]{git(r,&["config",k,v]);}
    std::fs::write(r.join("selected.txt"),b"selected ordinary fixture\n").unwrap();
    std::fs::write(r.join("other.txt"),b"untouched ordinary fixture\n").unwrap();
    git(r,&["add","--","selected.txt","other.txt"]);
    git(r,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false","commit","-qm","fixture"]);
    std::fs::write(r.join("selected.txt"),b"selected staged version\n").unwrap();
    git(r,&["add","selected.txt"]);
    std::fs::write(r.join("selected.txt"),b"selected live independent edit\n").unwrap();
    std::fs::write(r.join("other.txt"),b"other staged version\n").unwrap();git(r,&["add","other.txt"]);
    d
}
fn private_vault()->TempDir{
    let d=TempDir::new().unwrap();
    #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;std::fs::set_permissions(d.path(),std::fs::Permissions::from_mode(0o700)).unwrap();}
    d
}
#[test]
fn ordinary_unstage_actual_pinned_review_backup_confirm_both_formats(){
    let pin=option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("");
    let require=std::env::var("GITDOCK_REQUIRE_PINNED_OWNED_TEST").as_deref()==Ok("1");
    if require{assert_eq!(pin.len(),64);}
    for fmt in ["sha1","sha256"]{
        let d=fixture(fmt);let dir=d.path();let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};let before=snapshot(dir);
        let review=Action::OrdinaryUnstageReview(OrdinaryUnstageReviewQuery{tree_id:repo.tree_id.clone(),path_key:b"selected.txt".to_vec(),explicitly_read_selected:true});
        let response=c.call(review);
        if pin.is_empty()||!cfg!(target_os="linux"){
            assert!(matches!(response,Reply::Failure(_)));assert_unchanged(&before,dir);continue;
        }
        let Reply::OrdinaryUnstageReview(v)=response else{panic!("review {response:?}")};
        assert!(v.existing_head_blob_verified&&v.candidate_verified&&v.working_file_retained&&v.independent_working_edits&&v.entries_before==2&&v.entries_after==2&&v.candidate_oid!=v.index_oid);
        assert_unchanged(&before,dir);
        let vault=private_vault();let path=vault.path().canonicalize().unwrap();
        let response=c.call(Action::OrdinaryUnstageBackup(OrdinaryUnstageBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),
            vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true}));
        let Reply::OrdinaryUnstageBackup(b)=response else{panic!("backup refusal: {response:?}")};
        assert!(b.independently_verified&&b.receipt_digest.len()==32&&b.challenge.len()==32&&path.join(&b.backup_relative_path).is_file()&&path.join(&b.receipt_relative_path).is_file());
        assert_unchanged(&before,dir);
        let backup_bytes=std::fs::read(path.join(&b.backup_relative_path)).unwrap();
        let old_index=before.get(Path::new(".git/index")).unwrap().as_ref().unwrap();
        assert!(backup_bytes.windows(old_index.len()).any(|w|w==old_index.as_slice()));
        assert!(backup_bytes.windows(b"selected staged version\n".len()).any(|w|w==b"selected staged version\n"));
        assert!(backup_bytes.windows(b"selected live independent edit\n".len()).any(|w|w==b"selected live independent edit\n"));
        let confirm=|yes|Action::OrdinaryUnstageConfirm(OrdinaryUnstageConfirmQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),
            receipt_digest:b.receipt_digest.clone(),challenge:b.challenge.clone(),explicitly_confirmed:yes,explicitly_recheck_selected:true});
        assert!(matches!(c.call(confirm(false)),Reply::Failure(_)));assert_unchanged(&before,dir);
        let Reply::OrdinaryUnstageConfirm(s)=c.call(confirm(true))else{panic!("confirm")};
        assert_eq!(s.phase,P::Completed as i32,"{s:?}");assert!(s.durable_backup_verified&&s.readback_verified&&s.working_file_retained&&s.index_only);
        let after=snapshot(dir);let changed:Vec<_>=before.keys().chain(after.keys()).filter(|p|before.get(*p)!=after.get(*p)).collect();
        assert!(changed.iter().all(|p|p.as_path()==Path::new(".git/index")));assert_ne!(before,after);
        assert_eq!(git(dir,&["show",":selected.txt"]),b"selected ordinary fixture\n");
        assert_eq!(git(dir,&["show",":other.txt"]),b"other staged version\n");
        assert_eq!(s.verified_candidate_oid,v.candidate_oid);
        assert_eq!(std::fs::read(dir.join("selected.txt")).unwrap(),b"selected live independent edit\n");
        assert!(matches!(c.call(confirm(true)),Reply::Failure(_)));assert_unchanged(&after,dir);
        let Reply::OrdinaryUnstageStatus(s)=c.call(Action::OrdinaryUnstageStatus(OrdinaryUnstageStatusQuery{tree_id:repo.tree_id,plan_id:v.plan_id}))else{panic!("status")};
        assert_eq!(s.phase,P::Completed as i32);assert!(s.durable_backup_verified);assert_unchanged(&after,dir);
    }
}
#[cfg(target_os="linux")]
#[test]
fn ordinary_unstage_pinned_divergence_lock_backup_and_stale_refuse(){
    if option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("").is_empty(){return;}
    let d=fixture("sha1");let dir=d.path();let mut c=Client::new();c.hello();
    let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
    let q=||Action::OrdinaryUnstageReview(OrdinaryUnstageReviewQuery{tree_id:repo.tree_id.clone(),path_key:b"selected.txt".to_vec(),explicitly_read_selected:true});
    git(dir,&["restore","--staged","--","selected.txt"]);let before=snapshot(dir);assert!(matches!(c.call(q()),Reply::Failure(_)));assert_unchanged(&before,dir);
    std::fs::write(dir.join("selected.txt"),b"selected staged version\n").unwrap();git(dir,&["add","selected.txt"]);
    std::fs::write(dir.join("selected.txt"),b"selected live independent edit\n").unwrap();
    std::fs::write(dir.join(".gitattributes"),b"selected.txt text\n").unwrap();let before=snapshot(dir);assert!(matches!(c.call(q()),Reply::Failure(_)));assert_unchanged(&before,dir);
    std::fs::remove_file(dir.join(".gitattributes")).unwrap();
    // An unrelated flagged record also refuses the complete raw index.
    git(dir,&["update-index","--assume-unchanged","other.txt"]);let before=snapshot(dir);
    assert!(matches!(c.call(q()),Reply::Failure(_)));assert_unchanged(&before,dir);
    git(dir,&["update-index","--no-assume-unchanged","other.txt"]);
    // Changing explicit selection invalidates a formerly reviewed path even
    // when the replacement selection cannot be reviewed.
    let Reply::OrdinaryUnstageReview(old)=c.call(q())else{panic!("initial review")};
    let before=snapshot(dir);
    assert!(matches!(c.call(Action::OrdinaryUnstageReview(OrdinaryUnstageReviewQuery{
        tree_id:repo.tree_id.clone(),path_key:b"missing.txt".to_vec(),explicitly_read_selected:true})),Reply::Failure(_)));
    let revoked_vault=private_vault();let revoked_path=revoked_vault.path().canonicalize().unwrap();
    assert!(matches!(c.call(Action::OrdinaryUnstageBackup(OrdinaryUnstageBackupQuery{
        tree_id:repo.tree_id.clone(),plan_id:old.plan_id,vault_directory:revoked_path.to_str().unwrap().into(),
        explicitly_create_backup:true,explicitly_recheck_selected:true})),Reply::Failure(_)));
    assert!(std::fs::read_dir(&revoked_path).unwrap().next().is_none());assert_unchanged(&before,dir);
    let Reply::OrdinaryUnstageReview(v)=c.call(q())else{panic!("review")};
    let vault=private_vault();let path=vault.path().canonicalize().unwrap();
    let Reply::OrdinaryUnstageBackup(b)=c.call(Action::OrdinaryUnstageBackup(OrdinaryUnstageBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),
        vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true}))else{panic!("backup")};
    let confirm=||Action::OrdinaryUnstageConfirm(OrdinaryUnstageConfirmQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),receipt_digest:b.receipt_digest.clone(),
        challenge:b.challenge.clone(),explicitly_confirmed:true,explicitly_recheck_selected:true});
    std::fs::write(dir.join(".git/index.lock"),b"external lock").unwrap();let before=snapshot(dir);
    assert!(matches!(c.call(confirm()),Reply::Failure(_)));assert_unchanged(&before,dir);
    std::fs::remove_file(dir.join(".git/index.lock")).unwrap();
    // A consumed final confirmation cannot be repeated after lock release.
    assert!(matches!(c.call(confirm()),Reply::Failure(_)));
    assert!(path.join(b.backup_relative_path).is_file());
    // A fresh independent review/backup proves actual stale-index refusal.
    let Reply::OrdinaryUnstageReview(v)=c.call(q())else{panic!("review second")};
    let second=private_vault();let path=second.path().canonicalize().unwrap();
    let Reply::OrdinaryUnstageBackup(b)=c.call(Action::OrdinaryUnstageBackup(OrdinaryUnstageBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),
        vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true}))else{panic!("second backup")};
    let confirm=||Action::OrdinaryUnstageConfirm(OrdinaryUnstageConfirmQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),receipt_digest:b.receipt_digest.clone(),
        challenge:b.challenge.clone(),explicitly_confirmed:true,explicitly_recheck_selected:true});
    std::fs::write(dir.join("other.txt"),b"changed other").unwrap();git(dir,&["add","other.txt"]);
    let before=snapshot(dir);assert!(matches!(c.call(confirm()),Reply::Failure(_)));assert_unchanged(&before,dir);
    assert!(path.join(b.backup_relative_path).is_file());
    // A real damaged durable backup blocks a fresh normal-path transaction.
    git(dir,&["restore","--staged","--","other.txt"]);
    let Reply::OrdinaryUnstageReview(v)=c.call(q())else{panic!("review before tamper")};
    let third=private_vault();let path=third.path().canonicalize().unwrap();
    let Reply::OrdinaryUnstageBackup(b)=c.call(Action::OrdinaryUnstageBackup(OrdinaryUnstageBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),
        vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true}))else{panic!("third backup")};
    let confirm=Action::OrdinaryUnstageConfirm(OrdinaryUnstageConfirmQuery{tree_id:repo.tree_id,plan_id:v.plan_id,receipt_digest:b.receipt_digest,
        challenge:b.challenge,explicitly_confirmed:true,explicitly_recheck_selected:true});
    std::fs::write(path.join(b.backup_relative_path),b"fixture damaged backup").unwrap();
    let before=snapshot(dir);assert!(matches!(c.call(confirm),Reply::Failure(_)));assert_unchanged(&before,dir);
}
