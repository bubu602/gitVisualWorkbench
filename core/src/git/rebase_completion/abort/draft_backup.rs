//! Ordinary paused-rebase draft archive, external new-only vault. No source writes.
use super::*;
use crate::{pb::{RebaseAbortDraftBackupQuery as Query,RebaseAbortDraftBackup as Report},task_ledger::Key,task_store::{Store,Kind,RecordSpec}};
use std::sync::{Mutex,atomic::{AtomicBool,Ordering}};
use std::os::unix::fs::{PermissionsExt,MetadataExt,OpenOptionsExt};
const MAGIC:&[u8]=b"GITDOCK-REBASE-DRAFT\x01";
const TOTAL:usize=40*1024*1024;
fn hash(b:&[u8])->Key{Key(Sha256::digest(b).into())}
fn hex(b:&[u8])->String{b.iter().map(|v|format!("{v:02x}")).collect()}
fn spec(kind:Kind,token:&[u8],data:&[u8])->RecordSpec{let mut id=Sha256::new();id.update(b"rebase-draft-v1");id.update([if kind==Kind::Backup{1}else{2}]);id.update(token);RecordSpec{kind,id:Key(id.finalize().into()),len:data.len() as u64,digest:hash(data)}}
fn relative(s:RecordSpec)->String{format!("gitdock-task-store-v1/{}-{}.bin",if s.kind==Kind::Backup{"backup"}else{"receipt"},hex(&s.id.0))}
fn read(store:&Store,s:RecordSpec,c:&Cancel)->Result<Vec<u8>>{let f=store.read(s,||*c.borrow()).map_err(|_|stale())?;let mut b=vec![];f.take(s.len+1).read_to_end(&mut b).map_err(|_|failed())?;if b.len() as u64!=s.len||hash(&b)!=s.digest{return Err(stale());}Ok(b)}
struct Saved{vault:PathBuf,registration:Key,archive:RecordSpec,receipt:RecordSpec}
pub(super) struct State{pub(super) challenge:[u8;32],attempted:AtomicBool,saved:Mutex<Option<Saved>>}
impl State{
    pub(super) fn new()->Result<Self>{let mut challenge=[0;32];std::fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|failed())?;Ok(Self{challenge,attempted:AtomicBool::new(false),saved:Mutex::new(None)})}
    pub(super) fn verified_digest(&self,ctx:&Context,c:&Cancel)->Option<[u8;32]>{
        let lock=self.saved.lock().ok()?;let s=lock.as_ref()?;vault_check(ctx,&s.vault,false).ok()?;
        let st=Store::open(&s.vault,&[&ctx.cwd],s.registration).ok()?;read(&st,s.archive,c).ok()?;read(&st,s.receipt,c).ok()?;Some(s.archive.digest.0)
    }
}
fn vault_check(ctx:&Context,v:&Path,empty:bool)->Result<()>{
    if !v.is_absolute()||v.canonicalize().map_err(|_|stale())?!=v||v.starts_with(&ctx.cwd)||ctx.cwd.starts_with(v){return Err(reject());}
    let dir=crate::worktree_capture::open_root(v)?;let root=crate::worktree_capture::open_root(&ctx.cwd)?;
    let v_id=dir.try_clone().map_err(|_|stale())?.into_std_file().metadata().map_err(|_|stale())?;
    let r_id=root.try_clone().map_err(|_|stale())?.into_std_file().metadata().map_err(|_|stale())?;
    if v_id.uid()!=unsafe{libc::geteuid()}||v_id.mode()&0o777!=0o700||
        MetadataExt::dev(&v_id)==MetadataExt::dev(&r_id)&&(MetadataExt::ino(&v_id)==MetadataExt::ino(&r_id)||crate::worktree_capture::dir_mount(&dir)?!=crate::worktree_capture::dir_mount(&root)?)||
        empty&&dir.entries().map_err(|_|stale())?.next().is_some(){return Err(reject());}Ok(())
}
fn recheck(ctx:&Context,p:&Receipt,a:&AbortPreimage,c:&Cancel)->Result<()>{
    let s=stable(ctx,&ctx.repo.tree_id,&p.report.branch,c)?;
    if s.refs!=p.refs||s.config!=p.config||s.markers!=p.pre_markers||s.index!=p.pre_index||
       bytes(&s.head_log)?.len()!=p.head_log.len||hash(bytes(&s.head_log)?).0!=p.head_log.digest||
       bytes(&s.branch_log)?.len()!=p.branch_log.len||hash(bytes(&s.branch_log)?).0!=p.branch_log.digest{return Err(stale());}
    recheck_pre(ctx,a,c)
}
#[derive(PartialEq,Eq)]
struct Image{format:String,token:Vec<u8>,raw:Vec<u8>,catalog:Vec<u8>,objects:BTreeMap<String,Vec<u8>>,files:BTreeMap<Vec<u8>,Option<(u32,Vec<u8>)>>,selected:BTreeSet<Vec<u8>>}
fn field(out:&mut Vec<u8>,v:&[u8]){out.extend((v.len() as u32).to_be_bytes());out.extend(v);}
fn get<'a>(b:&mut &'a[u8],max:usize)->Result<&'a[u8]>{let n=u32::from_be_bytes(b.get(..4).ok_or_else(stale)?.try_into().map_err(|_|stale())?) as usize;if n>max||b.len()<4+n{return Err(stale());}let v=&b[4..4+n];*b=&b[4+n..];Ok(v)}
fn count(b:&mut &[u8],max:usize)->Result<usize>{let n=u32::from_be_bytes(b.get(..4).ok_or_else(stale)?.try_into().map_err(|_|stale())?) as usize;*b=&b[4..];if n>max{return Err(stale());}Ok(n)}
impl Image{
    fn encode(&self)->Result<Vec<u8>>{let mut b=MAGIC.to_vec();for v in [self.format.as_bytes(),&self.token,&self.raw,&self.catalog]{field(&mut b,v);}b.extend((self.objects.len() as u32).to_be_bytes());for(k,v)in &self.objects{field(&mut b,k.as_bytes());field(&mut b,v);}b.extend((self.files.len() as u32).to_be_bytes());for(k,v)in &self.files{field(&mut b,k);b.push(self.selected.contains(k) as u8);match v{None=>b.push(0),Some((m,v))=>{b.push(1);b.extend(m.to_be_bytes());field(&mut b,v);}}}if b.len()>TOTAL{return Err(limited());}Ok(b)}
    fn decode(data:&[u8])->Result<Self>{if data.len()>TOTAL{return Err(limited());}let mut b=data.strip_prefix(MAGIC).ok_or_else(stale)?;let format=std::str::from_utf8(get(&mut b,6)?).map_err(|_|stale())?.to_owned();let width=match format.as_str(){"sha1"=>40,"sha256"=>64,_=>return Err(stale())};let token=get(&mut b,32)?.to_vec();if token.len()!=32{return Err(stale());}let raw=get(&mut b,TOTAL)?.to_vec();let catalog=get(&mut b,256*1024)?.to_vec();
        let mut objects=BTreeMap::new();for _ in 0..count(&mut b,MAX_FILES*4)?{let k=std::str::from_utf8(get(&mut b,64)?).map_err(|_|stale())?.to_owned();if !is_oid(&k,width)||objects.insert(k,get(&mut b,MAX_BYTES as usize)?.to_vec()).is_some(){return Err(stale());}}
        let mut files=BTreeMap::new();let mut selected=BTreeSet::new();for _ in 0..count(&mut b,MAX_FILES)?{let k=get(&mut b,100)?.to_vec();if !path_ok(&k){return Err(stale());}let flags=b.get(..2).ok_or_else(stale)?;b=&b[2..];if flags[0]==1{selected.insert(k.clone());}else if flags[0]!=0{return Err(stale());}let v=match flags[1]{0=>None,1=>{let m=u32::from_be_bytes(b.get(..4).ok_or_else(stale)?.try_into().map_err(|_|stale())?);b=&b[4..];if m&!0o777!=0{return Err(stale());}Some((m,get(&mut b,MAX_BYTES as usize)?.to_vec()))},_=>return Err(stale())};if files.insert(k,v).is_some(){return Err(stale());}}
        if !b.is_empty()||selected.iter().any(|k|!matches!(files.get(k),Some(Some(_)))){return Err(stale());}Ok(Self{format,token,raw,catalog,objects,files,selected})
    }
}
async fn collect(g:&Git,ctx:&Context,p:&Receipt,a:&AbortPreimage,selected:BTreeSet<Vec<u8>>,c:&Cancel)->Result<Image>{
    recheck(ctx,p,a,c)?;let objs=super::super::super::maintenance::snapshot(ctx,&ctx.repo.tree_id,c,None)?;let v=g.maintenance_copy(ctx,&ctx.repo.tree_id,&objs,c).await?;
    index_check(g,ctx,v.path(),p.pre_index,&p.report.observed_detached_oid,c,false).await?;
    let raw=std::fs::read(v.path().join("index")).map_err(|_|failed())?;let catalog=g.query(v.path(),&["ls-files","--stage","-z"],c).await?;
    let indexed=index_paths(g,ctx,v.path(),c).await?;let mut objects=BTreeMap::new();let mut budget=MAX_BYTES;
    for row in catalog.split(|b|*b==0).filter(|v|!v.is_empty()){let pos=row.iter().position(|b|*b==b'\t').ok_or_else(stale)?;let f=std::str::from_utf8(&row[..pos]).map_err(|_|stale())?.split_ascii_whitespace().collect::<Vec<_>>();if f.len()!=3{return Err(stale());}if objects.contains_key(f[1]){continue;}let mode=u32::from_str_radix(f[0],8).map_err(|_|stale())?;
       let selection::Blob::Regular{bytes,..}=Box::pin(g.preview_blob_bounded(v.path(),mode,f[1],budget.min(PREVIEW_BLOB_LIMIT as u64) as usize,c)).await?else{return Err(reject());};budget=budget.checked_sub(bytes.len() as u64).ok_or_else(limited)?;objects.insert(f[1].to_owned(),bytes);}
    let paths=a.old.keys().chain(indexed.iter()).chain(selected.iter()).cloned().collect::<BTreeSet<_>>();
    let r=Reader::open(&ctx.cwd,Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir))?;r.require_bound_identity(p.id)?;let mut files=BTreeMap::new();
    for path in paths{let item=r.capture(&path,c)?;let v=match &item.body{Body::Missing=>{if a.live.contains_key(&path){return Err(stale());}None},Body::Regular{bytes,mode:Some(mode),..}=>{if a.live.get(&path).map(|v|&v.seal)!=Some(&item.seal())||*mode&0o7000!=0{return Err(stale());}Some((*mode&0o777,bytes.clone()))},_=>return Err(reject())};files.insert(path,v);}
    recheck(ctx,p,a,c)?;if super::super::super::maintenance::snapshot(ctx,&ctx.repo.tree_id,c,None)?!=objs{return Err(stale());}Ok(Image{format:ctx.repo.object_format.clone(),token:p.report.receipt_id.clone(),raw,catalog,objects,files,selected})
}
async fn reconstruct(g:&Git,ctx:&Context,image:&Image,c:&Cancel)->Result<()>{
    let dir=Git::private_git_cache(ctx,None)?;let fmt=format!("--object-format={}",image.format);g.query(dir.path(),&["init","--bare","--template=",&fmt,"."],c).await?;
    let write=|p:&Path,b:&[u8],mode:u32|->Result<()>{use std::io::Write;let mut f=std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(p).map_err(|_|failed())?;f.write_all(b).map_err(|_|failed())?;f.set_permissions(std::fs::Permissions::from_mode(mode)).map_err(|_|failed())?;if std::fs::read(p).map_err(|_|failed())?!=b||f.metadata().map_err(|_|failed())?.mode()&0o777!=mode{return Err(stale());}Ok(())};
    write(&dir.path().join("index"),&image.raw,0o600)?;
    for (oid,bytes) in &image.objects{let (code,out)=g.run_input(Some(dir.path()),&["hash-object","-w","--stdin"].map(str::to_owned),Some(bytes.clone()),c.clone()).await?;if code!=Some(0)||line(&out)?!=*oid||g.query(dir.path(),&["cat-file","blob",oid],c).await?!=*bytes{return Err(stale());}}
    if g.query(dir.path(),&["ls-files","--stage","-z"],c).await?!=image.catalog||std::fs::read(dir.path().join("index")).map_err(|_|failed())?!=image.raw{return Err(stale());}
    let live=dir.path().join("draft-worktree");std::fs::create_dir(&live).map_err(|_|failed())?;
    for(k,v)in &image.files{let path=live.join(std::str::from_utf8(k).map_err(|_|stale())?);if let Some((m,b))=v{write(&path,b,*m)?;}else if path.exists(){return Err(stale());}}
    Ok(())
}
pub(super) async fn backup(g:&Git,ctx:&Context,q:Query,c:Cancel)->Result<Report>{
    let p=g.rebase_completion.lock().map_err(|_|failed())?.clone().ok_or_else(stale)?;let a=p.abort.as_ref().ok_or_else(stale)?;
    if p.report.receipt_id!=q.receipt_id||q.challenge!=a.draft.challenge||p.report.query.as_ref().map(|v|v.tree_id.as_str())!=Some(q.tree_id.as_str())||identity(ctx,&q.tree_id)?!=p.id||!q.explicitly_create_backup||a.draft.attempted.swap(true,Ordering::SeqCst){return Err(stale());}
    let selected=q.selected_untracked_paths.iter().map(|s|s.as_bytes().to_vec()).collect::<BTreeSet<_>>();if selected.len()!=q.selected_untracked_paths.len()||!selected.is_subset(&a.untracked){return Err(reject());}
    let vault=PathBuf::from(&q.vault_directory);vault_check(ctx,&vault,true)?;
    let image=Box::pin(collect(g,ctx,&p,a,selected,&c)).await?;let archive=image.encode()?;let decoded=Image::decode(&archive)?;if decoded!=image{return Err(stale());}Box::pin(reconstruct(g,ctx,&decoded,&c)).await?;
    recheck(ctx,&p,a,&c)?;vault_check(ctx,&vault,true)?;
    // After any attempted external creation, preserve unknown rather than
    // claiming that no backup exists or permitting a replay.
    let mut out=Report{query:Some(q.clone()),publication_uncertain:true,write_allowed:false,..Default::default()};
    let result=async{
        let store=Store::create(&vault,&[&ctx.cwd]).map_err(|_|stale())?;let registration=store.registration();let record=spec(Kind::Backup,&q.receipt_id,&archive);
        store.publish(record,archive.as_slice(),||*c.borrow()).map_err(|_|failed())?;
        let data=read(&store,record,&c)?;let again=Image::decode(&data)?;if again!=image{return Err(stale());}Box::pin(reconstruct(g,ctx,&again,&c)).await?;
        let mut receipt=b"GITDOCK-REBASE-DRAFT-RECEIPT\x01".to_vec();for v in [&q.receipt_id[..],&record.digest.0,&registration.0,&p.pre_index]{field(&mut receipt,v);}let receipt_record=spec(Kind::Receipt,&q.receipt_id,&receipt);
        store.publish(receipt_record,receipt.as_slice(),||*c.borrow()).map_err(|_|failed())?;if read(&store,receipt_record,&c)?!=receipt{return Err(stale());}
        drop(store);vault_check(ctx,&vault,false)?;let reopened=Store::open(&vault,&[&ctx.cwd],registration).map_err(|_|stale())?;
        if read(&reopened,record,&c)?!=archive||read(&reopened,receipt_record,&c)?!=receipt{return Err(stale());}
        recheck(ctx,&p,a,&c)?;if *c.borrow()||g.rebase_completion.lock().map_err(|_|failed())?.as_ref().map(|r|r.report.receipt_id.as_slice())!=Some(q.receipt_id.as_slice()){return Err(stale());}
        *a.draft.saved.lock().map_err(|_|failed())?=Some(Saved{vault:vault.clone(),registration,archive:record,receipt:receipt_record});
        out.independently_verified=true;out.publication_uncertain=false;out.backup_relative_path=relative(record);out.receipt_relative_path=relative(receipt_record);out.backup_digest=record.digest.0.to_vec();out.receipt_digest=receipt_record.digest.0.to_vec();out.tracked_paths=(image.files.len()-image.selected.len()) as u32;out.selected_untracked_paths=image.selected.len() as u32;out.stage_objects=image.objects.len() as u32;out.source_unchanged=true;Ok::<(),Failure>(())
    }.await;
    if result.is_err(){return Ok(out);}Ok(out)
}
