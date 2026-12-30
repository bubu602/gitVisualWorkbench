//! Fixed local-branch merge-source summary: editable draft only, never the
//! MERGE_MSG or FETCH_HEAD file. No source Git command or live alternate.
use super::*;
use super::{config_overview,ref_diagnostics};
use crate::{pb::{MergeMessageQuery,MergeMessageDraft,MergeMessageSource},worktree_capture::{Reader,Observation,Body}};
fn stale()->Failure{failure(ErrorCode::StaleContext,"合并说明来源缺失或已变化；保留手工说明，请重新打开并选择来源")}
fn checked_refs(ctx:&Context,q:&MergeMessageQuery,c:&Cancel)->Result<(ref_diagnostics::Snapshot,Vec<String>,Vec<String>)>{
    config_overview::direct_context(ctx,&q.tree_id)?;
    if ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(stale());}
    if ctx.repo.branches_truncated||ctx.repo.shallow||ctx.head_ref_raw.is_empty()||ctx.repo.bare{return Err(unsupported());}
    let root=crate::worktree_capture::open_root(Path::new(&ctx.repo.git_dir))?;
    for name in ["shallow","shallow.lock"]{if super::commit_note::optional(root.symlink_metadata(name))?.is_some(){return Err(unsupported());}}
    let snap=ref_diagnostics::capture(&root,c)?;
    let refs=ref_diagnostics::refs(&snap,ctx.oid_len)?;
    if refs.keys().any(|name|name.to_ascii_lowercase().starts_with("refs/replace/")){return Err(unsupported());}
    let exact=|name:&str,oid:&str|refs.get(name).is_some_and(|r|r.state=="direct"&&r.oid==oid);
    if snap.get("HEAD").map(Vec::as_slice)!=Some(format!("ref: {}\n",ctx.head_ref_raw).as_bytes())||!exact(&ctx.head_ref_raw,&ctx.repo.head_oid){return Err(stale());}
    let names=|oid:&str|->Result<Vec<String>>{
        let mut opened=ctx.repo.branches.iter().filter(|b|b.oid==oid).map(|b|b.name.clone()).collect::<Vec<_>>();
        opened.sort();opened.dedup();
        // Existing picker selects an OID; every opened alias must match.
        let current=refs.iter().filter(|(n,r)|n.starts_with("refs/heads/")&&r.state=="direct"&&r.oid==oid).map(|(n,_)|n.clone()).collect::<Vec<_>>();
        if opened.is_empty()||opened!=current||opened.iter().any(|n|!exact(n,oid)){return Err(stale());}Ok(opened)
    };
    let target=names(&q.left_oid)?;let source=names(&q.right_oid)?;
    Ok((snap,target,source))
}
fn selected_records(reader:&Reader,raw:&ref_diagnostics::Snapshot,target:&[String],source:&[String],c:&Cancel)->Result<Vec<(String,Observation)>>{
    let mut keys=vec!["HEAD".to_owned()];
    for n in target.iter().chain(source){keys.push(if raw.contains_key(n){n.clone()}else{"packed-refs".to_owned()});}
    keys.sort();keys.dedup();
    keys.into_iter().map(|key|{
        let observed=reader.capture(key.as_bytes(),c)?;
        match &observed.body{Body::Regular{bytes,..} if raw.get(&key)==Some(bytes)=>(),_=>return Err(stale())}
        Ok((key,observed))
    }).collect()
}
fn add(h:&mut Sha256,bytes:&[u8]){h.update((bytes.len() as u64).to_be_bytes());h.update(bytes);}
fn source_binding(ctx:&Context,q:&MergeMessageQuery,raw:&ref_diagnostics::Snapshot,records:&[(String,Observation)],text:&str)->Result<Vec<u8>>{
    let mut h=Sha256::new();h.update(b"gitdock/merge-message-source/v1");
    for (dev,ino) in ctx.opened_identity.ok_or_else(stale)?{h.update(dev.to_be_bytes());h.update(ino.to_be_bytes());}
    for part in [&q.tree_id,&q.left_oid,&q.right_oid,&q.base_oid]{add(&mut h,part.as_bytes());}
    for (key,bytes) in raw{add(&mut h,key.as_bytes());add(&mut h,bytes);}
    for (key,row) in records{
        add(&mut h,key.as_bytes());
        let Body::Regular{identity,..}=&row.body else{return Err(stale());};
        h.update(identity.0.to_be_bytes());h.update(identity.1.to_be_bytes());
    }
    add(&mut h,text.as_bytes());Ok(h.finalize().to_vec())
}
impl Git{
    pub async fn merge_message(&self,ctx:&Context,q:&MergeMessageQuery,c:Cancel)->Result<MergeMessageDraft>{
        if ctx.repo.tree_id!=q.tree_id{return Err(stale());}
        let known=|oid:&str|is_oid(oid,ctx.oid_len)&&(ctx.repo.head_oid==oid||ctx.repo.branches.iter().any(|b|b.oid==oid));
        if !known(&q.left_oid)||!known(&q.right_oid)||q.left_oid==q.right_oid||!is_oid(&q.base_oid,ctx.oid_len)||
            !q.expected_source_binding.is_empty()&&q.expected_source_binding.len()!=32{return Err(invalid());}
        super::fixed_graph::graph_layout(ctx)?;
        let cfg=Box::pin(self.draft_config(ctx,&c)).await?;if !cfg.files_backend{return Err(unsupported());}
        let (raw,target_refs,source_refs)=checked_refs(ctx,q,&c)?;
        let reader=Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?;
        let records=selected_records(&reader,&raw,&target_refs,&source_refs,&c)?;
        let objects=super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?;
        let view=Box::pin(self.maintenance_copy(ctx,&q.tree_id,&objects,&c)).await?;
        let bases=Box::pin(self.fixed_bases(ctx,view.path(),&q.left_oid,&q.right_oid,&c)).await?;
        if bases.as_slice()!=[q.base_oid.clone()]{return Err(stale());}
        let range=format!("{}..{}",q.left_oid,q.right_oid);
        let args=["log","-z","--max-count=31","--topo-order","--reverse","--no-show-signature","--no-notes","--no-decorate",FORMAT,&range,"--"].map(str::to_owned);
        let data=self.run_index_command(view.path(),&args,None,c.clone(),None,Duration::from_secs(8)).await?;
        let rs=parse_revisions(&data,ctx.oid_len)?;
        if rs.is_empty(){return Err(stale());}
        if rs.len()>30{return Err(failure(ErrorCode::ResourceLimit,"来源提交超过30条，未生成不完整合并说明"));}
        let mut text=format!("Merge {} into {}\n\n", &q.right_oid[..12],&q.left_oid[..12]);
        let mut sources=vec![];let mut seen=HashSet::new();
        for r in rs{
            if !seen.insert(r.oid.clone()){return Err(failed());}
            text.push_str(&format!("- {} ({})\n",r.subject,&r.oid[..12]));
            sources.push(MergeMessageSource{oid:r.oid,subject:r.subject});
        }
        if text.len()>4096{return Err(limited());}
        let binding=source_binding(ctx,q,&raw,&records,&text)?;
        if !q.expected_source_binding.is_empty()&&q.expected_source_binding!=binding{return Err(stale());}
        cfg.recheck(&c).await?;super::fixed_graph::graph_layout(ctx)?;
        if super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?!=objects||checked_refs(ctx,q,&c)?!=(raw.clone(),target_refs.clone(),source_refs.clone())||
            selected_records(&reader,&raw,&target_refs,&source_refs,&c)?!=records{return Err(stale());}
        cfg.recheck(&c).await?;if *c.borrow(){return Err(canceled());}
        Ok(MergeMessageDraft{query:Some(q.clone()),text,sources,source_binding:binding,target_refs,source_refs,source_rechecked:true})
    }
}
