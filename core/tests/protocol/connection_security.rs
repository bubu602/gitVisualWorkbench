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
            let q=TransportSecurityQuery{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),kind,..Default::default()};
            let Reply::TransportSecurity(v)=c.call(Action::TransportSecurity(q))else{panic!("transport")};
            assert_eq!(v.kind,kind);assert_eq!(v.endpoints.len(),4);assert_eq!(v.endpoints[0].host,"example.invalid");assert_eq!(v.endpoints[1].host,"mirror.example.invalid");
            assert_eq!(v.endpoints[2].protocol,"ext");assert_eq!(v.endpoints[3].protocol,"fd");assert!(v.endpoints.iter().all(|e|e.redacted));
            assert!(!v.session_verified&&!v.write_allowed);assert!(v.policy_blocked);assert_eq!(v.tls_verify,"false");assert_eq!(v.scoped_tls_count,1);
            if kind==5{assert_eq!(v.protocol_policy,"never")}
            assert!(v.catalog_observed);assert_eq!(v.component_listed,real.lines().any(|l|l==v.component));
            let bytes=v.encode_to_vec();for secret in ["username","secret-value","private-path","private-token","some-user","some-secret","untrusted-helper","3,4/socket"]{assert!(!bytes.windows(secret.len()).any(|b|b==secret.as_bytes()),"leaked {secret}")}
        }
        for name in ["missing","../escape"]{assert!(matches!(c.call(Action::TransportSecurity(TransportSecurityQuery{tree_id:repo.tree_id.clone(),remote_name:name.into(),kind:1,..Default::default()})),Reply::Failure(_)));}
        assert_unchanged(&before,p);c.close_cleanly();
    }
}


