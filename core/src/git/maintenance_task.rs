//! GD-122 task simulation: real Git maintenance commit-graph task in an
//! independent object-store copy, or existing MIDX verification. Never
//! registers a schedule, writes source data, or publishes an executable task.
use super::*;
use super::maintenance::{snapshot,read_file,hex,verify_midx_source_observation};
use super::maintenance_integrity::capture_roots;
use super::maintenance_preview::write_roots;
use crate::pb::{MaintenanceTaskQuery,MaintenanceTaskKind as K,MaintenanceTaskSimulation,MaintenanceSpaceQuery,MaintenanceVerifierState as Verifier};
use cap_fs_ext::DirExt;
use cap_std::{ambient_authority,fs::Dir};

fn generated_layers(path:&Path,len:usize,cancel:&Cancel)->Result<u32>{
    let info=Dir::open_ambient_dir(path.join("objects/info"),ambient_authority()).map_err(|_|failed())?;
    let mut budget=8*1024*1024;
    let single=super::commit_note::optional(info.symlink_metadata("commit-graph"))?.is_some();
    let split=super::commit_note::optional(info.open_dir_nofollow("commit-graphs"))?;
    if single{
        if split.is_some(){return Err(unsupported());}
        let _=read_file(&info,"commit-graph",&mut budget)?;return Ok(1);
    }
    let Some(split)=split else{return Ok(0)};
    let raw=read_file(&split,"commit-graph-chain",&mut budget)?;
    let text=std::str::from_utf8(&raw).map_err(|_|failed())?;
    let mut seen=std::collections::BTreeSet::new();
    for oid in text.lines(){
        if *cancel.borrow(){return Err(canceled());}
        if !hex(oid,len)||seen.len()>=16||!seen.insert(oid){return Err(unsupported());}
        let _=read_file(&split,&format!("graph-{oid}.graph"),&mut budget)?;
    }
    Ok(seen.len() as u32)
}
impl Git{
    pub async fn maintenance_task(&self,ctx:&Context,q:&MaintenanceTaskQuery,cancel:Cancel)->Result<MaintenanceTaskSimulation>{
        let kind=K::try_from(q.kind).map_err(|_|invalid())?;
        if kind==K::Unspecified{return Err(invalid());}
        let mut result=MaintenanceTaskSimulation{tree_id:q.tree_id.clone(),kind:q.kind,..Default::default()};
        let physical=if kind==K::MidxVerify{let identity=ctx.opened_identity.ok_or_else(||failure(ErrorCode::StaleContext,"原选仓库身份已变化"))?;if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"原选仓库身份已变化"));}Some(identity)}else{None};
        let roots=match capture_roots(ctx,&q.tree_id,false,&cancel){
            Ok(v)=>v,Err(e) if e.code==ErrorCode::Busy as i32=>{result.busy=true;result.result="源仓库有活动锁或维护记录，未启动模拟".into();return Ok(result)},Err(e)=>return Err(e)
        };
        if kind==K::MidxVerify&&roots.head.as_deref().unwrap_or_default()!=ctx.repo.head_oid{
            return Err(failure(ErrorCode::StaleContext,"当前 HEAD 不再对应原仓库选择，请重新打开"));
        }
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let index=if !ctx.repo.bare{crate::staged_index::capture(Path::new(&ctx.repo.git_dir),None,&cancel)?}else{None};
        result.captured=true;let mut midx_digest=None;
        match kind{
            K::GraphSimulation=>{
                let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;
                let path=scratch.path();write_roots(path,&roots,&cancel)?;
                let args=vec!["maintenance".into(),"run".into(),"--task=commit-graph".into(),"--quiet".into(),"--no-detach".into()];
                let (code,_)=self.run_child(self.command(Some(path),&args),None,cancel.clone(),Duration::from_secs(20),true,Some(path),OUTPUT_LIMIT).await?;
                result.task_completed=code==Some(0);
                if result.task_completed{
                    result.generated_layers=generated_layers(path,ctx.oid_len,&cancel)?;
                    if result.generated_layers>0{
                        let args=vec!["commit-graph".into(),"verify".into(),"--no-progress".into(),"--object-dir=objects".into()];
                        let (code,_)=self.run_child(self.command(Some(path),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
                        result.readback_verified=code==Some(0);
                    }
                }
                result.result=if result.readback_verified{"独立副本提交图任务已生成并验证；没有更新源提交图".into()}
                    else{"独立副本任务未生成可验证提交图；不进入后续操作".into()};
            }
            K::MidxVerify=>{
                let (check,digest)=Box::pin(self.maintenance_midx_observed(ctx,&MaintenanceSpaceQuery{tree_id:q.tree_id.clone()},cancel.clone())).await?;midx_digest=Some(digest);
                result.task_completed=check.exists;result.readback_verified=check.verified;
                result.verification_state=check.verification_state;result.native_verify_attempted=check.native_verify_attempted;
                result.native_verify_exit_code_known=check.native_verify_exit_code_known;result.native_verify_exit_code=check.native_verify_exit_code;
                result.private_verifier_inputs_unchanged=check.private_verifier_inputs_unchanged;
                if !check.source_unchanged{return Err(failure(ErrorCode::StaleContext,"多包索引验证来源未核验"));}
                result.result=if !check.exists{"当前多包索引未建立；未生成或更新索引".into()}
                    else if check.verified{"现有多包索引已在独立副本校验；没有更新源索引".into()}
                    else if check.verification_state==Verifier::NativeRejected as i32{"多包索引实际原生验证未通过；没有更新源索引，不进入后续写入或清理".into()}
                    else{"多包索引验证结果未知；没有更新源索引，不进入后续写入或清理".into()};
            }
            K::Unspecified=>return Err(invalid()),
        }
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files||capture_roots(ctx,&q.tree_id,false,&cancel)?!=roots||
            (!ctx.repo.bare&&crate::staged_index::capture(Path::new(&ctx.repo.git_dir),None,&cancel)?!=index){
            return Err(failure(ErrorCode::StaleContext,"源对象、引用或暂存索引变化，模拟结果失效"));
        }
        if let Some(identity)=physical{
            if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"原选仓库身份已变化"));}
            verify_midx_source_observation(ctx,&q.tree_id,midx_digest.ok_or_else(failed)?,&cancel)?;
            if *cancel.borrow(){return Err(canceled());}
            if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"原选仓库身份或验证输入已变化"));}
            result.source_unchanged=true;
        }
        Ok(result)
    }
}
