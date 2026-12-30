// Included under owned_first::unix; reuses only its exact private native
// executable pin, physical source type and bounded observation. Stage
// capability consumes a completed first-commit enrollment; no user path.
use super::*;
use crate::{born_stage as bs,index_transaction::{self as it,RestoreTarget},selection::{Blob,EditId,Side,Snapshot,Plan},
    first_commit_cli::PreparedStage};
struct BornDestination<'a>{inner:Destination<'a>,bundle:fs::File,bundle_path:PathBuf}
impl RestoreTarget for BornDestination<'_>{
    fn identity(&self)->TxResult<(Key,Key)>{UnbornRestoreTarget::identity(&self.inner)}
    fn bundle_sink(&mut self)->TxResult<&mut dyn Write>{Ok(&mut self.bundle)}
    fn import_history(&mut self,head_ref:&[u8],head_oid:&[u8],refs:&[bm::RefState])->TxResult<()>{
        if head_ref!=b"refs/heads/main"||refs.len()!=1||refs[0].name!=head_ref||refs[0].oid!=head_oid{return Err(Error::Unsupported);}
        self.bundle.sync_all().map_err(|_|Error::Unverified)?;
        let p=self.bundle_path.to_str().ok_or(Error::Invalid)?;let s=&self.inner.source.root;let n=self.inner.native;let c=&self.inner.cancel;
        tx(n.run(s,&["bundle","verify",p],None,c))?;let raw=tx(n.run(s,&["bundle","unbundle",p],None,c))?;
        if raw!=[head_oid,b" refs/heads/main\n"].concat(){return Err(Error::Unverified);}
        let oid=std::str::from_utf8(head_oid).map_err(|_|Error::Invalid)?;
        tx(n.run(s,&["update-ref","refs/heads/main",oid,""],None,c))?;Ok(())
    }
    fn add_index(&mut self,e:&IndexEntry,b:&[u8])->TxResult<()>{UnbornRestoreTarget::add_index(&mut self.inner,e,b)}
    fn create_worktree(&mut self,e:&WorktreeEntry,b:Option<&[u8]>)->TxResult<()>{UnbornRestoreTarget::create_worktree(&mut self.inner,e,b)}
    fn read_back(self)->TxResult<it::Image>{
        let i=tx(born_observe(self.inner.native,&self.inner.source,&self.inner.cancel))?;
        tx(self.inner.native.run(&self.inner.source.root,&["fsck","--full","--strict"],None,&self.inner.cancel))?;Ok(i)
    }
}
fn born_observe(n:&Native,s:&Source,c:&Cancel)->Result<it::Image>{
    let (i,b)=observe(n,s,c)?;if i.catalog.version!=1||i.catalog.index.len()!=1||i.catalog.worktree.len()!=1{return Err(unverified());}
    let index=b.get(&i.catalog.index[0].blob.as_ref().ok_or_else(unverified)?.digest).ok_or_else(unverified)?.clone();
    let live=b.get(&i.catalog.worktree[0].content.as_ref().ok_or_else(unverified)?.digest).ok_or_else(unverified)?.clone();
    let head=n.run(&s.root,&["show","HEAD:draft.txt"],None,c)?;
    Ok(it::Image{repository:i.repository,tree:i.tree,safeguards:i.safeguards,index_image:i.index_image,format:s.format,platform:Platform::Unix,
        head_ref:i.catalog.head_ref,head_oid:i.catalog.head_oid,refs:i.catalog.refs,index:i.catalog.index,files:i.catalog.worktree,path:FILE.as_bytes().to_vec(),
        head_blob:Blob::Regular{mode:0o100644,bytes:head},index_blob:Blob::Regular{mode:0o100644,bytes:index},live_blob:Blob::Regular{mode:0o100644,bytes:live}})
}
fn no_locks(s:&Source)->Result<()>{
    for p in [".git/index.lock",".git/HEAD.lock",".git/refs/heads/main.lock"]{
        if !matches!(fs::symlink_metadata(s.root.join(p)),Err(e)if e.kind()==std::io::ErrorKind::NotFound){return Err(unverified());}
    }Ok(())
}
fn first_anchor(root:&Path,c:&Cancel)->Result<(Enrollment,Native,Store,Ledger,fc::Receipt)>{first_anchor_at(root,b"ref: refs/heads/main\n",c)}
fn first_anchor_at(root:&Path,head:&[u8],c:&Cancel)->Result<(Enrollment,Native,Store,Ledger,fc::Receipt)>{
    let e=Enrollment::open_at(root,head)?;first_anchor_enrolled(root,e,c)
}
fn first_anchor_enrolled(root:&Path,e:Enrollment,c:&Cancel)->Result<(Enrollment,Native,Store,Ledger,fc::Receipt)>{
    let n=Native{exe:root.join("pinned-git"),home:root.join("home")};n.attest()?;no_locks(&e.source)?;
    let v=root.join("vault");let store=Store::open(&v,&[&e.source.root],e.registration).map_err(|_|unverified())?;
    let ledger=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|unverified())?;
    let mut b=Vec::new();store.read(e.records.receipt,||*c.borrow()).map_err(|_|unverified())?.read_to_end(&mut b).map_err(|_|unverified())?;
    let (r,t)=fc::Receipt::load_record(&ledger,&b).map_err(map)?;
    if t.state!=State::Completed{return Err(unverified());}r.recheck_backup(store.read(e.records.backup,||*c.borrow()).map_err(|_|unverified())?,||*c.borrow()).map_err(map)?;
    Ok((e,n,store,ledger,r))
}
fn raw_id(plan:Key)->Key{let mut b=b"gitdock-owned-raw-index-v1".to_vec();b.extend(plan.0);key(&b)}
fn read_raw(store:&Store,r:RecordSpec,c:&Cancel)->TxResult<Vec<u8>>{
    let mut b=Vec::new();store.read(r,||*c.borrow()).map_err(|_|Error::Unverified)?.read_to_end(&mut b).map_err(|_|Error::Unverified)?;Ok(b)
}
fn publish_raw(store:&Store,plan:Key,source:&Source,before:&Image,c:&Cancel)->Result<RecordSpec>{
    let b=regular(&source.root.join(".git/index"),1024*1024)?;
    if key(&b)!=before.index_image||b.len()<12||!b.starts_with(b"DIRC"){return Err(unverified());}
    let r=spec(Kind::Backup,raw_id(plan),&b);store.publish(r,Cursor::new(b),||*c.borrow()).map_err(|_|unverified())?;Ok(r)
}
const STAGE_ENROLL:&[u8]=b"GDSE\x02";
struct StageRecords{registration:Key,records:Records,raw:RecordSpec}
impl StageRecords{
    fn save(&self,root:&Path,e:&Enrollment,name:&str)->Result<()>{
        let mut b=STAGE_ENROLL.to_vec();for k in [e.root,e.source.repository,e.source.tree,self.registration,self.records.backup.id]{b.extend(k.0);}
        for r in [self.records.backup,self.records.receipt,self.raw]{b.extend(r.len.to_be_bytes());b.extend(r.digest.0);}
        let mut f=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(root.join(name)).map_err(|_|unverified())?;
        f.write_all(&b).and_then(|_|f.sync_all()).map_err(|_|unverified())?;fs::File::open(root).and_then(|f|f.sync_all()).map_err(|_|unverified())
    }
    fn open(root:&Path,e:&Enrollment,name:&str)->Result<Self>{
        let b=regular(&root.join(name),1024)?;let b=b.strip_prefix(STAGE_ENROLL).ok_or_else(unverified)?;
        if b.len()!=5*32+3*40{return Err(unverified());}
        let mut keys=b[..160].chunks_exact(32);let mut k=||keys.next().and_then(|b|b.try_into().ok()).map(Key).ok_or_else(unverified);
        if k()?!=e.root||k()?!=e.source.repository||k()?!=e.source.tree{return Err(unverified());}
        let registration=k()?;let plan=k()?;let mut fields=b[160..].chunks_exact(40);
        let mut record=|kind,id|->Result<RecordSpec>{let b=fields.next().ok_or_else(unverified)?;Ok(RecordSpec{kind,id,len:u64::from_be_bytes(b[..8].try_into().map_err(|_|unverified())?),digest:Key(b[8..].try_into().map_err(|_|unverified())?)})};
        Ok(Self{registration,records:Records{backup:record(Kind::Backup,plan)?,receipt:record(Kind::Receipt,plan)?},raw:record(Kind::Backup,raw_id(plan))?})
    }
}
pub struct StageSession{id:String,native:Native,source:Source,_anchor:Vec<Store>,store:Store,ledger:Option<Ledger>,records:Records,
    raw_record:RecordSpec,receipt:bs::Receipt,prepared:Option<bs::Prepared>,candidate:bs::Candidate,index:Vec<u8>,bytes:Vec<u8>,challenge:[u8;32],generation:u64,task:Option<i64>}
