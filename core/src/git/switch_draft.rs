//! GD-037/038. Only immutable tree/index evidence and registered worktree metadata.
use super::*;
use crate::pb::{ResetRiskQuery,SwitchRisk,SwitchRiskQuery};

fn prefix_related(a:&[u8],b:&[u8])->bool {
    a.strip_prefix(b).is_some_and(|s|s.starts_with(b"/"))||
    b.strip_prefix(a).is_some_and(|s|s.starts_with(b"/"))
}

impl Git {
    async fn switch_branch_observation(&self,ctx:&Context,q:&SwitchRiskQuery,cancel:&Cancel)->Result<Option<(Vec<u8>,bool)>>{
        if q.local_branch.is_empty(){return Ok(None);}
        let name=&q.local_branch;
        if name.len()>240||name.trim()!=name||name.starts_with('-')||name.starts_with("refs/")||name=="@"||
            name.split('/').count()>16||name.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')) {return Err(invalid());}
        let full=format!("refs/heads/{name}");
        if !ctx.repo.branches.iter().any(|b|b.name==full&&b.oid==q.target_oid){return Err(invalid());}
        let (code,_)=self.run_status(Some(&ctx.cwd),&["check-ref-format".into(),full.clone()],cancel.clone()).await?;
        if code!=Some(0){return Err(invalid());}
        let (symbolic,_)=self.run_status(Some(&ctx.cwd),&["symbolic-ref".into(),"--quiet".into(),"--no-recurse".into(),full.clone()],cancel.clone()).await?;
        if symbolic!=Some(1){return Err(failure(ErrorCode::Unsupported,"目标分支为符号引用或状态不明确"));}
        let (code,raw)=self.run_status(Some(&ctx.cwd),&["show-ref".into(),"--verify".into(),"--hash".into(),full.clone()],cancel.clone()).await?;
        if code!=Some(0)||line(&raw)?!=q.target_oid {
            return Err(failure(ErrorCode::StaleContext,"本地目标分支已移动或消失，请刷新"));
        }
        // Worktree branch occupancy: raw NUL fields rather than lossy display paths.
        // The source's own HEAD ref identifies the current branch. Multiple entries
        // for that branch are considered occupied as well.
        let raw=self.query(&ctx.cwd,&["worktree","list","--porcelain","-z"],cancel).await?;
        if raw.is_empty()||!raw.ends_with(b"\0\0"){return Err(failed());}
        let mut occupied=false;
        let mut current_path=false;
        let folded=full.to_lowercase();
        let mut branch_seen=false;let mut record_started=false;
        for field in raw[..raw.len()-1].split(|b|*b==0){
            if field.starts_with(b"worktree "){
                if record_started{return Err(failed());}
                record_started=true;branch_seen=false;
                current_path=field.strip_prefix(b"worktree ").is_some_and(|p|p==ctx.repo.root.as_bytes());
            } else if field.is_empty(){
                if !record_started{return Err(failed());}
                record_started=false;
            } else if let Some(branch)=field.strip_prefix(b"branch "){
                if !record_started||branch_seen||!branch.starts_with(b"refs/heads/"){return Err(failed());}
                branch_seen=true;
                let name=std::str::from_utf8(branch).map_err(|_|unsupported())?;
                // Ignore the current record only with exact path AND raw HEAD.
                // Case aliases or paths whose identity cannot be established are
                // conservative possible occupancy, never opened on disk.
                if name.to_lowercase()==folded && !(current_path&&name==full&&ctx.head_ref_raw==full){occupied=true;}
                else if name!=full {
                    let (code,_)=self.run_status(Some(&ctx.cwd),&["symbolic-ref".into(),"--quiet".into(),"--no-recurse".into(),name.into()],cancel.clone()).await?;
                    if code!=Some(1){occupied=true;}
                }
            } else if !record_started {return Err(failed());}
        }
        if record_started{return Err(failed());}
        Ok(Some((raw,occupied)))
    }

    pub async fn switch_risk(&self,ctx:&Context,q:&SwitchRiskQuery,cancel:Cancel)->Result<SwitchRisk>{
        let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
        Box::pin(self.check_context(ctx,&q.tree_id,&cancel)).await?;
        let reset=ResetRiskQuery{tree_id:q.tree_id.clone(),head_oid:q.head_oid.clone(),target_oid:q.target_oid.clone()};
        self.validate_reset_target(ctx,&reset)?;
        Box::pin(self.reset_guard(ctx,&cancel)).await?;
        let branch=Box::pin(self.switch_branch_observation(ctx,q,&cancel)).await?;
        let cap=Box::pin(self.capture_staged(ctx,&q.tree_id,cancel.clone())).await?;
        let impact=Box::pin(self.reset_impact_from_capture(ctx,&reset,&cap,&cancel)).await?;
        // The exact captured index underlies both ordinary and prefix-overlap
        // evidence, and is rechecked before returning any result.
        let prefix=impact.paths.iter().any(|p|cap.list.files.iter().any(|s|prefix_related(&p.path_key,&s.path_key)));
        if Box::pin(self.switch_branch_observation(ctx,q,&cancel)).await?!=branch{
            return Err(failure(ErrorCode::StaleContext,"分支或工作树注册信息变化，请刷新"));
        }
        Box::pin(self.verify_staged_capture(ctx,&cap,&cancel)).await?;
        Box::pin(self.reset_guard(ctx,&cancel)).await?;
        config.recheck(&cancel).await?;
        Ok(SwitchRisk{impact:Some(impact),local_branch:q.local_branch.clone(),other_worktree_uses_branch:branch.is_some_and(|(_,occupied)|occupied),
            leaving_detached_head:ctx.head_ref_raw.is_empty()&&q.head_oid!=q.target_oid,staged_path_prefix_overlap:prefix})
    }
}
