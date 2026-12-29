//! Non-executable-reference-creation transaction foundation. The only writer
//! adapter is a disposable fixture. No Git command, filesystem/IPC adapter,
//! user repo access, or permission to bypass the real confirmation gate.
use crate::{backup_manifest::RefState,first_commit::{self,Image,CommitStamp},
    index_transaction::{self,Error,Result,Publication},task_ledger::{self as ledger,Confirmation,Key,Ledger,Outcome,State,Task}};
use sha2::{Digest,Sha256};

fn key(domain:&[u8],parts:&[&[u8]])->Key{
    let mut h=Sha256::new();h.update(b"gitdock/branch-create/v1/");h.update(domain);
    for p in parts{h.update((p.len() as u64).to_be_bytes());h.update(p);}
    Key(h.finalize().into())
}
fn full_name(short:&str)->Result<String>{
    if short.is_empty()||short.len()>240||short.starts_with('-')||short.to_ascii_lowercase().starts_with("refs/")||short.eq_ignore_ascii_case("HEAD")||short.contains("..")||
        !short.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-/".contains(&b))||short.split('/').count()>16{return Err(Error::Invalid);}
    for part in short.split('/'){
        if part.is_empty()||part.starts_with('.')||part.ends_with('.')||part.to_ascii_lowercase().ends_with(".lock"){
            return Err(Error::Invalid);
        }
        // Initial cross-platform conservative subset. Case-fold, device
        // names, and hierarchy are checked here; actual filesystem aliases
        // and the Git ref backend still require a trusted physical probe.
        let stem=part.split('.').next().unwrap_or("").to_ascii_uppercase();
        if matches!(stem.as_str(),"CON"|"PRN"|"AUX"|"NUL")||
            (stem.len()==4&&(stem.starts_with("COM")||stem.starts_with("LPT"))&&matches!(stem.as_bytes()[3],b'0'..=b'9')){
            return Err(Error::Unsupported);
        }
    }
    Ok(format!("refs/heads/{short}"))
}
fn collision(a:&[u8],b:&[u8])->bool{
    let a=a.to_ascii_lowercase();let b=b.to_ascii_lowercase();
    a==b||(a.starts_with(&b)&&a.get(b.len())==Some(&b'/'))||(b.starts_with(&a)&&b.get(a.len())==Some(&b'/'))
}
pub struct Review{receipt:Receipt,name:String,target:CommitStamp}
impl Review{
    /// source is a complete ordinary *born* repository observation (all
    /// local branches, HEAD, index, worktree and safeguards). target must
    /// originate in a verified full local commit object, not user text.
    pub fn prepare(source:&Image,name:&str,target:CommitStamp)->Result<Self>{
        if source.catalog.version!=1||source.commit.is_none(){return Err(Error::Unsupported);}
        let name=full_name(name)?;
        target.validate(source.catalog.object_format())?;
        let before=source.fingerprint()?;
        // Never claim case/Unicode filesystem equivalence from display text.
        // Refuse non-ASCII existing branch names in this initial write subset.
        if source.catalog.refs.iter().any(|r|!r.name.is_ascii()){return Err(Error::Unsupported);}
        for (i,r) in source.catalog.refs.iter().enumerate(){
            if source.catalog.refs[..i].iter().any(|other|collision(&other.name,&r.name)){return Err(Error::Unsupported);}
        }
        if source.catalog.refs.iter().any(|r|collision(&r.name,name.as_bytes())){return Err(Error::Stale);}
        let mut catalog=source.catalog.clone();
        catalog.refs.push(RefState{name:name.as_bytes().to_vec(),oid:target.oid.clone()});
        catalog.refs.sort_by(|a,b|a.name.cmp(&b.name));
        let expected=Image{repository:source.repository,tree:source.tree,safeguards:source.safeguards,
            index_image:source.index_image,catalog,commit:source.commit.clone()}.fingerprint()?;
        let target_binding=target.binding();
        let plan=key(b"plan",&[&before.0,&expected.0,name.as_bytes(),&target_binding.0]);
        Ok(Self{receipt:Receipt{repository:source.repository,tree:source.tree,plan,before,expected,target_binding},name,target})
    }
    pub fn receipt(&self)->&Receipt{&self.receipt}
    /// Caller is responsible for explicit user confirmation and a verified
    /// independently persisted receipt. No L2 creation uses a reset recovery
    /// ticket or a mutable display alias. A duplicate never gets a new permit.
    pub fn confirm(self,ledger:&mut Ledger,stored:&[u8])->Result<(Task,Option<Pending>)>{
        self.receipt.check_stored(stored)?;
        let submission=ledger.submit(&self.receipt.confirmation())?;
        Ok((submission.task,submission.ticket.map(|ticket|Pending{receipt:self.receipt,name:self.name,target:self.target,ticket})))
    }
}
/// Opaque recovery metadata. Recovery must independently identify and verify
/// the actual bound target object using trusted plan/observation evidence.
#[derive(Clone)]
pub struct Receipt{repository:Key,tree:Key,plan:Key,before:Key,expected:Key,target_binding:Key}
const MAGIC:&[u8]=b"GDBR\x01";
impl Receipt{
    pub fn plan_key(&self)->Key{self.plan}
    pub fn encode(&self)->Vec<u8>{
        let mut out=MAGIC.to_vec();for field in [self.repository,self.tree,self.plan,self.before,self.expected,self.target_binding]{
            out.extend_from_slice(&field.0);
        }out
    }
    pub fn decode(bytes:&[u8])->Result<Self>{
        let body=bytes.strip_prefix(MAGIC).ok_or(Error::Invalid)?;
        if body.len()!=6*32{return Err(Error::Invalid);}
        let mut fields=body.chunks_exact(32);let mut next=||fields.next().and_then(|v|v.try_into().ok()).map(Key).ok_or(Error::Invalid);
        Ok(Self{repository:next()?,tree:next()?,plan:next()?,before:next()?,expected:next()?,target_binding:next()?})
    }
    pub fn check_stored(&self,bytes:&[u8])->Result<()>{
        if bytes!=self.encode(){return Err(Error::Unverified);}Ok(())
    }
    fn confirmation(&self)->Confirmation{
        let (objects,_)=index_transaction::resource_keys(self.repository,self.tree);
        Confirmation{plan:self.plan,dedup:key(b"receipt",&[&self.encode()]),fingerprint:self.before,repository:self.repository,
            intent:ledger::Intent::Branch,resources:vec![objects,first_commit::reference_resource(self.repository)]}
    }
    pub fn load_unresolved(ledger:&Ledger,entry:&ledger::Unresolved,stored:&[u8])->Result<Self>{
        let receipt=Self::decode(stored)?;
        if entry.intent!=ledger::Intent::Branch||receipt.plan!=entry.plan||ledger.verify_identity(entry.task.id,&receipt.confirmation())?!=entry.task{
            return Err(Error::Stale);
        }Ok(receipt)
    }
    fn evidence(&self,label:&[u8],observed:Key)->Key{key(b"evidence",&[&self.encode(),label,&observed.0])}
    fn compare(&self,observation:&Observation,published:bool)->Result<Outcome>{
        let image=&observation.image;
        if image.repository!=self.repository||image.tree!=self.tree{return Err(Error::Stale);}
        observation.target.validate(image.catalog.object_format())?;
        if observation.target.binding()!=self.target_binding{return Err(Error::Unverified);}
        let observed=image.fingerprint()?;
        if observed==self.expected{return Ok(Outcome::Completed(self.evidence(b"verified",observed)));}
        if published||observed!=self.before{return Ok(Outcome::Partial(self.evidence(b"diverged",observed)));}
        Ok(Outcome::Unknown)
    }
    pub fn reconcile(&self,ledger:&mut Ledger,id:i64,guard:&impl RecoveryGuard)->Result<Task>{
        let task=ledger.verify_identity(id,&self.confirmation())?;
        if !matches!(task.state,State::Running|State::CancelRequested|State::Unknown|State::Partial){return Err(Error::Stale);}
        guard.verify_receipt(self)?;
        let outcome=self.compare(&guard.observe_after_stop(task)?,false)?;
        if matches!((&task.state,&outcome),(State::Unknown,Outcome::Unknown)|(State::Partial,Outcome::Partial(_)|Outcome::Unknown)){
            if ledger.get(id)?!=task{return Err(Error::Stale);}return Ok(task);
        }
        Ok(ledger.reconcile_after_verification(task,outcome)?)
    }
}
pub struct Observation{pub image:Image,pub target:CommitStamp}
pub struct Pending{receipt:Receipt,name:String,target:CommitStamp,ticket:ledger::Ticket}
pub struct Active{receipt:Receipt,name:String,target:CommitStamp,running:ledger::Running}
impl Pending{
    pub fn claim(self,ledger:&mut Ledger)->Result<Active>{let running=ledger.claim(self.ticket)?;
        Ok(Active{receipt:self.receipt,name:self.name,target:self.target,running})}
}
/// Trusted adapter must hold common-repository coordination, independently
/// verify persisted receipt and actual target commit bytes, observe the whole
/// reference namespace and other layers, and rematch filesystem aliases before
/// publication. Prepare is read-only; publish is expected-absent non-deref
/// CAS for exactly one ordinary local branch, never checkout or force update.
pub trait LockedBranch{
    fn observe(&self)->Result<Image>;
    fn verify_receipt(&self,receipt:&Receipt)->Result<()>;
    fn verify_target(&self,target:&CommitStamp)->Result<CommitStamp>;
    fn prepare(&mut self,full_ref:&str,target:&CommitStamp)->Result<()>;
    fn publish(self)->Publication;
}
/// Recovery must prove prior writer and descendants stopped, acquire external
/// coordination and freshly read target and all actual resources. No replay.
pub trait RecoveryGuard{
    fn verify_receipt(&self,receipt:&Receipt)->Result<()>;
    fn observe_after_stop(&self,task:Task)->Result<Observation>;
}
impl Active{
    pub fn task_id(&self)->i64{self.running.task_id()}
    fn cancellation(&self,ledger:&Ledger)->Result<()>{
        match ledger.current_claim(&self.running)?.state{State::Running=>Ok(()),State::CancelRequested=>Err(Error::Canceled),_=>Err(Error::Stale)}
    }
    fn validate(&self,ledger:&Ledger,lock:&impl LockedBranch)->Result<()>{
        lock.verify_receipt(&self.receipt)?;
        if lock.observe()?.fingerprint()?!=self.receipt.before{return Err(Error::Stale);}
        if lock.verify_target(&self.target)?!=self.target{return Err(Error::Unverified);}
        self.cancellation(ledger)
    }
    pub fn execute<L:LockedBranch>(self,ledger:&mut Ledger,acquire:impl FnOnce()->Result<L>,readback:impl FnOnce()->Result<Observation>)->Result<Task>{
        let prepared=(||{
            self.cancellation(ledger)?;let mut lock=acquire()?;
            self.validate(ledger,&lock)?;lock.prepare(&self.name,&self.target)?;self.validate(ledger,&lock)?;
            Ok::<_,Error>(lock)
        })();
        let lock=match prepared{Ok(lock)=>lock,Err(error)=>{
            let label:&[u8]=match error{Error::Busy=>b"busy",Error::Stale=>b"stale",Error::Canceled=>b"canceled",Error::Unverified=>b"unverified",_=>b"preflight"};
            let evidence=self.receipt.evidence(label,self.receipt.before);
            ledger.record_outcome(self.running,if error==Error::Canceled{Outcome::Canceled(evidence)}else{Outcome::Failed(evidence)})?;
            return Err(error);
        }};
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
    fn branch_and_first_commit_claim_same_common_reference_resource(){
        let mut builder=tempfile::Builder::new();builder.prefix("gitdock-branch-resource-");
        #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;builder.permissions(std::fs::Permissions::from_mode(0o700));}
        let temp=builder.tempdir().unwrap();let mut ledger=Ledger::create_private(&temp.path().join("ledger.sqlite")).unwrap();
        let receipt=Receipt{repository:Key([1;32]),tree:Key([2;32]),plan:Key([3;32]),before:Key([4;32]),expected:Key([5;32]),target_binding:Key([6;32])};
        let (objects,index)=index_transaction::resource_keys(receipt.repository,receipt.tree);
        let other=Confirmation{plan:Key([7;32]),dedup:Key([8;32]),fingerprint:Key([9;32]),repository:receipt.repository,
            intent:ledger::Intent::Commit,resources:vec![objects,index,first_commit::reference_resource(receipt.repository)]};
        let ticket=ledger.submit(&other).unwrap().ticket.unwrap();let _running=ledger.claim(ticket).unwrap();
        let branch=ledger.submit(&receipt.confirmation()).unwrap().ticket.unwrap();
        assert!(matches!(ledger.claim(branch),Err(ledger::Error::Busy)));
        assert!(ledger.submit(&receipt.confirmation()).unwrap().ticket.is_none());
    }
}
