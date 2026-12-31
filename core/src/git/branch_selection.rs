//! Actual selected local branch details (GD035). No remote transfer, checkout,
//! source index/ref mutation, guessed upstream, or registration path opening.
use super::*;
use super::{config_overview::{self,records,review_branch_tail,review_remote_name},ref_diagnostics,content_search::snippet};
use crate::{pb::{BranchSelectionQuery,BranchSelectionResult,WorktreeListQuery,LocalConfigQuery},worktree_capture::LocalConfigObservation};
use std::collections::BTreeMap;
fn stale()->Failure{failure(ErrorCode::StaleContext,"所选分支、当前 HEAD、上游或工作树登记已变化，请重新选择")}
fn tail(name:&str)->Result<&str>{name.strip_prefix("refs/heads/").filter(|s|review_branch_tail(s)).ok_or_else(invalid)}
fn exact_ref<'a>(refs:&'a BTreeMap<String,ref_diagnostics::Ref>,name:&str)->Result<&'a str>{refs.get(name).filter(|r|r.state=="direct"&&!r.oid.is_empty()).map(|r|r.oid.as_str()).ok_or_else(stale)}
fn direct_refs(ctx:&Context,q:&BranchSelectionQuery,c:&Cancel)->Result<ref_diagnostics::Snapshot>{
    config_overview::direct_context(ctx,&q.tree_id)?;
    if ctx.repo.bare||ctx.repo.shallow||!ctx.repo.sequence.is_empty()||ctx.repo.branches_truncated||
        q.expected_head_oid!=ctx.repo.head_oid||!is_oid(&q.expected_head_oid,ctx.oid_len)||!is_oid(&q.expected_tip_oid,ctx.oid_len)||
        !ctx.repo.branches.iter().any(|b|b.name==q.selected_ref&&b.oid==q.expected_tip_oid)||tail(&q.selected_ref).is_err(){return Err(invalid());}
    if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale());}
    super::fixed_graph::graph_layout(ctx)?;
    let gd=Path::new(&ctx.repo.git_dir);let root=crate::worktree_capture::open_root(gd)?;
    for name in ["shallow","shallow.lock"]{if super::commit_note::optional(root.symlink_metadata(name))?.is_some(){return Err(unsupported());}}
    let snap=ref_diagnostics::capture(&root,c)?;
    let refs=ref_diagnostics::refs(&snap,ctx.oid_len)?;
    if refs.keys().any(|name|name.to_ascii_lowercase().starts_with("refs/replace/")){return Err(unsupported());}
    if exact_ref(&refs,&q.selected_ref)?!=q.expected_tip_oid{return Err(stale());}
    let raw=snap.get("HEAD").ok_or_else(stale)?;
    if ctx.head_ref_raw.is_empty(){if raw!=format!("{}\n",q.expected_head_oid).as_bytes(){return Err(stale());}}
    else if tail(&ctx.head_ref_raw).is_err()||raw!=format!("ref: {}\n",ctx.head_ref_raw).as_bytes()||exact_ref(&refs,&ctx.head_ref_raw)?!=q.expected_head_oid{return Err(stale());}
    Ok(snap)
}
enum Upstream{None,Unsupported,Bound{reference:String,remote:String,merge:String,fetch:Option<String>}}
fn upstream(raw:&[u8],selected:&str)->Result<Upstream>{
    let branch=tail(selected)?;let remote_key=format!("branch.{branch}.remote");let merge_key=format!("branch.{branch}.merge");
    let rows=records(raw)?;
    let vals=|key:&str|rows.iter().filter_map(|(k,v)|(*k==key.as_bytes()).then_some(*v)).collect::<Vec<_>>();
    let remotes=vals(&remote_key);let merges=vals(&merge_key);
    if remotes.is_empty()&&merges.is_empty(){return Ok(Upstream::None);}
    if remotes.len()!=1||merges.len()!=1{return Ok(Upstream::Unsupported);}
    let Some(remote)=std::str::from_utf8(remotes[0]).ok().filter(|r|*r=="."||review_remote_name(r))else{return Ok(Upstream::Unsupported);};
    let Some(merge)=std::str::from_utf8(merges[0]).ok().filter(|r|tail(r).is_ok())else{return Ok(Upstream::Unsupported);};
    if remote=="."{return Ok(Upstream::Bound{reference:merge.into(),remote:remote.into(),merge:merge.into(),fetch:None});}
    let fetch_key=format!("remote.{remote}.fetch");let fetch=vals(&fetch_key);
    let normal=format!("refs/heads/*:refs/remotes/{remote}/*");let forced=format!("+{normal}");
    if fetch.len()!=1||fetch[0]!=normal.as_bytes()&&fetch[0]!=forced.as_bytes(){return Ok(Upstream::Unsupported);}
    Ok(Upstream::Bound{reference:format!("refs/remotes/{remote}/{}",tail(merge)?),remote:remote.into(),merge:merge.into(),
        fetch:Some(std::str::from_utf8(fetch[0]).map_err(|_|unsupported())?.into())})
}
impl Git{
    async fn selected_counts(&self,dir:&Path,left:&str,right:&str,len:usize,c:&Cancel)->Result<(u64,u64)>{
        for oid in [left,right]{if self.immutable_object_type(dir,oid,len,c).await?!="commit"{return Err(unsupported());}}
        let range=format!("{left}...{right}");
        let raw=self.query(dir,&["rev-list","--left-right","--count",&range,"--"],c).await?;
        let text=line(&raw)?;let (a,b)=text.split_once('\t').ok_or_else(failed)?;
        let number=|v:&str|v.parse::<u64>().ok().filter(|n|*n<=100000).ok_or_else(limited);
        Ok((number(a)?,number(b)?))
    }
    pub async fn branch_selection(&self,ctx:&Context,q:&BranchSelectionQuery,c:Cancel)->Result<BranchSelectionResult>{
        let identity=ctx.opened_identity.ok_or_else(stale)?;let before=direct_refs(ctx,q,&c)?;
        Self::staged_lock_free(ctx)?;let index=crate::staged_index::capture_physical(Path::new(&ctx.repo.git_dir),None,&c)?;
        let cfg=Box::pin(self.draft_config(ctx,&c)).await?;if !cfg.files_backend{return Err(unsupported());}
        let local=LocalConfigObservation::capture(Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir),&c)?;
        let raw=Box::pin(self.direct_config_records(ctx,&LocalConfigQuery{tree_id:q.tree_id.clone()},&c)).await?;
        let binding=upstream(&raw,&q.selected_ref)?;
        let wq=WorktreeListQuery{tree_id:q.tree_id.clone(),..Default::default()};let occupancy=Box::pin(self.worktree_list(ctx,&wq,c.clone())).await?;
        if occupancy.truncated||occupancy.entries.iter().filter(|w|w.current_path).count()!=1{return Err(unsupported());}
        let current=occupancy.entries.iter().find(|w|w.current_path).ok_or_else(stale)?;
        if current.branch!=ctx.head_ref_raw||current.head_oid!=q.expected_head_oid{return Err(stale());}
        let occupied=occupancy.entries.iter().filter(|w|!w.current_path&&w.branch==q.selected_ref).cloned().collect::<Vec<_>>();
        if occupied.iter().any(|w|w.head_oid!=q.expected_tip_oid){return Err(stale());}
        let refs=ref_diagnostics::refs(&before,ctx.oid_len)?;
        // Complete bounded private object copy, no source alternates/config
        // and no source branch/ref mutation. Graph counts are local only.
        let files=super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?;
        let cache=Box::pin(self.maintenance_copy(ctx,&q.tree_id,&files,&c)).await?;let dir=cache.path();
        self.storage_bound_objects(ctx,dir,&c).await?;
        let (selected_ahead_current,selected_behind_current)=Box::pin(self.selected_counts(dir,&q.expected_tip_oid,&q.expected_head_oid,ctx.oid_len,&c)).await?;
        let info=self.query(dir,&["show","-s","--no-notes","--no-show-signature","--format=%ct%x00%s",&q.expected_tip_oid],&c).await?;
        let info=info.strip_suffix(b"\n").ok_or_else(failed)?;let cut=info.iter().position(|b|*b==0).ok_or_else(failed)?;
        let stamp=std::str::from_utf8(&info[..cut]).map_err(|_|failed())?.parse::<i64>().map_err(|_|failed())?;
        let (subject,masked)=snippet(&info[cut+1..]);
        let mut result=BranchSelectionResult{selection:Some(q.clone()),current_ref:ctx.head_ref_raw.clone(),current_oid:q.expected_head_oid.clone(),selected_is_current:q.selected_ref==ctx.head_ref_raw,
            latest_subject:subject,latest_subject_masked:masked,latest_commit_unix:stamp,selected_ahead_current,selected_behind_current,
            occupied_elsewhere:!occupied.is_empty(),occupied_worktrees:occupied,local_only:true,last_fetch_known:false,..Default::default()};
        match binding{
            Upstream::None=>result.upstream_state="none".into(),
            Upstream::Unsupported=>result.upstream_state="unsupported".into(),
            Upstream::Bound{reference,remote,merge,fetch}=>{
                result.upstream_ref=reference.clone();
                if let Some(row)=refs.get(&reference){
                    if row.state!="direct"||row.oid.is_empty(){result.upstream_state="unsupported".into();}
                    else{
                        // Independently reproduce only the exact supported
                        // local association and two direct refs in private
                        // config; never read/use any remote URL or credentials.
                        self.query(dir,&["-c","core.hooksPath=/dev/null","update-ref",&q.selected_ref,&q.expected_tip_oid,""],&c).await?;
                        if reference!=q.selected_ref{self.query(dir,&["-c","core.hooksPath=/dev/null","update-ref",&reference,&row.oid,""],&c).await?;}
                        let branch=tail(&q.selected_ref)?;
                        self.query(dir,&["config",&format!("branch.{branch}.remote"),&remote],&c).await?;
                        self.query(dir,&["config",&format!("branch.{branch}.merge"),&merge],&c).await?;
                        if let Some(fetch)=fetch{self.query(dir,&["config",&format!("remote.{remote}.fetch"),&fetch],&c).await?;}
                        let observed=self.query(dir,&["for-each-ref","--format=%(refname)%00%(upstream)",&q.selected_ref],&c).await?;
                        if observed!=format!("{}\0{}\n",q.selected_ref,reference).as_bytes(){return Err(stale());}
                        let(a,b)=Box::pin(self.selected_counts(dir,&q.expected_tip_oid,&row.oid,ctx.oid_len,&c)).await?;
                        result.upstream_state="local_tracking".into();result.upstream_oid=row.oid.clone();result.ahead=a;result.behind=b;result.upstream_counts_known=true;
                    }
                }else{result.upstream_state="missing".into();}
            }
        }
        cfg.recheck(&c).await?;local.recheck(&c)?;
        if Box::pin(self.worktree_list(ctx,&wq,c.clone())).await?!=occupancy||direct_refs(ctx,q,&c)?!=before||preview_context_identity(ctx)?!=identity||
           crate::staged_index::capture_physical(Path::new(&ctx.repo.git_dir),None,&c)?!=index||super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?!=files{return Err(stale());}
        Self::staged_lock_free(ctx)?;local.recheck(&c)?;result.source_unchanged=true;Ok(result)
    }
}
