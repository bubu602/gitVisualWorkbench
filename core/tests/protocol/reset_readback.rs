#![cfg(target_os="linux")]
use super::*;
use gitdock_core::pb::{ResetReadbackPrepare,ResetReadbackQuery,ResetRehearsalQuery,DurableBackupExportQuery};
fn fixture_data(fmt:&str)->(TempDir,String,String){
    let src=workspace_fixture(fmt);let p=src.path();
    // Name inventory eligibility requires explicit case-sensitive behavior.
    // Set only the disposable fixture, never weaken production policy.
    git(p,&["config","core.ignorecase","false"]);
    std::fs::write(p.join("changed"),b"target\n").unwrap();git(p,&["add","."]);git(p,&["commit","-qm","target"]);let target=oid(p);
    std::fs::write(p.join("changed"),b"old head\n").unwrap();std::fs::write(p.join("removed"),b"will remove\n").unwrap();
    git(p,&["add","."]);git(p,&["commit","-qm","old"]);let head=oid(p);
    std::fs::write(p.join("changed"),b"old index\n").unwrap();git(p,&["add","changed"]);
    std::fs::write(p.join("changed"),b"old live\n").unwrap();std::fs::write(p.join("untracked"),b"keep me\n").unwrap();
    (src,head,target)
}
fn prior(c:&mut Client,repo:&gitdock_core::pb::Repository,head:&str,target:&str,archive:&Path)->ResetReadbackPrepare{
    let Reply::ResetRehearsal(v)=c.call(Action::ResetRehearsal(ResetRehearsalQuery{tree_id:repo.tree_id.clone(),head_oid:head.into(),target_oid:target.into(),..Default::default()}))else{panic!("backup plan")};
    let Reply::DurableBackupExport(b)=c.call(Action::DurableBackupExport(DurableBackupExportQuery{tree_id:repo.tree_id.clone(),head_oid:head.into(),target_oid:target.into(),expected_lease:v.lease.clone(),destination_path:archive.to_str().unwrap().into(),explicitly_selected:true}))else{panic!("real archive publication")};
    assert!(b.logical_restore_verified&&b.raw_index_verified&&b.source_match_at_readback);
    ResetReadbackPrepare{tree_id:repo.tree_id.clone(),head_oid:head.into(),target_oid:target.into(),archive_path:archive.to_str().unwrap().into(),manifest_digest:b.manifest_digest,expected_lease:v.lease,explicitly_observe:true}
}
fn prepare(c:&mut Client,q:&ResetReadbackPrepare)->u64{
    let reply=c.call(Action::ResetReadbackPrepare(q.clone()));
    let Reply::ResetReadbackPrepare(p)=reply else{panic!("actual GD212 prepare refused: {reply:?}")};
    assert_eq!(p.selection.as_ref(),Some(q));assert!(p.archive_independently_verified&&p.source_before_verified&&!p.app_source_reset_executed);assert_eq!(p.plan_id,c.id);p.plan_id
}
#[test]
fn external_reset_readback_actual_dual_formats(){
    for fmt in ["sha1","sha256"]{
        let (source,head,target)=fixture_data(fmt);let p=source.path();let before=snapshot(p);
        let backup=TempDir::new().unwrap();let file=backup.path().join("before.gda");
        let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:executable().to_str().unwrap().into()})),Reply::Hello(_)));
        let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let q=prior(&mut c,&repo,&head,&target,&file);
        let id=prepare(&mut c,&q);let archived=std::fs::read(&file).unwrap();assert_eq!(before,snapshot(p));
        // Deliberate destructive operation ONLY by the independent test
        // harness, on this disposable fixture; there is no IPC reset action.
        git(p,&["reset","--hard",&target]);let after=snapshot(p);
        let next=ResetReadbackQuery{tree_id:q.tree_id.clone(),plan_id:id,explicitly_observe:true};
        let Reply::ResetReadback(v)=c.call(Action::ResetReadback(next.clone()))else{panic!("actual source readback")};
        assert_eq!(v.status,"observed_matching_transition");assert_eq!(v.actual_head,target);assert_eq!(v.head_before,head);assert_eq!(v.manifest_digest,q.manifest_digest);
        assert!(v.archive_unchanged&&v.ref_log_matched&&v.index_matches&&v.worktree_matches&&!v.app_source_reset_executed);
        assert!(v.paths.iter().any(|r|r.path_key==b"changed"&&r.actual_worktree_digest!=r.before_worktree_digest&&r.actual_index_oid==r.expected_index_oid));
        assert!(v.paths.iter().any(|r|r.path_key==b"removed"&&r.actual_worktree_digest.is_empty()&&!r.before_worktree_digest.is_empty()));
        assert!(v.paths.iter().any(|r|r.path_key==b"untracked"&&r.actual_worktree_digest==r.before_worktree_digest&&!r.actual_worktree_digest.is_empty()));
        assert_eq!(after,snapshot(p));assert_eq!(archived,std::fs::read(&file).unwrap());
        assert!(matches!(c.call(Action::ResetReadback(next)),Reply::Failure(_)));c.close_cleanly();
    }
}
#[test]
fn external_reset_readback_unknown_on_unverified_and_retires_plan(){
    for fmt in ["sha1","sha256"]{
        let (source,head,target)=fixture_data(fmt);let p=source.path();let backup=TempDir::new().unwrap();let file=backup.path().join("before.gda");
        let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:executable().to_str().unwrap().into()})),Reply::Hello(_)));
        let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let q=prior(&mut c,&repo,&head,&target,&file);
        assert!(matches!(c.call(Action::ResetReadbackPrepare(ResetReadbackPrepare{manifest_digest:"0".repeat(64),..q.clone()})),Reply::Failure(_)));
        let id=prepare(&mut c,&q);let next=ResetReadbackQuery{tree_id:q.tree_id.clone(),plan_id:id,explicitly_observe:true};
        let before=snapshot(p);let Reply::ResetReadback(v)=c.call(Action::ResetReadback(next.clone()))else{panic!("no external transition unknown")};
        assert_eq!(v.status,"unknown");assert!(!v.archive_unchanged&&!v.index_matches&&!v.worktree_matches&&!v.app_source_reset_executed);assert_eq!(before,snapshot(p));
        assert!(matches!(c.call(Action::ResetReadback(next)),Reply::Failure(_)));
        let id=prepare(&mut c,&q);
        assert!(matches!(c.call(Action::Staged(StagedQuery{tree_id:q.tree_id.clone()})),Reply::Staged(_)));
        assert!(matches!(c.call(Action::ResetReadback(ResetReadbackQuery{tree_id:q.tree_id.clone(),plan_id:id,explicitly_observe:true})),Reply::Failure(_)));
        let id=prepare(&mut c,&q);git(p,&["reset","--hard",&target]);std::fs::write(p.join("changed"),b"late different\n").unwrap();let after=snapshot(p);
        let Reply::ResetReadback(v)=c.call(Action::ResetReadback(ResetReadbackQuery{tree_id:q.tree_id.clone(),plan_id:id,explicitly_observe:true}))else{panic!("different actual result unknown")};
        assert_eq!(v.status,"unknown");assert!(v.paths.is_empty()&&!v.worktree_matches&&!v.app_source_reset_executed);
        assert_eq!(after,snapshot(p));assert!(file.exists());c.close_cleanly();
    }
}

