//! Actual selected ordinary file -> private native move and independent
//! durable proof. NO source rename or index publication: Linux cannot CAS
//! an expected source inode and atomically publish both worktree and index.
use super::*;
use crate::{pb::{OrdinaryMoveReviewQuery,OrdinaryMoveReview,OrdinaryMoveBackupQuery,OrdinaryMoveBackup,OrdinaryMoveRecheckQuery,OrdinaryMoveRecheck},worktree_capture::EntryKind};
fn refuse()->Failure{failure(ErrorCode::Unsupported,"实际源文件移动未开放；仅支持明确选中的私有移动预演")}
fn invalid()->Failure{failure(ErrorCode::InvalidRequest,"选中移动路径、备份或复核授权无效")}
fn stale_move()->Failure{failure(ErrorCode::StaleContext,"选中源文件、目标目录或索引已变化；原预演失效")}
fn safe_path(path:&[u8])->Result<String>{
    backup_manifest::validate_path(path,Platform::Unix).map_err(|_|refuse())?;
    let s=std::str::from_utf8(path).map_err(|_|refuse())?;
    if s.len()>512||!s.is_ascii()||s.chars().any(char::is_control)||s.split('/').count()>16{return Err(refuse());}Ok(s.into())
}
fn overlap(a:&[u8],b:&[u8])->bool{a==b||a.strip_prefix(b).is_some_and(|tail|tail.starts_with(b"/"))||b.strip_prefix(a).is_some_and(|tail|tail.starts_with(b"/"))}
fn destination(source:&Source,target:&str,c:&Cancel)->Result<Key>{
    let (root,_git,dev,mnt)=source.ensure_open()?;
    let (parent,leaf)=target.rsplit_once('/').ok_or_else(refuse)?;
    let reader=Reader::open(source.root(),&source.git(),&source.git())?;reader.require_bound_identity(source.identity)?;
    if reader.observe_entry_metadata(parent.as_bytes(),c)?.kind!=EntryKind::Directory||
        reader.observe_entry_metadata(target.as_bytes(),c)?.kind!=EntryKind::Missing{return Err(refuse());}
    let mut d=root;let mut h=Sha256::new();h.update(b"ordinary-move-empty-destination-v1");
    for step in parent.split('/'){
        canceled_check(c)?;
        let mut count=0;let mut exact=false;for e in d.entries().map_err(|_|stale_move())?{
            count+=1;if count>MAX_METADATA{return Err(limited());}
            let n=e.map_err(|_|stale_move())?.file_name().into_string().map_err(|_|refuse())?;
            if n.eq_ignore_ascii_case(step){if n!=step||exact{return Err(refuse());}exact=true;}
        }
        if !exact{return Err(stale_move());}
        d=open_child(&d,Path::new(step),dev,mnt)?;let md=d.dir_metadata().map_err(|_|stale_move())?;h.update(step.as_bytes());for n in stamp(&md){h.update(n.to_be_bytes());}
    }
    // No unselected destination content is read. Only an existing empty
    // exact owner-controlled ordinary directory is supported.
    if d.entries().map_err(|_|stale_move())?.next().is_some()||!matches!(d.symlink_metadata(leaf),Err(e)if e.kind()==ErrorKind::NotFound){return Err(refuse());}
    h.update(leaf.as_bytes());Ok(Key(h.finalize().into()))
}
fn materialize_parent(root:&Path,key:&str)->Result<(Dir,String)>{
    let d=open_root(root)?;let md=d.dir_metadata().map_err(|_|stale_move())?;let dev=md.dev();let mnt=dir_mount(&d)?;
    let mut parent=d;let parts=key.split('/').collect::<Vec<_>>();
    for p in &parts[..parts.len()-1]{if matches!(parent.symlink_metadata(p),Err(e)if e.kind()==ErrorKind::NotFound){parent.create_dir(p).map_err(|_|failed())?;}parent=open_child(&parent,Path::new(p),dev,mnt)?;}
    Ok((parent,parts.last().ok_or_else(refuse)?.to_string()))
}
fn private_move(native:&Native,root:&Path,source:&Source,target:&str,raw:&[u8],records:&[Record],blob:&[u8],mode:u32,oid:&str,head:bool,c:&Cancel)->Result<Key>{
    if root.starts_with(source.root())||source.root().starts_with(root){return Err(refuse());}
    Session::verify_catalog(native,root,records,c)?;
    if private_read(&root.join(".git/index"),INDEX_CAP)?!=raw{return Err(stale_move());}
    if head&&line(&native.run(root,&["rev-parse","HEAD"],None,c)?)?!=source.head{return Err(stale_move());}
    let (from,leaf)=materialize_parent(root,&source.path_str)?;let (to,new)=materialize_parent(root,target)?;
    if to.entries().map_err(|_|stale_move())?.next().is_some(){return Err(refuse());}
    let mut opt=OpenOptions::new();opt.write(true).create_new(true).follow(FollowSymlinks::No).mode(mode);
    let mut f=from.open_with(&leaf,&opt).map_err(|_|failed())?.into_std();f.write_all(blob).and_then(|_|f.set_permissions(fs::Permissions::from_mode(mode))).and_then(|_|f.sync_all()).map_err(|_|failed())?;drop(f);
    let m=from.dir_metadata().map_err(|_|stale_move())?;let dev=m.dev();let mnt=dir_mount(&from)?;
    let (before,data)=read_file(&from,Path::new(&leaf),dev,mnt,FILE_CAP)?;if data!=blob||before.mode()&0o7777!=mode{return Err(stale_move());}
    if line(&native.run(root,&["hash-object","--stdin"],Some(blob),c)?)?!=oid{return Err(stale_move());}
    // Real Git move only in this generated private repo. No force, shell,
    // or caller-supplied args beyond the two exact validated relative keys.
    native.run(root,&["mv","--",&source.path_str,target],None,c)?;
    if !matches!(from.symlink_metadata(&leaf),Err(e)if e.kind()==ErrorKind::NotFound){return Err(stale_move());}
    let (after,data)=read_file(&to,Path::new(&new),dev,mnt,FILE_CAP)?;
    if id(&before)!=id(&after)||data!=blob||after.mode()&0o7777!=mode{return Err(stale_move());}
    let next=private_read(&root.join(".git/index"),INDEX_CAP)?;let parsed=parse_index(&next,source.oid_len)?;
    let selected=parsed.iter().find(|r|r.path==target.as_bytes()).ok_or_else(stale_move)?;
    if selected.oid!=oid||selected.mode&0o777!=mode||parsed.iter().any(|r|r.path==source.path)||parsed.len()!=records.len(){return Err(stale_move());}
    let a=records.iter().filter(|r|r.path!=source.path);let b=parsed.iter().filter(|r|r.path!=target.as_bytes());
    if !a.zip(b).all(|(a,b)|a.path==b.path&&a.bytes==b.bytes){return Err(stale_move());}
    Session::verify_catalog(native,root,&parsed,c)?;
    if head&&line(&native.run(root,&["rev-parse","HEAD"],None,c)?)?!=source.head{return Err(stale_move());}
    Ok(h(&next))
}
struct Durable{store:Store,backup:RecordSpec,receipt:RecordSpec,record:Vec<u8>}
pub(in crate::git) struct MoveSession{
    scratch:tempfile::TempDir,native:Native,source:Source,target:String,structure:Key,dest:Key,raw:Vec<u8>,records:Vec<Record>,oid:String,blob:Vec<u8>,mode:u32,
    live:ObservationSeal,src_attrs:AttributeAbsence,dst_attrs:AttributeAbsence,plan:Key,backup:Option<Durable>,
}
impl MoveSession{
    pub(in crate::git) fn review(repo:Repository,identity:[Id;3],raw_head:String,exe:PathBuf,q:OrdinaryMoveReviewQuery,c:Cancel)->Result<(OrdinaryMoveReview,Self)>{
        if !q.explicitly_read_selected{return Err(invalid());}
        let source=Session::check_input(&repo,identity,&raw_head,&OrdinaryUntrackReviewQuery{tree_id:q.tree_id.clone(),path_key:q.source_path.clone(),explicitly_read_selected:true},&c)?;
        let src=safe_path(&q.source_path)?;let target=safe_path(&q.destination_path)?;
        if overlap(src.to_ascii_lowercase().as_bytes(),target.to_ascii_lowercase().as_bytes())||src.rsplit_once('/').map(|(p,_)|p)==target.rsplit_once('/').map(|(p,_)|p){return Err(refuse());}
        let temp=std::env::temp_dir().canonicalize().map_err(|_|refuse())?;if temp.starts_with(source.root()){return Err(refuse());}
        let scratch=tempfile::Builder::new().prefix("gitdock-ordinary-move-review-").rand_bytes(16).permissions(fs::Permissions::from_mode(0o700)).tempdir_in(&temp).map_err(|_|failed())?;
        private_dir(scratch.path())?;if scratch.path().starts_with(source.root())||source.root().starts_with(scratch.path()){return Err(refuse());}
        let native=Native::install(&exe,scratch.path())?;let structure=source.structural(false,&c)?;let dest=destination(&source,&target,&c)?;
        let raw=source.raw_index()?;let records=parse_index(&raw,source.oid_len)?;let selected=records.iter().find(|r|r.path==source.path).ok_or_else(refuse)?;
        let folded=target.to_ascii_lowercase();
        if records.iter().any(|r|overlap(&r.path.to_ascii_lowercase(),folded.as_bytes())){return Err(refuse());}
        let oid=selected.oid.clone();let mode=selected.mode&0o777;let candidate=scratch.path().join("candidate");Session::candidate_repo(&native,&candidate,&source,&raw,&c)?;
        Session::verify_catalog(&native,&candidate,&records,&c)?;let blob=native.run(&candidate,&["cat-file","blob",&oid],None,&c)?;
        if blob.len()>FILE_CAP||line(&native.run(&candidate,&["hash-object","--stdin"],Some(&blob),&c)?)?!=oid{return Err(stale_move());}
        let src_attrs=AttributeAbsence::capture(source.root(),&source.git(),&source.git(),&source.path,&c)?;
        let dst_attrs=AttributeAbsence::capture(source.root(),&source.git(),&source.git(),q.destination_path.as_slice(),&c)?;
        Session::verify_no_attrs(&native,&candidate,&source,&src_attrs,&c)?;Session::verify_no_attrs(&native,&candidate,&source,&dst_attrs,&c)?;
        let (live,seal,live_mode)=source.live(&src_attrs,&c)?;if live!=blob||mode!=live_mode{return Err(refuse());}
        let moved=private_move(&native,&candidate,&source,&target,&raw,&records,&blob,mode,&oid,true,&c)?;
        let plan=key(b"private-selected-move-v1",&[scratch.path().as_os_str().as_encoded_bytes(),&structure.0,&dest.0,&h(&raw).0,&h(&blob).0,&source.path,target.as_bytes(),source.head.as_bytes(),oid.as_bytes(),&mode.to_be_bytes()]);
        let reply=OrdinaryMoveReview{query:Some(q),plan_id:plan.0.to_vec(),head_oid:source.head.clone(),index_oid:oid.clone(),mode,original_index_sha256:h(&raw).0.to_vec(),private_index_sha256:moved.0.to_vec(),
            source_live_equal:true,destination_empty_parent_verified:true,private_native_move_verified:true,execution_allowed:false};
        let s=Self{scratch,native,source,target,structure,dest,raw,records,oid,blob,mode,live:seal,src_attrs,dst_attrs,plan,backup:None};s.verify_original(&c)?;Ok((reply,s))
    }
    fn verify_original(&self,c:&Cancel)->Result<()>{
        self.native.attest()?;if self.source.structural(false,c)?!=self.structure||self.source.raw_index()?!=self.raw||destination(&self.source,&self.target,c)?!=self.dest{return Err(stale_move());}
        self.dst_attrs.recheck(c)?;let (bytes,seal,mode)=self.source.live(&self.src_attrs,c)?;
        if bytes!=self.blob||seal!=self.live||mode!=self.mode||self.source.structural(false,c)?!=self.structure||self.source.raw_index()?!=self.raw||destination(&self.source,&self.target,c)?!=self.dest{return Err(stale_move());}Ok(())
    }
    fn backup_bytes(&self)->Vec<u8>{
        let mut b=b"GDMOVEPROOF\x01".to_vec();for v in [&self.plan.0[..],&self.structure.0,&self.dest.0,&self.source.path,self.target.as_bytes(),self.source.head.as_bytes(),self.oid.as_bytes(),&self.mode.to_be_bytes(),&self.raw,&self.blob]{field(&mut b,v);}b
    }
    fn verify_backup(&self,bytes:&[u8],independent:bool,c:&Cancel)->Result<()>{
        if bytes.len()>BACKUP_CAP{return Err(limited());}let mut b=bytes.strip_prefix(b"GDMOVEPROOF\x01").ok_or_else(stale_move)?;
        if get(&mut b,32)?!=self.plan.0||get(&mut b,32)?!=self.structure.0||get(&mut b,32)?!=self.dest.0||
            get(&mut b,512)?!=self.source.path||get(&mut b,512)?!=self.target.as_bytes()||get(&mut b,64)?!=self.source.head.as_bytes()||get(&mut b,64)?!=self.oid.as_bytes()||get(&mut b,4)?!=self.mode.to_be_bytes(){return Err(stale_move());}
        let raw=get(&mut b,INDEX_CAP)?;let blob=get(&mut b,FILE_CAP)?;
        if !b.is_empty()||raw!=self.raw||blob!=self.blob{return Err(stale_move());}
        let records=parse_index(raw,self.source.oid_len)?;
        if records.len()!=self.records.len()||records.iter().zip(&self.records).any(|(a,b)|a.bytes!=b.bytes){return Err(stale_move());}
        if independent{
            let root=self.scratch.path().join("independent");self.native.init(&root,&self.source.format,c)?;
            write_new(&root.join(".git/index"),raw,0o600)?;
            if line(&self.native.run(&root,&["hash-object","-w","--stdin"],Some(blob),c)?)?!=self.oid{return Err(stale_move());}
            // Independent native reproduction of logical movement and all
            // unrelated raw entries. Private selected stat bytes may differ.
            private_move(&self.native,&root,&self.source,&self.target,raw,&records,blob,self.mode,&self.oid,false,c)?;
        }Ok(())
    }
    pub(in crate::git) fn backup(&mut self,q:OrdinaryMoveBackupQuery,c:Cancel)->Result<OrdinaryMoveBackup>{
        if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0||!q.explicitly_create_backup||self.backup.is_some(){return Err(invalid());}self.verify_original(&c)?;
        let v=PathBuf::from(&q.vault_directory);if !v.is_absolute()||v.canonicalize().map_err(|_|stale_move())?!=v||v.starts_with(self.source.root())||self.source.root().starts_with(&v)||v.starts_with(self.scratch.path())||self.scratch.path().starts_with(&v){return Err(refuse());}
        private_dir(&v)?;if fs::read_dir(&v).map_err(|_|stale_move())?.next().is_some(){return Err(refuse());}
        let store=Store::create(&v,&[self.source.root(),self.scratch.path()]).map_err(|_|stale_move())?;
        let bytes=self.backup_bytes();let backup=record_spec(Kind::Backup,key(b"private-move-backup",&[&self.plan.0]),&bytes);put(&store,backup,bytes,&c)?;
        self.verify_backup(&read_record(&store,backup,&c)?,true,&c)?;
        let mut record=b"GDMOVERECEIPT\x01".to_vec();for k in [self.plan,backup.id,backup.digest,store.registration()]{record.extend(k.0);}
        let receipt=record_spec(Kind::Receipt,key(b"private-move-receipt",&[&self.plan.0]),&record);put(&store,receipt,record.clone(),&c)?;
        if read_record(&store,receipt,&c)?!=record{return Err(stale_move());}
        self.backup=Some(Durable{store,backup,receipt,record});
        Ok(OrdinaryMoveBackup{tree_id:q.tree_id,plan_id:q.plan_id,receipt_digest:receipt.digest.0.to_vec(),backup_digest:backup.digest.0.to_vec(),independently_verified:true,execution_allowed:false})
    }
    pub(in crate::git) fn recheck(&self,q:OrdinaryMoveRecheckQuery,c:Cancel)->Result<OrdinaryMoveRecheck>{
        let b=self.backup.as_ref().ok_or_else(stale_move)?;if q.tree_id!=self.source.repo.tree_id||q.plan_id!=self.plan.0||q.receipt_digest!=b.receipt.digest.0||!q.explicitly_recheck{return Err(invalid());}
        if read_record(&b.store,b.receipt,&c)?!=b.record{return Err(stale_move());}self.verify_backup(&read_record(&b.store,b.backup,&c)?,false,&c)?;
        Ok(OrdinaryMoveRecheck{tree_id:q.tree_id,plan_id:q.plan_id,source_match:self.verify_original(&c).is_ok(),backup_verified:true,execution_allowed:false})
    }
}
