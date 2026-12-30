//! Strict ordinary selected-line index publication. Child of the narrow
//! ordinary untrack safety adapter; reuses its exact source/CLI/vault proofs,
//! not its raw-equality business rule. No new source object is created.
use super::*;
pub(super) mod loose;
mod unborn;
pub(in crate::git) use unborn::UnbornPreviewPlan;
use unborn::UnbornRules;
use crate::first_commit_cli::PreparedUnbornStage;
use loose::{NewLoose,PublishedLoose};
use crate::{pb::{OrdinaryStagePublicationReview,OrdinaryStagePublicationBackupQuery,OrdinaryStagePublicationBackup,
    OrdinaryStagePublicationConfirmQuery,OrdinaryStagePublicationStatusQuery,OrdinaryStagePublicationStatus,
    OrdinaryStagePublicationPhase as Phase,OrdinaryStageBuildQuery},
    selection::{self,Blob,EditId,Side,DisplayKind},git::ordinary_raw::{StagePlan,stage_binding},
    worktree_capture::LocalConfigObservation};

fn denied()->Failure{failure(ErrorCode::Unsupported,"实际分块暂存不符合严格固定 Git/源对象/索引条件；未写入")}
fn stale()->Failure{failure(ErrorCode::StaleContext,"实际分块暂存源、索引、备份或计划变化；禁止使用旧确认")}
fn bad()->Failure{failure(ErrorCode::InvalidRequest,"实际分块暂存请求未通过明确选择或确认")}
const BACKUP_MAX:usize=INDEX_CAP+3*FILE_CAP+8192;
const REVIEW_TTL:Duration=Duration::from_secs(600);

