use super::*;
use gitdock_core::pb::ConnectionSecurityQuery;
#[test]
fn connection_security_uses_real_config_and_explicit_hook_without_execution(){
    const SECURITY_MARKER:&str="gdprivacy-connection-r3p8";
    let assert_redacted=|m:&gitdock_core::pb::ConnectionSecurity|{
        assert!(!m.encode_to_vec().windows(SECURITY_MARKER.len()).any(|b|b==SECURITY_MARKER.as_bytes()),"connection security echoed sensitive fixture configuration");
    };
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();
        git(p,&["commit","--allow-empty","-qm","base"]);
        git(p,&["config","--add","credential.helper","cache --timeout=900"]);
        git(p,&["config","--add","credential.helper",&format!("store --file=/{SECURITY_MARKER}-store")]);
        git(p,&["config","--add","credential.helper",&format!("!echo {SECURITY_MARKER} > helper-forbidden")]);
        git(p,&["config",&format!("credential.https://{SECURITY_MARKER}.example.invalid.helper"),"cache"]);
        git(p,&["config","credential.useHttpPath","true"]);
        git(p,&["config","web.browser","firefox"]);
        git(p,&["config","browser.firefox.cmd",&format!("{SECURITY_MARKER}-browser-command")]);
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
        assert_redacted(&v);
        let Reply::ConnectionSecurity(v)=c.call(query(2,900,"",false))else{panic!("draft")};assert_redacted(&v);assert_eq!(v.cache_draft_seconds,900);assert!(!v.write_allowed);
        assert!(matches!(c.call(query(2,604801,"",false)),Reply::Failure(_)));
        let Reply::ConnectionSecurity(v)=c.call(query(3,0,"pre-commit",false))else{panic!("hooks")};assert_redacted(&v);assert!(v.script_lines.is_empty());assert!(v.hooks.iter().any(|h|h.name=="pre-commit"&&h.state=="readable_metadata"));
        let Reply::ConnectionSecurity(v)=c.call(query(3,0,"pre-commit",true))else{panic!("read")};assert_redacted(&v);assert_eq!(v.selected_hook_state,"read_only_text");assert!(v.script_lines.iter().any(|s|s.contains("echo fixture")));
        assert!(matches!(c.call(query(3,0,"../config",true)),Reply::Failure(_)));
        let Reply::ConnectionSecurity(v)=c.call(query(4,0,"",false))else{panic!("browser")};assert_eq!(v.browser_choice,"firefox");assert_eq!(v.custom_browser_count,1);
        assert_redacted(&v);assert_unchanged(&before,p);
        assert!(!p.join("helper-forbidden").exists()&&!p.join("hook-forbidden").exists());
        std::fs::write(p.join(".git/hooks/pre-commit"),format!("token={SECURITY_MARKER}-synthetic-fake-token\n")).unwrap();
        let before=snapshot(p);let Reply::ConnectionSecurity(v)=c.call(query(3,0,"pre-commit",true))else{panic!("masked")};assert_redacted(&v);assert_eq!(v.selected_hook_state,"withheld_sensitive");assert!(v.script_lines.is_empty());assert_unchanged(&before,p);
        git(p,&["config","core.hooksPath",&format!("{SECURITY_MARKER}-hooks-path")]);
        let before=snapshot(p);let Reply::ConnectionSecurity(v)=c.call(query(3,0,"pre-commit",true))else{panic!("custom")};assert_redacted(&v);assert_eq!(v.selected_hook_state,"effective_path_unknown");assert!(v.hooks.is_empty()&&v.script_lines.is_empty());assert_unchanged(&before,p);
    }
}

#[test]
fn transport_components_mask_address_and_observe_direct_policy_both_formats(){
    use gitdock_core::pb::TransportSecurityQuery;
    for fmt in ["sha1","sha256"]{
        let r=workspace_fixture(fmt);let p=r.path();
        git(p,&["commit","--allow-empty","-qm","base"]);
        git(p,&["config","remote.origin.url","https://username:secret-value@example.invalid/private-path?token=private-token"]);
        git(p,&["config","--add","remote.origin.url","ftp://some-user:some-secret@mirror.example.invalid/folder"]);
        git(p,&["config","--add","remote.origin.pushurl","ext::untrusted-helper --argument"]);
        git(p,&["config","--add","remote.origin.pushurl","fd::3,4/socket"]);
        git(p,&["config","http.sslVerify","false"]);git(p,&["config","protocol.ftp.allow","never"]);
        git(p,&["config","http.https://example.invalid.sslVerify","true"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let before=snapshot(p);
        let real=String::from_utf8(git(p,&["--list-cmds=builtins,main"])).unwrap();
        for kind in 1..=8{
            let q=TransportSecurityQuery{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),kind};
            let Reply::TransportSecurity(v)=c.call(Action::TransportSecurity(q))else{panic!("transport")};
            assert_eq!(v.kind,kind);assert_eq!(v.endpoints.len(),4);assert_eq!(v.endpoints[0].host,"example.invalid");assert_eq!(v.endpoints[1].host,"mirror.example.invalid");
            assert_eq!(v.endpoints[2].protocol,"ext");assert_eq!(v.endpoints[3].protocol,"fd");assert!(v.endpoints.iter().all(|e|e.redacted));
            assert!(!v.session_verified&&!v.write_allowed);assert!(v.policy_blocked);assert_eq!(v.tls_verify,"false");assert_eq!(v.scoped_tls_count,1);
            if kind==5{assert_eq!(v.protocol_policy,"never")}
            assert!(v.catalog_observed);assert_eq!(v.component_listed,real.lines().any(|l|l==v.component));
            let bytes=v.encode_to_vec();for secret in ["username","secret-value","private-path","private-token","some-user","some-secret","untrusted-helper","3,4/socket"]{assert!(!bytes.windows(secret.len()).any(|b|b==secret.as_bytes()),"leaked {secret}")}
        }
        for name in ["missing","../escape"]{assert!(matches!(c.call(Action::TransportSecurity(TransportSecurityQuery{tree_id:repo.tree_id.clone(),remote_name:name.into(),kind:1})),Reply::Failure(_)));}
        assert_unchanged(&before,p);c.close_cleanly();
    }
}
