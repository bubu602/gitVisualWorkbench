//! Narrow ordinary selected-file raw comparison. This is intentionally not
//! the attested Git status/preview endpoint. No effective ambient policy or
//! conversion equivalence is claimed, no Git child touches the live bytes,
//! and no raw result authorizes a write or bulk/status operation.
use super::*;
mod two_layer;
use crate::pb::{RawWorktreePrepareQuery,RawWorktreePlan,RawWorktreeReadQuery,RawWorktreeRead,RawWorktreeDisplayLine};
use crate::worktree_capture::ObservationSeal;
const FIRST_PAGE:usize=200;

// No content, output, live file handles, or raw config bytes persist here.
// Source observations are equality seals only; never IPC/write authorization.
pub(super) struct RawPlan{
    id:u64,started:Instant,selection:RawWorktreePrepareQuery,
    identity:[(u64,u64);3],index_oid:String,
    config:(u64,ObservationSeal),attributes:(u64,u64,Vec<ObservationSeal>),
}
impl Context{
    pub fn discard_ordinary_raw_plan(&mut self){self.ordinary_raw_plan=None;}
}
fn validate_selection(ctx:&Context,q:&RawWorktreePrepareQuery)->Result<[(u64,u64);3]>{
    if ctx.repo.bare||ctx.repo.git_dir!=ctx.repo.common_dir||Path::new(&ctx.repo.root).join(".git")!=Path::new(&ctx.repo.git_dir){return Err(unsupported());}
    if ctx.repo.tree_id!=q.tree_id{return Err(stale_worktree_preview());}
    let path=std::str::from_utf8(&q.path_key).map_err(|_|unsupported())?;
    if path.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')){return Err(unsupported());}
    super::private_index_ops::safe_path(&q.path_key)?;
    if !is_oid(&q.staged_snapshot_id,64){return Err(invalid());}
    // Narrow source object namespace: reject alternate chains, reftable,
    // symlinked object root/info paths, and non-direct metadata layout.
    // The ordinary raw endpoint never borrows an external object library.
    super::commit_note::paths(ctx,&q.tree_id)?;
    let identity=preview_context_identity(ctx)?;
    if ctx.opened_identity!=Some(identity){return Err(stale_worktree_preview());}
    Ok(identity)
}
impl Git{
    #[cfg(not(target_os="linux"))]
    pub async fn ordinary_raw_prepare(&self,_:&mut Context,_:&RawWorktreePrepareQuery,_:u64,_:Cancel)->Result<RawWorktreePlan>{Err(unsupported())}
    #[cfg(not(target_os="linux"))]
    pub async fn ordinary_raw_read(&self,_:&mut Context,_:&RawWorktreeReadQuery,_:Cancel)->Result<RawWorktreeRead>{Err(unsupported())}
    #[cfg(target_os="linux")]
    async fn raw_candidate_for_plan(&self,ctx:&Context,q:&RawWorktreePrepareQuery,identity:[(u64,u64);3],cancel:Cancel)->Result<(StagedCapture,CheckedWorktreeCandidate)>{
        if *cancel.borrow(){return Err(canceled());}
        // Same existing local-config/attribute policy; no live target bytes.
        let config_scratch=Self::private_git_cache(ctx,None)?;
        let config=Box::pin(self.observe_worktree_local_config(ctx,&config_scratch,cancel.clone())).await
            .map_err(|e|if e.code==ErrorCode::Unsupported as i32{failure(ErrorCode::Unsupported,"本地配置不符合受限原始字节比较条件（须明确 core.autocrlf=false，不能包含自定义转换或 include）；未读取所选工作树文件")}else{e})?;
        let cap=Box::pin(self.capture_staged_with_cache(ctx,&q.tree_id,Some(config_scratch),cancel.clone())).await?;
        if cap.identity!=identity||cap.list.snapshot_id!=q.staged_snapshot_id{return Err(stale_worktree_preview());}
        let candidate=Box::pin(self.observe_worktree_candidate_with_config(ctx,&cap,&q.path_key,config,cancel.clone())).await?;
        if candidate.identity!=identity||candidate.snapshot_id!=q.staged_snapshot_id||validate_selection(ctx,q)?!=identity{return Err(stale_worktree_preview());}
        Ok((cap,candidate))
    }
    #[cfg(target_os="linux")]
    pub async fn ordinary_raw_prepare(&self,ctx:&mut Context,q:&RawWorktreePrepareQuery,id:u64,cancel:Cancel)->Result<RawWorktreePlan>{
        ctx.discard_ordinary_raw_plan();
        if id==0{return Err(invalid());}
        let started=Instant::now();let identity=validate_selection(ctx,q)?;
        let (_cap,candidate)=Box::pin(self.raw_candidate_for_plan(ctx,q,identity,cancel.clone())).await?;
        if *cancel.borrow(){return Err(canceled());}
        if started.elapsed()>=WORKTREE_PREVIEW_TTL{return Err(stale_worktree_preview());}
        let plan=RawPlan{id,started,selection:q.clone(),identity,index_oid:candidate.index_oid.clone(),
            config:candidate.config.0.seal(),attributes:candidate.attributes.seal()};
        let out=RawWorktreePlan{selection:Some(q.clone()),plan_id:id,index_oid:plan.index_oid.clone(),raw_only:true,max_rows:FIRST_PAGE as u32};
        ctx.ordinary_raw_plan=Some(Arc::new(plan));Ok(out)
    }
    #[cfg(target_os="linux")]
    pub async fn ordinary_raw_read(&self,ctx:&mut Context,q:&RawWorktreeReadQuery,cancel:Cancel)->Result<RawWorktreeRead>{
        // Consume the plan even for denial, malformed request, stale source,
        // output resource failure or cancellation. Dispatcher also retires
        // its original copy before the worker begins.
        let plan=ctx.ordinary_raw_plan.take().ok_or_else(stale_worktree_preview)?;
        if !q.confirm_raw_read{return Err(failure(ErrorCode::TrustRequired,"未授权本次所选文件字节读取；预检已失效"));}
        let selection=q.selection.as_ref().ok_or_else(invalid)?;
        if q.plan_id!=plan.id||selection!=&plan.selection||plan.started.elapsed()>=WORKTREE_PREVIEW_TTL{return Err(stale_worktree_preview());}
        let identity=validate_selection(ctx,selection)?;
        if identity!=plan.identity{return Err(stale_worktree_preview());}
        let(cap,candidate)=Box::pin(self.raw_candidate_for_plan(ctx,selection,identity,cancel.clone())).await
            .map_err(|e|if e.code==ErrorCode::Unsupported as i32{stale_worktree_preview()}else{e})?;
        // Require config/attribute absence and exact index member evidence
        // to agree with the plan BEFORE reading the selected live file.
        if candidate.index_oid!=plan.index_oid||candidate.config.0.seal()!=plan.config||candidate.attributes.seal()!=plan.attributes||
            plan.started.elapsed()>=WORKTREE_PREVIEW_TTL{return Err(stale_worktree_preview());}
        let checked=Box::pin(self.observe_worktree_raw_comparison(ctx,&cap,candidate,cancel.clone())).await?;
        let mut result=RawWorktreeRead{selection:Some(selection.clone()),plan_id:plan.id,raw_only:true,..Default::default()};
        match checked.into_text(){
            Err(disposition)=>{
                Self::verify_private_index_copy(&cap,&cancel).await?;self.verify_staged_capture(ctx,&cap,&cancel).await?;
                result.disposition=disposition as i32;
            },
            Ok(pair)=>{
                let preview=Box::pin(self.preview_worktree_pair(ctx,&cap,pair,cancel.clone())).await?;
                result.disposition=WorktreeDisposition::WorktreeText as i32;result.total_rows=preview.len() as u32;
                result.lines=preview.page(0,FIRST_PAGE).map_err(|_|limited())?.iter().cloned().map(|row|{
                    let row=Self::display_row(row);
                    RawWorktreeDisplayLine{added:row.added,source_line:row.source_line,ending:row.ending,kind:row.kind,display_text:row.display_text,truncated:row.truncated,escaped_controls:row.escaped_controls}
                }).collect();
                result.truncated=result.total_rows>result.lines.len() as u32;
            }
        }
        if *cancel.borrow(){return Err(canceled());}
        if plan.started.elapsed()>=WORKTREE_PREVIEW_TTL||validate_selection(ctx,selection)?!=identity{return Err(stale_worktree_preview());}
        if result.encoded_len()>crate::framing::MAX_FRAME-64{return Err(limited());}
        Ok(result)
    }
}

