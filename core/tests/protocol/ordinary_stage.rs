#![cfg(target_os="linux")]
use super::*;
use gitdock_core::pb::{RawWorktreePrepareQuery,OrdinaryStagePreviewQuery,OrdinaryStagePreview,OrdinaryStageBuildQuery,StageEdit,PreviewLineKind};
fn selected(staged:&gitdock_core::pb::StagedList,path:&str)->RawWorktreePrepareQuery{
    RawWorktreePrepareQuery{tree_id:staged.tree_id.clone(),staged_snapshot_id:staged.snapshot_id.clone(),path_key:path.as_bytes().to_vec()}
}
fn preview(c:&mut Client,q:&RawWorktreePrepareQuery)->OrdinaryStagePreview{
    let Reply::RawWorktreePlan(raw)=c.call(Action::RawWorktreePrepare(q.clone()))else{panic!("raw preflight")};
    let Reply::OrdinaryStagePreview(v)=c.call(Action::OrdinaryStagePreview(OrdinaryStagePreviewQuery{selection:Some(q.clone()),raw_plan_id:raw.plan_id,confirm_private_preview:true}))else{panic!("private selected preview")};
    assert_eq!(v.session_id,c.id);assert!(v.raw_only&&!v.execution_allowed);assert_eq!(v.lines.len(),v.total_rows as usize);v
}
fn edit(row:&gitdock_core::pb::FilePreviewLine)->StageEdit{StageEdit{hunk:row.hunk,added:row.added,ordinal:row.ordinal}}
fn build(v:&OrdinaryStagePreview,selected:Vec<StageEdit>)->OrdinaryStageBuildQuery{
    OrdinaryStageBuildQuery{selection:v.selection.clone(),session_id:v.session_id,total_rows:v.total_rows,selected,confirm_private_candidate:true,confirm_masked_rows:false}
}
fn hash(root:&Path,data:&[u8])->String{
    let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
    let mut p=cmd.current_dir(root).args(["hash-object","--stdin","--no-filters"]).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    p.stdin.take().unwrap().write_all(data).unwrap();let out=p.wait_with_output().unwrap();assert!(out.status.success());String::from_utf8(out.stdout).unwrap().trim().into()
}
fn source_has_object(root:&Path,id:&str)->bool{
    let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
    cmd.current_dir(root).args(["cat-file","-e",id]).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").output().unwrap().status.success()
}
#[test]
fn ordinary_private_selected_hunk_and_line_native_index_readback_both_formats(){
    for fmt in ["sha1","sha256"]{
        let source=workspace_fixture(fmt);let root=source.path();let path="focus with spaces";
        std::fs::write(root.join(path),b"first\nkeep\nlast\n").unwrap();std::fs::write(root.join("unselected"),b"other").unwrap();
        git(root,&["add","."]);git(root,&["commit","-qm","base"]);
        std::fs::write(root.join(path),b"first index\nkeep\nlast index\n").unwrap();git(root,&["add","--",path]);git(root,&["update-index","--assume-unchanged","unselected"]);
        std::fs::write(root.join(path),b"first live\nkeep\nlast live\n").unwrap();
        let expected=hash(root,b"first live\nkeep\nlast index\n");
        let line_expected=hash(root,b"first index\nfirst live\nkeep\nlast index\n");
        assert!(!source_has_object(root,&expected));assert!(!source_has_object(root,&line_expected));
        let source_before=snapshot(root);let cache=TempDir::new().unwrap();let(mut c,staged)=open_workspace(root,cache.path());let q=selected(&staged,path);
        let p=preview(&mut c,&q);assert_eq!(p.total_rows,4);assert_eq!(p.lines.iter().map(|r|r.hunk).collect::<Vec<_>>(),[0,0,1,1]);
        let selection=p.lines.iter().filter(|r|r.hunk==0).map(edit).collect();
        let request=build(&p,selection);let Reply::OrdinaryStageCandidate(v)=c.call(Action::OrdinaryStageBuild(request.clone()))else{panic!("private hunk candidate")};
        assert!(v.raw_only&&v.private_index_verified&&v.blob_readback_verified&&!v.execution_allowed);
        assert_eq!(v.candidate_oid,expected);assert_eq!(v.unselected_edits,2);assert_eq!(v.result_lines,3);assert_eq!(v.other_index_records_verified,1);
        assert!(!source_has_object(root,&expected));assert!(matches!(c.call(Action::OrdinaryStageBuild(request)),Reply::Failure(f)if f.code==ErrorCode::StaleContext as i32));
        let p=preview(&mut c,&q);let one=edit(p.lines.iter().find(|r|r.hunk==0&&r.added).unwrap());
        let Reply::OrdinaryStageCandidate(v)=c.call(Action::OrdinaryStageBuild(build(&p,vec![one])))else{panic!("private individual-line candidate")};
        assert_eq!(v.candidate_oid,line_expected);assert_eq!(v.unselected_edits,3);assert!(!source_has_object(root,&line_expected));
        assert_eq!(source_before,snapshot(root));c.close_cleanly();assert_eq!(std::fs::read_dir(cache.path()).unwrap().count(),0);
    }
}
#[test]
fn ordinary_private_stage_never_forges_selection_reuses_or_falls_back(){
    for fmt in ["sha1","sha256"]{
        let source=workspace_fixture(fmt);let root=source.path();
        std::fs::write(root.join("f"),b"old\nkeep\nlast\n").unwrap();git(root,&["add","f"]);git(root,&["commit","-qm","base"]);
        std::fs::write(root.join("f"),b"token=DO_NOT_SHOW\nkeep\nnew\n").unwrap();
        let cache=TempDir::new().unwrap();let(mut c,staged)=open_workspace(root,cache.path());let q=selected(&staged,"f");let before=snapshot(root);
        let p=preview(&mut c,&q);let masked=p.lines.iter().find(|r|r.kind()==PreviewLineKind::PreviewMasked).unwrap();assert!(masked.display_text.is_empty());
        assert!(matches!(c.call(Action::OrdinaryStageBuild(build(&p,vec![edit(masked)]))),Reply::Failure(_)));
        let p=preview(&mut c,&q);let good=edit(p.lines.iter().find(|r|r.kind()==PreviewLineKind::PreviewText&&r.hunk==1).unwrap());
        let mut denial=build(&p,vec![good.clone()]);denial.confirm_private_candidate=false;
        assert!(matches!(c.call(Action::OrdinaryStageBuild(denial)),Reply::Failure(f)if f.code==ErrorCode::TrustRequired as i32));
        assert!(matches!(c.call(Action::OrdinaryStageBuild(build(&p,vec![good.clone()]))),Reply::Failure(_)));
        let p=preview(&mut c,&q);assert!(matches!(c.call(Action::OrdinaryStageBuild(build(&p,vec![good.clone(),good.clone()]))),Reply::Failure(_)));
        let p=preview(&mut c,&q);assert!(matches!(c.call(Action::OrdinaryStageBuild(build(&p,vec![StageEdit{hunk:999,added:true,ordinal:999}]))),Reply::Failure(_)));
        let p=preview(&mut c,&q);assert!(matches!(c.call(Action::OrdinaryStageBuild(build(&p,vec![]))),Reply::Failure(_)));
        let p=preview(&mut c,&q);let mut wrong=build(&p,vec![good.clone()]);wrong.total_rows+=1;
        assert!(matches!(c.call(Action::OrdinaryStageBuild(wrong)),Reply::Failure(_)));
        assert_eq!(before,snapshot(root));
        let p=preview(&mut c,&q);std::fs::write(root.join("f"),b"external change\n").unwrap();let before=snapshot(root);
        assert!(matches!(c.call(Action::OrdinaryStageBuild(build(&p,vec![good.clone()]))),Reply::Failure(f)if f.code==ErrorCode::StaleContext as i32));assert_eq!(before,snapshot(root));
        std::fs::write(root.join("f"),(0..250).map(|i|format!("line {i}\n")).collect::<String>()).unwrap();
        let Reply::RawWorktreePlan(raw)=c.call(Action::RawWorktreePrepare(q.clone()))else{panic!("preflight large")};
        assert!(matches!(c.call(Action::OrdinaryStagePreview(OrdinaryStagePreviewQuery{selection:Some(q.clone()),raw_plan_id:raw.plan_id,confirm_private_preview:true})),Reply::Failure(f)if f.code==ErrorCode::ResourceLimit as i32));
    }
}
#[test]
fn ordinary_stage_rejects_changed_live_after_actual_private_native_index_write(){
    use std::os::unix::fs::PermissionsExt;
    let source=workspace_fixture("sha256");let root=source.path();std::fs::write(root.join("f"),b"old\n").unwrap();git(root,&["add","f"]);git(root,&["commit","-qm","base"]);std::fs::write(root.join("f"),b"new\n").unwrap();
    let control=TempDir::new().unwrap();let marker=control.path().join("native-index-write");let resume=control.path().join("resume");let wrapper=control.path().join("fixture-git");
    let script=format!(r#"#!/bin/sh
for arg in "$@"; do
  if [ "$arg" = "--index-info" ]; then
    "$DOCK_TEST_REAL_GIT" "$@" || exit $?
    : > '{}'
    n=0
    while [ ! -f '{}' ]; do
      n=$((n+1)); [ "$n" -lt 1000 ] || exit 77
      sleep 0.01
    done
    exit 0
  fi
done
exec "$DOCK_TEST_REAL_GIT" "$@"
"#,marker.display(),resume.display());
    std::fs::write(&wrapper,script).unwrap();std::fs::set_permissions(&wrapper,std::fs::Permissions::from_mode(0o700)).unwrap();
    let cache=TempDir::new().unwrap();let mut c=Client::in_temp(cache.path());assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:wrapper.to_str().unwrap().into()})),Reply::Hello(_)));
    let Reply::Repository(repo)=c.open(root,true)else{panic!("open")};let Reply::Staged(staged)=c.call(Action::Staged(StagedQuery{tree_id:repo.tree_id}))else{panic!("staged")};
    let q=selected(&staged,"f");let p=preview(&mut c,&q);let request=build(&p,p.lines.iter().map(edit).collect());
    let index=std::fs::read(root.join(".git/index")).unwrap();let candidate=hash(root,b"new\n");assert!(!source_has_object(root,&candidate));
    let id=c.send(Action::OrdinaryStageBuild(request.clone()));
    let start=std::time::Instant::now();while !marker.exists(){assert!(start.elapsed()<std::time::Duration::from_secs(10),"actual private copied-index native mutation not reached");std::thread::sleep(std::time::Duration::from_millis(10));}
    std::fs::write(root.join("f"),b"outside edit retained\n").unwrap();std::fs::write(resume,b"go").unwrap();
    let response=c.receive();assert_eq!(response.request_id,id);
    assert!(matches!(response.result,Some(Reply::Failure(f))if f.code==ErrorCode::StaleContext as i32));
    assert!(matches!(c.call(Action::OrdinaryStageBuild(request)),Reply::Failure(_)));
    assert_eq!(std::fs::read(root.join("f")).unwrap(),b"outside edit retained\n");assert_eq!(std::fs::read(root.join(".git/index")).unwrap(),index);assert!(!source_has_object(root,&candidate));c.close_cleanly();
}

