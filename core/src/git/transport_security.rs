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
impl Git{
 pub async fn transport_security(&self,ctx:&Context,q:&TransportSecurityQuery,cancel:Cancel)->Result<TransportSecurity>{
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