struct Publisher<'a>{s:&'a StageSession,lease:IndexLease,cancel:Cancel,before:Key}
impl bs::LockedStage for Publisher<'_>{
    fn observe(&self)->TxResult<Image>{Ok(tx(observe(&self.s.native,&self.s.source,&self.cancel))?.0)}
    fn verify_backup(&self,r:&bs::Receipt)->TxResult<bs::CheckedBackup>{r.recheck_backup(self.s.store.read(self.s.records.backup,||*self.cancel.borrow()).map_err(|_|Error::Unverified)?,||*self.cancel.borrow())}
    fn verify_raw_index(&self,r:&bs::Receipt)->TxResult<()>{r.verify_raw_index(&read_raw(&self.s.store,self.s.raw_record,&self.cancel)?)}
    fn prepare(&mut self,p:&Plan,c:&bs::Candidate)->TxResult<()>{
        if c!=&self.s.candidate||!matches!(&p.result,Blob::Regular{mode:0o100644,bytes}if bytes==&self.s.bytes)||key(&self.s.index)!=c.index_image{return Err(Error::Unverified);}Ok(())
    }
    fn publish(self)->Publication{
        let s=self.s;let c=&self.cancel;
        if *c.borrow()||self.observe().and_then(|i|i.fingerprint())!=Ok(self.before)||s.native.attest().is_err(){return Publication::Rejected;}
        let oid=match line(s.native.run(&s.source.root,&["hash-object","-w","--stdin"],Some(&s.bytes),c).unwrap_or_default()){Ok(v)=>v,Err(_)=>return Publication::Unknown};
        if oid.as_bytes()!=s.candidate.oid||s.native.run(&s.source.root,&["cat-file","blob",&oid],None,c).ok().as_deref()!=Some(s.bytes.as_slice()){return Publication::Unknown;}
        let head=match self.observe().ok().and_then(|i|String::from_utf8(i.catalog.head_oid).ok()){Some(v)=>v,None=>return Publication::Unknown};
        let rt=match tokio::runtime::Builder::new_current_thread().enable_all().build(){Ok(v)=>v,Err(_)=>return Publication::Unknown};
        let result=rt.block_on(async{
            let Ok(p)=PreparedStage::pin(&s.source.root,&s.native.exe,"main",&head,&self.lease).await else{return Publication::Unknown;};
            let n=s.native.clone();let src=s.source.clone();let cancel=c.clone();let before=self.before;
            let fresh=tokio::task::spawn_blocking(move||observe(&n,&src,&cancel).ok().and_then(|(i,_)|i.fingerprint().ok())).await.ok().flatten();
            if fresh!=Some(before)||*c.borrow(){p.abort().await;return Publication::Unknown;}
            p.publish(&s.index,s.candidate.index_image.0).await
        });
        if s.native.attest().is_err(){Publication::Unknown}else{result}
    }
}
struct StageRecovery<'a>{source:&'a Source,native:&'a Native,store:&'a Store,record:RecordSpec,raw:RecordSpec,cancel:Cancel}
impl bs::RecoveryGuard for StageRecovery<'_>{
    fn verify_backup(&self,r:&bs::Receipt)->TxResult<bs::CheckedBackup>{r.recheck_backup(self.store.read(self.record,||*self.cancel.borrow()).map_err(|_|Error::Unverified)?,||*self.cancel.borrow())}
    fn verify_raw_index(&self,r:&bs::Receipt)->TxResult<()>{r.verify_raw_index(&read_raw(self.store,self.raw,&self.cancel)?)}
    fn observe_after_stop(&self,_:Task)->TxResult<Image>{tx(no_locks(self.source))?;Ok(tx(observe(self.native,self.source,&self.cancel))?.0)}
}
fn stage_status(id:String,r:&bs::Receipt,t:Task,n:&Native,s:&Source,store:&Store,backup:RecordSpec,raw_record:RecordSpec,c:&Cancel)->Result<pb::OwnedChangeStatus>{
    let state=status(id.clone(),r.plan_key(),t,String::new());r.verify_raw_index(&read_raw(store,raw_record,c).map_err(map)?).map_err(map)?;
    let oid=if t.state==State::Completed{r.recheck_backup(store.read(backup,||*c.borrow()).map_err(|_|unverified())?,||*c.borrow()).map_err(map)?;
        let i=observe(n,s,c)?.0;if !r.matches_completed(&i).map_err(map)?{return Err(unverified());}String::from_utf8(i.catalog.index[0].oid.clone()).map_err(|_|unverified())?}else{String::new()};
    Ok(pb::OwnedChangeStatus{workspace_id:id,plan_id:state.plan_id,task_id:t.id,sequence:t.sequence,state:state.state,verified_staged_oid:oid,verified_commit_oid:String::new()})
}
impl StageSession{
    pub async fn prepare(q:pb::OwnedChangePlanRequest,generation:u64,c:Cancel)->Result<(pb::OwnedChangePlan,Option<Self>)>{
        tokio::task::spawn_blocking(move||Self::prepare_sync(q,generation,c)).await.map_err(|_|unverified())?
    }
    fn prepare_sync(q:pb::OwnedChangePlanRequest,generation:u64,c:Cancel)->Result<(pb::OwnedChangePlan,Option<Self>)>{
        Native::check_pin()?;if !name_valid(&q.workspace_id)||generation==0||q.proposed_text.is_empty()||q.proposed_text.len()>MAX_TEXT||q.proposed_text.as_bytes().contains(&0)||!q.commit_message.is_empty(){return Err(invalid());}
        let root=root_dir()?.join(format!("{PREFIX}{}",q.workspace_id));let (e,n,anchor,_,first)=first_anchor(&root,&c)?;
        let (initial,mut contents)=observe(&n,&e.source,&c)?;if !first.matches_completed_image(&initial).map_err(map)?{return Err(unverified());}
        let original=contents.get(&initial.catalog.index[0].blob.as_ref().ok_or_else(unverified)?.digest).ok_or_else(unverified)?.clone();
        let binding=bs::Review::binding(&initial,generation).map_err(map)?;
        let old=Blob::Regular{mode:0o100644,bytes:original};let proposed=Blob::Regular{mode:0o100644,bytes:q.proposed_text.as_bytes().to_vec()};
        let snap=Snapshot::from_raw(binding.clone(),old.clone(),proposed.clone(),||*c.borrow()).map_err(|e|map(Error::Selection(e)))?;
        let preview=snap.preview(&binding,0,128).map_err(|e|map(Error::Selection(e)))?;
        if preview.total_edits==0||preview.total_edits>128{return Err(invalid());}
        let edits=preview.lines.iter().map(|p|pb::StageEdit{hunk:p.id.hunk,added:p.id.side==Side::Add,ordinal:p.id.ordinal}).collect::<Vec<_>>();
        let mut seal=Sha256::new();seal.update(b"gitdock-owned-stage-preview-v1");seal.update(initial.fingerprint().map_err(map)?.0);seal.update(generation.to_be_bytes());seal.update(q.proposed_text.as_bytes());let preview_seal=seal.finalize().to_vec();
        let rows=preview.lines.iter().map(|p|pb::OwnedChangeEdit{id:Some(pb::StageEdit{hunk:p.id.hunk,added:p.id.side==Side::Add,ordinal:p.id.ordinal}),source_line:p.source_line,display_text:p.display_text.clone().unwrap_or_default(),masked:p.kind!=crate::selection::DisplayKind::Text}).collect();
        let mut response=pb::OwnedChangePlan{workspace_id:q.workspace_id.clone(),edits,edit_rows:rows,preview_only:q.preview_only,worktree_unchanged:true,preview_seal:preview_seal.clone(),..Default::default()};
        if q.preview_only{return Ok((response,None));}
        if !q.explicitly_stage_selected||q.all_selected&&!q.selected.is_empty()||q.preview_seal!=preview_seal{return Err(invalid());}
        let selected=if q.all_selected{preview.lines.iter().map(|p|p.id).collect::<Vec<_>>()}else{q.selected.iter().map(|p|EditId{hunk:p.hunk,side:if p.added{Side::Add}else{Side::Remove},ordinal:p.ordinal}).collect()};
        let vault=root.join("stage-vault");make_dir(&vault)?;let cand=root.join("stage-candidate");let restored=root.join("stage-restored");
        n.init(&cand,e.source.format,&c)?;
        let mut built=None;let review=bs::Review::prepare(&initial,binding,old,proposed,&selected,|p|{
            let Blob::Regular{mode:0o100644,bytes}=&p.result else{return Err(Error::Unsupported);};
            let oid=tx(line(tx(n.run(&cand,&["hash-object","-w","--stdin"],Some(bytes),&c))?))?;
            tx(n.run(&cand,&["update-index","--add","--cacheinfo",&format!("100644,{oid},{FILE}")],None,&c))?;
            let actual=tx(n.run(&cand,&["ls-files","--stage","-z"],None,&c))?;
            if actual!=format!("100644 {oid} 0\t{FILE}\0").as_bytes(){return Err(Error::Unverified);}
            let index=tx(regular(&cand.join(".git/index"),1024*1024))?;let candidate=bs::Candidate{oid:oid.as_bytes().to_vec(),index_image:key(&index)};
            built=Some((candidate.clone(),index,bytes.clone()));Ok(candidate)
        },||*c.borrow()).map_err(map)?;
        let (candidate,index,bytes)=built.ok_or_else(unverified)?;
        let bundle_path=vault.join("source.bundle");let bp=bundle_path.to_str().ok_or_else(unverified)?;
        n.run(&e.source.root,&["bundle","create",bp,"refs/heads/main"],None,&c)?;
        let bundle=regular(&bundle_path,4*1024*1024)?;contents.insert(key(&bundle).0.to_vec(),bundle.clone());
        let manifest=review.manifest(&initial,content(&bundle)).map_err(map)?;let plan=review.plan_key();
        let mut archive=Cursor::new(Vec::new());let report=write_archive(&mut archive,&manifest,|r|contents.get(&r.digest).cloned().map(Cursor::new).ok_or_else(||std::io::Error::other("missing")),||*c.borrow()).map_err(|e|map(e.into()))?;
        let store=Store::create(&vault,&[&e.source.root,&cand]).map_err(|_|unverified())?;
        let archive=archive.into_inner();let backup=spec(Kind::Backup,plan,&archive);store.publish(backup,Cursor::new(archive),||*c.borrow()).map_err(|_|unverified())?;
        let mut a=Archive::open(store.read(backup,||*c.borrow()).map_err(|_|unverified())?,||*c.borrow()).map_err(|e|map(e.into()))?;
        let proof=it::restore_independent(&mut a,report.manifest_digest,|fmt,_|{
            tx(n.init(&restored,fmt,&c))?;let path=vault.join("restore.bundle");
            let bundle=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|_|Error::Unverified)?;
            Ok(BornDestination{inner:Destination{source:tx(Source::enroll(restored.clone(),fmt))?,native:&n,cancel:c.clone()},bundle,bundle_path:path})
        },||*c.borrow()).map_err(map)?;
        let old_oid=String::from_utf8(initial.catalog.head_oid.clone()).map_err(|_|unverified())?;
        let restored_stamp=stamp(&n,&restored,&old_oid,&c)?;
        let prepared=review.verify(&initial,&proof,&restored_stamp,&mut a,||*c.borrow()).map_err(map)?;
        let r=prepared.receipt().clone();let raw_record=publish_raw(&store,plan,&e.source,&initial,&c)?;r.verify_raw_index(&read_raw(&store,raw_record,&c).map_err(map)?).map_err(map)?;let b=r.encode();let receipt=spec(Kind::Receipt,plan,&b);store.publish(receipt,Cursor::new(b),||*c.borrow()).map_err(|_|unverified())?;
        let ledger=Ledger::create_private(&vault.join("tasks.sqlite")).map_err(|_|unverified())?;let records=Records{backup,receipt};
        StageRecords{registration:store.registration(),records,raw:raw_record}.save(&root,&e,"stage-enrollment")?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|unverified())?;
        if observe(&n,&e.source,&c)?.0.fingerprint().map_err(map)?!=initial.fingerprint().map_err(map)?{return Err(unverified());}
        response.plan_id=plan.0.to_vec();response.receipt_digest=receipt.digest.0.to_vec();response.challenge=challenge.to_vec();
        response.candidate_oid=String::from_utf8(candidate.oid.clone()).map_err(|_|unverified())?;response.selected_edits=selected.len() as u32;
        response.independently_restored=true;
        Ok((response,Some(Self{id:q.workspace_id,native:n,source:e.source,_anchor:vec![anchor],store,ledger:Some(ledger),records,raw_record,receipt:r,prepared:Some(prepared),candidate,index,bytes,challenge,generation,task:None})))
    }
    pub async fn confirm(self,q:pb::OwnedChangeConfirmRequest,generation:u64,c:Cancel)->(Result<pb::OwnedChangeStatus>,Self){
        tokio::task::spawn_blocking(move||{let mut s=self;let result=s.confirm_sync(q,generation,c);(result,s)}).await.expect("owned stage stopped; no replay")
    }
    fn confirm_sync(&mut self,q:pb::OwnedChangeConfirmRequest,generation:u64,c:Cancel)->Result<pb::OwnedChangeStatus>{
        if q.recover_only||q.commit||!q.explicitly_confirmed||generation!=self.generation||q.workspace_id!=self.id||q.plan_id!=self.receipt.plan_key().0||
            q.receipt_digest!=self.records.receipt.digest.0||q.challenge!=self.challenge{return Err(invalid());}
        let mut l=self.ledger.take().ok_or_else(unverified)?;
        let result=(||{
            if let Some(id)=self.task{return stage_status(self.id.clone(),&self.receipt,l.get(id).map_err(|_|unverified())?,&self.native,&self.source,&self.store,self.records.backup,self.raw_record,&c);}
            let mut bytes=Vec::new();self.store.read(self.records.receipt,||*c.borrow()).map_err(|_|unverified())?.read_to_end(&mut bytes).map_err(|_|unverified())?;
            let p=self.prepared.take().ok_or_else(unverified)?;let (task,pending)=p.confirm(&mut l,&bytes,&read_raw(&self.store,self.raw_record,&c).map_err(map)?).map_err(map)?;self.task=Some(task.id);
            let before=observe(&self.native,&self.source,&c)?.0.fingerprint().map_err(map)?;
            let t=if let Some(p)=pending{p.claim(&mut l).map_err(map)?.execute(&mut l,||Ok(Publisher{s:self,lease:IndexLease::acquire(&self.source.root)?,cancel:c.clone(),before}),
                ||Ok(tx(observe(&self.native,&self.source,&c))?.0)).map_err(map)?}else{task};
            stage_status(self.id.clone(),&self.receipt,t,&self.native,&self.source,&self.store,self.records.backup,self.raw_record,&c)
        })();self.ledger=Some(l);result
    }
    pub async fn recover(q:pb::OwnedChangeConfirmRequest,c:Cancel)->Result<pb::OwnedChangeStatus>{
        tokio::task::spawn_blocking(move||{
            if !q.recover_only||q.commit||q.explicitly_confirmed||!name_valid(&q.workspace_id)||!q.plan_id.is_empty()||!q.challenge.is_empty()||!q.receipt_digest.is_empty(){return Err(invalid());}
            let root=root_dir()?.join(format!("{PREFIX}{}",q.workspace_id));let (e,n,_anchor,_,_)=first_anchor(&root,&c)?;
            let rec=StageRecords::open(&root,&e,"stage-enrollment")?;let v=root.join("stage-vault");let store=Store::open(&v,&[&e.source.root],rec.registration).map_err(|_|unverified())?;
            let mut l=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|unverified())?;let mut b=Vec::new();
            store.read(rec.records.receipt,||*c.borrow()).map_err(|_|unverified())?.read_to_end(&mut b).map_err(|_|unverified())?;
            let (r,mut t)=bs::Receipt::load_record(&l,&b).map_err(map)?;
            if matches!(t.state,State::Running|State::CancelRequested|State::Unknown|State::Partial){
                t=r.reconcile(&mut l,t.id,&StageRecovery{source:&e.source,native:&n,store:&store,record:rec.records.backup,raw:rec.raw,cancel:c.clone()}).map_err(map)?;
            }
            stage_status(q.workspace_id,&r,t,&n,&e.source,&store,rec.records.backup,rec.raw,&c)
        }).await.map_err(|_|unverified())?
    }
}

