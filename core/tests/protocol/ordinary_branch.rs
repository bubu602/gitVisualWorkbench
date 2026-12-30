//! Ordinary Open fixture only; never touches any app-owned workspace or actual user repo.
use super::*;
use gitdock_core::pb::{OrdinaryBranchPrepare,OrdinaryBranchConfirm,DurableBackupExportQuery,ResetRehearsalQuery};
use sha2::{Digest,Sha256};
use std::os::unix::fs::PermissionsExt;
fn private_dir()->tempfile::TempDir{tempfile::Builder::new().permissions(std::fs::Permissions::from_mode(0o700)).tempdir().unwrap()}
fn pin_exe()->PathBuf{let system=PathBuf::from("/usr/bin/git");let selected=executable();let pin=option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("");for p in [&system,&selected]{if std::fs::read(p).ok().is_some_and(|v|format!("{:x}",Sha256::digest(v))==pin){return p.canonicalize().unwrap();}}selected}
fn fixture_git(exe:&Path,p:&Path,args:&[&str])->Vec<u8>{let r=Command::new(exe).current_dir(p).env_clear().env("HOME",p).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_OPTIONAL_LOCKS","0").args(["-c","maintenance.auto=false","-c","gc.auto=0"]).args(args).output().unwrap();assert!(r.status.success(),"{args:?} {:?}",String::from_utf8_lossy(&r.stderr));r.stdout}
fn confirm(p:&gitdock_core::pb::OrdinaryBranchPlan)->OrdinaryBranchConfirm{let q=p.query.as_ref().unwrap();OrdinaryBranchConfirm{tree_id:q.tree_id.clone(),name:q.name.clone(),target_oid:q.target_oid.clone(),plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),explicitly_confirmed:true}}
#[test]
fn ordinary_direct_branch_creation_gda_bound_and_single_use_dual_format(){
    let exe=pin_exe();let hash=format!("{:x}",Sha256::digest(std::fs::read(&exe).unwrap()));let pinned=option_env!("GITDOCK_OWNED_GIT_SHA256")==Some(hash.as_str());
    for fmt in ["sha1","sha256"]{
        let root=private_dir();let p=root.path().canonicalize().unwrap();let p=&p;
        fixture_git(&exe,p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);std::fs::write(p.join("file.txt"),b"base\n").unwrap();fixture_git(&exe,p,&["add","file.txt"]);fixture_git(&exe,p,&["-c","core.logAllRefUpdates=false","-c","user.name=Fixture","-c","user.email=f@example.invalid","commit","-qm","base"]);
        std::fs::write(p.join("file.txt"),b"staged\n").unwrap();fixture_git(&exe,p,&["add","file.txt"]);std::fs::write(p.join("file.txt"),b"live\n").unwrap();std::fs::write(p.join("loose.txt"),b"untouched\n").unwrap();
        let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(_)));let Reply::Repository(repo)=c.open(p,true)else{panic!("ordinary Open")};let before=snapshot(p);
        let backup=private_dir();let file=backup.path().canonicalize().unwrap().join("proof.gda");let q=ResetRehearsalQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),..Default::default()};let Reply::ResetRehearsal(v)=c.call(Action::ResetRehearsal(q))else{panic!("actual backup plan")};
        let Reply::DurableBackupExport(b)=c.call(Action::DurableBackupExport(DurableBackupExportQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),expected_lease:v.lease,destination_path:file.to_str().unwrap().into(),explicitly_selected:true}))else{panic!("actual GDA export")};assert!(b.raw_index_verified&&b.logical_restore_verified&&b.source_match_at_readback);
        let vault=private_dir();let request=OrdinaryBranchPrepare{tree_id:repo.tree_id.clone(),name:"topic".into(),target_oid:repo.head_oid.clone(),backup_path:file.to_str().unwrap().into(),manifest_digest:b.manifest_digest,archive_sha256:b.archive_sha256,vault_path:vault.path().canonicalize().unwrap().to_str().unwrap().into(),explicit_backup_and_vault:true,create_only:true};
        assert!(matches!(c.call(Action::OrdinaryBranchPrepare(OrdinaryBranchPrepare{explicit_backup_and_vault:false,..request.clone()})),Reply::Failure(_)));
        let wrong_vault=private_dir();std::fs::set_permissions(wrong_vault.path(),std::fs::Permissions::from_mode(0o755)).unwrap();assert!(matches!(c.call(Action::OrdinaryBranchPrepare(OrdinaryBranchPrepare{vault_path:wrong_vault.path().canonicalize().unwrap().to_str().unwrap().into(),..request.clone()})),Reply::Failure(_)));assert_eq!(std::fs::read_dir(wrong_vault.path()).unwrap().count(),0);
        assert!(matches!(c.call(Action::OrdinaryBranchPrepare(OrdinaryBranchPrepare{name:"Main".into(),..request.clone()})),Reply::Failure(_)));assert_unchanged(&before,p);
        let actual=c.call(Action::OrdinaryBranchPrepare(request.clone()));if !pinned{assert!(matches!(actual,Reply::Failure(_)));assert_unchanged(&before,p);continue;}
        let Reply::OrdinaryBranchPrepare(plan)=actual else{panic!("actual plan: {actual:?}")};assert!(plan.independent_restore_verified&&plan.source_match_verified);assert_unchanged(&before,p);
        let confirmed=confirm(&plan);let Reply::OrdinaryBranchConfirm(status)=c.call(Action::OrdinaryBranchConfirm(confirmed.clone()))else{panic!("native publication result")};assert_eq!(status.state,"completed");assert!(status.confirmed_created&&status.index_head_worktree_unchanged);assert_eq!(status.verified_ref,"refs/heads/topic");assert_eq!(status.verified_oid,repo.head_oid);
        let mut after=snapshot(p);assert_eq!(after.remove(Path::new(".git/refs/heads/topic")),Some(Some(format!("{}\n",repo.head_oid).into_bytes())));assert_eq!(after,before);assert!(matches!(c.call(Action::OrdinaryBranchConfirm(confirmed)),Reply::Failure(_)));assert!(!p.join(".git/logs/refs/heads/topic").exists());
        // New plan, even with another vault, refuses an existing ref and must not overwrite.
        let second=private_dir();let after=snapshot(p);assert!(matches!(c.call(Action::OrdinaryBranchPrepare(OrdinaryBranchPrepare{name:"Topic".into(),vault_path:second.path().canonicalize().unwrap().to_str().unwrap().into(),..request})),Reply::Failure(_)));assert_unchanged(&after,p);
    }
}
#[test]
fn ordinary_direct_branch_creation_stale_source_or_bad_digest_no_effect(){
    let exe=pin_exe();let hash=format!("{:x}",Sha256::digest(std::fs::read(&exe).unwrap()));let pinned=option_env!("GITDOCK_OWNED_GIT_SHA256")==Some(hash.as_str());
    for format in ["sha1","sha256"]{let root=private_dir();let p=root.path().canonicalize().unwrap();let p=&p;fixture_git(&exe,p,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);std::fs::write(p.join("file"),b"base\n").unwrap();fixture_git(&exe,p,&["add","file"]);fixture_git(&exe,p,&["-c","core.logAllRefUpdates=false","-c","user.name=Fixture","-c","user.email=f@example.invalid","commit","-qm","base"]);
    let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(_)));let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);let backup=private_dir();let file=backup.path().canonicalize().unwrap().join("proof.gda");let Reply::ResetRehearsal(v)=c.call(Action::ResetRehearsal(ResetRehearsalQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),..Default::default()}))else{panic!("backup plan")};let Reply::DurableBackupExport(b)=c.call(Action::DurableBackupExport(DurableBackupExportQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),expected_lease:v.lease,destination_path:file.to_str().unwrap().into(),explicitly_selected:true}))else{panic!("backup")};let vault=private_dir();let request=OrdinaryBranchPrepare{tree_id:repo.tree_id,name:"topic".into(),target_oid:repo.head_oid,backup_path:file.to_str().unwrap().into(),manifest_digest:b.manifest_digest,archive_sha256:b.archive_sha256,vault_path:vault.path().canonicalize().unwrap().to_str().unwrap().into(),explicit_backup_and_vault:true,create_only:true};assert!(matches!(c.call(Action::OrdinaryBranchPrepare(OrdinaryBranchPrepare{archive_sha256:"0".repeat(64),..request.clone()})),Reply::Failure(_)));assert!(matches!(c.call(Action::OrdinaryBranchPrepare(OrdinaryBranchPrepare{manifest_digest:"0".repeat(64),..request.clone()})),Reply::Failure(_)));assert_unchanged(&before,p);
    std::fs::write(p.join(".git/index.lock"),b"foreign lock").unwrap();let locked=snapshot(p);assert!(matches!(c.call(Action::OrdinaryBranchPrepare(request.clone())),Reply::Failure(_)));assert_unchanged(&locked,p);std::fs::remove_file(p.join(".git/index.lock")).unwrap();assert_unchanged(&before,p);
    let actual=c.call(Action::OrdinaryBranchPrepare(request));if !pinned{assert!(matches!(actual,Reply::Failure(_)));continue;}let Reply::OrdinaryBranchPrepare(plan)=actual else{panic!("actual plan: {actual:?}")};if format=="sha1"{std::fs::write(p.join("file"),b"external edit\n").unwrap();}else{fixture_git(&exe,p,&["branch","topic","HEAD"]);}let after=snapshot(p);assert!(matches!(c.call(Action::OrdinaryBranchConfirm(confirm(&plan))),Reply::Failure(_)));assert_unchanged(&after,p);assert_eq!(p.join(".git/refs/heads/topic").exists(),format=="sha256");}
}

