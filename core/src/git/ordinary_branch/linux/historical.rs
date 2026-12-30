//! Exact selected historical HEAD reflog recovery branch. No checkout,
//! object creation, reset, or rewrite. Only a reachable older ancestor of
//! the unchanged current main, backed up independently in the chosen GDA.
use super::*;
use std::io::{Seek,SeekFrom};
use crate::{first_commit_cli::RefLogSnapshot,pb::{OrdinaryHistoricalBranchPrepare,OrdinaryHistoricalBranchPlan,OrdinaryHistoricalBranchConfirm,OrdinaryHistoricalBranchResult,RefListQuery,RefListKind}};
use crate::worktree_capture::{Reader,Body};
use super::super::super::reflog_selection::HeadLog;
fn input(q:&OrdinaryHistoricalBranchPrepare)->OrdinaryBranchPrepare{OrdinaryBranchPrepare{
    tree_id:q.tree_id.clone(),target_oid:q.current_head_oid.clone(),name:q.name.clone(),backup_path:q.backup_path.clone(),manifest_digest:q.manifest_digest.clone(),
    archive_sha256:q.archive_sha256.clone(),vault_path:q.vault_path.clone(),explicit_backup_and_vault:q.explicit_backup_and_vault,create_only:true
}}
fn oid(s:&str,len:usize)->bool{is_oid(s,len)&&!s.bytes().all(|b|b==b'0')}
pub(in crate::git) struct HistoricalPlan{
    pub(in crate::git) report:OrdinaryHistoricalBranchPlan,q:OrdinaryHistoricalBranchPrepare,generation:u64,image:Image,log:RefLogSnapshot,
    registration:Key,backup:RecordSpec,head_log:RecordSpec,main_log:Option<RecordSpec>,receipt:RecordSpec,record:Vec<u8>,plan:Key,
}
fn exact_logs(ctx:&Context,image:&Image,q:&OrdinaryHistoricalBranchPrepare,c:&Cancel)->Result<(RefLogSnapshot,Vec<u8>,Option<Vec<u8>>)>{
    if image.iter().any(|(name,row)|!row.dir&&name.starts_with(".git/logs/")&&name!=".git/logs/HEAD"&&name!=".git/logs/refs/heads/main"){
        return Err(denied());
    }
    let raw=HeadLog::capture(ctx,c)?;if q.selected_row==0||!raw.selected(q.selected_row,&q.target_oid)||raw.digest().as_slice()!=q.head_reflog_sha256{return Err(stale());}
    let h=image.get(".git/logs/HEAD").filter(|r|!r.dir).ok_or_else(stale)?;
    if h.digest!=key(raw.bytes())||h.size!=raw.bytes().len()as u64{return Err(stale());}
    let reader=Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?;let main=reader.capture(b"logs/refs/heads/main",c)?;
    let bytes=match &main.body{Body::Missing=>{if image.contains_key(".git/logs/refs/heads/main"){return Err(stale());}None},
        Body::Regular{bytes,..}=>{let row=image.get(".git/logs/refs/heads/main").filter(|r|!r.dir).ok_or_else(stale)?;if row.size!=bytes.len()as u64||row.digest!=key(bytes){return Err(stale());}Some(bytes.clone())}};
    let logs=RefLogSnapshot::read(&ctx.cwd).map_err(|_|stale())?;if !logs.valid_tip(&q.current_head_oid){return Err(denied());}
    raw.recheck(ctx,c)?;reader.recheck(b"logs/refs/heads/main",&main,c)?;Ok((logs,raw.bytes().to_vec(),bytes))
}
fn verify_stored(p:&HistoricalPlan,store:&Store,c:&Cancel)->Result<()>{
    if read(store,p.receipt,c)?!=p.record||read(store,p.backup,c)?.len()as u64!=p.backup.len||read(store,p.head_log,c)?.len()as u64!=p.head_log.len{return Err(stale());}
    if let Some(spec)=p.main_log{if read(store,spec,c)?.len()as u64!=spec.len{return Err(stale());}}Ok(())
}
pub(in crate::git) async fn prepare(g:&Git,ctx:&Context,q:OrdinaryHistoricalBranchPrepare,generation:u64,c:Cancel)->Result<HistoricalPlan>{
    if generation==0||q.tree_id!=ctx.repo.tree_id||q.current_head_oid!=ctx.repo.head_oid||q.target_oid==q.current_head_oid||!oid(&q.target_oid,ctx.oid_len)||!oid(&q.current_head_oid,ctx.oid_len)||
        !valid_name(&q.name)||q.selected_row==0||q.head_reflog_sha256.len()!=32||!q.explicitly_selected_reflog||!q.explicit_backup_and_vault||!is_oid(&q.manifest_digest,64)||!is_oid(&q.archive_sha256,64){return Err(invalid());}
    preflight(ctx,&c)?;let no=BTreeSet::new();let image=stable_image(ctx,&no,&c)?;let s=input(&q);let v=vault(&s,ctx,true)?;let bytes=selected_bytes(&s,&c)?;
    // Keep the exact independently verified selected GDA bytes in a protected
    // disposable file. The native restore helper accepts only Archive<File>.
    let temp=private_temp(ctx)?;
    let mut f=fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(temp.path().join("selected.gda")).map_err(|_|failed())?;
    f.write_all(&bytes).and_then(|_|f.sync_all()).map_err(|_|failed())?;
    let md=f.metadata().map_err(|_|failed())?;
    if !md.is_file()||md.uid()!=unsafe{libc::geteuid()}||md.mode()&0o777!=0o600||md.nlink()!=1||md.len()!=bytes.len()as u64{return Err(stale());}
    f.seek(SeekFrom::Start(0)).map_err(|_|failed())?;
    let mut actual=Vec::new();(&mut f).take(bytes.len()as u64+1).read_to_end(&mut actual).map_err(|_|failed())?;
    if actual!=bytes{return Err(stale());}drop(actual);
    f.seek(SeekFrom::Start(0)).map_err(|_|failed())?;
    let mut archive=Archive::open(f,||*c.borrow()).map_err(|_|denied())?;source_matches_op_profile(ctx,&image,archive.manifest(),Some(&q.name),None,false,true)?;
    let (log,head_raw,main_raw)=exact_logs(ctx,&image,&q,&c)?;let (_pin,native)=private_git(g,ctx)?;
    // Native readback must match the strict raw row list. Do not feed a
    // displayed date or ambiguous reflog selector back into Git.
    let actual=Box::pin(native.local_reflog(ctx,&RefListQuery{tree_id:q.tree_id.clone(),kind:RefListKind::RefListHeadReflog as i32},c.clone())).await?;
    if actual.truncated||actual.head_reflog_sha256!=q.head_reflog_sha256||actual.refs.get(q.selected_row as usize).is_none_or(|r|r.oid!=q.target_oid||r.commit_oid!=q.target_oid){return Err(stale());}
    // Complete independent native object copy proves a bounded, older
    // reachable ancestor, not just that an oid exists in a reflog.
    let count=Box::pin(verify_actual_objects_scope(&native,ctx,&image,archive.manifest(),Some(&q.target_oid),true,&c)).await?;
    if count==0{return Err(denied());}
    let restore=temp.path().join("independent");
    if !Box::pin(native.restore_rehearsal(&restore,&mut archive,&c)).await?{return Err(denied());}
    if native.query(&restore,&["cat-file","-t",&q.target_oid],&c).await?!=b"commit\n"||
        !native.query(&restore,&["merge-base","--is-ancestor",&q.target_oid,&q.current_head_oid],&c).await?.is_empty(){return Err(denied());}
    drop(archive);attest(&native)?;preflight(ctx,&c)?;if stable_image(ctx,&no,&c)?!=image||selected_bytes(&s,&c)?!=bytes||log.same(&ctx.cwd).is_err(){return Err(stale());}
    let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|failed())?;
    let mut record=b"ordinary-historical-reflog-branch-v1\0".to_vec();record.extend(key(&q.encode_to_vec()).0);record.extend(challenge);record.extend(digest_image(&image).0);record.extend(key(&bytes).0);record.extend(log.seal());
    record.extend(key(&head_raw).0);if let Some(raw)=&main_raw{record.push(1);record.extend(key(raw).0);}else{record.push(0);}
    let plan=key(&record);let backup=spec(Kind::Backup,plan,&bytes);let receipt=spec(Kind::Receipt,plan,&record);let store=Store::create(&v,&[&ctx.cwd]).map_err(|_|denied())?;
    store.publish(backup,bytes.as_slice(),||*c.borrow()).map_err(|_|failed())?;
    let mut id=plan.0.to_vec();id.extend(b"HEAD reflog");let head_log=spec(Kind::Backup,key(&id),&head_raw);store.publish(head_log,head_raw.as_slice(),||*c.borrow()).map_err(|_|failed())?;
    let main_log=if let Some(raw)=main_raw{let mut id=plan.0.to_vec();id.extend(b"main reflog");let r=spec(Kind::Backup,key(&id),&raw);store.publish(r,raw.as_slice(),||*c.borrow()).map_err(|_|failed())?;Some(r)}else{None};
    store.publish(receipt,record.as_slice(),||*c.borrow()).map_err(|_|failed())?;let _ledger=Ledger::create_private(&v.join("tasks.sqlite")).map_err(|_|failed())?;
    let report=OrdinaryHistoricalBranchPlan{tree_id:q.tree_id.clone(),current_head_oid:q.current_head_oid.clone(),target_oid:q.target_oid.clone(),selected_row:q.selected_row,head_reflog_sha256:q.head_reflog_sha256.clone(),name:q.name.clone(),
        plan_id:plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),independently_restored:true,older_ancestor_verified:true,source_unchanged:true};
    let p=HistoricalPlan{report,q,generation,image,log,registration:store.registration(),backup,head_log,main_log,receipt,record,plan};verify_stored(&p,&store,&c)?;Ok(p)
}
fn sync_recovery_ref(ctx:&Context,expected:&Image,name:&str)->Result<()>{
    if !valid_name(name){return Err(stale());}let root=open_dir(&ctx.cwd)?;let mnt=dir_mount(&root)?;
    let git=root.open_dir_nofollow(".git").map_err(|_|stale())?;let refs=git.open_dir_nofollow("refs").map_err(|_|stale())?;let heads=refs.open_dir_nofollow("heads").map_err(|_|stale())?;
    for (path,d) in [("",&root),(".git",&git),(".git/refs",&refs),(".git/refs/heads",&heads)]{
        let md=d.dir_metadata().map_err(|_|stale())?;if dir_mount(d)?!=mnt||expected.get(path).map(|r|r.id)!=Some((md.dev(),md.ino())){return Err(stale());}
    }
    let mut opt=OpenOptions::new();opt.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
    let f=heads.open_with(name,&opt).map_err(|_|stale())?.into_std();let md=f.metadata().map_err(|_|stale())?;
    if !md.is_file()||mount(&f)?!=mnt||expected.get(&format!(".git/refs/heads/{name}")).map(|r|r.id)!=Some((md.dev(),md.ino())){return Err(stale());}
    f.sync_all().map_err(|_|stale())?;super::notes::sync_dir(&heads)?;super::notes::sync_dir(&refs)
}
pub(in crate::git) async fn confirm(g:&Git,ctx:&Context,p:&HistoricalPlan,q:OrdinaryHistoricalBranchConfirm,generation:u64,c:Cancel)->Result<OrdinaryHistoricalBranchResult>{
    let r=&p.report;if !q.explicitly_confirmed||q.tree_id!=r.tree_id||q.current_head_oid!=r.current_head_oid||q.target_oid!=r.target_oid||q.selected_row!=r.selected_row||q.name!=r.name||
        q.head_reflog_sha256!=r.head_reflog_sha256||q.plan_id!=r.plan_id||q.receipt_digest!=r.receipt_digest||q.challenge!=r.challenge||p.generation.checked_add(1)!=Some(generation){return Err(invalid());}
    let no=BTreeSet::new();preflight(ctx,&c)?;if stable_image(ctx,&no,&c)?!=p.image||p.log.same(&ctx.cwd).is_err(){return Err(stale());}
    let s=input(&p.q);let v=vault(&s,ctx,false)?;let store=Store::open(&v,&[&ctx.cwd],p.registration).map_err(|_|stale())?;verify_stored(p,&store,&c)?;
    if key(&selected_bytes(&s,&c)?)!=p.backup.digest{return Err(stale());}let (_pin,native)=private_git(g,ctx)?;
    let mut ledger=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|stale())?;let repository=key(ctx.repo.tree_id.as_bytes());
    let submitted=ledger.submit(&Confirmation{plan:p.plan,dedup:p.plan,fingerprint:digest_image(&p.image),repository,intent:Intent::Branch,resources:vec![repository]}).map_err(|_|stale())?;
    let running=ledger.claim(submitted.ticket.ok_or_else(stale)?).map_err(|_|stale())?;
    let publication=async{
        if *c.borrow()||attest(&native).is_err()||stable_image(ctx,&no,&c)?!=p.image||p.log.same(&ctx.cwd).is_err(){return Err(stale());}
        let lease=IndexLease::acquire(&ctx.cwd).map_err(|_|stale())?;let mut locks=BTreeSet::from([".git/index.lock".to_owned()]);
        if stable_image(ctx,&locks,&c)?!=p.image{return Err(stale());}
        let prepared=PreparedBranchRefs::pin_historical(&ctx.cwd,&native.exe,&q.current_head_oid,&q.name,&q.target_oid,&lease).await.map_err(|_|stale())?;
        locks.extend([".git/HEAD.lock".into(),".git/refs/heads/main.lock".into(),format!(".git/refs/heads/{}.lock",q.name)]);
        if *c.borrow()||attest(&native).is_err()||stable_image(ctx,&locks,&c).ok().as_ref()!=Some(&p.image)||p.log.same(&ctx.cwd).is_err(){prepared.abort().await;return Err(stale());}
        if !matches!(prepared.commit().await,Publication::Published){return Err(stale());}drop(lease);
        let (_never_tx,never)=watch::channel(false);if p.log.same(&ctx.cwd).is_err()||attest(&native).is_err(){return Err(stale());}
        let mut after=stable_image(ctx,&no,&never)?;let path=format!(".git/refs/heads/{}",q.name);let row=after.remove(&path).ok_or_else(stale)?;
        if row.dir||row.size!=q.target_oid.len()as u64+1||row.digest!=key(format!("{}\n",q.target_oid).as_bytes())||after!=p.image{return Err(stale());}
        // Native exact readback in independent object copy confirms old
        // commit/ancestry still available, and final entire image unchanged.
        let files=super::super::super::maintenance::snapshot(ctx,&q.tree_id,&never,None)?;let scratch=Box::pin(native.maintenance_copy(ctx,&q.tree_id,&files,&never)).await?;
        if native.query(scratch.path(),&["cat-file","-t",&q.target_oid],&never).await?!=b"commit\n"||
            !native.query(scratch.path(),&["merge-base","--is-ancestor",&q.target_oid,&q.current_head_oid],&never).await?.is_empty(){return Err(stale());}
        after.insert(path,row);sync_recovery_ref(ctx,&after,&q.name)?;if stable_image(ctx,&no,&never)?!=after||p.log.same(&ctx.cwd).is_err(){return Err(stale());}
        let mut evidence=p.plan.0.to_vec();evidence.extend(digest_image(&after).0);evidence.extend(q.target_oid.as_bytes());Ok::<_,Failure>(evidence)
    }.await;
    let publication=publication.and_then(|evidence|{
        let (_never_tx,never)=watch::channel(false);let id=key(&evidence);let spec=spec(Kind::Receipt,id,&evidence);
        store.publish(spec,evidence.as_slice(),||false).map_err(|_|stale())?;if read(&store,spec,&never)?!=evidence{return Err(stale());}Ok::<_,Failure>(id)
    });
    let task=ledger.record_outcome(running,publication.map(Outcome::Completed).unwrap_or(Outcome::Unknown)).map_err(|_|stale())?;
    let done=task.state==State::Completed;Ok(OrdinaryHistoricalBranchResult{query:Some(q),task_id:task.id,state:if done{"completed"}else{"unknown"}.into(),verified_ref:if done{format!("refs/heads/{}",p.q.name)}else{String::new()},
        verified_oid:if done{p.q.target_oid.clone()}else{String::new()},index_head_worktree_reflogs_unchanged:done,independently_restored:done})
}
