//! GD228: ordinary selected upstream, bounded direct config and actual local
//! controlled receiver. No source changes, external credentials or transport.
use super::*;
use crate::pb::{OrdinaryUpstreamPrepare,OrdinaryUpstreamPlan,OrdinaryUpstreamRead,OrdinaryUpstreamObservation,
    OrdinaryUpstreamBindingState as Binding,OrdinaryUpstreamResultState as ResultState,OrdinaryUpstreamEditCandidate,OrdinaryUpstreamEditEvidence,
    OrdinaryFileKeysQuery,OrdinaryRawEvidence,LocalConfigQuery,TrackingDraftQuery};
use crate::worktree_capture::{LocalConfigObservation,Reader,Observation,Body};
use super::config_overview::{direct_context,records,review_remote_name,review_branch_tail,live_endpoint,live_challenge};
use std::collections::HashSet;
const MAX_EDIT_CANDIDATES:usize=32;
const MAX_SELECTED_EDITS:usize=4;

pub(super) struct UpstreamReceipt{
    plan:OrdinaryUpstreamPlan,config:LocalConfigObservation,reader:Reader,
    head:Observation,branch:Observation,tracking:Observation,target:crate::owned_remote::LiveTarget,
}
impl Context{pub fn discard_ordinary_upstream(&mut self){self.ordinary_upstream=None;}}
fn stale_upstream()->Failure{failure(ErrorCode::StaleContext,"所选上游、配置、本地 HEAD 或跟踪引用已变化，请重新读取")}
fn source_scope(ctx:&Context,tree:&str)->Result<()>{
    direct_context(ctx,tree)?;
    if ctx.repo.bare||ctx.repo.shallow||ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(stale_upstream());}
    Ok(())
}
fn raw_value(obs:&Observation)->Option<&[u8]>{match &obs.body{Body::Regular{bytes,..}=>Some(bytes),Body::Missing=>None}}
fn oid_value(obs:&Observation,len:usize)->Option<String>{
    let text=std::str::from_utf8(raw_value(obs)?).ok()?.strip_suffix('\n')?;
    if !is_oid(text,len)||text.bytes().all(|b|b==b'0'){return None;}Some(text.into())
}
fn binding_state(raw:&[u8],branch:&str,name:&str)->Result<Binding>{
    let remote_key=format!("branch.{branch}.remote");let merge_key=format!("branch.{branch}.merge");
    let fetch_key=format!("remote.{name}.fetch");let normal=format!("refs/heads/*:refs/remotes/{name}/*");let forced=format!("+{normal}");
    let mut remotes=vec![];let mut merges=vec![];let mut fetch=vec![];
    for (k,v) in records(raw)?{
        if k==remote_key.as_bytes(){remotes.push(v);}
        if k==merge_key.as_bytes(){merges.push(v);}
        if k==fetch_key.as_bytes(){fetch.push(v);}
    }
    if remotes.is_empty()||merges.is_empty(){return Ok(Binding::AssociationMissing);}
    if remotes.as_slice()!=[name.as_bytes()]||merges.as_slice()!=[b"refs/heads/main".as_slice()]||fetch.len()!=1||
        fetch[0]!=normal.as_bytes()&&fetch[0]!=forced.as_bytes(){return Ok(Binding::AssociationMismatch);}
    Ok(Binding::Ready)
}
impl UpstreamReceipt{
    fn check(&self,ctx:&Context,c:&Cancel)->Result<()>{
        source_scope(ctx,&self.plan.tree_id)?;
        self.config.recheck(c)?;self.reader.recheck(b"HEAD",&self.head,c)?;
        self.reader.recheck(self.plan.local_branch.as_bytes(),&self.branch,c)?;
        self.reader.recheck(self.plan.tracking_ref.as_bytes(),&self.tracking,c)?;
        source_scope(ctx,&self.plan.tree_id)?;
        if *c.borrow(){return Err(canceled());}Ok(())
    }
}
impl Git{
    async fn verify_native_upstream_binding(&self,ctx:&Context,p:&OrdinaryUpstreamPlan,c:&Cancel)->Result<()>{
        // Independently ask native Git what the exact direct branch config
        // actually means. These fixed read-only queries do not use a remote
        // URL or transfer; the caller already captured the config, HEAD and
        // tracking ref and rechecks them before/after.
        let reference=self.query(&ctx.cwd,&["rev-parse","--symbolic-full-name","@{u}"],c).await.map_err(|e|if *c.borrow(){e}else{stale_upstream()})?;
        let tip=self.query(&ctx.cwd,&["rev-parse","--verify","@{u}^{commit}"],c).await.map_err(|e|if *c.borrow(){e}else{stale_upstream()})?;
        if reference!=format!("{}\n",p.tracking_ref).as_bytes()||tip!=format!("{}\n",p.tracking_oid).as_bytes(){return Err(stale_upstream());}Ok(())
    }
    pub async fn ordinary_upstream_prepare(&self,ctx:&mut Context,q:&OrdinaryUpstreamPrepare,cancel:Cancel)->Result<OrdinaryUpstreamPlan>{
        ctx.discard_ordinary_upstream();
        if !review_remote_name(&q.remote_name){return Err(invalid());}
        source_scope(ctx,&q.tree_id)?;
        let tail=ctx.head_ref_raw.strip_prefix("refs/heads/").filter(|s|review_branch_tail(s)).ok_or_else(unsupported)?;
        if !is_oid(&ctx.repo.head_oid,ctx.oid_len){return Err(unsupported());}
        let config=LocalConfigObservation::capture(Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir),&cancel)?;
        let raw=Box::pin(self.direct_config_records(ctx,&LocalConfigQuery{tree_id:q.tree_id.clone()},&cancel)).await?;
        let reader=Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?;
        let head=reader.capture(b"HEAD",&cancel)?;let branch=reader.capture(ctx.head_ref_raw.as_bytes(),&cancel)?;
        if raw_value(&head)!=Some(format!("ref: {}\n",ctx.head_ref_raw).as_bytes())||oid_value(&branch,ctx.oid_len).as_deref()!=Some(ctx.repo.head_oid.as_str()){return Err(stale_upstream());}
        let mut plan=OrdinaryUpstreamPlan{tree_id:q.tree_id.clone(),remote_name:q.remote_name.clone(),local_branch:ctx.head_ref_raw.clone(),local_head_oid:ctx.repo.head_oid.clone(),..Default::default()};
        let finish=|plan:OrdinaryUpstreamPlan|->Result<OrdinaryUpstreamPlan>{
            config.recheck(&cancel)?;reader.recheck(b"HEAD",&head,&cancel)?;reader.recheck(ctx.head_ref_raw.as_bytes(),&branch,&cancel)?;
            source_scope(ctx,&q.tree_id)?;Ok(plan)
        };
        let binding=binding_state(&raw,tail,&q.remote_name)?;
        plan.binding=binding as i32;
        if binding!=Binding::Ready{return finish(plan);}
        plan.tracking_ref=format!("refs/remotes/{}/main",q.remote_name);
        let tracking=match reader.capture(plan.tracking_ref.as_bytes(),&cancel){
            Ok(o)=>o,Err(e) if e.code==ErrorCode::Unsupported as i32=>{plan.binding=Binding::TrackingUnavailable as i32;return finish(plan);},Err(e)=>return Err(e),
        };
        let Some(tracking_oid)=oid_value(&tracking,ctx.oid_len)else{
            plan.binding=Binding::TrackingUnavailable as i32;reader.recheck(plan.tracking_ref.as_bytes(),&tracking,&cancel)?;return finish(plan);
        };
        plan.tracking_oid=tracking_oid;
        let url=match live_endpoint(&raw,&q.remote_name){Ok(v)=>v,Err(e) if e.code==ErrorCode::Unsupported as i32=>{plan.binding=Binding::TargetUnsupported as i32;reader.recheck(plan.tracking_ref.as_bytes(),&tracking,&cancel)?;return finish(plan);},Err(e)=>return Err(e)};
        let target=match crate::owned_remote::LiveTarget::prepare(self.exe.clone(),url,cancel.clone()).await{
            Ok(t)=>t,Err(e) if matches!(ErrorCode::try_from(e.code),Ok(ErrorCode::Unsupported|ErrorCode::StaleContext))=>{plan.binding=Binding::TargetUnsupported as i32;reader.recheck(plan.tracking_ref.as_bytes(),&tracking,&cancel)?;return finish(plan);},Err(e)=>return Err(e),
        };
        // Candidate names from the verified private index, no working tree
        // bytes until separately selected and explicitly consented.
        let git=self.clone();let pinned=ctx.clone();let tree=q.tree_id.clone();let worker=cancel.clone();
        match tokio::spawn(async move{Box::pin(git.ordinary_file_keys(&pinned,&OrdinaryFileKeysQuery{tree_id:tree},worker)).await}).await.map_err(|_|failed())?{
            Ok(keys)=>{
                plan.index_snapshot=keys.index_snapshot;plan.edits_available=true;
                plan.edit_candidates_truncated=keys.truncated||keys.excluded>0||keys.keys.len()>MAX_EDIT_CANDIDATES;
                plan.edit_candidates=keys.keys.into_iter().take(MAX_EDIT_CANDIDATES).map(|k|OrdinaryUpstreamEditCandidate{path_key:k.path_key,display_path:k.display_path}).collect();
            },
            Err(e) if matches!(ErrorCode::try_from(e.code),Ok(ErrorCode::Unsupported|ErrorCode::ResourceLimit))=>{},
            Err(e)=>return Err(e),
        }
        plan.receipt_id=live_challenge()?.to_vec();
        let receipt=UpstreamReceipt{plan:plan.clone(),config,reader,head,branch,tracking,target};
        receipt.check(ctx,&cancel)?;ctx.ordinary_upstream=Some(Arc::new(receipt));Ok(plan)
    }
    pub async fn ordinary_upstream_read(&self,ctx:&mut Context,q:&OrdinaryUpstreamRead,cancel:Cancel)->Result<OrdinaryUpstreamObservation>{
        let receipt=ctx.ordinary_upstream.take().ok_or_else(stale_upstream)?;let p=&receipt.plan;
        if !q.explicitly_read_local_remote||q.tree_id!=p.tree_id||q.remote_name!=p.remote_name||q.receipt_id.len()!=32||q.receipt_id!=p.receipt_id||
            q.edit_path_keys.len()>MAX_SELECTED_EDITS||q.explicitly_read_selected_edits!=!q.edit_path_keys.is_empty(){return Err(stale_upstream());}
        let mut selected=HashSet::new();
        if !q.edit_path_keys.iter().all(|key|selected.insert(key)&&p.edit_candidates.iter().any(|candidate|candidate.path_key.as_slice()==key.as_slice())){return Err(invalid());}
        receipt.check(ctx,&cancel)?;
        Box::pin(self.verify_native_upstream_binding(ctx,p,&cancel)).await?;receipt.check(ctx,&cancel)?;
        let observed=receipt.target.read(self.exe.clone(),cancel.clone()).await;
        if *cancel.borrow(){return Err(canceled());}
        let mut actual_remote_oid=String::new();let mut native_remote_verified=false;
        let live_tip=match observed{
            Ok((format,tip)) if format==ctx.repo.object_format=>{native_remote_verified=true;actual_remote_oid=tip.clone().unwrap_or_default();tip},
            Ok(_)=>return Err(stale_upstream()),Err(_)=>None,
        };
        receipt.check(ctx,&cancel)?;
        let graph_query=TrackingDraftQuery{tree_id:p.tree_id.clone(),local_oid:p.local_head_oid.clone(),remote_ref:p.tracking_ref.clone()};
        let git=self.clone();let pinned=ctx.clone();let worker=cancel.clone();
        let graph=tokio::spawn(async move{Box::pin(git.tracking_draft(&pinned,&graph_query,worker)).await}).await.map_err(|_|failed())?;
        let (local_graph_verified,ahead,behind)=match graph{
            Ok(g)=>{if g.observed_remote_oid!=p.tracking_oid{return Err(stale_upstream());}(true,g.ahead,g.behind)},
            Err(e) if e.code==ErrorCode::Unsupported as i32=>(false,0,0),Err(e)=>return Err(e),
        };
        receipt.check(ctx,&cancel)?;
        let mut staged_count_known=false;let mut staged_count=0;let mut edits=Vec::new();
        if p.edits_available{
            let cap=Box::pin(self.capture_staged(ctx,&p.tree_id,cancel.clone())).await?;
            if cap.list.snapshot_id!=p.index_snapshot||cap.list.head_oid!=p.local_head_oid{return Err(stale_upstream());}
            staged_count_known=true;staged_count=u32::try_from(cap.list.files.len()).map_err(|_|limited())?;
            let mut seals=Vec::new();
            for key in &q.edit_path_keys{
                let candidate=p.edit_candidates.iter().find(|c|c.path_key.as_slice()==key.as_slice()).ok_or_else(invalid)?;
                let (evidence,seal)=Box::pin(self.ordinary_raw_observation(ctx,&cap,key,&cancel)).await?;
                if let Some(seal)=seal{seals.push((key.clone(),seal));}
                edits.push(OrdinaryUpstreamEditEvidence{path_key:key.clone(),display_path:candidate.display_path.clone(),raw_evidence:evidence as i32});
            }
            // Same private index and actual selected files must still be
            // observed. Unknown raw evidence never means clean.
            self.verify_staged_capture(ctx,&cap,&cancel).await?;
            let reader=Reader::open(Path::new(&ctx.repo.root),Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir))?;
            reader.require_bound_identity(cap.identity)?;
            for (key,seal) in &seals{if &reader.capture(key,&cancel)?.seal()!=seal{return Err(stale_upstream());}}
            // Recheck the actual enrolled receiver only after the potentially
            // time-consuming private local graph/file observations.
            if native_remote_verified&&receipt.target.read(self.exe.clone(),cancel.clone()).await?!=(ctx.repo.object_format.clone(),live_tip.clone()){return Err(stale_upstream());}
            self.verify_staged_capture(ctx,&cap,&cancel).await?;
            reader.require_bound_identity(cap.identity)?;
            for (key,seal) in &seals{if &reader.capture(key,&cancel)?.seal()!=seal{return Err(stale_upstream());}}
        }else if native_remote_verified&&receipt.target.read(self.exe.clone(),cancel.clone()).await?!=(ctx.repo.object_format.clone(),live_tip.clone()){return Err(stale_upstream());}
        receipt.check(ctx,&cancel)?;
        Box::pin(self.verify_native_upstream_binding(ctx,p,&cancel)).await?;receipt.check(ctx,&cancel)?;
        let state=if !native_remote_verified{ResultState::Unknown}
            else if actual_remote_oid.is_empty(){ResultState::TargetAbsent}
            else if actual_remote_oid!=p.tracking_oid{ResultState::TargetChanged}
            else if !local_graph_verified{ResultState::Unknown}
            else if p.local_head_oid==actual_remote_oid&&ahead==0&&behind==0{ResultState::Synced}
            else{ResultState::Unsynced};
        let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|_|failed())?.as_millis();
        Ok(OrdinaryUpstreamObservation{tree_id:p.tree_id.clone(),remote_name:p.remote_name.clone(),local_branch:p.local_branch.clone(),
            local_head_oid:p.local_head_oid.clone(),tracking_ref:p.tracking_ref.clone(),tracking_oid:p.tracking_oid.clone(),receipt_id:p.receipt_id.clone(),
            state:state as i32,actual_remote_oid,queried_unix_ms:i64::try_from(now).map_err(|_|failed())?,native_remote_verified,
            local_graph_verified,ahead,behind,staged_count_known,staged_count,selected_edits:edits,source_config_head_tracking_verified:true,
            network_used:false,source_write_performed:false,receipt_consumed:true,native_upstream_binding_verified:true})
    }
}
