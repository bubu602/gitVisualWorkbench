//! Fixed merge-source summary: editable draft only, never the MERGE_MSG file.
use super::*;
use crate::pb::{MergeMessageQuery,MergeMessageDraft,MergeMessageSource};

impl Git{
    pub async fn merge_message(&self,ctx:&Context,q:&MergeMessageQuery,c:Cancel)->Result<MergeMessageDraft>{
        if ctx.repo.tree_id!=q.tree_id{return Err(failure(ErrorCode::StaleContext,"工作树已切换"));}
        let known=|oid:&str|is_oid(oid,ctx.oid_len)&&(ctx.repo.head_oid==oid||ctx.repo.branches.iter().any(|b|b.oid==oid));
        if !known(&q.left_oid)||!known(&q.right_oid)||!is_oid(&q.base_oid,ctx.oid_len){return Err(invalid());}
        super::fixed_graph::graph_layout(ctx)?;let cfg=Box::pin(self.draft_config(ctx,&c)).await?;
        self.check_context(ctx,&q.tree_id,&c).await?;self.graph_shallow_guard(ctx,&c).await?;
        let view=self.private_object_view(ctx,&c).await?;
        let bases=Box::pin(self.fixed_bases(ctx,view.path(),&q.left_oid,&q.right_oid,&c)).await?;
        if bases.as_slice()!=[q.base_oid.clone()]{return Err(failure(ErrorCode::StaleContext,"共同祖先或来源范围不一致，请重选合并来源"));}
        let range=format!("{}..{}",q.left_oid,q.right_oid);
        let args=["log","-z","--max-count=31","--topo-order","--reverse","--no-show-signature","--no-notes","--no-decorate",FORMAT,&range,"--"].map(str::to_owned);
        let data=self.run_index_command(view.path(),&args,None,c.clone(),None,Duration::from_secs(8)).await?;
        let rs=parse_revisions(&data,ctx.oid_len)?;
        if rs.len()>30{return Err(failure(ErrorCode::ResourceLimit,"来源提交超过30条，未生成不完整合并说明"));}
        let mut text=format!("Merge {} into {}\n\n", &q.right_oid[..12],&q.left_oid[..12]);
        let mut sources=vec![];let mut seen=HashSet::new();
        for r in rs{
            if !seen.insert(r.oid.clone()){return Err(failed());}
            text.push_str(&format!("- {} ({})\n",r.subject,&r.oid[..12]));
            sources.push(MergeMessageSource{oid:r.oid,subject:r.subject});
        }
        if text.len()>4096{return Err(limited());}
        self.graph_shallow_guard(ctx,&c).await?;self.check_context(ctx,&q.tree_id,&c).await?;cfg.recheck(&c).await?;super::fixed_graph::graph_layout(ctx)?;
        Ok(MergeMessageDraft{query:Some(q.clone()),text,sources})
    }
}
