use super::*;
use gitdock_core::pb::OrdinaryBatchStatusQuery;

#[test]
fn ordinary_batch_status_actual_counts_and_readonly_both_formats(){
    if option_env!("GITDOCK_OWNED_GIT_SHA256").unwrap_or("").is_empty(){
        assert!(std::env::var_os("GITDOCK_REQUIRE_PINNED_OWNED_TEST").is_none());return;
    }
    for format in ["sha1","sha256"] {
        let d=TempDir::new().unwrap();let p=d.path();
        git(p,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
        for(k,v)in[("core.autocrlf","false"),("core.ignorecase","false"),("core.filemode","true")]{git(p,&["config",k,v]);}
        for (name,bytes) in [("changed",b"base\n".as_slice()),("missing",b"base\n"),("same",b"base\n"),(".gitignore",b"*.ignored\n")]{std::fs::write(p.join(name),bytes).unwrap();}
        git(p,&["add","."]);git(p,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false","commit","-qm","base"]);
        std::fs::write(p.join("changed"),b"staged\n").unwrap();git(p,&["add","changed"]);std::fs::write(p.join("changed"),b"live\n").unwrap();
        std::fs::remove_file(p.join("missing")).unwrap();std::fs::write(p.join("untracked"),b"untracked\n").unwrap();
        std::fs::write(p.join("skip.ignored"),b"ignored\n").unwrap();let before=snapshot(p);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let q=OrdinaryBatchStatusQuery{tree_id:repo.tree_id,head_oid:repo.head_oid,explicitly_read_selected_repository:true,explicitly_list_blocking_paths:true};
        let reply=c.call(Action::OrdinaryBatchStatus(q.clone()));
        let Reply::OrdinaryBatchStatus(v)=reply else{panic!("raw status: {reply:?}")};
        assert!(v.independently_rechecked);assert_eq!(v.object_format,format);
        assert_eq!((v.tracked_count,v.staged_count,v.modified_count,v.missing_count,v.untracked_count),(4,1,1,1,1));
        assert_eq!(v.paths.len(),3);
        assert!(v.paths.iter().any(|r|r.path_key==b"changed"&&r.display_path=="changed"&&r.staged&&r.modified&&!r.missing&&!r.untracked));
        assert!(v.paths.iter().any(|r|r.path_key==b"missing"&&r.display_path=="missing"&&!r.staged&&!r.modified&&r.missing&&!r.untracked));
        assert!(v.paths.iter().any(|r|r.path_key==b"untracked"&&r.display_path=="untracked"&&!r.staged&&!r.modified&&!r.missing&&r.untracked));
        assert_unchanged(&before,p);
        let Reply::OrdinaryBatchStatus(counts)=c.call(Action::OrdinaryBatchStatus(OrdinaryBatchStatusQuery{explicitly_list_blocking_paths:false,..q.clone()}))else{panic!("ordinary counts only")};
        assert!(counts.paths.is_empty());assert_eq!((counts.staged_count,counts.modified_count,counts.missing_count,counts.untracked_count),(1,1,1,1));assert_unchanged(&before,p);
        assert!(matches!(c.call(Action::OrdinaryBatchStatus(OrdinaryBatchStatusQuery{explicitly_read_selected_repository:false,..q.clone()})),Reply::Failure(_)));
        std::fs::write(p.join(".gitattributes"),b"changed filter=never\n").unwrap();let changed=snapshot(p);
        assert!(matches!(c.call(Action::OrdinaryBatchStatus(q)),Reply::Failure(_)));assert_unchanged(&changed,p);
    }
}
