use super::*;
#[test]
fn actual_selected_noncurrent_branch_local_upstream_occupancy_and_stale_both_formats(){
    use gitdock_core::pb::{BranchSelectionQuery,WorktreeOpenQuery};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();let outside=TempDir::new().unwrap();let linked=outside.path().join("occupied branch");
        std::fs::write(p.join("file"),b"base\n").unwrap();git(p,&["add","file"]);git(p,&["commit","-qm","base"]);let base=oid(p);
        git(p,&["switch","-qc","feature"]);std::fs::write(p.join("file"),b"feature\n").unwrap();git(p,&["add","file"]);git(p,&["commit","-qm","feature change"]);let feature=oid(p);
        git(p,&["switch","-q","main"]);std::fs::write(p.join("file"),b"main\n").unwrap();git(p,&["add","file"]);git(p,&["commit","-qm","main change"]);let main=oid(p);
        git(p,&["update-ref","refs/remotes/origin/feature",&base]);git(p,&["config","remote.origin.fetch","+refs/heads/*:refs/remotes/origin/*"]);
        git(p,&["config","branch.feature.remote","origin"]);git(p,&["config","branch.feature.merge","refs/heads/feature"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("branch open")};
        let q=BranchSelectionQuery{tree_id:repo.tree_id.clone(),selected_ref:"refs/heads/feature".into(),expected_tip_oid:feature.clone(),expected_head_oid:main.clone()};
        let before=snapshot(p);let reply=c.call(Action::BranchSelection(q.clone()));let Reply::BranchSelection(v)=reply else{panic!("selected detail {reply:?}")};
        assert!(v.source_unchanged&&v.local_only&&!v.last_fetch_known&&!v.selected_is_current&&!v.occupied_elsewhere);
        assert_eq!((&*v.current_ref,&*v.current_oid),("refs/heads/main",main.as_str()));assert_eq!(v.latest_subject,"feature change");
        assert_eq!((v.selected_ahead_current,v.selected_behind_current),(1,1));assert_eq!((&*v.upstream_state,&*v.upstream_ref,&*v.upstream_oid),("local_tracking","refs/remotes/origin/feature",base.as_str()));assert!(v.upstream_counts_known);assert_eq!((v.ahead,v.behind),(1,0));assert_eq!(before,snapshot(p));
        let Reply::BranchSelection(cur)=c.call(Action::BranchSelection(BranchSelectionQuery{selected_ref:"refs/heads/main".into(),expected_tip_oid:main.clone(),..q.clone()}))else{panic!("current detail")};
        assert!(cur.selected_is_current&&cur.upstream_state=="none"&&!cur.upstream_counts_known);assert_eq!((cur.selected_ahead_current,cur.selected_behind_current),(0,0));assert_eq!(before,snapshot(p));
        for wrong in [BranchSelectionQuery{tree_id:"wrong".into(),..q.clone()},BranchSelectionQuery{expected_tip_oid:main.clone(),..q.clone()},BranchSelectionQuery{selected_ref:"feature".into(),..q.clone()}]{
            assert!(matches!(c.call(Action::BranchSelection(wrong)),Reply::Failure(_)));assert_eq!(before,snapshot(p));
        }
        git(p,&["config","remote.origin.fetch","refs/heads/main:refs/remotes/origin/custom"]);let unsupported=snapshot(p);
        let Reply::BranchSelection(v)=c.call(Action::BranchSelection(q.clone()))else{panic!("nonstandard mapping")};assert_eq!(v.upstream_state,"unsupported");assert!(!v.upstream_counts_known);assert_eq!(unsupported,snapshot(p));
        git(p,&["config","remote.origin.fetch","+refs/heads/*:refs/remotes/origin/*"]);
        git(p,&["update-ref","refs/heads/feature",&base,&feature]);let stale=snapshot(p);assert!(matches!(c.call(Action::BranchSelection(q.clone())),Reply::Failure(_)));assert_eq!(stale,snapshot(p));git(p,&["update-ref","refs/heads/feature",&feature,&base]);
        std::fs::write(p.join(".git/index.lock"),b"foreign").unwrap();let locked=snapshot(p);assert!(matches!(c.call(Action::BranchSelection(q.clone())),Reply::Failure(_)));assert_eq!(locked,snapshot(p));std::fs::remove_file(p.join(".git/index.lock")).unwrap();
        // Actual external fixture creates and occupies the chosen branch.
        git(p,&["worktree","add","-q",linked.to_str().unwrap(),"feature"]);let occupied=snapshot(p);let linked_before=snapshot(&linked);
        let reply=c.call(Action::BranchSelection(q.clone()));let Reply::BranchSelection(v)=reply else{panic!("occupied detail {reply:?}")};
        assert!(v.occupied_elsewhere&&v.source_unchanged);assert_eq!(v.occupied_worktrees.len(),1);let w=&v.occupied_worktrees[0];assert!(!w.current_path&&!w.locked&&!w.prunable);assert_eq!((&*w.branch,&*w.head_oid),("refs/heads/feature",feature.as_str()));
        assert_eq!(occupied,snapshot(p));assert_eq!(linked_before,snapshot(&linked));
        let open=WorktreeOpenQuery{tree_id:repo.tree_id,path_key:w.path_key.clone(),trusted:true,expected_branch:q.selected_ref,expected_head_oid:feature.clone()};
        assert!(matches!(c.call(Action::WorktreeOpen(WorktreeOpenQuery{expected_head_oid:main,..open.clone()})),Reply::Failure(f)if f.code==ErrorCode::StaleContext as i32));assert_eq!(occupied,snapshot(p));assert_eq!(linked_before,snapshot(&linked));
        let reply=c.call(Action::WorktreeOpen(open));let Reply::Repository(other)=reply else{panic!("selected registered open {reply:?}")};assert_eq!(other.head_ref,"refs/heads/feature");assert_eq!(other.head_oid,feature);assert_eq!(occupied,snapshot(p));assert_eq!(linked_before,snapshot(&linked));
    }
}
