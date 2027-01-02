//! Bounded private ordinary-file merge simulation. Git may write ephemeral
//! objects only in a fresh bare view outside the source. No checkout, index,
//! ref update, configured custom merge driver or production execution ticket.
use super::*;
use std::collections::BTreeMap;
use crate::pb::{MergePreviewQuery,MergePreview,MergePreviewEntry,MergePreviewFileProof,
    MergePreviewStatus as Status,MergePreviewChange as Change};

const ENTRY_MAX:usize=2_000;
const DISPLAY_MAX:usize=200;
const FILE_MAX:u64=2*1024*1024;
pub(super) const INPUT_MAX:u64=32*1024*1024;
const SCRATCH_MAX:u64=128*1024*1024;
pub(super) const DISK_MIN:u64=512*1024*1024;
fn path_ok(key:&[u8])->bool{
    !key.is_empty()&&key.len()<=4096&&!key.contains(&0)&&key.split(|b|*b==b'/').all(|p|!p.is_empty()&&p!=b"."&&p!=b"..")
}
#[derive(Clone,PartialEq,Eq)]
struct TreeFile { oid:String, mode:u32, bytes:u64 }
type TreeCatalog=BTreeMap<Vec<u8>,TreeFile>;
fn tree_catalog(data:&[u8],oid_len:usize)->Result<(u64,TreeCatalog)>{
    if data.is_empty(){return Ok((0,BTreeMap::new()));}
    let body=data.strip_suffix(&[0]).ok_or_else(failed)?;
    let mut files=BTreeMap::new();let mut total=0u64;
    for row in body.split(|b|*b==0){
        let tab=row.iter().position(|b|*b==b'\t').ok_or_else(failed)?;
        let key=&row[tab+1..];if !path_ok(key)||files.contains_key(key){return Err(failed());}
        if files.len()>=ENTRY_MAX{return Err(limited());}
        let header=std::str::from_utf8(&row[..tab]).map_err(|_|failed())?;
        let fields=header.split_whitespace().collect::<Vec<_>>();
        if fields.len()!=4||!matches!(fields[0],"100644"|"100755")||fields[1]!="blob"||!is_oid(fields[2],oid_len){
            return Err(failure(ErrorCode::Unsupported,"合并预览仅支持有限的普通文件树；链接、子模块及特殊对象暂不支持"));
        }
        let bytes=fields[3].parse::<u64>().map_err(|_|failed())?;
        if bytes>FILE_MAX{return Err(limited());}
        total=total.checked_add(bytes).ok_or_else(limited)?;
        if total>INPUT_MAX{return Err(limited());}
        files.insert(key.to_vec(),TreeFile{oid:fields[2].into(),mode:u32::from_str_radix(fields[0],8).map_err(|_|failed())?,bytes});
    }
    Ok((total,files))
}
pub(super) fn tree_budget(data:&[u8],oid_len:usize)->Result<u64>{tree_catalog(data,oid_len).map(|(total,_)|total)}
// Compare *every* native name-status record with independent tree membership
// and blob/mode identity, including rows beyond the display cap. A regular
// file can change executable mode, but cannot become a different object type
// in this deliberately ordinary-file-only profile.
fn relative_proofs(raw:&[u8],left:&TreeCatalog,result:&TreeCatalog,displayed:&[MergePreviewEntry],count:u32)->Result<Vec<MergePreviewFileProof>>{
    let mut expected=BTreeMap::<Vec<u8>,&[u8]>::new();
    for (path,old) in left{
        match result.get(path){None=>{expected.insert(path.clone(),b"D");},Some(new) if old!=new=>{if old.oid==new.oid&&old.bytes!=new.bytes{return Err(failed());}expected.insert(path.clone(),b"M");},_=>{}}
    }
    for path in result.keys(){if !left.contains_key(path){expected.insert(path.clone(),b"A");}}
    if expected.len()!=count as usize{return Err(failed());}
    let mut native=BTreeMap::<Vec<u8>,&[u8]>::new();
    if !raw.is_empty(){let body=raw.strip_suffix(&[0]).ok_or_else(failed)?;let rows=body.split(|b|*b==0).collect::<Vec<_>>();if rows.len()%2!=0{return Err(failed());}
        for pair in rows.chunks_exact(2){if !path_ok(pair[1])||native.insert(pair[1].to_vec(),pair[0]).is_some(){return Err(failed());}}}
    if native!=expected{return Err(failure(ErrorCode::Unsupported,"原生相对变更与实际树目录核对不一致；未提供结果树凭据"));}
    let mut proofs=Vec::with_capacity(displayed.len());for e in displayed{
        let old=left.get(&e.path_key);let new=result.get(&e.path_key);if !expected.contains_key(&e.path_key){return Err(failed());}
        proofs.push(MergePreviewFileProof{path_key:e.path_key.clone(),left_blob_oid:old.map(|f|f.oid.clone()).unwrap_or_default(),left_mode:old.map(|f|f.mode).unwrap_or_default(),left_bytes:old.map(|f|f.bytes).unwrap_or_default(),result_blob_oid:new.map(|f|f.oid.clone()).unwrap_or_default(),result_mode:new.map(|f|f.mode).unwrap_or_default(),result_bytes:new.map(|f|f.bytes).unwrap_or_default()});
    }Ok(proofs)
}
fn entry(key:&[u8],kind:Change)->MergePreviewEntry{
    MergePreviewEntry{path_key:key.to_vec(),display_path:path_display(key),kind:kind as i32}
}
pub(super) fn parse_simulation(raw:&[u8],code:Option<i32>,oid_len:usize)->Result<(String,Vec<MergePreviewEntry>,u32)>{
    if !matches!(code,Some(0)|Some(1)){return Err(failed());}
    let body=raw.strip_suffix(&[0]).ok_or_else(failed)?;
    let mut rows=body.split(|b|*b==0);
    let tree=std::str::from_utf8(rows.next().ok_or_else(failed)?).map_err(|_|failed())?;
    if !is_oid(tree,oid_len)||tree.bytes().all(|b|b==b'0'){return Err(failed());}
    let mut paths=HashSet::new();let mut entries=Vec::new();
    for key in rows{
        if code!=Some(1)||!path_ok(key)||!paths.insert(key){return Err(failed());}
        if paths.len()>ENTRY_MAX*3{return Err(limited());}
        if entries.len()<DISPLAY_MAX{entries.push(entry(key,Change::MergeChangeConflict));}
    }
    // Git may report a non-clean simulation without enumerating paths.
    // Keep conflict status and allow a zero-path manual-review result.
    Ok((tree.into(),entries,paths.len() as u32))
}
pub(super) fn parse_changes(raw:&[u8])->Result<(Vec<MergePreviewEntry>,u32)>{
    if raw.is_empty(){return Ok((vec![],0));}
    let body=raw.strip_suffix(&[0]).ok_or_else(failed)?;
    let rows=body.split(|b|*b==0).collect::<Vec<_>>();
    if rows.len()%2!=0{return Err(failed());}
    let mut paths=HashSet::new();let mut entries=Vec::new();
    for row in rows.chunks_exact(2){
        let kind=match row[0]{
            b"A"=>Change::MergeChangeAdded,b"M"=>Change::MergeChangeModified,b"D"=>Change::MergeChangeDeleted,
            b"T"=>Change::MergeChangeTypeChanged,_=>return Err(unsupported())
        };
        let key=row[1];if !path_ok(key)||!paths.insert(key){return Err(failed());}
        if paths.len()>ENTRY_MAX*3{return Err(limited());}
        if entries.len()<DISPLAY_MAX{entries.push(entry(key,kind));}
    }
    Ok((entries,paths.len() as u32))
}
// Account for newly generated loose objects without following the source
// alternate. This is a post-run check, not a hard OS disk cap. Input logical
// budgets, free-space sampling, timeout and memory isolation bound the run.
pub(super) fn scratch_budget(objects:&Path)->Result<()>{
    let mut stack=vec![(objects.to_path_buf(),0usize)];let mut total=0u64;let mut count=0usize;
    while let Some((path,depth))=stack.pop(){
        if depth>2{return Err(limited());}
        for item in std::fs::read_dir(&path).map_err(|_|failed())?{
            let item=item.map_err(|_|failed())?;count+=1;if count>12_000{return Err(limited());}
            let md=std::fs::symlink_metadata(item.path()).map_err(|_|failed())?;
            if md.file_type().is_dir(){stack.push((item.path(),depth+1));}
            else if md.file_type().is_file(){total=total.checked_add(md.len()).ok_or_else(limited)?;if total>SCRATCH_MAX{return Err(limited());}}
            else{return Err(unsupported());}
        }
    }
    Ok(())
}
impl Git{
    pub async fn merge_preview(&self,ctx:&Context,q:&MergePreviewQuery,cancel:Cancel)->Result<MergePreview>{
        let known=|oid:&str|is_oid(oid,ctx.oid_len)&&(ctx.repo.head_oid==oid||ctx.repo.branches.iter().any(|b|b.oid==oid));
        if !known(&q.left_oid)||!known(&q.right_oid){return Err(invalid());}
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        let identity=preview_context_identity(ctx)?;
        if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"合并预览所属仓库已改变"));}
        super::fixed_graph::graph_layout(ctx)?;
        let cfg=Box::pin(self.draft_config(ctx,&cancel)).await?;
        if q.direction.is_some()&&!cfg.files_backend{return Err(unsupported());}
        let direction=super::merge_direction::observe(ctx,&q.tree_id,&q.left_oid,&q.right_oid,q.direction.as_ref(),&cancel)?;
        if ctx.repo.shallow{return Err(failure(ErrorCode::Unsupported,"浅克隆不提供完整合并预览"));}
        let verify_shallow=|value:Vec<u8>|->Result<()>{if boolean(&value)?{Err(failure(ErrorCode::StaleContext,"浅克隆边界已变化，请重新打开仓库"))}else{Ok(())}};
        verify_shallow(self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],&cancel).await?)?;
        self.revision(ctx,&q.left_oid,&cancel).await?;self.revision(ctx,&q.right_oid,&cancel).await?;
        let scratch=self.private_object_view(ctx,&cancel).await?;let dir=scratch.path();
        if fs2::available_space(dir).map_err(|_|failed())?<DISK_MIN{return Err(failure(ErrorCode::ResourceLimit,"合并预览需要至少 512 MiB 可用临时空间"));}
        let args=["merge-base","--all",&q.left_oid,&q.right_oid].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,out)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code==Some(1)&&out.is_empty(){return Err(failure(ErrorCode::Unsupported,"没有共同祖先，未执行合并预览"));}
        if code!=Some(0){return Err(failed());}
        let base=line(&out)?;if !is_oid(&base,ctx.oid_len){return Err(failure(ErrorCode::Unsupported,"此预览仅支持单一共同祖先"));}
        let mut total=0u64;let mut seen=HashSet::new();let mut left_catalog=None;
        for oid in [&base,&q.left_oid,&q.right_oid]{
            if !seen.insert(oid){continue;}
            let args=["ls-tree","-r","-l","-z",oid,"--"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
            let (code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
            if code!=Some(0){return Err(failed());}let (bytes,catalog)=tree_catalog(&raw,ctx.oid_len)?;total=total.checked_add(bytes).ok_or_else(limited)?;
            if oid==&q.left_oid{left_catalog=Some(catalog);}
            if total>INPUT_MAX{return Err(limited());}
        }
        let args=["merge-tree","--write-tree","--name-only","--no-messages","-z",&q.left_oid,&q.right_oid]
            .iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(15),true,Some(dir),OUTPUT_LIMIT).await?;
        let (tree,mut entries,mut count)=parse_simulation(&raw,code,ctx.oid_len)?;
        // Conflict exit status is authoritative even when the native output
        // enumerates no paths. Never convert this to a clean tree receipt.
        scratch_budget(&dir.join("objects"))?;
        if line(&self.query(dir,&["cat-file","-t",&tree],&cancel).await?)?!="tree"{return Err(failed());}
        let mut file_proofs=vec![];
        let status=if code==Some(1){
            if base==q.left_oid||base==q.right_oid{return Err(failed());}
            Status::MergePreviewConflict
        }else{
            let args=["diff-tree","--no-commit-id","--name-status","-r","-z","--no-renames","--no-textconv","--no-ext-diff",&q.left_oid,&tree,"--"]
                .iter().map(|s|s.to_string()).collect::<Vec<_>>();
            let (code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
            if code!=Some(0){return Err(failed());}
            (entries,count)=parse_changes(&raw)?;
            // Native root tree bytes independently rehash to the generated ID;
            // no -w, no alternate writes, no retained navigable object.
            let size=line(&self.query(dir,&["cat-file","-s",&tree],&cancel).await?)?.parse::<usize>().map_err(|_|failed())?;
            if size>OUTPUT_LIMIT{return Err(limited());}
            let args=["cat-file","tree",&tree].map(str::to_owned);let root=self.run_index_command(dir,&args,None,cancel.clone(),None,Duration::from_secs(15)).await?;
            if root.len()!=size{return Err(failed());}let args=["hash-object","-t","tree","--stdin"].map(str::to_owned);
            let rehash=self.run_index_command(dir,&args,Some(root),cancel.clone(),None,Duration::from_secs(15)).await?;
            if line(&rehash)?!=tree{return Err(failed());}
            let args=["ls-tree","-r","-l","-z",&tree,"--"].map(str::to_owned);let listed=self.run_index_command(dir,&args,None,cancel.clone(),None,Duration::from_secs(15)).await?;
            let (_,result_catalog)=tree_catalog(&listed,ctx.oid_len)?;let left=left_catalog.as_ref().ok_or_else(failed)?;
            let args=["ls-tree","-r","-l","-z",&q.left_oid,"--"].map(str::to_owned);let observed=self.run_index_command(dir,&args,None,cancel.clone(),None,Duration::from_secs(15)).await?;
            let (_,current_left)=tree_catalog(&observed,ctx.oid_len)?;if &current_left!=left{return Err(failure(ErrorCode::StaleContext,"固定目标的树目录已变化；重新核对"));}
            file_proofs=relative_proofs(&raw,left,&result_catalog,&entries,count)?;
            if base==q.right_oid{if count!=0{return Err(failed());}Status::MergePreviewAlreadyContained}
            else if base==q.left_oid{Status::MergePreviewFastForward}
            else{Status::MergePreviewClean}
        };
        verify_shallow(self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],&cancel).await?)?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        cfg.recheck(&cancel).await?;super::fixed_graph::graph_layout(ctx)?;
        if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"合并预览所属仓库已改变"));}
        super::merge_direction::recheck(ctx,&q.tree_id,&q.left_oid,&q.right_oid,direction.as_ref(),&cancel)?;
        Ok(MergePreview{tree_id:q.tree_id.clone(),left_oid:q.left_oid.clone(),right_oid:q.right_oid.clone(),base_oid:base,
            // The result tree is ephemeral and is not valid as an execution
            // receipt or navigable Git object after the private view drops.
            result_tree_oid:if status==Status::MergePreviewConflict{String::new()}else{tree},
            status:status as i32,total:count,entries,truncated:count>DISPLAY_MAX as u32,result_tree_hash_verified:status!=Status::MergePreviewConflict,relative_changes_verified:status!=Status::MergePreviewConflict,file_proofs,direction})
    }
}

