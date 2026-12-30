// Actual ordinary born commit: an explicit bounded current-main transaction,
// never an app-owned rehearsal and never a general ordinary repository writer.
use super::*;
use crate::{born_commit as bc,index_transaction::{self as it,RestoreTarget},first_commit_cli::BornUpdate,selection::Blob};
const BORN_PREFIX:&str="gitdock-ordinary-born-";
const AMEND_PREFIX:&str="gitdock-ordinary-amend-";
fn profile(amend:bool)->(&'static str,&'static [u8]){if amend{(AMEND_PREFIX,b"GDOA\x01")}else{(BORN_PREFIX,b"GDOB\x01")}}
struct HeadEntry{file:String,mode:u32,oid:String}
fn head_entries(n:&Native,source:&OrdinarySource,old:&CommitStamp,c:&Cancel)->Result<Vec<HeadEntry>>{
    let tree=std::str::from_utf8(&old.tree_oid).map_err(|_|bad())?;
    let raw=n.run(&source.root,&["ls-tree","-r","-z",tree],None,c)?;
    let mut result=Vec::new();let body=raw.strip_suffix(b"\0").ok_or_else(bad)?;
    for row in body.split(|b|*b==0){
        let row_text=std::str::from_utf8(row).map_err(|_|od())?;let (header,file)=row_text.split_once('\t').ok_or_else(od)?;
        let v=header.split_ascii_whitespace().collect::<Vec<_>>();
        if v.len()!=3||v[1]!="blob"||!member_name(file,true)||v[2].len()!=old.oid.len()||!v[2].bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(od());}
        let mode=u32::from_str_radix(v[0],8).map_err(|_|od())?;
        let size=line(n.run(&source.root,&["cat-file","-s",v[2]],None,c)?)?.parse::<usize>().map_err(|_|od())?;if size>MAX_TEXT{return Err(od());}
        let member=source.members.get(result.len()).ok_or_else(od)?;
        if file!=member.file||mode!=(0o100000|member.mode){return Err(od());}
        result.push(HeadEntry{file:file.into(),mode,oid:v[2].into()});
    }
    if result.len()!=source.members.len(){return Err(od());}Ok(result)
}
fn select_born_source(repo:&pb::Repository,identity:[(u64,u64);3],c:&Cancel)->Result<OrdinarySource>{
    if repo.head_oid.is_empty()||repo.head_ref!="refs/heads/main"||repo.git_dir!=repo.common_dir||
        Path::new(&repo.git_dir)!=Path::new(&repo.root).join(".git"){return Err(od());}
    let p=crate::enrollment_preflight::preflight(pb::EnrollmentPreflightQuery{tree_id:repo.tree_id.clone()},repo.clone(),identity,"refs/heads/main".into(),c)?;
    if !p.structural_candidate||!p.index_present{return Err(od());}
    let raw=regular(&Path::new(&repo.git_dir).join("index"),RAW_CAP)?;
    let names=parse_bounded_index(&raw,format(&repo.object_format)?,true,true)?.into_iter().map(|e|e.file).collect();
    OrdinarySource::enroll_born(repo,identity,names,c)
}
struct OrdinaryBornDestination<'a>{inner:OrdinaryDestination<'a>,bundle:fs::File,bundle_path:PathBuf}
impl RestoreTarget for OrdinaryBornDestination<'_>{
    fn identity(&self)->TxResult<(Key,Key)>{UnbornRestoreTarget::identity(&self.inner)}
    fn bundle_sink(&mut self)->TxResult<&mut dyn Write>{Ok(&mut self.bundle)}
    fn import_history(&mut self,head_ref:&[u8],head_oid:&[u8],refs:&[bm::RefState])->TxResult<()>{
        if head_ref!=b"refs/heads/main"||refs.len()!=1||refs[0].name!=head_ref||refs[0].oid!=head_oid{return Err(Error::Unsupported);}
        self.bundle.sync_all().map_err(|_|Error::Unverified)?;
        let p=self.bundle_path.to_str().ok_or(Error::Invalid)?;let root=&self.inner.root;let n=self.inner.n;let c=&self.inner.c;
        tx(n.run(root,&["bundle","verify",p],None,c))?;
        if tx(n.run(root,&["bundle","unbundle",p],None,c))?!=[head_oid,b" refs/heads/main\n"].concat(){return Err(Error::Unverified);}
        let oid=std::str::from_utf8(head_oid).map_err(|_|Error::Invalid)?;
        tx(n.run(root,&["update-ref","refs/heads/main",oid,""],None,c))?;Ok(())
    }
    fn add_index(&mut self,e:&IndexEntry,b:&[u8])->TxResult<()>{UnbornRestoreTarget::add_index(&mut self.inner,e,b)}
    fn create_worktree(&mut self,e:&WorktreeEntry,b:Option<&[u8]>)->TxResult<()>{UnbornRestoreTarget::create_worktree(&mut self.inner,e,b)}
    fn read_back(self)->TxResult<it::Image>{
        let root=&self.inner.root;let g=root.join(".git");let n=self.inner.n;let c=&self.inner.c;
        let md=fs::symlink_metadata(root).map_err(|_|Error::Unverified)?;let gm=fs::symlink_metadata(&g).map_err(|_|Error::Unverified)?;
        let oid=tx(line(tx(n.run(root,&["rev-parse","--verify","HEAD^{commit}"],None,c))?))?;
        let repo=pb::Repository{root:root.to_string_lossy().into_owned(),git_dir:g.to_string_lossy().into_owned(),common_dir:g.to_string_lossy().into_owned(),
            tree_id:g.to_string_lossy().into_owned(),object_format:format_text(self.inner.fmt).into(),head_ref:"refs/heads/main".into(),head_oid:oid.clone(),
            branches:vec![pb::Branch{name:"refs/heads/main".into(),oid}],..Default::default()};
        let s=tx(OrdinarySource::enroll_born(&repo,[(md.dev(),md.ino()),(gm.dev(),gm.ino()),(gm.dev(),gm.ino())],self.inner.names.clone(),c))?;
        let (i,contents,_)=tx(ordinary_observe(n,&s,false,c))?;
        let old=i.commit.as_ref().ok_or(Error::Unverified)?;
        let entries=tx(head_entries(n,&s,old,c))?;
        let index=&i.catalog.index[0];let live=&i.catalog.worktree[0];let first=&entries[0];
        let head=tx(n.run(root,&["cat-file","blob",&first.oid],None,c))?;
        let staged=contents.get(&index.blob.as_ref().ok_or(Error::Unverified)?.digest).ok_or(Error::Unverified)?.clone();
        let live_data=contents.get(&live.content.as_ref().ok_or(Error::Unverified)?.digest).ok_or(Error::Unverified)?.clone();
        tx(n.run(root,&["fsck","--full","--strict"],None,c))?;
        Ok(it::Image{repository:i.repository,tree:i.tree,safeguards:i.safeguards,index_image:i.index_image,format:s.format,platform:Platform::Unix,
            path:index.path_key.clone(),head_blob:Blob::Regular{mode:first.mode,bytes:head},index_blob:Blob::Regular{mode:index.mode,bytes:staged},
            live_blob:Blob::Regular{mode:0o100000|live.mode,bytes:live_data},head_ref:i.catalog.head_ref,head_oid:i.catalog.head_oid,refs:i.catalog.refs,index:i.catalog.index,files:i.catalog.worktree})
    }
}
pub struct OrdinaryBornSession{
    id:String,n:Native,source:OrdinarySource,old:CommitStamp,candidate:CommitStamp,raw:Vec<u8>,old_raw:Option<Vec<u8>>,pack:Vec<u8>,author_name:String,author_email:String,
    prepared:Option<bc::Prepared>,receipt:bc::Receipt,store:Store,ledger:Option<Ledger>,records:Records,raw_record:RecordSpec,challenge:[u8;32],generation:u64,task:Option<i64>
}
impl OrdinaryBornSession{
    pub async fn prepare(exe:PathBuf,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornPlanRequest,generation:u64,c:Cancel)->Result<(pb::OrdinaryBornPlan,Self)>{
        tokio::task::spawn_blocking(move||Self::prepare_sync(exe,repo,identity,q,generation,false,c)).await.map_err(|_|bad())?
    }
    pub async fn prepare_amend(exe:PathBuf,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryAmendPlanRequest,generation:u64,c:Cancel)->Result<(pb::OrdinaryBornPlan,Self)>{
        if !q.explicitly_rewrite_message||!q.explicitly_preserve_index{return Err(od());}
        let q=pb::OrdinaryBornPlanRequest{tree_id:q.tree_id,expected_old_oid:q.expected_old_oid,changed_path_keys:Vec::new(),author_name:q.author_name,author_email:q.author_email,message:q.message,explicitly_all_staged_changes:false,explicitly_private_backup:q.explicitly_private_backup,explicitly_preserve_live:q.explicitly_preserve_live};
        tokio::task::spawn_blocking(move||Self::prepare_sync(exe,repo,identity,q,generation,true,c)).await.map_err(|_|bad())?
    }
    fn prepare_sync(exe:PathBuf,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornPlanRequest,generation:u64,amend:bool,c:Cancel)->Result<(pb::OrdinaryBornPlan,Self)>{
        Native::check_pin()?;if generation==0||q.tree_id!=repo.tree_id||q.expected_old_oid!=repo.head_oid||q.explicitly_all_staged_changes==amend||
            !q.explicitly_private_backup||!q.explicitly_preserve_live{return Err(od());}
        crate::commit_review::validate_message(&q.message)?;let author=author(&q.author_name,&q.author_email)?;
        let selected=if amend{Vec::new()}else{selected_names(q.changed_path_keys,true)?};
        let (prefix,magic)=profile(amend);
        let source=select_born_source(&repo,identity,&c)?;
        let temp=tempfile::Builder::new().prefix(prefix).rand_bytes(16).permissions(fs::Permissions::from_mode(0o700)).tempdir_in(root_dir()?).map_err(|_|bad())?;
        let root=temp.path().canonicalize().map_err(|_|bad())?;private_dir(&root)?;
        if root.starts_with(&source.root)||source.root.starts_with(&root){return Err(od());}
        let id=root.file_name().and_then(|n|n.to_str()).and_then(|n|n.strip_prefix(prefix)).ok_or_else(bad)?.to_owned();
        if !name_valid(&id){return Err(bad());}
        let n=Native::install(&exe,&root)?;
        let (initial,mut contents,raw_index)=ordinary_observe(&n,&source,false,&c)?;
        let old=initial.commit.clone().ok_or_else(bad)?;let old_oid=String::from_utf8(old.oid.clone()).map_err(|_|bad())?;
        if old_oid!=q.expected_old_oid{return Err(bad());}
        let heads=head_entries(&n,&source,&old,&c)?;
        let changed=heads.iter().zip(&initial.catalog.index).filter_map(|(h,i)|if h.oid.as_bytes()!=i.oid{Some(h.file.clone())}else{None}).collect::<Vec<_>>();
        if !amend&&(changed.is_empty()||changed!=selected){return Err(od());}
        let candidate_path=root.join("candidate");let restored=root.join("independent-restore");let vault=root.join("vault");make_dir(&vault)?;
        let bundle_path=vault.join("source.bundle");let bp=bundle_path.to_str().ok_or_else(bad)?;
        n.run(&source.root,&["bundle","create",bp,"refs/heads/main"],None,&c)?;
        let bundle=regular(&bundle_path,4*1024*1024)?;contents.insert(key(&bundle).0.to_vec(),bundle.clone());
        n.init(&candidate_path,source.format,&c)?;
        n.run(&candidate_path,&["bundle","verify",bp],None,&c)?;
        if n.run(&candidate_path,&["bundle","unbundle",bp],None,&c)?!=format!("{old_oid} refs/heads/main\n").as_bytes(){return Err(bad());}
        n.run(&candidate_path,&["update-ref","refs/heads/main",&old_oid,""],None,&c)?;
        if stamp(&n,&candidate_path,&old_oid,&c)?!=old{return Err(bad());}
        for e in &initial.catalog.index{
            let data=contents.get(&e.blob.as_ref().ok_or_else(bad)?.digest).ok_or_else(bad)?;
            let oid=line(n.run(&candidate_path,&["hash-object","-w","--stdin"],Some(data),&c)?)?;
            if oid.as_bytes()!=e.oid{return Err(bad());}
        }
        write_new_sync(&candidate_path.join(".git/index"),&raw_index)?;
        if n.run(&candidate_path,&["ls-files","--stage","-z"],None,&c)?!=native_index_lines(&initial.catalog.index)?{return Err(bad());}
        let staged_tree=line(n.run(&candidate_path,&["write-tree"],None,&c)?)?;
        if (!amend&&staged_tree.as_bytes()==old.tree_oid)||n.run(&candidate_path,&["ls-tree","-r","-z",&staged_tree],None,&c)?!=native_tree_lines(&initial.catalog.index)?{return Err(od());}
        let (tree,parent,old_raw)=if amend{
            let raw=n.run(&candidate_path,&["cat-file","commit",&old_oid],None,&c)?;
            let parents=bc::amend_parents(&raw,&old).map_err(map)?;
            (String::from_utf8(old.tree_oid.clone()).map_err(|_|bad())?,String::from_utf8(parents).map_err(|_|bad())?,Some(raw))
        }else{(staged_tree.clone(),format!("parent {old_oid}\n"),None)};
        let time=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_|bad())?.as_secs();
        let raw=format!("tree {tree}\n{parent}author {author} {time} +0000\ncommitter {author} {time} +0000\n\n{}",q.message).into_bytes();
        let next=line(n.run(&candidate_path,&["hash-object","-w","-t","commit","--stdin"],Some(&raw),&c)?)?;
        if n.run(&candidate_path,&["cat-file","commit",&next],None,&c)?!=raw{return Err(bad());}
        let candidate=stamp(&n,&candidate_path,&next,&c)?;
        // Existing complete old DAG is independently restored above. Export
        // only new reachable objects; no thin pack or arbitrary input.
        let pack=n.run(&candidate_path,&["pack-objects","--stdout","--revs"],Some(format!("{next}\n^{old_oid}\n").as_bytes()),&c)?;
        let review=if let Some(old_raw)=&old_raw{bc::Review::prepare_amend(&initial,&q.message,staged_tree.as_bytes(),candidate.clone(),&raw,old_raw)}
            else{bc::Review::prepare(&initial,&q.message,staged_tree.as_bytes(),candidate.clone(),&raw)}.map_err(map)?;
        let manifest=review.manifest(&initial,content(&bundle)).map_err(map)?;let plan=review.plan_key();
        let mut a=Cursor::new(Vec::new());let report=write_archive(&mut a,&manifest,|r|contents.get(&r.digest).cloned().map(Cursor::new).ok_or_else(||std::io::Error::other("missing exact history/index/live content")),||*c.borrow()).map_err(|e|map(e.into()))?;
        let store=Store::create(&vault,&[&source.root,&candidate_path]).map_err(|_|bad())?;let a=a.into_inner();
        let backup=spec(Kind::Backup,plan,&a);store.publish(backup,Cursor::new(a),||*c.borrow()).map_err(|_|bad())?;
        let raw_record=raw_spec(plan,&raw_index);store.publish(raw_record,Cursor::new(raw_index.clone()),||*c.borrow()).map_err(|_|bad())?;
        let mut a=Archive::open(store.read(backup,||*c.borrow()).map_err(|_|bad())?,||*c.borrow()).map_err(|e|map(e.into()))?;
        let names=source.members.iter().map(|m|m.file.clone()).collect::<Vec<_>>();
        let proof=it::restore_independent(&mut a,report.manifest_digest,|fmt,_|{
            tx(n.init(&restored,fmt,&c))?;let path=vault.join("restore.bundle");
            let b=fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|_|Error::Unverified)?;
            Ok(OrdinaryBornDestination{inner:OrdinaryDestination{n:&n,root:restored.clone(),names:names.clone(),multi:true,fmt,c:c.clone()},bundle:b,bundle_path:path})
        },||*c.borrow()).map_err(map)?;
        let restored_stamp=stamp(&n,&restored,&old_oid,&c)?;let restored_tree=line(n.run(&restored,&["write-tree"],None,&c)?)?;
        let prepared=review.verify(&initial,&proof,&restored_stamp,restored_tree.as_bytes(),&mut a,||*c.borrow()).map_err(map)?;
        let receipt=prepared.receipt().clone();receipt.verify_raw_index(&raw_index).map_err(map)?;
        let bytes=receipt.encode();let stored=spec(Kind::Receipt,plan,&bytes);store.publish(stored,Cursor::new(bytes),||*c.borrow()).map_err(|_|bad())?;
        let ledger=Ledger::create_private(&vault.join("tasks.sqlite")).map_err(|_|bad())?;
        let mut enrolled=magic.to_vec();for k in [dir_key(&root)?,source.repository,source.tree,source.objects,source.heads,source.config,source.raw,store.registration(),plan]{enrolled.extend(k.0);}
        for r in [backup,stored,raw_record]{enrolled.extend(r.id.0);enrolled.extend(r.len.to_be_bytes());enrolled.extend(r.digest.0);}
        enrolled.push(source.members.len() as u8);
        for m in &source.members{enrolled.extend((m.file.len() as u16).to_be_bytes());enrolled.extend(m.file.as_bytes());enrolled.extend(m.identity.0.to_be_bytes());enrolled.extend(m.identity.1.to_be_bytes());enrolled.extend(m.mode.to_be_bytes());}
        enrolled.extend(source.mnt.to_be_bytes());enrolled.extend(source.index_identity.0.to_be_bytes());enrolled.extend(source.index_identity.1.to_be_bytes());enrolled.extend(source.index_mode.to_be_bytes());
        write_new_sync(&root.join("enrollment"),&enrolled)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|bad())?;
        if ordinary_observe(&n,&source,false,&c)?.0.fingerprint().map_err(map)?!=initial.fingerprint().map_err(map)?{return Err(bad());}
        fs::File::open(&root).and_then(|f|f.sync_all()).map_err(|_|bad())?;fs::File::open(root.parent().ok_or_else(bad)?).and_then(|f|f.sync_all()).map_err(|_|bad())?;
        if temp.into_path()!=root{return Err(bad());}
        let members=initial.catalog.index.iter().zip(&initial.catalog.worktree).map(|(i,w)|{
            let staged=i.blob.as_ref().ok_or_else(bad)?;let live=w.content.as_ref().ok_or_else(bad)?;
            Ok(pb::OrdinaryFirstMember{path_key:i.path_key.clone(),staged_oid:String::from_utf8(i.oid.clone()).map_err(|_|bad())?,staged_bytes:staged.length,live_bytes:live.length,live_differs:staged.digest!=live.digest})
        }).collect::<Result<Vec<_>>>()?;
        let amend_parent_oids=if let Some(old_raw)=&old_raw{
            let p=bc::amend_parents(old_raw,&old).map_err(map)?;
            if p.is_empty(){Vec::new()}else{vec![String::from_utf8(p[7..p.len()-1].to_vec()).map_err(|_|bad())?]}
        }else{Vec::new()};
        let p=pb::OrdinaryBornPlan{tree_id:q.tree_id,vault_id:id.clone(),plan_id:plan.0.to_vec(),receipt_digest:stored.digest.0.to_vec(),challenge:challenge.to_vec(),
            candidate_oid:next,tree_oid:tree,expected_old_oid:old_oid,author,message:q.message,raw_index_digest:source.raw.0.to_vec(),
            independently_restored:true,source_unchanged:true,publication_authorized:true,members,amend_original_tree_oid:if amend{String::from_utf8(old.tree_oid.clone()).map_err(|_|bad())?}else{String::new()},amend_preserved_parent_oids:amend_parent_oids,amend_preserves_index:amend,changed_path_keys:if amend{Vec::new()}else{changed.into_iter().map(String::into_bytes).collect()}};
        Ok((p,Self{id,n,source,old,candidate,raw,old_raw,pack,author_name:q.author_name,author_email:q.author_email,prepared:Some(prepared),receipt,store,ledger:Some(ledger),
            records:Records{backup,receipt:stored},raw_record,challenge,generation,task:None}))
    }
}
fn born_raw(store:&Store,raw:RecordSpec,source:&OrdinarySource,c:&Cancel)->TxResult<Vec<u8>>{
    verify_raw(store,raw,source,c)?;
    let mut bytes=Vec::new();store.read(raw,||*c.borrow()).map_err(|_|Error::Unverified)?.read_to_end(&mut bytes).map_err(|_|Error::Unverified)?;Ok(bytes)
}
struct BornPublisher<'a>{s:&'a OrdinaryBornSession,lease:IndexLease,c:Cancel,before:Key}
impl bc::LockedBornCommit for BornPublisher<'_>{
    fn observe(&self)->TxResult<Image>{Ok(tx(ordinary_observe(&self.s.n,&self.s.source,true,&self.c))?.0)}
    fn verify_backup(&self,r:&bc::Receipt)->TxResult<bc::CheckedBackup>{r.recheck_backup(self.s.store.read(self.s.records.backup,||*self.c.borrow()).map_err(|_|Error::Unverified)?,||*self.c.borrow())}
    fn verify_raw_index(&self,r:&bc::Receipt)->TxResult<()>{r.verify_raw_index(&born_raw(&self.s.store,self.s.raw_record,&self.s.source,&self.c)?)}
    fn prepare(&mut self,old:&CommitStamp,candidate:&CommitStamp)->TxResult<()>{
        if old!=&self.s.old||candidate!=&self.s.candidate||self.observe()?.fingerprint()?!=self.before{return Err(Error::Stale);}Ok(())
    }
    fn publish(self)->Publication{
        let s=self.s;let c=&self.c;
        let Ok(initial)=self.observe()else{return Publication::Rejected;};
        if *c.borrow()||initial.fingerprint()!=Ok(self.before)||s.n.attest().is_err(){return Publication::Rejected;}
        if s.n.run(&s.source.root,&["unpack-objects"],Some(&s.pack),c).is_err(){return Publication::Unknown;}
        let Ok(oid)=std::str::from_utf8(&s.candidate.oid)else{return Publication::Unknown;};
        let Ok(tree)=std::str::from_utf8(&s.candidate.tree_oid)else{return Publication::Unknown;};
        if stamp(&s.n,&s.source.root,oid,c).ok().as_ref()!=Some(&s.candidate){return Publication::Unknown;}
        let (Ok(expected),Ok(staged))=(s.n.run(&s.source.root,&["ls-tree","-r","-z",tree],None,c),s.n.run(&s.source.root,&["ls-files","--stage","-z"],None,c))else{return Publication::Unknown;};
        let tree_correct=if let Some(old_raw)=&s.old_raw{
            bc::verify_amend(old_raw,&s.old,&s.raw,&s.candidate).is_ok()&&
                s.n.run(&s.source.root,&["ls-tree","-r","-z",std::str::from_utf8(&s.old.tree_oid).unwrap_or("")],None,c).ok().as_ref()==Some(&expected)
        }else{native_tree_lines(&initial.catalog.index).ok()==Some(expected)};
        if !tree_correct||native_index_lines(&initial.catalog.index).ok()!=Some(staged){return Publication::Unknown;}
        if self.observe().and_then(|i|i.fingerprint())!=Ok(self.before)||*c.borrow()||s.n.attest().is_err(){return Publication::Unknown;}
        let rt=match tokio::runtime::Builder::new_current_thread().enable_all().build(){Ok(v)=>v,Err(_)=>return Publication::Unknown};
        let result=rt.block_on(async{
            let pin=if let Some(old_raw)=&s.old_raw{BornUpdate::pin_amend(&s.source.root,&s.n.exe,"main",&s.old,&s.candidate,&s.raw,old_raw,&self.lease)}
                else{BornUpdate::pin(&s.source.root,&s.n.exe,"main",&s.old,&s.candidate,&s.raw,&self.lease)};
            let Ok(pin)=pin.and_then(|p|p.explicit_reflog_identity(&s.author_name,&s.author_email))else{return Publication::Unknown;};
            let Ok(p)=pin.prepare().await else{return Publication::Unknown;};
            let n=s.n.clone();let source=s.source.clone();let cancel=c.clone();let before=self.before;
            let fresh=tokio::task::spawn_blocking(move||ordinary_observe(&n,&source,true,&cancel).ok().and_then(|(i,_,_)|i.fingerprint().ok())).await.ok().flatten();
            if fresh!=Some(before)||*c.borrow()||s.n.attest().is_err()||p.verify_locks().is_err()||self.verify_backup(&s.receipt).is_err()||self.verify_raw_index(&s.receipt).is_err(){p.abort().await;return Publication::Unknown;}
            p.commit().await
        });
        if s.n.attest().is_err(){Publication::Unknown}else{result}
    }
}
struct BornRecovered<'a>{n:&'a Native,s:&'a OrdinarySource,store:&'a Store,records:Records,raw:RecordSpec,c:Cancel}
impl bc::RecoveryGuard for BornRecovered<'_>{
    fn verify_backup(&self,r:&bc::Receipt)->TxResult<bc::CheckedBackup>{r.recheck_backup(self.store.read(self.records.backup,||*self.c.borrow()).map_err(|_|Error::Unverified)?,||*self.c.borrow())}
    fn verify_raw_index(&self,r:&bc::Receipt)->TxResult<()>{r.verify_raw_index(&born_raw(self.store,self.raw,self.s,&self.c)?)}
    fn observe_after_stop(&self,_:Task)->TxResult<Image>{Ok(tx(ordinary_observe(self.n,self.s,false,&self.c))?.0)}
}
fn born_status(id:String,r:&bc::Receipt,t:Task,store:&Store,records:Records,raw:RecordSpec,n:&Native,s:&OrdinarySource,c:&Cancel)->Result<pb::OwnedFirstStatus>{
    let guard=BornRecovered{n,s,store,records,raw,c:c.clone()};
    bc::RecoveryGuard::verify_raw_index(&guard,r).map_err(map)?;
    let oid=if t.state==State::Completed{
        bc::RecoveryGuard::verify_backup(&guard,r).map_err(map)?;
        let (i,_,_)=ordinary_observe(n,s,false,c)?;
        if !r.matches_completed(&i).map_err(map)?{return Err(bad());}
        String::from_utf8(i.catalog.head_oid).map_err(|_|bad())?
    }else{String::new()};
    Ok(status(id,r.plan_key(),t,oid))
}
impl OrdinaryBornSession{
    pub fn is_amend(&self)->bool{self.old_raw.is_some()}
    pub async fn confirm(self,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornConfirmRequest,generation:u64,c:Cancel)->(Result<pb::OwnedFirstStatus>,Self){
        tokio::task::spawn_blocking(move||{let mut s=self;let r=s.confirm_sync(repo,identity,q,generation,c);(r,s)}).await.expect("ordinary born worker stopped; no replay")
    }
    fn confirm_sync(&mut self,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornConfirmRequest,generation:u64,c:Cancel)->Result<pb::OwnedFirstStatus>{
        if generation!=self.generation||q.tree_id!=repo.tree_id||identity!=self.source.identity||Path::new(&repo.root)!=self.source.root||
            Path::new(&repo.git_dir)!=self.source.root.join(".git")||q.vault_id!=self.id||q.expected_old_oid.as_bytes()!=self.old.oid||
            q.plan_id!=self.receipt.plan_key().0||q.receipt_digest!=self.records.receipt.digest.0||q.challenge!=self.challenge||!q.explicitly_confirmed{return Err(od());}
        let mut ledger=self.ledger.take().ok_or_else(bad)?;
        let result=(||{
            if let Some(id)=self.task{return born_status(self.id.clone(),&self.receipt,ledger.get(id).map_err(|_|bad())?,&self.store,self.records,self.raw_record,&self.n,&self.source,&c);}
            let prepared=self.prepared.take().ok_or_else(bad)?;
            let (initial,_,_)=ordinary_observe(&self.n,&self.source,false,&c)?;
            if initial.commit.as_ref()!=Some(&self.old){return Err(bad());}
            let raw=born_raw(&self.store,self.raw_record,&self.source,&c).map_err(map)?;
            let mut bytes=Vec::new();self.store.read(self.records.receipt,||*c.borrow()).map_err(|_|bad())?.read_to_end(&mut bytes).map_err(|_|bad())?;
            let (t,pending)=prepared.confirm(&mut ledger,&bytes,&raw).map_err(map)?;self.task=Some(t.id);
            let before=initial.fingerprint().map_err(map)?;
            let t=if let Some(p)=pending{p.claim(&mut ledger).map_err(map)?.execute(&mut ledger,
                ||Ok(BornPublisher{s:self,lease:IndexLease::acquire(&self.source.root)?,before,c:c.clone()}),
                ||Ok(tx(ordinary_observe(&self.n,&self.source,false,&c))?.0)).map_err(map)?}else{t};
            born_status(self.id.clone(),&self.receipt,t,&self.store,self.records,self.raw_record,&self.n,&self.source,&c)
        })();self.ledger=Some(ledger);result
    }
    pub async fn recover(repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornRecoverRequest,c:Cancel)->Result<pb::OwnedFirstStatus>{
        tokio::task::spawn_blocking(move||recover_born(repo,identity,q,false,c)).await.map_err(|_|bad())?
    }
    pub async fn recover_amend(repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornRecoverRequest,c:Cancel)->Result<pb::OwnedFirstStatus>{
        tokio::task::spawn_blocking(move||recover_born(repo,identity,q,true,c)).await.map_err(|_|bad())?
    }
}
fn recover_born(repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryBornRecoverRequest,amend:bool,c:Cancel)->Result<pb::OwnedFirstStatus>{
    let (prefix,magic)=profile(amend);
    Native::check_pin()?;if !name_valid(&q.vault_id)||q.tree_id!=repo.tree_id||repo.bare||repo.shallow||!repo.sequence.is_empty()||
        repo.head_oid.is_empty()||repo.head_ref!="refs/heads/main"||repo.git_dir!=repo.common_dir||identity[1]!=identity[2]||Path::new(&repo.git_dir)!=Path::new(&repo.root).join(".git"){return Err(od());}
    let root=root_dir()?.join(format!("{prefix}{}",q.vault_id));private_dir(&root)?;
    let e=regular(&root.join("enrollment"),2048)?;let e=e.strip_prefix(magic).ok_or_else(bad)?;
    if e.len()<9*32+3*72+1+2+48{return Err(bad());}
    let mut k=e[..9*32].chunks_exact(32);let mut get=||k.next().and_then(|b|b.try_into().ok()).map(Key).ok_or_else(bad);
    if get()?!=dir_key(&root)?{return Err(bad());}
    let repository=get()?;let tree=get()?;let objects=get()?;let heads=get()?;let config=get()?;let raw=get()?;let reg=get()?;let plan=get()?;
    let mut records=e[9*32..9*32+3*72].chunks_exact(72);let mut rec=|kind|->Result<RecordSpec>{
        let b=records.next().ok_or_else(bad)?;Ok(RecordSpec{kind,id:Key(b[..32].try_into().map_err(|_|bad())?),len:u64::from_be_bytes(b[32..40].try_into().map_err(|_|bad())?),digest:Key(b[40..].try_into().map_err(|_|bad())?)})
    };
    let backup=rec(Kind::Backup)?;let receipt=rec(Kind::Receipt)?;let raw_record=rec(Kind::Backup)?;
    if backup.id!=plan||receipt.id!=plan||raw_record.digest!=raw{return Err(bad());}
    let data=&e[9*32+3*72..];let count=*data.first().ok_or_else(bad)? as usize;let mut offset=1;
    if count==0||count>4{return Err(bad());}
    let mut members:Vec<Member>=Vec::new();
    for _ in 0..count{
        let len=u16::from_be_bytes(data.get(offset..offset+2).ok_or_else(bad)?.try_into().map_err(|_|bad())?) as usize;offset+=2;
        let file=String::from_utf8(data.get(offset..offset+len).ok_or_else(bad)?.to_vec()).map_err(|_|bad())?;offset+=len;
        if !member_name(&file,true)||members.last().is_some_and(|m|m.file>=file){return Err(od());}
        let r=data.get(offset..offset+20).ok_or_else(bad)?;offset+=20;
        let identity=(u64::from_be_bytes(r[..8].try_into().map_err(|_|bad())?),u64::from_be_bytes(r[8..16].try_into().map_err(|_|bad())?));
        let mode=u32::from_be_bytes(r[16..20].try_into().map_err(|_|bad())?);members.push(Member{file,identity,mode});
    }
    let r=data.get(offset..).ok_or_else(bad)?;if r.len()!=28{return Err(bad());}
    let mnt=u64::from_be_bytes(r[..8].try_into().map_err(|_|bad())?);let index_identity=(u64::from_be_bytes(r[8..16].try_into().map_err(|_|bad())?),u64::from_be_bytes(r[16..24].try_into().map_err(|_|bad())?));let index_mode=u32::from_be_bytes(r[24..].try_into().map_err(|_|bad())?);
    let s=OrdinarySource{root:PathBuf::from(repo.root),identity,repository,tree,objects,heads,config,format:format(&repo.object_format)?,members,multi:true,born:true,index_identity,index_mode,mnt,raw};
    s.check(false,&c)?;let n=Native{exe:root.join("pinned-git"),home:root.join("home")};n.attest()?;
    let vault=root.join("vault");let store=Store::open(&vault,&[&s.root],reg).map_err(|_|bad())?;
    let mut ledger=Ledger::open_private(&vault.join("tasks.sqlite")).map_err(|_|bad())?;
    let mut bytes=Vec::new();store.read(receipt,||*c.borrow()).map_err(|_|bad())?.read_to_end(&mut bytes).map_err(|_|bad())?;
    let (r,mut t)=bc::Receipt::load_record(&ledger,&bytes).map_err(map)?;if r.plan_key()!=plan{return Err(bad());}
    let records=Records{backup,receipt};
    if matches!(t.state,State::Running|State::CancelRequested|State::Unknown|State::Partial){
        t=r.reconcile(&mut ledger,t.id,&BornRecovered{n:&n,s:&s,store:&store,records,raw:raw_record,c:c.clone()}).map_err(map)?;
    }
    born_status(q.vault_id,&r,t,&store,records,raw_record,&n,&s,&c)
}
