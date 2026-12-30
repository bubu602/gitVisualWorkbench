// Included under owned_first::unix::stage. Only the completed owned lineage
// may create and subsequently move one non-current local ref. No tracking,
// reflog history, checkout, ordinary Open path or arbitrary target.
use super::*;
use crate::{branch_create as br,first_commit_cli::{PreparedBranchRefs,RefLogSnapshot}};
fn leaf_name(s:&str)->bool{s.len()<=80&&!s.is_empty()&&!s.eq_ignore_ascii_case("main")&&!s.eq_ignore_ascii_case("HEAD")&&
    !s.starts_with('.')&&!s.starts_with('-')&&!s.ends_with('.')&&!s.contains("..")&&!s.to_ascii_lowercase().ends_with(".lock")&&
    s.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_.".contains(&b))}
fn absent_path(p:&Path)->Result<()>{if matches!(fs::symlink_metadata(p),Err(e)if e.kind()==std::io::ErrorKind::NotFound){Ok(())}else{Err(unverified())}}
fn no_branch_locks(s:&Source)->Result<()>{
    no_locks(s)?;absent_path(&s.root.join(".git/packed-refs.lock"))?;
    for e in fs::read_dir(s.root.join(".git/refs/heads")).map_err(|_|unverified())?{
        if e.map_err(|_|unverified())?.file_name().to_string_lossy().ends_with(".lock"){return Err(unverified());}
    }Ok(())
}
fn observe_branches(n:&Native,s:&Source,c:&Cancel)->Result<(Image,Contents)>{
    s.check()?;let logs=RefLogSnapshot::read(&s.root).map_err(map)?;let g=s.root.join(".git");let index_before=regular(&g.join("index"),1024*1024)?;
    let row=n.run(&s.root,&["ls-files","--stage","-z"],None,c)?;let text=std::str::from_utf8(row.strip_suffix(b"\0").ok_or_else(unverified)?).map_err(|_|unverified())?;
    let fields=text.split_whitespace().collect::<Vec<_>>();if fields.len()!=4||fields[0]!="100644"||fields[2]!="0"||fields[3]!=FILE{return Err(unverified());}
    let index_oid=fields[1];let len=if s.format==ObjectFormat::Sha1{40}else{64};
    if index_oid.len()!=len||!index_oid.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(unverified());}
    let staged=n.run(&s.root,&["cat-file","blob",index_oid],None,c)?;let live=regular(&s.root.join(FILE),MAX_TEXT as u64)?;
    let refs=n.run(&s.root,&["for-each-ref","--sort=refname","--format=%(refname) %(objectname)"],None,c)?;
    let refs=std::str::from_utf8(&refs).map_err(|_|unverified())?;let mut rows=Vec::new();
    for row in refs.lines(){let (name,oid)=row.split_once(' ').ok_or_else(unverified)?;
        let leaf=name.strip_prefix("refs/heads/").ok_or_else(unverified)?;
        if leaf!="main"&&!leaf_name(leaf)||oid.len()!=len||!oid.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(unverified());}
        if leaf!="main"{absent_path(&g.join("logs/refs/heads").join(leaf))?;}
        rows.push(bm::RefState{name:name.as_bytes().to_vec(),oid:oid.as_bytes().to_vec()});
    }
    if !(1..=2).contains(&rows.len()){return Err(unverified());}
    let head=rows.iter().find(|r|r.name==b"refs/heads/main").ok_or_else(unverified)?.oid.clone();
    if rows.iter().any(|r|r.oid!=head){return Err(unverified());}
    let oid=std::str::from_utf8(&head).map_err(|_|unverified())?;if !logs.valid_tip(oid){return Err(unverified());}let commit=stamp(n,&s.root,oid,c)?;
    let catalog=Manifest{version:1,object_format:s.format as i32,platform:Platform::Unix as i32,head_oid:head.clone(),target_oid:head,
        head_ref:b"refs/heads/main".to_vec(),refs:rows,index:vec![IndexEntry{path_key:FILE.as_bytes().to_vec(),mode:0o100644,oid:index_oid.as_bytes().to_vec(),blob:Some(content(&staged))}],
        worktree:vec![WorktreeEntry{path_key:FILE.as_bytes().to_vec(),kind:EntryKind::Regular as i32,mode:0o644,content:Some(content(&live))}],..Default::default()};
    if fs::symlink_metadata(s.root.join(FILE)).map_err(|_|unverified())?.mode()&0o777!=0o644{return Err(unverified());}
    s.check()?;logs.same(&s.root).map_err(map)?;if regular(&g.join("index"),1024*1024)?!=index_before||regular(&s.root.join(FILE),MAX_TEXT as u64)?!=live{return Err(unverified());}
    let contents=BTreeMap::from([(key(&staged).0.to_vec(),staged),(key(&live).0.to_vec(),live)]);
    Ok((Image{repository:s.repository,tree:s.tree,safeguards:key(&[s.config.0,logs.seal()].concat()),index_image:key(&index_before),catalog,commit:Some(commit)},contents))
}
fn observation(n:&Native,s:&Source,c:&Cancel)->Result<br::Observation>{let i=observe_branches(n,s,c)?.0;let target=i.commit.clone().ok_or_else(unverified)?;Ok(br::Observation{image:i,target})}
struct BranchDestination<'a>{inner:Destination<'a>,bundle:fs::File,path:PathBuf}
impl RestoreTarget for BranchDestination<'_>{
    fn identity(&self)->TxResult<(Key,Key)>{UnbornRestoreTarget::identity(&self.inner)}
    fn bundle_sink(&mut self)->TxResult<&mut dyn Write>{Ok(&mut self.bundle)}
    fn import_history(&mut self,head_ref:&[u8],head_oid:&[u8],refs:&[bm::RefState])->TxResult<()>{
        if head_ref!=b"refs/heads/main"||!(1..=2).contains(&refs.len())||refs.iter().any(|r|r.oid!=head_oid){return Err(Error::Unsupported);}
        self.bundle.sync_all().map_err(|_|Error::Unverified)?;
        let p=self.path.to_str().ok_or(Error::Invalid)?;let n=self.inner.native;let s=&self.inner.source.root;let c=&self.inner.cancel;
        tx(n.run(s,&["bundle","verify",p],None,c))?;
        let b=tx(n.run(s,&["bundle","unbundle",p],None,c))?;let b=std::str::from_utf8(&b).map_err(|_|Error::Unverified)?;
        let mut actual=b.lines().collect::<Vec<_>>();actual.sort_unstable();
        let mut expected=Vec::new();for r in refs{
            let name=std::str::from_utf8(&r.name).map_err(|_|Error::Invalid)?;let leaf=name.strip_prefix("refs/heads/").ok_or(Error::Invalid)?;
            if leaf!="main"&&!leaf_name(leaf){return Err(Error::Invalid);}
            let oid=std::str::from_utf8(&r.oid).map_err(|_|Error::Invalid)?;expected.push(format!("{oid} {name}"));
        }
        expected.sort();if actual!=expected.iter().map(String::as_str).collect::<Vec<_>>(){return Err(Error::Unverified);}
        for r in refs{let name=std::str::from_utf8(&r.name).map_err(|_|Error::Invalid)?;let oid=std::str::from_utf8(&r.oid).map_err(|_|Error::Invalid)?;
            tx(n.run(s,&["-c","core.logAllRefUpdates=false","update-ref",name,oid,""],None,c))?;}
        Ok(())
    }
    fn add_index(&mut self,e:&IndexEntry,b:&[u8])->TxResult<()>{UnbornRestoreTarget::add_index(&mut self.inner,e,b)}
    fn create_worktree(&mut self,e:&WorktreeEntry,b:Option<&[u8]>)->TxResult<()>{UnbornRestoreTarget::create_worktree(&mut self.inner,e,b)}
    fn read_back(self)->TxResult<it::Image>{
        let n=self.inner.native;let s=&self.inner.source;let c=&self.inner.cancel;let (i,b)=tx(observe_branches(n,s,c))?;
        tx(n.run(&s.root,&["fsck","--full","--strict"],None,c))?;
        let index=b.get(&i.catalog.index[0].blob.as_ref().ok_or(Error::Unverified)?.digest).ok_or(Error::Unverified)?.clone();
        let live=b.get(&i.catalog.worktree[0].content.as_ref().ok_or(Error::Unverified)?.digest).ok_or(Error::Unverified)?.clone();
        let head=tx(n.run(&s.root,&["show","HEAD:draft.txt"],None,c))?;
        Ok(it::Image{repository:i.repository,tree:i.tree,safeguards:i.safeguards,index_image:i.index_image,format:s.format,platform:Platform::Unix,
            head_ref:i.catalog.head_ref,head_oid:i.catalog.head_oid,refs:i.catalog.refs,index:i.catalog.index,files:i.catalog.worktree,path:FILE.as_bytes().to_vec(),
            head_blob:Blob::Regular{mode:0o100644,bytes:head},index_blob:Blob::Regular{mode:0o100644,bytes:index},live_blob:Blob::Regular{mode:0o100644,bytes:live}})
    }
}
pub(super) fn born_anchor(root:&Path,e:&Enrollment,c:&Cancel)->Result<(Store,bc::Receipt)>{
    let rec=StageRecords::open(root,e,"born-enrollment")?;let v=root.join("born-vault");
    let store=Store::open(&v,&[&e.source.root],rec.registration).map_err(|_|unverified())?;
    let ledger=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|unverified())?;
    let mut b=Vec::new();store.read(rec.records.receipt,||*c.borrow()).map_err(|_|unverified())?.read_to_end(&mut b).map_err(|_|unverified())?;
    let (r,t)=bc::Receipt::load_record(&ledger,&b).map_err(map)?;if t.state!=State::Completed{return Err(unverified());}
    r.verify_raw_index(&read_raw(&store,rec.raw,c).map_err(map)?).map_err(map)?;
    r.recheck_backup(store.read(rec.records.backup,||*c.borrow()).map_err(|_|unverified())?,||*c.borrow()).map_err(map)?;Ok((store,r))
}
fn names(rename:bool)->(&'static str,&'static str,&'static str){if rename{("branch-rename-vault","branch-rename-restored","branch-rename-enrollment")}else{("branch-create-vault","branch-create-restored","branch-create-enrollment")}}
fn read_receipt(store:&Store,r:&br::Receipt,records:Records,raw:RecordSpec,c:&Cancel)->TxResult<()>{
    let mut b=Vec::new();store.read(records.receipt,||*c.borrow()).map_err(|_|Error::Unverified)?.read_to_end(&mut b).map_err(|_|Error::Unverified)?;
    r.check_stored(&b)?;r.verify_backup(store.read(records.backup,||*c.borrow()).map_err(|_|Error::Unverified)?,&read_raw(store,raw,c)?,||*c.borrow())
}
fn branch_anchor(root:&Path,e:&Enrollment,c:&Cancel)->Result<(Store,br::Receipt)>{branch_anchor_for(root,e,false,c)}
pub(super) fn branch_anchor_for(root:&Path,e:&Enrollment,rename:bool,c:&Cancel)->Result<(Store,br::Receipt)>{
    let (v,_,name)=names(rename);let rec=StageRecords::open(root,e,name)?;let v=root.join(v);
    let store=Store::open(&v,&[&e.source.root],rec.registration).map_err(|_|unverified())?;
    let ledger=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|unverified())?;
    let mut b=Vec::new();store.read(rec.records.receipt,||*c.borrow()).map_err(|_|unverified())?.read_to_end(&mut b).map_err(|_|unverified())?;
    let (r,t)=br::Receipt::load_record(&ledger,&b).map_err(map)?;if t.state!=State::Completed{return Err(unverified());}
    read_receipt(&store,&r,rec.records,rec.raw,c).map_err(map)?;Ok((store,r))
}
pub struct BranchSession{id:String,native:Native,source:Source,_anchors:Vec<Store>,store:Store,ledger:Option<Ledger>,records:Records,raw_record:RecordSpec,
    receipt:br::Receipt,review:Option<br::Review>,target:CommitStamp,old:Option<String>,new:String,challenge:[u8;32],generation:u64,task:Option<i64>}
