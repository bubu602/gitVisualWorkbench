use super::*;

#[test]
fn bisect_draft_private_linear_dual_format() {
    use gitdock_core::pb::BisectDraftQuery;
    for format in ["sha1","sha256"] {
        let d=workspace_fixture(format);let dir=d.path();let mut ids=vec![];
        for i in 0..8 {git(dir,&["commit","-qm",&format!("v{i}"),"--allow-empty"]);ids.push(oid(dir));}
        let query=|tree:&str,g:&str,b:&str|Action::BisectDraft(BisectDraftQuery{tree_id:tree.into(),good_oid:g.into(),bad_oid:b.into(),..Default::default()});
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};let tree=&repo.tree_id;
        let before=snapshot(dir);
        let Reply::BisectDraft(draft)=c.call(query(tree,&ids[0],&ids[7])) else{panic!("no draft")};
        assert!(draft.linear);
        for (good,bad) in [(&ids[0],&draft.candidate_oid),(&draft.candidate_oid,&ids[7])] {
            let Reply::BisectDraft(next)=c.call(query(tree,good,bad)) else{panic!("narrow")};
            assert!(next.linear && next.count<draft.count);assert_eq!(&next.good_oid,good);assert_eq!(&next.bad_oid,bad);
        }
        let skip=BisectDraftQuery{tree_id:tree.clone(),good_oid:ids[0].clone(),bad_oid:ids[7].clone(),skipped_oids:ids[1..7].to_vec(),explicitly_review_save_scope:false};
        let Reply::BisectDraft(ambiguous)=c.call(Action::BisectDraft(skip))else{panic!("ambiguous")};assert!(ambiguous.ambiguous);assert_eq!(ambiguous.possible_oids,ids[1..].to_vec());
        assert_eq!(draft.count,7);assert!(ids[1..7].contains(&draft.candidate_oid));assert_eq!(draft.good_oid,ids[0]);assert_eq!(draft.bad_oid,ids[7]);
        let Reply::BisectDraft(last)=c.call(query(tree,&ids[6],&ids[7])) else{panic!("last")};
        assert_eq!(last.count,1);assert_eq!(last.candidate_oid,ids[7]);
        assert!(matches!(c.call(query(tree,&ids[4],&ids[2])),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        for (g,b) in [("HEAD~2",ids[7].as_str()),(ids[1].as_str(),ids[1].as_str())] { assert!(matches!(c.call(query(tree,g,b)),Reply::Failure(_))); }
        assert!(matches!(c.call(query("stale",&ids[0],&ids[7])),Reply::Failure(_)));
        assert_eq!(before,snapshot(dir));
        git(dir,&["switch","-qc","side",&ids[2]]);git(dir,&["commit","-qm","side","--allow-empty"]);
        git(dir,&["switch","-q","main"]);git(dir,&["merge","--no-ff","-qm","merge","side"]);let merged=oid(dir);
        let Reply::Repository(reopened)=c.open(dir,true) else{panic!("open merged")};let merged_before=snapshot(dir);
        let Reply::BisectDraft(graph)=c.call(query(&reopened.tree_id,&ids[2],&merged)) else{panic!("merged")};
        assert!(!graph.linear);assert_eq!(graph.count,7);assert_eq!(snapshot(dir),merged_before);
        std::fs::write(dir.join(".git/shallow"),format!("{}\n",ids[1])).unwrap();
        assert!(matches!(c.call(query(&reopened.tree_id,&ids[1],&ids[7])),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::Repository(shallow)=c.open(dir,true) else{panic!("open shallow")};assert!(shallow.shallow);
        assert!(matches!(c.call(query(&shallow.tree_id,&ids[1],&ids[7])),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
    }
}


#[test]
fn bisect_explicit_dirty_start_observes_exact_index_without_starting_both_formats(){
    use gitdock_core::pb::BisectDraftQuery;
    for format in ["sha1","sha256"] {
        let d=workspace_fixture(format);let dir=d.path();
        std::fs::write(dir.join("blocker"),b"base\n").unwrap();git(dir,&["add","blocker"]);git(dir,&["commit","-qm","good"]);let good=oid(dir);
        git(dir,&["commit","--allow-empty","-qm","bad"]);let bad=oid(dir);
        std::fs::write(dir.join("blocker"),b"staged\n").unwrap();git(dir,&["add","blocker"]);
        std::fs::write(dir.join("blocker"),b"actual dirty\n").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let before=snapshot(dir);
        let q=BisectDraftQuery{tree_id:repo.tree_id,good_oid:good.clone(),bad_oid:bad.clone(),..Default::default()};
        let Reply::BisectDraft(ordinary)=c.call(Action::BisectDraft(q.clone()))else{panic!("ordinary draft")};
        assert!(!ordinary.explicitly_review_save_scope&&ordinary.observed_staged_blockers.is_none()&&ordinary.observed_raw_blockers.is_none());
        let Reply::BisectDraft(review)=c.call(Action::BisectDraft(BisectDraftQuery{explicitly_review_save_scope:true,..q}))else{panic!("actual explicit review")};
        assert!(review.explicitly_review_save_scope);assert_eq!((review.good_oid,review.bad_oid),(good,bad));
        let staged=review.observed_staged_blockers.expect("actual portable indexed blockers");
        assert_eq!(staged.files.len(),1);assert_eq!(staged.files[0].path_key,b"blocker");assert_eq!(staged.files[0].display_path,"blocker");
        assert_unchanged(&before,dir);assert!(!dir.join(".git/BISECT_START").exists());assert!(!dir.join(".git/refs/stash").exists());
        c.close_cleanly();
    }
}
