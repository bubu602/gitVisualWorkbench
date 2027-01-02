use super::*;
use gitdock_core::pb::AdvancedLogQuery;
fn query(repo:&str,session:u64,args:&[&str])->Action{
    Action::AdvancedLog(AdvancedLogQuery{tree_id:repo.into(),session_id:session,arguments:args.iter().map(|x|x.as_bytes().to_vec()).collect()})
}
#[test]
fn fixed_native_log_exact_path_order_repetition_and_session_identity_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let root=d.path();std::fs::create_dir(root.join("docs")).unwrap();
        for (data,title) in [(b"one".as_slice(),"path first"),(b"two".as_slice(),"path second"),(b"three".as_slice(),"path third")]{
            std::fs::write(root.join("docs/export plan.md"),data).unwrap();git(root,&["add","--","docs/export plan.md"]);git(root,&["commit","-qm",title]);
        }
        let selected=oid(root);git(root,&["tag","pin"]);
        std::fs::write(root.join("unrelated"),b"other").unwrap();git(root,&["add","unrelated"]);git(root,&["commit","-qm","unrelated title"]);
        std::fs::write(root.join("docs/export plan.md"),b"four").unwrap();git(root,&["add","--","docs/export plan.md"]);git(root,&["commit","-qm","token=DO_NOT_SHOW"]);
        std::fs::write(root.join("docs/export plan.md"),b"live bytes untouched").unwrap();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(root,true)else{panic!("open")};let before=snapshot(root);
        let args=["log","--oneline","--max-count=1","--max-count","3","refs/tags/pin","--","docs/export plan.md"];
        let Reply::AdvancedLog(v)=c.call(query(&repo.tree_id,73,&args))else{panic!("native log")};
        assert!(v.has_exit_code);assert_eq!(v.exit_code,0);assert_eq!(v.status,"exited_ok");assert_eq!(v.session_id,73);assert_eq!(v.argument_count,8);assert_eq!(v.resolved_oid,selected);assert_eq!(v.stdout_lines,3);
        let expected=git(root,&["--literal-pathspecs","log","--no-color","--no-decorate","--no-notes","--no-show-signature","--no-patch","--oneline","--max-count=1","--max-count","3",&selected,"--","docs/export plan.md"]);
        assert_eq!(v.stdout_display,String::from_utf8(expected).unwrap());assert!(!v.output_redacted);assert!(v.stderr_display.is_empty());
        let Reply::AdvancedLog(second)=c.call(query(&repo.tree_id,74,&["log","--oneline","--max-count=1","--","docs/export plan.md"]))else{panic!("redacted log")};
        assert_eq!(second.exit_code,0);assert_eq!(second.session_id,74);assert_eq!(second.stdout_lines,1);assert!(second.output_redacted);assert!(!second.stdout_display.contains("DO_NOT_SHOW"));assert!(!second.stdout_display.contains("path third"));
        let Reply::AdvancedLog(empty)=c.call(query(&repo.tree_id,75,&["log","--max-count=3","--oneline","--","missing path"]))else{panic!("empty native output")};
        assert_eq!(empty.exit_code,0);assert!(empty.stdout_display.is_empty());assert_eq!(empty.stdout_lines,0);
        for bad in [
            vec!["log","--oneline","--max-count=3","--pretty=format:%B"],
            vec!["log","--oneline","--max-count=3","-c","core.pager=malicious"],
            vec!["log","--oneline","--max-count=3","HEAD..main"],
            vec!["log","--oneline","--max-count=0"],
            vec!["log","--oneline","--max-count=101"],
            vec!["log","--oneline","--max-count","000000000000000000000001"],
            vec!["log","--oneline","--max-count=3","--","../outside"],
            vec!["log","--oneline","--max-count=3","--",""],
            vec!["log","--oneline","--max-count=3","HEAD","main"],
            vec!["status","--oneline","--max-count=3"],
        ]{assert!(matches!(c.call(query(&repo.tree_id,76,&bad)),Reply::Failure(_)),"allowed bad parameters {bad:?}");}
        assert!(matches!(c.call(query(&repo.tree_id,0,&args)),Reply::Failure(_)));
        assert!(matches!(c.call(query("wrong tree",77,&args)),Reply::Failure(_)));
        assert_eq!(before,snapshot(root));
    }
}

