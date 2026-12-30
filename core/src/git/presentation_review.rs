//! GD117–121: bounded native formatting and selected immutable blob reads.
//! No live file read, arbitrary format/options, source Git or remote access.
use super::*;
use super::{commit_note::{paths,strict_oid,sensitive_note},ref_diagnostics::refs,config_overview::records};
use crate::pb::{RevisionFormatQuery,RevisionFormatResult,RevisionFormatRow,RevisionResolveQuery,RevisionResolveResult,
    IdentityVariableQuery,IdentityVariableResult,LocalConfigQuery,TextPresentationQuery,TextPresentationResult,
    ArchiveOriginQuery,ArchiveOriginResult};

fn safe_text(bytes:&[u8])->String{
    if std::str::from_utf8(bytes).is_ok_and(sensitive_note){"[敏感内容已隐藏]".into()}else{super::content_search::snippet(bytes).0}
}
fn split_records(raw:&[u8],nul:bool)->Result<Vec<String>>{
    let sep=if nul{0}else{b'\n'};
    let body=raw.strip_suffix(&[sep]).unwrap_or(raw);
    if body.is_empty(){return Err(invalid());}
    let mut rows=Vec::new();
    for row in body.split(|b|*b==sep){
        if rows.len()>=32{return Err(limited());}
        let row=if nul{row}else{row.strip_suffix(b"\r").unwrap_or(row)};
        rows.push(std::str::from_utf8(row).map_err(|_|invalid())?.into());
    }Ok(rows)
}
#[derive(Default)]
struct UrlParts{scheme:String,host:String,port:String,path:String,local:bool,hidden:bool}
pub(super) fn parse_host(authority:&str,allow_port:bool)->Result<(String,String,bool)>{
    let (hostport,hidden)=if let Some((_,host))=authority.rsplit_once('@'){(host,true)}else{(authority,false)};
    if hostport.is_empty(){return Err(invalid());}
    let (host,port)=if let Some(rest)=hostport.strip_prefix('['){
        let (addr,tail)=rest.split_once(']').ok_or_else(invalid)?;
        let addr=addr.parse::<std::net::Ipv6Addr>().map_err(|_|invalid())?.to_string();
        let port=if tail.is_empty(){""}else{tail.strip_prefix(':').filter(|s|!s.is_empty()).ok_or_else(invalid)?};
        (addr,port)
    }else{
        let(host,port)=hostport.split_once(':').unwrap_or((hostport,""));
        if host.is_empty()||host.len()>253||!host.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'.'|b'-'))||host.starts_with('.')||host.ends_with('.')||host.split('.').any(|s|s.is_empty()||s.starts_with('-')||s.ends_with('-')){return Err(invalid());}
        (host.to_ascii_lowercase(),port)
    };
    let port=if port.is_empty(){String::new()}else{
        if !allow_port||!port.bytes().all(|b|b.is_ascii_digit()){return Err(invalid());}
        let p=port.parse::<u16>().map_err(|_|invalid())?;if p==0{return Err(invalid());}p.to_string()
    };
    Ok((host,port,hidden))
}
fn parse_url(text:&str)->Result<UrlParts>{
    if text.is_empty()||text.len()>2048||text.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')){return Err(invalid());}
    let mut r=UrlParts::default();
    let (authority,path,allow_port)=if let Some((scheme,rest))=text.split_once("://"){
        r.scheme=scheme.to_ascii_lowercase();
        let split=rest.find(['/', '?','#']).unwrap_or(rest.len());let(authority,path)=rest.split_at(split);
        if r.scheme=="file"{
            if !authority.is_empty()&&!authority.eq_ignore_ascii_case("localhost"){return Err(unsupported());}
            r.local=true;r.scheme.clear();r.path="[本地路径]".into();return Ok(r);
        }
        if !matches!(r.scheme.as_str(),"http"|"https"|"ssh"|"git"){return Err(unsupported());}
        (authority,path,true)
    }else{
        let drive=text.as_bytes().get(1)==Some(&b':')&&text.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)&&
            (cfg!(windows)||text.as_bytes().get(2).is_some_and(|b|matches!(b,b'/'|b'\\')));
        if drive||text.starts_with(['.','/','\\'])||!text.contains(':') {r.local=true;r.path="[本地路径]".into();return Ok(r);}
        let sep=if let Some(bracket)=text.find(']'){text[bracket+1..].find(':').map(|p|p+bracket+1).ok_or_else(invalid)?}else{text.find(':').ok_or_else(invalid)?};
        let(authority,path)=text.split_at(sep);
        if authority.contains('/')||authority.contains('\\'){r.local=true;r.path="[本地路径]".into();return Ok(r);}
        r.scheme="ssh".into();(authority,&path[1..],false)
    };
    if authority.chars().any(char::is_whitespace){return Err(invalid());}
    let(host,port,auth)=parse_host(authority,allow_port)?;r.host=host;r.port=port;
    let query=path.find(['?','#']).unwrap_or(path.len());let raw_path=&path[..query];
    r.hidden=auth||query!=path.len()||sensitive_note(raw_path);
    r.path=if r.hidden&&!raw_path.is_empty(){"[路径已隐藏]".into()}else{display(raw_path,512)};
    Ok(r)
}
impl Git{
    pub(super) async fn read_presentation_blob(&self,dir:&Path,oid:&str,len:usize,cap:usize,cancel:&Cancel)->Result<Vec<u8>>{
        strict_oid(oid.as_bytes(),len).map_err(|_|invalid())?;
        if self.immutable_object_type(dir,oid,len,cancel).await?!="blob"{return Err(unsupported());}
        let args=["cat-file","-s",oid].map(str::to_owned);
        let(code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(12),true,None,128).await?;
        if code!=Some(0){return Err(failed());}let size=line(&raw)?.parse::<usize>().map_err(|_|failed())?;
        if size>cap{return Err(limited());}
        let args=["cat-file","blob",oid].map(str::to_owned);
        let(code,bytes)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(12),true,None,cap).await?;
        if code!=Some(0)||bytes.len()!=size{return Err(failed());}Ok(bytes)
    }
    pub async fn revision_format(&self,ctx:&Context,q:&RevisionFormatQuery,cancel:Cancel)->Result<RevisionFormatResult>{
        let(snapshot,config,view)=self.revision_context(ctx,&q.tree_id,true,&cancel).await?;
        let all=refs(&snapshot,ctx.oid_len)?;
        let input=if !q.input_blob_oid.is_empty(){
            if !q.revisions.is_empty(){return Err(invalid());}
            split_records(&self.read_presentation_blob(view.path(),&q.input_blob_oid,ctx.oid_len,65536,&cancel).await?,q.nul_input)?
        }else{if q.nul_input||q.revisions.is_empty()||q.revisions.len()>32{return Err(invalid());}q.revisions.clone()};
        let mut result=RevisionFormatResult{tree_id:q.tree_id.clone(),total:input.len() as u32,full_oid:q.full_oid,..Default::default()};
        let mut ids=Vec::new();
        for(i,expr)in input.iter().enumerate(){
            let request=RevisionResolveQuery{tree_id:q.tree_id.clone(),expression:expr.clone(),expected_type:"commit".into()};
            let found=match self.resolve_in(view.path(),ctx,&snapshot,&all,&request,&cancel).await{
                Ok(v)=>v,Err(e)if e.code==ErrorCode::InvalidRequest as i32=>RevisionResolveResult{status:"invalid".into(),..Default::default()},Err(e)=>return Err(e)
            };
            if found.status!="resolved"{result.status="invalid_record".into();result.failed_line=(i+1)as u32;result.unprocessed=(input.len()-i)as u32;break;}
            ids.push(found.oid);
        }
        if result.failed_line==0{
            let input=ids.iter().map(|id|format!("{id}\n")).collect::<String>().into_bytes();
            let args=["format-rev","--stdin-mode=revs","--format=%H %h %s","--null-output","--no-notes"].map(str::to_owned);
            let(code,raw)=self.run_child(self.command(Some(view.path()),&args),Some(input),cancel.clone(),Duration::from_secs(20),true,None,OUTPUT_LIMIT).await?;
            if code!=Some(0){result.status="native_unavailable_or_failed".into();result.unprocessed=result.total;}
            else{
                let body=raw.strip_suffix(b"\0").ok_or_else(failed)?;
                for(i,record)in body.split(|b|*b==0).enumerate(){
                    let expected=ids.get(i).ok_or_else(failed)?;
                    let fields=record.splitn(3,|b|*b==b' ').collect::<Vec<_>>();if fields.len()!=3{return Err(failed());}
                    let id=strict_oid(fields[0],ctx.oid_len)?;let abbrev=std::str::from_utf8(fields[1]).map_err(|_|failed())?;
                    if id!=*expected||abbrev.len()<4||!id.starts_with(abbrev){return Err(failed());}
                    result.rows.push(RevisionFormatRow{line:(i+1)as u32,oid:id.clone(),display_oid:if q.full_oid{id}else{abbrev.into()},subject:safe_text(fields[2])});
                }
                if result.rows.len()!=ids.len(){return Err(failed());}result.status="ok".into();
            }
        }
        self.revision_recheck(ctx,&q.tree_id,true,&snapshot,&config,&cancel).await?;Ok(result)
    }
    pub async fn identity_variable(&self,ctx:&Context,q:&IdentityVariableQuery,cancel:Cancel)->Result<IdentityVariableResult>{
        let (role,var)=match q.role.as_str(){""|"author"=>("author","GIT_AUTHOR_IDENT"),"committer"=>("committer","GIT_COMMITTER_IDENT"),_=>return Err(invalid())};
        let request=LocalConfigQuery{tree_id:q.tree_id.clone()};
        let (raw,seal)=Box::pin(self.direct_config_records_observed(ctx,&request,&cancel)).await?;
        let rows=records(&raw)?;
        let names=rows.iter().filter(|(key,_)|*key==b"user.name").map(|(_,v)|*v).collect::<Vec<_>>();
        let emails=rows.iter().filter(|(key,_)|*key==b"user.email").map(|(_,v)|*v).collect::<Vec<_>>();
        let includes=rows.iter().any(|(k,_)|k.starts_with(b"include.")||k.starts_with(b"includeif."));
        let mut result=IdentityVariableResult{tree_id:q.tree_id.clone(),role:role.into(),name_count:names.len() as u32,email_count:emails.len() as u32,include_present:includes,effective_available:false,..Default::default()};
        if names.len()==1&&!names[0].is_empty(){
            result.display_name=safe_text(names[0]);
            // A name configured as the actual email must not defeat the
            // deliberately masked email field in this broad diagnostic.
            if emails.iter().any(|raw|std::str::from_utf8(raw).ok().is_some_and(|email|!email.is_empty()&&result.display_name.to_ascii_lowercase().contains(&email.to_ascii_lowercase()))){result.display_name="[敏感内容已隐藏]".into();}
        }
        if emails.len()==1&&!emails[0].is_empty(){result.email_configured=true;}
        if names.len()>1||emails.len()>1{result.status="ambiguous".into();}
        else if names.len()!=1||emails.len()!=1||names[0].is_empty()||emails[0].is_empty(){result.status="missing".into();}
        else{
            let (name,email)=(std::str::from_utf8(names[0]).map_err(|_|unsupported())?,std::str::from_utf8(emails[0]).map_err(|_|unsupported())?);
            if [name,email].iter().any(|s|s.len()>512||s.trim()!=*s||s.chars().any(char::is_control)||s.contains(['<','>'])){return Err(unsupported());}
            let scratch=Self::private_git_cache(ctx,None)?;let path=scratch.path();
            let config=path.join("empty-global-variable");std::fs::OpenOptions::new().write(true).create_new(true).open(&config).map_err(|_|failed())?;
            let native_path=crate::history_index::git_path(path)?;let native_config=crate::history_index::git_path(&config)?;
            let isolated=|args:&[String]|{let mut cmd=self.command(Some(path),args);cmd.env("HOME",&native_path).env("USERPROFILE",&native_path).env("XDG_CONFIG_HOME",&native_path).env("GIT_CONFIG_GLOBAL",&native_config);cmd};
            let init=["init","--bare","--quiet","--template=","--initial-branch=main",&format!("--object-format={}",ctx.repo.object_format),"."].map(str::to_owned);
            let (init_status,init_out,init_err)=Box::pin(self.run_child_diagnostic(isolated(&init),None,cancel.clone(),Duration::from_secs(8),true,None,2048,true)).await?;
            if init_status==Some(0)&&init_out.is_empty()&&init_err.is_empty(){
                let mut command=isolated(&["var".into(),var.into()]);
                command.env("GIT_DIR",&native_path);
                let (name_key,email_key,date_key)=if role=="author"{("GIT_AUTHOR_NAME","GIT_AUTHOR_EMAIL","GIT_AUTHOR_DATE")}else{("GIT_COMMITTER_NAME","GIT_COMMITTER_EMAIL","GIT_COMMITTER_DATE")};
                command.env(name_key,name).env(email_key,email).env(date_key,"@1700000000 +0000");
                let (code,output,err)=Box::pin(self.run_child_diagnostic(command,None,cancel.clone(),Duration::from_secs(8),true,None,2048,true)).await?;
                let expected=format!("{name} <{email}> 1700000000 +0000");
                result.native_local_check=code==Some(0)&&err.is_empty()&&std::str::from_utf8(&output).ok().is_some_and(|s|s.strip_suffix("\r\n").or_else(||s.strip_suffix('\n')).is_some_and(|line|line==expected));
            }
            result.status=if result.native_local_check{"local_pair_verified"}else{"local_pair_invalid"}.into();
        }
        let (again,again_seal)=Box::pin(self.direct_config_records_observed(ctx,&request,&cancel)).await?;if raw!=again||seal!=again_seal{return Err(failure(ErrorCode::StaleContext,"身份配置变化，请重试"));}
        Ok(result)
    }
    pub async fn text_presentation(&self,ctx:&Context,q:&TextPresentationQuery,cancel:Cancel)->Result<TextPresentationResult>{
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        let mut result=TextPresentationResult{tree_id:q.tree_id.clone(),mode:q.mode.clone(),..Default::default()};
        let scratch=Self::private_git_cache(ctx,None)?;
        self.query(scratch.path(),&["init","--bare","--template=","--initial-branch=main","."],&cancel).await?;
        match q.mode.as_str(){
            "url"=>{
                if !q.input_blob_oid.is_empty(){return Err(invalid());}
                let parts=parse_url(&q.text)?;result.scheme=parts.scheme;result.host=parts.host;result.port=parts.port;result.path_hint=parts.path;result.local=parts.local;result.credentials_hidden=parts.hidden;
                if !result.local{
                    let host=if result.host.contains(':'){format!("[{}]",result.host)}else{result.host.clone()};
                    let authority=if result.port.is_empty(){host}else{format!("{host}:{}",result.port)};
                    let safe_url=format!("{}://{authority}/gitdock-probe",result.scheme);
                    let args=["url-parse","-c","host","--",&safe_url].map(str::to_owned);
                    let(code,raw)=self.run_child(self.command(Some(scratch.path()),&args),None,cancel.clone(),Duration::from_secs(12),true,None,512).await?;
                    if code==Some(0){
                        let host=line(&raw)?;let host=host.trim_start_matches('[').trim_end_matches(']').to_ascii_lowercase();
                        if host!=result.host{return Err(unsupported());}result.native_confirmed=true;
                    }
                }result.status=if result.local{"local"}else if result.native_confirmed{"ok"}else{"local_parser_only"}.into();
            }
            "column"=>{
                if q.width<20||q.width>240{return Err(invalid());}
                result.column_width=q.width;result.column_major=q.column_major;result.column_compact=q.compact;result.column_input_blob_oid=q.input_blob_oid.clone();
                let text=if q.input_blob_oid.is_empty(){q.text.clone()}else{
                    if !q.text.is_empty(){return Err(invalid());}
                    let(_,objects)=paths(ctx,&q.tree_id)?;let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
                    let view=self.fixed_object_view(ctx,&objects,&cancel).await?;
                    let bytes=self.read_presentation_blob(view.path(),&q.input_blob_oid,ctx.oid_len,65536,&cancel).await?;
                    paths(ctx,&q.tree_id)?;config.recheck(&cancel).await?;
                    String::from_utf8(bytes).map_err(|_|unsupported())?
                };
                if !q.input_blob_oid.is_empty()&&sensitive_note(&text){
                    result.status="sensitive_hidden".into();
                    return Ok(result);
                }
                if q.width<20||q.width>240||text.is_empty()||text.len()>65536||text.chars().any(|c|c.is_control()&&!matches!(c,'\r'|'\n'|'\t')){return Err(invalid());}
                let rows=text.lines().collect::<Vec<_>>();
                if rows.len()>256||rows.iter().any(|r|r.len()>4096||r.contains('\r')){return Err(limited());}
                let input=rows.iter().map(|r|format!("{r}\n")).collect::<String>().into_bytes();
                let mode=if q.column_major{"column"}else{"row"};
                let flags=format!("--mode={}{}",mode,if q.compact{",dense"}else{""});
                let args=["column".to_owned(),flags,format!("--width={}",q.width),"--padding=2".into()];
                let(code,raw)=self.run_child(self.command(Some(scratch.path()),&args),Some(input),cancel.clone(),Duration::from_secs(12),true,None,OUTPUT_LIMIT).await?;
                if code!=Some(0){return Err(unsupported());}
                result.output=String::from_utf8(raw).map_err(|_|failed())?;result.column_source_text=text;result.native_confirmed=true;result.status="ok".into();
            }
            _=>return Err(invalid())
        }
        super::config_overview::direct_context(ctx,&q.tree_id)?;Ok(result)
    }
    pub async fn archive_origin(&self,ctx:&Context,q:&ArchiveOriginQuery,cancel:Cancel)->Result<ArchiveOriginResult>{
        if q.live_file||!is_oid(&q.blob_oid,ctx.oid_len){return Err(failure(ErrorCode::Unsupported,"仅支持已存储的归档 blob；普通安装不读取实时文件"));}
        let(_,objects)=paths(ctx,&q.tree_id)?;let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
        let view=self.fixed_object_view(ctx,&objects,&cancel).await?;
        let bytes=self.read_presentation_blob(view.path(),&q.blob_oid,ctx.oid_len,4*1024*1024,&cancel).await?;
        let mut result=ArchiveOriginResult{tree_id:q.tree_id.clone(),blob_oid:q.blob_oid.clone(),status:"unknown".into(),..Default::default()};
        if bytes.len()>=1024{
            let args=["get-tar-commit-id".to_owned()];
            let(code,raw)=self.run_child(self.command(Some(view.path()),&args),Some(bytes[..1024].to_vec()),cancel.clone(),Duration::from_secs(12),true,None,128).await?;
            if code==Some(0){
                if let Ok(id)=strict_oid(raw.strip_suffix(b"\n").unwrap_or(&raw),ctx.oid_len){
                result.commit_oid=id.clone();
                match self.immutable_object_type(view.path(),&id,ctx.oid_len,&cancel).await{
                    Ok(kind) if kind=="commit"=>{result.status="local_commit".into();result.local_commit=true;}
                    Ok(_)=>{result.status="wrong_type".into();}
                    Err(e)if e.code==ErrorCode::GitFailed as i32=>{result.status="source_missing".into();}
                    Err(e)=>return Err(e)
                }
                }
            }
        }
        paths(ctx,&q.tree_id)?;config.recheck(&cancel).await?;Ok(result)
    }
}
