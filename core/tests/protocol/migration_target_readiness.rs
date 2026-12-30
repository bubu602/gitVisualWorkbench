#![cfg(target_os = "linux")]
use super::*;
use gitdock_core::pb::{MigrationBridgeKind as B,MigrationSourceKind as S,MigrationPathState as P,
    MigrationDependencyState as D,MigrationTargetReviewQuery,MigrationTargetReview};
use std::os::unix::fs::PermissionsExt;

fn scoped_client(path:&Path)->Client{
    // PATH holds only fixture metadata candidates. The actual native Git is
    // passed by the normal trusted Hello, never replaced by these files.
    let child=Command::new(env!("CARGO_BIN_EXE_gitdock-core")).env("PATH",path)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    Client{child,id:0}
}
fn result(c:&mut Client,q:&MigrationTargetReviewQuery)->MigrationTargetReview{
    let response=c.call(Action::MigrationTargetReview(q.clone()));
    let Reply::MigrationTargetReview(r)=response else{panic!("selected real migration observation: {response:?}")};
    assert_eq!(r.selection.as_ref(),Some(q));
    assert_eq!(r.observation_id.len(),64);
    assert!(!r.execution_allowed&&!r.remote_access_checked&&!r.target_write_permission_verified);
    r
}
#[test]
fn selected_migration_local_readiness_binding_both_formats(){
    for fmt in ["sha1","sha256"]{
        let repo=workspace_fixture(fmt);let root=repo.path();
        std::fs::write(root.join("f"),b"source Git fixture").unwrap();git(root,&["add","f"]);git(root,&["commit","-qm","base"]);
        let before=snapshot(root);
        let external=TempDir::new().unwrap();let base=external.path().canonicalize().unwrap();
        let local=base.join("svn source");let target=base.join("empty target");let deps=base.join("dependencies");
        for p in [&local,&target,&deps]{std::fs::create_dir(p).unwrap();}
        std::fs::write(local.join("local fixture marker"),b"do not read or modify").unwrap();
        // A fixed PATH dependency file is only metadata. It would create a
        // marker if incorrectly executed; no 'svn', 'p4' or helper launch is permitted.
        let marker=base.join("unexpected-execution");
        for name in ["svn","p4"]{
            let file=deps.join(name);
            std::fs::write(&file,format!("#!/bin/sh\nprintf bad > '{}'\nexit 91\n",marker.display())).unwrap();
            std::fs::set_permissions(file,std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let mut c=scoped_client(&deps);c.hello();
        let Reply::Repository(open)=c.open(root,true)else{panic!("open")};
        let q=MigrationTargetReviewQuery{tree_id:open.tree_id.clone(),kind:B::Svn as i32,mode:1,
            source:S::Local as i32,local_source_directory:local.to_str().unwrap().into(),
            target_directory:target.to_str().unwrap().into(),explicitly_selected:true,
            input_id:"1".repeat(32),expected_observation_id:String::new()};
        let initial_local=snapshot(&local);let initial_deps=snapshot(&deps);
        let r=result(&mut c,&q);
        assert_eq!(r.source_state,P::DirectoryObserved as i32);
        assert_eq!(r.target_state,P::Empty as i32);
        assert!(r.command_inventory_observed);
        let command_list=String::from_utf8(git(root,&["--list-cmds=builtins,main"])).unwrap();
        assert_eq!(r.command_present,command_list.split_ascii_whitespace().any(|x|x=="svn"));
        assert_eq!(r.dependency,"svn");assert_eq!(r.dependency_state,D::ExecutableFileObserved as i32);
        assert!(std::fs::read_dir(&target).unwrap().next().is_none());assert!(!marker.exists());
        assert_eq!(snapshot(&local),initial_local);assert_eq!(snapshot(&deps),initial_deps);assert_unchanged(&before,root);
        let old=r.observation_id;
        let recheck=MigrationTargetReviewQuery{expected_observation_id:old.clone(),..q.clone()};
        assert_eq!(result(&mut c,&recheck).observation_id,old);
        // Exact old observation cannot be reused for changed revision mode,
        // input version or selected path, even while target remains empty.
        for changed in [
            MigrationTargetReviewQuery{mode:2,..recheck.clone()},
            MigrationTargetReviewQuery{input_id:"2".repeat(32),..recheck.clone()},
            MigrationTargetReviewQuery{local_source_directory:base.join("absent source").to_str().unwrap().into(),..recheck.clone()},
        ]{assert!(matches!(c.call(Action::MigrationTargetReview(changed)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));}
        assert!(matches!(c.call(Action::MigrationTargetReview(MigrationTargetReviewQuery{explicitly_selected:false,..q.clone()})),Reply::Failure(_)));
        std::fs::write(target.join(".hidden foreign"),b"no overwrite").unwrap();
        assert!(matches!(c.call(Action::MigrationTargetReview(recheck)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let occupied=result(&mut c,&q);assert_eq!(occupied.target_state,P::Nonempty as i32);
        assert_eq!(std::fs::read(target.join(".hidden foreign")).unwrap(),b"no overwrite");
        let missing=base.join("missing target");
        let r=result(&mut c,&MigrationTargetReviewQuery{target_directory:missing.to_str().unwrap().into(),..q.clone()});
        assert_eq!(r.target_state,P::Missing as i32);assert!(!missing.exists());
        let file=base.join("not-directory");std::fs::write(&file,b"foreign file").unwrap();
        let alias=base.join("alias");std::os::unix::fs::symlink(&target,&alias).unwrap();
        for p in [&file,&alias]{
            let r=result(&mut c,&MigrationTargetReviewQuery{target_directory:p.to_str().unwrap().into(),..q.clone()});
            assert_eq!(r.target_state,P::Unsafe as i32);assert!(!r.command_inventory_observed);
        }
        let ancestor=base.join("alias ancestor");std::os::unix::fs::symlink(&base,&ancestor).unwrap();
        let r=result(&mut c,&MigrationTargetReviewQuery{target_directory:ancestor.join("empty target").to_str().unwrap().into(),..q.clone()});
        assert_eq!(r.target_state,P::Unsafe as i32);
        let r=result(&mut c,&MigrationTargetReviewQuery{target_directory:local.to_str().unwrap().into(),..q.clone()});
        assert_eq!(r.target_state,P::Overlap as i32);
        let r=result(&mut c,&MigrationTargetReviewQuery{target_directory:root.to_str().unwrap().into(),..q.clone()});
        assert_eq!(r.target_state,P::Overlap as i32);assert!(!r.command_inventory_observed);
        assert!(matches!(c.call(Action::MigrationTargetReview(MigrationTargetReviewQuery{target_directory:format!("{}/../{}",base.display(),"empty target"),..q.clone()})),Reply::Failure(_)));
        let inaccessible=base.join("unreadable");std::fs::create_dir(&inaccessible).unwrap();
        std::fs::set_permissions(&inaccessible,std::fs::Permissions::from_mode(0o000)).unwrap();
        let native_unreadable=std::fs::read_dir(&inaccessible).is_err();
        let observed=result(&mut c,&MigrationTargetReviewQuery{target_directory:inaccessible.to_str().unwrap().into(),..q.clone()});
        if native_unreadable{assert_eq!(observed.target_state,P::Inaccessible as i32);}
        else{assert_eq!(observed.target_state,P::Empty as i32);} // privileged disposable runner can genuinely enumerate
        std::fs::set_permissions(&inaccessible,std::fs::Permissions::from_mode(0o700)).unwrap();
        let absent_source=base.join("absent local source");
        let r=result(&mut c,&MigrationTargetReviewQuery{local_source_directory:absent_source.to_str().unwrap().into(),..q.clone()});
        assert_eq!(r.source_state,P::Missing as i32);assert!(!absent_source.exists());
        // P4 depot is an opaque external source class: no connection,
        // revision enumeration or remote string reaches the core.
        let p4=MigrationTargetReviewQuery{kind:B::P4 as i32,source:S::Depot as i32,mode:2,local_source_directory:String::new(),input_id:"3".repeat(32),..q.clone()};
        let r=result(&mut c,&p4);
        assert_eq!(r.source_state,P::RemoteNotChecked as i32);
        assert_eq!(r.target_state,P::Nonempty as i32);
        assert_eq!(r.command_present,command_list.split_ascii_whitespace().any(|x|x=="p4"));
        assert_eq!(r.dependency_state,D::ExecutableFileObserved as i32);
        assert!(!marker.exists());assert_eq!(snapshot(&local),initial_local);assert_eq!(snapshot(&deps),initial_deps);
        assert_unchanged(&before,root);c.close_cleanly();
        // Actual PATH without candidates, distinct legitimate missing dependency.
        let no_deps=base.join("no-dependencies");std::fs::create_dir(&no_deps).unwrap();
        let mut c=scoped_client(&no_deps);c.hello();
        let Reply::Repository(open)=c.open(root,true)else{panic!("open without optional dependency")};
        let r=result(&mut c,&MigrationTargetReviewQuery{tree_id:open.tree_id,..p4});
        assert_eq!(r.dependency_state,D::NotFound as i32);
        assert_eq!(r.source_state,P::RemoteNotChecked as i32);
        assert!(!marker.exists());assert_unchanged(&before,root);c.close_cleanly();
    }
}
