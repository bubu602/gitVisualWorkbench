//! Read-only three-side inspection of one verified conflict path. Original
//! line numbers are not an automatic merge alignment or resolution plan.
use super::*;
use super::content_search::{tree_entry,valid_path,literal_os_path,snippet};
use crate::commit_review::{self,ContentHint};
use crate::pb::{MergePreviewStatus,MergeConflictQuery,MergeConflictContext,
    MergeConflictSide,MergeConflictSideState as Side,CommitSourceLine};

const PAGE:u32=80;
const MAX_BYTES:usize=128*1024;
const MAX_LINES:usize=65_536;

impl Git{
    async fn conflict_side(&self,private:&Path,commit:&str,path:&[u8],oid_len:usize,offset:u32,cancel:&Cancel)->Result<MergeConflictSide>{
        let args=["--literal-pathspecs","ls-tree","-z","--full-tree",commit,"--"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let mut command=self.command(Some(private),&args);command.arg(literal_os_path(path)?);
        let (code,raw)=self.run_child(command,None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let mut side=MergeConflictSide{commit_oid:commit.into(),state:Side::ConflictSideMissing as i32,..Default::default()};
        if raw.is_empty(){return Ok(side);}
        let row=raw.strip_suffix(&[0]).ok_or_else(failed)?;
        if row.contains(&0){return Err(failed());}
        let (mode,oid,key)=tree_entry(row,oid_len)?;
        if key!=path{return Err(failure(ErrorCode::StaleContext,"合并冲突路径与历史对象不一致"));}
        side.mode=mode;side.object_oid=oid.clone();
        if mode==0o040000{side.state=Side::ConflictSideDirectory as i32;return Ok(side);}
        if mode==0o160000 {side.state=Side::ConflictSideMetadataOnly as i32;return Ok(side);}
        if !matches!(mode,0o100644|0o100755|0o120000){return Err(unsupported());}
        let (code,meta)=self.run_input(Some(private),&["cat-file".into(),"--batch-check=%(objecttype) %(objectsize)".into()],
            Some(format!("{oid}\n").into_bytes()),cancel.clone()).await?;
        if code!=Some(0){return Err(failed());}
        let size=line(&meta)?.strip_prefix("blob ").and_then(|v|v.parse::<u64>().ok()).ok_or_else(failed)?;
        side.byte_length=size;side.state=Side::ConflictSideMetadataOnly as i32;
        if size>MAX_BYTES as u64||mode==0o120000{return Ok(side);}
        let selection::Blob::Regular{bytes,..}=Box::pin(self.preview_blob_bounded(private,mode,&oid,MAX_BYTES,cancel)).await? else{return Err(unsupported());};
        if bytes.len() as u64!=size{return Err(failed());}
        let hint=commit_review::content_hint(&bytes);
        if hint==ContentHint::Unchecked{return Ok(side);}
        let body=bytes.strip_suffix(b"\n").unwrap_or(&bytes);
        let lines=if bytes.is_empty(){vec![]}else{body.split(|b|*b==b'\n').collect::<Vec<_>>()};
        if lines.len()>MAX_LINES{return Ok(side);}
        side.state=Side::ConflictSideText as i32;side.total_lines=lines.len() as u32;
        for (i,value) in lines.iter().enumerate().skip(offset as usize).take(PAGE as usize){
            let (text,masked)=if hint==ContentHint::Suspect{("[敏感内容已隐藏]".into(),true)}else{snippet(value)};
            side.lines.push(CommitSourceLine{line:i as u32+1,text,masked});
        }
        Ok(side)
    }
    pub async fn merge_conflict(&self,ctx:&Context,q:&MergeConflictQuery,cancel:Cancel)->Result<MergeConflictContext>{
        if !valid_path(&q.path_key)||!is_oid(&q.base_oid,ctx.oid_len)||q.offset as usize>MAX_LINES||q.offset%PAGE!=0{return Err(invalid());}
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        let identity=preview_context_identity(ctx)?;
        if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"冲突来源所属仓库已改变"));}
        super::fixed_graph::graph_layout(ctx)?;let cfg=Box::pin(self.draft_config(ctx,&cancel)).await?;
        // Only the privately retained actual conflict observation can open a
        // path. It is retired by unrelated queries, and never contains an
        // execution capability. All side objects are independently looked up
        // again using the pinned commits and original path bytes.
        let preview=ctx.merge_preview.as_ref().ok_or_else(||failure(ErrorCode::StaleContext,"请先重新读取合并预览"))?;
        if preview.status!=MergePreviewStatus::MergePreviewConflict as i32||preview.base_oid!=q.base_oid||
            preview.left_oid!=q.left_oid||preview.right_oid!=q.right_oid||preview.tree_id!=q.tree_id||preview.direction!=q.direction||
            !preview.entries.iter().any(|entry|entry.path_key==q.path_key){
            return Err(failure(ErrorCode::StaleContext,"该路径不在本次已显示的固定合并冲突中"));
        }
        if q.direction.is_some()&&!cfg.files_backend{return Err(unsupported());}
        super::merge_direction::recheck(ctx,&q.tree_id,&q.left_oid,&q.right_oid,q.direction.as_ref(),&cancel)?;
        let shallow=|raw:Vec<u8>|->Result<()>{if boolean(&raw)?{Err(failure(ErrorCode::StaleContext,"浅克隆边界已变化，请重新打开仓库"))}else{Ok(())}};
        shallow(self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],&cancel).await?)?;
        let scratch=Box::pin(self.private_object_view(ctx,&cancel)).await?;
        let mut sides=Vec::new();let mut total=0u32;
        for commit in [&q.base_oid,&q.left_oid,&q.right_oid]{
            let side=Box::pin(self.conflict_side(scratch.path(),commit,&q.path_key,ctx.oid_len,q.offset,&cancel)).await?;
            total=total.max(side.total_lines);sides.push(side);
        }
        if q.offset!=0&&q.offset>=total{return Err(invalid());}
        shallow(self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],&cancel).await?)?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        cfg.recheck(&cancel).await?;super::fixed_graph::graph_layout(ctx)?;
        if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"冲突来源所属仓库已改变"));}
        super::merge_direction::recheck(ctx,&q.tree_id,&q.left_oid,&q.right_oid,q.direction.as_ref(),&cancel)?;
        Ok(MergeConflictContext{tree_id:q.tree_id.clone(),left_oid:q.left_oid.clone(),right_oid:q.right_oid.clone(),
            base_oid:q.base_oid.clone(),path_key:q.path_key.clone(),display_path:path_display(&q.path_key),offset:q.offset,
            sides,has_more:q.offset+PAGE<total,direction:q.direction.clone()})
    }
}
