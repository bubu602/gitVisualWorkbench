#![cfg(target_os="linux")]
use super::*;
use gitdock_core::pb::{RawWorktreePrepareQuery,RawWorktreeReadQuery,WorktreePreviewQuery,WorktreeStatusQuery,TrackedQuery,WorktreeDisposition,PreviewLineKind};
fn selected(staged:&gitdock_core::pb::StagedList,path:&str)->RawWorktreePrepareQuery{
    RawWorktreePrepareQuery{tree_id:staged.tree_id.clone(),staged_snapshot_id:staged.snapshot_id.clone(),path_key:path.as_bytes().to_vec()}
}
fn prepare(c:&mut Client,q:&RawWorktreePrepareQuery)->u64{
    let Reply::RawWorktreePlan(p)=c.call(Action::RawWorktreePrepare(q.clone()))else{panic!("prepare ordinary raw")};
    assert_eq!(p.selection.as_ref(),Some(q));assert!(p.raw_only);assert_eq!(p.max_rows,200);assert_eq!(p.plan_id,c.id);p.plan_id
}
fn read(q:&RawWorktreePrepareQuery,id:u64,confirm:bool)->Action{
    Action::RawWorktreeRead(RawWorktreeReadQuery{selection:Some(q.clone()),plan_id:id,confirm_raw_read:confirm})
}
#[test]
fn ordinary_selected_raw_proof_both_formats_without_weakening_attested_gates(){
    for fmt in ["sha1","sha256"]{
        let source=workspace_fixture(fmt);let dir=source.path();
        let key="docs export plan.txt";
        for path in [key,"other","many"]{std::fs::write(dir.join(path),b"base\n").unwrap();}
        git(dir,&["add","."]);git(dir,&["commit","-qm","base"]);
        std::fs::write(dir.join(key),b"index version\n").unwrap();git(dir,&["add","--",key]);
        std::fs::write(dir.join(key),b"live version\ntoken=DO_NOT_EXPOSE\n").unwrap();
        std::fs::write(dir.join("many"),(0..250).map(|i|format!("line {i}\n")).collect::<String>()).unwrap();
        std::fs::write(dir.join("untracked"),b"outside selected scope").unwrap();
        let before=snapshot(dir);let cache=TempDir::new().unwrap();let (mut c,staged)=open_workspace(dir,cache.path());
        let Reply::Tracked(list)=c.call(Action::Tracked(TrackedQuery{tree_id:staged.tree_id.clone(),staged_snapshot_id:staged.snapshot_id.clone(),..Default::default()}))else{panic!("tracked")};
        assert!(!list.preview_available&&!list.untracked_available);assert_eq!(list.status_limit,0);assert!(list.raw_selected_available);
        let q=selected(&staged,key);let old=WorktreePreviewQuery{tree_id:q.tree_id.clone(),staged_snapshot_id:q.staged_snapshot_id.clone(),path_key:q.path_key.clone(),inventory_request_id:c.id,selection_id:1,limit:200,offset:0};
        assert!(matches!(c.call(Action::WorktreePreview(old.clone())),Reply::Failure(f)if f.code==ErrorCode::Unsupported as i32));
        assert!(matches!(c.call(Action::WorktreeStatus(WorktreeStatusQuery{tree_id:q.tree_id.clone(),staged_snapshot_id:q.staged_snapshot_id.clone(),inventory_request_id:old.inventory_request_id,selection_id:2,path_keys:vec![q.path_key.clone()]})),Reply::Failure(f)if f.code==ErrorCode::Unsupported as i32));
        assert!(matches!(c.call(read(&q,1,true)),Reply::Failure(_)));
        assert!(matches!(c.call(Action::RawWorktreePrepare(selected(&staged,"untracked"))),Reply::Failure(_)));
        let id=prepare(&mut c,&q);
        assert!(matches!(c.call(read(&q,id,false)),Reply::Failure(f)if f.code==ErrorCode::TrustRequired as i32));
        assert!(matches!(c.call(read(&q,id,true)),Reply::Failure(f)if f.code==ErrorCode::StaleContext as i32));
        let id=prepare(&mut c,&q);let other=selected(&staged,"other");
        assert!(matches!(c.call(read(&other,id,true)),Reply::Failure(_)));assert!(matches!(c.call(read(&q,id,true)),Reply::Failure(_)));
        let id=prepare(&mut c,&q);
        let Reply::RawWorktreeRead(v)=c.call(read(&q,id,true))else{panic!("raw selected read")};
        assert!(v.raw_only&&!v.truncated);assert_eq!(v.disposition(),WorktreeDisposition::WorktreeText);
        assert_eq!(v.selection.as_ref(),Some(&q));assert_eq!(v.plan_id,id);
        assert!(v.lines.iter().any(|r|!r.added&&r.display_text=="index version"));
        assert!(v.lines.iter().any(|r|r.added&&r.display_text=="live version"));
        assert!(v.lines.iter().any(|r|r.added&&r.kind()==PreviewLineKind::PreviewMasked&&r.display_text.is_empty()));
        assert!(!format!("{v:?}").contains("DO_NOT_EXPOSE"));assert!(!format!("{v:?}").contains("outside selected"));
        assert!(matches!(c.call(read(&q,id,true)),Reply::Failure(_)));
        let id=prepare(&mut c,&other);let Reply::RawWorktreeRead(v)=c.call(read(&other,id,true))else{panic!("equal read")};
        assert_eq!(v.disposition(),WorktreeDisposition::WorktreeEqualBytes);assert!(v.lines.is_empty());
        let many=selected(&staged,"many");let id=prepare(&mut c,&many);let Reply::RawWorktreeRead(v)=c.call(read(&many,id,true))else{panic!("truncated raw")};
        assert!(v.truncated&&v.total_rows>200&&v.lines.len()==200);
        // An unrelated actual query retires a prepared raw plan.
        let id=prepare(&mut c,&q);assert!(matches!(c.call(Action::Staged(StagedQuery{tree_id:q.tree_id.clone()})),Reply::Staged(_)));
        assert!(matches!(c.call(read(&q,id,true)),Reply::Failure(_)));
        // Attested interface is still denied even after explicit raw consent.
        assert!(matches!(c.call(Action::WorktreePreview(old)),Reply::Failure(f)if f.code==ErrorCode::Unsupported as i32));
        assert_eq!(before,snapshot(dir));c.close_cleanly();assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(),0);
    }
}
#[test]
fn raw_selected_refuses_unsafe_live_targets_transformations_and_changed_plan(){
    use std::os::unix::fs::symlink;
    for fmt in ["sha1","sha256"]{
        let source=workspace_fixture(fmt);let dir=source.path();
        std::fs::write(dir.join("f"),b"base\n").unwrap();std::fs::write(dir.join("skip"),b"skip\n").unwrap();
        git(dir,&["add","."]);git(dir,&["commit","-qm","base"]);git(dir,&["update-index","--assume-unchanged","skip"]);
        let outside=TempDir::new().unwrap();let private=outside.path().join("private");std::fs::write(&private,b"EXTERNAL_DO_NOT_READ").unwrap();
        let cache=TempDir::new().unwrap();let (mut c,staged)=open_workspace(dir,cache.path());
        let q=selected(&staged,"f");
        assert!(matches!(c.call(Action::RawWorktreePrepare(selected(&staged,"skip"))),Reply::Failure(_)));
        // A symlink, hardlink, FIFO or special file can never yield an output.
        std::fs::remove_file(dir.join("f")).unwrap();symlink(&private,dir.join("f")).unwrap();
        let id=prepare(&mut c,&q);assert!(matches!(c.call(read(&q,id,true)),Reply::Failure(_)));assert_eq!(std::fs::read(&private).unwrap(),b"EXTERNAL_DO_NOT_READ");
        std::fs::remove_file(dir.join("f")).unwrap();std::fs::hard_link(&private,dir.join("f")).unwrap();
        let id=prepare(&mut c,&q);assert!(matches!(c.call(read(&q,id,true)),Reply::Failure(_)));std::fs::remove_file(dir.join("f")).unwrap();
        use std::os::unix::ffi::OsStrExt;let fifo=std::ffi::CString::new(dir.join("f").as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe{libc::mkfifo(fifo.as_ptr(),0o600)},0);
        // Prepare is metadata/index-only; a FIFO target cannot hang it or
        // cause a read until explicitly confirmed, and is then rejected.
        let id=prepare(&mut c,&q);assert!(matches!(c.call(read(&q,id,true)),Reply::Failure(_)));std::fs::remove_file(dir.join("f")).unwrap();
        std::fs::write(dir.join("f"),b"changed\n").unwrap();
        let id=prepare(&mut c,&q);git(dir,&["config","core.filemode","false"]);
        assert!(matches!(c.call(read(&q,id,true)),Reply::Failure(f)if f.code==ErrorCode::StaleContext as i32));
        git(dir,&["config","core.filemode","true"]);
        let id=prepare(&mut c,&q);std::fs::write(dir.join(".gitattributes"),b"* filter=private\n").unwrap();
        assert!(matches!(c.call(read(&q,id,true)),Reply::Failure(_)));assert!(matches!(c.call(Action::RawWorktreePrepare(q.clone())),Reply::Failure(_)));
        std::fs::remove_file(dir.join(".gitattributes")).unwrap();
        git(dir,&["config","filter.private.clean","echo unsafe > filter-ran"]);
        assert!(matches!(c.call(Action::RawWorktreePrepare(q.clone())),Reply::Failure(_)));
        assert!(!dir.join("filter-ran").exists());git(dir,&["config","--unset","filter.private.clean"]);
        // Do not borrow arbitrary external object libraries.
        std::fs::write(dir.join(".git/objects/info/alternates"),format!("{}\n",outside.path().display())).unwrap();
        assert!(matches!(c.call(Action::RawWorktreePrepare(q.clone())),Reply::Failure(_)));
        std::fs::remove_file(dir.join(".git/objects/info/alternates")).unwrap();
        git(dir,&["config","core.autocrlf","true"]);assert!(matches!(c.call(Action::RawWorktreePrepare(q.clone())),Reply::Failure(_)));git(dir,&["config","core.autocrlf","false"]);
        let id=prepare(&mut c,&q);git(dir,&["add","f"]);
        assert!(matches!(c.call(read(&q,id,true)),Reply::Failure(_)));
        let before=snapshot(dir);assert_eq!(std::fs::read(&private).unwrap(),b"EXTERNAL_DO_NOT_READ");
        // Reopened identity is mandatory, not a path-only capability.
        let moved=outside.path().join("moved-git");std::fs::rename(dir.join(".git"),&moved).unwrap();
        assert!(matches!(c.call(Action::RawWorktreePrepare(q.clone())),Reply::Failure(_)));
        std::fs::rename(&moved,dir.join(".git")).unwrap();assert_eq!(before,snapshot(dir));
    }
}

