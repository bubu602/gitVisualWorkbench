//! Read fixed rebase state metadata and an isolated index inventory; do NOT
//! run Git against the source or read worktree content.
use super::*;
use crate::pb::{RecoveryLiveQuery,RecoveryLive,RecoveryConflict,RecoveryStage};
use crate::worktree_capture::{Reader,Observation,Body};
use std::collections::BTreeMap;

const FIELDS:[&str;11]=["rebase-merge/msgnum","rebase-merge/end","rebase-merge/stopped-sha","rebase-merge/orig-head","rebase-merge/onto",
    "rebase-apply/next","rebase-apply/last","rebase-apply/original-commit","rebase-apply/orig-head","rebase-apply/onto","rebase-apply/rebasing"];
fn bytes(v:&Observation)->Option<&[u8]>{match &v.body{Body::Missing=>None,Body::Regular{bytes,..}=>Some(bytes)}}
fn number(v:&Observation)->Result<Option<u32>>{
    bytes(v).map(|b|std::str::from_utf8(b).map_err(|_|unsupported())?.trim().parse::<u32>().map_err(|_|unsupported())).transpose()
}
fn commit(v:&Observation,len:usize)->Result<String>{
    bytes(v).map(|b|{let oid=line(b)?;if !is_oid(&oid,len){return Err(unsupported());}Ok(oid)}).transpose().map(Option::unwrap_or_default)
}
fn presence(path:&Path)->Result<bool>{
    match std::fs::symlink_metadata(path){Ok(m) if m.is_dir()&&!m.file_type().is_symlink()=>Ok(true),
      Ok(_)=>Err(unsupported()),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(false),Err(_)=>Err(failed())}
}
fn observation(reader:&Reader,cancel:&Cancel)->Result<Vec<Observation>>{
    FIELDS.iter().map(|f|reader.capture(f.as_bytes(),cancel)).collect()
}
pub(super) fn conflicts(raw:&[u8],oid_len:usize)->Result<Vec<RecoveryConflict>>{
    if raw.len()>256*1024{return Err(limited());}
    let mut groups:BTreeMap<Vec<u8>,Vec<RecoveryStage>>=BTreeMap::new();
    for row in raw.split(|b|*b==0).filter(|b|!b.is_empty()){
        let split=row.iter().position(|b|*b==b'\t').ok_or_else(unsupported)?;
        let meta=std::str::from_utf8(&row[..split]).map_err(|_|unsupported())?;
        let path=&row[split+1..];if path.is_empty()||path.len()>4096{return Err(unsupported());}
        let parts=meta.split_ascii_whitespace().collect::<Vec<_>>();if parts.len()!=3||!is_oid(parts[1],oid_len){return Err(unsupported());}
        let mode=u32::from_str_radix(parts[0],8).map_err(|_|unsupported())?;
        let stage=parts[2].parse::<u32>().map_err(|_|unsupported())?;if !(1..=3).contains(&stage){return Err(unsupported());}
        let group=groups.entry(path.to_vec()).or_default();if group.iter().any(|v|v.stage==stage){return Err(unsupported());}
        group.push(RecoveryStage{oid:parts[1].into(),mode,stage});
        if groups.len()>200{return Err(limited());}
    }
    Ok(groups.into_iter().map(|(path,stages)|RecoveryConflict{display_path:display(&String::from_utf8_lossy(&path),4096),stages,path_key:path}).collect())
}
impl Git{
    pub async fn recovery_live(&self,ctx:&Context,q:&RecoveryLiveQuery,cancel:Cancel)->Result<RecoveryLive>{
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        if ctx.repo.bare{return Err(unsupported());}
        let gd=Path::new(&ctx.repo.git_dir);
        let dirs=(presence(&gd.join("rebase-merge"))?,presence(&gd.join("rebase-apply"))?);
        if dirs.0&&dirs.1{return Err(unsupported());}
        let reader=Reader::fixed_metadata_root(gd)?;
        let observed=observation(&reader,&cancel)?;
        if dirs.1&&bytes(&observed[10]).is_none(){return Err(unsupported());}
        let mut result=RecoveryLive{tree_id:q.tree_id.clone(),active:dirs.0||dirs.1,..Default::default()};
        if result.active{
            let offset=if dirs.0{0}else{5};result.backend=if dirs.0{"merge".into()}else{"apply".into()};
            let step=number(&observed[offset])?;let total=number(&observed[offset+1])?;
            if let (Some(step),Some(total))=(step,total){if step==0||step>total||total>100000{return Err(unsupported());}result.step=step;result.total=total;result.progress_known=true;}
            result.current_oid=commit(&observed[offset+2],ctx.oid_len)?;result.current_known=!result.current_oid.is_empty();
            result.original_oid=commit(&observed[offset+3],ctx.oid_len)?;result.onto_oid=commit(&observed[offset+4],ctx.oid_len)?;
            Self::staged_lock_free(ctx)?;
            let cache=Self::private_git_cache(ctx,None)?;let fmt=format!("--object-format={}",ctx.repo.object_format);
            self.query(cache.path(),&["init","--bare","-q","--template=",&fmt],&cancel).await?;
            let source=gd.to_path_buf();let target=cache.path().join("index");let token=cancel.clone();
            let original=tokio::task::spawn_blocking(move||staged_index::capture(&source,Some(&target),&token)).await.map_err(|_|failed())??;
            if original.is_none(){return Err(unsupported());}
            result.index_snapshot_id=super::private_index_ops::digest_label(original);
            let raw=self.query(cache.path(),&["ls-files","--unmerged","-z"],&cancel).await?;
            result.conflicts=conflicts(&raw,ctx.oid_len)?;
            let source=gd.to_path_buf();let token=cancel.clone();
            let again=tokio::task::spawn_blocking(move||staged_index::capture(&source,None,&token)).await.map_err(|_|failed())??;
            Self::staged_lock_free(ctx)?;
            if original!=again{return Err(failure(ErrorCode::StaleContext,"变基索引已变化；请重新检查"));}
        }
        if observed!=observation(&reader,&cancel)?||dirs!=(presence(&gd.join("rebase-merge"))?,presence(&gd.join("rebase-apply"))?){
            return Err(failure(ErrorCode::StaleContext,"变基现场发生变化；请重新检查"));
        }
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        if *cancel.borrow(){return Err(canceled());}Ok(result)
    }
}