#[test]
fn ordinary_direct_branch_creation_existing_head_reflog_refused_before_writing(){
    let exe=pin_exe();let root=private_dir();let p=root.path().canonicalize().unwrap();let p=&p;
    fixture_git(&exe,p,&["init","-q","--template=","-b","main"]);std::fs::write(p.join("file"),b"tracked\n").unwrap();fixture_git(&exe,p,&["add","file"]);fixture_git(&exe,p,&["-c","user.name=Fixture","-c","user.email=f@example.invalid","commit","-qm","base"]);
    assert!(p.join(".git/logs/HEAD").is_file());assert!(p.join(".git/logs/refs/heads/main").is_file());let before=snapshot(p);
    let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(_)));let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let out=private_dir();let file=out.path().canonicalize().unwrap().join("proof.gda");let Reply::ResetRehearsal(v)=c.call(Action::ResetRehearsal(ResetRehearsalQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),..Default::default()}))else{panic!("backup plan")};let Reply::DurableBackupExport(b)=c.call(Action::DurableBackupExport(DurableBackupExportQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),expected_lease:v.lease,destination_path:file.to_str().unwrap().into(),explicitly_selected:true}))else{panic!("backup")};let vault=private_dir();let q=OrdinaryBranchPrepare{tree_id:repo.tree_id,name:"topic".into(),target_oid:repo.head_oid,backup_path:file.to_str().unwrap().into(),manifest_digest:b.manifest_digest,archive_sha256:b.archive_sha256,vault_path:vault.path().canonicalize().unwrap().to_str().unwrap().into(),explicit_backup_and_vault:true,create_only:true};
    assert!(matches!(c.call(Action::OrdinaryBranchPrepare(q)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32 && f.message.contains("reflog")));assert_unchanged(&before,p);assert_eq!(std::fs::read_dir(vault.path()).unwrap().count(),0);assert!(!p.join(".git/refs/heads/topic").exists());
}

