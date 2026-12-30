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
        let o=|id:&str|Action::ObjectMetadata(ObjectMetadataQuery{tree_id:repo.tree_id.clone(),oid:id.into(),..Default::default()});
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

#[test]
fn actual_live_index_and_worktree_attribute_layers_local_only_both_formats(){
    use gitdock_core::pb::{LiveAttributesQuery,LiveAttributeValue};
    use sha2::{Digest,Sha256};
    fn value<'a>(rows:&'a [LiveAttributeValue],name:&str)->&'a LiveAttributeValue{rows.iter().find(|r|r.name==name).unwrap()}
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();let cache=TempDir::new().unwrap();
        git(dir,&["config","core.ignorecase","false"]);std::fs::create_dir_all(dir.join("asset space")).unwrap();
        let staged=b"*.dat text diff=staged custom=set filter=danger\n";
        let working=b"*.dat -text diff=working !custom filter=danger\n";
        std::fs::write(dir.join(".gitattributes"),staged).unwrap();
        std::fs::write(dir.join("asset space/.gitattributes"),b"*.dat merge=ours custom2=unspecified token=fixture-secret\n").unwrap();
        std::fs::write(dir.join("asset space/data.dat"),b"selected content not copied\n").unwrap();
        let mut c=Client::in_temp(cache.path());c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("unborn open")};
        let req=|path:&str,only|Action::LiveAttributes(LiveAttributesQuery{tree_id:repo.tree_id.clone(),path:path.into(),explicitly_local_rules_only:true,staged_only:only});
        let before=snapshot(dir);let reply=c.call(req("asset space/data.dat",false));let Reply::LiveAttributes(v)=reply else{panic!("no-index {reply:?}")};
        assert!(v.unborn&&!v.index_present&&!v.tracked&&v.worktree_checked&&v.source_unchanged&&v.external_rules_excluded);assert_eq!(v.staged_specified,0);assert_eq!(value(&v.working,"diff").value,"staged");assert_eq!(before,snapshot(dir));
        git(dir,&["add","--",".gitattributes","asset space/.gitattributes","asset space/data.dat"]);
        // Deliberately configure a local driver only after staging. Neither
        // selected data read nor native check-attr may launch the driver.
        git(dir,&["config","filter.danger.clean","cat; touch FILTER_RAN"]);
        std::fs::write(dir.join(".gitattributes"),working).unwrap();
        std::fs::remove_file(dir.join("asset space/.gitattributes")).unwrap();
        std::fs::create_dir_all(dir.join(".git/info")).unwrap();std::fs::write(dir.join(".git/info/attributes"),b"*.dat eol=lf\n").unwrap();
        let before=snapshot(dir);let reply=c.call(req("asset space/data.dat",false));let Reply::LiveAttributes(v)=reply else{panic!("actual attributes {reply:?}")};
        assert!(v.unborn&&v.index_present&&v.tracked&&v.target_present&&v.source_unchanged&&v.worktree_checked);
        assert_eq!(v.raw_index_sha256,format!("{:x}",Sha256::digest(std::fs::read(dir.join(".git/index")).unwrap())));
        assert_eq!(value(&v.staged,"diff").value,"staged");assert_eq!(value(&v.working,"diff").value,"working");
        assert_eq!(value(&v.staged,"text").native_state,"native_set_token");assert_eq!(value(&v.working,"text").native_state,"native_unset_token");
        assert_eq!(value(&v.staged,"custom").native_state,"native_set_token");assert_eq!(value(&v.working,"custom2").native_state,"value");assert_eq!(value(&v.working,"custom2").value,"unspecified");
        assert_eq!(value(&v.working,"binary").native_state,"unspecified");assert_eq!(value(&v.staged,"eol").value,"lf");assert_eq!(value(&v.working,"eol").value,"lf");
        assert_eq!(value(&v.working,"merge").value,"ours");assert_eq!(value(&v.working,"filter").value,"danger");assert!(value(&v.working,"token").masked);
        assert!(!format!("{v:?}").contains("fixture-secret"));assert!(!dir.join("FILTER_RAN").exists());assert_eq!(before,snapshot(dir));
        let sr=v.rule_sources.iter().find(|r|r.path==".gitattributes"&&r.layer=="index").unwrap();assert!(sr.present&&!sr.staged_blob_oid.is_empty());assert_eq!(sr.raw_sha256,format!("{:x}",Sha256::digest(staged)));
        let wr=v.rule_sources.iter().find(|r|r.path==".gitattributes"&&r.layer=="worktree").unwrap();assert!(wr.present);assert_eq!(wr.raw_sha256,format!("{:x}",Sha256::digest(working)));
        assert!(v.rule_sources.iter().any(|r|r.path=="asset space/.gitattributes"&&r.layer=="worktree"&&!r.present));assert!(v.rule_sources.iter().any(|r|r.path==".git/info/attributes"&&r.layer=="local"&&r.present));
        let Reply::LiveAttributes(only)=c.call(req("asset space/data.dat",true))else{panic!("cached only")};assert_eq!(only.staged,v.staged);assert!(only.working.is_empty()&&!only.worktree_checked&&only.rule_sources.iter().all(|r|r.layer!="worktree"));assert_eq!(before,snapshot(dir));
        let Reply::LiveAttributes(empty)=c.call(req("none.txt",false))else{panic!("empty")};assert_eq!((empty.staged_specified,empty.working_specified),(0,0));assert!(empty.staged.iter().chain(&empty.working).all(|r|r.native_state=="unspecified"));assert_eq!(before,snapshot(dir));
        for p in ["../outside",".git/config","asset space","asset space/data.dat/child"]{assert!(matches!(c.call(req(p,false)),Reply::Failure(_)));assert_eq!(before,snapshot(dir));}
        let wrong=LiveAttributesQuery{tree_id:"wrong".into(),path:"none.txt".into(),explicitly_local_rules_only:true,staged_only:false};assert!(matches!(c.call(Action::LiveAttributes(wrong)),Reply::Failure(_)));assert_eq!(before,snapshot(dir));
        let outside=TempDir::new().unwrap();let global=outside.path().join("global-attrs");std::fs::write(&global,b"none.txt text\n").unwrap();git(dir,&["config","core.attributesfile",global.to_str().unwrap()]);let scoped=snapshot(dir);
        let Reply::LiveAttributes(v)=c.call(req("none.txt",false))else{panic!("external local-only scope")};assert!(v.external_rules_excluded&&v.working_specified==0);assert_eq!(scoped,snapshot(dir));
        std::fs::write(dir.join(".git/index.lock"),b"foreign lock").unwrap();let locked=snapshot(dir);assert!(matches!(c.call(req("none.txt",false)),Reply::Failure(_)));assert_eq!(locked,snapshot(dir));std::fs::remove_file(dir.join(".git/index.lock")).unwrap();
        #[cfg(unix)]{
            std::fs::remove_file(dir.join(".gitattributes")).unwrap();std::os::unix::fs::symlink(&global,dir.join(".gitattributes")).unwrap();
            assert!(matches!(c.call(req("asset space/data.dat",false)),Reply::Failure(_)));
            let Reply::LiveAttributes(v)=c.call(req("asset space/data.dat",true))else{panic!("staged only ignores live rules")};assert!(!v.worktree_checked&&value(&v.staged,"diff").value=="staged");
            assert_eq!(std::fs::read_link(dir.join(".gitattributes")).unwrap(),global);std::fs::remove_file(dir.join(".gitattributes")).unwrap();std::fs::write(dir.join(".gitattributes"),working).unwrap();
        }
        // Only disposable fixture setup changes source history. Remove the
        // driver before commit so this test never invokes it.
        git(dir,&["config","--remove-section","filter.danger"]);git(dir,&["commit","-qm","base"]);let Reply::Repository(repo)=c.open(dir,true)else{panic!("born reopen")};let born=snapshot(dir);
        let Reply::LiveAttributes(v)=c.call(Action::LiveAttributes(LiveAttributesQuery{tree_id:repo.tree_id,path:"asset space/data.dat".into(),explicitly_local_rules_only:true,staged_only:false}))else{panic!("born query")};assert!(!v.unborn&&v.source_unchanged&&v.head_oid==oid(dir));assert_eq!(born,snapshot(dir));
    }
}
