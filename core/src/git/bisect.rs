//! Endpoints are literal full commit IDs, never revspec input. Only the private
//! bare view traverses history; no native bisect state, checkout or test runner.
use super::*;
use crate::pb::{BisectDraft, BisectDraftQuery};

impl Git {
    pub async fn bisect_draft(&self, ctx: &Context, q: &BisectDraftQuery, cancel: Cancel) -> Result<BisectDraft> {
        if ctx.repo.tree_id!=q.tree_id{return Err(failure(ErrorCode::StaleContext,"工作树已切换"));}
        super::fixed_graph::graph_layout(ctx)?;let cfg=Box::pin(self.draft_config(ctx,&cancel)).await?;
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        if ctx.repo.shallow { return Err(failure(ErrorCode::Unsupported, "浅克隆不能生成二分草稿")); }
        if !is_oid(&q.good_oid, ctx.oid_len) || !is_oid(&q.bad_oid, ctx.oid_len) || q.good_oid == q.bad_oid {
            return Err(invalid());
        }
        let check = |out: Vec<u8>| -> Result<()> {
            if boolean(&out)? { Err(failure(ErrorCode::StaleContext, "浅克隆边界已变化，请重新打开仓库")) } else { Ok(()) }
        };
        check(self.query(&ctx.cwd, &["rev-parse","--is-shallow-repository"], &cancel).await?)?;
        let view = self.private_object_view(ctx, &cancel).await?;
        let dir = view.path();
        for oid in [&q.good_oid,&q.bad_oid] {
            if self.immutable_object_type(dir,oid,ctx.oid_len,&cancel).await? != "commit" { return Err(invalid()); }
        }
        let run = |args: Vec<String>| self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(15),true,None,1024);
        let (status, _) = run(vec!["merge-base".into(),"--is-ancestor".into(),q.good_oid.clone(),q.bad_oid.clone()]).await?;
        match status {
            Some(0) => (),
            Some(1) => return Err(failure(ErrorCode::Unsupported,"已知正常提交必须是已知异常提交的祖先")),
            _ => return Err(failed())
        }
        let excluded = format!("^{}",q.good_oid);
        let (status, raw) = run(vec!["rev-list".into(),"--max-count=10001".into(),"--count".into(),q.bad_oid.clone(),excluded.clone(),"--".into()]).await?;
        if status != Some(0) { return Err(failed()); }
        let count: u32 = line(&raw)?.parse().map_err(|_|failed())?;
        if count == 0 { return Err(failed()); }
        if count > 10_000 { return Err(limited()); }
        // Keep both endpoint-only follow-up choices exact: across a merge one
        // newly marked good endpoint alone may lose prior exclusions.
        let (status, merges) = run(vec!["rev-list".into(),"--max-count=1".into(),"--merges".into(),q.bad_oid.clone(),excluded.clone(),"--".into()]).await?;
        if status != Some(0) { return Err(failed()); }
        let linear = merges.is_empty();
        if !linear && !is_oid(&line(&merges)?,ctx.oid_len) { return Err(failed()); }
        let (status, raw) = run(vec!["rev-list".into(),"--bisect".into(),q.bad_oid.clone(),excluded,"--".into()]).await?;
        if status != Some(0) { return Err(failed()); }
        let mut candidate_oid = line(&raw)?;
        if !is_oid(&candidate_oid,ctx.oid_len) || candidate_oid == q.good_oid || (count == 1) != (candidate_oid == q.bad_oid) { return Err(failed()); }
        let mut range_oids=vec![];let mut possible_oids=vec![];let mut ambiguous=false;
        if !q.skipped_oids.is_empty()&&(!linear||count>500||q.skipped_oids.len()>100){return Err(unsupported());}
        if linear&&count<=500{
            let args=["rev-list","--reverse",&q.bad_oid,&format!("^{}",q.good_oid),"--"].map(str::to_owned);
            let (code,raw)=Box::pin(self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(8),true,None,40*1024)).await?;
            if code!=Some(0){return Err(failed());}
            range_oids=std::str::from_utf8(&raw).map_err(|_|failed())?.lines().map(str::to_owned).collect();
            if range_oids.len()!=count as usize||range_oids.last()!=Some(&q.bad_oid)||range_oids.iter().any(|v|!is_oid(v,ctx.oid_len)){return Err(failed());}
            let skipped=q.skipped_oids.iter().collect::<HashSet<_>>();
            if skipped.len()!=q.skipped_oids.len()||skipped.contains(&q.bad_oid)||skipped.iter().any(|v|!range_oids.contains(v)){return Err(invalid());}
            if !skipped.is_empty(){
                let remaining=range_oids.iter().enumerate().filter(|(_,v)|*v!=&q.bad_oid&&!skipped.contains(v)).min_by_key(|(i,_)|i.abs_diff((range_oids.len()-1)/2));
                if let Some((_,v))=remaining{candidate_oid=v.clone();}else{ambiguous=count>1;candidate_oid=q.bad_oid.clone();possible_oids=range_oids.clone();}
            }
        }
        check(self.query(&ctx.cwd, &["rev-parse","--is-shallow-repository"], &cancel).await?)?;
        self.check_context(ctx, &q.tree_id, &cancel).await?;cfg.recheck(&cancel).await?;super::fixed_graph::graph_layout(ctx)?;
        let (observed_staged_blockers,observed_raw_blockers)=if q.explicitly_review_save_scope {
            if !q.skipped_oids.is_empty(){return Err(invalid());}
            let cap=match Box::pin(self.capture_staged(ctx,&q.tree_id,cancel.clone())).await{
                Ok(v)=>Some(v),
                Err(e) if matches!(ErrorCode::try_from(e.code),Ok(ErrorCode::Canceled|ErrorCode::StaleContext))=>return Err(e),
                Err(_)=>None,
            };
            // Only the explicit save-scope review may invoke the existing
            // narrow attested ordinary raw scan. Other platforms/profiles
            // retain an independently observed index-only blocker list.
            let raw=match Box::pin(self.ordinary_batch_status(ctx,&crate::pb::OrdinaryBatchStatusQuery{
                tree_id:q.tree_id.clone(),head_oid:ctx.repo.head_oid.clone(),explicitly_read_selected_repository:true,explicitly_list_blocking_paths:true},cancel.clone())).await{
                Ok(v)=>Some(v),
                Err(e) if matches!(ErrorCode::try_from(e.code),Ok(ErrorCode::Canceled|ErrorCode::StaleContext))=>return Err(e),
                Err(_)=>None,
            };
            if let Some(ref cap)=cap{Box::pin(self.verify_staged_capture(ctx,cap,&cancel)).await?;}
            if let (Some(cap),Some(raw))=(&cap,&raw){
                let staged=cap.list.files.iter().map(|f|&f.path_key).collect::<HashSet<_>>();
                let actual=raw.paths.iter().filter(|p|p.staged).map(|p|&p.path_key).collect::<HashSet<_>>();
                if staged!=actual{return Err(failure(ErrorCode::StaleContext,"工作区阻塞文件观察不一致；请重新核对"));}
            }
            (cap.map(|v|v.list),raw)
        }else{(None,None)};
        self.check_context(ctx,&q.tree_id,&cancel).await?;cfg.recheck(&cancel).await?;super::fixed_graph::graph_layout(ctx)?;
        Ok(BisectDraft { tree_id:q.tree_id.clone(), good_oid:q.good_oid.clone(), bad_oid:q.bad_oid.clone(), candidate_oid, count, linear,range_oids,skipped_oids:q.skipped_oids.clone(),possible_oids,ambiguous,
            explicitly_review_save_scope:q.explicitly_review_save_scope,observed_staged_blockers,observed_raw_blockers })
    }
}
