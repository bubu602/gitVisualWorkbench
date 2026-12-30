use super::*;
use gitdock_core::pb::{CommitReplayQuery,MergePreviewStatus,MergePreviewChange};

#[test]
fn commit_replay_explicit_base_and_direction_are_read_only() {
    for fmt in ["sha1","sha256"]{
        let r=workspace_fixture(fmt);let root=r.path();let cache=TempDir::new().unwrap();
        std::fs::write(root.join("file"),"base\n").unwrap();git(root,&["add","file"]);git(root,&["commit","-qm","base"]);let base=oid(root);
        git(root,&["switch","-qc","source"]);
        std::fs::write(root.join("file"),"change\n").unwrap();git(root,&["commit","-qam","change"]);let source=oid(root);
        git(root,&["switch","-q","main"]);std::fs::write(root.join("unrelated"),"keep\n").unwrap();
        git(root,&["add","unrelated"]);git(root,&["commit","-qm","different head"]);let head=oid(root);
        let mut c=Client::in_temp(cache.path());c.hello();
        let Reply::Repository(repo)=c.open(root,true) else{panic!("open")};
        let q=CommitReplayQuery{tree_id:repo.tree_id.clone(),head_oid:head.clone(),commit_oid:source.clone(),..Default::default()};
        let before=snapshot(root);
        let Reply::CherryPickPreview(p)=c.call(Action::CherryPickPreview(q.clone())) else{panic!("pick")};
        assert_eq!(p.status,MergePreviewStatus::MergePreviewClean as i32);
        assert_eq!(p.parent_oid,base);assert_eq!(p.total,1);assert_eq!(p.entries[0].path_key,b"file");
        assert_eq!(p.entries[0].kind,MergePreviewChange::MergeChangeModified as i32);
        let Reply::RevertPreview(p)=c.call(Action::RevertPreview(q.clone())) else{panic!("revert empty")};
        assert_eq!(p.status,MergePreviewStatus::MergePreviewClean as i32);assert_eq!(p.total,0);
        let mut root_q=q.clone();root_q.commit_oid=base.clone();
        assert!(matches!(c.call(Action::CherryPickPreview(root_q)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        assert_eq!(snapshot(root),before);
        git(root,&["switch","-q","source"]);
        assert!(matches!(c.call(Action::RevertPreview(q)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::Repository(repo)=c.open(root,true) else{panic!("reopen")};
        let q=CommitReplayQuery{tree_id:repo.tree_id,head_oid:source.clone(),commit_oid:source.clone(),..Default::default()};
        let before=snapshot(root);
        let Reply::RevertPreview(p)=c.call(Action::RevertPreview(q.clone())) else{panic!("revert")};
        assert_eq!(p.status,MergePreviewStatus::MergePreviewClean as i32);assert_eq!(p.total,1);
        let Reply::CherryPickPreview(p)=c.call(Action::CherryPickPreview(q)) else{panic!("pick empty")};
        assert_eq!(p.total,0);assert_eq!(snapshot(root),before);
        git(root,&["switch","-q","main"]);std::fs::write(root.join("file"),"conflict\n").unwrap();
        git(root,&["commit","-qam","conflict"]);let head=oid(root);
        let Reply::Repository(repo)=c.open(root,true) else{panic!("reopen")};
        let q=CommitReplayQuery{tree_id:repo.tree_id,head_oid:head,commit_oid:source,..Default::default()};
        let before=snapshot(root);
        for action in [Action::CherryPickPreview(q.clone()),Action::RevertPreview(q)]{
            let p=match c.call(action){Reply::CherryPickPreview(p)|Reply::RevertPreview(p)=>p,_=>panic!("conflict")};
            assert_eq!(p.status,MergePreviewStatus::MergePreviewConflict as i32);
            assert_eq!(p.entries[0].path_key,b"file");
        }assert_eq!(snapshot(root),before);
    }
}

#[test]
fn commit_replay_rejects_merge_large_shallow_and_invalid_head(){
    let r=workspace_fixture("sha256");let root=r.path();let cache=TempDir::new().unwrap();
    git(root,&["commit","--allow-empty","-qm","base"]);let base=oid(root);git(root,&["branch","side"]);
    git(root,&["commit","--allow-empty","-qm","main"]);git(root,&["switch","-q","side"]);
    git(root,&["commit","--allow-empty","-qm","side"]);git(root,&["switch","-q","main"]);
    git(root,&["merge","--no-ff","-qm","merge","side"]);let merge=oid(root);
    let mut c=Client::in_temp(cache.path());c.hello();
    let Reply::Repository(repo)=c.open(root,true) else{panic!("open")};
    let q=CommitReplayQuery{tree_id:repo.tree_id,head_oid:merge.clone(),commit_oid:merge.clone(),..Default::default()};
    assert!(matches!(c.call(Action::RevertPreview(q.clone())),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
    let mut invalid=q;invalid.head_oid=base.clone();
    assert!(matches!(c.call(Action::RevertPreview(invalid)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
    std::fs::write(root.join("large"),vec![0u8;2*1024*1024+1]).unwrap();git(root,&["add","large"]);git(root,&["commit","-qm","large"]);let large=oid(root);
    let Reply::Repository(repo)=c.open(root,true) else{panic!("open")};
    let q=CommitReplayQuery{tree_id:repo.tree_id,head_oid:large.clone(),commit_oid:large,..Default::default()};
    assert!(matches!(c.call(Action::CherryPickPreview(q.clone())),Reply::Failure(f) if f.code==ErrorCode::ResourceLimit as i32));
    std::fs::write(root.join(".git/shallow"),format!("{base}\n")).unwrap();
    let Reply::Repository(repo)=c.open(root,true) else{panic!("open shallow")};
    let q=CommitReplayQuery{tree_id:repo.tree_id,..q};
    assert!(matches!(c.call(Action::RevertPreview(q)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
}
