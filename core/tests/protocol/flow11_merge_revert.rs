// FLOW-11 partial: all source writes below are explicit test-fixture Git
// commands. GitDock only observes or constructs an isolated candidate. In
// particular, ambiguous merge revert remains refused. Explicit selection
// only permits an independent private candidate on the pinned Linux path.
use super::*;
use sha2::Digest;
use gitdock_core::pb::{
    CommitReplayQuery, CommitReviewQuery, CommitReviewIssueKind, IndexConflictQuery,
    IndexInspectQuery, MergePreviewQuery, MergePreviewStatus, MergeStrategyQuery,
    MergeStrategyMode, UndoPreflightQuery, UndoSourceKind,
};

fn native_failure(dir: &Path, args: &[&str]) {
    let mut cmd = Command::new(executable());
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
            cmd.env_remove(key);
        }
    }
    let out = cmd.current_dir(dir)
        .args(["-c","maintenance.auto=false","-c","gc.auto=0"])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM","1")
        .env("GIT_CONFIG_GLOBAL",if cfg!(windows) {"NUL"} else {"/dev/null"})
        .env("GIT_OPTIONAL_LOCKS","0").output().unwrap();
    assert!(!out.status.success(), "fixture negative operation unexpectedly succeeded");
}
fn resolve(dir: &Path, rev: &str) -> String {
    String::from_utf8(git(dir,&["rev-parse",rev])).unwrap().trim().to_owned()
}
fn parents(dir: &Path, rev: &str) -> Vec<String> {
    String::from_utf8(git(dir,&["show","-s","--format=%P",rev])).unwrap()
        .split_whitespace().map(str::to_owned).collect()
}

