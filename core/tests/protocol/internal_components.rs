use super::*;
use gitdock_core::pb::ComponentDiagnosticQuery;
#[test]
fn internal_component_catalog_direct_config_and_literal_preview_both_formats(){
    for fmt in ["sha1","sha256"]{
        let dir=workspace_fixture(fmt);let root=dir.path();
        std::fs::write(root.join("f"),b"one\n").unwrap();git(root,&["add","f"]);git(root,&["commit","-qm","base"]);
        git(root,&["config","core.fsmonitor","false"]);
        git(root,&["config","credential.helper","cache --timeout=720"]);
        // A helper or secret-like local config must not run or return values.
        git(root,&["config","alias.init-db","!echo SHOULD_NOT_RUN"]);
        let expected=String::from_utf8(git(root,&["branch","--show-current"])).unwrap().trim().to_owned();
        let before=snapshot(root);let mut c=Client::new();c.hello();
        let Reply::ComponentDiagnostic(v)=c.call(Action::ComponentDiagnostic(ComponentDiagnosticQuery{screen:188,..Default::default()}))else{panic!("no context catalog")};
        assert!(!v.context_verified);assert!(v.tree_id.is_empty());
        let Reply::Repository(repo)=c.open(root,true)else{panic!("repository")};
        let make=|screen|ComponentDiagnosticQuery{screen,tree_id:repo.tree_id.clone(),..Default::default()};
        let builtins=git(root,&["--list-cmds=builtins"]);let listed=git(root,&["--list-cmds=main,others"]);
        let names=["init-db","fsck-objects","pickaxe","stage","fsmonitor--daemon","checkout--worker","upload-archive--writer","submodule--helper","credential-cache--daemon","gui--askpass","gui--askyesno","sh-i18n","sh-i18n--envsubst","sh-setup"];
        let has=|rows:&[u8],name:&str|rows.split(|b|*b==b'\n').any(|r|r.strip_suffix(b"\r").unwrap_or(r)==name.as_bytes());
        for screen in 188..=201{
            let Reply::ComponentDiagnostic(v)=c.call(Action::ComponentDiagnostic(make(screen)))else{panic!("screen {screen}")};
            assert!(v.context_verified);assert_eq!(v.screen,screen);assert_eq!(v.display_branch,expected);
            let name=names[(screen-188) as usize];
            let state=if has(&builtins,name){"builtin_listed"}else if has(&listed,name){"catalog_listed"}else{"not_listed"};
            assert_eq!(v.catalog_state,state,"catalog screen {screen}");
            if screen==192{assert_eq!(v.config_state,"local_disabled");}
            if screen==196{assert_eq!(v.config_state,"local_cache_timeout");assert_eq!(v.cache_timeout_seconds,720);assert!(v.cache_timeout_known);}
        }
        let q=|template:&str|Action::ComponentDiagnostic(ComponentDiagnosticQuery{message_template:template.into(),..make(200)});
        let Reply::ComponentDiagnostic(v)=c.call(q("Branch ${branch} $branch $HOME ${SECRET} $(printf no)"))else{panic!("preview")};
        assert_eq!(v.message_preview,format!("Branch {expected} {expected} $HOME ${{SECRET}} $(printf no)"));assert!(v.missing_placeholder);
        let Reply::ComponentDiagnostic(v)=c.call(q("token=DO_NOT_SHOW"))else{panic!("redaction")};assert!(v.source_hidden);assert!(!v.message_preview.contains("DO_NOT_SHOW"));
        assert!(matches!(c.call(Action::ComponentDiagnostic(make(187))),Reply::Failure(_)));
        assert!(matches!(c.call(Action::ComponentDiagnostic(ComponentDiagnosticQuery{message_template:"unexpected".into(),..make(189)})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::ComponentDiagnostic(ComponentDiagnosticQuery{tree_id:"no-context".into(),..make(201)})),Reply::Failure(_)));
        assert_eq!(before,snapshot(root));
        git(root,&["config","--add","credential.helper","!printf SECRET_DO_NOT_DISCLOSE"]);
        let before=snapshot(root);
        let Reply::ComponentDiagnostic(v)=c.call(Action::ComponentDiagnostic(make(196)))else{panic!("multiple")};assert_eq!(v.config_state,"local_multiple");assert!(!v.cache_timeout_known);
        assert_eq!(before,snapshot(root));
        git(root,&["branch","other"]);
        git(root,&["symbolic-ref","HEAD","refs/heads/other"]);
        assert!(matches!(c.call(Action::ComponentDiagnostic(make(200))),Reply::Failure(_)));
        git(root,&["symbolic-ref","HEAD","refs/heads/main"]);
        let q=make(201);let moved=root.join(".git-away");std::fs::rename(root.join(".git"),&moved).unwrap();
        assert!(matches!(c.call(Action::ComponentDiagnostic(q.clone())),Reply::Failure(_)));
        // Canonical path and matching HEAD bytes alone cannot prove this is
        // the original opened repository. A replacement metadata directory
        // at the identical path must not unlock retained component navigation.
        std::fs::create_dir(root.join(".git")).unwrap();
        std::fs::copy(moved.join("HEAD"),root.join(".git/HEAD")).unwrap();
        assert!(matches!(c.call(Action::ComponentDiagnostic(q)),Reply::Failure(_)));
        std::fs::remove_file(root.join(".git/HEAD")).unwrap();
        std::fs::remove_dir(root.join(".git")).unwrap();
        std::fs::rename(&moved,root.join(".git")).unwrap();
    }
}