use crate::pb::{OrdinaryStagePreviewQuery,OrdinaryStagePreview,OrdinaryStageBuildQuery,OrdinaryStageCandidate};
pub(super) struct StagePlan{
    pub(in crate::git) id:u64,pub(in crate::git) started:Instant,pub(in crate::git) selection:RawWorktreePrepareQuery,
    pub(in crate::git) seal:RawPairSeal,pub(in crate::git) total:usize,pub(in crate::git) index_digest:[u8;32],
}
impl Context{
    pub fn discard_ordinary_stage_plan(&mut self){self.ordinary_stage_plan=None;}
}
#[cfg(target_os="linux")]
fn stage_selection_error(e:selection::Error)->Failure{
    match e{
        selection::Error::Canceled=>canceled(),selection::Error::Stale=>stale_worktree_preview(),
        selection::Error::Limit=>limited(),
        selection::Error::NoChange|selection::Error::InvalidSelection=>failure(ErrorCode::InvalidRequest,"选中差异行无效或没有变化，不会回退整文件"),
        _=>failure(ErrorCode::Unsupported,"不能生成受支持的私有分块候选，不会回退整文件")
    }
}
#[cfg(target_os="linux")]
pub(in crate::git) fn stage_binding(q:&RawWorktreePrepareQuery,id:u64)->selection::Binding{
    selection::Binding{repository:q.tree_id.clone(),snapshot:q.staged_snapshot_id.clone(),generation:id,path_key:q.path_key.clone(),intent:selection::Intent::Stage}
}
#[cfg(target_os="linux")]
fn stage_snapshot(pair:&CheckedRawPair,binding:selection::Binding,cancel:&Cancel)->Result<(selection::Snapshot,selection::Blob,selection::Blob)>{
    let selection::Blob::Regular{mode,..}=&pair.candidate.index_blob else{return Err(unsupported());};
    let crate::worktree_capture::Body::Regular{bytes,..}=&pair.live.body else{return Err(unsupported());};
    if pair.mode!=RawModeEvidence::VerifiedUnix{return Err(unsupported());}
    let old=pair.candidate.index_blob.clone();let live=selection::Blob::Regular{mode:*mode,bytes:bytes.clone()};
    let snap=selection::Snapshot::from_raw(binding,old.clone(),live.clone(),||*cancel.borrow()).map_err(stage_selection_error)?;
    Ok((snap,old,live))
}
impl Git{
    #[cfg(not(target_os="linux"))]
    pub async fn ordinary_stage_preview(&self,_:&mut Context,_:&OrdinaryStagePreviewQuery,_:u64,_:Cancel)->Result<OrdinaryStagePreview>{Err(unsupported())}
    #[cfg(not(target_os="linux"))]
    pub async fn ordinary_stage_build(&self,_:&mut Context,_:&OrdinaryStageBuildQuery,_:Cancel)->Result<OrdinaryStageCandidate>{Err(unsupported())}

