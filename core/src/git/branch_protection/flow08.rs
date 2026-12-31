//! FLOW-08 read-only composition. Exact detached local-head containment and
//! separate local branch occupancy review; no source ref or checkout writes.
use super::*;
use crate::pb::{Flow08ReviewQuery,Flow08Review,Flow08Commit,WorktreeListQuery};
use std::collections::{BTreeMap,BTreeSet};
const MAX_COMMITS:usize=500;
const MAX_TAGS:usize=200;
fn moved()->Failure{failure(ErrorCode::StaleContext,"HEAD、引用或工作树登记已变化；请重新读取")}
impl Git{
    async fn flow08_tags(&self,ctx:&Context,c:&Cancel)->Result<BTreeMap<String,String>>{
        let args=["for-each-ref","--format=%(refname)%00%(objectname)","refs/tags/"].map(str::to_owned);
        let(code,raw)=self.run_child(self.command(Some(&ctx.cwd),&args),None,c.clone(),Duration::from_secs(10),true,None,128*1024).await?;
        if code!=Some(0){return Err(failed());}
        let mut tags=BTreeMap::new();if raw.is_empty(){return Ok(tags);}
        for row in raw.strip_suffix(b"\n").ok_or_else(failed)?.split(|b|*b==b'\n'){
            let fields=std::str::from_utf8(row).map_err(|_|unsupported())?.split('\0').collect::<Vec<_>>();
            if fields.len()!=2||!fields[0].strip_prefix("refs/tags/").is_some_and(name_ok)||!is_oid(fields[1],ctx.oid_len)||tags.len()>=MAX_TAGS{return Err(unsupported());}
            if tags.insert(fields[0].into(),fields[1].into()).is_some(){return Err(failed());}
        }
        Ok(tags)
    }
    async fn flow08_tag_commits(&self,ctx:&Context,dir:&Path,tags:&BTreeMap<String,String>,c:&Cancel)->Result<BTreeSet<String>>{
        let mut tips=BTreeSet::new();
        for target in tags.values().collect::<BTreeSet<_>>(){
            let typ=line(&self.query(dir,&["cat-file","-t",target],c).await?)?;
            let peeled=match typ.as_str(){
                "commit"=>target.clone(),
                "blob"|"tree"=>continue,
                "tag"=>{
                    let spec=format!("{target}^{{}}");let oid=line(&self.query(dir,&["rev-parse","--verify",&spec],c).await?)?;
                    if !is_oid(&oid,ctx.oid_len){return Err(unsupported());}
                    let ty=line(&self.query(dir,&["cat-file","-t",&oid],c).await?)?;
                    match ty.as_str(){"commit"=>oid,"blob"|"tree"=>continue,_=>return Err(unsupported())}
                },
                _=>return Err(unsupported()),
            };
            tips.insert(peeled);
        }Ok(tips)
    }
    async fn flow08_not_contained(&self,ctx:&Context,dir:&Path,excluded:&BTreeSet<String>,c:&Cancel)->Result<Vec<String>>{
        // Fixed full OIDs only, no arbitrary ref or revision expression.
        if excluded.len()>600||excluded.iter().any(|id|!is_oid(id,ctx.oid_len)){return Err(limited());}
        let mut args=vec!["rev-list".into(),"--topo-order".into(),format!("--max-count={}",MAX_COMMITS+1),ctx.repo.head_oid.clone()];
        if !excluded.is_empty(){args.push("--not".into());args.extend(excluded.iter().cloned());}
        args.push("--".into());
        let(code,raw)=self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(15),true,None,64*1024).await?;
        if code!=Some(0){return Err(failed());}
        let mut result=Vec::new();let mut seen=BTreeSet::new();
        if raw.is_empty(){return Ok(result);}
        for row in raw.strip_suffix(b"\n").ok_or_else(failed)?.split(|b|*b==b'\n'){
            let oid=std::str::from_utf8(row).map_err(|_|failed())?;
            if !is_oid(oid,ctx.oid_len)||!seen.insert(oid){return Err(failed());}
            if result.len()>=MAX_COMMITS{return Err(failure(ErrorCode::ResourceLimit,"待核查提交超过 500 个；不能声称完整计数"));}
            result.push(oid.into());
        }Ok(result)
    }
    pub async fn flow08_review(&self,ctx:&Context,q:&Flow08ReviewQuery,c:Cancel)->Result<Flow08Review>{
        if q.tree_id!=ctx.repo.tree_id||q.expected_head_oid!=ctx.repo.head_oid{return Err(moved());}
        if !is_oid(&q.expected_head_oid,ctx.oid_len)||(!q.preserve_branch.is_empty()&&!name_ok(&q.preserve_branch))||
            (!q.inspect_branch.is_empty()&&(!name_ok(&q.inspect_branch)||!is_oid(&q.expected_branch_oid,ctx.oid_len)))||
            (q.inspect_branch.is_empty()&&!q.expected_branch_oid.is_empty()){return Err(invalid());}
        let detached=ctx.head_ref_raw.is_empty();
        if !detached&&!q.preserve_branch.is_empty(){return Err(invalid());}
        self.check_context(ctx,&q.tree_id,&c).await?;self.verify_staged_head(ctx,&c).await?;
        let identity=preview_context_identity(ctx)?;if ctx.opened_identity!=Some(identity){return Err(moved());}
        super::super::fixed_graph::graph_layout(ctx)?;self.graph_shallow_guard(ctx,&c).await?;self.reset_guard(ctx,&c).await?;
        let config=Box::pin(self.draft_config(ctx,&c)).await?;
        let refs=Box::pin(self.protection_refs(&ctx.cwd,ctx.oid_len,&c)).await?;
        let tags=Box::pin(self.flow08_tags(ctx,&c)).await?;
        let wq=WorktreeListQuery{tree_id:q.tree_id.clone(),..Default::default()};let worktrees=Box::pin(self.worktree_list(ctx,&wq,c.clone())).await?;
        if worktrees.truncated||worktrees.entries.iter().filter(|w|w.current_path).count()!=1{return Err(unsupported());}
        let current=worktrees.entries.iter().find(|w|w.current_path).ok_or_else(moved)?;
        if current.head_oid!=ctx.repo.head_oid||current.branch!=ctx.head_ref_raw||current.detached!=detached||current.bare||current.unborn{return Err(moved());}
        let scratch=Box::pin(self.private_object_view(ctx,&c)).await?;let dir=scratch.path();
        let local=refs.iter().filter(|(name,_)|name.starts_with("refs/heads/")).map(|(_,v)|v.0.clone()).collect::<BTreeSet<_>>();
        let remote=refs.iter().filter(|(name,_)|name.starts_with("refs/remotes/")).map(|(_,v)|v.0.clone()).collect::<BTreeSet<_>>();
        let tags_commits=Box::pin(self.flow08_tag_commits(ctx,dir,&tags,&c)).await?;
        let related=worktrees.entries.iter().filter(|w|!w.current_path&&!w.bare&&!w.unborn).map(|w|w.head_oid.clone()).collect::<BTreeSet<_>>();
        // Every branch/worktree tip must be a valid complete commit. A
        // broken, pruned/damaged object view is not reported as uncontained.
        let all=local.union(&remote).cloned().chain(related.iter().cloned()).chain(std::iter::once(ctx.repo.head_oid.clone())).collect::<BTreeSet<_>>();
        let input=all.iter().map(|id|format!("{id}\n")).collect::<String>();let expected=all.iter().map(|id|format!("{id} commit\n")).collect::<String>();
        let(code,raw)=self.run_input(Some(dir),&["cat-file".into(),"--batch-check=%(objectname) %(objecttype)".into()],Some(input.into_bytes()),c.clone()).await?;
        if code!=Some(0)||raw!=expected.as_bytes(){return Err(unsupported());}
        let local_only=Box::pin(self.flow08_not_contained(ctx,dir,&local,&c)).await?;
        let local_set=local_only.iter().cloned().collect::<BTreeSet<_>>();
        if !detached&&!local_set.is_empty(){return Err(moved());}
        let mut remaining=Vec::new();
        for other in [&remote,&tags_commits,&related]{
            let excluded=local.union(other).cloned().collect::<BTreeSet<_>>();
            let v=Box::pin(self.flow08_not_contained(ctx,dir,&excluded,&c)).await?.into_iter().collect::<BTreeSet<_>>();
            if !v.is_subset(&local_set){return Err(moved());}remaining.push(v);
        }
        let commits=local_only.into_iter().map(|oid|Flow08Commit{remote_tracking_contains:!remaining[0].contains(&oid),tag_contains:!remaining[1].contains(&oid),
            other_worktree_contains:!remaining[2].contains(&oid),oid}).collect::<Vec<_>>();
        let uncontained_observed=commits.iter().filter(|r|!r.remote_tracking_contains&&!r.tag_contains&&!r.other_worktree_contains).count() as u32;
        let preserve_status=if q.preserve_branch.is_empty(){"not_requested"}else{
            let full=format!("refs/heads/{}",q.preserve_branch);
            if refs.keys().any(|n|collision(n,&full))||worktrees.entries.iter().any(|w|!w.branch.is_empty()&&collision(&w.branch,&full)){"name_collision"}else{"name_available"}
        };
        let mut result=Flow08Review{query:Some(q.clone()),current_head_oid:ctx.repo.head_oid.clone(),current_branch:ctx.head_ref_raw.clone(),detached,
            local_uncontained_count:commits.len()as u32,uncontained_observed_count:uncontained_observed,commits,preserve_status:preserve_status.into(),
            complete:true,write_allowed:false,local_branch_count:refs.keys().filter(|n|n.starts_with("refs/heads/")).count()as u32,
            remote_tracking_ref_count:refs.keys().filter(|n|n.starts_with("refs/remotes/")).count()as u32,tag_ref_count:tags.len()as u32,
            branch_status:"not_requested".into(),..Default::default()};
        if !q.inspect_branch.is_empty(){
            let full=format!("refs/heads/{}",q.inspect_branch);let(tip,sym)=refs.get(&full).ok_or_else(moved)?;
            if !sym.is_empty()||tip!=&q.expected_branch_oid{return Err(moved());}
            result.branch_tip_oid=tip.clone();
            let bases=Box::pin(self.fixed_bases(ctx,dir,&ctx.repo.head_oid,tip,&c)).await?;
            result.branch_merged_to_current=bases.len()==1&&bases[0]==*tip;
            // Exact registered raw path keys, not guessed display names.
            result.occupied_worktrees=worktrees.entries.iter().filter(|w|w.branch.eq_ignore_ascii_case(&full)).cloned().collect();
            result.branch_status=if !result.occupied_worktrees.is_empty()||ctx.head_ref_raw.eq_ignore_ascii_case(&full){"occupied"}else if !result.branch_merged_to_current{"unmerged"}else{"merged_unoccupied"}.into();
        }
        if Box::pin(self.protection_refs(&ctx.cwd,ctx.oid_len,&c)).await?!=refs||Box::pin(self.flow08_tags(ctx,&c)).await?!=tags||
            Box::pin(self.worktree_list(ctx,&wq,c.clone())).await?!=worktrees{return Err(moved());}
        self.check_context(ctx,&q.tree_id,&c).await?;self.verify_staged_head(ctx,&c).await?;self.reset_guard(ctx,&c).await?;
        self.graph_shallow_guard(ctx,&c).await?;config.recheck(&c).await?;super::super::fixed_graph::graph_layout(ctx)?;
        if preview_context_identity(ctx)?!=identity||*c.borrow(){return Err(moved());}
        if result.encoded_len()>crate::framing::MAX_FRAME-64{return Err(limited());}
        Ok(result)
    }
}
