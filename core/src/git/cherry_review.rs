//! Git cherry read-only review, pinned full commit OIDs in a private object
//! view. Never invokes cherry-pick or writes refs.
use super::*;
use crate::pb::{CherryReviewQuery,CherryReview,CherryReviewRow};
impl Git{
    pub async fn cherry_review(&self,ctx:&Context,q:&CherryReviewQuery,c:Cancel)->Result<CherryReview>{
        if !is_oid(&q.upstream_oid,ctx.oid_len)||!is_oid(&q.target_oid,ctx.oid_len){return Err(invalid());}
        if ctx.repo.tree_id!=q.tree_id{return Err(failure(ErrorCode::StaleContext,"工作树已切换"));}
        super::fixed_graph::graph_layout(ctx)?;let cfg=self.draft_config(ctx,&c).await?;
        self.check_context(ctx,&q.tree_id,&c).await?;self.graph_shallow_guard(ctx,&c).await?;
        let view=self.private_object_view(ctx,&c).await?;let dir=view.path();
        for oid in [&q.upstream_oid,&q.target_oid]{
            if line(&self.query(dir,&["cat-file","-t",oid],&c).await?)?!="commit"{return Err(invalid());}
        }
        let range=format!("{}..{}",q.upstream_oid,q.target_oid);
        let args=["rev-list","--no-merges","--max-count=101",&range,"--"].map(str::to_owned);
        let (code,raw)=self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(8),true,None,8192).await?;
        if code!=Some(0){return Err(failed());}
        let mut expected=HashSet::new();for id in std::str::from_utf8(&raw).map_err(|_|failed())?.lines(){
            if !is_oid(id,ctx.oid_len)||!expected.insert(id.to_owned()){return Err(failed());}if expected.len()>100{return Err(limited());}
        }
        let args=["cherry","-v",&q.upstream_oid,&q.target_oid].map(str::to_owned);
        let (code,raw)=self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(12),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let mut rows=vec![];
        for raw in raw.split(|b|*b==b'\n').filter(|r|!r.is_empty()){
            if raw.len()<ctx.oid_len+2||raw[1]!=b' '||!matches!(raw[0],b'+'|b'-'){return Err(failed());}
            let oid=std::str::from_utf8(&raw[2..2+ctx.oid_len]).map_err(|_|failed())?;
            if !expected.remove(oid){return Err(failed());}
            let subject=raw.get(2+ctx.oid_len..).ok_or_else(failed)?;
            if !subject.is_empty()&&subject[0]!=b' '{return Err(failed());}
            rows.push(CherryReviewRow{oid:oid.into(),equivalent:raw[0]==b'-',subject:display(&String::from_utf8_lossy(subject.strip_prefix(b" ").unwrap_or(subject)),256)});
        }
        if !expected.is_empty(){return Err(failed());}
        self.graph_shallow_guard(ctx,&c).await?;self.check_context(ctx,&q.tree_id,&c).await?;cfg.recheck(&c).await?;super::fixed_graph::graph_layout(ctx)?;
        Ok(CherryReview{query:Some(q.clone()),rows})
    }
}
