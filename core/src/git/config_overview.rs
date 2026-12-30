//! Direct config observations: no includes, no effective config, no value disclosure.
use super::*;
use crate::pb::{LocalConfigQuery,LocalConfigOverview,RemoteConfigOverview,RemoteConfigRow};
use crate::worktree_capture::LocalConfigObservation;
use std::collections::BTreeMap;

fn is_include(key:&[u8])->bool{
    key==b"include.path"||key.starts_with(b"includeif.")&&key.ends_with(b".path")
}
fn transport(value:&[u8])->String{
    let lower=value.to_ascii_lowercase();
    let class=if lower.is_empty(){"empty"}
        else if lower.starts_with(b"https://"){"https"}
        else if lower.starts_with(b"http://"){"http"}
        else if lower.starts_with(b"ssh://")||lower.starts_with(b"git+ssh://")||lower.starts_with(b"ssh+git://"){"ssh"}
        else if lower.starts_with(b"git://"){"git"}
        else if lower.starts_with(b"file://"){"file"}
        else if lower.starts_with(b"/")||lower.starts_with(b"./")||lower.starts_with(b"../")||(lower.first().is_some_and(|b|b.is_ascii_alphabetic())&&lower.get(1)==Some(&b':')&&matches!(lower.get(2),Some(b'/'|b'\\'))){"local"}
        else {"other/unknown"};
    class.into()
}
fn name_label(raw:&[u8])->String{
    if raw.len()>120||raw.is_empty()||!raw.iter().all(|b| b.is_ascii_alphanumeric()||matches!(b,b'.'|b'_'|b'-'|b'/')){
        "[远端名称已隐藏]".into()
    }else{display(&String::from_utf8_lossy(raw),120)}
}
// Only ordinary in-place .git or bare repository layouts: no new Git
// discovery on the source, since even rev-parse reads included config.
pub(super) fn direct_context(ctx:&Context,tree_id:&str)->Result<()>{
    let stale=||failure(ErrorCode::StaleContext,"仓库位置已变化，请重新打开");
    if tree_id!=ctx.repo.tree_id{return Err(stale());}
    let root=Path::new(&ctx.repo.root);
    if root!=ctx.cwd||root.canonicalize().map_err(|_|stale())?!=root{return Err(stale());}
    let expected=if ctx.repo.bare{root.to_path_buf()}else{root.join(".git")};
    if expected!=Path::new(&ctx.repo.git_dir)||expected!=Path::new(&ctx.repo.common_dir){return Err(unsupported());}
    let md=std::fs::symlink_metadata(&expected).map_err(|_|stale())?;
    if !md.file_type().is_dir()||expected.canonicalize().map_err(|_|stale())?!=expected{return Err(stale());}
    Ok(())
}
impl Git{
    async fn direct_config_records(&self,ctx:&Context,q:&LocalConfigQuery,cancel:&Cancel)->Result<Vec<u8>>{
        direct_context(ctx,&q.tree_id)?;
        let git_dir=PathBuf::from(&ctx.repo.git_dir);let common=PathBuf::from(&ctx.repo.common_dir);
        let worker=cancel.clone();
        let observed=tokio::task::spawn_blocking(move||LocalConfigObservation::capture(&git_dir,&common,&worker)).await.map_err(|_|failed())??;
        let scratch=Self::private_git_cache(ctx,None)?;
        let source=observed.bytes()?;
        let limit=crate::worktree_policy::MAX_CONFIG_BYTES;
        if source.len()>limit{return Err(limited());}
        if source.contains(&0){return Err(unsupported());}
        let args=["config","--file","-","--no-includes","--null","--list"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let mut command=self.command(Some(scratch.path()),&args);command.env("GIT_DIR",scratch.path());
        let (code,records)=self.run_child(command,Some(source.to_vec()),cancel.clone(),Duration::from_secs(15),true,None,limit).await?;
        if code!=Some(0){return Err(unsupported());}
        let worker=cancel.clone();
        tokio::task::spawn_blocking(move||observed.recheck(&worker)).await.map_err(|_|failed())??;
        direct_context(ctx,&q.tree_id)?;
        if *cancel.borrow(){return Err(canceled());}
        Ok(records)
    }
    pub async fn maintenance_config_overview(&self,ctx:&Context,q:&LocalConfigQuery,cancel:Cancel)->Result<crate::pb::MaintenanceConfigOverview>{
        let raw=self.direct_config_records(ctx,q,&cancel).await?;
        let mut result=crate::pb::MaintenanceConfigOverview{tree_id:q.tree_id.clone(),..Default::default()};
        let mut registrations=std::collections::BTreeSet::new();
        for (key,value) in records(&raw)?{
            match key {
                b"maintenance.repo"=>{result.registration_count+=1;if value.is_empty(){result.empty_registration_count+=1;}else if !registrations.insert(value){result.duplicate_registration_count+=1;}},
                b"maintenance.auto"=>result.auto_count+=1,
                b"maintenance.strategy"=>result.strategy_count+=1,
                key if key.starts_with(b"maintenance.")=>result.task_setting_count+=1,
                key if is_include(key)=>result.include_count+=1,
                _=>{}
            }
        }
        Ok(result)
    }
    pub async fn local_config_overview(&self,ctx:&Context,q:&LocalConfigQuery,cancel:Cancel)->Result<LocalConfigOverview>{
        let raw=self.direct_config_records(ctx,q,&cancel).await?;
        let mut result=LocalConfigOverview{tree_id:q.tree_id.clone(),..Default::default()};
        for (key,value) in records(&raw)?{
            match key{
                b"user.name"=>{result.name_count+=1;result.name_nonempty|=!value.is_empty();}
                b"user.email"=>{result.email_count+=1;result.email_nonempty|=!value.is_empty();}
                b"commit.gpgsign"|b"tag.gpgsign"=>result.signing_count+=1,
                b"user.signingkey"=>result.signing_key_count+=1,
                b"gpg.program"|b"gpg.openpgp.program"|b"gpg.x509.program"|b"gpg.ssh.program"|b"gpg.ssh.allowedsignersfile"|b"gpg.ssh.revocationfile"=>result.signer_program_count+=1,
                b"core.hookspath"=>result.hooks_path_count+=1,
                b"extensions.worktreeconfig"=>result.worktree_config_count+=1,
                key if is_include(key)=>result.include_count+=1,
                _=>{}
            }
        }
        Ok(result)
    }

    pub async fn alias_config_overview(&self,ctx:&Context,q:&LocalConfigQuery,cancel:Cancel)->Result<crate::pb::AliasConfigOverview>{
        use crate::pb::{AliasConfigOverview,AliasConfigRow};
        let raw=self.direct_config_records(ctx,q,&cancel).await?;
        let mut result=AliasConfigOverview{tree_id:q.tree_id.clone(),..Default::default()};
        let mut groups=BTreeMap::<Vec<u8>,AliasConfigRow>::new();
        for (key,value) in records(&raw)?{
            if is_include(key){result.include_count+=1;}
            let Some(name)=key.strip_prefix(b"alias.") else{continue};
            let row=groups.entry(name.to_vec()).or_insert_with(||{
                let safe=!name.is_empty() && name.len()<=64 && name.iter().all(|b| b.is_ascii_alphanumeric()||matches!(b,b'_'|b'-'));
                AliasConfigRow{display_name:if safe {String::from_utf8_lossy(name).into_owned()}else{"[名称已隐藏]".into()},..Default::default()}
            });
            row.definitions+=1;
            if value.is_empty(){row.empty_count+=1;}
            else if value.first()==Some(&b'!'){row.shell_like_count+=1;}
            if groups.len()>100{return Err(limited());}
        }
        result.aliases=groups.into_values().collect();
        Ok(result)
    }
    pub async fn remote_config_overview(&self,ctx:&Context,q:&LocalConfigQuery,cancel:Cancel)->Result<RemoteConfigOverview>{
        let raw=self.direct_config_records(ctx,q,&cancel).await?;
        let mut result=RemoteConfigOverview{tree_id:q.tree_id.clone(),..Default::default()};
        let mut remotes=BTreeMap::<Vec<u8>,RemoteConfigRow>::new();
        for (key,value) in records(&raw)?{
            if is_include(key){result.include_count+=1;}
            if key.starts_with(b"url.")&&(key.ends_with(b".insteadof")||key.ends_with(b".pushinsteadof")){result.rewrite_rules_present=true;}
            let Some(rest)=key.strip_prefix(b"remote.")else{continue};
            let Some(last)=rest.iter().rposition(|b|*b==b'.')else{continue};
            let (name,field)=rest.split_at(last);
            if name.is_empty(){continue;}
            let row=remotes.entry(name.to_vec()).or_insert_with(||RemoteConfigRow{display_name:name_label(name),..Default::default()});
            match field{
                b".url"=>{row.fetch_url_count+=1;let kind=transport(value);if !row.fetch_transports.contains(&kind){row.fetch_transports.push(kind);}}
                b".pushurl"=>{row.push_url_count+=1;let kind=transport(value);if !row.push_transports.contains(&kind){row.push_transports.push(kind);}}
                b".fetch"=>row.fetch_refspec_count+=1,
                b".push"=>row.push_refspec_count+=1,
                _=>{}
            }
            if remotes.len()>100{return Err(limited());}
        }
        result.remotes=remotes.into_values().collect();
        Ok(result)
    }
}
fn records(raw:&[u8])->Result<Vec<(&[u8],&[u8])>>{
    if raw.is_empty(){return Ok(vec![]);}
    let body=raw.strip_suffix(&[0]).ok_or_else(failed)?;
    let mut parsed=Vec::new();
    for item in body.split(|b|*b==0){
        let mut parts=item.splitn(2,|b|*b==b'\n');
        let key=parts.next().filter(|k|!k.is_empty()).ok_or_else(failed)?;
        let value=parts.next().unwrap_or_default();
        parsed.push((key,value));
        if parsed.len()>1024{return Err(limited());}
    }
    Ok(parsed)
}
