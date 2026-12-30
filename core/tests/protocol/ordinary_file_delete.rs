use super::*;
use gitdock_core::pb::{OrdinaryFileDeleteReviewQuery,OrdinaryFileDeleteBackupQuery,OrdinaryFileDeleteRecheckQuery,OrdinaryFileDeleteCancelQuery};
fn fixture(fmt:&str)->TempDir{
    let d=TempDir::new().unwrap();let root=d.path();
    git(root,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
    for(k,v)in[("core.autocrlf","false"),("core.ignorecase","false"),("core.filemode","true")]{git(root,&["config",k,v]);}
    std::fs::create_dir(root.join("dir")).unwrap();
    std::fs::write(root.join("dir/selected.txt"),b"head selected\n").unwrap();std::fs::write(root.join("other.txt"),b"other unchanged\n").unwrap();
    git(root,&["add","dir/selected.txt","other.txt"]);git(root,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false","commit","-qm","base"]);
    std::fs::write(root.join("dir/selected.txt"),b"current staged selected\n").unwrap();
    #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;std::fs::set_permissions(root.join("dir/selected.txt"),std::fs::Permissions::from_mode(0o755)).unwrap();}
    git(root,&["add","dir/selected.txt"]);d
}
fn vault()->TempDir{let v=TempDir::new().unwrap();#[cfg(unix)]{use std::os::unix::fs::PermissionsExt;std::fs::set_permissions(v.path(),std::fs::Permissions::from_mode(0o700)).unwrap();}v}
#[test]
fn ordinary_file_delete_actual_private_rehearsal_backup_recheck_cancel_both_formats(){
    let pin=option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("");
    if std::env::var("GITDOCK_REQUIRE_PINNED_OWNED_TEST").as_deref()==Ok("1"){assert_eq!(pin.len(),64);}
    for fmt in ["sha1","sha256"]{
        let d=fixture(fmt);let root=d.path();let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(root,true)else{panic!("open")};let before=snapshot(root);
        let q=OrdinaryFileDeleteReviewQuery{tree_id:repo.tree_id.clone(),path_key:b"dir/selected.txt".to_vec(),explicitly_read_selected:true};
        let response=c.call(Action::OrdinaryFileDeleteReview(q.clone()));
        if pin.is_empty()||!cfg!(target_os="linux"){assert!(matches!(response,Reply::Failure(_)));assert_unchanged(&before,root);continue;}
        let Reply::OrdinaryFileDeleteReview(v)=response else{panic!("review {response:?}")};
        assert!(v.index_live_equal&&v.private_delete_verified&&v.raw_index_unchanged&&!v.execution_allowed);assert_eq!(v.query,Some(q));
        assert_ne!(v.index_oid,String::from_utf8(git(root,&["rev-parse","HEAD:dir/selected.txt"])).unwrap().trim());
        assert_eq!(v.index_oid,String::from_utf8(git(root,&["rev-parse",":dir/selected.txt"])).unwrap().trim());
        assert_unchanged(&before,root);
        let vault=vault();let path=vault.path().canonicalize().unwrap();
        let q=OrdinaryFileDeleteBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true};
        let mut no=q.clone();no.explicitly_create_backup=false;assert!(matches!(c.call(Action::OrdinaryFileDeleteBackup(no)),Reply::Failure(_)));assert_unchanged(&before,root);
        let Reply::OrdinaryFileDeleteBackup(b)=c.call(Action::OrdinaryFileDeleteBackup(q))else{panic!("backup")};
        assert!(b.independently_verified&&b.private_delete_verified);let original=std::fs::read(path.join(&b.backup_relative_path)).unwrap();
        let idx=before.get(Path::new(".git/index")).unwrap().as_ref().unwrap();assert!(original.windows(idx.len()).any(|w|w==idx.as_slice()));
        assert!(original.windows(b"current staged selected\n".len()).any(|w|w==b"current staged selected\n"));assert_unchanged(&before,root);
        let recheck=OrdinaryFileDeleteRecheckQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),receipt_digest:b.receipt_digest.clone(),explicitly_recheck:true};
        let Reply::OrdinaryFileDeleteRecheck(r)=c.call(Action::OrdinaryFileDeleteRecheck(recheck.clone()))else{panic!("recheck")};
        assert!(r.source_match&&r.backup_verified&&!r.execution_allowed);assert!(matches!(c.call(Action::OrdinaryFileDeleteRecheck(recheck)),Reply::Failure(_)));
        let cancel=OrdinaryFileDeleteCancelQuery{tree_id:repo.tree_id,plan_id:v.plan_id,receipt_digest:b.receipt_digest,explicitly_cancel:true};
        let Reply::OrdinaryFileDeleteCancel(done)=c.call(Action::OrdinaryFileDeleteCancel(cancel.clone()))else{panic!("cancel")};
        assert!(done.backup_retained&&!done.execution_allowed&&path.join(done.cancel_relative_path).is_file());
        assert_eq!(std::fs::read(path.join(b.backup_relative_path)).unwrap(),original);assert_unchanged(&before,root);
        assert!(matches!(c.call(Action::OrdinaryFileDeleteCancel(cancel)),Reply::Failure(_)));
    }
}
#[cfg(target_os="linux")]
#[test]
fn ordinary_file_delete_changed_inode_and_dirty_or_attrs_refused(){
    if option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("").is_empty(){return;}
    use std::os::unix::fs::PermissionsExt;
    let d=fixture("sha1");let root=d.path();let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(root,true)else{panic!("open")};
    let query=||Action::OrdinaryFileDeleteReview(OrdinaryFileDeleteReviewQuery{tree_id:repo.tree_id.clone(),path_key:b"dir/selected.txt".to_vec(),explicitly_read_selected:true});
    std::fs::write(root.join("dir/selected.txt"),b"dirty").unwrap();let dirty=snapshot(root);
    assert!(matches!(c.call(query()),Reply::Failure(_)));assert_unchanged(&dirty,root);
    std::fs::write(root.join("dir/selected.txt"),b"current staged selected\n").unwrap();
    std::fs::write(root.join(".gitattributes"),b"*.txt text\n").unwrap();let attr=snapshot(root);
    assert!(matches!(c.call(query()),Reply::Failure(_)));assert_unchanged(&attr,root);std::fs::remove_file(root.join(".gitattributes")).unwrap();
    let Reply::OrdinaryFileDeleteReview(v)=c.call(query())else{panic!("review")};
    let vault=vault();let path=vault.path().canonicalize().unwrap();
    let Reply::OrdinaryFileDeleteBackup(b)=c.call(Action::OrdinaryFileDeleteBackup(OrdinaryFileDeleteBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true}))else{panic!("backup")};
    // Replace source inode with identical content and mode. Exact byte-only
    // evidence would miss this external change, identity seal must not.
    let new=root.join("dir/replacement");std::fs::write(&new,b"current staged selected\n").unwrap();std::fs::set_permissions(&new,std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::rename(&new,root.join("dir/selected.txt")).unwrap();let changed=snapshot(root);
    let Reply::OrdinaryFileDeleteRecheck(r)=c.call(Action::OrdinaryFileDeleteRecheck(OrdinaryFileDeleteRecheckQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),receipt_digest:b.receipt_digest.clone(),explicitly_recheck:true}))else{panic!("recheck")};
    assert!(!r.source_match&&r.backup_verified&&!r.execution_allowed);assert_unchanged(&changed,root);
    let Reply::OrdinaryFileDeleteCancel(done)=c.call(Action::OrdinaryFileDeleteCancel(OrdinaryFileDeleteCancelQuery{tree_id:repo.tree_id,plan_id:v.plan_id,receipt_digest:b.receipt_digest,explicitly_cancel:true}))else{panic!("cancel")};
    assert!(done.backup_retained&&path.join(done.cancel_relative_path).is_file());assert_unchanged(&changed,root);
}

