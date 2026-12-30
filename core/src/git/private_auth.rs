//! GD225 controlled local authentication rejection observation. No external
//! endpoint, credential input, account lookup, retries or source mutation.
use super::*;
use crate::pb::{PrivateAuthQuery,PrivateAuthResult,LocalConfigQuery};
use sha2::{Digest,Sha256};
use std::{io::{Read,Write},net::{Ipv4Addr,TcpListener,SocketAddrV4},sync::{Arc,atomic::{AtomicBool,Ordering}},time::{Instant,Duration as StdDuration}};

#[derive(Default)]
struct Seen{requests:u32,unauthorized:u32,unexpected:bool,authorization:bool}
fn serve(listener:TcpListener,done:Arc<AtomicBool>,cancel:Cancel)->Result<Seen>{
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
  if !first.starts_with("GET /gitdock-auth-test.git/info/refs?service=git-upload-pack HTTP/"){seen.unexpected=true;return Ok(seen)}
  for line in lines{
   if let Some((name,_))=line.split_once(':'){if name.eq_ignore_ascii_case("authorization")||name.eq_ignore_ascii_case("proxy-authorization"){seen.authorization=true;return Ok(seen)}}
  }
  // No supplied credentials are accepted or stored. Response only from
  // controlled local endpoint; never includes a redirect or real identity.
  conn.write_all(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"GitDock local diagnostic\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").map_err(|_|failed())?;
  conn.flush().map_err(|_|failed())?;seen.unauthorized+=1;
 }
 Ok(seen)
}
impl Git{
 pub async fn private_auth(&self,ctx:&Context,q:&PrivateAuthQuery,cancel:Cancel)->Result<PrivateAuthResult>{
  if !q.explicitly_confirm_local||q.external_url_requested{return Err(unsupported())}
  let local=LocalConfigQuery{tree_id:q.tree_id.clone()};let before=Box::pin(self.direct_config_records(ctx,&local,&cancel)).await?;
  if !cfg!(target_os="linux"){return Err(unsupported())}
  // Resolve only the selected Git installation's native companion.
  // No ambient helper search path or helper config is used.
  let exec_raw=self.run(None,&["--exec-path".into()],cancel.clone()).await?;
  let exec=PathBuf::from(line(&exec_raw)?).canonicalize().map_err(|_|unsupported())?;
  let helper=exec.join("git-remote-http");let info=std::fs::symlink_metadata(&helper).map_err(|_|unsupported())?;
  if !info.is_file()||info.len()>32*1024*1024||helper.canonicalize().map_err(|_|unsupported())?!=helper{return Err(unsupported())}
  #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;if info.permissions().mode()&0o022!=0||info.permissions().mode()&0o111==0{return Err(unsupported())}}
  let helper_digest=Sha256::digest(std::fs::read(&helper).map_err(|_|failed())?);
  let scratch=Self::private_git_cache(ctx,None)?;
  let listener=TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST,0)).map_err(|_|failure(ErrorCode::Unsupported,"无法建立仅本机的诊断端点"))?;
  let addr=listener.local_addr().map_err(|_|failed())?;if !addr.ip().is_loopback(){return Err(unsupported())}
  let url=format!("http://127.0.0.1:{}/gitdock-auth-test.git",addr.port());
  let done=Arc::new(AtomicBool::new(false));let worker_done=done.clone();let worker_cancel=cancel.clone();
  let worker=tokio::task::spawn_blocking(move||serve(listener,worker_done,worker_cancel));
  let args=["-c".to_owned(),"protocol.http.allow=always".into(),"-c".into(),"http.proxy=".into(),"-c".into(),"http.followRedirects=false".into(),"-c".into(),"credential.helper=".into(),"-c".into(),"credential.interactive=never".into(),"ls-remote".into(),"--symref".into(),url];
  let mut command=self.command(Some(scratch.path()),&args);command.env("GIT_ALLOW_PROTOCOL","http").env("GIT_PROTOCOL_FROM_USER","0").env("GIT_EXEC_PATH",&exec).env("PATH",&exec);
  for (name,_) in std::env::vars_os(){let up=name.to_string_lossy().to_ascii_uppercase();if up.ends_with("_PROXY")||up=="NO_PROXY"||up=="NETRC"||up=="CURL_HOME"||up=="SSH_ASKPASS"||up=="LD_PRELOAD"||up.starts_with("DYLD_"){command.env_remove(name);}}
  // Isolate curl/Git from the ordinary HOME/netrc and trace configuration.
  command.env("HOME",scratch.path()).env("XDG_CONFIG_HOME",scratch.path()).env("GIT_TERMINAL_PROMPT","0");
  let result=Box::pin(self.run_child_diagnostic(command,None,cancel.clone(),Duration::from_secs(10),true,Some(scratch.path()),OUTPUT_LIMIT,true)).await;
  done.store(true,Ordering::Release);let seen=worker.await.map_err(|_|failed())??;
  let(code,stdout,_)=result?;
  if seen.authorization||seen.unexpected||seen.unauthorized==0||seen.unauthorized!=seen.requests||!stdout.is_empty()||code.is_none()||code==Some(0){return Err(failure(ErrorCode::GitFailed,"本机认证诊断未形成可核验的拒绝结果"))}
  if Sha256::digest(std::fs::read(&helper).map_err(|_|failed())?)!=helper_digest{return Err(failure(ErrorCode::StaleContext,"本机 Git HTTP 组件已变化"))}
  if Box::pin(self.direct_config_records(ctx,&local,&cancel)).await?!=before{return Err(failure(ErrorCode::StaleContext,"直接配置发生变化，请重新核验"))}
  if *cancel.borrow(){return Err(canceled())}
  Ok(PrivateAuthResult{tree_id:q.tree_id.clone(),http_status:401,requests:seen.requests,exit_code:code.unwrap_or_default(),local_only:true,
    credentials_sent:false,external_verified:false,source_unchanged:true})
 }
}
