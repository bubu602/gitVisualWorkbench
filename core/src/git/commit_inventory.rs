//! Committed gitlinks and bounded single-file history. Never reads .gitmodules
//! URLs, live index/worktree paths or the registered submodule directory.
use super::*;
use super::content_search::{tree_entry,valid_path,literal_os_path,path_blob};
use crate::pb::{SubmoduleListQuery,SubmoduleList,SubmoduleRecord,FileHistoryQuery,FileHistoryResults};
const SUBMODULE_MAX:usize=200;
const FILE_HISTORY_MAX:usize=100;

fn committed_links(raw:&[u8],oid_len:usize)->Result<(Vec<SubmoduleRecord>,u32)>{
    if raw.is_empty(){return Ok((vec![],0));}
    let body=raw.strip_suffix(&[0]).ok_or_else(failed)?;
    let mut seen=HashSet::new();let mut links=Vec::new();let mut count=0u32;
    for record in body.split(|b|*b==0){
        let (mode,oid,key)=tree_entry(record,oid_len)?;
        if mode==0o040000||!seen.insert(key)||seen.len()>20_000{return Err(limited());}
        if mode==0o160000{
            if oid.bytes().all(|b|b==b'0'){return Err(failed());}
            count+=1;if links.len()<SUBMODULE_MAX{
                links.push(SubmoduleRecord{path_key:key.to_vec(),display_path:path_display(key),recorded_oid:oid});
            }
        }
    }
    Ok((links,count))
}
impl Git{
    pub async fn submodule_list(&self,ctx:&Context,q:&SubmoduleListQuery,cancel:Cancel)->Result<SubmoduleList>{
        let identity=preview_context_identity(ctx)?;
        if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"父仓库物理身份改变，请重新打开"));}
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        // Sidebar query is pinned to the HEAD observed when opening the repo;
        // it does not silently follow a newly switched or moved reference.
        if q.oid!=ctx.repo.head_oid||!is_oid(&q.oid,ctx.oid_len){return Err(invalid());}
        self.revision(ctx,&q.oid,&cancel).await?;
        let scratch=self.private_object_view(ctx,&cancel).await?;
        let args=["ls-tree","-r","-z","--full-tree",&q.oid,"--"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,raw)=self.run_child(self.command(Some(scratch.path()),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let (entries,total)=committed_links(&raw,ctx.oid_len)?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"父仓库物理身份改变，请重新打开"));}
        Ok(SubmoduleList{tree_id:q.tree_id.clone(),oid:q.oid.clone(),entries,total,truncated:total>SUBMODULE_MAX as u32})
    }
    pub async fn file_history(&self,ctx:&Context,q:&FileHistoryQuery,cancel:Cancel)->Result<FileHistoryResults>{
        if !valid_path(&q.path_key){return Err(invalid());}
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if ctx.repo.shallow{return Err(failure(ErrorCode::Unsupported,"浅克隆历史不完整，暂不提供文件追溯"));}
        let shallow=|raw:Vec<u8>|->Result<()>{if boolean(&raw)?{Err(failure(ErrorCode::StaleContext,"浅克隆边界已变化，请重新打开仓库"))}else{Ok(())}};
        shallow(self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],&cancel).await?)?;
        self.revision(ctx,&q.oid,&cancel).await?;
        let scratch=self.private_object_view(ctx,&cancel).await?;
        // Prove this exact path is an ordinary committed blob, irrespective of
        // whether its bytes are too large or binary for the text viewer.
        let args=["--literal-pathspecs","ls-tree","-z","--full-tree",&q.oid,"--"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let mut command=self.command(Some(scratch.path()),&args);command.arg(literal_os_path(&q.path_key)?);
        let (code,raw)=self.run_child(command,None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}let _=path_blob(&raw,&q.path_key,ctx.oid_len)?;
        let args=["--literal-pathspecs","log","--follow","-z","--max-count=101","--no-show-signature","--no-notes","--no-decorate",
            "--no-textconv","--no-ext-diff",FORMAT,&q.oid,"--"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let mut command=self.command(Some(scratch.path()),&args);command.arg(literal_os_path(&q.path_key)?);
        let (code,raw)=self.run_child(command,None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let mut revisions=parse_revisions(&raw,ctx.oid_len)?;
        let mut seen=HashSet::new();
        if revisions.is_empty()||revisions.len()>FILE_HISTORY_MAX+1||revisions.iter().any(|r|!seen.insert(r.oid.clone())){return Err(failed());}
        let truncated=revisions.len()>FILE_HISTORY_MAX;revisions.truncate(FILE_HISTORY_MAX);
        shallow(self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],&cancel).await?)?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        Ok(FileHistoryResults{tree_id:q.tree_id.clone(),oid:q.oid.clone(),path_key:q.path_key.clone(),
            display_path:path_display(&q.path_key),revisions,truncated})
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn gitlink_list_bounds_display_without_hiding_total_or_accepting_duplicate(){
        let oid="a".repeat(40);let mut raw=Vec::new();
        for i in 0..205{raw.extend_from_slice(format!("160000 commit {oid}\tm-{i:03}\0").as_bytes());}
        let (links,count)=committed_links(&raw,40).unwrap();assert_eq!(count,205);assert_eq!(links.len(),200);
        raw.extend_from_slice(format!("160000 commit {oid}\tm-000\0").as_bytes());assert!(committed_links(&raw,40).is_err());
    }
}
