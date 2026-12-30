//! Coherent FLOW05 same real disposable repository, not app continue.
//! External fixture actor writes selected resolved bytes and runs actual
//! multi-step Git continue only after product staged inventory proves scope.
#![cfg(target_os="linux")]
use super::*;
use gitdock_core::pb::{RecoveryLiveQuery,RecoveryLive,RebaseCompletionCaptureQuery,RebaseCompletionReviewQuery,TextConflictQuery,TextConflictChoice as T,BinaryConflictQuery,BinaryConflictChoice as B,
 OrdinaryManualConflictReviewQuery,OrdinaryManualConflictConfirmQuery,OrdinaryConflictIndexReviewQuery,OrdinaryConflictIndexBackupQuery,OrdinaryConflictIndexConfirmQuery,OrdinaryConflictIndexPhase as P,RebaseStagedContinueQuery};
use sha2::{Digest,Sha256};use std::os::unix::fs::PermissionsExt;
const DRAFT:&[u8]=b"batch: 800\nother: keep\n";
const REPLAY:&[u8]=b"replay\0whole\0workbook";
fn command(p:&Path,args:&[&str])->std::process::Output{
    let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
    cmd.current_dir(p).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_OPTIONAL_LOCKS","0").env("GIT_EDITOR","true")
       .args(["-c","maintenance.auto=false","-c","gc.auto=0","-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false"]).args(args).output().unwrap()
}
fn ok(p:&Path,args:&[&str])->Vec<u8>{let v=command(p,args);assert!(v.status.success(),"{args:?}: {:?}",String::from_utf8_lossy(&v.stderr));v.stdout}
fn oid(p:&Path,what:&str)->String{String::from_utf8(ok(p,&["rev-parse",what])).unwrap().trim().to_owned()}
fn vault()->TempDir{let v=TempDir::new().unwrap();std::fs::set_permissions(v.path(),std::fs::Permissions::from_mode(0o700)).unwrap();v}
fn live(c:&mut Client,tree:&str,n:u32)->RecoveryLive{
    let r=c.call(Action::RecoveryLive(RecoveryLiveQuery{tree_id:tree.into()}));let Reply::RecoveryLive(v)=r else{panic!("actual recovery {r:?}")};
    assert!(v.active&&v.progress_known&&v.current_known);assert_eq!((v.step,v.total,v.conflicts.len()),(2,4,n as usize));v
}
fn staged(v:&RecoveryLive,head:&str)->RebaseStagedContinueQuery{
    RebaseStagedContinueQuery{tree_id:v.tree_id.clone(),index_snapshot_id:v.index_snapshot_id.clone(),expected_head_oid:head.into(),expected_current_oid:v.current_oid.clone(),expected_original_oid:v.original_oid.clone(),expected_onto_oid:v.onto_oid.clone(),expected_step:v.step,expected_total:v.total,explicitly_review_staged:true}
}
#[test]
fn flow05_actual_four_step_numeric_batch_binary_auto_and_external_continue_both_formats(){
    if option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("").is_empty(){assert!(std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_none());return;}
    for fmt in ["sha1","sha256"]{
        let d=TempDir::new().unwrap();let p=d.path();ok(p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
        for(k,v)in[("core.autocrlf","false"),("core.ignorecase","false"),("core.filemode","true")]{ok(p,&["config",k,v]);}
        let write=|path:&str,data:&[u8]|std::fs::write(p.join(path),data).unwrap();
        write("application.yml",b"batch: 200\nother: keep\n");write("report.bin",b"base\0binary");write("automatic.txt",b"base automatic\n");
        for n in ["step1.txt","step3.txt","step4.txt"]{write(n,b"base\n");}ok(p,&["add","."]);ok(p,&["commit","-qm","base"]);let base=oid(p,"HEAD");ok(p,&["branch","replay"]);
        write("application.yml",b"batch: 500\nother: keep\n");write("report.bin",b"target\0whole\0workbook");ok(p,&["commit","-qam","onto"]);let onto=oid(p,"HEAD");
        ok(p,&["switch","replay"]);write("step1.txt",b"step one\n");ok(p,&["commit","-qam","step one"]);
        write("application.yml",b"batch: 1000\nother: keep\n");write("report.bin",REPLAY);write("automatic.txt",b"automatic replay change retained\n");ok(p,&["commit","-qam","step two batch workbook automatic"]);let stopped=oid(p,"HEAD");
        write("step3.txt",b"step three\n");ok(p,&["commit","-qam","step three"]);write("step4.txt",b"step four\n");ok(p,&["commit","-qam","step four"]);let original=oid(p,"HEAD");
        ok(p,&["update-ref","refs/remotes/origin/replay",&original]);assert!(!command(p,&["-c","merge.conflictStyle=diff3","rebase","--merge","main"]).status.success());
        let head=oid(p,"HEAD");assert_ne!(head,onto);assert_eq!(oid(p,"REBASE_HEAD"),stopped);let frozen=snapshot(p);
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("initial paused open")};assert_eq!(r.head_oid,head);live(&mut c,&r.tree_id,2);assert_unchanged(&frozen,p);c.close_cleanly();
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("actual reopen paused")};let l=live(&mut c,&r.tree_id,2);assert_eq!(l.current_oid,stopped);assert_eq!(l.original_oid,original);assert_eq!(l.onto_oid,onto);assert_unchanged(&frozen,p);
        let Reply::RebaseCompletionCapture(completion)=c.call(Action::RebaseCompletionCapture(RebaseCompletionCaptureQuery{tree_id:r.tree_id.clone()}))else{panic!("actual completion capture")};assert_eq!(completion.old_base_oid,base);assert!(!completion.write_allowed);assert_unchanged(&frozen,p);
        let old_staged=staged(&l,&head);assert!(matches!(c.call(Action::RebaseStagedContinue(old_staged.clone())),Reply::Failure(_)));assert_unchanged(&frozen,p);
        let text=TextConflictQuery{tree_id:r.tree_id.clone(),snapshot_id:l.index_snapshot_id.clone(),path_key:b"application.yml".to_vec(),choice:T::TextConflictObserve as i32,explicitly_read_selected:true,expected_binding:vec![],draft:vec![]};
        let Reply::TextConflict(observed)=c.call(Action::TextConflict(text.clone()))else{panic!("actual batch text")};
        assert_eq!(observed.text_sides[0].lines[0].text,"batch: 200");assert_eq!(observed.text_sides[1].lines[0].text,"batch: 500");assert_eq!(observed.text_sides[2].lines[0].text,"batch: 1000");
        let draft_q=TextConflictQuery{choice:T::TextConflictManual as i32,expected_binding:observed.binding.clone(),draft:DRAFT.to_vec(),..text.clone()};
        let Reply::TextConflict(v)=c.call(Action::TextConflict(draft_q.clone()))else{panic!("batch800 private proof")};let proof=v.proof.unwrap();assert!(proof.candidate_verified&&proof.other_paths_unchanged&&!proof.execution_allowed);assert_eq!(proof.candidate_sha256,Sha256::digest(DRAFT).to_vec());assert_unchanged(&frozen,p);
        // External edit invalidates prior binding, even if marker structure
        // remains valid. Restore fixture markers; independently re-review.
        let markers=std::fs::read(p.join("application.yml")).unwrap();let mut edited=markers.clone();edited.extend(b"# external edit\n");write("application.yml",&edited);let external=snapshot(p);
        assert!(matches!(c.call(Action::TextConflict(draft_q)),Reply::Failure(_)));assert_unchanged(&external,p);write("application.yml",&markers);
        let Reply::TextConflict(fresh)=c.call(Action::TextConflict(text.clone()))else{panic!("fresh markers")};
        let Reply::TextConflict(v)=c.call(Action::TextConflict(TextConflictQuery{choice:T::TextConflictManual as i32,expected_binding:fresh.binding,draft:DRAFT.to_vec(),..text}))else{panic!("fresh 800 candidate")};let proof=v.proof.unwrap();let oid800=proof.candidate_oid.clone();
        // Only fixture actor writes the selected exact working bytes; app
        // publishes only explicit new immutable blob and selected index.
        write("application.yml",DRAFT);let before=snapshot(p);
        let q=OrdinaryManualConflictReviewQuery{tree_id:r.tree_id.clone(),snapshot_id:l.index_snapshot_id,path_key:b"application.yml".to_vec(),expected_stage_oids:proof.sides.iter().map(|s|s.oid.clone()).collect(),draft_utf8_lf:DRAFT.to_vec(),explicitly_read_selected:true};
        let Reply::OrdinaryManualConflictReview(v)=c.call(Action::OrdinaryManualConflictReview(q))else{panic!("actual batch800 review")};assert_eq!(v.candidate_oid,oid800);assert!(v.live_exact&&v.new_blob_required);assert_eq!((v.conflicts_before,v.conflicts_after),(2,1));
        let vd=vault();let Reply::OrdinaryManualConflictBackup(b)=c.call(Action::OrdinaryManualConflictBackup(OrdinaryConflictIndexBackupQuery{tree_id:r.tree_id.clone(),plan_id:v.plan_id,vault_directory:vd.path().canonicalize().unwrap().to_str().unwrap().into(),explicitly_create_backup:true}))else{panic!("durable batch backup")};assert!(b.independently_verified);assert_unchanged(&before,p);
        let Reply::OrdinaryManualConflictConfirm(v)=c.call(Action::OrdinaryManualConflictConfirm(OrdinaryManualConflictConfirmQuery{tree_id:r.tree_id.clone(),plan_id:b.plan_id,receipt_digest:b.receipt_digest,challenge:b.challenge,explicitly_confirmed:true,explicitly_recheck_selected:true,explicitly_publish_new_blob:true}))else{panic!("actual batch800 index")};
        let st=v.index_status.unwrap();assert_eq!(st.phase,P::OrdinaryConflictIndexCompleted as i32);assert!(v.new_blob_verified&&st.readback_verified&&st.working_file_retained&&st.durable_backup_verified);assert_eq!(st.conflicts_after,1);
        let mut after=snapshot(p);let object=PathBuf::from(format!(".git/objects/{}/{}",&oid800[..2],&oid800[2..]));assert!(after.remove(&object).is_some());if !before.contains_key(object.parent().unwrap()){assert_eq!(after.remove(object.parent().unwrap()),Some(None));}
        let mut before=before;before.remove(Path::new(".git/index"));after.remove(Path::new(".git/index"));assert_eq!(before,after);assert_eq!(ok(p,&["show",":application.yml"]),DRAFT);
        let l=live(&mut c,&r.tree_id,1);let q=BinaryConflictQuery{tree_id:r.tree_id.clone(),snapshot_id:l.index_snapshot_id.clone(),path_key:b"report.bin".to_vec(),choice:B::BinaryConflictObserve as i32,explicit_review:true,expected_binding:vec![]};
        let before=snapshot(p);let Reply::BinaryConflict(b)=c.call(Action::BinaryConflict(q.clone()))else{panic!("binary actual stage catalog")};
        assert_eq!(b.sides[2].sha256,Sha256::digest(REPLAY).to_vec());
        let Reply::BinaryConflict(b)=c.call(Action::BinaryConflict(BinaryConflictQuery{choice:B::BinaryConflictStage3 as i32,expected_binding:b.binding,..q}))else{panic!("private whole replay side")};assert!(b.candidate_verified&&b.other_paths_unchanged);assert_eq!((b.before_conflicts,b.after_conflicts),(1,0));assert_unchanged(&before,p);
        let expected=b.candidate_oid;write("report.bin",REPLAY);let before=snapshot(p);
        let Reply::OrdinaryConflictIndexReview(v)=c.call(Action::OrdinaryConflictIndexReview(OrdinaryConflictIndexReviewQuery{tree_id:r.tree_id.clone(),snapshot_id:l.index_snapshot_id,path_key:b"report.bin".to_vec(),selected_stage:3,expected_oid:expected,explicitly_read_selected:true}))else{panic!("actual binary whole index review")};assert!(v.live_exact&&v.candidate_verified);
        let vb=vault();let Reply::OrdinaryConflictIndexBackup(b)=c.call(Action::OrdinaryConflictIndexBackup(OrdinaryConflictIndexBackupQuery{tree_id:r.tree_id.clone(),plan_id:v.plan_id,vault_directory:vb.path().canonicalize().unwrap().to_str().unwrap().into(),explicitly_create_backup:true}))else{panic!("durable binary backup")};assert!(b.independently_verified);assert_unchanged(&before,p);
        let Reply::OrdinaryConflictIndexConfirm(v)=c.call(Action::OrdinaryConflictIndexConfirm(OrdinaryConflictIndexConfirmQuery{tree_id:r.tree_id.clone(),plan_id:b.plan_id,receipt_digest:b.receipt_digest,challenge:b.challenge,explicitly_confirmed:true,explicitly_recheck_selected:true}))else{panic!("actual binary stage")};assert_eq!(v.phase,P::OrdinaryConflictIndexCompleted as i32);assert!(v.index_only&&v.working_file_retained&&v.readback_verified&&v.durable_backup_verified);assert_eq!(v.conflicts_after,0);
        let mut before=before;before.remove(Path::new(".git/index"));let mut after=snapshot(p);after.remove(Path::new(".git/index"));assert_eq!(before,after);assert_eq!(ok(p,&["show",":report.bin"]),REPLAY);assert_eq!(ok(p,&["show",":automatic.txt"]),b"automatic replay change retained\n");
        let l=live(&mut c,&r.tree_id,0);let frozen=snapshot(p);assert!(matches!(c.call(Action::RebaseStagedContinue(old_staged)),Reply::Failure(_)));assert_unchanged(&frozen,p);
        let q=staged(&l,&head);let reply=c.call(Action::RebaseStagedContinue(q));let Reply::RebaseStagedContinue(v)=reply else{panic!("actual GD206 staged inventory {reply:?}")};assert!(v.complete_index_catalog&&v.source_metadata_rechecked&&v.source_worktree_not_read&&!v.execution_allowed);assert_eq!(v.remaining_after_current,2);
        assert_eq!(v.paths.iter().map(|v|v.path_key.as_slice()).collect::<Vec<_>>(),vec![b"application.yml".as_slice(),b"automatic.txt".as_slice(),b"report.bin".as_slice()]);assert_unchanged(&frozen,p);
        // Actual multi-step continue is explicitly an external fixture
        // operation. The application only supplied the verified inventory.
        ok(p,&["rebase","--continue"]);let new=oid(p,"HEAD");assert!(!p.join(".git/rebase-merge").exists());assert_eq!(ok(p,&["rev-list","--count",&format!("{onto}..{new}")]),b"4\n");assert_eq!(oid(p,"refs/remotes/origin/replay"),original);assert_eq!(std::fs::read(p.join("application.yml")).unwrap(),DRAFT);assert_eq!(std::fs::read(p.join("report.bin")).unwrap(),REPLAY);
        let post=snapshot(p);let Reply::Repository(rr)=c.open(p,true)else{panic!("actual completed reopen")};assert_eq!(rr.head_oid,new);
        let reply=c.call(Action::RebaseCompletionReview(RebaseCompletionReviewQuery{tree_id:rr.tree_id,receipt_id:completion.receipt_id}));let Reply::RebaseCompletionReview(v)=reply else{panic!("actual completion mapping {reply:?}")};assert!(v.terminal_verified&&v.other_refs_unchanged&&v.index_matches_new_tip&&!v.write_allowed);assert_eq!(v.new_oid,new);assert!(v.comparison_available,"{:?}",v.comparison_reason);
        let comparison=v.comparison.unwrap();assert_eq!(comparison.pairs.len(),4);let changed=comparison.pairs.iter().find(|p|p.left_oid==stopped).unwrap();assert_eq!(changed.relation,"!");assert!(!changed.right_oid.is_empty());assert_unchanged(&post,p);
    }
}
#[test]
fn flow05_new_conflict_after_external_continue_reopens_progress_and_retires_old_staged_scope(){
    for fmt in ["sha1","sha256"]{
        let d=TempDir::new().unwrap();let p=d.path();ok(p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
        let write=|path:&str,data:&[u8]|std::fs::write(p.join(path),data).unwrap();
        for path in ["one.txt","two.txt","three.txt","four.txt"]{write(path,b"base\n");}ok(p,&["add","."]);ok(p,&["commit","-qm","base"]);ok(p,&["branch","replay"]);
        write("two.txt",b"onto two\n");write("three.txt",b"onto three\n");ok(p,&["commit","-qam","onto"]);ok(p,&["switch","replay"]);
        for (path,data) in [("one.txt",b"one\n".as_slice()),("two.txt",b"replay two\n"),("three.txt",b"replay three\n"),("four.txt",b"four\n")]{write(path,data);ok(p,&["commit","-qam",path]);}
        assert!(!command(p,&["rebase","--merge","main"]).status.success());
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("pause2")};let l=live(&mut c,&r.tree_id,1);assert_eq!(l.conflicts[0].path_key,b"two.txt");
        // External fixture actor resolves the first conflict; this test only
        // exercises later paused-state invalidation, not staged writers.
        write("two.txt",b"resolved two\n");ok(p,&["add","two.txt"]);let l=live(&mut c,&r.tree_id,0);let old=staged(&l,&r.head_oid);let before=snapshot(p);
        let Reply::RebaseStagedContinue(v)=c.call(Action::RebaseStagedContinue(old.clone()))else{panic!("step2 staged readiness")};assert_eq!(v.paths.len(),1);assert_eq!(v.paths[0].path_key,b"two.txt");assert!(!v.execution_allowed);assert_unchanged(&before,p);
        assert!(!command(p,&["rebase","--continue"]).status.success());let paused=snapshot(p);let Reply::Repository(rr)=c.open(p,true)else{panic!("reopen later pause")};
        let reply=c.call(Action::RecoveryLive(RecoveryLiveQuery{tree_id:rr.tree_id.clone()}));let Reply::RecoveryLive(v)=reply else{panic!("later progress {reply:?}")};assert_eq!((v.step,v.total,v.conflicts.len()),(3,4,1));assert_eq!(v.conflicts[0].path_key,b"three.txt");assert_ne!(v.current_oid,l.current_oid);
        assert!(matches!(c.call(Action::RebaseStagedContinue(old)),Reply::Failure(_)));assert_unchanged(&paused,p);
    }
}
