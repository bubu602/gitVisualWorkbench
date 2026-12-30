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
// Bounded syntactic candidate review only. Do not resolve DNS, probe paths,
// inspect credential helpers, parse remote helper commands or echo an address.
fn endpoint_candidate(value:&str)->Result<String>{
    if value.is_empty()||value.len()>2048||value.trim()!=value||value.chars().any(char::is_control){return Err(invalid());}
    let class=transport(value.as_bytes());
    if matches!(class.as_str(),"https"|"http"|"ssh"|"git"|"file"){
        let Some((scheme,rest))=value.split_once("://")else{return Err(invalid());};
        if !matches!(scheme,"https"|"http"|"ssh"|"git"|"file")||value.contains('?')||value.contains('#')||value.chars().any(char::is_whitespace){return Err(invalid());}
        if class=="file" {
            // Only path-shaped file URLs, no remote host, no UNC.
            if !rest.starts_with('/')||rest.starts_with("//")||rest=="/"||rest.contains('\\'){return Err(invalid());}
        }else{
            let (host,path)=rest.split_once('/').ok_or_else(invalid)?;
            let (name,port)=match host.split_once(':'){Some((n,p))=>(n,Some(p)),None=>(host,None)};
            if name.is_empty()||name.len()>253||path.is_empty()||!name.split('.').all(|label|!label.is_empty()&&label.len()<=63&&label.as_bytes()[0].is_ascii_alphanumeric()&&label.as_bytes()[label.len()-1].is_ascii_alphanumeric()&&label.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'))||
                port.is_some_and(|p|p.is_empty()||!p.bytes().all(|b|b.is_ascii_digit())||p.parse::<u16>().ok().is_none_or(|n|n==0))||
                path.contains('\\'){return Err(invalid());}
        }
    }else if class=="local"{
        let b=value.as_bytes();
        let drive=cfg!(windows)&&b.first().is_some_and(u8::is_ascii_alphabetic)&&b.get(1)==Some(&b':')&&matches!(b.get(2),Some(b'/'|b'\\'));
        if (!value.starts_with('/')&&!drive)||value.starts_with("//")||value.starts_with("\\")||value=="/"{return Err(invalid());}
    }else{return Err(invalid());}
    Ok(class)
}
fn review_remote_name(name:&str)->bool{
    let b=name.as_bytes();!b.is_empty()&&b.len()<=64&&b[0].is_ascii_alphanumeric()&&
        b.iter().all(|c|c.is_ascii_alphanumeric()||matches!(c,b'.'|b'_'|b'-'))&&
        !name.contains("..")&&!name.ends_with('.')&&!name.ends_with(".lock")
}
fn review_branch_tail(tail:&str)->bool{
    !tail.is_empty()&&tail.len()<=180&&!tail.contains("..")&&tail.split('/').all(|p|!p.is_empty()&&!p.starts_with('.')&&!p.ends_with('.')&&!p.ends_with(".lock")&&p.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'.'|b'_'|b'-')))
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
    pub(super) async fn direct_config_records(&self,ctx:&Context,q:&LocalConfigQuery,cancel:&Cancel)->Result<Vec<u8>>{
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
    async fn remote_review_refs(&self,ctx:&Context,prefix:&str,cancel:&Cancel)->Result<Vec<u8>>{
        let args=["for-each-ref","--sort=refname","--count=101","--format=%(refname)%00%(objectname)%00%(symref)",prefix].map(str::to_owned);
        let (code,raw)=self.run_child(self.command(Some(&ctx.cwd),&args),None,cancel.clone(),Duration::from_secs(15),true,None,64*1024).await?;
        if code!=Some(0){return Err(failed());}Ok(raw)
    }
    pub async fn remote_review(&self,ctx:&Context,q:&crate::pb::RemoteReviewQuery,cancel:Cancel)->Result<crate::pb::RemoteReview>{
        use crate::pb::{RemoteReview,LocalRemoteTip,TrackingDraftQuery};
        if !review_remote_name(&q.remote_name)||!q.previously_observed_oid.is_empty()&&!is_oid(&q.previously_observed_oid,ctx.oid_len){return Err(invalid());}
        let stale=||failure(ErrorCode::StaleContext,"仓库或本地远端记录已变化，请重新核对");
        let local_q=LocalConfigQuery{tree_id:q.tree_id.clone()};
        let raw=Box::pin(self.direct_config_records(ctx,&local_q,&cancel)).await?;
        let mut out=RemoteReview{tree_id:q.tree_id.clone(),remote_name:q.remote_name.clone(),head_oid:ctx.repo.head_oid.clone(),..Default::default()};
        let remote_prefix=format!("remote.{}.",q.remote_name);
        let ref_prefix=format!("refs/remotes/{}/",q.remote_name);
        let canonical=format!("refs/heads/*:{}*",ref_prefix);
        let forced=format!("+{canonical}");
        let mut found=false;let mut conventional=false;let mut overlapping_namespace=false;
        let mut deps=BTreeMap::<Vec<u8>,Vec<&[u8]>>::new();
        let mut merge=BTreeMap::<Vec<u8>,Vec<&[u8]>>::new();
        for (key,val) in records(&raw)? {
            if is_include(key){out.include_count+=1;}
            if key.starts_with(b"url.")&&(key.ends_with(b".insteadof")||key.ends_with(b".pushinsteadof")){out.rewrite_rules_present=true;}
            if key.starts_with(format!("remote.{}/",q.remote_name).as_bytes()){overlapping_namespace=true;}
            if let Some(field)=key.strip_prefix(remote_prefix.as_bytes()){
                found=true;match field{
                    b"url"=>out.fetch_urls+=1,b"pushurl"=>out.push_urls+=1,
                    b"fetch"=>{out.fetch_rules+=1;conventional|=val==canonical.as_bytes()||val==forced.as_bytes();},
                    b"push"=>out.push_rules+=1,_=>{}
                }
            }
            if let Some(branch)=key.strip_prefix(b"branch."){
                if let Some(n)=branch.strip_suffix(b".remote"){deps.entry(n.to_vec()).or_default().push(val);}
                if let Some(n)=branch.strip_suffix(b".merge"){merge.entry(n.to_vec()).or_default().push(val);}
            }
        }
        if !found{return Err(stale());}
        out.conventional_fetch_mapping=out.fetch_rules==1&&conventional&&!overlapping_namespace;
        for (name,values) in &deps{
            if !values.contains(&q.remote_name.as_bytes()){continue;}
            out.configured_dependency_count+=1;
            if values.len()!=1{out.dependencies_incomplete=true;}
            let full=format!("refs/heads/{}",String::from_utf8_lossy(name));
            if let Ok(name)=std::str::from_utf8(name){
                if review_branch_tail(name)&&ctx.repo.branches.iter().any(|b|b.name==full){
                    out.local_branch_dependencies.push(full);continue;
                }
            }
            out.dependencies_incomplete=true;
        }
        out.dependencies_incomplete|=ctx.repo.branches_truncated||out.include_count!=0;
        // Direct metadata remains available with external configuration; do not
        // invoke Git against that source's config for the local ref view.
        if out.include_count!=0||records(&raw)?.iter().any(|(key,_)|matches!(*key,b"extensions.worktreeconfig"|b"core.worktree")){
            out.head_oid.clear();out.snapshot_changed=!q.previously_observed_oid.is_empty();return Ok(out);
        }
        let cfg=Box::pin(self.draft_config(ctx,&cancel)).await?;
        cfg.recheck(&cancel).await?;
        if Box::pin(self.direct_config_records(ctx,&local_q,&cancel)).await?!=raw{return Err(stale());}
        Box::pin(self.check_context(ctx,&q.tree_id,&cancel)).await?;Box::pin(self.verify_staged_head(ctx,&cancel)).await?;
        let refs=Box::pin(self.remote_review_refs(ctx,&ref_prefix,&cancel)).await?;
        let mut tips=BTreeMap::<Vec<u8>,(String,bool)>::new();
        for row in refs.split(|b|*b==b'\n').filter(|row|!row.is_empty()){
            let fields=row.split(|b|*b==0).collect::<Vec<_>>();
            if fields.len()!=3||!fields[0].starts_with(ref_prefix.as_bytes())||fields[0].len()>4096{return Err(failed());}
            let oid=std::str::from_utf8(fields[1]).map_err(|_|failed())?;
            if !is_oid(oid,ctx.oid_len)||tips.insert(fields[0].to_vec(),(oid.into(),!fields[2].is_empty())).is_some(){return Err(failed());}
            if tips.len()>100{return Err(limited());}
        }
        out.refs_known=true;
        for (name,(oid,symbolic)) in &tips{
            out.tips.push(LocalRemoteTip{display_ref:display(&String::from_utf8_lossy(name),512),oid:oid.clone(),symbolic:*symbolic});
        }
        if let Some(branch)=ctx.head_ref_raw.strip_prefix("refs/heads/"){
            let exact=deps.get(branch.as_bytes()).is_some_and(|v|v.as_slice()==[q.remote_name.as_bytes()]);
            if exact&&out.conventional_fetch_mapping{
                if let Some(values)=merge.get(branch.as_bytes()){
                    if values.len()==1{
                        if let Some(tail)=values[0].strip_prefix(b"refs/heads/").and_then(|v|std::str::from_utf8(v).ok()).filter(|v|review_branch_tail(v)){
                            let target=format!("{ref_prefix}{tail}");
                            out.upstream_ref=target.clone();
                            if let Some((oid,false))=tips.get(target.as_bytes()){
                                out.observed_upstream_oid=oid.clone();
                                if !ctx.repo.head_oid.is_empty()&&!ctx.repo.shallow&&target.len()<=255&&!target.ends_with("/HEAD"){
                                    let rq=TrackingDraftQuery{tree_id:q.tree_id.clone(),local_oid:ctx.repo.head_oid.clone(),remote_ref:target};
                                    // Run this existing heavy graph worker as a separate Tokio task.
                                    // Await it fully with the same cancellation watch and owned pinned context;
                                    // nesting its private-object future inside this worker overflows debug stacks.
                                    let graph_git=self.clone();let graph_ctx=ctx.clone();let graph_cancel=cancel.clone();
                                    let graph=tokio::spawn(async move{Box::pin(graph_git.tracking_draft(&graph_ctx,&rq,graph_cancel)).await}).await.map_err(|_|failed())?;
                                    match graph {
                                        Ok(graph)=>{if graph.observed_remote_oid!=*oid{return Err(stale());}out.graph_known=true;out.ahead=graph.ahead;out.behind=graph.behind;out.merge_base_oid=graph.merge_base_oid;},
                                        Err(e) if e.code==ErrorCode::Unsupported as i32=>{},
                                        Err(e)=>return Err(e)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        out.snapshot_changed=!q.previously_observed_oid.is_empty()&&q.previously_observed_oid!=out.observed_upstream_oid;
        if Box::pin(self.remote_review_refs(ctx,&ref_prefix,&cancel)).await?!=refs{return Err(stale());}
        Box::pin(self.verify_staged_head(ctx,&cancel)).await?;Box::pin(self.check_context(ctx,&q.tree_id,&cancel)).await?;
        cfg.recheck(&cancel).await?;
        if Box::pin(self.direct_config_records(ctx,&local_q,&cancel)).await?!=raw{return Err(stale());}
        Ok(out)
    }
    pub async fn remote_endpoint_draft(&self,ctx:&Context,q:&crate::pb::RemoteEndpointDraftQuery,cancel:Cancel)->Result<crate::pb::RemoteEndpointDraft>{
        use crate::pb::RemoteEndpointDraft;
        if !review_remote_name(&q.remote_name){return Err(invalid());}
        let candidate_transport=match q.operation{
            1|2=>endpoint_candidate(&q.candidate)?,
            3|4 if q.candidate.is_empty()=>String::new(),
            _=>return Err(invalid())
        };
        let raw=self.direct_config_records(ctx,&LocalConfigQuery{tree_id:q.tree_id.clone()},&cancel).await?;
        let prefix=format!("remote.{}.",q.remote_name);
        let mut dependencies=BTreeMap::<Vec<u8>,Vec<&[u8]>>::new();
        let mut out=RemoteEndpointDraft{tree_id:q.tree_id.clone(),remote_name:q.remote_name.clone(),operation:q.operation,candidate_transport,..Default::default()};
        for (key,val) in records(&raw)?{
            if is_include(key){out.include_count+=1;}
            if key.starts_with(b"url.")&&(key.ends_with(b".insteadof")||key.ends_with(b".pushinsteadof")){out.rewrite_rules_present=true;}
            if let Some(field)=key.strip_prefix(prefix.as_bytes()){
                out.direct_remote_keys+=1;
                match field{b"url"=>out.direct_fetch_count+=1,b"pushurl"=>out.direct_push_count+=1,b"fetch"=>out.direct_fetch_rules+=1,b"push"=>out.direct_push_rules+=1,_=>{}}
            }
            if let Some(name)=key.strip_prefix(b"branch.").and_then(|b|b.strip_suffix(b".remote")){
                dependencies.entry(name.to_vec()).or_default().push(val);
            }
        }
        if out.direct_remote_keys==0{return Err(failure(ErrorCode::StaleContext,"指定远端已不存在于直接配置，请重新选择"));}
        for (name,values) in dependencies{
            if values.contains(&q.remote_name.as_bytes()){
                out.configured_branch_dependencies+=1;
                let exact=std::str::from_utf8(&name).ok().filter(|s|review_branch_tail(s)).is_some_and(|n|ctx.repo.branches.iter().any(|b|b.name==format!("refs/heads/{n}")));
                out.dependencies_incomplete|=values.len()!=1||!exact;
            }
        }
        out.dependencies_incomplete|=ctx.repo.branches_truncated||out.include_count!=0;
        out.planned_fetch_count=match q.operation{1=>1,4=>0,_=>out.direct_fetch_count};
        out.planned_push_count=match q.operation{2=>1,3|4=>0,_=>out.direct_push_count};
        Ok(out)
    }
    pub async fn config_draft(&self,ctx:&Context,q:&crate::pb::ConfigDraftQuery,cancel:Cancel)->Result<crate::pb::ConfigDraftPreview>{
        use crate::pb::ConfigDraftPreview;
        let key=match q.target{
            1=>"pull.rebase".into(),2=>"user.name".into(),3=>"user.email".into(),4=>"commit.gpgsign".into(),
            5=>{
                let b=q.alias_name.as_bytes();
                if b.is_empty()||b.len()>64||!b[0].is_ascii_alphabetic()||!b.iter().all(|c|c.is_ascii_alphanumeric()||*c==b'-'){return Err(invalid());}
                format!("alias.{}",q.alias_name.to_ascii_lowercase())
            },
            _=>return Err(invalid())
        };
        if q.target!=5&&!q.alias_name.is_empty(){return Err(invalid());}
        let candidate=&q.candidate;
        if candidate.len()>1024||candidate.chars().any(char::is_control)||q.remove&&!candidate.is_empty(){return Err(invalid());}
        if !q.remove {
            if candidate.trim().is_empty(){return Err(invalid());}
            if matches!(q.target,1|4)&&!matches!(candidate.as_str(),"true"|"false"){return Err(invalid());}
            if q.target==3 {
                let Some((local,domain))=candidate.split_once('@')else{return Err(invalid());};
                if local.is_empty()||domain.is_empty()||domain.contains('@')||candidate.chars().any(char::is_whitespace){return Err(invalid());}
            }
        }
        let raw=self.direct_config_records(ctx,&LocalConfigQuery{tree_id:q.tree_id.clone()},&cancel).await?;
        let entries=records(&raw)?;
        let mut out=ConfigDraftPreview{tree_id:q.tree_id.clone(),target:q.target,remove:q.remove,planned_count:u32::from(!q.remove),..Default::default()};
        let mut aliases=BTreeMap::<Vec<u8>,Vec<&[u8]>>::new();
        for (k,v) in entries {
            if k==key.as_bytes(){out.current_count+=1;if v.is_empty(){out.current_empty_count+=1;}}
            if is_include(k){out.include_count+=1;}
            if q.target==5 {
                if let Some(n)=k.strip_prefix(b"alias."){aliases.entry(n.to_vec()).or_default().push(v);}
            }
        }
        if q.target==5&&!q.remove{
            // Only recognize simple unquoted command heads. This is a risk hint,
            // never an expansion parser, command invocation or execution grant.
            let mut value=candidate.as_bytes();let mut seen=std::collections::BTreeSet::new();
            seen.insert(q.alias_name.to_ascii_lowercase().into_bytes());
            out.alias_expansion_unknown=out.include_count!=0;
            for depth in 0..1024{
                if depth==1023{out.alias_expansion_unknown=true;}
                let value_trim=value.iter().position(|b|!b.is_ascii_whitespace()).map(|i|&value[i..]).unwrap_or_default();
                if value_trim.starts_with(b"!"){out.alias_shell_like=true;break;}
                let head=value_trim.split(|b|b.is_ascii_whitespace()).next().unwrap_or_default().to_ascii_lowercase();
                if head.is_empty()||!head.iter().all(|b|b.is_ascii_alphanumeric()||*b==b'-'){out.alias_expansion_unknown=true;break;}
                if !seen.insert(head.clone()){out.alias_cycle_possible=true;break;}
                if let Some(values)=aliases.get(&head){
                    if values.len()!=1{out.alias_expansion_unknown=true;break;}
                    value=values[0];
                }else{
                    if !matches!(head.as_slice(),b"log"|b"status"|b"show"|b"diff"|b"branch"){out.alias_expansion_unknown=true;}
                    break;
                }
            }
        }
        Ok(out)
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
pub(super) fn records(raw:&[u8])->Result<Vec<(&[u8],&[u8])>>{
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
