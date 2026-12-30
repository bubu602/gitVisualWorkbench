//! Strict loose-only physically anchored source read for private review.
//! Native Git never sees a source cwd, config, refs, object store or worktree.
use super::*;
use cap_std::fs::{Dir,OpenOptions};
use cap_fs_ext::{DirExt,MetadataExt as CapMetadataExt,OpenOptionsFollowExt,FollowSymlinks};
use crate::worktree_capture::{Reader,Observation,Body,EntryKind,EntryMetadata,open_root,same_volume_directory,same_volume_regular_file,dir_mount};
use std::{collections::{BTreeMap,BTreeSet},io::Write,os::unix::fs::{MetadataExt,OpenOptionsExt}};
const CAP:usize=4*1024*1024;
const MAX_OBJECTS:usize=96;
fn denied()->Failure{failure(ErrorCode::Unsupported,"双项预演仅支持直接本机普通仓库、安全配置和有界独立松散对象；未写入源仓库")}
fn stale()->Failure{failure(ErrorCode::StaleContext,"双项预演的源仓库路径、配置、引用或对象已改变，请刷新")}
fn check(c:&Cancel)->Result<()>{if *c.borrow(){Err(canceled())}else{Ok(())}}
fn identity(d:&Dir)->Result<(u64,u64)>{let m=d.dir_metadata().map_err(|_|denied())?;Ok((CapMetadataExt::dev(&m),CapMetadataExt::ino(&m)))}
fn owned(d:&Dir)->Result<()>{
    let m=d.try_clone().map_err(|_|denied())?.into_std_file().metadata().map_err(|_|denied())?;
    if !m.is_dir()||m.uid()!=unsafe{libc::geteuid()}||m.mode()&0o022!=0||m.mode()&0o500!=0o500{return Err(denied());}Ok(())
}
fn names(d:&Dir,c:&Cancel,cap:usize)->Result<Vec<String>>{
    let mut names=Vec::new();for entry in d.entries().map_err(|_|denied())?{check(c)?;if names.len()>=cap{return Err(limited());}names.push(entry.map_err(|_|denied())?.file_name().into_string().map_err(|_|denied())?);}
    names.sort();Ok(names)
}
fn child(parent:&Dir,name:&str,c:&Cancel)->Result<Dir>{
    if !names(parent,c,512)?.iter().any(|n|n==name){return Err(denied());}
    let before=parent.symlink_metadata(name).map_err(|_|denied())?;
    if !before.is_dir(){return Err(denied());}
    let d=parent.open_dir_nofollow(name).map_err(|_|denied())?;same_volume_directory(parent,&d)?;owned(&d)?;
    if identity(&d)?!=(CapMetadataExt::dev(&before),CapMetadataExt::ino(&before)){return Err(stale());}Ok(d)
}
fn anchor(ctx:&Context,c:&Cancel)->Result<(Dir,Dir)>{
    let root=Path::new(&ctx.repo.root);let meta_path=root.join(".git");
    let expected=ctx.opened_identity.ok_or_else(stale)?;
    if root!=ctx.cwd||meta_path!=Path::new(&ctx.repo.git_dir)||meta_path!=Path::new(&ctx.repo.common_dir)||ctx.repo.bare||ctx.repo.shallow||!ctx.repo.sequence.is_empty(){return Err(denied());}
    let r=open_root(root)?;owned(&r)?;
    let parent=open_root(root.parent().ok_or_else(denied)?)?;same_volume_directory(&parent,&r)?;
    let m=child(&r,".git",c)?;
    if expected!=[identity(&r)?,identity(&m)?,identity(&m)?]||meta_path.canonicalize().ok().as_ref()!=Some(&meta_path){return Err(stale());}
    Ok((r,m))
}
fn raw<'a>(files:&'a BTreeMap<String,Observation>,key:&str)->Result<&'a [u8]>{match &files.get(key).ok_or_else(denied)?.body{Body::Regular{bytes,..}=>Ok(bytes),_=>Err(denied())}}
fn capture(reader:&Reader,files:&mut BTreeMap<String,Observation>,key:&str,budget:&mut usize,c:&Cancel)->Result<()>{
    check(c)?;if files.contains_key(key){return Err(denied());}
    let o=reader.capture_owned_bounded(key.as_bytes(),*budget as u64,c)?;
    match &o.body{Body::Regular{bytes,..} if !bytes.is_empty()=>*budget=budget.checked_sub(bytes.len()).ok_or_else(limited)?,_=>return Err(denied())}
    files.insert(key.into(),o);Ok(())
}
fn absent(reader:&Reader,out:&mut BTreeMap<String,EntryMetadata>,key:&str,c:&Cancel)->Result<()>{
    let m=reader.observe_entry_metadata(key.as_bytes(),c)?;
    if m.kind!=EntryKind::Missing{return Err(if key.ends_with(".lock"){failure(ErrorCode::Busy,"双项预演的源仓库存在锁；不移除或继续")}else{denied()});}
    out.insert(key.into(),m);Ok(())
}
fn direct_ref(head:&[u8],ctx:&Context)->Result<String>{
    let r=head.strip_prefix(b"ref: refs/heads/").and_then(|s|s.strip_suffix(b"\n")).ok_or_else(denied)?;
    let name=std::str::from_utf8(r).map_err(|_|denied())?;
    if name.is_empty()||name.len()>80||!name.as_bytes()[0].is_ascii_alphanumeric()||!name.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))||name.ends_with('.')||name.ends_with(".lock")||name.contains(".."){return Err(denied());}
    let key=format!("refs/heads/{name}");if key!=ctx.head_ref_raw{return Err(stale());}Ok(key)
}
fn loose_envelope(raw:&[u8])->Result<usize>{
    use miniz_oxide::inflate::{TINFLStatus,core::{decompress,DecompressorOxide,inflate_flags}};
    const MAX:usize=512*1024;
    let mut state=DecompressorOxide::new();let mut bytes=vec![0u8;MAX+64];
    let flags=inflate_flags::TINFL_FLAG_PARSE_ZLIB_HEADER|inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    let(status,consumed,written)=decompress(&mut state,raw,&mut bytes,0,flags);
    if status==TINFLStatus::HasMoreOutput{return Err(limited());}
    if status!=TINFLStatus::Done||consumed!=raw.len()||written>bytes.len(){return Err(denied());}
    bytes.truncate(written);let split=bytes.iter().position(|b|*b==0).ok_or_else(denied)?;
    if split==0||split>63{return Err(denied());}
    let header=std::str::from_utf8(&bytes[..split]).map_err(|_|denied())?;
    let(kind,n)=header.split_once(' ').ok_or_else(denied)?;
    if !matches!(kind,"commit"|"tree"|"blob"|"tag")||n.is_empty()||n.len()>7||n.len()>1&&n.starts_with('0')||!n.bytes().all(|b|b.is_ascii_digit()){return Err(denied());}
    let size=n.parse::<usize>().map_err(|_|denied())?;if size>MAX{return Err(limited());}
    if bytes.len()-split-1!=size{return Err(denied());}Ok(written)
}
#[derive(PartialEq,Eq)]
pub(super) struct SourceImage{
    root:(u64,u64),meta:(u64,u64),mount:u64,dirs:BTreeMap<String,(u64,u64)>,
    files:BTreeMap<String,Observation>,absences:BTreeMap<String,EntryMetadata>,loose:Vec<String>,
}
impl SourceImage{
    pub(super) fn capture(ctx:&Context,c:&Cancel)->Result<Self>{
        let(root,meta)=anchor(ctx,c)?;let root_id=identity(&root)?;let meta_id=identity(&meta)?;let mount=dir_mount(&meta)?;
        let path=Path::new(&ctx.repo.git_dir);let reader=Reader::fixed_metadata_root(path)?;reader.require_fixed_root_identity(meta_id,mount)?;
        let mut files=BTreeMap::new();let mut budget=CAP;let mut absences=BTreeMap::new();
        for key in ["config.lock","config.worktree","commondir","shallow","packed-refs","packed-refs.lock","HEAD.lock","index.lock","MERGE_HEAD","CHERRY_PICK_HEAD","REVERT_HEAD","rebase-merge","rebase-apply","sequencer","refs/replace","info/grafts"]{absent(&reader,&mut absences,key,c)?;}
        for key in ["HEAD","config"]{capture(&reader,&mut files,key,&mut budget,c)?;}
        if raw(&files,"config")?.len()>65536{return Err(limited());}
        let head_key=direct_ref(raw(&files,"HEAD")?,ctx)?;
        absent(&reader,&mut absences,&format!("{head_key}.lock"),c)?;
        let refs=child(&meta,"refs",c)?;let heads=child(&refs,"heads",c)?;
        // Git with an explicitly empty template may omit .git/info entirely.
        // Only an independently observed Missing directory is supported:
        // seal its absence in addition to info/grafts, never create it.
        // A present directory retains every original owner/mount/physical
        // child check; any other type is unsupported.
        let info=reader.observe_entry_metadata(b"info",c)?;
        let info_id=match info.kind{
            EntryKind::Missing=>{absences.insert("info".into(),info);None},
            EntryKind::Directory=>Some(identity(&child(&meta,"info",c)?)?),
            _=>return Err(denied()),
        };
        capture(&reader,&mut files,&head_key,&mut budget,c)?;
        let head=raw(&files,&head_key)?.strip_suffix(b"\n").ok_or_else(denied)?;
        if head!=ctx.repo.head_oid.as_bytes()||!is_oid(&ctx.repo.head_oid,ctx.oid_len){return Err(stale());}
        let objects=child(&meta,"objects",c)?;
        let mut dirs=BTreeMap::from([("refs".into(),identity(&refs)?),("refs/heads".into(),identity(&heads)?),("objects".into(),identity(&objects)?)]);
        if let Some(info_id)=info_id{dirs.insert("info".into(),info_id);}
        let mut loose=Vec::new();let mut decoded=0usize;
        for name in names(&objects,c,128)?{
            let fanout=child(&objects,&name,c)?;dirs.insert(format!("objects/{name}"),identity(&fanout)?);
            let members=names(&fanout,c,128)?;
            if name=="info"||name=="pack"{if !members.is_empty(){return Err(denied());}continue;}
            if !crate::git::maintenance::hex(&name,2){return Err(denied());}
            for leaf in members{if loose.len()>=MAX_OBJECTS{return Err(limited());}
                if !crate::git::maintenance::hex(&leaf,ctx.oid_len-2){return Err(denied());}
                let key=format!("objects/{name}/{leaf}");capture(&reader,&mut files,&key,&mut budget,c)?;
                decoded=decoded.checked_add(loose_envelope(raw(&files,&key)?)?).ok_or_else(limited)?;
                if decoded>CAP{return Err(limited());}loose.push(key);
            }
        }
        if loose.is_empty(){return Err(denied());}
        let (r,m)=anchor(ctx,c)?;if identity(&r)?!=root_id||identity(&m)?!=meta_id||dir_mount(&m)?!=mount{return Err(stale());}
        reader.require_fixed_root_identity(meta_id,mount)?;
        for (key,expected) in &dirs{let mut d=m.try_clone().map_err(|_|denied())?;for part in key.split('/'){d=child(&d,part,c)?;}if identity(&d)?!=*expected{return Err(stale());}}
        for key in absences.keys(){if reader.observe_entry_metadata(key.as_bytes(),c)?!=absences[key]{return Err(stale());}}
        Ok(Self{root:root_id,meta:meta_id,mount,dirs,files,absences,loose})
    }
    pub(super) fn config(&self)->Result<&[u8]>{raw(&self.files,"config")}
    pub(super) fn copy_loose(&self,private:&Path,c:&Cancel)->Result<()>{
        let root=open_root(private)?;owned(&root)?;let objects=child(&root,"objects",c)?;
        let reader=Reader::fixed_metadata_root(private)?;reader.require_fixed_root_identity(identity(&root)?,dir_mount(&root)?)?;
        let mut created=BTreeSet::new();
        for key in &self.loose{check(c)?;let bytes=raw(&self.files,key)?;
            let (fan,leaf)=key.strip_prefix("objects/").and_then(|s|s.split_once('/')).ok_or_else(denied)?;
            if created.insert(fan){objects.create_dir(fan).map_err(|_|denied())?;}
            let d=child(&objects,fan,c)?;let mut options=OpenOptions::new();options.write(true).create_new(true).follow(FollowSymlinks::No);
            let mut f=d.open_with(leaf,&options).map_err(|_|denied())?;same_volume_regular_file(&d,&f)?;
            f.write_all(bytes).map_err(|_|failed())?;drop(f);
            let observed=reader.capture_owned_bounded(key.as_bytes(),bytes.len() as u64,c)?;
            if !matches!(&observed.body,Body::Regular{bytes:actual,..} if actual.as_slice()==bytes){return Err(stale());}
        }Ok(())
    }
}
pub(super) fn strict_config(raw:&[u8],format:&str)->Result<()>{config_profile(raw,format,false)}
pub(super) fn strict_private_config(raw:&[u8],format:&str)->Result<()>{config_profile(raw,format,true)}
fn config_profile(raw:&[u8],format:&str,private:bool)->Result<()>{
    let mut seen=BTreeSet::new();let mut version=None;let mut bare=false;let mut object_format=None;
    for record in raw.strip_suffix(b"\0").ok_or_else(denied)?.split(|b|*b==0){
        let split=record.iter().position(|b|*b==b'\n').ok_or_else(denied)?;let k=&record[..split];let v=&record[split+1..];
        if !seen.insert(k){return Err(denied());}
        match k{
            b"core.repositoryformatversion"=>version=Some(v),
            b"core.bare" if (!private&&v==b"false")||(private&&v==b"true")=>bare=true,
            b"extensions.objectformat"=>object_format=Some(v),
            b"core.filemode"|b"core.logallrefupdates" if matches!(v,b"true"|b"false")=>(),
            b"core.autocrlf"|b"commit.gpgsign" if !private&&v==b"false"=>(),
            b"user.name"|b"user.email" if !private&&v.len()<=256&&!v.iter().any(|b|b.is_ascii_control())=>(),
            _=>return Err(denied())
        }
    }
    if !bare||!(format=="sha1"&&version==Some(b"0".as_slice())&&object_format.is_none()||format=="sha256"&&version==Some(b"1".as_slice())&&object_format==Some(b"sha256".as_slice())){return Err(denied());}Ok(())
}
pub(super) struct PinSeal{parent:(u64,u64),mount:u64,file:(u64,u64,u64)}
impl PinSeal{
    pub(super) fn capture(path:&Path)->Result<Self>{
        let parent=open_root(path.parent().ok_or_else(denied)?)?;owned(&parent)?;
        let f=std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(path).map_err(|_|denied())?;
        let m=f.metadata().map_err(|_|denied())?;let mount=dir_mount(&parent)?;
        if !m.is_file()||m.uid()!=unsafe{libc::geteuid()}||m.mode()&0o777!=0o500||std::os::unix::fs::MetadataExt::nlink(&m)!=1||crate::worktree_capture::mount_id(&f)?!=mount{return Err(denied());}
        Ok(Self{parent:identity(&parent)?,mount,file:(std::os::unix::fs::MetadataExt::dev(&m),std::os::unix::fs::MetadataExt::ino(&m),m.len())})
    }
    pub(super) fn check(&self,path:&Path)->Result<()>{
        let fresh=Self::capture(path)?;if fresh.parent!=self.parent||fresh.mount!=self.mount||fresh.file!=self.file{return Err(stale());}Ok(())
    }
}
pub(super) struct PrivateSeal{root:Reader,identity:(u64,u64),mount:u64,config:Observation}
impl PrivateSeal{
    pub(super) fn capture(path:&Path,c:&Cancel)->Result<Self>{
        let dir=open_root(path)?;owned(&dir)?;let identity=identity(&dir)?;let mount=dir_mount(&dir)?;
        let root=Reader::fixed_metadata_root(path)?;root.require_fixed_root_identity(identity,mount)?;
        let config=root.capture_owned_bounded(b"config",65536,c)?;
        if !matches!(&config.body,Body::Regular{bytes,..} if !bytes.is_empty()){return Err(denied());}
        Ok(Self{root,identity,mount,config})
    }
    pub(super) fn config(&self)->Result<&[u8]>{match &self.config.body{Body::Regular{bytes,..}=>Ok(bytes),_=>Err(denied())}}
    // Only these fixed fresh-cache ref paths, never a source or caller path.
    // Require owner-safe, nonfollowing, bounded exact raw observations in
    // addition to native typed ref resolution before/after bootstrap CAS.
    pub(super) fn require_bootstrap_refs(&self,path:&Path,head:&[u8],branch:Option<&[u8]>,c:&Cancel)->Result<()>{
        self.check(path,false,c)?;
        let h=self.root.capture_owned_bounded(b"HEAD",128,c)?;
        if !matches!(&h.body,Body::Regular{bytes,..} if bytes.as_slice()==head){return Err(stale());}
        let r=self.root.capture_owned_bounded(b"refs/heads/main",128,c)?;
        let exact=match (&r.body,branch){
            (Body::Missing,None)=>true,
            (Body::Regular{bytes,..},Some(expected))=>bytes.as_slice()==expected,
            _=>false,
        };
        if !exact{return Err(stale());}
        self.check(path,false,c)
    }
    pub(super) fn check(&self,path:&Path,work:bool,c:&Cancel)->Result<()>{
        self.root.require_fixed_root_identity(self.identity,self.mount)?;
        if self.root.capture_owned_bounded(b"config",65536,c)?!=self.config{return Err(stale());}
        let dir=open_root(path)?;owned(&dir)?;
        if identity(&dir)?!=self.identity||dir_mount(&dir)?!=self.mount{return Err(stale());}
        if work{let _=child(&dir,"review-worktree",c)?;}
        Ok(())
    }
}
#[cfg(test)]
#[test]
fn strict_ordered_loose_and_config_refuse_ambiguity(){
    use miniz_oxide::deflate::compress_to_vec_zlib;
    let valid=compress_to_vec_zlib(b"blob 3\0abc",6);assert!(loose_envelope(&valid).is_ok());
    let mut extra=valid.clone();extra.push(0);assert!(loose_envelope(&extra).is_err());assert!(loose_envelope(&valid[..valid.len()-1]).is_err());
    for data in [b"blob 03\0abc".as_slice(),b"blob 4\0abc",b"other 3\0abc"]{assert!(loose_envelope(&compress_to_vec_zlib(data,6)).is_err());}
    let valid=b"core.repositoryformatversion\n0\0core.bare\nfalse\0core.filemode\ntrue\0";
    assert!(strict_config(valid,"sha1").is_ok());let mut include=valid.to_vec();include.extend(b"include.path\n/never-read\0");assert!(strict_config(&include,"sha1").is_err());
    let mut duplicate=valid.to_vec();duplicate.extend(b"core.bare\nfalse\0");assert!(strict_config(&duplicate,"sha1").is_err());
}

