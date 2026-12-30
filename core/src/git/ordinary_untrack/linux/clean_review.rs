//! GD029 review/cancel only. Never calls native clean, never deletes or publishes source.
use super::*;
use crate::{pb::{OrdinaryCleanReviewQuery,OrdinaryCleanReview,OrdinaryCleanRow,OrdinaryCleanBackupQuery,OrdinaryCleanBackup,
 OrdinaryCleanRecheckQuery,OrdinaryCleanRecheck,OrdinaryCleanCancelQuery,OrdinaryCleanCanceled},worktree_capture::names::CleanRules};
use std::collections::BTreeMap;
const MAX_FILES:usize=128;
const MAX_ENTRIES:usize=2048;
const MAX_BYTES:usize=16*1024*1024;
fn clean_key(domain:&[u8],pieces:&[&[u8]])->Key{
    let mut d=Sha256::new();d.update(b"gitdock/ordinary-clean-review/v1");d.update(domain);
    for p in pieces{d.update((p.len() as u64).to_be_bytes());d.update(p);}Key(d.finalize().into())
}
fn refuse()->Failure{failure(ErrorCode::Unsupported,"所选清理范围或策略不在安全能力内；没有删除操作")}
fn conflict()->Failure{failure(ErrorCode::StaleContext,"清理清单、索引、备份或计划已变化；原复核失效")}
fn invalid_clean()->Failure{failure(ErrorCode::InvalidRequest,"缺少明确清理复核、备份或取消授权")}
#[derive(Clone,PartialEq,Eq)]
struct Item{key:Vec<u8>,bytes:Vec<u8>,mode:u32,identity:[u64;10],ignored:bool}
impl Item{
    fn row(&self)->OrdinaryCleanRow{OrdinaryCleanRow{path_key:self.key.clone(),display_path:path_display(&self.key),bytes:self.bytes.len() as u64,
        mode:self.mode,sha256:h(&self.bytes).0.to_vec(),ignored:self.ignored}}
}
#[derive(PartialEq,Eq)]
struct Inventory{items:BTreeMap<Vec<u8>,Item>,seen:usize,bytes:usize,nested:u32,unsafe_count:u32,evidence:BTreeMap<Vec<u8>,[u64;10]>}
impl Inventory{
    fn new()->Self{Self{items:BTreeMap::new(),seen:0,bytes:0,nested:0,unsafe_count:0,evidence:BTreeMap::new()}}
    fn rows(&self)->Vec<OrdinaryCleanRow>{self.items.values().map(Item::row).collect()}
}
#[derive(PartialEq,Eq)]
struct Snapshot{structure:Key,raw:Vec<u8>,inventory:Inventory}
struct CleanBackup{store:Store,backup:RecordSpec,receipt:RecordSpec,receipt_bytes:Vec<u8>}
pub(in crate::git) struct CleanSession{
    scratch:tempfile::TempDir,native:Native,source:Source,query:OrdinaryCleanReviewQuery,original:Snapshot,plan:Key,backup:Option<CleanBackup>,
    invalidated:bool,final_checked:bool,canceled:bool,
}
fn components_clean(key:&[u8])->Result<&str>{
    backup_manifest::validate_path(key,Platform::Unix).map_err(|_|refuse())?;
    let path=std::str::from_utf8(key).map_err(|_|refuse())?;
    if path.len()>512||path.split('/').count()>12||path.chars().any(char::is_control){return Err(refuse());}
    Ok(path)
}
fn combine(prefix:&[u8],name:&[u8])->Vec<u8>{let mut key=prefix.to_vec();if !key.is_empty(){key.push(b'/');}key.extend(name);key}
fn absent(dir:&Dir,name:&str)->Result<bool>{match dir.symlink_metadata(name){Ok(_)=>Ok(false),Err(e) if e.kind()==ErrorKind::NotFound=>Ok(true),Err(_)=>Err(conflict())}}
fn nested(dir:&Dir)->Result<bool>{
    if !absent(dir,".git")?{return Ok(true);}
    Ok(!absent(dir,"HEAD")?&&!absent(dir,"objects")?&&!absent(dir,"refs")?)
}
fn ignore_at(dir:&Dir,prefix:&[u8],dev:u64,mnt:u64,rules:&mut CleanRules,out:&mut Inventory)->Result<()>{
    if absent(dir,".gitignore")?{return Ok(());}
    let (m,raw)=read_file(dir,Path::new(".gitignore"),dev,mnt,64*1024)?;
    let k=combine(prefix,b".gitignore");out.evidence.insert(k,stamp(&m));rules.push(&raw,prefix)
}
struct Walk<'a>{tracked:&'a BTreeSet<Vec<u8>>,include_dirs:bool,include_ignored:bool,dev:u64,mnt:u64,c:&'a Cancel}
impl Walk<'_>{
    fn tracked_dir(&self,key:&[u8])->bool{self.tracked.iter().any(|r|r.starts_with(key)&&r.get(key.len())==Some(&b'/'))}
    fn scan(&self,dir:&Dir,prefix:&[u8],ancestor_ignored:bool,rules:&mut CleanRules,out:&mut Inventory,depth:usize)->Result<()>{
        canceled_check(self.c)?;if depth>12{return Err(limited());}
        let dm=dir.dir_metadata().map_err(|_|conflict())?;
        if !owner(&dm,self.dev)||dir_mount(dir)?!=self.mnt{return Err(refuse());}
        out.evidence.insert(prefix.to_vec(),stamp(&dm));
        let cp=rules.checkpoint();ignore_at(dir,prefix,self.dev,self.mnt,rules,out)?;
        let mut names=Vec::new();for e in dir.entries().map_err(|_|conflict())?{
            canceled_check(self.c)?;out.seen+=1;if out.seen>MAX_ENTRIES{return Err(limited());}
            names.push(e.map_err(|_|conflict())?.file_name());
        }
        names.sort();
        for name in names{
            canceled_check(self.c)?;let n=name.as_encoded_bytes();
            if prefix.is_empty()&&n==b".git"{continue;}
            let key=combine(prefix,n);
            if components_clean(&key).is_err(){out.unsafe_count+=1;continue;}
            let m=dir.symlink_metadata(&name).map_err(|_|conflict())?;
            let ignored=ancestor_ignored||rules.ignored(&key,m.is_dir())?;
            if ignored&&!self.include_ignored{continue;}
            if m.is_dir(){
                if self.tracked.contains(&key){return Err(refuse());}
                if !self.include_dirs&&!self.tracked_dir(&key){continue;}
                if !owner(&m,self.dev){out.unsafe_count+=1;continue;}
                let child=open_child(dir,Path::new(&name),self.dev,self.mnt)?;
                if nested(&child)?{out.nested+=1;continue;}
                self.scan(&child,&key,ignored,rules,out,depth+1)?;
            }else if self.tracked.contains(&key){
                // No tracked content is opened by this review.
                continue;
            }else{
                if !m.is_file()||!owner(&m,self.dev)||!matches!(m.mode()&0o7777,0o644|0o755|0o600|0o700){out.unsafe_count+=1;continue;}
                if out.items.len()>=MAX_FILES{return Err(limited());}
                let (read,bytes)=read_file(dir,Path::new(&name),self.dev,self.mnt,FILE_CAP)?;
                if stamp(&read)!=stamp(&m){return Err(conflict());}
                out.bytes=out.bytes.checked_add(bytes.len()).ok_or_else(limited)?;
                if out.bytes>MAX_BYTES{return Err(limited());}
                out.items.insert(key.clone(),Item{key,bytes,mode:read.mode()&0o7777,identity:stamp(&read),ignored});
            }
        }
        rules.leave(cp);
        if stamp(&dir.dir_metadata().map_err(|_|conflict())?)!=stamp(&dm){return Err(conflict());}
        Ok(())
    }
}
impl CleanSession{
    fn inventory(source:&Source,q:&OrdinaryCleanReviewQuery,records:&[Record],c:&Cancel)->Result<Inventory>{
        let (mut dir,git,dev,mnt)=source.ensure_open()?;
        let mut out=Inventory::new();let mut rules=CleanRules::new();let tracked=records.iter().map(|r|r.path.clone()).collect::<BTreeSet<_>>();
        // Standard local exclude file and all selected ancestor ignore files
        // are read by anchored nofollow handles. No host/global ignore files.
        if !absent(&git,"info")?{
            let info=open_child(&git,Path::new("info"),dev,mnt)?;
            if !absent(&info,"exclude")?{let(_,bytes)=read_file(&info,Path::new("exclude"),dev,mnt,64*1024)?;rules.push(&bytes,&[])?;}
        }
        let mut prefix=Vec::new();let mut ignored=false;
        if !q.scope_key.is_empty(){
            let scope=components_clean(&q.scope_key)?;
            for part in scope.split('/'){
                let dm=dir.dir_metadata().map_err(|_|conflict())?;out.evidence.insert(prefix.clone(),stamp(&dm));
                ignore_at(&dir,&prefix,dev,mnt,&mut rules,&mut out)?;
                prefix=combine(&prefix,part.as_bytes());if tracked.contains(&prefix){return Err(refuse());}ignored=ignored||rules.ignored(&prefix,true)?;
                if ignored&&!q.include_ignored{return Err(refuse());}
                dir=open_child(&dir,Path::new(part),dev,mnt)?;
                if nested(&dir)?{return Err(refuse());}
            }
        }
        Walk{tracked:&tracked,include_dirs:q.include_dirs,include_ignored:q.include_ignored,dev,mnt,c}.scan(&dir,&prefix,ignored,&mut rules,&mut out,0)?;
        Ok(out)
    }
    fn snapshot(source:&Source,native:&Native,scratch:&Path,q:&OrdinaryCleanReviewQuery,c:&Cancel)->Result<Snapshot>{
        native.attest()?;let structure=source.structural(false,c)?;let raw=source.raw_index()?;let records=parse_index(&raw,source.oid_len)?;
        let check=tempfile::Builder::new().prefix("clean-index-").tempdir_in(scratch).map_err(|_|failed())?;
        let cand=check.path().join("native");Session::candidate_repo(native,&cand,source,&raw,c)?;Session::verify_catalog(native,&cand,&records,c)?;
        let inventory=Self::inventory(source,q,&records,c)?;
        if Self::inventory(source,q,&records,c)?!=inventory||source.structural(false,c)?!=structure||source.raw_index()?!=raw{return Err(conflict());}
        Ok(Snapshot{structure,raw,inventory})
    }
    pub(in crate::git) fn review(repo:Repository,identity:[Id;3],raw_head:String,exe:PathBuf,q:OrdinaryCleanReviewQuery,c:Cancel)->Result<(OrdinaryCleanReview,Self)>{
        if !q.explicitly_scan_and_read||q.tree_id!=repo.tree_id{return Err(invalid_clean());}
        if !q.scope_key.is_empty(){components_clean(&q.scope_key)?;}
        let anchor=combine(&q.scope_key,b".gitdock-clean-scope");
        let source=Session::check_input(&repo,identity,&raw_head,&OrdinaryUntrackReviewQuery{tree_id:q.tree_id.clone(),path_key:anchor,explicitly_read_selected:true},&c)?;
        let temp=std::env::temp_dir().canonicalize().map_err(|_|refuse())?;
        if temp.starts_with(source.root()){return Err(refuse());}
        let mut b=tempfile::Builder::new();b.prefix("gitdock-clean-review-").rand_bytes(16).permissions(fs::Permissions::from_mode(0o700));
        let scratch=b.tempdir_in(&temp).map_err(|_|failed())?;private_dir(scratch.path())?;
        if scratch.path().starts_with(source.root())||source.root().starts_with(scratch.path()){return Err(refuse());}
        let native=Native::install(&exe,scratch.path())?;
        let original=Self::snapshot(&source,&native,scratch.path(),&q,&c)?;
        let plan=clean_key(b"plan",&[scratch.path().as_os_str().as_encoded_bytes(),&original.structure.0,&h(&original.raw).0,&q.scope_key,&[q.include_dirs as u8,q.include_ignored as u8]]);
        let review=OrdinaryCleanReview{query:Some(q.clone()),plan_id:plan.0.to_vec(),rows:original.inventory.rows(),excluded_nested:original.inventory.nested,
            excluded_unsafe:original.inventory.unsafe_count,execution_allowed:false};
        Ok((review,Self{scratch,native,source,query:q,original,plan,backup:None,invalidated:false,final_checked:false,canceled:false}))
    }
    fn snapshot_now(&self,c:&Cancel)->Result<Snapshot>{Self::snapshot(&self.source,&self.native,self.scratch.path(),&self.query,c)}
    fn backup_bytes(&self)->Vec<u8>{
        let mut b=b"GDCLEANBACK\x01".to_vec();
        for v in [&self.plan.0[..],&self.original.structure.0,&self.query.scope_key,self.source.head.as_bytes(),&[self.query.include_dirs as u8,self.query.include_ignored as u8],&self.original.raw]{field(&mut b,v);}
        b.extend_from_slice(&(self.original.inventory.items.len() as u32).to_be_bytes());
        for item in self.original.inventory.items.values(){field(&mut b,&item.key);field(&mut b,&item.mode.to_be_bytes());field(&mut b,&[item.ignored as u8]);field(&mut b,&item.bytes);}
        b
    }
    fn verify_backup(&self,data:&[u8],independent:bool,c:&Cancel)->Result<()>{
        let mut b=data.strip_prefix(b"GDCLEANBACK\x01").ok_or_else(conflict)?;
        if get(&mut b,32)?!=self.plan.0||get(&mut b,32)?!=self.original.structure.0||get(&mut b,512)?!=self.query.scope_key||
            get(&mut b,64)?!=self.source.head.as_bytes()||get(&mut b,2)?!=[self.query.include_dirs as u8,self.query.include_ignored as u8]{return Err(conflict());}
        let raw=get(&mut b,INDEX_CAP)?;if raw!=self.original.raw||b.len()<4{return Err(conflict());}
        let n=be32(&b[..4])? as usize;b=&b[4..];if n!=self.original.inventory.items.len(){return Err(conflict());}
        let private=self.scratch.path().join("independent-backup");if independent{
            self.native.init(&private,&self.source.format,c)?;
            write_new(&private.join(".git/index"),raw,0o600)?;
            if private_read(&private.join(".git/index"),INDEX_CAP)?!=raw{return Err(conflict());}
            Session::verify_catalog(&self.native,&private,&parse_index(raw,self.source.oid_len)?,c)?;
        }
        for item in self.original.inventory.items.values(){
            canceled_check(c)?;
            let k=get(&mut b,512)?;let mode=get(&mut b,4)?;let ignored=get(&mut b,1)?;let bytes=get(&mut b,FILE_CAP)?;
            if k!=item.key||mode!=item.mode.to_be_bytes()||ignored!=[item.ignored as u8]||bytes!=item.bytes{return Err(conflict());}
            if independent{
                let path=private.join(components_clean(k)?);fs::create_dir_all(path.parent().ok_or_else(refuse)?).map_err(|_|failed())?;
                write_new(&path,bytes,item.mode)?;
                if private_read(&path,FILE_CAP)?!=bytes||fs::symlink_metadata(&path).map_err(|_|conflict())?.mode()&0o7777!=item.mode{return Err(conflict());}
            }
        }
        if !b.is_empty(){return Err(conflict());}Ok(())
    }
    fn durable(&self,c:&Cancel)->Result<()>{
        let b=self.backup.as_ref().ok_or_else(conflict)?;
        if read_record(&b.store,b.receipt,c)?!=b.receipt_bytes{return Err(conflict());}
        self.verify_backup(&read_record(&b.store,b.backup,c)?,false,c)
    }
    pub(in crate::git) fn backup(&mut self,q:OrdinaryCleanBackupQuery,c:Cancel)->Result<OrdinaryCleanBackup>{
        if q.tree_id!=self.query.tree_id||q.plan_id!=self.plan.0||!q.explicitly_create_backup||self.backup.is_some()||self.invalidated||self.canceled||self.original.inventory.items.is_empty(){return Err(invalid_clean());}
        if self.snapshot_now(&c)?!=self.original{self.invalidated=true;return Err(conflict());}
        let vault=PathBuf::from(&q.vault_directory);
        if !vault.is_absolute()||vault.canonicalize().map_err(|_|conflict())?!=vault||vault.starts_with(self.source.root())||self.source.root().starts_with(&vault)||vault.starts_with(self.scratch.path())||self.scratch.path().starts_with(&vault){return Err(refuse());}
        private_dir(&vault)?;if fs::read_dir(&vault).map_err(|_|conflict())?.next().is_some(){return Err(invalid_clean());}
        let store=Store::create(&vault,&[self.source.root(),self.scratch.path()]).map_err(|_|conflict())?;
        let bytes=self.backup_bytes();let backup=record_spec(Kind::Backup,clean_key(b"backup",&[&self.plan.0]),&bytes);
        put(&store,backup,bytes,&c)?;self.verify_backup(&read_record(&store,backup,&c)?,true,&c)?;
        let mut receipt_bytes=b"GDCLEANRECEIPT\x01".to_vec();
        for v in [&self.plan.0,&backup.id.0,&backup.digest.0,&store.registration().0]{receipt_bytes.extend_from_slice(v);}
        let receipt=record_spec(Kind::Receipt,clean_key(b"receipt",&[&self.plan.0]),&receipt_bytes);
        put(&store,receipt,receipt_bytes.clone(),&c)?;if read_record(&store,receipt,&c)?!=receipt_bytes{return Err(conflict());}
        self.backup=Some(CleanBackup{store,backup,receipt,receipt_bytes});
        // A late worktree change does not discard or hide a valid backup.
        if !self.snapshot_now(&c).is_ok_and(|v|v==self.original){self.invalidated=true;}
        Ok(OrdinaryCleanBackup{tree_id:q.tree_id,plan_id:q.plan_id,vault_directory:q.vault_directory,backup_relative_path:backup_path(backup),
            receipt_relative_path:receipt_path(receipt),receipt_digest:receipt.digest.0.to_vec(),backup_digest:backup.digest.0.to_vec(),independently_verified:true})
    }
    pub(in crate::git) fn recheck(&mut self,q:OrdinaryCleanRecheckQuery,c:Cancel)->Result<OrdinaryCleanRecheck>{
        if q.tree_id!=self.query.tree_id||q.plan_id!=self.plan.0||!q.explicitly_recheck||self.canceled||self.final_checked{return Err(invalid_clean());}
        let backup=self.backup.as_ref().ok_or_else(conflict)?;
        if q.receipt_digest!=backup.receipt.digest.0{return Err(invalid_clean());}
        self.final_checked=true;self.durable(&c)?;
        let now=self.snapshot_now(&c)?;let old=&self.original.inventory.items;let new=&now.inventory.items;
        let added=new.iter().filter(|(k,_)|!old.contains_key(*k)).map(|(_,v)|v.row()).collect();
        let removed=old.iter().filter(|(k,_)|!new.contains_key(*k)).map(|(_,v)|v.row()).collect();
        let changed=new.iter().filter(|(k,v)|old.get(*k).is_some_and(|x|x!=*v)).map(|(_,v)|v.row()).collect();
        let unchanged=!self.invalidated&&now==self.original;let context_changed=now.structure!=self.original.structure||now.raw!=self.original.raw;
        if !unchanged{self.invalidated=true;}
        Ok(OrdinaryCleanRecheck{tree_id:q.tree_id,plan_id:q.plan_id,rows:now.inventory.rows(),added,removed,changed,unchanged,backup_verified:true,context_changed,execution_allowed:false})
    }
    pub(in crate::git) fn cancel(&mut self,q:OrdinaryCleanCancelQuery,c:Cancel)->Result<OrdinaryCleanCanceled>{
        if q.tree_id!=self.query.tree_id||q.plan_id!=self.plan.0||!q.explicitly_cancel||self.canceled{return Err(invalid_clean());}
        let b=self.backup.as_ref().ok_or_else(conflict)?;if q.receipt_digest!=b.receipt.digest.0{return Err(invalid_clean());}
        self.canceled=true;self.invalidated=true;self.durable(&c)?;
        let b=self.backup.as_ref().ok_or_else(conflict)?;
        let mut data=b"GDCLEANCANCEL\x01".to_vec();data.extend_from_slice(&self.plan.0);data.extend_from_slice(&b.receipt.digest.0);
        let spec=record_spec(Kind::Receipt,clean_key(b"cancel",&[&self.plan.0]),&data);
        put(&b.store,spec,data.clone(),&c)?;if read_record(&b.store,spec,&c)?!=data{return Err(conflict());}
        Ok(OrdinaryCleanCanceled{tree_id:q.tree_id,plan_id:q.plan_id,backup_retained:true,cancel_relative_path:receipt_path(spec),execution_allowed:false})
    }
}

