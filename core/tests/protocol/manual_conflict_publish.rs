use super::*;
use gitdock_core::pb::{OrdinaryManualConflictReviewQuery,OrdinaryManualConflictReview,OrdinaryManualConflictConfirmQuery,
    OrdinaryConflictIndexBackupQuery,OrdinaryConflictIndexBackup,OrdinaryConflictIndexStatusQuery,OrdinaryConflictIndexConfirmQuery,OrdinaryConflictIndexPhase as P};
use sha2::{Digest,Sha256};
use std::os::unix::fs::PermissionsExt;

fn pinned()->bool{
    if option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("").is_empty(){
        assert!(std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_none());false
    }else{true}
}
fn text(kind:&str)->Vec<u8>{(1..=800).map(|i|format!("{kind} 第{i:04}行\n")).collect::<String>().into_bytes()}
fn hash(root:&Path,bytes:&[u8])->String{
    let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
    let mut child=cmd.current_dir(root).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null")
        .args(["hash-object","--no-filters","--stdin"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(bytes).unwrap();let out=child.wait_with_output().unwrap();assert!(out.status.success());String::from_utf8(out.stdout).unwrap().trim().into()
}
fn fixture(fmt:&str)->(TempDir,Vec<u8>,String){
    let d=TempDir::new().unwrap();let p=d.path();
    git(p,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
    for(k,v)in[("core.autocrlf","false"),("core.ignorecase","false"),("core.filemode","true")]{git(p,&["config",k,v]);}
    let commit=|msg:&str|git(p,&["-c","user.name=Fixture","-c","user.email=f@example.invalid","-c","commit.gpgsign=false","commit","-qm",msg]);
    std::fs::write(p.join("manual.txt"),text("base")).unwrap();std::fs::write(p.join("other.txt"),b"base\n").unwrap();git(p,&["add","."]);commit("base");
    git(p,&["switch","-c","replay"]);std::fs::write(p.join("manual.txt"),text("replay")).unwrap();
    std::fs::write(p.join("other.txt"),b"replay\n").unwrap();std::fs::write(p.join("auto.txt"),b"automatic\n").unwrap();git(p,&["add","."]);commit("replay");
    git(p,&["switch","main"]);std::fs::write(p.join("manual.txt"),text("target")).unwrap();
    std::fs::write(p.join("other.txt"),b"target\n").unwrap();git(p,&["add","."]);commit("target");
    git(p,&["switch","replay"]);let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
    let output=cmd.current_dir(p).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_OPTIONAL_LOCKS","0")
        .args(["-c","maintenance.auto=false","-c","gc.auto=0","-c","user.name=Fixture","-c","user.email=f@example.invalid","rebase","--merge","main"]).output().unwrap();
    assert!(!output.status.success()&&p.join(".git/rebase-merge").is_dir());
    let draft=text("manual resolved");let oid=hash(p,&draft);assert!(!p.join(loose(&oid)).exists());
    (d,draft,oid)
}
fn loose(oid:&str)->PathBuf{PathBuf::from(format!(".git/objects/{}/{}",&oid[..2],&oid[2..]))}
fn query(c:&mut Client,p:&Path,draft:Vec<u8>)->OrdinaryManualConflictReviewQuery{
    c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
    let expected_stage_oids=(1..=3).map(|stage|String::from_utf8(git(p,&["rev-parse",&format!(":{stage}:manual.txt")])).unwrap().trim().to_owned()).collect();
    OrdinaryManualConflictReviewQuery{tree_id:repo.tree_id,snapshot_id:format!("{:x}",Sha256::digest(std::fs::read(p.join(".git/index")).unwrap())),
        path_key:b"manual.txt".to_vec(),expected_stage_oids,draft_utf8_lf:draft,explicitly_read_selected:true}
}
fn review(c:&mut Client,q:&OrdinaryManualConflictReviewQuery,oid:&str)->OrdinaryManualConflictReview{
    let reply=c.call(Action::OrdinaryManualConflictReview(q.clone()));let Reply::OrdinaryManualConflictReview(v)=reply else{panic!("manual review: {reply:?}")};
    assert!(v.live_exact&&v.candidate_verified&&v.new_blob_required);
    assert_eq!(v.expected_stage_oids,q.expected_stage_oids);assert_eq!(v.sha256,Sha256::digest(&q.draft_utf8_lf).to_vec());
    assert_eq!(v.bytes,q.draft_utf8_lf.len() as u64);assert_eq!(v.candidate_oid,oid);assert_eq!((v.conflicts_before,v.conflicts_after),(2,1));v
}
fn backup(c:&mut Client,q:&OrdinaryManualConflictReview,vault:&TempDir)->OrdinaryConflictIndexBackup{
    std::fs::set_permissions(vault.path(),std::fs::Permissions::from_mode(0o700)).unwrap();
    let path=vault.path().canonicalize().unwrap();let query=OrdinaryConflictIndexBackupQuery{tree_id:q.tree_id.clone(),plan_id:q.plan_id.clone(),vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true};
    assert!(matches!(c.call(Action::OrdinaryConflictIndexBackup(query.clone())),Reply::Failure(_)));
    let reply=c.call(Action::OrdinaryManualConflictBackup(query));let Reply::OrdinaryManualConflictBackup(v)=reply else{panic!("manual backup: {reply:?}")};assert!(v.independently_verified&&path.join(&v.backup_relative_path).is_file());v
}
fn confirm(b:&OrdinaryConflictIndexBackup)->OrdinaryManualConflictConfirmQuery{
    OrdinaryManualConflictConfirmQuery{tree_id:b.tree_id.clone(),plan_id:b.plan_id.clone(),receipt_digest:b.receipt_digest.clone(),challenge:b.challenge.clone(),
        explicitly_confirmed:true,explicitly_recheck_selected:true,explicitly_publish_new_blob:true}
}
fn statusq(b:&OrdinaryConflictIndexBackup)->OrdinaryConflictIndexStatusQuery{
    OrdinaryConflictIndexStatusQuery{tree_id:b.tree_id.clone(),plan_id:b.plan_id.clone()}
}

#[test]
fn manual_800_line_conflict_external_draft_exact_new_blob_and_index_dualformat(){
    if !pinned(){return;}
    for fmt in ["sha1","sha256"]{
        let (d,draft,oid)=fixture(fmt);let p=d.path();let object=loose(&oid);
        let mut c=Client::new();let q=query(&mut c,p,draft.clone());let original=snapshot(p);
        // Live conflict file is not the explicitly supplied resolved draft.
        assert!(matches!(c.call(Action::OrdinaryManualConflictReview(q.clone())),Reply::Failure(_)));assert_unchanged(&original,p);
        std::fs::write(p.join("manual.txt"),&draft).unwrap();let before=snapshot(p);
        let mut marker=q.clone();marker.draft_utf8_lf=b"<<<<<<< marker\n".to_vec();
        let mut crlf=q.clone();crlf.draft_utf8_lf=b"invalid\r\n".to_vec();
        let mut bad=q.clone();bad.expected_stage_oids.swap(0,1);
        for invalid in [marker,crlf,bad]{assert!(matches!(c.call(Action::OrdinaryManualConflictReview(invalid)),Reply::Failure(_)));assert_unchanged(&before,p);}
        let v=review(&mut c,&q,&oid);let v1=TempDir::new().unwrap();let b=backup(&mut c,&v,&v1);
        let request=confirm(&b);
        let old=OrdinaryConflictIndexConfirmQuery{tree_id:b.tree_id.clone(),plan_id:b.plan_id.clone(),receipt_digest:b.receipt_digest.clone(),challenge:b.challenge.clone(),
            explicitly_confirmed:true,explicitly_recheck_selected:true};
        assert!(matches!(c.call(Action::OrdinaryConflictIndexConfirm(old)),Reply::Failure(_)));
        let mut no_blob=request.clone();no_blob.explicitly_publish_new_blob=false;
        assert!(matches!(c.call(Action::OrdinaryManualConflictConfirm(no_blob)),Reply::Failure(_)));assert_unchanged(&before,p);
        std::fs::write(p.join(".git/index.lock"),b"external winner lock").unwrap();let locked=snapshot(p);
        assert!(matches!(c.call(Action::OrdinaryManualConflictConfirm(request.clone())),Reply::Failure(_)));assert_unchanged(&locked,p);
        std::fs::remove_file(p.join(".git/index.lock")).unwrap();assert_unchanged(&before,p);
        assert!(matches!(c.call(Action::OrdinaryManualConflictConfirm(request)),Reply::Failure(_)));assert_unchanged(&before,p);
        let v=review(&mut c,&q,&oid);let v2=TempDir::new().unwrap();let b=backup(&mut c,&v,&v2);
        std::fs::write(p.join("manual.txt"),b"external live winner\n").unwrap();let changed=snapshot(p);
        assert!(matches!(c.call(Action::OrdinaryManualConflictConfirm(confirm(&b))),Reply::Failure(_)));assert_unchanged(&changed,p);
        std::fs::write(p.join("manual.txt"),&draft).unwrap();let before=snapshot(p);
        let v=review(&mut c,&q,&oid);let v3=TempDir::new().unwrap();let b=backup(&mut c,&v,&v3);assert_unchanged(&before,p);
        let request=confirm(&b);let reply=c.call(Action::OrdinaryManualConflictConfirm(request.clone()));
        let Reply::OrdinaryManualConflictConfirm(v)=reply else{panic!("manual confirm: {reply:?}")};
        let status=v.index_status.unwrap();assert_eq!(status.phase,P::OrdinaryConflictIndexCompleted as i32,"{status:?}");
        assert!(v.new_blob_may_exist&&v.new_blob_verified&&!status.index_only&&status.working_file_retained&&status.readback_verified&&status.durable_backup_verified);
        assert_eq!(status.verified_candidate_oid,oid);assert_eq!(status.conflicts_after,1);
        let mut prior=before;prior.remove(Path::new(".git/index"));let mut after=snapshot(p);
        assert!(after.remove(Path::new(".git/index")).is_some());assert!(after.remove(&object).is_some());
        if !prior.contains_key(object.parent().unwrap()){assert_eq!(after.remove(object.parent().unwrap()),Some(None));}
        assert_eq!(prior,after);assert_eq!(git(p,&["cat-file","blob",&oid]),draft);
        assert_eq!(String::from_utf8(git(p,&["rev-parse",":manual.txt"])).unwrap().trim(),oid);
        let unmerged=git(p,&["ls-files","--unmerged","-z"]);assert!(unmerged.windows(b"other.txt".len()).any(|b|b==b"other.txt"));assert!(!unmerged.windows(b"manual.txt".len()).any(|b|b==b"manual.txt"));
        let after=snapshot(p);
        assert!(matches!(c.call(Action::OrdinaryManualConflictConfirm(request)),Reply::Failure(_)));assert_unchanged(&after,p);
        let Reply::OrdinaryManualConflictStatus(s)=c.call(Action::OrdinaryManualConflictStatus(statusq(&b)))else{panic!("status")};
        assert!(s.new_blob_verified&&s.index_status.unwrap().readback_verified);assert_unchanged(&after,p);
        assert!(matches!(c.call(Action::OrdinaryConflictIndexStatus(statusq(&b))),Reply::Failure(_)));
    }
}

#[test]
fn manual_800_line_conflict_cancel_after_actual_blob_link_unknown_no_replay_dualformat(){
    if !pinned(){return;}
    for fmt in ["sha1","sha256"]{
        let (d,draft,oid)=fixture(fmt);let p=d.path();let object=loose(&oid);
        // Exact fanout preexists for deterministic observation of the real link.
        std::fs::create_dir_all(p.join(object.parent().unwrap())).unwrap();
        std::fs::write(p.join("manual.txt"),&draft).unwrap();
        let mut c=Client::new();let q=query(&mut c,p,draft.clone());let before=snapshot(p);
        let v=review(&mut c,&q,&oid);let vault=TempDir::new().unwrap();let b=backup(&mut c,&v,&vault);assert_unchanged(&before,p);
        let request=confirm(&b);let id=c.send(Action::OrdinaryManualConflictConfirm(request.clone()));let start=std::time::Instant::now();
        while !p.join(&object).exists(){assert!(start.elapsed()<std::time::Duration::from_secs(120),"actual source object link not reached");std::thread::sleep(std::time::Duration::from_millis(1));}
        let cid=c.send(Action::Cancel(gitdock_core::pb::Cancel{target_request_id:id}));
        let ack=c.receive();assert_eq!(ack.request_id,cid);assert!(matches!(ack.result,Some(Reply::Cancel(v))if v.accepted));
        let response=c.receive();assert_eq!(response.request_id,id);let Some(Reply::OrdinaryManualConflictConfirm(v))=response.result else{panic!("typed canceled outcome")};
        let s=v.index_status.unwrap();assert_eq!(s.phase,P::OrdinaryConflictIndexUnknown as i32);assert!(v.new_blob_may_exist&&!v.new_blob_verified&&!s.readback_verified);
        let mut after=snapshot(p);assert!(after.remove(&object).is_some());assert_eq!(before,after);
        assert_eq!(git(p,&["cat-file","blob",&oid]),draft);
        let Reply::OrdinaryManualConflictStatus(v)=c.call(Action::OrdinaryManualConflictStatus(statusq(&b)))else{panic!("status")};
        let s=v.index_status.unwrap();assert_eq!(s.phase,P::OrdinaryConflictIndexUnknown as i32);assert!(s.durable_backup_verified&&v.new_blob_may_exist&&!v.new_blob_verified);
        let records=vault.path().join("gitdock-task-store-v1");
        let terminal=std::fs::read_dir(records).unwrap().filter_map(|e|e.ok()).filter_map(|e|std::fs::read(e.path()).ok())
            .find(|b|b.starts_with(b"GDCONFLICTRESULT\x01")).expect("terminal record durable after cancellation");
        assert_eq!(terminal[b"GDCONFLICTRESULT\x01".len()+32],P::OrdinaryConflictIndexUnknown as u8);
        let after=snapshot(p);assert!(matches!(c.call(Action::OrdinaryManualConflictConfirm(request)),Reply::Failure(_)));assert_unchanged(&after,p);
    }
}
