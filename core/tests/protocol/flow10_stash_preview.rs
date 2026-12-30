use super::*;
use gitdock_core::pb::{Flow10StashPreviewQuery,OrdinaryStashQuery,ErrorCode};
fn text_oid(root:&Path,expr:&str)->String{String::from_utf8(git(root,&["rev-parse","--verify",expr])).unwrap().trim().into()}
fn fixture(fmt:&str)->(TempDir,String,String,String){
    let d=TempDir::new().unwrap();let r=d.path();
    git(r,&["init","-q","--template=","-b","main",&format!("--object-format={fmt}")]);
    std::fs::write(r.join("focus.txt"),b"base line\nkeep\n").unwrap();std::fs::write(r.join("other.txt"),b"unrelated\n").unwrap();
    git(r,&["add","."]);git(r,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit","-qm","base"]);
    let base=oid(r);git(r,&["branch","target-conflict"]);git(r,&["branch","target-clean"]);
    std::fs::write(r.join("focus.txt"),b"stash staged\nkeep\n").unwrap();git(r,&["add","focus.txt"]);
    std::fs::write(r.join("focus.txt"),b"stash working\nkeep\n").unwrap();
    git(r,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","stash","push","-qm","selected stash"]);
    let stash=text_oid(r,"refs/stash");
    git(r,&["switch","-q","target-conflict"]);std::fs::write(r.join("focus.txt"),b"target conflict\nkeep\n").unwrap();
    git(r,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","commit","-qam","target"]);
    let target=oid(r);git(r,&["switch","-q","main"]);
    // Source fixture deliberately dirty and independently staged. Preview
    // must simulate the clean fixed target, not use these live bytes.
    std::fs::write(r.join("other.txt"),b"independent staged\n").unwrap();git(r,&["add","other.txt"]);
    std::fs::write(r.join("focus.txt"),b"independent live\nkeep\n").unwrap();
    (d,base,stash,target)
}
fn query(repo:&gitdock_core::pb::Repository,stash:&str,target_ref:&str,target_oid:&str)->Flow10StashPreviewQuery{
    Flow10StashPreviewQuery{tree_id:repo.tree_id.clone(),expected_head_oid:repo.head_oid.clone(),stash_oid:stash.into(),target_ref:target_ref.into(),target_oid:target_oid.into(),confirm_private_simulation:true}
}
#[test]
fn flow10_actual_selected_stash_conflict_and_clean_private_both_formats(){
    for fmt in ["sha1","sha256"]{
        let(d,base,stash,target)=fixture(fmt);let dir=d.path();let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let before=snapshot(dir);let Reply::OrdinaryStashChoices(list)=c.call(Action::OrdinaryStashChoices(OrdinaryStashQuery{tree_id:repo.tree_id.clone()}))else{panic!("stash choices")};
        assert!(!list.truncated&&list.choices.len()==1);assert_eq!(list.choices[0].oid,stash);
        let q=query(&repo,&stash,"refs/heads/target-conflict",&target);
        assert!(matches!(c.call(Action::Flow10StashPreview(Flow10StashPreviewQuery{confirm_private_simulation:false,..q.clone()})),Reply::Failure(f)if f.code==ErrorCode::TrustRequired as i32));
        let response=c.call(Action::Flow10StashPreview(q.clone()));let Reply::Flow10StashPreview(v)=response else{panic!("conflict preview {response:?}")};
        assert_eq!(v.status,"conflict_private");assert_eq!(v.target_oid,target);assert_eq!(v.stash_parents,list.choices[0].parents);
        assert!(v.private_head_verified&&v.private_stash_ref_absent&&v.source_stash_retained&&v.source_metadata_rechecked&&v.source_worktree_not_read);
        assert!(!v.merge_abort_applicable&&!v.execution_allowed);assert_eq!(v.stash_paths.len(),1);assert_eq!(v.stash_paths[0].path_key,b"focus.txt");
        assert_eq!(v.conflicts.len(),1);let stage=&v.conflicts[0];assert_eq!(stage.path_key,b"focus.txt");assert_eq!(stage.mode,0o100644);
        assert_eq!(stage.base_oid,text_oid(dir,&format!("{base}:focus.txt")));assert_eq!(stage.target_oid,text_oid(dir,&format!("{target}:focus.txt")));
        assert_eq!(stage.stash_oid,text_oid(dir,&format!("{stash}:focus.txt")));
        assert_ne!(stage.stash_oid,text_oid(dir,&format!("{}:focus.txt",v.stash_parents[1])));
        assert_eq!(snapshot(dir),before);assert!(!dir.join(".git/MERGE_HEAD").exists());assert_eq!(text_oid(dir,"refs/stash"),stash);
        let response=c.call(Action::Flow10StashPreview(query(&repo,&stash,"refs/heads/target-clean",&base)));
        let Reply::Flow10StashPreview(clean)=response else{panic!("clean preview {response:?}")};
        assert_eq!(clean.status,"clean_private");assert!(clean.conflicts.is_empty()&&clean.private_head_verified&&clean.source_stash_retained&&!clean.execution_allowed);
        assert_eq!(snapshot(dir),before);
        // Commit object not present in the actual stash reflog is rejected.
        assert!(matches!(c.call(Action::Flow10StashPreview(query(&repo,&base,"refs/heads/target-clean",&base))),Reply::Failure(f)if f.code==ErrorCode::StaleContext as i32));
        assert_eq!(snapshot(dir),before);
        // External actor moves the target ref; old fixed selection refuses.
        git(dir,&["update-ref","refs/heads/target-conflict",&base,&target]);let moved=snapshot(dir);
        assert!(matches!(c.call(Action::Flow10StashPreview(q)),Reply::Failure(f)if f.code==ErrorCode::StaleContext as i32));assert_eq!(snapshot(dir),moved);
        // A real third-parent stash is not silently reduced to two parents.
        std::fs::write(dir.join("untracked.txt"),b"untracked private fixture\n").unwrap();
        git(dir,&["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","stash","push","-u","-qm","third parent"]);
        let third=text_oid(dir,"refs/stash");let Reply::Repository(repo)=c.open(dir,true)else{panic!("reopen")};let before=snapshot(dir);
        let Reply::OrdinaryStashChoices(list)=c.call(Action::OrdinaryStashChoices(OrdinaryStashQuery{tree_id:repo.tree_id.clone()}))else{panic!("choices")};
        assert!(list.choices.iter().any(|v|v.oid==third&&v.parents.len()==3));
        assert!(matches!(c.call(Action::Flow10StashPreview(query(&repo,&third,"refs/heads/target-clean",&base))),Reply::Failure(f)if f.code==ErrorCode::Unsupported as i32));
        assert_eq!(snapshot(dir),before);assert_eq!(text_oid(dir,"refs/stash"),third);
    }
}
#[cfg(unix)]
#[test]
fn flow10_source_index_change_during_native_private_stash_refuses(){
    use std::os::unix::fs::PermissionsExt;
    let(d,_base,stash,target)=fixture("sha256");let dir=d.path();let controls=TempDir::new().unwrap();let root=controls.path().canonicalize().unwrap();
    let marker=root.join("started");let resume=root.join("resume");let wrapper=root.join("git-fixture");
    let script=format!(r#"#!/bin/sh
prev=""
for arg in "$@"; do
  if [ "$prev" = "stash" ] && [ "$arg" = "apply" ]; then
    : > '{}'
    n=0
    while [ ! -f '{}' ]; do
      n=$((n+1)); [ "$n" -lt 1000 ] || exit 77
      sleep 0.01
    done
    break
  fi
  prev="$arg"
done
exec '{}' "$@"
"#,marker.display(),resume.display(),executable().display());
    std::fs::write(&wrapper,script).unwrap();std::fs::set_permissions(&wrapper,std::fs::Permissions::from_mode(0o700)).unwrap();
    let mut c=Client::in_temp(&root);
    assert!(matches!(c.call(Action::Hello(Hello{major:1,git_executable:wrapper.to_str().unwrap().into()})),Reply::Hello(_)));
    let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
    let id=c.send(Action::Flow10StashPreview(query(&repo,&stash,"refs/heads/target-conflict",&target)));
    let start=std::time::Instant::now();while !marker.exists(){assert!(start.elapsed()<std::time::Duration::from_secs(10),"private native stash apply not reached");std::thread::sleep(std::time::Duration::from_millis(5));}
    // Fixture actor changes the real source index while GitDock is paused
    // at its independently cloned native stash application.
    std::fs::write(dir.join("other.txt"),b"external later staged\n").unwrap();git(dir,&["add","other.txt"]);
    let externally_changed=snapshot(dir);std::fs::write(&resume,b"go").unwrap();let r=c.receive();
    assert_eq!(r.request_id,id);let Reply::Failure(f)=r.result.unwrap()else{panic!("stale report accepted")};assert_eq!(f.code,ErrorCode::StaleContext as i32);
    assert_eq!(snapshot(dir),externally_changed);assert_eq!(text_oid(dir,"refs/stash"),stash);
}
