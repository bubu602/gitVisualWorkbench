use super::*;
use gitdock_core::pb::{ObjectInspectQuery,FileHashQuery,IndexObjectQuery,CommitConstructQuery,RefUpdateQuery};

fn id(dir:&Path,args:&[&str])->String{String::from_utf8(git(dir,args)).unwrap().trim().into()}
fn native_input(dir:&Path,args:&[&str],input:&[u8])->Vec<u8>{
    let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
    let mut child=cmd.current_dir(dir).args(args).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
        .env("GIT_AUTHOR_NAME","GitDock Preview").env("GIT_AUTHOR_EMAIL","preview@example.invalid")
        .env("GIT_COMMITTER_NAME","GitDock Preview").env("GIT_COMMITTER_EMAIL","preview@example.invalid")
        .env("GIT_AUTHOR_DATE","2000-01-01T00:00:00+0000").env("GIT_COMMITTER_DATE","2000-01-01T00:00:00+0000")
        .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();let out=child.wait_with_output().unwrap();assert!(out.status.success());out.stdout
}
fn native_id(dir:&Path,args:&[&str],input:&[u8])->String{String::from_utf8(native_input(dir,args,input)).unwrap().trim().into()}
#[test]
fn actual_private_staged_object_chain_and_readonly_test_ref_review_both_formats(){
    for fmt in ["sha1","sha256"]{
        let source=workspace_fixture(fmt);let dir=source.path();
        std::fs::write(dir.join("focus.txt"),b"head\n").unwrap();git(dir,&["add","focus.txt"]);git(dir,&["commit","-qm","base"]);let old=oid(dir);
        git(dir,&["branch","review"]);git(dir,&["commit","--allow-empty","-qm","next"]);let head=oid(dir);
        let head_tree=id(dir,&["rev-parse","HEAD^{tree}"]);let head_blob=id(dir,&["rev-parse","HEAD:focus.txt"]);
        std::fs::write(dir.join("focus.txt"),b"staged only\n").unwrap();git(dir,&["add","focus.txt"]);
        let staged=id(dir,&["rev-parse",":focus.txt"]);std::fs::write(dir.join("focus.txt"),b"live only\n").unwrap();
        let baseline=snapshot(dir);
        // Independent native oracle writes ONLY its separate disposable object store.
        let oracle=workspace_fixture(fmt);let p=oracle.path();
        let imported_blob=native_id(p,&["hash-object","-w","--stdin"],b"head\n");assert_eq!(imported_blob,head_blob);
        native_input(p,&["update-index","--add","--cacheinfo",&format!("100644,{head_blob},focus.txt")],b"");
        assert_eq!(id(p,&["write-tree"]),head_tree);
        for commit in [&old,&head]{let bytes=git(dir,&["cat-file","commit",commit]);assert_eq!(native_id(p,&["hash-object","-w","-t","commit","--stdin"],&bytes),*commit);}
        assert_eq!(native_id(p,&["hash-object","-w","--stdin"],b"staged only\n"),staged);
        native_input(p,&["update-index","--add","--cacheinfo",&format!("100644,{staged},focus.txt")],b"");
        let tree=id(p,&["write-tree"]);assert_ne!(tree,head_tree);
        let message="private staged chain\n\n";
        let candidate=native_id(p,&["-c","commit.gpgsign=false","commit-tree",&tree,"-p",&head],message.as_bytes());
        let expected=format!("tree {tree}\nparent {head}\nauthor GitDock Preview <preview@example.invalid> 946684800 +0000\ncommitter GitDock Preview <preview@example.invalid> 946684800 +0000\n\n{message}");
        assert_eq!(git(p,&["cat-file","commit",&candidate]),expected.as_bytes());
        assert_unchanged(&baseline,dir);

        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let inspect=|oid:&str,trail:Vec<String>|Action::ObjectInspect(ObjectInspectQuery{tree_id:repo.tree_id.clone(),oid:oid.into(),trail,size_only:false});
        let Reply::ObjectInspect(v)=c.call(inspect(&head,vec![]))else{panic!("GD095 commit")};
        assert_eq!(v.kind,"commit");assert_eq!(v.fields.iter().find(|r|r.name=="tree").unwrap().target_oid,head_tree);
        let Reply::ObjectInspect(v)=c.call(inspect(&head_tree,vec![head.clone()]))else{panic!("GD095 tree")};
        assert_eq!(v.kind,"tree");assert_eq!(v.fields[0].target_oid,head_blob);
        assert_unchanged(&baseline,dir);
        let hash=FileHashQuery{tree_id:repo.tree_id.clone(),path_key:b"focus.txt".to_vec(),confirm_raw:true,use_filters:false,write_object:false,committed_only:true};
        let Reply::FileHash(v)=c.call(Action::FileHash(hash.clone()))else{panic!("GD096 hash")};
        assert_eq!(v.oid,head_blob);assert!(v.committed_only);assert_ne!(v.oid,staged);
        assert!(matches!(c.call(Action::FileHash(FileHashQuery{committed_only:false,..hash})),Reply::Failure(_)));
        assert_unchanged(&baseline,dir);
        let read=IndexObjectQuery{tree_id:repo.tree_id.clone(),mode:"read_tree".into(),tree_oid:head_tree.clone(),..Default::default()};
        let Reply::IndexObject(v)=c.call(Action::IndexObject(read))else{panic!("GD100")};
        assert_eq!(v.status,"loaded_private");assert_eq!(v.rows[0].stages[0].oid,head_blob);assert!(v.private_only);
        assert_unchanged(&baseline,dir);
        let write=IndexObjectQuery{tree_id:repo.tree_id.clone(),mode:"write_tree".into(),..Default::default()};
        let Reply::IndexObject(v)=c.call(Action::IndexObject(write.clone()))else{panic!("GD101")};
        assert_eq!(v.status,"private_tree");assert_eq!(v.rows[0].stages[0].oid,staged);assert_eq!(v.tree_oid,tree);
        assert!(v.private_only);assert_eq!(v.snapshot_id.len(),64);
        assert!(matches!(c.call(inspect(&tree,vec![])),Reply::Failure(_)));
        assert_unchanged(&baseline,dir);
        let q=CommitConstructQuery{tree_id:repo.tree_id.clone(),mode:"commit".into(),tree_oid:tree.clone(),parents:vec![head.clone()],message:message.into(),from_private_index:true,expected_index_snapshot:v.snapshot_id,..Default::default()};
        let Reply::CommitConstruct(v)=c.call(Action::CommitConstruct(q.clone()))else{panic!("GD103 continuation")};
        assert_eq!(v.oid,candidate);assert!(v.private_only);assert_eq!(v.tree_oid,tree);assert_eq!(v.parents,[head.clone()]);assert!(v.identity.contains("synthetic"));
        assert!(matches!(c.call(inspect(&candidate,vec![])),Reply::Failure(_)));
        for bad in [CommitConstructQuery{expected_index_snapshot:"0".repeat(64),..q.clone()},
            CommitConstructQuery{tree_oid:head_tree.clone(),..q.clone()},
            CommitConstructQuery{from_private_index:false,..q.clone()},
            CommitConstructQuery{sign:true,..q.clone()},
            CommitConstructQuery{production_write:true,..q.clone()},
            CommitConstructQuery{from_private_index:false,expected_index_snapshot:String::new(),..q.clone()}]{
            assert!(matches!(c.call(Action::CommitConstruct(bad)),Reply::Failure(_)));
        }
        let Reply::CommitConstruct(v)=c.call(Action::CommitConstruct(CommitConstructQuery{from_private_index:false,expected_index_snapshot:String::new(),tree_oid:head_tree.clone(),..q.clone()}))else{panic!("legacy known tree")};assert!(v.private_only);
        assert_unchanged(&baseline,dir);
        let review=|target:&str|Action::RefUpdateReview(RefUpdateQuery{tree_id:repo.tree_id.clone(),name:"refs/heads/review".into(),expected_old:old.clone(),target_oid:target.into()});
        let Reply::RefUpdateReview(v)=c.call(review(&candidate))else{panic!("GD113 missing target review")};
        assert_eq!(v.status,"invalid_target");assert!(!v.write_enabled&&!v.target_exists&&!v.target_commit);
        let Reply::RefUpdateReview(v)=c.call(review(&head))else{panic!("GD113 known target review")};
        assert_eq!(v.status,"review_ready");assert!(v.old_matches&&v.target_commit&&!v.write_enabled);
        assert_unchanged(&baseline,dir);
        // This external fixture CAS is deliberately NOT a product write. Re-review
        // must observe the external winner, never roll it back.
        git(dir,&["update-ref","--no-deref","refs/heads/review",&head,&old]);
        let moved=snapshot(dir);
        let Reply::RefUpdateReview(v)=c.call(review(&head))else{panic!("GD113 stale")};
        assert_eq!(v.status,"stale_old");assert_eq!(v.current_oid,head);assert!(!v.old_matches&&!v.write_enabled);assert_unchanged(&moved,dir);
        // Replace the raw index with identical bytes but a new physical file.
        let index=dir.join(".git/index");let saved=dir.join(".git/old-index-fixture");
        std::fs::rename(&index,&saved).unwrap();std::fs::copy(&saved,&index).unwrap();
        let replaced=snapshot(dir);assert!(matches!(c.call(Action::CommitConstruct(q.clone())),Reply::Failure(_)));assert_unchanged(&replaced,dir);
        std::fs::remove_file(saved).unwrap();
        std::fs::write(dir.join("focus.txt"),b"new staged input\n").unwrap();git(dir,&["add","focus.txt"]);
        let changed=snapshot(dir);assert!(matches!(c.call(Action::CommitConstruct(q)),Reply::Failure(_)));assert_unchanged(&changed,dir);
    }
}
