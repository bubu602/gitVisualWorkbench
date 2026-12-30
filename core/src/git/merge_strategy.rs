//! Explicit fixed-tree strategy reviews, private synthetic two-parent commits
//! only. No native octopus/recursive equivalence claim or any source mutation.
use super::*;
use crate::pb::{MergeStrategyQuery,MergeStrategyResult,MergeStrategyStep,MergeStrategyMode as Mode};
use super::merge_preview::{tree_budget,parse_simulation,parse_changes,scratch_budget,INPUT_MAX,DISK_MIN};
impl Git {
    pub async fn merge_strategy(&self,ctx:&Context,q:&MergeStrategyQuery,c:Cancel)->Result<MergeStrategyResult>{
        let mode=Mode::try_from(q.mode).map_err(|_|invalid())?;
        let known=|id:&str|is_oid(id,ctx.oid_len)&&(id==ctx.repo.head_oid||ctx.repo.branches.iter().any(|b|b.oid==id));
        let mut unique=HashSet::new();
        if mode==Mode::MergeStrategyUnspecified||!known(&q.target_oid)||q.source_oids.is_empty()||q.source_oids.len()>3||
           q.source_oids.iter().any(|x|!known(x)||x==&q.target_oid||!unique.insert(x))||
           (mode!=Mode::MergeStrategyOrderedTwoHead&&q.source_oids.len()!=1)||
           (mode!=Mode::MergeStrategySubtreeExplicit&&!q.subtree_prefix.is_empty())||
           (mode==Mode::MergeStrategySubtreeExplicit&&(!super::content_search::valid_path(q.subtree_prefix.as_bytes())||q.subtree_prefix.starts_with('-')||q.subtree_prefix.chars().any(char::is_control))){return Err(invalid());}
        self.check_context(ctx,&q.tree_id,&c).await?;super::fixed_graph::graph_layout(ctx)?;
        let cfg=Box::pin(self.draft_config(ctx,&c)).await?;self.graph_shallow_guard(ctx,&c).await?;
        let scratch=Box::pin(self.private_object_view(ctx,&c)).await?;let dir=scratch.path();
        if fs2::available_space(dir).map_err(|_|failed())?<DISK_MIN{return Err(limited());}
        let mut result=MergeStrategyResult{query:Some(q.clone()),policy:match mode{
            Mode::MergeStrategyOrt=>"native_merge_tree_two_head",Mode::MergeStrategyKeepTargetTree=>"keep_target_tree_no_ff_parent_preview",
            Mode::MergeStrategyOrderedTwoHead=>"ordered_private_two_parent_steps_not_octopus",Mode::MergeStrategySubtreeExplicit=>"explicit_native_subtree_option",
            Mode::MergeStrategyRecursiveCompatibility=>"recursive_compatibility_unverified_no_substitution",_=>return Err(invalid())
        }.into(),..Default::default()};
        if mode==Mode::MergeStrategyRecursiveCompatibility{
            // A deliberately invalid fixed strategy name makes Git report
            // available identifiers before any merge. Never pass user args or
            // expose arbitrary diagnostic output, and don't assert equivalence.
            // Git requires a worktree even for this help path. Supply an
            // empty directory within the disposable lease, never a checkout.
            let worktree=dir.join("review-worktree");std::fs::create_dir(&worktree).map_err(|_|failed())?;
            let args=["--git-dir=.","--work-tree=review-worktree","-c","core.bare=false","merge","-s","help"].map(str::to_owned);
            let (code,_,err)=Box::pin(self.run_child_diagnostic(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(8),true,None,4096,true)).await?;
            let recognized=code!=Some(0)&&std::str::from_utf8(&err).ok().and_then(|txt|txt.lines().find_map(|line|line.strip_prefix("Available strategies are: "))).is_some_and(|list|list.trim_end_matches('.').split_ascii_whitespace().any(|name|name=="recursive"));
            result.policy=if recognized{"recursive_name_recognized_no_equivalence"}else{"recursive_name_not_confirmed_no_substitution"}.into();
            self.graph_shallow_guard(ctx,&c).await?;self.check_context(ctx,&q.tree_id,&c).await?;cfg.recheck(&c).await?;
            return Ok(result);
        }
        let mut current=q.target_oid.clone();
        for source in &q.source_oids{
            let bases=Box::pin(self.fixed_bases(ctx,dir,&current,source,&c)).await?;
            if bases.len()!=1{return Err(failure(ErrorCode::Unsupported,"仅支持唯一共同祖先的固定策略预演"));}
            let base=bases[0].clone();
            let mut total=0u64;let mut ids=HashSet::new();
            for oid in [&current,source,&base]{
                if !ids.insert(oid){continue;}
                let args=["ls-tree","-r","-l","-z",oid,"--"].map(str::to_owned);
                let (code,raw)=Box::pin(self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT)).await?;
                if code!=Some(0){return Err(failed());}total=total.checked_add(tree_budget(&raw,ctx.oid_len)?).ok_or_else(limited)?;if total>INPUT_MAX{return Err(limited());}
            }
            if mode==Mode::MergeStrategySubtreeExplicit{
                let args=["--literal-pathspecs","ls-tree","-z","--full-tree",&current,"--",&q.subtree_prefix].map(str::to_owned);
                let (code,raw)=self.run_status(Some(dir),&args,c.clone()).await?;
                if code!=Some(0){return Err(failed());}
                let row=raw.strip_suffix(&[0]).ok_or_else(unsupported)?;
                let (m,_,key)=super::content_search::tree_entry(row,ctx.oid_len)?;
                if m!=0o40000||key!=q.subtree_prefix.as_bytes(){return Err(unsupported());}
            }
            let head_tree=line(&self.query(dir,&["rev-parse",&format!("{current}^{{tree}}")],&c).await?)?;
            if !is_oid(&head_tree,ctx.oid_len){return Err(failed());}
            let mut step=MergeStrategyStep{target_oid:current.clone(),source_oid:source.clone(),base_oid:base.clone(),..Default::default()};
            if base==*source{
                step.status="already_contained".into();step.result_tree_oid=head_tree;result.steps.push(step);continue;
            }
            let tree=if mode==Mode::MergeStrategyKeepTargetTree{head_tree}else{
                let mut args=["merge-tree","--write-tree","--name-only","--no-messages","-z"].map(str::to_owned).to_vec();
                if mode==Mode::MergeStrategySubtreeExplicit{args.push(format!("-Xsubtree={}",q.subtree_prefix));}
                args.extend([current.clone(),source.clone()]);
                let (code,raw)=Box::pin(self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(15),true,Some(dir),OUTPUT_LIMIT)).await?;
                let (tree,entries,count)=parse_simulation(&raw,code,ctx.oid_len)?;
                if code==Some(1){step.status="conflict_stop".into();step.entries=entries;step.total=count;result.steps.push(step);break;}
                tree
            };
            scratch_budget(&dir.join("objects"))?;
            if line(&self.query(dir,&["cat-file","-t",&tree],&c).await?)?!="tree"{return Err(failed());}
            let args=["diff-tree","--no-commit-id","--name-status","-r","-z","--no-renames","--no-textconv","--no-ext-diff",&current,&tree,"--"].map(str::to_owned);
            let (code,raw)=Box::pin(self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT)).await?;
            if code!=Some(0){return Err(failed());}
            let (entries,count)=parse_changes(&raw)?;
            if mode==Mode::MergeStrategySubtreeExplicit&&(count!=entries.len() as u32||entries.iter().any(|x|!x.path_key.strip_prefix(q.subtree_prefix.as_bytes()).is_some_and(|tail|tail.starts_with(b"/")))){
                return Err(failure(ErrorCode::Unsupported,"原生子树结果无法完全证明在显式目标目录内"));
            }
            let args=["-c","commit.gpgsign=false","commit-tree",&tree,"-p",&current,"-p",source,"-m","private merge strategy preview"].map(str::to_owned);
            let mut cmd=self.command(Some(dir),&args);
            cmd.env("GIT_AUTHOR_NAME","Preview").env("GIT_AUTHOR_EMAIL","preview@example.invalid").env("GIT_COMMITTER_NAME","Preview").env("GIT_COMMITTER_EMAIL","preview@example.invalid")
                .env("GIT_AUTHOR_DATE","2000-01-01T00:00:00Z").env("GIT_COMMITTER_DATE","2000-01-01T00:00:00Z");
            let (code,raw)=Box::pin(self.run_child(cmd,None,c.clone(),Duration::from_secs(8),true,Some(dir),1024)).await?;
            if code!=Some(0){return Err(failed());}
            let commit=line(&raw)?;
            if !is_oid(&commit,ctx.oid_len)||line(&self.query(dir,&["rev-list","--parents","-n","1",&commit],&c).await?)?!=format!("{commit} {current} {source}")||
               line(&self.query(dir,&["rev-parse",&format!("{commit}^{{tree}}")],&c).await?)?!=tree{return Err(failed());}
            step.status="private_two_parent_preview".into();step.parents=vec![current.clone(),source.clone()];step.private_commit_oid=commit.clone();
            step.result_tree_oid=tree;step.total=count;step.entries=entries;result.steps.push(step);current=commit;
            scratch_budget(&dir.join("objects"))?;
        }
        result.complete=result.steps.len()==q.source_oids.len()&&result.steps.iter().all(|s|s.status!="conflict_stop");
        self.graph_shallow_guard(ctx,&c).await?;self.check_context(ctx,&q.tree_id,&c).await?;cfg.recheck(&c).await?;super::fixed_graph::graph_layout(ctx)?;
        Ok(result)
    }
}
