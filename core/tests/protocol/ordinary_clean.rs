use super::*;
use gitdock_core::pb::{OrdinaryCleanReviewQuery,OrdinaryCleanBackupQuery,OrdinaryCleanRecheckQuery,OrdinaryCleanCancelQuery};
fn clean_fixture(fmt:&str)->TempDir{
    let d=TempDir::new().unwrap();let r=d.path();
    git(r,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
    for(k,v)in[("core.autocrlf","false"),("core.ignorecase","false"),("core.filemode","true")]{git(r,&["config",k,v]);}
    std::fs::write(r.join("keep.txt"),b"tracked unchanged\n").unwrap();
    std::fs::write(r.join(".gitignore"),b"*.ignored\nignored-dir/\n").unwrap();
    git(r,&["add","keep.txt",".gitignore"]);git(r,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false","commit","-qm","fixture"]);
    for n in ["scope/sub","scope/ignored-dir","scope/nested","outside"]{std::fs::create_dir_all(r.join(n)).unwrap();}
    for(n,v)in[("scope/plain.tmp","original raw plain"),("scope/sub/inside.tmp","original raw nested"),("scope/excluded.ignored","ignored fixture"),("scope/ignored-dir/file","ignored dir"),("outside/outside.txt","outside scope")]{std::fs::write(r.join(n),v).unwrap();}
    git(&r.join("scope/nested"),&["init","-q","--template=","-b","main"]);
    std::fs::write(r.join("scope/nested/never.txt"),b"nested repo excluded").unwrap();
    d
}
fn private_vault()->TempDir{let d=TempDir::new().unwrap();#[cfg(unix)]{use std::os::unix::fs::PermissionsExt;std::fs::set_permissions(d.path(),std::fs::Permissions::from_mode(0o700)).unwrap();}d}
#[test]
fn ordinary_clean_actual_scoped_review_backup_changed_candidates_and_cancel_both_formats(){
    let pin=option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("");
    if std::env::var("GITDOCK_REQUIRE_PINNED_OWNED_TEST").as_deref()==Ok("1"){assert_eq!(pin.len(),64);}
    for fmt in ["sha1","sha256"]{
        let d=clean_fixture(fmt);let dir=d.path();let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let before=snapshot(dir);
        let q=OrdinaryCleanReviewQuery{tree_id:repo.tree_id.clone(),scope_key:b"scope".to_vec(),include_dirs:true,include_ignored:false,explicitly_scan_and_read:true};
        let response=c.call(Action::OrdinaryCleanReview(q.clone()));
        if pin.is_empty()||!cfg!(target_os="linux"){assert!(matches!(response,Reply::Failure(_)));assert_unchanged(&before,dir);continue;}
        let Reply::OrdinaryCleanReview(v)=response else{panic!("review {response:?}")};
        assert!(!v.execution_allowed);assert_eq!(v.query,Some(q.clone()));assert_eq!(v.excluded_nested,1);
        let paths=v.rows.iter().map(|x|x.path_key.as_slice()).collect::<Vec<_>>();assert_eq!(paths,[b"scope/plain.tmp".as_slice(),b"scope/sub/inside.tmp"]);
        assert!(v.rows.iter().all(|r|r.sha256.len()==32&&!r.ignored));assert_unchanged(&before,dir);
        let vault=private_vault();let path=vault.path().canonicalize().unwrap();
        let backup_q=OrdinaryCleanBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true};
        let mut no=backup_q.clone();no.explicitly_create_backup=false;assert!(matches!(c.call(Action::OrdinaryCleanBackup(no)),Reply::Failure(_)));assert_unchanged(&before,dir);
        let Reply::OrdinaryCleanBackup(b)=c.call(Action::OrdinaryCleanBackup(backup_q))else{panic!("backup")};assert!(b.independently_verified);assert_unchanged(&before,dir);
        let raw=std::fs::read(path.join(&b.backup_relative_path)).unwrap();assert!(raw.windows(b"original raw plain".len()).any(|w|w==b"original raw plain"));
        assert!(raw.windows(b"original raw nested".len()).any(|w|w==b"original raw nested"));assert!(!raw.windows(b"outside scope".len()).any(|w|w==b"outside scope"));
        let old_index=before.get(Path::new(".git/index")).unwrap().as_ref().unwrap();assert!(raw.windows(old_index.len()).any(|w|w==old_index.as_slice()));
        std::fs::remove_file(dir.join("scope/plain.tmp")).unwrap();std::fs::write(dir.join("scope/new.tmp"),b"late added").unwrap();std::fs::write(dir.join("scope/sub/inside.tmp"),b"late changed").unwrap();std::fs::write(dir.join("outside/late.txt"),b"outside changed").unwrap();
        let changed=snapshot(dir);
        let recheck=OrdinaryCleanRecheckQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),receipt_digest:b.receipt_digest.clone(),explicitly_recheck:true};
        let Reply::OrdinaryCleanRecheck(r)=c.call(Action::OrdinaryCleanRecheck(recheck.clone()))else{panic!("recheck")};
        assert!(!r.unchanged&&r.backup_verified&&!r.execution_allowed);assert_eq!(r.added.len(),1);assert_eq!(r.added[0].path_key,b"scope/new.tmp");assert_eq!(r.removed.len(),1);assert_eq!(r.removed[0].path_key,b"scope/plain.tmp");
        assert_eq!(r.changed.len(),1);assert_eq!(r.changed[0].path_key,b"scope/sub/inside.tmp");assert_unchanged(&changed,dir);
        assert!(matches!(c.call(Action::OrdinaryCleanRecheck(recheck)),Reply::Failure(_)));
        let cancel=OrdinaryCleanCancelQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id,receipt_digest:b.receipt_digest,explicitly_cancel:true};
        let Reply::OrdinaryCleanCancel(done)=c.call(Action::OrdinaryCleanCancel(cancel.clone()))else{panic!("cancel")};
        assert!(done.backup_retained&&!done.execution_allowed);assert!(path.join(&done.cancel_relative_path).is_file());assert_eq!(std::fs::read(path.join(b.backup_relative_path)).unwrap(),raw);
        assert!(matches!(c.call(Action::OrdinaryCleanCancel(cancel)),Reply::Failure(_)));assert_unchanged(&changed,dir);
        let Reply::OrdinaryCleanReview(all)=c.call(Action::OrdinaryCleanReview(OrdinaryCleanReviewQuery{include_dirs:false,include_ignored:true,..q}))else{panic!("explicit ignored")};
        assert!(all.rows.iter().any(|r|r.path_key==b"scope/excluded.ignored"&&r.ignored));assert!(all.rows.iter().all(|r|!r.path_key.starts_with(b"scope/sub/")));assert_unchanged(&changed,dir);
    }
}
#[cfg(target_os="linux")]
#[test]
fn ordinary_clean_actual_unchanged_recheck_and_cancel_preserves_backup(){
    if option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("").is_empty(){return;}
    let d=clean_fixture("sha1");let dir=d.path();let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
    let before=snapshot(dir);
    let Reply::OrdinaryCleanReview(v)=c.call(Action::OrdinaryCleanReview(OrdinaryCleanReviewQuery{tree_id:repo.tree_id.clone(),scope_key:b"scope".to_vec(),include_dirs:true,include_ignored:false,explicitly_scan_and_read:true}))else{panic!("review")};
    let vault=private_vault();let path=vault.path().canonicalize().unwrap();
    let Reply::OrdinaryCleanBackup(b)=c.call(Action::OrdinaryCleanBackup(OrdinaryCleanBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true}))else{panic!("backup")};
    let Reply::OrdinaryCleanRecheck(r)=c.call(Action::OrdinaryCleanRecheck(OrdinaryCleanRecheckQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),receipt_digest:b.receipt_digest.clone(),explicitly_recheck:true}))else{panic!("recheck")};
    assert!(r.unchanged&&!r.execution_allowed&&r.added.is_empty()&&r.removed.is_empty()&&r.changed.is_empty());
    let Reply::OrdinaryCleanCancel(done)=c.call(Action::OrdinaryCleanCancel(OrdinaryCleanCancelQuery{tree_id:repo.tree_id,plan_id:v.plan_id,receipt_digest:b.receipt_digest,explicitly_cancel:true}))else{panic!("cancel")};
    assert!(done.backup_retained&&path.join(done.cancel_relative_path).is_file());assert_unchanged(&before,dir);
}
