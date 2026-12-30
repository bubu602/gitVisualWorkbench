//! Bounded app-owned selected draft content stage transaction; no live
//! worktree write and no existing-repository enrollment.
use crate::{backup_archive::Archive,backup_manifest::{Manifest,ContentRef,IndexEntry},
    first_commit::{Image,CommitStamp,reference_resource},selection::{Binding,Blob,EditId,Plan,Snapshot,Intent},
    index_transaction::{Error,Result,Publication,IndependentImage,resource_keys},
    task_ledger::{self as ledger,Ledger,Key,Confirmation,State,Task,Outcome}};
use sha2::{Digest,Sha256};
use std::io::{Read,Seek};
fn key(domain:&[u8],parts:&[&[u8]])->Key{
    let mut d=Sha256::new();d.update(b"gitdock/owned-content-stage/v1/");d.update(domain);
    for p in parts{d.update((p.len() as u64).to_be_bytes());d.update(p);}Key(d.finalize().into())
}
fn cref(bytes:&[u8])->ContentRef{ContentRef{digest:Sha256::digest(bytes).to_vec(),length:bytes.len() as u64}}
#[derive(Clone,PartialEq,Eq)]
pub struct Candidate{pub oid:Vec<u8>,pub index_image:Key}
pub struct Review{initial:Manifest,old:CommitStamp,result:Plan,candidate:Candidate,repository:Key,tree:Key,before:Key,expected:Key,plan:Key,raw_index:Key}
impl Review{
    pub fn binding(source:&Image,generation:u64)->Result<Binding>{
        let hex=|k:Key|k.0.iter().map(|b|format!("{b:02x}")).collect::<String>();
        Ok(Binding{repository:hex(source.tree),snapshot:hex(source.fingerprint()?),generation,path_key:b"draft.txt".to_vec(),intent:Intent::Stage})
    }
    /// Proposed content is owned user input, not an observation of live
    /// worktree. Only explicitly selected edit IDs enter the staged result.
    pub fn prepare(source:&Image,binding:Binding,old:Blob,proposal:Blob,selected:&[EditId],build:impl FnOnce(&Plan)->Result<Candidate>,canceled:impl FnMut()->bool)->Result<Self>{
        if source.catalog.version!=1||source.catalog.index.len()!=1||source.catalog.worktree.len()!=1||binding.generation==0||
            binding!=Self::binding(source,binding.generation)?{return Err(Error::Unsupported);}
        let before=source.fingerprint()?;let old_stamp=source.commit.clone().ok_or(Error::Unverified)?;
        let entry=&source.catalog.index[0];
        if entry.path_key!=binding.path_key||entry.mode!=0o100644{return Err(Error::Unsupported);}
        if !matches!(&old,Blob::Regular{mode:0o100644,bytes} if entry.blob.as_ref()==Some(&cref(bytes)))||
            !matches!(&proposal,Blob::Regular{mode:0o100644,..})||selected.is_empty(){return Err(Error::Unverified);}
        let snap=Snapshot::from_raw(binding.clone(),old.clone(),proposal.clone(),canceled).map_err(Error::Selection)?;
        let result=snap.plan(&binding,&old,&proposal,selected).map_err(Error::Selection)?;
        let Blob::Regular{mode,bytes}=&result.result else{return Err(Error::Unsupported);};
        if &result.result==&old{return Err(Error::Invalid);}
        let candidate=build(&result)?;
        if candidate.oid.len()!=entry.oid.len()||candidate.oid==entry.oid||!candidate.oid.iter().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(b))||candidate.oid.iter().all(|b|*b==b'0'){
            return Err(Error::Invalid);}
        let mut after=source.catalog.clone();after.index=vec![IndexEntry{path_key:binding.path_key.clone(),mode:*mode,oid:candidate.oid.clone(),blob:Some(cref(bytes))}];
        let expected=Image{repository:source.repository,tree:source.tree,safeguards:source.safeguards,index_image:candidate.index_image,catalog:after,commit:Some(old_stamp.clone())}.fingerprint()?;
        let mut ids=selected.to_vec();ids.sort_unstable();let mut anchors=Vec::new();
        for i in ids{anchors.extend(i.hunk.to_be_bytes());anchors.push(if i.side==crate::selection::Side::Add{2}else{1});anchors.extend(i.ordinal.to_be_bytes());}
        let plan=key(b"plan",&[&before.0,&expected.0,&binding.generation.to_be_bytes(),&anchors]);
        Ok(Self{initial:source.catalog.clone(),old:old_stamp,result,candidate,repository:source.repository,tree:source.tree,before,expected,plan,raw_index:source.index_image})
    }
    pub fn plan_key(&self)->Key{self.plan}
    pub fn manifest(&self,source:&Image,bundle:ContentRef)->Result<Manifest>{
        if source.repository!=self.repository||source.tree!=self.tree||source.fingerprint()?!=self.before{return Err(Error::Stale);}
        let mut m=self.initial.clone();m.repository_key=self.repository.0.to_vec();m.plan_key=self.plan.0.to_vec();m.fingerprint=self.before.0.to_vec();m.bundle=Some(bundle);m.encode_checked()?;Ok(m)
    }
    pub fn verify<R:Read+Seek>(self,source:&Image,proof:&IndependentImage,restored_stamp:&CommitStamp,archive:&mut Archive<R>,canceled:impl FnMut()->bool)->Result<Prepared>{
        let i=proof.image();let bundle=archive.manifest().bundle.clone().ok_or(Error::Unverified)?;
        if i.repository==source.repository||i.tree==source.tree||i.catalog()!=self.initial||restored_stamp!=&self.old||
            proof.digest()!=archive.initial_report().manifest_digest||*archive.manifest()!=self.manifest(source,bundle)?{return Err(Error::Unverified);}
        let archive=Key(archive.verify(canceled)?.manifest_digest);
        Ok(Prepared{receipt:Receipt{repository:self.repository,tree:self.tree,plan:self.plan,before:self.before,expected:self.expected,archive,raw_index:self.raw_index},result:self.result,candidate:self.candidate})
    }
}
const MAGIC:&[u8]=b"GDOS\x02";
#[derive(Clone)]
pub struct Receipt{repository:Key,tree:Key,plan:Key,before:Key,expected:Key,archive:Key,raw_index:Key}
impl Receipt{
    pub fn plan_key(&self)->Key{self.plan}
    pub fn verify_raw_index(&self,bytes:&[u8])->Result<()>{if bytes.len()<12||!bytes.starts_with(b"DIRC")||Key(Sha256::digest(bytes).into())!=self.raw_index{return Err(Error::Unverified);}Ok(())}
    pub fn encode(&self)->Vec<u8>{let mut b=MAGIC.to_vec();for k in [self.repository,self.tree,self.plan,self.before,self.expected,self.archive,self.raw_index]{b.extend_from_slice(&k.0);}b}
    pub fn decode(b:&[u8])->Result<Self>{let b=b.strip_prefix(MAGIC).ok_or(Error::Invalid)?;if b.len()!=7*32{return Err(Error::Invalid);}
        let mut fields=b.chunks_exact(32);let mut f=||fields.next().and_then(|x|x.try_into().ok()).map(Key).ok_or(Error::Invalid);
        Ok(Self{repository:f()?,tree:f()?,plan:f()?,before:f()?,expected:f()?,archive:f()?,raw_index:f()?})}
    pub(crate) fn matches_completed(&self,i:&Image)->Result<bool>{Ok(i.repository==self.repository&&i.tree==self.tree&&i.fingerprint()?==self.expected)}
    pub(crate) fn load_record(l:&Ledger,b:&[u8])->Result<(Self,Task)>{let r=Self::decode(b)?;let t=l.lookup_plan(r.repository,r.plan)?.ok_or(Error::Stale)?;if l.verify_identity(t.id,&r.confirmation())?!=t{return Err(Error::Stale);}Ok((r,t))}
    fn confirmation(&self)->Confirmation{let (objects,index)=resource_keys(self.repository,self.tree);
        Confirmation{plan:self.plan,dedup:key(b"receipt",&[&self.encode()]),fingerprint:self.before,repository:self.repository,intent:ledger::Intent::Stage,
            resources:vec![objects,index,reference_resource(self.repository)]}}
    pub fn load_unresolved(l:&Ledger,entry:&ledger::Unresolved,bytes:&[u8])->Result<Self>{
        let r=Self::decode(bytes)?;if entry.intent!=ledger::Intent::Stage||entry.plan!=r.plan||l.verify_identity(entry.task.id,&r.confirmation())?!=entry.task{return Err(Error::Stale);}Ok(r)
    }
    pub fn recheck_backup(&self,stream:impl Read+Seek,canceled:impl FnMut()->bool)->Result<CheckedBackup>{
        let archive=Archive::open(stream,canceled)?;
        archive.manifest().check_binding(&self.repository.0,&self.plan.0,&self.before.0)?;
        if archive.manifest().version!=1||archive.manifest().bundle.is_none()||Key(archive.initial_report().manifest_digest)!=self.archive{return Err(Error::Unverified);}
        Ok(CheckedBackup(self.archive))
    }
    fn evidence(&self,label:&[u8],seen:Key)->Key{key(b"evidence",&[&self.encode(),label,&seen.0])}
    fn compare(&self,i:&Image,published:bool)->Result<Outcome>{
        if i.repository!=self.repository||i.tree!=self.tree{return Err(Error::Stale);}
        let seen=i.fingerprint()?;
        if seen==self.expected{return Ok(Outcome::Completed(self.evidence(b"verified",seen)));}
        if published||seen!=self.before{return Ok(Outcome::Partial(self.evidence(b"diverged",seen)));}Ok(Outcome::Unknown)
    }
    pub fn reconcile(&self,l:&mut Ledger,id:i64,guard:&impl RecoveryGuard)->Result<Task>{
        let t=l.verify_identity(id,&self.confirmation())?;
        if !matches!(t.state,State::Running|State::CancelRequested|State::Unknown|State::Partial)||guard.verify_backup(self)?.0!=self.archive{return Err(Error::Unverified);}
        guard.verify_raw_index(self)?;
        let o=self.compare(&guard.observe_after_stop(t)?,false)?;
        if matches!((&t.state,&o),(State::Unknown,Outcome::Unknown)|(State::Partial,Outcome::Partial(_)|Outcome::Unknown)){
            if l.get(id)?!=t{return Err(Error::Stale);}return Ok(t);}
        Ok(l.reconcile_after_verification(t,o)?)
    }
}
pub struct CheckedBackup(Key);
pub struct Prepared{receipt:Receipt,result:Plan,candidate:Candidate}
pub struct Pending{receipt:Receipt,result:Plan,candidate:Candidate,ticket:ledger::Ticket}
pub struct Active{receipt:Receipt,result:Plan,candidate:Candidate,running:ledger::Running}
impl Prepared{
    pub fn receipt(&self)->&Receipt{&self.receipt}
    pub fn confirm(self,l:&mut Ledger,stored:&[u8],stored_raw:&[u8])->Result<(Task,Option<Pending>)>{
        self.receipt.verify_raw_index(stored_raw)?;
        if stored!=self.receipt.encode(){return Err(Error::Unverified);}
        let s=l.submit(&self.receipt.confirmation())?;
        Ok((s.task,s.ticket.map(|ticket|Pending{receipt:self.receipt,result:self.result,candidate:self.candidate,ticket})))
    }
}
impl Pending{pub fn claim(self,l:&mut Ledger)->Result<Active>{
    Ok(Active{receipt:self.receipt,result:self.result,candidate:self.candidate,running:l.claim(self.ticket)?})
}}
/// Adapter must hold both index and native expected-old prepared ref locks,
/// verify actual candidate objects and staged tree, never retry a publication.
pub trait LockedStage{
    fn observe(&self)->Result<Image>;
    fn verify_backup(&self,r:&Receipt)->Result<CheckedBackup>;
    fn verify_raw_index(&self,r:&Receipt)->Result<()>;
    fn prepare(&mut self,result:&Plan,candidate:&Candidate)->Result<()>;
    fn publish(self)->Publication;
}
pub trait RecoveryGuard{
    fn verify_backup(&self,r:&Receipt)->Result<CheckedBackup>;
    fn verify_raw_index(&self,r:&Receipt)->Result<()>;
    fn observe_after_stop(&self,t:Task)->Result<Image>;
}
impl Active{
    pub fn task_id(&self)->i64{self.running.task_id()}
    fn validate(&self,l:&Ledger,lock:&impl LockedStage)->Result<()>{
        if lock.verify_backup(&self.receipt)?.0!=self.receipt.archive||lock.observe()?.fingerprint()?!=self.receipt.before{return Err(Error::Stale);}
        lock.verify_raw_index(&self.receipt)?;
        match l.current_claim(&self.running)?.state{State::Running=>Ok(()),State::CancelRequested=>Err(Error::Canceled),_=>Err(Error::Stale)}
    }
    pub fn execute<L:LockedStage>(self,l:&mut Ledger,acquire:impl FnOnce()->Result<L>,readback:impl FnOnce()->Result<Image>)->Result<Task>{
        let prepared=(||{if l.current_claim(&self.running)?.state!=State::Running{return Err(Error::Canceled);}
            let mut lock=acquire()?;self.validate(l,&lock)?;lock.prepare(&self.result,&self.candidate)?;self.validate(l,&lock)?;Ok::<_,Error>(lock)})();
        let lock=match prepared{Ok(v)=>v,Err(e)=>{
            let evidence=self.receipt.evidence(b"refused",self.receipt.before);
            l.record_outcome(self.running,if e==Error::Canceled{Outcome::Canceled(evidence)}else{Outcome::Failed(evidence)})?;return Err(e);}};
        let outcome=match lock.publish(){
            Publication::Rejected=>Outcome::Failed(self.receipt.evidence(b"rejected",self.receipt.before)),
            Publication::Unknown=>Outcome::Unknown,
            Publication::Published=>readback().and_then(|i|self.receipt.compare(&i,true)).unwrap_or(Outcome::Unknown)};
        Ok(l.record_outcome(self.running,outcome)?)
    }
}
