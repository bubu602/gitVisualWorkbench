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
            tree_id:repo.tree_id.clone(),kind,cache_draft_seconds,hook_name:hook_name.into(),explicitly_read_hook,verify_component_cache_scope:false});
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
fn gd196_selected_cache_scope_native_identity_and_layer_both_formats(){
    use gitdock_core::pb::ComponentDiagnosticQuery;
    const MARKER:&str="gd196-synthetic-no-credential";
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();
        git(p,&["commit","--allow-empty","-qm","base"]);
        git(p,&["config","credential.helper","cache --timeout=731"]);
        git(p,&["config",&format!("credential.https://{MARKER}.example.invalid.helper"),"cache --timeout=123"]);
        std::fs::write(p.join(MARKER),b"synthetic file, not a credential").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let diagnostic=||Action::ComponentDiagnostic(ComponentDiagnosticQuery{screen:196,tree_id:repo.tree_id.clone(),message_template:String::new()});
        let query=|kind,seconds,verify|Action::ConnectionSecurity(ConnectionSecurityQuery{tree_id:repo.tree_id.clone(),kind,cache_draft_seconds:seconds,verify_component_cache_scope:verify,..Default::default()});
        let same_scope=|v:&gitdock_core::pb::ConnectionSecurity,d:&gitdock_core::pb::ComponentDiagnosticResult|{
            let scope=v.component_cache_scope.as_ref().expect("explicit proof");
            assert_eq!(scope.config_state,d.config_state);
            assert_eq!(scope.timeout_known,d.cache_timeout_known);
            assert_eq!(scope.timeout_seconds,d.cache_timeout_seconds);
            assert!(v.effective_unknown&&!v.write_allowed);
            assert!(!v.encode_to_vec().windows(MARKER.len()).any(|b|b==MARKER.as_bytes()));
        };
        let before=snapshot(p);
        let Reply::ComponentDiagnostic(first)=c.call(diagnostic())else{panic!("diagnostic")};
        assert!(first.context_verified&&first.cache_timeout_known);assert_eq!(first.config_state,"local_cache_timeout");assert_eq!(first.cache_timeout_seconds,731);
        let Reply::ConnectionSecurity(fresh)=c.call(query(2,731,true))else{panic!("selected cache proof")};same_scope(&fresh,&first);
        assert_eq!(fresh.helpers.len(),2);assert_eq!(fresh.helpers[0].timeout_seconds,731);assert!(!fresh.helpers[0].scoped&&fresh.helpers[1].scoped);
        let Reply::ConnectionSecurity(legacy)=c.call(query(2,731,false))else{panic!("legacy cache")};assert!(legacy.component_cache_scope.is_none());assert_eq!(legacy.helpers,fresh.helpers);
        assert!(matches!(c.call(query(1,0,true)),Reply::Failure(_)));assert!(matches!(c.call(query(2,0,true)),Reply::Failure(_)));assert_unchanged(&before,p);
        // A real layer hint appears while the literal direct timeout stays
        // identical. Legacy includes count remains zero; selected proof must
        // instead match the real GD196 unknown classification.
        git(p,&["config","extensions.worktreeConfig","true"]);let changed=snapshot(p);
        let Reply::ConnectionSecurity(extension)=c.call(query(2,731,true))else{panic!("extension proof")};
        let Reply::ComponentDiagnostic(extension_diag)=c.call(diagnostic())else{panic!("extension diagnostic")};same_scope(&extension,&extension_diag);
        assert_eq!(extension.includes,0);assert_eq!(extension.helpers[0].timeout_seconds,731);
        assert_eq!(extension.component_cache_scope.as_ref().unwrap().config_state,"effective_unobserved");assert!(!extension.component_cache_scope.as_ref().unwrap().timeout_known);assert_unchanged(&changed,p);
        git(p,&["config","--unset","extensions.worktreeConfig"]);
        // A conditional include subsection alone is a conservative ambiguity
        // even without a path. There is no external file to follow.
        git(p,&["config","includeIf.gitdir:fixture-only.unused","ignored"]);let changed=snapshot(p);
        let Reply::ConnectionSecurity(conditional)=c.call(query(2,731,true))else{panic!("conditional proof")};
        let Reply::ComponentDiagnostic(conditional_diag)=c.call(diagnostic())else{panic!("conditional diagnostic")};same_scope(&conditional,&conditional_diag);
        assert_eq!(conditional.includes,0);assert_eq!(conditional.component_cache_scope.as_ref().unwrap().config_state,"effective_unobserved");assert_unchanged(&changed,p);
        git(p,&["config","--unset","includeIf.gitdir:fixture-only.unused"]);
        // Default and explicit 900 have identical normalized helper metadata
        // but distinct actual direct configuration states.
        git(p,&["config","credential.helper","cache"]);let changed=snapshot(p);
        let Reply::ComponentDiagnostic(default_diag)=c.call(diagnostic())else{panic!("default diagnostic")};
        let Reply::ConnectionSecurity(default_read)=c.call(query(2,900,true))else{panic!("default proof")};same_scope(&default_read,&default_diag);assert_eq!(default_diag.config_state,"local_cache_default");assert_eq!(default_diag.cache_timeout_seconds,900);assert_unchanged(&changed,p);
        git(p,&["config","credential.helper","cache --timeout=900"]);let changed=snapshot(p);
        let Reply::ConnectionSecurity(explicit_read)=c.call(query(2,900,true))else{panic!("explicit proof")};
        assert_eq!(explicit_read.helpers,default_read.helpers);assert_eq!(explicit_read.component_cache_scope.as_ref().unwrap().config_state,"local_cache_timeout");assert_unchanged(&changed,p);
        git(p,&["config","credential.helper","cache --timeout=997"]);let changed=snapshot(p);
        let Reply::ConnectionSecurity(drift)=c.call(query(2,900,true))else{panic!("changed timeout proof")};assert_eq!(drift.component_cache_scope.as_ref().unwrap().timeout_seconds,997);assert_unchanged(&changed,p);
        git(p,&["config","credential.helper","cache --timeout=731"]);
        // Packed direct references are a supported exact source. An actual
        // same-symbolic-ref tip advance leaves HEAD bytes untouched but must
        // invalidate the opened full OID. This is a generated test repo only.
        git(p,&["pack-refs","--all"]);let packed=snapshot(p);
        let Reply::ConnectionSecurity(packed_read)=c.call(query(2,731,true))else{panic!("packed attached HEAD proof")};
        assert_eq!(packed_read.component_cache_scope.as_ref().unwrap().timeout_seconds,731);assert_unchanged(&packed,p);
        let head_file=std::fs::read(p.join(".git/HEAD")).unwrap();
        let tree=String::from_utf8(git(p,&["rev-parse","HEAD^{tree}"])).unwrap().trim().to_owned();
        let new_tip=String::from_utf8(git(p,&["commit-tree",&tree,"-p",&repo.head_oid,"-m","fixture tip advance"])).unwrap().trim().to_owned();assert_ne!(new_tip,repo.head_oid);
        git(p,&["update-ref","refs/heads/main",&new_tip,&repo.head_oid]);assert_eq!(std::fs::read(p.join(".git/HEAD")).unwrap(),head_file);let changed=snapshot(p);
        assert!(matches!(c.call(query(2,731,true)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&changed,p);
        git(p,&["update-ref","refs/heads/main",&repo.head_oid,&new_tip]);
        git(p,&["symbolic-ref","HEAD","refs/heads/fixture-other"]);let changed=snapshot(p);
        assert!(matches!(c.call(query(2,731,true)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&changed,p);
        git(p,&["symbolic-ref","HEAD","refs/heads/main"]);
        // Replace the actual repository directory at the exact same canonical
        // path with another generated repository whose direct cache timeout is
        // identical. Path and normalized metadata alone cannot prove identity.
        let other=workspace_fixture(fmt);git(other.path(),&["commit","--allow-empty","-qm","replacement"]);git(other.path(),&["config","credential.helper","cache --timeout=731"]);
        let parked=TempDir::new().unwrap();let original_git=parked.path().join("original-git");
        std::fs::rename(p.join(".git"),&original_git).unwrap();std::fs::rename(other.path().join(".git"),p.join(".git")).unwrap();
        let replaced=snapshot(p);let original=snapshot(&original_git);
        assert!(matches!(c.call(query(2,731,true)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert_unchanged(&replaced,p);assert_unchanged(&original,&original_git);
        std::fs::rename(p.join(".git"),other.path().join(".git")).unwrap();std::fs::rename(&original_git,p.join(".git")).unwrap();
        let restored=snapshot(p);let Reply::ConnectionSecurity(back)=c.call(query(2,731,true))else{panic!("restored actual repository identity")};assert_eq!(back.component_cache_scope.as_ref().unwrap().timeout_seconds,731);assert_unchanged(&restored,p);
        c.close_cleanly();
        // Separate genuinely detached and unborn generated repositories:
        // no ambient ref resolution and no object fallback for an unborn HEAD.
        for detached in [true,false]{
            let fixture=workspace_fixture(fmt);let path=fixture.path();
            if detached{git(path,&["commit","--allow-empty","-qm","detached fixture"]);git(path,&["checkout","--detach","HEAD"]);}
            git(path,&["config","credential.helper","cache --timeout=731"]);
            let mut selected=Client::new();selected.hello();let Reply::Repository(opened)=selected.open(path,true)else{panic!("detached or unborn open")};
            assert_eq!(opened.head_ref.is_empty(),detached);assert_eq!(opened.head_oid.is_empty(),!detached);
            let before=snapshot(path);
            let Reply::ComponentDiagnostic(d)=selected.call(Action::ComponentDiagnostic(ComponentDiagnosticQuery{screen:196,tree_id:opened.tree_id.clone(),message_template:String::new()}))else{panic!("detached or unborn diagnostic")};
            let Reply::ConnectionSecurity(v)=selected.call(Action::ConnectionSecurity(ConnectionSecurityQuery{tree_id:opened.tree_id.clone(),kind:2,cache_draft_seconds:731,verify_component_cache_scope:true,..Default::default()}))else{panic!("detached or unborn selected proof")};
            same_scope(&v,&d);assert_eq!(d.detached,detached);assert_eq!(d.unborn,!detached);assert_eq!(v.component_cache_scope.as_ref().unwrap().timeout_seconds,731);assert_unchanged(&before,path);selected.close_cleanly();
        }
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
