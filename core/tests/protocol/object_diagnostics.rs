use super::*;
#[test]
fn index_stage_inspection_real_protocol_both_formats(){
    use gitdock_core::pb::IndexInspectQuery;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::create_dir(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/conflict"),b"first").unwrap();std::fs::write(dir.join("ordinary"),b"normal").unwrap();
        git(dir,&["add","."]);git(dir,&["commit","-qm","base"]);
        let blob=String::from_utf8(git(dir,&["rev-parse","HEAD:src/conflict"])).unwrap().trim().to_owned();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let req=|path:&str,conflicts_only|Action::IndexInspect(IndexInspectQuery{tree_id:repo.tree_id.clone(),path_prefix:path.as_bytes().to_vec(),conflicts_only});
        git(dir,&["update-index","--force-remove","--","src/conflict"]);
        let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
        let mut child=cmd.current_dir(dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
            .args(["update-index","--index-info"]).stdin(Stdio::piped()).spawn().unwrap();
        let mut input=child.stdin.take().unwrap();
        writeln!(input,"100644 {blob} 1\tsrc/conflict\n100644 {blob} 3\tsrc/conflict").unwrap();drop(input);assert!(child.wait().unwrap().success());
        let before=snapshot(dir);
        let Reply::IndexInspect(v)=c.call(req("src/",true))else{panic!("index")};
        assert!(v.index_present);assert_eq!(v.rows.len(),1);assert_eq!(v.rows[0].path_key,b"src/conflict");
        assert_eq!(v.rows[0].stages.iter().map(|s|s.stage).collect::<Vec<_>>(),vec![1,3]);assert_eq!(v.rows[0].stages[0].oid,blob);
        let Reply::IndexInspect(v)=c.call(req("",false))else{panic!("all")};assert_eq!(v.rows.len(),2);assert_eq!(v.rows[0].stages[0].stage,0);
        let Reply::IndexInspect(v)=c.call(req("other",true))else{panic!("scope")};assert!(v.rows.is_empty());
        assert_eq!(before,snapshot(dir));for bad in ["../src","/"]{assert!(matches!(c.call(req(bad,false)),Reply::Failure(_)));}
        git(dir,&["config","include.path","outside"]);assert!(matches!(c.call(req("",false)),Reply::Failure(_)));
    }
}
#[test]
fn inspector_commit_tree_blob_tag_navigation_real_protocol_both_formats(){
    use gitdock_core::pb::ObjectInspectQuery;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::write(dir.join("f"),br#"{"api_key":"fixture-value"}"#).unwrap();
        git(dir,&["add","."]);git(dir,&["commit","-qm","base"]);let head=oid(dir);git(dir,&["tag","-am","tag fixture","annotated"]);
        let tag=String::from_utf8(git(dir,&["rev-parse","refs/tags/annotated"])).unwrap().trim().to_owned();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let req=|oid:&str,trail:Vec<String>,size_only|Action::ObjectInspect(ObjectInspectQuery{tree_id:repo.tree_id.clone(),oid:oid.into(),trail,size_only});
        let before=snapshot(dir);
        let Reply::ObjectInspect(v)=c.call(req(&head,vec![],false))else{panic!("commit")};assert_eq!(v.kind,"commit");
        let tree=v.fields.iter().find(|r|r.name=="tree").unwrap().target_oid.clone();assert!(!tree.is_empty());
        assert!(v.fields.iter().all(|r|!r.value.contains("@example.invalid")));
        let Reply::ObjectInspect(v)=c.call(req(&tree,vec![head.clone()],false))else{panic!("tree")};assert_eq!(v.kind,"tree");
        assert_eq!(v.selection.unwrap().trail,[head.clone()]);assert_eq!(v.fields[0].name,"f");
        let blob=v.fields[0].target_oid.clone();
        let Reply::ObjectInspect(v)=c.call(req(&blob,vec![head.clone(),tree],false))else{panic!("blob")};assert_eq!(v.kind,"blob");
        assert!(v.fields[0].value.contains("敏感")&&!v.fields[0].value.contains("fixture-value"));
        let Reply::ObjectInspect(v)=c.call(req(&tag,vec![],false))else{panic!("tag")};assert_eq!(v.kind,"tag");assert_eq!(v.fields[0].target_oid,head);
        let Reply::ObjectInspect(v)=c.call(req(&blob,vec![],true))else{panic!("size")};assert!(v.size>0&&v.fields.is_empty());
        for bad in [&head[..8],"HEAD",&"1".repeat(head.len())]{assert!(matches!(c.call(req(bad,vec![],false)),Reply::Failure(_)));}
        assert_eq!(before,snapshot(dir));
    }
}
