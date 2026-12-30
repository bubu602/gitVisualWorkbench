use super::*;
use gitdock_core::pb::{OrdinaryRestoreReviewQuery,OrdinaryRestoreBackupQuery,OrdinaryRestoreConfirmQuery,OrdinaryRestoreStatusQuery,OrdinaryRestorePhase as P};

fn fixture(format:&str)->TempDir{
    let d=TempDir::new().unwrap();let r=d.path();
    git(r,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
    for (k,v) in [("core.autocrlf","false"),("core.ignorecase","false"),("core.filemode","true")]{git(r,&["config",k,v]);}
    std::fs::write(r.join("selected.txt"),b"selected ordinary fixture\n").unwrap();
    std::fs::write(r.join("other.txt"),b"untouched ordinary fixture\n").unwrap();
    git(r,&["add","--","selected.txt","other.txt"]);
    git(r,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false","commit","-qm","fixture"]);
    std::fs::write(r.join("selected.txt"),b"new staged object\n").unwrap();
    #[cfg(unix)] {use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(r.join("selected.txt"),std::fs::Permissions::from_mode(0o755)).unwrap();}
    git(r,&["add","selected.txt"]);
    std::fs::remove_file(r.join("selected.txt")).unwrap();
    d
}
fn private_vault()->TempDir{
    let d=TempDir::new().unwrap();
    #[cfg(unix)] {use std::os::unix::fs::PermissionsExt;std::fs::set_permissions(d.path(),std::fs::Permissions::from_mode(0o700)).unwrap();}
    d
}
#[test]
fn ordinary_restore_actual_pinned_review_backup_confirm_both_formats(){
    let pin=option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("");
    let require=std::env::var("GITDOCK_REQUIRE_PINNED_OWNED_TEST").as_deref()==Ok("1");
    if require{assert_eq!(pin.len(),64);}
    for fmt in ["sha1","sha256"]{
        let d=fixture(fmt);let dir=d.path();let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};let before=snapshot(dir);
        let review=Action::OrdinaryRestoreReview(OrdinaryRestoreReviewQuery{tree_id:repo.tree_id.clone(),path_key:b"selected.txt".to_vec(),explicitly_read_selected:true});
        let response=c.call(review);
        if pin.is_empty()||!cfg!(target_os="linux"){
            assert!(matches!(response,Reply::Failure(_)));assert_unchanged(&before,dir);continue;
        }
        let Reply::OrdinaryRestoreReview(v)=response else{panic!("review {response:?}")};
        assert!(v.target_missing&&v.candidate_verified&&!v.working_file_restored&&v.entries_before==2&&v.entries_after==2);
        assert_unchanged(&before,dir);
        let vault=private_vault();let path=vault.path().canonicalize().unwrap();
        let response=c.call(Action::OrdinaryRestoreBackup(OrdinaryRestoreBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),
            vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true}));
        let Reply::OrdinaryRestoreBackup(b)=response else{panic!("backup refusal: {response:?}")};
        assert!(b.independently_verified&&b.receipt_digest.len()==32&&b.challenge.len()==32&&path.join(&b.backup_relative_path).is_file()&&path.join(&b.receipt_relative_path).is_file());
        assert_unchanged(&before,dir);
        let backup_bytes=std::fs::read(path.join(&b.backup_relative_path)).unwrap();
        let old_index=before.get(Path::new(".git/index")).unwrap().as_ref().unwrap();
        assert!(backup_bytes.windows(old_index.len()).any(|w|w==old_index.as_slice()));
        assert!(backup_bytes.windows(b"new staged object\n".len()).any(|w|w==b"new staged object\n"));
        let confirm=|yes|Action::OrdinaryRestoreConfirm(OrdinaryRestoreConfirmQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),
            receipt_digest:b.receipt_digest.clone(),challenge:b.challenge.clone(),explicitly_confirmed:yes,explicitly_recheck_selected:true});
        assert!(matches!(c.call(confirm(false)),Reply::Failure(_)));assert_unchanged(&before,dir);
        let Reply::OrdinaryRestoreConfirm(s)=c.call(confirm(true))else{panic!("confirm")};
        assert_eq!(s.phase,P::Completed as i32,"{s:?}");assert!(s.durable_backup_verified&&s.readback_verified&&s.working_file_restored&&s.index_unchanged);
        let after=snapshot(dir);let changed:Vec<_>=before.keys().chain(after.keys()).filter(|p|before.get(*p)!=after.get(*p)).collect();
        assert!(changed.iter().all(|p|p.as_path()==Path::new("selected.txt")));assert_ne!(before,after);
        let index=git(dir,&["ls-files","--stage","-z"]);assert!(String::from_utf8_lossy(&index).contains("other.txt")&&String::from_utf8_lossy(&index).contains("selected.txt"));
        assert_eq!(std::fs::read(dir.join("selected.txt")).unwrap(),b"new staged object\n");
        #[cfg(unix)] {use std::os::unix::fs::PermissionsExt; assert_eq!(std::fs::metadata(dir.join("selected.txt")).unwrap().permissions().mode()&0o777,0o755);}
        assert!(matches!(c.call(confirm(true)),Reply::Failure(_)));assert_unchanged(&after,dir);
        let Reply::OrdinaryRestoreStatus(s)=c.call(Action::OrdinaryRestoreStatus(OrdinaryRestoreStatusQuery{tree_id:repo.tree_id,plan_id:v.plan_id}))else{panic!("status")};
        assert_eq!(s.phase,P::Completed as i32);assert!(s.durable_backup_verified);assert_unchanged(&after,dir);
    }
}

