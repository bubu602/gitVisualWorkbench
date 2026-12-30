// FLOW03 bounded composition: real product selected loopback auth observation,
// local create-only branch transaction and read-only publish direction.
// The native policy rejection and fixture config/switch acts below are explicitly
// independent generated fixture setup/actor, not a product auth/push/config route.
use super::*;
use gitdock_core::pb::{self,SelectedAuthPrepare,SelectedAuthRun,SelectedAuthDirection,RemoteReviewQuery,RemoteReview,
    OrdinaryBranchPrepare,OrdinaryBranchPlan,OrdinaryBranchConfirm,ResetRehearsalQuery,DurableBackupExportQuery,DurableBackupExportResult};
use sha2::{Digest,Sha256};
use std::os::unix::fs::{MetadataExt,PermissionsExt};

fn private_dir()->TempDir{tempfile::Builder::new().permissions(std::fs::Permissions::from_mode(0o700)).tempdir().unwrap()}
fn native(exe:&Path,dir:&Path,args:&[&str])->std::process::Output{
    Command::new(exe).current_dir(dir).env_clear().env("HOME",dir)
        .env("PATH",format!("{}:/usr/bin:/bin",exe.parent().unwrap().display()))
        .env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_OPTIONAL_LOCKS","0")
        .env("GIT_ALLOW_PROTOCOL","file").env("GIT_TERMINAL_PROMPT","0").env("LC_ALL","C")
        .args(["-c","maintenance.auto=false","-c","gc.auto=0"]).args(args).output().unwrap()
}
fn git_fixed(exe:&Path,dir:&Path,args:&[&str])->Vec<u8>{
    let r=native(exe,dir,args);assert!(r.status.success(),"native fixture {args:?}: {}",String::from_utf8_lossy(&r.stderr));r.stdout
}
fn id(exe:&Path,dir:&Path,expr:&str)->String{String::from_utf8(git_fixed(exe,dir,&["rev-parse","--verify",expr])).unwrap().trim().into()}
fn config(exe:&Path,dir:&Path,key:&str,value:&str){git_fixed(exe,dir,&["config","--local",key,value]);}
fn auth(c:&mut Client,repo:&pb::Repository)->pb::SelectedAuthPlan{
    let reply=c.call(Action::SelectedAuthPrepare(SelectedAuthPrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),direction:SelectedAuthDirection::Push as i32}));
    let Reply::SelectedAuthPlan(p)=reply else{panic!("actual selected auth preflight: {reply:?}")};
    assert_eq!(p.local_head_oid,repo.head_oid);assert_eq!(p.remote_name,"origin");assert!(p.local_diagnostic_eligible&&p.production_auth_unknown);
    assert_eq!(p.receipt_id.len(),32);assert_eq!(p.selected_url_count,1);assert_eq!(p.direction,SelectedAuthDirection::Push as i32);
    for secret in ["flow03-invalid.example.invalid","fixture-password","fixture-auth-forbidden"]{assert!(!p.encode_to_vec().windows(secret.len()).any(|w|w==secret.as_bytes()));}
    p
}
fn auth_run(p:&pb::SelectedAuthPlan,yes:bool)->SelectedAuthRun{SelectedAuthRun{tree_id:p.tree_id.clone(),remote_name:p.remote_name.clone(),direction:p.direction,receipt_id:p.receipt_id.clone(),explicitly_confirm_local:yes}}
fn actual_401(c:&mut Client,p:&pb::SelectedAuthPlan){
    let q=auth_run(p,true);let reply=c.call(Action::SelectedAuthRun(q.clone()));
    let Reply::SelectedAuthObservation(v)=reply else{panic!("actual controlled local authentication refusal: {reply:?}")};
    assert_eq!(v.receipt_id,p.receipt_id);assert_eq!(v.local_head_oid,p.local_head_oid);assert_eq!((v.http_status,v.requests),(401,1));
    assert_ne!(v.exit_code,0);assert!(v.loopback_only&&v.production_auth_unknown&&v.receipt_consumed&&v.source_identity_config_head_verified);
    assert!(!v.credentials_sent&&!v.automatic_retry&&!v.remote_write_performed);
    for secret in ["flow03-invalid.example.invalid","fixture-password","fixture-auth-forbidden"]{assert!(!v.encode_to_vec().windows(secret.len()).any(|w|w==secret.as_bytes()));}
    assert!(matches!(c.call(Action::SelectedAuthRun(q)),Reply::Failure(_)));
}
fn direction(c:&mut Client,repo:&pb::Repository,base:&str)->RemoteReview{
    let reply=c.call(Action::RemoteReview(RemoteReviewQuery{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),previously_observed_oid:base.into()}));
    let Reply::RemoteReview(v)=reply else{panic!("actual local publish direction review: {reply:?}")};
    assert!(v.refs_known&&v.graph_known&&v.conventional_fetch_mapping&&!v.snapshot_changed);
    assert_eq!(v.head_oid,repo.head_oid);assert_eq!(v.observed_upstream_oid,base);assert_eq!(v.upstream_ref,"refs/remotes/origin/main");
    assert_eq!((v.ahead,v.behind),(1,0));assert_eq!(v.merge_base_oid,base);v
}
fn gda(c:&mut Client,repo:&pb::Repository,folder:&TempDir)->(PathBuf,DurableBackupExportResult){
    let file=folder.path().canonicalize().unwrap().join("flow03.gda");
    let q=ResetRehearsalQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),target_oid:repo.head_oid.clone(),..Default::default()};
    let reply=c.call(Action::ResetRehearsal(q));let Reply::ResetRehearsal(plan)=reply else{panic!("actual GDA backup plan: {reply:?}")};
    let reply=c.call(Action::DurableBackupExport(DurableBackupExportQuery{tree_id:repo.tree_id.clone(),head_oid:repo.head_oid.clone(),
        target_oid:repo.head_oid.clone(),expected_lease:plan.lease,destination_path:file.to_str().unwrap().into(),explicitly_selected:true}));
    let Reply::DurableBackupExport(b)=reply else{panic!("actual durable GDA export: {reply:?}")};
    assert!(b.raw_index_verified&&b.logical_restore_verified&&b.source_match_at_readback);(file,b)
}
fn prepare(repo:&pb::Repository,path:&Path,backup:&DurableBackupExportResult,vault:&TempDir)->OrdinaryBranchPrepare{
    OrdinaryBranchPrepare{tree_id:repo.tree_id.clone(),name:"feature-review".into(),target_oid:repo.head_oid.clone(),backup_path:path.to_str().unwrap().into(),
        manifest_digest:backup.manifest_digest.clone(),archive_sha256:backup.archive_sha256.clone(),vault_path:vault.path().canonicalize().unwrap().to_str().unwrap().into(),
        explicit_backup_and_vault:true,create_only:true}
}
fn confirm(p:&OrdinaryBranchPlan,yes:bool)->OrdinaryBranchConfirm{
    let q=p.query.as_ref().unwrap();OrdinaryBranchConfirm{tree_id:q.tree_id.clone(),name:q.name.clone(),target_oid:q.target_oid.clone(),
        plan_id:p.plan_id.clone(),receipt_digest:p.receipt_digest.clone(),challenge:p.challenge.clone(),explicitly_confirmed:yes}
}
fn remote_fixture_config(exe:&Path,p:&Path,base:&str,branch:&str){
    // Fixture actor installs only synthetic reserved-name metadata; no product
    // config save and no attempt to contact this URL. Local observed main is
    // the independently verified controlled receiver base.
    config(exe,p,"remote.origin.url","https://fixture-user:fixture-password@flow03-invalid.example.invalid/repository");
    config(exe,p,"remote.origin.fetch","+refs/heads/*:refs/remotes/origin/*");
    config(exe,p,&format!("branch.{branch}.remote"),"origin");
    config(exe,p,&format!("branch.{branch}.merge"),"refs/heads/main");
    git_fixed(exe,p,&["-c","core.logAllRefUpdates=false","update-ref","--no-deref","refs/remotes/origin/main",base]);
}
#[test]
fn flow03_actual_loopback_refusal_external_protected_receiver_and_explicit_local_feature_dualformat(){
    let exe=executable();let pinned=option_env!("GITDOCK_OWNED_GIT_SHA256")==Some(format!("{:x}",Sha256::digest(std::fs::read(&exe).unwrap())).as_str());
    if !pinned{assert!(std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_none());}
    for fmt in ["sha1","sha256"]{
        let root=private_dir();let p=root.path().canonicalize().unwrap();let p=p.as_path();
        git_fixed(&exe,p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
        std::fs::write(p.join("file.txt"),b"base\n").unwrap();git_fixed(&exe,p,&["add","file.txt"]);
        let commit=|msg:&str|git_fixed(&exe,p,&["-c","core.logAllRefUpdates=false","-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit","-qm",msg]);
        commit("remote base");let base=id(&exe,p,"HEAD");
        let receiver_dir=private_dir();let receiver=receiver_dir.path().canonicalize().unwrap().join("receiver");
        git_fixed(&exe,receiver_dir.path(),&["clone","-q","--template=","--no-hardlinks","--single-branch","-b","main",p.to_str().unwrap(),receiver.to_str().unwrap()]);
        config(&exe,&receiver,"receive.denyCurrentBranch","refuse");
        assert_eq!(id(&exe,&receiver,"refs/heads/main"),base);
        std::fs::write(p.join("file.txt"),b"new local tip\n").unwrap();git_fixed(&exe,p,&["add","file.txt"]);commit("local retained commit");
        let tip=id(&exe,p,"HEAD");let config_bytes=std::fs::read(p.join(".git/config")).unwrap();
        let md=std::fs::metadata(p).unwrap();let identity=(md.dev(),md.ino());
        let mut c=Client::new();c.hello();let Reply::Repository(initial)=c.open(p,true)else{panic!("open source")};assert_eq!(initial.head_oid,tip);
        let initial_snapshot=snapshot(p);let old_backup=private_dir();let (old_file,old_proof)=gda(&mut c,&initial,&old_backup);assert_unchanged(&initial_snapshot,p);
        remote_fixture_config(&exe,p,&base,"main");
        config(&exe,p,"credential.helper","!echo forbidden > fixture-auth-forbidden");
        let Reply::Repository(repo)=c.open(p,true)else{panic!("open selected synthetic remote")};assert_eq!(repo.head_oid,tip);
        let before_auth=snapshot(p);let receiver_before_auth=snapshot(&receiver);
        let old_preview=direction(&mut c,&repo,&base);assert!(old_preview.local_branch_dependencies.contains(&"refs/heads/main".into()));
        let canceled=auth(&mut c,&repo);assert!(matches!(c.call(Action::SelectedAuthRun(auth_run(&canceled,false))),Reply::Failure(_)));
        assert!(matches!(c.call(Action::SelectedAuthRun(auth_run(&canceled,true))),Reply::Failure(_)));assert_unchanged(&before_auth,p);
        let failed=auth(&mut c,&repo);assert_ne!(failed.receipt_id,canceled.receipt_id);actual_401(&mut c,&failed);
        // Renewing authorization in this limited product is another local
        // refusal diagnostic, NOT proof of successful external sign-in.
        let renewed=auth(&mut c,&repo);assert_ne!(renewed.receipt_id,failed.receipt_id);actual_401(&mut c,&renewed);
        assert_unchanged(&before_auth,p);assert_unchanged(&receiver_before_auth,&receiver);assert!(!p.join("fixture-auth-forbidden").exists());
        // Independent external fixture actor only: explicit, non-force,
        // fast-forward attempt to the same generated checked-out receiver
        // main. Real native receiver policy refuses it (not non-FF).
        assert!(native(&exe,p,&["merge-base","--is-ancestor",&base,&tip]).status.success());
        let old_index=std::fs::read(receiver.join(".git/index")).unwrap();let old_work=std::fs::read(receiver.join("file.txt")).unwrap();
        let rejected=native(&exe,p,&["push","--porcelain","--no-verify","--",receiver.to_str().unwrap(),&format!("{tip}:refs/heads/main")]);
        assert!(!rejected.status.success()&&String::from_utf8_lossy(&rejected.stdout).contains("[remote rejected]")&&String::from_utf8_lossy(&rejected.stdout).contains("branch is currently checked out"));
        assert_eq!(id(&exe,&receiver,"refs/heads/main"),base);assert_eq!(std::fs::read(receiver.join(".git/index")).unwrap(),old_index);assert_eq!(std::fs::read(receiver.join("file.txt")).unwrap(),old_work);
        assert!(!receiver.join(".git/refs/heads/feature-review").exists());assert_unchanged(&before_auth,p);
        let receiver_after_policy=snapshot(&receiver);
        // The existing strict ordinary branch writer does not accept remote
        // config or additional ref profiles. Prove this real refusal instead
        // of broadening the gate for the flow.
        let denied_vault=private_dir();
        assert!(matches!(c.call(Action::OrdinaryBranchPrepare(prepare(&repo,&old_file,&old_proof,&denied_vault))),Reply::Failure(f)if f.code==pb::ErrorCode::Unsupported as i32));
        assert_eq!(std::fs::read_dir(denied_vault.path()).unwrap().count(),0);assert_unchanged(&before_auth,p);
        // Explicit EXTERNAL fixture-only restoration of the original minimal
        // source configuration and local tracking ref removal. Same physical
        // repo and original local tip, not a product config save or checkout.
        git_fixed(&exe,p,&["-c","core.logAllRefUpdates=false","update-ref","--no-deref","-d","refs/remotes/origin/main",&base]);
        std::fs::write(p.join(".git/config"),config_bytes).unwrap();
        let md=std::fs::metadata(p).unwrap();assert_eq!((md.dev(),md.ino()),identity);
        let Reply::Repository(repo)=c.open(p,true)else{panic!("reopen minimal fixture profile")};assert_eq!(repo.head_oid,tip);
        let before_branch=snapshot(p);let backup_dir=private_dir();let (file,proof)=gda(&mut c,&repo,&backup_dir);assert_unchanged(&before_branch,p);
        let first_vault=private_dir();let req=prepare(&repo,&file,&proof,&first_vault);
        let result=c.call(Action::OrdinaryBranchPrepare(req.clone()));
        if !pinned{
            // Existing unpinned installation gate: no actual writer authority.
            // Pin-required targeted native regression must execute positive lane.
            assert!(matches!(result,Reply::Failure(_)));assert_unchanged(&before_branch,p);assert_unchanged(&receiver_after_policy,&receiver);continue;
        }
        let Reply::OrdinaryBranchPrepare(plan)=result else{panic!("local alternative branch review: {result:?}")};
        assert!(plan.independent_restore_verified&&plan.source_match_verified);
        let no=confirm(&plan,false);assert!(matches!(c.call(Action::OrdinaryBranchConfirm(no)),Reply::Failure(_)));
        assert!(matches!(c.call(Action::OrdinaryBranchConfirm(confirm(&plan,true))),Reply::Failure(_)));assert_unchanged(&before_branch,p);
        let fresh_vault=private_dir();let reply=c.call(Action::OrdinaryBranchPrepare(prepare(&repo,&file,&proof,&fresh_vault)));
        let Reply::OrdinaryBranchPrepare(plan)=reply else{panic!("fresh alternative confirmation: {reply:?}")};
        let yes=confirm(&plan,true);let reply=c.call(Action::OrdinaryBranchConfirm(yes.clone()));
        let Reply::OrdinaryBranchConfirm(status)=reply else{panic!("actual local alternative: {reply:?}")};
        assert!(status.confirmed_created&&status.index_head_worktree_unchanged);assert_eq!(status.state,"completed");assert_eq!(status.verified_ref,"refs/heads/feature-review");assert_eq!(status.verified_oid,tip);
        let mut after=snapshot(p);assert_eq!(after.remove(Path::new(".git/refs/heads/feature-review")),Some(Some(format!("{tip}\n").into_bytes())));assert_eq!(before_branch,after);
        let after=snapshot(p);assert!(matches!(c.call(Action::OrdinaryBranchConfirm(yes)),Reply::Failure(_)));assert_unchanged(&after,p);assert_unchanged(&receiver_after_policy,&receiver);
        // Independent fixture actor switches only the generated local source
        // to the product-created branch and reinstalls synthetic direction
        // metadata. No real remote branch is created. Actual next GD003
        // product review observes fresh LOCAL direction, still read-only.
        git_fixed(&exe,p,&["-c","core.logAllRefUpdates=false","switch","-q","feature-review"]);
        remote_fixture_config(&exe,p,&base,"feature-review");
        let Reply::Repository(feature)=c.open(p,true)else{panic!("open external fixture selected branch")};
        assert_eq!(feature.head_ref,"refs/heads/feature-review");assert_eq!(feature.head_oid,tip);
        let final_before=snapshot(p);let review=direction(&mut c,&feature,&base);
        assert!(review.local_branch_dependencies.contains(&"refs/heads/feature-review".into()));assert!(!review.local_branch_dependencies.contains(&"refs/heads/main".into()));
        assert_eq!(review.tips.len(),1);assert_eq!(review.tips[0].oid,base);
        let new_direction=auth(&mut c,&feature);assert_ne!(new_direction.receipt_id,renewed.receipt_id);
        assert!(matches!(c.call(Action::SelectedAuthRun(auth_run(&renewed,true))),Reply::Failure(_))); // old receipt cannot authorize new direction
        assert!(matches!(c.call(Action::SelectedAuthRun(auth_run(&new_direction,true))),Reply::Failure(_))); // mismatched attempt consumes current one
        assert_unchanged(&final_before,p);assert_unchanged(&receiver_after_policy,&receiver);
        assert_eq!(id(&exe,&receiver,"refs/heads/main"),base);assert!(!receiver.join(".git/refs/heads/feature-review").exists());
        assert_eq!(id(&exe,p,"refs/heads/feature-review"),tip);assert_eq!(id(&exe,p,"refs/heads/main"),tip);c.close_cleanly();
    }
}
