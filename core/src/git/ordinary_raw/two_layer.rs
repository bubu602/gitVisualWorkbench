//! GD021 selected ordinary committed-file two-layer byte comparison.
//! Consumes existing single-file metadata plan, no writes or Git status claim.
use super::*;
use crate::pb::{OrdinaryTwoLayerQuery,OrdinaryTwoLayerResult,OrdinaryTwoLayerDiff};

#[cfg(target_os="linux")]
fn metadata(disposition:WorktreeDisposition)->OrdinaryTwoLayerDiff{
    OrdinaryTwoLayerDiff{disposition:disposition as i32,..Default::default()}
}
#[cfg(target_os="linux")]
fn raw_layer(before:&[u8],after:&[u8],mask_all:bool,c:&Cancel)->Result<OrdinaryTwoLayerDiff>{
    if *c.borrow(){return Err(canceled());}
    if before==after{return Ok(metadata(WorktreeDisposition::WorktreeEqualBytes));}
    if before.contains(&0)||after.contains(&0){return Ok(metadata(WorktreeDisposition::WorktreeBinary));}
    if [before,after].iter().any(|b|b.split_inclusive(|v|*v==b'\n').enumerate().any(|(i,row)|i>=100_000||row.len()>64*1024)){
        return Ok(metadata(WorktreeDisposition::WorktreeLineLimit));
    }
    let preview=match selection::RawPreview::from_bytes(before,after,||*c.borrow()){
        Ok(p)=>p,
        Err(selection::Error::Limit)=>return Ok(metadata(WorktreeDisposition::WorktreeLineLimit)),
        Err(selection::Error::Canceled)=>return Err(canceled()),_=>return Err(unsupported()),
    };
    if preview.len()==0{return Err(failed());}
    let lines=preview.page(0,FIRST_PAGE).map_err(|_|limited())?.iter().cloned().map(|row|{
        let mut row=Git::display_row(row);
        // Protect private-key material across BOTH comparisons. A removed
        // key header in the first layer must not expose body lines in the
        // second layer. Existing row-level secret masking remains in force.
        if mask_all{row.kind=crate::pb::PreviewLineKind::PreviewMasked as i32;row.display_text.clear();row.truncated=false;row.escaped_controls=false;}
        RawWorktreeDisplayLine{added:row.added,source_line:row.source_line,ending:row.ending,kind:row.kind,
            display_text:row.display_text,truncated:row.truncated,escaped_controls:row.escaped_controls}
    }).collect::<Vec<_>>();
    Ok(OrdinaryTwoLayerDiff{disposition:WorktreeDisposition::WorktreeText as i32,total_rows:preview.len() as u32,
        truncated:preview.len()>lines.len(),lines})
}
#[cfg(target_os="linux")]
fn private_key(bytes:&[u8])->bool{bytes.windows(b"private key".len()).any(|a|a.eq_ignore_ascii_case(b"private key"))}

impl Git{
    #[cfg(not(target_os="linux"))]
    pub async fn ordinary_two_layer(&self,_:&mut Context,_:&OrdinaryTwoLayerQuery,_:Cancel)->Result<OrdinaryTwoLayerResult>{Err(unsupported())}

