//! Ordinary Open -> explicit create-only local branch. This intentionally does
//! not enroll an app-owned workspace, switch HEAD, update index or publish.
use super::*;
use crate::pb::{OrdinaryBranchPrepare,OrdinaryBranchPlan,OrdinaryBranchConfirm,OrdinaryBranchResult,OrdinaryRenameBackupQuery,OrdinaryRenameBackupResult,OrdinaryRenamePrepare,OrdinaryRenamePlan,OrdinaryRenameConfirm,OrdinaryRenameResult,OrdinaryDeleteBackupQuery,OrdinaryDeleteBackupResult,OrdinaryDeletePrepare,OrdinaryDeletePlan,OrdinaryDeleteConfirm,OrdinaryDeleteResult,OrdinaryDetachedBackupQuery,OrdinaryDetachedBackupResult,OrdinaryDetachedPrepare,OrdinaryDetachedPlan,OrdinaryDetachedConfirm,OrdinaryDetachedResult,OrdinarySameTipSwitchBackupQuery,OrdinarySameTipSwitchBackupResult,OrdinarySameTipSwitchPrepare,OrdinarySameTipSwitchPlan,OrdinarySameTipSwitchConfirm,OrdinarySameTipSwitchResult};
#[cfg(target_os="linux")]
mod linux;
#[cfg(target_os="linux")]
pub(super) use linux::Plan;
#[cfg(target_os="linux")]
pub(super) use linux::rename::RenamePlan;
#[cfg(target_os="linux")]
pub(super) use linux::delete::DeletePlan;
#[cfg(target_os="linux")]
pub(super) use linux::detached::DetachedPlan;
#[cfg(target_os="linux")]
pub(super) use linux::same_tip_switch::SameTipSwitchPlan;
#[cfg(not(target_os="linux"))]
pub(super) struct SameTipSwitchPlan;
#[cfg(not(target_os="linux"))]
pub(super) struct DetachedPlan;
#[cfg(not(target_os="linux"))]
pub(super) struct DeletePlan;
#[cfg(not(target_os="linux"))]
pub(super) struct RenamePlan;
#[cfg(not(target_os="linux"))]
pub(super) struct Plan;
impl Context{pub fn discard_ordinary_branch(&mut self){self.ordinary_branch=None;}}
impl Context{pub fn discard_ordinary_lightweight_tag(&mut self){self.ordinary_lightweight_tag=None;}}
impl Git{
    pub async fn ordinary_lightweight_tag_prepare(&self,ctx:&mut Context,q:OrdinaryBranchPrepare,generation:u64,c:Cancel)->Result<OrdinaryBranchPlan>{
        ctx.discard_ordinary_lightweight_tag();
        #[cfg(target_os="linux")]{let p=Box::pin(linux::prepare_tag(self,ctx,q,generation,c)).await?;let report=p.report.clone();ctx.ordinary_lightweight_tag=Some(Arc::new(p));Ok(report)}
        #[cfg(not(target_os="linux"))]{let _=(q,generation,c);Err(unsupported())}
    }
    pub async fn ordinary_lightweight_tag_confirm(&self,ctx:&mut Context,q:OrdinaryBranchConfirm,generation:u64,c:Cancel)->Result<OrdinaryBranchResult>{
        let p=ctx.ordinary_lightweight_tag.take().ok_or_else(||failure(ErrorCode::StaleContext,"未找到一次性轻量标签计划；不要重复执行"))?;
        #[cfg(target_os="linux")]{Box::pin(linux::confirm_tag(self,ctx,&p,q,generation,c)).await}
        #[cfg(not(target_os="linux"))]{let _=(p,q,generation,c);Err(unsupported())}
    }
}

