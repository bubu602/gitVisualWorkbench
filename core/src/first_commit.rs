//! First-commit transaction foundation for the strictly unborn backup profile.
//! No Git invocation, disk adapter, IPC, command construction or production
//! authorization. A trusted caller must establish all source/lock identities
//! and construct the candidate in independent storage without mutating source.
use crate::{backup_archive::Archive,backup_manifest::{EntryKind,Manifest,ObjectFormat,RefState,UNBORN_VERSION},
    index_transaction::{Error,Result,Publication},task_ledger::{self as ledger,Confirmation,Key,Ledger,Outcome,State,Task},
    unborn_restore::VerifiedUnbornRestore};
use sha2::{Digest,Sha256};
use std::io::{Read,Seek};

fn key(domain:&[u8],parts:&[&[u8]])->Key{
    let mut d=Sha256::new();d.update(b"gitdock/first-commit/v1/");d.update(domain);
    for value in parts{d.update((value.len() as u64).to_be_bytes());d.update(value);}
    Key(d.finalize().into())
}
// Keep the persisted first-commit reference-resource bytes unchanged.
pub(crate) fn reference_resource(repository:Key)->Key{key(b"refs",&[&repository.0])}
fn oid(value:&[u8],format:ObjectFormat)->bool{
    let len=match format{ObjectFormat::Sha1=>40,ObjectFormat::Sha256=>64,_=>return false};
    value.len()==len&&value.iter().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(b))&&value.iter().any(|b|*b!=b'0')
}

