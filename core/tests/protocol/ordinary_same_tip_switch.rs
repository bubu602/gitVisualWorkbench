//! Real ordinary same-tip switch, no working-layer checkout/stash, disposable only.
use super::*;
use gitdock_core::{backup_archive::Archive,pb::{DurableBackupExportQuery,ResetRehearsalQuery,OrdinarySameTipSwitchBackupQuery,OrdinarySameTipSwitchPrepare,OrdinarySameTipSwitchConfirm,EnrollmentPreflightQuery}};
use sha2::{Digest,Sha256};use std::os::unix::fs::PermissionsExt;
fn private_dir()->tempfile::TempDir{tempfile::Builder::new().permissions(std::fs::Permissions::from_mode(0o700)).tempdir().unwrap()}
fn pin_exe()->PathBuf{let selected=executable();let system=PathBuf::from("/usr/bin/git");let pin=option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("");for p in [&system,&selected]{if std::fs::read(p).ok().is_some_and(|v|format!("{:x}",Sha256::digest(v))==pin){return p.canonicalize().unwrap();}}selected}
fn pinned(exe:&Path)->bool{option_env!("GITDOCK_OWNED_GIT_SHA256")==Some(format!("{:x}",Sha256::digest(std::fs::read(exe).unwrap())).as_str())}
fn fixture_git(exe:&Path,p:&Path,args:&[&str])->Vec<u8>{let r=Command::new(exe).current_dir(p).env_clear().env("HOME",p).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_OPTIONAL_LOCKS","0").args(["-c","maintenance.auto=false","-c","gc.auto=0"]).args(args).output().unwrap();assert!(r.status.success(),"{args:?}: {:?}",String::from_utf8_lossy(&r.stderr));r.stdout}
fn build(exe:&Path,p:&Path,fmt:&str,target:&str,dirty:bool,logs:bool){fixture_git(exe,p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);std::fs::write(p.join("file.txt"),b"base\n").unwrap();fixture_git(exe,p,&["add","file.txt"]);let log=if logs{"core.logAllRefUpdates=true"}else{"core.logAllRefUpdates=false"};fixture_git(exe,p,&["-c",log,"-c","user.name=Fixture","-c","user.email=f@example.invalid","commit","-qm","base"]);let oid=String::from_utf8(fixture_git(exe,p,&["rev-parse","HEAD"])).unwrap().trim().to_owned();fixture_git(exe,p,&["-c",log,"update-ref",&format!("refs/heads/{target}"),&oid,&"0".repeat(oid.len())]);if dirty{std::fs::write(p.join("file.txt"),b"staged\n").unwrap();fixture_git(exe,p,&["add","file.txt"]);std::fs::write(p.join("file.txt"),b"live\n").unwrap();std::fs::write(p.join("loose.txt"),b"untracked\n").unwrap();}}
fn seed(exe:&Path,p:&Path,seed:&Path)->(Client,gitdock_core::pb::Repository,gitdock_core::pb::DurableBackupExportResult){let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(_)));let Reply::Repository(repo)=c.open(p,true)else{panic!("ordinary Open")};assert_eq!(repo.head_ref,"refs/heads/main");let Reply::ResetRehearsal(v)=c.call(Action::ResetRehearsal(ResetRehearsalQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),..Default::default()}))else{panic!("seed plan")};let Reply::DurableBackupExport(b)=c.call(Action::DurableBackupExport(DurableBackupExportQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),expected_lease:v.lease,destination_path:seed.to_str().unwrap().into(),explicitly_selected:true}))else{panic!("actual seed GDA")};assert!(b.raw_index_verified&&b.logical_restore_verified&&b.source_match_at_readback);(c,repo,b)}
fn query(repo:&gitdock_core::pb::Repository,target:&str,seed:&Path,dest:&Path,b:&gitdock_core::pb::DurableBackupExportResult)->OrdinarySameTipSwitchBackupQuery{OrdinarySameTipSwitchBackupQuery{tree_id:repo.tree_id.clone(),target_name:target.into(),target_oid:repo.head_oid.clone(),seed_path:seed.to_str().unwrap().into(),seed_manifest_digest:b.manifest_digest.clone(),seed_archive_sha256:b.archive_sha256.clone(),destination_path:dest.to_str().unwrap().into(),explicitly_selected:true,same_tip_only:true}}
fn prepare(q:&OrdinarySameTipSwitchBackupQuery,b:&gitdock_core::pb::OrdinarySameTipSwitchBackupResult,v:&Path)->OrdinarySameTipSwitchPrepare{OrdinarySameTipSwitchPrepare{tree_id:q.tree_id.clone(),target_name:q.target_name.clone(),target_oid:q.target_oid.clone(),backup_path:q.destination_path.clone(),manifest_digest:b.manifest_digest.clone(),archive_sha256:b.archive_sha256.clone(),vault_path:v.to_str().unwrap().into(),explicit_backup_and_vault:true,same_tip_only:true}}
fn confirm(p:&gitdock_core::pb::OrdinarySameTipSwitchPlan)->OrdinarySameTipSwitchConfirm{let q=p.query.as_ref().unwrap();OrdinarySameTipSwitchConfirm{tree_id:q.tree_id.clone(),target_name:q.target_name.clone(),target_oid:q.target_oid.clone(),plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),explicitly_confirmed:true,same_tip_only:true}}
#[test]
fn ordinary_same_tip_switch_actual_dualformat_backup_cancel_cas_and_post_restore(){
    let exe=pin_exe();for fmt in ["sha1","sha256"]{let root=private_dir();let p=root.path().canonicalize().unwrap();let p=&p;let target=if fmt=="sha1"{"other"}else{"a-other"};build(&exe,p,fmt,target,true,false);let before=snapshot(p);let ext=private_dir();let par=ext.path().canonicalize().unwrap();let original=par.join("seed.gda");let output=par.join("switch-proof.gda");let (mut c,repo,b)=seed(&exe,p,&original);let q=query(&repo,target,&original,&output,&b);let seed_bytes=std::fs::read(&original).unwrap();
        assert!(matches!(c.call(Action::OrdinarySameTipSwitchBackup(OrdinarySameTipSwitchBackupQuery{target_name:"MAIN".into(),..q.clone()})),Reply::Failure(_)));assert!(matches!(c.call(Action::OrdinarySameTipSwitchBackup(OrdinarySameTipSwitchBackupQuery{same_tip_only:false,..q.clone()})),Reply::Failure(_)));assert!(!output.exists());assert_unchanged(&before,p);
        let actual=c.call(Action::OrdinarySameTipSwitchBackup(q.clone()));if !pinned(&exe){assert!(matches!(actual,Reply::Failure(_)));assert!(!output.exists());continue;}let Reply::OrdinarySameTipSwitchBackup(backup)=actual else{panic!("actual two-ref backup {actual:?}")};assert_eq!(backup.status,"published_verified");assert!(backup.independent_two_ref_restore&&backup.source_match_verified);assert_unchanged(&before,p);assert_eq!(std::fs::read(&original).unwrap(),seed_bytes);
        let bytes=std::fs::read(&output).unwrap();assert_eq!(format!("{:x}",Sha256::digest(&bytes)),backup.archive_sha256);let mut archive=Archive::open(std::fs::File::open(&output).unwrap(),||false).unwrap();archive.verify(||false).unwrap();let mut refs=vec![b"refs/heads/main".to_vec(),format!("refs/heads/{target}").into_bytes()];refs.sort();assert_eq!(archive.manifest().refs.iter().map(|r|r.name.clone()).collect::<Vec<_>>(),refs);assert!(archive.manifest().refs.iter().all(|r|r.oid==repo.head_oid.as_bytes()));assert!(archive.manifest().raw_index.is_some());
        assert!(matches!(c.call(Action::OrdinarySameTipSwitchBackup(q.clone())),Reply::Failure(_)));assert_eq!(std::fs::read(&output).unwrap(),bytes);let vault=private_dir();let v=vault.path().canonicalize().unwrap();let prep=prepare(&q,&backup,&v);assert!(matches!(c.call(Action::OrdinarySameTipSwitchPrepare(OrdinarySameTipSwitchPrepare{backup_path:original.to_str().unwrap().into(),manifest_digest:b.manifest_digest.clone(),archive_sha256:b.archive_sha256.clone(),..prep.clone()})),Reply::Failure(_)));assert_eq!(std::fs::read_dir(&v).unwrap().count(),0);
        let Reply::OrdinarySameTipSwitchPrepare(abandoned)=c.call(Action::OrdinarySameTipSwitchPrepare(prep))else{panic!("actual review")};assert!(abandoned.independent_two_ref_restore&&abandoned.source_match_verified&&abandoned.same_tip_review);assert_unchanged(&before,p);assert!(matches!(c.call(Action::EnrollmentPreflight(EnrollmentPreflightQuery{tree_id:repo.tree_id.clone()})),Reply::EnrollmentPreflight(_)));assert!(matches!(c.call(Action::OrdinarySameTipSwitchConfirm(confirm(&abandoned))),Reply::Failure(_)));assert_unchanged(&before,p);assert!(v.join("tasks.sqlite").is_file());assert_eq!(std::fs::read(&output).unwrap(),bytes);
        let fresh=private_dir();let Reply::OrdinarySameTipSwitchPrepare(plan)=c.call(Action::OrdinarySameTipSwitchPrepare(prepare(&q,&backup,&fresh.path().canonicalize().unwrap())))else{panic!("fresh explicit review")};let confirmed=confirm(&plan);let Reply::OrdinarySameTipSwitchConfirm(r)=c.call(Action::OrdinarySameTipSwitchConfirm(confirmed.clone()))else{panic!("actual native switch")};assert_eq!(r.state,"completed");assert!(r.confirmed_switched&&r.refs_index_worktree_objects_unchanged&&r.post_switch_independent_restore);assert_eq!(r.verified_head_ref,format!("refs/heads/{target}"));assert_eq!(r.verified_oid,repo.head_oid);let mut expected=before.clone();expected.insert(PathBuf::from(".git/HEAD"),Some(format!("ref: refs/heads/{target}\n").into_bytes()));assert_unchanged(&expected,p);assert!(!p.join(".git/refs/stash").exists());assert!(!p.join(".git/logs/HEAD").exists());assert_eq!(std::fs::read(&output).unwrap(),bytes);assert!(matches!(c.call(Action::OrdinarySameTipSwitchConfirm(confirmed)),Reply::Failure(_)));assert_unchanged(&expected,p);
    }
}
#[test]
fn ordinary_same_tip_switch_refuses_stale_target_or_worktree_both_formats(){
    let exe=pin_exe();for (fmt,change) in [("sha1","worktree"),("sha256","target"),("sha256","main")]{let root=private_dir();let p=root.path().canonicalize().unwrap();let p=&p;build(&exe,p,fmt,"other",true,false);let before=snapshot(p);let ext=private_dir();let par=ext.path().canonicalize().unwrap();let original=par.join("seed.gda");let output=par.join("two.gda");let (mut c,repo,b)=seed(&exe,p,&original);let q=query(&repo,"other",&original,&output,&b);
        std::fs::write(p.join(".git/refs/heads/other.lock"),b"foreign lock").unwrap();let lock=snapshot(p);assert!(matches!(c.call(Action::OrdinarySameTipSwitchBackup(q.clone())),Reply::Failure(_)));assert_unchanged(&lock,p);assert!(!output.exists());std::fs::remove_file(p.join(".git/refs/heads/other.lock")).unwrap();assert_unchanged(&before,p);
        let actual=c.call(Action::OrdinarySameTipSwitchBackup(q.clone()));if !pinned(&exe){assert!(matches!(actual,Reply::Failure(_)));continue;}let Reply::OrdinarySameTipSwitchBackup(backup)=actual else{panic!("backup {actual:?}")};let vault=private_dir();let Reply::OrdinarySameTipSwitchPrepare(plan)=c.call(Action::OrdinarySameTipSwitchPrepare(prepare(&q,&backup,&vault.path().canonicalize().unwrap())))else{panic!("plan")};let bytes=std::fs::read(&output).unwrap();if change=="worktree"{std::fs::write(p.join("file.txt"),b"external worktree change\n").unwrap();}else if change=="target"{fixture_git(&exe,p,&["-c","core.logAllRefUpdates=false","update-ref","-d","refs/heads/other",&repo.head_oid]);}else{let tree=String::from_utf8(fixture_git(&exe,p,&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_owned();let new=String::from_utf8(fixture_git(&exe,p,&["-c","user.name=Fixture","-c","user.email=f@example.invalid","commit-tree",&tree,"-p",&repo.head_oid,"-m","external old main move"])).unwrap().trim().to_owned();fixture_git(&exe,p,&["-c","core.logAllRefUpdates=false","update-ref","refs/heads/main",&new,&repo.head_oid]);}let after=snapshot(p);assert!(matches!(c.call(Action::OrdinarySameTipSwitchConfirm(confirm(&plan))),Reply::Failure(_)));assert_unchanged(&after,p);assert_eq!(std::fs::read(p.join(".git/HEAD")).unwrap(),b"ref: refs/heads/main\n");assert_eq!(std::fs::read(&output).unwrap(),bytes);
    }
}
#[test]
fn ordinary_same_tip_switch_refuses_actual_different_tip_occupied_and_existing_logs(){
    let exe=pin_exe();for case in ["different","occupied","logs"]{let root=private_dir();let p=root.path().canonicalize().unwrap();let p=&p;build(&exe,p,"sha1","other",false,case=="logs");if case=="different"{fixture_git(&exe,p,&["-c","core.logAllRefUpdates=false","switch","other"]);std::fs::write(p.join("file.txt"),b"different commit\n").unwrap();fixture_git(&exe,p,&["add","file.txt"]);fixture_git(&exe,p,&["-c","core.logAllRefUpdates=false","-c","user.name=Fixture","-c","user.email=f@example.invalid","commit","-qm","different"]);fixture_git(&exe,p,&["-c","core.logAllRefUpdates=false","switch","main"]);assert_ne!(fixture_git(&exe,p,&["rev-parse","main"]),fixture_git(&exe,p,&["rev-parse","other"]));}if case=="logs"{assert!(p.join(".git/logs/HEAD").exists());}
        let ext=private_dir();let par=ext.path().canonicalize().unwrap();let original=par.join("seed.gda");let output=par.join("two.gda");let (mut c,repo,b)=seed(&exe,p,&original);let q=query(&repo,"other",&original,&output,&b);let linked=private_dir();let link=linked.path().join("occupied");if case=="occupied"{fixture_git(&exe,p,&["-c","core.logAllRefUpdates=false","worktree","add","-q",link.to_str().unwrap(),"other"]);assert!(link.join(".git").exists());}let before=snapshot(p);let other=if case=="occupied"{Some(snapshot(&link))}else{None};let r=c.call(Action::OrdinarySameTipSwitchBackup(q));assert!(matches!(r,Reply::Failure(_)),"must deny {case}");assert_unchanged(&before,p);assert!(!output.exists());assert_eq!(std::fs::read(p.join(".git/HEAD")).unwrap(),b"ref: refs/heads/main\n");if let Some(other)=other{assert_unchanged(&other,&link);}
    }
}

fn tag_fixture(exe:&Path,p:&Path,fmt:&str,logs:bool){
    fixture_git(exe,p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
    std::fs::write(p.join("file.txt"),b"base\n").unwrap();fixture_git(exe,p,&["add","file.txt"]);
    fixture_git(exe,p,&["-c",if logs{"core.logAllRefUpdates=true"}else{"core.logAllRefUpdates=false"},"-c","user.name=Fixture","-c","user.email=f@example.invalid","commit","-qm","base"]);
    std::fs::write(p.join("file.txt"),b"staged\n").unwrap();fixture_git(exe,p,&["add","file.txt"]);std::fs::write(p.join("file.txt"),b"live\n").unwrap();
    std::fs::write(p.join("loose.txt"),b"untracked\n").unwrap();
}
fn tag_prep(repo:&gitdock_core::pb::Repository,backup:&Path,b:&gitdock_core::pb::DurableBackupExportResult,v:&Path)->gitdock_core::pb::OrdinaryTagDetachPrepare{
    gitdock_core::pb::OrdinaryTagDetachPrepare{tree_id:repo.tree_id.clone(),tag_name:"release".into(),target_oid:repo.head_oid.clone(),backup_path:backup.to_str().unwrap().into(),
        manifest_digest:b.manifest_digest.clone(),archive_sha256:b.archive_sha256.clone(),vault_path:v.to_str().unwrap().into(),explicitly_same_commit_detach:true,explicit_backup_and_vault:true}
}
fn tag_confirm(p:&gitdock_core::pb::OrdinaryTagDetachPlan)->gitdock_core::pb::OrdinaryTagDetachConfirm{
    let q=p.query.as_ref().unwrap();gitdock_core::pb::OrdinaryTagDetachConfirm{tree_id:q.tree_id.clone(),tag_name:q.tag_name.clone(),target_oid:q.target_oid.clone(),plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),tag_backup_digest:p.tag_backup_digest.clone(),explicitly_confirmed:true,explicitly_same_commit_detach:true}
}
#[test]
fn ordinary_tag_detach_current_lightweight_actual_dualformat_gda_sidecar_and_no_replay(){
    use gitdock_core::pb::OrdinaryTagDetachPrepare;
    let exe=pin_exe();for fmt in ["sha1","sha256"]{
        let root=private_dir();let p=root.path().canonicalize().unwrap();tag_fixture(&exe,&p,fmt,false);
        let ext=private_dir();let original=ext.path().canonicalize().unwrap().join("seed.gda");let(mut c,repo,b)=seed(&exe,&p,&original);
        let bytes=std::fs::read(&original).unwrap();fixture_git(&exe,&p,&["-c","core.logAllRefUpdates=false","tag","release",&repo.head_oid]);let before=snapshot(&p);
        let v=private_dir();let prep=tag_prep(&repo,&original,&b,&v.path().canonicalize().unwrap());
        for wrong in [OrdinaryTagDetachPrepare{tag_name:"wrong".into(),..prep.clone()},OrdinaryTagDetachPrepare{explicitly_same_commit_detach:false,..prep.clone()},OrdinaryTagDetachPrepare{explicit_backup_and_vault:false,..prep.clone()}]{
            assert!(matches!(c.call(Action::OrdinaryTagDetachPrepare(wrong)),Reply::Failure(_)));assert_unchanged(&before,&p);assert_eq!(std::fs::read_dir(v.path()).unwrap().count(),0);
        }
        let reply=c.call(Action::OrdinaryTagDetachPrepare(prep.clone()));
        if !pinned(&exe){assert!(matches!(reply,Reply::Failure(_)));assert_unchanged(&before,&p);continue;}
        let Reply::OrdinaryTagDetachPrepare(abandoned)=reply else{panic!("tag detach plan {reply:?}")};assert!(abandoned.independent_main_tag_restore&&abandoned.source_match_verified&&abandoned.native_prepare_abort_verified);
        let sidecar=format!("GDTAG-DETACH-V1\nrefs/tags/release\n{}\n",repo.head_oid);assert_eq!(abandoned.tag_backup_digest,Sha256::digest(sidecar.as_bytes()).to_vec());assert_unchanged(&before,&p);
        assert!(matches!(c.call(Action::EnrollmentPreflight(EnrollmentPreflightQuery{tree_id:repo.tree_id.clone()})),Reply::EnrollmentPreflight(_)));
        assert!(matches!(c.call(Action::OrdinaryTagDetachConfirm(tag_confirm(&abandoned))),Reply::Failure(_)));assert_unchanged(&before,&p);
        let fresh=private_dir();let reply=c.call(Action::OrdinaryTagDetachPrepare(tag_prep(&repo,&original,&b,&fresh.path().canonicalize().unwrap())));
        let Reply::OrdinaryTagDetachPrepare(pl)=reply else{panic!("fresh reviewed tag detach {reply:?}")};let q=tag_confirm(&pl);
        let reply=c.call(Action::OrdinaryTagDetachConfirm(q.clone()));let Reply::OrdinaryTagDetachConfirm(result)=reply else{panic!("actual tag detach {reply:?}")};
        assert_eq!(result.state,"completed");assert!(result.outcome_recorded&&result.confirmed_detached&&result.main_tag_index_worktree_objects_unchanged&&result.post_detach_independent_restore);assert_eq!(result.verified_detached_oid,repo.head_oid);
        let mut expected=before.clone();expected.insert(PathBuf::from(".git/HEAD"),Some(format!("{}\n",repo.head_oid).into_bytes()));assert_unchanged(&expected,&p);
        assert_eq!(fixture_git(&exe,&p,&["rev-parse","HEAD"]),format!("{}\n",repo.head_oid).as_bytes());assert_eq!(std::fs::read(&original).unwrap(),bytes);
        assert!(!p.join(".git/logs/HEAD").exists());assert!(!p.join(".git/index.lock").exists());assert!(!p.join(".git/refs/tags/release.lock").exists());
        let db=rusqlite::Connection::open_with_flags(fresh.path().join("tasks.sqlite"),rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();let completed:i64=db.query_row("SELECT COUNT(*) FROM task WHERE state='completed'",[],|r|r.get(0)).unwrap();assert_eq!(completed,1);drop(db);
        assert!(std::fs::read_dir(fresh.path().join("gitdock-task-store-v1")).unwrap().filter_map(|e|e.ok()).filter(|e|e.file_name().to_string_lossy().starts_with("backup-")).any(|e|std::fs::read(e.path()).unwrap()==sidecar.as_bytes()));
        assert!(matches!(c.call(Action::OrdinaryTagDetachConfirm(q.clone())),Reply::Failure(_)));assert_unchanged(&expected,&p);
        drop(c);let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(_)));let Reply::Repository(detached)=c.open(&p,true)else{panic!("reopen detached")};
        assert!(detached.head_ref.is_empty()&&detached.head_oid==repo.head_oid);assert!(matches!(c.call(Action::OrdinaryTagDetachConfirm(q)),Reply::Failure(_)));assert_unchanged(&expected,&p);
    }
}
#[test]
fn ordinary_tag_detach_refuses_foreign_lock_changed_tag_or_worktree_dual_format(){
    let exe=pin_exe();for (fmt,change) in [("sha1","tag"),("sha256","worktree")]{
        let root=private_dir();let p=root.path().canonicalize().unwrap();tag_fixture(&exe,&p,fmt,false);
        let ext=private_dir();let original=ext.path().canonicalize().unwrap().join("seed.gda");let(mut c,repo,b)=seed(&exe,&p,&original);
        fixture_git(&exe,&p,&["-c","core.logAllRefUpdates=false","tag","release",&repo.head_oid]);let before=snapshot(&p);
        let v=private_dir();let prep=tag_prep(&repo,&original,&b,&v.path().canonicalize().unwrap());
        std::fs::write(p.join(".git/refs/tags/release.lock"),b"foreign lock").unwrap();let lock=snapshot(&p);
        assert!(matches!(c.call(Action::OrdinaryTagDetachPrepare(prep.clone())),Reply::Failure(_)));assert_unchanged(&lock,&p);assert_eq!(std::fs::read_dir(v.path()).unwrap().count(),0);
        std::fs::remove_file(p.join(".git/refs/tags/release.lock")).unwrap();assert_unchanged(&before,&p);
        let reply=c.call(Action::OrdinaryTagDetachPrepare(prep));if !pinned(&exe){assert!(matches!(reply,Reply::Failure(_)));continue;}let Reply::OrdinaryTagDetachPrepare(pl)=reply else{panic!("plan {reply:?}")};
        if change=="tag"{fixture_git(&exe,&p,&["-c","core.logAllRefUpdates=false","update-ref","-d","refs/tags/release",&repo.head_oid]);}
        else{std::fs::write(p.join("file.txt"),b"external winner\n").unwrap();}
        let after=snapshot(&p);assert!(matches!(c.call(Action::OrdinaryTagDetachConfirm(tag_confirm(&pl))),Reply::Failure(_)));assert_unchanged(&after,&p);assert_eq!(std::fs::read(p.join(".git/HEAD")).unwrap(),b"ref: refs/heads/main\n");
    }
}
#[test]
fn ordinary_tag_detach_refuses_annotated_or_existing_logs(){
    let exe=pin_exe();for (fmt,logs) in [("sha1",false),("sha256",true)]{
        let root=private_dir();let p=root.path().canonicalize().unwrap();tag_fixture(&exe,&p,fmt,logs);
        let ext=private_dir();let original=ext.path().canonicalize().unwrap().join("seed.gda");let(mut c,repo,b)=seed(&exe,&p,&original);
        if logs{fixture_git(&exe,&p,&["tag","release",&repo.head_oid]);}
        else{fixture_git(&exe,&p,&["-c","user.name=Fixture","-c","user.email=f@example.invalid","tag","-a","release","-m","annotation",&repo.head_oid]);}
        let before=snapshot(&p);let v=private_dir();assert!(matches!(c.call(Action::OrdinaryTagDetachPrepare(tag_prep(&repo,&original,&b,&v.path().canonicalize().unwrap()))),Reply::Failure(_)));assert_unchanged(&before,&p);assert_eq!(std::fs::read_dir(v.path()).unwrap().count(),0);
    }
}