impl Git {
    /// Explicit three-tree simulation. There are no sequencer, index or ref writes.
    pub async fn commit_replay_preview(&self,ctx:&Context,q:&crate::pb::CommitReplayQuery,revert:bool,cancel:Cancel)
        ->Result<crate::pb::CommitReplayPreview>{
        if q.explicitly_preview_ordered_pair||!q.ordered_commit_oids.is_empty(){
            if revert||!q.explicitly_preview_ordered_pair||q.ordered_commit_oids.len()!=2||
                !q.commit_oid.is_empty()||q.mainline_index!=0||!q.mainline_parent_oid.is_empty()||q.explicitly_selected_mainline||
                !is_oid(&q.head_oid,ctx.oid_len)||q.head_oid!=ctx.repo.head_oid||
                q.ordered_commit_oids.iter().any(|oid|!is_oid(oid,ctx.oid_len)||oid==&q.head_oid)||
                q.ordered_commit_oids[0]==q.ordered_commit_oids[1]{return Err(invalid());}
            return Box::pin(self.ordered_cherry_pair_preview(ctx,q,cancel)).await;
        }
        if !is_oid(&q.head_oid,ctx.oid_len)||q.head_oid!=ctx.repo.head_oid||!is_oid(&q.commit_oid,ctx.oid_len){return Err(invalid());}
        if q.mainline_index!=0||!q.mainline_parent_oid.is_empty()||q.explicitly_selected_mainline{
            if !revert||!q.explicitly_selected_mainline||q.mainline_index==0||!is_oid(&q.mainline_parent_oid,ctx.oid_len){return Err(invalid());}
            return Box::pin(self.explicit_mainline_revert(ctx,q,cancel)).await;
        }
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        self.verify_staged_head(ctx,&cancel).await?;
        if ctx.repo.shallow{return Err(failure(ErrorCode::Unsupported,"浅克隆不支持单提交模拟"));}
        let verify_shallow=|raw:Vec<u8>|->Result<()>{if boolean(&raw)?{Err(failure(ErrorCode::StaleContext,"浅克隆边界变化，请刷新"))}else{Ok(())}};
        verify_shallow(self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],&cancel).await?)?;
        let scratch=self.private_object_view(ctx,&cancel).await?;let dir=scratch.path();
        if fs2::available_space(dir).map_err(|_|failed())?<DISK_MIN{return Err(limited());}
        let args=["log","-z","-1","--no-show-signature","--no-notes","--no-decorate",FORMAT,&q.commit_oid,"--"].map(str::to_owned);
        let raw=self.run_index_command(dir,&args,None,cancel.clone(),None,Duration::from_secs(15)).await?;
        let revs=parse_revisions(&raw,ctx.oid_len)?;
        let rev=revs.first().filter(|r|r.oid==q.commit_oid).ok_or_else(failed)?;
        if rev.parents.len()!=1{return Err(failure(ErrorCode::Unsupported,"仅支持普通单父提交；根提交与合并提交暂不支持"));}
        let parent=&rev.parents[0];
        let (base,source)=if revert{(&q.commit_oid,parent)}else{(parent,&q.commit_oid)};
        let mut seen=HashSet::new();let mut total=0u64;
        for oid in [base,&q.head_oid,source]{
            if !seen.insert(oid){continue;}
            let args=["ls-tree","-r","-l","-z",oid,"--"].map(str::to_owned);
            let raw=self.run_index_command(dir,&args,None,cancel.clone(),None,Duration::from_secs(15)).await?;
            total=total.checked_add(tree_budget(&raw,ctx.oid_len)?).ok_or_else(limited)?;
            if total>INPUT_MAX{return Err(limited());}
        }
        let base_arg=format!("--merge-base={base}");
        let args=["merge-tree","--write-tree","--name-only","--no-messages","-z",&base_arg,&q.head_oid,source].map(str::to_owned);
        let (code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(15),true,Some(dir),OUTPUT_LIMIT).await?;
        if code==Some(129){return Err(failure(ErrorCode::Unsupported,"本地 Git 不支持显式基准的单提交模拟"));}
        let (tree,mut entries,mut count)=parse_simulation(&raw,code,ctx.oid_len)?;
        scratch_budget(&dir.join("objects"))?;
        if line(&self.query(dir,&["cat-file","-t",&tree],&cancel).await?)?!="tree"{return Err(failed());}
        let status=if code==Some(1){Status::MergePreviewConflict}else{
            let args=["diff-tree","--no-commit-id","--name-status","-r","-z","--no-renames","--no-textconv","--no-ext-diff",&q.head_oid,&tree,"--"].map(str::to_owned);
            let raw=self.run_index_command(dir,&args,None,cancel.clone(),None,Duration::from_secs(15)).await?;
            (entries,count)=parse_changes(&raw)?;Status::MergePreviewClean
        };
        verify_shallow(self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],&cancel).await?)?;
        self.verify_staged_head(ctx,&cancel).await?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        Ok(crate::pb::CommitReplayPreview{tree_id:q.tree_id.clone(),head_oid:q.head_oid.clone(),commit_oid:q.commit_oid.clone(),parent_oid:parent.clone(),
            status:status as i32,total:count,entries,truncated:count>DISPLAY_MAX as u32,..Default::default()})
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn relative_catalog_requires_every_native_change(){
        let l=format!("100644 blob {} 1\tx\0","a".repeat(40));let r=format!("100755 blob {} 1\tx\0" ,"a".repeat(40));
        let (_,left)=tree_catalog(l.as_bytes(),40).unwrap();let (_,right)=tree_catalog(r.as_bytes(),40).unwrap();
        let (entries,count)=parse_changes(b"M\0x\0").unwrap();let proof=relative_proofs(b"M\0x\0",&left,&right,&entries,count).unwrap();
        assert_eq!((proof[0].left_mode,proof[0].result_mode),(0o100644,0o100755));
        assert!(relative_proofs(b"A\0x\0",&left,&right,&entries,count).is_err());assert!(relative_proofs(b"",&left,&right,&[],0).is_err());
    }
    #[test]
    fn merge_parser_rejects_ambiguous_output_and_caps_input(){
        let oid="a".repeat(40);
        let raw=format!("{oid}\0a.txt\0");
        let (_,rows,total)=parse_simulation(raw.as_bytes(),Some(1),40).unwrap();
        assert_eq!(total,1);assert_eq!(rows[0].kind,Change::MergeChangeConflict as i32);
        assert!(parse_simulation(raw.as_bytes(),Some(0),40).is_err());
        let duplicate=format!("{oid}\0x\0x\0");assert!(parse_simulation(duplicate.as_bytes(),Some(1),40).is_err());
        let no_paths=format!("{oid}\0");assert_eq!(parse_simulation(no_paths.as_bytes(),Some(1),40).unwrap().2,0);
        assert!(parse_changes(b"M\0../outside\0").is_err());assert!(parse_changes(b"R100\0a\0b\0").is_err());
        let large=format!("100644 blob {oid} {}\tfile\0",FILE_MAX+1);
        assert_eq!(tree_budget(large.as_bytes(),40).unwrap_err().code,ErrorCode::ResourceLimit as i32);
        let gitlink=format!("160000 commit {oid} -\tchild\0");
        assert_eq!(tree_budget(gitlink.as_bytes(),40).unwrap_err().code,ErrorCode::Unsupported as i32);
    }
}

