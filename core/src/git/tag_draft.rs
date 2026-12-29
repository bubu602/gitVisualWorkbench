//! GD-040: review exact local tag namespace and immutable target without writing.
use super::*;
use crate::pb::{TagDraft,TagDraftQuery,TagDraftStatus as Status};

impl Git {
    async fn tag_collision(&self,ctx:&Context,full:&str,cancel:&Cancel)->Result<(Status,String)>{
        let raw=self.query(&ctx.cwd,&["for-each-ref","--format=%(refname)%00%(objectname)","refs/tags/"],cancel).await?;
        let folded=full.to_lowercase();
        let mut result=(Status::TagDraftNoKnownCollision,String::new());
        for row in raw.split(|b|*b==b'\n').filter(|r|!r.is_empty()){
            let mut parts=row.split(|b|*b==0);
            let name=parts.next().ok_or_else(failed)?;
            let oid=std::str::from_utf8(parts.next().ok_or_else(failed)?).map_err(|_|failed())?;
            if parts.next().is_some()||!name.starts_with(b"refs/tags/")||!is_oid(oid,ctx.oid_len){return Err(failed());}
            if name==full.as_bytes(){return Ok((Status::TagDraftExactExists,oid.into()));}
            let relation=|a:&str,b:&str| a.strip_prefix(b).is_some_and(|s|s.starts_with('/'))||b.strip_prefix(a).is_some_and(|s|s.starts_with('/'));
            // Non-UTF-8 names cannot match the requested UTF-8 exactly;
            // ambiguous case-fold checks fail closed rather than declaring no collision.
            let name=std::str::from_utf8(name).map_err(|_|unsupported())?;
            if relation(name,full){result=(Status::TagDraftHierarchyExists,oid.into());}
            else if result.0==Status::TagDraftNoKnownCollision{
                let n=name.to_lowercase();
                if n==folded||relation(&n,&folded){result=(Status::TagDraftCaseCollision,oid.into());}
            }
        }
        // A known visible collision is already sufficient to deny availability.
        if result.0!=Status::TagDraftNoKnownCollision{return Ok(result);}
        // for-each-ref skips broken symbolic refs. Probe exact/ancestor names
        // explicitly; do not mistake an unresolved symref for a free name.
        let mut names=vec![full];
        names.extend(full.match_indices('/').filter(|(i,_)|*i>"refs/tags".len()).map(|(i,_)|&full[..i]));
        for refname in names{
            let (code,_)=self.run_status(Some(&ctx.cwd),&["symbolic-ref".into(),"--quiet".into(),"--no-recurse".into(),refname.into()],cancel.clone()).await?;
            if code==Some(0){return Err(failure(ErrorCode::Unsupported,"标签命名空间含符号引用，无法安全判断冲突"));}
            if code!=Some(1){return Err(unsupported());}
            let (code,_)=self.run_status(Some(&ctx.cwd),&["show-ref".into(),"--exists".into(),refname.into()],cancel.clone()).await?;
            if code==Some(0)&&result.0==Status::TagDraftNoKnownCollision{return Err(unsupported());}
            if !matches!(code,Some(0|2)){return Err(unsupported());}
        }
        // Files backend: an existing directory may contain dangling children
        // omitted from enumeration. Never claim availability in this case.
        if result.0==Status::TagDraftNoKnownCollision {
            match std::fs::symlink_metadata(Path::new(&ctx.repo.common_dir).join(full)){
                Ok(_) => return Err(unsupported()),
                Err(e) if e.kind()==std::io::ErrorKind::NotFound => (),
                Err(_) => return Err(unsupported()),
            }
        }
        Ok(result)
    }
    pub async fn tag_draft(&self,ctx:&Context,q:&TagDraftQuery,cancel:Cancel)->Result<TagDraft>{
        let name=&q.name;
        if name.is_empty()||name.len()>240||name.trim()!=name||name.starts_with('-')||name.starts_with("refs/")||name=="@"||
            name.split('/').count()>16||name.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')){return Err(invalid());}
        if q.annotated { crate::commit_review::validate_message(&q.message)?; }
        else if !q.message.is_empty(){return Err(invalid());}
        let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if !is_oid(&q.target_oid,ctx.oid_len){return Err(invalid());}
        let scratch=self.private_object_view(ctx,&cancel).await?;
        if line(&self.query(scratch.path(),&["cat-file","-t",&q.target_oid],&cancel).await?)?!="commit"{return Err(invalid());}
        let full=format!("refs/tags/{name}");
        let (code,_)=self.run_status(Some(&ctx.cwd),&["check-ref-format".into(),full.clone()],cancel.clone()).await?;
        if code!=Some(0){return Err(invalid());}
        let (status,existing_oid)=self.tag_collision(ctx,&full,&cancel).await?;
        let signing_hint=config.signing_hint;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if self.tag_collision(ctx,&full,&cancel).await?!=(status,existing_oid.clone()) {
            return Err(failure(ErrorCode::StaleContext,"标签命名空间或签名提示已变化，请刷新"));
        }
        config.recheck(&cancel).await?;
        Ok(TagDraft{tree_id:q.tree_id.clone(),target_oid:q.target_oid.clone(),name:name.clone(),annotated:q.annotated,
            status:status as i32,existing_oid,signing_hint})
    }
}
