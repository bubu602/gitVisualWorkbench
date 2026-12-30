//! GD098–101 and GD105: private native index simulation and explicit
//! export to application-owned temporary directories. No source index/object
//! or worktree writes, live file reads, or arbitrary output destination.
use super::*;
use super::{commit_note::{paths,strict_oid},index_inspect::parse_rows,content_search::literal_os_path,draft_guard::DraftConfig};
use crate::pb::{IndexObjectQuery,IndexObjectResult,IndexInspectRow,PrivateExportQuery,PrivateExportResult,PrivateExportRow};
use std::io::Write;

pub(super) fn safe_path(key:&[u8])->Result<()>{
    crate::backup_manifest::validate_path(key,if cfg!(windows){crate::backup_manifest::Platform::Windows}else{crate::backup_manifest::Platform::Unix}).map(|_|()).map_err(|_|invalid())
}
pub(super) fn digest_label(digest:Option<[u8;32]>)->String{
    digest.map(|s|s.iter().map(|b|format!("{b:02x}")).collect::<String>()).unwrap_or_default()
}
impl Git{
    pub(super) async fn private_index_context(&self,ctx:&Context,id:&str,copy:bool,cancel:&Cancel)->Result<(cache_lease::Cache,DraftConfig,Option<[u8;32]>)>{
        if ctx.repo.bare&&copy{return Err(unsupported());}
        let(_,objects)=paths(ctx,id)?;let config=Box::pin(self.draft_config(ctx,cancel)).await?;
        let view=self.fixed_object_view(ctx,&objects,cancel).await?;
        let digest=if copy{
            Self::staged_lock_free(ctx)?;
            let src=PathBuf::from(&ctx.repo.git_dir);let dst=view.path().join("index");let worker=cancel.clone();
            tokio::task::spawn_blocking(move||staged_index::capture(&src,Some(&dst),&worker)).await.map_err(|_|failed())??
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
    pub async fn index_object(&self,ctx:&Context,q:&IndexObjectQuery,cancel:Cancel)->Result<IndexObjectResult>{
        if !matches!(q.mode.as_str(),"read_tree"|"write_tree"|"chmod")||q.production_write||q.sync_worktree{return Err(unsupported());}
        let copy=q.mode!="read_tree";
        let(view,config,digest)=self.private_index_context(ctx,&q.tree_id,copy,&cancel).await?;
        let mut result=IndexObjectResult{selection:Some(q.clone()),private_only:true,snapshot_id:digest_label(digest),..Default::default()};
        let dir=view.path();
        if copy&&!q.expected_snapshot.is_empty()&&q.expected_snapshot!=result.snapshot_id{return Err(failure(ErrorCode::StaleContext,"索引快照不一致"));}
        if q.mode=="read_tree"{
            strict_oid(q.tree_oid.as_bytes(),ctx.oid_len).map_err(|_|invalid())?;
            if self.immutable_object_type(dir,&q.tree_oid,ctx.oid_len,&cancel).await?!="tree"{return Err(unsupported());}
            match std::fs::symlink_metadata(dir.join("index")){Err(e)if e.kind()==std::io::ErrorKind::NotFound=>{},_=>return Err(unsupported())}
            let args=["read-tree".to_owned(),q.tree_oid.clone()];let(code,_)=self.private_index_cmd(dir,&args,None,128,&cancel).await?;
            if code!=Some(0){return Err(unsupported());}
            result.rows=self.index_rows(dir,ctx.oid_len,&cancel).await?;result.tree_oid=q.tree_oid.clone();result.status="loaded_private".into();
        }else if digest.is_none(){result.status="index_absent".into();}
        else{
            let before=self.index_rows(dir,ctx.oid_len,&cancel).await?;
            let inventory=self.verified_regular_inventory(dir,ctx.oid_len,&cancel).await?;
            if q.mode=="write_tree"{
                if before.iter().any(|r|r.stages.iter().any(|s|s.stage!=0)){result.status="conflict".into();result.rows=before;}
                else if inventory.excluded as usize!=inventory.exceptions.len()||inventory.exceptions.iter().any(|e|!matches!(e.kind,crate::pb::IndexExceptionKind::IndexSymlink|crate::pb::IndexExceptionKind::IndexSubmodule)){
                    result.status="unsupported_index_flags".into();result.rows=before;
                }else{
                    let started=Instant::now();
                    for row in &before{
                        if started.elapsed()>Duration::from_secs(30){return Err(limited());}
                        let entry=&row.stages[0];let expected=if entry.mode==0o160000{"commit"}else{"blob"};
                        if !matches!(entry.mode,0o100644|0o100755|0o120000|0o160000)||self.immutable_object_type(dir,&entry.oid,ctx.oid_len,&cancel).await?!=expected{return Err(unsupported());}
                    }
                    let args=["write-tree".to_owned()];let(code,raw)=self.private_index_cmd(dir,&args,None,128,&cancel).await?;
                    if code!=Some(0){return Err(unsupported());}
                    let tree=strict_oid(raw.strip_suffix(b"\n").ok_or_else(failed)?,ctx.oid_len)?;
                    if self.immutable_object_type(dir,&tree,ctx.oid_len,&cancel).await?!="tree"{return Err(unsupported());}
                    if before!=self.index_rows(dir,ctx.oid_len,&cancel).await?{return Err(failed());}
                    result.rows=before;result.tree_oid=tree;result.status="private_tree".into();
                }
            }else{
                safe_path(&q.path_key)?;
                let selected=before.iter().find(|r|r.path_key==q.path_key).ok_or_else(unsupported)?;
                if !inventory.candidates.iter().any(|c|c.key==q.path_key){return Err(unsupported());}
                if selected.stages.len()!=1||selected.stages[0].stage!=0||!matches!(selected.stages[0].mode,0o100644|0o100755){return Err(unsupported());}
                let stage=&selected.stages[0];result.old_mode=stage.mode;
                let new_mode=if q.executable{0o100755}else{0o100644};
                result.new_mode=new_mode;result.content_oid=stage.oid.clone();
                if self.immutable_object_type(dir,&stage.oid,ctx.oid_len,&cancel).await?!="blob"{return Err(unsupported());}
                let mut data=format!("{new_mode:06o} {}\t",stage.oid).into_bytes();data.extend_from_slice(&q.path_key);data.push(0);
                let args=["update-index","-z","--index-info"].map(str::to_owned);let(code,_)=self.private_index_cmd(dir,&args,Some(data),128,&cancel).await?;
                if code!=Some(0){return Err(unsupported());}
                let after=self.index_rows(dir,ctx.oid_len,&cancel).await?;
                let mut expected=before.clone();expected.iter_mut().find(|r|r.path_key==q.path_key).ok_or_else(failed)?.stages[0].mode=new_mode;
                if expected!=after{return Err(failed());}
                result.rows=after;result.status="mode_simulated_live_unverified".into();
            }
        }
        self.private_index_recheck(ctx,&q.tree_id,&config,copy,digest,&cancel).await?;Ok(result)
    }
    pub async fn private_export(&self,ctx:&Context,q:&PrivateExportQuery,cancel:Cancel)->Result<PrivateExportResult>{
        if !q.confirm_private||q.external_destination||q.auto_open||!matches!(q.mode.as_str(),"index"|"blob"){return Err(unsupported());}
        if ctx.private_exports.lock().map_err(|_|failed())?.len()>=4{return Err(failure(ErrorCode::ResourceLimit,"本仓库临时副本达到四份；关闭仓库后清理"));}
        let copy=q.mode=="index";
        let(view,config,digest)=self.private_index_context(ctx,&q.tree_id,copy,&cancel).await?;
        let mut result=PrivateExportResult{selection:Some(q.clone()),private_only:true,snapshot_id:digest_label(digest),..Default::default()};
        let mut members=Vec::<(Vec<u8>,String,u32)>::new();
        if copy{
            if digest.is_none(){result.status="index_absent".into();self.private_index_recheck(ctx,&q.tree_id,&config,copy,digest,&cancel).await?;return Ok(result);}
            if !q.expected_snapshot.is_empty()&&q.expected_snapshot!=result.snapshot_id{return Err(failure(ErrorCode::StaleContext,"索引快照不一致"));}
            let rows=self.index_rows(view.path(),ctx.oid_len,&cancel).await?;
            let inventory=self.verified_regular_inventory(view.path(),ctx.oid_len,&cancel).await?;
            let regular=inventory.candidates.into_iter().map(|c|c.key).collect::<HashSet<_>>();
            if q.all==!q.paths.is_empty(){return Err(invalid());}
            let requested=q.paths.iter().collect::<HashSet<_>>();
            if requested.len()!=q.paths.len()||requested.len()>32{return Err(invalid());}
            for row in rows{
                if !q.all&&!requested.contains(&row.path_key){continue;}
                if !regular.contains(&row.path_key)||row.stages.len()!=1||row.stages[0].stage!=0||!matches!(row.stages[0].mode,0o100644|0o100755){
                    result.conflicts.push(row.display_path);continue;
                }
                safe_path(&row.path_key)?;members.push((row.path_key,row.stages[0].oid.clone(),row.stages[0].mode));
                if members.len()>128{return Err(limited());}
            }
            if !result.conflicts.is_empty(){result.status="blocked_special_or_conflict".into();self.private_index_recheck(ctx,&q.tree_id,&config,copy,digest,&cancel).await?;return Ok(result);}
            if !q.all&&members.len()!=requested.len(){return Err(unsupported());}
        }else{
            strict_oid(q.blob_oid.as_bytes(),ctx.oid_len).map_err(|_|invalid())?;
            if q.all||!q.paths.is_empty(){return Err(invalid());}
            members.push((b"blob.bin".to_vec(),q.blob_oid.clone(),0o100644));
        }
        if members.is_empty(){result.status="empty".into();self.private_index_recheck(ctx,&q.tree_id,&config,copy,digest,&cancel).await?;return Ok(result);}
        let output=Self::private_git_cache(ctx,None)?;let root=output.path().join("files");std::fs::create_dir(&root).map_err(|_|failed())?;
        let mut total=0usize;let started=Instant::now();
        for(key,oid,mode)in members{
            if started.elapsed()>Duration::from_secs(30){return Err(limited());}
            if *cancel.borrow(){return Err(canceled());}
            let bytes=self.read_presentation_blob(view.path(),&oid,ctx.oid_len,4*1024*1024,&cancel).await?;
            total=total.checked_add(bytes.len()).ok_or_else(limited)?;if total>16*1024*1024{return Err(limited());}
            let relative=literal_os_path(&key)?;let path=root.join(relative);
            std::fs::create_dir_all(path.parent().ok_or_else(failed)?).map_err(|_|failed())?;
            let mut options=std::fs::OpenOptions::new();options.write(true).create_new(true);
            #[cfg(unix)]{use std::os::unix::fs::OpenOptionsExt;options.mode(0o600);}
            let mut file=options.open(&path).map_err(|_|failed())?;file.write_all(&bytes).map_err(|_|failed())?;file.flush().map_err(|_|failed())?;
            result.rows.push(PrivateExportRow{display_path:path_display(&key),oid,size:bytes.len() as u64,mode});
        }
        self.private_index_recheck(ctx,&q.tree_id,&config,copy,digest,&cancel).await?;
        let published=if copy{root.clone()}else{root.join("blob.bin")};result.output_path=path_string(&published)?;
        result.status="private_exported".into();
        let mut retained=ctx.private_exports.lock().map_err(|_|failed())?;
        if retained.len()>=4{return Err(limited());}retained.push(output);
        Ok(result)
    }
}
