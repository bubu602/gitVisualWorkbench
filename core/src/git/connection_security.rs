use super::*;
use super::internal_components::{context_location,verify_head,direct_cache_scope};
use crate::pb::{ConnectionSecurityQuery,ConnectionSecurity,CredentialHelperObservation,CredentialHelperInventoryState as Inventory,HookObservation,LocalConfigQuery};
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
// Only exact simple direct choices receive a fixed bundled command name.
// Never parse a shell expression into a candidate, resolve a configured
// executable path, invoke a helper, or disclose original bytes/arguments.
fn fixed_helper_inventory_name(value:&[u8],scoped:bool)->Option<&'static str>{
    if scoped{return None;}
    match value{
        b"cache"=>Some("credential-cache"),b"osxkeychain"=>Some("credential-osxkeychain"),
        b"libsecret"=>Some("credential-libsecret"),b"wincred"=>Some("credential-wincred"),_=>None,
    }
}
fn bundled_helper_inventory(raw:&[u8])->Option<HashSet<&str>>{
    if !raw.ends_with(b"\n")||raw.len()>256*1024{return None;}
    let text=std::str::from_utf8(raw).ok()?;
    let mut commands=HashSet::new();let mut count=0;
    for line in text.lines(){
        count+=1;
        if count>8192||line.is_empty()||line.len()>128||
            !line.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'-'){return None;}
        commands.insert(line);
    }
    (commands.contains("log")&&commands.contains("credential")).then_some(commands)
}
#[cfg(test)]
mod gd164_inventory_parser_tests{
    use super::*;
    #[test]
    fn only_exact_unambiguous_direct_simple_names_and_complete_catalogue(){
        assert_eq!(fixed_helper_inventory_name(b"cache",false),Some("credential-cache"));
        assert_eq!(fixed_helper_inventory_name(b"wincred",false),Some("credential-wincred"));
        // Existing manager/core normalization is intentionally insufficient
        // to present a specific bundled command as the same selected row.
        for value in [b"manager".as_slice(),b"manager-core",b"cache --timeout=900",b"cache;echo x",b" cache",b"store",b"!echo x",b"/private/cache"]{
            assert_eq!(fixed_helper_inventory_name(value,false),None);
        }
        assert_eq!(fixed_helper_inventory_name(b"cache",true),None);
        let catalog=b"log\ncredential\ncredential-cache\ncredential-cache\n";
        let actual=bundled_helper_inventory(catalog).unwrap();assert!(actual.contains("credential-cache")&&!actual.contains("credential-wincred"));
        for raw in [b"log\ncredential".as_slice(),b"log\ncredential\n\n",b"log\ncredential\ncontains space\n",b"log\ncredential\ncredential-cache\0\n",b"log\n",b"credential\n",b"log\rcredential\n",b"log\ncredential\n\xff\n"]{
            assert!(bundled_helper_inventory(raw).is_none());
        }
    }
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
    // Only the explicitly returned GD196 scope needs the opened HEAD
    // revision in addition to the raw symbolic HEAD name. Reuse the
    // existing bounded no-follow files snapshot/parser and the private
    // fixed object view; never run a Git command in source cwd/config.
    async fn selected_cache_head(&self,ctx:&Context,tree:&str,c:&Cancel)->Result<Vec<u8>>{
        let stale=||failure(ErrorCode::StaleContext,"HEAD 已变化，请重新打开");
        context_location(ctx,tree)?;
        let(root,objects)=super::commit_note::paths(ctx,tree)?;
        if !ctx.repo.head_oid.is_empty(){
            super::commit_note::strict_oid(ctx.repo.head_oid.as_bytes(),ctx.oid_len).map_err(|_|stale())?;
            let view=self.fixed_object_view(ctx,&objects,c).await?;
            let args=["cat-file".to_owned(),"-t".to_owned(),ctx.repo.head_oid.clone()];
            let(code,raw)=self.run_child(self.command(Some(view.path()),&args),None,c.clone(),Duration::from_secs(12),true,None,128).await?;
            if code!=Some(0)||raw!=b"commit\n"{return Err(stale());}
        }
        let snapshot=super::ref_diagnostics::capture(&root,c)?;
        let head=snapshot.get("HEAD").ok_or_else(stale)?;verify_head(ctx,head)?;
        let refs=super::ref_diagnostics::refs(&snapshot,ctx.oid_len)?;
        if ctx.head_ref_raw.is_empty(){
            if ctx.repo.head_oid.is_empty(){return Err(stale());}
            let value=super::commit_note::strict_oid(head.strip_suffix(b"\n").unwrap_or(head),ctx.oid_len).map_err(|_|stale())?;
            if value!=ctx.repo.head_oid{return Err(stale());}
        }else{
            if !ctx.head_ref_raw.starts_with("refs/heads/")||refs.keys().any(|n|n!=&ctx.head_ref_raw&&n.to_lowercase()==ctx.head_ref_raw.to_lowercase()){return Err(stale());}
            match refs.get(&ctx.head_ref_raw){
                Some(r)if r.state=="direct"&&!r.oid.is_empty()&&r.oid==ctx.repo.head_oid=>(),
                None if ctx.repo.head_oid.is_empty()=>(),
                _=>return Err(stale()),
            }
        }
        context_location(ctx,tree)?;
        if *c.borrow(){return Err(canceled());}
        Ok(head.clone())
    }
    pub async fn connection_security(&self,ctx:&Context,q:&ConnectionSecurityQuery,cancel:Cancel)->Result<ConnectionSecurity>{
        if !(1..=4).contains(&q.kind)||q.cache_draft_seconds>604800||(q.kind!=2&&q.cache_draft_seconds!=0)||
            (q.kind!=3&&(!q.hook_name.is_empty()||q.explicitly_read_hook))||
            (!q.hook_name.is_empty()&&!HOOKS.contains(&q.hook_name.as_str()))||
            (q.explicitly_read_hook&&q.hook_name.is_empty())||
            (q.verify_component_cache_scope&&(q.kind!=2||q.cache_draft_seconds==0)){return Err(invalid())}
        let initial_head=if q.verify_component_cache_scope{
            Some(Box::pin(self.selected_cache_head(ctx,&q.tree_id,&cancel)).await?)
        }else{None};
        // New GD164 inventory is deliberately Linux physical-scope only.
        // Existing unbound credential/cache observations remain unchanged
        // everywhere, including when this optional observation is unavailable.
        let inventory_identity=if cfg!(target_os="linux")&&q.kind==1&&!ctx.repo.bare{
            ctx.opened_identity.filter(|id|id[0]!=id[1]&&id[1]==id[2]&&repository_identity(&ctx.repo).ok()==Some(*id))
        }else{None};
        let local=LocalConfigQuery{tree_id:q.tree_id.clone()};
        let stale=||failure(ErrorCode::StaleContext,"直接仓库配置或身份已变化，请重新检测");
        let (raw,inventory_seal)=if let Some(identity)=inventory_identity{
            let (raw,seal)=Box::pin(self.direct_config_records_observed(ctx,&local,&cancel)).await?;
            if !seal.1.matches_fixed_local_config_root(identity[1]){return Err(stale());}
            (raw,Some(seal))
        }else{(Box::pin(self.direct_config_records(ctx,&local,&cancel)).await?,None)};
        let mut out=ConnectionSecurity{tree_id:q.tree_id.clone(),kind:q.kind,effective_unknown:true,cache_draft_seconds:q.cache_draft_seconds,..Default::default()};
        let rows=super::config_overview::records(&raw)?;
        if q.verify_component_cache_scope{
            // No sources outside the already supported files metadata
            // namespace are interpreted, even if a config hint changed.
            let backends=rows.iter().filter(|(k,_)|*k==b"extensions.refstorage".as_slice()).map(|(_,v)|*v).collect::<Vec<_>>();
            if !backends.is_empty()&&(backends.len()!=1||backends[0]!=b"files"){return Err(unsupported());}
            out.component_cache_scope=Some(direct_cache_scope(&rows));
        }
        let mut fixed_inventory_names=Vec::new();
        for (k,v) in rows{
            if include(k){out.includes+=1}
            if k==b"credential.helper"||k.starts_with(b"credential.")&&k.ends_with(b".helper"){
                let scoped=k!=b"credential.helper";
                out.helpers.push(helper(v,scoped));
                if q.kind==1{fixed_inventory_names.push(fixed_helper_inventory_name(v,scoped));}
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
        if inventory_seal.is_some()&&fixed_inventory_names.iter().any(Option::is_some){
            // Git builtins/main only: do not scan additional PATH commands,
            // load user configuration, execute helpers or connect anywhere.
            if let Ok(scratch)=Self::private_git_cache(ctx,None){
                let args=["--list-cmds=builtins,main".to_owned()];
                // Git internally enumerates PATH even for this output
                // category. The trusted executable is an absolute path;
                // remove inherited PATH in this new inventory child only.
                let mut command=self.command(Some(scratch.path()),&args);command.env_remove("PATH").env("GIT_DIR",scratch.path());
                if let Ok((Some(0),raw))=Box::pin(self.run_child(command,None,cancel.clone(),Duration::from_secs(8),true,None,256*1024)).await{
                    if let Some(commands)=bundled_helper_inventory(&raw){
                        for (row,name) in out.helpers.iter_mut().zip(fixed_inventory_names){
                            if let Some(name)=name{
                                row.inventory_state=if commands.contains(name){Inventory::Listed as i32}else{Inventory::NotListed as i32};
                            }
                        }
                    }
                }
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
        if let (Some(identity),Some(seal))=(inventory_identity,inventory_seal){
            let (again,next)=Box::pin(self.direct_config_records_observed(ctx,&local,&cancel)).await?;
            // Exact raw records alone do not detect replacement by a new
            // same-byte inode. Include the entire existing private seal.
            if again!=raw||next!=seal||!next.1.matches_fixed_local_config_root(identity[1])||
                ctx.opened_identity!=Some(identity)||repository_identity(&ctx.repo).ok()!=Some(identity){return Err(stale());}
        }else if Box::pin(self.direct_config_records(ctx,&local,&cancel)).await?!=raw{
            return Err(failure(ErrorCode::StaleContext,"直接仓库配置已变化，请重新检测"));
        }
        if let Some(head)=initial_head{if Box::pin(self.selected_cache_head(ctx,&q.tree_id,&cancel)).await?!=head{return Err(failure(ErrorCode::StaleContext,"HEAD 已变化，请重新打开"));}}
        if *cancel.borrow(){return Err(canceled())}
        Ok(out)
    }
}