    #[cfg(target_os="linux")]
    async fn stage_recheck_pair(&self,ctx:&Context,cap:&StagedCapture,pair:CheckedRawPair,check_private_original:bool,cancel:Cancel)->Result<()>{
        if check_private_original{Self::verify_private_index_copy(cap,&cancel).await?;}
        // After creating the candidate the copy intentionally differs. The
        // original index digest/HEAD/identity are still rechecked separately.
        self.verify_staged_capture(ctx,cap,&cancel).await?;
        let check=cancel.clone();
        tokio::task::spawn_blocking(move||{
            pair.reader.require_bound_identity(pair.candidate.identity)?;
            pair.reader.recheck(&pair.candidate.key,&pair.live,&check)?;
            pair.candidate.attributes.recheck(&check)?;
            pair.candidate.config.0.recheck(&check)
        }).await.map_err(|_|failed())??;
        if *cancel.borrow(){return Err(canceled());}Ok(())
    }
    #[cfg(target_os="linux")]
    pub async fn ordinary_stage_preview(&self,ctx:&mut Context,q:&OrdinaryStagePreviewQuery,id:u64,cancel:Cancel)->Result<OrdinaryStagePreview>{
        ctx.discard_ordinary_stage_plan();
        let raw=ctx.ordinary_raw_plan.take().ok_or_else(stale_worktree_preview)?;
        if !q.confirm_private_preview{return Err(failure(ErrorCode::TrustRequired,"未授权读取分块私有候选预览；原始预检已失效"));}
        let selected=q.selection.as_ref().ok_or_else(invalid)?;
        if id==0||q.raw_plan_id!=raw.id||selected!=&raw.selection||raw.started.elapsed()>=WORKTREE_PREVIEW_TTL{return Err(stale_worktree_preview());}
        let identity=validate_selection(ctx,selected)?;
        if identity!=raw.identity{return Err(stale_worktree_preview());}
        let(cap,candidate)=Box::pin(self.raw_candidate_for_plan(ctx,selected,identity,cancel.clone())).await
            .map_err(|e|if e.code==ErrorCode::Unsupported as i32{stale_worktree_preview()}else{e})?;
        if candidate.index_oid!=raw.index_oid||candidate.config.0.seal()!=raw.config||candidate.attributes.seal()!=raw.attributes||
            raw.started.elapsed()>=WORKTREE_PREVIEW_TTL{return Err(stale_worktree_preview());}
        let RawWorktreeComparison::Text(pair)=Box::pin(self.observe_worktree_raw_comparison(ctx,&cap,candidate,cancel.clone())).await?
            else{return Err(failure(ErrorCode::Unsupported,"仅支持已核对的普通文本字节差异，不形成删除或整文件候选"));};
        let seal=pair.seal();let binding=stage_binding(selected,id);let compute=cancel.clone();
        let (pair,lines,total)=tokio::task::spawn_blocking(move||{
            let(snap,_,_)=stage_snapshot(&pair,binding.clone(),&compute)?;
            let page=snap.preview(&binding,0,FIRST_PAGE).map_err(stage_selection_error)?;
            // Complete visible candidate diff only. Never silently permit
            // selection over an unseen tail or fall back to whole-file.
            if page.total_edits==0||page.total_edits>FIRST_PAGE||page.next_offset!=page.total_edits{return Err(limited());}
            let lines=page.lines.into_iter().map(Self::display_row).collect::<Vec<_>>();
            Ok::<_,Failure>((pair,lines,page.total_edits))
        }).await.map_err(|_|failed())??;
        Box::pin(self.stage_recheck_pair(ctx,&cap,pair,true,cancel.clone())).await?;
        if raw.started.elapsed()>=WORKTREE_PREVIEW_TTL||validate_selection(ctx,selected)?!=identity{return Err(stale_worktree_preview());}
        let out=OrdinaryStagePreview{selection:Some(selected.clone()),session_id:id,old_index_oid:raw.index_oid.clone(),total_rows:total as u32,lines,raw_only:true,execution_allowed:false};
        if out.encoded_len()>crate::framing::MAX_FRAME-64{return Err(limited());}
        ctx.ordinary_stage_plan=Some(Arc::new(StagePlan{id,started:raw.started,selection:selected.clone(),seal,total,index_digest:cap.digest.ok_or_else(unsupported)?}));
        Ok(out)
    }