#[test]
fn ordinary_lightweight_tag_actual_gda_bound_decline_cross_scope_stale_and_single_use_dual_format(){
    let exe=pin_exe();let pinned=option_env!("GITDOCK_OWNED_GIT_SHA256")==Some(format!("{:x}",Sha256::digest(std::fs::read(&exe).unwrap())).as_str());
    if !pinned{assert!(std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_none());}
    for fmt in ["sha1","sha256"]{
        let root=private_dir();let p=root.path().canonicalize().unwrap();let p=&p;
        fixture_git(&exe,p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
        std::fs::write(p.join("file.txt"),b"base\n").unwrap();fixture_git(&exe,p,&["add","file.txt"]);
        fixture_git(&exe,p,&["-c","core.logAllRefUpdates=false","-c","user.name=Fixture","-c","user.email=f@example.invalid","commit","-qm","base"]);
        std::fs::write(p.join("file.txt"),b"staged\n").unwrap();fixture_git(&exe,p,&["add","file.txt"]);
        std::fs::write(p.join("file.txt"),b"live\n").unwrap();std::fs::write(p.join("loose.txt"),b"untouched\n").unwrap();
        let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(_)));
        let Reply::Repository(repo)=c.open(p,true)else{panic!("ordinary Open")};let before=snapshot(p);
        let backup=private_dir();let file=backup.path().canonicalize().unwrap().join("proof.gda");
        let Reply::ResetRehearsal(v)=c.call(Action::ResetRehearsal(ResetRehearsalQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),..Default::default()}))else{panic!("actual backup plan")};
        let Reply::DurableBackupExport(b)=c.call(Action::DurableBackupExport(DurableBackupExportQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),expected_lease:v.lease,destination_path:file.to_str().unwrap().into(),explicitly_selected:true}))else{panic!("actual GDA export")};
        assert!(b.raw_index_verified&&b.logical_restore_verified&&b.source_match_at_readback);let gda=std::fs::read(&file).unwrap();
        let request=|vault:&Path|OrdinaryBranchPrepare{tree_id:repo.tree_id.clone(),name:"release-1".into(),target_oid:repo.head_oid.clone(),backup_path:file.to_str().unwrap().into(),manifest_digest:b.manifest_digest.clone(),archive_sha256:b.archive_sha256.clone(),vault_path:vault.canonicalize().unwrap().to_str().unwrap().into(),explicit_backup_and_vault:true,create_only:true};
        let v=private_dir();let q=request(v.path());
        assert!(matches!(c.call(Action::OrdinaryLightweightTagPrepare(OrdinaryBranchPrepare{explicit_backup_and_vault:false,..q.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::OrdinaryLightweightTagPrepare(OrdinaryBranchPrepare{name:"bad/name".into(),..q.clone()})),Reply::Failure(_)));
        let reply=c.call(Action::OrdinaryLightweightTagPrepare(q));
        if !pinned{assert!(matches!(reply,Reply::Failure(_)));assert_unchanged(&before,p);continue;}
        let Reply::OrdinaryLightweightTagPrepare(plan)=reply else{panic!("actual tag plan {reply:?}")};
        assert!(plan.independent_restore_verified&&plan.source_match_verified);assert_unchanged(&before,p);
        let declined=confirm(&plan);assert!(matches!(c.call(Action::OrdinaryLightweightTagConfirm(OrdinaryBranchConfirm{explicitly_confirmed:false,..declined.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::OrdinaryLightweightTagConfirm(declined)),Reply::Failure(_)));assert_unchanged(&before,p);
        let v=private_dir();let Reply::OrdinaryLightweightTagPrepare(plan)=c.call(Action::OrdinaryLightweightTagPrepare(request(v.path())))else{panic!("fresh tag")};
        let cross=confirm(&plan);assert!(matches!(c.call(Action::OrdinaryBranchConfirm(cross.clone())),Reply::Failure(_)));
        assert!(matches!(c.call(Action::OrdinaryLightweightTagConfirm(cross)),Reply::Failure(_)));assert_unchanged(&before,p);
        let v=private_dir();let Reply::OrdinaryLightweightTagPrepare(plan)=c.call(Action::OrdinaryLightweightTagPrepare(request(v.path())))else{panic!("fresh tag for lock check")};
        let lock=p.join(".git/refs/tags/release-1.lock");std::fs::write(&lock,b"foreign lock").unwrap();let locked=snapshot(p);
        assert!(matches!(c.call(Action::OrdinaryLightweightTagConfirm(confirm(&plan))),Reply::Failure(_)));assert_unchanged(&locked,p);
        std::fs::remove_file(&lock).unwrap();assert_unchanged(&before,p);
        let v=private_dir();let Reply::OrdinaryLightweightTagPrepare(plan)=c.call(Action::OrdinaryLightweightTagPrepare(request(v.path())))else{panic!("fresh tag for external winner")};
        // Deliberate independent fixture writer, not the app. A differing
        // blob-valued tag must survive the stale confirmation exactly.
        let foreign=String::from_utf8(fixture_git(&exe,p,&["rev-parse","HEAD:file.txt"])).unwrap().trim().to_owned();
        assert_ne!(foreign,repo.head_oid);fixture_git(&exe,p,&["update-ref","refs/tags/release-1",&foreign]);
        let won=snapshot(p);assert!(matches!(c.call(Action::OrdinaryLightweightTagConfirm(confirm(&plan))),Reply::Failure(_)));assert_unchanged(&won,p);
        fixture_git(&exe,p,&["update-ref","-d","refs/tags/release-1",&foreign]);assert_unchanged(&before,p);
        let v=private_dir();let Reply::OrdinaryLightweightTagPrepare(plan)=c.call(Action::OrdinaryLightweightTagPrepare(request(v.path())))else{panic!("fresh tag after lock and winner")};
        let confirmed=confirm(&plan);let Reply::OrdinaryLightweightTagConfirm(done)=c.call(Action::OrdinaryLightweightTagConfirm(confirmed.clone()))else{panic!("actual tag result")};
        assert_eq!(done.state,"completed");assert!(done.confirmed_created&&done.index_head_worktree_unchanged);
        assert_eq!(done.verified_ref,"refs/tags/release-1");assert_eq!(done.verified_oid,repo.head_oid);
        let mut after=snapshot(p);assert_eq!(after.remove(Path::new(".git/refs/tags/release-1")),Some(Some(format!("{}\n",repo.head_oid).into_bytes())));assert_eq!(after,before);
        assert_eq!(fixture_git(&exe,p,&["cat-file","-t","refs/tags/release-1"]),b"commit\n");
        assert_eq!(fixture_git(&exe,p,&["rev-parse","refs/tags/release-1"]),format!("{}\n",repo.head_oid).as_bytes());
        c.close_cleanly();
        let db=rusqlite::Connection::open_with_flags(v.path().join("tasks.sqlite"),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let (state,count):(String,i64)=db.query_row("SELECT state,(SELECT COUNT(*) FROM task) FROM task WHERE id=?1",[done.task_id],|r|Ok((r.get(0)?,r.get(1)?))).unwrap();
        assert_eq!(state,"completed");assert_eq!(count,1);drop(db);
        let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(_)));
        let Reply::Repository(_)=c.open(p,true)else{panic!("reopen")};let published=snapshot(p);
        assert!(matches!(c.call(Action::OrdinaryLightweightTagConfirm(confirmed)),Reply::Failure(_)));
        let another=private_dir();assert!(matches!(c.call(Action::OrdinaryLightweightTagPrepare(request(another.path()))),Reply::Failure(_)));
        assert_unchanged(&published,p);assert_eq!(std::fs::read(&file).unwrap(),gda);
    }
}

#[test]
fn ordinary_first_default_note_actual_native_gda_and_no_replay_dual_format(){
    use gitdock_core::pb::{OrdinaryNotePrepare,OrdinaryNoteConfirm,CommitNoteQuery};
    let exe=pin_exe();let pinned=option_env!("GITDOCK_OWNED_GIT_SHA256")==Some(format!("{:x}",Sha256::digest(std::fs::read(&exe).unwrap())).as_str());
    if !pinned{assert!(std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_none());}
    for fmt in ["sha1","sha256"]{
        let root=private_dir();let p=root.path().canonicalize().unwrap();let p=&p;
        fixture_git(&exe,p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
        std::fs::write(p.join("file.txt"),b"base\n").unwrap();fixture_git(&exe,p,&["add","file.txt"]);fixture_git(&exe,p,&["-c","core.logAllRefUpdates=false","-c","user.name=Fixture","-c","user.email=f@example.invalid","commit","-qm","base"]);
        std::fs::write(p.join("file.txt"),b"staged\n").unwrap();fixture_git(&exe,p,&["add","file.txt"]);std::fs::write(p.join("file.txt"),b"working\n").unwrap();
        let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(_)));let Reply::Repository(repo)=c.open(p,true)else{panic!("ordinary open")};
        let before=snapshot(p);let backup=private_dir();let path=backup.path().canonicalize().unwrap().join("proof.gda");
        let Reply::ResetRehearsal(r)=c.call(Action::ResetRehearsal(ResetRehearsalQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),..Default::default()}))else{panic!("backup review")};
        let Reply::DurableBackupExport(b)=c.call(Action::DurableBackupExport(DurableBackupExportQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),expected_lease:r.lease,destination_path:path.to_str().unwrap().into(),explicitly_selected:true}))else{panic!("backup export")};
        assert!(b.raw_index_verified&&b.logical_restore_verified&&b.source_match_at_readback);
        let gda=std::fs::read(&path).unwrap();let note="  关联验收记录 EX-318\n下一行保留空格  ".as_bytes().to_vec();
        let request=|v:&Path|OrdinaryNotePrepare{tree_id:repo.tree_id.clone(),target_oid:repo.head_oid.clone(),note:note.clone(),author_name:"Fixture Reviewer".into(),author_email:"review@example.invalid".into(),backup_path:path.to_str().unwrap().into(),manifest_digest:b.manifest_digest.clone(),archive_sha256:b.archive_sha256.clone(),vault_path:v.canonicalize().unwrap().to_str().unwrap().into(),explicitly_first_default_note:true,explicit_backup_and_vault:true};
        let v=private_dir();let q=request(v.path());
        assert!(matches!(c.call(Action::OrdinaryNotePrepare(OrdinaryNotePrepare{explicitly_first_default_note:false,..q.clone()})),Reply::Failure(_)));
        let reply=c.call(Action::OrdinaryNotePrepare(q));
        if !pinned{assert!(matches!(reply,Reply::Failure(_)));assert_unchanged(&before,p);continue;}
        let Reply::OrdinaryNotePrepare(plan)=reply else{panic!("native first note plan: {reply:?}")};
        assert!(plan.independently_restored&&plan.source_unchanged);assert_eq!(plan.note_sha256,Sha256::digest(&note).to_vec());assert_unchanged(&before,p);
        let confirm=|v:&gitdock_core::pb::OrdinaryNotePlan|OrdinaryNoteConfirm{tree_id:v.tree_id.clone(),target_oid:v.target_oid.clone(),candidate_notes_oid:v.candidate_notes_oid.clone(),plan_id:v.plan_id.clone(),receipt_digest:v.receipt_digest.clone(),challenge:v.challenge.clone(),explicitly_confirmed:true};
        let declined=confirm(&plan);assert!(matches!(c.call(Action::OrdinaryNoteConfirm(OrdinaryNoteConfirm{explicitly_confirmed:false,..declined.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::OrdinaryNoteConfirm(declined)),Reply::Failure(_)));assert_unchanged(&before,p);
        let v=private_dir();let Reply::OrdinaryNotePrepare(plan)=c.call(Action::OrdinaryNotePrepare(request(v.path())))else{panic!("fresh note plan")};
        std::fs::write(p.join("file.txt"),b"foreign work edit\n").unwrap();let changed=snapshot(p);
        assert!(matches!(c.call(Action::OrdinaryNoteConfirm(confirm(&plan))),Reply::Failure(_)));assert_unchanged(&changed,p);
        std::fs::write(p.join("file.txt"),b"working\n").unwrap();assert_unchanged(&before,p);
        let v=private_dir();let Reply::OrdinaryNotePrepare(plan)=c.call(Action::OrdinaryNotePrepare(request(v.path())))else{panic!("fresh after change")};
        let yes=confirm(&plan);let reply=c.call(Action::OrdinaryNoteConfirm(yes.clone()));let Reply::OrdinaryNoteConfirm(done)=reply else{panic!("native note result {reply:?}")};
        assert_eq!(done.state,"completed");assert!(done.source_unchanged_except_notes_and_objects&&done.independently_readback_verified);
        assert_eq!(done.verified_notes_oid,plan.candidate_notes_oid);assert_eq!(done.verified_blob_oid,plan.note_blob_oid);
        let mut after=snapshot(p);
        assert_eq!(after.remove(Path::new(".git/refs/notes/commits")),Some(Some(format!("{}\n",plan.candidate_notes_oid).into_bytes())));
        if !before.contains_key(Path::new(".git/refs/notes")){assert_eq!(after.remove(Path::new(".git/refs/notes")),Some(None));}
        for object in [&plan.note_blob_oid,&plan.candidate_tree_oid,&plan.candidate_notes_oid]{
            let dir=PathBuf::from(format!(".git/objects/{}",&object[..2]));let leaf=dir.join(&object[2..]);
            assert!(after.remove(&leaf).unwrap().is_some());if !before.contains_key(&dir){after.remove(&dir);}
        }
        assert_eq!(after,before);assert_eq!(fixture_git(&exe,p,&["notes","--ref=commits","show",&repo.head_oid]),note);
        let Reply::CommitNote(n)=c.call(Action::CommitNote(CommitNoteQuery{tree_id:repo.tree_id.clone(),oid:repo.head_oid.clone()}))else{panic!("actual note readback")};
        assert_eq!(n.notes_tip,plan.candidate_notes_oid);assert_eq!(n.blob_oid,plan.note_blob_oid);assert_eq!(n.text.as_bytes(),note);assert!(!n.masked);
        assert!(matches!(c.call(Action::OrdinaryNoteConfirm(yes.clone())),Reply::Failure(_)));c.close_cleanly();
        let db=rusqlite::Connection::open_with_flags(v.path().join("tasks.sqlite"),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let count:i64=db.query_row("SELECT COUNT(*) FROM task WHERE state='completed'",[],|r|r.get(0)).unwrap();assert_eq!(count,1);drop(db);
        let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(_)));let Reply::Repository(_)=c.open(p,true)else{panic!("reopen")};
        let published=snapshot(p);assert!(matches!(c.call(Action::OrdinaryNoteConfirm(yes)),Reply::Failure(_)));
        let other=private_dir();assert!(matches!(c.call(Action::OrdinaryNotePrepare(request(other.path()))),Reply::Failure(_)));assert_unchanged(&published,p);assert_eq!(std::fs::read(&path).unwrap(),gda);
    }
}