#[cfg(target_os="linux")]
#[test]
fn ordinary_restore_occupied_after_backup_and_existing_paths_refused(){
    if option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("").is_empty(){return;}
    let d=fixture("sha1");let dir=d.path();let mut c=Client::new();c.hello();
    let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
    let q=||Action::OrdinaryRestoreReview(OrdinaryRestoreReviewQuery{tree_id:repo.tree_id.clone(),path_key:b"selected.txt".to_vec(),explicitly_read_selected:true});
    let Reply::OrdinaryRestoreReview(v)=c.call(q())else{panic!("review")};
    let vault=private_vault();let path=vault.path().canonicalize().unwrap();
    let Reply::OrdinaryRestoreBackup(b)=c.call(Action::OrdinaryRestoreBackup(OrdinaryRestoreBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true}))else{panic!("backup")};
    std::fs::write(dir.join("selected.txt"),b"external new data").unwrap();let before=snapshot(dir);
    let confirm=||Action::OrdinaryRestoreConfirm(OrdinaryRestoreConfirmQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),receipt_digest:b.receipt_digest.clone(),challenge:b.challenge.clone(),explicitly_confirmed:true,explicitly_recheck_selected:true});
    assert!(matches!(c.call(confirm()),Reply::Failure(_)));assert_unchanged(&before,dir);
    assert!(matches!(c.call(confirm()),Reply::Failure(_)));assert_unchanged(&before,dir);
    assert!(matches!(c.call(q()),Reply::Failure(_)));assert_unchanged(&before,dir);
    assert!(path.join(b.backup_relative_path).is_file());
}

#[cfg(target_os="linux")]
#[test]
fn ordinary_restore_lock_and_changed_index_or_backup_refuse(){
    if option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("").is_empty(){return;}
    for scenario in ["lock","index","backup","attribute"] {
        let d=fixture("sha1");let dir=d.path();let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let Reply::OrdinaryRestoreReview(v)=c.call(Action::OrdinaryRestoreReview(OrdinaryRestoreReviewQuery{tree_id:repo.tree_id.clone(),path_key:b"selected.txt".to_vec(),explicitly_read_selected:true}))else{panic!("review")};
        let vault=private_vault();let path=vault.path().canonicalize().unwrap();
        let Reply::OrdinaryRestoreBackup(b)=c.call(Action::OrdinaryRestoreBackup(OrdinaryRestoreBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true,explicitly_recheck_selected:true}))else{panic!("backup")};
        match scenario {
            "lock"=>std::fs::write(dir.join(".git/index.lock"),b"external lock").unwrap(),
            "index"=>{std::fs::write(dir.join("other.txt"),b"new external stage").unwrap();git(dir,&["add","other.txt"]);},
            "backup"=>std::fs::write(path.join(&b.backup_relative_path),b"damaged durable bytes").unwrap(),
            "attribute"=>std::fs::write(dir.join(".gitattributes"),b"selected.txt text\n").unwrap(),
            _=>unreachable!(),
        }
        let before=snapshot(dir);
        let confirm=||Action::OrdinaryRestoreConfirm(OrdinaryRestoreConfirmQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),receipt_digest:b.receipt_digest.clone(),challenge:b.challenge.clone(),explicitly_confirmed:true,explicitly_recheck_selected:true});
        assert!(matches!(c.call(confirm()),Reply::Failure(_)),"{scenario}");
        assert_unchanged(&before,dir);assert!(!dir.join("selected.txt").exists());
        assert!(matches!(c.call(confirm()),Reply::Failure(_)));assert_unchanged(&before,dir);
    }
}
