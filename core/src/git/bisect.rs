//! Endpoints are literal full commit IDs, never revspec input. Only the private
//! bare view traverses history; no native bisect state, checkout or test runner.
use super::*;
use crate::pb::{BisectDraft, BisectDraftQuery};

impl Git {
    pub async fn bisect_draft(&self, ctx: &Context, q: &BisectDraftQuery, cancel: Cancel) -> Result<BisectDraft> {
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
            if line(&self.query(dir, &["cat-file","-t",oid], &cancel).await?)? != "commit" { return Err(invalid()); }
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
        let candidate_oid = line(&raw)?;
        if !is_oid(&candidate_oid,ctx.oid_len) || candidate_oid == q.good_oid || (count == 1) != (candidate_oid == q.bad_oid) { return Err(failed()); }
        check(self.query(&ctx.cwd, &["rev-parse","--is-shallow-repository"], &cancel).await?)?;
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        Ok(BisectDraft { tree_id:q.tree_id.clone(), good_oid:q.good_oid.clone(), bad_oid:q.bad_oid.clone(), candidate_oid, count, linear })
    }
}
