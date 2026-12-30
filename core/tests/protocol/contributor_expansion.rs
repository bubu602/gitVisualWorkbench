use super::*;
use gitdock_core::pb::{ContributorQuery,ContributorExpansion};
#[test]
fn contributor_expansion_gd065_exact_masked_group_count_and_fixed_range_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();
        git(p,&["commit","--allow-empty","-qm","base"]);let base=oid(p);
        git(p,&["config","user.name","one@fixture.invalid"]);git(p,&["commit","--allow-empty","-qm","one"]);let one=oid(p);
        git(p,&["config","user.name","two@fixture.invalid"]);git(p,&["commit","--allow-empty","-qm","two"]);let two=oid(p);
        git(p,&["config","user.name","one@fixture.invalid"]);git(p,&["commit","--allow-empty","-qm","three"]);let tip=oid(p);
        git(p,&["commit","--allow-empty","-qm","outside fixed range"]);let outside=oid(p);
        let native=String::from_utf8(git(p,&["log","--no-use-mailmap","--date-order","--format=%H",&format!("{base}..{tip}")])).unwrap();
        assert_eq!(native.lines().collect::<Vec<_>>(),[tip.as_str(),two.as_str(),one.as_str()]);
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("open")};let before=snapshot(p);
        let q=ContributorQuery{tree_id:r.tree_id.clone(),base_oid:base.clone(),tip_oid:tip.clone(),sample_limit:100,..Default::default()};
        let Reply::Contributors(s)=c.call(Action::Contributors(q.clone()))else{panic!("initial actual sample")};
        assert_eq!(s.sampled,3);assert!(!s.truncated&&s.expanded_group.is_none());assert_eq!(s.sample_limit,100);assert_eq!(s.groups.len(),2);assert_eq!(s.groups[0].display_author,s.groups[1].display_author);assert_eq!(s.groups[0].commit_oids,[tip.clone(),one.clone()]);assert_eq!(s.groups[1].commit_oids,[two.clone()]);
        let encode=s.encode_to_vec();for hidden in [b"one@fixture.invalid".as_slice(),b"two@fixture.invalid",b"fixture@example.invalid"]{assert!(!encode.windows(hidden.len()).any(|v|v==hidden));}
        let expand=|sample:&gitdock_core::pb::ContributorStats,i:usize,range:&ContributorQuery|ContributorQuery{expansion:Some(ContributorExpansion{expected_sample_id:sample.sample_id.clone(),expected_group_oids:sample.groups[i].commit_oids.clone()}),..range.clone()};
        for i in 0..2{
            let Reply::Contributors(v)=c.call(Action::Contributors(expand(&s,i,&q)))else{panic!("independent native selected expansion")};
            assert_eq!(v.sample_id,s.sample_id);assert_eq!(v.expanded_group.as_ref(),Some(&s.groups[i]));assert_eq!(v.sampled,s.sampled);assert_eq!(v.base_oid,base);assert_eq!(v.tip_oid,tip);
            assert!(!v.expanded_group.unwrap().commit_oids.contains(&outside));
        }
        let e=expand(&s,0,&q);
        let wrong=ContributorQuery{expansion:Some(ContributorExpansion{expected_sample_id:s.sample_id.clone(),expected_group_oids:vec![tip.clone(),two.clone()]}),..q.clone()};
        assert!(matches!(c.call(Action::Contributors(wrong)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(Action::Contributors(ContributorQuery{tip_oid:outside.clone(),..e.clone()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(Action::Contributors(ContributorQuery{committer:true,..e.clone()})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let short=ContributorQuery{sample_limit:2,..q.clone()};
        let Reply::Contributors(v)=c.call(Action::Contributors(short.clone()))else{panic!("actual truncated sample")};assert!(v.truncated);assert_eq!(v.sampled,2);assert_ne!(v.sample_id,s.sample_id);
        let Reply::Contributors(v2)=c.call(Action::Contributors(expand(&v,0,&short)))else{panic!("actual truncated expansion")};assert!(v2.truncated);assert_eq!(v2.expanded_group.unwrap().commit_oids.len(),1);
        assert!(matches!(c.call(Action::Contributors(ContributorQuery{sample_limit:2,..e})),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::Contributors(zero)=c.call(Action::Contributors(ContributorQuery{base_oid:tip.clone(),..q}))else{panic!("explicit empty")};assert_eq!(zero.sampled,0);assert!(zero.groups.is_empty()&&!zero.truncated&&zero.expanded_group.is_none());assert_unchanged(&before,p);
    }
}
