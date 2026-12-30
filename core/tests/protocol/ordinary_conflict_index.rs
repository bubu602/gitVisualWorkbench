use super::*;
use gitdock_core::pb::{OrdinaryConflictIndexReviewQuery,OrdinaryConflictIndexBackupQuery,OrdinaryConflictIndexConfirmQuery,OrdinaryConflictIndexStatusQuery,
 OrdinaryConflictIndexPhase as P};
use sha2::{Digest,Sha256};
use std::os::unix::fs::PermissionsExt;

#[test]
fn ordinary_conflict_index_exact_stage_live_real_rebase_both_formats(){
    if option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("").is_empty(){
        assert!(std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_none());return;
    }
    for format in ["sha1","sha256"]{
        let d=TempDir::new().unwrap();let p=d.path();
        git(p,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
        for(k,v)in[("core.autocrlf","false"),("core.ignorecase","false"),("core.filemode","true")]{git(p,&["config",k,v]);}
        let commit=|msg:&str|git(p,&["-c","user.name=Fixture","-c","user.email=f@example.invalid","-c","commit.gpgsign=false","commit","-qm",msg]);
        std::fs::write(p.join("f.bin"),b"base\0bytes").unwrap();std::fs::write(p.join("other.txt"),b"base\n").unwrap();git(p,&["add","."]);commit("base");
        git(p,&["switch","-c","replay"]);let selected=b"replay\0exact\0blob";
        std::fs::write(p.join("f.bin"),selected).unwrap();std::fs::write(p.join("other.txt"),b"replay\n").unwrap();std::fs::write(p.join("auto.txt"),b"automatic\n").unwrap();git(p,&["add","."]);commit("replay");
        git(p,&["switch","main"]);std::fs::write(p.join("f.bin"),b"target\0other").unwrap();std::fs::write(p.join("other.txt"),b"target\n").unwrap();git(p,&["add","."]);commit("target");
        git(p,&["switch","replay"]);let mut cmd=Command::new(executable());
        for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
        let output=cmd.current_dir(p).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_OPTIONAL_LOCKS","0")
            .args(["-c","maintenance.auto=false","-c","gc.auto=0","-c","user.name=Fixture","-c","user.email=f@example.invalid","rebase","--merge","main"]).output().unwrap();
        assert!(!output.status.success()&&p.join(".git/rebase-merge").is_dir());
        let initial=snapshot(p);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let expected_oid=String::from_utf8(git(p,&["rev-parse",":3:f.bin"])).unwrap().trim().to_owned();
        let q=OrdinaryConflictIndexReviewQuery{tree_id:repo.tree_id.clone(),snapshot_id:format!("{:x}",Sha256::digest(std::fs::read(p.join(".git/index")).unwrap())),
            path_key:b"f.bin".to_vec(),selected_stage:3,expected_oid:expected_oid.clone(),explicitly_read_selected:true};
        // Real target-side bytes differ from selected replay bytes; product
        // cannot rewrite them, even on explicit read.
        assert!(matches!(c.call(Action::OrdinaryConflictIndexReview(q.clone())),Reply::Failure(_)));assert_unchanged(&initial,p);
        std::fs::write(p.join("f.bin"),selected).unwrap();let before=snapshot(p);
        let review=|c:&mut Client,q:OrdinaryConflictIndexReviewQuery|{let reply=c.call(Action::OrdinaryConflictIndexReview(q));let Reply::OrdinaryConflictIndexReview(v)=reply else{panic!("review: {reply:?}")};assert!(v.live_exact&&v.candidate_verified);assert_eq!((v.conflicts_before,v.conflicts_after),(2,1));v};
        let vault=|c:&mut Client,plan:Vec<u8>|{let d=TempDir::new().unwrap();std::fs::set_permissions(d.path(),std::fs::Permissions::from_mode(0o700)).unwrap();let path=d.path().canonicalize().unwrap();
            let reply=c.call(Action::OrdinaryConflictIndexBackup(OrdinaryConflictIndexBackupQuery{tree_id:q.tree_id.clone(),plan_id:plan,vault_directory:path.to_str().unwrap().into(),explicitly_create_backup:true}));
            let Reply::OrdinaryConflictIndexBackup(v)=reply else{panic!("backup: {reply:?}")};assert!(v.independently_verified&&path.join(&v.backup_relative_path).is_file());(d,v)};
        let v=review(&mut c,q.clone());let(_first_vault,b)=vault(&mut c,v.plan_id.clone());assert_unchanged(&before,p);
        let confirm=|b:&gitdock_core::pb::OrdinaryConflictIndexBackup|OrdinaryConflictIndexConfirmQuery{tree_id:q.tree_id.clone(),plan_id:b.plan_id.clone(),receipt_digest:b.receipt_digest.clone(),challenge:b.challenge.clone(),explicitly_confirmed:true,explicitly_recheck_selected:true};
        let request=confirm(&b);std::fs::write(p.join("f.bin"),b"external changed").unwrap();let altered=snapshot(p);
        assert!(matches!(c.call(Action::OrdinaryConflictIndexConfirm(request.clone())),Reply::Failure(_)));assert_unchanged(&altered,p);
        std::fs::write(p.join("f.bin"),selected).unwrap();let before=snapshot(p);
        assert!(matches!(c.call(Action::OrdinaryConflictIndexConfirm(request)),Reply::Failure(_)));assert_unchanged(&before,p);
        let v=review(&mut c,q.clone());let (_replaced_vault,b)=vault(&mut c,v.plan_id.clone());assert_unchanged(&before,p);
        // An external inode replacement with identical index bytes is
        // still stale physical evidence; never authorize from old receipt.
        let raw=std::fs::read(p.join(".git/index")).unwrap();std::fs::write(p.join(".git/index-replacement"),&raw).unwrap();
        std::fs::set_permissions(p.join(".git/index-replacement"),std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::rename(p.join(".git/index-replacement"),p.join(".git/index")).unwrap();
        let same_bytes=snapshot(p);assert_eq!(before,same_bytes);
        assert!(matches!(c.call(Action::OrdinaryConflictIndexConfirm(confirm(&b))),Reply::Failure(_)));assert_unchanged(&same_bytes,p);
        let v=review(&mut c,q.clone());let (vault_dir,b)=vault(&mut c,v.plan_id.clone());assert_unchanged(&same_bytes,p);
        let request=confirm(&b);let reply=c.call(Action::OrdinaryConflictIndexConfirm(request.clone()));
        let Reply::OrdinaryConflictIndexConfirm(status)=reply else{panic!("confirm: {reply:?}")};
        assert_eq!(status.phase,P::OrdinaryConflictIndexCompleted as i32,"{status:?}");
        assert!(status.index_only&&status.working_file_retained&&status.readback_verified&&status.durable_backup_verified);
        assert_eq!(status.verified_candidate_oid,expected_oid);assert_eq!(status.conflicts_after,1);
        let mut before_other=before;before_other.remove(Path::new(".git/index"));let mut after=snapshot(p);let raw=after.remove(Path::new(".git/index"));assert!(raw.is_some());assert_eq!(before_other,after);
        assert_eq!(String::from_utf8(git(p,&["rev-parse",":f.bin"])).unwrap().trim(),expected_oid);
        let unmerged=git(p,&["ls-files","--unmerged","-z"]);assert!(unmerged.windows(b"other.txt".len()).any(|b|b==b"other.txt"));assert!(!unmerged.windows(b"f.bin".len()).any(|b|b==b"f.bin"));
        let after=snapshot(p);assert!(matches!(c.call(Action::OrdinaryConflictIndexConfirm(request)),Reply::Failure(_)));
        let Reply::OrdinaryConflictIndexStatus(status)=c.call(Action::OrdinaryConflictIndexStatus(OrdinaryConflictIndexStatusQuery{tree_id:q.tree_id,plan_id:b.plan_id}))else{panic!("status")};
        assert_eq!(status.phase,P::OrdinaryConflictIndexCompleted as i32);assert_unchanged(&after,p);
        assert!(vault_dir.path().join(b.backup_relative_path).is_file());
    }
}
