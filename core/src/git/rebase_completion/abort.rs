//! GD208 bounded read-only prior-original abort risk and terminal proof.
//! Never execute abort, reset, checkout, stash, source Git, or
//! destructive action. The external native abort is independently observed.
use super::*;
use crate::pb::{RebaseAbortCaptureQuery,RebaseAbortReceipt,RebaseAbortReviewQuery,RebaseAbortReview};
use cap_std::{ambient_authority,fs::Dir};
use cap_fs_ext::MetadataExt as CapMetadataExt;
use std::collections::{BTreeMap,BTreeSet};
#[cfg(target_os="linux")] mod draft_backup;
const MAX_FILES:usize=64;
const MAX_BYTES:u64=16*1024*1024;
fn reject()->Failure{failure(ErrorCode::Unsupported,"实际中止回读仅支持无自动贮藏、简单根文件的普通工作树；不会中止或另存草稿")}
fn path_ok(p:&[u8])->bool{!p.is_empty()&&p.len()<=100&&p.iter().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(b))&&p!=b"."&&p!=b".."&&!p.eq_ignore_ascii_case(b".git")&&!p.eq_ignore_ascii_case(b".gitattributes")&&!p.eq_ignore_ascii_case(b".gitmodules")}
#[derive(Clone,PartialEq,Eq)]
struct Blob{digest:[u8;32],len:u64,executable:bool}
#[derive(PartialEq,Eq)]
struct Live{blob:Blob,seal:ObservationSeal}
type Tree=BTreeMap<Vec<u8>,Blob>;
type Work=BTreeMap<Vec<u8>,Live>;
fn add_path(seen:&mut BTreeSet<Vec<u8>>,path:&[u8])->Result<()>{
    if !path_ok(path)||!seen.insert(path.to_ascii_lowercase())||seen.len()>MAX_FILES{return Err(reject());}Ok(())
}
fn root_names(ctx:&Context,c:&Cancel)->Result<BTreeSet<Vec<u8>>>{
    let id=identity(ctx,&ctx.repo.tree_id)?;
    let dir=Dir::open_ambient_dir(&ctx.cwd,ambient_authority()).map_err(|_|stale())?;
    let m=dir.dir_metadata().map_err(|_|stale())?;
    if (CapMetadataExt::dev(&m),CapMetadataExt::ino(&m))!=id[0]{return Err(stale());}
    let mut paths=BTreeSet::new();let mut seen=BTreeSet::new();let mut metadata_seen=false;
    for next in dir.entries().map_err(|_|stale())?{
        if *c.borrow(){return Err(canceled());}
        let e=next.map_err(|_|stale())?;let name=e.file_name();let leaf=name.as_encoded_bytes();
        if leaf==b".git"{if metadata_seen{return Err(stale());}metadata_seen=true;let md=dir.symlink_metadata(&name).map_err(|_|stale())?;if !md.is_dir()||(CapMetadataExt::dev(&md),CapMetadataExt::ino(&md))!=id[1]{return Err(stale());}continue;}
        add_path(&mut seen,leaf)?;
        let md=dir.symlink_metadata(&name).map_err(|_|stale())?;if !md.is_file()||CapMetadataExt::nlink(&md)!=1{return Err(reject());}
        paths.insert(leaf.to_vec());
    }
    if !metadata_seen||identity(ctx,&ctx.repo.tree_id)?!=id{return Err(stale());}Ok(paths)
}
fn work_once(ctx:&Context,c:&Cancel)->Result<Work>{
    let paths=root_names(ctx,c)?;let id=identity(ctx,&ctx.repo.tree_id)?;let r=Reader::open(&ctx.cwd,Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir))?;
    r.require_bound_identity(id)?;let mut budget=MAX_BYTES;let mut work=Work::new();
    for path in &paths{let item=r.capture(path,c)?;let Body::Regular{bytes,digest,mode:Some(mode),..}=&item.body else{return Err(reject());};
        if *mode&0o7000!=0{return Err(reject());}let len=bytes.len() as u64;budget=budget.checked_sub(len).ok_or_else(limited)?;
        work.insert(path.clone(),Live{blob:Blob{digest:*digest,len,executable:*mode&0o100!=0},seal:item.seal()});
    }
    if root_names(ctx,c)?!=paths{return Err(stale());}r.require_bound_identity(id)?;Ok(work)
}
fn work_stable(ctx:&Context,c:&Cancel)->Result<Work>{let w=work_once(ctx,c)?;if work_once(ctx,c)?!=w{return Err(stale());}Ok(w)}
fn extra(ctx:&Context,c:&Cancel,active:bool)->Result<Vec<ObservationSeal>>{
    let r=Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?;
    let fields=["rebase-merge/autostash","MERGE_AUTOSTASH","AUTO_MERGE"];
    let o=fields.iter().map(|p|field(&r,p,c)).collect::<Result<Vec<_>>>()?;
    // Autostash restoration is a different path and cannot be inferred from
    // clean index/refs alone. Refuse at capture and review, not after success.
    if !matches!(o[0].body,Body::Missing)||!matches!(o[1].body,Body::Missing){return Err(reject());}
    if !active&&!matches!(o[2].body,Body::Missing){return Err(stale());}
    if active&&!matches!(o[2].body,Body::Missing){oid(&o[2],ctx.oid_len)?;}
    Ok(o.iter().map(Observation::seal).collect())
}
async fn old_tree(g:&Git,ctx:&Context,view:&Path,old:&str,c:&Cancel)->Result<Tree>{
    let raw=g.query(view,&["ls-tree","-r","-z","--full-tree",old,"--"],c).await?;
    let mut seen=BTreeSet::new();let mut result=Tree::new();let mut budget=MAX_BYTES;
    for row in raw.split(|b|*b==0).filter(|v|!v.is_empty()){
        let (mode,oid,path)=super::super::content_search::tree_entry(row,ctx.oid_len)?;add_path(&mut seen,path)?;
        if !matches!(mode,0o100644|0o100755){return Err(reject());}
        let limit=(budget.min(PREVIEW_BLOB_LIMIT as u64)) as usize;
        let selection::Blob::Regular{bytes,..}=Box::pin(g.preview_blob_bounded(view,mode,&oid,limit,c)).await?else{return Err(reject());};
        let len=bytes.len() as u64;budget=budget.checked_sub(len).ok_or_else(limited)?;
        result.insert(path.to_vec(),Blob{digest:Sha256::digest(&bytes).into(),len,executable:mode==0o100755});
    }
    if result.is_empty(){return Err(reject());}Ok(result)
}
async fn index_paths(g:&Git,ctx:&Context,view:&Path,c:&Cancel)->Result<BTreeSet<Vec<u8>>>{
    let raw=g.query(view,&["ls-files","--stage","-z"],c).await?;
    let mut paths=BTreeSet::new();let mut seen=BTreeSet::new();let mut stages=BTreeSet::new();
    for row in raw.split(|b|*b==0).filter(|v|!v.is_empty()){let pos=row.iter().position(|b|*b==b'\t').ok_or_else(reject)?;let f=std::str::from_utf8(&row[..pos]).map_err(|_|reject())?.split_ascii_whitespace().collect::<Vec<_>>();let path=&row[pos+1..];
        if f.len()!=3||!matches!(f[0],"100644"|"100755")||!is_oid(f[1],ctx.oid_len)||!matches!(f[2],"0"|"1"|"2"|"3")||!stages.insert((path.to_vec(),f[2].to_owned())){return Err(reject());}
        if paths.insert(path.to_vec()){add_path(&mut seen,path)?;}
    }Ok(paths)
}
pub(super) struct AbortPreimage{old:Tree,live:Work,untracked:BTreeSet<Vec<u8>>,risk:Vec<String>,extra:Vec<ObservationSeal>,index_seal:ObservationSeal,#[cfg(target_os="linux")] draft:draft_backup::State}
pub(super) async fn capture(g:&Git,ctx:&Context,view:&Path,old:&str,c:&Cancel)->Result<AbortPreimage>{
    let x=extra(ctx,c,true)?;let original=Box::pin(old_tree(g,ctx,view,old,c)).await?;let indexed=index_paths(g,ctx,view,c).await?;let live=work_stable(ctx,c)?;
    let mut all=BTreeSet::new();for path in original.keys().chain(live.keys()).chain(indexed.iter()){all.insert(path.clone());}
    let mut names=BTreeSet::new();for p in &all{add_path(&mut names,p)?;}
    let untracked=live.keys().filter(|p|!original.contains_key(*p)&&!indexed.contains(*p)).cloned().collect::<BTreeSet<_>>();
    let risk=all.iter().filter(|p|!untracked.contains(*p)&&original.get(*p)!=live.get(*p).map(|v|&v.blob)).map(|p|path_display(p)).collect::<Vec<_>>();
    let index_seal=field(&Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?,"index",c)?.seal();let a=AbortPreimage{old:original,live,untracked,risk,extra:x,index_seal,#[cfg(target_os="linux")]draft:draft_backup::State::new()?};recheck_pre(ctx,&a,c)?;Ok(a)
}
pub(super) fn recheck_pre(ctx:&Context,p:&AbortPreimage,c:&Cancel)->Result<()>{
    if work_stable(ctx,c)?!=p.live||extra(ctx,c,true)?!=p.extra||field(&Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?,"index",c)?.seal()!=p.index_seal{return Err(stale());}Ok(())
}
fn abort_logs(p:&Receipt,after:&Snapshot)->Result<()>{
    // Direct abort does not update the original branch or append its log.
    let raw=bytes(&after.branch_log)?;if raw.len()!=p.branch_log.len||Sha256::digest(raw).as_slice()!=p.branch_log.digest{return Err(stale());}
    let rows=log_rows(&p.head_log,bytes(&after.head_log)?)?;
    let msg=format!("rebase (abort): returning to {}",p.report.branch);
    if rows.as_slice()!=[(p.report.observed_detached_oid.as_str(),p.report.original_oid.as_str(),msg.as_bytes())]{return Err(stale());}Ok(())
}
fn refs_unchanged(p:&Receipt,after:&Snapshot)->bool{let mut old=p.refs.clone();let mut new=after.refs.clone();old.remove("HEAD");new.remove("HEAD");old==new}
fn restored_worktree(p:&AbortPreimage,actual:&Work)->Result<()>{
    if actual.len()!=p.old.len()+p.untracked.len(){return Err(stale());}
    for(path,blob)in &p.old{if actual.get(path).map(|v|&v.blob)!=Some(blob){return Err(stale());}}
    for path in &p.untracked{if actual.get(path)!=p.live.get(path){return Err(stale());}}
    Ok(())
}
impl Git{
    pub async fn rebase_abort_capture(&self,ctx:&Context,q:RebaseAbortCaptureQuery,c:Cancel)->Result<RebaseAbortReceipt>{
        let report=Box::pin(self.capture_rebase(ctx,RebaseCompletionCaptureQuery{tree_id:q.tree_id.clone()},true,c)).await?;
        let p=self.rebase_completion.lock().map_err(|_|failed())?.clone().ok_or_else(stale)?;let a=p.abort.as_ref().ok_or_else(stale)?;
        if p.report.receipt_id!=report.receipt_id{return Err(stale());}
        Ok(RebaseAbortReceipt{query:Some(q),receipt_id:report.receipt_id,original_branch:report.branch,original_oid:report.original_oid,observed_detached_oid:report.observed_detached_oid,
            draft_risk_paths:a.risk.clone(),untracked_paths:a.untracked.iter().map(|v|path_display(v)).collect(),no_autostash_verified:true,original_tree_verified:true,raw_worktree_observed:true,draft_backup_created:false,write_allowed:false,draft_backup_challenge:{#[cfg(target_os="linux")]{a.draft.challenge.to_vec()}#[cfg(not(target_os="linux"))]{vec![]}}})
    }
    pub async fn rebase_abort_review(&self,ctx:&Context,q:RebaseAbortReviewQuery,c:Cancel)->Result<RebaseAbortReview>{
        let p=self.rebase_completion.lock().map_err(|_|failed())?.clone().ok_or_else(stale)?;
        let a=p.abort.as_ref().ok_or_else(stale)?;
        if q.receipt_id!=p.report.receipt_id||p.report.query.as_ref().map(|v|v.tree_id.as_str())!=Some(q.tree_id.as_str())||identity(ctx,&q.tree_id)?!=p.id{return Err(stale());}
        let mut out=RebaseAbortReview{query:Some(q.clone()),status:"not_aborted".into(),original_branch:p.report.branch.clone(),original_oid:p.report.original_oid.clone(),draft_backup_created:false,write_allowed:false,..Default::default()};
        #[cfg(target_os="linux")] if let Some(digest)=a.draft.verified_digest(ctx,&c){out.draft_backup_created=true;out.draft_backup_digest=digest.to_vec();}
        let after=stable(ctx,&q.tree_id,&p.report.branch,&c)?;
        if after.markers.active{return Ok(out);} // not evidence of abort
        let old=attached(&after,&p.report.branch,ctx.oid_len)?;
        if old!=p.report.original_oid{return Ok(out);} // completed rebase, not abort
        if oid(&after.markers.rows[6],ctx.oid_len)?!=old||!matches!(after.markers.rows[7].body,Body::Missing)||!refs_unchanged(&p,&after)||after.config!=p.config{return Err(stale());}
        abort_logs(&p,&after)?;let x=extra(ctx,&c,false)?;
        let objects=super::super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?;let view=self.maintenance_copy(ctx,&q.tree_id,&objects,&c).await?;
        exact_commit(self,view.path(),&old,&c).await?;
        index_check(self,ctx,view.path(),after.index,&old,&c,true).await?;
        if Box::pin(old_tree(self,ctx,view.path(),&old,&c)).await?!=a.old{return Err(stale());}
        let work=work_stable(ctx,&c)?;restored_worktree(a,&work)?;
        if stable(ctx,&q.tree_id,&p.report.branch,&c)?!=after||super::super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?!=objects||extra(ctx,&c,false)?!=x||work_stable(ctx,&c)?!=work||self.rebase_completion.lock().map_err(|_|failed())?.as_ref().map(|v|v.report.receipt_id.as_slice())!=Some(q.receipt_id.as_slice()){return Err(stale());}
        if *c.borrow(){return Err(canceled());}
        out.status="aborted_observed".into();out.observed_restored_oid=old;out.native_abort_verified=true;out.all_refs_unchanged=true;out.index_matches_original=true;out.tracked_worktree_matches_original=true;out.pre_untracked_retained=true;out.no_autostash_verified=true;out.remaining_untracked_paths=a.untracked.iter().map(|v|path_display(v)).collect();Ok(out)
    }
}
impl Git{
    pub async fn rebase_abort_draft_backup(&self,ctx:&Context,q:crate::pb::RebaseAbortDraftBackupQuery,c:Cancel)->Result<crate::pb::RebaseAbortDraftBackup>{
        #[cfg(target_os="linux")]{Box::pin(draft_backup::backup(self,ctx,q,c)).await}
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,c);Err(reject())}
    }
}
