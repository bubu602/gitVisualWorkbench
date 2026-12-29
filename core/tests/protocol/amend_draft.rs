use super::*;
use gitdock_core::pb::{AmendDraftQuery, CommitReviewQuery, CommitReviewIssueKind as Kind,LocalIdentityHint};

#[test]
fn amend_draft_pins_existing_head_snapshot_and_risks(){
    for fmt in ["sha1","sha256"]{
        let repo=workspace_fixture(fmt);let dir=repo.path();let cache=TempDir::new().unwrap();
        let mut c=Client::in_temp(cache.path());c.hello();
        let Reply::Repository(r)=c.open(dir,true) else{panic!("open unborn")};
        assert!(matches!(c.call(Action::AmendDraft(AmendDraftQuery{tree_id:r.tree_id,head_oid:String::new(),staged_snapshot_id:"a".repeat(64),message:"new".into()})),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        std::fs::write(dir.join("f.txt"),"initial").unwrap();git(dir,&["add","f.txt"]);git(dir,&["commit","-qm","old"]);
        let head=oid(dir);let Reply::Repository(r)=c.open(dir,true) else{panic!("open")};
        let staged=||Action::Staged(StagedQuery{tree_id:r.tree_id.clone()});
        let Reply::Staged(empty)=c.call(staged()) else{panic!("staged")};
        let query=|snapshot:&str,message:&str|AmendDraftQuery{tree_id:r.tree_id.clone(),head_oid:head.clone(),staged_snapshot_id:snapshot.into(),message:message.into()};
        let q=query(&empty.snapshot_id,"private replacement");
        let before=snapshot(dir);
        let Reply::AmendDraft(a)=c.call(Action::AmendDraft(q.clone())) else{panic!("amend message")};
        assert!(!a.first_commit);assert_eq!(a.head_oid,head);assert_eq!(a.file_count,0);assert_eq!(a.draft_digest.len(),64);
        assert!(a.issues.iter().any(|i|i.kind==Kind::CommitReviewEmpty as i32));
        let Reply::CommitReview(ordinary)=c.call(Action::CommitReview(CommitReviewQuery{tree_id:q.tree_id.clone(),staged_snapshot_id:q.staged_snapshot_id.clone(),message:q.message.clone()})) else{panic!("ordinary")};
        assert_ne!(a.draft_digest,ordinary.draft_digest);
        assert!(!a.encode_to_vec().windows(q.message.len()).any(|w|w==q.message.as_bytes()));
        assert_eq!(snapshot(dir),before);
        std::fs::write(dir.join(".env"),"token=fixture-marker").unwrap();git(dir,&["add",".env"]);
        assert!(matches!(c.call(Action::AmendDraft(q)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::Staged(list)=c.call(staged()) else{panic!("staged changed")};
        git(dir,&["config","--unset","user.email"]);std::fs::create_dir(dir.join(".git/sequencer")).unwrap();
        let q=query(&list.snapshot_id,"replacement");let before=snapshot(dir);
        let Reply::AmendDraft(a)=c.call(Action::AmendDraft(q.clone())) else{panic!("review risks")};
        assert_eq!(a.local_identity,LocalIdentityHint::LocalIdentityMissing as i32);
        for kind in [Kind::CommitReviewSequence,Kind::CommitReviewSensitiveName,Kind::CommitReviewSensitiveContent]{
            assert!(a.issues.iter().any(|i|i.kind==kind as i32));
        }
        let mut invalid=q.clone();invalid.message=" ".into();
        assert!(matches!(c.call(Action::AmendDraft(invalid)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert_eq!(snapshot(dir),before);
        std::fs::remove_dir(dir.join(".git/sequencer")).unwrap();git(dir,&["config","user.email","fixture@example.invalid"]);
        git(dir,&["commit","-qm","external"]);
        assert!(matches!(c.call(Action::AmendDraft(q)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
    }
}