// GD020 bounded repository-level raw observation. No source write or
// ambient Git status execution. Private native operations use fixed HEAD,
// exact raw index, and read-only objects; no live working directory is given
// to native Git. Unsupported/over-limit profiles produce no partial count.
struct BatchTracked {
    observations:Vec<(ObservationSeal,AttributeAbsence)>,
    modified:BTreeSet<Vec<u8>>,missing:BTreeSet<Vec<u8>>,
}
fn batch_tracked(source:&Source,native:&Native,cand:&Path,records:&[Record],c:&Cancel)->Result<BatchTracked>{
    let reader=Reader::open(source.root(),&source.git(),&source.git())?;
    reader.require_bound_identity(source.identity)?;
    let mut out=BatchTracked{observations:vec![],modified:BTreeSet::new(),missing:BTreeSet::new()};
    let mut bytes=0usize;
    for record in records {
        canceled_check(c)?;
        let mut selected=source.clone();selected.path=record.path.clone();selected.path_str=components_clean(&record.path)?.into();
        let attrs=AttributeAbsence::capture(source.root(),&source.git(),&source.git(),&record.path,c)?;
        Session::verify_no_attrs(native,cand,&selected,&attrs,c)?;
        let blob=native.run(cand,&["cat-file","blob",&record.oid],None,c)?;
        if blob.len()>FILE_CAP||line(&native.run(cand,&["hash-object","--stdin"],Some(&blob),c)?)?!=record.oid{return Err(conflict());}
        bytes=bytes.checked_add(blob.len()).ok_or_else(limited)?;
        let observed=reader.capture(&record.path,c)?;
        match &observed.body{
            Body::Missing=>{out.missing.insert(record.path.clone());},
            Body::Regular{bytes:live,mode:Some(mode),..}=>{
                let(again,seal,actual_mode)=selected.live(&attrs,c)?;
                if live!=&again||*mode!=actual_mode||seal!=observed.seal(){return Err(conflict());}
                bytes=bytes.checked_add(live.len()).ok_or_else(limited)?;
                if live!=&blob||*mode!=record.mode&0o777{out.modified.insert(record.path.clone());}
            },
            _=>return Err(refuse()),
        }
        if bytes>MAX_BYTES{return Err(limited());}
        attrs.recheck(c)?;
        out.observations.push((observed.seal(),attrs));
    }
    Ok(out)
}
pub(in crate::git) fn batch_status(repo:Repository,identity:[Id;3],raw_head:String,exe:PathBuf,q:crate::pb::OrdinaryBatchStatusQuery,c:Cancel)->Result<crate::pb::OrdinaryBatchStatus>{
    if !q.explicitly_read_selected_repository||q.head_oid!=repo.head_oid{return Err(invalid_clean());}
    let source=Session::check_input(&repo,identity,&raw_head,&OrdinaryUntrackReviewQuery{tree_id:q.tree_id.clone(),path_key:b".gitdock-batch-observation".to_vec(),explicitly_read_selected:true},&c)?;
    let temp=std::env::temp_dir().canonicalize().map_err(|_|refuse())?;
    if temp.starts_with(source.root()){return Err(refuse());}
    let mut b=tempfile::Builder::new();b.prefix("gitdock-batch-status-").rand_bytes(16).permissions(fs::Permissions::from_mode(0o700));
    let scratch=b.tempdir_in(&temp).map_err(|_|failed())?;private_dir(scratch.path())?;
    if scratch.path().starts_with(source.root())||source.root().starts_with(scratch.path()){return Err(refuse());}
    let native=Native::install(&exe,scratch.path())?;
    let structure=source.structural(false,&c)?;let raw=source.raw_index()?;
    let records=parse_index(&raw,source.oid_len)?;
    if records.len()>32{return Err(limited());}
    let cand=scratch.path().join("candidate");Session::candidate_repo(&native,&cand,&source,&raw,&c)?;
    Session::verify_catalog(&native,&cand,&records,&c)?;
    let diff=native.run(&cand,&["-c","diff.autoRefreshIndex=false","diff-index","--cached","--name-only","--no-renames","--no-ext-diff","--no-textconv","-z",&source.head,"--"],None,&c)?;
    let staged=if diff.is_empty(){BTreeSet::new()}else{
        if diff.last()!=Some(&0){return Err(conflict());}
        let paths=diff[..diff.len()-1].split(|b|*b==0).map(|p|p.to_vec()).collect::<BTreeSet<_>>();
        if paths.len()>MAX_RECORDS||paths.iter().any(|p|components_clean(p).is_err()){return Err(refuse());}
        paths
    };
    let scope=OrdinaryCleanReviewQuery{tree_id:q.tree_id.clone(),scope_key:vec![],include_dirs:true,include_ignored:false,explicitly_scan_and_read:true};
    let untracked=CleanSession::inventory(&source,&scope,&records,&c)?;
    if untracked.nested!=0||untracked.unsafe_count!=0{return Err(refuse());}
    let tracked=batch_tracked(&source,&native,&cand,&records,&c)?;
    // Second entire bounded inventory; each tracked exact seal and
    // attribute absence must survive independently fresh recapture.
    if CleanSession::inventory(&source,&scope,&records,&c)?!=untracked{return Err(conflict());}
    let again=batch_tracked(&source,&native,&cand,&records,&c)?;
    if tracked.modified!=again.modified||tracked.missing!=again.missing||tracked.observations.len()!=again.observations.len(){return Err(conflict());}
    for ((a,attrs),(b,_)) in tracked.observations.iter().zip(&again.observations){
        if a!=b{return Err(conflict());}attrs.recheck(&c)?;
    }
    if source.structural(false,&c)?!=structure||source.raw_index()?!=raw||private_read(&cand.join(".git/index"),INDEX_CAP)?!=raw||
        line(&native.run(&cand,&["rev-parse","HEAD"],None,&c)?)?!=source.head{return Err(conflict());}
    Session::verify_catalog(&native,&cand,&records,&c)?;
    if source.structural(false,&c)?!=structure||source.raw_index()?!=raw{return Err(conflict());}
    canceled_check(&c)?;
    let keys=staged.iter().chain(tracked.modified.iter()).chain(tracked.missing.iter()).chain(untracked.items.keys()).cloned().collect::<BTreeSet<_>>();
    let paths=if q.explicitly_list_blocking_paths{keys.into_iter().map(|path_key|crate::pb::OrdinaryBatchStatusPath{
        display_path:path_display(&path_key),staged:staged.contains(&path_key),modified:tracked.modified.contains(&path_key),
        missing:tracked.missing.contains(&path_key),untracked:untracked.items.contains_key(&path_key),path_key}).collect()}else{Vec::new()};
    Ok(crate::pb::OrdinaryBatchStatus{tree_id:q.tree_id,head_oid:source.head.clone(),tracked_count:records.len() as u32,staged_count:staged.len() as u32,
        modified_count:tracked.modified.len() as u32,missing_count:tracked.missing.len() as u32,untracked_count:untracked.items.len() as u32,
        independently_rechecked:true,object_format:source.format.clone(),paths})
}