#[test]
fn ordinary_selected_private_native_move_durable_recheck_no_source_write_both_formats(){
    use gitdock_core::pb::{OrdinaryMoveReviewQuery,OrdinaryMoveBackupQuery,OrdinaryMoveRecheckQuery};
    use sha2::{Digest,Sha256};
    let pin=option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("");
    if std::env::var("GITDOCK_REQUIRE_PINNED_OWNED_TEST").as_deref()==Ok("1"){assert_eq!(pin.len(),64);}
    for fmt in ["sha1","sha256"]{
        let d=fixture(fmt);let root=d.path();std::fs::create_dir(root.join("dest")).unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(root,true)else{panic!("open")};let before=snapshot(root);
        let q=OrdinaryMoveReviewQuery{tree_id:repo.tree_id.clone(),source_path:b"dir/selected.txt".to_vec(),destination_path:b"dest/renamed.txt".to_vec(),explicitly_read_selected:true};
        assert!(matches!(c.call(Action::OrdinaryMoveReview(OrdinaryMoveReviewQuery{explicitly_read_selected:false,..q.clone()})),Reply::Failure(_)));
        std::fs::write(root.join("dest/renamed.txt"),b"external winner").unwrap();let occupied=snapshot(root);
        assert!(matches!(c.call(Action::OrdinaryMoveReview(q.clone())),Reply::Failure(_)));assert_unchanged(&occupied,root);std::fs::remove_file(root.join("dest/renamed.txt")).unwrap();assert_unchanged(&before,root);
        let reply=c.call(Action::OrdinaryMoveReview(q.clone()));
        if pin.is_empty()||!cfg!(target_os="linux"){assert!(matches!(reply,Reply::Failure(_)));assert_unchanged(&before,root);continue;}
        let Reply::OrdinaryMoveReview(v)=reply else{panic!("actual selected private move {reply:?}")};
        assert_eq!(v.query,Some(q.clone()));assert!(v.source_live_equal&&v.destination_empty_parent_verified&&v.private_native_move_verified&&!v.execution_allowed);
        assert_eq!(v.index_oid,String::from_utf8(git(root,&["rev-parse",":dir/selected.txt"])).unwrap().trim());
        assert_ne!(v.index_oid,String::from_utf8(git(root,&["rev-parse","HEAD:dir/selected.txt"])).unwrap().trim());
        assert_eq!(v.mode,0o755);assert_eq!(v.original_index_sha256,Sha256::digest(before.get(Path::new(".git/index")).unwrap().as_ref().unwrap()).to_vec());
        assert_ne!(v.original_index_sha256,v.private_index_sha256);assert_unchanged(&before,root);
        let keep=vault();let path=keep.path().canonicalize().unwrap();
        let bq=OrdinaryMoveBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true};
        assert!(matches!(c.call(Action::OrdinaryMoveBackup(OrdinaryMoveBackupQuery{explicitly_create_backup:false,..bq.clone()})),Reply::Failure(_)));
        let Reply::OrdinaryMoveBackup(b)=c.call(Action::OrdinaryMoveBackup(bq))else{panic!("independent durable private move backup")};
        assert!(b.independently_verified&&!b.execution_allowed);assert_eq!(b.backup_digest.len(),32);assert_unchanged(&before,root);
        let rq=OrdinaryMoveRecheckQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id,receipt_digest:b.receipt_digest,explicitly_recheck:true};
        let Reply::OrdinaryMoveRecheck(r)=c.call(Action::OrdinaryMoveRecheck(rq.clone()))else{panic!("exact source recheck")};assert!(r.source_match&&r.backup_verified&&!r.execution_allowed);
        assert!(matches!(c.call(Action::OrdinaryMoveRecheck(rq)),Reply::Failure(_)));assert_unchanged(&before,root);
        let Reply::OrdinaryMoveReview(v)=c.call(Action::OrdinaryMoveReview(q))else{panic!("fresh selected move")};
        let keep2=vault();let Reply::OrdinaryMoveBackup(b)=c.call(Action::OrdinaryMoveBackup(OrdinaryMoveBackupQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id.clone(),vault_directory:keep2.path().canonicalize().unwrap().to_str().unwrap().into(),explicitly_create_backup:true}))else{panic!("fresh backup")};
        std::fs::write(root.join("dest/late.txt"),b"new destination content").unwrap();let changed=snapshot(root);
        let rq=OrdinaryMoveRecheckQuery{tree_id:repo.tree_id.clone(),plan_id:v.plan_id,receipt_digest:b.receipt_digest,explicitly_recheck:true};
        let Reply::OrdinaryMoveRecheck(r)=c.call(Action::OrdinaryMoveRecheck(rq.clone()))else{panic!("changed target recheck")};assert!(!r.source_match&&r.backup_verified&&!r.execution_allowed);
        assert_unchanged(&changed,root);assert!(matches!(c.call(Action::OrdinaryMoveRecheck(rq)),Reply::Failure(_)));
    }
}
