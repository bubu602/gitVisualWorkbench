//! GD097: read a bounded exact copy of index metadata, with no source Git
//! subprocess and no worktree content. Never present absent conflict stages
//! as empty blobs.
use super::*;
use super::commit_note::paths;
use super::content_search::valid_path;
use crate::pb::{IndexInspectQuery,IndexInspectResult,IndexInspectRow,IndexStage};
use std::collections::BTreeMap;

pub(super) fn parse_rows(raw:&[u8],len:usize,prefix:&[u8],conflicts:bool)->Result<Vec<IndexInspectRow>>{
    if raw.is_empty(){return Ok(vec![]);}
    let body=raw.strip_suffix(b"\0").ok_or_else(failed)?;
    let mut entries=BTreeMap::<Vec<u8>,Vec<IndexStage>>::new();
    for(i,row)in body.split(|b|*b==0).enumerate(){
        if i>=4096{return Err(limited());}
        let tab=row.iter().position(|b|*b==b'\t').ok_or_else(failed)?;
        let key=&row[tab+1..];let fields=std::str::from_utf8(&row[..tab]).map_err(|_|failed())?.split_ascii_whitespace().collect::<Vec<_>>();
        if fields.len()!=3||!is_oid(fields[1],len)||fields[1].bytes().all(|b|b==b'0')||!matches!(fields[2],"0"|"1"|"2"|"3"){return Err(unsupported());}
        let mode=match fields[0]{"100644"=>0o100644,"100755"=>0o100755,"120000"=>0o120000,"160000"=>0o160000,"040000"=>0o40000,_=>return Err(unsupported())};
        let stage=fields[2].parse::<u32>().map_err(|_|failed())?;
        let key=if mode==0o40000{key.strip_suffix(b"/").ok_or_else(unsupported)?}else{key};
        if !valid_path(key)||mode==0o40000&&stage!=0{return Err(unsupported());}
        if !prefix.is_empty()&&key!=prefix&&!key.strip_prefix(prefix).is_some_and(|tail|tail.starts_with(b"/")){continue;}
        let list=entries.entry(key.to_vec()).or_default();
        if list.iter().any(|r|r.stage==stage||(stage==0)!=(r.stage==0)){return Err(unsupported());}
        list.push(IndexStage{stage,mode,oid:fields[1].into()});
    }
    let mut result=Vec::new();
    for (key,mut stages) in entries{
        if conflicts&&stages.iter().all(|s|s.stage==0){continue;}
        if result.len()>=512{return Err(limited());}
        stages.sort_by_key(|s|s.stage);
        let display_path=path_display(&key);
        result.push(IndexInspectRow{path_key:key,display_path,stages});
    }Ok(result)
}
impl Git{
    pub async fn index_inspect(&self,ctx:&Context,q:&IndexInspectQuery,cancel:Cancel)->Result<IndexInspectResult>{
        let prefix=q.path_prefix.strip_suffix(b"/").unwrap_or(&q.path_prefix);
        if ctx.repo.bare||q.path_prefix==b"/"||!prefix.is_empty()&&!valid_path(prefix){return Err(invalid());}
        let identity=preview_context_identity(ctx)?;if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"索引所属仓库已变化，请重新打开"));}
        let(_,objects)=paths(ctx,&q.tree_id)?;
        let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
        Self::staged_lock_free(ctx)?;
        let view=self.fixed_object_view(ctx,&objects,&cancel).await?;
        let git_dir=PathBuf::from(&ctx.repo.git_dir);let private=view.path().join("index");let worker=cancel.clone();
        let captured=tokio::task::spawn_blocking(move||staged_index::capture_physical(&git_dir,Some(&private),&worker)).await.map_err(|_|failed())??;
        let args=["ls-files","--stage","--sparse","-z"].map(str::to_owned);
        let(code,raw)=self.run_child(self.command(Some(view.path()),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(unsupported());}
        let rows=parse_rows(&raw,ctx.oid_len,prefix,q.conflicts_only)?;
        let git_dir=PathBuf::from(&ctx.repo.git_dir);let worker=cancel.clone();
        let again=tokio::task::spawn_blocking(move||staged_index::capture_physical(&git_dir,None,&worker)).await.map_err(|_|failed())??;
        if again!=captured{return Err(failure(ErrorCode::StaleContext,"索引已变化，请重试"));}
        Self::staged_lock_free(ctx)?;paths(ctx,&q.tree_id)?;config.recheck(&cancel).await?;
        if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"索引所属仓库已变化，请重新打开"));}
        let snapshot_id=captured.as_ref().map(|s|s.digest.iter().map(|b|format!("{b:02x}")).collect::<String>()).unwrap_or_default();
        Ok(IndexInspectResult{tree_id:q.tree_id.clone(),path_prefix:q.path_prefix.clone(),conflicts_only:q.conflicts_only,index_present:captured.is_some(),snapshot_id,rows,index_identity:captured.as_ref().map(|s|s.identity_token()).unwrap_or_default()})
    }
}