impl Git{
    pub async fn ordinary_branch_prepare(&self,ctx:&mut Context,q:OrdinaryBranchPrepare,generation:u64,c:Cancel)->Result<OrdinaryBranchPlan>{
        ctx.discard_ordinary_branch();
        #[cfg(target_os="linux")]{let p=Box::pin(linux::prepare(self,ctx,q,generation,c)).await?;let report=p.report.clone();ctx.ordinary_branch=Some(Arc::new(p));return Ok(report);}
        #[cfg(not(target_os="linux"))]{let _=(q,generation,c);Err(unsupported())}
    }
    pub async fn ordinary_branch_confirm(&self,ctx:&mut Context,q:OrdinaryBranchConfirm,generation:u64,c:Cancel)->Result<OrdinaryBranchResult>{
        let p=ctx.ordinary_branch.take().ok_or_else(||failure(ErrorCode::StaleContext,"未找到一次性分支计划；不要重复执行"))?;
        #[cfg(target_os="linux")]{Box::pin(linux::confirm(self,ctx,&p,q,generation,c)).await}
        #[cfg(not(target_os="linux"))]{let _=(p,q,generation,c);Err(unsupported())}
    }
}

impl Context{pub fn discard_ordinary_rename(&mut self){self.ordinary_rename=None;}}
impl Git{
    pub async fn ordinary_rename_backup(&self,ctx:&Context,q:OrdinaryRenameBackupQuery,c:Cancel)->Result<OrdinaryRenameBackupResult>{#[cfg(target_os="linux")]{Box::pin(linux::rename::backup(self,ctx,q,c)).await}#[cfg(not(target_os="linux"))]{let _=(ctx,q,c);Err(unsupported())}}
    pub async fn ordinary_rename_prepare(&self,ctx:&mut Context,q:OrdinaryRenamePrepare,generation:u64,c:Cancel)->Result<OrdinaryRenamePlan>{ctx.discard_ordinary_rename();#[cfg(target_os="linux")]{let p=Box::pin(linux::rename::prepare(self,ctx,q,generation,c)).await?;let report=p.report.clone();ctx.ordinary_rename=Some(Arc::new(p));Ok(report)}#[cfg(not(target_os="linux"))]{let _=(q,generation,c);Err(unsupported())}}
    pub async fn ordinary_rename_confirm(&self,ctx:&mut Context,q:OrdinaryRenameConfirm,generation:u64,c:Cancel)->Result<OrdinaryRenameResult>{let p=ctx.ordinary_rename.take().ok_or_else(||failure(ErrorCode::StaleContext,"未找到一次性重命名计划；不要重复执行"))?;#[cfg(target_os="linux")]{Box::pin(linux::rename::confirm(self,ctx,&p,q,generation,c)).await}#[cfg(not(target_os="linux"))]{let _=(p,q,generation,c);Err(unsupported())}}
}

impl Context{pub fn discard_ordinary_delete(&mut self){self.ordinary_delete=None;}}
impl Git{
    pub async fn ordinary_delete_backup(&self,ctx:&Context,q:OrdinaryDeleteBackupQuery,c:Cancel)->Result<OrdinaryDeleteBackupResult>{#[cfg(target_os="linux")]{Box::pin(linux::delete::backup(self,ctx,q,c)).await}#[cfg(not(target_os="linux"))]{let _=(ctx,q,c);Err(unsupported())}}
    pub async fn ordinary_delete_prepare(&self,ctx:&mut Context,q:OrdinaryDeletePrepare,generation:u64,c:Cancel)->Result<OrdinaryDeletePlan>{ctx.discard_ordinary_delete();#[cfg(target_os="linux")]{let p=Box::pin(linux::delete::prepare(self,ctx,q,generation,c)).await?;let report=p.report.clone();ctx.ordinary_delete=Some(Arc::new(p));Ok(report)}#[cfg(not(target_os="linux"))]{let _=(q,generation,c);Err(unsupported())}}
    pub async fn ordinary_delete_confirm(&self,ctx:&mut Context,q:OrdinaryDeleteConfirm,generation:u64,c:Cancel)->Result<OrdinaryDeleteResult>{let p=ctx.ordinary_delete.take().ok_or_else(||failure(ErrorCode::StaleContext,"未找到一次性删除计划；不要重复执行"))?;#[cfg(target_os="linux")]{Box::pin(linux::delete::confirm(self,ctx,&p,q,generation,c)).await}#[cfg(not(target_os="linux"))]{let _=(p,q,generation,c);Err(unsupported())}}
}

impl Context{pub fn discard_ordinary_detached(&mut self){self.ordinary_detached=None;}}
impl Git{
    pub async fn ordinary_detached_backup(&self,ctx:&Context,q:OrdinaryDetachedBackupQuery,c:Cancel)->Result<OrdinaryDetachedBackupResult>{#[cfg(target_os="linux")]{Box::pin(linux::detached::backup(self,ctx,q,c)).await}#[cfg(not(target_os="linux"))]{let _=(ctx,q,c);Err(unsupported())}}
    pub async fn ordinary_detached_prepare(&self,ctx:&mut Context,q:OrdinaryDetachedPrepare,generation:u64,c:Cancel)->Result<OrdinaryDetachedPlan>{ctx.discard_ordinary_detached();#[cfg(target_os="linux")]{let p=Box::pin(linux::detached::prepare(self,ctx,q,generation,c)).await?;let report=p.report.clone();ctx.ordinary_detached=Some(Arc::new(p));Ok(report)}#[cfg(not(target_os="linux"))]{let _=(q,generation,c);Err(unsupported())}}
    pub async fn ordinary_detached_confirm(&self,ctx:&mut Context,q:OrdinaryDetachedConfirm,generation:u64,c:Cancel)->Result<OrdinaryDetachedResult>{let p=ctx.ordinary_detached.take().ok_or_else(||failure(ErrorCode::StaleContext,"未找到一次性分离保留计划；不要重复执行"))?;#[cfg(target_os="linux")]{Box::pin(linux::detached::confirm(self,ctx,&p,q,generation,c)).await}#[cfg(not(target_os="linux"))]{let _=(p,q,generation,c);Err(unsupported())}}
}

impl Context{pub fn discard_ordinary_same_tip_switch(&mut self){self.ordinary_same_tip_switch=None;}}
impl Git{
    pub async fn ordinary_same_tip_switch_backup(&self,ctx:&Context,q:OrdinarySameTipSwitchBackupQuery,c:Cancel)->Result<OrdinarySameTipSwitchBackupResult>{#[cfg(target_os="linux")]{Box::pin(linux::same_tip_switch::backup(self,ctx,q,c)).await}#[cfg(not(target_os="linux"))]{let _=(ctx,q,c);Err(unsupported())}}
    pub async fn ordinary_same_tip_switch_prepare(&self,ctx:&mut Context,q:OrdinarySameTipSwitchPrepare,generation:u64,c:Cancel)->Result<OrdinarySameTipSwitchPlan>{ctx.discard_ordinary_same_tip_switch();#[cfg(target_os="linux")]{let p=Box::pin(linux::same_tip_switch::prepare(self,ctx,q,generation,c)).await?;let report=p.report.clone();ctx.ordinary_same_tip_switch=Some(Arc::new(p));Ok(report)}#[cfg(not(target_os="linux"))]{let _=(q,generation,c);Err(unsupported())}}
    pub async fn ordinary_same_tip_switch_confirm(&self,ctx:&mut Context,q:OrdinarySameTipSwitchConfirm,generation:u64,c:Cancel)->Result<OrdinarySameTipSwitchResult>{let p=ctx.ordinary_same_tip_switch.take().ok_or_else(||failure(ErrorCode::StaleContext,"未找到一次性同尖端切换计划；不要重复执行"))?;#[cfg(target_os="linux")]{Box::pin(linux::same_tip_switch::confirm(self,ctx,&p,q,generation,c)).await}#[cfg(not(target_os="linux"))]{let _=(p,q,generation,c);Err(unsupported())}}
}

#[cfg(target_os="linux")]
pub(super) use linux::ignore_create::IgnoreCreatePlan;
#[cfg(not(target_os="linux"))]
pub(super) struct IgnoreCreatePlan;
impl Context{pub fn discard_ordinary_ignore_create(&mut self){self.ordinary_ignore_create=None;}}
impl Git{
    pub async fn ordinary_ignore_create_prepare(&self,ctx:&mut Context,q:crate::pb::OrdinaryIgnoreCreatePrepare,generation:u64,audited:bool,c:Cancel)->Result<crate::pb::OrdinaryIgnoreCreatePlan>{
        ctx.discard_ordinary_ignore_create();
        #[cfg(target_os="linux")]{let p=Box::pin(linux::ignore_create::prepare(self,ctx,q,generation,audited,c)).await?;let report=p.report.clone();ctx.ordinary_ignore_create=Some(Arc::new(p));Ok(report)}
        #[cfg(not(target_os="linux"))]{let _=(q,generation,audited,c);Err(unsupported())}
    }
    pub async fn ordinary_ignore_create_confirm(&self,ctx:&mut Context,q:crate::pb::OrdinaryIgnoreCreateConfirm,generation:u64,audited:bool,c:Cancel)->Result<crate::pb::OrdinaryIgnoreCreateResult>{
        let p=ctx.ordinary_ignore_create.take().ok_or_else(||failure(ErrorCode::StaleContext,"未找到一次性忽略规则计划；不要重复执行"))?;
        #[cfg(target_os="linux")]{Box::pin(linux::ignore_create::confirm(self,ctx,&p,q,generation,audited,c)).await}
        #[cfg(not(target_os="linux"))]{let _=(p,q,generation,audited,c);Err(unsupported())}
    }
}


#[cfg(target_os="linux")] pub(super) use linux::notes::NotePlan;
#[cfg(not(target_os="linux"))] pub(super) struct NotePlan;
impl Context{pub fn discard_ordinary_note(&mut self){self.ordinary_note=None;}}
impl Git{
    pub async fn ordinary_note_prepare(&self,ctx:&mut Context,q:crate::pb::OrdinaryNotePrepare,generation:u64,c:Cancel)->Result<crate::pb::OrdinaryNotePlan>{
        ctx.discard_ordinary_note();
        #[cfg(target_os="linux")]{let p=Box::pin(linux::notes::prepare(self,ctx,q,generation,c)).await?;let report=p.report.clone();ctx.ordinary_note=Some(Arc::new(p));Ok(report)}
        #[cfg(not(target_os="linux"))]{let _=(q,generation,c);Err(unsupported())}
    }
    pub async fn ordinary_note_confirm(&self,ctx:&mut Context,q:crate::pb::OrdinaryNoteConfirm,generation:u64,c:Cancel)->Result<crate::pb::OrdinaryNoteResult>{
        let p=ctx.ordinary_note.take().ok_or_else(||failure(ErrorCode::StaleContext,"未找到一次性注释计划；不要重复执行"))?;
        #[cfg(target_os="linux")]{Box::pin(linux::notes::confirm(self,ctx,&p,q,generation,c)).await}
        #[cfg(not(target_os="linux"))]{let _=(p,q,generation,c);Err(unsupported())}
    }
}


#[cfg(target_os="linux")] pub(super) use linux::annotated_tag::AnnotatedTagPlan;
#[cfg(not(target_os="linux"))] pub(super) struct AnnotatedTagPlan;
impl Context{pub fn discard_ordinary_annotated_tag(&mut self){self.ordinary_annotated_tag=None;}}
impl Git{
    pub async fn ordinary_annotated_tag_prepare(&self,ctx:&mut Context,q:crate::pb::OrdinaryAnnotatedTagPrepare,generation:u64,c:Cancel)->Result<crate::pb::OrdinaryAnnotatedTagPlan>{
        ctx.discard_ordinary_annotated_tag();
        #[cfg(target_os="linux")]{let p=Box::pin(linux::annotated_tag::prepare(self,ctx,q,generation,c)).await?;let report=p.report.clone();ctx.ordinary_annotated_tag=Some(Arc::new(p));Ok(report)}
        #[cfg(not(target_os="linux"))]{let _=(q,generation,c);Err(unsupported())}
    }
    pub async fn ordinary_annotated_tag_confirm(&self,ctx:&mut Context,q:crate::pb::OrdinaryAnnotatedTagConfirm,generation:u64,c:Cancel)->Result<crate::pb::OrdinaryAnnotatedTagResult>{
        let p=ctx.ordinary_annotated_tag.take().ok_or_else(||failure(ErrorCode::StaleContext,"未找到一次性附注标签计划；不要重复执行"))?;
        #[cfg(target_os="linux")]{Box::pin(linux::annotated_tag::confirm(self,ctx,&p,q,generation,c)).await}
        #[cfg(not(target_os="linux"))]{let _=(p,q,generation,c);Err(unsupported())}
    }
}


#[cfg(target_os="linux")] pub(super) use linux::historical::HistoricalPlan;
#[cfg(not(target_os="linux"))] pub(super) struct HistoricalPlan;
impl Context{pub fn discard_ordinary_historical_branch(&mut self){self.ordinary_historical_branch=None;}}
impl Git{
    pub async fn ordinary_historical_branch_prepare(&self,ctx:&mut Context,q:crate::pb::OrdinaryHistoricalBranchPrepare,generation:u64,c:Cancel)->Result<crate::pb::OrdinaryHistoricalBranchPlan>{
        ctx.discard_ordinary_historical_branch();
        #[cfg(target_os="linux")]{let p=Box::pin(linux::historical::prepare(self,ctx,q,generation,c)).await?;let report=p.report.clone();ctx.ordinary_historical_branch=Some(Arc::new(p));Ok(report)}
        #[cfg(not(target_os="linux"))]{let _=(q,generation,c);Err(unsupported())}
    }
    pub async fn ordinary_historical_branch_confirm(&self,ctx:&mut Context,q:crate::pb::OrdinaryHistoricalBranchConfirm,generation:u64,c:Cancel)->Result<crate::pb::OrdinaryHistoricalBranchResult>{
        let p=ctx.ordinary_historical_branch.take().ok_or_else(||failure(ErrorCode::StaleContext,"未找到一次性历史恢复分支计划；不要重复执行"))?;
        #[cfg(target_os="linux")]{Box::pin(linux::historical::confirm(self,ctx,&p,q,generation,c)).await}
        #[cfg(not(target_os="linux"))]{let _=(p,q,generation,c);Err(unsupported())}
    }
}


// Only a copied, build-pinned executable for independently scoped private
// object previews. No ref writer or source authorization is returned.
#[cfg(target_os="linux")]
pub(super) fn private_preview_git(g:&Git,ctx:&Context)->Result<(tempfile::TempDir,Git)>{linux::private_git(g,ctx)}
#[cfg(target_os="linux")]
pub(super) fn attest_private_preview_git(g:&Git)->Result<()>{linux::attest(g)}


#[cfg(target_os="linux")] pub(super) use linux::tag_detach::TagDetachPlan;
#[cfg(not(target_os="linux"))] pub(super) struct TagDetachPlan;
impl Context{pub fn discard_ordinary_tag_detach(&mut self){self.ordinary_tag_detach=None;}}
impl Git{
    pub async fn ordinary_tag_detach_prepare(&self,ctx:&mut Context,q:crate::pb::OrdinaryTagDetachPrepare,generation:u64,c:Cancel)->Result<crate::pb::OrdinaryTagDetachPlan>{
        ctx.discard_ordinary_tag_detach();
        #[cfg(target_os="linux")]{let p=Box::pin(linux::tag_detach::prepare(self,ctx,q,generation,c)).await?;let report=p.report.clone();ctx.ordinary_tag_detach=Some(Arc::new(p));Ok(report)}
        #[cfg(not(target_os="linux"))]{let _=(q,generation,c);Err(unsupported())}
    }
    pub async fn ordinary_tag_detach_confirm(&self,ctx:&mut Context,q:crate::pb::OrdinaryTagDetachConfirm,generation:u64,c:Cancel)->Result<crate::pb::OrdinaryTagDetachResult>{
        let p=ctx.ordinary_tag_detach.take().ok_or_else(||failure(ErrorCode::StaleContext,"未找到一次性标签检出计划；不要重复执行"))?;
        #[cfg(target_os="linux")]{Box::pin(linux::tag_detach::confirm(self,ctx,&p,q,generation,c)).await}
        #[cfg(not(target_os="linux"))]{let _=(p,q,generation,c);Err(unsupported())}
    }
}
