//! Typed branch reference coordinator. Legacy fixture receipts remain v1;
//! the bounded application-owned runtime requires a v2 independent backup,
//! raw index record and exact confirmation. No Git command or path authority
//! inside this coordinator, and no ordinary repository write permission.
use crate::{backup_archive::Archive,backup_manifest::{RefState,Manifest,ContentRef},index_transaction::IndependentImage,first_commit::{self,Image,CommitStamp},
    index_transaction::{self,Error,Result,Publication},task_ledger::{self as ledger,Confirmation,Key,Ledger,Outcome,State,Task}};
use sha2::{Digest,Sha256};
use std::io::{Read,Seek};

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
pub struct Review{receipt:Receipt,name:String,old:Option<String>,target:CommitStamp}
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
        Ok(Self{receipt:Receipt{repository:source.repository,tree:source.tree,plan,before,expected,target_binding,backup:None},name,old:None,target})
    }
    /// Ref-only non-current rename. Adapter must separately establish no
    /// branch tracking/config or reflog history would be lost.
    pub fn prepare_rename(source:&Image,old:&str,new:&str,target:CommitStamp)->Result<Self>{
        if source.catalog.version!=1||source.commit.is_none(){return Err(Error::Unsupported);}
        let old=full_name(old)?;let name=full_name(new)?;
        if collision(old.as_bytes(),name.as_bytes())||old.as_bytes()==source.catalog.head_ref{return Err(Error::Unsupported);}
        target.validate(source.catalog.object_format())?;
        let before=source.fingerprint()?;
        if source.catalog.refs.iter().any(|r|!r.name.is_ascii())||source.catalog.refs.iter().any(|r|collision(&r.name,name.as_bytes())){
            return Err(Error::Stale);}
        for (i,r) in source.catalog.refs.iter().enumerate(){if source.catalog.refs[..i].iter().any(|other|collision(&other.name,&r.name)){return Err(Error::Unsupported);}}
        let mut catalog=source.catalog.clone();let old_ref=catalog.refs.iter_mut().find(|r|r.name==old.as_bytes()).ok_or(Error::Stale)?;
        if old_ref.oid!=target.oid{return Err(Error::Stale);}old_ref.name=name.as_bytes().to_vec();catalog.refs.sort_by(|a,b|a.name.cmp(&b.name));
        let expected=Image{repository:source.repository,tree:source.tree,safeguards:source.safeguards,index_image:source.index_image,catalog,commit:source.commit.clone()}.fingerprint()?;
        let target_binding=target.binding();let plan=key(b"rename-plan",&[&before.0,&expected.0,old.as_bytes(),name.as_bytes(),&target_binding.0]);
        Ok(Self{receipt:Receipt{repository:source.repository,tree:source.tree,plan,before,expected,target_binding,backup:None},name,old:Some(old),target})
    }
    pub fn manifest(&self,source:&Image,bundle:ContentRef)->Result<Manifest>{
        if source.repository!=self.receipt.repository||source.tree!=self.receipt.tree||source.fingerprint()?!=self.receipt.before{return Err(Error::Stale);}
        let mut m=source.catalog.clone();m.repository_key=self.receipt.repository.0.to_vec();m.plan_key=self.receipt.plan.0.to_vec();
        m.fingerprint=self.receipt.before.0.to_vec();m.bundle=Some(bundle);m.encode_checked()?;Ok(m)
    }
    /// Independent fully restored born history/layers and target stamp,
    /// persisted original raw index bytes, and exact archive digest.
    pub fn bind_backup<R:Read+Seek>(mut self,source:&Image,proof:&IndependentImage,restored:&CommitStamp,raw_index:&[u8],
        archive:&mut Archive<R>,canceled:impl FnMut()->bool)->Result<Self>{
        let i=proof.image();let bundle=archive.manifest().bundle.clone().ok_or(Error::Unverified)?;
        if i.repository==source.repository||i.tree==source.tree||i.catalog()!=source.catalog||restored!=&self.target||
            proof.digest()!=archive.initial_report().manifest_digest||*archive.manifest()!=self.manifest(source,bundle)?||
            raw_index.len()<12||!raw_index.starts_with(b"DIRC")||Key(Sha256::digest(raw_index).into())!=source.index_image{return Err(Error::Unverified);}
        self.receipt.backup=Some((Key(archive.verify(canceled)?.manifest_digest),source.index_image));Ok(self)
    }
    pub fn receipt(&self)->&Receipt{&self.receipt}
    /// Caller is responsible for explicit user confirmation and a verified
    /// independently persisted receipt. No L2 creation uses a reset recovery
    /// ticket or a mutable display alias. A duplicate never gets a new permit.
    pub fn confirm(self,ledger:&mut Ledger,stored:&[u8])->Result<(Task,Option<Pending>)>{
        if self.receipt.backup.is_some(){return Err(Error::Unverified);}
        self.submit(ledger,stored)
    }
    pub fn confirm_verified(self,ledger:&mut Ledger,stored:&[u8],raw_index:&[u8])->Result<(Task,Option<Pending>)>{
        self.receipt.check_raw(raw_index)?;self.submit(ledger,stored)
    }
    fn submit(self,ledger:&mut Ledger,stored:&[u8])->Result<(Task,Option<Pending>)>{
        self.receipt.check_stored(stored)?;
        let submission=ledger.submit(&self.receipt.confirmation())?;
        Ok((submission.task,submission.ticket.map(|ticket|Pending{receipt:self.receipt,name:self.name,old:self.old,target:self.target,ticket})))
    }
}
/// Opaque recovery metadata. Recovery must independently identify and verify
/// the actual bound target object using trusted plan/observation evidence.
#[derive(Clone)]
pub struct Receipt{repository:Key,tree:Key,plan:Key,before:Key,expected:Key,target_binding:Key,backup:Option<(Key,Key)>}
const MAGIC:&[u8]=b"GDBR\x01";
const MAGIC_BOUND:&[u8]=b"GDBR\x02";
impl Receipt{
    pub fn plan_key(&self)->Key{self.plan}
    pub fn encode(&self)->Vec<u8>{
        let mut out=if self.backup.is_some(){MAGIC_BOUND.to_vec()}else{MAGIC.to_vec()};for field in [self.repository,self.tree,self.plan,self.before,self.expected,self.target_binding]{
            out.extend_from_slice(&field.0);
        }if let Some((a,r))=self.backup{out.extend(a.0);out.extend(r.0);}out
    }
    pub fn decode(bytes:&[u8])->Result<Self>{
        let (body,bound)=if let Some(body)=bytes.strip_prefix(MAGIC_BOUND){(body,true)}else{(bytes.strip_prefix(MAGIC).ok_or(Error::Invalid)?,false)};
        if body.len()!=if bound{8*32}else{6*32}{return Err(Error::Invalid);}
        let mut fields=body.chunks_exact(32);let mut next=||fields.next().and_then(|v|v.try_into().ok()).map(Key).ok_or(Error::Invalid);
        Ok(Self{repository:next()?,tree:next()?,plan:next()?,before:next()?,expected:next()?,target_binding:next()?,backup:if bound{Some((next()?,next()?))}else{None}})
    }
    pub fn check_stored(&self,bytes:&[u8])->Result<()>{
        if bytes!=self.encode(){return Err(Error::Unverified);}Ok(())
    }
    pub fn check_raw(&self,raw:&[u8])->Result<()>{
        let (_,expected)=self.backup.ok_or(Error::Unverified)?;
        if raw.len()<12||!raw.starts_with(b"DIRC")||Key(Sha256::digest(raw).into())!=expected{return Err(Error::Unverified);}Ok(())
    }
    pub fn verify_backup(&self,stream:impl Read+Seek,raw:&[u8],canceled:impl FnMut()->bool)->Result<()>{
        self.check_raw(raw)?;let (expected,_)=self.backup.ok_or(Error::Unverified)?;let a=Archive::open(stream,canceled)?;
        a.manifest().check_binding(&self.repository.0,&self.plan.0,&self.before.0)?;
        if a.manifest().version!=1||a.manifest().bundle.is_none()||Key(a.initial_report().manifest_digest)!=expected{return Err(Error::Unverified);}Ok(())
    }
    pub(crate) fn load_record(l:&Ledger,b:&[u8])->Result<(Self,Task)>{
        let r=Self::decode(b)?;if r.backup.is_none(){return Err(Error::Unverified);}let t=l.lookup_plan(r.repository,r.plan)?.ok_or(Error::Stale)?;
        if l.verify_identity(t.id,&r.confirmation())?!=t{return Err(Error::Stale);}Ok((r,t))
    }
    pub(crate) fn matches_completed(&self,observation:&Observation)->Result<bool>{Ok(matches!(self.compare(observation,false)?,Outcome::Completed(_)))}
    fn confirmation(&self)->Confirmation{
        let (objects,index)=index_transaction::resource_keys(self.repository,self.tree);
        let mut resources=vec![objects,first_commit::reference_resource(self.repository)];if self.backup.is_some(){resources.push(index);}
        Confirmation{plan:self.plan,dedup:key(b"receipt",&[&self.encode()]),fingerprint:self.before,repository:self.repository,
            intent:ledger::Intent::Branch,resources}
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
pub struct Pending{receipt:Receipt,name:String,old:Option<String>,target:CommitStamp,ticket:ledger::Ticket}
pub struct Active{receipt:Receipt,name:String,old:Option<String>,target:CommitStamp,running:ledger::Running}
impl Pending{
    pub fn claim(self,ledger:&mut Ledger)->Result<Active>{let running=ledger.claim(self.ticket)?;
        Ok(Active{receipt:self.receipt,name:self.name,old:self.old,target:self.target,running})}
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
    fn prepare_rename(&mut self,_old:&str,_new:&str,_target:&CommitStamp)->Result<()>{Err(Error::Unsupported)}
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
            self.validate(ledger,&lock)?;if let Some(old)=&self.old{lock.prepare_rename(old,&self.name,&self.target)?;}else{lock.prepare(&self.name,&self.target)?;}self.validate(ledger,&lock)?;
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
        let receipt=Receipt{repository:Key([1;32]),tree:Key([2;32]),plan:Key([3;32]),before:Key([4;32]),expected:Key([5;32]),target_binding:Key([6;32]),backup:None};
        let (objects,index)=index_transaction::resource_keys(receipt.repository,receipt.tree);
        let other=Confirmation{plan:Key([7;32]),dedup:Key([8;32]),fingerprint:Key([9;32]),repository:receipt.repository,
            intent:ledger::Intent::Commit,resources:vec![objects,index,first_commit::reference_resource(receipt.repository)]};
        let ticket=ledger.submit(&other).unwrap().ticket.unwrap();let _running=ledger.claim(ticket).unwrap();
        let branch=ledger.submit(&receipt.confirmation()).unwrap().ticket.unwrap();
        assert!(matches!(ledger.claim(branch),Err(ledger::Error::Busy)));
        assert!(ledger.submit(&receipt.confirmation()).unwrap().ticket.is_none());
    }
}