#[cfg(target_os="linux")]
#[test]
fn gd164_unlisted_bundled_helper_inventory_nonplaintext_alternative_both_formats(){
    use gitdock_core::pb::CredentialHelperInventoryState as Inventory;
    const MARKER:&str="gd164-synthetic-not-a-credential";
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();
        git(p,&["commit","--allow-empty","-qm","base"]);
        let native=String::from_utf8(git(p,&["--list-cmds=builtins,main"])).unwrap();
        assert!(native.lines().any(|s|s=="credential-cache"));
        let missing=["wincred","osxkeychain","libsecret"].into_iter().find(|name|!native.lines().any(|s|s==format!("credential-{name}"))).expect("actual missing bundled helper");
        git(p,&["config","--add","credential.helper",missing]);
        git(p,&["config","--add","credential.helper","cache"]);
        git(p,&["config","--add","credential.helper",&format!("store --file={MARKER}")]);
        git(p,&["config","--add","credential.helper",&format!("!echo {MARKER} > helper-forbidden")]);
        git(p,&["config",&format!("credential.https://{MARKER}.example.invalid.helper"),"cache"]);
        std::fs::write(p.join(MARKER),b"synthetic file, not a credential").unwrap();
        // A controlled PATH-only helper really appears in Git's broader
        // command listing, but must never count as the new bundled
        // observation or be invoked. Do not change the parent process PATH.
        use std::os::unix::fs::PermissionsExt;
        let path_only=TempDir::new().unwrap();let fake=path_only.path().join(format!("git-credential-{missing}"));let invoked=path_only.path().join("invoked");
        std::fs::write(&fake,format!("#!/bin/sh\nprintf invoked > '{}'\nexit 79\n",invoked.display())).unwrap();
        std::fs::set_permissions(&fake,std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut native=Command::new(executable());
        for (key,_) in std::env::vars_os(){if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){native.env_remove(key);}}
        let broad=native.current_dir(path_only.path()).env("PATH",path_only.path()).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").arg("--list-cmds=builtins,main,others").output().unwrap();
        assert!(broad.status.success()&&String::from_utf8(broad.stdout).unwrap().lines().any(|s|s==format!("credential-{missing}")));
        let mut isolated=Command::new(executable());
        for (key,_) in std::env::vars_os(){if key.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){isolated.env_remove(key);}}
        // Real malformed ancestor repository config would break discovery;
        // explicitly binding the empty private directory must bypass it.
        let ambient=workspace_fixture(fmt);std::fs::write(ambient.path().join(".git/config"),b"[broken\n").unwrap();
        let temp=ambient.path().join("private-temp");std::fs::create_dir(&temp).unwrap();
        let unpinned=isolated.current_dir(&temp).env_remove("PATH").env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").arg("--list-cmds=builtins,main").output().unwrap();
        assert!(!unpinned.status.success());
        let isolated=isolated.env("GIT_DIR",&temp).output().unwrap();
        assert!(isolated.status.success()&&!String::from_utf8(isolated.stdout).unwrap().lines().any(|s|s==format!("credential-{missing}")));
        let ambient_before=snapshot(ambient.path());
        let child=Command::new(env!("CARGO_BIN_EXE_gitdock-core")).env("PATH",path_only.path()).env("TMPDIR",&temp).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let mut c=Client{child,id:0};c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let q=|kind|Action::ConnectionSecurity(ConnectionSecurityQuery{tree_id:repo.tree_id.clone(),kind,..Default::default()});
        let before=snapshot(p);
        let Reply::ConnectionSecurity(v)=c.call(q(1))else{panic!("actual helper inventory")};
        assert!(v.effective_unknown&&!v.write_allowed);assert_eq!(v.helpers.len(),5);
        assert_eq!(v.helpers[0].kind,missing);assert_eq!(v.helpers[0].inventory_state,Inventory::NotListed as i32);
        assert_eq!(v.helpers[1].kind,"cache");assert_eq!(v.helpers[1].inventory_state,Inventory::Listed as i32);
        assert!(v.helpers[2].plaintext_risk&&v.helpers[4].scoped);
        assert!(v.helpers[2..].iter().all(|h|h.inventory_state==Inventory::Unspecified as i32));
        assert!(!v.encode_to_vec().windows(MARKER.len()).any(|w|w==MARKER.as_bytes()));assert_unchanged(&before,p);
        // Existing GD165 observation does not acquire new per-row inventory.
        let Reply::ConnectionSecurity(legacy)=c.call(q(2))else{panic!("legacy")};
        assert!(legacy.helpers.iter().all(|h|h.inventory_state==Inventory::Unspecified as i32));assert_unchanged(&before,p);
        // Real actor changes the exact simple cache spelling into arguments.
        // Do not infer an executable identity or availability from a prefix.
        git(p,&["config","--fixed-value","--replace-all","credential.helper","cache --timeout=731","cache"]);
        let changed=snapshot(p);
        let Reply::ConnectionSecurity(args)=c.call(q(1))else{panic!("fresh direct read")};
        assert_eq!(args.helpers[1].kind,"cache");assert_eq!(args.helpers[1].timeout_seconds,731);
        assert_eq!(args.helpers[1].inventory_state,Inventory::Unspecified as i32);assert_unchanged(&changed,p);
        // Same-spelling different actual metadata directory cannot inherit
        // the new selected physical inventory from the originally opened one.
        let replacement=workspace_fixture(fmt);git(replacement.path(),&["commit","--allow-empty","-qm","replacement"]);
        std::fs::copy(p.join(".git/config"),replacement.path().join(".git/config")).unwrap();
        let parked=TempDir::new().unwrap();let old=parked.path().join("old-git");
        std::fs::rename(p.join(".git"),&old).unwrap();std::fs::rename(replacement.path().join(".git"),p.join(".git")).unwrap();
        let replaced=snapshot(p);let original=snapshot(&old);
        match c.call(q(1)){Reply::ConnectionSecurity(v)=>assert!(v.helpers.iter().all(|h|h.inventory_state==Inventory::Unspecified as i32)),Reply::Failure(_)=>{},_=>panic!("unexpected stale result")}
        assert_unchanged(&replaced,p);assert_unchanged(&original,&old);
        std::fs::rename(p.join(".git"),replacement.path().join(".git")).unwrap();std::fs::rename(&old,p.join(".git")).unwrap();
        assert_unchanged(&changed,p);assert!(!p.join("helper-forbidden").exists()&&!invoked.exists());c.close_cleanly();assert_unchanged(&ambient_before,ambient.path());
    }
}


