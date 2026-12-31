use super::*;
fn fixture_input(dir:&Path,args:&[&str],input:&[u8])->Vec<u8>{
    let mut command=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){command.env_remove(k);}}
    let mut child=command.current_dir(dir).args(args).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();let out=child.wait_with_output().unwrap();assert!(out.status.success());out.stdout
}
fn fixture_blob(dir:&Path,bytes:&[u8])->String{String::from_utf8(fixture_input(dir,&["hash-object","-w","--stdin"],bytes)).unwrap().trim().into()}
fn git_id(dir:&Path,args:&[&str])->String{String::from_utf8(git(dir,args)).unwrap().trim().into()}
#[test]
fn private_index_read_write_mode_and_exports_real_protocol_both_formats(){
    use gitdock_core::pb::{IndexObjectQuery,PrivateExportQuery};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::write(dir.join("focus.txt"),b"head\n").unwrap();
        git(dir,&["add","focus.txt"]);git(dir,&["commit","-qm","base"]);
        let base_tree=git_id(dir,&["rev-parse","HEAD^{tree}"]);let base_blob=git_id(dir,&["rev-parse","HEAD:focus.txt"]);
        std::fs::write(dir.join("focus.txt"),b"staged\n").unwrap();git(dir,&["add","focus.txt"]);
        let staged_blob=git_id(dir,&["rev-parse",":focus.txt"]);std::fs::write(dir.join("focus.txt"),b"live\n").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let req=|mode:&str|IndexObjectQuery{tree_id:repo.tree_id.clone(),mode:mode.into(),..Default::default()};
        let before=snapshot(dir);
        let Reply::IndexObject(v)=c.call(Action::IndexObject(IndexObjectQuery{tree_oid:base_tree.clone(),..req("read_tree")}))else{panic!("read-tree")};
        assert_eq!(v.status,"loaded_private");assert_eq!(v.rows[0].stages[0].oid,base_blob);assert!(v.private_only);
        let Reply::IndexObject(v)=c.call(Action::IndexObject(req("write_tree")))else{panic!("write-tree")};assert_eq!(v.status,"private_tree");assert_eq!(v.rows[0].stages[0].oid,staged_blob);
        let tree=v.tree_oid;let digest=v.snapshot_id;
        let Reply::IndexObject(v)=c.call(Action::IndexObject(IndexObjectQuery{path_key:b"focus.txt".to_vec(),executable:true,expected_snapshot:digest.clone(),..req("chmod")}))else{panic!("mode")};
        assert_eq!(v.status,"mode_simulated_live_unverified");assert_eq!(v.old_mode,0o100644);assert_eq!(v.new_mode,0o100755);assert_eq!(v.content_oid,staged_blob);
        let export=|mode:&str|PrivateExportQuery{tree_id:repo.tree_id.clone(),mode:mode.into(),confirm_private:true,..Default::default()};
        let Reply::PrivateExport(v)=c.call(Action::PrivateExport(PrivateExportQuery{paths:vec![b"focus.txt".to_vec()],expected_snapshot:digest.clone(),..export("index")}))else{panic!("export")};
        assert_eq!(v.status,"private_exported");let root=PathBuf::from(v.output_path);assert_eq!(std::fs::read(root.join("focus.txt")).unwrap(),b"staged\n");
        let Reply::PrivateExport(v)=c.call(Action::PrivateExport(PrivateExportQuery{blob_oid:base_blob,..export("blob")}))else{panic!("extract")};
        let file=PathBuf::from(v.output_path);assert_eq!(std::fs::read(&file).unwrap(),b"head\n");
        assert!(matches!(c.call(Action::PrivateExport(PrivateExportQuery{external_destination:true,..export("index")})),Reply::Failure(_)));
        let Reply::PrivateExport(v)=c.call(Action::PrivateExport(PrivateExportQuery{blob_oid:base_tree.clone(),..export("blob")}))else{panic!("actual type blocker")};assert_eq!(v.status,"object_type_not_blob");assert_eq!(v.observed_object_type,"tree");assert!(v.output_path.is_empty()&&!v.private_output_verified&&v.rows.is_empty());
        assert!(matches!(c.call(Action::IndexObject(IndexObjectQuery{tree_oid:base_tree,sync_worktree:true,..req("read_tree")})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::IndexObject(IndexObjectQuery{production_write:true,..req("write_tree")})),Reply::Failure(_)));
        assert_eq!(before,snapshot(dir));
        let expected=git_id(dir,&["write-tree"]);assert_eq!(tree,expected);
        std::fs::write(dir.join("focus.txt"),b"new index").unwrap();git(dir,&["add","focus.txt"]);
        assert!(matches!(c.call(Action::IndexObject(IndexObjectQuery{path_key:b"focus.txt".to_vec(),executable:true,expected_snapshot:digest,..req("chmod")})),Reply::Failure(_)));
        std::fs::write(dir.join("intent"),b"not staged").unwrap();git(dir,&["add","-N","--","intent"]);
        let Reply::PrivateExport(v)=c.call(Action::PrivateExport(PrivateExportQuery{paths:vec![b"intent".to_vec()],..export("index")}))else{panic!("intent export")};assert_eq!(v.status,"blocked_special_or_conflict");
        assert!(matches!(c.call(Action::IndexObject(IndexObjectQuery{path_key:b"intent".to_vec(),executable:true,..req("chmod")})),Reply::Failure(_)));
        let Reply::IndexObject(v)=c.call(Action::IndexObject(req("write_tree")))else{panic!("intent tree")};assert_eq!(v.status,"unsupported_index_flags");
        git(dir,&["update-index","--force-remove","--","intent"]);
        git(dir,&["update-index","--force-remove","--","focus.txt"]);
        fixture_input(dir,&["update-index","--index-info"],format!("100644 {staged_blob} 3\tfocus.txt\n").as_bytes());
        let before_conflict=snapshot(dir);
        let Reply::PrivateExport(v)=c.call(Action::PrivateExport(PrivateExportQuery{all:true,..export("index")}))else{panic!("conflict export")};assert_eq!(v.status,"blocked_special_or_conflict");assert!(v.output_path.is_empty());
        let Reply::IndexObject(v)=c.call(Action::IndexObject(req("write_tree")))else{panic!("conflict tree")};assert_eq!(v.status,"conflict");
        assert_eq!(before_conflict,snapshot(dir));
        c.close_cleanly();assert!(!root.exists()&&!file.exists());
    }
}
#[test]
fn gd100_fresh_private_read_tree_and_independent_real_staged_both_formats(){
    use gitdock_core::pb::IndexObjectQuery;
    use sha2::Digest;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();
        std::fs::write(dir.join("focus.txt"),b"head\n").unwrap();git(dir,&["add","focus.txt"]);git(dir,&["commit","-qm","base"]);
        let tree=git_id(dir,&["rev-parse","HEAD^{tree}"]);let head_blob=git_id(dir,&["rev-parse","HEAD:focus.txt"]);
        std::fs::write(dir.join("focus.txt"),b"actual staged\n").unwrap();git(dir,&["add","focus.txt"]);let staged_blob=git_id(dir,&["rev-parse",":focus.txt"]);
        std::fs::write(dir.join("focus.txt"),b"actual live\n").unwrap();let before=snapshot(dir);let source_index=std::fs::read(dir.join(".git/index")).unwrap();
        let mut private=Client::new();private.hello();let Reply::Repository(repo)=private.open(dir,true)else{panic!("private Open")};
        let mut real=Client::new();real.hello();let Reply::Repository(actual)=real.open(dir,true)else{panic!("real staged Open")};assert_eq!(actual.tree_id,repo.tree_id);
        let q=IndexObjectQuery{tree_id:repo.tree_id.clone(),mode:"read_tree".into(),tree_oid:tree.clone(),..Default::default()};
        let staged_query=StagedQuery{tree_id:repo.tree_id.clone()};
        // Actual independent native processes read concurrently. Neither
        // query is a stand-in or uses the other query's private index.
        let gate=std::sync::Barrier::new(2);
        let (slot,stage)=std::thread::scope(|scope|{
            let a=scope.spawn(||{gate.wait();private.call(Action::IndexObject(q.clone()))});
            let b=scope.spawn(||{gate.wait();real.call(Action::Staged(staged_query.clone()))});
            (a.join().unwrap(),b.join().unwrap())
        });
        let Reply::IndexObject(slot)=slot else{panic!("actual private read-tree")};
        let Reply::Staged(stage)=stage else{panic!("actual independent staged view")};
        assert!(slot.private_only&&slot.private_slot_absent_verified&&slot.source_index_observed&&slot.source_index_present&&slot.source_index_unchanged);
        assert_eq!(slot.status,"loaded_private");assert_eq!(slot.tree_oid,tree);assert_eq!(slot.selection.as_ref(),Some(&q));
        assert_eq!(slot.source_index_digest,format!("{:x}",sha2::Sha256::digest(&source_index)));assert_eq!(slot.private_slot_id.len(),64);assert_eq!(slot.private_index_digest.len(),64);assert_eq!(slot.source_index_identity.len(),64);
        assert_eq!(slot.rows.len(),1);assert_eq!(slot.rows[0].path_key,b"focus.txt");assert_eq!(slot.rows[0].stages[0].oid,head_blob);
        assert_eq!(stage.files.len(),1);assert_eq!(stage.files[0].path_key,b"focus.txt");assert_eq!(stage.files[0].new_oid,staged_blob);assert_ne!(head_blob,staged_blob);
        let Reply::IndexObject(second)=private.call(Action::IndexObject(q.clone()))else{panic!("fresh actual private slot")};assert!(second.private_slot_absent_verified&&second.source_index_unchanged);assert_ne!(second.private_slot_id,slot.private_slot_id);assert_eq!(second.rows,slot.rows);assert_eq!(second.source_index_identity,slot.source_index_identity);
        for invalid in [IndexObjectQuery{path_key:dir.join(".git/index").to_string_lossy().as_bytes().to_vec(),..q.clone()},IndexObjectQuery{path_key:b"index.lock".to_vec(),..q.clone()},IndexObjectQuery{production_write:true,..q.clone()},IndexObjectQuery{sync_worktree:true,..q.clone()}]{assert!(matches!(private.call(Action::IndexObject(invalid)),Reply::Failure(_)));}
        assert_unchanged(&before,dir);
        // Separate fixture actor changes only actual staged selection while
        // prior private receipt remains immutable and must not be re-applied.
        std::fs::write(dir.join("focus.txt"),b"new actual index\n").unwrap();git(dir,&["add","focus.txt"]);let newer=git_id(dir,&["rev-parse",":focus.txt"]);let external=snapshot(dir);
        let Reply::Staged(current)=real.call(Action::Staged(staged_query))else{panic!("fresh actual staged")};
        assert_eq!(current.files[0].new_oid,newer);assert_ne!(current.snapshot_id,stage.snapshot_id);assert_eq!(slot.rows[0].stages[0].oid,head_blob);assert_unchanged(&external,dir);
        private.close_cleanly();real.close_cleanly();
    }
}

