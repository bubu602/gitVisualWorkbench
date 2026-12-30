//! GD096 narrow selected live blob digest. The old generic live file_hash
//! capability remains refused. No raw working-tree byte is read at prepare.
use super::*;
use crate::pb::{SelectedLiveHashPrepare,SelectedLiveHashRead,SelectedLiveHashPlan,SelectedLiveHashObservation};
use crate::worktree_capture::{Reader,Body};
use super::content_search::{literal_os_path,path_blob,valid_path};
use super::draft_guard::DraftConfig;
const MAX_BYTES:usize=4*1024*1024;
const TTL:Duration=Duration::from_secs(120);

pub(super) struct LiveHashReceipt{
    plan:SelectedLiveHashPlan,started:Instant,identity:[(u64,u64);3],index_digest:[u8;32],config:DraftConfig,reader:Reader,
}
impl Context{pub fn discard_selected_live_hash(&mut self){self.selected_live_hash=None;}}
fn stale_hash()->Failure{failure(ErrorCode::StaleContext,"选中的文件、索引或仓库上下文已变化；请重新计算")}
fn scope(ctx:&Context,tree:&str)->Result<[(u64,u64);3]>{
    if !cfg!(target_os="linux"){return Err(unsupported());}
    super::config_overview::direct_context(ctx,tree)?;
    if ctx.repo.bare||!is_oid(&ctx.repo.head_oid,ctx.oid_len){return Err(unsupported());}
    let identity=preview_context_identity(ctx)?;
    if ctx.opened_identity!=Some(identity){return Err(stale_hash());}
    Git::staged_lock_free(ctx)?;super::fixed_graph::graph_layout(ctx)?;Ok(identity)
}
fn key_check(key:&[u8])->Result<()>{
    if !valid_path(key){return Err(invalid());}
    crate::backup_manifest::validate_path(key,crate::backup_manifest::Platform::Unix).map_err(|_|unsupported())?;Ok(())
}
impl Git{
    async fn hash_membership(&self,ctx:&Context,cap:&StagedCapture,key:&[u8],c:&Cancel)->Result<(String,String)>{
        Self::verify_private_index_copy(cap,c).await?;
        let member=Box::pin(self.lookup_private_regular_member(ctx,cap,key,c.clone())).await?;
        let index_oid=String::from_utf8(member.oid).map_err(|_|failed())?;
        if self.immutable_object_type(cap.scratch.path(),&index_oid,ctx.oid_len,c).await?!="blob"{return Err(unsupported());}
        let args=["--literal-pathspecs","ls-tree","-z","--full-tree",&ctx.repo.head_oid,"--"].map(str::to_owned);
        let mut cmd=self.command(Some(cap.scratch.path()),&args);cmd.arg(literal_os_path(key)?);
        let(code,raw)=self.run_child(cmd,None,c.clone(),Duration::from_secs(15),true,None,64*1024).await?;
        if code!=Some(0){return Err(unsupported());}
        let(_,head_blob)=path_blob(&raw,key,ctx.oid_len)?;
        if self.immutable_object_type(cap.scratch.path(),&head_blob,ctx.oid_len,c).await?!="blob"{return Err(unsupported());}
        Self::verify_private_index_copy(cap,c).await?;self.verify_staged_capture(ctx,cap,c).await?;
        Ok((index_oid,head_blob))
    }
    pub async fn selected_live_hash_prepare(&self,ctx:&mut Context,q:&SelectedLiveHashPrepare,cancel:Cancel)->Result<SelectedLiveHashPlan>{
        ctx.discard_selected_live_hash();let started=Instant::now();key_check(&q.path_key)?;let identity=scope(ctx,&q.tree_id)?;
        // Draft guard parses the exact local config in a private directory;
        // no external include or worktree redirection is accepted.
        let config=Box::pin(self.draft_config(ctx,&cancel)).await?;if !config.files_backend{return Err(unsupported());}
        let cap=Box::pin(self.capture_staged(ctx,&q.tree_id,cancel.clone())).await?;
        if cap.identity!=identity{return Err(stale_hash());}
        let (index_oid,head_blob_oid)=Box::pin(self.hash_membership(ctx,&cap,&q.path_key,&cancel)).await?;
        let reader=Reader::open(Path::new(&ctx.repo.root),Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir))?;
        reader.require_bound_identity(identity)?;
        let index_digest=cap.digest.ok_or_else(unsupported)?;
        config.recheck(&cancel).await?;if started.elapsed()>=TTL||scope(ctx,&q.tree_id)?!=identity{return Err(stale_hash());}
        let plan=SelectedLiveHashPlan{tree_id:q.tree_id.clone(),path_key:q.path_key.clone(),receipt_id:super::config_overview::live_challenge()?.to_vec(),
            head_oid:ctx.repo.head_oid.clone(),head_blob_oid,index_oid,index_snapshot:cap.list.snapshot_id.clone(),object_format:ctx.repo.object_format.clone(),max_bytes:MAX_BYTES as u64};
        if *cancel.borrow(){return Err(canceled());}
        ctx.selected_live_hash=Some(Arc::new(LiveHashReceipt{plan:plan.clone(),started,identity,index_digest,config,reader}));Ok(plan)
    }
    pub async fn selected_live_hash_read(&self,ctx:&mut Context,q:&SelectedLiveHashRead,cancel:Cancel)->Result<SelectedLiveHashObservation>{
        let r=ctx.selected_live_hash.take().ok_or_else(stale_hash)?;let p=&r.plan;
        if !q.explicitly_read_raw||q.tree_id!=p.tree_id||q.path_key!=p.path_key||q.receipt_id.len()!=32||q.receipt_id!=p.receipt_id{return Err(stale_hash());}
        let check=||->Result<()>{if r.started.elapsed()>=TTL||scope(ctx,&q.tree_id)?!=r.identity||ctx.repo.head_oid!=p.head_oid||ctx.repo.object_format!=p.object_format{return Err(stale_hash());}r.reader.require_bound_identity(r.identity)?;if *cancel.borrow(){return Err(canceled());}Ok(())};
        check()?;r.config.recheck(&cancel).await?;
        let cap=Box::pin(self.capture_staged(ctx,&q.tree_id,cancel.clone())).await?;
        if cap.identity!=r.identity||cap.digest!=Some(r.index_digest)||cap.list.snapshot_id!=p.index_snapshot{return Err(stale_hash());}
        if Box::pin(self.hash_membership(ctx,&cap,&q.path_key,&cancel)).await?!=(p.index_oid.clone(),p.head_blob_oid.clone()){return Err(stale_hash());}
        r.config.recheck(&cancel).await?;check()?;
        // Exactly this path is now authorized. Reader uses nofollow and
        // same-mount identity, rejects hardlinks and metadata paths, and
        // reads twice under a 4 MiB ceiling. No raw bytes escape this worker.
        let saved=r.clone();let key=q.path_key.clone();let worker=cancel.clone();
        let observed=tokio::task::spawn_blocking(move||saved.reader.capture(&key,&worker)).await.map_err(|_|failed())??;
        let Body::Regular{bytes,..}=&observed.body else{return Err(unsupported());};
        if bytes.len()>MAX_BYTES{return Err(limited());}let size=bytes.len() as u64;
        let args=["hash-object","-t","blob","--no-filters","--stdin"].map(str::to_owned);
        let(code,out)=self.run_child(self.command(Some(cap.scratch.path()),&args),Some(bytes.clone()),cancel.clone(),Duration::from_secs(15),true,None,128).await?;
        if code!=Some(0){return Err(failed());}
        let oid=line(&out)?;if !is_oid(&oid,ctx.oid_len)||oid.bytes().all(|b|b==b'0'){return Err(failed());}
        if Box::pin(self.hash_membership(ctx,&cap,&q.path_key,&cancel)).await?!=(p.index_oid.clone(),p.head_blob_oid.clone()){return Err(stale_hash());}
        r.config.recheck(&cancel).await?;check()?;
        let observed=Arc::new(observed);let prior=observed.clone();let saved=r.clone();let key=q.path_key.clone();let worker=cancel.clone();
        tokio::task::spawn_blocking(move||saved.reader.recheck(&key,&prior,&worker)).await.map_err(|_|failed())??;
        self.verify_staged_capture(ctx,&cap,&cancel).await?;r.config.recheck(&cancel).await?;check()?;
        let saved=r.clone();let key=q.path_key.clone();let worker=cancel.clone();
        tokio::task::spawn_blocking(move||saved.reader.recheck(&key,&observed,&worker)).await.map_err(|_|failed())??;
        check()?;
        Ok(SelectedLiveHashObservation{tree_id:p.tree_id.clone(),path_key:p.path_key.clone(),receipt_id:p.receipt_id.clone(),head_oid:p.head_oid.clone(),
            head_blob_oid:p.head_blob_oid.clone(),index_oid:p.index_oid.clone(),index_snapshot:p.index_snapshot.clone(),object_format:p.object_format.clone(),
            oid,size,no_filters:true,source_rechecked:true,source_write_performed:false,receipt_consumed:true})
    }
}