struct StageOriginal{structure:Key,raw:Vec<u8>,records:Vec<Record>,selected_oid:String,old:Vec<u8>,live:Vec<u8>,live_seal:ObservationSeal,live_mode:u32,unborn_index:Option<Option<Id>>}
pub(in crate::git) struct StageSession {
    _scratch:tempfile::TempDir,native:Native,source:Source,original:StageOriginal,candidate_index:Vec<u8>,
    candidate_oid:String,candidate_bytes:Vec<u8>,candidate_mode:u32,plan:Key,attributes:AttributeAbsence,
    config:LocalConfigObservation,started:Instant,backup:Option<Backup>,attempt_record:Option<RecordSpec>,
    new_loose:Option<NewLoose>,published_loose:Option<PublishedLoose>,object_may_exist:bool,
    result_record:Option<RecordSpec>,attempted:bool,phase:Phase,readback:bool,message:String,
    unborn_rules:Option<UnbornRules>,published_index_identity:Option<Id>,
}
fn matching_records(before:&[Record],after:&[Record],key:&[u8],oid:&str,mode:u32)->bool{
    before.len()==after.len()&&before.iter().zip(after).all(|(a,b)|
        a.path==b.path&&if a.path==key{b.oid==oid&&a.mode==mode&&b.mode==mode}else{a.bytes==b.bytes})
        &&before.iter().filter(|a|a.path==key).count()==1
}
fn stage_records(before:&[Record],after:&[Record],key:&[u8],oid:&str,mode:u32,unborn:bool)->bool{
    if !unborn{return matching_records(before,after,key,oid,mode);}
    if before.iter().any(|r|r.path==key)||after.len()!=before.len()+1||after.iter().filter(|r|r.path==key&&r.oid==oid&&r.mode==mode).count()!=1{return false;}
    before.iter().zip(after.iter().filter(|r|r.path!=key)).all(|(a,b)|a.path==b.path&&a.bytes==b.bytes)
}
enum StageRefPin<'a>{Born(PreparedStage<'a>),Unborn(PreparedUnbornStage<'a>)}
impl<'a> StageRefPin<'a>{
    fn verify(&self)->crate::index_transaction::Result<()>{match self{Self::Born(p)=>p.verify(),Self::Unborn(p)=>p.verify()}}
    async fn abort(self){match self{Self::Born(p)=>p.abort().await,Self::Unborn(p)=>p.abort().await}}
    async fn publish(self,bytes:&[u8],expected:[u8;32])->Publication{match self{Self::Born(p)=>p.publish(bytes,expected).await,Self::Unborn(p)=>p.publish(bytes,expected).await}}
}
fn native_hash(n:&Native,repo:&Path,bytes:&[u8],c:&Cancel)->Result<String>{
    line(&n.run(repo,&["hash-object","--no-filters","--stdin"],Some(bytes),c)?)
}
impl StageSession{
    pub(in crate::git) fn is_audited_hook_stage(&self)->bool{self.source.audited_hook.is_some()}
    pub(in crate::git) fn is_unborn_removal(&self)->bool{self.source.head.is_empty()&&!self.original.selected_oid.is_empty()}

    pub(in crate::git) fn review(repo:Repository,identity:[Id;3],raw_head:String,exe:PathBuf,
        original_plan:Arc<StagePlan>,build:OrdinaryStageBuildQuery,allow_new:bool,c:Cancel)
        ->Result<(OrdinaryStagePublicationReview,Self)>{
        canceled_check(&c)?;
        if PIN.len()!=64||original_plan.started.elapsed()>=WORKTREE_PREVIEW_TTL{return Err(denied());}
        let selection=build.selection.as_ref().ok_or_else(bad)?;
        if selection!=&original_plan.selection||build.session_id!=original_plan.id||build.total_rows as usize!=original_plan.total||
            !build.confirm_private_candidate||build.selected.is_empty()||build.selected.len()>original_plan.total||
            original_plan.seal.identity!=identity||original_plan.seal.mode!=RawModeEvidence::VerifiedUnix{return Err(stale());}
        let source=Session::check_input(&repo,identity,&raw_head,&OrdinaryUntrackReviewQuery{
            tree_id:selection.tree_id.clone(),path_key:selection.path_key.clone(),explicitly_read_selected:true},&c)?;
        let temp=std::env::temp_dir().canonicalize().map_err(|_|denied())?;
        let mut builder=tempfile::Builder::new();builder.prefix("gitdock-ordinary-stage-publish-").rand_bytes(16).permissions(fs::Permissions::from_mode(0o700));
        if temp.starts_with(source.root()){return Err(denied());}
        let scratch=builder.tempdir_in(&temp).map_err(|_|failed())?;private_dir(scratch.path())?;
        if scratch.path().starts_with(source.root())||source.root().starts_with(scratch.path()){return Err(denied());}
        let native=Native::install(&exe,scratch.path())?;
        let structure=source.structural(false,&c)?;let raw=source.raw_index()?;
        if source.ensure_open()?.3!=original_plan.seal.live_mount||h(&raw).0!=original_plan.index_digest{return Err(stale());}
        let records=parse_index(&raw,source.oid_len)?;let record=records.iter().find(|r|r.path==source.path).ok_or_else(denied)?;
        if record.oid!=original_plan.seal.index_oid{return Err(stale());}
        let candidate_repo=scratch.path().join("candidate");Session::candidate_repo(&native,&candidate_repo,&source,&raw,&c)?;
        Session::verify_catalog(&native,&candidate_repo,&records,&c)?;
        // First strict profile: selected original index entry matches fixed
        // HEAD. The ordinary private candidate is broader, but not a write.
        let old=Session::verify_selected_blob(&native,&candidate_repo,&source,record,&c)?;
        let ids=records.iter().map(|r|r.oid.clone()).collect::<BTreeSet<_>>();
        let input=ids.iter().map(|v|format!("{v}\n")).collect::<String>();
        let expected=ids.iter().map(|v|format!("{v} blob\n")).collect::<String>();
        if native.run(&candidate_repo,&["cat-file","--batch-check=%(objectname) %(objecttype)"],Some(input.as_bytes()),&c)?!=expected.as_bytes(){return Err(denied());}
        let config=LocalConfigObservation::capture(&source.git(),&source.git(),&c)?;
        let attributes=AttributeAbsence::capture(source.root(),&source.git(),&source.git(),&source.path,&c)?;
        if config.seal()!=original_plan.seal.config||attributes.seal()!=original_plan.seal.attributes{return Err(stale());}
        Session::verify_no_attrs(&native,&candidate_repo,&source,&attributes,&c)?;
        let (live,live_seal,live_mode)=source.live(&attributes,&c)?;
        if live_seal!=original_plan.seal.live||(if live_mode==0o755{0o100755}else{0o100644})!=record.mode{return Err(stale());}
        let binding=stage_binding(selection,build.session_id);
        let a=Blob::Regular{mode:record.mode,bytes:old.clone()};let b=Blob::Regular{mode:record.mode,bytes:live.clone()};
        let snap=selection::Snapshot::from_raw(binding.clone(),a.clone(),b.clone(),||*c.borrow()).map_err(|_|stale())?;
        let page=snap.preview(&binding,0,200).map_err(|_|stale())?;
        if page.total_edits!=original_plan.total||page.next_offset!=page.total_edits{return Err(stale());}
        let edits=build.selected.iter().map(|e|EditId{hunk:e.hunk,side:if e.added{Side::Add}else{Side::Remove},ordinal:e.ordinal}).collect::<Vec<_>>();
        // Same exact selection guards as the private candidate. Whole-file
        // private-key masking remains ineligible; no hidden binary/truncated
        // row authorization, and consent required precisely when masked.
        if [&old,&live].iter().any(|bytes|bytes.windows(b"private key".len()).any(|w|w.eq_ignore_ascii_case(b"private key"))){return Err(denied());}
        if build.confirm_masked_rows&&(std::str::from_utf8(&old).is_err()||std::str::from_utf8(&live).is_err()){return Err(denied());}
        let mut masked=false;
        for edit in &edits{
            let row=page.lines.iter().find(|r|&r.id==edit).ok_or_else(bad)?;
            if row.truncated||row.kind==DisplayKind::NonUtf8{return Err(denied());}
            masked|=row.kind==DisplayKind::Masked;
        }
        if masked&&!build.confirm_masked_rows{return Err(failure(ErrorCode::TrustRequired,"实际暂存预检的所选行含遮盖内容，须单独确认原字节"));}
        if !masked&&build.confirm_masked_rows{return Err(bad());}

        let computed=snap.plan(&binding,&a,&b,&edits).map_err(|_|stale())?;
        let Blob::Regular{mode,bytes}=computed.result else{return Err(denied());};
        if bytes.len()>FILE_CAP||mode!=record.mode{return Err(stale());}
        let candidate_oid=native_hash(&native,&candidate_repo,&bytes,&c)?;
        if !is_oid(&candidate_oid,source.oid_len){return Err(stale());}
        let unselected=(page.total_edits-edits.len()) as u32;
        // Source-only native check BEFORE any private object write. Missing
        // objects require explicit separate review consent; a native loose
        // object is then generated and verified only in the private repo.
        let check=native.run(&candidate_repo,&["cat-file","--batch-check=%(objectname) %(objecttype)"],Some(format!("{candidate_oid}\n").as_bytes()),&c)?;
        let new_loose=if check==format!("{candidate_oid} blob\n").as_bytes(){
            if native.run(&candidate_repo,&["cat-file","blob",&candidate_oid],None,&c)?!=bytes{return Err(stale());}None
        }else if check==format!("{candidate_oid} missing\n").as_bytes(){
            if !allow_new{return Err(failure(ErrorCode::Unsupported,"候选 blob 尚不存在；未授权独立新对象预检，不写入源"));}
            Some(NewLoose::prepare(&native,&source,&candidate_repo,scratch.path(),&candidate_oid,&bytes,&c)?)
        }else{return Err(denied());};
        let mut entry=format!("{mode:06o} {}\t",candidate_oid).into_bytes();entry.extend_from_slice(&source.path);entry.push(0);
        native.run(&candidate_repo,&["update-index","-z","--index-info"],Some(&entry),&c)?;
        let candidate_index=private_read(&candidate_repo.join(".git/index"),INDEX_CAP)?;
        let after=parse_index(&candidate_index,source.oid_len)?;
        if !matching_records(&records,&after,&source.path,&candidate_oid,mode){return Err(stale());}
        Session::verify_catalog(&native,&candidate_repo,&after,&c)?;
        if native.run(&candidate_repo,&["cat-file","blob",&candidate_oid],None,&c)?!=bytes{return Err(stale());}
        if source.raw_index()?!=raw||source.structural(false,&c)?!=structure{return Err(stale());}
        let (again,seal,again_mode)=source.live(&attributes,&c)?;
        if again!=live||seal!=live_seal||again_mode!=live_mode{return Err(stale());}
        config.recheck(&c)?;if original_plan.started.elapsed()>=WORKTREE_PREVIEW_TTL{return Err(stale());}
        let selected_oid=record.oid.clone();
        let mut ids_bytes=Vec::new();for e in &edits{ids_bytes.extend_from_slice(&e.hunk.to_be_bytes());ids_bytes.push((e.side==Side::Add) as u8);ids_bytes.extend_from_slice(&e.ordinal.to_be_bytes());}
        let loose_identity=new_loose.as_ref().map(NewLoose::identity_bytes).unwrap_or_default();
        let plan=key(b"stage-publish-plan",&[scratch.path().as_os_str().as_encoded_bytes(),&structure.0,&h(&raw).0,
            &h(&candidate_index).0,&h(&old).0,&h(&live).0,&h(&bytes).0,&source.path,source.head.as_bytes(),&ids_bytes,&loose_identity]);
        let review=OrdinaryStagePublicationReview{selection:Some(selection.clone()),session_id:build.session_id,plan_id:plan.0.to_vec(),
            head_oid:source.head.clone(),old_index_oid:selected_oid.clone(),candidate_oid:candidate_oid.clone(),
            selected_edits:edits.len() as u32,unselected_edits:unselected,source_candidate_exists:new_loose.is_none(),private_index_verified:true,raw_only:true,new_blob_required:new_loose.is_some()};
        Ok((review,Self{_scratch:scratch,native,source,original:StageOriginal{structure,raw,records,selected_oid,old,live,live_seal,live_mode,unborn_index:None},
            candidate_index,candidate_oid:candidate_oid,candidate_bytes:bytes,candidate_mode:mode,plan,attributes,config,
            started:Instant::now(),backup:None,attempt_record:None,result_record:None,attempted:false,
            new_loose,published_loose:None,object_may_exist:false,phase:Phase::Reviewed,readback:false,
            message:"严格实际暂存预检完成；仍未授权或写入索引。".into(),unborn_rules:None,published_index_identity:None}))
    }
    fn source_fingerprint(&self)->Key{
        if let Some(id)=self.original.unborn_index{
            let mut extra=vec![id.is_some() as u8];if let Some((dev,ino))=id{extra.extend(dev.to_be_bytes());extra.extend(ino.to_be_bytes());}
            if let Some(rules)=&self.unborn_rules{extra.extend(rules.key.0);}
            let original=key(b"unborn-stage-publish-original",&[&self.original.structure.0,&h(&self.original.raw).0,&h(&self.original.live).0,
                &self.source.path,&self.original.live_mode.to_be_bytes(),&extra]);
            return if self.is_unborn_removal(){key(b"unborn-unstage-publish-original",&[&original.0,self.original.selected_oid.as_bytes(),&h(&self.original.old).0])}else{original};
        }
        key(b"stage-publish-original",&[&self.original.structure.0,&h(&self.original.raw).0,&h(&self.original.old).0,&h(&self.original.live).0,
            &self.source.path,self.source.head.as_bytes(),self.original.selected_oid.as_bytes(),&self.original.live_mode.to_be_bytes()])
    }
    fn verify_candidate_object(&self,c:&Cancel)->Result<()>{
        let repo=self._scratch.path().join("candidate");
        if self.native.run(&repo,&["cat-file","blob",&self.candidate_oid],None,c)?!=self.candidate_bytes||
            native_hash(&self.native,&repo,&self.candidate_bytes,c)?!=self.candidate_oid||
            private_read(&repo.join(".git/index"),INDEX_CAP)?!=self.candidate_index{return Err(stale());}
        let parsed=if self.source.head.is_empty(){unborn::records(&self.candidate_index,self.source.oid_len)?}else{parse_index(&self.candidate_index,self.source.oid_len)?};
        if !stage_records(&self.original.records,&parsed,&self.source.path,&self.candidate_oid,self.candidate_mode,self.source.head.is_empty()&&!self.is_unborn_removal()){return Err(stale());}
        Session::verify_catalog(&self.native,&repo,&parsed,c)
    }
    fn verify_object_phase(&self,c:&Cancel)->Result<()>{
        if let Some(new)=&self.new_loose{
            if self.published_loose.is_some(){new.verify_source(&self.native,&self.candidate_bytes,c)?;}
            else{new.check_absent(&self.native,&self.source,&self._scratch.path().join("candidate"),c)?;}
        }Ok(())
    }
    fn verify_structure(&self,locks:bool,c:&Cancel)->Result<()>{
        if self.source.structural_loose(locks,self.published_loose.as_ref(),c)?!=self.original.structure{return Err(stale());}Ok(())
    }
    fn selected_live(&self,c:&Cancel)->Result<(Vec<u8>,ObservationSeal,u32)>{
        if let Some(rules)=&self.unborn_rules{return rules.selected_live(&self.attributes,c);}
        self.source.live(&self.attributes,c)
    }
    fn verify_original(&self,allow_locks:bool,c:&Cancel)->Result<()>{
        self.native.attest()?;canceled_check(c)?;if self.started.elapsed()>=REVIEW_TTL{return Err(stale());}
        self.verify_structure(allow_locks,c)?;if self.source.raw_index()?!=self.original.raw{return Err(stale());}
        if let Some(id)=self.original.unborn_index{if self.source.unborn_index_identity()?!=id{return Err(stale());}}
        if let Some(rules)=&self.unborn_rules{rules.recheck(c)?;}
        self.config.recheck(c)?;
        let (bytes,seal,mode)=self.selected_live(c)?;
        if bytes!=self.original.live||seal!=self.original.live_seal||mode!=self.original.live_mode{return Err(stale());}
        if self.is_unborn_removal(){let private=self._scratch.path().join("candidate");if self.native.run(&private,&["cat-file","blob",&self.original.selected_oid],None,c)?!=self.original.old||native_hash(&self.native,&private,&self.original.old,c)?!=self.original.selected_oid{return Err(stale());}}
        self.verify_candidate_object(c)?;self.verify_object_phase(c)?;
        self.verify_structure(allow_locks,c)?;if self.source.raw_index()?!=self.original.raw{return Err(stale());}
        if let Some(id)=self.original.unborn_index{if self.source.unborn_index_identity()?!=id{return Err(stale());}}
        if let Some(rules)=&self.unborn_rules{rules.recheck(c)?;}
        self.config.recheck(c)
    }
    fn backup_bytes(&self)->Vec<u8>{
        let mut b=b"GDSPBACK\x02".to_vec();
        for v in [&self.plan.0[..],&self.source_fingerprint().0,&self.source.path,self.source.head.as_bytes(),self.original.selected_oid.as_bytes(),
            &self.original.live_mode.to_be_bytes(),&self.original.raw,&self.original.old,&self.original.live,&self.candidate_bytes]{field(&mut b,v);}
        field(&mut b,&self.new_loose.as_ref().map(NewLoose::identity_bytes).unwrap_or_default());
        b
    }
    fn verify_backup_bytes(&self,bytes:&[u8],independent:bool,c:&Cancel)->Result<()>{
        if bytes.len()>BACKUP_MAX{return Err(limited());}let mut data=bytes.strip_prefix(b"GDSPBACK\x02").ok_or_else(stale)?;
        if get(&mut data,32)?!=self.plan.0||get(&mut data,32)?!=self.source_fingerprint().0||get(&mut data,512)?!=self.source.path||
            get(&mut data,64)?!=self.source.head.as_bytes()||get(&mut data,64)?!=self.original.selected_oid.as_bytes()||
            get(&mut data,4)?!=self.original.live_mode.to_be_bytes(){return Err(stale());}
        let raw=get(&mut data,INDEX_CAP)?;let old=get(&mut data,FILE_CAP)?;let live=get(&mut data,FILE_CAP)?;
        let candidate=get(&mut data,FILE_CAP)?;let loose=get(&mut data,512)?;
        if !data.is_empty()||raw!=self.original.raw||old!=self.original.old||live!=self.original.live||candidate!=self.candidate_bytes||
            loose!=self.new_loose.as_ref().map(NewLoose::identity_bytes).unwrap_or_default(){return Err(stale());}
        let parsed=if self.source.head.is_empty(){unborn::records(raw,self.source.oid_len)?}else{parse_index(raw,self.source.oid_len)?};
        if parsed.len()!=self.original.records.len()||parsed.iter().zip(&self.original.records).any(|(a,b)|a.bytes!=b.bytes){return Err(stale());}
        if independent{
            let verify=self._scratch.path().join("verify-backup");self.native.init(&verify,&self.source.format,c)?;
            if !raw.is_empty(){write_new(&verify.join(".git/index"),raw,0o600)?;}
            let old_path=verify.join("verified-index-blob");let live_path=verify.join("verified-live-file");
            write_new(&old_path,old,0o600)?;write_new(&live_path,live,self.original.live_mode)?;
            if (if raw.is_empty(){verify.join(".git/index").exists()}else{private_read(&verify.join(".git/index"),INDEX_CAP)?!=raw})||
                private_read(&old_path,FILE_CAP)?!=old||private_read(&live_path,FILE_CAP)?!=live{return Err(stale());}
            Session::verify_catalog(&self.native,&verify,&parsed,c)?;
            if (if self.source.head.is_empty()&&!self.is_unborn_removal(){!old.is_empty()||!self.original.selected_oid.is_empty()}else{native_hash(&self.native,&verify,old,c)?!=self.original.selected_oid})||
                native_hash(&self.native,&verify,candidate,c)?!=self.candidate_oid{return Err(stale());}
        }
        Ok(())
    }
    pub(in crate::git) fn backup(&mut self,q:OrdinaryStagePublicationBackupQuery,c:Cancel)->Result<OrdinaryStagePublicationBackup>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0||!q.explicitly_create_backup||!q.explicitly_recheck_selected||
            self.phase!=Phase::Reviewed||self.backup.is_some()||self.attempted{return Err(bad());}
        self.verify_original(false,&c)?;
        let vault=PathBuf::from(&q.vault_directory);
        if !vault.is_absolute()||vault.canonicalize().map_err(|_|stale())?!=vault||vault.starts_with(self.source.root())||
            self.source.root().starts_with(&vault)||vault.starts_with(self._scratch.path())||self._scratch.path().starts_with(&vault){return Err(denied());}
        private_dir(&vault)?;
        if fs::read_dir(&vault).map_err(|_|stale())?.next().is_some(){return Err(failure(ErrorCode::InvalidRequest,"请选择空的私有 0700 备份目录；不覆盖已有记录"));}
        let store=Store::create(&vault,&[self.source.root(),self._scratch.path()]).map_err(|_|stale())?;
        let bytes=self.backup_bytes();let backup=record_spec(Kind::Backup,key(b"stage-publish-backup",&[&self.plan.0]),&bytes);
        put(&store,backup,bytes,&c)?;
        let durable=read_record(&store,backup,&c)?;self.verify_backup_bytes(&durable,true,&c)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|failed())?;
        let mut receipt_bytes=b"GDSPRECEIPT\x02".to_vec();
        for v in [&self.plan.0[..],&self.source_fingerprint().0,&h(&self.original.raw).0,&h(&self.candidate_index).0,&backup.id.0,&backup.digest.0,&store.registration().0,&h(&challenge).0]{
            receipt_bytes.extend_from_slice(v);
        }
        field(&mut receipt_bytes,self.candidate_oid.as_bytes());
        field(&mut receipt_bytes,&self.new_loose.as_ref().map(NewLoose::identity_bytes).unwrap_or_default());
        let receipt=record_spec(Kind::Receipt,key(b"stage-publish-receipt",&[&self.plan.0]),&receipt_bytes);
        put(&store,receipt,receipt_bytes.clone(),&c)?;
        if read_record(&store,receipt,&c)?!=receipt_bytes{return Err(stale());}
        self.verify_original(false,&c)?;
        let relative=backup_path(backup);let receipt_relative=receipt_path(receipt);
        self.phase=Phase::BackedUp;self.message="原始索引、原索引 blob、候选原字节与所选工作文件已独立备份并核对；尚未授权写入。".into();
        self.backup=Some(Backup{store,backup,receipt,receipt_bytes,challenge});
        Ok(OrdinaryStagePublicationBackup{tree_id:q.tree_id,plan_id:self.plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),
            vault_directory:vault.to_str().ok_or_else(denied)?.into(),backup_relative_path:relative,receipt_relative_path:receipt_relative,
            backup_digest:backup.digest.0.to_vec(),independently_verified:true})
    }
    fn verify_durable(&self,c:&Cancel)->Result<()>{
        let b=self.backup.as_ref().ok_or_else(stale)?;
        if read_record(&b.store,b.receipt,c)?!=b.receipt_bytes{return Err(stale());}
        self.verify_backup_bytes(&read_record(&b.store,b.backup,c)?,false,c)
    }
    fn publish_once(&mut self,c:&Cancel)->Result<Publication>{
        self.verify_original(false,c)?;self.verify_durable(c)?;
        let lease=tx(IndexLease::acquire(self.source.root()))?;
        let lock=fs::symlink_metadata(self.source.git().join("index.lock")).map_err(|_|stale())?;
        if !lock.is_file()||lock.uid()!=unsafe{libc::geteuid()}||lock.mode()&0o777!=0o644||lock.nlink()!=1{return Err(denied());}
        let rt=tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|_|failed())?;
        let pinned=if let Some(original)=self.original.unborn_index{
            let expected=original.map(|id|(id,h(&self.original.raw).0));
            StageRefPin::Unborn(rt.block_on(PreparedUnbornStage::pin(self.source.root(),&self.native.exe,self.source.oid_len,expected,&lease)).map_err(|_|stale())?)
        }else{
            StageRefPin::Born(rt.block_on(PreparedStage::pin(self.source.root(),&self.native.exe,&self.source.branch,&self.source.head,&lease)).map_err(|_|stale())?)
        };
        let check=(||{self.verify_original(true,c)?;self.verify_durable(c)?;self.native.attest()?;tx(pinned.verify())?;canceled_check(c)})();
        if let Err(e)=check{rt.block_on(pinned.abort());return Err(e);}
        // After the immutable attempt marker and native ref/index leases,
        // publish exactly the receipt-bound missing native object if needed.
        if let Some(new)=&self.new_loose{
            match new.publish(&self.native,&self.source,&self._scratch.path().join("candidate"),&self.candidate_bytes,&mut self.object_may_exist,c){
                Ok(proof)=>self.published_loose=Some(proof),
                Err(_)=>{rt.block_on(pinned.abort());return Ok(if self.object_may_exist{Publication::Unknown}else{Publication::Rejected});}
            }
            let check=(||{self.verify_original(true,c)?;self.verify_durable(c)?;self.native.attest()?;tx(pinned.verify())?;canceled_check(c)})();
            if check.is_err(){rt.block_on(pinned.abort());return Ok(Publication::Unknown);}
        }
        // Existing native gate checks the pinned expected-old index, HEAD
        // and branch lock again immediately before writing/renaming index.lock.
        let outcome=rt.block_on(pinned.publish(&self.candidate_index,h(&self.candidate_index).0));
        if matches!(&outcome,Publication::Published)&&self.source.head.is_empty(){self.published_index_identity=Some((lock.dev(),lock.ino()));}
        drop(lease);Ok(if self.object_may_exist&&!matches!(&outcome,Publication::Published){Publication::Unknown}else{outcome})
    }
    fn verify_published(&self,c:&Cancel)->Result<()>{
        self.verify_structure(false,c)?;if self.source.raw_index()?!=self.candidate_index{return Err(stale());}
        if self.source.head.is_empty()&&(self.published_index_identity.is_none()||self.source.unborn_index_identity()?!=self.published_index_identity){return Err(stale());}
        if let Some(rules)=&self.unborn_rules{rules.recheck(c)?;}
        let (live,seal,mode)=self.selected_live(c)?;
        if live!=self.original.live||seal!=self.original.live_seal||mode!=self.original.live_mode{return Err(stale());}
        self.verify_structure(false,c)?;if self.source.raw_index()?!=self.candidate_index{return Err(stale());}
        if self.source.head.is_empty()&&self.source.unborn_index_identity()?!=self.published_index_identity{return Err(stale());}
        if let Some(rules)=&self.unborn_rules{rules.recheck(c)?;}
        self.config.recheck(c)?;self.verify_candidate_object(c)?;self.verify_object_phase(c)?;self.verify_durable(c)?;Ok(())
    }
    pub(in crate::git) fn confirm(&mut self,q:OrdinaryStagePublicationConfirmQuery,c:Cancel)->Result<OrdinaryStagePublicationStatus>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0||!q.explicitly_confirmed||!q.explicitly_recheck_selected||self.phase!=Phase::BackedUp||self.attempted{return Err(bad());}
        let b=self.backup.as_ref().ok_or_else(stale)?;
        if q.receipt_digest!=b.receipt.digest.0||q.challenge!=b.challenge||q.explicitly_publish_new_blob!=self.new_loose.is_some(){return Err(bad());}
        // A matching explicit final confirmation is consumed even if fresh
        // evidence refuses it. A later retry requires a new review/backup.
        self.attempted=true;self.phase=Phase::Refused;self.message="确认已消耗；实际证据未通过则不再使用旧计划。".into();
        self.verify_durable(&c)?;self.verify_original(false,&c)?;
        // Persist an immutable one-shot attempt marker before any source lock
        // or publication. No recovery path consumes it as an execution permit.
        let mut attempt=b"GDSPATTEMPT\x02".to_vec();attempt.extend_from_slice(&self.plan.0);attempt.extend_from_slice(&b.receipt.digest.0);attempt.extend_from_slice(&h(&b.challenge).0);field(&mut attempt,self.candidate_oid.as_bytes());field(&mut attempt,&self.new_loose.as_ref().map(NewLoose::identity_bytes).unwrap_or_default());
        let spec=record_spec(Kind::Receipt,key(b"stage-publish-attempt",&[&self.plan.0]),&attempt);
        self.message="确认已消耗；尚未证实发布，禁止重试。".into();
        put(&b.store,spec,attempt.clone(),&c)?;if read_record(&b.store,spec,&c)?!=attempt{return Err(stale());}
        self.attempt_record=Some(spec);
        let result=self.publish_once(&c);
        match result{
            Ok(Publication::Published)=>{
                if self.verify_published(&c).is_ok(){self.phase=Phase::Completed;self.readback=true;self.message=if self.is_unborn_removal(){"实际索引所选取消暂存行已读回；工作文件、未出生 HEAD 和其他索引记录未改变。".into()}else{"实际索引所选行暂存已读回；工作文件、固定 HEAD 和其他索引记录未改变。".into()};}
                else {self.phase=Phase::Unknown;self.message="索引发布后读回未证实；保留备份和尝试记录，不重试。".into();}
            },
            Ok(Publication::Unknown)=>{self.phase=Phase::Unknown;self.message="发布或停止状态未知；源候选对象可能已存在，保留备份和尝试记录，不清理、不重试。".into();},
            Ok(Publication::Rejected)|Err(_)=>{self.phase=Phase::Refused;self.message="发布前核验拒绝；不尝试再次执行。备份保留。".into();}
        }
        let b=self.backup.as_ref().ok_or_else(stale)?;
        let mut record=b"GDSPRESULT\x02".to_vec();record.extend_from_slice(&self.plan.0);record.push(self.phase as u8);record.extend_from_slice(&h(&self.candidate_index).0);record.push(self.object_may_exist as u8);record.push(self.published_loose.is_some() as u8);field(&mut record,self.candidate_oid.as_bytes());
        let spec=record_spec(Kind::Receipt,key(b"stage-publish-result",&[&self.plan.0]),&record);
        // Cancellation can stop source work, but must not discard the
        // terminal durable receipt after an irreversible object/index step.
        // This fresh token is ONLY for the immutable result record, never
        // for source mutation, verification or replay.
        let (_result_sender,result_cancel)=tokio::sync::watch::channel(false);
        if put(&b.store,spec,record.clone(),&result_cancel).and_then(|_|read_record(&b.store,spec,&result_cancel)).ok()!=Some(record){
            self.phase=Phase::Unknown;self.readback=false;self.message="结果记录未确认持久化；禁止重试，需人工核对实际索引。".into();
        }else{self.result_record=Some(spec);}
        self.status(OrdinaryStagePublicationStatusQuery{tree_id:q.tree_id,plan_id:q.plan_id},c)
    }
    pub(in crate::git) fn status(&self,q:OrdinaryStagePublicationStatusQuery,c:Cancel)->Result<OrdinaryStagePublicationStatus>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0{return Err(bad());}
        let durable=self.backup.is_some()&&self.verify_durable(&c).is_ok();
        let records=self.backup.as_ref().is_some_and(|b|self.attempt_record.is_some_and(|r|read_record(&b.store,r,&c).is_ok())&&self.result_record.is_some_and(|r|read_record(&b.store,r,&c).is_ok()));
        let verified=self.readback&&durable&&records&&self.verify_published(&c).is_ok();
        let (phase,message)=if self.phase==Phase::Completed&&!verified{(Phase::Unknown,"原发布记录曾读回，但当前持久证据不可复核；禁止重试。".to_owned())}else{(self.phase,self.message.clone())};
        Ok(OrdinaryStagePublicationStatus{tree_id:q.tree_id,plan_id:q.plan_id,phase:phase as i32,durable_backup_verified:durable,
            verified_candidate_oid:if verified{self.candidate_oid.clone()}else{String::new()},readback_verified:verified,working_file_retained:verified&&self.phase==Phase::Completed,index_only:self.new_loose.is_none(),message,
            new_blob_may_exist:self.object_may_exist,new_blob_verified:verified&&self.published_loose.is_some()})
    }
}
