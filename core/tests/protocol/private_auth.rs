use super::*;
use gitdock_core::pb::PrivateAuthQuery;
#[cfg(target_os="linux")]
#[test]
fn actual_loopback_401_native_git_no_credentials_both_formats(){
 for fmt in ["sha1","sha256"]{
  let r=workspace_fixture(fmt);let p=r.path();git(p,&["commit","--allow-empty","-qm","base"]);
  git(p,&["config","credential.helper","!echo forbidden > helper-forbidden"]);git(p,&["config","remote.origin.url","https://user:secret-value@example.invalid/private"]);
  let before=snapshot(p);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
  let q=PrivateAuthQuery{tree_id:repo.tree_id.clone(),explicitly_confirm_local:true,external_url_requested:false};
  let v=match c.call(Action::PrivateAuth(q.clone())){Reply::PrivateAuth(v)=>v,Reply::Failure(f)=>panic!("auth: {} {}",f.code,f.message),_=>panic!("wrong reply")};
  assert_eq!(v.http_status,401);assert!(v.local_only&&v.exit_code!=0&&v.requests>0&&v.source_unchanged);assert!(!v.credentials_sent&&!v.external_verified);
  assert!(matches!(c.call(Action::PrivateAuth(PrivateAuthQuery{explicitly_confirm_local:false,..q.clone()})),Reply::Failure(_)));
  assert!(matches!(c.call(Action::PrivateAuth(PrivateAuthQuery{external_url_requested:true,..q})),Reply::Failure(_)));
  assert!(!p.join("helper-forbidden").exists());assert_unchanged(&before,p);c.close_cleanly();
 }
}