    #[cfg(target_os="linux")]
    async fn stage_other_records(&self,ctx:&Context,dir:&Path,key:&[u8],cancel:&Cancel)->Result<Vec<Vec<u8>>>{
        let args=["ls-files","--stage","--debug","--sparse","-z"].map(str::to_owned);
        let(code,raw)=self.private_index_cmd(dir,&args,None,crate::worktree_member::MAX_INVENTORY_OUTPUT,cancel).await?;
        if code!=Some(0){return Err(unsupported());}
        // Validate complete inventory grammar and duplicate keys/stages, then
        // retain exact native unselected records, including all debug flags.
        crate::worktree_member::tracked_candidates(&raw,ctx.oid_len,crate::backup_manifest::Platform::Unix).map_err(|_|unsupported())?;
        crate::worktree_member::other_records(&raw,key,ctx.oid_len).map_err(|_|unsupported())
    }

    #[cfg(target_os="linux")]
    pub async fn ordinary_stage_build(&self,ctx:&mut Context,q:&OrdinaryStageBuildQuery,cancel:Cancel)->Result<OrdinaryStageCandidate>{
        use crate::selection::{EditId,Side,DisplayKind,Blob};
        let plan=ctx.ordinary_stage_plan.take().ok_or_else(stale_worktree_preview)?;
        if !q.confirm_private_candidate{return Err(failure(ErrorCode::TrustRequired,"未确认创建私有候选，选区已失效"));}
        let selected=q.selection.as_ref().ok_or_else(invalid)?;
        if q.session_id!=plan.id||selected!=&plan.selection||q.total_rows as usize!=plan.total||plan.started.elapsed()>=WORKTREE_PREVIEW_TTL{return Err(stale_worktree_preview());}
        if q.selected.is_empty()||q.selected.len()>plan.total{return Err(invalid());}
        let identity=validate_selection(ctx,selected)?;
        if identity!=plan.seal.identity{return Err(stale_worktree_preview());}
        let(cap,candidate)=Box::pin(self.raw_candidate_for_plan(ctx,selected,identity,cancel.clone())).await
            .map_err(|e|if e.code==ErrorCode::Unsupported as i32{stale_worktree_preview()}else{e})?;
        if candidate.index_oid!=plan.seal.index_oid||candidate.config.0.seal()!=plan.seal.config||candidate.attributes.seal()!=plan.seal.attributes||
            plan.started.elapsed()>=WORKTREE_PREVIEW_TTL{return Err(stale_worktree_preview());}
        let RawWorktreeComparison::Text(pair)=Box::pin(self.observe_worktree_raw_comparison(ctx,&cap,candidate,cancel.clone())).await?
            else{return Err(stale_worktree_preview());};
        // Match actual source bytes/digest/mode/parent chain/identity and local
        // evidence to the exact previously displayed snapshot before planning.
        if pair.seal()!=plan.seal||pair.mode!=RawModeEvidence::VerifiedUnix{return Err(stale_worktree_preview());}
        // A fully masked private-key file is not eligible even with per-row
        // consent; removing its label could otherwise expose retained key body.
        let selection::Blob::Regular{bytes:old_bytes,..}=&pair.candidate.index_blob else{return Err(unsupported());};
        let crate::worktree_capture::Body::Regular{bytes:live_bytes,..}=&pair.live.body else{return Err(unsupported());};
        if [old_bytes,live_bytes].iter().any(|b|b.windows(b"private key".len()).any(|w|w.eq_ignore_ascii_case(b"private key"))){
            return Err(failure(ErrorCode::Unsupported,"整文件遮盖的私钥内容不生成私有候选"));
        }
        let binding=stage_binding(selected,plan.id);let expected=plan.total;let edits=q.selected.iter().map(|e|EditId{hunk:e.hunk,side:if e.added{Side::Add}else{Side::Remove},ordinal:e.ordinal}).collect::<Vec<_>>();
        let selected_count=edits.len();let compute=cancel.clone();let allow_masked=q.confirm_masked_rows;
        if allow_masked&&(std::str::from_utf8(old_bytes).is_err()||std::str::from_utf8(live_bytes).is_err()){return Err(unsupported());}
        let (pair,mode,bytes)=tokio::task::spawn_blocking(move||{
            let(snap,old,live)=stage_snapshot(&pair,binding.clone(),&compute)?;
            let page=snap.preview(&binding,0,FIRST_PAGE).map_err(stage_selection_error)?;
            if page.total_edits!=expected||page.next_offset!=expected{return Err(stale_worktree_preview());}
            // Masked bytes require an additional explicit private-only consent.
            // Never use the masked or displayed text to construct the payload.
            let mut masked=false;
            for edit in &edits{
                let row=page.lines.iter().find(|r|&r.id==edit).ok_or_else(invalid)?;
                if row.truncated||row.kind==DisplayKind::NonUtf8{return Err(failure(ErrorCode::Unsupported,"所选行截断或非 UTF-8，未生成候选"));}
                masked|=row.kind==DisplayKind::Masked;
            }
            if masked&&!allow_masked{return Err(failure(ErrorCode::TrustRequired,"所选行含遮盖内容，未额外确认仅在私有候选中保留原字节"));}
            if allow_masked&&!masked{return Err(invalid());}
            let result=snap.plan(&binding,&old,&live,&edits).map_err(stage_selection_error)?;
            let Blob::Regular{mode,bytes}=result.result else{return Err(unsupported());};
            Ok::<_,Failure>((pair,mode,bytes))
        }).await.map_err(|_|failed())??;
        Self::verify_private_index_copy(&cap,&cancel).await?;
        self.verify_staged_capture(ctx,&cap,&cancel).await?;
        let dir=cap.scratch.path();
        let other_records=Box::pin(self.stage_other_records(ctx,dir,&selected.path_key,&cancel)).await?;
        let size=bytes.len() as u32;let lines=bytes.split_inclusive(|b|*b==b'\n').count() as u32;
        let (sensitive_line_hints,more_line_hints)=crate::commit_review::sensitive_locations(&bytes);
        // All writes go ONLY into the private, independently allocated cache
        // and copied index. No user-selected output or source Git index path.
        let args=["hash-object","-w","--no-filters","--stdin"].map(str::to_owned);
        let(code,raw)=self.private_index_cmd(dir,&args,Some(bytes.clone()),128,&cancel).await?;
        if code!=Some(0){return Err(failed());}
        let oid=super::commit_note::strict_oid(raw.strip_suffix(b"\n").ok_or_else(failed)?,ctx.oid_len)?;
        let actual=self.preview_blob_bounded(dir,mode,&oid,PREVIEW_BLOB_LIMIT,&cancel).await?;
        if actual!=(Blob::Regular{mode,bytes}){return Err(failed());}
        let mut entry=format!("{mode:06o} {oid}\t").into_bytes();entry.extend_from_slice(&selected.path_key);entry.push(0);
        let args=["update-index","-z","--index-info"].map(str::to_owned);
        let(code,_)=self.private_index_cmd(dir,&args,Some(entry),128,&cancel).await?;
        if code!=Some(0){return Err(failed());}
        let member=Box::pin(self.lookup_private_regular_member(ctx,&cap,&selected.path_key,cancel.clone())).await?;
        if member.mode!=mode||member.oid!=oid.as_bytes(){return Err(failed());}
        let other_after=Box::pin(self.stage_other_records(ctx,dir,&selected.path_key,&cancel)).await?;
        if other_after!=other_records{return Err(failure(ErrorCode::Unsupported,"私有候选索引的未选记录发生变化，已丢弃候选"));}
        let entries=other_records.len() as u32;
        // Read back the exact staged member after the native copied-index
        // write; hash verified by preview_blob_bounded, content equals plan.
        let staged=self.preview_blob_bounded(dir,mode,&oid,PREVIEW_BLOB_LIMIT,&cancel).await?;
        if staged!=actual{return Err(failed());}
        let Blob::Regular{bytes:readback,..}=staged else{return Err(failed());};
        let preview_rows=selection::candidate_display(&readback,FIRST_PAGE).into_iter().map(|row|{
            let row=Self::display_row(row);
            crate::pb::OrdinaryCandidateLine{line_number:row.source_line,ending:row.ending,kind:row.kind,display_text:row.display_text,truncated:row.truncated,escaped_controls:row.escaped_controls}
        }).collect::<Vec<_>>();
        let preview_truncated=preview_rows.len()<lines as usize;
        Box::pin(self.stage_recheck_pair(ctx,&cap,pair,false,cancel.clone())).await?;
        if plan.started.elapsed()>=WORKTREE_PREVIEW_TTL||validate_selection(ctx,selected)?!=identity{return Err(stale_worktree_preview());}
        if *cancel.borrow(){return Err(canceled());}
        let result=OrdinaryStageCandidate{selection:Some(selected.clone()),session_id:plan.id,old_index_oid:plan.seal.index_oid.clone(),candidate_oid:oid,result_mode:mode,result_bytes:size,result_lines:lines,
            unselected_edits:(plan.total-selected_count) as u32,private_index_verified:true,blob_readback_verified:true,other_index_records_verified:entries,
            execution_allowed:false,raw_only:true,sensitive_line_hints,more_line_hints,preview_rows,preview_truncated};
        if result.encoded_len()>crate::framing::MAX_FRAME-64{return Err(limited());}
        Ok(result)
    }
}
