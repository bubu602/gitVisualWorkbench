use super::*;
use gitdock_core::pb::PrivateCloneQuery;
#[test]
fn actual_private_local_clone_checkout_both_formats(){
 for fmt in ["sha1","sha256"]{
  let r=workspace_fixture(fmt);let source=r.path();std::fs::write(source.join("file with spaces.txt"),b"committed bytes\n").unwrap();
  git(source,&["add","file with spaces.txt"]);git(source,&["commit","-qm","fixture"] );
  let id=oid(source);std::fs::write(source.join("file with spaces.txt"),b"live only\n").unwrap();
  let before=snapshot(source);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(source,true)else{panic!("open")};
  let q=PrivateCloneQuery{tree_id:repo.tree_id.clone(),branch:"main".into(),confirm_private:true,..Default::default()};
  let out=match c.call(Action::PrivateClone(q.clone())){Reply::PrivateClone(v)=>v,Reply::Failure(f)=>panic!("clone {fmt}: {} {}",f.code,f.message),_=>panic!("clone unexpected result {fmt}")};
  assert!(out.verified&&out.private_only);assert_eq!(out.commit_oid,id);assert_eq!(out.object_format,fmt);assert!(out.bundle_sha256.len()==64);
  let target=std::path::PathBuf::from(&out.output_path);assert_ne!(target,source);assert_eq!(std::fs::read(target.join("file with spaces.txt")).unwrap(),b"committed bytes\n");assert_eq!(oid(&target),id);
  assert_eq!(git(&target,&["symbolic-ref","HEAD"]),b"refs/heads/main\n");
  for bad in [PrivateCloneQuery{network:true,..q.clone()},PrivateCloneQuery{recurse_submodules:true,..q.clone()},PrivateCloneQuery{confirm_private:false,..q.clone()},PrivateCloneQuery{branch:"missing".into(),..q}]{
   assert!(matches!(c.call(Action::PrivateClone(bad)),Reply::Failure(_)));
  }
  assert_unchanged(&before,source);c.close_cleanly();assert!(!target.exists());
 }
}

// Genuine selected source branch read, with no native clone, private clone
// directory, cleanup authority, or success claim. Legacy actual clone above
// remains unchanged and is not evidence of this stricter preflight.
#[cfg(target_os="linux")]
#[test]
fn private_clone_selected_readonly_preflight_retains_no_clone_scope_both_formats(){
 for fmt in ["sha1","sha256"]{
  let source=workspace_fixture(fmt);let repo=source.path();
  std::fs::write(repo.join("retained.txt"),b"source retained\n").unwrap();git(repo,&["add","retained.txt"]);git(repo,&["commit","-qm","GD011 selected branch"]);git(repo,&["branch","selected"]);
  let temp=TempDir::new().unwrap();let sibling=temp.path().join("external-sentinel");std::fs::write(&sibling,b"untouched").unwrap();
  let mut c=Client::in_temp(temp.path());c.hello();let Reply::Repository(open)=c.open(repo,true) else{panic!("open")};
  let q=PrivateCloneQuery{tree_id:open.tree_id,branch:"selected".into(),preflight_only:true,..Default::default()};
  // Direct present observation, actual deliberate generated source actor
  // removes selected branch before missing observation, then packed/unknown.
  for state in ["present","missing","unknown"]{
      if state=="missing"{git(repo,&["branch","-D","selected"]);}
      if state=="unknown"{git(repo,&["pack-refs","--all"]);}
      let before=snapshot(repo);let cache_before=snapshot(temp.path());
      let id=c.id+1;let Reply::Failure(f)=c.call(Action::PrivateClone(q.clone())) else{panic!("preflight is never clone success")};
      let v=f.private_clone_preflight.expect("typed actual preflight");
      assert_eq!((v.tree_id,v.branch,v.attempt_request,v.attempt_generation),(q.tree_id.clone(),q.branch.clone(),id,id));
      assert_eq!(v.selected_direct_ref,state);assert!(!v.native_clone_dispatched&&!v.private_directory_created);
      assert_ne!(f.code,0);assert_unchanged(&before,repo);assert_unchanged(&cache_before,temp.path());
  }
  let before=snapshot(repo);let local_before=snapshot(temp.path());
  for bad in [PrivateCloneQuery{confirm_private:true,..q.clone()},PrivateCloneQuery{network:true,..q.clone()},PrivateCloneQuery{recurse_submodules:true,..q.clone()}]{
      assert!(matches!(c.call(Action::PrivateClone(bad)),Reply::Failure(f) if f.private_clone_preflight.is_none()));
  }
  assert_unchanged(&before,repo);assert_unchanged(&local_before,temp.path());c.close_cleanly();assert_eq!(std::fs::read(&sibling).unwrap(),b"untouched");
 }
}
