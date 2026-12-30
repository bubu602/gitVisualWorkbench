//! GD-126: read-only unreachable loose-object expiration simulation.
//! Replays observed source mtimes only in an independent private copy;
//! never authorizes deletion or treats duplicate packed copies as unreachable.
use super::*;
use super::maintenance::{snapshot,hex};
use super::maintenance_integrity::capture_roots;
use super::maintenance_preview::write_roots;
use crate::pb::{MaintenancePrunePackedQuery,MaintenanceIntegrityQuery,MaintenanceIntegrityKind as K,MaintenanceExpiryQuery,MaintenanceExpiryPreview,MaintenanceExpiryRow};
use cap_fs_ext::DirExt;
use std::{collections::{BTreeMap,BTreeSet},time::{SystemTime,UNIX_EPOCH}};

fn loose_times(ctx:&Context,id:&str,files:&BTreeMap<String,Vec<u8>>,cancel:&Cancel)->Result<BTreeMap<String,SystemTime>>{
    let (common,_)=super::commit_note::paths(ctx,id)?;
    let objects=common.open_dir_nofollow("objects").map_err(|_|failed())?;
    let mut times=BTreeMap::new();
    for (name,bytes) in files.iter().filter(|(n,_)|!n.starts_with("pack/")){
        if *cancel.borrow(){return Err(canceled());}
        let (prefix,suffix)=name.split_once('/').ok_or_else(failed)?;
        if !hex(prefix,2)||!hex(suffix,ctx.oid_len-2){return Err(failed());}
        let dir=objects.open_dir_nofollow(prefix).map_err(|_|unsupported())?;
        let md=dir.symlink_metadata(suffix).map_err(|_|failed())?;
        if !md.is_file()||md.len()!=bytes.len() as u64{return Err(unsupported());}
        let time=md.modified().map_err(|_|unsupported())?.into_std();
        if time.duration_since(UNIX_EPOCH).is_err(){return Err(unsupported());}
        times.insert(name.clone(),time);
    }
    Ok(times)
}
impl Git{
    pub async fn maintenance_expiry(&self,ctx:&Context,q:&MaintenanceExpiryQuery,cancel:Cancel)->Result<MaintenanceExpiryPreview>{
        if !matches!(q.expire_days,1|14|30){return Err(invalid());}
        let now=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_|failed())?.as_secs();
        let cutoff=now.checked_sub(u64::from(q.expire_days)*86400).ok_or_else(failed)?;
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let times=loose_times(ctx,&q.tree_id,&files,&cancel)?;
        let roots=capture_roots(ctx,&q.tree_id,false,&cancel)?;
        let index=if !ctx.repo.bare{crate::staged_index::capture(Path::new(&ctx.repo.git_dir),None,&cancel)?}else{None};
        let integrity=Box::pin(self.maintenance_integrity(ctx,&MaintenanceIntegrityQuery{tree_id:q.tree_id.clone(),ignore_reflogs:false,reachability:true},cancel.clone())).await?;
        if !integrity.complete{return Err(failure(ErrorCode::GitFailed,"完整性检查未通过，不能生成不可达对象预演"));}
        let unreachable=integrity.rows.iter().filter(|r|matches!(r.kind,k if k==K::Unreachable as i32||k==K::Dangling as i32)).map(|r|(r.oid.as_str(),r.object_type.as_str())).collect::<BTreeMap<_,_>>();
        let duplicates=Box::pin(self.maintenance_prune_packed(ctx,&MaintenancePrunePackedQuery{tree_id:q.tree_id.clone(),..Default::default()},cancel.clone())).await?;
        if !duplicates.verified{return Err(failed());}
        let duplicate_ids=duplicates.rows.iter().filter(|row|row.candidate).map(|row|row.oid.as_str()).collect::<BTreeSet<_>>();
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;
        let path=scratch.path();write_roots(path,&roots,&cancel)?;
        if !ctx.repo.bare&&crate::staged_index::capture(Path::new(&ctx.repo.git_dir),Some(&path.join("index")),&cancel)?!=index{
            return Err(failure(ErrorCode::StaleContext,"源索引已变化，预演失效"));
        }
        // Original mtime never replaced by the private copy creation time.
        for (name,time) in &times{
            if *cancel.borrow(){return Err(canceled());}
            let file=std::fs::OpenOptions::new().write(true).open(path.join("objects").join(name)).map_err(|_|failed())?;
            file.set_times(std::fs::FileTimes::new().set_modified(*time)).map_err(|_|failed())?;
            let observed=file.metadata().map_err(|_|failed())?.modified().map_err(|_|failed())?;
            if observed.duration_since(UNIX_EPOCH).map_err(|_|failed())?.as_secs()!=time.duration_since(UNIX_EPOCH).map_err(|_|failed())?.as_secs(){return Err(unsupported());}
        }
        let args=vec!["prune".into(),"--dry-run".into(),format!("--expire=@{cutoff}")];
        let (code,raw)=self.run_child(self.command(Some(path),&args),None,cancel.clone(),Duration::from_secs(20),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failure(ErrorCode::GitFailed,"独立副本不可达对象预演失败；源对象未清理"));}
        let text=std::str::from_utf8(&raw).map_err(|_|failed())?;
        let mut candidates=BTreeMap::new();let mut excluded=BTreeSet::new();
        for line in text.lines(){
            if let Some(path)=line.strip_prefix("rm -f "){
                let normalized=path.replace('\\',"/");
                let name=normalized.rsplit_once("/objects/").map(|(_,s)|s).or_else(||normalized.strip_prefix("objects/")).ok_or_else(failed)?;
                let oid=name.replace('/',"");
                if !times.contains_key(name)||!duplicate_ids.contains(oid.as_str())||!excluded.insert(oid){return Err(failed());}
                continue;
            }
            let cols=line.split_ascii_whitespace().collect::<Vec<_>>();
            if cols.len()!=2||!hex(cols[0],ctx.oid_len)||!matches!(cols[1],"commit"|"tree"|"blob"|"tag")||unreachable.get(cols[0]).copied()!=Some(cols[1]){return Err(failed());}
            let name=format!("{}/{}",&cols[0][..2],&cols[0][2..]);
            let mtime=times.get(&name).ok_or_else(failed)?.duration_since(UNIX_EPOCH).map_err(|_|failed())?.as_secs();
            if mtime>cutoff{return Err(failed());}
            // Packed duplicates have their own GD127 preview, never blend
            // them into the unreachable-object expiration results.
            if duplicate_ids.contains(cols[0]){continue;}
            if candidates.insert(cols[0],MaintenanceExpiryRow{oid:cols[0].into(),object_type:cols[1].into(),modified_epoch_seconds:mtime}).is_some(){return Err(failed());}
            if candidates.len()>4000{return Err(limited());}
        }
        if excluded.iter().map(String::as_str).collect::<BTreeSet<_>>()!=duplicate_ids{return Err(failed());}
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files||loose_times(ctx,&q.tree_id,&files,&cancel)?!=times||
            capture_roots(ctx,&q.tree_id,false,&cancel)?!=roots||
            (!ctx.repo.bare&&crate::staged_index::capture(Path::new(&ctx.repo.git_dir),None,&cancel)?!=index){
            return Err(failure(ErrorCode::StaleContext,"源对象、时间、引用或暂存索引变化，旧候选无效"));
        }
        Ok(MaintenanceExpiryPreview{tree_id:q.tree_id.clone(),expire_days:q.expire_days,cutoff_epoch_seconds:cutoff,
            candidates:candidates.into_values().collect(),excluded_packed_duplicates:excluded.len() as u32})
    }
}