// Born commit consumes the exact completed stage receipt. This is a separate
// durable operation and never rolls stage back or replays on failure.
use crate::{born_commit as bc,first_commit_cli::BornUpdate};
fn stage_anchor(root:&Path,e:&Enrollment,c:&Cancel)->Result<(Store,bs::Receipt)>{
    let rec=StageRecords::open(root,e,"stage-enrollment")?;let v=root.join("stage-vault");
    let store=Store::open(&v,&[&e.source.root],rec.registration).map_err(|_|unverified())?;
    let ledger=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|unverified())?;
    let mut b=Vec::new();store.read(rec.records.receipt,||*c.borrow()).map_err(|_|unverified())?.read_to_end(&mut b).map_err(|_|unverified())?;
    let (r,t)=bs::Receipt::load_record(&ledger,&b).map_err(map)?;r.verify_raw_index(&read_raw(&store,rec.raw,c).map_err(map)?).map_err(map)?;if t.state!=State::Completed{return Err(unverified());}
    r.recheck_backup(store.read(rec.records.backup,||*c.borrow()).map_err(|_|unverified())?,||*c.borrow()).map_err(map)?;
    Ok((store,r))
}
struct CommitSession{
    id:String,native:Native,source:Source,_first_anchor:Store,_stage_anchor:Store,_additional_anchors:Vec<Store>,store:Store,ledger:Option<Ledger>,
    records:Records,raw_record:RecordSpec,receipt:bc::Receipt,prepared:Option<bc::Prepared>,old:CommitStamp,candidate:CommitStamp,raw:Vec<u8>,pack:Vec<u8>,
    challenge:[u8;32],generation:u64,task:Option<i64>,
}
struct CommitPublisher<'a>{s:&'a CommitSession,lease:IndexLease,cancel:Cancel,before:Key}
impl bc::LockedBornCommit for CommitPublisher<'_>{
    fn observe(&self)->TxResult<Image>{Ok(tx(observe(&self.s.native,&self.s.source,&self.cancel))?.0)}
    fn verify_backup(&self,r:&bc::Receipt)->TxResult<bc::CheckedBackup>{r.recheck_backup(self.s.store.read(self.s.records.backup,||*self.cancel.borrow()).map_err(|_|Error::Unverified)?,||*self.cancel.borrow())}
    fn verify_raw_index(&self,r:&bc::Receipt)->TxResult<()>{r.verify_raw_index(&read_raw(&self.s.store,self.s.raw_record,&self.cancel)?)}
    fn prepare(&mut self,old:&CommitStamp,candidate:&CommitStamp)->TxResult<()>{if old!=&self.s.old||candidate!=&self.s.candidate{return Err(Error::Unverified);}Ok(())}
    fn publish(self)->Publication{
        let s=self.s;let c=&self.cancel;
        if *c.borrow()||self.observe().and_then(|i|i.fingerprint())!=Ok(self.before)||s.native.attest().is_err(){return Publication::Rejected;}
        if s.native.run(&s.source.root,&["unpack-objects"],Some(&s.pack),c).is_err(){return Publication::Unknown;}
        let oid=match std::str::from_utf8(&s.candidate.oid){Ok(v)=>v,Err(_)=>return Publication::Unknown};
        if stamp(&s.native,&s.source.root,oid,c).ok().as_ref()!=Some(&s.candidate){return Publication::Unknown;}
        let tree=match std::str::from_utf8(&s.candidate.tree_oid){Ok(v)=>v,Err(_)=>return Publication::Unknown};
        let Ok(entries)=s.native.run(&s.source.root,&["ls-tree","-r","-z",tree],None,c)else{return Publication::Unknown;};
        let Ok(entry)=std::str::from_utf8(&entries)else{return Publication::Unknown;};let v=entry.trim_end_matches('\0').split_whitespace().collect::<Vec<_>>();
        if v.len()!=4||v[0]!="100644"||v[1]!="blob"||v[3]!=FILE||
            s.native.run(&s.source.root,&["ls-files","--stage","-z"],None,c).ok()!=Some(format!("{} {} 0\t{}\0",v[0],v[2],FILE).into_bytes()){return Publication::Unknown;}
        let rt=match tokio::runtime::Builder::new_current_thread().enable_all().build(){Ok(v)=>v,Err(_)=>return Publication::Unknown};
        let result=rt.block_on(async{
            let Ok(p)=BornUpdate::pin(&s.source.root,&s.native.exe,"main",&s.old,&s.candidate,&s.raw,&self.lease)else{return Publication::Unknown;};
            let Ok(p)=p.prepare().await else{return Publication::Unknown;};
            let n=s.native.clone();let src=s.source.clone();let cancel=c.clone();let before=self.before;
            let fresh=tokio::task::spawn_blocking(move||observe(&n,&src,&cancel).ok().and_then(|(i,_)|i.fingerprint().ok())).await.ok().flatten();
            if fresh!=Some(before)||*c.borrow(){p.abort().await;return Publication::Unknown;}p.commit().await
        });
        if s.native.attest().is_err(){Publication::Unknown}else{result}
    }
}
struct CommitRecovery<'a>{source:&'a Source,native:&'a Native,store:&'a Store,record:RecordSpec,raw:RecordSpec,cancel:Cancel}
impl bc::RecoveryGuard for CommitRecovery<'_>{
    fn verify_backup(&self,r:&bc::Receipt)->TxResult<bc::CheckedBackup>{r.recheck_backup(self.store.read(self.record,||*self.cancel.borrow()).map_err(|_|Error::Unverified)?,||*self.cancel.borrow())}
    fn verify_raw_index(&self,r:&bc::Receipt)->TxResult<()>{r.verify_raw_index(&read_raw(self.store,self.raw,&self.cancel)?)}
    fn observe_after_stop(&self,_:Task)->TxResult<Image>{tx(no_locks(self.source))?;Ok(tx(observe(self.native,self.source,&self.cancel))?.0)}
}
fn commit_status(id:String,r:&bc::Receipt,t:Task,n:&Native,s:&Source,store:&Store,backup:RecordSpec,raw_record:RecordSpec,c:&Cancel)->Result<pb::OwnedChangeStatus>{
    let state=status(id.clone(),r.plan_key(),t,String::new());r.verify_raw_index(&read_raw(store,raw_record,c).map_err(map)?).map_err(map)?;
    let (staged,oid)=if t.state==State::Completed{
        r.recheck_backup(store.read(backup,||*c.borrow()).map_err(|_|unverified())?,||*c.borrow()).map_err(map)?;
        let i=observe(n,s,c)?.0;if !r.matches_completed(&i).map_err(map)?{return Err(unverified());}
        (String::from_utf8(i.catalog.index[0].oid.clone()).map_err(|_|unverified())?,String::from_utf8(i.catalog.head_oid).map_err(|_|unverified())?)
    }else{(String::new(),String::new())};
    Ok(pb::OwnedChangeStatus{workspace_id:id,plan_id:state.plan_id,task_id:t.id,sequence:t.sequence,state:state.state,verified_staged_oid:staged,verified_commit_oid:oid})
}
impl CommitSession{
    fn prepare_sync(q:pb::OwnedChangePlanRequest,generation:u64,c:Cancel)->Result<(pb::OwnedChangePlan,Self)>{
        Native::check_pin()?;if !name_valid(&q.workspace_id)||generation==0||q.preview_only||q.all_selected||!q.selected.is_empty()||
            !q.proposed_text.is_empty()||q.explicitly_stage_selected||!q.preview_seal.is_empty(){return Err(invalid());}
        crate::commit_review::validate_message(&q.commit_message)?;
        let root=root_dir()?.join(format!("{PREFIX}{}",q.workspace_id));let (e,n,first,_,_)=first_anchor(&root,&c)?;
        let (stage,stage_receipt)=stage_anchor(&root,&e,&c)?;
        let (initial,mut contents)=observe(&n,&e.source,&c)?;if !stage_receipt.matches_completed(&initial).map_err(map)?{return Err(unverified());}
        let old=initial.commit.clone().ok_or_else(unverified)?;
        let old_oid=String::from_utf8(old.oid.clone()).map_err(|_|unverified())?;
        let vault=root.join("born-vault");make_dir(&vault)?;let cand=root.join("born-candidate");let restored=root.join("born-restored");
        let bundle_path=vault.join("source.bundle");let bp=bundle_path.to_str().ok_or_else(unverified)?;
        n.run(&e.source.root,&["bundle","create",bp,"refs/heads/main"],None,&c)?;
        let bundle=regular(&bundle_path,4*1024*1024)?;contents.insert(key(&bundle).0.to_vec(),bundle.clone());
        n.init(&cand,e.source.format,&c)?;n.run(&cand,&["bundle","verify",bp],None,&c)?;
        if n.run(&cand,&["bundle","unbundle",bp],None,&c)?!=format!("{old_oid} refs/heads/main\n").as_bytes(){return Err(unverified());}
        n.run(&cand,&["update-ref","refs/heads/main",&old_oid,""],None,&c)?;
        if stamp(&n,&cand,&old_oid,&c)?!=old{return Err(unverified());}
        let entry=&initial.catalog.index[0];let data=contents.get(&entry.blob.as_ref().ok_or_else(unverified)?.digest).ok_or_else(unverified)?;
        let oid=line(n.run(&cand,&["hash-object","-w","--stdin"],Some(data),&c)?)?;if oid.as_bytes()!=entry.oid{return Err(unverified());}
        n.run(&cand,&["update-index","--add","--cacheinfo",&format!("100644,{oid},{FILE}")],None,&c)?;
        let tree=line(n.run(&cand,&["write-tree"],None,&c)?)?;if tree.as_bytes()==old.tree_oid{return Err(invalid());}
        let time=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_|unverified())?.as_secs();
        let raw=format!("tree {tree}\nparent {old_oid}\nauthor {AUTHOR} {time} +0000\ncommitter {AUTHOR} {time} +0000\n\n{}",q.commit_message).into_bytes();
        let next=line(n.run(&cand,&["hash-object","-w","-t","commit","--stdin"],Some(&raw),&c)?)?;
        let candidate=stamp(&n,&cand,&next,&c)?;let pack=n.run(&cand,&["pack-objects","--stdout","--revs"],Some(format!("{next}\n").as_bytes()),&c)?;
        let review=bc::Review::prepare(&initial,&q.commit_message,tree.as_bytes(),candidate.clone(),&raw).map_err(map)?;
        let manifest=review.manifest(&initial,content(&bundle)).map_err(map)?;let plan=review.plan_key();
        let mut a=Cursor::new(Vec::new());let report=write_archive(&mut a,&manifest,|r|contents.get(&r.digest).cloned().map(Cursor::new).ok_or_else(||std::io::Error::other("missing")),||*c.borrow()).map_err(|e|map(e.into()))?;
        let store=Store::create(&vault,&[&e.source.root,&cand]).map_err(|_|unverified())?;let a=a.into_inner();
        let backup=spec(Kind::Backup,plan,&a);store.publish(backup,Cursor::new(a),||*c.borrow()).map_err(|_|unverified())?;
        let mut a=Archive::open(store.read(backup,||*c.borrow()).map_err(|_|unverified())?,||*c.borrow()).map_err(|e|map(e.into()))?;
        let proof=it::restore_independent(&mut a,report.manifest_digest,|fmt,_|{
            tx(n.init(&restored,fmt,&c))?;let path=vault.join("restore.bundle");
            let b=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|_|Error::Unverified)?;
            Ok(BornDestination{inner:Destination{source:tx(Source::enroll(restored.clone(),fmt))?,native:&n,cancel:c.clone()},bundle:b,bundle_path:path})
        },||*c.borrow()).map_err(map)?;
        let restored_stamp=stamp(&n,&restored,&old_oid,&c)?;let restored_tree=line(n.run(&restored,&["write-tree"],None,&c)?)?;
        let prepared=review.verify(&initial,&proof,&restored_stamp,restored_tree.as_bytes(),&mut a,||*c.borrow()).map_err(map)?;
        let r=prepared.receipt().clone();let raw_record=publish_raw(&store,plan,&e.source,&initial,&c)?;r.verify_raw_index(&read_raw(&store,raw_record,&c).map_err(map)?).map_err(map)?;let bytes=r.encode();let receipt=spec(Kind::Receipt,plan,&bytes);
        store.publish(receipt,Cursor::new(bytes),||*c.borrow()).map_err(|_|unverified())?;
        let ledger=Ledger::create_private(&vault.join("tasks.sqlite")).map_err(|_|unverified())?;let records=Records{backup,receipt};
        StageRecords{registration:store.registration(),records,raw:raw_record}.save(&root,&e,"born-enrollment")?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|unverified())?;
        if observe(&n,&e.source,&c)?.0.fingerprint().map_err(map)?!=initial.fingerprint().map_err(map)?{return Err(unverified());}
        let response=pb::OwnedChangePlan{workspace_id:q.workspace_id.clone(),worktree_unchanged:true,plan_id:plan.0.to_vec(),
            receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),candidate_oid:next,independently_restored:true,
            expected_old_oid:old_oid,tree_oid:tree,commit:true,..Default::default()};
        Ok((response,Self{id:q.workspace_id,native:n,source:e.source,_first_anchor:first,_stage_anchor:stage,_additional_anchors:Vec::new(),store,ledger:Some(ledger),records,raw_record,
            receipt:r,prepared:Some(prepared),old,candidate,raw,pack,challenge,generation,task:None}))
    }
    fn confirm_sync(&mut self,q:pb::OwnedChangeConfirmRequest,generation:u64,c:Cancel)->Result<pb::OwnedChangeStatus>{
        if q.recover_only||!q.commit||!q.explicitly_confirmed||generation!=self.generation||q.workspace_id!=self.id||
            q.plan_id!=self.receipt.plan_key().0||q.receipt_digest!=self.records.receipt.digest.0||q.challenge!=self.challenge{return Err(invalid());}
        let mut l=self.ledger.take().ok_or_else(unverified)?;
        let result=(||{
            if let Some(id)=self.task{return commit_status(self.id.clone(),&self.receipt,l.get(id).map_err(|_|unverified())?,&self.native,&self.source,&self.store,self.records.backup,self.raw_record,&c);}
            let mut b=Vec::new();self.store.read(self.records.receipt,||*c.borrow()).map_err(|_|unverified())?.read_to_end(&mut b).map_err(|_|unverified())?;
            let (task,pending)=self.prepared.take().ok_or_else(unverified)?.confirm(&mut l,&b,&read_raw(&self.store,self.raw_record,&c).map_err(map)?).map_err(map)?;self.task=Some(task.id);
            let before=observe(&self.native,&self.source,&c)?.0.fingerprint().map_err(map)?;
            let t=if let Some(p)=pending{p.claim(&mut l).map_err(map)?.execute(&mut l,||Ok(CommitPublisher{s:self,lease:IndexLease::acquire(&self.source.root)?,cancel:c.clone(),before}),
                ||Ok(tx(observe(&self.native,&self.source,&c))?.0)).map_err(map)?}else{task};
            commit_status(self.id.clone(),&self.receipt,t,&self.native,&self.source,&self.store,self.records.backup,self.raw_record,&c)
        })();self.ledger=Some(l);result
    }
    fn recover_sync(q:pb::OwnedChangeConfirmRequest,c:Cancel)->Result<pb::OwnedChangeStatus>{
        if !q.recover_only||!q.commit||q.explicitly_confirmed||!name_valid(&q.workspace_id)||!q.plan_id.is_empty()||!q.challenge.is_empty()||!q.receipt_digest.is_empty(){return Err(invalid());}
        let root=root_dir()?.join(format!("{PREFIX}{}",q.workspace_id));let (e,n,_first,_,_)=first_anchor(&root,&c)?;let (_stage,_)=stage_anchor(&root,&e,&c)?;
        let rec=StageRecords::open(&root,&e,"born-enrollment")?;let v=root.join("born-vault");
        let store=Store::open(&v,&[&e.source.root],rec.registration).map_err(|_|unverified())?;
        let mut l=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|unverified())?;let mut b=Vec::new();
        store.read(rec.records.receipt,||*c.borrow()).map_err(|_|unverified())?.read_to_end(&mut b).map_err(|_|unverified())?;
        let (r,mut t)=bc::Receipt::load_record(&l,&b).map_err(map)?;
        if matches!(t.state,State::Running|State::CancelRequested|State::Unknown|State::Partial){
            t=r.reconcile(&mut l,t.id,&CommitRecovery{source:&e.source,native:&n,store:&store,record:rec.records.backup,raw:rec.raw,cancel:c.clone()}).map_err(map)?;
        }commit_status(q.workspace_id,&r,t,&n,&e.source,&store,rec.records.backup,rec.raw,&c)
    }
}
pub struct ChangeSession{inner:ChangeKind}
enum ChangeKind{Stage(StageSession),Commit(CommitSession)}
impl ChangeSession{
    pub async fn prepare(q:pb::OwnedChangePlanRequest,generation:u64,c:Cancel)->Result<(pb::OwnedChangePlan,Option<Self>)>{
        if q.commit_message.is_empty(){let (p,s)=StageSession::prepare(q,generation,c).await?;Ok((p,s.map(|s|Self{inner:ChangeKind::Stage(s)})))}
        else{tokio::task::spawn_blocking(move||{let (p,s)=CommitSession::prepare_sync(q,generation,c)?;Ok((p,Some(Self{inner:ChangeKind::Commit(s)})))}).await.map_err(|_|unverified())?}
    }
    pub async fn confirm(self,q:pb::OwnedChangeConfirmRequest,generation:u64,c:Cancel)->(Result<pb::OwnedChangeStatus>,Self){
        match self.inner{
            ChangeKind::Stage(s)=>{let (p,s)=s.confirm(q,generation,c).await;(p,Self{inner:ChangeKind::Stage(s)})},
            ChangeKind::Commit(mut s)=>tokio::task::spawn_blocking(move||{let p=s.confirm_sync(q,generation,c);(p,Self{inner:ChangeKind::Commit(s)})}).await.expect("owned born stopped; no replay")}
    }
    pub async fn recover(q:pb::OwnedChangeConfirmRequest,c:Cancel)->Result<pb::OwnedChangeStatus>{
        if q.commit{tokio::task::spawn_blocking(move||CommitSession::recover_sync(q,c)).await.map_err(|_|unverified())?}else{StageSession::recover(q,c).await}
    }
}

pub mod branch { include!("owned_branch.rs"); }
pub mod nav { include!("owned_nav.rs"); }

pub mod revert { include!("owned_revert.rs"); }

pub mod replay { include!("owned_replay.rs"); }