#[test]
fn private_extract_gd105_actual_type_handoff_independent_same_name_both_formats(){
    use gitdock_core::pb::{PrivateExportQuery,ObjectInspectQuery};
    use sha2::Digest;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();let data=b"\0native binary\xff";
        std::fs::write(dir.join("blob.bin"),data).unwrap();git(dir,&["add","blob.bin"]);git(dir,&["commit","-qm","binary"]);
        let blob=git_id(dir,&["rev-parse","HEAD:blob.bin"]);let tree=git_id(dir,&["rev-parse","HEAD^{tree}"]);
        std::fs::write(dir.join("blob.bin"),b"live untouched").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};let before=snapshot(dir);
        let q=|oid:&str|PrivateExportQuery{tree_id:repo.tree_id.clone(),mode:"blob".into(),blob_oid:oid.into(),confirm_private:true,..Default::default()};
        let Reply::PrivateExport(v)=c.call(Action::PrivateExport(q(&tree)))else{panic!("tree blocker")};
        assert_eq!(v.status,"object_type_not_blob");assert_eq!(v.observed_object_type,"tree");assert_eq!(v.selection.as_ref(),Some(&q(&tree)));assert!(!v.private_output_verified&&v.output_path.is_empty()&&v.rows.is_empty());
        let Reply::ObjectInspect(i)=c.call(Action::ObjectInspect(ObjectInspectQuery{tree_id:repo.tree_id.clone(),oid:tree.clone(),..Default::default()}))else{panic!("exact blocked object inspector")};assert_eq!(i.kind,"tree");assert_eq!(i.selection.unwrap().oid,tree);assert!(i.fields.iter().any(|f|f.name=="blob.bin"&&f.target_oid==blob));
        let mut outputs=Vec::new();
        for _ in 0..2{
            let Reply::PrivateExport(v)=c.call(Action::PrivateExport(q(&blob)))else{panic!("actual blob extract")};assert_eq!(v.status,"private_exported");assert_eq!(v.observed_object_type,"blob");assert!(v.private_output_verified);assert_eq!(v.rows.len(),1);assert_eq!(v.rows[0].oid,blob);assert_eq!(v.rows[0].size,data.len()as u64);assert_eq!(v.rows[0].sha256,format!("{:x}",sha2::Sha256::digest(data)));
            let path=PathBuf::from(v.output_path);assert_eq!(path.file_name().unwrap(),"blob.bin");assert_eq!(std::fs::read(&path).unwrap(),data);outputs.push(path);
        }
        assert_ne!(outputs[0],outputs[1]);assert_eq!(std::fs::read(&outputs[0]).unwrap(),data);
        for invalid in [PrivateExportQuery{confirm_private:false,..q(&blob)},PrivateExportQuery{external_destination:true,..q(&blob)},PrivateExportQuery{auto_open:true,..q(&blob)},PrivateExportQuery{expected_index_identity:"0".repeat(64),..q(&blob)}]{
            assert!(matches!(c.call(Action::PrivateExport(invalid)),Reply::Failure(_)));
        }
        assert_eq!(before,snapshot(dir));c.close_cleanly();assert!(outputs.iter().all(|p|!p.exists()));
    }
}