    #[cfg(target_os="linux")]
    async fn two_layer_head(&self,ctx:&Context,cap:&StagedCapture,candidate:&CheckedWorktreeCandidate,c:&Cancel)->Result<(String,u32,selection::Blob)>{
        use crate::pb::StagedChangeKind;
        if cap.list.head_oid!=ctx.repo.head_oid||!is_oid(&cap.list.head_oid,ctx.oid_len)||cap.list.head_oid.bytes().all(|b|b==b'0'){return Err(unsupported());}
        let selection::Blob::Regular{mode:index_mode,..}=&candidate.index_blob else{return Err(unsupported());};
        let (mode,oid)=match (candidate.origin,cap.list.files.iter().find(|f|f.path_key==candidate.key)){
            (WorktreeMemberOrigin::StagedDelta,Some(row)) if row.kind()==StagedChangeKind::StagedModified&&row.new_mode==*index_mode&&
                row.new_oid==candidate.index_oid&&row.old_mode==*index_mode=>(row.old_mode,row.old_oid.clone()),
            (WorktreeMemberOrigin::Tracked,None)=>(*index_mode,candidate.index_oid.clone()),
            _=>return Err(failure(ErrorCode::Unsupported,"两层原始比较仅支持同路径、同模式、已有 HEAD 的普通索引文件")),
        };
        if !matches!(mode,0o100644|0o100755)||!is_oid(&oid,ctx.oid_len)||oid.bytes().all(|b|b==b'0'){return Err(unsupported());}
        let path=std::str::from_utf8(&candidate.key).map_err(|_|unsupported())?;
        let private=cap.scratch.path();
        let args=["--literal-pathspecs","ls-tree","-z","--full-tree",&cap.list.head_oid,"--",path].map(str::to_owned);
        let (code,raw)=self.private_index_cmd(private,&args,None,8192,c).await?;
        let mut exact=format!("{mode:06o} blob {oid}\t").into_bytes();exact.extend_from_slice(&candidate.key);exact.push(0);
        if code!=Some(0)||raw!=exact{return Err(stale_worktree_preview());}
        // Strict profile: no applicable path-ancestor attribute file in
        // fixed HEAD or copied index; worktree/admin absence was separately
        // verified by the existing selected-file raw proof.
        for key in candidate.attributes.keys(){
            let attr=std::str::from_utf8(key).map_err(|_|unsupported())?;
            let args=["--literal-pathspecs","ls-tree","-z","--full-tree",&cap.list.head_oid,"--",attr].map(str::to_owned);
            let (code,raw)=self.private_index_cmd(private,&args,None,8192,c).await?;
            if code!=Some(0)||!raw.is_empty(){return Err(unsupported());}
            let args=["--literal-pathspecs","ls-files","--stage","--sparse","-z","--",attr].map(str::to_owned);
            let (code,raw)=self.private_index_cmd(private,&args,None,8192,c).await?;
            if code!=Some(0)||!raw.is_empty(){return Err(unsupported());}
        }
        let blob=self.preview_blob_bounded(private,mode,&oid,PREVIEW_BLOB_LIMIT,c).await?;
        Self::verify_private_index_copy(cap,c).await?;self.verify_staged_capture(ctx,cap,c).await?;
        Ok((oid,mode,blob))
    }
    #[cfg(target_os="linux")]
    pub async fn ordinary_two_layer(&self,ctx:&mut Context,q:&OrdinaryTwoLayerQuery,c:Cancel)->Result<OrdinaryTwoLayerResult>{
        let plan=ctx.ordinary_raw_plan.take().ok_or_else(stale_worktree_preview)?;
        if !q.confirm_raw_read{return Err(failure(ErrorCode::TrustRequired,"未授权所选文件两层原始字节读取；预检已失效"));}
        let selected=q.selection.as_ref().ok_or_else(invalid)?;
        if q.selection_epoch==0||q.plan_id!=plan.id||selected!=&plan.selection||plan.started.elapsed()>=WORKTREE_PREVIEW_TTL{return Err(stale_worktree_preview());}
        let identity=validate_selection(ctx,selected)?;
        if identity!=plan.identity{return Err(stale_worktree_preview());}
        let (cap,candidate)=Box::pin(self.raw_candidate_for_plan(ctx,selected,identity,c.clone())).await
            .map_err(|e|if e.code==ErrorCode::Unsupported as i32{stale_worktree_preview()}else{e})?;
        if candidate.index_oid!=plan.index_oid||candidate.config.0.seal()!=plan.config||candidate.attributes.seal()!=plan.attributes||
            plan.started.elapsed()>=WORKTREE_PREVIEW_TTL{return Err(stale_worktree_preview());}
        let (head_blob_oid,mode,head_blob)=Box::pin(self.two_layer_head(ctx,&cap,&candidate,&c)).await?;
        let head_oid=cap.list.head_oid.clone();
        let observed=Box::pin(self.observe_worktree_target(ctx,&cap,candidate,c.clone())).await?;
        // The single checked observation retains the exact same private
        // index blob for both directions, even if live is metadata-only.
        let compute=c.clone();
        let (first,second,observed)=tokio::task::spawn_blocking(move||{
            let selection::Blob::Regular{bytes:head,..}=&head_blob else{return Err(unsupported());};
            let selection::Blob::Regular{bytes:index,..}=&observed.candidate.index_blob else{return Err(unsupported());};
            let live=match &observed.live.body{crate::worktree_capture::Body::Regular{bytes,..}=>Some(bytes.as_slice()),_=>None};
            let mask=private_key(head)||private_key(index)||live.is_some_and(private_key);
            let first=raw_layer(head,index,mask,&compute)?;
            let second=match &observed.disposition{
                RawDisposition::Text(RawModeEvidence::VerifiedUnix)=>raw_layer(index,live.ok_or_else(unsupported)?,mask,&compute)?,
                RawDisposition::Equal(RawModeEvidence::VerifiedUnix)=>metadata(WorktreeDisposition::WorktreeEqualBytes),
                RawDisposition::Metadata(reason)=>metadata((*reason).disposition()),
                _=>metadata(WorktreeDisposition::WorktreeModeUnverified),
            };
            observed.candidate.config.0.recheck(&compute)?;observed.candidate.attributes.recheck(&compute)?;
            Ok::<_,Failure>((first,second,observed))
        }).await.map_err(|_|failed())??;
        Self::verify_private_index_copy(&cap,&c).await?;self.verify_staged_capture(ctx,&cap,&c).await?;
        let check=c.clone();let observed=tokio::task::spawn_blocking(move||{
            observed.reader.require_bound_identity(observed.candidate.identity)?;
            observed.reader.recheck(&observed.candidate.key,&observed.live,&check)?;
            observed.candidate.attributes.recheck(&check)?;observed.candidate.config.0.recheck(&check)?;
            Ok::<_,Failure>(observed)
        }).await.map_err(|_|failed())??;
        Self::verify_private_index_copy(&cap,&c).await?;self.verify_staged_capture(ctx,&cap,&c).await?;
        let check=c.clone();tokio::task::spawn_blocking(move||{
            observed.reader.require_bound_identity(observed.candidate.identity)?;
            observed.reader.recheck(&observed.candidate.key,&observed.live,&check)?;
            observed.candidate.attributes.recheck(&check)?;observed.candidate.config.0.recheck(&check)
        }).await.map_err(|_|failed())??;
        if *c.borrow(){return Err(canceled());}
        if plan.started.elapsed()>=WORKTREE_PREVIEW_TTL||validate_selection(ctx,selected)?!=identity{return Err(stale_worktree_preview());}
        let result=OrdinaryTwoLayerResult{selection:Some(selected.clone()),plan_id:q.plan_id,selection_epoch:q.selection_epoch,raw_only:true,
            head_oid,head_blob_oid,index_blob_oid:plan.index_oid.clone(),mode,
            head_to_index:Some(first),index_to_worktree:Some(second)};
        if result.encoded_len()>crate::framing::MAX_FRAME-64{return Err(limited());}Ok(result)
    }
}