#[cfg(target_os="linux")]
#[test]
fn gd164_same_byte_config_inode_replacement_during_inventory_fails_closed(){
    use std::os::unix::fs::{PermissionsExt,MetadataExt};
    let quote=|p:&Path|format!("'{}'",p.to_str().unwrap().replace('\'',"'\\''"));
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();git(p,&["commit","--allow-empty","-qm","base"]);
        git(p,&["config","credential.helper","cache"]);
        let actor=TempDir::new().unwrap();let wrapper=actor.path().join("trusted-fixture-git");let parked=actor.path().join("parked-original-config");
        let source=p.join(".git/config");
        // The wrapper delegates every actual native operation to the real
        // trusted Git. Only the generated actor performs an exact same-byte
        // replacement during the new inventory command; no helper is run.
        let script=format!("#!/bin/sh\nfor arg do\n if [ \"$arg\" = '--list-cmds=builtins,main' ]; then\n  /bin/mv -- {} {} || exit 79\n  /bin/cp -- {} {} || exit 79\n fi\ndone\nexec {} \"$@\"\n",quote(&source),quote(&parked),quote(&parked),quote(&source),quote(&executable()));
        std::fs::write(&wrapper,script).unwrap();std::fs::set_permissions(&wrapper,std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut c=Client::new();assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:wrapper.to_str().unwrap().into()})),Reply::Hello(_)));
        let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};let before=snapshot(p);let old_inode=std::fs::metadata(&source).unwrap().ino();
        let result=c.call(Action::ConnectionSecurity(ConnectionSecurityQuery{tree_id:repo.tree_id.clone(),kind:1,..Default::default()}));
        assert!(matches!(result,Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(parked.is_file());assert_eq!(std::fs::metadata(&parked).unwrap().ino(),old_inode);assert_ne!(std::fs::metadata(&source).unwrap().ino(),old_inode);
        assert_eq!(std::fs::read(&source).unwrap(),std::fs::read(&parked).unwrap());assert_unchanged(&before,p);c.close_cleanly();
    }
}

