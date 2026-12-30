//! Selected ordinary repository preflight. No source write, no generic
//! execution token, no semantic worktree status or raw content returned.
use super::*;
use crate::pb::{OrdinaryFileKeysQuery,OrdinaryFileKeys,OrdinaryFileKey,OrdinaryFilePlanQuery,OrdinaryFilePlan,
    OrdinaryFileRecheckQuery,OrdinaryFileObservation,OrdinaryEntryKind as E,OrdinaryRawEvidence as R,
    OrdinaryFileKind as K,OrdinaryStashQuery,OrdinaryStashChoices,OrdinaryStashChoice,RefListQuery,RefListKind};
use crate::{worktree_capture::{Reader,EntryMetadata,EntryKind,ObservationSeal,LocalConfigObservation},
    worktree_member::{self,MemberError},backup_manifest::{self,Platform}};
use super::content_search::{literal_os_path,path_blob};
use std::collections::BTreeSet;

const MAX_SELECT:usize=8;
const LOCK_MARKERS:[&str;12]=["HEAD.lock","config.lock","packed-refs.lock","refs/stash.lock","rebase-merge","rebase-apply",
    "MERGE_HEAD","CHERRY_PICK_HEAD","REVERT_HEAD","sequencer","BISECT_LOG","index.lock"];
