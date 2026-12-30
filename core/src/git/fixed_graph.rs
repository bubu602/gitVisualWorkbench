//! Read-only queries on immutable commit IDs. The named remote-tracking ref
//! is observed locally twice, never resolved against any remote.
use super::*;
use crate::pb::{CommitAncestors,CommitAncestorsQuery,TrackingDraft,TrackingDraftQuery};

fn stale()->crate::pb::Failure{failure(ErrorCode::StaleContext,"仓库或跟踪引用已变化，请刷新")}
pub(super) fn graph_layout(ctx:&Context)->Result<()>{
    // A private object view must not recursively follow external alternates
    // or assert ordinary ancestry for a repository with grafted history.
    let common=Path::new(&ctx.repo.common_dir);
    for rel in ["objects","objects/info","info"] {
        match std::fs::symlink_metadata(common.join(rel)){
            Ok(md) if md.file_type().is_dir()=>(),
            Err(e) if e.kind()==std::io::ErrorKind::NotFound && rel!="objects"=>(),
            _=>return Err(unsupported()),
        }
    }
    for rel in ["objects/info/alternates","objects/info/http-alternates","info/grafts"]{
        match std::fs::symlink_metadata(common.join(rel)){
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(),
            _=>return Err(unsupported()),
        }
    }Ok(())
}
pub(super) fn remote_ok(s:&str)->bool{
    let Some(tail)=s.strip_prefix("refs/remotes/")else{return false};
    s.len()<=255 && tail.contains('/') && !tail.ends_with("/HEAD") && !s.contains("..") &&
    tail.split('/').all(|p|!p.is_empty()&&!p.starts_with('.')&&!p.ends_with('.')&&!p.ends_with(".lock")&&
        p.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'_'|b'-'|b'.')))
}
impl Git{
    pub(super) async fn graph_shallow_guard(&self,ctx:&Context,c:&Cancel)->Result<()>{
        if ctx.repo.shallow||boolean(&self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],c).await?)?{
            return Err(failure(ErrorCode::Unsupported,"浅克隆不能证明完整的祖先关系"));
        }Ok(())
    }
    async fn fixed_graph_call(&self,dir:&Path,args:&[&str],c:&Cancel)->Result<(Option<i32>,Vec<u8>)>{
        let args=args.iter().map(|x|x.to_string()).collect::<Vec<_>>();
        self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(8),true,None,4096).await
    }
    pub(super) async fn fixed_bases(&self,ctx:&Context,dir:&Path,left:&str,right:&str,c:&Cancel)->Result<Vec<String>>{
        for id in [left,right]{
            if !is_oid(id,ctx.oid_len){return Err(invalid());}
            let (exit,ty)=self.fixed_graph_call(dir,&["cat-file","-t",id],c).await?;
            if exit!=Some(0)||ty!=b"commit\n"{return Err(unsupported());}
        }
        let (exit,out)=self.fixed_graph_call(dir,&["merge-base","--all",left,right],c).await?;
        if exit==Some(1)&&out.is_empty(){return Ok(vec![]);}
        if exit!=Some(0){return Err(failed());}
        let txt=std::str::from_utf8(out.strip_suffix(b"\n").ok_or_else(failed)?).map_err(|_|failed())?;
        let mut ids=vec![];
        for id in txt.split('\n'){
            if !is_oid(id,ctx.oid_len)||ids.iter().any(|i|i==id){return Err(failed());}
            if ids.len()==32{return Err(limited());}ids.push(id.to_owned());
        }
        ids.sort();Ok(ids)
    }
    pub async fn commit_ancestors(&self,ctx:&Context,q:&CommitAncestorsQuery,c:Cancel)->Result<CommitAncestors>{
        if ctx.repo.tree_id!=q.tree_id{return Err(stale());}
        graph_layout(ctx)?;
        let cfg=self.draft_config(ctx,&c).await?;
        self.check_context(ctx,&q.tree_id,&c).await?;self.graph_shallow_guard(ctx,&c).await?;
        let scratch=self.private_object_view(ctx,&c).await?;
        let merge_bases=self.fixed_bases(ctx,scratch.path(),&q.left_oid,&q.right_oid,&c).await?;
        self.graph_shallow_guard(ctx,&c).await?;self.check_context(ctx,&q.tree_id,&c).await?;cfg.recheck(&c).await?;graph_layout(ctx)?;
        Ok(CommitAncestors{tree_id:q.tree_id.clone(),left_oid:q.left_oid.clone(),right_oid:q.right_oid.clone(),merge_bases})
    }
    pub(super) async fn observed_tracking(&self,ctx:&Context,q:&TrackingDraftQuery,c:&Cancel)->Result<String>{
        let (exit,out)=self.fixed_graph_call(&ctx.cwd,&["for-each-ref","--count=2","--format=%(refname)%00%(objectname)%00%(symref)",&q.remote_ref],c).await?;
        if exit!=Some(0){return Err(failed());}
        let mut fields=out.strip_suffix(b"\n").ok_or_else(unsupported)?.split(|b|*b==0);
        if fields.next()!=Some(q.remote_ref.as_bytes()){return Err(unsupported());}
        let oid=std::str::from_utf8(fields.next().ok_or_else(unsupported)?).map_err(|_|failed())?;
        if !is_oid(oid,ctx.oid_len)||fields.next()!=Some(&[][..])||fields.next().is_some(){return Err(unsupported());}
        Ok(oid.to_string())
    }
    pub async fn tracking_draft(&self,ctx:&Context,q:&TrackingDraftQuery,c:Cancel)->Result<TrackingDraft>{
        if ctx.repo.tree_id!=q.tree_id{return Err(stale());}
        if !remote_ok(&q.remote_ref)||!is_oid(&q.local_oid,ctx.oid_len)||!ctx.repo.branches.iter().any(|b|b.oid==q.local_oid){return Err(invalid());}
        graph_layout(ctx)?;
        let cfg=self.draft_config(ctx,&c).await?;
        self.check_context(ctx,&q.tree_id,&c).await?;self.graph_shallow_guard(ctx,&c).await?;
        let remote=self.observed_tracking(ctx,q,&c).await?;let scratch=self.private_object_view(ctx,&c).await?;
        let bases=self.fixed_bases(ctx,scratch.path(),&q.local_oid,&remote,&c).await?;
        if bases.len()!=1{return Err(unsupported());}
        let range=format!("{}...{}",q.local_oid,remote);
        let (exit,out)=self.fixed_graph_call(scratch.path(),&["rev-list","--left-right","--count",&range,"--"],&c).await?;
        if exit!=Some(0){return Err(failed());}
        let counts=line(&out)?;let (l,r)=counts.split_once('\t').ok_or_else(failed)?;
        let parse=|s:&str|s.parse::<u32>().ok().filter(|v|*v<=100000).ok_or_else(limited);
        let ahead=parse(l)?;let behind=parse(r)?;
        if self.observed_tracking(ctx,q,&c).await?!=remote{return Err(stale());}
        self.graph_shallow_guard(ctx,&c).await?;self.check_context(ctx,&q.tree_id,&c).await?;cfg.recheck(&c).await?;graph_layout(ctx)?;
        Ok(TrackingDraft{query:Some(q.clone()),observed_remote_oid:remote,merge_base_oid:bases[0].clone(),ahead,behind})
    }
}
