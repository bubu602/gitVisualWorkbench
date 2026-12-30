//! Read-only history insights. Never feed user names or free-form revisions to Git.
use super::*;
use crate::pb::{ContributorGroup, ContributorQuery, ContributorStats, VersionDescription, VersionQuery};
use std::collections::BTreeMap;

// Stable observation of the bounded sample and grouping membership. The
// token includes no raw identity/name, email or source configuration bytes.
fn contributor_sample_id(q:&ContributorQuery,roots:&[String],identity:[(u64,u64);3],ordered:&[String],stats:&ContributorStats)->String{
    let mut d=Sha256::new();
    let mut part=|bytes:&[u8]|{d.update((bytes.len()as u64).to_be_bytes());d.update(bytes);};
    for x in [b"gitdock-contributor-sample-v1".as_slice(),q.tree_id.as_bytes(),q.scope.as_bytes(),q.base_oid.as_bytes(),q.tip_oid.as_bytes()]{part(x);}
    part(&q.sample_limit.to_be_bytes());part(&[q.committer as u8,stats.truncated as u8]);
    for (dev,ino)in identity{part(&dev.to_be_bytes());part(&ino.to_be_bytes());}
    part(&(roots.len()as u64).to_be_bytes());for root in roots{part(root.as_bytes());}
    part(&(ordered.len()as u64).to_be_bytes());for oid in ordered{part(oid.as_bytes());}
    part(&(stats.groups.len()as u64).to_be_bytes());for group in &stats.groups{part(&(group.commit_oids.len()as u64).to_be_bytes());for oid in &group.commit_oids{part(oid.as_bytes());}}
    format!("{:x}",d.finalize())
}
fn finish_contributor_sample(q:&ContributorQuery,roots:&[String],identity:[(u64,u64);3],ordered:&[String],mut stats:ContributorStats)->Result<ContributorStats>{
    stats.sample_id=contributor_sample_id(q,roots,identity,ordered,&stats);
    if let Some(expand)=&q.expansion{
        let stale=||failure(ErrorCode::StaleContext,"贡献者样本或所选分组已变化，请重新统计");
        if expand.expected_sample_id!=stats.sample_id{return Err(stale());}
        let mut matching=stats.groups.iter().filter(|g|g.commit_oids==expand.expected_group_oids);
        let group=matching.next().ok_or_else(stale)?;if matching.next().is_some(){return Err(stale());}
        stats.expanded_group=Some(group.clone());
    }
    Ok(stats)
}