// The UI cancellation intentionally submits no new IPC. Exercise the exact
// positive/negative private-only action exposed after a durable receipt, and
// prove its archive remains independently readable even if confirmation is
// withheld or a later submitted lease is invalid.
#[test]
fn durable_backup_retained_across_private_rehearsal_confirmation_both_formats(){
    use gitdock_core::pb::{BackupInspectQuery,DurableBackupRestoreQuery};
    for fmt in ["sha1","sha256"]{
        let (source,head,target)=fixture_data(fmt);let p=source.path();let before=snapshot(p);
        let backup=TempDir::new().unwrap();let file=backup.path().join("before.gda");
        let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:executable().to_str().unwrap().into()})),Reply::Hello(_)));
        let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let q=prior(&mut c,&repo,&head,&target,&file);
        let archive=std::fs::read(&file).unwrap();assert!(archive.starts_with(b"GDBA"));assert_eq!(before,snapshot(p));
        let inspect=BackupInspectQuery{tree_id:repo.tree_id.clone(),archive_path:file.to_str().unwrap().into(),explicitly_selected:true,..Default::default()};
        let Reply::BackupInspect(checked)=c.call(Action::BackupInspect(inspect.clone()))else{panic!("retained archive inspect")};
        let restore=DurableBackupRestoreQuery{backup:Some(inspect),expected_manifest_digest:checked.manifest_digest};
        let Reply::DurableBackupRestore(reopened)=c.call(Action::DurableBackupRestore(restore.clone()))else{panic!("archive independent reopen")};
        assert!(reopened.raw_index_verified&&reopened.logical_restore_verified);assert_eq!(reopened.head_oid,head);assert_eq!(reopened.manifest_digest,q.manifest_digest);
        let rehearsal=ResetRehearsalQuery{tree_id:repo.tree_id.clone(),head_oid:head.clone(),target_oid:target.clone(),rehearse:true,expected_lease:q.expected_lease.clone()};
        assert!(matches!(c.call(Action::ResetRehearsal(ResetRehearsalQuery{expected_lease:"0".repeat(64),..rehearsal.clone()})),Reply::Failure(_)));
        assert_eq!(before,snapshot(p));assert_eq!(archive,std::fs::read(&file).unwrap());
        let reply=c.call(Action::ResetRehearsal(rehearsal));
        let Reply::ResetRehearsal(confirmed)=reply else{panic!("explicit private rehearsal refused: {reply:?}")};
        assert!(confirmed.archive_verified&&confirmed.independent_restore_verified&&confirmed.private_reset_verified&&confirmed.second_restore_verified);
        assert_eq!(confirmed.lease,q.expected_lease);assert_eq!(before,snapshot(p));assert_eq!(archive,std::fs::read(&file).unwrap());
        let Reply::DurableBackupRestore(reopened)=c.call(Action::DurableBackupRestore(restore))else{panic!("archive retained after rehearsal")};
        assert!(reopened.raw_index_verified&&reopened.logical_restore_verified);assert_eq!(reopened.manifest_digest,q.manifest_digest);assert_eq!(before,snapshot(p));assert_eq!(archive,std::fs::read(&file).unwrap());
        c.close_cleanly();
    }
}