#[test]
fn flow11_real_merge_candidate_review_and_published_merge_revert_boundary_both_formats() {
    for format in ["sha1","sha256"] {
        let fixture=workspace_fixture(format); let dir=fixture.path();
        let transport=TempDir::new().unwrap(); let published=transport.path();
        git(published,&["init","-q","--bare","--template=",&format!("--object-format={format}")]);
        std::fs::write(dir.join("focus.txt"),b"base\n").unwrap();
        git(dir,&["add","focus.txt"]);git(dir,&["commit","-qm","base"]);
        let base=oid(dir);git(dir,&["branch","side"]);
        std::fs::write(dir.join("focus.txt"),b"target\n").unwrap();
        git(dir,&["commit","-qam","target"]);let target=oid(dir);
        let target_tree=resolve(dir,"HEAD^{tree}");
        git(dir,&["switch","-q","side"]);
        std::fs::write(dir.join("focus.txt"),b"source\n").unwrap();
        git(dir,&["commit","-qam","source"]);let source=oid(dir);
        git(dir,&["switch","-q","main"]);
        let mut c=Client::new();c.hello();
        let Reply::Repository(r)=c.open(dir,true)else{panic!("open divergent fixture")};
        let before=snapshot(dir);
        let Reply::MergePreview(preview)=c.call(Action::MergePreview(MergePreviewQuery{
            tree_id:r.tree_id.clone(),left_oid:target.clone(),right_oid:source.clone(),..Default::default()}))else{panic!("actual merge preview")};
        assert_eq!(preview.status,MergePreviewStatus::MergePreviewConflict as i32);
        assert_eq!(preview.base_oid,base);assert_eq!(preview.total,1);
        assert_eq!(preview.entries[0].path_key,b"focus.txt");
        assert!(preview.result_tree_oid.is_empty());
        let Reply::MergeStrategy(plan)=c.call(Action::MergeStrategy(MergeStrategyQuery{
            tree_id:r.tree_id,target_oid:target.clone(),source_oids:vec![source.clone()],
            mode:MergeStrategyMode::MergeStrategyOrt as i32,subtree_prefix:String::new()
        }))else{panic!("actual private strategy")};
        assert!(!plan.complete);assert_eq!(plan.steps.len(),1);
        assert_eq!(plan.steps[0].status,"conflict_stop");
        assert!(plan.steps[0].private_commit_oid.is_empty());
        assert_unchanged(&before,dir);

        // Real external merge in this throwaway repository, never an application
        // write. Verify the true conflict marker and staged object identities.
        native_failure(dir,&["merge","--no-ff","--no-edit","side"]);
        assert_eq!(resolve(dir,"MERGE_HEAD"),source);assert_eq!(oid(dir),target);
        let Reply::Repository(r)=c.open(dir,true)else{panic!("open actual paused merge")};
        let paused=snapshot(dir);
        let inspect=IndexInspectQuery{tree_id:r.tree_id.clone(),path_prefix:b"focus.txt".to_vec(),conflicts_only:true};
        let Reply::IndexInspect(index)=c.call(Action::IndexInspect(inspect))else{panic!("actual index conflict")};
        assert_eq!(index.rows.len(),1);
        let q=IndexConflictQuery{tree_id:r.tree_id.clone(),snapshot_id:index.snapshot_id,path_key:b"focus.txt".to_vec(),..Default::default()};
        let Reply::IndexConflict(sides)=c.call(Action::IndexConflict(q.clone()))else{panic!("three staged sides")};
        assert_eq!(sides.sequence,"merge");assert!(sides.can_edit);assert_eq!(sides.sides.len(),3);
        for (i,rev) in [base.as_str(),target.as_str(),source.as_str()].iter().enumerate(){
            assert_eq!(sides.sides[i].stage,(i+1)as u32);
            assert_eq!(sides.sides[i].oid,resolve(dir,&format!("{rev}:focus.txt")));
        }
        let draft=b"explicit manual resolution\n";
        let Reply::IndexConflict(candidate)=c.call(Action::IndexConflict(IndexConflictQuery{
            check_draft:true,draft:draft.to_vec(),..q.clone()
        }))else{panic!("private resolution candidate")};
        assert_eq!(candidate.candidate_oid.len(),if format=="sha1"{40}else{64});
        assert!(!dir.join(".git/objects").join(&candidate.candidate_oid[..2]).join(&candidate.candidate_oid[2..]).exists());
        assert_unchanged(&paused,dir);
        // External choice matches the reviewed candidate exactly.
        std::fs::write(dir.join("focus.txt"),draft).unwrap();git(dir,&["add","focus.txt"]);
        assert_eq!(resolve(dir,":focus.txt"),candidate.candidate_oid);
        let staged_external=snapshot(dir);
        assert!(matches!(c.call(Action::IndexConflict(q)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_unchanged(&staged_external,dir);
        let Reply::Staged(staged)=c.call(Action::Staged(StagedQuery{tree_id:r.tree_id.clone()}))else{panic!("staged resolution")};
        assert_eq!(staged.files.len(),1);assert_eq!(staged.files[0].new_oid,candidate.candidate_oid);
        let Reply::CommitReview(review)=c.call(Action::CommitReview(CommitReviewQuery{
            tree_id:r.tree_id,staged_snapshot_id:staged.snapshot_id,message:"fixture merge".into()
        }))else{panic!("review staged merge")};
        assert_eq!(review.head_oid,target);assert_eq!(review.file_count,1);
        assert!(review.issues.iter().any(|v|v.kind==CommitReviewIssueKind::CommitReviewSequence as i32));
        assert_unchanged(&staged_external,dir);
        git(dir,&["commit","-qm","fixture merge"]);let merge=oid(dir);
        assert_eq!(parents(dir,&merge),vec![target.clone(),source.clone()]);
        assert_eq!(resolve(dir,"HEAD:focus.txt"),candidate.candidate_oid);
        // Only the disposable local bare fixture is the publication target.
        // No user remotes, service, credentials, or network involved.
        git(dir,&["remote","add","origin",published.to_str().unwrap()]);
        git(dir,&["push","-q","origin","refs/heads/main:refs/heads/main"]);
        assert_eq!(resolve(published,"refs/heads/main"),merge);
        assert_eq!(resolve(dir,"refs/remotes/origin/main"),merge);
        let remote_before=snapshot(published);
        let Reply::Repository(r)=c.open(dir,true)else{panic!("open published merge")};
        let before=snapshot(dir);
        let Reply::Detail(detail)=c.call(Action::Detail(Detail{
            tree_id:r.tree_id.clone(),oid:merge.clone(),base_oid:target.clone()
        }))else{panic!("review exact merge parent")};
        assert_eq!(detail.revision.unwrap().parents,vec![target.clone(),source.clone()]);
        assert_eq!(detail.base_oid,target);
        let replay=CommitReplayQuery{tree_id:r.tree_id.clone(),head_oid:merge.clone(),commit_oid:merge.clone(),..Default::default()};
        assert!(matches!(c.call(Action::RevertPreview(replay.clone())),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        let explicit=|index:u32,parent:&str|CommitReplayQuery{mainline_index:index,mainline_parent_oid:parent.into(),explicitly_selected_mainline:true,..replay.clone()};
        assert!(matches!(c.call(Action::CherryPickPreview(explicit(1,&target))),Reply::Failure(_)));
        assert!(matches!(c.call(Action::RevertPreview(CommitReplayQuery{explicitly_selected_mainline:false,..explicit(1,&target)})),Reply::Failure(_)));
        let pinned=cfg!(target_os="linux")&&option_env!("GITDOCK_OWNED_GIT_SHA256")==Some(format!("{:x}",sha2::Sha256::digest(std::fs::read(executable()).unwrap())).as_str());
        if cfg!(target_os="linux")&&!pinned{assert!(std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_none());}
        if pinned{
            assert!(matches!(c.call(Action::RevertPreview(explicit(1,&source))),Reply::Failure(_)));
            for (index,parent) in [(1,&target),(2,&source)]{
                let result=c.call(Action::RevertPreview(explicit(index,parent)));
                let Reply::RevertPreview(v)=result else{panic!("explicit native private mainline {index}: {result:?}")};
                assert!(v.native_private_verified);assert_eq!(v.status,MergePreviewStatus::MergePreviewClean as i32);
                assert_eq!(v.mainline_index,index);assert_eq!(&v.parent_oid,parent);
                assert_eq!(v.candidate_tree_oid,resolve(dir,&format!("{parent}^{{tree}}")));
                assert!(!v.private_commit_oid.is_empty());assert!(v.conflict_stages.is_empty());
                assert!(!dir.join(".git/objects").join(&v.private_commit_oid[..2]).join(&v.private_commit_oid[2..]).exists());
                assert_unchanged(&before,dir);assert_unchanged(&remote_before,published);
            }
        }else{assert!(matches!(c.call(Action::RevertPreview(explicit(1,&target))),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));}

        assert!(matches!(c.call(Action::UndoPreflight(UndoPreflightQuery{
            tree_id:r.tree_id,kind:UndoSourceKind::Commit as i32,head_oid:merge.clone(),commit_oid:merge.clone(),expected_digest:String::new()
        })),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        assert_unchanged(&before,dir);assert_unchanged(&remote_before,published);
        // Ambiguous native revert is refused; explicitly selected mainline 1
        // generates a new inverse commit and leaves the published ref untouched.
        native_failure(dir,&["revert","--no-edit",&merge]);assert_eq!(oid(dir),merge);
        assert!(!dir.join(".git/REVERT_HEAD").exists());
        git(dir,&["revert","--no-edit","-m","1",&merge]);let inverse=oid(dir);
        assert_ne!(inverse,merge);assert_eq!(parents(dir,&inverse),vec![merge.clone()]);
        assert_eq!(resolve(dir,"HEAD^{tree}"),target_tree);
        assert_eq!(resolve(published,"refs/heads/main"),merge);
        assert_eq!(resolve(dir,"refs/remotes/origin/main"),merge);
        assert_unchanged(&remote_before,published);

        // A second external branch retains the published merge and diverges.
        // Its inverse conflicts. The app can observe a revert-specific index,
        // but cannot continue or abort the ordinary source operation.
        git(dir,&["switch","-qc","revert-conflict",&merge]);
        std::fs::write(dir.join("focus.txt"),b"later divergent edit\n").unwrap();
        git(dir,&["commit","-qam","later"]);let later=oid(dir);

        if pinned{
            let Reply::Repository(r)=c.open(dir,true)else{panic!("open later source")};
            let before=snapshot(dir);
            let query=CommitReplayQuery{tree_id:r.tree_id,head_oid:later.clone(),commit_oid:merge.clone(),mainline_index:1,mainline_parent_oid:target.clone(),explicitly_selected_mainline:true,..Default::default()};
            let result=c.call(Action::RevertPreview(query.clone()));
            let Reply::RevertPreview(v)=result else{panic!("private mainline conflict: {result:?}")};
            assert!(v.native_private_verified);assert_eq!(v.status,MergePreviewStatus::MergePreviewConflict as i32);
            assert!(v.candidate_tree_oid.is_empty()&&v.private_commit_oid.is_empty());assert_eq!(v.conflict_stages.len(),3);
            for (i,commit) in [&merge,&later,&target].iter().enumerate(){
                assert_eq!(v.conflict_stages[i].stage,(i+1)as u32);assert_eq!(v.conflict_stages[i].path_key,b"focus.txt");
                assert_eq!(v.conflict_stages[i].oid,resolve(dir,&format!("{commit}:focus.txt")));
            }
            assert_unchanged(&before,dir);assert_unchanged(&remote_before,published);
            assert!(matches!(c.call(Action::RevertPreview(CommitReplayQuery{head_oid:merge.clone(),..query})),Reply::Failure(_)));
        }
        native_failure(dir,&["revert","--no-edit","-m","1",&merge]);
        assert_eq!(resolve(dir,"REVERT_HEAD"),merge);assert_eq!(oid(dir),later);
        assert!(!dir.join(".git/MERGE_HEAD").exists());
        let Reply::Repository(r)=c.open(dir,true)else{panic!("open paused revert")};
        let before=snapshot(dir);
        let Reply::IndexInspect(index)=c.call(Action::IndexInspect(IndexInspectQuery{
            tree_id:r.tree_id.clone(),path_prefix:b"focus.txt".to_vec(),conflicts_only:true
        }))else{panic!("revert index observation")};
        let Reply::IndexConflict(v)=c.call(Action::IndexConflict(IndexConflictQuery{
            tree_id:r.tree_id,snapshot_id:index.snapshot_id,path_key:b"focus.txt".to_vec(),..Default::default()
        }))else{panic!("revert conflict observation")};
        assert_eq!(v.sequence,"revert");assert_eq!(v.sides.len(),3);
        assert_eq!(v.sides[0].oid,resolve(dir,&format!("{merge}:focus.txt")));
        assert_eq!(v.sides[1].oid,resolve(dir,&format!("{later}:focus.txt")));
        assert_eq!(v.sides[2].oid,resolve(dir,&format!("{target}:focus.txt")));
        assert_unchanged(&before,dir);assert_unchanged(&remote_before,published);
        git(dir,&["revert","--abort"]);
        assert_eq!(oid(dir),later);assert!(!dir.join(".git/REVERT_HEAD").exists());
        assert_eq!(std::fs::read(dir.join("focus.txt")).unwrap(),b"later divergent edit\n");
        assert_unchanged(&remote_before,published);c.close_cleanly();
    }
}
