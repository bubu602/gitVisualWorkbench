//! Selected stage/unstage transaction for a genuinely unborn repository,
//! including the absent index entry. No Git command or storage adapter here.
//! Trusted adapters construct exact candidate index bytes in independent
//! storage, observe every logical layer and own exclusion. Never a production
//! permission, fallback whole-file action or reusable execution capability.
use crate::{backup_archive::Archive,backup_manifest::{Manifest,IndexEntry,EntryKind,ContentRef,ObjectFormat,UNBORN_VERSION},
    first_commit::{self,Image},index_transaction::{self,Error,Result,Publication},selection::{Binding,Blob,EditId,Intent,Plan,Snapshot},
    task_ledger::{self as ledger,Confirmation,Key,Ledger,Outcome,State,Task},unborn_restore::VerifiedUnbornRestore};
use sha2::{Digest,Sha256};
use std::io::{Read,Seek};
fn key(domain:&[u8],parts:&[&[u8]])->Key{
    let mut d=Sha256::new();d.update(b"gitdock/unborn-index/v1/");d.update(domain);
    for p in parts{d.update((p.len() as u64).to_be_bytes());d.update(p);}Key(d.finalize().into())
}
fn hex(k:Key)->String{k.0.iter().map(|b|format!("{b:02x}")).collect()}
fn cref(bytes:&[u8])->ContentRef{ContentRef{digest:Sha256::digest(bytes).to_vec(),length:bytes.len() as u64}}
fn oid(v:&[u8],fmt:ObjectFormat)->bool{
    v.len()==match fmt{ObjectFormat::Sha1=>40,ObjectFormat::Sha256=>64,_=>0}&&
        v.iter().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(b))&&v.iter().any(|b|*b!=b'0')
}
/// Exact Git object ID and physical candidate index digest from independently
/// generated index bytes. Missing resulting entry has an empty object ID.
#[derive(Clone,PartialEq,Eq)]
pub struct Candidate{pub oid:Vec<u8>,pub index_image:Key}
pub struct Review{receipt:Receipt,initial:Manifest,plan:Plan,candidate:Candidate}
impl Review{
    pub fn binding(source:&Image,path:Vec<u8>,generation:u64,intent:Intent)->Result<Binding>{
        Ok(Binding{repository:hex(source.tree),snapshot:hex(source.fingerprint()?),generation,path_key:path,intent})
    }
    pub fn prepare(source:&Image,binding:Binding,old:Blob,live:Blob,selected:&[EditId],
        build:impl FnOnce(&Plan)->Result<Candidate>,canceled:impl FnMut()->bool)->Result<Self>{
        if source.catalog.version!=UNBORN_VERSION||source.commit.is_some()||binding.generation==0{return Err(Error::Unsupported);}
        let before=source.fingerprint()?;
        if binding!=Self::binding(source,binding.path_key.clone(),binding.generation,binding.intent)?{return Err(Error::Stale);}
        // The selected old and live blobs must match the complete observed
        // catalog, including absence, mode, raw content digest and length.
        let path=&binding.path_key;
        match (&old,source.catalog.index.iter().find(|e|&e.path_key==path)){
            (Blob::Missing,None)=>(),
            (Blob::Regular{mode,bytes},Some(e)) if *mode==e.mode&&e.blob.as_ref()==Some(&cref(bytes))=>(),
            _=>return Err(Error::Stale),
        }
        match (&live,source.catalog.worktree.iter().find(|e|&e.path_key==path)){
            (Blob::Regular{mode,bytes},Some(e)) if e.kind()==EntryKind::Regular&&e.content.as_ref()==Some(&cref(bytes))&&
                *mode==if e.mode&0o100!=0{0o100755}else{0o100644}=>(),
            _=>return Err(Error::Stale),
        }
        let (target,intent)=match binding.intent{Intent::Stage=>(live,ledger::Intent::Stage),Intent::Unstage=>(Blob::Missing,ledger::Intent::Unstage),Intent::ReadOnly=>return Err(Error::Unsupported)};
        let snap=Snapshot::from_raw(binding.clone(),old.clone(),target.clone(),canceled).map_err(Error::Selection)?;
        let plan=snap.plan(&binding,&old,&target,selected).map_err(Error::Selection)?;
        let candidate=build(&plan)?;
        let mut after=source.catalog.clone();
        after.index.retain(|e|e.path_key!=binding.path_key);
        match &plan.result{
            Blob::Regular{mode,bytes} if oid(&candidate.oid,after.object_format())=>{
                after.index.push(IndexEntry{path_key:binding.path_key.clone(),mode:*mode,oid:candidate.oid.clone(),blob:Some(cref(bytes))});
                after.index.sort_by(|a,b|a.path_key.cmp(&b.path_key));
            }
            Blob::Missing if candidate.oid.is_empty()=>(),
            _=>return Err(Error::Invalid),
        }
        let expected=Image{repository:source.repository,tree:source.tree,safeguards:source.safeguards,index_image:candidate.index_image,
            catalog:after,commit:None}.fingerprint()?;
        let mut edits=selected.to_vec();edits.sort_unstable();let mut ids=Vec::new();
        for e in edits{ids.extend(e.hunk.to_be_bytes());ids.push(if e.side==crate::selection::Side::Add{2}else{1});ids.extend(e.ordinal.to_be_bytes());}
        let order=if intent==ledger::Intent::Stage{1}else{2};
        let plan_key=key(b"plan",&[&before.0,&expected.0,&[order],binding.repository.as_bytes(),binding.snapshot.as_bytes(),&binding.generation.to_be_bytes(),&binding.path_key,&ids,&candidate.oid]);
        Ok(Self{receipt:Receipt{repository:source.repository,tree:source.tree,plan:plan_key,before,expected,backup:Key([0;32]),intent},
            initial:source.catalog.clone(),plan,candidate})
    }
    pub fn manifest(&self,source:&Image)->Result<Manifest>{
        if source.fingerprint()?!=self.receipt.before{return Err(Error::Stale);}
        let mut m=self.initial.clone();m.repository_key=source.repository.0.to_vec();m.plan_key=self.receipt.plan.0.to_vec();m.fingerprint=self.receipt.before.0.to_vec();m.encode_checked()?;Ok(m)
    }
    pub fn verify<R:Read+Seek>(mut self,source:&Image,restored:&VerifiedUnbornRestore,archive:&mut Archive<R>,canceled:impl FnMut()->bool)->Result<Prepared>{
        let i=restored.image();
        if i.repository==source.repository||i.tree==source.tree||i.catalog!=self.initial||
            restored.digest()!=archive.initial_report().manifest_digest||*archive.manifest()!=self.manifest(source)?{return Err(Error::Unverified);}
        self.receipt.backup=Key(archive.verify(canceled)?.manifest_digest);
        Ok(Prepared{receipt:self.receipt,plan:self.plan,candidate:self.candidate})
    }
}
#[derive(Clone)]
pub struct Receipt{repository:Key,tree:Key,plan:Key,before:Key,expected:Key,backup:Key,intent:ledger::Intent}
const MAGIC:&[u8]=b"GDUI\x01";
impl Receipt{
    pub fn plan_key(&self)->Key{self.plan}
    pub fn encode(&self)->Vec<u8>{
        let mut b=MAGIC.to_vec();b.push(if self.intent==ledger::Intent::Stage{1}else{2});
        for k in [self.repository,self.tree,self.plan,self.before,self.expected,self.backup]{b.extend(k.0);}b
    }
    fn decode(b:&[u8])->Result<Self>{
        let b=b.strip_prefix(MAGIC).ok_or(Error::Invalid)?;if b.len()!=193{return Err(Error::Invalid);}
        let intent=match b[0]{1=>ledger::Intent::Stage,2=>ledger::Intent::Unstage,_=>return Err(Error::Invalid)};
        let mut keys=b[1..].chunks_exact(32);let mut get=||keys.next().and_then(|v|v.try_into().ok()).map(Key).ok_or(Error::Invalid);
        Ok(Self{repository:get()?,tree:get()?,plan:get()?,before:get()?,expected:get()?,backup:get()?,intent})
    }
    fn confirmation(&self)->Confirmation{
        let (objects,index)=index_transaction::resource_keys(self.repository,self.tree);
        Confirmation{plan:self.plan,dedup:key(b"receipt",&[&self.encode()]),fingerprint:self.before,repository:self.repository,intent:self.intent,
            resources:vec![objects,index,first_commit::reference_resource(self.repository)]}
    }
    pub fn load_unresolved(l:&Ledger,entry:&ledger::Unresolved,b:&[u8])->Result<Self>{
        let r=Self::decode(b)?;
        if r.plan!=entry.plan||r.intent!=entry.intent||l.verify_identity(entry.task.id,&r.confirmation())?!=entry.task{return Err(Error::Stale);}Ok(r)
    }
    pub fn recheck_backup(&self,stream:impl Read+Seek,canceled:impl FnMut()->bool)->Result<CheckedBackup>{
        let a=Archive::open(stream,canceled)?;
        a.manifest().check_binding(&self.repository.0,&self.plan.0,&self.before.0)?;
        if a.manifest().version!=UNBORN_VERSION||Key(a.initial_report().manifest_digest)!=self.backup{return Err(Error::Unverified);}Ok(CheckedBackup(self.backup))
    }
    fn evidence(&self,tag:&[u8],observed:Key)->Key{key(b"outcome",&[&self.encode(),tag,&observed.0])}
    fn compare(&self,image:&Image,published:bool)->Result<Outcome>{
        if image.repository!=self.repository||image.tree!=self.tree{return Err(Error::Stale);}
        let observed=image.fingerprint()?;
        if observed==self.expected{return Ok(Outcome::Completed(self.evidence(b"verified",observed)));}
        if published||observed!=self.before{return Ok(Outcome::Partial(self.evidence(b"diverged",observed)));}
        Ok(Outcome::Unknown)
    }
    pub fn reconcile(&self,l:&mut Ledger,id:i64,guard:&impl RecoveryGuard)->Result<Task>{
        let task=l.verify_identity(id,&self.confirmation())?;
        if !matches!(task.state,State::Running|State::CancelRequested|State::Unknown|State::Partial){return Err(Error::Stale);}
        if guard.verify_backup(self)?.0!=self.backup{return Err(Error::Unverified);}
        let outcome=self.compare(&guard.observe_after_stop(task)?,false)?;
        if matches!((&task.state,&outcome),(State::Unknown,Outcome::Unknown)|(State::Partial,Outcome::Unknown|Outcome::Partial(_))){if l.get(id)?!=task{return Err(Error::Stale);}return Ok(task);}
        Ok(l.reconcile_after_verification(task,outcome)?)
    }
}
pub struct CheckedBackup(Key);
pub struct Prepared{receipt:Receipt,plan:Plan,candidate:Candidate}
pub struct Pending{receipt:Receipt,plan:Plan,candidate:Candidate,ticket:ledger::Ticket}
pub struct Active{receipt:Receipt,plan:Plan,candidate:Candidate,running:ledger::Running}
impl Prepared{
    pub fn receipt(&self)->&Receipt{&self.receipt}
    pub fn confirm(self,l:&mut Ledger,stored:&[u8])->Result<(Task,Option<Pending>)>{
        if stored!=self.receipt.encode(){return Err(Error::Unverified);}
        let s=l.submit(&self.receipt.confirmation())?;
        Ok((s.task,s.ticket.map(|ticket|Pending{receipt:self.receipt,plan:self.plan,candidate:self.candidate,ticket})))
    }
}
impl Pending{pub fn claim(self,l:&mut Ledger)->Result<Active>{Ok(Active{receipt:self.receipt,plan:self.plan,candidate:self.candidate,running:l.claim(self.ticket)?})}}
/// Own exact index lock and independent candidate bytes. No source object or
/// index changes during prepare. Publication must verify the raw candidate and
/// use one atomic index publication. Arbitrary external HEAD/ref exclusion
/// and platform lock durability remain prerequisites for production.
pub trait Locked{
    fn observe(&self)->Result<Image>;
    fn verify_backup(&self,r:&Receipt)->Result<CheckedBackup>;
    fn prepare(&mut self,p:&Plan,c:&Candidate)->Result<()>;
    fn publish(self)->Publication;
}
pub trait RecoveryGuard{fn observe_after_stop(&self,t:Task)->Result<Image>;fn verify_backup(&self,r:&Receipt)->Result<CheckedBackup>;}
impl Active{
    pub fn task_id(&self)->i64{self.running.task_id()}
    fn canceled(&self,l:&Ledger)->Result<()>{
        match l.current_claim(&self.running)?.state{State::Running=>Ok(()),State::CancelRequested=>Err(Error::Canceled),_=>Err(Error::Stale)}
    }
    fn validate(&self,l:&Ledger,g:&impl Locked)->Result<()>{
        if g.verify_backup(&self.receipt)?.0!=self.receipt.backup||g.observe()?.fingerprint()?!=self.receipt.before{return Err(Error::Stale);}
        self.canceled(l)
    }
    pub fn execute<L:Locked>(self,l:&mut Ledger,acquire:impl FnOnce()->Result<L>,readback:impl FnOnce()->Result<Image>)->Result<Task>{
        let pre=(||{self.canceled(l)?;let mut g=acquire()?;self.validate(l,&g)?;g.prepare(&self.plan,&self.candidate)?;self.validate(l,&g)?;Ok::<_,Error>(g)})();
        let g=match pre{Ok(g)=>g,Err(e)=>{let k=self.receipt.evidence(b"preflight",self.receipt.before);
            l.record_outcome(self.running,if e==Error::Canceled{Outcome::Canceled(k)}else{Outcome::Failed(k)})?;return Err(e);}};
        let outcome=match g.publish(){
            Publication::Unknown=>Outcome::Unknown,
            Publication::Rejected=>Outcome::Failed(self.receipt.evidence(b"rejected",self.receipt.before)),
            Publication::Published=>readback().and_then(|i|self.receipt.compare(&i,true)).unwrap_or(Outcome::Unknown),
        };
        Ok(l.record_outcome(self.running,outcome)?)
    }
}
