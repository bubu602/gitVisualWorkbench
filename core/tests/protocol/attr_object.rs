use super::*;
#[test]
fn fixed_attributes_and_object_metadata_dual_format(){
    use gitdock_core::pb::{CommitAttributesQuery,ObjectMetadataQuery};
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();
        let file="- [中文].txt";
        std::fs::write(dir.join(file),b"fixture\n").unwrap();
        std::fs::write(dir.join(".gitattributes"),b"*.txt text diff=fixture secret=hidden\n").unwrap();
        git(dir,&["add","--","."]);git(dir,&["commit","-qm","base"]);let head=oid(dir);
        let blob=String::from_utf8(git(dir,&["rev-parse",&format!("HEAD:{file}")])).unwrap().trim().to_owned();
        std::fs::write(dir.join(".gitattributes"),b"*.txt -text diff=live\n").unwrap();
        std::fs::create_dir_all(dir.join(".git/info")).unwrap();
        std::fs::write(dir.join(".git/info/attributes"),b"*.txt diff=info\n").unwrap();
        let tree=String::from_utf8(git(dir,&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_owned();
        git(dir,&["tag","-am","fixture tag","v1"]);
        let tag=String::from_utf8(git(dir,&["rev-parse","refs/tags/v1"])).unwrap().trim().to_owned();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true) else{panic!("open")};let before=snapshot(dir);
        let a=|path:&str|Action::CommitAttributes(CommitAttributesQuery{tree_id:repo.tree_id.clone(),oid:head.clone(),path_key:path.as_bytes().to_vec()});
        let o=|id:&str|Action::ObjectMetadata(ObjectMetadataQuery{tree_id:repo.tree_id.clone(),oid:id.into()});
        let Reply::CommitAttributes(found)=c.call(a(file)) else{panic!("attributes")};
        assert_eq!(found.blob_oid,blob);assert!(found.attributes.iter().any(|r|r.name=="diff"&&r.value=="fixture"));
        assert!(found.attributes.iter().any(|r|r.name=="text"&&r.value=="set"));assert!(found.attributes.iter().any(|r|r.name=="secret"&&r.masked&&!r.value.contains("hidden")));
        let Reply::ObjectMetadata(meta)=c.call(o(&blob)) else{panic!("metadata")};assert_eq!(meta.object_type,"blob");assert_eq!(meta.size,8);
        let Reply::ObjectMetadata(meta)=c.call(o(&head)) else{panic!("commit metadata")};assert_eq!(meta.object_type,"commit");
        for (id,kind) in [(&tree,"tree"),(&tag,"tag")]{
            let Reply::ObjectMetadata(meta)=c.call(o(id)) else{panic!("metadata")};assert_eq!(meta.object_type,kind);assert!(meta.size>0);
        }
        assert!(matches!(c.call(o(&"0".repeat(head.len()))),Reply::Failure(_)));
        for bad in ["HEAD","HEAD~1","../focus.txt"]{assert!(matches!(c.call(o(bad)),Reply::Failure(_)));}
        assert!(matches!(c.call(a("missing.txt")),Reply::Failure(_)));
        assert!(matches!(c.call(a("../focus.txt")),Reply::Failure(_)));
        assert_eq!(before,snapshot(dir));
    }
}
