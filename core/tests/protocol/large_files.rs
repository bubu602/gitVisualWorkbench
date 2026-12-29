use super::*;
#[test]
fn immutable_large_files_sizes_dual_format(){
    use gitdock_core::pb::LargeFilesQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        git(dir,&["commit","-qm","empty","--allow-empty"]);let empty=oid(dir);
        for name in ["a.bin","- [大].bin"]{std::fs::write(dir.join(name),vec![0u8;1024]).unwrap();}
        std::fs::write(dir.join("tiny.txt"),b"small").unwrap();
        for i in 0..100{std::fs::write(dir.join(format!("file-{i:03}")),b"").unwrap();}
        git(dir,&["add","--","."]);
        git(dir,&["update-index","--add","--cacheinfo",&format!("160000,{empty},child")]);
        git(dir,&["commit","-qm","sizes"]);let head=oid(dir);
        std::fs::write(dir.join("tiny.txt"),vec![1u8;5000]).unwrap();
        let mut client=Client::new();client.hello();let Reply::Repository(repo)=client.open(dir,true) else{panic!("open")};let before=snapshot(dir);
        let query=|oid:&str|Action::LargeFiles(LargeFilesQuery{tree_id:repo.tree_id.clone(),oid:oid.into()});
        let Reply::LargeFiles(list)=client.call(query(&head)) else{panic!("large files")};
        assert_eq!(list.logical_bytes,2053);assert_eq!(list.regular_count,103);assert_eq!(list.other_count,1);assert_eq!(list.entries.len(),100);
        assert_eq!(list.entries[0].path_key,"- [大].bin".as_bytes());assert_eq!(list.entries[1].path_key,b"a.bin");assert_eq!(list.entries[0].oid,list.entries[1].oid);
        assert_eq!(list.entries[2].size,5);
        let Reply::LargeFiles(list)=client.call(query(&empty)) else{panic!("empty")};assert_eq!(list.regular_count,0);assert!(list.entries.is_empty());
        assert!(matches!(client.call(query("HEAD")),Reply::Failure(_)));
        assert!(matches!(client.call(query(&"0".repeat(head.len()))),Reply::Failure(_)));
        assert_eq!(snapshot(dir),before);
    }
}

#[test]
fn immutable_queries_refuse_commit_disguised_as_regular_blob(){
    use gitdock_core::pb::{LargeFilesQuery,CommitAttributesQuery};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        git(dir,&["commit","-qm","base","--allow-empty"]);let base=oid(dir);
        // Build a deliberately corrupt tree only in this disposable fixture:
        // its mode claims a regular blob but points to a real commit.
        let mut binary=b"100644 disguised.txt\0".to_vec();
        for i in (0..base.len()).step_by(2){binary.push(u8::from_str_radix(&base[i..i+2],16).unwrap());}
        std::fs::write(dir.join("tree.fixture"),binary).unwrap();
        let tree=String::from_utf8(git(dir,&["hash-object","-w","--literally","-t","tree","tree.fixture"])).unwrap().trim().to_owned();
        let corrupt=String::from_utf8(git(dir,&["commit-tree",&tree,"-m","corrupt fixture"])).unwrap().trim().to_owned();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};let before=snapshot(dir);
        let large=c.call(Action::LargeFiles(LargeFilesQuery{tree_id:repo.tree_id.clone(),oid:corrupt.clone()}));
        assert!(matches!(large,Reply::Failure(_)));
        let attrs=c.call(Action::CommitAttributes(CommitAttributesQuery{tree_id:repo.tree_id.clone(),oid:corrupt,path_key:b"disguised.txt".to_vec()}));
        assert!(matches!(attrs,Reply::Failure(_)));
        assert_eq!(snapshot(dir),before);
    }
}
