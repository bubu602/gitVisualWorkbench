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

/// Two ordered private candidates, not a source sequencer or recovery API.
/// Independent generated oracle uses a different temporary repository.
#[test]
fn ordered_cherry_private_pair_clean_second_conflict_and_stale_both_formats(){
    use sha2::Digest;
    for format in ["sha1","sha256"]{
        let r=workspace_fixture(format);let root=r.path();let cache=TempDir::new().unwrap();
        let resolve=|dir:&Path,spec:&str|String::from_utf8(git(dir,&["rev-parse","--verify",spec])).unwrap().trim().to_owned();
        std::fs::write(root.join("focus.txt"),b"base line\n").unwrap();git(root,&["add","focus.txt"]);git(root,&["commit","-qm","base"]);let base=oid(root);
        git(root,&["switch","-qc","cherry-source"]);
        std::fs::write(root.join("first.txt"),b"first source\n").unwrap();git(root,&["add","first.txt"]);git(root,&["commit","-qm","first source"]);let first=oid(root);
        std::fs::write(root.join("focus.txt"),b"second source\n").unwrap();git(root,&["commit","-qam","second source"]);let second=oid(root);
        git(root,&["switch","-q","main"]);std::fs::write(root.join("keep.txt"),b"target kept\n").unwrap();git(root,&["add","keep.txt"]);git(root,&["commit","-qm","clean target"]);let head=oid(root);
        git(root,&["switch","-qc","conflict-target"]);std::fs::write(root.join("focus.txt"),b"target conflict\n").unwrap();git(root,&["commit","-qam","conflict target"]);let conflict=oid(root);
        git(root,&["switch","-q","main"]);
        // The no-template selected Git may legitimately omit .git/info.
        // The disposable fixture explicitly exercises its actual absence;
        // never remove a nonempty, linked or unverified directory.
        let info=root.join(".git/info");
        #[cfg(target_os="linux")]{
            if let Ok(meta)=std::fs::symlink_metadata(&info){
                assert!(meta.is_dir()&&!meta.file_type().is_symlink());
                assert!(std::fs::read_dir(&info).unwrap().next().is_none());
                std::fs::remove_dir(&info).unwrap();
            }
            assert_eq!(std::fs::symlink_metadata(&info).unwrap_err().kind(),std::io::ErrorKind::NotFound);
        }
        let before=snapshot(root);
        let mut c=Client::in_temp(cache.path());c.hello();
        let Reply::Repository(repo)=c.open(root,true)else{panic!("open ordered source")};
        let q=CommitReplayQuery{tree_id:repo.tree_id,head_oid:head.clone(),ordered_commit_oids:vec![first.clone(),second.clone()],explicitly_preview_ordered_pair:true,..Default::default()};
        for malformed in [
            CommitReplayQuery{ordered_commit_oids:vec![first.clone(),first.clone()],..q.clone()},
            CommitReplayQuery{commit_oid:first.clone(),..q.clone()},
            CommitReplayQuery{explicitly_preview_ordered_pair:false,..q.clone()},
            CommitReplayQuery{ordered_commit_oids:vec![first.clone()],..q.clone()},
        ]{assert!(matches!(c.call(Action::CherryPickPreview(malformed)),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));}
        assert!(matches!(c.call(Action::RevertPreview(q.clone())),Reply::Failure(f) if f.code==ErrorCode::InvalidRequest as i32));
        let pinned=cfg!(target_os="linux")&&option_env!("GITDOCK_OWNED_GIT_SHA256")==Some(format!("{:x}",sha2::Sha256::digest(std::fs::read(executable()).unwrap())).as_str());
        if cfg!(target_os="linux")&&!pinned{assert!(std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_none());}
        if !pinned{
            assert!(matches!(c.call(Action::CherryPickPreview(q)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
            assert_unchanged(&before,root);continue;
        }
        assert!(matches!(c.call(Action::CherryPickPreview(CommitReplayQuery{ordered_commit_oids:vec![second.clone(),first.clone()],..q.clone()})),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        assert_unchanged(&before,root);
        #[cfg(target_os="linux")]{
            use std::os::unix::fs::PermissionsExt;
            let config=root.join(".git/config");let original=std::fs::read(&config).unwrap();
            let external=TempDir::new().unwrap();let include=external.path().join("only-generated-config");
            std::fs::write(&include,b"[user]\n name = generated external fixture\n").unwrap();
            let mut unsafe_config=original.clone();unsafe_config.extend_from_slice(format!("\n[include]\n path = {}\n",include.display()).as_bytes());
            std::fs::write(&config,&unsafe_config).unwrap();let unsafe_before=snapshot(root);
            assert!(matches!(c.call(Action::CherryPickPreview(q.clone())),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
            assert_unchanged(&unsafe_before,root);assert_eq!(std::fs::read(&include).unwrap(),b"[user]\n name = generated external fixture\n");
            std::fs::write(&config,&original).unwrap();assert_unchanged(&before,root);
            let lock=root.join(".git/config.lock");std::fs::write(&lock,b"foreign generated lock\n").unwrap();let locked=snapshot(root);
            assert!(matches!(c.call(Action::CherryPickPreview(q.clone())),Reply::Failure(f) if f.code==ErrorCode::Busy as i32));
            assert_unchanged(&locked,root);std::fs::remove_file(lock).unwrap();
            let leaf=root.join(".git/objects").join(&first[..2]).join(&first[2..]);let alias=external.path().join("foreign-hardlink");
            std::fs::hard_link(&leaf,&alias).unwrap();let linked=snapshot(root);
            assert!(matches!(c.call(Action::CherryPickPreview(q.clone())),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
            assert_unchanged(&linked,root);assert_eq!(std::fs::read(&alias).unwrap(),std::fs::read(&leaf).unwrap());std::fs::remove_file(alias).unwrap();
            let fanout=leaf.parent().unwrap();let mode=std::fs::metadata(fanout).unwrap().permissions().mode();
            std::fs::set_permissions(fanout,std::fs::Permissions::from_mode(mode|0o020)).unwrap();let shared=snapshot(root);
            assert!(matches!(c.call(Action::CherryPickPreview(q.clone())),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
            assert_unchanged(&shared,root);assert_eq!(std::fs::metadata(fanout).unwrap().permissions().mode(),mode|0o020);
            std::fs::set_permissions(fanout,std::fs::Permissions::from_mode(mode)).unwrap();
            assert_unchanged(&before,root);
        }
        let independent=TempDir::new().unwrap();let oracle=independent.path().join("oracle");
        git(independent.path(),&["clone","-q","--no-hardlinks",root.to_str().unwrap(),oracle.to_str().unwrap()]);
        git(&oracle,&["config","user.name","Independent Fixture"]);git(&oracle,&["config","user.email","independent@example.invalid"]);git(&oracle,&["config","core.autocrlf","false"]);git(&oracle,&["config","commit.gpgsign","false"]);
        git(&oracle,&["cherry-pick",&first]);let first_tree=resolve(&oracle,"HEAD^{tree}");
        git(&oracle,&["cherry-pick",&second]);let second_tree=resolve(&oracle,"HEAD^{tree}");
        let result=c.call(Action::CherryPickPreview(q.clone()));
        let Reply::CherryPickPreview(v)=result else{panic!("ordered clean pair: {result:?}")};
        assert!(v.ordered_private_preview_verified);assert_eq!(v.ordered_steps.len(),2);
        assert_eq!(v.head_oid,head);assert!(v.commit_oid.is_empty()&&!v.native_private_verified);
        let all=&v.ordered_steps;
        for (i,(old,parent,tree,key)) in [(&first,&base,&first_tree,b"first.txt".as_slice()),(&second,&first,&second_tree,b"focus.txt".as_slice())].into_iter().enumerate(){
            let step=&all[i];assert_eq!(&step.original_oid,old);assert_eq!(&step.original_parent_oid,parent);
            assert_eq!(&step.private_tree_oid,tree);assert_eq!(step.status,MergePreviewStatus::MergePreviewClean as i32);
            assert_eq!(step.entries.len(),1);assert_eq!(step.entries[0].path_key,key);assert!(step.conflict_stages.is_empty());
            assert_eq!(step.private_commit_oid.len(),head.len());assert_ne!(&step.private_commit_oid,old);
            assert_eq!(step.input_commit_oid,if i==0{head.clone()}else{all[0].private_commit_oid.clone()});
            assert!(!root.join(".git/objects").join(&step.private_commit_oid[..2]).join(&step.private_commit_oid[2..]).exists());
        }
        assert_unchanged(&before,root);
        assert_eq!(std::fs::symlink_metadata(&info).unwrap_err().kind(),std::io::ErrorKind::NotFound,"private review must not create optional info directory");
        #[cfg(target_os="linux")]{
            // Same native ordered pair with an actual empty ordinary info
            // directory still follows the present-directory identity check.
            std::fs::create_dir(&info).unwrap();let with_info=snapshot(root);
            let actual=c.call(Action::CherryPickPreview(q.clone()));
            let Reply::CherryPickPreview(with_info_result)=actual else{panic!("ordered clean pair with present info: {actual:?}")};
            assert_eq!(with_info_result,v,"optional empty info must not change the independently verified private pair");
            assert_unchanged(&with_info,root);
            let grafts=info.join("grafts");std::fs::write(&grafts,b"fixture graft marker, must not read or use\n").unwrap();
            let with_grafts=snapshot(root);
            assert!(matches!(c.call(Action::CherryPickPreview(q.clone())),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
            assert_unchanged(&with_grafts,root);std::fs::remove_file(&grafts).unwrap();std::fs::remove_dir(&info).unwrap();assert_unchanged(&before,root);
            std::fs::write(&info,b"foreign ordinary info file").unwrap();let wrong_type=snapshot(root);
            assert!(matches!(c.call(Action::CherryPickPreview(q.clone())),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
            assert_unchanged(&wrong_type,root);std::fs::remove_file(&info).unwrap();
            let outside=TempDir::new().unwrap();let sentinel=outside.path().join("foreign-info");
            std::fs::write(&sentinel,b"foreign linked file").unwrap();std::os::unix::fs::symlink(&sentinel,&info).unwrap();
            let linked=snapshot(root);
            assert!(matches!(c.call(Action::CherryPickPreview(q.clone())),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
            assert_unchanged(&linked,root);assert!(std::fs::symlink_metadata(&info).unwrap().file_type().is_symlink());
            assert_eq!(std::fs::read_link(&info).unwrap(),sentinel);assert_eq!(std::fs::read(&sentinel).unwrap(),b"foreign linked file");
            std::fs::remove_file(&info).unwrap();assert_unchanged(&before,root);
            // A directory symlink cannot be safely walked by the fixture's
            // file-byte snapshot; verify the actual link and external byte
            // seal independently, then compare all original source paths.
            let outside_before=snapshot(outside.path());
            std::os::unix::fs::symlink(outside.path(),&info).unwrap();
            let meta=std::fs::symlink_metadata(&info).unwrap();
            use std::os::unix::fs::MetadataExt;
            let exact_link=(meta.dev(),meta.ino());
            assert!(matches!(c.call(Action::CherryPickPreview(q.clone())),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
            let after=std::fs::symlink_metadata(&info).unwrap();
            assert!(after.file_type().is_symlink());assert_eq!((after.dev(),after.ino()),exact_link);
            assert_eq!(std::fs::read_link(&info).unwrap(),outside.path());
            assert_unchanged(&outside_before,outside.path());
            std::fs::remove_file(&info).unwrap();assert_unchanged(&before,root);
        }
        git(root,&["switch","-q","conflict-target"]);let before=snapshot(root);
        assert!(matches!(c.call(Action::CherryPickPreview(q.clone())),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::Repository(repo)=c.open(root,true)else{panic!("open conflict target")};
        let q=CommitReplayQuery{tree_id:repo.tree_id,head_oid:conflict.clone(),..q};
        git(&oracle,&["switch","-q","--detach",&conflict]);git(&oracle,&["cherry-pick",&first]);let conflict_first_tree=resolve(&oracle,"HEAD^{tree}");
        let result=c.call(Action::CherryPickPreview(q));
        let Reply::CherryPickPreview(v)=result else{panic!("ordered second conflict: {result:?}")};
        assert!(v.ordered_private_preview_verified);assert_eq!(v.ordered_steps.len(),2);
        let a=&v.ordered_steps[0];let b=&v.ordered_steps[1];
        assert_eq!(a.status,MergePreviewStatus::MergePreviewClean as i32);assert_eq!(a.private_tree_oid,conflict_first_tree);
        assert_eq!(a.original_oid,first);assert_eq!(b.original_oid,second);assert_eq!(b.input_commit_oid,a.private_commit_oid);
        assert_eq!(b.status,MergePreviewStatus::MergePreviewConflict as i32);assert!(b.private_tree_oid.is_empty()&&b.private_commit_oid.is_empty());
        assert_eq!(b.entries.len(),1);assert_eq!(b.entries[0].path_key,b"focus.txt");assert_eq!(b.conflict_stages.len(),3);
        for (i,commit) in [&first,&conflict,&second].into_iter().enumerate(){
            let stage=&b.conflict_stages[i];assert_eq!(stage.stage,(i+1)as u32);assert_eq!(stage.mode,0o100644);
            assert_eq!(stage.path_key,b"focus.txt");assert_eq!(stage.oid,resolve(root,&format!("{commit}:focus.txt")));
        }
        assert!(!root.join(".git/objects").join(&a.private_commit_oid[..2]).join(&a.private_commit_oid[2..]).exists());
        assert_unchanged(&before,root);
        // Actual generated packed-only repository remains intentionally
        // unsupported, not silently copied through the old maintenance path.
        git(root,&["repack","-ad"]);let packed_before=snapshot(root);
        let Reply::Repository(repo)=c.open(root,true)else{panic!("open generated packed source")};
        let query=CommitReplayQuery{tree_id:repo.tree_id,head_oid:conflict.clone(),ordered_commit_oids:vec![first.clone(),second.clone()],explicitly_preview_ordered_pair:true,..Default::default()};
        assert!(matches!(c.call(Action::CherryPickPreview(query)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32));
        assert_unchanged(&packed_before,root);
    }
}