#[cfg(unix)]
#[test]
fn actual_nonzero_native_child_exit_and_stderr_classification_without_fabrication(){
    use std::os::unix::fs::PermissionsExt;
    let d=workspace_fixture("sha256");let root=d.path();std::fs::write(root.join("f"),b"one").unwrap();git(root,&["add","f"]);git(root,&["commit","-qm","base"]);
    let control=TempDir::new().unwrap();let marker=control.path().join("actually-executed");let script=control.path().join("git-fixture");
    std::fs::write(&script,format!(r#"#!/bin/sh
for arg in "$@"; do
  if [ "$arg" = "log" ]; then
    : > '{}'
    printf 'fatal: token=DO_NOT_EXPOSE\n' >&2
    exit 42
  fi
done
exec "$DOCK_TEST_REAL_GIT" "$@"
"#,marker.display())).unwrap();std::fs::set_permissions(&script,std::fs::Permissions::from_mode(0o700)).unwrap();
    let cache=TempDir::new().unwrap();let mut c=Client::in_temp(cache.path());assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:script.to_str().unwrap().into()})),Reply::Hello(_)));
    let Reply::Repository(repo)=c.open(root,true)else{panic!("open")};let before=snapshot(root);
    assert!(matches!(c.call(query(&repo.tree_id,100,&["log","--oneline","--max-count=3","--exec=bad"])),Reply::Failure(_)));assert!(!marker.exists());
    let Reply::AdvancedLog(v)=c.call(query(&repo.tree_id,101,&["log","--oneline","--max-count=3","--","f"]))else{panic!("native nonzero")};
    assert!(marker.exists());assert_eq!(v.session_id,101);assert!(v.has_exit_code);assert_eq!(v.exit_code,42);assert_eq!(v.status,"exited_nonzero");
    assert!(v.stderr_display.starts_with("fatal:")&&v.output_redacted);assert!(!v.stderr_display.contains("DO_NOT_EXPOSE"));assert_eq!(v.stderr_lines,1);assert_eq!(before,snapshot(root));
}

#[cfg(unix)]
#[test]
fn actual_running_query_cancel_and_independent_session_reply(){
    use std::os::unix::fs::PermissionsExt;
    let d=workspace_fixture("sha1");let root=d.path();std::fs::write(root.join("f"),b"one").unwrap();git(root,&["add","f"]);git(root,&["commit","-qm","base"]);
    let control=TempDir::new().unwrap();let marker=control.path().join("running");let released=control.path().join("release");let script=control.path().join("git-fixture");
    std::fs::write(&script,format!(r#"#!/bin/sh
for arg in "$@"; do
  if [ "$arg" = "log" ] && [ ! -f '{}' ]; then
    : > '{}'
    sleep 4
    break
  fi
done
exec "$DOCK_TEST_REAL_GIT" "$@"
"#,released.display(),marker.display())).unwrap();std::fs::set_permissions(&script,std::fs::Permissions::from_mode(0o700)).unwrap();
    let cache=TempDir::new().unwrap();let mut c=Client::in_temp(cache.path());assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:script.to_str().unwrap().into()})),Reply::Hello(_)));
    let Reply::Repository(repo)=c.open(root,true)else{panic!("open")};let before=snapshot(root);
    let first=c.send(query(&repo.tree_id,201,&["log","--oneline","--max-count=3","--","f"]));
    let start=std::time::Instant::now();while !marker.exists(){assert!(start.elapsed()<std::time::Duration::from_secs(5));std::thread::sleep(std::time::Duration::from_millis(10));}
    let second=c.send(query(&repo.tree_id,202,&["log","--oneline","--max-count=3","--","f"]));let busy=c.receive();assert_eq!(busy.request_id,second);assert!(matches!(busy.result,Some(Reply::Failure(f))if f.code==ErrorCode::Busy as i32));
    let cancel=c.send(Action::Cancel(gitdock_core::pb::Cancel{target_request_id:first}));let accepted=c.receive();assert_eq!(accepted.request_id,cancel);assert!(matches!(accepted.result,Some(Reply::Cancel(v))if v.accepted));
    let canceled=c.receive();assert_eq!(canceled.request_id,first);assert!(matches!(canceled.result,Some(Reply::Failure(f))if f.code==ErrorCode::Canceled as i32));
    std::fs::write(released,b"go").unwrap();
    let Reply::AdvancedLog(v)=c.call(query(&repo.tree_id,203,&["log","--oneline","--max-count=3","--","f"]))else{panic!("new session")};
    assert_eq!(v.session_id,203);assert_eq!(v.exit_code,0);assert!(v.stdout_display.contains("base"));assert_eq!(before,snapshot(root));
}