#[test]
fn native_private_tree_commit_and_tag_construction_no_source_publication_both_formats(){
    use sha2::Digest;
    use gitdock_core::pb::{TreeConstructQuery,TreeMember,CommitConstructQuery};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::write(dir.join("f"),b"data\n").unwrap();git(dir,&["add","f"]);git(dir,&["commit","-qm","base"]);
        let head=oid(dir);let tree=git_id(dir,&["rev-parse","HEAD^{tree}"]);let blob=git_id(dir,&["rev-parse","HEAD:f"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let q=TreeConstructQuery{tree_id:repo.tree_id.clone(),members:vec![TreeMember{name:"private-name".into(),mode:0o100644,oid:blob.clone()}],..Default::default()};
        let before=snapshot(dir);
        let Reply::TreeConstruct(v)=c.call(Action::TreeConstruct(q.clone()))else{panic!("mktree")};assert!(v.private_only&&v.object_readback_verified);assert!(v.issues.is_empty());assert_eq!(v.members,q.members);
        let constructed=v.tree_oid;
        let build=|mode:&str|CommitConstructQuery{tree_id:repo.tree_id.clone(),mode:mode.into(),message:"private fixture".into(),..Default::default()};
        let Reply::CommitConstruct(v)=c.call(Action::CommitConstruct(CommitConstructQuery{tree_oid:tree.clone(),parents:vec![head.clone()],..build("commit")}))else{panic!("commit-tree")};
        let commit_raw=format!("tree {tree}\nparent {head}\nauthor GitDock Preview <preview@example.invalid> 946684800 +0000\ncommitter GitDock Preview <preview@example.invalid> 946684800 +0000\n\nprivate fixture");
        let expected=fixture_input(dir,&["hash-object","-t","commit","--stdin"],commit_raw.as_bytes());
        assert_eq!(v.oid,String::from_utf8(expected).unwrap().trim());assert!(v.private_only&&v.object_readback_verified);assert_eq!(v.raw_sha256,format!("{:x}",sha2::Sha256::digest(commit_raw.as_bytes())));assert_eq!(v.parents,[head.clone()]);assert_eq!(v.tree_oid,tree);assert!(v.identity.contains("synthetic"));
        let Reply::CommitConstruct(v)=c.call(Action::CommitConstruct(CommitConstructQuery{target_oid:head.clone(),tag_name:"private-tag".into(),expected_target_type:"commit".into(),..build("tag")}))else{panic!("mktag")};assert_eq!(v.target_type,"commit");assert!(v.private_only&&v.object_readback_verified);
        let tag_raw=format!("object {head}\ntype commit\ntag private-tag\ntagger GitDock Preview <preview@example.invalid> 946684800 +0000\n\nprivate fixture\n");
        let expected=fixture_input(dir,&["hash-object","-t","tag","--stdin"],tag_raw.as_bytes());assert_eq!(v.oid,String::from_utf8(expected).unwrap().trim());assert_eq!(v.raw_sha256,format!("{:x}",sha2::Sha256::digest(tag_raw.as_bytes())));
        let Reply::Failure(f)=c.call(Action::CommitConstruct(CommitConstructQuery{target_oid:head.clone(),tag_name:"typed-mismatch".into(),expected_target_type:"blob".into(),..build("tag")}))else{panic!("actual type mismatch accepted")};assert!(f.message.contains("实际类型"));
        let Reply::Failure(f)=c.call(Action::CommitConstruct(CommitConstructQuery{target_oid:head.clone(),tag_name:"private-tag".into(),message:"  ".into(),..build("tag")}))else{panic!("empty tag body accepted")};assert!(f.message.contains("为空"));
        let Reply::Failure(f)=c.call(Action::CommitConstruct(CommitConstructQuery{tree_oid:tree.clone(),parents:vec![head.clone(),blob.clone()],..build("commit")}))else{panic!("bad second parent accepted")};assert!(f.message.contains("第 2 个父提交"));
        let mut invalid=q.clone();
        invalid.members.extend([
            TreeMember{name:"wrong-type".into(),mode:0o40000,oid:blob.clone()},
            TreeMember{name:"../bad".into(),mode:0o100644,oid:blob.clone()},
            TreeMember{name:"PRIVATE-NAME".into(),mode:0o100644,oid:blob.clone()},
            TreeMember{name:"bad-mode".into(),mode:0o100600,oid:blob.clone()},
        ]);
        let Reply::TreeConstruct(blocked)=c.call(Action::TreeConstruct(invalid))else{panic!("typed row blockers")};
        assert!(blocked.private_only);assert!(!blocked.object_readback_verified);assert!(blocked.tree_oid.is_empty()&&blocked.members.is_empty());
        assert_eq!(blocked.issues.iter().map(|r|(r.row,r.reason.as_str())).collect::<Vec<_>>(),[(2,"type_mismatch"),(3,"invalid_name"),(4,"duplicate_name"),(5,"invalid_mode")]);
        assert_eq!(blocked.issues[0].expected_type,"tree");assert_eq!(blocked.issues[0].actual_type,"blob");
        assert!(matches!(c.call(Action::TreeConstruct(TreeConstructQuery{allow_missing:true,..q.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::TreeConstruct(TreeConstructQuery{production_write:true,..q.clone()})),Reply::Failure(_)));
        let Reply::TreeConstruct(fresh)=c.call(Action::TreeConstruct(q.clone()))else{panic!("fresh construction")};
        assert!(fresh.object_readback_verified&&fresh.issues.is_empty());assert_eq!(fresh.tree_oid,constructed);
        assert!(matches!(c.call(Action::CommitConstruct(CommitConstructQuery{target_oid:head,tag_name:"bad..name".into(),..build("tag")})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::CommitConstruct(CommitConstructQuery{tree_oid:tree,parents:vec![blob.clone()],..build("commit")})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::CommitConstruct(CommitConstructQuery{sign:true,..build("commit")})),Reply::Failure(_)));
        assert_eq!(before,snapshot(dir));
        let expected=fixture_input(dir,&["mktree"],format!("100644 blob {blob}\tprivate-name\n").as_bytes());
        assert_eq!(constructed,String::from_utf8(expected).unwrap().trim());
    }
}
#[test]
fn private_tree_index_and_object_pair_diffs_actual_protocol_both_formats(){
    use gitdock_core::pb::{TreeIndexDiffQuery,ObjectPairDiffQuery,ObjectPair};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::write(dir.join("old"),b"one\n").unwrap();git(dir,&["add","old"]);git(dir,&["commit","-qm","base"]);
        let left=git_id(dir,&["rev-parse","HEAD^{tree}"]);let first=git_id(dir,&["rev-parse","HEAD:old"]);
        git(dir,&["rm","old"]);std::fs::write(dir.join("new"),b"one\ntwo\n").unwrap();git(dir,&["add","new"]);git(dir,&["commit","-qm","next"]);
        let right=git_id(dir,&["rev-parse","HEAD^{tree}"]);let second=git_id(dir,&["rev-parse","HEAD:new"]);
        std::fs::write(dir.join("new"),b"one\ntwo\nstaged\n").unwrap();git(dir,&["add","new"]);std::fs::write(dir.join("new"),b"live\n").unwrap();
        let record=format!(":100644 100644 {first} {second} M\0one.txt\0:100644 100644 {second} {first} M\0two.txt\0");
        let records=fixture_blob(dir,record.as_bytes());let truncated=fixture_blob(dir,&record.as_bytes()[..record.len()-1]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let diff=|mode:&str,left:&str,right:&str|TreeIndexDiffQuery{tree_id:repo.tree_id.clone(),mode:mode.into(),left_tree:left.into(),right_tree:right.into(),..Default::default()};
        let before=snapshot(dir);
        let Reply::TreeIndexDiff(v)=c.call(Action::TreeIndexDiff(diff("tree",&left,&right)))else{panic!("tree diff")};assert_eq!(v.rows.len(),2);assert_eq!(v.status,"ok");
        let Reply::TreeIndexDiff(reverse)=c.call(Action::TreeIndexDiff(diff("tree",&right,&left)))else{panic!("reverse")};
        let forward_old=v.rows.iter().find(|r|r.change.as_ref().unwrap().path_key==b"old").unwrap().change.as_ref().unwrap();
        let reverse_old=reverse.rows.iter().find(|r|r.change.as_ref().unwrap().path_key==b"old").unwrap().change.as_ref().unwrap();assert_ne!(forward_old.kind,reverse_old.kind);
        let Reply::TreeIndexDiff(v)=c.call(Action::TreeIndexDiff(diff("tree",&left,&first)))else{panic!("bad right")};assert_eq!(v.status,"invalid_right");assert_eq!(v.left_tree,left);
        let Reply::TreeIndexDiff(v)=c.call(Action::TreeIndexDiff(diff("index","HEAD","")))else{panic!("index diff")};assert_eq!(v.rows.len(),1);
        let Reply::TreeIndexDiff(v)=c.call(Action::TreeIndexDiff(TreeIndexDiffQuery{path_key:b"new".to_vec(),expected_snapshot:v.snapshot_id,..diff("index","HEAD","")}))else{panic!("patch")};
        assert!(v.patch.contains("+staged")&&!v.patch.contains("+live"));
        let pair_req=|oid:&str|Action::ObjectPairDiff(ObjectPairDiffQuery{tree_id:repo.tree_id.clone(),input_blob_oid:oid.into(),include_patch:true,..Default::default()});
        let mut native=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){native.env_remove(k);}}
        let help=native.current_dir(dir).args(["diff-pairs","-h"]).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).output().unwrap();
        let supported=help.stdout.windows(b"git diff-pairs".len()).chain(help.stderr.windows(b"git diff-pairs".len())).any(|p|p==b"git diff-pairs");
        let Reply::ObjectPairDiff(v)=c.call(pair_req(&records))else{panic!("pairs")};assert_eq!(v.status=="ok",supported);
        if v.status=="ok"{assert_eq!(v.rows.len(),2);assert_eq!(v.rows[0].pair.as_ref().unwrap().old_oid,first);assert_eq!(v.rows[1].pair.as_ref().unwrap().old_oid,second);assert_eq!(v.rows[0].stat.as_ref().unwrap().added,1);assert!(v.rows[0].patch.contains("+two"));}
        else{assert_eq!(v.status,"native_unavailable_or_failed");assert!(v.rows.is_empty());}
        let Reply::ObjectPairDiff(v)=c.call(pair_req(&truncated))else{panic!("truncated")};assert_eq!(v.status,"invalid_record");assert_eq!(v.failed_pair,2);assert!(v.failed_offset>0);assert!(v.rows.is_empty());
        let Reply::ObjectPairDiff(v)=c.call(Action::ObjectPairDiff(ObjectPairDiffQuery{tree_id:repo.tree_id.clone(),pairs:vec![ObjectPair{old_oid:first,new_oid:second,path_key:b"x".to_vec()}],..Default::default()}))else{panic!("typed pair")};assert!(matches!(v.status.as_str(),"ok"|"native_unavailable_or_failed"));
        assert_eq!(before,snapshot(dir));
        let unborn=workspace_fixture(fmt);let p=unborn.path();std::fs::write(p.join("first"),b"initial\n").unwrap();git(p,&["add","first"]);
        let mut u=Client::new();u.hello();let Reply::Repository(r)=u.open(p,true)else{panic!("unborn")};let before=snapshot(p);
        let Reply::TreeIndexDiff(v)=u.call(Action::TreeIndexDiff(TreeIndexDiffQuery{tree_id:r.tree_id,mode:"index".into(),left_tree:"HEAD".into(),..Default::default()}))else{panic!("unborn diff")};
        assert_eq!(v.status,"ok");assert_eq!(v.rows.len(),1);assert_eq!(before,snapshot(p));
    }
}