// Explicit squash of two exact branch tips. This is a private staged candidate,
// never a live merge or commit. The copied object store and index are dropped.
impl Git {
    pub async fn private_squash(&self,ctx:&Context,q:&crate::pb::PrivateSquashQuery,c:Cancel)->Result<crate::pb::PrivateSquashCandidate>{
        if !cfg!(target_os="linux")||!q.explicitly_prepare||q.direction.is_none(){return Err(unsupported());}
        let direction=q.direction.as_ref().ok_or_else(invalid)?;
        if !direction.native_observation.is_empty(){return Err(invalid());}
        let stale=||failure(ErrorCode::StaleContext,"压缩候选所属仓库、引用、索引或配置已变化；请重新选择");
        let identity=ctx.opened_identity.ok_or_else(stale)?;
        let observed=super::merge_direction::observe(ctx,&q.tree_id,&q.left_oid,&q.right_oid,Some(direction),&c)?.ok_or_else(stale)?;
        super::fixed_graph::graph_layout(ctx)?;
        let root=crate::worktree_capture::open_root(Path::new(&ctx.repo.git_dir))?;
        use cap_fs_ext::MetadataExt as CapMetadataExt;
        let md=root.dir_metadata().map_err(|_|stale())?;
        if (CapMetadataExt::dev(&md),CapMetadataExt::ino(&md))!=identity[1]{return Err(stale());}
        let root_mount=crate::worktree_capture::dir_mount(&root)?;
        // Exclude active sequencers, shallow/alternate layouts, and every
        // replacement ref. Strict loose chosen refs are proved by GD183.
        let scope=||->Result<super::ref_diagnostics::Snapshot>{
            super::config_overview::direct_context(ctx,&q.tree_id)?;
            if repository_identity(&ctx.repo)?!=identity||crate::worktree_capture::dir_mount(&root)?!=root_mount{return Err(stale());}
            for name in ["MERGE_HEAD","MERGE_MSG","CHERRY_PICK_HEAD","REVERT_HEAD","REBASE_HEAD","rebase-merge","rebase-apply","sequencer","BISECT_START","shallow","shallow.lock","config.lock"]{
                if super::commit_note::optional(root.symlink_metadata(name))?.is_some(){return Err(unsupported());}
            }
            let raw=super::ref_diagnostics::capture(&root,&c)?;
            if raw.keys().any(|n|n.to_ascii_lowercase().starts_with("refs/replace/"))||
                super::ref_diagnostics::refs(&raw,ctx.oid_len)?.keys().any(|n|n.to_ascii_lowercase().starts_with("refs/replace/")){return Err(unsupported());}
            Ok(raw)
        };
        let refs=scope()?;
        let index=crate::staged_index::capture_physical_bound(Path::new(&ctx.repo.git_dir),identity[1],None,&c)?.ok_or_else(stale)?;
        let cfg=Box::pin(self.draft_config(ctx,&c)).await?;
        if !cfg.files_backend||cfg.partial_clone_markers||cfg.object_format!=Some(ctx.repo.object_format.as_str()){return Err(unsupported());}
        let files=super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?;
        let view=Box::pin(self.maintenance_copy(ctx,&q.tree_id,&files,&c)).await?;
        let dir=view.path();
        let lease=view.begin().map_err(|_|unsupported())?;
        let source_roots=[ctx.cwd.as_path(),Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir)];
        let private_root=crate::worktree_capture::open_root(dir)?;
        let md=private_root.dir_metadata().map_err(|_|failed())?;
        let private_identity=(CapMetadataExt::dev(&md),CapMetadataExt::ino(&md));
        let private_mount=crate::worktree_capture::dir_mount(&private_root)?;
        let private_current=||->Result<()> {
            let opened=crate::worktree_capture::open_root(dir)?;
            let meta=opened.dir_metadata().map_err(|_|failed())?;
            if (CapMetadataExt::dev(&meta),CapMetadataExt::ino(&meta))!=private_identity||
                crate::worktree_capture::dir_mount(&opened)?!=private_mount||
                crate::worktree_capture::dir_mount(&private_root)?!=private_mount{return Err(failed());}
            Ok(())
        };
        private_current()?;
        if !super::private_index_ops::read_tree_slot_absent(&view,&source_roots)?{return Err(unsupported());}
        if fs2::available_space(dir).map_err(|_|failed())?<DISK_MIN{return Err(limited());}
        let bases=self.fixed_bases(ctx,dir,&q.left_oid,&q.right_oid,&c).await?;
        if bases.len()!=1||bases[0]==q.right_oid{return Err(unsupported());}
        let base=&bases[0];
        let mut total_bytes=0u64;
        let mut left=None;
        for oid in [base,&q.left_oid,&q.right_oid]{
            let args=["ls-tree","-r","-l","-z",oid,"--"].map(str::to_owned);
            let raw=self.run_index_command(dir,&args,None,c.clone(),None,Duration::from_secs(15)).await?;
            let (bytes,catalog)=tree_catalog(&raw,ctx.oid_len)?;
            for key in catalog.keys(){super::private_index_ops::safe_path(key)?;}
            total_bytes=total_bytes.checked_add(bytes).ok_or_else(limited)?;
            if total_bytes>INPUT_MAX{return Err(limited());}
            if oid==&q.left_oid{left=Some(catalog);}
        }
        let left=left.ok_or_else(failed)?;
        private_current()?;
        if !super::private_index_ops::read_tree_slot_absent(&view,&source_roots)?{return Err(unsupported());}
        let args=["merge-tree","--write-tree","--name-only","--no-messages","-z",&q.left_oid,&q.right_oid].map(str::to_owned);
        let (code,raw)=self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(15),true,Some(dir),OUTPUT_LIMIT).await?;
        private_current()?;
        let (tree,_,_)=parse_simulation(&raw,code,ctx.oid_len)?;
        if code!=Some(0){return Err(failure(ErrorCode::Unsupported,"私有压缩合并存在冲突；没有待提交候选"));}
        scratch_budget(&dir.join("objects"))?;
        let args=["cat-file","tree",&tree].map(str::to_owned);
        let root_bytes=self.run_index_command(dir,&args,None,c.clone(),None,Duration::from_secs(15)).await?;
        let args=["hash-object","-t","tree","--stdin"].map(str::to_owned);
        let hash=self.run_index_command(dir,&args,Some(root_bytes),c.clone(),None,Duration::from_secs(15)).await?;
        if hash!=format!("{tree}\n").as_bytes(){return Err(failed());}
        let args=["ls-tree","-r","-l","-z",&tree,"--"].map(str::to_owned);
        let listing=self.run_index_command(dir,&args,None,c.clone(),None,Duration::from_secs(15)).await?;
        let (_,result)=tree_catalog(&listing,ctx.oid_len)?;
        for key in result.keys(){super::private_index_ops::safe_path(key)?;}
        let args=["diff-tree","--no-commit-id","--name-status","-r","-z","--no-renames","--no-textconv","--no-ext-diff",&q.left_oid,&tree,"--"].map(str::to_owned);
        let raw=self.run_index_command(dir,&args,None,c.clone(),None,Duration::from_secs(15)).await?;
        let (changes,count)=parse_changes(&raw)?;
        if count==0||count>DISPLAY_MAX as u32{return Err(unsupported());}
        let proofs=relative_proofs(&raw,&left,&result,&changes,count)?;
        if !super::private_index_ops::read_tree_slot_absent(&view,&source_roots)?{return Err(unsupported());}
        private_current()?;
        if !super::private_index_ops::read_tree_slot_absent(&view,&source_roots)?{return Err(unsupported());}
        let args=["read-tree",&tree].map(str::to_owned);
        let (exit,out)=self.private_index_cmd(dir,&args,None,OUTPUT_LIMIT,&c).await?;
        if exit!=Some(0)||!out.is_empty(){return Err(failed());}
        match std::fs::symlink_metadata(dir.join("index.lock")){Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(),_=>return Err(unsupported())}
        let private_index=crate::staged_index::capture_physical_bound(dir,private_identity,None,&c)?.ok_or_else(failed)?;
        let rows=self.index_rows(dir,ctx.oid_len,&c).await?;
        if crate::staged_index::capture_physical_bound(dir,private_identity,None,&c)?.as_ref()!=Some(&private_index){return Err(failed());}
        if rows.len()!=result.len(){return Err(failed());}
        let mut seen=HashSet::new();
        for row in &rows{
            if !seen.insert(&row.path_key)||row.stages.len()!=1{return Err(failed());}
            let file=result.get(&row.path_key).ok_or_else(failed)?;
            let stage=&row.stages[0];
            if stage.stage!=0||stage.mode!=file.mode||stage.oid!=file.oid{return Err(failed());}
        }
        private_current()?;
        if crate::staged_index::capture_physical_bound(dir,private_identity,None,&c)?.as_ref()!=Some(&private_index){return Err(failed());}
        let args=["write-tree"].map(str::to_owned);
        let (exit,out)=self.private_index_cmd(dir,&args,None,OUTPUT_LIMIT,&c).await?;
        private_current()?;
        if exit!=Some(0)||out!=format!("{tree}\n").as_bytes(){return Err(failed());}
        match std::fs::symlink_metadata(dir.join("index.lock")){Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(),_=>return Err(unsupported())}
        let written=crate::staged_index::capture_physical_bound(dir,private_identity,None,&c)?.ok_or_else(failed)?;
        if self.index_rows(dir,ctx.oid_len,&c).await?!=rows||crate::staged_index::capture_physical_bound(dir,private_identity,None,&c)?.as_ref()!=Some(&written){return Err(failed());}
        scratch_budget(&dir.join("objects"))?;
        cfg.recheck(&c).await?;
        super::fixed_graph::graph_layout(ctx)?;
        if scope()?!=refs||super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?!=files||
            crate::staged_index::capture_physical_bound(Path::new(&ctx.repo.git_dir),identity[1],None,&c)?.as_ref()!=Some(&index){return Err(stale());}
        cfg.recheck(&c).await?;
        super::merge_direction::recheck(ctx,&q.tree_id,&q.left_oid,&q.right_oid,Some(&observed),&c)?;
        if crate::staged_index::capture_physical_bound(Path::new(&ctx.repo.git_dir),identity[1],None,&c)?.as_ref()!=Some(&index)||scope()?!=refs{return Err(stale());}
        if *c.borrow(){return Err(canceled());}
        private_current()?;
        if crate::staged_index::capture_physical_bound(dir,private_identity,None,&c)?.as_ref()!=Some(&written){return Err(failed());}
        lease.finish().map_err(|_|failed())?;
        Ok(crate::pb::PrivateSquashCandidate{query:Some(q.clone()),observed_direction:Some(observed),base_oid:base.clone(),result_tree_oid:tree,stage_zero_count:rows.len() as u32,changes,file_proofs:proofs,private_index_verified:true,source_rechecked:true})
    }
}