/// Exact candidate and observed commit evidence from independently verified
/// raw commit bytes. Payload digest covers identity, date, message and headers.
/// The candidate builder must also prove its tree exactly equals the index's
/// complete staged entries; a caller-supplied object name is not evidence.
#[derive(Clone,PartialEq,Eq)]
pub struct CommitStamp{
    pub oid:Vec<u8>,pub tree_oid:Vec<u8>,pub payload_digest:Key,
    pub message_digest:Key,pub parents:u32,
}
impl CommitStamp{
    pub(crate) fn validate(&self,format:ObjectFormat)->Result<()>{
        if !oid(&self.oid,format)||!oid(&self.tree_oid,format)||self.parents>32{return Err(Error::Invalid);}
        Ok(())
    }
    pub(crate) fn binding(&self)->Key{
        key(b"commit",&[&self.oid,&self.tree_oid,&self.payload_digest.0,&self.message_digest.0,&self.parents.to_be_bytes()])
    }
}
/// All logical layers plus physical index and trusted safeguards observation.
/// Source and destination adapters must use canonical, stable identities;
/// neither a UI identifier nor a pathname digest alone is sufficient.
pub struct Image{
    pub repository:Key,pub tree:Key,pub safeguards:Key,pub index_image:Key,
    pub catalog:Manifest,pub commit:Option<CommitStamp>,
}
impl Image{
    fn state(&self)->Result<Key>{
        if self.catalog.index.iter().any(|e|!matches!(e.mode,0o100644|0o100755))||
            self.catalog.worktree.iter().any(|e|!matches!(e.kind(),EntryKind::Directory|EntryKind::Regular)){
            return Err(Error::Unsupported);
        }
        let encoded=self.catalog.encode_layers()?;
        let observed=match &self.commit{
            None if self.catalog.version==UNBORN_VERSION=>Key([0;32]),
            Some(stamp) if self.catalog.version==1&&stamp.oid==self.catalog.head_oid&&stamp.oid==self.catalog.target_oid=>{
                stamp.validate(self.catalog.object_format())?;stamp.binding()
            },
            _=>return Err(Error::Unverified),
        };
        Ok(key(b"state",&[&self.repository.0,&self.tree.0,&self.safeguards.0,&encoded,&observed.0]))
    }
    pub(crate) fn fingerprint(&self)->Result<Key>{
        Ok(key(b"before",&[&self.state()?.0,&self.index_image.0]))
    }
}
pub struct Review{
    repository:Key,tree:Key,plan:Key,before:Key,expected:Key,initial:Manifest,candidate:CommitStamp,
}
impl Review{
    pub fn prepare(source:&Image,message:&str,candidate:CommitStamp)->Result<Self>{
        if source.catalog.version!=UNBORN_VERSION||source.commit.is_some()||source.catalog.index.is_empty(){return Err(Error::Unsupported);}
        crate::commit_review::validate_message(message).map_err(|_|Error::Invalid)?;
        candidate.validate(source.catalog.object_format())?;
        if candidate.parents!=0||candidate.message_digest!=Key(Sha256::digest(message.as_bytes()).into()){return Err(Error::Unverified);}
        let before=source.fingerprint()?;
        let mut born=source.catalog.clone();
        born.version=1;born.head_oid=candidate.oid.clone();born.target_oid=candidate.oid.clone();
        born.refs=vec![RefState{name:born.head_ref.clone(),oid:candidate.oid.clone()}];
        let expected=Image{repository:source.repository,tree:source.tree,safeguards:source.safeguards,index_image:source.index_image,
            catalog:born,commit:Some(candidate.clone())}.fingerprint()?;
        let plan=key(b"plan",&[&before.0,&expected.0,&candidate.binding().0]);
        Ok(Self{repository:source.repository,tree:source.tree,plan,before,expected,initial:source.catalog.clone(),candidate})
    }
    pub fn manifest(&self,source:&Image)->Result<Manifest>{
        if source.repository!=self.repository||source.tree!=self.tree||source.fingerprint()?!=self.before{return Err(Error::Stale);}
        let mut manifest=self.initial.clone();manifest.repository_key=self.repository.0.to_vec();
        manifest.plan_key=self.plan.0.to_vec();manifest.fingerprint=self.before.0.to_vec();manifest.encode_checked()?;
        Ok(manifest)
    }
    pub fn verify<R:Read+Seek>(self,source:&Image,restored:&VerifiedUnbornRestore,archive:&mut Archive<R>,canceled:impl FnMut()->bool)->Result<Prepared>{
        let image=restored.image();
        if image.repository==source.repository||image.tree==source.tree||image.catalog!=self.initial||
            restored.digest()!=archive.initial_report().manifest_digest||*archive.manifest()!=self.manifest(source)?{
            return Err(Error::Unverified);
        }
        let backup=Key(archive.verify(canceled)?.manifest_digest);
        Ok(Prepared{receipt:Receipt{repository:self.repository,tree:self.tree,plan:self.plan,before:self.before,
            expected:self.expected,backup},candidate:self.candidate})
    }
}
/// Durable, opaque receipt: data integrity and reconciliation only, no raw
/// source paths, commit message, Git args, secrets or execution capability.
#[derive(Clone)]
pub struct Receipt{repository:Key,tree:Key,plan:Key,before:Key,expected:Key,backup:Key}
// v2 binds the physical index in the expected postcondition. A v1
// receipt lacked that evidence; refuse it for automatic reconciliation.
// The old ledger entry remains unresolved, never eligible for replay.
const MAGIC:&[u8]=b"GDFC\x02";
impl Receipt{
    pub fn plan_key(&self)->Key{self.plan}
    pub fn encode(&self)->Vec<u8>{
        let mut out=MAGIC.to_vec();for field in [self.repository,self.tree,self.plan,self.before,self.expected,self.backup]{out.extend_from_slice(&field.0);}out
    }
    pub fn decode(bytes:&[u8])->Result<Self>{
        let fields=bytes.strip_prefix(MAGIC).ok_or(Error::Invalid)?;
        if fields.len()!=6*32{return Err(Error::Invalid);}
        let mut chunks=fields.chunks_exact(32);let mut next=||chunks.next().and_then(|v|v.try_into().ok()).map(Key).ok_or(Error::Invalid);
        Ok(Self{repository:next()?,tree:next()?,plan:next()?,before:next()?,expected:next()?,backup:next()?})
    }
    fn confirmation(&self)->Confirmation{
        let (objects,index)=crate::index_transaction::resource_keys(self.repository,self.tree);
        Confirmation{plan:self.plan,dedup:key(b"receipt",&[&self.encode()]),fingerprint:self.before,repository:self.repository,
            intent:ledger::Intent::Commit,resources:vec![objects,index,reference_resource(self.repository)]}
    }
    /// Observation-only lookup for a durable owned-workspace record,
    /// including terminal tasks. Never submits or mints a ticket.
    pub(crate) fn load_record(ledger:&Ledger,stored:&[u8])->Result<(Self,Task)>{
        let receipt=Self::decode(stored)?;
        let task=ledger.lookup_plan(receipt.repository,receipt.plan)?.ok_or(Error::Stale)?;
        if ledger.verify_identity(task.id,&receipt.confirmation())?!=task{return Err(Error::Stale);}
        Ok((receipt,task))
    }
    pub(crate) fn matches_completed_image(&self,image:&Image)->Result<bool>{
        Ok(image.repository==self.repository&&image.tree==self.tree&&image.fingerprint()?==self.expected)
    }
    pub fn load_unresolved(ledger:&Ledger,entry:&ledger::Unresolved,stored:&[u8])->Result<Self>{
        let receipt=Self::decode(stored)?;
        if entry.intent!=ledger::Intent::Commit||receipt.plan!=entry.plan||ledger.verify_identity(entry.task.id,&receipt.confirmation())?!=entry.task{
            return Err(Error::Stale);
        }
        Ok(receipt)
    }
    pub fn recheck_backup(&self,stream:impl Read+Seek,canceled:impl FnMut()->bool)->Result<CheckedBackup>{
        let archive=Archive::open(stream,canceled)?;
        archive.manifest().check_binding(&self.repository.0,&self.plan.0,&self.before.0)?;
        if archive.manifest().version!=UNBORN_VERSION||Key(archive.initial_report().manifest_digest)!=self.backup{return Err(Error::Unverified);}
        Ok(CheckedBackup(self.backup))
    }
    fn evidence(&self,label:&[u8],observed:Key)->Key{
        key(b"evidence",&[&self.encode(),label,&observed.0])
    }
    fn compare(&self,image:&Image,published:bool)->Result<Outcome>{
        if image.repository!=self.repository||image.tree!=self.tree{return Err(Error::Stale);}
        let observed=image.fingerprint()?;
        if observed==self.expected{return Ok(Outcome::Completed(self.evidence(b"verified",observed)));}
        if published||observed!=self.before{return Ok(Outcome::Partial(self.evidence(b"diverged",observed)));}
        Ok(Outcome::Unknown)
    }
    pub fn reconcile(&self,ledger:&mut Ledger,id:i64,guard:&impl RecoveryGuard)->Result<Task>{
        let task=ledger.verify_identity(id,&self.confirmation())?;
        if !matches!(task.state,State::Running|State::CancelRequested|State::Unknown|State::Partial){return Err(Error::Stale);}
        if guard.verify_backup(self)?.0!=self.backup{return Err(Error::Unverified);}
        let image=guard.observe_after_stop(task)?;let outcome=self.compare(&image,false)?;
        if matches!((&task.state,&outcome),(State::Unknown,Outcome::Unknown)|(State::Partial,Outcome::Partial(_)|Outcome::Unknown)){
            if ledger.get(id)?!=task{return Err(Error::Stale);}return Ok(task);
        }
        Ok(ledger.reconcile_after_verification(task,outcome)?)
    }
}
pub struct CheckedBackup(Key);
pub struct Prepared{receipt:Receipt,candidate:CommitStamp}
pub struct Pending{receipt:Receipt,candidate:CommitStamp,ticket:ledger::Ticket}
pub struct Active{receipt:Receipt,candidate:CommitStamp,running:ledger::Running}
impl Prepared{
    pub fn receipt(&self)->&Receipt{&self.receipt}
    #[cfg(all(test, unix))]
    pub(crate) fn candidate_stamp(&self)->&CommitStamp{&self.candidate}
    pub fn confirm(self,ledger:&mut Ledger,stored:&[u8])->Result<(Task,Option<Pending>)>{
        if stored!=self.receipt.encode(){return Err(Error::Unverified);}
        let submitted=ledger.submit(&self.receipt.confirmation())?;
        Ok((submitted.task,submitted.ticket.map(|ticket|Pending{receipt:self.receipt,candidate:self.candidate,ticket})))
    }
}
impl Pending{
    pub fn claim(self,ledger:&mut Ledger)->Result<Active>{
        let running=ledger.claim(self.ticket)?;Ok(Active{receipt:self.receipt,candidate:self.candidate,running})
    }
}
/// The adapter owns the source index lock and common-repository coordination.
/// prepare must only use private scratch and verify candidate index tree,
/// commit payload, root constraints; publication MUST be expected-absent CAS
/// against the exact pinned symbolic HEAD, without dereferencing or replacing
/// an existing symbolic target. The production adapter must atomically prove
/// HEAD remains pinned and coordinate other writers; the fixture CAS alone
/// is not that proof. Do not implement using plain commit
/// or retry after a failure. Rejected means demonstrably no source effects.
pub trait LockedFirstCommit{
    fn observe(&self)->Result<Image>;
    fn verify_backup(&self,receipt:&Receipt)->Result<CheckedBackup>;
    fn prepare(&mut self,candidate:&CommitStamp)->Result<()>;
    fn publish(self)->Publication;
}
/// External recovery coordinator must establish writer/descendants stopped
/// and hold resource exclusion. This interface has no publication operation.
pub trait RecoveryGuard{
    fn verify_backup(&self,receipt:&Receipt)->Result<CheckedBackup>;
    fn observe_after_stop(&self,task:Task)->Result<Image>;
}
impl Active{
    pub fn task_id(&self)->i64{self.running.task_id()}
    fn cancellation(&self,ledger:&Ledger)->Result<()>{
        match ledger.current_claim(&self.running)?.state{State::Running=>Ok(()),State::CancelRequested=>Err(Error::Canceled),_=>Err(Error::Stale)}
    }
    fn validate(&self,ledger:&Ledger,guard:&impl LockedFirstCommit)->Result<()>{
        if guard.verify_backup(&self.receipt)?.0!=self.receipt.backup{return Err(Error::Unverified);}
        if guard.observe()?.fingerprint()?!=self.receipt.before{return Err(Error::Stale);}
        self.cancellation(ledger)
    }
    pub fn execute<L:LockedFirstCommit>(self,ledger:&mut Ledger,acquire:impl FnOnce()->Result<L>,readback:impl FnOnce()->Result<Image>)->Result<Task>{
        let prepared=(||{
            self.cancellation(ledger)?;let mut lock=acquire()?;
            self.validate(ledger,&lock)?;lock.prepare(&self.candidate)?;self.validate(ledger,&lock)?;
            Ok::<_,Error>(lock)
        })();
        let lock=match prepared{
            Ok(lock)=>lock,Err(error)=>{
                let label:&[u8]=match error{Error::Busy=>b"busy",Error::Stale=>b"stale",Error::Canceled=>b"canceled",
                    Error::Backup(_)|Error::Unverified=>b"backup",_=>b"preflight"};
                let evidence=self.receipt.evidence(label,self.receipt.before);
                ledger.record_outcome(self.running,if error==Error::Canceled{Outcome::Canceled(evidence)}else{Outcome::Failed(evidence)})?;
                return Err(error);
            }
        };
        let outcome=match lock.publish(){
            Publication::Rejected=>Outcome::Failed(self.receipt.evidence(b"rejected",self.receipt.before)),
            Publication::Unknown=>Outcome::Unknown,
            Publication::Published=>readback().and_then(|image|self.receipt.compare(&image,true)).unwrap_or(Outcome::Unknown),
        };
        Ok(ledger.record_outcome(self.running,outcome)?)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn recovery_requires_exact_physical_index_and_refuses_legacy_receipt(){
        let repository=Key([1;32]);let tree=Key([2;32]);let oid=vec![b'a';40];
        let catalog=Manifest{version:1,object_format:ObjectFormat::Sha1 as i32,
            platform:crate::backup_manifest::Platform::Unix as i32,head_oid:oid.clone(),target_oid:oid.clone(),
            head_ref:b"refs/heads/main".to_vec(),refs:vec![RefState{name:b"refs/heads/main".to_vec(),oid:oid.clone()}],..Default::default()};
        let mut image=Image{repository,tree,safeguards:Key([3;32]),index_image:Key([4;32]),catalog,
            commit:Some(CommitStamp{oid,tree_oid:vec![b'b';40],payload_digest:Key([5;32]),message_digest:Key([6;32]),parents:0})};
        let receipt=Receipt{repository,tree,plan:Key([7;32]),before:Key([8;32]),expected:image.fingerprint().unwrap(),backup:Key([9;32])};
        assert!(matches!(receipt.compare(&image,false).unwrap(),Outcome::Completed(_)));
        image.index_image=Key([10;32]);
        assert!(matches!(receipt.compare(&image,false).unwrap(),Outcome::Partial(_)));
        let mut legacy=receipt.encode();legacy[4]=1;
        assert!(matches!(Receipt::decode(&legacy),Err(Error::Invalid)));
    }
    #[test]
    fn commit_and_selected_index_claim_the_same_common_store_and_index(){
        let mut builder=tempfile::Builder::new();builder.prefix("gitdock-first-resource-");
        #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;builder.permissions(std::fs::Permissions::from_mode(0o700));}
        let dir=builder.tempdir().unwrap();let mut ledger=Ledger::create_private(&dir.path().join("ledger.sqlite")).unwrap();
        let receipt=Receipt{repository:Key([1;32]),tree:Key([2;32]),plan:Key([3;32]),before:Key([4;32]),expected:Key([5;32]),backup:Key([6;32])};
        let (objects,index)=crate::index_transaction::resource_keys(receipt.repository,receipt.tree);
        let previous=Confirmation{plan:Key([7;32]),dedup:Key([8;32]),fingerprint:Key([9;32]),repository:receipt.repository,
            intent:ledger::Intent::Stage,resources:vec![objects,index]};
        let active=ledger.submit(&previous).unwrap().ticket.unwrap();let _running=ledger.claim(active).unwrap();
        let commit=ledger.submit(&receipt.confirmation()).unwrap().ticket.unwrap();
        assert!(matches!(ledger.claim(commit),Err(ledger::Error::Busy)));
        assert!(ledger.submit(&receipt.confirmation()).unwrap().ticket.is_none());
    }
}