#[test]
fn private_extract_gd105_collision_retains_edited_existing_same_name_both_formats(){
    use gitdock_core::pb::PrivateExportQuery;
    use sha2::Digest;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();let contents=b"fixed blob\n";
        std::fs::write(dir.join("blob.bin"),contents).unwrap();git(dir,&["add","blob.bin"]);git(dir,&["commit","-qm","fixed blob"]);
        let blob=git_id(dir,&["rev-parse","HEAD:blob.bin"]);std::fs::write(dir.join("blob.bin"),b"dirty live untouched").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};let before=snapshot(dir);
        let q=PrivateExportQuery{tree_id:repo.tree_id.clone(),mode:"blob".into(),blob_oid:blob.clone(),confirm_private:true,..Default::default()};
        let Reply::PrivateExport(first)=c.call(Action::PrivateExport(q.clone()))else{panic!("first copy")};
        assert!(first.private_output_verified&&first.status=="private_exported");let old=PathBuf::from(first.output_path);
        assert_eq!(old.file_name().unwrap(),"blob.bin");assert_eq!(std::fs::read(&old).unwrap(),contents);
        // Only this disposable, application-created copy is edited by the
        // test, not the source. A same-name existing output is deliberately
        // different, so overwriting it cannot be hidden by equal bytes.
        std::fs::write(&old,b"prior private copy sentinel").unwrap();
        let Reply::PrivateExport(second)=c.call(Action::PrivateExport(q))else{panic!("independent alternate copy")};
        assert!(second.private_output_verified&&second.status=="private_exported");let path=PathBuf::from(second.output_path);
        assert_ne!(old,path);assert_eq!(path.file_name().unwrap(),"blob.bin");assert_eq!(std::fs::read(&old).unwrap(),b"prior private copy sentinel");assert_eq!(std::fs::read(&path).unwrap(),contents);
        assert_eq!(second.rows[0].oid,blob);assert_eq!(second.rows[0].sha256,format!("{:x}",sha2::Sha256::digest(contents)));assert_eq!(snapshot(dir),before);
        c.close_cleanly();assert!(!old.exists()&&!path.exists());
    }
}