impl Git {
    pub async fn contributors(&self, ctx: &Context, q: &ContributorQuery, cancel: Cancel) -> Result<ContributorStats> {
        if !(1..=100).contains(&q.sample_limit) { return Err(invalid()); }
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        let identity=preview_context_identity(ctx)?;if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"仓库身份已变化，请重新打开"));}
        if let Some(expand)=&q.expansion{
            if !is_oid(&expand.expected_sample_id,64)||expand.expected_group_oids.is_empty()||expand.expected_group_oids.len()>q.sample_limit as usize{return Err(invalid());}
            let mut seen=HashSet::new();for oid in &expand.expected_group_oids{if !is_oid(oid,ctx.oid_len)||oid.bytes().all(|b|b==b'0')||!seen.insert(oid){return Err(invalid());}}
        }
        let range=!q.base_oid.is_empty()||!q.tip_oid.is_empty();
        if range&&(!is_oid(&q.base_oid,ctx.oid_len)||!is_oid(&q.tip_oid,ctx.oid_len)||!q.scope.is_empty()){return Err(invalid());}
        let roots = if range{vec![format!("{}..{}",q.base_oid,q.tip_oid)]}else{history_roots(ctx, &q.scope)?};
        let mut result = ContributorStats { tree_id: q.tree_id.clone(), scope: q.scope.clone(), base_oid:q.base_oid.clone(),tip_oid:q.tip_oid.clone(),committer:q.committer,sample_limit:q.sample_limit,..Default::default() };
        if roots.is_empty() { return finish_contributor_sample(q,&roots,identity,&[],result); }
        // The private alternate object view cannot preserve shallow boundaries.
        if ctx.repo.shallow || boolean(&self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],&cancel).await?)? { return Err(unsupported()); }
        super::fixed_graph::graph_layout(ctx)?;let cfg=Box::pin(self.draft_config(ctx,&cancel)).await?;
        let scratch = self.private_object_view(ctx, &cancel).await?;
        if range{
            for oid in [&q.base_oid,&q.tip_oid]{if line(&self.query(scratch.path(),&["cat-file","-t",oid],&cancel).await?)?!="commit"{return Err(invalid());}}
            let (code,_)=self.run_status(Some(scratch.path()),&["merge-base".into(),"--is-ancestor".into(),q.base_oid.clone(),q.tip_oid.clone()],cancel.clone()).await?;
            if code==Some(1){return Err(failure(ErrorCode::Unsupported,"范围起点不是终点的祖先；请选择有效顺序和共同历史"));}if code!=Some(0){return Err(failed());}
        }
        let mut args:Vec<String> = ["log","--no-use-mailmap","--no-notes","--no-show-signature","--no-decorate","--date-order","-z",if q.committer{"--format=%H%x00%cn"}else{"--format=%H%x00%an"}]
            .iter().map(|v|v.to_string()).collect();
        args.push(format!("--max-count={}", q.sample_limit+1)); args.extend(roots.iter().cloned()); args.push("--".into());
        let raw=self.run_index_command(scratch.path(), &args, None, cancel.clone(), None, Duration::from_secs(15)).await?;
        let fields:Vec<_>=if raw.is_empty(){vec![]}else{raw.strip_suffix(&[0]).ok_or_else(failed)?.split(|b|*b==0).collect()};
        if fields.len()%2!=0 || fields.len()/2>q.sample_limit as usize+1 { return Err(failed()); }
        result.truncated=fields.len()/2>q.sample_limit as usize;
        let mut groups=BTreeMap::<Vec<u8>,Vec<String>>::new();let mut ordered=Vec::new();let mut seen=HashSet::new();
        for row in fields.chunks_exact(2).take(q.sample_limit as usize) {
            let oid=std::str::from_utf8(row[0]).map_err(|_|failed())?;
            if !is_oid(oid,ctx.oid_len)||oid.bytes().all(|b|b==b'0')||!seen.insert(oid){return Err(failed());}
            ordered.push(oid.to_owned());groups.entry(row[1].to_vec()).or_default().push(oid.to_owned());
            result.sampled+=1;
        }
        for (raw, commit_oids) in groups {
            // Keep raw identity keys separate even where privacy-safe labels coincide.
            let name = if raw.contains(&b'@') { "[身份已隐藏]".into() } else { display(&String::from_utf8_lossy(&raw), 120) };
            result.groups.push(ContributorGroup{display_author:name,commit_oids});
        }
        result.groups.sort_by(|a,b| b.commit_oids.len().cmp(&a.commit_oids.len()));
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if boolean(&self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],&cancel).await?)? {
            return Err(failure(ErrorCode::StaleContext,"浅克隆边界已变化，请重新打开仓库"));
        }
        cfg.recheck(&cancel).await?;super::fixed_graph::graph_layout(ctx)?;
        if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"仓库身份已变化，请重新打开"));}
        finish_contributor_sample(q,&roots,identity,&ordered,result)
    }

    pub async fn version_description(&self, ctx:&Context, q:&VersionQuery, cancel:Cancel)->Result<VersionDescription>{
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if !is_oid(&q.oid,ctx.oid_len){return Err(invalid());}
        let identity=preview_context_identity(ctx)?;
        if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"版本描述仓库已改变，请重新打开"));}
        super::fixed_graph::graph_layout(ctx)?;let cfg=Box::pin(self.draft_config(ctx,&cancel)).await?;self.graph_shallow_guard(ctx,&cancel).await?;
        let tag_args=["for-each-ref","--count=201","--sort=refname","--format=%(refname)%00%(objectname)%00%(symref)","refs/tags"];let before=self.query(&ctx.cwd,&tag_args,&cancel).await?;if before.split(|b|*b==b'\n').filter(|v|!v.is_empty()).count()>200{return Err(limited());}
        if line(&self.query(&ctx.cwd,&["cat-file","-t",&q.oid],&cancel).await?)?!="commit"{return Err(invalid());}
        // One bounded Git invocation: --long distinguishes a hexadecimal tag from
        // the untagged abbreviation; omit the distance/hash suffix for exact tags.
        let mut args=vec!["describe","--long","--always","--abbrev=12"];if !q.annotated_only{args.push("--tags");}args.push(&q.oid);let args=args.iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let raw=self.run_index_command(&ctx.cwd,&args,None,cancel.clone(),None,Duration::from_secs(15)).await?;
        let out=line(&raw)?;
        let mut result=VersionDescription{tree_id:q.tree_id.clone(),oid:q.oid.clone(),annotated_only:q.annotated_only,force_long:q.force_long,..Default::default()};
        let valid_abbrev=|s:&str|s.len()>=12 && q.oid.starts_with(s);
        if valid_abbrev(&out){result.abbreviation=out;}
        else{
            let (prefix,abbrev)=out.rsplit_once("-g").ok_or_else(failed)?;
            let (tag,distance)=prefix.rsplit_once('-').ok_or_else(failed)?;
            if !valid_abbrev(abbrev)||tag.is_empty()||distance.is_empty()||!distance.bytes().all(|b|b.is_ascii_digit()){return Err(failed());}
            let text=if distance=="0"&&!q.force_long{tag}else{out.as_str()};
            result.tag=tag.into();result.distance=distance.parse().map_err(|_|limited())?;
            if display(text,512)!=text{return Err(unsupported());}
            result.description=text.into();result.abbreviation=abbrev.into();
        }
        if self.query(&ctx.cwd,&tag_args,&cancel).await?!=before{return Err(failure(ErrorCode::StaleContext,"标签已变化，请刷新"));}
        self.graph_shallow_guard(ctx,&cancel).await?;self.check_context(ctx,&q.tree_id,&cancel).await?;cfg.recheck(&cancel).await?;super::fixed_graph::graph_layout(ctx)?;
        if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"版本描述仓库已改变，请重新打开"));}
        Ok(result)
    }
}