#[test]
fn ordinary_first_unsigned_annotated_tag_actual_gda_bound_native_dual_format(){
    use gitdock_core::pb::{OrdinaryAnnotatedTagPrepare,OrdinaryAnnotatedTagConfirm};
    let exe=pin_exe();let pinned=option_env!("GITDOCK_OWNED_GIT_SHA256")==Some(format!("{:x}",Sha256::digest(std::fs::read(&exe).unwrap())).as_str());
    if !pinned{assert!(std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_none());}
    for fmt in ["sha1","sha256"]{
        let root=private_dir();let p=root.path().canonicalize().unwrap();let p=&p;
        fixture_git(&exe,p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
        std::fs::write(p.join("file.txt"),b"base\n").unwrap();fixture_git(&exe,p,&["add","file.txt"]);fixture_git(&exe,p,&["-c","core.logAllRefUpdates=false","-c","user.name=Fixture","-c","user.email=f@example.invalid","commit","-qm","base"]);
        std::fs::write(p.join("file.txt"),b"staged\n").unwrap();fixture_git(&exe,p,&["add","file.txt"]);std::fs::write(p.join("file.txt"),b"working\n").unwrap();
        let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(_)));let Reply::Repository(repo)=c.open(p,true)else{panic!("ordinary open")};
        let before=snapshot(p);let backup=private_dir();let path=backup.path().canonicalize().unwrap().join("proof.gda");
        let Reply::ResetRehearsal(r)=c.call(Action::ResetRehearsal(ResetRehearsalQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),..Default::default()}))else{panic!("backup review")};
        let Reply::DurableBackupExport(b)=c.call(Action::DurableBackupExport(DurableBackupExportQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),expected_lease:r.lease,destination_path:path.to_str().unwrap().into(),explicitly_selected:true}))else{panic!("backup export")};
        assert!(b.raw_index_verified&&b.logical_restore_verified&&b.source_match_at_readback);
        let gda=std::fs::read(&path).unwrap();let message=if fmt=="sha1"{"  支持异步导出\n保留空格  ".as_bytes().to_vec()}else{"  支持异步导出\n保留空格  \n\n".as_bytes().to_vec()};
        let request=|v:&Path|OrdinaryAnnotatedTagPrepare{tree_id:repo.tree_id.clone(),target_oid:repo.head_oid.clone(),name:"v2.5.0".into(),message:message.clone(),tagger_name:"Fixture Tagger".into(),tagger_email:"tag@example.invalid".into(),backup_path:path.to_str().unwrap().into(),manifest_digest:b.manifest_digest.clone(),archive_sha256:b.archive_sha256.clone(),vault_path:v.canonicalize().unwrap().to_str().unwrap().into(),explicitly_first_unsigned_annotated_tag:true,explicit_backup_and_vault:true};
        let confirm=|v:&gitdock_core::pb::OrdinaryAnnotatedTagPlan|OrdinaryAnnotatedTagConfirm{tree_id:v.tree_id.clone(),target_oid:v.target_oid.clone(),name:v.name.clone(),candidate_tag_oid:v.candidate_tag_oid.clone(),plan_id:v.plan_id.clone(),receipt_digest:v.receipt_digest.clone(),challenge:v.challenge.clone(),explicitly_confirmed:true};
        let v=private_dir();let q=request(v.path());
        assert!(matches!(c.call(Action::OrdinaryAnnotatedTagPrepare(OrdinaryAnnotatedTagPrepare{explicitly_first_unsigned_annotated_tag:false,..q.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::OrdinaryAnnotatedTagPrepare(OrdinaryAnnotatedTagPrepare{message:b"-----BEGIN PGP SIGNATURE-----".to_vec(),..q.clone()})),Reply::Failure(_)));
        let reply=c.call(Action::OrdinaryAnnotatedTagPrepare(q));
        if !pinned{assert!(matches!(reply,Reply::Failure(_)));assert_unchanged(&before,p);continue;}
        let Reply::OrdinaryAnnotatedTagPrepare(plan)=reply else{panic!("native annotated tag plan: {reply:?}")};
        assert!(plan.independently_restored&&plan.source_unchanged);assert_eq!(plan.message_sha256,Sha256::digest(&message).to_vec());
        assert_unchanged(&before,p);let declined=confirm(&plan);assert!(matches!(c.call(Action::OrdinaryAnnotatedTagConfirm(OrdinaryAnnotatedTagConfirm{explicitly_confirmed:false,..declined.clone()})),Reply::Failure(_)));assert!(matches!(c.call(Action::OrdinaryAnnotatedTagConfirm(declined)),Reply::Failure(_)));
        let v=private_dir();let Reply::OrdinaryAnnotatedTagPrepare(plan)=c.call(Action::OrdinaryAnnotatedTagPrepare(request(v.path())))else{panic!("fresh candidate")};
        let foreign=String::from_utf8(fixture_git(&exe,p,&["rev-parse","HEAD:file.txt"])).unwrap().trim().to_owned();
        fixture_git(&exe,p,&["update-ref","refs/tags/v2.5.0",&foreign]);let winner=snapshot(p);
        assert!(matches!(c.call(Action::OrdinaryAnnotatedTagConfirm(confirm(&plan))),Reply::Failure(_)));assert_unchanged(&winner,p);
        fixture_git(&exe,p,&["update-ref","-d","refs/tags/v2.5.0",&foreign]);assert_unchanged(&before,p);
        let v=private_dir();let Reply::OrdinaryAnnotatedTagPrepare(plan)=c.call(Action::OrdinaryAnnotatedTagPrepare(request(v.path())))else{panic!("fresh after foreign winner")};
        let yes=confirm(&plan);let reply=c.call(Action::OrdinaryAnnotatedTagConfirm(yes.clone()));let Reply::OrdinaryAnnotatedTagConfirm(done)=reply else{panic!("actual annotated tag result {reply:?}")};
        assert_eq!(done.state,"completed");assert!(done.source_unchanged_except_tag_and_object&&done.independently_readback_verified);
        assert_eq!(done.verified_tag_oid,plan.candidate_tag_oid);assert_eq!(done.verified_target_oid,repo.head_oid);
        let mut after=snapshot(p);assert_eq!(after.remove(Path::new(".git/refs/tags/v2.5.0")),Some(Some(format!("{}\n",plan.candidate_tag_oid).into_bytes())));
        let dir=PathBuf::from(format!(".git/objects/{}",&plan.candidate_tag_oid[..2]));assert!(after.remove(&dir.join(&plan.candidate_tag_oid[2..])).unwrap().is_some());
        if !before.contains_key(&dir){assert_eq!(after.remove(&dir),Some(None));}assert_eq!(after,before);
        assert_eq!(fixture_git(&exe,p,&["cat-file","-t","refs/tags/v2.5.0"]),b"tag\n");
        assert_eq!(fixture_git(&exe,p,&["rev-parse","refs/tags/v2.5.0^{commit}"]),format!("{}\n",repo.head_oid).as_bytes());
        let raw=fixture_git(&exe,p,&["cat-file","tag","refs/tags/v2.5.0"]);let split=raw.windows(2).position(|w|w==b"\n\n").unwrap();
        let headers=std::str::from_utf8(&raw[..split]).unwrap();assert!(headers.starts_with(&format!("object {}\ntype commit\ntag v2.5.0\ntagger Fixture Tagger <tag@example.invalid> ",repo.head_oid)));assert_eq!(&raw[split+2..],&message);
        assert!(matches!(c.call(Action::OrdinaryAnnotatedTagConfirm(yes.clone())),Reply::Failure(_)));c.close_cleanly();
        let db=rusqlite::Connection::open_with_flags(v.path().join("tasks.sqlite"),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();let count:i64=db.query_row("SELECT COUNT(*) FROM task WHERE state='completed'",[],|r|r.get(0)).unwrap();assert_eq!(count,1);drop(db);
        let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(_)));let Reply::Repository(_)=c.open(p,true)else{panic!("reopen")};
        let published=snapshot(p);assert!(matches!(c.call(Action::OrdinaryAnnotatedTagConfirm(yes)),Reply::Failure(_)));
        let second=private_dir();assert!(matches!(c.call(Action::OrdinaryAnnotatedTagPrepare(request(second.path()))),Reply::Failure(_)));assert_unchanged(&published,p);assert_eq!(std::fs::read(&path).unwrap(),gda);
    }
}

