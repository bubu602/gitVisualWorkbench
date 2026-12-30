use super::*;
use gitdock_core::pb::{RefListKind, RefListQuery, SignatureMetadataQuery, TagSignatureReviewQuery};

fn text_git(p: &Path, args: &[&str]) -> String {
    String::from_utf8(git(p, args)).unwrap().trim().to_owned()
}

#[test]
fn tag_signature_scope_gd081_actual_lightweight_annotation_target_and_stale_both_formats() {
    for fmt in ["sha1","sha256"] {
        let d = workspace_fixture(fmt); let p = d.path();
        std::fs::write(p.join("f.txt"),b"base\n").unwrap();
        git(p,&["add","--","f.txt"]);git(p,&["commit","-qm","base"]);let base=oid(p);
        std::fs::write(p.join("f.txt"),b"tip\n").unwrap();
        git(p,&["commit","-qam","tip"]);let tip=oid(p);
        let tree=text_git(p,&["rev-parse","HEAD^{tree}"]);
        let blob=text_git(p,&["rev-parse","HEAD:f.txt"]);
        git(p,&["tag","light",&base]);
        git(p,&["tag","light-tree",&tree]);
        git(p,&["tag","light-blob",&blob]);
        git(p,&["tag","-a","annotated",&tip,"-m","unsigned annotation"]);
        let annotated=text_git(p,&["rev-parse","refs/tags/annotated"]);
        git(p,&["tag","-a","redacted",&tip,"-m","token=fixture-secret-body"]);
        git(p,&["tag","-a","long-annotation",&tip,"-m",&"x".repeat(700)]);
        // Actual stored objects with synthetic armor, not valid signatures.
        // A lightweight reference to a signed-looking commit must never
        // promote that commit's envelope into a tag signature.
        let raw=format!("tree {tree}\nparent {tip}\nauthor Fixture <fixture@example.invalid> 1 +0000\ncommitter Fixture <fixture@example.invalid> 1 +0000\ngpgsig -----BEGIN SSH SIGNATURE-----\n synthetic-only\n -----END SSH SIGNATURE-----\n\nmetadata fixture\n");
        std::fs::write(p.join("commit-object"),raw).unwrap();
        let signed=text_git(p,&["hash-object","-w","-t","commit","commit-object"]);
        git(p,&["tag","light-signed",&signed]);
        let raw=format!("object {base}\ntype commit\ntag annotated-signed\ntagger Fixture <fixture@example.invalid> 1 +0000\n\nfixture\n-----BEGIN PGP SIGNATURE-----\nsynthetic-only\n-----END PGP SIGNATURE-----\n");
        std::fs::write(p.join("tag-object"),raw).unwrap();
        let signed_tag=text_git(p,&["hash-object","-w","-t","tag","tag-object"]);
        git(p,&["update-ref","refs/tags/annotated-signed",&signed_tag]);
        // A masked display label cannot become a raw actionable reference.
        git(p,&["tag","token=fixture-secret-label",&base]);
        let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(p,true)else{panic!("actual open")};
        let before=snapshot(p);
        let listing=||Action::RefList(RefListQuery{tree_id:repo.tree_id.clone(),kind:RefListKind::RefListTags as i32});
        let Reply::RefList(list)=c.call(listing())else{panic!("actual tag listing")};
        assert!(list.refs.iter().any(|r|r.display_name.contains("隐藏")&&r.exact_tag_ref.is_empty()));
        assert!(!list.encode_to_vec().windows(b"fixture-secret-label".len()).any(|v|v==b"fixture-secret-label"));
        let select=|name:&str| {
            let exact=format!("refs/tags/{name}");
            let row=list.refs.iter().find(|r|r.exact_tag_ref==exact).unwrap();
            TagSignatureReviewQuery{tree_id:repo.tree_id.clone(),exact_ref:row.exact_tag_ref.clone(),expected_oid:row.oid.clone(),
                expected_type:row.object_type.clone(),expected_commit_oid:row.commit_oid.clone()}
        };
        for (name,expected,kind,commit) in [("light",base.as_str(),"commit",base.as_str()),("light-signed",signed.as_str(),"commit",signed.as_str()),
            ("light-tree",tree.as_str(),"tree",""),("light-blob",blob.as_str(),"blob","")]{
            let q=select(name);
            assert_eq!((q.expected_oid.as_str(),q.expected_type.as_str(),q.expected_commit_oid.as_str()),(expected,kind,commit));
            let reply=c.call(Action::TagSignatureReview(q.clone()));
            let Reply::TagSignatureReview(v)=reply else{panic!("lightweight {name}: {reply:?}")};
            assert_eq!(v.query.as_ref(),Some(&q));
            assert_eq!((v.target_oid.as_str(),v.target_type.as_str()),(expected,kind));
            assert!(v.target_hash_verified&&!v.has_tag_object&&v.tag_metadata.is_none()&&!v.verifier_executed);
            assert!(!v.annotation_observed&&v.annotation_excerpt.is_empty()&&!v.annotation_redacted&&!v.annotation_truncated);
        }
        for (name,tag,target,state) in [("annotated",annotated.as_str(),tip.as_str(),"unsigned"),("annotated-signed",signed_tag.as_str(),base.as_str(),"unverified")]{
            let q=select(name);
            assert_eq!(q.expected_oid,tag);assert_eq!(q.expected_commit_oid,target);
            let reply=c.call(Action::TagSignatureReview(q.clone()));
            let Reply::TagSignatureReview(v)=reply else{panic!("annotated {name}: {reply:?}")};
            assert_eq!(v.query.as_ref(),Some(&q));assert!(v.has_tag_object&&v.target_hash_verified&&!v.verifier_executed);
            assert_eq!(v.target_oid,target);assert_eq!(v.target_type,"commit");
            let meta=v.tag_metadata.as_ref().unwrap();assert_eq!(meta.oid,tag);assert_eq!(meta.target_oid,target);
            assert_eq!(meta.verification_state,state);assert!(meta.object_hash_verified&&!meta.helper_executed);
            assert!(v.annotation_observed&&!v.annotation_redacted&&!v.annotation_truncated);assert_eq!(v.annotation_excerpt,if name=="annotated"{"unsigned annotation"}else{"fixture"});
            assert!(!v.encode_to_vec().windows(b"synthetic-only".len()).any(|w|w==b"synthetic-only"));
        }
        let Reply::TagSignatureReview(redacted)=c.call(Action::TagSignatureReview(select("redacted")))else{panic!("redacted annotation")};
        assert!(redacted.annotation_observed&&redacted.annotation_redacted&&!redacted.annotation_truncated&&redacted.annotation_excerpt.is_empty());assert!(!redacted.encode_to_vec().windows(b"fixture-secret-body".len()).any(|w|w==b"fixture-secret-body"));
        let Reply::TagSignatureReview(long)=c.call(Action::TagSignatureReview(select("long-annotation")))else{panic!("long annotation")};
        assert!(long.annotation_observed&&!long.annotation_redacted&&long.annotation_truncated);assert_eq!(long.annotation_excerpt,"x".repeat(512));
        let original=select("light");
        let mut edited=original.clone();edited.expected_type="tag".into();
        assert!(matches!(c.call(Action::TagSignatureReview(edited)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let mut edited=original.clone();edited.expected_commit_oid=tip.clone();
        assert!(matches!(c.call(Action::TagSignatureReview(edited)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let mut edited=original.clone();edited.tree_id="expired-tree".into();
        assert!(matches!(c.call(Action::TagSignatureReview(edited)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let mut edited=original.clone();edited.exact_ref="refs/tags/token=fixture-secret-label".into();
        assert!(matches!(c.call(Action::TagSignatureReview(edited)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        assert_unchanged(&before,p);

        // External fixture actor moves the tag after the real selection.
        // The old exact query must not silently verify a new target or
        // reopen detail using stale pre-move reference evidence.
        git(p,&["tag","-f","light",&tip]);
        let moved=snapshot(p);
        assert!(matches!(c.call(Action::TagSignatureReview(original)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::RefList(now)=c.call(listing())else{panic!("fresh ref list")};
        let row=now.refs.iter().find(|r|r.exact_tag_ref=="refs/tags/light").unwrap();
        let q=TagSignatureReviewQuery{tree_id:repo.tree_id.clone(),exact_ref:row.exact_tag_ref.clone(),expected_oid:row.oid.clone(),expected_type:row.object_type.clone(),expected_commit_oid:row.commit_oid.clone()};
        let Reply::TagSignatureReview(v)=c.call(Action::TagSignatureReview(q))else{panic!("fresh lightweight")};
        assert_eq!(v.target_oid,tip);assert!(!v.has_tag_object&&v.target_hash_verified);
        assert_unchanged(&moved,p);c.close_cleanly();assert_unchanged(&moved,p);
    }
}

#[test]
fn tag_signature_scope_gd080_actual_unsigned_unknown_malformed_unverified_no_helper_both_formats(){
    for fmt in ["sha1","sha256"] {
        let d=workspace_fixture(fmt);let p=d.path();git(p,&["commit","--allow-empty","-qm","base"]);let base=oid(p);
        let tree=text_git(p,&["rev-parse","HEAD^{tree}"]);
        // Fixture-local program reference is deliberately never executed.
        // No personal keyring or configured external verifier is accessed.
        git(p,&["config","gpg.program","fixture-unavailable-verifier"]);
        git(p,&["config","user.signingkey","fixture-not-a-public-key"]);
        let make=|header:&str| {
            let raw=format!("tree {tree}\nparent {base}\nauthor Fixture <fixture@example.invalid> 1 +0000\ncommitter Fixture <fixture@example.invalid> 1 +0000\n{header}\nfixture\n");
            std::fs::write(p.join("commit-object"),raw).unwrap();
            text_git(p,&["hash-object","-w","-t","commit","commit-object"])
        };
        let unknown=make("gpgsig -----BEGIN OTHER SIGNATURE-----\n marker\n");
        let malformed=make("gpgsig -----BEGIN SSH SIGNATURE-----\n marker\n");
        let unverified=make("gpgsig -----BEGIN SSH SIGNATURE-----\n marker\n -----END SSH SIGNATURE-----\n");
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        for (id,state,present,complete,kind) in [
            (base.as_str(),"unsigned",false,false,""),(unknown.as_str(),"unknown_format",true,false,"unknown"),
            (malformed.as_str(),"malformed_envelope",true,false,"ssh"),(unverified.as_str(),"unverified",true,true,"ssh")] {
            let reply=c.call(Action::SignatureMetadata(SignatureMetadataQuery{tree_id:repo.tree_id.clone(),oid:id.into()}));
            let Reply::SignatureMetadata(v)=reply else{panic!("signature metadata {state}: {reply:?}")};
            assert_eq!((v.oid.as_str(),v.object_type.as_str(),v.verification_state.as_str()),(id,"commit",state));
            assert_eq!((v.present,v.envelope_complete,v.format_hint.as_str()),(present,complete,kind));assert!(v.object_hash_verified&&!v.helper_executed);
            let raw=v.encode_to_vec();
            for secret in [b"fixture-unavailable-verifier".as_slice(),b"fixture-not-a-public-key",b"fixture@example.invalid",b"marker"]{
                assert!(!raw.windows(secret.len()).any(|v|v==secret));
            }
        }
        assert_unchanged(&before,p);c.close_cleanly();assert_unchanged(&before,p);
    }
}
