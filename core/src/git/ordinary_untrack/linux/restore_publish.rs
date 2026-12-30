//! GD026: exact missing-only selected-file recovery. No replace or unlink of source files.
use super::*;
use crate::pb::{OrdinaryRestoreReviewQuery,OrdinaryRestoreReview,OrdinaryRestoreBackupQuery,OrdinaryRestoreBackup,
    OrdinaryRestoreConfirmQuery,OrdinaryRestoreStatusQuery,OrdinaryRestoreStatus,OrdinaryRestorePhase as P};
use std::{ffi::CString,os::{fd::FromRawFd,unix::ffi::OsStrExt}};
fn denied()->Failure{failure(ErrorCode::Unsupported,"普通缺失文件恢复安全条件不受支持；未写入")}
fn stale()->Failure{failure(ErrorCode::StaleContext,"缺失路径、固定索引、备份或证据变化；禁止执行旧确认")}
fn bad()->Failure{failure(ErrorCode::InvalidRequest,"恢复请求缺少明确选择或确认")}
fn restore_key(domain:&[u8],pieces:&[&[u8]])->Key{
    let mut d=Sha256::new();d.update(b"gitdock/ordinary-restore/v1");d.update(domain);
    for p in pieces{d.update((p.len() as u64).to_be_bytes());d.update(p);}Key(d.finalize().into())
}
pub(in crate::git) struct RestoreSession{
    _scratch:tempfile::TempDir,native:Native,source:Source,structure:Key,raw:Vec<u8>,records:Vec<Record>,selected_oid:String,
    blob:Vec<u8>,mode:u32,missing:ObservationSeal,published_identity:std::cell::Cell<Option<Id>>,plan:Key,attributes:AttributeAbsence,backup:Option<Backup>,
    attempt_record:Option<RecordSpec>,result_record:Option<RecordSpec>,attempted:bool,phase:P,readback:bool,message:String,
}
fn target_parent(source:&Source)->Result<(Dir,String,u64,u64)>{
    let (mut parent,_,dev,mnt)=source.ensure_open()?;
    let parts=source.path_str.split('/').collect::<Vec<_>>();
    for part in &parts[..parts.len()-1]{parent=open_child(&parent,Path::new(part),dev,mnt)?;}
    Ok((parent,parts.last().ok_or_else(denied)?.to_string(),dev,mnt))
}
fn missing_observation(source:&Source,attr:&AttributeAbsence,c:&Cancel)->Result<ObservationSeal>{
    attr.recheck(c)?;
    let (parent,leaf,_,_)=target_parent(source)?;
    // Missing intermediate directories are not a supported creation.
    match parent.symlink_metadata(&leaf){Err(e) if e.kind()==ErrorKind::NotFound=>{},_=>return Err(stale())}
    let reader=Reader::open(source.root(),&source.git(),&source.git())?;reader.require_bound_identity(source.identity)?;
    let observation=reader.capture(&source.path,c)?;
    if !matches!(observation.body,Body::Missing){return Err(stale());}
    attr.recheck(c)?;Ok(observation.seal())
}
fn link_new(file:&fs::File,parent:&Dir,leaf:&std::ffi::CStr)->Result<bool>{
    // linkat never overwrites an existing leaf, including symlinks.
    let rc=unsafe{libc::linkat(file.as_raw_fd(),b"\0".as_ptr().cast(),parent.as_raw_fd(),leaf.as_ptr(),libc::AT_EMPTY_PATH)};
    if rc!=0{
        let e=std::io::Error::last_os_error();
        if !matches!(e.raw_os_error(),Some(libc::ENOENT)|Some(libc::EPERM)){return Ok(false);}
        let fd_path=format!("/proc/self/fd/{}",file.as_raw_fd());
        let actual=fs::metadata(&fd_path).map_err(|_|stale())?;let expected=file.metadata().map_err(|_|stale())?;
        if (actual.dev(),actual.ino(),actual.mode(),actual.nlink())!=(expected.dev(),expected.ino(),expected.mode(),0){return Err(stale());}
        let fd_path=CString::new(fd_path).map_err(|_|denied())?;
        let rc=unsafe{libc::linkat(libc::AT_FDCWD,fd_path.as_ptr(),parent.as_raw_fd(),leaf.as_ptr(),libc::AT_SYMLINK_FOLLOW)};
        if rc!=0{return Ok(false);}
    }
    Ok(true)
}
impl RestoreSession {
    pub(in crate::git) fn review(repo:Repository,identity:[Id;3],raw_head:String,exe:PathBuf,q:OrdinaryRestoreReviewQuery,c:Cancel)->Result<(OrdinaryRestoreReview,Self)>{
        canceled_check(&c)?;
        let source=Session::check_input(&repo,identity,&raw_head,&OrdinaryUntrackReviewQuery{tree_id:q.tree_id.clone(),path_key:q.path_key.clone(),explicitly_read_selected:q.explicitly_read_selected},&c)?;
        let temp=std::env::temp_dir().canonicalize().map_err(|_|denied())?;
        if temp.starts_with(source.root()){return Err(denied());}
        let mut builder=tempfile::Builder::new();builder.prefix("gitdock-ordinary-restore-").rand_bytes(16).permissions(fs::Permissions::from_mode(0o700));
        let scratch=builder.tempdir_in(&temp).map_err(|_|failed())?;private_dir(scratch.path())?;
        if scratch.path().starts_with(source.root())||source.root().starts_with(scratch.path()){return Err(denied());}
        let native=Native::install(&exe,scratch.path())?;
        let structure=source.structural(false,&c)?;let raw=source.raw_index()?;let records=parse_index(&raw,source.oid_len)?;
        let record=records.iter().find(|r|r.path==source.path).ok_or_else(denied)?;
        let selected_oid=record.oid.clone();let mode=record.mode&0o777;
        let cand=scratch.path().join("candidate");Session::candidate_repo(&native,&cand,&source,&raw,&c)?;
        Session::verify_catalog(&native,&cand,&records,&c)?;
        // Source is the exact selected stage-0 index blob, not HEAD.
        let blob=native.run(&cand,&["cat-file","blob",&selected_oid],None,&c)?;
        if blob.len()>FILE_CAP||line(&native.run(&cand,&["hash-object","--stdin"],Some(&blob),&c)?)?!=selected_oid{return Err(stale());}
        let mut ids=BTreeSet::new();for r in &records{ids.insert(r.oid.clone());}
        let input=ids.iter().map(|v|format!("{v}\n")).collect::<String>();
        let expected=ids.iter().map(|v|format!("{v} blob\n")).collect::<String>();
        if native.run(&cand,&["cat-file","--batch-check=%(objectname) %(objecttype)"],Some(input.as_bytes()),&c)?!=expected.as_bytes(){return Err(denied());}
        let attributes=AttributeAbsence::capture(source.root(),&source.git(),&source.git(),&source.path,&c)?;
        Session::verify_no_attrs(&native,&cand,&source,&attributes,&c)?;
        let missing=missing_observation(&source,&attributes,&c)?;
        let target=cand.join(&source.path_str);fs::create_dir_all(target.parent().ok_or_else(denied)?).map_err(|_|stale())?;
        write_new(&target,&blob,mode)?;
        if private_read(&target,FILE_CAP)?!=blob||source.raw_index()?!=raw||source.structural(false,&c)?!=structure||missing_observation(&source,&attributes,&c)?!=missing{return Err(stale());}
        let plan=restore_key(b"plan",&[scratch.path().as_os_str().as_encoded_bytes(),&structure.0,&h(&raw).0,&h(&blob).0,&source.path,source.head.as_bytes()]);
        let review=OrdinaryRestoreReview{tree_id:q.tree_id,path_key:source.path.clone(),display_path:path_display(&source.path),plan_id:plan.0.to_vec(),
            head_oid:source.head.clone(),index_oid:selected_oid.clone(),entries_before:records.len() as u32,entries_after:records.len() as u32,target_missing:true,candidate_verified:true,working_file_restored:false};
        Ok((review,Self{_scratch:scratch,native,source,structure,raw,records,selected_oid,blob,mode,missing,published_identity:std::cell::Cell::new(None),plan,attributes,
            backup:None,attempt_record:None,result_record:None,attempted:false,phase:P::Reviewed,readback:false,message:"仅缺失路径，实际索引对象已核验；源仓库未写入。".into()}))
    }
    fn verify_original(&self,allow_locks:bool,c:&Cancel)->Result<()>{
        self.native.attest()?;canceled_check(c)?;
        if self.source.structural(allow_locks,c)?!=self.structure||self.source.raw_index()?!=self.raw||missing_observation(&self.source,&self.attributes,c)?!=self.missing||
            self.source.structural(allow_locks,c)?!=self.structure||self.source.raw_index()?!=self.raw{return Err(stale());}Ok(())
    }
    fn source_fingerprint(&self)->Key{
        restore_key(b"original",&[&self.structure.0,&h(&self.raw).0,&h(&self.blob).0,
            &self.source.path,self.source.head.as_bytes(),self.selected_oid.as_bytes(),&self.mode.to_be_bytes()])
    }
    fn backup_bytes(&self)->Vec<u8>{
        let mut b=b"GDRXBACK\x01".to_vec();
        for v in [&self.plan.0[..],&self.source_fingerprint().0,&self.source.path,self.source.head.as_bytes(),self.selected_oid.as_bytes(),
            &self.mode.to_be_bytes(),b"missing",&self.raw,&self.blob]{field(&mut b,v);}
        b
    }
    fn verify_backup_bytes(&self,bytes:&[u8],independent:bool,c:&Cancel)->Result<()>{
        if bytes.len()>BACKUP_CAP{return Err(limited());}
        let mut data=bytes.strip_prefix(b"GDRXBACK\x01").ok_or_else(stale)?;
        if get(&mut data,32)?!=self.plan.0||get(&mut data,32)?!=self.source_fingerprint().0||get(&mut data,512)?!=self.source.path||
            get(&mut data,64)?!=self.source.head.as_bytes()||get(&mut data,64)?!=self.selected_oid.as_bytes()||
            get(&mut data,4)?!=self.mode.to_be_bytes(){return Err(stale());}
        if get(&mut data,7)?!=b"missing"{return Err(stale());}
        let raw=get(&mut data,INDEX_CAP)?;let live=get(&mut data,FILE_CAP)?;
        if !data.is_empty()||raw!=self.raw||live!=self.blob{return Err(stale());}
        let parsed=parse_index(raw,self.source.oid_len)?;
        if parsed.len()!=self.records.len()||parsed.iter().zip(&self.records).any(|(a,b)|a.bytes!=b.bytes){return Err(stale());}
        if independent{
            // New independent Git metadata with exact raw index and a
            // separate file readback. No source alternate is needed to
            // verify the original index catalog and the selected data hash.
            let verify=self._scratch.path().join("verify-backup");self.native.init(&verify,&self.source.format,c)?;
            write_new(&verify.join(".git/index"),raw,0o600)?;
            let file=verify.join("verified-selected-file");write_new(&file,live,self.mode)?;
            if private_read(&verify.join(".git/index"),INDEX_CAP)?!=raw||private_read(&file,FILE_CAP)?!=live{return Err(stale());}
            Session::verify_catalog(&self.native,&verify,&parsed,c)?;
            if line(&self.native.run(&verify,&["hash-object","--stdin"],Some(live),c)?)?!=self.selected_oid{return Err(stale());}
        }
        Ok(())
    }
    pub(in crate::git) fn backup(&mut self,q:OrdinaryRestoreBackupQuery,c:Cancel)->Result<OrdinaryRestoreBackup>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0||!q.explicitly_create_backup||!q.explicitly_recheck_selected||
            self.phase!=P::Reviewed||self.backup.is_some()||self.attempted{return Err(bad());}
        self.verify_original(false,&c)?;
        let vault=PathBuf::from(&q.vault_directory);
        if !vault.is_absolute()||vault.canonicalize().map_err(|_|stale())?!=vault||vault.starts_with(self.source.root())||
            self.source.root().starts_with(&vault)||vault.starts_with(self._scratch.path())||self._scratch.path().starts_with(&vault){return Err(denied());}
        private_dir(&vault)?;
        if fs::read_dir(&vault).map_err(|_|stale())?.next().is_some(){return Err(failure(ErrorCode::InvalidRequest,"请选择空的私有 0700 备份目录；不覆盖已有记录"));}
        let store=Store::create(&vault,&[self.source.root(),self._scratch.path()]).map_err(|_|stale())?;
        let bytes=self.backup_bytes();let backup=record_spec(Kind::Backup,restore_key(b"backup",&[&self.plan.0]),&bytes);
        put(&store,backup,bytes,&c)?;
        let durable=read_record(&store,backup,&c)?;self.verify_backup_bytes(&durable,true,&c)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|failed())?;
        let mut receipt_bytes=b"GDRXRECEIPT\x01".to_vec();
        for v in [&self.plan.0[..],&self.source_fingerprint().0,&h(&self.raw).0,&h(&self.blob).0,&backup.id.0,&backup.digest.0,&store.registration().0,&h(&challenge).0]{
            receipt_bytes.extend_from_slice(v);
        }
        let receipt=record_spec(Kind::Receipt,restore_key(b"receipt",&[&self.plan.0]),&receipt_bytes);
        put(&store,receipt,receipt_bytes.clone(),&c)?;
        if read_record(&store,receipt,&c)?!=receipt_bytes{return Err(stale());}
        self.verify_original(false,&c)?;
        let relative=backup_path(backup);let receipt_relative=receipt_path(receipt);
        self.phase=P::BackedUp;self.message="独立原始索引、原目标缺失与恢复对象读回已验证；尚未授权创建。".into();
        self.backup=Some(Backup{store,backup,receipt,receipt_bytes,challenge});
        Ok(OrdinaryRestoreBackup{tree_id:q.tree_id,plan_id:self.plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),
            vault_directory:vault.to_str().ok_or_else(denied)?.into(),backup_relative_path:relative,receipt_relative_path:receipt_relative,
            backup_digest:backup.digest.0.to_vec(),independently_verified:true})
    }
    fn verify_durable(&self,c:&Cancel)->Result<()>{
        let b=self.backup.as_ref().ok_or_else(stale)?;
        if read_record(&b.store,b.receipt,c)?!=b.receipt_bytes{return Err(stale());}
        self.verify_backup_bytes(&read_record(&b.store,b.backup,c)?,false,c)
    }

    fn publish_once(&self,c:&Cancel)->Result<Publication>{
        self.verify_original(false,c)?;self.verify_durable(c)?;
        let lease=tx(IndexLease::acquire(self.source.root()))?;
        let lock=fs::symlink_metadata(self.source.git().join("index.lock")).map_err(|_|stale())?;
        if !lock.is_file()||lock.uid()!=unsafe{libc::geteuid()}||lock.mode()&0o777!=0o644||lock.nlink()!=1{return Err(denied());}
        let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|failed())?;
        let pinned=rt.block_on(PreparedStage::pin(self.source.root(),&self.native.exe,&self.source.branch,&self.source.head,&lease)).map_err(|_|stale())?;
        let outcome=(||{
            self.verify_original(true,c)?;self.verify_durable(c)?;tx(pinned.verify())?;
            let (parent,leaf,dev,mnt)=target_parent(&self.source)?;
            // An anonymous inode: no named staging file ever exists in the source.
            let fd=unsafe{libc::openat(parent.as_raw_fd(),b".\0".as_ptr().cast(),libc::O_TMPFILE|libc::O_RDWR|libc::O_CLOEXEC,0o600)};
            if fd<0{return Err(denied());}
            let mut file=unsafe{fs::File::from_raw_fd(fd)};
            if mount(&file)?!=mnt||file.metadata().map_err(|_|stale())?.dev()!=dev{return Err(stale());}
            file.write_all(&self.blob).and_then(|_|file.set_permissions(fs::Permissions::from_mode(self.mode))).and_then(|_|file.sync_all()).map_err(|_|stale())?;
            let original=file.metadata().map_err(|_|stale())?;
            if original.nlink()!=0||original.mode()&0o7777!=self.mode{return Err(stale());}
            self.verify_original(true,c)?;self.verify_durable(c)?;self.native.attest()?;tx(pinned.verify())?;canceled_check(c)?;
            let (again,_,_,_)=target_parent(&self.source)?;
            if id(&again.dir_metadata().map_err(|_|stale())?)!=id(&parent.dir_metadata().map_err(|_|stale())?){return Err(stale());}
            let leaf=CString::new(leaf).map_err(|_|denied())?;
            if !link_new(&file,&parent,&leaf)?{return Ok(Publication::Rejected);}
            self.published_identity.set(Some((original.dev(),original.ino())));
            // This is beyond the publication point: no retry or rollback on uncertainty.
            let check=(||{
                let m=file.metadata().map_err(|_|stale())?;
                if m.nlink()!=1||m.dev()!=original.dev()||m.ino()!=original.ino(){return Err(stale());}
                let name=Path::new(std::ffi::OsStr::from_bytes(leaf.as_bytes()));
                let (m,bytes)=read_file(&parent,name,dev,mnt,FILE_CAP)?;
                if id(&m)!=(original.dev(),original.ino())||bytes!=self.blob||m.mode()&0o7777!=self.mode{return Err(stale());}
                let dir_fd=unsafe{libc::openat(parent.as_raw_fd(),b".\0".as_ptr().cast(),libc::O_RDONLY|libc::O_DIRECTORY|libc::O_NOFOLLOW|libc::O_CLOEXEC)};
                if dir_fd<0{return Err(stale());}
                let sync_dir=unsafe{fs::File::from_raw_fd(dir_fd)};
                sync_dir.sync_all().map_err(|_|stale())?;
                tx(pinned.verify())?;Ok(())
            })();
            Ok(if check.is_ok(){Publication::Published}else{Publication::Unknown})
        })();
        rt.block_on(pinned.abort());drop(lease);outcome
    }
    fn verify_published(&self,c:&Cancel)->Result<()>{
        if self.source.structural(false,c)?!=self.structure||self.source.raw_index()?!=self.raw{return Err(stale());}
        let (bytes,_,mode)=self.source.live(&self.attributes,c)?;
        let (parent,leaf,dev,mnt)=target_parent(&self.source)?;
        let (metadata,actual)=read_file(&parent,Path::new(&leaf),dev,mnt,FILE_CAP)?;
        if Some(id(&metadata))!=self.published_identity.get()||actual!=self.blob{return Err(stale());}
        if bytes!=self.blob||mode!=self.mode{return Err(stale());}
        if self.source.structural(false,c)?!=self.structure||self.source.raw_index()?!=self.raw{return Err(stale());}
        self.verify_durable(c)
    }
    pub(in crate::git) fn confirm(&mut self,q:OrdinaryRestoreConfirmQuery,c:Cancel)->Result<OrdinaryRestoreStatus>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0||!q.explicitly_confirmed||!q.explicitly_recheck_selected||self.phase!=P::BackedUp||self.attempted{return Err(bad());}
        let b=self.backup.as_ref().ok_or_else(stale)?;
        if q.receipt_digest!=b.receipt.digest.0||q.challenge!=b.challenge{return Err(bad());}
        // A matching explicit final confirmation is consumed even if fresh
        // evidence refuses it. A later retry requires a new review/backup.
        self.attempted=true;self.phase=P::Refused;self.message="确认已消耗；实际证据未通过则不再使用旧计划。".into();
        self.verify_durable(&c)?;self.verify_original(false,&c)?;
        // Persist an immutable one-shot attempt marker before any source lock
        // or publication. No recovery path consumes it as an execution permit.
        let mut attempt=b"GDRXATTEMPT\x01".to_vec();attempt.extend_from_slice(&self.plan.0);attempt.extend_from_slice(&b.receipt.digest.0);attempt.extend_from_slice(&h(&b.challenge).0);
        let spec=record_spec(Kind::Receipt,restore_key(b"attempt",&[&self.plan.0]),&attempt);
        self.message="确认已消耗；尚未证实发布，禁止重试。".into();
        put(&b.store,spec,attempt.clone(),&c)?;if read_record(&b.store,spec,&c)?!=attempt{return Err(stale());}
        self.attempt_record=Some(spec);
        let result=self.publish_once(&c);
        match result{
            Ok(Publication::Published)=>{
                if self.verify_published(&c).is_ok(){self.phase=P::Completed;self.readback=true;self.message="实际缺失文件恢复已读回；完整索引、固定 HEAD 和其他路径未修改。".into();}
                else {self.phase=P::Unknown;self.message="文件发布后读回未证实；保留备份和尝试记录，不重试。".into();}
            },
            Ok(Publication::Unknown)=>{self.phase=P::Unknown;self.message="发布或停止状态未知；保留备份和尝试记录，不重试。".into();},
            Ok(Publication::Rejected)|Err(_)=>{self.phase=P::Refused;self.message="发布前核验拒绝；不尝试再次执行。备份保留。".into();}
        }
        let b=self.backup.as_ref().ok_or_else(stale)?;
        let mut record=b"GDRXRESULT\x01".to_vec();record.extend_from_slice(&self.plan.0);record.push(self.phase as u8);record.extend_from_slice(&h(&self.blob).0);
        let spec=record_spec(Kind::Receipt,restore_key(b"result",&[&self.plan.0]),&record);
        if put(&b.store,spec,record.clone(),&c).and_then(|_|read_record(&b.store,spec,&c)).ok()!=Some(record){
            self.phase=P::Unknown;self.readback=false;self.message="结果记录未确认持久化；禁止重试，需人工核对实际文件与索引。".into();
        }else{self.result_record=Some(spec);}
        self.status(OrdinaryRestoreStatusQuery{tree_id:q.tree_id,plan_id:q.plan_id},c)
    }
    pub(in crate::git) fn status(&self,q:OrdinaryRestoreStatusQuery,c:Cancel)->Result<OrdinaryRestoreStatus>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0{return Err(bad());}
        let durable=self.backup.is_some()&&self.verify_durable(&c).is_ok();
        let records=self.backup.as_ref().is_some_and(|b|self.attempt_record.is_some_and(|r|read_record(&b.store,r,&c).is_ok())&&self.result_record.is_some_and(|r|read_record(&b.store,r,&c).is_ok()));
        let verified=self.readback&&durable&&records&&self.verify_published(&c).is_ok();
        let (phase,message)=if self.phase==P::Completed&&!verified{(P::Unknown,"原发布记录曾读回，但当前持久证据不可复核；禁止重试。".to_owned())}else{(self.phase,self.message.clone())};
        Ok(OrdinaryRestoreStatus{tree_id:q.tree_id,plan_id:q.plan_id,phase:phase as i32,durable_backup_verified:durable,
            readback_verified:verified,working_file_restored:verified&&self.phase==P::Completed,index_unchanged:verified,message})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn atomic_publish_never_replaces_late_occupied_leaf(){
        let d=tempfile::TempDir::new().unwrap();
        let p=Dir::open_ambient_dir(d.path(),ambient_authority()).unwrap();
        let fd=unsafe{libc::openat(p.as_raw_fd(),b".\0".as_ptr().cast(),libc::O_TMPFILE|libc::O_RDWR|libc::O_CLOEXEC,0o600)};
        assert!(fd>=0,"test filesystem must support anonymous inode");
        let mut file=unsafe{fs::File::from_raw_fd(fd)};
        file.write_all(b"candidate").unwrap();file.sync_all().unwrap();
        let leaf=CString::new("selected").unwrap();
        fs::write(d.path().join("selected"),b"external late arrival").unwrap();
        assert!(!link_new(&file,&p,&leaf).unwrap());
        assert_eq!(fs::read(d.path().join("selected")).unwrap(),b"external late arrival");
        assert_eq!(file.metadata().unwrap().nlink(),0);
        fs::remove_file(d.path().join("selected")).unwrap();
        std::os::unix::fs::symlink("elsewhere",d.path().join("selected")).unwrap();
        assert!(!link_new(&file,&p,&leaf).unwrap());
        assert_eq!(fs::read_link(d.path().join("selected")).unwrap(),Path::new("elsewhere"));
        fs::remove_file(d.path().join("selected")).unwrap();
        assert!(link_new(&file,&p,&leaf).unwrap());
        assert_eq!(fs::read(d.path().join("selected")).unwrap(),b"candidate");
        assert_eq!(file.metadata().unwrap().nlink(),1);
    }
}
