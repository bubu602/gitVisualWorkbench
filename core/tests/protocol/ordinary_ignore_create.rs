//! Actual strict unborn GD218, independently retained backup and actual check-ignore.
use super::*;
use gitdock_core::pb::{OrdinaryIgnoreCreatePrepare,OrdinaryIgnoreCreateConfirm,OrdinaryIgnoreCreatePlan,EnrollmentPreflightQuery};
use sha2::{Digest,Sha256};use std::os::unix::fs::PermissionsExt;
fn private()->tempfile::TempDir{tempfile::Builder::new().permissions(std::fs::Permissions::from_mode(0o700)).tempdir().unwrap()}
fn executable_pin()->PathBuf{let fallback=executable();let system=PathBuf::from("/usr/bin/git");let pin=option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("");for p in [&system,&fallback]{if std::fs::read(p).ok().is_some_and(|v|format!("{:x}",Sha256::digest(v))==pin){return p.canonicalize().unwrap();}}fallback}
fn pinned(exe:&Path)->bool{option_env!("GITDOCK_OWNED_GIT_SHA256")==Some(format!("{:x}",Sha256::digest(std::fs::read(exe).unwrap())).as_str())}
fn git(exe:&Path,p:&Path,args:&[&str])->std::process::Output{Command::new(exe).current_dir(p).env_clear().env("HOME",p).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_OPTIONAL_LOCKS","0").args(["-c","maintenance.auto=false","-c","gc.auto=0"]).args(args).output().unwrap()}
fn ok(exe:&Path,p:&Path,args:&[&str]){let out=git(exe,p,args);assert!(out.status.success(),"{args:?}: {:?}",String::from_utf8_lossy(&out.stderr));}
fn fixture(exe:&Path,p:&Path,fmt:&str){ok(exe,p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);std::fs::write(p.join("local.properties"),b"tracked\n").unwrap();std::fs::write(p.join("README.md"),b"untracked\n").unwrap();ok(exe,p,&["add","local.properties"]);}
fn open(exe:&Path,p:&Path)->(Client,gitdock_core::pb::Repository){let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(_)));let Reply::Repository(r)=c.open(p,true)else{panic!("real unborn open")};assert!(r.head_oid.is_empty());assert_eq!(r.head_ref,"refs/heads/main");(c,r)}
fn prepare(r:&gitdock_core::pb::Repository,path:&str,v:&Path)->OrdinaryIgnoreCreatePrepare{OrdinaryIgnoreCreatePrepare{tree_id:r.tree_id.clone(),literal_path:path.into(),vault_path:v.to_str().unwrap().into(),explicitly_approve_vault:true,missing_shared_only:true}}
fn confirm(p:&OrdinaryIgnoreCreatePlan)->OrdinaryIgnoreCreateConfirm{OrdinaryIgnoreCreateConfirm{tree_id:p.query.as_ref().unwrap().tree_id.clone(),plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),explicitly_confirmed:true,missing_shared_only:true}}
#[test]
fn ordinary_ignore_create_actual_unborn_both_formats_tracked_and_untracked(){
    let exe=executable_pin();
    for(fmt,selected,tracked)in[("sha1","local.properties",true),("sha256","README.md",false)]{
        let root=private();let p=root.path().canonicalize().unwrap();let p=&p;fixture(&exe,p,fmt);let (mut c,r)=open(&exe,p);let before=snapshot(p);let v=private();let q=prepare(&r,selected,&v.path().canonicalize().unwrap());
        let actual=c.call(Action::OrdinaryIgnoreCreatePrepare(q));if !pinned(&exe){assert!(matches!(actual,Reply::Failure(_)));assert_unchanged(&before,p);continue;}
        let Reply::OrdinaryIgnoreCreatePrepare(plan)=actual else{panic!("real backup {actual:?}")};assert!(plan.independent_absence_restore&&plan.private_match_verified&&plan.index_unchanged);assert_eq!(plan.selected_tracked,tracked);assert_eq!(plan.exact_rule,format!("/{selected}\n"));assert_eq!(plan.backup_digest.len(),32);assert_unchanged(&before,p);
        let confirmed=confirm(&plan);let Reply::OrdinaryIgnoreCreateConfirm(out)=c.call(Action::OrdinaryIgnoreCreateConfirm(confirmed.clone()))else{panic!("actual atomic publish")};assert_eq!(out.status,"completed");assert!(out.confirmed_created&&out.only_shared_rule_added&&out.real_match_verified&&out.backup_retained);assert_eq!(out.selected_tracked,tracked);assert_eq!(out.result_digest.len(),32);
        let mut expected=before.clone();expected.insert(PathBuf::from(".gitignore"),Some(format!("/{selected}\n").into_bytes()));assert_unchanged(&expected,p);assert_eq!(git(&exe,p,&["check-ignore","--no-index","-q","--",selected]).status.code(),Some(0));assert_eq!(git(&exe,p,&["check-ignore","-q","--",selected]).status.code(),Some(if tracked{1}else{0}));assert!(git(&exe,p,&["ls-files","--",".gitignore"]).stdout.is_empty());
        assert!(matches!(c.call(Action::OrdinaryIgnoreCreateConfirm(confirmed)),Reply::Failure(_)));assert_unchanged(&expected,p);
        let store=v.path().join("gitdock-task-store-v1");let files=std::fs::read_dir(store).unwrap().map(|e|e.unwrap().path()).collect::<Vec<_>>();let backup=files.iter().find(|p|p.file_name().unwrap().to_string_lossy().starts_with("backup-")).unwrap();assert_eq!(Sha256::digest(std::fs::read(backup).unwrap()).to_vec(),plan.backup_digest);assert!(files.iter().filter(|p|p.file_name().unwrap().to_string_lossy().starts_with("receipt-")).count()>=3);
    }
}
#[test]
fn ordinary_ignore_create_refuses_existing_alias_stale_index_and_cancel(){
    let exe=executable_pin();for change in ["exists","alias","stale","cancel","foreign_lock"]{let root=private();let p=root.path().canonicalize().unwrap();let p=&p;fixture(&exe,p,"sha1");let (mut c,r)=open(&exe,p);let vault=private();let q=prepare(&r,"local.properties",&vault.path().canonicalize().unwrap());
        if change=="exists"||change=="alias"{std::fs::write(p.join(if change=="exists"{".gitignore"}else{".GITIGNORE"}),b"retain\n").unwrap();let before=snapshot(p);assert!(matches!(c.call(Action::OrdinaryIgnoreCreatePrepare(q)),Reply::Failure(_)));assert_unchanged(&before,p);continue;}
        let before=snapshot(p);let actual=c.call(Action::OrdinaryIgnoreCreatePrepare(q));if !pinned(&exe){assert!(matches!(actual,Reply::Failure(_)));continue;}let Reply::OrdinaryIgnoreCreatePrepare(plan)=actual else{panic!("backup {actual:?}")};
        if change=="stale"{ok(&exe,p,&["add","README.md"]);}else if change=="foreign_lock"{std::fs::write(p.join(".git/index.lock"),b"foreign").unwrap();}else{assert!(matches!(c.call(Action::EnrollmentPreflight(EnrollmentPreflightQuery{tree_id:r.tree_id.clone()})),Reply::EnrollmentPreflight(_)));assert_unchanged(&before,p);}
        let frozen=snapshot(p);assert!(matches!(c.call(Action::OrdinaryIgnoreCreateConfirm(confirm(&plan))),Reply::Failure(_)));assert_unchanged(&frozen,p);assert!(!p.join(".gitignore").exists());assert!(vault.path().join("gitdock-task-store-v1").is_dir());
    }
}
