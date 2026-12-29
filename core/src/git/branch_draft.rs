//! Read-only recovery/new branch review. No ref insertion, lock acquisition,
//! checkout, script or shell invocation, or execution ticket is provided.
use super::*;
use crate::pb::{BranchDraft,BranchDraftQuery,BranchDraftStatus as Status};

impl Git {
    async fn branch_exists_exact(&self,ctx:&Context,name:&str,cancel:&Cancel)->Result<bool>{
        let (code,_)=self.run_status(Some(&ctx.cwd),&["show-ref".into(),"--exists".into(),name.into()],cancel.clone()).await?;
        match code{Some(0)=>Ok(true),Some(2)=>Ok(false),_=>Err(failed())}
    }
    pub async fn branch_draft(&self,ctx:&Context,q:&BranchDraftQuery,cancel:Cancel)->Result<BranchDraft>{
        let name=&q.name;
        if name.is_empty()||name.len()>240||name.trim()!=name||name.starts_with('-')||name.starts_with("refs/")||
            name=="@"||name.split('/').count()>16||name.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')){return Err(invalid());}
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        // A recovery commit can come from reflog, not only reachable branch
        // tips. Resolve only the supplied full commit object ID, never a reflog selector.
        self.revision(ctx,&q.target_oid,&cancel).await?;
        let full=format!("refs/heads/{name}");
        let (code,_)=self.run_status(Some(&ctx.cwd),&["check-ref-format".into(),full.clone()],cancel.clone()).await?;
        if code!=Some(0){return Err(failure(ErrorCode::InvalidRequest,"分支名不符合 Git 引用格式"));}
        // Inspect exact and hierarchy conflicts. Case-folded names, concurrent
        // edits and filesystem-specific rules require real execution-time checks.
        let mut status=Status::BranchDraftNoKnownCollision;
        for (i,_) in name.match_indices('/'){
            let parent=format!("refs/heads/{}",&name[..i]);
            if self.branch_exists_exact(ctx,&parent,&cancel).await?{status=Status::BranchDraftAncestorExists;break;}
        }
        if status==Status::BranchDraftNoKnownCollision{
            if self.branch_exists_exact(ctx,&full,&cancel).await?{status=Status::BranchDraftExactExists;}
            else{
                let prefix=format!("{full}/");
                let args=["for-each-ref","--count=1","--format=%(refname)",&prefix].iter().map(|s|s.to_string()).collect::<Vec<_>>();
                let (exit,out)=self.run_child(self.command(Some(&ctx.cwd),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
                if exit!=Some(0){return Err(failed());}
                if !out.is_empty(){
                    let raw=out.strip_suffix(b"\n").ok_or_else(failed)?;
                    if !raw.starts_with(prefix.as_bytes())||raw.contains(&b'\n'){return Err(failed());}
                    status=Status::BranchDraftDescendantExists;
                }
            }
        }
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        self.revision(ctx,&q.target_oid,&cancel).await?;
        Ok(BranchDraft{tree_id:q.tree_id.clone(),target_oid:q.target_oid.clone(),name:name.clone(),status:status as i32})
    }
}
