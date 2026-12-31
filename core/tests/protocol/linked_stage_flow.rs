use super::*;
use gitdock_core::pb::{LinkedStagePreviewQuery,LinkedStageGuardQuery,StageEdit,WorktreeOpenQuery,WorktreeListQuery,WriteOccupancyQuery,WriteOccupancyState as Lock,StagedQuery,StagedPreviewQuery,ErrorCode};
fn failure_is(r:Reply,code:ErrorCode){let Reply::Failure(f)=r else{panic!("expected failure {r:?}")};assert_eq!(f.code,code as i32,"{f:?}");assert!(!f.message.contains("LOCK_PRIVATE_TOKEN"));assert!(!f.message.contains("flow secret"));}
#[test]
fn linked_stage_flow09_actual_two_worktrees_lock_switch_stale_both_formats(){
    for format in ["sha1","sha256"]{
        let common=TempDir::new().unwrap();let root=common.path();let sites=TempDir::new().unwrap();let a=sites.path().join("flow-a");let b=sites.path().join("flow-b");
        git(root,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
        for(k,v)in[("core.autocrlf","false"),("core.ignorecase","false"),("core.filemode","true")]{git(root,&["config",k,v]);}
        std::fs::write(root.join("focus.txt"),b"head first\nkeep\nhead second\n").unwrap();git(root,&["add","focus.txt"]);
        git(root,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit","-qm","fixture"]);
        git(root,&["worktree","add","-qb","flow-a",a.to_str().unwrap()]);git(root,&["worktree","add","-qb","flow-b",b.to_str().unwrap()]);
        std::fs::write(a.join("focus.txt"),b"A index first\nkeep\nA index second\n").unwrap();git(&a,&["add","focus.txt"]);
        std::fs::write(a.join("focus.txt"),b"A live first\nkeep\nA live second\n").unwrap();
        std::fs::write(b.join("focus.txt"),b"B independent index\n").unwrap();git(&b,&["add","focus.txt"]);
        std::fs::write(b.join("focus.txt"),b"B independent live\n").unwrap();
        let snapshot_all=||[snapshot(root),snapshot(&a),snapshot(&b)];
        let initial=snapshot_all();
        let mut c=Client::new();c.hello();let Reply::Repository(main)=c.open(root,true)else{panic!("main open")};
        // The API accepts the exact opaque key from native Git's worktree inventory,
        // not a locally reconstructed filesystem path (Windows canonicalize adds a
        // verbatim prefix and uses backslashes). Check actual directory and branch
        // independently before forwarding the selected record, just like desktop.
        let switch=|c:&mut Client,tree:&str,path:&Path,branch:&str|{
            let Reply::WorktreeList(list)=c.call(Action::WorktreeList(WorktreeListQuery{tree_id:tree.into(),..Default::default()}))else{panic!("registered worktree inventory")};
            let mut matches=list.entries.iter().filter(|e|e.branch==branch);
            let entry=matches.next().expect("selected exact registered branch");assert!(matches.next().is_none());
            let actual=Path::new(std::str::from_utf8(&entry.path_key).unwrap()).canonicalize().unwrap();
            assert_eq!(actual,path.canonicalize().unwrap());assert!(!entry.bare&&!entry.prunable&&!entry.locked);
            c.call(Action::WorktreeOpen(WorktreeOpenQuery{tree_id:tree.into(),path_key:entry.path_key.clone(),trusted:true,..Default::default()}))
        };
        let response=switch(&mut c,&main.tree_id,&a,"refs/heads/flow-a");let Reply::Repository(ra)=response else{panic!("A open {response:?}")};
        assert_eq!(ra.repo_id,main.repo_id);assert_ne!(ra.tree_id,main.tree_id);
        let Reply::Staged(sa)=c.call(Action::Staged(StagedQuery{tree_id:ra.tree_id.clone()}))else{panic!("A staged")};assert_eq!(sa.files.len(),1);
        let preview=|tree:&str|Action::LinkedStagePreview(LinkedStagePreviewQuery{tree_id:tree.into(),path_key:b"focus.txt".to_vec(),explicitly_read_selected:true});
        let response=c.call(preview(&ra.tree_id));
        if !cfg!(target_os="linux"){failure_is(response,ErrorCode::Unsupported);assert_eq!(snapshot_all(),initial);continue;}
        let Reply::LinkedStagePreview(p)=response else{panic!("A preview {response:?}")};
        assert!(p.raw_only&&!p.execution_allowed&&p.total_rows==4&&p.lines.len()==4&&p.index_oid==sa.files[0].new_oid);
        let chosen=p.lines.iter().filter(|r|r.source_line==1).map(|r|StageEdit{hunk:r.hunk,added:r.added,ordinal:r.ordinal}).collect::<Vec<_>>();
        assert_eq!(chosen.len(),2);
        let request=LinkedStageGuardQuery{tree_id:ra.tree_id.clone(),path_key:p.path_key,preview_id:p.preview_id,total_rows:p.total_rows,selected:chosen,explicitly_request_stage:true,confirm_masked_rows:false};
        assert_eq!(snapshot_all(),initial);
        // Test process is the separate controlled holder relative to the
        // core subprocess. Exclusive creation and live handle until release.
        let lock=PathBuf::from(&ra.git_dir).join("index.lock");assert_ne!(lock,root.join(".git/index.lock"));
        let mut external=std::fs::OpenOptions::new().write(true).create_new(true).open(&lock).unwrap();external.write_all(b"LOCK_PRIVATE_TOKEN=flow secret").unwrap();external.sync_all().unwrap();
        let locked=snapshot_all();
        failure_is(c.call(Action::LinkedStageGuard(request.clone())),ErrorCode::Busy);
        let Reply::WriteOccupancy(v)=c.call(Action::WriteOccupancy(WriteOccupancyQuery{tree_id:ra.tree_id.clone()}))else{panic!("A lock")};
        assert_eq!(v.state,Lock::Present as i32);assert!(v.regular_lock_file);assert_eq!(snapshot_all(),locked);
        failure_is(c.call(Action::LinkedStageGuard(request.clone())),ErrorCode::StaleContext);
        let response=switch(&mut c,&ra.tree_id,&b,"refs/heads/flow-b");let Reply::Repository(rb)=response else{panic!("B open {response:?}")};
        assert_eq!(rb.repo_id,ra.repo_id);assert_ne!(rb.tree_id,ra.tree_id);
        let Reply::Staged(sb)=c.call(Action::Staged(StagedQuery{tree_id:rb.tree_id.clone()}))else{panic!("B staged")};
        assert_eq!(sb.files.len(),1);assert_ne!(sb.files[0].new_oid,sa.files[0].new_oid);assert_ne!(sb.snapshot_id,sa.snapshot_id);
        let response=c.call(Action::StagedPreview(StagedPreviewQuery{tree_id:rb.tree_id.clone(),staged_snapshot_id:sb.snapshot_id,path_key:b"focus.txt".to_vec(),offset:0,limit:200,snapshot_id:String::new()}));
        let Reply::StagedPreview(view)=response else{panic!("B staged preview {response:?}")};let rows=view.page.unwrap().lines;
        assert!(rows.iter().any(|line|line.display_text.contains("B independent index"))&&!rows.iter().any(|line|line.display_text.contains("A index")));
        let Reply::WriteOccupancy(v)=c.call(Action::WriteOccupancy(WriteOccupancyQuery{tree_id:rb.tree_id.clone()}))else{panic!("B lock")};assert_eq!(v.state,Lock::Absent as i32);
        failure_is(c.call(Action::LinkedStageGuard(request.clone())),ErrorCode::StaleContext);assert_eq!(snapshot_all(),locked);
        let b_meta=PathBuf::from(&rb.git_dir);let b_before=snapshot(&b_meta);
        // Only the external fixture actor releases A's lock and writes A.
        drop(external);std::fs::remove_file(&lock).unwrap();
        std::fs::write(a.join("focus.txt"),b"A external new staged\nkeep\nA changed second\n").unwrap();git(&a,&["add","focus.txt"]);
        std::fs::write(a.join("focus.txt"),b"A external new live\nkeep\nA extra live\n").unwrap();
        let changed=snapshot_all();assert_eq!(changed[2],initial[2]);assert_eq!(snapshot(&b_meta),b_before);
        let Reply::Repository(ra2)=switch(&mut c,&rb.tree_id,&a,"refs/heads/flow-a")else{panic!("A reopen")};assert_eq!(ra2.tree_id,ra.tree_id);
        let Reply::WriteOccupancy(v)=c.call(Action::WriteOccupancy(WriteOccupancyQuery{tree_id:ra2.tree_id.clone()}))else{panic!("released")};assert_eq!(v.state,Lock::Absent as i32);
        failure_is(c.call(Action::LinkedStageGuard(request)),ErrorCode::StaleContext);assert_eq!(snapshot_all(),changed);
        let response=c.call(preview(&ra2.tree_id));let Reply::LinkedStagePreview(n)=response else{panic!("new preview {response:?}")};
        assert_ne!(n.preview_id,p.preview_id);assert_ne!(n.index_oid,p.index_oid);
        let row=n.lines.iter().find(|r|r.source_line==1).unwrap();
        failure_is(c.call(Action::LinkedStageGuard(LinkedStageGuardQuery{tree_id:ra2.tree_id,path_key:n.path_key,preview_id:n.preview_id,total_rows:n.total_rows,
            selected:vec![StageEdit{hunk:row.hunk,added:row.added,ordinal:row.ordinal}],explicitly_request_stage:true,confirm_masked_rows:false})),ErrorCode::Unsupported);
        assert_eq!(snapshot_all(),changed);assert_eq!(snapshot(&b_meta),b_before);assert!(!lock.exists());
    }
}
