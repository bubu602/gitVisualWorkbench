use super::*;
#[test]
fn private_reference_storage_native_verifier_both_formats(){
    use gitdock_core::pb::RefStorageQuery;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);
        git(dir,&["branch","local"]);git(dir,&["tag","tag"]);git(dir,&["pack-refs","--all"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let req=||Action::RefStorage(RefStorageQuery{tree_id:repo.tree_id.clone(),strict:true});
        let before=snapshot(dir);
        let mut command=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){command.env_remove(k);}}
        let native=command.current_dir(dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
            .args(["refs","verify","-h"]).output().unwrap();
        let native_support=native.stdout.windows(b"git refs verify".len()).chain(native.stderr.windows(b"git refs verify".len())).any(|p|p==b"git refs verify");
        let Reply::RefStorage(v)=c.call(req())else{panic!("storage")};assert_eq!(v.available,native_support);
        assert_eq!(v.backend,"files");assert_eq!(v.status,if v.available{"passed"}else{"unavailable"});assert_eq!(before,snapshot(dir));
        let native=v.available;
        let path=dir.join(".git/refs/heads/broken");std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path,b"password=never-show-fixture\n").unwrap();
        let before=snapshot(dir);
        let Reply::RefStorage(v)=c.call(req())else{panic!("diagnostics")};
        assert_eq!(v.status,if native{"failed"}else{"unavailable"});
        if native{assert!(!v.issues.is_empty());assert!(v.issues.iter().any(|i|i.severity=="error"));assert!(!format!("{v:?}").contains("never-show-fixture"));}
        assert_eq!(before,snapshot(dir));
        std::fs::write(&path,b"ref: ../../outside-secret\n").unwrap();
        let Reply::RefStorage(v)=c.call(req())else{panic!("symbolic")};if native{assert_eq!(v.status,"failed");assert!(v.issues.iter().any(|i|i.diagnostic_code=="badSymbolicTarget"));}
        std::fs::write(dir.join(".git/HEAD.lock"),b"lock").unwrap();assert!(matches!(c.call(req()),Reply::Failure(_)));
        std::fs::remove_file(dir.join(".git/HEAD.lock")).unwrap();git(dir,&["config","include.path","outside"]);assert!(matches!(c.call(req()),Reply::Failure(_)));
    }
}
#[test]
fn local_ref_exact_suffix_prefix_and_merged_real_protocol_both_formats(){
    use gitdock_core::pb::RefLookupQuery;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();git(dir,&["commit","--allow-empty","-qm","base"]);let base=oid(dir);
        git(dir,&["branch","merged"]);git(dir,&["checkout","-qb","unmerged"]);git(dir,&["commit","--allow-empty","-qm","side"]);git(dir,&["checkout","-q","main"]);
        git(dir,&["commit","--allow-empty","-qm","main update"]);let head=oid(dir);
        git(dir,&["tag","main",&base]);git(dir,&["tag","-am","annotated","annotated",&head]);git(dir,&["pack-refs","--all"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let req=|name:&str,exact,enumerate,merged_only,include_peeled|Action::RefLookup(RefLookupQuery{tree_id:repo.tree_id.clone(),name:name.into(),exact,enumerate,merged_only,include_peeled,newest_first:true});
        let before=snapshot(dir);
        let Reply::RefLookup(v)=c.call(req("refs/heads/main",true,false,false,false))else{panic!("exact")};
        assert_eq!(v.rows.len(),1);assert_eq!(v.rows[0].oid,head);
        let Reply::RefLookup(v)=c.call(req("main",false,false,false,false))else{panic!("suffix")};assert_eq!(v.rows.len(),2);
        let Reply::RefLookup(v)=c.call(req("refs/tags/annotated",true,false,false,true))else{panic!("tag")};assert_eq!(v.rows[0].peeled_oid,head);
        let Reply::RefLookup(v)=c.call(req("refs/heads/not-found",true,false,false,false))else{panic!("absent")};assert!(v.rows.is_empty());
        let Reply::RefLookup(v)=c.call(req("refs/heads/no-match/",false,true,false,false))else{panic!("prefix")};assert!(v.rows.is_empty());
        let Reply::RefLookup(v)=c.call(req("refs/heads/",false,true,true,false))else{panic!("merged")};
        assert_eq!(v.merged_target,head);assert!(v.rows.iter().any(|r|r.name=="refs/heads/merged"));assert!(!v.rows.iter().any(|r|r.name=="refs/heads/unmerged"));
        let Action::RefLookup(mut by_name)=req("refs/heads/",false,true,false,false)else{unreachable!()};
        by_name.newest_first=false;let Reply::RefLookup(v)=c.call(Action::RefLookup(by_name))else{panic!("name sort")};
        assert_eq!(v.rows.iter().map(|r|r.name.as_str()).collect::<Vec<_>>(),["refs/heads/main","refs/heads/merged","refs/heads/unmerged"]);
        assert_eq!(before,snapshot(dir));assert!(matches!(c.call(req("main",true,false,false,false)),Reply::Failure(_)));
        let heads=dir.join(".git/refs/heads");std::fs::create_dir_all(&heads).unwrap();
        std::fs::write(heads.join("bad"),b"invalid\n").unwrap();std::fs::write(heads.join("symbol"),b"ref: refs/heads/main\n").unwrap();std::fs::write(heads.join("missing"),format!("{}\n","1".repeat(head.len()))).unwrap();
        for (name,state) in [("bad","broken"),("symbol","symbolic"),("missing","missing_object")]{
            let Reply::RefLookup(v)=c.call(req(&format!("refs/heads/{name}"),true,false,false,false))else{panic!("diagnostic")};assert_eq!(v.rows.len(),1);assert_eq!(v.rows[0].state,state);
        }
    }
}