#[test]
fn ordinary_raw_cancel_during_real_private_attribute_recheck_consumes_plan(){
    use std::os::unix::fs::PermissionsExt;
    let source=workspace_fixture("sha1");let dir=source.path();
    std::fs::write(dir.join("f"),b"base\n").unwrap();git(dir,&["add","f"]);git(dir,&["commit","-qm","base"]);
    std::fs::write(dir.join("f"),b"changed\n").unwrap();
    let control=TempDir::new().unwrap();let armed=control.path().join("armed");let marker=control.path().join("real-checking");let wrapper=control.path().join("git-fixture");
    let script=format!(r#"#!/bin/sh
for arg in "$@"; do
  if [ "$arg" = "check-attr" ] && [ -f '{}' ]; then
    : > '{}'
    sleep 10
    break
  fi
done
exec "$DOCK_TEST_REAL_GIT" "$@"
"#,armed.display(),marker.display());
    std::fs::write(&wrapper,script).unwrap();std::fs::set_permissions(&wrapper,std::fs::Permissions::from_mode(0o700)).unwrap();
    let cache=TempDir::new().unwrap();let mut c=Client::in_temp(cache.path());
    assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:wrapper.to_str().unwrap().into()})),Reply::Hello(_)));
    let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
    let Reply::Staged(staged)=c.call(Action::Staged(StagedQuery{tree_id:repo.tree_id}))else{panic!("staged")};
    let q=selected(&staged,"f");let plan=prepare(&mut c,&q);let before=snapshot(dir);
    std::fs::write(&armed,b"go").unwrap();
    let request=c.send(read(&q,plan,true));
    let start=std::time::Instant::now();while !marker.exists(){assert!(start.elapsed()<std::time::Duration::from_secs(10),"real private attribute check was not reached");std::thread::sleep(std::time::Duration::from_millis(10));}
    let cancel=c.send(Action::Cancel(gitdock_core::pb::Cancel{target_request_id:request}));
    let response=c.receive();assert_eq!(response.request_id,cancel);assert!(matches!(response.result,Some(Reply::Cancel(v))if v.accepted));
    let response=c.receive();assert_eq!(response.request_id,request);assert!(matches!(response.result,Some(Reply::Failure(v))if v.code==ErrorCode::Canceled as i32));
    std::fs::remove_file(armed).unwrap();
    assert!(matches!(c.call(read(&q,plan,true)),Reply::Failure(f)if f.code==ErrorCode::StaleContext as i32));
    let fresh=prepare(&mut c,&q);let Reply::RawWorktreeRead(v)=c.call(read(&q,fresh,true))else{panic!("fresh raw plan")};
    assert_eq!(v.disposition(),WorktreeDisposition::WorktreeText);assert_eq!(before,snapshot(dir));
}
