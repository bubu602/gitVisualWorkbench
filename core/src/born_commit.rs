//! Commit-specific typed expected-old coordinator for a reviewed ordinary
//! born repository. Not connected to normal IPC or user repositories.
//! An adapter must establish all physical identities and actual staged tree;
//! verify objects, complete history bundle, independent restoration and
//! durable store; retain index/native ref locks and never retry publication.
use crate::{backup_archive::Archive,backup_manifest::{Manifest,ContentRef},first_commit::{Image,CommitStamp,reference_resource},
    index_transaction::{Error,Result,Publication,IndependentImage,resource_keys},
    task_ledger::{self as ledger,Ledger,Key,Confirmation,State,Task,Outcome}};
use sha2::{Digest,Sha256};
use std::io::{Read,Seek};
fn key(domain:&[u8],parts:&[&[u8]])->Key{
    let mut d=Sha256::new();d.update(b"gitdock/born-commit/v1/");d.update(domain);
    for p in parts{d.update((p.len() as u64).to_be_bytes());d.update(p);}Key(d.finalize().into())
}
fn parent(raw:&[u8],old:&CommitStamp,candidate:&CommitStamp)->Result<()>{
    if raw.len()>16*1024*1024||candidate.parents!=1||candidate.oid==old.oid||candidate.payload_digest!=Key(Sha256::digest(raw).into()){return Err(Error::Unverified);}
    let n=raw.windows(2).position(|v|v==b"\n\n").ok_or(Error::Unverified)?;
    let mut lines=raw[..n].split(|b|*b==b'\n');
    let mut tree=b"tree ".to_vec();tree.extend_from_slice(&candidate.tree_oid);
    let mut p=b"parent ".to_vec();p.extend_from_slice(&old.oid);
    if lines.next()!=Some(tree.as_slice())||lines.next()!=Some(p.as_slice())||
        lines.any(|l|l.starts_with(b"parent ")||l.starts_with(b"tree "))||
        candidate.message_digest!=Key(Sha256::digest(&raw[n+2..]).into()){return Err(Error::Unverified);}Ok(())
}
/// Strict amend profile: unsigned, direct root or one-parent commit, exact
/// same tree, exact parent bytes and exact original author identity/date.
pub(crate) fn amend_parents(raw:&[u8],stamp:&CommitStamp)->Result<Vec<u8>>{
    if raw.len()>16*1024*1024||stamp.parents>1||stamp.payload_digest!=Key(Sha256::digest(raw).into()){return Err(Error::Unverified);}
    let n=raw.windows(2).position(|v|v==b"\n\n").ok_or(Error::Unverified)?;
    if stamp.message_digest!=Key(Sha256::digest(&raw[n+2..]).into()){return Err(Error::Unverified);}
    let mut lines=raw[..n].split(|b|*b==b'\n');
    let mut tree=b"tree ".to_vec();tree.extend_from_slice(&stamp.tree_oid);
    if lines.next()!=Some(tree.as_slice()){return Err(Error::Unverified);}
    let mut parent=Vec::new();
    if stamp.parents==1{
        let v=lines.next().and_then(|l|l.strip_prefix(b"parent ")).ok_or(Error::Unverified)?;
        if v.len()!=stamp.oid.len()||!v.iter().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(b))||v.iter().all(|b|*b==b'0'){return Err(Error::Unverified);}
        parent.extend_from_slice(b"parent ");parent.extend_from_slice(v);parent.push(b'\n');
    }
    if !lines.next().is_some_and(|x|x.starts_with(b"author "))||!lines.next().is_some_and(|x|x.starts_with(b"committer "))||lines.next().is_some(){return Err(Error::Unsupported);}
    Ok(parent)
}
/// Keep the byte-exact original author header, including timestamp and offset.
pub(crate) fn amend_author<'a>(raw:&'a [u8],stamp:&CommitStamp)->Result<&'a str>{
    amend_parents(raw,stamp)?;
    let n=raw.windows(2).position(|v|v==b"\n\n").ok_or(Error::Unverified)?;
    let line=raw[..n].split(|b|*b==b'\n').nth(1+stamp.parents as usize).ok_or(Error::Unverified)?;
    let text=std::str::from_utf8(line).map_err(|_|Error::Unsupported)?;
    if text.len()>512||text.chars().any(char::is_control){return Err(Error::Unsupported);}
    let value=text.strip_prefix("author ").ok_or(Error::Unverified)?;
    let (identity,date)=value.rsplit_once("> ").ok_or(Error::Unsupported)?;
    let (name,email)=identity.split_once(" <").ok_or(Error::Unsupported)?;
    if name.is_empty()||name.trim()!=name||email.is_empty()||name.contains(['<','>'])||email.contains(['<','>',' ']){return Err(Error::Unsupported);}
    let (secs,zone)=date.split_once(' ').ok_or(Error::Unsupported)?;
    if secs.is_empty()||!secs.bytes().all(|b|b.is_ascii_digit())||secs.parse::<u64>().is_err()||
        zone.len()!=5||!matches!(zone.as_bytes()[0],b'+'|b'-')||!zone.as_bytes()[1..].iter().all(u8::is_ascii_digit)||
        &zone[1..3]>"23"||&zone[3..5]>"59"{return Err(Error::Unsupported);}
    Ok(text)
}
pub(crate) fn verify_amend(old_raw:&[u8],old:&CommitStamp,candidate_raw:&[u8],candidate:&CommitStamp)->Result<()>{
    if old.tree_oid!=candidate.tree_oid||old.parents!=candidate.parents||old.oid==candidate.oid||old.message_digest==candidate.message_digest||
        amend_parents(old_raw,old)?!=amend_parents(candidate_raw,candidate)?||
        amend_author(old_raw,old)?!=amend_author(candidate_raw,candidate)?{return Err(Error::Unverified);}
    Ok(())
}
/// Validate the native two-parent tracked-only stash and its native index
/// parent, not an arbitrary commit/ref. Both trees are the complete stage.
pub(crate) fn verify_stash(raw:&[u8],candidate:&CommitStamp,index_raw:&[u8],index:&CommitStamp,old:&CommitStamp,message:&[u8])->Result<()>{
    if candidate.parents!=2||index.parents!=1||candidate.tree_oid!=index.tree_oid||candidate.tree_oid==old.tree_oid||
        candidate.oid==index.oid||candidate.oid==old.oid||index.oid==old.oid||
        candidate.payload_digest!=Key(Sha256::digest(raw).into())||candidate.message_digest!=Key(Sha256::digest(message).into()){
        return Err(Error::Unverified);
    }
    parent(index_raw,old,index)?;
    let split=raw.windows(2).position(|x|x==b"\n\n").ok_or(Error::Unverified)?;
    let mut lines=raw[..split].split(|b|*b==b'\n');
    let tree=[b"tree ".as_slice(),&candidate.tree_oid].concat();let first=[b"parent ".as_slice(),&old.oid].concat();let second=[b"parent ".as_slice(),&index.oid].concat();
    if lines.next()!=Some(tree.as_slice())||lines.next()!=Some(first.as_slice())||lines.next()!=Some(second.as_slice())||
        !lines.next().is_some_and(|l|l.starts_with(b"author "))||!lines.next().is_some_and(|l|l.starts_with(b"committer "))||lines.next().is_some()||
        &raw[split+2..]!=message||!message.starts_with(b"On main: ")||message.iter().any(|b|*b<32||*b==127){return Err(Error::Unverified);}
    Ok(())
}
pub(crate) fn stash_safeguard(base:Key,stash:&CommitStamp,index:&CommitStamp)->Key{key(b"stash-safeguard",&[&base.0,&stash.binding().0,&index.binding().0])}
pub struct Review{initial:Manifest,old:CommitStamp,candidate:CommitStamp,repository:Key,tree:Key,before:Key,expected:Key,plan:Key,raw_index:Key,staged_tree:Vec<u8>}
impl Review{
    pub fn prepare(source:&Image,message:&str,staged_tree:&[u8],candidate:CommitStamp,raw_candidate:&[u8])->Result<Self>{
        Self::prepare_profile(source,message,staged_tree,candidate,raw_candidate,None)
    }
    pub(crate) fn prepare_amend(source:&Image,message:&str,staged_tree:&[u8],candidate:CommitStamp,raw_candidate:&[u8],raw_old:&[u8])->Result<Self>{
        Self::prepare_profile(source,message,staged_tree,candidate,raw_candidate,Some(raw_old))
    }
    fn prepare_profile(source:&Image,message:&str,staged_tree:&[u8],candidate:CommitStamp,raw_candidate:&[u8],raw_old:Option<&[u8]>)->Result<Self>{
        crate::commit_review::validate_message(message).map_err(|_|Error::Invalid)?;
        if source.catalog.version!=1||source.catalog.index.is_empty(){return Err(Error::Unsupported);}
        let old=source.commit.clone().ok_or(Error::Unverified)?;
        old.validate(source.catalog.object_format())?;candidate.validate(source.catalog.object_format())?;
        if candidate.message_digest!=Key(Sha256::digest(message.as_bytes()).into()){return Err(Error::Unverified);}
        if let Some(raw_old)=raw_old{verify_amend(raw_old,&old,raw_candidate,&candidate)?;}
        else{if candidate.tree_oid!=staged_tree{return Err(Error::Unverified);}parent(raw_candidate,&old,&candidate)?;}
        let before=source.fingerprint()?;let mut expected_catalog=source.catalog.clone();
        let target=expected_catalog.refs.iter_mut().find(|r|r.name==source.catalog.head_ref).ok_or(Error::Unverified)?;
        if target.oid!=old.oid{return Err(Error::Unverified);}
        target.oid=candidate.oid.clone();expected_catalog.head_oid=candidate.oid.clone();expected_catalog.target_oid=candidate.oid.clone();
        let expected=Image{repository:source.repository,tree:source.tree,safeguards:source.safeguards,index_image:source.index_image,
            catalog:expected_catalog,commit:Some(candidate.clone())}.fingerprint()?;
        let plan=key(if raw_old.is_some(){b"amend-plan"}else{b"plan"},&[&before.0,&expected.0,&old.binding().0,&candidate.binding().0]);
        Ok(Self{initial:source.catalog.clone(),old,candidate,repository:source.repository,tree:source.tree,before,expected,plan,raw_index:source.index_image,staged_tree:staged_tree.to_vec()})
    }
    pub(crate) fn prepare_stash(source:&Image,staged_tree:&[u8],candidate:CommitStamp,raw:&[u8],index:&CommitStamp,index_raw:&[u8],message:&[u8])->Result<Self>{
        let old=source.commit.clone().ok_or(Error::Unverified)?;
        old.validate(source.catalog.object_format())?;candidate.validate(source.catalog.object_format())?;index.validate(source.catalog.object_format())?;
        if source.catalog.version!=1||source.catalog.refs.len()!=1||source.catalog.refs[0].name!=b"refs/heads/main"||source.catalog.head_ref!=b"refs/heads/main"||
            source.catalog.index.is_empty()||source.catalog.index.len()!=source.catalog.worktree.len()||candidate.tree_oid!=staged_tree||
            !source.catalog.index.iter().zip(&source.catalog.worktree).all(|(i,w)|i.path_key==w.path_key&&i.blob==w.content&&i.mode==(0o100000|w.mode)){
            return Err(Error::Unverified);
        }
        verify_stash(raw,&candidate,index_raw,index,&old,message)?;
        let before=source.fingerprint()?;
        // The v1 archive intentionally represents branch refs only. Bind
        // the verified stash stamp in a disjoint post-state safeguard, not
        // by widening the manifest/ref-restore format.
        let expected=Image{repository:source.repository,tree:source.tree,safeguards:stash_safeguard(source.safeguards,&candidate,index),index_image:source.index_image,
            catalog:source.catalog.clone(),commit:Some(old.clone())}.fingerprint()?;
        let plan=key(b"stash-plan",&[&before.0,&expected.0,&old.binding().0,&candidate.binding().0,&index.binding().0]);
        Ok(Self{initial:source.catalog.clone(),old,candidate,repository:source.repository,tree:source.tree,before,expected,plan,raw_index:source.index_image,staged_tree:staged_tree.to_vec()})
    }
    pub fn plan_key(&self)->Key{self.plan}
    pub fn manifest(&self,source:&Image,bundle:ContentRef)->Result<Manifest>{
        if source.repository!=self.repository||source.tree!=self.tree||source.fingerprint()?!=self.before{return Err(Error::Stale);}
        let mut m=self.initial.clone();m.repository_key=self.repository.0.to_vec();m.plan_key=self.plan.0.to_vec();m.fingerprint=self.before.0.to_vec();m.bundle=Some(bundle);m.encode_checked()?;Ok(m)
    }
    /// Restore proof's actual commit stamp and exact staged tree must come
    /// from independently observed native object/index bytes, not user text.
    pub fn verify<R:Read+Seek>(self,source:&Image,proof:&IndependentImage,restored_stamp:&CommitStamp,restored_staged_tree:&[u8],
        archive:&mut Archive<R>,canceled:impl FnMut()->bool)->Result<Prepared>{
        let i=proof.image();let bundle=archive.manifest().bundle.clone().ok_or(Error::Unverified)?;
        if i.repository==source.repository||i.tree==source.tree||i.catalog()!=self.initial||restored_stamp!=&self.old||
            restored_staged_tree!=self.staged_tree||proof.digest()!=archive.initial_report().manifest_digest||*archive.manifest()!=self.manifest(source,bundle)?{return Err(Error::Unverified);}
        let archive=Key(archive.verify(canceled)?.manifest_digest);
        Ok(Prepared{receipt:Receipt{repository:self.repository,tree:self.tree,plan:self.plan,before:self.before,expected:self.expected,archive,raw_index:self.raw_index},old:self.old,candidate:self.candidate})
    }
}
const MAGIC:&[u8]=b"GDBC\x02";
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
        Confirmation{plan:self.plan,dedup:key(b"receipt",&[&self.encode()]),fingerprint:self.before,repository:self.repository,intent:ledger::Intent::Commit,
            resources:vec![objects,index,reference_resource(self.repository)]}}
    pub fn load_unresolved(l:&Ledger,entry:&ledger::Unresolved,bytes:&[u8])->Result<Self>{
        let r=Self::decode(bytes)?;if entry.intent!=ledger::Intent::Commit||entry.plan!=r.plan||l.verify_identity(entry.task.id,&r.confirmation())?!=entry.task{return Err(Error::Stale);}Ok(r)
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
pub struct Prepared{receipt:Receipt,old:CommitStamp,candidate:CommitStamp}
pub struct Pending{receipt:Receipt,old:CommitStamp,candidate:CommitStamp,ticket:ledger::Ticket}
pub struct Active{receipt:Receipt,old:CommitStamp,candidate:CommitStamp,running:ledger::Running}
impl Prepared{
    pub fn receipt(&self)->&Receipt{&self.receipt}
    pub fn confirm(self,l:&mut Ledger,stored:&[u8],stored_raw:&[u8])->Result<(Task,Option<Pending>)>{
        self.receipt.verify_raw_index(stored_raw)?;
        if stored!=self.receipt.encode(){return Err(Error::Unverified);}
        let s=l.submit(&self.receipt.confirmation())?;
        Ok((s.task,s.ticket.map(|ticket|Pending{receipt:self.receipt,old:self.old,candidate:self.candidate,ticket})))
    }
}
impl Pending{pub fn claim(self,l:&mut Ledger)->Result<Active>{
    Ok(Active{receipt:self.receipt,old:self.old,candidate:self.candidate,running:l.claim(self.ticket)?})
}}
/// Adapter must hold both index and native expected-old prepared ref locks,
/// verify actual candidate objects and staged tree, never retry a publication.
pub trait LockedBornCommit{
    fn observe(&self)->Result<Image>;
    fn verify_backup(&self,r:&Receipt)->Result<CheckedBackup>;
    fn verify_raw_index(&self,r:&Receipt)->Result<()>;
    fn prepare(&mut self,old:&CommitStamp,candidate:&CommitStamp)->Result<()>;
    fn publish(self)->Publication;
}
pub trait RecoveryGuard{
    fn verify_backup(&self,r:&Receipt)->Result<CheckedBackup>;
    fn verify_raw_index(&self,r:&Receipt)->Result<()>;
    fn observe_after_stop(&self,t:Task)->Result<Image>;
}
impl Active{
    pub fn task_id(&self)->i64{self.running.task_id()}
    fn validate(&self,l:&Ledger,lock:&impl LockedBornCommit)->Result<()>{
        if lock.verify_backup(&self.receipt)?.0!=self.receipt.archive||lock.observe()?.fingerprint()?!=self.receipt.before{return Err(Error::Stale);}
        lock.verify_raw_index(&self.receipt)?;
        match l.current_claim(&self.running)?.state{State::Running=>Ok(()),State::CancelRequested=>Err(Error::Canceled),_=>Err(Error::Stale)}
    }
    pub fn execute<L:LockedBornCommit>(self,l:&mut Ledger,acquire:impl FnOnce()->Result<L>,readback:impl FnOnce()->Result<Image>)->Result<Task>{
        let prepared=(||{if l.current_claim(&self.running)?.state!=State::Running{return Err(Error::Canceled);}
            let mut lock=acquire()?;self.validate(l,&lock)?;lock.prepare(&self.old,&self.candidate)?;self.validate(l,&lock)?;Ok::<_,Error>(lock)})();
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
