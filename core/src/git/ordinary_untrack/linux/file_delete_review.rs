//! Exact tracked working-tree-only deletion proof, NOT an execution gate.
//! Linux has no general atomic compare-expected-inode-and-unlink-name. Never
//! remove, rename, exchange, lock or write a source path in this workflow.
use super::*;
use crate::pb::{OrdinaryFileDeleteReviewQuery,OrdinaryFileDeleteReview,OrdinaryFileDeleteBackupQuery,OrdinaryFileDeleteBackup,
 OrdinaryFileDeleteRecheckQuery,OrdinaryFileDeleteRecheck,OrdinaryFileDeleteCancelQuery,OrdinaryFileDeleteCanceled};
fn refuse()->Failure{failure(ErrorCode::Unsupported,"当前文件或安全条件不支持独立删除预演；真实文件未删除")}
fn stale_delete()->Failure{failure(ErrorCode::StaleContext,"所选原始文件、索引或备份已变化；原复核失效")}
fn invalid_delete()->Failure{failure(ErrorCode::InvalidRequest,"缺少明确的所选文件、备份、复核或取消授权")}
fn delete_key(domain:&[u8],pieces:&[&[u8]])->Key{
    let mut d=Sha256::new();d.update(b"gitdock/ordinary-file-delete-review/v1");d.update(domain);
    for p in pieces{d.update((p.len() as u64).to_be_bytes());d.update(p);}Key(d.finalize().into())
}
struct Durable{store:Store,backup:RecordSpec,receipt:RecordSpec,receipt_bytes:Vec<u8>}
pub(in crate::git) struct FileDeleteSession{
    scratch:tempfile::TempDir,native:Native,source:Source,structure:Key,raw:Vec<u8>,records:Vec<Record>,oid:String,blob:Vec<u8>,mode:u32,
    live_seal:ObservationSeal,attributes:AttributeAbsence,plan:Key,backup:Option<Durable>,invalidated:bool,rechecked:bool,canceled:bool,
}
/// Only accepts a private repository created by this session. Real Git
/// before/after index-to-worktree comparison and exact raw index readback
/// make the selected-file-only deletion proof reproducible.
fn private_delete_proof(native:&Native,root:&Path,source:&Source,raw:&[u8],records:&[Record],oid:&str,bytes:&[u8],mode:u32,head:bool,c:&Cancel)->Result<()>{
    if root.starts_with(source.root())||source.root().starts_with(root){return Err(refuse());}
    native.attest()?;canceled_check(c)?;
    Session::verify_catalog(native,root,records,c)?;
    if private_read(&root.join(".git/index"),INDEX_CAP)?!=raw{return Err(stale_delete());}
    if head&&line(&native.run(root,&["rev-parse","HEAD"],None,c)?)?!=source.head{return Err(stale_delete());}
    // All materialized bytes are from the single selected staged object.
    let mut parent=open_root(root)?;let metadata=parent.dir_metadata().map_err(|_|stale_delete())?;
    let dev=metadata.dev();let mnt=dir_mount(&parent)?;if !owner(&metadata,dev){return Err(refuse());}
    let parts=source.path_str.split('/').collect::<Vec<_>>();
    for part in &parts[..parts.len()-1]{
        // New, anchored private parents only; no traversal through a link.
        parent.create_dir(part).map_err(|_|failed())?;
        parent=open_child(&parent,Path::new(part),dev,mnt)?;
    }
    let leaf=Path::new(parts.last().ok_or_else(refuse)?);
    let mut options=OpenOptions::new();options.create_new(true).write(true).follow(FollowSymlinks::No).mode(mode);
    let mut file=parent.open_with(leaf,&options).map_err(|_|failed())?.into_std();
    file.write_all(bytes).and_then(|_|file.set_permissions(fs::Permissions::from_mode(mode))).and_then(|_|file.sync_all()).map_err(|_|failed())?;
    drop(file);
    let(m,observed)=read_file(&parent,leaf,dev,mnt,FILE_CAP)?;
    if m.mode()&0o7777!=mode||observed!=bytes{return Err(stale_delete());}
    if line(&native.run(root,&["hash-object","--stdin"],Some(bytes),c)?)?!=oid{return Err(stale_delete());}
    // A copied index contains source stat cache fields. Normal Git diff
    // may refresh them, even without an optional lock, so explicitly
    // disable autoRefreshIndex and use the content-resolving patch form for
    // the initial comparison. Name-status alone can report stat-only M.
    let before=["--literal-pathspecs","-c","diff.autoRefreshIndex=false","diff","--no-ext-diff","--no-textconv","--no-renames","--",&source.path_str];
    if !native.run(root,&before,None,c)?.is_empty()||private_read(&root.join(".git/index"),INDEX_CAP)?!=raw{return Err(stale_delete());}
    let args=["--literal-pathspecs","-c","diff.autoRefreshIndex=false","diff","--name-status","--no-ext-diff","--no-textconv","--no-renames","-z","--",&source.path_str];
    // The ONLY actual unlink in this implementation is the independent
    // disposable path. It is never built from source.root() for deletion.
    canceled_check(c)?;
    let (again,observed)=read_file(&parent,leaf,dev,mnt,FILE_CAP)?;
    if stamp(&again)!=stamp(&m)||observed!=bytes{return Err(stale_delete());}
    parent.remove_file(leaf).map_err(|_|failed())?;
    if !matches!(parent.symlink_metadata(leaf),Err(e) if e.kind()==ErrorKind::NotFound){return Err(stale_delete());}
    let mut expected=b"D\0".to_vec();expected.extend_from_slice(&source.path);expected.push(0);
    if native.run(root,&args,None,c)?!=expected||private_read(&root.join(".git/index"),INDEX_CAP)?!=raw{return Err(stale_delete());}
    Session::verify_catalog(native,root,records,c)?;
    if head&&line(&native.run(root,&["rev-parse","HEAD"],None,c)?)?!=source.head{return Err(stale_delete());}
    Ok(())
}
impl FileDeleteSession{
    pub(in crate::git) fn review(repo:Repository,identity:[Id;3],raw_head:String,exe:PathBuf,q:OrdinaryFileDeleteReviewQuery,c:Cancel)->Result<(OrdinaryFileDeleteReview,Self)>{
        if !q.explicitly_read_selected{return Err(invalid_delete());}
        let source=Session::check_input(&repo,identity,&raw_head,&OrdinaryUntrackReviewQuery{tree_id:q.tree_id.clone(),path_key:q.path_key.clone(),explicitly_read_selected:true},&c)?;
        let temp=std::env::temp_dir().canonicalize().map_err(|_|refuse())?;if temp.starts_with(source.root()){return Err(refuse());}
        let mut b=tempfile::Builder::new();b.prefix("gitdock-file-delete-review-").rand_bytes(16).permissions(fs::Permissions::from_mode(0o700));
        let scratch=b.tempdir_in(&temp).map_err(|_|failed())?;private_dir(scratch.path())?;
        if scratch.path().starts_with(source.root())||source.root().starts_with(scratch.path()){return Err(refuse());}
        let native=Native::install(&exe,scratch.path())?;
        let structure=source.structural(false,&c)?;let raw=source.raw_index()?;let records=parse_index(&raw,source.oid_len)?;
        let selected=records.iter().find(|r|r.path==source.path).ok_or_else(refuse)?;
        let oid=selected.oid.clone();let mode=selected.mode&0o777;
        let cand=scratch.path().join("candidate");Session::candidate_repo(&native,&cand,&source,&raw,&c)?;
        Session::verify_catalog(&native,&cand,&records,&c)?;
        let blob=native.run(&cand,&["cat-file","blob",&oid],None,&c)?;
        if blob.len()>FILE_CAP||line(&native.run(&cand,&["hash-object","--stdin"],Some(&blob),&c)?)?!=oid{return Err(stale_delete());}
        let attributes=AttributeAbsence::capture(source.root(),&source.git(),&source.git(),&source.path,&c)?;
        Session::verify_no_attrs(&native,&cand,&source,&attributes,&c)?;
        let(live,live_seal,live_mode)=source.live(&attributes,&c)?;
        if live!=blob||live_mode!=mode{return Err(failure(ErrorCode::InvalidRequest,"当前工作文件与所选暂存对象的原始字节或模式不同；不允许删除预演"));}
        private_delete_proof(&native,&cand,&source,&raw,&records,&oid,&blob,mode,true,&c)?;
        let plan=delete_key(b"plan",&[scratch.path().as_os_str().as_encoded_bytes(),&structure.0,&h(&raw).0,&h(&blob).0,&source.path,source.head.as_bytes(),&mode.to_be_bytes()]);
        let reply=OrdinaryFileDeleteReview{query:Some(q),plan_id:plan.0.to_vec(),display_path:path_display(&source.path),head_oid:source.head.clone(),
            index_oid:oid.clone(),mode,bytes:blob.len() as u64,sha256:h(&blob).0.to_vec(),index_live_equal:true,private_delete_verified:true,raw_index_unchanged:true,execution_allowed:false};
        let session=Self{scratch,native,source,structure,raw,records,oid,blob,mode,live_seal,attributes,plan,backup:None,invalidated:false,rechecked:false,canceled:false};
        session.verify_original(&c)?;Ok((reply,session))
    }
    fn verify_original(&self,c:&Cancel)->Result<()>{
        self.native.attest()?;canceled_check(c)?;
        if self.source.structural(false,c)?!=self.structure||self.source.raw_index()?!=self.raw{return Err(stale_delete());}
        let (bytes,seal,mode)=self.source.live(&self.attributes,c)?;
        if bytes!=self.blob||seal!=self.live_seal||mode!=self.mode||self.source.structural(false,c)?!=self.structure||self.source.raw_index()?!=self.raw{return Err(stale_delete());}Ok(())
    }
    fn backup_bytes(&self)->Vec<u8>{
        let mut b=b"GDFILEDELETE\x01".to_vec();
        for v in [&self.plan.0[..],&self.structure.0,&self.source.path,self.source.head.as_bytes(),self.oid.as_bytes(),&self.mode.to_be_bytes(),&self.raw,&self.blob]{field(&mut b,v);}
        b
    }
    fn verify_backup(&self,data:&[u8],independent:bool,c:&Cancel)->Result<()>{
        if data.len()>BACKUP_CAP{return Err(limited());}
        let mut b=data.strip_prefix(b"GDFILEDELETE\x01").ok_or_else(stale_delete)?;
        if get(&mut b,32)?!=self.plan.0||get(&mut b,32)?!=self.structure.0||get(&mut b,512)?!=self.source.path||
            get(&mut b,64)?!=self.source.head.as_bytes()||get(&mut b,64)?!=self.oid.as_bytes()||get(&mut b,4)?!=self.mode.to_be_bytes(){return Err(stale_delete());}
        let raw=get(&mut b,INDEX_CAP)?;let bytes=get(&mut b,FILE_CAP)?;
        if !b.is_empty()||raw!=self.raw||bytes!=self.blob{return Err(stale_delete());}
        let records=parse_index(raw,self.source.oid_len)?;
        if records.len()!=self.records.len()||records.iter().zip(&self.records).any(|(a,b)|a.bytes!=b.bytes){return Err(stale_delete());}
        if independent{
            let root=self.scratch.path().join("independent-backup");self.native.init(&root,&self.source.format,c)?;
            write_new(&root.join(".git/index"),raw,0o600)?;
            // Recreate the selected object from archived bytes in a genuinely
            // independent object database. No source alternate is needed.
            if line(&self.native.run(&root,&["hash-object","-w","--stdin"],Some(bytes),c)?)?!=self.oid{return Err(stale_delete());}
            private_delete_proof(&self.native,&root,&self.source,raw,&records,&self.oid,bytes,self.mode,false,c)?;
        }
        Ok(())
    }
    fn verify_durable(&self,c:&Cancel)->Result<()>{
        let b=self.backup.as_ref().ok_or_else(stale_delete)?;
        if read_record(&b.store,b.receipt,c)?!=b.receipt_bytes{return Err(stale_delete());}
        self.verify_backup(&read_record(&b.store,b.backup,c)?,false,c)
    }
    pub(in crate::git) fn backup(&mut self,q:OrdinaryFileDeleteBackupQuery,c:Cancel)->Result<OrdinaryFileDeleteBackup>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0||!q.explicitly_create_backup||self.backup.is_some()||self.invalidated||self.canceled{return Err(invalid_delete());}
        if let Err(e)=self.verify_original(&c){self.invalidated=true;return Err(e);}
        let vault=PathBuf::from(&q.vault_directory);
        if !vault.is_absolute()||vault.canonicalize().map_err(|_|stale_delete())?!=vault||vault.starts_with(self.source.root())||self.source.root().starts_with(&vault)||
            vault.starts_with(self.scratch.path())||self.scratch.path().starts_with(&vault){return Err(refuse());}
        private_dir(&vault)?;if fs::read_dir(&vault).map_err(|_|stale_delete())?.next().is_some(){return Err(invalid_delete());}
        let store=Store::create(&vault,&[self.source.root(),self.scratch.path()]).map_err(|_|stale_delete())?;
        let bytes=self.backup_bytes();let backup=record_spec(Kind::Backup,delete_key(b"backup",&[&self.plan.0]),&bytes);
        put(&store,backup,bytes,&c)?;self.verify_backup(&read_record(&store,backup,&c)?,true,&c)?;
        let mut receipt_bytes=b"GDFILEDELETERECEIPT\x01".to_vec();
        for v in [&self.plan.0,&backup.id.0,&backup.digest.0,&store.registration().0]{receipt_bytes.extend_from_slice(v);}
        let receipt=record_spec(Kind::Receipt,delete_key(b"receipt",&[&self.plan.0]),&receipt_bytes);put(&store,receipt,receipt_bytes.clone(),&c)?;
        if read_record(&store,receipt,&c)?!=receipt_bytes{return Err(stale_delete());}
        self.backup=Some(Durable{store,backup,receipt,receipt_bytes});
        // Retain/report an independently valid new backup even if the source
        // subsequently changes. That invalidates this review, not the archive.
        if self.verify_original(&c).is_err(){self.invalidated=true;}
        Ok(OrdinaryFileDeleteBackup{tree_id:q.tree_id,plan_id:q.plan_id,vault_directory:q.vault_directory,backup_relative_path:backup_path(backup),
            receipt_relative_path:receipt_path(receipt),receipt_digest:receipt.digest.0.to_vec(),backup_digest:backup.digest.0.to_vec(),independently_verified:true,private_delete_verified:true})
    }
    pub(in crate::git) fn recheck(&mut self,q:OrdinaryFileDeleteRecheckQuery,c:Cancel)->Result<OrdinaryFileDeleteRecheck>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0||!q.explicitly_recheck||self.rechecked||self.canceled{return Err(invalid_delete());}
        let b=self.backup.as_ref().ok_or_else(stale_delete)?;if q.receipt_digest!=b.receipt.digest.0{return Err(invalid_delete());}
        self.rechecked=true;self.verify_durable(&c)?;let matches=self.verify_original(&c).is_ok()&&!self.invalidated;
        if !matches{self.invalidated=true;}
        Ok(OrdinaryFileDeleteRecheck{tree_id:q.tree_id,plan_id:q.plan_id,source_match:matches,backup_verified:true,execution_allowed:false})
    }
    pub(in crate::git) fn cancel(&mut self,q:OrdinaryFileDeleteCancelQuery,c:Cancel)->Result<OrdinaryFileDeleteCanceled>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0||!q.explicitly_cancel||self.canceled{return Err(invalid_delete());}
        let b=self.backup.as_ref().ok_or_else(stale_delete)?;if q.receipt_digest!=b.receipt.digest.0{return Err(invalid_delete());}
        self.canceled=true;self.invalidated=true;self.verify_durable(&c)?;
        let b=self.backup.as_ref().ok_or_else(stale_delete)?;let mut bytes=b"GDFILEDELETECANCEL\x01".to_vec();bytes.extend_from_slice(&self.plan.0);bytes.extend_from_slice(&b.receipt.digest.0);
        let spec=record_spec(Kind::Receipt,delete_key(b"cancel",&[&self.plan.0]),&bytes);put(&b.store,spec,bytes.clone(),&c)?;
        if read_record(&b.store,spec,&c)?!=bytes{return Err(stale_delete());}
        Ok(OrdinaryFileDeleteCanceled{tree_id:q.tree_id,plan_id:q.plan_id,backup_retained:true,cancel_relative_path:receipt_path(spec),execution_allowed:false})
    }
}