struct Publisher<'a>{s:&'a BranchSession,lease:IndexLease,cancel:Cancel,before:Key}
impl br::LockedBranch for Publisher<'_>{
    fn observe(&self)->TxResult<Image>{Ok(tx(observe_branches(&self.s.native,&self.s.source,&self.cancel))?.0)}
    fn verify_receipt(&self,r:&br::Receipt)->TxResult<()>{read_receipt(&self.s.store,r,self.s.records,self.s.raw_record,&self.cancel)}
    fn verify_target(&self,target:&CommitStamp)->TxResult<CommitStamp>{let oid=std::str::from_utf8(&target.oid).map_err(|_|Error::Invalid)?;tx(stamp(&self.s.native,&self.s.source.root,oid,&self.cancel))}
    fn prepare(&mut self,full:&str,t:&CommitStamp)->TxResult<()>{
        if self.s.old.is_some()||full!=format!("refs/heads/{}",self.s.new)||t!=&self.s.target{return Err(Error::Unverified);}Ok(())
    }
    fn prepare_rename(&mut self,old:&str,new:&str,t:&CommitStamp)->TxResult<()>{
        if self.s.old.as_ref().map(|o|format!("refs/heads/{o}")).as_deref()!=Some(old)||new!=format!("refs/heads/{}",self.s.new)||t!=&self.s.target{return Err(Error::Unverified);}Ok(())
    }
    fn publish(self)->Publication{
        let s=self.s;let c=&self.cancel;
        if *c.borrow()||self.observe().and_then(|i|i.fingerprint())!=Ok(self.before)||s.native.attest().is_err(){return Publication::Rejected;}
        let oid=match std::str::from_utf8(&s.target.oid){Ok(v)=>v,Err(_)=>return Publication::Unknown};
        let rt=match tokio::runtime::Builder::new_current_thread().enable_all().build(){Ok(v)=>v,Err(_)=>return Publication::Unknown};
        let result=rt.block_on(async{
            let Ok(p)=PreparedBranchRefs::pin(&s.source.root,&s.native.exe,oid,s.old.as_deref(),&s.new,oid,&self.lease).await else{return Publication::Unknown;};
            let n=s.native.clone();let src=s.source.clone();let cancel=c.clone();let before=self.before;
            let fresh=tokio::task::spawn_blocking(move||observe_branches(&n,&src,&cancel).ok().and_then(|(i,_)|i.fingerprint().ok())).await.ok().flatten();
            if fresh!=Some(before)||*c.borrow(){p.abort().await;return Publication::Unknown;}p.commit().await
        });if s.native.attest().is_err(){Publication::Unknown}else{result}
    }
}
struct BranchRecovery<'a>{source:&'a Source,native:&'a Native,store:&'a Store,records:Records,raw:RecordSpec,cancel:Cancel}
impl br::RecoveryGuard for BranchRecovery<'_>{
    fn verify_receipt(&self,r:&br::Receipt)->TxResult<()>{read_receipt(self.store,r,self.records,self.raw,&self.cancel)}
    fn observe_after_stop(&self,_:Task)->TxResult<br::Observation>{tx(no_branch_locks(self.source))?;tx(observation(self.native,self.source,&self.cancel))}
}
fn branch_status(id:String,rename:bool,r:&br::Receipt,t:Task,n:&Native,s:&Source,store:&Store,records:Records,raw:RecordSpec,c:&Cancel)->Result<pb::OwnedBranchStatus>{
    read_receipt(store,r,records,raw,c).map_err(map)?;let state=status(id.clone(),r.plan_key(),t,String::new());
    let (name,target)=if t.state==State::Completed{
        let o=observation(n,s,c)?;if !r.matches_completed(&o).map_err(map)?{return Err(unverified());}
        let branch=o.image.catalog.refs.iter().find(|r|r.name!=b"refs/heads/main").ok_or_else(unverified)?;
        (String::from_utf8(branch.name.strip_prefix(b"refs/heads/").ok_or_else(unverified)?.to_vec()).map_err(|_|unverified())?,
         String::from_utf8(o.target.oid).map_err(|_|unverified())?)
    }else{(String::new(),String::new())};
    Ok(pb::OwnedBranchStatus{workspace_id:id,rename,plan_id:state.plan_id,task_id:t.id,sequence:t.sequence,state:state.state,verified_branch:name,verified_target_oid:target})
}
impl BranchSession{
    pub async fn prepare(q:pb::OwnedBranchPlanRequest,generation:u64,c:Cancel)->Result<(pb::OwnedBranchPlan,Self)>{
        tokio::task::spawn_blocking(move||Self::prepare_sync(q,generation,c)).await.map_err(|_|unverified())?
    }
    fn prepare_sync(q:pb::OwnedBranchPlanRequest,generation:u64,c:Cancel)->Result<(pb::OwnedBranchPlan,Self)>{
        Native::check_pin()?;if generation==0||!name_valid(&q.workspace_id)||!leaf_name(&q.new_name)||!q.explicit_ref_only||
            q.rename&&(!leaf_name(&q.old_name)||q.old_name.eq_ignore_ascii_case(&q.new_name))||!q.rename&&!q.old_name.is_empty(){return Err(invalid());}
        let root=root_dir()?.join(format!("{PREFIX}{}",q.workspace_id));let (e,n,first,_,_)=first_anchor(&root,&c)?;
        no_branch_locks(&e.source)?;let (stage,_)=stage_anchor(&root,&e,&c)?;let (born,born_receipt)=born_anchor(&root,&e,&c)?;
        let (initial,mut contents)=observe_branches(&n,&e.source,&c)?;let target=initial.commit.clone().ok_or_else(unverified)?;
        let mut anchors=vec![first,stage,born];
        if q.rename{
            let (created,receipt)=branch_anchor(&root,&e,&c)?;let o=observation(&n,&e.source,&c)?;
            if !receipt.matches_completed(&o).map_err(map)?||initial.catalog.refs.len()!=2{return Err(unverified());}anchors.push(created);
        }else{
            // Previous owned born receipt predates this branch-only log seal.
            // Check its exact original image, then use the new separately
            // observed HEAD/main log binding for all branch transactions.
            let born_image=Image{repository:initial.repository,tree:initial.tree,safeguards:e.source.config,index_image:initial.index_image,catalog:initial.catalog.clone(),commit:initial.commit.clone()};
            if !born_receipt.matches_completed(&born_image).map_err(map)?||initial.catalog.refs.len()!=1{return Err(unverified());}
        }
        let review=if q.rename{br::Review::prepare_rename(&initial,&q.old_name,&q.new_name,target.clone())}else{br::Review::prepare(&initial,&q.new_name,target.clone())}.map_err(map)?;
        let plan=review.receipt().plan_key();let (v,d,enroll)=names(q.rename);let vault=root.join(v);make_dir(&vault)?;let dest=root.join(d);
        let path=vault.join("source.bundle");let p=path.to_str().ok_or_else(unverified)?;
        // Explicit complete validated local ref set, not --all (which
        // additionally includes pseudo-ref HEAD in native bundle headers).
        let refs=initial.catalog.refs.iter().map(|r|std::str::from_utf8(&r.name).map_err(|_|unverified())).collect::<Result<Vec<_>>>()?;
        let mut bundle_args=vec!["bundle","create",p];bundle_args.extend(refs);
        n.run(&e.source.root,&bundle_args,None,&c)?;
        let bundle=regular(&path,4*1024*1024)?;contents.insert(key(&bundle).0.to_vec(),bundle.clone());
        let manifest=review.manifest(&initial,content(&bundle)).map_err(map)?;let mut a=Cursor::new(Vec::new());
        let report=write_archive(&mut a,&manifest,|r|contents.get(&r.digest).cloned().map(Cursor::new).ok_or_else(||std::io::Error::other("missing")),||*c.borrow()).map_err(|e|map(e.into()))?;
        let store=Store::create(&vault,&[&e.source.root]).map_err(|_|unverified())?;let a=a.into_inner();let backup=spec(Kind::Backup,plan,&a);
        store.publish(backup,Cursor::new(a),||*c.borrow()).map_err(|_|unverified())?;
        let raw_record=publish_raw(&store,plan,&e.source,&initial,&c)?;let raw=read_raw(&store,raw_record,&c).map_err(map)?;
        let mut a=Archive::open(store.read(backup,||*c.borrow()).map_err(|_|unverified())?,||*c.borrow()).map_err(|e|map(e.into()))?;
        let proof=it::restore_independent(&mut a,report.manifest_digest,|fmt,_|{
            tx(n.init(&dest,fmt,&c))?;let path=vault.join("restore.bundle");let bundle=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|_|Error::Unverified)?;
            Ok(BranchDestination{inner:Destination{source:tx(Source::enroll(dest.clone(),fmt))?,native:&n,cancel:c.clone()},bundle,path})
        },||*c.borrow()).map_err(map)?;
        let oid=String::from_utf8(target.oid.clone()).map_err(|_|unverified())?;let restored=stamp(&n,&dest,&oid,&c)?;
        let review=review.bind_backup(&initial,&proof,&restored,&raw,&mut a,||*c.borrow()).map_err(map)?;
        let r=review.receipt().clone();let b=r.encode();let receipt=spec(Kind::Receipt,plan,&b);store.publish(receipt,Cursor::new(b),||*c.borrow()).map_err(|_|unverified())?;
        let ledger=Ledger::create_private(&vault.join("tasks.sqlite")).map_err(|_|unverified())?;let records=Records{backup,receipt};
        StageRecords{registration:store.registration(),records,raw:raw_record}.save(&root,&e,enroll)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|unverified())?;
        if observe_branches(&n,&e.source,&c)?.0.fingerprint().map_err(map)?!=initial.fingerprint().map_err(map)?{return Err(unverified());}
        let response=pb::OwnedBranchPlan{workspace_id:q.workspace_id.clone(),rename:q.rename,old_name:q.old_name.clone(),new_name:q.new_name.clone(),target_oid:oid,
            plan_id:plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),independently_restored:true,ref_only_no_reflog:true};
        Ok((response,Self{id:q.workspace_id,native:n,source:e.source,_anchors:anchors,store,ledger:Some(ledger),records,raw_record,receipt:r,
            review:Some(review),target,old:if q.rename{Some(q.old_name)}else{None},new:q.new_name,challenge,generation,task:None}))
    }
    pub async fn confirm(self,q:pb::OwnedBranchConfirmRequest,generation:u64,c:Cancel)->(Result<pb::OwnedBranchStatus>,Self){
        tokio::task::spawn_blocking(move||{let mut s=self;let result=s.confirm_sync(q,generation,c);(result,s)}).await.expect("owned branch stopped; no replay")
    }
    fn confirm_sync(&mut self,q:pb::OwnedBranchConfirmRequest,generation:u64,c:Cancel)->Result<pb::OwnedBranchStatus>{
        if q.rename!=self.old.is_some()||!q.explicitly_confirmed||q.workspace_id!=self.id||generation!=self.generation||
            q.plan_id!=self.receipt.plan_key().0||q.receipt_digest!=self.records.receipt.digest.0||q.challenge!=self.challenge{return Err(invalid());}
        let mut l=self.ledger.take().ok_or_else(unverified)?;
        let result=(||{
            if let Some(id)=self.task{return branch_status(self.id.clone(),q.rename,&self.receipt,l.get(id).map_err(|_|unverified())?,&self.native,&self.source,&self.store,self.records,self.raw_record,&c);}
            let mut b=Vec::new();self.store.read(self.records.receipt,||*c.borrow()).map_err(|_|unverified())?.read_to_end(&mut b).map_err(|_|unverified())?;
            let review=self.review.take().ok_or_else(unverified)?;let (task,pending)=review.confirm_verified(&mut l,&b,&read_raw(&self.store,self.raw_record,&c).map_err(map)?).map_err(map)?;self.task=Some(task.id);
            let before=observe_branches(&self.native,&self.source,&c)?.0.fingerprint().map_err(map)?;
            let t=if let Some(p)=pending{p.claim(&mut l).map_err(map)?.execute(&mut l,||Ok(Publisher{s:self,lease:IndexLease::acquire(&self.source.root)?,cancel:c.clone(),before}),
                ||tx(observation(&self.native,&self.source,&c))).map_err(map)?}else{task};
            branch_status(self.id.clone(),q.rename,&self.receipt,t,&self.native,&self.source,&self.store,self.records,self.raw_record,&c)
        })();self.ledger=Some(l);result
    }
    pub async fn recover(q:pb::OwnedBranchRecoverRequest,c:Cancel)->Result<pb::OwnedBranchStatus>{
        tokio::task::spawn_blocking(move||{
            Native::check_pin()?;if !name_valid(&q.workspace_id){return Err(invalid());}
            let root=root_dir()?.join(format!("{PREFIX}{}",q.workspace_id));let (e,n,_first,_,_)=first_anchor(&root,&c)?;no_branch_locks(&e.source)?;
            let (_stage,_)=stage_anchor(&root,&e,&c)?;let (_born,_)=born_anchor(&root,&e,&c)?;
            let _created=if q.rename{Some(branch_anchor(&root,&e,&c)?.0)}else{None};
            let (v,_,name)=names(q.rename);let rec=StageRecords::open(&root,&e,name)?;let vault=root.join(v);
            let store=Store::open(&vault,&[&e.source.root],rec.registration).map_err(|_|unverified())?;
            let mut l=Ledger::open_private(&vault.join("tasks.sqlite")).map_err(|_|unverified())?;let mut b=Vec::new();
            store.read(rec.records.receipt,||*c.borrow()).map_err(|_|unverified())?.read_to_end(&mut b).map_err(|_|unverified())?;
            let (r,mut t)=br::Receipt::load_record(&l,&b).map_err(map)?;
            if matches!(t.state,State::Running|State::CancelRequested|State::Unknown|State::Partial){
                t=r.reconcile(&mut l,t.id,&BranchRecovery{source:&e.source,native:&n,store:&store,records:rec.records,raw:rec.raw,cancel:c.clone()}).map_err(map)?;
            }
            branch_status(q.workspace_id,q.rename,&r,t,&n,&e.source,&store,rec.records,rec.raw,&c)
        }).await.map_err(|_|unverified())?
    }
}
