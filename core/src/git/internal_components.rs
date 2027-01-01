//! GD188–201: describe a fixed catalog entry, never run the named helper.
use super::*;
use super::{commit_note::{sensitive_note,read_plain},config_overview::records};
use crate::pb::{ComponentCacheScope,ComponentDiagnosticQuery,ComponentDiagnosticResult,LocalConfigQuery};

const COMPONENTS:[&str;14]=["init-db","fsck-objects","pickaxe","stage","fsmonitor--daemon","checkout--worker",
    "upload-archive--writer","submodule--helper","credential-cache--daemon","gui--askpass","gui--askyesno",
    "sh-i18n","sh-i18n--envsubst","sh-setup"];

/// Substitute only the exact branch field, never interpret nested syntax or
/// inspect process variables. Unknown placeholders are preserved literally.
fn expand(template:&str,branch:Option<&str>)->Result<(String,bool)>{
    if template.len()>4096||template.chars().any(|c|c.is_control()&&!matches!(c,'\n'|'\t')||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')){return Err(invalid());}
    let mut rest=template;
    let mut output=String::new();
    let mut missing=false;
    while let Some(i)=rest.find('$'){
        output.push_str(&rest[..i]);rest=&rest[i..];
        let token=if let Some(after)=rest.strip_prefix("${"){
            if let Some(end)=after.find('}') {&rest[..end+3]}else{rest}
        }else{
            let n=rest[1..].bytes().take_while(|b|b.is_ascii_alphanumeric()||*b==b'_').count();
            &rest[..n+1]
        };
        if matches!(token,"$branch"|"${branch}"){
            if let Some(value)=branch{output.push_str(value);}else{output.push_str(token);missing=true;}
        }else{output.push_str(token);if token.len()>1{missing=true;}}
        rest=&rest[token.len()..];
        if output.len()>8192{return Err(limited());}
    }
    output.push_str(rest);if output.len()>8192{return Err(limited());}
    Ok((output,missing))
}

pub(super) fn context_head(ctx:&Context)->Result<Vec<u8>>{
    use cap_fs_ext::DirExt;
    use cap_std::{ambient_authority,fs::Dir};
    let root=Path::new(&ctx.repo.git_dir);
    let parent=Dir::open_ambient_dir(root.parent().ok_or_else(unsupported)?,ambient_authority()).map_err(|_|unsupported())?;
    let dir=parent.open_dir_nofollow(root.file_name().ok_or_else(unsupported)?).map_err(|_|unsupported())?;
    read_plain(&dir,"HEAD",4096)?.ok_or_else(||failure(ErrorCode::StaleContext,"HEAD 不可读取，请重新打开"))
}
pub(super) fn verify_head(ctx:&Context,head:&[u8])->Result<()>{
    let actual=head.strip_suffix(b"\n").unwrap_or(head);
    let consistent=if ctx.head_ref_raw.is_empty(){actual==ctx.repo.head_oid.as_bytes()}
        else{actual.strip_prefix(b"ref: ")==Some(ctx.head_ref_raw.as_bytes())};
    if !consistent{return Err(failure(ErrorCode::StaleContext,"HEAD 已变化，请重新打开"));}
    Ok(())
}
pub(super) fn context_location(ctx:&Context,tree:&str)->Result<()>{
    let stale=||failure(ErrorCode::StaleContext,"仓库路径已失效，请重新定位");
    if tree!=ctx.repo.tree_id||ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
    for dir in [&ctx.repo.root,&ctx.repo.git_dir,&ctx.repo.common_dir]{
        let p=Path::new(dir);
        if p.canonicalize().map_err(|_|stale())?!=p||!std::fs::symlink_metadata(p).map_err(|_|stale())?.file_type().is_dir(){return Err(stale());}
    }
    Ok(())
}

// Same exact bounded direct cache classification for the GD196 observation
// and an explicitly selected fresh return. No includes, process inspection,
// effective configuration or helper invocation.
pub(super) fn direct_cache_scope(rows:&[(&[u8],&[u8])])->ComponentCacheScope{
    let mut out=ComponentCacheScope::default();
    let values=rows.iter().filter(|(key,_)|*key==b"credential.helper".as_slice()).map(|(_,val)|*val).collect::<Vec<_>>();
    let includes=rows.iter().any(|(key,_)|*key==b"include.path"||key.starts_with(b"includeif.")||*key==b"extensions.worktreeconfig");
    out.config_state=if includes{"effective_unobserved"}else if values.is_empty(){"local_missing"}else if values.len()!=1{"local_multiple"}else{
        let value=values[0];
        if value==b"cache"{out.timeout_seconds=900;out.timeout_known=true;"local_cache_default"}
        else if let Some(n)=value.strip_prefix(b"cache --timeout=").and_then(|b|std::str::from_utf8(b).ok()).filter(|s|!s.is_empty()&&s.bytes().all(|b|b.is_ascii_digit())).and_then(|s|s.parse::<u32>().ok()){
            out.timeout_seconds=n;out.timeout_known=true;"local_cache_timeout"
        }else{"local_custom_hidden"}
    }.into();
    out
}

impl Git{
    pub async fn component_diagnostic(&self,ctx:Option<&Context>,q:&ComponentDiagnosticQuery,cancel:Cancel)->Result<ComponentDiagnosticResult>{
        let component=COMPONENTS.get(q.screen.checked_sub(188).ok_or_else(invalid)? as usize).ok_or_else(invalid)?;
        if q.screen!=200&&!q.message_template.is_empty()||q.message_template.len()>4096{return Err(invalid());}
        if q.tree_id.is_empty()&&ctx.is_some()||!q.tree_id.is_empty()&&ctx.is_none(){return Err(failure(ErrorCode::StaleContext,"诊断仓库已切换"));}
        let initial_head=if let Some(c)=ctx{
            context_location(c,&q.tree_id)?;
            let head=context_head(c)?;verify_head(c,&head)?;Some(head)
        }else{None};
        // Empty private cwd and explicit Git directory prevent parent repo
        // discovery, aliases, global includes, hooks and ambient Git routing.
        let temp=std::env::temp_dir().canonicalize().map_err(|_|failed())?;
        let scratch=if let Some(c)=ctx{Self::private_git_cache(c,None)?}else{cache_lease::Cache::new(&temp).map_err(|_|failed())?};
        let mut v=ComponentDiagnosticResult{screen:q.screen,tree_id:q.tree_id.clone(),catalog_state:"not_listed".into(),config_state:"not_observed".into(),context_verified:ctx.is_some(),..Default::default()};
        // Only list fixed native catalog categories. Do not execute the
        // listed helper or treat discoverability as execution permission.
        for (arg,state) in [("--list-cmds=builtins","builtin_listed"),("--list-cmds=main,others","catalog_listed")]{
            let args=[arg.to_owned()];let mut command=self.command(Some(scratch.path()),&args);
            command.env("GIT_DIR",history_index::git_path(scratch.path())?);
            let (code,out)=self.run_child(command,None,cancel.clone(),Duration::from_secs(10),false,None,65536).await?;
            if code!=Some(0){v.catalog_state="probe_failed".into();break;}
            if out.split(|b|*b==b'\n').any(|row|row.strip_suffix(b"\r").unwrap_or(row)==component.as_bytes()){
                v.catalog_state=state.into();break;
            }
        }
        if let Some(c)=ctx{
            v.detached=c.head_ref_raw.is_empty();v.unborn=c.repo.head_oid.is_empty();
            let branch=c.head_ref_raw.strip_prefix("refs/heads/").filter(|b|b.len()<=256&&!b.chars().any(char::is_control)&&!sensitive_note(b));
            if let Some(branch)=branch{v.display_branch=display(branch,256);}
            if matches!(q.screen,192|196){
                // Read only direct fenced config. A configured value is not
                // proof of a running daemon, an effective value or a clean tree.
                match Box::pin(self.direct_config_records(c,&LocalConfigQuery{tree_id:q.tree_id.clone()},&cancel)).await{
                    Ok(raw)=>{
                        let rows=records(&raw)?;
                        if q.screen==196{
                            let scope=direct_cache_scope(&rows);v.config_state=scope.config_state;v.cache_timeout_seconds=scope.timeout_seconds;v.cache_timeout_known=scope.timeout_known;
                        }else{
                            let values=rows.iter().filter(|(key,_)|*key==b"core.fsmonitor".as_slice()).map(|(_,val)|*val).collect::<Vec<_>>();
                            let includes=rows.iter().any(|(key,_)|*key==b"include.path"||key.starts_with(b"includeif.")||*key==b"extensions.worktreeconfig");
                            v.config_state=if includes{"effective_unobserved"}else if values.is_empty(){"local_missing"}else if values.len()!=1{"local_multiple"}else{
                                match values[0].to_ascii_lowercase().as_slice(){b"true"|b"yes"|b"on"|b"1"=> "local_enabled",b"false"|b"no"|b"off"|b"0"=> "local_disabled",_=>"local_custom_hidden"}
                            }.into();
                        }
                    }
                    Err(e)if e.code==ErrorCode::Canceled as i32=>return Err(e),
                    Err(_)=>v.config_state="unavailable".into()
                }
            }
            if q.screen==200{
                if sensitive_note(&q.message_template){v.source_hidden=true;v.message_preview="[敏感内容已隐藏]".into();}
                else{let (text,missing)=expand(&q.message_template,branch)?;v.message_preview=text;v.missing_placeholder=missing;}
            }
            context_location(c,&q.tree_id)?;
            if Some(context_head(c)?)!=initial_head{return Err(failure(ErrorCode::StaleContext,"HEAD 已变化，请重新打开"));}
        }else if q.screen==200{
            if sensitive_note(&q.message_template){v.source_hidden=true;v.message_preview="[敏感内容已隐藏]".into();}
            else{let (text,missing)=expand(&q.message_template,None)?;v.message_preview=text;v.missing_placeholder=missing;}
        }
        if *cancel.borrow(){return Err(canceled());}Ok(v)
    }
}