#[test]
fn private_index_gd099_same_name_pinned_alternate_and_stale_refusal_both_formats(){
    use gitdock_core::pb::PrivateExportQuery;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::write(dir.join("focus.txt"),b"committed\n").unwrap();
        git(dir,&["add","--","focus.txt"]);git(dir,&["commit","-qm","base"]);
        std::fs::write(dir.join("focus.txt"),b"exact staged\n").unwrap();git(dir,&["add","--","focus.txt"]);
        let staged=git_id(dir,&["rev-parse",":focus.txt"]);std::fs::write(dir.join("focus.txt"),b"distinct worktree\n").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let first=PrivateExportQuery{tree_id:repo.tree_id.clone(),mode:"index".into(),confirm_private:true,paths:vec![b"focus.txt".to_vec()],..Default::default()};
        let before=snapshot(dir);let Reply::PrivateExport(v)=c.call(Action::PrivateExport(first.clone()))else{panic!("first private index export")};
        assert!(v.private_only&&v.private_output_verified);assert_eq!(v.status,"private_exported");assert_eq!(v.selection.as_ref(),Some(&first));
        assert_eq!(v.rows.len(),1);assert_eq!(v.rows[0].path_key,b"focus.txt");assert_eq!(v.rows[0].oid,staged);assert_eq!(v.snapshot_id.len(),64);assert_eq!(v.index_identity.len(),64);
        let old_root=PathBuf::from(&v.output_path);let old=old_root.join("focus.txt");assert_eq!(std::fs::read(&old).unwrap(),b"exact staged\n");
        // An edited disposable copy distinguishes preservation from an
        // accidental overwrite with the original staged bytes.
        std::fs::write(&old,b"prior private sentinel").unwrap();
        let second=PrivateExportQuery{expected_snapshot:v.snapshot_id.clone(),expected_index_identity:v.index_identity.clone(),..first};
        let Reply::PrivateExport(fresh)=c.call(Action::PrivateExport(second.clone()))else{panic!("same snapshot alternate")};
        assert_eq!(fresh.selection.as_ref(),Some(&second));assert!(fresh.private_only&&fresh.private_output_verified);
        assert_eq!(fresh.snapshot_id,v.snapshot_id);assert_eq!(fresh.index_identity,v.index_identity);assert_eq!(fresh.rows,v.rows);
        let new_root=PathBuf::from(&fresh.output_path);let new=new_root.join("focus.txt");assert_ne!(old_root,new_root);
        assert_eq!(std::fs::read(&old).unwrap(),b"prior private sentinel");assert_eq!(std::fs::read(&new).unwrap(),b"exact staged\n");assert_eq!(snapshot(dir),before);
        // The fixture alone advances the physical index. Exact previous
        // snapshot and identity can no longer authorize another private copy.
        std::fs::write(dir.join("focus.txt"),b"changed index\n").unwrap();git(dir,&["add","--","focus.txt"]);std::fs::write(dir.join("focus.txt"),b"changed live\n").unwrap();
        let changed=snapshot(dir);assert_ne!(before,changed);
        assert!(matches!(c.call(Action::PrivateExport(second)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_eq!(snapshot(dir),changed);assert_eq!(std::fs::read(&old).unwrap(),b"prior private sentinel");assert_eq!(std::fs::read(&new).unwrap(),b"exact staged\n");
        c.close_cleanly();assert!(!old_root.exists()&&!new_root.exists());
    }
}
