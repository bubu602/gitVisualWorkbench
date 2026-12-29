use super::*;
#[test]
fn replacements_observe_packed_loose_missing_and_type_mismatch_both_formats(){
    use gitdock_core::pb::ReplacementQuery;
    for format in ["sha1","sha256"]{
        let d=workspace_fixture(format);let dir=d.path();std::fs::write(dir.join("a"),b"old\n").unwrap();
        git(dir,&["add","a"]);git(dir,&["commit","-qm","initial"]);let src=oid(dir);
        let blob=String::from_utf8(git(dir,&["rev-parse","HEAD:a"])).unwrap().trim().to_owned();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let req=||Action::Replacements(ReplacementQuery{tree_id:repo.tree_id.clone()});
        let Reply::Replacements(v)=c.call(req())else{panic!("empty")};assert_eq!(v.total,0);
        let reference=format!("refs/replace/{src}");git(dir,&["update-ref",&reference,&blob]);git(dir,&["--no-replace-objects","pack-refs","--all"]);
        let before=snapshot(dir);let Reply::Replacements(v)=c.call(req())else{panic!("packed")};
        assert_eq!(v.total,1);let row=&v.rows[0];assert_eq!((&row.original,&row.replacement),(&src,&blob));
        assert_eq!((&*row.original_type,&*row.replacement_type),("commit","blob"));assert_eq!(before,snapshot(dir));
        let rep=dir.join(".git/refs/replace");std::fs::create_dir_all(&rep).unwrap();let unknown="1".repeat(src.len());let missing="2".repeat(src.len());
        std::fs::write(rep.join(&src),format!("{unknown}\n")).unwrap();std::fs::write(rep.join(&missing),format!("{blob}\n")).unwrap();
        let before=snapshot(dir);let Reply::Replacements(v)=c.call(req())else{panic!("loose")};assert_eq!(v.total,2);
        assert!(v.rows.iter().any(|r|r.original==src&&r.original_type=="commit"&&r.replacement==unknown&&r.replacement_type.is_empty()));
        assert!(v.rows.iter().any(|r|r.original==missing&&r.original_type.is_empty()&&r.replacement_type=="blob"));
        assert_eq!(before,snapshot(dir));
        for i in 1..=101{let key=format!("{i:0width$x}",width=src.len());std::fs::write(rep.join(key),format!("{blob}\n")).unwrap();}
        let Reply::Replacements(v)=c.call(req())else{panic!("capped page")};assert_eq!((v.total,v.rows.len()),(103,100));assert!(v.rows.windows(2).all(|pair|pair[0].original<pair[1].original));
        std::fs::write(rep.join(&src),b"ref: refs/heads/main\n").unwrap();assert!(matches!(c.call(req()),Reply::Failure(_)));
        std::fs::write(rep.join(&src),format!("{unknown}\n")).unwrap();
        std::fs::write(dir.join(".git/objects/info/alternates"),b"\n").unwrap();
        assert!(matches!(c.call(req()),Reply::Failure(_)));std::fs::remove_file(dir.join(".git/objects/info/alternates")).unwrap();
        git(dir,&["config","includeIf.gitdir:x.path","outside"]);assert!(matches!(c.call(req()),Reply::Failure(_)));
    }
}
