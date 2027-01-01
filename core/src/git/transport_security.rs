//! Read-only transport-component observations. Never open a connection or launch a helper.
use super::*;
use crate::pb::{TransportSecurityQuery,TransportSecurity,TransportEndpoint,LocalConfigQuery};
use super::config_overview::records;

const COMPONENTS:&[&str]=&["http-fetch","http-push","remote-http","remote-https","remote-ftp","remote-ftps","remote-ext","remote-fd"];
fn valid_name(s:&str)->bool{
 let b=s.as_bytes();!b.is_empty()&&b.len()<=64&&b[0].is_ascii_alphanumeric()&&
 b.iter().all(|c|c.is_ascii_alphanumeric()||matches!(c,b'.'|b'_'|b'-'))&&!s.contains("..")&&!s.ends_with(".lock")&&!s.ends_with('.')
}
fn host_label(authority:&str)->Option<String>{
 let hostport=authority.rsplit('@').next()?;
 if hostport.starts_with('['){
  let (addr,tail)=hostport.strip_prefix('[')?.split_once(']')?;
  if !tail.is_empty(){let p=tail.strip_prefix(':')?.parse::<u16>().ok()?;if p==0{return None}}
  return Some(addr.parse::<std::net::Ipv6Addr>().ok()?.to_string())
 }
 let (host,port)=hostport.split_once(':').unwrap_or((hostport,""));
 if !port.is_empty()&&port.parse::<u16>().ok().filter(|p|*p>0).is_none(){return None}
 if host.is_empty()||host.len()>253||!host.split('.').all(|l|!l.is_empty()&&l.len()<=63&&l.as_bytes()[0].is_ascii_alphanumeric()&&l.as_bytes()[l.len()-1].is_ascii_alphanumeric()&&l.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-')){return None}
 Some(host.to_ascii_lowercase())
}
fn endpoint(value:&[u8],push:bool)->TransportEndpoint{
 let mut row=TransportEndpoint{push,protocol:"unknown".into(),host:"[地址已隐藏]".into(),redacted:true,..Default::default()};
 let Ok(text)=std::str::from_utf8(value)else{return row};
 if text.len()>2048||text.chars().any(char::is_control){return row}
 if let Some((scheme,rest))=text.split_once("::"){
  if matches!(scheme,"ext"|"fd"){row.protocol=scheme.into();return row}
  // Other helper expressions aren't interpreted.
  if !scheme.contains("://"){row.protocol="custom-helper".into();return row}
  let _=rest;
 }
 if text.chars().any(char::is_whitespace){return row}
 if let Some((scheme,rest))=text.split_once("://"){
  let scheme=scheme.to_ascii_lowercase();
  if matches!(scheme.as_str(),"http"|"https"|"ftp"|"ftps"|"git"|"ssh"){
   row.protocol=scheme;
   let authority=rest.split(['/', '?','#']).next().unwrap_or("");
   if let Some(host)=host_label(authority){row.host=host}
  }else if scheme=="file"{row.protocol="local".into()}
 }
 row
}
fn policy(value:&[u8])->String{
 match value{b"always"=>"always",b"never"=>"never",b"user"=>"user",_=>"unknown"}.into()
}
// GD173-A direct, Linux physical-scope-only mirror inspection. This seal
// is private equality state, not a reusable authorization or raw config.
pub(super) struct FtpMirrorSeal {
 id:u64,tree:String,name:String,identity:[(u64,u64);3],
 seal:(u64,crate::worktree_capture::ObservationSeal),
}
impl Context{
 pub fn discard_ftp_mirror_observation(&mut self){self.ftp_mirror_observation=None;}
}

// Strict conservative lexical refspec forms; no branch lookup, revision
// interpretation, negotiation or validation of an executable rule.
fn ref_atom(raw:&[u8])->Option<usize>{
 if raw.len()>256||!raw.starts_with(b"refs/")||raw.ends_with(b".")||raw.windows(2).any(|w|w==b".."){return None}
 if raw.split(|b|*b==b'/').any(|part|part.is_empty()||part.starts_with(b".")||part.ends_with(b".lock")||
  !part.iter().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'-'|b'_'|b'.'|b'*'))){return None}
 let stars=raw.iter().filter(|b|**b==b'*').count();(stars<=1).then_some(stars)
}
fn classify_refspec(v:&[u8],push:bool,counts:&mut crate::pb::FtpRefspecCounts)->Result<()>{
 counts.total+=1;if counts.total>128{return Err(limited())}
 let force=v.starts_with(b"+");if force{counts.force_prefixed+=1}
 let value=if force{&v[1..]}else{v};
 if let Some(negative)=value.strip_prefix(b"^"){
  if !push&&!force&&ref_atom(negative).is_some(){counts.negative+=1}else{counts.other+=1}
 }else if let Some(split)=value.iter().position(|b|*b==b':'){
  let (left,right)=(&value[..split],&value[split+1..]);
  if push&&left.is_empty()&&right.is_empty(){counts.matching+=1}
  else if push&&left.is_empty()&&ref_atom(right)==Some(0){counts.deletion+=1}
  else if ref_atom(left)==Some(0)&&ref_atom(right)==Some(0){counts.explicit_mapping+=1}
  else if ref_atom(left)==Some(1)&&ref_atom(right)==Some(1){counts.wildcard_mapping+=1}
  else{counts.other+=1}
 }else if ref_atom(value)==Some(0)||value==b"HEAD"{counts.source_only+=1}
 else{counts.other+=1}
 Ok(())
}
impl Git{
 async fn ftp_mirror(&self,ctx:&mut Context,q:&TransportSecurityQuery,id:u64,cancel:Cancel)->Result<TransportSecurity>{
  use crate::pb::{FtpMirrorObservation,FtpMirrorFlag,FtpRefspecCounts};
  let stale=||failure(ErrorCode::StaleContext,"原镜像配置或仓库物理身份已变化；请重新选择并核验");
  if !cfg!(target_os="linux")||ctx.repo.bare{return Err(unsupported())}
  if q.kind!=5||!valid_name(&q.remote_name)||id==0{return Err(invalid())}
  let previous=ctx.ftp_mirror_observation.take();
  let previous=if q.previous_ftp_observation_request_id==0{None}else{
   Some(previous.filter(|p|p.id==q.previous_ftp_observation_request_id&&p.tree==q.tree_id&&p.name==q.remote_name).ok_or_else(stale)?)
  };
  let identity=ctx.opened_identity.filter(|i|i[0]!=i[1]&&i[1]==i[2]).ok_or_else(stale)?;
  if repository_identity(&ctx.repo).ok()!=Some(identity){return Err(stale())}
  let local=LocalConfigQuery{tree_id:q.tree_id.clone()};
  let (raw,seal)=Box::pin(self.direct_config_records_observed(ctx,&local,&cancel)).await?;
  if !seal.1.matches_fixed_local_config_root(identity[1])||previous.as_ref().is_some_and(|p|p.identity!=identity||p.seal!=seal){return Err(stale())}
  let prefix=format!("remote.{}.",q.remote_name);
  let(mut mirror,mut mirror_count,mut fetch,mut push)=(FtpMirrorFlag::Unknown,0u32,FtpRefspecCounts::default(),FtpRefspecCounts::default());
  let mut out=TransportSecurity{tree_id:q.tree_id.clone(),kind:5,remote_name:q.remote_name.clone(),component:"remote-ftp".into(),
      global_policy:"unobserved".into(),protocol_policy:"unobserved".into(),tls_verify:"unobserved".into(),..Default::default()};
  let mut found=false;let mut indirect=false;let mut valid_ftp_fetch=0u32;
  for (k,v) in records(&raw)?{
   if super::config_overview::is_include(k){out.includes+=1;indirect=true}
   if k==b"extensions.worktreeconfig"{indirect=true}
   if k.starts_with(b"url.")&&(k.ends_with(b".insteadof")||k.ends_with(b".pushinsteadof")){out.rewrites=true;indirect=true}
   if let Some(field)=k.strip_prefix(prefix.as_bytes()){
    found=true;
    match field {
     b"mirror"=>{mirror_count+=1;mirror=match v{b"true"=>FtpMirrorFlag::Enabled,b"false"=>FtpMirrorFlag::Disabled,_=>FtpMirrorFlag::Unknown};},
     b"fetch"=>classify_refspec(v,false,&mut fetch)?,
     b"push"=>classify_refspec(v,true,&mut push)?,
     b"url"|b"pushurl"=>{
      // No raw URL or hostname, userinfo, path, helper command or
      // credential material is returned by this new typed mirror route.
      let mut row=endpoint(v,field==b"pushurl");
      if !row.push&&row.protocol=="ftp"&&row.host!="[地址已隐藏]"{valid_ftp_fetch+=1}
      row.host="[地址已隐藏]".into();out.endpoints.push(row);
      if out.endpoints.len()>64{return Err(limited())}
     },
     _=>()
    }
   }
  }
  if !found{return Err(stale())}
  let direct=out.endpoints.iter().filter(|e|!e.push).collect::<Vec<_>>();
  let unique=direct.len()==1&&valid_ftp_fetch==1;
  if indirect||!unique||mirror_count>1{mirror=FtpMirrorFlag::Unknown}
  else if mirror_count==0{mirror=FtpMirrorFlag::Absent}
  let (again,next)=Box::pin(self.direct_config_records_observed(ctx,&local,&cancel)).await?;
  if again!=raw||next!=seal||!next.1.matches_fixed_local_config_root(identity[1])||
      ctx.opened_identity!=Some(identity)||repository_identity(&ctx.repo).ok()!=Some(identity){return Err(stale())}
  if *cancel.borrow(){return Err(canceled())}
  // The direct mirror observations never verify effective configuration,
  // any server, authentication, catalog availability or write permission.
  out.ftp_mirror=Some(FtpMirrorObservation{direct_mirror:mirror as i32,direct_mirror_count:mirror_count,
      fetch:Some(fetch),push:Some(push),indirect_unknown:indirect,effective_unknown:true,observation_request_id:id,unique_direct_ftp:unique});
  ctx.ftp_mirror_observation=Some(Arc::new(FtpMirrorSeal{id,tree:q.tree_id.clone(),name:q.remote_name.clone(),identity,seal}));
  Ok(out)
 }
 pub async fn transport_security(&self,ctx:&mut Context,q:&TransportSecurityQuery,id:u64,cancel:Cancel)->Result<TransportSecurity>{
  if q.explicitly_observe_ftp_mirror{return Box::pin(self.ftp_mirror(ctx,q,id,cancel)).await;}
  if q.previous_ftp_observation_request_id!=0{return Err(invalid())}

  let command=COMPONENTS.get(q.kind.checked_sub(1).ok_or_else(invalid)? as usize).ok_or_else(invalid)?;
  if !valid_name(&q.remote_name){return Err(invalid())}
  let local=LocalConfigQuery{tree_id:q.tree_id.clone()};
  let raw=Box::pin(self.direct_config_records(ctx,&local,&cancel)).await?;
  let mut out=TransportSecurity{tree_id:q.tree_id.clone(),kind:q.kind,remote_name:q.remote_name.clone(),component:(*command).into(),
      global_policy:"unobserved".into(),protocol_policy:"unobserved".into(),tls_verify:"unobserved".into(),..Default::default()};
  let key=format!("remote.{}.",q.remote_name);
  let protocol=match q.kind{1|2|3=>"http",4=>"https",5=>"ftp",6=>"ftps",7=>"ext",8=>"fd",_=>return Err(invalid())};
  let policy_key=format!("protocol.{protocol}.allow");let mut found=false;
  for (k,v) in records(&raw)?{
   if k==b"include.path"||k.starts_with(b"includeif.")&&k.ends_with(b".path"){out.includes+=1}
   if k.starts_with(b"url.")&&(k.ends_with(b".insteadof")||k.ends_with(b".pushinsteadof")){out.rewrites=true}
   if k==b"protocol.allow"{out.global_policy_count+=1;out.global_policy=policy(v)}
   if k==policy_key.as_bytes(){out.protocol_policy_count+=1;out.protocol_policy=policy(v)}
   if k==b"http.sslverify"{out.tls_verify_count+=1;out.tls_verify=if v.eq_ignore_ascii_case(b"true")||v==b"1"{"true"}else if v.eq_ignore_ascii_case(b"false")||v==b"0"{"false"}else{"unknown"}.into()}
   if k.starts_with(b"http.")&&k.ends_with(b".sslverify")&&k!=b"http.sslverify"{out.scoped_tls_count+=1}
   if let Some(field)=k.strip_prefix(key.as_bytes()){
    found=true;if field==b"url"||field==b"pushurl"{out.endpoints.push(endpoint(v,field==b"pushurl"))}
    if out.endpoints.len()>64{return Err(limited())}
   }
  }
  if !found{return Err(failure(ErrorCode::StaleContext,"未找到所选直接远端配置，请重新选择"))}
  let scratch=Self::private_git_cache(ctx,None)?;
  if let Ok(bytes)=Box::pin(self.run(Some(scratch.path()),&["--list-cmds=builtins,main".into()],cancel.clone())).await{
   if let Ok(s)=std::str::from_utf8(&bytes){out.catalog_observed=s.lines().any(|v|v=="log");out.component_listed=s.lines().any(|v|v==*command);}
  }
  if Box::pin(self.direct_config_records(ctx,&local,&cancel)).await?!=raw{return Err(failure(ErrorCode::StaleContext,"直接配置发生变化，请重新检查"))}
  if *cancel.borrow(){return Err(canceled())}
  // Never infer a connected session, write capability, or effective configuration.
  out.policy_blocked=q.kind>=7||out.global_policy=="never"||out.protocol_policy=="never"||out.tls_verify=="false";
  Ok(out)
 }
}