#[cfg(target_os="linux")]
#[test]
fn gd173_ftp_mirror_exact_selected_direct_scope_and_stale_identity_both_formats(){
    use gitdock_core::pb::{TransportSecurityQuery,FtpMirrorFlag as Flag};
    use std::os::unix::fs::MetadataExt;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let p=d.path();git(p,&["commit","--allow-empty","-qm","base"]);
        git(p,&["config","remote.alpha.url","ftp://alpha-person:alpha-secret@alpha.invalid/private-folder?token=private-token"]);
        git(p,&["config","remote.beta.url","ftp://beta-person:beta-secret@beta.invalid/beta-folder"]);
        git(p,&["config","remote.alpha.pushurl","ext::forbidden-helper forbidden-argument"]);
        git(p,&["config","remote.alpha.mirror","true"]);git(p,&["config","remote.beta.mirror","false"]);
        for value in ["+refs/heads/*:refs/remotes/alpha/*","^refs/heads/hidden-branch","refs/heads/topic:refs/remotes/alpha/topic","refs/heads/public","unrecognized-secret"]{
            git(p,&["config","--add","remote.alpha.fetch",value]);
        }
        for value in [":refs/heads/deleted","+refs/*:refs/*",":","refs/heads/main","HEAD:refs/heads/publish"]{
            git(p,&["config","--add","remote.alpha.push",value]);
        }
        git(p,&["config","remote.beta.fetch","refs/heads/main:refs/remotes/beta/main"]);
        git(p,&["config","credential.helper","!forbidden-credential-helper"]);
        assert_eq!(git(p,&["config","--get","remote.alpha.mirror"]),b"true\n");
        assert_eq!(git(p,&["config","--get","remote.beta.mirror"]),b"false\n");
        let before=snapshot(p);let mut c=Client::new();c.hello();
        let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let query=|name:&str,previous|TransportSecurityQuery{tree_id:repo.tree_id.clone(),remote_name:name.into(),kind:5,
            explicitly_observe_ftp_mirror:true,previous_ftp_observation_request_id:previous};
        let read=|c:&mut Client,q:TransportSecurityQuery|{
            let Reply::TransportSecurity(v)=c.call(Action::TransportSecurity(q.clone()))else{panic!("mirror observation")};
            assert_eq!((v.remote_name.as_str(),v.kind),(q.remote_name.as_str(),5));
            assert!(!v.write_allowed&&!v.session_verified&&!v.catalog_observed&&!v.component_listed);
            assert!(v.endpoints.iter().all(|e|e.redacted&&e.host=="[地址已隐藏]"));
            let bytes=v.encode_to_vec();
            for secret in ["alpha-person","alpha-secret","alpha.invalid","private-folder","private-token","beta-person","beta-secret","beta.invalid","beta-folder",
                "forbidden-helper","forbidden-argument","forbidden-credential-helper","hidden-branch","refs/heads","unrecognized-secret"]{
                assert!(!bytes.windows(secret.len()).any(|w|w==secret.as_bytes()),"mirror wire disclosed private value");
            }
            let m=v.ftp_mirror.expect("typed observation");assert!(m.observation_request_id!=0&&m.effective_unknown);m
        };
        let a=read(&mut c,query("alpha",0));assert_eq!(a.direct_mirror,Flag::Enabled as i32);assert_eq!(a.direct_mirror_count,1);assert!(a.unique_direct_ftp&&!a.indirect_unknown);
        let f=a.fetch.as_ref().unwrap();assert_eq!((f.total,f.explicit_mapping,f.wildcard_mapping,f.source_only,f.negative,f.other,f.force_prefixed),(5,1,1,1,1,1,1));
        let s=a.push.as_ref().unwrap();assert_eq!((s.total,s.wildcard_mapping,s.source_only,s.deletion,s.matching,s.other,s.force_prefixed),(5,1,1,1,1,1,1));
        let a2=read(&mut c,query("alpha",a.observation_request_id));assert_eq!(a2.fetch,a.fetch);assert_ne!(a2.observation_request_id,a.observation_request_id);
        assert!(matches!(c.call(Action::TransportSecurity(query("beta",a2.observation_request_id))),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let b=read(&mut c,query("beta",0));assert_eq!(b.direct_mirror,Flag::Disabled as i32);assert_eq!(b.fetch.as_ref().unwrap().explicit_mapping,1);
        assert_eq!(b.push.as_ref().unwrap().total,0);assert_unchanged(&before,p);
        // The exact previous seal is invalid even if a newly installed
        // config inode contains byte-identical parsed/direct data.
        let path=p.join(".git/config");let bytes=std::fs::read(&path).unwrap();let inode=std::fs::metadata(&path).unwrap().ino();
        let replacement=p.join(".git/config.fixture-replacement");std::fs::write(&replacement,&bytes).unwrap();std::fs::rename(&replacement,&path).unwrap();
        assert_ne!(std::fs::metadata(&path).unwrap().ino(),inode);assert_eq!(std::fs::read(&path).unwrap(),bytes);let replaced=snapshot(p);
        for _ in 0..2{assert!(matches!(c.call(Action::TransportSecurity(query("beta",b.observation_request_id))),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));}
        assert_unchanged(&replaced,p);
        let new=read(&mut c,query("beta",0));assert_eq!(new.direct_mirror,Flag::Disabled as i32);
        assert!(matches!(c.call(Action::Cancel(gitdock_core::pb::Cancel{target_request_id:new.observation_request_id})),Reply::Cancel(v) if v.accepted&&v.target_request_id==new.observation_request_id));
        assert!(matches!(c.call(Action::TransportSecurity(query("beta",new.observation_request_id))),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        git(p,&["config","--add","remote.alpha.mirror","true"]);let duplicate=snapshot(p);
        let unknown=read(&mut c,query("alpha",0));assert_eq!((unknown.direct_mirror,unknown.direct_mirror_count),(Flag::Unknown as i32,2));assert_unchanged(&duplicate,p);
        git(p,&["config","--replace-all","remote.alpha.mirror","yes"]);let noncanonical=snapshot(p);
        let unknown=read(&mut c,query("alpha",0));assert_eq!((unknown.direct_mirror,unknown.direct_mirror_count),(Flag::Unknown as i32,1));assert_unchanged(&noncanonical,p);
        git(p,&["config","--unset-all","remote.alpha.mirror"]);assert_eq!(read(&mut c,query("alpha",0)).direct_mirror,Flag::Absent as i32);
        git(p,&["config","include.path","never-read-include.fixture"]);let included=snapshot(p);
        let unknown=read(&mut c,query("beta",0));assert!(unknown.indirect_unknown);assert_eq!(unknown.direct_mirror,Flag::Unknown as i32);assert_unchanged(&included,p);
        git(p,&["config","--unset-all","include.path"]);git(p,&["config","url.ftp://rewritten-secret.invalid/.insteadOf","ftp://beta.invalid/"]);
        let rewritten=snapshot(p);let unknown=read(&mut c,query("beta",0));assert!(unknown.indirect_unknown);assert_eq!(unknown.direct_mirror,Flag::Unknown as i32);assert_unchanged(&rewritten,p);
        c.close_cleanly();
    }
}