// FLOW-12 partial composite: actual native fixed-log sessions on one selected
// repository, separately observed output and re-opened staged status. The
// typed native core never offers an interactive terminal or arbitrary shell.
#[test]
fn flow12_fixed_sessions_spaced_path_refusal_and_refreshed_staged_scope_both_formats(){
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::create_dir(dir.join("docs")).unwrap();
        for (value,subject) in [(b"one".as_slice(),"flow12 one"),(b"two".as_slice(),"flow12 two"),(b"three".as_slice(),"flow12 three"),(b"four".as_slice(),"token=FLOW12_PRIVATE_CANARY")]{
            std::fs::write(dir.join("docs/export plan.md"),value).unwrap();git(dir,&["add","--","docs/export plan.md"]);git(dir,&["commit","-qm",subject]);
        }
        let path_tip=oid(dir);
        std::fs::write(dir.join("unrelated.txt"),b"unrelated").unwrap();git(dir,&["add","unrelated.txt"]);git(dir,&["commit","-qm","unrelated FLOW12 commit"]);
        let head=oid(dir);assert_ne!(head,path_tip);
        std::fs::write(dir.join("staged.txt"),b"staged FLOW12 fixture").unwrap();git(dir,&["add","staged.txt"]);
        let staged_oid=String::from_utf8(git(dir,&["rev-parse",":staged.txt"])).unwrap().trim().to_owned();
        std::fs::write(dir.join("docs/export plan.md"),b"unsaved live bytes").unwrap();
        let original=snapshot(dir);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("source open")};
        let path_args=["log","--oneline","--max-count=3","--","docs/export plan.md"];
        let Reply::AdvancedLog(first)=c.call(query(&repo.tree_id,1201,&path_args))else{panic!("actual selected path log")};
        assert_eq!((first.session_id,first.argument_count,first.stdout_lines),(1201,5,3));assert!(first.has_exit_code&&first.exit_code==0&&first.output_redacted&&first.stderr_display.is_empty());assert_eq!(first.resolved_oid,head);
        // Independent real native invocation receives precisely one path arg.
        let native=String::from_utf8(git(dir,&["--literal-pathspecs","log","--no-color","--no-decorate","--no-notes","--no-show-signature","--no-patch","--oneline","--max-count=3",&head,"--","docs/export plan.md"])).unwrap();
        let actual=native.lines().collect::<Vec<_>>();let shown=first.stdout_display.lines().collect::<Vec<_>>();assert_eq!(actual.len(),3);assert_eq!(shown.len(),3);
        assert!(actual[0].contains("FLOW12_PRIVATE_CANARY"));assert!(shown[0].starts_with(actual[0].split_once(' ').unwrap().0)&&shown[0].contains("[敏感内容已隐藏]"));assert_eq!(&shown[1..],&actual[1..]);
        assert!(!first.stdout_display.contains("FLOW12_PRIVATE_CANARY")&&!first.stdout_display.contains("unrelated FLOW12")&&!first.stdout_display.contains("flow12 one"));
        let saved=first.encode_to_vec();assert_unchanged(&original,dir);
        let Reply::AdvancedLog(second)=c.call(query(&repo.tree_id,1202,&["log","--oneline","--max-count=3","--","missing path"]))else{panic!("independent empty native session")};
        assert!(second.session_id==1202&&second.has_exit_code&&second.exit_code==0&&second.stdout_lines==0&&second.stdout_display.is_empty());assert_eq!(second.resolved_oid,head);assert_eq!(first.encode_to_vec(),saved);
        let bad=["log","--oneline","--max-count=3","--pretty=format:%B","--","docs/export plan.md"];
        assert!(matches!(c.call(query(&repo.tree_id,1203,&bad)),Reply::Failure(f) if f.code==ErrorCode::Unsupported as i32&&f.message.contains("不会执行或转交 Shell")&&!f.message.contains("FLOW12_PRIVATE_CANARY")));
        assert_unchanged(&original,dir);
        // Native context switch invalidates the old tree's request. No output
        // from an unrelated repository can be assigned to the prior session.
        let other=workspace_fixture(fmt);git(other.path(),&["commit","--allow-empty","-qm","other repository"]);let other_before=snapshot(other.path());
        let Reply::Repository(other_repo)=c.open(other.path(),true)else{panic!("other open")};assert_ne!(other_repo.tree_id,repo.tree_id);
        assert!(matches!(c.call(query(&repo.tree_id,1204,&path_args)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_unchanged(&other_before,other.path());assert_unchanged(&original,dir);
        let Reply::Repository(refreshed)=c.open(dir,true)else{panic!("source reopen")};assert_eq!(refreshed.tree_id,repo.tree_id);assert_eq!(refreshed.head_oid,head);
        let Reply::Staged(staged)=c.call(Action::Staged(StagedQuery{tree_id:refreshed.tree_id.clone()}))else{panic!("fresh staged status")};
        assert_eq!(staged.tree_id,refreshed.tree_id);assert!(!staged.snapshot_id.is_empty());assert_eq!(staged.files.len(),1);
        assert_eq!(staged.files[0].path_key,b"staged.txt");assert_eq!(staged.files[0].new_oid,staged_oid);assert_eq!(first.encode_to_vec(),saved);
        assert_unchanged(&original,dir);assert_unchanged(&other_before,other.path());c.close_cleanly();
    }
}

// GD235-B bounded external-actor refresh, not a terminal command or writer.
#[test]
fn terminal_return_actual_external_head_index_drift_and_old_scope_refusal_both_formats(){
    use gitdock_core::pb::{Open,TerminalReturnOpenScope,StagedPreviewQuery,StagedQuery};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let root=d.path();
        std::fs::write(root.join("focus.txt"),b"head\nkeep\n").unwrap();git(root,&["add","focus.txt"]);git(root,&["commit","-qm","terminal base"]);
        std::fs::write(root.join("focus.txt"),b"old index\nkeep\n").unwrap();git(root,&["add","focus.txt"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(root,true)else{panic!("actual open")};
        let original=snapshot(root);let args=["log","--oneline","--max-count=1","--","focus.txt"];
        let Reply::AdvancedLog(session)=c.call(query(&repo.tree_id,2351,&args))else{panic!("actual readonly terminal")};
        assert!(session.has_exit_code&&session.exit_code==0&&session.session_id==2351&&session.resolved_oid==repo.head_oid);
        let retained=session.encode_to_vec();let Reply::Staged(old)=c.call(Action::Staged(StagedQuery{tree_id:repo.tree_id.clone()}))else{panic!("old index")};
        let old_preview=StagedPreviewQuery{tree_id:repo.tree_id.clone(),staged_snapshot_id:old.snapshot_id.clone(),path_key:b"focus.txt".to_vec(),offset:0,limit:200,snapshot_id:String::new()};
        assert!(matches!(c.call(Action::StagedPreview(old_preview.clone())),Reply::StagedPreview(_)));assert_unchanged(&original,root);
        // Explicit independent fixture actor changes actual HEAD and index.
        git(root,&["commit","-qm","external fixture commit"]);let new_head=oid(root);assert_ne!(new_head,repo.head_oid);
        std::fs::write(root.join("focus.txt"),b"fresh external index\nkeep\n").unwrap();git(root,&["add","focus.txt"]);
        let new_index=String::from_utf8(git(root,&["rev-parse",":focus.txt"])).unwrap().trim().to_owned();let actor=snapshot(root);
        let refresh=|tree:&str|Action::Open(Open{directory:repo.root.clone(),trusted:true,terminal_return:Some(TerminalReturnOpenScope{tree_id:tree.into(),session_id:2351})});
        let Reply::Repository(fresh)=c.call(refresh(&repo.tree_id))else{panic!("physical same-scope refresh")};
        assert_eq!((&fresh.repo_id,&fresh.tree_id,&fresh.root,&fresh.git_dir,&fresh.common_dir,&fresh.object_format),(&repo.repo_id,&repo.tree_id,&repo.root,&repo.git_dir,&repo.common_dir,&repo.object_format));
        assert_eq!(fresh.head_oid,new_head);assert_unchanged(&actor,root);
        assert!(matches!(c.call(Action::StagedPreview(old_preview)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        let Reply::Staged(current)=c.call(Action::Staged(StagedQuery{tree_id:fresh.tree_id.clone()}))else{panic!("fresh explicit index")};
        assert_eq!(current.head_oid,new_head);assert_ne!(current.snapshot_id,old.snapshot_id);assert_eq!(current.files.len(),1);assert_eq!(current.files[0].new_oid,new_index);
        assert_eq!(session.encode_to_vec(),retained);assert_unchanged(&actor,root);
        // Even the old actual session ID is no longer a refresh selection
        // after the fresh physical context was installed.
        assert!(matches!(c.call(refresh(&repo.tree_id)),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(Action::Staged(StagedQuery{tree_id:repo.tree_id.clone()})),Reply::Failure(_)));
        assert!(matches!(c.open(root,true),Reply::Repository(_)));
        let Reply::AdvancedLog(second)=c.call(query(&repo.tree_id,2351,&args))else{panic!("fresh real session")};assert_eq!(second.resolved_oid,new_head);
        // A mismatched explicit refresh cannot leave the previous controller
        // context or its preview available after the refusal.
        assert!(matches!(c.call(refresh("unrelated tree")),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert!(matches!(c.call(Action::Staged(StagedQuery{tree_id:repo.tree_id.clone()})),Reply::Failure(_)));
        let Reply::Repository(reopened)=c.open(root,true)else{panic!("separately authorized regular open")};assert_eq!(reopened.head_oid,new_head);
        assert_unchanged(&actor,root);c.close_cleanly();
    }
}

#[cfg(target_os="linux")]
#[test]
fn terminal_return_refuses_same_path_replaced_physical_repository_both_formats(){
    use gitdock_core::pb::{Open,TerminalReturnOpenScope,StagedQuery};
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let root=d.path();git(root,&["commit","--allow-empty","-qm","original"]);
        let replacement=workspace_fixture(fmt);git(replacement.path(),&["commit","--allow-empty","-qm","replacement"]);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(root,true)else{panic!("open original")};
        let Reply::AdvancedLog(session)=c.call(query(&repo.tree_id,2352,&["log","--oneline","--max-count=1"]))else{panic!("actual original session")};
        assert!(session.has_exit_code&&session.exit_code==0&&session.session_id==2352);
        let original=snapshot(root);let other=snapshot(replacement.path());
        let parked=TempDir::new().unwrap();let old=parked.path().join("original");
        std::fs::rename(root,&old).unwrap();std::fs::rename(replacement.path(),root).unwrap();
        let actual=c.call(Action::Open(Open{directory:repo.root.clone(),trusted:true,terminal_return:Some(TerminalReturnOpenScope{tree_id:repo.tree_id.clone(),session_id:2352})}));
        let empty=c.call(Action::Staged(StagedQuery{tree_id:repo.tree_id}));
        assert_unchanged(&original,&old);assert_unchanged(&other,root);
        std::fs::rename(root,replacement.path()).unwrap();std::fs::rename(&old,root).unwrap();
        assert!(matches!(actual,Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));assert!(matches!(empty,Reply::Failure(_)));c.close_cleanly();
    }
}
