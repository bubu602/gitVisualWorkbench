//! Linear history draft, never replayed and never written to the repository.
use super::*;
use crate::pb::{RebaseAction, RebasePlan, RebasePlanQuery, RebaseReview, RebaseReviewQuery};

impl Context {
    pub fn discard_rebase_plan(&mut self) { self.rebase_plan=None; }
}

fn fingerprint(domain: &[u8], bytes: Vec<u8>) -> String {
    let mut hash=Sha256::new();
    hash.update(domain);
    hash.update(bytes);
    format!("{:x}",hash.finalize())
}

impl Git {
    async fn require_full_history(&self,ctx:&Context,cancel:&Cancel)->Result<()> {
        let live=boolean(&self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],cancel).await?)?;
        if live!=ctx.repo.shallow { return Err(failure(ErrorCode::StaleContext,"浅克隆边界已变化，请刷新")); }
        if live { return Err(failure(ErrorCode::Unsupported,"变基草稿不支持浅克隆")); }
        Ok(())
    }
    pub async fn rebase_plan(&self,ctx:&mut Context,q:&RebasePlanQuery,cancel:Cancel)->Result<RebasePlan> {
        let known=|oid:&str| is_oid(oid,ctx.oid_len)&&(oid==ctx.repo.head_oid||ctx.repo.branches.iter().any(|b|b.oid==oid));
        if !known(&q.target_oid)||!known(&q.source_oid){return Err(invalid());}
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        self.require_full_history(ctx,&cancel).await?;
        let scratch=self.private_object_view(ctx,&cancel).await?;
        let args=vec!["merge-base".into(),"--all".into(),q.target_oid.clone(),q.source_oid.clone()];
        let (code,out)=self.run_child(self.command(Some(scratch.path()),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code==Some(1)&&out.is_empty(){return Err(failure(ErrorCode::Unsupported,"没有共同祖先"));}
        if code!=Some(0){return Err(failed());}
        let bases=std::str::from_utf8(&out).map_err(|_|failed())?.lines().collect::<Vec<_>>();
        if bases.len()!=1{return Err(failure(ErrorCode::Unsupported,"变基草稿需要唯一共同祖先"));}
        let base=bases[0];
        if !is_oid(base,ctx.oid_len){return Err(failed());}
        if base==q.source_oid{return Err(failure(ErrorCode::Unsupported,"源分支没有需要重排的独有提交"));}
        let range=format!("{}..{}",q.target_oid,q.source_oid);
        let args=["log","--reverse","--topo-order","--max-count=101","-z","--no-show-signature","--no-notes","--no-decorate",FORMAT,&range,"--"].map(str::to_owned);
        let raw=self.run_index_command(scratch.path(),&args,None,cancel.clone(),None,Duration::from_secs(15)).await?;
        let commits=parse_revisions(&raw,ctx.oid_len)?;
        if commits.len()>100{return Err(limited());}
        let mut prev=base;
        for rev in &commits{
            if rev.parents.len()!=1||rev.parents[0]!=prev{return Err(failure(ErrorCode::Unsupported,"只支持完整线性源历史，不接受合并提交"));}
            prev=&rev.oid;
        }
        if prev!=q.source_oid{return Err(failed());}
        self.require_full_history(ctx,&cancel).await?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        let mut p=RebasePlan{tree_id:q.tree_id.clone(),target_oid:q.target_oid.clone(),source_oid:q.source_oid.clone(),base_oid:base.into(), commits,digest:String::new()};
        p.digest=fingerprint(b"GitDock/rebase-plan/v1\0",p.encode_to_vec());
        ctx.rebase_plan=Some(Arc::new(p.clone()));
        Ok(p)
    }
    pub async fn rebase_review(&self,ctx:&Context,q:&RebaseReviewQuery,cancel:Cancel)->Result<RebaseReview> {
        let p=ctx.rebase_plan.as_ref().filter(|p|p.tree_id==q.tree_id&&p.digest==q.plan_digest)
            .ok_or_else(||failure(ErrorCode::StaleContext,"变基草稿已过期，请重新打开"))?;
        if q.steps.len()!=p.commits.len(){return Err(invalid());}
        let mut remaining:HashSet<&str>=p.commits.iter().map(|r|r.oid.as_str()).collect();
        let (mut groups,mut dropped)=(0,0);
        for s in &q.steps{
            if !remaining.remove(s.oid.as_str()) {return Err(invalid());}
            let action=RebaseAction::try_from(s.action).map_err(|_|invalid())?;
            if action!=RebaseAction::Reword&&!s.message.is_empty(){return Err(invalid());}
            match action{
                RebaseAction::Pick=>groups+=1, RebaseAction::Drop=>dropped+=1,
                RebaseAction::Reword=>{crate::commit_review::validate_message(&s.message)?;groups+=1;},
                RebaseAction::Squash|RebaseAction::Fixup if groups>0=>{}, _=>return Err(invalid()),
            }
        }
        self.require_full_history(ctx,&cancel).await?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        Ok(RebaseReview{tree_id:q.tree_id.clone(),plan_digest:p.digest.clone(),
            digest:fingerprint(b"GitDock/rebase-review/v1\0",q.encode_to_vec()),groups,dropped})
    }
}
