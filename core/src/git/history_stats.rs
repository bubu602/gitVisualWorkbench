//! Read-only history insights. Never feed user names or free-form revisions to Git.
use super::*;
use crate::pb::{ContributorGroup, ContributorQuery, ContributorStats, VersionDescription, VersionQuery};
use std::collections::BTreeMap;

impl Git {
    pub async fn contributors(&self, ctx: &Context, q: &ContributorQuery, cancel: Cancel) -> Result<ContributorStats> {
        if !(1..=100).contains(&q.sample_limit) { return Err(invalid()); }
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        let roots = history_roots(ctx, &q.scope)?;
        let mut result = ContributorStats { tree_id: q.tree_id.clone(), scope: q.scope.clone(), ..Default::default() };
        if roots.is_empty() { return Ok(result); }
        // The private alternate object view cannot preserve shallow boundaries.
        if ctx.repo.shallow || boolean(&self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],&cancel).await?)? { return Err(unsupported()); }
        let scratch = self.private_object_view(ctx, &cancel).await?;
        let mut args:Vec<String> = ["log","--no-use-mailmap","--no-notes","--no-show-signature","--no-decorate","--date-order","-z","--format=%H%x00%an"]
            .iter().map(|v|v.to_string()).collect();
        args.push(format!("--max-count={}", q.sample_limit+1)); args.extend(roots); args.push("--".into());
        let raw=self.run_index_command(scratch.path(), &args, None, cancel.clone(), None, Duration::from_secs(15)).await?;
        let body=raw.strip_suffix(&[0]).ok_or_else(failed)?;
        let fields:Vec<_>=body.split(|b|*b==0).collect();
        if fields.len()%2!=0 || fields.len()/2>q.sample_limit as usize+1 { return Err(failed()); }
        result.truncated=fields.len()/2>q.sample_limit as usize;
        let mut groups=BTreeMap::<Vec<u8>,Vec<String>>::new();
        for row in fields.chunks_exact(2).take(q.sample_limit as usize) {
            let oid=std::str::from_utf8(row[0]).map_err(|_|failed())?;
            if !is_oid(oid,ctx.oid_len) {return Err(failed());}
            groups.entry(row[1].to_vec()).or_default().push(oid.to_owned());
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
        Ok(result)
    }

    pub async fn version_description(&self, ctx:&Context, q:&VersionQuery, cancel:Cancel)->Result<VersionDescription>{
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if !is_oid(&q.oid,ctx.oid_len){return Err(invalid());}
        if line(&self.query(&ctx.cwd,&["cat-file","-t",&q.oid],&cancel).await?)?!="commit"{return Err(invalid());}
        // One bounded Git invocation: --long distinguishes a hexadecimal tag from
        // the untagged abbreviation; omit the distance/hash suffix for exact tags.
        let args=["describe","--tags","--long","--always","--abbrev=12",&q.oid].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let raw=self.run_index_command(&ctx.cwd,&args,None,cancel.clone(),None,Duration::from_secs(15)).await?;
        let out=line(&raw)?;
        let mut result=VersionDescription{tree_id:q.tree_id.clone(),oid:q.oid.clone(),..Default::default()};
        let valid_abbrev=|s:&str|s.len()>=12 && q.oid.starts_with(s);
        if valid_abbrev(&out){result.abbreviation=out;}
        else{
            let (prefix,abbrev)=out.rsplit_once("-g").ok_or_else(failed)?;
            let (tag,distance)=prefix.rsplit_once('-').ok_or_else(failed)?;
            if !valid_abbrev(abbrev)||tag.is_empty()||distance.is_empty()||!distance.bytes().all(|b|b.is_ascii_digit()){return Err(failed());}
            let text=if distance=="0"{tag}else{out.as_str()};
            if display(text,512)!=text{return Err(unsupported());}
            result.description=text.into();result.abbreviation=abbrev.into();
        }
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        Ok(result)
    }
}
