use super::*;
use gitdock_core::pb::{TrackingDraftQuery,CommitAncestorsQuery};

#[test]
fn fixed_graph_offline_divergence_and_complete_ancestors(){
    for fmt in ["sha1","sha256"]{
        let r=workspace_fixture(fmt);let root=r.path();let cache=TempDir::new().unwrap();
        git(root,&["commit","--allow-empty","-qm","base"]);let base=oid(root);
        let tree=String::from_utf8(git(root,&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_owned();
        let commit=|msg:&str,parents:&[&str]|{
            let mut args=vec!["commit-tree",&tree,"-m",msg];
            for p in parents{args.extend(["-p",*p]);}
            String::from_utf8(git(root,&args)).unwrap().trim().to_owned()
        };
        let left=commit("left",&[&base]);let right=commit("right",&[&base]);let orphan=commit("root2",&[]);
        let many=(0..33).map(|i|commit(&format!("parent-{i}"),&[&base])).collect::<Vec<_>>();
        let refs=many.iter().map(String::as_str).collect::<Vec<_>>();
        let many_left=commit("33-left",&refs);let many_right=commit("33-right",&refs);
        let a=commit("crossa",&[&left,&right]);let b=commit("crossb",&[&right,&left]);
        let remote="refs/remotes/origin/main";
        git(root,&["update-ref","refs/heads/main",&left]);git(root,&["update-ref",remote,&right]);
        git(root,&["branch","cross",&a]);git(root,&["symbolic-ref","refs/remotes/origin/alias",remote]);
        let mut c=Client::in_temp(cache.path());c.hello();let Reply::Repository(repo)=c.open(root,true)else{panic!("open")};
        let track=TrackingDraftQuery{tree_id:repo.tree_id.clone(),local_oid:left.clone(),remote_ref:remote.into()};
        let ancestors=|l:&str,r:&str|Action::CommitAncestors(CommitAncestorsQuery{tree_id:repo.tree_id.clone(),left_oid:l.into(),right_oid:r.into()});
        let before=snapshot(root);
        let Reply::TrackingDraft(p)=c.call(Action::TrackingDraft(track.clone()))else{panic!("tracking")};
        assert_eq!(p.query,Some(track.clone()));assert_eq!(p.observed_remote_oid,right);assert_eq!(p.merge_base_oid,base);assert_eq!((p.ahead,p.behind),(1,1));
        let mut criss=vec![left.clone(),right.clone()];criss.sort();
        for (l,r,bases) in [(&left,&right,vec![base.clone()]),(&left,&orphan,vec![]),(&a,&b,criss),(&right,&right,vec![right.clone()])]{
            let Reply::CommitAncestors(p)=c.call(ancestors(l,r))else{panic!("ancestor")};
            assert_eq!((&p.left_oid,&p.right_oid), (l,r));assert_eq!(p.tree_id,repo.tree_id);assert_eq!(p.merge_bases,bases);
        }
        assert!(matches!(c.call(ancestors(&many_left,&many_right)),Reply::Failure(f) if f.code==ErrorCode::ResourceLimit as i32));
        for name in ["refs/remotes/origin/alias","refs/remotes/origin/HEAD","refs/remotes/origin/*","refs/remotes/origin","refs/heads/main"]{
            assert!(matches!(c.call(Action::TrackingDraft(TrackingDraftQuery{remote_ref:name.into(),..track.clone()})),Reply::Failure(_)));
        }
        for id in [&tree,"HEAD",&"0".repeat(repo.head_oid.len())]{
            assert!(matches!(c.call(ancestors(&left,id)),Reply::Failure(_)));
        }
        assert_unchanged(&before,root);
        git(root,&["update-ref",remote,&b]);
        assert!(matches!(c.call(Action::TrackingDraft(TrackingDraftQuery{local_oid:a,..track.clone()})),Reply::Failure(_)));
        git(root,&["update-ref",remote,&left]);
        let Reply::TrackingDraft(p)=c.call(Action::TrackingDraft(track.clone()))else{panic!("refresh")};assert_eq!((p.ahead,p.behind),(0,0));
        let alt=root.join(".git/objects/info/alternates");std::fs::create_dir_all(alt.parent().unwrap()).unwrap();
        std::fs::write(&alt,b"/offline-fixture-no-alternate\n").unwrap();
        assert!(matches!(c.call(ancestors(&left,&right)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        std::fs::remove_file(alt).unwrap();
        std::fs::write(root.join(".git/shallow"),format!("{base}\n")).unwrap();
        assert!(matches!(c.call(ancestors(&left,&right)),Reply::Failure(_)));
        assert!(matches!(c.call(Action::TrackingDraft(track)),Reply::Failure(_)));
    }
}
