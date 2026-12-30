use super::*;
#[test]
fn committed_file_hash_matches_git_both_formats_and_refuses_live_effects(){
    use gitdock_core::pb::FileHashQuery;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();std::fs::write(p.join("focus.txt"),b"head\n").unwrap();
        git(p,&["add","focus.txt"]);git(p,&["commit","-qm","base"]);
        std::fs::write(p.join("focus.txt"),b"live\r\n").unwrap();std::fs::write(p.join("other"),b"untracked").unwrap();
        std::fs::write(p.join(".gitattributes"),b"focus.txt text eol=lf\n").unwrap();
        let expected=String::from_utf8(git(p,&["rev-parse","HEAD:focus.txt"])).unwrap().trim().to_owned();
        let mut c=Client::new();c.hello();let Reply::Repository(r)=c.open(p,true)else{panic!("open")};
        let req=|path:&str,confirm,filters,write|Action::FileHash(FileHashQuery{tree_id:r.tree_id.clone(),path_key:path.as_bytes().to_vec(),
            confirm_raw:confirm,use_filters:filters,write_object:write,committed_only:true});
        let before=snapshot(p);
        let Reply::FileHash(v)=c.call(req("focus.txt",true,false,false))else{panic!("hash")};assert_eq!(v.oid,expected);assert_eq!(v.size,5);assert!(v.committed_only);
        let Action::FileHash(mut live)=req("focus.txt",true,false,false)else{unreachable!()};live.committed_only=false;
        assert!(matches!(c.call(Action::FileHash(live)),Reply::Failure(_)));
        for bad in [req("focus.txt",false,false,false),req("focus.txt",true,true,false),req("focus.txt",true,false,true),
                    req("other",true,false,false),req(".git/config",true,false,false),req("../focus.txt",true,false,false)]{assert!(matches!(c.call(bad),Reply::Failure(_)));}
        assert_eq!(before,snapshot(p));
        std::fs::write(p.join("focus.txt"),b"changed").unwrap();
        let Reply::FileHash(v)=c.call(req("focus.txt",true,false,false))else{panic!("recompute")};assert_eq!(v.oid,expected);
        #[cfg(unix)]{
            std::fs::remove_file(p.join("focus.txt")).unwrap();std::os::unix::fs::symlink("other",p.join("focus.txt")).unwrap();
            let Reply::FileHash(v)=c.call(req("focus.txt",true,false,false))else{panic!("immutable committed")};assert_eq!(v.oid,expected);
            std::fs::remove_file(p.join("focus.txt")).unwrap();
        }
        std::fs::write(p.join("focus.txt"),vec![b'x';4*1024*1024+1]).unwrap();
        let Reply::FileHash(v)=c.call(req("focus.txt",true,false,false))else{panic!("immutable committed")};assert_eq!(v.oid,expected);
        git(p,&["config","include.path","outside"]);assert!(matches!(c.call(req("focus.txt",true,false,false)),Reply::Failure(_)));
    }
}
