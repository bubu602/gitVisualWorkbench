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

#[cfg(target_os="linux")]
#[test]
fn selected_remote_auth_one_shot_stale_config_head_and_redaction_both_formats(){
 use gitdock_core::pb::{self,SelectedAuthPrepare,SelectedAuthRun,SelectedAuthDirection,LocalConfigQuery};
 for fmt in ["sha1","sha256"]{
  let r=workspace_fixture(fmt);let p=r.path();git(p,&["commit","--allow-empty","-qm","base"]);
  git(p,&["config","credential.helper","!echo forbidden > selected-helper-forbidden"]);
  git(p,&["config","http.extraHeader","Authorization: Bearer fixture-header-secret"]);
  git(p,&["config","remote.origin.url","https://fetch-user:fixture-fetch-secret@fetch.invalid/private"]);
  git(p,&["config","remote.origin.pushurl","http://push-user:fixture-push-secret@push.invalid/private?token=fixture-query-secret"]);
  git(p,&["config","remote.backup.url","file:///tmp/nonexistent-gitdock-auth-fixture"]);
  let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
  let push=SelectedAuthDirection::Push as i32;let fetch=SelectedAuthDirection::Fetch as i32;
  let prepare=|c:&mut Client,repo:&pb::Repository,direction:i32|{
   let reply=c.call(Action::SelectedAuthPrepare(SelectedAuthPrepare{tree_id:repo.tree_id.clone(),remote_name:"origin".into(),direction}));
   let Reply::SelectedAuthPlan(v)=reply else{panic!("selected prepare {reply:?}")};v
  };
  let redacted=|data:Vec<u8>|{
   for secret in ["fixture-fetch-secret","fixture-push-secret","fixture-query-secret","fixture-header-secret","fetch.invalid","push.invalid","selected-helper-forbidden"]{
    assert!(!data.windows(secret.len()).any(|v|v==secret.as_bytes()),"sensitive value in IPC");
   }
  };
  let run=|plan:&pb::SelectedAuthPlan|SelectedAuthRun{tree_id:plan.tree_id.clone(),remote_name:plan.remote_name.clone(),direction:plan.direction,receipt_id:plan.receipt_id.clone(),explicitly_confirm_local:true};
  let plan=prepare(&mut c,&repo,push);
  assert!(plan.local_diagnostic_eligible&&plan.production_auth_unknown&&plan.credential_config_present&&plan.sensitive_address_shape_present);
  assert_eq!((plan.fetch_url_count,plan.push_url_count,plan.selected_url_count),(1,1,1));assert_eq!(plan.direct_transport,"http");assert_eq!(plan.local_head_oid,repo.head_oid);assert!(!plan.push_uses_fetch_record);assert_eq!(plan.receipt_id.len(),32);
  redacted(plan.encode_to_vec());
  let mut declined=run(&plan);declined.explicitly_confirm_local=false;assert!(matches!(c.call(Action::SelectedAuthRun(declined)),Reply::Failure(_)));assert!(matches!(c.call(Action::SelectedAuthRun(run(&plan))),Reply::Failure(_)));
  let plan=prepare(&mut c,&repo,push);git(p,&["config","remote.origin.pushurl","https://user:fixture-push-secret@push.invalid/review"]);assert!(matches!(c.call(Action::SelectedAuthRun(run(&plan))),Reply::Failure(_)));
  let plan=prepare(&mut c,&repo,fetch);assert_eq!(plan.direct_transport,"https");let mut mismatch=run(&plan);mismatch.remote_name="backup".into();assert!(matches!(c.call(Action::SelectedAuthRun(mismatch)),Reply::Failure(_)));
  let plan=prepare(&mut c,&repo,fetch);
  assert!(matches!(c.call(Action::RemoteConfig(LocalConfigQuery{tree_id:repo.tree_id.clone()})),Reply::RemoteConfig(_)));
  assert!(matches!(c.call(Action::SelectedAuthRun(run(&plan))),Reply::Failure(_)));
  let plan=prepare(&mut c,&repo,push);git(p,&["commit","--allow-empty","-qm","changed HEAD"]);assert!(matches!(c.call(Action::SelectedAuthRun(run(&plan))),Reply::Failure(_)));
  let Reply::Repository(repo)=c.open(p,true)else{panic!("reopen")};
  let plan=prepare(&mut c,&repo,push);assert_eq!(plan.direct_transport,"https");assert_eq!(plan.local_head_oid,repo.head_oid);
  let before=snapshot(p);let q=run(&plan);
  let reply=c.call(Action::SelectedAuthRun(q.clone()));let Reply::SelectedAuthObservation(v)=reply else{panic!("selected actual auth {reply:?}")};
  assert_eq!(v.receipt_id,plan.receipt_id);assert_eq!(v.remote_name,"origin");assert_eq!(v.local_head_oid,repo.head_oid);assert_eq!(v.http_status,401);assert_eq!(v.requests,1);assert_ne!(v.exit_code,0);
  assert!(v.loopback_only&&v.production_auth_unknown&&v.source_identity_config_head_verified&&v.receipt_consumed);assert!(!v.credentials_sent&&!v.automatic_retry&&!v.remote_write_performed);
  redacted(v.encode_to_vec());assert!(matches!(c.call(Action::SelectedAuthRun(q)),Reply::Failure(_)));
  assert_unchanged(&before,p);assert!(!p.join("selected-helper-forbidden").exists());
  let local=c.call(Action::SelectedAuthPrepare(SelectedAuthPrepare{tree_id:repo.tree_id.clone(),remote_name:"backup".into(),direction:push}));
  let Reply::SelectedAuthPlan(local)=local else{panic!("file classification")};assert!(local.push_uses_fetch_record&&!local.local_diagnostic_eligible&&local.receipt_id.is_empty()&&local.direct_transport=="file");
  git(p,&["config","--add","remote.origin.pushurl","https://other.invalid/second"]);let plan=prepare(&mut c,&repo,push);assert!(plan.selected_url_count==2&&!plan.local_diagnostic_eligible&&plan.receipt_id.is_empty());
  git(p,&["config","--unset-all","remote.origin.pushurl"]);git(p,&["config","url.https://rewrite.invalid/.insteadOf","https://"]);
  let plan=prepare(&mut c,&repo,push);assert!(plan.rewrite_present&&plan.push_uses_fetch_record&&!plan.local_diagnostic_eligible&&plan.receipt_id.is_empty());redacted(plan.encode_to_vec());
  c.close_cleanly();
 }
}
