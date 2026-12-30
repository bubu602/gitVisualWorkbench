//! GD208 actual abort performed externally within disposable fixtures only.
//! Exact snapshot equality covers every source path before/after application reads.
use super::*;
use gitdock_core::pb::{RebaseAbortCaptureQuery,RebaseAbortReceipt,RebaseAbortReviewQuery,RebaseCompletionCaptureQuery};
fn git(exe:&Path,p:&Path,args:&[&str])->std::process::Output{Command::new(exe).current_dir(p).env_clear().env("HOME",p).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_OPTIONAL_LOCKS","0").env("GIT_EDITOR","true").args(["-c","maintenance.auto=false","-c","gc.auto=0"]).args(args).output().unwrap()}
fn ok(exe:&Path,p:&Path,args:&[&str])->Vec<u8>{let out=git(exe,p,args);assert!(out.status.success(),"{args:?}: {:?}",String::from_utf8_lossy(&out.stderr));out.stdout}
fn tip(exe:&Path,p:&Path)->String{String::from_utf8(ok(exe,p,&["rev-parse","HEAD"])).unwrap().trim().into()}
fn write(p:&Path,kind:&str){for path in ["a.txt","b.txt"]{let mut lines=(1..=30).map(|i|i.to_string()).collect::<Vec<_>>();if kind!="base"{lines[2]=format!("{kind} line");}if matches!(kind,"feature"|"resolved"){for i in [9,13,18,25]{lines[i-1]=format!("feature-added-{i}");}}std::fs::write(p.join(path),format!("{}\n",lines.join("\n"))).unwrap();}}
fn fixture(exe:&Path,p:&Path,fmt:&str,autostash:bool)->(String,String){ok(exe,p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);ok(exe,p,&["config","user.name","Fixture"]);ok(exe,p,&["config","user.email","fixture@example.invalid"]);write(p,"base");ok(exe,p,&["add","."]);ok(exe,p,&["commit","-qm","base"]);ok(exe,p,&["switch","-qc","feature"]);write(p,"feature");ok(exe,p,&["commit","-qam","work"]);let old=tip(exe,p);ok(exe,p,&["switch","-q","main"]);write(p,"main");ok(exe,p,&["commit","-qam","main"]);let onto=tip(exe,p);ok(exe,p,&["update-ref","refs/remotes/origin/feature",&old]);ok(exe,p,&["switch","-q","feature"]);
    if autostash{std::fs::write(p.join("a.txt"),b"external dirty draft\n").unwrap();}
    let args=if autostash{vec!["rebase","--autostash","main"]}else{vec!["rebase","main"]};let conflict=git(exe,p,&args);assert!(!conflict.status.success());assert!(p.join(".git/rebase-merge").is_dir());if autostash{assert!(p.join(".git/rebase-merge/autostash").is_file());}
    else{std::fs::write(p.join("a.txt"),b"real paused rebase user draft\n").unwrap();std::fs::write(p.join("keep.txt"),b"untracked user file\n").unwrap();}(old,onto)}
fn client(exe:&Path,p:&Path)->(Client,gitdock_core::pb::Repository){let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:exe.to_str().unwrap().into()})),Reply::Hello(_)));let Reply::Repository(r)=c.open(p,true)else{panic!("actual active rebase open")};assert_eq!(r.sequence,"rebase");assert!(r.head_ref.is_empty());(c,r)}
fn capture(c:&mut Client,r:&gitdock_core::pb::Repository)->RebaseAbortReceipt{let v=c.call(Action::RebaseAbortCapture(RebaseAbortCaptureQuery{tree_id:r.tree_id.clone()}));let Reply::RebaseAbortCapture(v)=v else{panic!("actual risk receipt {v:?}")};assert!(v.no_autostash_verified&&v.original_tree_verified&&v.raw_worktree_observed&&!v.draft_backup_created&&!v.write_allowed);assert_eq!(v.receipt_id.len(),32);v}
fn review(r:&gitdock_core::pb::Repository,p:&RebaseAbortReceipt)->RebaseAbortReviewQuery{RebaseAbortReviewQuery{tree_id:r.tree_id.clone(),receipt_id:p.receipt_id.clone()}}
#[test]
fn rebase_abort_actual_dualformat_external_abort_exact_original_and_untracked_no_writes(){
    let exe=executable();for fmt in ["sha1","sha256"]{
        let root=tempfile::tempdir().unwrap();let p=root.path().canonicalize().unwrap();let p=&p;let(old,onto)=fixture(&exe,p,fmt,false);let (mut c,r)=client(&exe,p);let pre=snapshot(p);
        let receipt=capture(&mut c,&r);assert_eq!(receipt.original_oid,old);assert_eq!(receipt.observed_detached_oid,onto);assert_eq!(receipt.original_branch,"refs/heads/feature");assert_eq!(receipt.draft_risk_paths,vec!["a.txt","b.txt"]);assert_eq!(receipt.untracked_paths,vec!["keep.txt"]);assert_unchanged(&pre,p);
        let Reply::RebaseAbortReview(active)=c.call(Action::RebaseAbortReview(review(&r,&receipt)))else{panic!("active risk observation")};assert_eq!(active.status,"not_aborted");assert!(!active.native_abort_verified);assert_unchanged(&pre,p);
        // Replacing a read-only risk receipt is cancellation of old selection,
        // never source abort or permission. Old token must no longer work.
        let latest=capture(&mut c,&r);assert_ne!(receipt.receipt_id,latest.receipt_id);assert!(matches!(c.call(Action::RebaseAbortReview(review(&r,&receipt))),Reply::Failure(_)));assert_unchanged(&pre,p);
        ok(&exe,p,&["rebase","--abort"]);assert_eq!(tip(&exe,p),old);assert!(!p.join(".git/rebase-merge").exists());assert_eq!(std::fs::read(p.join("keep.txt")).unwrap(),b"untracked user file\n");let post=snapshot(p);
        let Reply::Repository(reopened)=c.open(p,true)else{panic!("actual aborted repository open")};assert_eq!(reopened.head_oid,old);assert_eq!(reopened.head_ref,"refs/heads/feature");
        let response=c.call(Action::RebaseAbortReview(review(&reopened,&latest)));let Reply::RebaseAbortReview(v)=response else{panic!("actual external abort receipt {response:?}")};assert_eq!(v.status,"aborted_observed");assert_eq!(v.observed_restored_oid,old);assert!(v.native_abort_verified&&v.all_refs_unchanged&&v.index_matches_original&&v.tracked_worktree_matches_original&&v.pre_untracked_retained&&v.no_autostash_verified&&!v.draft_backup_created&&!v.write_allowed);assert_eq!(v.remaining_untracked_paths,vec!["keep.txt"]);assert_eq!(String::from_utf8(ok(&exe,p,&["rev-parse","refs/remotes/origin/feature"])).unwrap().trim(),old);assert_unchanged(&post,p);
        let Reply::RebaseAbortReview(v2)=c.call(Action::RebaseAbortReview(review(&reopened,&latest)))else{panic!("repeat read-only recheck")};assert_eq!(v2.status,"aborted_observed");assert_unchanged(&post,p);
    }
}
#[test]
fn rebase_abort_refuses_autostash_stale_worktree_refs_markers_and_nonabort(){
    let exe=executable();
    for case in ["autostash","foreign_receipt","tracked_changed","untracked_changed","new_untracked","ref_changed","index_changed","residue","fake_return","completed"]{
        eprintln!("GD208 fixture case: {case}");let root=tempfile::tempdir().unwrap();let p=root.path().canonicalize().unwrap();let p=&p;let(old,onto)=fixture(&exe,p,"sha1",case=="autostash");let (mut c,r)=client(&exe,p);let pre=snapshot(p);
        if case=="autostash"{assert!(matches!(c.call(Action::RebaseAbortCapture(RebaseAbortCaptureQuery{tree_id:r.tree_id.clone()})),Reply::Failure(_)));assert_unchanged(&pre,p);continue;}
        if case=="foreign_receipt"{let Reply::RebaseCompletionCapture(other)=c.call(Action::RebaseCompletionCapture(RebaseCompletionCaptureQuery{tree_id:r.tree_id.clone()}))else{panic!("GD209-only receipt")};assert!(matches!(c.call(Action::RebaseAbortReview(RebaseAbortReviewQuery{tree_id:r.tree_id.clone(),receipt_id:other.receipt_id})),Reply::Failure(_)));assert_unchanged(&pre,p);continue;}
        let receipt=capture(&mut c,&r);assert_unchanged(&pre,p);
        if case=="completed"{write(p,"resolved");ok(&exe,p,&["add","a.txt","b.txt"]);ok(&exe,p,&["rebase","--continue"]);assert_ne!(tip(&exe,p),old);}
        else if case=="fake_return"{ok(&exe,p,&["rebase","--quit"]);ok(&exe,p,&["switch","-f","feature"]);assert_eq!(tip(&exe,p),old);}
        else{ok(&exe,p,&["rebase","--abort"]);assert_eq!(tip(&exe,p),old);
            match case{
                "tracked_changed"=>std::fs::write(p.join("a.txt"),b"after abort edit\n").unwrap(),
                "untracked_changed"=>std::fs::write(p.join("keep.txt"),b"changed\n").unwrap(),
                "new_untracked"=>std::fs::write(p.join("new.txt"),b"new\n").unwrap(),
                "ref_changed"=>{ok(&exe,p,&["update-ref","refs/remotes/origin/feature",&onto]);},
                "index_changed"=>{ok(&exe,p,&["add","keep.txt"]);},
                "residue"=>std::fs::write(p.join(".git/REBASE_HEAD"),format!("{old}\n")).unwrap(),
                _=>unreachable!()
            }
        }
        let after=snapshot(p);let v=c.call(Action::RebaseAbortReview(review(&r,&receipt)));
        if case=="completed"{let Reply::RebaseAbortReview(v)=v else{panic!("completed is not abort")};assert_eq!(v.status,"not_aborted");assert!(!v.native_abort_verified);}
        else{assert!(matches!(v,Reply::Failure(_)),"must refuse {case}: {v:?}");}assert_unchanged(&after,p);
    }
}
#[cfg(target_os="linux")]
#[test]
fn rebase_abort_draft_backup_real_dualformat_new_only_and_abort_observation(){
    use gitdock_core::pb::RebaseAbortDraftBackupQuery;
    use std::os::unix::fs::PermissionsExt;
    let exe=executable();for fmt in ["sha1","sha256"]{
        let root=tempfile::tempdir().unwrap();let p=root.path().canonicalize().unwrap();let (old,_)=fixture(&exe,&p,fmt,false);
        std::fs::write(p.join("excluded.txt"),b"not selected\n").unwrap();
        let (mut c,r)=client(&exe,&p);let receipt=capture(&mut c,&r);assert_eq!(receipt.draft_backup_challenge.len(),32);
        let make_vault=||{let v=tempfile::tempdir().unwrap();std::fs::set_permissions(v.path(),std::fs::Permissions::from_mode(0o700)).unwrap();v};
        let vault=make_vault();let dst=vault.path().canonicalize().unwrap();
        let request=|receipt:&RebaseAbortReceipt,dst:&Path|RebaseAbortDraftBackupQuery{tree_id:r.tree_id.clone(),receipt_id:receipt.receipt_id.clone(),challenge:receipt.draft_backup_challenge.clone(),vault_directory:dst.to_str().unwrap().into(),selected_untracked_paths:vec!["keep.txt".into()],explicitly_create_backup:true};
        let mut bad=request(&receipt,&dst);bad.challenge[0]^=1;assert!(matches!(c.call(Action::RebaseAbortDraftBackup(bad)),Reply::Failure(_)));assert!(std::fs::read_dir(&dst).unwrap().next().is_none());
        std::fs::write(p.join("a.txt"),b"external changed\n").unwrap();let changed=snapshot(&p);assert!(matches!(c.call(Action::RebaseAbortDraftBackup(request(&receipt,&dst))),Reply::Failure(_)));assert_unchanged(&changed,&p);assert!(std::fs::read_dir(&dst).unwrap().next().is_none());
        std::fs::write(p.join("a.txt"),b"real paused rebase user draft\n").unwrap();let pre=snapshot(&p);let receipt=capture(&mut c,&r);
        let occupied=make_vault();std::fs::write(occupied.path().join("existing"),b"do not overwrite").unwrap();assert!(matches!(c.call(Action::RebaseAbortDraftBackup(request(&receipt,&occupied.path().canonicalize().unwrap()))),Reply::Failure(_)));assert_eq!(std::fs::read(occupied.path().join("existing")).unwrap(),b"do not overwrite");assert_unchanged(&pre,&p);
        let receipt=capture(&mut c,&r);let req=request(&receipt,&dst);let reply=c.call(Action::RebaseAbortDraftBackup(req.clone()));let Reply::RebaseAbortDraftBackup(b)=reply else{panic!("actual independent backup: {reply:?}")};
        assert!(b.independently_verified&&!b.publication_uncertain&&b.source_unchanged&&!b.write_allowed);assert_eq!(b.tracked_paths,2);assert_eq!(b.selected_untracked_paths,1);assert!(b.stage_objects>=3);assert_eq!(b.backup_digest.len(),32);assert_eq!(b.receipt_digest.len(),32);
        let raw=std::fs::read(dst.join(&b.backup_relative_path)).unwrap();assert!(raw.starts_with(b"GITDOCK-REBASE-DRAFT\x01"));assert!(raw.windows(b"real paused rebase user draft\n".len()).any(|w|w==b"real paused rebase user draft\n"));assert!(raw.windows(b"untracked user file\n".len()).any(|w|w==b"untracked user file\n"));assert!(!raw.windows(b"not selected\n".len()).any(|w|w==b"not selected\n"));let index=std::fs::read(p.join(".git/index")).unwrap();assert!(raw.windows(index.len()).any(|w|w==index.as_slice()));assert!(dst.join(&b.receipt_relative_path).is_file());assert_unchanged(&pre,&p);
        assert!(matches!(c.call(Action::RebaseAbortDraftBackup(req)),Reply::Failure(_)));assert_unchanged(&pre,&p);
        ok(&exe,&p,&["rebase","--abort"]);assert_eq!(tip(&exe,&p),old);let post=snapshot(&p);let Reply::Repository(reopened)=c.open(&p,true)else{panic!("reopen")};
        let Reply::RebaseAbortReview(v)=c.call(Action::RebaseAbortReview(review(&reopened,&receipt)))else{panic!("verified independent backup and external abort")};assert!(v.native_abort_verified&&v.draft_backup_created&&!v.write_allowed);assert_eq!(v.draft_backup_digest,b.backup_digest);assert_unchanged(&post,&p);
        std::fs::write(dst.join(&b.backup_relative_path),b"external damaged archive").unwrap();let Reply::RebaseAbortReview(v)=c.call(Action::RebaseAbortReview(review(&reopened,&receipt)))else{panic!("external abort still proven independently")};assert!(v.native_abort_verified&&!v.draft_backup_created&&v.draft_backup_digest.is_empty());assert_unchanged(&post,&p);
    }
}
