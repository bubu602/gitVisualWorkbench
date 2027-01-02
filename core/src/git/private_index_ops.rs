//! GD098–101 and GD105: private native index simulation and explicit
//! export to application-owned temporary directories. No source index/object
//! or worktree writes, live file reads, or arbitrary output destination.
use super::*;
use super::{commit_note::{paths,strict_oid},index_inspect::parse_rows,content_search::literal_os_path,draft_guard::DraftConfig};
use crate::pb::{IndexObjectQuery,IndexObjectResult,IndexInspectRow,IndexPreflightBlocker,IndexPreflightBlockerReason,PrivateExportQuery,PrivateExportResult,PrivateExportRow};
use std::io::{Read,Write};
use cap_fs_ext::{DirExt,FollowSymlinks,MetadataExt as CapMetadataExt,OpenOptionsFollowExt};
use cap_std::fs::{Dir,OpenOptions};

pub(super) fn safe_path(key:&[u8])->Result<()>{
    crate::backup_manifest::validate_path(key,if cfg!(windows){crate::backup_manifest::Platform::Windows}else{crate::backup_manifest::Platform::Unix}).map(|_|()).map_err(|_|invalid())
}
pub(super) fn digest_label(digest:Option<[u8;32]>)->String{
    digest.map(|s|s.iter().map(|b|format!("{b:02x}")).collect::<String>()).unwrap_or_default()
}
fn unresolved(row:&IndexInspectRow)->bool{row.stages.iter().any(|s|s.stage!=0)}
fn blocker(row:&IndexInspectRow,reason:IndexPreflightBlockerReason)->IndexPreflightBlocker{IndexPreflightBlocker{row:Some(row.clone()),reason:reason as i32}}
fn cap_identity(m:&cap_std::fs::Metadata)->(u64,u64){(CapMetadataExt::dev(m),CapMetadataExt::ino(m))}
fn private_export_parent(root:&Dir,path:&Path,create:bool)->Result<(Dir,std::ffi::OsString)>{
    let leaf=path.file_name().ok_or_else(invalid)?.to_owned();
    let mut parent=root.try_clone().map_err(|_|failed())?;
    for part in path.parent().ok_or_else(invalid)?.components(){
        let std::path::Component::Normal(name)=part else{return Err(invalid());};
        if create{match parent.create_dir(name){Ok(())=>(),Err(e)if e.kind()==std::io::ErrorKind::AlreadyExists=>(),_=>return Err(failed())}}
        parent=parent.open_dir_nofollow(name).map_err(|_|unsupported())?;
    }
    Ok((parent,leaf))
}
fn private_export_readback(root:&Dir,relative:&Path,size:u64,expected_sha:&str,expected_identity:(u64,u64),c:&Cancel)->Result<()>{
    if *c.borrow(){return Err(canceled());}
    let(parent,leaf)=private_export_parent(root,relative,false)?;
    let meta=parent.symlink_metadata(&leaf).map_err(|_|failed())?;
    if !meta.is_file()||CapMetadataExt::nlink(&meta)!=1||meta.len()!=size||cap_identity(&meta)!=expected_identity{return Err(failed());}
    let mut opt=OpenOptions::new();opt.read(true).follow(FollowSymlinks::No);
    let file=parent.open_with(&leaf,&opt).map_err(|_|failed())?;
    let opened=file.metadata().map_err(|_|failed())?;
    if !opened.is_file()||CapMetadataExt::nlink(&opened)!=1||opened.len()!=size||cap_identity(&opened)!=expected_identity{return Err(failed());}
    let mut raw=Vec::new();file.take(size+1).read_to_end(&mut raw).map_err(|_|failed())?;
    let after=parent.symlink_metadata(&leaf).map_err(|_|failed())?;
    if raw.len()as u64!=size||format!("{:x}",Sha256::digest(&raw))!=expected_sha||!after.is_file()||CapMetadataExt::nlink(&after)!=1||after.len()!=size||cap_identity(&after)!=expected_identity{return Err(failed());}
    Ok(())
}
/// A generated private directory is not a user-selectable index path. Check
/// the canonical root is distinct from all actual repository roots and both
/// fixed Git index names are absent via a non-following directory lookup.
/// Caller holds the live private-cache lease; a collision stops the task.
pub(super) fn read_tree_slot_absent(view:&cache_lease::Cache,source_roots:&[&Path])->Result<bool>{
    let dir=view.path();let actual=dir.canonicalize().map_err(|_|unsupported())?;
    if actual!=dir{return Err(unsupported());}
    for source in source_roots{
        let canonical=source.canonicalize().map_err(|_|unsupported())?;
        if actual.starts_with(&canonical)||canonical.starts_with(&actual){return Err(unsupported());}
    }
    view.fixed_index_names_absent().map_err(|_|unsupported())
}
fn read_tree_slot_id(dir:&Path)->Result<String>{
    let name=dir.file_name().and_then(|x|x.to_str()).ok_or_else(unsupported)?;
    let mut h=Sha256::new();h.update(b"gitdock/private-read-tree-slot/v1\0");h.update(name.as_bytes());
    Ok(format!("{:x}",h.finalize()))
}
#[derive(Clone,PartialEq,Eq)]
pub(super) struct TreePreview{
    pub tree_id:String,pub tree_oid:String,pub physical:staged_index::PhysicalSnapshot,
    pub repository:[(u64,u64);3],
}
impl Git{
    pub(super) async fn physical_index_preview(&self,ctx:&Context,cancel:&Cancel)->Result<Option<staged_index::PhysicalSnapshot>>{
        if ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(failure(ErrorCode::StaleContext,"仓库身份已变化，请重新打开"));}
        Self::staged_lock_free(ctx)?;
        let src=PathBuf::from(&ctx.repo.git_dir);let worker=cancel.clone();
        let physical=tokio::task::spawn_blocking(move||staged_index::capture_physical(&src,None,&worker)).await.map_err(|_|failed())??;
        Self::staged_lock_free(ctx)?;
        if ctx.opened_identity!=Some(repository_identity(&ctx.repo)?){return Err(failure(ErrorCode::StaleContext,"仓库身份已变化，请重新打开"));}
        Ok(physical)
    }
    pub(super) async fn private_index_context(&self,ctx:&Context,id:&str,copy:bool,cancel:&Cancel)->Result<(cache_lease::Cache,DraftConfig,Option<[u8;32]>)>{
        let(view,config,physical)=self.private_index_context_physical(ctx,id,copy,cancel).await?;
        Ok((view,config,physical.map(|p|p.digest)))
    }
    pub(super) async fn private_index_context_physical(&self,ctx:&Context,id:&str,copy:bool,cancel:&Cancel)->Result<(cache_lease::Cache,DraftConfig,Option<staged_index::PhysicalSnapshot>)>{
        if ctx.repo.bare&&copy{return Err(unsupported());}
        let(_,objects)=paths(ctx,id)?;let config=Box::pin(self.draft_config(ctx,cancel)).await?;
        let view=self.fixed_object_view(ctx,&objects,cancel).await?;
        let digest=if copy{
            Self::staged_lock_free(ctx)?;
            let src=PathBuf::from(&ctx.repo.git_dir);let dst=view.path().join("index");let worker=cancel.clone();
            tokio::task::spawn_blocking(move||staged_index::capture_physical(&src,Some(&dst),&worker)).await.map_err(|_|failed())??
        }else{None};
        Ok((view,config,digest))
    }
    pub(super) async fn private_index_recheck(&self,ctx:&Context,id:&str,config:&DraftConfig,copy:bool,digest:Option<[u8;32]>,cancel:&Cancel)->Result<()>{
        if copy{
            Self::staged_lock_free(ctx)?;
            let src=PathBuf::from(&ctx.repo.git_dir);let worker=cancel.clone();
            let again=tokio::task::spawn_blocking(move||staged_index::capture(&src,None,&worker)).await.map_err(|_|failed())??;
            if again!=digest{return Err(failure(ErrorCode::StaleContext,"实际索引已变化，请重新读取"));}
            Self::staged_lock_free(ctx)?;
        }
        paths(ctx,id)?;config.recheck(cancel).await
    }
    pub(super) async fn private_index_cmd(&self,dir:&Path,args:&[String],input:Option<Vec<u8>>,cap:usize,cancel:&Cancel)->Result<(Option<i32>,Vec<u8>)>{
        let mut command=self.command(Some(dir),args);
        command.env("GIT_DIR",history_index::git_path(dir)?).env("GIT_INDEX_FILE",history_index::git_path(&dir.join("index"))?);
        self.run_child(command,input,cancel.clone(),Duration::from_secs(15),true,None,cap).await
    }
    pub(super) async fn index_rows(&self,dir:&Path,len:usize,cancel:&Cancel)->Result<Vec<IndexInspectRow>>{
        let args=["ls-files","--stage","--sparse","-z"].map(str::to_owned);
        let(code,raw)=self.private_index_cmd(dir,&args,None,OUTPUT_LIMIT,cancel).await?;
        if code!=Some(0){return Err(unsupported());}parse_rows(&raw,len,b"",false)
    }
    async fn verified_regular_inventory(&self,dir:&Path,len:usize,cancel:&Cancel)->Result<crate::worktree_member::Inventory>{
        let args=["ls-files","--stage","--debug","--sparse","-z"].map(str::to_owned);
        let(code,raw)=self.private_index_cmd(dir,&args,None,crate::worktree_member::MAX_INVENTORY_OUTPUT,cancel).await?;
        if code!=Some(0){return Err(unsupported());}
        crate::worktree_member::tracked_candidates(&raw,len,if cfg!(windows){crate::backup_manifest::Platform::Windows}else{crate::backup_manifest::Platform::Unix})
            .map_err(|e|if matches!(e,crate::worktree_member::MemberError::Limit){limited()}else{unsupported()})
    }
    /// Verify and write a complete staged tree exclusively in the already
    /// allocated private copied-index/object view. Used by GD101 and the
    /// explicit GD103 continuation; neither may fall back to source index.
    pub(super) async fn write_private_index_tree(&self,dir:&Path,len:usize,cancel:&Cancel)->Result<(String,Vec<IndexInspectRow>,String)>{
        let before=self.index_rows(dir,len,cancel).await?;
        if before.iter().any(unresolved){return Ok(("conflict".into(),before,String::new()));}
        let inventory=self.verified_regular_inventory(dir,len,cancel).await?;
        if inventory.excluded as usize!=inventory.exceptions.len()||inventory.exceptions.iter().any(|e|!matches!(e.kind,crate::pb::IndexExceptionKind::IndexSymlink|crate::pb::IndexExceptionKind::IndexSubmodule)){
            return Ok(("unsupported_index_flags".into(),before,String::new()));
        }
        let started=Instant::now();
        for row in &before{
            if started.elapsed()>Duration::from_secs(30){return Err(limited());}
            let entry=row.stages.first().ok_or_else(unsupported)?;
            if row.stages.len()!=1{return Err(unsupported());}
            let expected=if entry.mode==0o160000{"commit"}else{"blob"};
            if !matches!(entry.mode,0o100644|0o100755|0o120000|0o160000)||self.immutable_object_type(dir,&entry.oid,len,cancel).await?!=expected{return Err(unsupported());}
        }
        let args=["write-tree".to_owned()];let(code,raw)=self.private_index_cmd(dir,&args,None,128,cancel).await?;
        if code!=Some(0){return Err(unsupported());}
        let tree=strict_oid(raw.strip_suffix(b"\n").ok_or_else(failed)?,len)?;
        if self.immutable_object_type(dir,&tree,len,cancel).await?!="tree"||before!=self.index_rows(dir,len,cancel).await?{return Err(failed());}
        Ok(("private_tree".into(),before,tree))
    }
    // Reuse the existing narrow selected live-hash capability; no generic
    // worktree reader in the private-index operation and no live bytes escape.
    // The one-shot receipt lives only in a cloned read context, so it cannot
    // arm or replay a user-facing live-hash request.
    async fn checked_mode_live_hash(&self,ctx:&Context,q:&IndexObjectQuery,expected_oid:&str,physical:&staged_index::PhysicalSnapshot,c:&Cancel)->Result<crate::pb::SelectedLiveHashObservation>{
        let stale=||failure(ErrorCode::StaleContext,"选中的索引或工作区文件已变化，请刷新差异后重新选择");
        if self.physical_index_preview(ctx,c).await?.as_ref()!=Some(physical){return Err(stale());}
        let mut scoped=ctx.clone();
        let input=crate::pb::SelectedLiveHashPrepare{tree_id:q.tree_id.clone(),path_key:q.path_key.clone()};
        let plan=Box::pin(self.selected_live_hash_prepare(&mut scoped,&input,c.clone())).await?;
        if plan.index_oid!=expected_oid||plan.tree_id!=q.tree_id||plan.path_key!=q.path_key||self.physical_index_preview(ctx,c).await?.as_ref()!=Some(physical){return Err(stale());}
        let input=crate::pb::SelectedLiveHashRead{tree_id:q.tree_id.clone(),path_key:q.path_key.clone(),receipt_id:plan.receipt_id.clone(),explicitly_read_raw:q.explicitly_verify_live};
        let observation=Box::pin(self.selected_live_hash_read(&mut scoped,&input,c.clone())).await?;
        if observation.index_oid!=expected_oid||observation.index_snapshot!=plan.index_snapshot||!observation.no_filters||!observation.source_rechecked||
            observation.source_write_performed||!observation.receipt_consumed||self.physical_index_preview(ctx,c).await?.as_ref()!=Some(physical){return Err(stale());}
        Ok(observation)
    }
    pub async fn index_object(&self,ctx:&Context,q:&IndexObjectQuery,cancel:Cancel)->Result<IndexObjectResult>{
        if !matches!(q.mode.as_str(),"read_tree"|"write_tree"|"chmod")||q.production_write||q.sync_worktree{return Err(unsupported());}
        if q.explicitly_verify_live{
            if !cfg!(target_os="linux")||q.mode!="chmod"||q.expected_snapshot.len()!=64||!is_oid(&q.expected_snapshot,64)||!is_oid(&q.expected_index_identity,64)||!q.tree_oid.is_empty(){return Err(unsupported());}
        }
        if q.mode=="read_tree"&&(!q.path_key.is_empty()||q.executable||!q.expected_snapshot.is_empty()||!q.expected_index_identity.is_empty()){
            return Err(unsupported());
        }
        let physical=if q.mode=="write_tree"||q.mode=="read_tree"{
            if q.mode=="write_tree"{*ctx.private_tree_preview.lock().map_err(|_|failed())?=None;}
            paths(ctx,&q.tree_id)?;
            self.physical_index_preview(ctx,&cancel).await?
        }else{None};
        let copy=q.mode!="read_tree";
        let(view,config,copied_physical)=self.private_index_context_physical(ctx,&q.tree_id,copy,&cancel).await?;
        let digest=copied_physical.as_ref().map(|p|p.digest);
        if q.mode=="write_tree"&&physical!=copied_physical{return Err(failure(ErrorCode::StaleContext,"原索引物理快照已变化"));}
        let mut result=IndexObjectResult{selection:Some(q.clone()),private_only:true,snapshot_id:digest_label(digest),index_identity:copied_physical.as_ref().map(|p|p.identity_token()).unwrap_or_default(),..Default::default()};
        let dir=view.path();let mut guarded_live=None;
        if !q.expected_index_identity.is_empty()&&(!copy||copied_physical.as_ref().map(|p|p.identity_token()).as_ref()!=Some(&q.expected_index_identity)){return Err(failure(ErrorCode::StaleContext,"原索引文件身份已变化，请重新读取"));}
        if copy&&!q.expected_snapshot.is_empty()&&q.expected_snapshot!=result.snapshot_id{return Err(failure(ErrorCode::StaleContext,"索引快照不一致"));}
        if q.mode=="read_tree"{
            strict_oid(q.tree_oid.as_bytes(),ctx.oid_len).map_err(|_|invalid())?;
            let lease=view.begin().map_err(|_|unsupported())?;
            let source_roots=[ctx.cwd.as_path(),Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir)];
            result.private_slot_id=read_tree_slot_id(dir)?;
            result.source_index_observed=true;result.source_index_present=physical.is_some();
            result.source_index_digest=digest_label(physical.as_ref().map(|p|p.digest));
            result.source_index_identity=physical.as_ref().map(|p|p.identity_token()).unwrap_or_default();
            result.private_slot_absent_verified=read_tree_slot_absent(&view,&source_roots)?;
            if !result.private_slot_absent_verified{
                // No native read-tree was launched. Never switch to a real
                // index or overwrite the collided fixed names. A new explicit
                // request allocates an independent generated private cache.
                result.status="private_slot_occupied".into();
            }else{
                if self.immutable_object_type(dir,&q.tree_oid,ctx.oid_len,&cancel).await?!="tree"{return Err(unsupported());}
                // Recheck immediately before the fixed native invocation.
                if !read_tree_slot_absent(&view,&source_roots)?{
                    result.private_slot_absent_verified=false;
                    result.status="private_slot_occupied".into();
                }else{
                    let args=["read-tree".to_owned(),q.tree_oid.clone()];let(code,_)=self.private_index_cmd(dir,&args,None,128,&cancel).await?;
                    if code!=Some(0){return Err(unsupported());}
                    match std::fs::symlink_metadata(dir.join("index.lock")){Err(e)if e.kind()==std::io::ErrorKind::NotFound=>(),_=>return Err(unsupported())}
                    // Native readback and physical file proof are independent
                    // of the before/after real index comparison. No raw bytes
                    // or temporary pathname are returned to the caller.
                    let private_dir=dir.to_path_buf();let worker=cancel.clone();
                    let private=tokio::task::spawn_blocking(move||staged_index::capture_physical(&private_dir,None,&worker)).await.map_err(|_|failed())??.ok_or_else(failed)?;
                    result.rows=self.index_rows(dir,ctx.oid_len,&cancel).await?;
                    let repeat_dir=dir.to_path_buf();let worker=cancel.clone();
                    let repeated=tokio::task::spawn_blocking(move||staged_index::capture_physical(&repeat_dir,None,&worker)).await.map_err(|_|failed())??.ok_or_else(failed)?;
                    if private!=repeated{return Err(failed());}
                    match std::fs::symlink_metadata(dir.join("index.lock")){Err(e)if e.kind()==std::io::ErrorKind::NotFound=>(),_=>return Err(unsupported())}
                    result.private_index_digest=digest_label(Some(private.digest));
                    result.tree_oid=q.tree_oid.clone();result.status="loaded_private".into();
                }
            }
            lease.finish().map_err(|_|failed())?;
        }else if digest.is_none(){if q.explicitly_verify_live{return Err(failure(ErrorCode::StaleContext,"实际索引已不存在，请重新读取"));}result.status="index_absent".into();}
        else{
            if q.mode=="write_tree"{
                let (status,rows,tree)=self.write_private_index_tree(dir,ctx.oid_len,&cancel).await?;
                if status=="conflict"{result.blockers=rows.iter().filter(|r|unresolved(r)).map(|r|blocker(r,IndexPreflightBlockerReason::IndexPreflightUnmerged)).collect();}
                result.status=status;result.rows=rows;result.tree_oid=tree;
            }else{
                let before=self.index_rows(dir,ctx.oid_len,&cancel).await?;
                let inventory=self.verified_regular_inventory(dir,ctx.oid_len,&cancel).await?;
                safe_path(&q.path_key)?;
                let selected=before.iter().find(|r|r.path_key==q.path_key).ok_or_else(unsupported)?;
                if !inventory.candidates.iter().any(|c|c.key==q.path_key){return Err(unsupported());}
                if selected.stages.len()!=1||selected.stages[0].stage!=0||!matches!(selected.stages[0].mode,0o100644|0o100755){return Err(unsupported());}
                let stage=&selected.stages[0];result.old_mode=stage.mode;
                let new_mode=if q.executable{0o100755}else{0o100644};
                result.new_mode=new_mode;result.content_oid=stage.oid.clone();
                if self.immutable_object_type(dir,&stage.oid,ctx.oid_len,&cancel).await?!="blob"{return Err(unsupported());}
                if q.explicitly_verify_live{
                    let observed=Box::pin(self.checked_mode_live_hash(ctx,q,&stage.oid,copied_physical.as_ref().ok_or_else(failed)?,&cancel)).await?;
                    result.live_oid=observed.oid.clone();result.live_bytes=observed.size;result.live_raw_verified=true;
                    guarded_live=Some(observed);
                }
                if result.live_raw_verified&&result.live_oid!=stage.oid{
                    // The selected live file differs. Never silently fold
                    // those bytes into a private or real index mode action.
                    result.rows=before;result.status="mode_blocked_live_differs".into();
                }else{
                    let mut data=format!("{new_mode:06o} {}\t",stage.oid).into_bytes();data.extend_from_slice(&q.path_key);data.push(0);
                    let args=["update-index","-z","--index-info"].map(str::to_owned);let(code,_)=self.private_index_cmd(dir,&args,Some(data),128,&cancel).await?;
                    if code!=Some(0){return Err(unsupported());}
                    let after=self.index_rows(dir,ctx.oid_len,&cancel).await?;
                    let mut expected=before.clone();expected.iter_mut().find(|r|r.path_key==q.path_key).ok_or_else(failed)?.stages[0].mode=new_mode;
                    if expected!=after{return Err(failed());}
                    result.rows=after;result.status=if result.live_raw_verified{"mode_simulated_live_verified"}else{"mode_simulated_live_unverified"}.into();result.private_mode_candidate_verified=result.live_raw_verified;
                }
            }
        }
        self.private_index_recheck(ctx,&q.tree_id,&config,copy,digest,&cancel).await?;
        if let Some(first)=guarded_live{
            let again=Box::pin(self.checked_mode_live_hash(ctx,q,&result.content_oid,copied_physical.as_ref().ok_or_else(failed)?,&cancel)).await?;
            if first.oid!=again.oid||first.size!=again.size||first.head_oid!=again.head_oid||first.index_oid!=again.index_oid||first.index_snapshot!=again.index_snapshot{
                return Err(failure(ErrorCode::StaleContext,"选中的活文件或索引在模式复核期间变化，请刷新差异"));
            }
            config.recheck(&cancel).await?;
        }
        if q.mode=="read_tree"{
            let again=self.physical_index_preview(ctx,&cancel).await?;
            if physical!=again{return Err(failure(ErrorCode::StaleContext,"实际索引在临时索引任务期间已变化；未应用临时结果"));}
            result.source_index_unchanged=true;
        }
        if q.mode=="write_tree"{
            let again=self.physical_index_preview(ctx,&cancel).await?;
            if physical!=again||physical.as_ref().map(|p|p.digest)!=digest{return Err(failure(ErrorCode::StaleContext,"原索引物理快照已变化"));}
            if result.status=="private_tree"{
                let preview=TreePreview{tree_id:q.tree_id.clone(),tree_oid:result.tree_oid.clone(),physical:physical.ok_or_else(failed)?,repository:ctx.opened_identity.ok_or_else(failed)?};
                *ctx.private_tree_preview.lock().map_err(|_|failed())?=Some(preview);
            }
        }
        Ok(result)
    }
    async fn private_export_recheck(&self,ctx:&Context,q:&PrivateExportQuery,config:&DraftConfig,copy:bool,physical:&Option<staged_index::PhysicalSnapshot>,identity:[(u64,u64);3],c:&Cancel)->Result<()>{
        self.private_index_recheck(ctx,&q.tree_id,config,copy,physical.as_ref().map(|p|p.digest),c).await?;
        if (copy&&self.physical_index_preview(ctx,c).await?.as_ref()!=physical.as_ref())||preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"原索引或仓库身份已变化，未公布临时副本"));}
        Ok(())
    }
    pub async fn private_export(&self,ctx:&Context,q:&PrivateExportQuery,cancel:Cancel)->Result<PrivateExportResult>{
        use IndexPreflightBlockerReason as Reason;
        if !q.confirm_private||q.external_destination||q.auto_open||!matches!(q.mode.as_str(),"index"|"blob"){return Err(failure(ErrorCode::Unsupported,"仅明确选定的应用私有临时副本；外部目录、真实工作树和自动打开未开放"));}
        if ctx.private_exports.lock().map_err(|_|failed())?.len()>=4{return Err(failure(ErrorCode::ResourceLimit,"本仓库临时副本达到四份；关闭仓库后清理"));}
        let identity=preview_context_identity(ctx)?;if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"仓库身份已变化，请重新打开"));}
        let copy=q.mode=="index";
        let(view,config,physical)=self.private_index_context_physical(ctx,&q.tree_id,copy,&cancel).await?;
        let digest=physical.as_ref().map(|p|p.digest);
        let mut result=PrivateExportResult{selection:Some(q.clone()),private_only:true,snapshot_id:digest_label(digest),index_identity:physical.as_ref().map(|p|p.identity_token()).unwrap_or_default(),..Default::default()};
        if !q.expected_index_identity.is_empty()&&q.expected_index_identity!=result.index_identity{return Err(failure(ErrorCode::StaleContext,"原索引文件身份已变化，请重新读取"));}
        let mut members=Vec::<(Vec<u8>,String,u32)>::new();
        if copy{
            if !q.expected_snapshot.is_empty()&&q.expected_snapshot!=result.snapshot_id{return Err(failure(ErrorCode::StaleContext,"索引快照不一致"));}
            if digest.is_none(){result.status="index_absent".into();self.private_export_recheck(ctx,q,&config,copy,&physical,identity,&cancel).await?;return Ok(result);}
            if q.all==!q.paths.is_empty(){return Err(invalid());}
            let requested=q.paths.iter().collect::<HashSet<_>>();
            if requested.len()!=q.paths.len()||requested.len()>32{return Err(invalid());}
            for path in &q.paths{safe_path(path)?;}
            let rows=self.index_rows(view.path(),ctx.oid_len,&cancel).await?;
            let selected=rows.into_iter().filter(|r|q.all||requested.contains(&r.path_key)).collect::<Vec<_>>();
            if !q.all&&selected.len()!=requested.len(){return Err(unsupported());}
            // Inspect actual conflict stages before consulting the regular
            // candidate filter; a mixed selection must not partially export
            // its valid siblings or disguise an unresolved path as a flag.
            for row in &selected{
                if unresolved(row){result.blockers.push(blocker(row,Reason::IndexPreflightUnmerged));}
                else if row.stages.len()!=1||!matches!(row.stages[0].mode,0o100644|0o100755){result.blockers.push(blocker(row,Reason::IndexPreflightSpecialOrFlags));}
            }
            if result.blockers.is_empty(){
                let inventory=self.verified_regular_inventory(view.path(),ctx.oid_len,&cancel).await?;
                let regular=inventory.candidates.into_iter().map(|c|c.key).collect::<HashSet<_>>();
                for row in &selected{
                    if !regular.contains(&row.path_key){result.blockers.push(blocker(row,Reason::IndexPreflightSpecialOrFlags));}
                }
            }
            if !result.blockers.is_empty(){
                result.conflicts=result.blockers.iter().filter_map(|b|b.row.as_ref().map(|r|r.display_path.clone())).collect();
                result.status="blocked_special_or_conflict".into();self.private_export_recheck(ctx,q,&config,copy,&physical,identity,&cancel).await?;return Ok(result);
            }
            for row in selected{
                safe_path(&row.path_key)?;members.push((row.path_key,row.stages[0].oid.clone(),row.stages[0].mode));
                if members.len()>128{return Err(limited());}
            }
        }else{
            strict_oid(q.blob_oid.as_bytes(),ctx.oid_len).map_err(|_|invalid())?;
            if q.all||!q.paths.is_empty()||!q.expected_snapshot.is_empty()||!q.expected_index_identity.is_empty(){return Err(invalid());}
            let kind=self.immutable_object_type(view.path(),&q.blob_oid,ctx.oid_len,&cancel).await?;
            result.observed_object_type=kind.clone();
            if kind!="blob"{
                // A native observed non-blob is not an extraction failure
                // masquerading as empty bytes. No output cache is allocated.
                if self.immutable_object_type(view.path(),&q.blob_oid,ctx.oid_len,&cancel).await?!=kind{return Err(failed());}
                result.status="object_type_not_blob".into();
                self.private_export_recheck(ctx,q,&config,copy,&physical,identity,&cancel).await?;
                return Ok(result);
            }
            members.push((b"blob.bin".to_vec(),q.blob_oid.clone(),0o100644));
        }
        if members.is_empty(){result.status="empty".into();self.private_export_recheck(ctx,q,&config,copy,&physical,identity,&cancel).await?;return Ok(result);}
        let output=Self::private_git_cache(ctx,None)?;let root=output.path().join("files");std::fs::create_dir(&root).map_err(|_|failed())?;
        let dir=crate::worktree_capture::open_root(&root)?;let root_identity=cap_identity(&dir.dir_metadata().map_err(|_|failed())?);
        let mut total=0usize;let started=Instant::now();let mut verified=Vec::new();
        for(key,oid,mode)in members{
            if started.elapsed()>Duration::from_secs(30){return Err(limited());}
            if *cancel.borrow(){return Err(canceled());}
            let selection::Blob::Regular{bytes,..}=Box::pin(self.preview_blob_bounded(view.path(),mode,&oid,4*1024*1024,&cancel)).await?else{return Err(unsupported());};
            total=total.checked_add(bytes.len()).ok_or_else(limited)?;if total>16*1024*1024{return Err(limited());}
            let relative=PathBuf::from(literal_os_path(&key)?);let(parent,leaf)=private_export_parent(&dir,&relative,true)?;
            let mut options=OpenOptions::new();options.write(true).create_new(true).follow(FollowSymlinks::No);
            #[cfg(unix)]{use cap_std::fs::OpenOptionsExt;options.mode(0o600);}
            let mut file=parent.open_with(&leaf,&options).map_err(|_|failed())?;let metadata=file.metadata().map_err(|_|failed())?;
            if !metadata.is_file()||CapMetadataExt::nlink(&metadata)!=1{return Err(failed());}let file_identity=cap_identity(&metadata);
            file.write_all(&bytes).map_err(|_|failed())?;file.sync_all().map_err(|_|failed())?;drop(file);
            let sha256=format!("{:x}",Sha256::digest(&bytes));let size=bytes.len()as u64;
            private_export_readback(&dir,&relative,size,&sha256,file_identity,&cancel)?;
            verified.push((relative,file_identity,sha256.clone(),size));
            result.rows.push(PrivateExportRow{display_path:path_display(&key),oid,size,mode,sha256,readback_verified:true,path_key:key});
        }
        // No private path is disclosed before all candidate files independently
        // read back, the original source scope is rechecked and the output
        // directory identity still matches. Never publish into a caller path.
        let again=crate::worktree_capture::open_root(&root)?;
        if cap_identity(&again.dir_metadata().map_err(|_|failed())?)!=root_identity{return Err(failed());}
        for (path,id,sha,size) in &verified{private_export_readback(&again,path,*size,sha,*id,&cancel)?;}
        self.private_export_recheck(ctx,q,&config,copy,&physical,identity,&cancel).await?;
        let published=if copy{root.clone()}else{root.join("blob.bin")};result.output_path=path_string(&published)?;
        result.status="private_exported".into();result.private_output_verified=true;
        let mut retained=ctx.private_exports.lock().map_err(|_|failed())?;
        if retained.len()>=4{return Err(limited());}retained.push(output);
        Ok(result)
    }
}


