//! Non-executable garbage-collection precheck and legacy capability probe.
//! Never call gc, prune, pack-redundant, maintenance scheduler or source
//! write operations. A successful observation is not write authorization.
use super::*;
use super::maintenance::snapshot;
use super::maintenance_integrity::capture_roots;
use crate::pb::{LocalConfigQuery,MaintenanceSpaceQuery,MaintenancePrunePackedQuery,MaintenanceIntegrityQuery,MaintenanceGcPlan,MaintenanceRedundant,MaintenanceIntegrityKind as K};
use std::collections::BTreeSet;

fn policy_value(raw:&[u8])->String{
    let Ok(text)=std::str::from_utf8(raw)else{return "未知（需复核）".into()};
    let lower=text.to_ascii_lowercase();
    if matches!(lower.as_str(),"now"|"never"){return lower;}
    let cols=lower.split(|c|c=='.'||c==' ').collect::<Vec<_>>();
    if cols.len()==3&&cols[0].len()<=4&&!cols[0].is_empty()&&cols[0].bytes().all(|b|b.is_ascii_digit())&&
        matches!(cols[1],"second"|"seconds"|"minute"|"minutes"|"hour"|"hours"|"day"|"days"|"week"|"weeks"|"month"|"months"|"year"|"years")&&cols[2]=="ago"{
        return cols.join(".");
    }
    "未知（需复核）".into()
}
fn policy_summary(raw:&[u8],out:&mut MaintenanceGcPlan)->Result<()>{
    let mut values=[Vec::new(),Vec::new(),Vec::new()];
    for (key,value) in super::config_overview::records(raw)?{
        match key{
            b"gc.pruneexpire"=>values[0].push(policy_value(value)),
            b"gc.reflogexpire"=>values[1].push(policy_value(value)),
            b"gc.reflogexpireunreachable"=>values[2].push(policy_value(value)),
            key if key.starts_with(b"include.")||key.starts_with(b"includeif.")||
                key.starts_with(b"gc.")&&(key.ends_with(b".reflogexpire")||key.ends_with(b".reflogexpireunreachable"))=>out.indirect_policy=true,
            _=>{}
        }
    }
    let summary=|v:&Vec<String>|match v.len(){0=>"未直接配置".into(),1=>v[0].clone(),_=>"多值（需复核）".into()};
    out.prune_policy=summary(&values[0]);out.reflog_policy=summary(&values[1]);out.unreachable_reflog_policy=summary(&values[2]);
    Ok(())
}
impl Git{
    pub async fn maintenance_gc_plan(&self,ctx:&Context,q:&MaintenanceSpaceQuery,cancel:Cancel)->Result<MaintenanceGcPlan>{
        let mut plan=MaintenanceGcPlan{tree_id:q.tree_id.clone(),..Default::default()};
        // Capture lock/ref scope before spending time on deeper diagnostics.
        let roots=match capture_roots(ctx,&q.tree_id,false,&cancel){
            Ok(v)=>v,
            Err(e) if e.code==ErrorCode::Busy as i32=>{
                plan.busy=true;plan.blocker="存在活动锁或维护记录，暂停回收复核".into();return Ok(plan)
            },
            Err(e)=>return Err(e)
        };
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let cfg_req=LocalConfigQuery{tree_id:q.tree_id.clone()};
        let config=self.direct_config_records(ctx,&cfg_req,&cancel).await?;
        policy_summary(&config,&mut plan)?;
        let index=if !ctx.repo.bare{crate::staged_index::capture(Path::new(&ctx.repo.git_dir),None,&cancel)?}else{None};
        let space=Box::pin(self.maintenance_space(ctx,q,cancel.clone())).await?;
        plan.space_known=true;plan.loose_count=space.loose_count;plan.pack_count=space.pack_count;
        let integrity=Box::pin(self.maintenance_integrity(ctx,&MaintenanceIntegrityQuery{tree_id:q.tree_id.clone(),ignore_reflogs:false,reachability:true},cancel.clone())).await?;
        plan.integrity_complete=integrity.complete;
        let unreachable=integrity.rows.iter().filter(|row|matches!(row.kind,k if k==K::Dangling as i32||k==K::Unreachable as i32)&&!row.oid.is_empty()).map(|row|row.oid.as_str()).collect::<BTreeSet<_>>();
        plan.unreachable_count=unreachable.len() as u32;plan.requires_protection=!unreachable.is_empty();
        if !integrity.complete{
            plan.blocker="限定完整性检查未完成，暂停回收复核".into();
        }else{
            match Box::pin(self.maintenance_prune_packed(ctx,&MaintenancePrunePackedQuery{tree_id:q.tree_id.clone(),..Default::default()},cancel.clone())).await{
                Ok(v)=>{plan.duplicates_known=v.verified;plan.duplicate_count=v.candidate_count;}
                Err(e) if matches!(e.code,k if k==ErrorCode::Unsupported as i32||k==ErrorCode::ResourceLimit as i32||k==ErrorCode::GitFailed as i32)=>{
                    plan.blocker="重复副本未通过安全预演，暂停回收复核".into();
                }
                Err(e)=>return Err(e),
            }
        }
        if plan.requires_protection{plan.blocker="存在不可达或悬空对象，须先复核保护；未允许清理".into();}
        plan.check_complete=plan.integrity_complete&&plan.space_known&&plan.duplicates_known;
        if plan.blocker.is_empty(){plan.blocker="仅完成限定范围预检；过期策略、备份、并发保护和执行授权仍需独立复核".into();}
        // Independent observations cannot authorize a future write. Catch
        // source changes spanning the composed checks, including config.
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files||capture_roots(ctx,&q.tree_id,false,&cancel)?!=roots||
            self.direct_config_records(ctx,&cfg_req,&cancel).await?!=config||
            (!ctx.repo.bare&&crate::staged_index::capture(Path::new(&ctx.repo.git_dir),None,&cancel)?!=index){
            return Err(failure(ErrorCode::StaleContext,"源对象、引用、配置或暂存索引已变化，旧预检失效"));
        }
        Ok(plan)
    }
    pub async fn maintenance_redundant(&self,ctx:&Context,q:&MaintenanceSpaceQuery,cancel:Cancel)->Result<MaintenanceRedundant>{
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        let scratch=Self::private_git_cache(ctx,None)?;
        // Capability discovery only; never dispatch the legacy helper.
        let raw=self.query(scratch.path(),&["--list-cmds=builtins"],&cancel).await?;
        let text=std::str::from_utf8(&raw).map_err(|_|failed())?;
        let builtin_present=text.split_ascii_whitespace().any(|name|name=="pack-redundant");
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        Ok(MaintenanceRedundant{tree_id:q.tree_id.clone(),capability_checked:true,builtin_present,history_collected:false,git_version:self.version.clone()})
    }
}