#[test]
fn ordinary_private_unborn_first_five_of_seven_with_explicit_masked_candidate_readback(){
    for fmt in ["sha1","sha256"]{
        let source=workspace_fixture(fmt);let root=source.path();let path="application.yml";
        std::fs::write(root.join(path),b"").unwrap();git(root,&["add",path]);
        let expected_bytes=b"export:\n  worker:\n    threads: 4\n    queue-size: 500\n    api-key: fixture-only\n";
        let mut live=expected_bytes.to_vec();live.extend_from_slice(b"    debug: true\n    trace: true\n");
        std::fs::write(root.join(path),&live).unwrap();
        let expected=hash(root,expected_bytes);let cache=TempDir::new().unwrap();
        let(mut c,staged)=open_workspace(root,cache.path());assert!(staged.head_oid.is_empty());let q=selected(&staged,path);let before=snapshot(root);
        let p=preview(&mut c,&q);assert_eq!(p.total_rows,7);assert_eq!(p.lines[4].kind(),PreviewLineKind::PreviewMasked);assert!(p.lines[4].display_text.is_empty());
        let denied=build(&p,p.lines.iter().take(5).map(edit).collect());
        assert!(matches!(c.call(Action::OrdinaryStageBuild(denied.clone())),Reply::Failure(f)if f.code==ErrorCode::TrustRequired as i32));
        assert!(matches!(c.call(Action::OrdinaryStageBuild(denied)),Reply::Failure(_)));
        let p=preview(&mut c,&q);let mut qbuild=build(&p,p.lines.iter().take(5).map(edit).collect());qbuild.confirm_masked_rows=true;
        let Reply::OrdinaryStageCandidate(v)=c.call(Action::OrdinaryStageBuild(qbuild))else{panic!("first five private candidate")};
        assert_eq!(v.candidate_oid,expected);assert_eq!(v.result_lines,5);assert_eq!(v.unselected_edits,2);assert_eq!(v.preview_rows.len(),5);assert!(!v.preview_truncated);
        assert_eq!(v.preview_rows.iter().take(4).map(|r|r.display_text.as_str()).collect::<Vec<_>>(),["export:","  worker:","    threads: 4","    queue-size: 500"]);
        assert_eq!(v.preview_rows[4].line_number,5);assert_eq!(v.preview_rows[4].kind(),PreviewLineKind::PreviewMasked);assert!(v.preview_rows[4].display_text.is_empty());
        assert!(!source_has_object(root,&expected));assert_eq!(before,snapshot(root));c.close_cleanly();
    }
}