#[cfg(test)]
mod read_tree_slots{
    use super::*;
    #[test]
    fn actual_generated_slot_collision_lock_and_source_alias_refused(){
        let temp=tempfile::tempdir().unwrap();let root=temp.path().canonicalize().unwrap();
        let source=root.join("source");std::fs::create_dir(&source).unwrap();
        std::fs::write(source.join("index"),b"actual source fixture index").unwrap();
        let first=cache_lease::Cache::new(&root).unwrap();let first_use=first.begin().unwrap();
        assert!(read_tree_slot_absent(&first,&[&source]).unwrap());
        // A pre-existing leaf or lock is an actual collision, not permission
        // to overwrite or run read-tree against the original index.
        std::fs::write(first.path().join("index"),b"occupied fixture").unwrap();
        assert!(!read_tree_slot_absent(&first,&[&source]).unwrap());
        assert_eq!(std::fs::read(first.path().join("index")).unwrap(),b"occupied fixture");
        std::fs::remove_file(first.path().join("index")).unwrap();std::fs::write(first.path().join("index.lock"),b"occupied lock").unwrap();
        assert!(!read_tree_slot_absent(&first,&[&source]).unwrap());
        assert_eq!(std::fs::read(first.path().join("index.lock")).unwrap(),b"occupied lock");
        std::fs::remove_file(first.path().join("index.lock")).unwrap();
        assert!(read_tree_slot_absent(&first,&[first.path()]).is_err());
        #[cfg(unix)]{
            std::os::unix::fs::symlink(source.join("index"),first.path().join("index")).unwrap();
            assert!(!read_tree_slot_absent(&first,&[&source]).unwrap());
            std::fs::remove_file(first.path().join("index")).unwrap();
            std::fs::hard_link(source.join("index"),first.path().join("index")).unwrap();
            assert!(!read_tree_slot_absent(&first,&[&source]).unwrap());
            std::fs::remove_file(first.path().join("index")).unwrap();
        }
        assert_eq!(std::fs::read(source.join("index")).unwrap(),b"actual source fixture index");
        // A fresh explicit allocation never reuses collided slot identity.
        let second=cache_lease::Cache::new(&root).unwrap();let second_use=second.begin().unwrap();
        assert_ne!(read_tree_slot_id(first.path()).unwrap(),read_tree_slot_id(second.path()).unwrap());
        assert!(read_tree_slot_absent(&second,&[&source]).unwrap());
        second_use.finish().unwrap();first_use.finish().unwrap();
    }
}
