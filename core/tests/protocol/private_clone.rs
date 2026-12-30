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
