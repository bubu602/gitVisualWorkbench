//! Independent proof for the distinct backup v2 profile (unborn symbolic HEAD,
//! zero refs and no historical bundle). This core has no Git, filesystem,
//! source path, overwrite, production adapter or commit authorization.
use crate::{backup_archive::Archive,backup_manifest::{Manifest,ObjectFormat,Platform,IndexEntry,WorktreeEntry,UNBORN_VERSION},
    index_transaction::{Error,Result},task_ledger::Key};
use std::io::{Read,Seek};

/// Trusted adapter owns a newly initialized independent repository with an
/// unborn HEAD, no refs, a new index and object store. `read_back` must observe
/// actual contents and destination identity, not merely echo received data.
pub trait UnbornRestoreTarget {
    fn identity(&self)->Result<(Key,Key)>;
    fn add_index(&mut self,entry:&IndexEntry,data:&[u8])->Result<()>;
    fn create_worktree(&mut self,entry:&WorktreeEntry,data:Option<&[u8]>)->Result<()>;
    fn read_back(self)->Result<UnbornImage>;
}

pub struct UnbornImage{pub repository:Key,pub tree:Key,pub catalog:Manifest}
pub struct VerifiedUnbornRestore{image:UnbornImage,digest:[u8;32]}
impl VerifiedUnbornRestore{
    pub fn image(&self)->&UnbornImage{&self.image}
    pub fn digest(&self)->[u8;32]{self.digest}
}

/// A successful reconstruction is not a reusable execution ticket or a
/// durable backup certificate. A failed destination may be partial and must
/// not be resumed; use a fresh independent destination and recheck archive.
pub fn restore_unborn<R:Read+Seek,D:UnbornRestoreTarget>(archive:&mut Archive<R>,expected_digest:[u8;32],
    create:impl FnOnce(ObjectFormat,Platform,&[u8])->Result<D>,mut canceled:impl FnMut()->bool)->Result<VerifiedUnbornRestore>{
    if canceled(){return Err(Error::Canceled);}
    if archive.initial_report().manifest_digest!=expected_digest{return Err(Error::Unverified);}
    archive.verify(&mut canceled)?;
    let mut catalog=archive.manifest().clone();
    if catalog.version!=UNBORN_VERSION||catalog.bundle.is_some(){return Err(Error::Unsupported);}
    let source=Key(catalog.repository_key.as_slice().try_into().map_err(|_|Error::Unverified)?);
    catalog.repository_key.clear();catalog.plan_key.clear();catalog.fingerprint.clear();catalog.encode_layers()?;
    if canceled(){return Err(Error::Canceled);}
    let mut target=create(catalog.object_format(),catalog.platform(),&catalog.head_ref)?;
    let identity=target.identity()?;
    if identity.0==source{return Err(Error::Unverified);}
    let mut data=Vec::new();
    for entry in &catalog.index{
        if canceled(){return Err(Error::Canceled);}
        data.clear();archive.copy_to(entry.blob.as_ref().ok_or(Error::Unverified)?,&mut data,&mut canceled)?;
        if canceled(){return Err(Error::Canceled);}
        if target.identity()?!=identity{return Err(Error::Unverified);}
        target.add_index(entry,&data)?;
        if target.identity()?!=identity{return Err(Error::Unverified);}
    }
    for entry in &catalog.worktree{
        if canceled(){return Err(Error::Canceled);}
        data.clear();if let Some(content)=&entry.content{archive.copy_to(content,&mut data,&mut canceled)?;}
        if canceled(){return Err(Error::Canceled);}
        if target.identity()?!=identity{return Err(Error::Unverified);}
        target.create_worktree(entry,entry.content.as_ref().map(|_|data.as_slice()))?;
        if target.identity()?!=identity{return Err(Error::Unverified);}
    }
    if canceled(){return Err(Error::Canceled);}
    if target.identity()?!=identity{return Err(Error::Unverified);}
    let image=target.read_back()?;
    if (image.repository,image.tree)!=identity||image.catalog!=catalog{return Err(Error::Unverified);}
    image.catalog.encode_layers()?;
    if canceled(){return Err(Error::Canceled);}
    archive.verify(canceled)?;
    Ok(VerifiedUnbornRestore{image,digest:expected_digest})
}
