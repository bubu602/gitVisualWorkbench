//! GD232 read-only evidence-based undo navigation. No source mutations or
//! generic log replay. Local remote-tracking refs are not transport proof.
use super::*;
use crate::pb::{UndoSourceKind as K,UndoPreflightQuery,UndoPreflight,UndoBackupQuery,UndoBackupInventory,CommitReplayQuery};

impl Git{
    fn undo_inventory(&self,ctx:&Context,tree:&str)->Result<UndoBackupInventory>{
        super::config_overview::direct_context(ctx,tree)?;
        let mut rows=Vec::new();
        if let Some(lab)=ctx.file_operation.as_deref(){rows.extend(lab.undo_evidence()?);}
        if let Some(lab)=ctx.recovery_lab.as_deref(){rows.extend(lab.undo_evidence()?);}
        Ok(UndoBackupInventory{tree_id:tree.into(),rows,ordinary_backup_known:false})
    }
    pub async fn undo_backup(&self,ctx:&Context,q:&UndoBackupQuery,cancel:Cancel)->Result<UndoBackupInventory>{
        if *cancel.borrow(){return Err(canceled());}
        let v=self.undo_inventory(ctx,&q.tree_id)?;
        if v!=self.undo_inventory(ctx,&q.tree_id)?{return Err(failure(ErrorCode::StaleContext,"生成备份证据发生变化"));}
        Ok(v)
    }
    async fn local_remote_contains(&self,ctx:&Context,oid:&str,cancel:&Cancel)->Result<(Vec<u8>,u32)>{
        if !is_oid(oid,ctx.oid_len){return Err(invalid());}
        let contains=format!("--contains={oid}");
        let raw=self.query(&ctx.cwd,&["for-each-ref","--count=201",&contains,"--format=%(refname)%00%(objectname)%00%(symref)","refs/remotes/"],cancel).await?;
        let mut count=0u32;let mut total=0usize;
        for row in raw.split(|b|*b==b'\n').filter(|b|!b.is_empty()){
            total+=1;if total>200{return Err(limited());}
            let fields=row.split(|b|*b==0).collect::<Vec<_>>();
            if fields.len()!=3||!fields[0].starts_with(b"refs/remotes/")||!is_oid(std::str::from_utf8(fields[1]).map_err(|_|failed())?,ctx.oid_len){return Err(failed());}
            if fields[2].is_empty(){count+=1;}
        }
        Ok((raw,count))
    }
    pub async fn undo_preflight(&self,ctx:&Context,q:&UndoPreflightQuery,cancel:Cancel)->Result<UndoPreflight>{
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        let kind=K::try_from(q.kind).map_err(|_|invalid())?;
        if !q.expected_digest.is_empty()&&!is_oid(&q.expected_digest,64){return Err(invalid());}
        let backup=self.undo_inventory(ctx,&q.tree_id)?;
        let count=backup.rows.iter().filter(|r|r.verified).count() as u32;
        let mut result=UndoPreflight{tree_id:q.tree_id.clone(),kind:q.kind,head_oid:q.head_oid.clone(),commit_oid:q.commit_oid.clone(),
            verified_generated_backups:count,publication_verified:false,..Default::default()};
        let mut d=Sha256::new();d.update(backup.encode_to_vec());
        let mut input=q.clone();input.expected_digest.clear();d.update(input.encode_to_vec());
        match kind{
            K::Commit=>{
                if !is_oid(&q.head_oid,ctx.oid_len)||q.head_oid!=ctx.repo.head_oid||!is_oid(&q.commit_oid,ctx.oid_len){return Err(invalid());}
                self.verify_staged_head(ctx,&cancel).await?;
                let observed=Box::pin(self.local_remote_contains(ctx,&q.commit_oid,&cancel)).await?;
                result.local_remote_containing_count=observed.1;d.update(&observed.0);
                let preview=Box::pin(self.commit_replay_preview(ctx,&CommitReplayQuery{tree_id:q.tree_id.clone(),head_oid:q.head_oid.clone(),commit_oid:q.commit_oid.clone(),..Default::default()},true,cancel.clone())).await?;
                d.update(preview.encode_to_vec());
                if observed!=Box::pin(self.local_remote_contains(ctx,&q.commit_oid,&cancel)).await?{
                    return Err(failure(ErrorCode::StaleContext,"本地远程跟踪引用已变化，旧撤销预检失效"));
                }
                result.preview_available=true;result.preview=Some(preview);
                result.reason=if observed.1>0{"本地远程跟踪引用包含该提交；这不是服务端已发布证明。仅生成反向三树预览，不改写任何共享分支。".into()}
                    else{"未检测到包含该提交的本地远程跟踪引用；真实发布状态未知。仅生成反向三树预览。".into()};
            },
            K::NoVersion=>{
                if !q.head_oid.is_empty()||!q.commit_oid.is_empty(){return Err(invalid());}
                result.reason="未提供可核验版本内容或普通项目备份；无法从操作日志重构已清理的未跟踪文件。可核对独立备份，不提供一键恢复。".into();
            },_=>return Err(invalid())
        }
        if backup!=self.undo_inventory(ctx,&q.tree_id)?{return Err(failure(ErrorCode::StaleContext,"备份证据已变化，重新预检"));}
        if *cancel.borrow(){return Err(canceled());}
        let digest=format!("{:x}",d.finalize());
        if !q.expected_digest.is_empty()&&q.expected_digest!=digest{return Err(failure(ErrorCode::StaleContext,"撤销输入或证据变化，旧预检已失效"));}
        result.digest=digest;Ok(result)
    }
}
