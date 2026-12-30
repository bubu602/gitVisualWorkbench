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
