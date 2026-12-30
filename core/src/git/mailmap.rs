//! Explicit immutable .mailmap source only, no configured file/blob or live checkout.
use super::*;
use crate::pb::{MailmapQuery,MailmapResult};
fn valid_identity(s:&str)->bool {
    if s.is_empty()||s.len()>512||s.chars().any(|c|c.is_control())||!s.ends_with('>'){return false;}
    let Some((name,email))=s[..s.len()-1].rsplit_once('<') else{return false;};
    !name.contains(['<','>'])&&!email.is_empty()&&!email.contains(['<','>'])&&!email.chars().any(char::is_whitespace)
}
impl Git {
    pub async fn mailmap(&self,ctx:&Context,q:&MailmapQuery,c:Cancel)->Result<MailmapResult>{
        if !is_oid(&q.oid,ctx.oid_len)||!valid_identity(&q.identity){return Err(invalid());}
        self.check_context(ctx,&q.tree_id,&c).await?;
        let identity=preview_context_identity(ctx)?;
        if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"身份映射所属仓库已改变"));}
        super::fixed_graph::graph_layout(ctx)?;
        let cfg=Box::pin(self.draft_config(ctx,&c)).await?;
        let scratch=Box::pin(self.private_object_view(ctx,&c)).await?;let dir=scratch.path();
        let (code,ty)=self.run_status(Some(dir),&["cat-file".into(),"-t".into(),q.oid.clone()],c.clone()).await?;
        if code!=Some(0)||ty!=b"commit\n"{return Err(unsupported());}
        let (code,commit)=self.run_status(Some(dir),&["cat-file".into(),"commit".into(),q.oid.clone()],c.clone()).await?;
        if code!=Some(0){return Err(failed());}
        let (code,actual)=self.run_input(Some(dir),&["hash-object".into(),"-t".into(),"commit".into(),"--stdin".into()],Some(commit),c.clone()).await?;
        if code!=Some(0)||line(&actual)?!=q.oid{return Err(failed());}
        let (code,row)=self.run_status(Some(dir),&["--literal-pathspecs".into(),"ls-tree".into(),"-z".into(),"--full-tree".into(),q.oid.clone(),"--".into(),".mailmap".into()],c.clone()).await?;
        if code!=Some(0){return Err(failed());}
        let mut result=MailmapResult{query:Some(q.clone()),normalized:q.identity.clone(),..Default::default()};
        if !row.is_empty(){
            let row=row.strip_suffix(&[0]).ok_or_else(failed)?;
            let (mode,oid,path)=super::content_search::tree_entry(row,ctx.oid_len)?;
            if path!=b".mailmap"||!matches!(mode,0o100644|0o100755){return Err(unsupported());}
            let selection::Blob::Regular{bytes,..}=Box::pin(self.preview_blob_bounded(dir,mode,&oid,64*1024,&c)).await?else{return Err(unsupported());};
            if bytes.contains(&0)||std::str::from_utf8(&bytes).is_err(){return Err(unsupported());}
            // Git may canonicalize formatting even without a matching map.
            // Compare its baseline output, and preserve the exact typed input
            // when the selected map causes no identity change.
            let no_map=["-c","mailmap.blob=","check-mailmap","--stdin"].map(str::to_string);
            let input=format!("{}\n",q.identity).into_bytes();
            let (code,baseline)=Box::pin(self.run_child(self.command(Some(dir),&no_map),Some(input.clone()),c.clone(),Duration::from_secs(8),true,None,1024)).await?;
            if code!=Some(0){return Err(failed());}
            let baseline_text=std::str::from_utf8(baseline.strip_suffix(b"\n").ok_or_else(failed)?).map_err(|_|failed())?;
            if !valid_identity(baseline_text){return Err(failed());}
            use std::io::Write;
            let mut f=std::fs::OpenOptions::new().write(true).create_new(true).open(dir.join("fixed.mailmap")).map_err(|_|failed())?;
            f.write_all(&bytes).map_err(|_|failed())?;drop(f);
            let args=["-c","mailmap.file=fixed.mailmap","-c","mailmap.blob=","check-mailmap","--stdin"].map(str::to_string);
            let (code,raw)=Box::pin(self.run_child(self.command(Some(dir),&args),Some(input),c.clone(),Duration::from_secs(8),true,None,1024)).await?;
            if code!=Some(0){return Err(failed());}
            let normalized=std::str::from_utf8(raw.strip_suffix(b"\n").ok_or_else(failed)?).map_err(|_|failed())?;
            if !valid_identity(normalized){return Err(failed());}
            result.mapped=raw!=baseline&&normalized!=q.identity;
            if result.mapped{result.normalized=normalized.into();}result.mailmap_blob=oid;
        }
        self.check_context(ctx,&q.tree_id,&c).await?;cfg.recheck(&c).await?;super::fixed_graph::graph_layout(ctx)?;
        if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"身份映射所属仓库已改变"));}
        Ok(result)
    }
}
