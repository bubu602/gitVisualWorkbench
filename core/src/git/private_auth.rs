//! GD225 controlled local authentication rejection observation. No external
//! endpoint, credential input, account lookup, retries or source mutation.
use super::*;
use crate::pb::{PrivateAuthQuery,PrivateAuthResult,LocalConfigQuery,SelectedAuthPrepare,SelectedAuthRun,SelectedAuthPlan,SelectedAuthObservation,SelectedAuthDirection};
use crate::worktree_capture::{LocalConfigObservation,Reader,Observation,Body};
use super::config_overview::{direct_context,records,review_remote_name,transport,is_include,live_challenge};
use sha2::{Digest,Sha256};
use std::{io::{Read,Write},net::{Ipv4Addr,TcpListener,SocketAddrV4},sync::{Arc,atomic::{AtomicBool,Ordering}},time::{Instant,Duration as StdDuration}};

pub(super) struct SelectedAuthReceipt{
 config:LocalConfigObservation,head_reader:Reader,head:Observation,reference:Option<(Vec<u8>,Observation)>,plan:SelectedAuthPlan,
}
impl Context{pub fn discard_selected_auth(&mut self){self.selected_auth=None;}}
fn selected_stale()->Failure{failure(ErrorCode::StaleContext,"选中远端、直接配置或本地 HEAD 已变化；请重新复核")}
fn selected_scope(ctx:&Context,tree:&str)->Result<()>{
 direct_context(ctx,tree)?;
 if ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(selected_stale());}Ok(())
}
fn auth_head(ctx:&Context,c:&Cancel)->Result<(Reader,Observation,Option<(Vec<u8>,Observation)>)>{
 if !is_oid(&ctx.repo.head_oid,ctx.oid_len){return Err(unsupported());}
 let reader=Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?;
 let head=reader.capture(b"HEAD",c)?;
 let value=match &head.body{Body::Regular{bytes,..}=>bytes.as_slice(),_=>return Err(selected_stale())};
 if ctx.head_ref_raw.is_empty(){
  if value!=format!("{}\n",ctx.repo.head_oid).as_bytes(){return Err(selected_stale());}
  return Ok((reader,head,None));
 }
 let name=ctx.head_ref_raw.as_bytes();
 if !name.starts_with(b"refs/heads/")||!name.iter().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'/'|b'.'|b'_'|b'-'))||value!=format!("ref: {}\n",ctx.head_ref_raw).as_bytes(){return Err(unsupported());}
 let reference=reader.capture(name,c)?;
 if !matches!(&reference.body,Body::Regular{bytes,..} if bytes==format!("{}\n",ctx.repo.head_oid).as_bytes()){return Err(selected_stale());}
 Ok((reader,head,Some((name.to_vec(),reference))))
}
impl SelectedAuthReceipt{
 fn check(&self,ctx:&Context,c:&Cancel)->Result<()>{
  selected_scope(ctx,&self.plan.tree_id)?;
  self.config.recheck(c)?;self.head_reader.recheck(b"HEAD",&self.head,c)?;
  if let Some((key,value))=&self.reference{self.head_reader.recheck(key,value,c)?;}
  selected_scope(ctx,&self.plan.tree_id)?;
  if *c.borrow(){return Err(canceled());}Ok(())
 }
}
fn selected_plan(raw:&[u8],ctx:&Context,q:&SelectedAuthPrepare)->Result<SelectedAuthPlan>{
 if !review_remote_name(&q.remote_name)||!matches!(SelectedAuthDirection::try_from(q.direction),Ok(SelectedAuthDirection::Fetch|SelectedAuthDirection::Push)){return Err(invalid());}
 let prefix=format!("remote.{}.",q.remote_name);
 let mut fetch=vec![];let mut push=vec![];let(mut includes,mut rewrite,mut credential)=(false,false,false);
 for (k,v) in records(raw)?{
  includes|=is_include(k);rewrite|=k.starts_with(b"url.")&&(k.ends_with(b".insteadof")||k.ends_with(b".pushinsteadof"));
  credential|=k.starts_with(b"credential.")||k.starts_with(b"http.")||k.starts_with(b"https.");
  if let Some(field)=k.strip_prefix(prefix.as_bytes()){match field{b"url"=>fetch.push(v),b"pushurl"=>push.push(v),_=>{}}}
 }
 if fetch.is_empty()&&push.is_empty(){return Err(unsupported());}
 let fallback=q.direction==SelectedAuthDirection::Push as i32&&push.is_empty();
 let selected=if q.direction==SelectedAuthDirection::Push as i32&&!fallback{&push}else{&fetch};
 let kind=if selected.len()==1{transport(selected[0])}else{"other/unknown".into()};
 let sensitive=selected.iter().any(|v|v.iter().any(|b|matches!(b,b'@'|b'?'|b'#')));
 let direct_http=selected.len()==1&&matches!(kind.as_str(),"http"|"https")&&selected[0].len()<=2048&&
  !selected[0].iter().any(|b|b.is_ascii_whitespace()||b.is_ascii_control())&&
  selected[0].windows(3).position(|w|w==b"://").is_some_and(|i|selected[0].get(i+3).is_some_and(|b|!matches!(b,b'/'|b'?'|b'#')));
 let eligible=cfg!(target_os="linux")&&direct_http&&!includes&&!rewrite;
 Ok(SelectedAuthPlan{tree_id:q.tree_id.clone(),remote_name:q.remote_name.clone(),direction:q.direction,local_head_oid:ctx.repo.head_oid.clone(),
  fetch_url_count:fetch.len() as u32,push_url_count:push.len() as u32,selected_url_count:selected.len() as u32,direct_transport:kind,
  push_uses_fetch_record:fallback,include_present:includes,rewrite_present:rewrite,credential_config_present:credential,sensitive_address_shape_present:sensitive,
  receipt_id:if eligible{live_challenge()?.to_vec()}else{vec![]},local_diagnostic_eligible:eligible,production_auth_unknown:true})
}
#[derive(Default)]
struct Seen{requests:u32,unauthorized:u32,unexpected:bool,authorization:bool}
fn serve(listener:TcpListener,path:String,done:Arc<AtomicBool>,cancel:Cancel)->Result<Seen>{
 let start=Instant::now();listener.set_nonblocking(true).map_err(|_|failed())?;let mut seen=Seen::default();
 while !done.load(Ordering::Acquire)&&!*cancel.borrow()&&start.elapsed()<StdDuration::from_secs(15){
  let (mut conn,peer)=match listener.accept(){Ok(v)=>v,Err(e) if e.kind()==std::io::ErrorKind::WouldBlock=>{std::thread::sleep(StdDuration::from_millis(10));continue},Err(_)=>return Err(failed())};
  if !peer.ip().is_loopback()||seen.requests>=3{return Err(unsupported())}
  seen.requests+=1;
  conn.set_read_timeout(Some(StdDuration::from_secs(2))).map_err(|_|failed())?;
  conn.set_write_timeout(Some(StdDuration::from_secs(2))).map_err(|_|failed())?;
  let mut request=Vec::new();let mut buffer=[0u8;1024];
  while !request.windows(4).any(|w|w==b"\r\n\r\n"){
   if request.len()>=8192{return Err(limited())}
   let n=conn.read(&mut buffer).map_err(|_|failed())?;if n==0{break}request.extend_from_slice(&buffer[..n]);
  }
  let Some(end)=request.windows(4).position(|w|w==b"\r\n\r\n")else{return Err(failed())};
  let header=std::str::from_utf8(&request[..end]).map_err(|_|failed())?;
  let mut lines=header.split("\r\n");let first=lines.next().ok_or_else(failed)?;
  if first!=format!("GET {path}/info/refs?service=git-upload-pack HTTP/1.1")&&first!=format!("GET {path}/info/refs?service=git-upload-pack HTTP/1.0"){seen.unexpected=true;return Ok(seen)}
  for line in lines{
   if let Some((name,_))=line.split_once(':'){if name.eq_ignore_ascii_case("authorization")||name.eq_ignore_ascii_case("proxy-authorization")||name.eq_ignore_ascii_case("cookie"){seen.authorization=true;return Ok(seen)}}
  }
  // No supplied credentials are accepted or stored. Response only from
  // controlled local endpoint; never includes a redirect or real identity.
  conn.write_all(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"GitDock local diagnostic\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").map_err(|_|failed())?;
  conn.flush().map_err(|_|failed())?;seen.unauthorized+=1;break; // one private challenge, no server-side retry
 }
 Ok(seen)
}
#[cfg(target_os="linux")]
fn helper_bytes(path:&Path)->Result<Vec<u8>>{
 use std::os::unix::fs::{OpenOptionsExt,MetadataExt};
 if path.canonicalize().map_err(|_|unsupported())?!=path{return Err(unsupported());}
 let mut f=std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(path).map_err(|_|unsupported())?;
 let before=f.metadata().map_err(|_|unsupported())?;
 if !before.is_file()||before.len()>32*1024*1024||before.mode()&0o022!=0||before.mode()&0o111==0{return Err(unsupported());}
 let mut data=Vec::new();(&mut f).take(32*1024*1024+1).read_to_end(&mut data).map_err(|_|failed())?;
 let after=std::fs::symlink_metadata(path).map_err(|_|selected_stale())?;
 let identity=|m:&std::fs::Metadata|(m.dev(),m.ino(),m.len(),m.mode(),m.mtime(),m.mtime_nsec(),m.ctime(),m.ctime_nsec());
 if !after.is_file()||identity(&before)!=identity(&after)||data.len()!=before.len() as usize{return Err(selected_stale());}if !data.starts_with(b"\x7fELF"){return Err(unsupported());}Ok(data)
}
#[cfg(not(target_os="linux"))]
fn helper_bytes(_: &Path)->Result<Vec<u8>>{Err(unsupported())}
impl Git{
 pub async fn selected_auth_prepare(&self,ctx:&mut Context,q:&SelectedAuthPrepare,cancel:Cancel)->Result<SelectedAuthPlan>{
  ctx.discard_selected_auth();selected_scope(ctx,&q.tree_id)?;
  let config=LocalConfigObservation::capture(Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir),&cancel)?;
  let raw=Box::pin(self.direct_config_records(ctx,&LocalConfigQuery{tree_id:q.tree_id.clone()},&cancel)).await?;
  let plan=selected_plan(&raw,ctx,q)?;
  if !plan.local_diagnostic_eligible{config.recheck(&cancel)?;selected_scope(ctx,&q.tree_id)?;return Ok(plan);}
  let (head_reader,head,reference)=auth_head(ctx,&cancel)?;
  let receipt=SelectedAuthReceipt{config,head_reader,head,reference,plan:plan.clone()};receipt.check(ctx,&cancel)?;
  ctx.selected_auth=Some(Arc::new(receipt));Ok(plan)
 }
 pub async fn selected_auth_run(&self,ctx:&mut Context,q:&SelectedAuthRun,cancel:Cancel)->Result<SelectedAuthObservation>{
  let receipt=ctx.selected_auth.take().ok_or_else(selected_stale)?;
  if !q.explicitly_confirm_local||q.receipt_id.len()!=32||q.receipt_id!=receipt.plan.receipt_id||q.tree_id!=receipt.plan.tree_id||q.remote_name!=receipt.plan.remote_name||q.direction!=receipt.plan.direction{return Err(selected_stale());}
  receipt.check(ctx,&cancel)?;
  let actual=Box::pin(self.private_auth(ctx,&PrivateAuthQuery{tree_id:q.tree_id.clone(),explicitly_confirm_local:true,external_url_requested:false},cancel.clone())).await?;
  receipt.check(ctx,&cancel)?;
  Ok(SelectedAuthObservation{tree_id:q.tree_id.clone(),remote_name:q.remote_name.clone(),direction:q.direction,local_head_oid:receipt.plan.local_head_oid.clone(),direct_transport:receipt.plan.direct_transport.clone(),
   receipt_id:q.receipt_id.clone(),http_status:actual.http_status,requests:actual.requests,exit_code:actual.exit_code,loopback_only:actual.local_only,credentials_sent:actual.credentials_sent,
   production_auth_unknown:!actual.external_verified,source_identity_config_head_verified:actual.source_unchanged,automatic_retry:false,remote_write_performed:false,receipt_consumed:true})
 }
 pub async fn private_auth(&self,ctx:&Context,q:&PrivateAuthQuery,cancel:Cancel)->Result<PrivateAuthResult>{
  if !q.explicitly_confirm_local||q.external_url_requested{return Err(unsupported())}
  let local=LocalConfigQuery{tree_id:q.tree_id.clone()};let before=Box::pin(self.direct_config_records(ctx,&local,&cancel)).await?;
  if !cfg!(target_os="linux"){return Err(unsupported())}
  // Resolve only the selected Git installation's native companion.
  // No ambient helper search path or helper config is used.
  let exec_raw=self.run(None,&["--exec-path".into()],cancel.clone()).await?;
  let exec=PathBuf::from(line(&exec_raw)?).canonicalize().map_err(|_|unsupported())?;
  let helper=exec.join("git-remote-http");let data=helper_bytes(&helper)?;let helper_digest=Sha256::digest(&data);
  let git_data=helper_bytes(&self.exe)?;let git_digest=Sha256::digest(&git_data);
  let scratch=Self::private_git_cache(ctx,None)?;
  let bin=scratch.path().join("private-http-bin");
  std::fs::create_dir(&bin).map_err(|_|failed())?;
  #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;std::fs::set_permissions(&bin,std::fs::Permissions::from_mode(0o700)).map_err(|_|failed())?;}
  let copy=bin.join("git-remote-http");let git_copy=bin.join("git");
  for (path,bytes) in [(&copy,&data),(&git_copy,&git_data)]{
   let mut options=std::fs::OpenOptions::new();options.create_new(true).write(true);
   #[cfg(unix)]{use std::os::unix::fs::OpenOptionsExt;options.mode(0o500).custom_flags(libc::O_NOFOLLOW);}
   let mut f=options.open(path).map_err(|_|failed())?;f.write_all(bytes).and_then(|_|f.sync_all()).map_err(|_|failed())?;
  }
  let attest=||->Result<()>{
   if std::fs::read_dir(&bin).map_err(|_|failed())?.count()!=2||
      Sha256::digest(helper_bytes(&copy)?)!=helper_digest||Sha256::digest(helper_bytes(&git_copy)?)!=git_digest||
      Sha256::digest(helper_bytes(&self.exe)?)!=git_digest||Sha256::digest(helper_bytes(&helper)?)!=helper_digest{return Err(selected_stale());}Ok(())
  };
  attest()?;
  let listener=TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST,0)).map_err(|_|failure(ErrorCode::Unsupported,"无法建立仅本机的诊断端点"))?;
  let addr=listener.local_addr().map_err(|_|failed())?;if !addr.ip().is_loopback(){return Err(unsupported())}
  let nonce=live_challenge()?.iter().map(|b|format!("{b:02x}")).collect::<String>();
  let path=format!("/gitdock-auth-{nonce}.git");let url=format!("http://127.0.0.1:{}{path}",addr.port());
  let done=Arc::new(AtomicBool::new(false));let worker_done=done.clone();let worker_cancel=cancel.clone();
  let worker=tokio::task::spawn_blocking(move||serve(listener,path,worker_done,worker_cancel));
  let args=["--no-pager".to_owned(),"--no-replace-objects".into(),"-c".into(),"protocol.allow=never".into(),"-c".into(),"protocol.http.allow=always".into(),"-c".into(),"http.proxy=".into(),"-c".into(),"http.followRedirects=false".into(),"-c".into(),"credential.helper=".into(),"-c".into(),"credential.interactive=never".into(),"ls-remote".into(),"--symref".into(),url];
  let mut command=Command::new(&git_copy);command.current_dir(scratch.path()).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
  // Nothing inherited: no system/user credential or proxy/trace/curl env,
  // only exact native helper copy and private HOME, no arbitrary PATH.
  command.env_clear().env("LC_ALL","C").env("GIT_OPTIONAL_LOCKS","0").env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null")
   .env("GIT_ALLOW_PROTOCOL","http").env("GIT_PROTOCOL_FROM_USER","0").env("GIT_NO_LAZY_FETCH","1").env("GIT_EXEC_PATH",&bin).env("PATH",&bin)
   .env("HOME",scratch.path()).env("XDG_CONFIG_HOME",scratch.path()).env("GIT_TERMINAL_PROMPT","0")
   .env("GIT_CEILING_DIRECTORIES",scratch.path().parent().ok_or_else(failed)?);
  let result=Box::pin(self.run_child_diagnostic(command,None,cancel.clone(),Duration::from_secs(10),true,Some(scratch.path()),OUTPUT_LIMIT,true)).await;
  done.store(true,Ordering::Release);let seen=worker.await.map_err(|_|failed())??;
  let(code,stdout,_)=result?;
  if seen.authorization||seen.unexpected||seen.unauthorized!=1||seen.requests!=1||!stdout.is_empty()||code.is_none()||code==Some(0){return Err(failure(ErrorCode::GitFailed,"本机认证诊断未形成可核验的拒绝结果"))}
  attest()?;
  if Box::pin(self.direct_config_records(ctx,&local,&cancel)).await?!=before{return Err(failure(ErrorCode::StaleContext,"直接配置发生变化，请重新核验"))}
  if *cancel.borrow(){return Err(canceled())}
  Ok(PrivateAuthResult{tree_id:q.tree_id.clone(),http_status:401,requests:seen.requests,exit_code:code.unwrap_or_default(),local_only:true,
    credentials_sent:false,external_verified:false,source_unchanged:true})
 }
}