pub(super) struct PlanSeal{
    query:OrdinaryFilePlanQuery,report:OrdinaryFilePlan,config:[u8;32],metadata:Vec<EntryMetadata>,
    raw:Vec<Option<ObservationSeal>>,locks:Vec<bool>,stash_observed:Vec<u8>,identity:[(u64,u64);3],
}
fn validate_key(key:&[u8])->Result<Vec<u8>>{
    let platform=if cfg!(windows){Platform::Windows}else{Platform::Unix};
    backup_manifest::validate_path(key,platform).map_err(|e|if e==backup_manifest::Error::Limit{limited()}else{unsupported()})
}
fn overlap(a:&[u8],b:&[u8])->bool{
    a==b||a.strip_prefix(b).is_some_and(|r|r.starts_with(b"/"))||b.strip_prefix(a).is_some_and(|r|r.starts_with(b"/"))
}
fn lock_markers(ctx:&Context)->Result<Vec<bool>>{
    let gd=Path::new(&ctx.repo.git_dir);
    LOCK_MARKERS.iter().map(|p|match std::fs::symlink_metadata(gd.join(p)){
        Ok(_)=>Ok(true),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(false),Err(_)=>Err(failed())
    }).collect()
}
fn entry_kind(meta:&EntryMetadata)->E{
    match meta.kind{EntryKind::Missing=>E::Missing,EntryKind::Regular=>E::Regular,EntryKind::Directory=>E::Directory,EntryKind::Unsafe=>E::Unsafe}
}
fn key_label(key:&[u8])->String{path_display(key)}
fn raw_refused(e:&Failure)->bool{matches!(ErrorCode::try_from(e.code),Ok(ErrorCode::Unsupported|ErrorCode::ResourceLimit))}
impl Git{
    fn ordinary_identity(&self,ctx:&Context,tree:&str)->Result<[(u64,u64);3]>{
        super::config_overview::direct_context(ctx,tree)?;
        if ctx.repo.bare{return Err(unsupported());}
        let identity=preview_context_identity(ctx)?;
        if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"打开时工作树身份已变化，请重新打开"));}
        Self::staged_lock_free(ctx)?;Ok(identity)
    }
    async fn ordinary_config(&self,ctx:&Context,cancel:&Cancel)->Result<(super::draft_guard::DraftConfig,LocalConfigObservation,[u8;32])>{
        let config=Box::pin(self.draft_config(ctx,cancel)).await?;
        if !config.files_backend{return Err(unsupported());}
        let gd=PathBuf::from(&ctx.repo.git_dir);let common=PathBuf::from(&ctx.repo.common_dir);let token=cancel.clone();
        let observed=tokio::task::spawn_blocking(move||LocalConfigObservation::capture(&gd,&common,&token)).await.map_err(|_|failed())??;
        let hash=Sha256::digest(observed.bytes()?).into();Ok((config,observed,hash))
    }
    async fn ordinary_exact_index(&self,ctx:&Context,cap:&StagedCapture,key:&[u8],cancel:&Cancel)->Result<(bool,Option<worktree_member::Member>)>{
        Self::verify_private_index_state(cap,cancel).await?;
        let args=["--literal-pathspecs","ls-files","--stage","--debug","--sparse","-z","--"].map(str::to_owned);
        let mut command=self.command(Some(cap.scratch.path()),&args);command.arg(literal_os_path(key)?);
        let (code,output)=self.run_child(command,None,cancel.clone(),Duration::from_secs(15),true,None,worktree_member::MAX_OUTPUT).await?;
        if code!=Some(0){return Err(unsupported());}
        let member=if output.is_empty(){None}else{match worktree_member::exact_member(key,ctx.oid_len,&output){
            Ok(v)=>Some(v),Err(MemberError::Limit)=>return Err(limited()),Err(_)=>None
        }};
        Self::verify_private_index_state(cap,cancel).await?;Ok((!output.is_empty(),member))
    }
    async fn ordinary_source_blob(&self,ctx:&Context,cap:&StagedCapture,oid:&str,key:&[u8],cancel:&Cancel)->Result<Option<String>>{
        if self.immutable_object_type(cap.scratch.path(),oid,ctx.oid_len,cancel).await?!="commit"{return Err(invalid());}
        let args=["--literal-pathspecs","ls-tree","-z","--full-tree",oid,"--"].map(str::to_owned);
        let mut command=self.command(Some(cap.scratch.path()),&args);command.arg(literal_os_path(key)?);
        let (code,raw)=self.run_child(command,None,cancel.clone(),Duration::from_secs(15),true,None,64*1024).await?;
        if code!=Some(0){return Err(failed());}if raw.is_empty(){return Ok(None);}
        let (_,blob)=path_blob(&raw,key,ctx.oid_len)?;if self.immutable_object_type(cap.scratch.path(),&blob,ctx.oid_len,cancel).await?!="blob"{return Err(unsupported());}
        Ok(Some(blob))
    }
    pub async fn ordinary_file_keys(&self,ctx:&Context,q:&OrdinaryFileKeysQuery,cancel:Cancel)->Result<OrdinaryFileKeys>{
        let identity=self.ordinary_identity(ctx,&q.tree_id)?;let (config,local,_)=Box::pin(self.ordinary_config(ctx,&cancel)).await?;
        let cap=Box::pin(self.capture_staged(ctx,&q.tree_id,cancel.clone())).await?;
        if cap.identity!=identity{return Err(failure(ErrorCode::StaleContext,"私有索引与打开时身份不符"));}
        let mut result=OrdinaryFileKeys{tree_id:q.tree_id.clone(),index_snapshot:cap.list.snapshot_id.clone(),..Default::default()};
        if cap.digest.is_some(){
            let inventory=Box::pin(self.observe_tracked_inventory(ctx,&cap,cancel.clone())).await?;
            result.truncated=inventory.candidates.len()>200;result.excluded=inventory.excluded;
            for candidate in inventory.candidates.into_iter().take(200){
                let key=candidate.key;let oid=String::from_utf8(candidate.member.oid).map_err(|_|failed())?;
                result.keys.push(OrdinaryFileKey{display_path:key_label(&key),path_key:key,index_oid:oid,mode:candidate.member.mode});
            }
        }else{Self::verify_private_index_state(&cap,&cancel).await?;}
        config.recheck(&cancel).await?;local.recheck(&cancel)?;self.verify_staged_capture(ctx,&cap,&cancel).await?;
        if self.ordinary_identity(ctx,&q.tree_id)?!=identity{return Err(failure(ErrorCode::StaleContext,"工作树身份变化"));}Ok(result)
    }
    async fn ordinary_stash_list(&self,ctx:&Context,tree:&str,cancel:&Cancel)->Result<OrdinaryStashChoices>{
        let actual=Box::pin(self.ref_list(ctx,&RefListQuery{tree_id:tree.into(),kind:RefListKind::RefListStash as i32},cancel.clone())).await?;
        let mut seen=BTreeSet::new();let mut choices=Vec::new();
        for row in actual.refs{
            if is_oid(&row.oid,ctx.oid_len)&&matches!(row.stash_parents.len(),2|3)&&row.stash_parents.iter().all(|v|is_oid(v,ctx.oid_len))&&seen.insert(row.oid.clone()){
                choices.push(OrdinaryStashChoice{oid:row.oid,parents:row.stash_parents});
            }
        }
        Ok(OrdinaryStashChoices{tree_id:tree.into(),choices,truncated:actual.truncated})
    }
    pub async fn ordinary_stash_choices(&self,ctx:&Context,q:&OrdinaryStashQuery,cancel:Cancel)->Result<OrdinaryStashChoices>{
        let identity=self.ordinary_identity(ctx,&q.tree_id)?;let (config,local,_)=Box::pin(self.ordinary_config(ctx,&cancel)).await?;
        let result=Box::pin(self.ordinary_stash_list(ctx,&q.tree_id,&cancel)).await?;
        if result!=Box::pin(self.ordinary_stash_list(ctx,&q.tree_id,&cancel)).await?{return Err(failure(ErrorCode::StaleContext,"本地贮藏记录变化，请刷新"));}
        config.recheck(&cancel).await?;local.recheck(&cancel)?;
        if self.ordinary_identity(ctx,&q.tree_id)?!=identity{return Err(failed());}Ok(result)
    }
    pub(super) async fn ordinary_raw_observation(&self,ctx:&Context,cap:&StagedCapture,key:&[u8],cancel:&Cancel)->Result<(R,Option<ObservationSeal>)>{
        // Explicit selected-path consent is verified by the caller. This is
        // only the existing scoped identity/config/attributes byte acquisition,
        // NOT the semantic WorktreePreview/WorktreeStatus production gate.
        let result=async{
            let config=Box::pin(self.observe_worktree_local_config(ctx,&cap.scratch,cancel.clone())).await?;
            let candidate=Box::pin(self.observe_worktree_candidate_with_config(ctx,cap,key,config,cancel.clone())).await?;
            let target=Box::pin(self.observe_worktree_target(ctx,cap,candidate,cancel.clone())).await?;
            let evidence=match target.disposition{RawDisposition::Equal(_)=>R::Equal,RawDisposition::Text(_)=>R::Different,
                RawDisposition::Metadata(_)=>R::Unavailable};
            // No source byte, digest or object payload enters the response or
            // persists in the plan. Internal opaque equality seal only.
            Ok::<_,Failure>((evidence,Some(target.live.seal())))
        }.await;
        match result{Ok(v)=>Ok(v),Err(e) if raw_refused(&e)=>Ok((R::Unavailable,None)),Err(e)=>Err(e)}
    }
    async fn make_ordinary_plan(&self,ctx:&Context,q:&OrdinaryFilePlanQuery,cancel:Cancel)->Result<PlanSeal>{
        let identity=self.ordinary_identity(ctx,&q.tree_id)?;let kind=K::try_from(q.kind).map_err(|_|invalid())?;
        if kind==K::Unspecified||q.selected_keys.len()>MAX_SELECT||q.explicit_raw_consent&&q.selected_keys.len()>4||
            kind!=K::StashApply&&q.selected_keys.is_empty()||
            matches!(kind,K::Restore|K::Move|K::Untrack)&&q.selected_keys.len()!=1||
            (kind==K::Move)!=!q.target_key.is_empty()||kind!=K::Restore&&!q.source_oid.is_empty()||
            (kind==K::StashApply)!=!q.stash_oid.is_empty()||kind!=K::StashCreate&&(q.keep_index||q.include_untracked)||
            !q.source_oid.is_empty()&&!is_oid(&q.source_oid,ctx.oid_len)||!q.stash_oid.is_empty()&&!is_oid(&q.stash_oid,ctx.oid_len){return Err(invalid());}
        let mut folded=BTreeSet::new();
        for key in &q.selected_keys{let k=validate_key(key)?;if !folded.insert(k){return Err(invalid());}}
        let target_folded=if q.target_key.is_empty(){None}else{Some(validate_key(&q.target_key)?)};
        let (config,local,config_hash)=Box::pin(self.ordinary_config(ctx,&cancel)).await?;
        let locks=lock_markers(ctx)?;
        let cap=Box::pin(self.capture_staged(ctx,&q.tree_id,cancel.clone())).await?;
        if cap.identity!=identity{return Err(failure(ErrorCode::StaleContext,"打开身份与私有索引不符"));}
        let reader=Reader::open(Path::new(&ctx.repo.root),Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir))?;
        reader.require_bound_identity(identity)?;
        let mut report=OrdinaryFilePlan{tree_id:q.tree_id.clone(),kind:q.kind,head_oid:ctx.repo.head_oid.clone(),index_snapshot:cap.list.snapshot_id.clone(),
            execution_allowed:false,semantic_status_known:false,backup_required:true,fixed_lock_markers_absent:locks.iter().all(|v|!*v),
            index_verified:true,local_config_verified:true,..Default::default()};
        report.hazards.push("仅预检；普通仓库没有 durable backup 与原生写入授权，禁止执行。".into());
        report.hazards.push("仅直接观察固定锁和文件身份；非事务锁，不能保证外部进程不再修改。".into());
        if !report.fixed_lock_markers_absent{report.hazards.push("检测到固定操作/锁标记；不清理、不中止，也不执行。".into());}
        let mut stash_observed=Vec::new();let mut stash_keys=HashSet::new();
        if kind==K::StashApply{
            let observed=Box::pin(self.ordinary_stash_list(ctx,&q.tree_id,&cancel)).await?;
            let stash=observed.choices.iter().find(|s|s.oid==q.stash_oid).ok_or_else(||failure(ErrorCode::StaleContext,"选择的贮藏不在已核对本地记录中"))?;
            report.stash_oid=stash.oid.clone();report.stash_parents=stash.parents.clone();stash_observed=observed.encode_to_vec();
            let base=&stash.parents[0];
            let raw=self.query(cap.scratch.path(),&["diff-tree","-r","--no-commit-id","--raw","-z","--no-abbrev","--no-renames","--no-ext-diff","--no-textconv","--no-color",base,&q.stash_oid,"--"],&cancel).await?;
            let (files,_)=parse_raw(&raw,ctx.oid_len)?;
            report.stash_paths_complete=files.len()<=200&&stash.parents.len()==2;
            for f in files{
                stash_keys.insert(f.path_key.clone());if report.stash_paths.len()<200{report.stash_paths.push(OrdinaryFileKey{path_key:f.path_key,display_path:f.display_path,..Default::default()});}
            }
            if stash.parents.len()==3{report.hazards.push("贮藏包含额外未跟踪文件父提交；此处只展示首父提交与贮藏提交的固定树差异，不声称完整应用范围。".into());}
            if q.selected_keys.iter().any(|key|!stash_keys.contains(key)){return Err(invalid());}
            report.hazards.push("保留实际贮藏引用；不会应用、丢弃或自动解决冲突。".into());
        }
        let mut metadata=Vec::new();let mut raw_seals=Vec::new();
        for key in &q.selected_keys{
            if *cancel.borrow(){return Err(canceled());}
            let (occupied,member)=Box::pin(self.ordinary_exact_index(ctx,&cap,key,&cancel)).await?;
            let meta=reader.observe_entry_metadata(key,&cancel)?;
            let staged=cap.list.files.iter().any(|f|f.path_key==*key);
            let mut row=OrdinaryFileObservation{path_key:key.clone(),display_path:key_label(key),index_occupied:occupied,regular_index_member:member.is_some(),
                entry_kind:entry_kind(&meta) as i32,observed_size:meta.size,staged_delta:staged,selected_in_scope:true,..Default::default()};
            if let Some(member)=&member{row.index_oid=String::from_utf8(member.oid.clone()).map_err(|_|failed())?;row.index_mode=member.mode;}
            if occupied&&member.is_none(){row.note="索引含非普通、冲突、特殊旗标或路径重叠记录，禁止把它当作未跟踪。".into();row.selected_in_scope=false;}
            let raw=if q.explicit_raw_consent&&member.is_some()&&meta.kind==EntryKind::Regular{
                let (evidence,seal)=Box::pin(self.ordinary_raw_observation(ctx,&cap,key,&cancel)).await?;
                row.raw_evidence=evidence as i32;seal
            }else{
                row.raw_evidence=if q.explicit_raw_consent{R::Unavailable as i32}else{R::NotRequested as i32};None
            };
            if reader.observe_entry_metadata(key,&cancel)?!=meta{return Err(failure(ErrorCode::StaleContext,"选择的实际路径变化，请刷新"));}
            if kind==K::Restore{
                if member.is_none(){row.selected_in_scope=false;}
                else if q.source_oid.is_empty(){row.source_checked=true;row.source_present=true;row.source_blob_oid=row.index_oid.clone();}
                else{
                    row.source_checked=true;
                    if let Some(blob)=Box::pin(self.ordinary_source_blob(ctx,&cap,&q.source_oid,key,&cancel)).await?{row.source_present=true;row.source_blob_oid=blob;}
                    else{row.possible_deletion=meta.kind!=EntryKind::Missing;report.hazards.push("固定来源提交缺少所选路径；恢复可能删除当前文件，必须另行备份和确认。".into());}
                }
            }
            if kind==K::Move&&(!row.regular_index_member||meta.kind!=EntryKind::Regular){row.selected_in_scope=false;}
            if kind==K::Untrack{
                if !row.regular_index_member{row.selected_in_scope=false;}
                if staged&&row.raw_evidence!=R::Equal as i32{report.hazards.push("所选索引存在独立暂存差异且原始工作区一致性未证实；不使用强制移除。".into());}
            }
            if kind==K::Clean{
                row.selected_in_scope=!occupied&&meta.kind==EntryKind::Regular;
                row.note="仅用户明确选择的路径及私有索引无匹配观察；未知有效忽略规则，不是 git clean 完整清单。".into();
            }
            if kind==K::StashCreate&&!occupied&&!q.include_untracked{row.selected_in_scope=false;row.note="未跟踪路径未选入本轮贮藏预检。".into();}
            if meta.kind==EntryKind::Unsafe{row.selected_in_scope=false;report.hazards.push("路径存在别名、链接、特殊对象或祖先阻塞；禁止使用。".into());}
            metadata.push(meta);raw_seals.push(raw);report.rows.push(row);
        }
        if let Some(folded_target)=target_folded{
            report.target_overlap=folded.iter().any(|key|overlap(key,&folded_target));
            let (occupied,member)=Box::pin(self.ordinary_exact_index(ctx,&cap,&q.target_key,&cancel)).await?;
            let meta=reader.observe_entry_metadata(&q.target_key,&cancel)?;
            if occupied||meta.kind!=EntryKind::Missing||report.target_overlap{
                report.hazards.push("实际目标有索引记录、工作区对象、路径重叠或别名风险；不允许覆盖。".into());
            }
            report.target=Some(OrdinaryFileObservation{path_key:q.target_key.clone(),display_path:key_label(&q.target_key),index_occupied:occupied,
                regular_index_member:member.is_some(),index_oid:member.as_ref().map(|v|String::from_utf8_lossy(&v.oid).into_owned()).unwrap_or_default(),
                index_mode:member.map(|v|v.mode).unwrap_or_default(),entry_kind:entry_kind(&meta) as i32,observed_size:meta.size,
                raw_evidence:R::NotRequested as i32,selected_in_scope:!occupied&&meta.kind==EntryKind::Missing&&!report.target_overlap,..Default::default()});
            metadata.push(meta);
        }
        if kind==K::StashCreate{report.hazards.push(if q.keep_index{"已选择保留索引；只显示所选真实暂存证据，未新建贮藏。".into()}else{"未选择保留索引；不写入或清理。".into()});}
        if kind==K::Clean{report.hazards.push("不枚举未选择目录，不运行 clean，不推断本机/全局忽略规则。".into());}
        if q.explicit_raw_consent{report.hazards.push("原始字节比较仅适用于满足独立本地配置与属性证明的所选普通跟踪文件；非 Git 语义状态，未返回内容。".into());}
        // Reobserve all exact metadata after the complete plan, not only
        // individual lookups; opaque seals are never a write authorization.
        for (key,old) in q.selected_keys.iter().chain(if q.target_key.is_empty(){None}else{Some(&q.target_key)}).zip(&metadata){
            if reader.observe_entry_metadata(key,&cancel)?!=*old{return Err(failure(ErrorCode::StaleContext,"工作区预检期间目标变化"));}
        }
        if !stash_observed.is_empty()&&stash_observed!=Box::pin(self.ordinary_stash_list(ctx,&q.tree_id,&cancel)).await?.encode_to_vec(){return Err(failure(ErrorCode::StaleContext,"所选贮藏记录发生变化"));}
        config.recheck(&cancel).await?;local.recheck(&cancel)?;
        self.verify_staged_capture(ctx,&cap,&cancel).await?;Self::verify_private_index_state(&cap,&cancel).await?;
        if self.ordinary_identity(ctx,&q.tree_id)?!=identity||lock_markers(ctx)?!=locks||*cancel.borrow(){return Err(failure(ErrorCode::StaleContext,"预检期间工作树、锁或选择变化"));}
        report.plan_id=format!("{:x}",Sha256::digest(cap.scratch.path().as_os_str().to_string_lossy().as_bytes()));
        Ok(PlanSeal{query:q.clone(),report,config:config_hash,metadata,raw:raw_seals,locks,stash_observed,identity})
    }
    pub async fn ordinary_file_plan(&self,ctx:&mut Context,q:&OrdinaryFilePlanQuery,cancel:Cancel)->Result<OrdinaryFilePlan>{
        let seal=Box::pin(self.make_ordinary_plan(ctx,q,cancel)).await?;let result=seal.report.clone();ctx.ordinary_preflight=Some(Arc::new(seal));Ok(result)
    }
    pub async fn ordinary_move_conflict_read(&self,ctx:&mut Context,q:&crate::pb::OrdinaryMoveConflictReadQuery,cancel:Cancel)->Result<crate::pb::OrdinaryMoveConflictReadResult>{
        use crate::pb::{OrdinaryMoveConflictReadResult,OrdinaryMoveConflictState};
        let input=q.input.as_ref().ok_or_else(invalid)?;
        if !q.explicitly_compare_target||input.kind!=K::Move as i32||input.explicit_raw_consent||input.selected_keys.len()!=1||input.target_key.is_empty(){return Err(invalid());}
        let old=ctx.ordinary_preflight.as_ref().filter(|s|s.query==*input&&s.report.plan_id==q.plan_id).ok_or_else(||failure(ErrorCode::StaleContext,"原移动目标选择或预检已失效"))?.clone();
        let previous_target=old.report.target.clone().ok_or_else(invalid)?;
        let mut result=OrdinaryMoveConflictReadResult{query:Some(q.clone()),state:OrdinaryMoveConflictState::OrdinaryMoveConflictCurrentUnavailable as i32,
            source_display:old.report.rows.first().ok_or_else(invalid)?.display_path.clone(),previous_target:Some(previous_target),previous_target_overlap:old.report.target_overlap,original_retired:true,execution_allowed:false,..Default::default()};
        match Box::pin(self.make_ordinary_plan(ctx,input,cancel.clone())).await{
            Ok(fresh)=>{
                let target=fresh.report.target.clone().ok_or_else(failed)?;
                result.target_changed=fresh.metadata.last()!=old.metadata.last()||fresh.report.target!=old.report.target||fresh.report.target_overlap!=old.report.target_overlap;
                result.other_scope_changed=fresh.report.rows!=old.report.rows||fresh.report.index_snapshot!=old.report.index_snapshot||fresh.report.head_oid!=old.report.head_oid||
                    fresh.metadata.first()!=old.metadata.first()||fresh.config!=old.config||fresh.raw!=old.raw||fresh.locks!=old.locks||fresh.identity!=old.identity;
                result.current_target=Some(target);result.current_target_overlap=fresh.report.target_overlap;
                result.state=if result.target_changed||result.other_scope_changed{OrdinaryMoveConflictState::OrdinaryMoveConflictChanged}else{OrdinaryMoveConflictState::OrdinaryMoveConflictUnchanged} as i32;
            },
            Err(e) if e.code==ErrorCode::Canceled as i32=>return Err(e),
            // Failure to reobserve is never a current target claim.
            Err(_)=>{},
        }
        if *cancel.borrow(){return Err(canceled());}
        ctx.ordinary_preflight=None;Ok(result)
    }
    pub async fn ordinary_file_recheck(&self,ctx:&Context,q:&OrdinaryFileRecheckQuery,cancel:Cancel)->Result<OrdinaryFilePlan>{
        let old=ctx.ordinary_preflight.as_deref().ok_or_else(||failure(ErrorCode::StaleContext,"没有当前普通文件预检"))?;
        let input=q.input.as_ref().ok_or_else(invalid)?;
        if q.plan_id!=old.report.plan_id||input!=&old.query{return Err(failure(ErrorCode::StaleContext,"预检选择已改变，重新提交当前输入"));}
        let mut fresh=Box::pin(self.make_ordinary_plan(ctx,input,cancel)).await?;
        fresh.report.plan_id=old.report.plan_id.clone();
        if fresh.report!=old.report||fresh.config!=old.config||fresh.metadata!=old.metadata||fresh.raw!=old.raw||fresh.locks!=old.locks||
            fresh.stash_observed!=old.stash_observed||fresh.identity!=old.identity{return Err(failure(ErrorCode::StaleContext,"实际文件、索引、配置、锁或贮藏变化，旧预检失效"));}
        Ok(fresh.report)
    }
}

mod flow10;
