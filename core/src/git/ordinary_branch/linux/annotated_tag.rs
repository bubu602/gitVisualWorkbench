//! GD040 first unsigned annotated tag in the strict direct ordinary profile.
//! Reuses the receipt-bound anonymous loose-object primitive under the
//! existing index/main native guard. Exactly one new tag object and ref.
use super::*;
use super::notes::{Material,put_object,sync_dir};
use crate::{first_commit_cli::{PreparedStage,RefLogSnapshot},pb::{OrdinaryAnnotatedTagPrepare,OrdinaryAnnotatedTagConfirm,OrdinaryAnnotatedTagPlan,OrdinaryAnnotatedTagResult}};
use std::{io::{Seek,SeekFrom},time::{SystemTime,UNIX_EPOCH}};
const TAG_OBJECT_MAX:u64=128*1024;
fn input(q:&OrdinaryAnnotatedTagPrepare)->OrdinaryBranchPrepare{OrdinaryBranchPrepare{
    tree_id:q.tree_id.clone(),target_oid:q.target_oid.clone(),name:q.name.clone(),backup_path:q.backup_path.clone(),manifest_digest:q.manifest_digest.clone(),
    archive_sha256:q.archive_sha256.clone(),vault_path:q.vault_path.clone(),explicit_backup_and_vault:q.explicit_backup_and_vault,create_only:true
}}
fn valid_author(q:&OrdinaryAnnotatedTagPrepare)->bool{
    let name=&q.tagger_name;let email=&q.tagger_email;
    !name.is_empty()&&name.len()<=80&&name.trim()==name&&name.bytes().all(|b|b.is_ascii_alphanumeric()||b" ._-'".contains(&b))&&email.len()<=128&&
    email.split('@').count()==2&&!email.starts_with('@')&&!email.ends_with('@')&&email.bytes().all(|b|b.is_ascii_alphanumeric()||b"._+-@".contains(&b))
}
fn oid(s:&str,len:usize)->bool{is_oid(s,len)&&!s.bytes().all(|b|b==b'0')}
pub(in crate::git) struct AnnotatedTagPlan{
    pub(in crate::git) report:OrdinaryAnnotatedTagPlan,q:OrdinaryAnnotatedTagPrepare,generation:u64,image:Image,registration:Key,
    backup:RecordSpec,receipt:RecordSpec,record:Vec<u8>,plan:Key,material:Material,raw_tag:Vec<u8>,
}
async fn proof(g:&Git,dir:&Path,target:&str,object:&str,raw:&[u8],len:usize,c:&Cancel)->Result<()>{
    if !oid(target,len)||!oid(object,len)||target==object||
       g.query(dir,&["cat-file","-t",target],c).await?!=b"commit\n"||g.query(dir,&["cat-file","-t",object],c).await?!=b"tag\n"||
       g.query(dir,&["cat-file","tag",object],c).await?!=raw||
       line(&g.query(dir,&["rev-parse",&format!("{object}^{{commit}}")],c).await?)?!=target{return Err(stale());}
    let args=["hash-object","-t","tag","--stdin"].map(str::to_owned);let (status,out)=g.run_input(Some(dir),&args,Some(raw.to_vec()),c.clone()).await?;
    if status!=Some(0)||line(&out)?!=object{return Err(stale());}Ok(())
}
fn verify_stored(p:&AnnotatedTagPlan,store:&Store,c:&Cancel)->Result<()>{
    if read(store,p.receipt,c)?!=p.record||read(store,p.backup,c)?.len()as u64!=p.backup.len||read(store,p.material.record,c)?!=p.material.compressed{return Err(stale());}Ok(())
}
pub(in crate::git) async fn prepare(g:&Git,ctx:&Context,q:OrdinaryAnnotatedTagPrepare,generation:u64,c:Cancel)->Result<AnnotatedTagPlan>{
    let message=std::str::from_utf8(&q.message).map_err(|_|invalid())?;crate::commit_review::validate_message(message)?;
    if generation==0||q.tree_id!=ctx.repo.tree_id||q.target_oid!=ctx.repo.head_oid||!oid(&q.target_oid,ctx.oid_len)||!valid_name(&q.name)||
        !q.explicitly_first_unsigned_annotated_tag||!q.explicit_backup_and_vault||!valid_author(&q)||message.contains("-----BEGIN ")||
        super::super::super::commit_note::sensitive_note(message)||!is_oid(&q.manifest_digest,64)||!is_oid(&q.archive_sha256,64){return Err(invalid());}
    preflight(ctx,&c)?;let no=BTreeSet::new();let image=stable_image(ctx,&no,&c)?;let s=input(&q);let v=vault(&s,ctx,true)?;let bytes=selected_bytes(&s,&c)?;
    // Keep the exact independently verified selected GDA bytes in a protected
    // disposable file. The native restore helper accepts only Archive<File>.
    let restore=private_temp(ctx)?;
    let mut f=fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(restore.path().join("selected.gda")).map_err(|_|failed())?;
    f.write_all(&bytes).and_then(|_|f.sync_all()).map_err(|_|failed())?;
    let md=f.metadata().map_err(|_|failed())?;
    if !md.is_file()||md.uid()!=unsafe{libc::geteuid()}||md.mode()&0o777!=0o600||md.nlink()!=1||md.len()!=bytes.len()as u64{return Err(stale());}
    f.seek(SeekFrom::Start(0)).map_err(|_|failed())?;
    let mut actual=Vec::new();(&mut f).take(bytes.len()as u64+1).read_to_end(&mut actual).map_err(|_|failed())?;
    if actual!=bytes{return Err(stale());}drop(actual);
    f.seek(SeekFrom::Start(0)).map_err(|_|failed())?;
    let mut archive=Archive::open(f,||*c.borrow()).map_err(|_|denied())?;source_matches_create(ctx,&image,archive.manifest(),&q.name,true)?;
    let (_pin,native)=private_git(g,ctx)?;Box::pin(verify_actual_objects(&native,ctx,&image,archive.manifest(),&c)).await?;
    if !Box::pin(native.restore_rehearsal(&restore.path().join("independent"),&mut archive,&c)).await?{return Err(denied());}drop(archive);
    let originals=super::super::super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?;
    let scratch=Box::pin(native.maintenance_copy(ctx,&q.tree_id,&originals,&c)).await?;let dir=scratch.path();
    let full=format!("refs/tags/{}",q.name);if !native.query(dir,&["check-ref-format",&full],&c).await?.is_empty(){return Err(denied());}
    let time=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_|failed())?.as_secs();let date=format!("{time} +0000");
    let args=["-c","core.hooksPath=/dev/null","-c","core.logAllRefUpdates=false","-c","tag.gpgsign=false","tag","-a","--no-sign","--cleanup=verbatim","-F","-",&q.name,&q.target_oid].map(str::to_owned);
    let mut cmd=native.command(Some(dir),&args);cmd.env("GIT_COMMITTER_NAME",&q.tagger_name).env("GIT_COMMITTER_EMAIL",&q.tagger_email).env("GIT_COMMITTER_DATE",&date)
        .env("GIT_EDITOR","false").env("GIT_EXEC_PATH",dir.join("no-programs"));
    let (status,raw,_)=native.run_child_diagnostic(cmd,Some(q.message.clone()),c.clone(),Duration::from_secs(15),true,Some(dir),1024,true).await?;
    if status!=Some(0)||!raw.is_empty(){return Err(denied());}
    let object=line(&native.query(dir,&["rev-parse","--verify",&full],&c).await?)?;if !oid(&object,ctx.oid_len){return Err(stale());}
    let mut raw_tag=format!("object {}\ntype commit\ntag {}\ntagger {} <{}> {date}\n\n",q.target_oid,q.name,q.tagger_name,q.tagger_email).into_bytes();raw_tag.extend(&q.message);
    Box::pin(proof(&native,dir,&q.target_oid,&object,&raw_tag,ctx.oid_len,&c)).await?;
    let rel=format!("{}/{}",&object[..2],&object[2..]);if originals.contains_key(&rel){return Err(denied());}
    let path=dir.join("objects").join(&rel);let md=fs::symlink_metadata(&path).map_err(|_|denied())?;
    if !md.is_file()||md.len()==0||md.len()>TAG_OBJECT_MAX{return Err(denied());}let compressed=fs::read(path).map_err(|_|failed())?;
    if compressed.len()as u64!=md.len(){return Err(stale());}
    let verify=Box::pin(native.maintenance_copy(ctx,&q.tree_id,&originals,&c)).await?;let path=verify.path().join("objects").join(rel);
    fs::create_dir_all(path.parent().ok_or_else(failed)?).map_err(|_|failed())?;
    fs::OpenOptions::new().write(true).create_new(true).open(path).and_then(|mut f|f.write_all(&compressed)).map_err(|_|failed())?;
    Box::pin(proof(&native,verify.path(),&q.target_oid,&object,&raw_tag,ctx.oid_len,&c)).await?;
    attest(&native)?;preflight(ctx,&c)?;if stable_image(ctx,&no,&c)?!=image||selected_bytes(&s,&c)?!=bytes{return Err(stale());}
    let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|failed())?;
    let mut record=b"ordinary-first-unsigned-annotated-tag-v1\0".to_vec();record.extend(key(&q.encode_to_vec()).0);record.extend(challenge);record.extend(digest_image(&image).0);
    record.extend(key(&bytes).0);record.extend(object.as_bytes());record.extend(key(&raw_tag).0);record.extend(key(&compressed).0);
    let plan=key(&record);let backup=spec(Kind::Backup,plan,&bytes);let receipt=spec(Kind::Receipt,plan,&record);let store=Store::create(&v,&[&ctx.cwd]).map_err(|_|denied())?;
    store.publish(backup,bytes.as_slice(),||*c.borrow()).map_err(|_|failed())?;
    let mut id=plan.0.to_vec();id.extend(object.as_bytes());let material_spec=spec(Kind::Backup,key(&id),&compressed);
    store.publish(material_spec,compressed.as_slice(),||*c.borrow()).map_err(|_|failed())?;
    store.publish(receipt,record.as_slice(),||*c.borrow()).map_err(|_|failed())?;let _ledger=Ledger::create_private(&v.join("tasks.sqlite")).map_err(|_|failed())?;
    let report=OrdinaryAnnotatedTagPlan{tree_id:q.tree_id.clone(),target_oid:q.target_oid.clone(),name:q.name.clone(),candidate_tag_oid:object.clone(),message_sha256:key(&q.message).0.to_vec(),
        plan_id:plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),independently_restored:true,source_unchanged:true};
    let p=AnnotatedTagPlan{report,q,generation,image,registration:store.registration(),backup,receipt,record,plan,material:Material{oid:object,compressed,record:material_spec},raw_tag};
    verify_stored(&p,&store,&c)?;Ok(p)
}
fn sync_tag_ref(ctx:&Context,expected:&Image,name:&str)->Result<()>{
    if !valid_name(name){return Err(stale());}let root=open_dir(&ctx.cwd)?;let mnt=dir_mount(&root)?;let git=root.open_dir_nofollow(".git").map_err(|_|stale())?;
    let refs=git.open_dir_nofollow("refs").map_err(|_|stale())?;let tags=refs.open_dir_nofollow("tags").map_err(|_|stale())?;
    for (path,d) in [("",&root),(".git",&git),(".git/refs",&refs),(".git/refs/tags",&tags)]{
        let md=d.dir_metadata().map_err(|_|stale())?;if dir_mount(d)?!=mnt||expected.get(path).map(|r|r.id)!=Some((md.dev(),md.ino())){return Err(stale());}
    }
    let mut opts=OpenOptions::new();opts.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
    let file=tags.open_with(name,&opts).map_err(|_|stale())?.into_std();let md=file.metadata().map_err(|_|stale())?;
    if !md.is_file()||mount(&file)?!=mnt||expected.get(&format!(".git/refs/tags/{name}")).map(|r|r.id)!=Some((md.dev(),md.ino())){return Err(stale());}
    file.sync_all().map_err(|_|stale())?;sync_dir(&tags)?;sync_dir(&refs)?;Ok(())
}
pub(in crate::git) async fn confirm(g:&Git,ctx:&Context,p:&AnnotatedTagPlan,q:OrdinaryAnnotatedTagConfirm,generation:u64,c:Cancel)->Result<OrdinaryAnnotatedTagResult>{
    if !q.explicitly_confirmed||q.tree_id!=p.report.tree_id||q.target_oid!=p.report.target_oid||q.name!=p.report.name||q.candidate_tag_oid!=p.report.candidate_tag_oid||
        q.plan_id!=p.report.plan_id||q.receipt_digest!=p.report.receipt_digest||q.challenge!=p.report.challenge||p.generation.checked_add(1)!=Some(generation){return Err(invalid());}
    let no=BTreeSet::new();preflight(ctx,&c)?;if stable_image(ctx,&no,&c)?!=p.image{return Err(stale());}
    let s=input(&p.q);let v=vault(&s,ctx,false)?;let store=Store::open(&v,&[&ctx.cwd],p.registration).map_err(|_|stale())?;verify_stored(p,&store,&c)?;
    if key(&selected_bytes(&s,&c)?)!=p.backup.digest{return Err(stale());}let (_pin,native)=private_git(g,ctx)?;
    let mut ledger=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|stale())?;let repository=key(ctx.repo.tree_id.as_bytes());
    let submitted=ledger.submit(&Confirmation{plan:p.plan,dedup:p.plan,fingerprint:digest_image(&p.image),repository,intent:Intent::Branch,resources:vec![repository]}).map_err(|_|stale())?;
    let running=ledger.claim(submitted.ticket.ok_or_else(stale)?).map_err(|_|stale())?;
    let publication=async{
        if *c.borrow()||attest(&native).is_err()||stable_image(ctx,&no,&c)?!=p.image{return Err(stale());}
        let lease=IndexLease::acquire(&ctx.cwd).map_err(|_|stale())?;
        let mut locks=BTreeSet::from([".git/index.lock".to_owned()]);if stable_image(ctx,&locks,&c)?!=p.image{return Err(stale());}
        let logs=RefLogSnapshot::read(&ctx.cwd).map_err(|_|stale())?;
        let guard=PreparedStage::pin(&ctx.cwd,&native.exe,"main",&p.q.target_oid,&lease).await.map_err(|_|stale())?;
        locks.extend([".git/HEAD.lock".into(),".git/refs/heads/main.lock".into()]);
        let changed=async{
            let mut expected=p.image.clone();if guard.verify().is_err()||attest(&native).is_err(){return Err(stale());}
            put_object(ctx,&mut expected,&p.material,&locks,&c)?;
            if *c.borrow()||guard.verify().is_err()||stable_image(ctx,&locks,&c)?!=expected||attest(&native).is_err(){return Err(stale());}
            let full=format!("refs/tags/{}",q.name);let zero="0".repeat(ctx.oid_len);
            let args=["-c","core.logAllRefUpdates=false","-c","core.hooksPath=/dev/null","update-ref","--no-deref",&full,&q.candidate_tag_oid,&zero].map(str::to_owned);
            let (code,out)=native.run_child(native.command(Some(&ctx.cwd),&args),None,c.clone(),Duration::from_secs(15),true,None,256).await?;
            if code!=Some(0)||!out.is_empty()||guard.verify().is_err()||logs.same(&ctx.cwd).is_err(){return Err(stale());}
            let actual=stable_image(ctx,&locks,&c)?;let path=format!(".git/{full}");
            let row=actual.get(&path).ok_or_else(stale)?;if row.dir||row.size!=q.candidate_tag_oid.len()as u64+1||row.digest!=key(format!("{}\n",q.candidate_tag_oid).as_bytes()){return Err(stale());}
            expected.insert(path,row.clone());if actual!=expected{return Err(stale());}sync_tag_ref(ctx,&expected,&q.name)?;if stable_image(ctx,&locks,&c)?!=expected{return Err(stale());}Ok(expected)
        }.await;
        let released=guard.abort_verified().await;if !released||logs.same(&ctx.cwd).is_err(){return Err(stale());}let expected=changed?;drop(lease);
        // Keep the watch sender alive while native independent readback
        // runs; a closed channel would be interpreted as cancellation.
        let (_never_tx,never)=watch::channel(false);
        if stable_image(ctx,&no,&never)?!=expected||attest(&native).is_err(){return Err(stale());}
        let files=super::super::super::maintenance::snapshot(ctx,&q.tree_id,&never,None)?;let check=Box::pin(native.maintenance_copy(ctx,&q.tree_id,&files,&never)).await?;
        Box::pin(proof(&native,check.path(),&q.target_oid,&q.candidate_tag_oid,&p.raw_tag,ctx.oid_len,&never)).await?;
        if stable_image(ctx,&no,&never)?!=expected{return Err(stale());}
        let mut evidence=p.plan.0.to_vec();evidence.extend(digest_image(&expected).0);evidence.extend(q.candidate_tag_oid.as_bytes());Ok::<_,Failure>(evidence)
    }.await;
    // The exclusive Store is not Sync. Hold it in this worker without
    // borrowing across async native observation; persist synchronously
    // before recording a terminal ledger outcome.
    let publication=publication.and_then(|evidence|{
        let (_never_tx,never)=watch::channel(false);let id=key(&evidence);let r=spec(Kind::Receipt,id,&evidence);
        store.publish(r,evidence.as_slice(),||false).map_err(|_|stale())?;
        if read(&store,r,&never)?!=evidence{return Err(stale());}Ok::<_,Failure>(id)
    });
    let task=ledger.record_outcome(running,publication.map(Outcome::Completed).unwrap_or(Outcome::Unknown)).map_err(|_|stale())?;
    let done=task.state==State::Completed;Ok(OrdinaryAnnotatedTagResult{query:Some(q),task_id:task.id,state:if done{"completed"}else{"unknown"}.into(),
        verified_tag_oid:if done{p.report.candidate_tag_oid.clone()}else{String::new()},verified_target_oid:if done{p.report.target_oid.clone()}else{String::new()},
        source_unchanged_except_tag_and_object:done,independently_readback_verified:done})
}
