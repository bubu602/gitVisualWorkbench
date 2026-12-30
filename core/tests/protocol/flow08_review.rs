use super::*;
use gitdock_core::pb::{Flow08ReviewQuery,BranchProtectionQuery,WorktreeOpenQuery,ErrorCode};
fn head(r:&Path)->String{String::from_utf8(git(r,&["rev-parse","HEAD"])).unwrap().trim().into()}
fn review(repo:&gitdock_core::pb::Repository,preserve:&str,branch:&str,tip:&str)->Flow08ReviewQuery{
    Flow08ReviewQuery{tree_id:repo.tree_id.clone(),expected_head_oid:repo.head_oid.clone(),preserve_branch:preserve.into(),inspect_branch:branch.into(),expected_branch_oid:tip.into()}
}
#[test]
fn flow08_actual_detached_containment_and_registered_occupied_route_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=TempDir::new().unwrap();let dir=d.path();let sites=TempDir::new().unwrap();let occupied=sites.path().join("occupied");
        git(dir,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
        std::fs::write(dir.join("focus.txt"),b"base\n").unwrap();git(dir,&["add","focus.txt"]);
        git(dir,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit","-qm","base"]);let base=head(dir);
        git(dir,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","tag","-a","base-tag","-m","tag"]);
        git(dir,&["branch","merged"]);git(dir,&["update-ref","refs/remotes/origin/merged",&base]);
        git(dir,&["worktree","add","-qb","occupied",occupied.to_str().unwrap(),"HEAD"]);
        git(dir,&["checkout","--detach","base-tag"]);
        std::fs::write(dir.join("focus.txt"),b"detached first\n").unwrap();git(dir,&["add","focus.txt"]);
        git(dir,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit","-qm","detached first"]);let first=head(dir);
        std::fs::write(dir.join("focus.txt"),b"detached second\n").unwrap();git(dir,&["add","focus.txt"]);
        git(dir,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit","-qm","detached second"]);let tip=head(dir);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("detached open")};
        let before=snapshot(dir);let other_before=snapshot(&occupied);let q=review(&repo,"rescue","occupied",&base);
        let response=c.call(Action::Flow08Review(q.clone()));let Reply::Flow08Review(v)=response else{panic!("review {response:?}")};
        assert!(v.complete&&!v.write_allowed&&v.detached&&v.current_branch.is_empty()&&v.current_head_oid==tip);
        assert_eq!(v.local_uncontained_count,2);assert_eq!(v.uncontained_observed_count,2);
        assert_eq!(v.commits.iter().map(|x|x.oid.as_str()).collect::<std::collections::BTreeSet<_>>(),[tip.as_str(),first.as_str()].into_iter().collect());
        assert!(v.commits.iter().all(|r|!r.tag_contains&&!r.remote_tracking_contains&&!r.other_worktree_contains));
        assert_eq!(v.preserve_status,"name_available");assert_eq!(v.branch_status,"occupied");assert_eq!(v.branch_tip_oid,base);assert!(v.branch_merged_to_current);
        assert_eq!(v.occupied_worktrees.len(),1);let w=&v.occupied_worktrees[0];assert_eq!(w.branch,"refs/heads/occupied");assert_eq!(w.head_oid,base);assert!(!w.current_path&&!w.locked&&!w.prunable);
        assert_unchanged(&before,dir);assert_unchanged(&other_before,&occupied);
        // Actual prior private GD215 preserve rehearsal composes with the
        // exact observed tip; never claim source branch creation here.
        let rq=BranchProtectionQuery{tree_id:repo.tree_id.clone(),branch_name:"rescue".into(),expected_head_oid:tip.clone(),expected_tip_oid:tip.clone(),preserve_detached:true,rehearse:false,expected_lease:String::new()};
        let Reply::BranchProtection(r)=c.call(Action::BranchProtection(rq.clone()))else{panic!("preserve read")};assert_eq!(r.status,"ready");
        let Reply::BranchProtection(r)=c.call(Action::BranchProtection(BranchProtectionQuery{rehearse:true,expected_lease:r.lease,..rq}))else{panic!("preserve rehearsal")};
        assert_eq!(r.status,"rehearsed");assert!(r.private_ref_readback);assert_eq!(r.observed_tip_oid,tip);
        assert_unchanged(&before,dir);assert_unchanged(&other_before,&occupied);
        let Reply::Flow08Review(collision)=c.call(Action::Flow08Review(review(&repo,"main","","")))else{panic!("collision")};
        assert_eq!(collision.preserve_status,"name_collision");assert_unchanged(&before,dir);
        // Exact occupied raw key opens the registered linked worktree by
        // ordinary trusted read-only endpoint, not just display-name guessing.
        let response=c.call(Action::WorktreeOpen(WorktreeOpenQuery{tree_id:repo.tree_id.clone(),path_key:w.path_key.clone(),trusted:true,..Default::default()}));
        let Reply::Repository(linked)=response else{panic!("occupied route {response:?}")};
        assert_eq!(linked.repo_id,repo.repo_id);assert_ne!(linked.tree_id,repo.tree_id);assert_eq!(linked.head_ref,"refs/heads/occupied");
        assert_unchanged(&before,dir);assert_unchanged(&other_before,&occupied);
        assert!(matches!(c.call(Action::Flow08Review(q)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        // External fixture references first commit, showing local-uncontained
        // count is not a claim of no references or no recovery.
        git(dir,&["update-ref","refs/remotes/origin/detached-first",&first]);git(dir,&["tag","detached-first",&first]);
        let Reply::Repository(repo)=c.open(dir,true)else{panic!("detached reopen")};let before=snapshot(dir);
        let Reply::Flow08Review(v)=c.call(Action::Flow08Review(review(&repo,"rescue","merged",&base)))else{panic!("covered")};
        assert_eq!(v.local_uncontained_count,2);assert_eq!(v.uncontained_observed_count,1);
        let covered=v.commits.iter().find(|x|x.oid==first).unwrap();assert!(covered.remote_tracking_contains&&covered.tag_contains);
        let uncovered=v.commits.iter().find(|x|x.oid==tip).unwrap();assert!(!uncovered.remote_tracking_contains&&!uncovered.tag_contains);
        assert_eq!(v.branch_status,"merged_unoccupied");assert!(v.branch_merged_to_current);assert_unchanged(&before,dir);
        // Temporary detached operation is not a stable preservation scope.
        std::fs::write(dir.join(".git/BISECT_START"),b"main\n").unwrap();let interrupted=snapshot(dir);
        assert!(matches!(c.call(Action::Flow08Review(review(&repo,"rescue","",""))),Reply::Failure(f) if f.code==ErrorCode::Busy as i32));assert_unchanged(&interrupted,dir);
        std::fs::remove_file(dir.join(".git/BISECT_START")).unwrap();
        // Fixture actor, not GitDock, attaches a preservation branch to
        // model the next read-only review after an independently tested write.
        git(dir,&["switch","-c","rescue"]);let Reply::Repository(attached)=c.open(dir,true)else{panic!("attached open")};let before=snapshot(dir);
        let Reply::Flow08Review(v)=c.call(Action::Flow08Review(review(&attached,"","occupied",&base)))else{panic!("attached review")};
        assert!(!v.detached&&v.local_uncontained_count==0);assert_eq!(v.current_head_oid,tip);assert_eq!(v.branch_status,"occupied");
        assert_unchanged(&before,dir);assert_unchanged(&other_before,&occupied);
        let attached_query=review(&attached,"","merged",&base);
        git(dir,&["update-ref","refs/heads/merged",&tip,&base]);let before=snapshot(dir);
        assert!(matches!(c.call(Action::Flow08Review(attached_query)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&before,dir);
        assert_eq!(git(dir,&["rev-parse","refs/remotes/origin/merged"]),format!("{base}\n").as_bytes());assert_unchanged(&other_before,&occupied);
    }
}