#[test]
fn ordinary_historical_reflog_branch_actual_old_ancestor_gda_single_use_dual_format(){
    use gitdock_core::pb::{OrdinaryHistoricalBranchPrepare,OrdinaryHistoricalBranchConfirm,RefListQuery,RefListKind};
    let exe=pin_exe();let pinned=option_env!("GITDOCK_OWNED_GIT_SHA256")==Some(format!("{:x}",Sha256::digest(std::fs::read(&exe).unwrap())).as_str());
    if !pinned{assert!(std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_none());}
    for fmt in ["sha1","sha256"]{
        let root=private_dir();let p=root.path().canonicalize().unwrap();let p=&p;
        fixture_git(&exe,p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
        std::fs::write(p.join("file.txt"),b"old\n").unwrap();fixture_git(&exe,p,&["add","file.txt"]);fixture_git(&exe,p,&["-c","user.name=Fixture","-c","user.email=f@example.invalid","commit","-qm","older"]);
        let older=String::from_utf8(fixture_git(&exe,p,&["rev-parse","HEAD"])).unwrap().trim().to_owned();
        std::fs::write(p.join("file.txt"),b"current\n").unwrap();fixture_git(&exe,p,&["-c","user.name=Fixture","-c","user.email=f@example.invalid","commit","-qam","current"]);
        std::fs::write(p.join("file.txt"),b"staged\n").unwrap();fixture_git(&exe,p,&["add","file.txt"]);std::fs::write(p.join("file.txt"),b"working\n").unwrap();
        let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(_)));let Reply::Repository(repo)=c.open(p,true)else{panic!("ordinary open")};
        let before=snapshot(p);let raw_head=std::fs::read(p.join(".git/logs/HEAD")).unwrap();let raw_main=std::fs::read(p.join(".git/logs/refs/heads/main")).unwrap();
        let log_query=RefListQuery{tree_id:repo.tree_id.clone(),kind:RefListKind::RefListHeadReflog as i32};
        let Reply::RefList(log)=c.call(Action::RefList(log_query.clone()))else{panic!("actual HEAD log")};assert!(!log.truncated);assert_eq!(log.refs.len(),2);assert_eq!(log.refs[0].oid,repo.head_oid);assert_eq!(log.refs[1].oid,older);
        assert_eq!(log.head_reflog_sha256,Sha256::digest(&raw_head).to_vec());assert_unchanged(&before,p);
        let backup=private_dir();let path=backup.path().canonicalize().unwrap().join("proof.gda");
        let Reply::ResetRehearsal(r)=c.call(Action::ResetRehearsal(ResetRehearsalQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),..Default::default()}))else{panic!("backup review")};
        let Reply::DurableBackupExport(b)=c.call(Action::DurableBackupExport(DurableBackupExportQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),expected_lease:r.lease,destination_path:path.to_str().unwrap().into(),explicitly_selected:true}))else{panic!("backup export")};
        assert!(b.raw_index_verified&&b.logical_restore_verified&&b.source_match_at_readback);let gda=std::fs::read(&path).unwrap();
        let request=|v:&Path|OrdinaryHistoricalBranchPrepare{tree_id:repo.tree_id.clone(),current_head_oid:repo.head_oid.clone(),target_oid:older.clone(),selected_row:1,head_reflog_sha256:log.head_reflog_sha256.clone(),name:"rescue-old".into(),backup_path:path.to_str().unwrap().into(),manifest_digest:b.manifest_digest.clone(),archive_sha256:b.archive_sha256.clone(),vault_path:v.canonicalize().unwrap().to_str().unwrap().into(),explicitly_selected_reflog:true,explicit_backup_and_vault:true};
        let confirm=|v:&gitdock_core::pb::OrdinaryHistoricalBranchPlan|OrdinaryHistoricalBranchConfirm{tree_id:v.tree_id.clone(),current_head_oid:v.current_head_oid.clone(),target_oid:v.target_oid.clone(),name:v.name.clone(),selected_row:v.selected_row,head_reflog_sha256:v.head_reflog_sha256.clone(),plan_id:v.plan_id.clone(),receipt_digest:v.receipt_digest.clone(),challenge:v.challenge.clone(),explicitly_confirmed:true};
        let v=private_dir();let q=request(v.path());
        assert!(matches!(c.call(Action::OrdinaryHistoricalBranchPrepare(OrdinaryHistoricalBranchPrepare{selected_row:0,..q.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::OrdinaryHistoricalBranchPrepare(OrdinaryHistoricalBranchPrepare{head_reflog_sha256:vec![0;32],..q.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::OrdinaryHistoricalBranchPrepare(OrdinaryHistoricalBranchPrepare{name:"main".into(),..q.clone()})),Reply::Failure(_)));
        let reply=c.call(Action::OrdinaryHistoricalBranchPrepare(q));
        if !pinned{assert!(matches!(reply,Reply::Failure(_)));assert_unchanged(&before,p);continue;}
        let Reply::OrdinaryHistoricalBranchPrepare(plan)=reply else{panic!("actual historical plan {reply:?}")};
        assert!(plan.independently_restored&&plan.older_ancestor_verified&&plan.source_unchanged);assert_unchanged(&before,p);
        let declined=confirm(&plan);assert!(matches!(c.call(Action::OrdinaryHistoricalBranchConfirm(OrdinaryHistoricalBranchConfirm{explicitly_confirmed:false,..declined.clone()})),Reply::Failure(_)));assert!(matches!(c.call(Action::OrdinaryHistoricalBranchConfirm(declined)),Reply::Failure(_)));
        // External fixture winner, deliberately no reflog. Never overwritten.
        let v=private_dir();let Reply::OrdinaryHistoricalBranchPrepare(plan)=c.call(Action::OrdinaryHistoricalBranchPrepare(request(v.path())))else{panic!("fresh historical plan")};
        fixture_git(&exe,p,&["-c","core.logAllRefUpdates=false","update-ref","refs/heads/rescue-old",&repo.head_oid]);let winner=snapshot(p);
        assert!(matches!(c.call(Action::OrdinaryHistoricalBranchConfirm(confirm(&plan))),Reply::Failure(_)));assert_unchanged(&winner,p);
        let occupied=private_dir();assert!(matches!(c.call(Action::OrdinaryHistoricalBranchPrepare(request(occupied.path()))),Reply::Failure(_)));assert_unchanged(&winner,p);
        fixture_git(&exe,p,&["-c","core.logAllRefUpdates=false","update-ref","-d","refs/heads/rescue-old",&repo.head_oid]);assert_unchanged(&before,p);
        // Missing selected source object cannot become a recovery ref.
        let missing_path=p.join(".git/objects").join(&older[..2]).join(&older[2..]);let hold=private_dir();let parked=hold.path().join("old-object");std::fs::rename(&missing_path,&parked).unwrap();let missing=snapshot(p);
        let v=private_dir();assert!(matches!(c.call(Action::OrdinaryHistoricalBranchPrepare(request(v.path()))),Reply::Failure(_)));assert_unchanged(&missing,p);
        std::fs::rename(&parked,&missing_path).unwrap();assert_unchanged(&before,p);
        let v=private_dir();let Reply::OrdinaryHistoricalBranchPrepare(plan)=c.call(Action::OrdinaryHistoricalBranchPrepare(request(v.path())))else{panic!("fresh after restored fixture object")};
        // Actual external native same-tip log write changes row identity
        // without moving HEAD. Old selection/confirmation must be retired.
        fixture_git(&exe,p,&["-c","user.name=Fixture","-c","user.email=f@example.invalid","reflog","write","HEAD",&repo.head_oid,&repo.head_oid,"independent fixture event"]);
        let before=snapshot(p);let raw_head=std::fs::read(p.join(".git/logs/HEAD")).unwrap();
        assert!(matches!(c.call(Action::OrdinaryHistoricalBranchConfirm(confirm(&plan))),Reply::Failure(_)));assert_unchanged(&before,p);
        let Reply::RefList(fresh_log)=c.call(Action::RefList(log_query))else{panic!("fresh actual log")};
        assert_eq!(fresh_log.head_reflog_sha256,Sha256::digest(&raw_head).to_vec());assert_ne!(fresh_log.head_reflog_sha256,log.head_reflog_sha256);assert_eq!(fresh_log.refs[2].oid,older);
        let v=private_dir();let fresh_request=OrdinaryHistoricalBranchPrepare{selected_row:2,head_reflog_sha256:fresh_log.head_reflog_sha256,..request(v.path())};
        let Reply::OrdinaryHistoricalBranchPrepare(plan)=c.call(Action::OrdinaryHistoricalBranchPrepare(fresh_request))else{panic!("fresh selected historical row")};
        let yes=confirm(&plan);let reply=c.call(Action::OrdinaryHistoricalBranchConfirm(yes.clone()));let Reply::OrdinaryHistoricalBranchConfirm(done)=reply else{panic!("actual historical result {reply:?}")};
        assert_eq!(done.state,"completed");assert!(done.index_head_worktree_reflogs_unchanged&&done.independently_restored);assert_eq!(done.verified_ref,"refs/heads/rescue-old");assert_eq!(done.verified_oid,older);
        let mut after=snapshot(p);assert_eq!(after.remove(Path::new(".git/refs/heads/rescue-old")),Some(Some(format!("{older}\n").into_bytes())));assert_eq!(after,before);
        assert_eq!(std::fs::read(p.join(".git/logs/HEAD")).unwrap(),raw_head);assert_eq!(std::fs::read(p.join(".git/logs/refs/heads/main")).unwrap(),raw_main);
        assert_eq!(fixture_git(&exe,p,&["rev-parse","refs/heads/rescue-old"]),format!("{older}\n").as_bytes());assert_eq!(fixture_git(&exe,p,&["rev-parse","HEAD"]),format!("{}\n",repo.head_oid).as_bytes());
        assert!(matches!(c.call(Action::OrdinaryHistoricalBranchConfirm(yes.clone())),Reply::Failure(_)));c.close_cleanly();
        let db=rusqlite::Connection::open_with_flags(v.path().join("tasks.sqlite"),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();let count:i64=db.query_row("SELECT COUNT(*) FROM task WHERE state='completed'",[],|r|r.get(0)).unwrap();assert_eq!(count,1);drop(db);
        let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(_)));let Reply::Repository(_)=c.open(p,true)else{panic!("reopen")};
        let published=snapshot(p);assert!(matches!(c.call(Action::OrdinaryHistoricalBranchConfirm(yes)),Reply::Failure(_)));assert_unchanged(&published,p);assert_eq!(std::fs::read(&path).unwrap(),gda);
    }
}
