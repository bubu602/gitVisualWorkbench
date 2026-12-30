//! GD-214 durable, observation-only restoration evidence. This module cannot
//! create a worktree, read a pathname, claim a ledger permit or run Git. The
//! independently reconstructed image and directory seal originate in a trusted
//! adapter and a checked archive. Ordinary restore execution is still gated.
use crate::{backup_archive::Archive,backup_manifest::Manifest,index_transaction::{Error,Result,Image,IndependentImage},
    task_ledger::Key,task_store::{Kind,RecordSpec,Store},unborn_restore::VerifiedUnbornRestore};
use sha2::{Digest,Sha256};
use std::io::{Read,Seek,Cursor};
const MAGIC:&[u8]=b"GDRR\x01";
fn key(domain:&[u8],fields:&[&[u8]])->Key{
    let mut d=Sha256::new();d.update(b"gitdock/restore-readback/v1/");d.update(domain);
    for f in fields{d.update((f.len() as u64).to_be_bytes());d.update(f);}Key(d.finalize().into())
}
fn catalog(m:&Manifest)->Result<Manifest>{
    let mut copy=m.clone();copy.repository_key.clear();copy.plan_key.clear();copy.fingerprint.clear();copy.bundle=None;copy.raw_index=None;
    copy.encode_layers()?;Ok(copy)
}
pub struct Observation{
    pub repository:Key,pub tree:Key,
    /// Canonical live physical identity, not an echoed UI path or input digest.
    pub directory_seal:Key,
    pub catalog:Manifest,
}
impl Observation{
    pub fn born(i:&Image,directory_seal:Key)->Self{
        Self{repository:i.repository,tree:i.tree,directory_seal,catalog:i.catalog()}
    }
}
/// Only true if every layer still matches a previously verified independent
/// restoration. Divergence is never a signal to repeat restoration.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct Comparison{
    pub identity_matches:bool,pub format_matches:bool,pub head_matches:bool,
    pub refs_match:bool,pub index_matches:bool,pub worktree_matches:bool,
}
impl Comparison{
    pub fn exact(&self)->bool{self.identity_matches&&self.format_matches&&self.head_matches&&self.refs_match&&self.index_matches&&self.worktree_matches}
}
#[derive(Clone)]
pub struct Receipt{
    archive:Key,source:Key,destination:Key,tree:Key,directory_seal:Key,layers:Key,
}
impl Receipt{
    fn issue<R:Read+Seek>(archive:&mut Archive<R>,proof_digest:[u8;32],observation:&Observation,canceled:impl FnMut()->bool)->Result<Self>{
        let report=archive.verify(canceled)?;
        if report.manifest_digest!=proof_digest{return Err(Error::Unverified);}
        let source=Key(archive.manifest().repository_key.as_slice().try_into().map_err(|_|Error::Invalid)?);
        if observation.repository==source||observation.directory_seal==Key([0;32])||
            observation.repository==Key([0;32])||observation.tree==Key([0;32]){return Err(Error::Unverified);}
        let expected=catalog(archive.manifest())?;
        if expected!=observation.catalog{return Err(Error::Unverified);}
        let layers=key(b"layers",&[&expected.encode_layers()?]);
        Ok(Self{archive:Key(report.manifest_digest),source,destination:observation.repository,
            tree:observation.tree,directory_seal:observation.directory_seal,layers})
    }
    pub fn from_born<R:Read+Seek>(archive:&mut Archive<R>,proof:&IndependentImage,fresh:&Observation,canceled:impl FnMut()->bool)->Result<Self>{
        let i=proof.image();
        if fresh.repository!=i.repository||fresh.tree!=i.tree||fresh.catalog!=i.catalog(){return Err(Error::Unverified);}
        Self::issue(archive,proof.digest(),fresh,canceled)
    }
    pub fn from_unborn<R:Read+Seek>(archive:&mut Archive<R>,proof:&VerifiedUnbornRestore,fresh:&Observation,canceled:impl FnMut()->bool)->Result<Self>{
        let i=proof.image();
        if fresh.repository!=i.repository||fresh.tree!=i.tree||fresh.catalog!=i.catalog{return Err(Error::Unverified);}
        Self::issue(archive,proof.digest(),fresh,canceled)
    }
    fn encode(&self)->Vec<u8>{
        let mut out=MAGIC.to_vec();for f in [self.archive,self.source,self.destination,self.tree,self.directory_seal,self.layers]{out.extend_from_slice(&f.0);}out
    }
    fn decode(bytes:&[u8])->Result<Self>{
        let b=bytes.strip_prefix(MAGIC).ok_or(Error::Invalid)?;
        if b.len()!=6*32{return Err(Error::Invalid);}
        let mut chunks=b.chunks_exact(32);let mut get=||chunks.next().and_then(|v|v.try_into().ok()).map(Key).ok_or(Error::Invalid);
        Ok(Self{archive:get()?,source:get()?,destination:get()?,tree:get()?,directory_seal:get()?,layers:get()?})
    }
    pub fn spec(&self)->RecordSpec{
        let b=self.encode();RecordSpec{kind:Kind::Receipt,id:key(b"record",&[&b]),len:b.len() as u64,digest:Key(Sha256::digest(&b).into())}
    }
    pub fn persist(&self,store:&Store,canceled:impl FnMut()->bool)->Result<RecordSpec>{
        let spec=self.spec();store.publish(spec,Cursor::new(self.encode()),canceled).map_err(|_|Error::Unverified)?;Ok(spec)
    }
    pub fn reopen(store:&Store,spec:RecordSpec,canceled:impl FnMut()->bool)->Result<Self>{
        if spec.kind!=Kind::Receipt||spec.len!=(MAGIC.len()+6*32) as u64{return Err(Error::Invalid);}
        let mut bytes=Vec::new();store.read(spec,canceled).map_err(|_|Error::Unverified)?.read_to_end(&mut bytes).map_err(|_|Error::Unverified)?;
        let receipt=Self::decode(&bytes)?;let exact=receipt.spec();
        if exact.id!=spec.id||exact.digest!=spec.digest||exact.len!=spec.len{return Err(Error::Unverified);}Ok(receipt)
    }
    /// Caller re-observes a stopped restored destination and supplies its
    /// current physical identity. Wrong identities fail closed before layer
    /// comparisons. No archive content, path, hash or secret is emitted.
    pub fn compare<R:Read+Seek>(&self,archive:&mut Archive<R>,actual:&Observation,canceled:impl FnMut()->bool)->Result<Comparison>{
        let report=archive.verify(canceled)?;
        if self.archive!=Key(report.manifest_digest)||archive.manifest().repository_key!=self.source.0{return Err(Error::Unverified);}
        let expected=catalog(archive.manifest())?;
        if self.layers!=key(b"layers",&[&expected.encode_layers()?]){return Err(Error::Unverified);}
        let identity_matches=actual.repository==self.destination&&actual.tree==self.tree&&actual.directory_seal==self.directory_seal;
        if !identity_matches{return Ok(Comparison{identity_matches:false,format_matches:false,head_matches:false,refs_match:false,index_matches:false,worktree_matches:false});}
        actual.catalog.encode_layers()?;
        Ok(Comparison{identity_matches,format_matches:actual.catalog.version==expected.version&&actual.catalog.object_format==expected.object_format&&actual.catalog.platform==expected.platform,
            head_matches:actual.catalog.head_oid==expected.head_oid&&actual.catalog.head_ref==expected.head_ref&&actual.catalog.target_oid==expected.target_oid,
            refs_match:actual.catalog.refs==expected.refs,index_matches:actual.catalog.index==expected.index,worktree_matches:actual.catalog.worktree==expected.worktree})
    }
}
