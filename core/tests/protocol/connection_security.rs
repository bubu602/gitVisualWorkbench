use super::*;
use gitdock_core::pb::ConnectionSecurityQuery;
#[test]
fn connection_security_uses_real_config_and_explicit_hook_without_execution(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();
        git(p,&["commit","--allow-empty","-qm","base"]);
        git(p,&["config","--add","credential.helper","cache --timeout=900"]);
        git(p,&["config","--add","credential.helper","store --file=/private-secret"]);
        git(p,&["config","--add","credential.helper","!echo forbidden > helper-forbidden"]);
        git(p,&["config","credential.https://private.example.helper","cache"]);
        git(p,&["config","credential.useHttpPath","true"]);
        git(p,&["config","web.browser","firefox"]);
        git(p,&["config","browser.firefox.cmd","private-browser-command"]);
        std::fs::create_dir_all(p.join(".git/hooks")).unwrap();
        std::fs::write(p.join(".git/hooks/pre-commit"),"#!/bin/sh\necho fixture > hook-forbidden\n").unwrap();
        #[cfg(unix)]{
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(p.join(".git/hooks/pre-commit"),std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let query=|kind,cache_draft_seconds,hook_name:&str,explicitly_read_hook|Action::ConnectionSecurity(ConnectionSecurityQuery{
            tree_id:repo.tree_id.clone(),kind,cache_draft_seconds,hook_name:hook_name.into(),explicitly_read_hook});
        let before=snapshot(p);
        let Reply::ConnectionSecurity(v)=c.call(query(1,0,"",false))else{panic!("security")};
        assert!(v.effective_unknown&&!v.write_allowed&&v.capability_list_observed);
        assert_eq!(v.helpers.len(),4);assert_eq!(v.helpers[0].timeout_seconds,900);assert!(v.helpers[1].plaintext_risk);
        assert!(v.helpers.iter().any(|h|h.scoped));assert!(v.helpers.iter().any(|h|h.kind=="custom"));
        assert!(!v.encode_to_vec().windows(7).any(|s|s==b"private"));
        let Reply::ConnectionSecurity(v)=c.call(query(2,900,"",false))else{panic!("draft")};assert_eq!(v.cache_draft_seconds,900);assert!(!v.write_allowed);
        assert!(matches!(c.call(query(2,604801,"",false)),Reply::Failure(_)));
        let Reply::ConnectionSecurity(v)=c.call(query(3,0,"pre-commit",false))else{panic!("hooks")};assert!(v.script_lines.is_empty());assert!(v.hooks.iter().any(|h|h.name=="pre-commit"&&h.state=="readable_metadata"));
        let Reply::ConnectionSecurity(v)=c.call(query(3,0,"pre-commit",true))else{panic!("read")};assert_eq!(v.selected_hook_state,"read_only_text");assert!(v.script_lines.iter().any(|s|s.contains("echo fixture")));
        assert!(matches!(c.call(query(3,0,"../config",true)),Reply::Failure(_)));
        let Reply::ConnectionSecurity(v)=c.call(query(4,0,"",false))else{panic!("browser")};assert_eq!(v.browser_choice,"firefox");assert_eq!(v.custom_browser_count,1);
        assert!(!v.encode_to_vec().windows(7).any(|s|s==b"private"));assert_unchanged(&before,p);
        assert!(!p.join("helper-forbidden").exists()&&!p.join("hook-forbidden").exists());
        std::fs::write(p.join(".git/hooks/pre-commit"),"token=synthetic-fake-token\n").unwrap();
        let before=snapshot(p);let Reply::ConnectionSecurity(v)=c.call(query(3,0,"pre-commit",true))else{panic!("masked")};assert_eq!(v.selected_hook_state,"withheld_sensitive");assert!(v.script_lines.is_empty());assert_unchanged(&before,p);
        git(p,&["config","core.hooksPath","private-path"]);
        let before=snapshot(p);let Reply::ConnectionSecurity(v)=c.call(query(3,0,"pre-commit",true))else{panic!("custom")};assert_eq!(v.selected_hook_state,"effective_path_unknown");assert!(v.hooks.is_empty()&&v.script_lines.is_empty());assert_unchanged(&before,p);
    }
}
