//! GD002 secondary operation: restore one selected staged regular entry to
//! its existing fixed HEAD blob, index only. Explicit raw selected read,
//! durable original index + staged blob + working file and one-shot native CAS.
use super::*;
use std::time::Instant;
use crate::{pb::{OrdinaryUnstageReviewQuery,OrdinaryUnstageReview,OrdinaryUnstageBackupQuery,OrdinaryUnstageBackup,
    OrdinaryUnstageConfirmQuery,OrdinaryUnstageStatusQuery,OrdinaryUnstageStatus,OrdinaryUnstagePhase as Phase},
    worktree_capture::LocalConfigObservation};

fn denied()->Failure{failure(ErrorCode::Unsupported,"实际取消暂存当前安装或严格固定 Git、文件与索引条件不受支持；未写入")}
fn stale()->Failure{failure(ErrorCode::StaleContext,"实际取消暂存源、索引、备份或计划变化；禁止使用旧确认")}
fn bad()->Failure{failure(ErrorCode::InvalidRequest,"实际取消暂存请求未通过明确选择或确认")}
const BACKUP_MAX:usize=INDEX_CAP+2*FILE_CAP+8192;
const LINE_BACKUP_MAX:usize=INDEX_CAP+4*FILE_CAP+8192;
const REVIEW_TTL:Duration=Duration::from_secs(600);
struct UnstageOriginal{structure:Key,raw:Vec<u8>,records:Vec<Record>,selected_oid:String,old:Vec<u8>,live:Vec<u8>,live_seal:ObservationSeal,live_mode:u32}
pub(in crate::git) struct UnstageSession{
    _scratch:tempfile::TempDir,native:Native,source:Source,original:UnstageOriginal,candidate_index:Vec<u8>,
    candidate_oid:String,candidate_bytes:Vec<u8>,candidate_mode:u32,plan:Key,attributes:AttributeAbsence,
    head_blob_oid:String,line_proof:Option<lines::LineProof>,
    config:LocalConfigObservation,started:Instant,backup:Option<Backup>,attempt_record:Option<RecordSpec>,
    result_record:Option<RecordSpec>,attempted:bool,phase:Phase,readback:bool,message:String,
}
fn matching_records(before:&[Record],after:&[Record],key:&[u8],oid:&str,mode:u32)->bool{
    before.len()==after.len()&&before.iter().zip(after).all(|(a,b)|
        a.path==b.path&&if a.path==key{b.oid==oid&&a.mode==mode&&b.mode==mode}else{a.bytes==b.bytes})
        &&before.iter().filter(|a|a.path==key).count()==1
}
fn native_hash(n:&Native,repo:&Path,bytes:&[u8],c:&Cancel)->Result<String>{
    line(&n.run(repo,&["hash-object","--no-filters","--stdin"],Some(bytes),c)?)
}
fn head_entry(n:&Native,repo:&Path,source:&Source,mode:u32,c:&Cancel)->Result<String>{
    let raw=n.run(repo,&["--literal-pathspecs","ls-tree","-z","--full-tree",&source.head,"--",&source.path_str],None,c)?;
    let prefix=format!("{mode:o} blob ");
    let data=raw.strip_prefix(prefix.as_bytes()).ok_or_else(denied)?;
    if data.len()!=source.oid_len+1+source.path.len()+1{return Err(denied());}
    let oid=std::str::from_utf8(&data[..source.oid_len]).map_err(|_|denied())?;
    if !is_oid(oid,source.oid_len)||data[source.oid_len]!=b'\t'||&data[source.oid_len+1..data.len()-1]!=source.path.as_slice()||data[data.len()-1]!=0{return Err(denied());}
    Ok(oid.into())
}
impl UnstageSession{
    pub(in crate::git) fn invalidate_review(&mut self){
        if matches!(self.phase,Phase::Reviewed|Phase::BackedUp){self.attempted=true;self.phase=Phase::Refused;self.message="新选择已使旧确认失效；保留已有备份。".into();}
    }
    pub(in crate::git) fn review(repo:Repository,identity:[Id;3],raw_head:String,exe:PathBuf,q:OrdinaryUnstageReviewQuery,c:Cancel)
        ->Result<(OrdinaryUnstageReview,Self)>{
        canceled_check(&c)?;
        if PIN.len()!=64{return Err(denied());}
        let source=Session::check_input(&repo,identity,&raw_head,&OrdinaryUntrackReviewQuery{
            tree_id:q.tree_id.clone(),path_key:q.path_key.clone(),explicitly_read_selected:q.explicitly_read_selected},&c)?;
        let temp=std::env::temp_dir().canonicalize().map_err(|_|denied())?;
        let mut builder=tempfile::Builder::new();builder.prefix("gitdock-ordinary-unstage-").rand_bytes(16).permissions(fs::Permissions::from_mode(0o700));
        if temp.starts_with(source.root()){return Err(denied());}
        let scratch=builder.tempdir_in(&temp).map_err(|_|failed())?;private_dir(scratch.path())?;
        if scratch.path().starts_with(source.root())||source.root().starts_with(scratch.path()){return Err(denied());}
        let native=Native::install(&exe,scratch.path())?;
        let structure=source.structural(false,&c)?;let raw=source.raw_index()?;
        let records=parse_index(&raw,source.oid_len)?;let record=records.iter().find(|r|r.path==source.path).ok_or_else(denied)?;
        let candidate_repo=scratch.path().join("candidate");Session::candidate_repo(&native,&candidate_repo,&source,&raw,&c)?;
        Session::verify_catalog(&native,&candidate_repo,&records,&c)?;
        let target_oid=head_entry(&native,&candidate_repo,&source,record.mode,&c)?;
        if target_oid==record.oid{return Err(failure(ErrorCode::InvalidRequest,"所选文件没有可取消暂存的原始内容差异；未写入"));}
        let old=native.run(&candidate_repo,&["cat-file","blob",&record.oid],None,&c)?;
        let target=native.run(&candidate_repo,&["cat-file","blob",&target_oid],None,&c)?;
        if old.len()>FILE_CAP||target.len()>FILE_CAP||native_hash(&native,&candidate_repo,&old,&c)?!=record.oid||
            native_hash(&native,&candidate_repo,&target,&c)?!=target_oid{return Err(stale());}
        let ids=records.iter().map(|r|r.oid.clone()).collect::<BTreeSet<_>>();
        let input=ids.iter().map(|v|format!("{v}\n")).collect::<String>();
        let expected=ids.iter().map(|v|format!("{v} blob\n")).collect::<String>();
        if native.run(&candidate_repo,&["cat-file","--batch-check=%(objectname) %(objecttype)"],Some(input.as_bytes()),&c)?!=expected.as_bytes(){return Err(denied());}
        let config=LocalConfigObservation::capture(&source.git(),&source.git(),&c)?;
        let attributes=AttributeAbsence::capture(source.root(),&source.git(),&source.git(),&source.path,&c)?;
        Session::verify_no_attrs(&native,&candidate_repo,&source,&attributes,&c)?;
        // Exact selected bytes are read only after explicit consent. They may
        // differ from both index and HEAD; independent edits must be preserved.
        let (live,live_seal,live_mode)=source.live(&attributes,&c)?;
        if (if live_mode==0o755{0o100755}else{0o100644})!=record.mode{return Err(denied());}
        let mode=record.mode;let selected_oid=record.oid.clone();
        let mut entry=format!("{mode:06o} {target_oid}\t").into_bytes();entry.extend_from_slice(&source.path);entry.push(0);
        native.run(&candidate_repo,&["update-index","-z","--index-info"],Some(&entry),&c)?;
        let candidate_index=private_read(&candidate_repo.join(".git/index"),INDEX_CAP)?;
        let after=parse_index(&candidate_index,source.oid_len)?;
        if !matching_records(&records,&after,&source.path,&target_oid,mode){return Err(stale());}
        Session::verify_catalog(&native,&candidate_repo,&after,&c)?;
        if native.run(&candidate_repo,&["cat-file","blob",&target_oid],None,&c)?!=target||source.raw_index()?!=raw||source.structural(false,&c)?!=structure{return Err(stale());}
        let (again,seal,again_mode)=source.live(&attributes,&c)?;
        if again!=live||seal!=live_seal||again_mode!=live_mode{return Err(stale());}
        config.recheck(&c)?;
        let plan=key(b"unstage-publish-plan",&[scratch.path().as_os_str().as_encoded_bytes(),&structure.0,&h(&raw).0,&h(&candidate_index).0,
            &h(&old).0,&h(&live).0,&h(&target).0,&source.path,source.head.as_bytes()]);
        let review=OrdinaryUnstageReview{tree_id:q.tree_id,path_key:source.path.clone(),display_path:path_display(&source.path),plan_id:plan.0.to_vec(),
            head_oid:source.head.clone(),index_oid:selected_oid.clone(),candidate_oid:target_oid.clone(),entries_before:records.len() as u32,
            entries_after:after.len() as u32,existing_head_blob_verified:true,candidate_verified:true,working_file_retained:true,
            independent_working_edits:live!=old};
        Ok((review,Self{_scratch:scratch,native,source,original:UnstageOriginal{structure,raw,records,selected_oid,old,live,live_seal,live_mode},
            candidate_index,candidate_oid:target_oid.clone(),candidate_bytes:target,candidate_mode:mode,plan,attributes,config,
            head_blob_oid:target_oid,line_proof:None,
            started:Instant::now(),backup:None,attempt_record:None,result_record:None,attempted:false,phase:Phase::Reviewed,readback:false,
            message:"严格实际取消暂存预检完成；尚未授权或写入索引。".into()}))
    }
    fn source_fingerprint(&self)->Key{
        key(b"unstage-publish-original",&[&self.original.structure.0,&h(&self.original.raw).0,&h(&self.original.old).0,&h(&self.original.live).0,
            &self.source.path,self.source.head.as_bytes(),self.original.selected_oid.as_bytes(),&self.original.live_mode.to_be_bytes()])
    }
    fn verify_candidate_object(&self,c:&Cancel)->Result<()>{
        let repo=self._scratch.path().join("candidate");
        if head_entry(&self.native,&repo,&self.source,self.candidate_mode,c)?!=self.head_blob_oid||
            self.native.run(&repo,&["cat-file","blob",&self.candidate_oid],None,c)?!=self.candidate_bytes||
            native_hash(&self.native,&repo,&self.candidate_bytes,c)?!=self.candidate_oid||
            private_read(&repo.join(".git/index"),INDEX_CAP)?!=self.candidate_index{return Err(stale());}
        if let Some(proof)=&self.line_proof{
            let head=self.native.run(&repo,&["cat-file","blob",&self.head_blob_oid],None,c)?;
            if native_hash(&self.native,&repo,&head,c)?!=self.head_blob_oid{return Err(stale());}
            proof.recompute(&self.original.old,&head,self.candidate_mode,&self.candidate_bytes,c)?;
        }else if self.candidate_oid!=self.head_blob_oid{return Err(stale());}
        let parsed=parse_index(&self.candidate_index,self.source.oid_len)?;
        if !matching_records(&self.original.records,&parsed,&self.source.path,&self.candidate_oid,self.candidate_mode){return Err(stale());}
        Session::verify_catalog(&self.native,&repo,&parsed,c)
    }
    fn verify_original(&self,allow_locks:bool,c:&Cancel)->Result<()>{
        self.native.attest()?;canceled_check(c)?;if self.started.elapsed()>=REVIEW_TTL{return Err(stale());}
        if self.source.structural(allow_locks,c)?!=self.original.structure||self.source.raw_index()?!=self.original.raw{return Err(stale());}
        self.config.recheck(c)?;
        let (bytes,seal,mode)=self.source.live(&self.attributes,c)?;
        if bytes!=self.original.live||seal!=self.original.live_seal||mode!=self.original.live_mode{return Err(stale());}
        self.verify_candidate_object(c)?;
        if self.native.run(&self._scratch.path().join("candidate"),&["cat-file","blob",&self.original.selected_oid],None,c)?!=self.original.old{return Err(stale());}
        if self.source.structural(allow_locks,c)?!=self.original.structure||self.source.raw_index()?!=self.original.raw{return Err(stale());}
        self.config.recheck(c)
    }
    fn backup_bytes(&self)->Vec<u8>{
        let mut b=if self.line_proof.is_some(){b"GDULBACK\x01"}else{b"GDUSBACK\x01"}.to_vec();
        for v in [&self.plan.0[..],&self.source_fingerprint().0,&self.source.path,self.source.head.as_bytes(),self.original.selected_oid.as_bytes(),
            &self.original.live_mode.to_be_bytes(),&self.original.raw,&self.original.old,&self.original.live]{field(&mut b,v);}
        if let Some(proof)=&self.line_proof{
            for v in [self.head_blob_oid.as_bytes(),self.candidate_oid.as_bytes(),proof.anchor_bytes().as_slice(),proof.head(),&self.candidate_bytes]{field(&mut b,v);}
        }
        b
    }
    fn verify_backup_bytes(&self,bytes:&[u8],independent:bool,c:&Cancel)->Result<()>{
        let (max,magic)=if self.line_proof.is_some(){(LINE_BACKUP_MAX,b"GDULBACK\x01")}else{(BACKUP_MAX,b"GDUSBACK\x01")};
        if bytes.len()>max{return Err(limited());}let mut data=bytes.strip_prefix(magic).ok_or_else(stale)?;
        if get(&mut data,32)?!=self.plan.0||get(&mut data,32)?!=self.source_fingerprint().0||get(&mut data,512)?!=self.source.path||
            get(&mut data,64)?!=self.source.head.as_bytes()||get(&mut data,64)?!=self.original.selected_oid.as_bytes()||
            get(&mut data,4)?!=self.original.live_mode.to_be_bytes(){return Err(stale());}
        let raw=get(&mut data,INDEX_CAP)?;let old=get(&mut data,FILE_CAP)?;let live=get(&mut data,FILE_CAP)?;
        if raw!=self.original.raw||old!=self.original.old||live!=self.original.live{return Err(stale());}
        let line_content=if let Some(proof)=&self.line_proof{
            if get(&mut data,64)?!=self.head_blob_oid.as_bytes()||get(&mut data,64)?!=self.candidate_oid.as_bytes()||
                get(&mut data,2048)?!=proof.anchor_bytes(){return Err(stale());}
            let head=get(&mut data,FILE_CAP)?;let candidate=get(&mut data,FILE_CAP)?;
            if head!=proof.head()||candidate!=self.candidate_bytes{return Err(stale());}
            proof.recompute(old,head,self.candidate_mode,candidate,c)?;
            Some((head,candidate))
        }else{None};
        if !data.is_empty(){return Err(stale());}
        let parsed=parse_index(raw,self.source.oid_len)?;
        if parsed.len()!=self.original.records.len()||parsed.iter().zip(&self.original.records).any(|(a,b)|a.bytes!=b.bytes){return Err(stale());}
        if independent{
            let verify=self._scratch.path().join("verify-backup");self.native.init(&verify,&self.source.format,c)?;
            write_new(&verify.join(".git/index"),raw,0o600)?;let old_path=verify.join("verified-index-blob");let live_path=verify.join("verified-live-file");
            write_new(&old_path,old,0o600)?;write_new(&live_path,live,self.original.live_mode)?;
            if private_read(&verify.join(".git/index"),INDEX_CAP)?!=raw||private_read(&old_path,FILE_CAP)?!=old||private_read(&live_path,FILE_CAP)?!=live{return Err(stale());}
            Session::verify_catalog(&self.native,&verify,&parsed,c)?;
            if native_hash(&self.native,&verify,old,c)?!=self.original.selected_oid{return Err(stale());}
            if let Some((head,candidate))=line_content{
                if native_hash(&self.native,&verify,head,c)?!=self.head_blob_oid||native_hash(&self.native,&verify,candidate,c)?!=self.candidate_oid{return Err(stale());}
            }
        }
        Ok(())
    }
    pub(in crate::git) fn backup(&mut self,q:OrdinaryUnstageBackupQuery,c:Cancel)->Result<OrdinaryUnstageBackup>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0||!q.explicitly_create_backup||!q.explicitly_recheck_selected||
            self.phase!=Phase::Reviewed||self.backup.is_some()||self.attempted{return Err(bad());}
        self.verify_original(false,&c)?;
        let vault=PathBuf::from(&q.vault_directory);
        if !vault.is_absolute()||vault.canonicalize().map_err(|_|stale())?!=vault||vault.starts_with(self.source.root())||
            self.source.root().starts_with(&vault)||vault.starts_with(self._scratch.path())||self._scratch.path().starts_with(&vault){return Err(denied());}
        private_dir(&vault)?;
        if fs::read_dir(&vault).map_err(|_|stale())?.next().is_some(){return Err(failure(ErrorCode::InvalidRequest,"请选择空的私有 0700 备份目录；不覆盖已有记录"));}
        let store=Store::create(&vault,&[self.source.root(),self._scratch.path()]).map_err(|_|stale())?;
        let bytes=self.backup_bytes();let backup=record_spec(Kind::Backup,key(b"unstage-publish-backup",&[&self.plan.0]),&bytes);
        put(&store,backup,bytes,&c)?;
        let durable=read_record(&store,backup,&c)?;self.verify_backup_bytes(&durable,true,&c)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|failed())?;
        let mut receipt_bytes=if self.line_proof.is_some(){b"GDULRECEIPT\x01"}else{b"GDUSRECEIPT\x01"}.to_vec();
        for v in [&self.plan.0[..],&self.source_fingerprint().0,&h(&self.original.raw).0,&h(&self.candidate_index).0,&backup.id.0,&backup.digest.0,&store.registration().0,&h(&challenge).0]{
            receipt_bytes.extend_from_slice(v);
        }
        let receipt=record_spec(Kind::Receipt,key(b"unstage-publish-receipt",&[&self.plan.0]),&receipt_bytes);
        put(&store,receipt,receipt_bytes.clone(),&c)?;
        if read_record(&store,receipt,&c)?!=receipt_bytes{return Err(stale());}
        self.verify_original(false,&c)?;
        let relative=backup_path(backup);let receipt_relative=receipt_path(receipt);
        self.phase=Phase::BackedUp;self.message="原始索引、原暂存 blob、所选工作文件已独立备份并核对；尚未授权写入。".into();
        self.backup=Some(Backup{store,backup,receipt,receipt_bytes,challenge});
        Ok(OrdinaryUnstageBackup{tree_id:q.tree_id,plan_id:self.plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),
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
        let check=(||{self.verify_original(true,c)?;self.verify_durable(c)?;self.native.attest()?;tx(pinned.verify())?;canceled_check(c)})();
        if let Err(e)=check{rt.block_on(pinned.abort());return Err(e);}
        // Existing native gate checks the pinned expected-old index, HEAD
        // and branch lock again immediately before writing/renaming index.lock.
        let outcome=rt.block_on(pinned.publish(&self.candidate_index,h(&self.candidate_index).0));
        drop(lease);Ok(outcome)
    }
    fn verify_published(&self,c:&Cancel)->Result<()>{
        if self.source.structural(false,c)?!=self.original.structure||self.source.raw_index()?!=self.candidate_index{return Err(stale());}
        let (live,seal,mode)=self.source.live(&self.attributes,c)?;
        if live!=self.original.live||seal!=self.original.live_seal||mode!=self.original.live_mode{return Err(stale());}
        if self.source.structural(false,c)?!=self.original.structure||self.source.raw_index()?!=self.candidate_index{return Err(stale());}
        self.config.recheck(c)?;self.verify_candidate_object(c)?;self.verify_durable(c)?;Ok(())
    }
    pub(in crate::git) fn confirm(&mut self,q:OrdinaryUnstageConfirmQuery,c:Cancel)->Result<OrdinaryUnstageStatus>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0||!q.explicitly_confirmed||!q.explicitly_recheck_selected||self.phase!=Phase::BackedUp||self.attempted{return Err(bad());}
        let b=self.backup.as_ref().ok_or_else(stale)?;
        if q.receipt_digest!=b.receipt.digest.0||q.challenge!=b.challenge{return Err(bad());}
        // A matching explicit final confirmation is consumed even if fresh
        // evidence refuses it. A later retry requires a new review/backup.
        self.attempted=true;self.phase=Phase::Refused;self.message="确认已消耗；实际证据未通过则不再使用旧计划。".into();
        self.verify_durable(&c)?;self.verify_original(false,&c)?;
        // Persist an immutable one-shot attempt marker before any source lock
        // or publication. No recovery path consumes it as an execution permit.
        let mut attempt=if self.line_proof.is_some(){b"GDULATTEMPT\x01"}else{b"GDUSATTEMPT\x01"}.to_vec();attempt.extend_from_slice(&self.plan.0);attempt.extend_from_slice(&b.receipt.digest.0);attempt.extend_from_slice(&h(&b.challenge).0);
        let spec=record_spec(Kind::Receipt,key(b"unstage-publish-attempt",&[&self.plan.0]),&attempt);
        self.message="确认已消耗；尚未证实发布，禁止重试。".into();
        put(&b.store,spec,attempt.clone(),&c)?;if read_record(&b.store,spec,&c)?!=attempt{return Err(stale());}
        self.attempt_record=Some(spec);
        let result=self.publish_once(&c);
        match result{
            Ok(Publication::Published)=>{
                if self.verify_published(&c).is_ok(){self.phase=Phase::Completed;self.readback=true;self.message=if self.line_proof.is_some(){"实际索引所选行取消暂存已读回；未选暂存内容、工作文件、HEAD 与其他索引记录未改变。"}else{"实际索引所选文件取消暂存已读回；工作文件、固定 HEAD 和其他索引记录未改变。"}.into();}
                else {self.phase=Phase::Unknown;self.message="索引发布后读回未证实；保留备份和尝试记录，不重试。".into();}
            },
            Ok(Publication::Unknown)=>{self.phase=Phase::Unknown;self.message="发布或停止状态未知；保留备份和尝试记录，不重试。".into();},
            Ok(Publication::Rejected)|Err(_)=>{self.phase=Phase::Refused;self.message="发布前核验拒绝；不尝试再次执行。备份保留。".into();}
        }
        let b=self.backup.as_ref().ok_or_else(stale)?;
        let mut record=if self.line_proof.is_some(){b"GDULRESULT\x01"}else{b"GDUSRESULT\x01"}.to_vec();record.extend_from_slice(&self.plan.0);record.push(self.phase as u8);record.extend_from_slice(&h(&self.candidate_index).0);
        let spec=record_spec(Kind::Receipt,key(b"unstage-publish-result",&[&self.plan.0]),&record);
        if put(&b.store,spec,record.clone(),&c).and_then(|_|read_record(&b.store,spec,&c)).ok()!=Some(record){
            self.phase=Phase::Unknown;self.readback=false;self.message="结果记录未确认持久化；禁止重试，需人工核对实际索引。".into();
        }else{self.result_record=Some(spec);}
        self.status(OrdinaryUnstageStatusQuery{tree_id:q.tree_id,plan_id:q.plan_id},c)
    }
    pub(in crate::git) fn status(&self,q:OrdinaryUnstageStatusQuery,c:Cancel)->Result<OrdinaryUnstageStatus>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0{return Err(bad());}
        let durable=self.backup.is_some()&&self.verify_durable(&c).is_ok();
        let records=self.backup.as_ref().is_some_and(|b|self.attempt_record.is_some_and(|r|read_record(&b.store,r,&c).is_ok())&&self.result_record.is_some_and(|r|read_record(&b.store,r,&c).is_ok()));
        let verified=self.readback&&durable&&records&&self.verify_published(&c).is_ok();
        let (phase,message)=if self.phase==Phase::Completed&&!verified{(Phase::Unknown,"原发布记录曾读回，但当前持久证据不可复核；禁止重试。".to_owned())}else{(self.phase,self.message.clone())};
        Ok(OrdinaryUnstageStatus{tree_id:q.tree_id,plan_id:q.plan_id,phase:phase as i32,durable_backup_verified:durable,
            verified_candidate_oid:if verified{self.candidate_oid.clone()}else{String::new()},readback_verified:verified,working_file_retained:verified&&self.phase==Phase::Completed,index_only:true,message})
    }
}

mod lines;
pub(in crate::git) use lines::LineSession;
