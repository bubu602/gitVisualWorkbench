use super::*;
use crate::pb::{ConnectionSecurityQuery,ConnectionSecurity,CredentialHelperObservation,HookObservation,LocalConfigQuery};
use crate::worktree_capture::{open_root,same_volume_directory,same_volume_regular_file};
use cap_fs_ext::{DirExt,FollowSymlinks,OpenOptionsFollowExt,MetadataExt as CapMetadataExt};
use cap_std::fs::OpenOptions;
use sha2::{Digest,Sha256};
use std::io::Read;

const HOOKS:&[&str]=&["pre-commit","prepare-commit-msg","commit-msg","post-commit","pre-push","pre-rebase","post-checkout","post-merge","pre-merge-commit","pre-receive","update","post-receive"];
fn include(k:&[u8])->bool{k==b"include.path"||k.starts_with(b"includeif.")&&k.ends_with(b".path")}
fn same(a:&cap_std::fs::Metadata,b:&cap_std::fs::Metadata)->bool{
    a.is_file()&&b.is_file()&&a.len()==b.len()&&CapMetadataExt::dev(a)==CapMetadataExt::dev(b)&&CapMetadataExt::ino(a)==CapMetadataExt::ino(b)
}
fn helper(value:&[u8],scoped:bool)->CredentialHelperObservation{
    let mut r=CredentialHelperObservation{scoped,..Default::default()};
    let Ok(s)=std::str::from_utf8(value)else{r.kind="custom".into();return r};
    let mut parts=s.split_ascii_whitespace();let kind=parts.next().unwrap_or("");
    r.kind=match kind{""=>"reset","cache"=>"cache","store"=>"store","manager"|"manager-core"=>"manager","osxkeychain"=>"osxkeychain","libsecret"=>"libsecret","wincred"=>"wincred",_=>"custom"}.into();
    r.plaintext_risk=r.kind=="store";
    if r.kind=="cache"{
        let args:Vec<_>=parts.collect();
        let numeric=match args.as_slice(){[v]=>v.strip_prefix("--timeout="),["--timeout",v]=>Some(*v),[]=>Some("900"),_=>None};
        if let Some(n)=numeric.and_then(|v|v.parse::<u32>().ok()).filter(|n|*n>0&&*n<=604800){r.timeout_seconds=n;r.timeout_known=true;}
    }
    r
}
#[derive(PartialEq)]
struct Hooks { rows:Vec<HookObservation>, state:String, lines:Vec<String>, seal:Option<[u8;32]> }
fn hooks(git_dir:&Path,selected:&str,read:bool,cancel:&Cancel)->Result<Hooks>{
    let mut result=Hooks{rows:vec![],state:"not_requested".into(),lines:vec![],seal:None};
    let root=open_root(git_dir)?;
    let dir=match root.open_dir_nofollow("hooks"){
        Ok(v)=>v,Err(_)=>{result.state="directory_unavailable".into();return Ok(result)}
    };
    same_volume_directory(&root,&dir)?;
    // Fixed recognized hook names only. No enumeration of user-chosen paths.
    let names=dir.entries().map_err(|_|failed())?.take(201).map(|e|e.map(|e|e.file_name()).map_err(|_|failed())).collect::<Result<Vec<_>>>()?;
    if names.len()>200{return Err(limited())}
    for name in HOOKS{
        if *cancel.borrow(){return Err(canceled())}
        let mut row=HookObservation{name:(*name).into(),state:"missing".into(),..Default::default()};
        if names.iter().any(|n|n==std::ffi::OsStr::new(name)){
            let md=dir.symlink_metadata(name).map_err(|_|failed())?;
            if !md.is_file(){row.state="unsupported_type".into();}
            else{
                let mut opts=OpenOptions::new();opts.read(true).follow(FollowSymlinks::No);
                #[cfg(unix)]{use cap_std::fs::OpenOptionsExt;opts.custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);}
                match dir.open_with(name,&opts){
                    Ok(mut f)=>{
                        let opened=f.metadata().map_err(|_|failed())?;
                        if !same(&md,&opened){return Err(failure(ErrorCode::StaleContext,"钩子已变化，请重新检测"))}
                        if same_volume_regular_file(&dir,&f).is_err(){row.state="unsupported_type".into();}
                        else{
                            row.state="readable_metadata".into();row.bytes=opened.len();
                            #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;let m=f.try_clone().map_err(|_|failed())?.into_std().metadata().map_err(|_|failed())?;row.executable_known=true;row.executable=m.permissions().mode()&0o111!=0;}
                            if read&&*name==selected{
                                if opened.len()>64*1024{result.state="too_large".into();}
                                else{
                                    let mut data=Vec::new();f.by_ref().take(65537).read_to_end(&mut data).map_err(|_|failed())?;
                                    let after=f.metadata().map_err(|_|failed())?;
                                    if data.len()>65536||!same(&opened,&after)||!same(&opened,&dir.symlink_metadata(name).map_err(|_|failed())?){return Err(failure(ErrorCode::StaleContext,"钩子已变化，请重新检测"))}
                                    result.seal=Some(Sha256::digest(&data).into());
                                    if data.contains(&0)||std::str::from_utf8(&data).is_err(){result.state="binary_or_encoding".into();}
                                    else if data.split(|b|*b==b'\n').any(crate::selection::sensitive_line){result.state="withheld_sensitive".into();}
                                    else{
                                        let text=std::str::from_utf8(&data).map_err(|_|failed())?;
                                        if text.lines().count()>400 {result.state="too_many_lines".into();}
                                        else{result.lines=text.lines().map(|s|display(s,1000)).collect();result.state="read_only_text".into();}
                                    }
                                }
                            }
                        }
                    },Err(_)=>row.state="unreadable".into()
                }
            }
        }
        if read&&*name==selected&&result.state=="not_requested"{result.state=row.state.clone()}
        result.rows.push(row);
    }
    same_volume_directory(&root,&dir)?;
    Ok(result)
}
impl Git{
    pub async fn connection_security(&self,ctx:&Context,q:&ConnectionSecurityQuery,cancel:Cancel)->Result<ConnectionSecurity>{
        if !(1..=4).contains(&q.kind)||q.cache_draft_seconds>604800||(q.kind!=2&&q.cache_draft_seconds!=0)||
            (q.kind!=3&&(!q.hook_name.is_empty()||q.explicitly_read_hook))||
            (!q.hook_name.is_empty()&&!HOOKS.contains(&q.hook_name.as_str()))||
            (q.explicitly_read_hook&&q.hook_name.is_empty()){return Err(invalid())}
        let local=LocalConfigQuery{tree_id:q.tree_id.clone()};
        let raw=Box::pin(self.direct_config_records(ctx,&local,&cancel)).await?;
        let mut out=ConnectionSecurity{tree_id:q.tree_id.clone(),kind:q.kind,effective_unknown:true,cache_draft_seconds:q.cache_draft_seconds,..Default::default()};
        for (k,v) in super::config_overview::records(&raw)?{
            if include(k){out.includes+=1}
            if k==b"credential.helper"||k.starts_with(b"credential.")&&k.ends_with(b".helper"){
                out.helpers.push(helper(v,k!=b"credential.helper"));
                if out.helpers.len()>64{return Err(limited())}
            }
            if k==b"credential.usehttppath"{out.use_http_path_count+=1;out.use_http_path_true=v.eq_ignore_ascii_case(b"true")||v==b"1";}
            if k==b"core.hookspath"{out.custom_hooks_path_count+=1}
            if matches!(k,b"web.browser"|b"help.browser"){out.browser_config_count+=1;out.browser_choice=match v{
                b"firefox"=>"firefox",b"chrome"=>"chrome",b"chromium"=>"chromium",b"safari"=>"safari",b"edge"=>"edge",_=>"custom"}.into();}
            if k.starts_with(b"browser.")&&(k.ends_with(b".cmd")||k.ends_with(b".path")){out.custom_browser_count+=1;}
        }
        if matches!(q.kind,1|2|4){
            if let Ok(b)=Box::pin(self.run(None,&["--list-cmds=builtins".into()],cancel.clone())).await{
                if let Ok(s)=std::str::from_utf8(&b){out.capability_list_observed=s.lines().any(|v|v=="log");out.cache_builtin=s.lines().any(|v|v=="credential-cache");out.store_builtin=s.lines().any(|v|v=="credential-store");}
            }
        }
        if q.kind==3{
            if out.custom_hooks_path_count!=0||out.includes!=0{out.selected_hook_state="effective_path_unknown".into();}
            else{
                let p=PathBuf::from(&ctx.repo.git_dir);let name=q.hook_name.clone();let read=q.explicitly_read_hook;let c=cancel.clone();
                let observation=tokio::task::spawn_blocking(move||hooks(&p,&name,read,&c)).await.map_err(|_|failed())??;
                let p=PathBuf::from(&ctx.repo.git_dir);let name=q.hook_name.clone();let c=cancel.clone();
                let later=tokio::task::spawn_blocking(move||hooks(&p,&name,read,&c)).await.map_err(|_|failed())??;
                if later!=observation{return Err(failure(ErrorCode::StaleContext,"钩子已变化，请重新检测"))}
                out.hooks=observation.rows;out.selected_hook_state=observation.state;out.script_lines=observation.lines;
            }
        }
        if Box::pin(self.direct_config_records(ctx,&local,&cancel)).await?!=raw{return Err(failure(ErrorCode::StaleContext,"直接仓库配置已变化，请重新检测"))}
        if *cancel.borrow(){return Err(canceled())}
        Ok(out)
    }
}
