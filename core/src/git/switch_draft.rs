//! GD-037/038. Only immutable tree/index evidence and registered worktree metadata.
use super::*;
use crate::pb::{ResetRiskQuery,SwitchRisk,SwitchRiskQuery};

fn prefix_related(a:&[u8],b:&[u8])->bool {
    a.strip_prefix(b).is_some_and(|s|s.starts_with(b"/"))||
    b.strip_prefix(a).is_some_and(|s|s.starts_with(b"/"))
}

// The diagnostics parser is intentionally permissive. For a proof of
// uncontained or contained HEAD, accept only canonical packed records and
// exact loose local branch bytes; otherwise report Unknown, never zero.
fn strict_detached_refs(snapshot:&super::ref_diagnostics::Snapshot,len:usize)->Result<()>{
    let strict_name=|name:&str|name.strip_prefix("refs/").is_some_and(super::config_overview::review_branch_tail);
    for (name,bytes) in snapshot{
        let folded=name.to_ascii_lowercase();
        if folded.ends_with(".lock")||folded=="refs/replace"||folded.starts_with("refs/replace/"){return Err(unsupported());}
        if folded=="refs/heads"||folded.starts_with("refs/heads/"){
            if !name.starts_with("refs/heads/")||!strict_name(name){return Err(unsupported());}
            let raw=bytes.strip_suffix(b"\n").ok_or_else(unsupported)?;
            let id=std::str::from_utf8(raw).map_err(|_|unsupported())?;
            if !is_oid(id,len){return Err(unsupported());}
        }
    }
    if let Some(packed)=snapshot.get("packed-refs"){
        let mut lines=packed.strip_suffix(b"\n").ok_or_else(unsupported)?.split(|b|*b==b'\n');
        // Require the canonical sorted format emitted by ordinary Git
        // pack-refs. Noncanonical or unfamiliar headers are unsupported.
        if lines.next()!=Some(b"# pack-refs with: peeled fully-peeled sorted ".as_slice()){return Err(unsupported());}
        let mut last:Option<&str>=None;let mut can_peel=false;
        for row in lines{
            if let Some(peeled)=row.strip_prefix(b"^"){
                if !can_peel||!is_oid(std::str::from_utf8(peeled).map_err(|_|unsupported())?,len){return Err(unsupported());}
                can_peel=false;continue;
            }
            let line=std::str::from_utf8(row).map_err(|_|unsupported())?;
            let (id,name)=line.split_once(' ').ok_or_else(unsupported)?;
            let folded=name.to_ascii_lowercase();
            if !is_oid(id,len)||!strict_name(name)||last.is_some_and(|prior|prior>=name)||folded.ends_with(".lock")||
                folded=="refs/replace"||folded.starts_with("refs/replace/"){return Err(unsupported());}
            can_peel=name.starts_with("refs/tags/");last=Some(name);
        }
    }
    Ok(())
}
fn detached_pack_guard(ctx:&Context,c:&Cancel)->Result<()>{
    use cap_fs_ext::DirExt;
    use crate::worktree_capture::{open_root,same_volume_directory};
    let common=open_root(Path::new(&ctx.repo.common_dir))?;
    let objects=common.open_dir_nofollow("objects").map_err(|_|unsupported())?;
    same_volume_directory(&common,&objects)?;
    let pack=objects.open_dir_nofollow("pack").map_err(|_|unsupported())?;
    same_volume_directory(&objects,&pack)?;
    for (i,entry) in pack.entries().map_err(|_|unsupported())?.enumerate(){
        if *c.borrow(){return Err(canceled());}
        if i>=4096{return Err(limited());}
        let name=entry.map_err(|_|unsupported())?.file_name().into_string().map_err(|_|unsupported())?;
        if name.to_ascii_lowercase().ends_with(".promisor")||!pack.symlink_metadata(&name).map_err(|_|unsupported())?.is_file(){return Err(unsupported());}
    }
    Ok(())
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

    // Exact ordinary files-backend metadata, including packed refs. Reuse
    // the existing no-follow/volume/lock/bounded snapshot reader; never let
    // source Git silently skip malformed refs when proving absence.
    fn detached_local_branches(&self,ctx:&Context,c:&Cancel)->Result<(super::ref_diagnostics::Snapshot,Vec<String>)>{
        let stale=||failure(ErrorCode::StaleContext,"分离 HEAD 或引用发生变化，请刷新");
        super::config_overview::direct_context(ctx,&ctx.repo.tree_id)?;
        if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
        let root=crate::worktree_capture::open_root(Path::new(&ctx.repo.git_dir))?;
        for name in ["shallow","shallow.lock"]{
            if super::commit_note::optional(root.symlink_metadata(name))?.is_some(){return Err(unsupported());}
        }
        detached_pack_guard(ctx,c)?;
        let snapshot=super::ref_diagnostics::capture(&root,c)?;
        strict_detached_refs(&snapshot,ctx.oid_len)?;
        if snapshot.get("HEAD").ok_or_else(stale)?!=format!("{}\n",ctx.repo.head_oid).as_bytes(){return Err(stale());}
        let refs=super::ref_diagnostics::refs(&snapshot,ctx.oid_len)?;
        let mut names=Vec::<String>::new();let mut tips=Vec::<String>::new();
        for (name,row) in refs{
            let folded=name.to_ascii_lowercase();
            if folded=="refs/replace"||folded.starts_with("refs/replace/"){return Err(unsupported());}
            if folded!="refs/heads"&&!folded.starts_with("refs/heads/"){continue;}
            let tail=name.strip_prefix("refs/heads/").ok_or_else(unsupported)?;
            if !super::config_overview::review_branch_tail(tail)||row.state!="direct"||!is_oid(&row.oid,ctx.oid_len)||names.len()==100{return Err(unsupported());}
            if names.iter().any(|n|n==&folded||prefix_related(n.as_bytes(),folded.as_bytes())){return Err(unsupported());}
            names.push(folded);
            if !tips.iter().any(|t|t==&row.oid){tips.push(row.oid);}
        }
        Ok((snapshot,tips))
    }
    async fn detached_uncontained(&self,ctx:&Context,private:&Path,c:&Cancel)->Result<(super::ref_diagnostics::Snapshot,u32,bool)>{
        super::fixed_graph::graph_layout(ctx)?;
        self.graph_shallow_guard(ctx,c).await?;
        let (raw,tips)=self.detached_local_branches(ctx,c)?;
        let ids=std::iter::once(&ctx.repo.head_oid).chain(tips.iter());
        let input=ids.clone().map(|id|format!("{id}\n")).collect::<String>();
        let expected=ids.map(|id|format!("{id} commit\n")).collect::<String>();
        let args=["cat-file","--batch-check=%(objectname) %(objecttype)"].map(str::to_owned);
        let (code,types)=Box::pin(self.run_child(self.command(Some(private),&args),Some(input.into_bytes()),c.clone(),Duration::from_secs(8),true,None,16*1024)).await?;
        if code!=Some(0)||types!=expected.as_bytes(){return Err(unsupported());}
        let mut args=vec!["rev-list".into(),"--max-count=501".into(),ctx.repo.head_oid.clone()];
        if !tips.is_empty(){args.push("--not".into());args.extend(tips);}
        args.push("--".into());
        // Private config and immutable object IDs, not source revision names.
        // A monitored child rejects any success with stderr.
        let (code,out)=Box::pin(self.run_child(self.command(Some(private),&args),None,c.clone(),Duration::from_secs(8),true,None,64*1024)).await?;
        if code!=Some(0){return Err(failed());}
        let mut rows=HashSet::new();
        if !out.is_empty(){
            for line in out.strip_suffix(b"\n").ok_or_else(failed)?.split(|b|*b==b'\n'){
                let id=std::str::from_utf8(line).map_err(|_|failed())?;
                if !is_oid(id,ctx.oid_len)||rows.len()>=501||!rows.insert(id){return Err(failed());}
            }
            if !rows.contains(ctx.repo.head_oid.as_str()){return Err(failed());}
        }
        if self.detached_local_branches(ctx,c)?.0!=raw{return Err(failure(ErrorCode::StaleContext,"本地分支发生变化，请重新复核分离提交"));}
        self.graph_shallow_guard(ctx,c).await?;super::fixed_graph::graph_layout(ctx)?;
        let count=rows.len() as u32;Ok((raw,count,count==501))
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
        let leaving=ctx.head_ref_raw.is_empty()&&q.head_oid!=q.target_oid;
        let detached=if leaving&&config.files_backend&&!config.partial_clone_markers&&config.object_format==Some(ctx.repo.object_format.as_str()){
            match Box::pin(self.detached_uncontained(ctx,cap.scratch.path(),&cancel)).await{
                Ok(v)=>Some(v),
                Err(f) if f.code==ErrorCode::Canceled as i32||f.code==ErrorCode::StaleContext as i32=>return Err(f),
                Err(_)=>None, // explicit Unknown; cannot infer a count
            }
        }else{None};
        if Box::pin(self.switch_branch_observation(ctx,q,&cancel)).await?!=branch{
            return Err(failure(ErrorCode::StaleContext,"分支或工作树注册信息变化，请刷新"));
        }
        Box::pin(self.verify_staged_capture(ctx,&cap,&cancel)).await?;
        Box::pin(self.reset_guard(ctx,&cancel)).await?;
        config.recheck(&cancel).await?;
        if let Some((raw,_,_))=&detached{
            self.graph_shallow_guard(ctx,&cancel).await?;
            Box::pin(self.verify_staged_capture(ctx,&cap,&cancel)).await?;
            Box::pin(self.reset_guard(ctx,&cancel)).await?;
            config.recheck(&cancel).await?;
            super::fixed_graph::graph_layout(ctx)?;
            // Complete native/asynchronous observations first. The final
            // bounded ref/HEAD snapshot is the last source evidence read.
            if &self.detached_local_branches(ctx,&cancel)?.0!=raw{return Err(failure(ErrorCode::StaleContext,"本地分支发生变化，请重新复核分离提交"));}
            super::fixed_graph::graph_layout(ctx)?;
            // DraftConfig::recheck contains no suspension point.
            config.recheck(&cancel).await?;
        }
        if *cancel.borrow(){return Err(canceled());}
        Ok(SwitchRisk{impact:Some(impact),local_branch:q.local_branch.clone(),other_worktree_uses_branch:branch.is_some_and(|(_,occupied)|occupied),
            leaving_detached_head:leaving,staged_path_prefix_overlap:prefix,
            detached_branch_reachability_verified:detached.is_some(),
            detached_uncontained_count:detached.as_ref().map_or(0,|(_,count,_)|*count),
            detached_count_truncated:detached.as_ref().is_some_and(|(_,_,truncated)|*truncated)})
    }
}