#[cfg(test)]
#[test]
fn private_ordered_bootstrap_raw_ref_guard_rejects_wrong_state(){
    use std::os::unix::fs::symlink;
    for len in [40,64]{
        let temp=tempfile::tempdir().unwrap();let root=temp.path().canonicalize().unwrap();
        let (_sender,c)=tokio::sync::watch::channel(false);
        std::fs::create_dir_all(root.join("refs/heads")).unwrap();
        std::fs::write(root.join("config"),b"[core]\n bare = true\n").unwrap();
        let head=root.join("HEAD");let branch=root.join("refs/heads/main");
        let symbolic=b"ref: refs/heads/main\n";let direct=format!("{}\n","1".repeat(len));
        std::fs::write(&head,symbolic).unwrap();let seal=PrivateSeal::capture(&root,&c).unwrap();
        assert!(seal.require_bootstrap_refs(&root,symbolic,None,&c).is_ok());
        assert!(seal.require_bootstrap_refs(&root,direct.as_bytes(),None,&c).is_err());
        std::fs::write(&branch,direct.as_bytes()).unwrap();
        assert!(seal.require_bootstrap_refs(&root,symbolic,None,&c).is_err());
        assert!(seal.require_bootstrap_refs(&root,symbolic,Some(direct.as_bytes()),&c).is_ok());
        std::fs::write(&head,direct.as_bytes()).unwrap();
        assert!(seal.require_bootstrap_refs(&root,direct.as_bytes(),Some(direct.as_bytes()),&c).is_ok());
        std::fs::remove_file(&branch).unwrap();
        assert!(seal.require_bootstrap_refs(&root,direct.as_bytes(),None,&c).is_ok());
        // Even same bytes via a symlink cannot satisfy the exact raw seal.
        symlink(&head,&branch).unwrap();
        assert!(seal.require_bootstrap_refs(&root,direct.as_bytes(),None,&c).is_err());
        assert!(seal.require_bootstrap_refs(&root,direct.as_bytes(),Some(direct.as_bytes()),&c).is_err());
        assert_eq!(std::fs::read(&head).unwrap(),direct.as_bytes());
    }
}
