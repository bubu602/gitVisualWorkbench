//! Strict first default note on current main. Exact native private notes
//! candidate, independently restored source GDA, three bounded immutable
//! object additions and absent-only native ref CAS. No existing note rewrite.
use super::*;
use crate::{first_commit_cli::{PreparedStage,RefLogSnapshot},pb::{OrdinaryNotePrepare,OrdinaryNoteConfirm,OrdinaryNotePlan,OrdinaryNoteResult}};
use std::{ffi::CString,io::{Seek,SeekFrom},os::fd::FromRawFd};
const OBJECT_MAX:u64=128*1024;
const NOTE_MAX:usize=4096;
fn scope(q:&OrdinaryNotePrepare)->OrdinaryBranchPrepare{OrdinaryBranchPrepare{tree_id:q.tree_id.clone(),target_oid:q.target_oid.clone(),backup_path:q.backup_path.clone(),manifest_digest:q.manifest_digest.clone(),archive_sha256:q.archive_sha256.clone(),vault_path:q.vault_path.clone(),explicit_backup_and_vault:q.explicit_backup_and_vault,create_only:true,..Default::default()}}
fn author(q:&OrdinaryNotePrepare)->bool{
    let name=&q.author_name;let email=&q.author_email;
    !name.is_empty()&&name.len()<=80&&name.trim()==name&&name.bytes().all(|b|b.is_ascii_alphanumeric()||b" ._-'".contains(&b))&&email.len()<=128&&
    email.split('@').count()==2&&!email.starts_with('@')&&!email.ends_with('@')&&email.bytes().all(|b|b.is_ascii_alphanumeric()||b"._+-@".contains(&b))
}
fn no_notes(ctx:&Context,image:&Image,m:&Manifest)->Result<()>{
    source_matches_op(ctx,image,m,None,None,false)?;
    if image.keys().any(|p|{
        let folded=p.to_ascii_lowercase();
        folded.starts_with(".git/refs/notes/")||folded.starts_with(".git/logs/refs/notes/")||folded==".git/logs/refs/notes"||
            (folded==".git/refs/notes"&&p!=".git/refs/notes")
    }){
        return Err(failure(ErrorCode::Unsupported,"默认注释引用已存在或有历史；不会自动覆盖或追加"));
    }Ok(())
}
fn oid(v:&str,n:usize)->bool{is_oid(v,n)&&!v.bytes().all(|b|b==b'0')}
#[derive(Clone)]
pub(super) struct Material{pub(super) oid:String,pub(super) compressed:Vec<u8>,pub(super) record:RecordSpec}
impl Material{
    pub(super) fn rel(&self)->String{format!(".git/objects/{}/{}",&self.oid[..2],&self.oid[2..])}
}
pub(in crate::git) struct NotePlan{
    pub(in crate::git) report:OrdinaryNotePlan,q:OrdinaryNotePrepare,generation:u64,image:Image,registration:Key,backup:RecordSpec,
    receipt:RecordSpec,record:Vec<u8>,plan:Key,materials:Vec<Material>,
}
async fn private_note_proof(g:&Git,dir:&Path,target:&str,tip:&str,tree:&str,blob:&str,bytes:&[u8],len:usize,c:&Cancel)->Result<()>{
    if ![target,tip,tree,blob].iter().all(|s|oid(s,len))||target==tip{return Err(denied());}
    for (id,kind) in [(target,"commit"),(tip,"commit"),(tree,"tree"),(blob,"blob")]{if g.query(dir,&["cat-file","-t",id],c).await?!=format!("{kind}\n").as_bytes(){return Err(stale());}}
    if line(&g.query(dir,&["rev-list","--parents","-n","1",tip],c).await?)?!=tip||
       line(&g.query(dir,&["rev-parse",&format!("{tip}^{{tree}}")],c).await?)?!=tree||
       g.query(dir,&["ls-tree","-r","-z",tip,"--"],c).await?!=format!("100644 blob {blob}\t{target}\0").as_bytes()||
       g.query(dir,&["cat-file","blob",blob],c).await?!=bytes{return Err(stale());}Ok(())
}
fn verify_stored(p:&NotePlan,store:&Store,c:&Cancel)->Result<()>{
    if read(store,p.receipt,c)?!=p.record||read(store,p.backup,c)?.len() as u64!=p.backup.len{return Err(stale());}
    for item in &p.materials{if read(store,item.record,c)?!=item.compressed{return Err(stale());}}Ok(())
}
pub(in crate::git) async fn prepare(g:&Git,ctx:&Context,q:OrdinaryNotePrepare,generation:u64,c:Cancel)->Result<NotePlan>{
    let text=std::str::from_utf8(&q.note).map_err(|_|invalid())?;
    if generation==0||q.tree_id!=ctx.repo.tree_id||q.target_oid!=ctx.repo.head_oid||!oid(&q.target_oid,ctx.oid_len)||
        !q.explicitly_first_default_note||!q.explicit_backup_and_vault||!author(&q)||text.trim().is_empty()||q.note.len()>NOTE_MAX||
        text.chars().any(|v|v.is_control()&&!matches!(v,'\n'|'\t')||matches!(v,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))||
        super::super::super::commit_note::sensitive_note(text)||!is_oid(&q.manifest_digest,64)||!is_oid(&q.archive_sha256,64){return Err(invalid());}
    preflight(ctx,&c)?;let no=BTreeSet::new();let image=stable_image(ctx,&no,&c)?;let s=scope(&q);let v=vault(&s,ctx,true)?;let bytes=selected_bytes(&s,&c)?;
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
    let mut archive=Archive::open(f,||*c.borrow()).map_err(|_|denied())?;no_notes(ctx,&image,archive.manifest())?;
    let (_pin,native)=private_git(g,ctx)?;Box::pin(verify_actual_objects(&native,ctx,&image,archive.manifest(),&c)).await?;
    if !Box::pin(native.restore_rehearsal(&restore.path().join("independent"),&mut archive,&c)).await?{return Err(denied());}drop(archive);
    let originals=super::super::super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?;
    let scratch=Box::pin(native.maintenance_copy(ctx,&q.tree_id,&originals,&c)).await?;let dir=scratch.path();
    // Fixed identity and exact UTF8 bytes. No editor, signing or source config.
    let args=["-c","core.hooksPath=/dev/null","-c","core.logAllRefUpdates=false","-c","commit.gpgsign=false","notes","--ref=commits","add","--no-stripspace","-F","-",&q.target_oid].map(str::to_owned);
    let mut cmd=native.command(Some(dir),&args);cmd.env("GIT_AUTHOR_NAME",&q.author_name).env("GIT_AUTHOR_EMAIL",&q.author_email).env("GIT_COMMITTER_NAME",&q.author_name).env("GIT_COMMITTER_EMAIL",&q.author_email)
        .env("GIT_EDITOR","false").env("GIT_EXEC_PATH",dir.join("no-programs"));
    let (status,raw,_)=native.run_child_diagnostic(cmd,Some(q.note.clone()),c.clone(),Duration::from_secs(15),true,Some(dir),1024,true).await?;
    if status!=Some(0)||!raw.is_empty(){return Err(denied());}
    let tip=line(&native.query(dir,&["rev-parse","--verify","refs/notes/commits"],&c).await?)?;
    let tree=line(&native.query(dir,&["rev-parse",&format!("{tip}^{{tree}}")],&c).await?)?;
    let blob=line(&native.query(dir,&["notes","--ref=commits","list",&q.target_oid],&c).await?)?;
    Box::pin(private_note_proof(&native,dir,&q.target_oid,&tip,&tree,&blob,&q.note,ctx.oid_len,&c)).await?;
    let identities=native.query(dir,&["show","-s","--no-notes","--no-show-signature","--format=%an%x00%ae%x00%cn%x00%ce",&tip],&c).await?;
    if identities!=format!("{}\0{}\0{}\0{}\n",q.author_name,q.author_email,q.author_name,q.author_email).as_bytes(){return Err(stale());}
    if native.query(dir,&["notes","--ref=commits","show",&q.target_oid],&c).await?!=q.note{return Err(stale());}
    let mut material_bytes=Vec::new();
    for (object,kind) in [(&blob,"blob"),(&tree,"tree"),(&tip,"commit")]{
        let name=format!("{}/{}",&object[..2],&object[2..]);if originals.contains_key(&name){return Err(denied());}
        let existing=super::super::super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?;if existing!=originals{return Err(stale());}
        // Rehash entire native raw object, not just the note display.
        let raw=native.query(dir,&["cat-file",kind,object],&c).await?;let args=["hash-object","-t",kind,"--stdin"].map(str::to_owned);
        let (status,out)=native.run_input(Some(dir),&args,Some(raw),c.clone()).await?;
        if status!=Some(0)||line(&out)?!=*object{return Err(stale());}
        let path=dir.join("objects").join(name);let md=fs::symlink_metadata(&path).map_err(|_|denied())?;
        if !md.is_file()||md.len()==0||md.len()>OBJECT_MAX{return Err(denied());}
        let compressed=fs::read(&path).map_err(|_|failed())?;if compressed.len()as u64!=md.len(){return Err(stale());}
        material_bytes.push((object.clone(),compressed));
    }
    // Independently import just the three exact loose objects into a new
    // complete source copy. No source alternate or native pack import.
    let verify=Box::pin(native.maintenance_copy(ctx,&q.tree_id,&originals,&c)).await?;
    for (object,compressed) in &material_bytes{
        let path=verify.path().join("objects").join(&object[..2]).join(&object[2..]);fs::create_dir_all(path.parent().ok_or_else(failed)?).map_err(|_|failed())?;
        fs::OpenOptions::new().write(true).create_new(true).open(path).and_then(|mut f|f.write_all(compressed)).map_err(|_|failed())?;
    }
    Box::pin(private_note_proof(&native,verify.path(),&q.target_oid,&tip,&tree,&blob,&q.note,ctx.oid_len,&c)).await?;
    attest(&native)?;preflight(ctx,&c)?;if stable_image(ctx,&no,&c)?!=image||selected_bytes(&s,&c)?!=bytes{return Err(stale());}
    let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|failed())?;
    let mut record=b"ordinary-first-default-note-v1\0".to_vec();record.extend(key(&q.encode_to_vec()).0);record.extend(challenge);record.extend(digest_image(&image).0);record.extend(key(&bytes).0);
    for (object,compressed) in &material_bytes{record.extend(object.as_bytes());record.extend(key(compressed).0);}
    let plan=key(&record);let backup=spec(Kind::Backup,plan,&bytes);let receipt=spec(Kind::Receipt,plan,&record);let store=Store::create(&v,&[&ctx.cwd]).map_err(|_|denied())?;
    store.publish(backup,bytes.as_slice(),||*c.borrow()).map_err(|_|failed())?;
    let mut materials=vec![];for (object,compressed) in material_bytes{let mut id=plan.0.to_vec();id.extend(object.as_bytes());let record=spec(Kind::Backup,key(&id),&compressed);
        store.publish(record,compressed.as_slice(),||*c.borrow()).map_err(|_|failed())?;materials.push(Material{oid:object,compressed,record});}
    store.publish(receipt,record.as_slice(),||*c.borrow()).map_err(|_|failed())?;let _ledger=Ledger::create_private(&v.join("tasks.sqlite")).map_err(|_|failed())?;
    let report=OrdinaryNotePlan{tree_id:q.tree_id.clone(),target_oid:q.target_oid.clone(),candidate_notes_oid:tip,candidate_tree_oid:tree,note_blob_oid:blob,note_sha256:key(&q.note).0.to_vec(),plan_id:plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),independently_restored:true,source_unchanged:true};
    let p=NotePlan{report,q,generation,image,registration:store.registration(),backup,receipt,record,plan,materials};verify_stored(&p,&store,&c)?;Ok(p)
}
// A same-mounted unnamed file, immutable, synced, then linked new-only.
// No source native unpack, temp pathname, overwrite or automatic cleanup.
pub(super) fn sync_dir(d:&Dir)->Result<()>{
    let mut o=OpenOptions::new();o.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_DIRECTORY);
    let f=d.open_with(".",&o).map_err(|_|stale())?.into_std();if mount(&f)?!=dir_mount(d)?{return Err(stale());}f.sync_all().map_err(|_|stale())
}
fn anchored_objects(ctx:&Context,expected:&Image)->Result<(Dir,u64,u64)>{
    let root=open_dir(&ctx.cwd)?;let rm=root.dir_metadata().map_err(|_|stale())?;let dev=rm.dev();let mnt=dir_mount(&root)?;
    let git=root.open_dir_nofollow(".git").map_err(|_|stale())?;let objects=git.open_dir_nofollow("objects").map_err(|_|stale())?;
    for (path,d) in [("",&root),(".git",&git),(".git/objects",&objects)]{
        let md=d.dir_metadata().map_err(|_|stale())?;if !owned(&md,dev)||dir_mount(d)?!=mnt||expected.get(path).map(|r|r.id)!=Some((md.dev(),md.ino())){return Err(stale());}
    }Ok((objects,dev,mnt))
}
fn fanout(objects:&Dir,prefix:&str,expected:&Image,dev:u64,mnt:u64)->Result<Option<Dir>>{
    let path=format!(".git/objects/{prefix}");
    match objects.symlink_metadata(prefix){
        Err(e) if e.kind()==std::io::ErrorKind::NotFound&&!expected.contains_key(&path)=>Ok(None),
        Ok(md) if owned(&md,dev)&&md.is_dir()&&expected.get(&path).map(|r|r.id)==Some((md.dev(),md.ino()))=>{
            let d=objects.open_dir_nofollow(prefix).map_err(|_|stale())?;let m=d.dir_metadata().map_err(|_|stale())?;
            if stamp(&m)!=stamp(&md)||dir_mount(&d)?!=mnt{return Err(stale());}Ok(Some(d))},
        _=>Err(stale())
    }
}
fn absent_at(dir:&Dir,leaf:&str)->Result<()>{match dir.symlink_metadata(leaf){Err(e)if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),_=>Err(stale())}}
pub(super) fn put_object(ctx:&Context,expected:&mut Image,item:&Material,locks:&BTreeSet<String>,c:&Cancel)->Result<()>{
    if *c.borrow()||stable_image(ctx,locks,c)?!=*expected{return Err(stale());}
    let (objects,dev,mnt)=anchored_objects(ctx,expected)?;let (prefix,leaf)=item.oid.split_at(2);let existing=fanout(&objects,prefix,expected,dev,mnt)?;
    if let Some(d)=&existing{absent_at(d,leaf)?;}
    let temp=existing.as_ref().unwrap_or(&objects);
    let fd=unsafe{libc::openat(temp.as_raw_fd(),b".\0".as_ptr().cast(),libc::O_TMPFILE|libc::O_RDWR|libc::O_CLOEXEC,0o600)};
    if fd<0{return Err(denied());}let mut file=unsafe{fs::File::from_raw_fd(fd)};let m=file.metadata().map_err(|_|stale())?;
    if !m.is_file()||m.uid()!=unsafe{libc::geteuid()}||m.nlink()!=0||m.dev()!=dev||mount(&file)?!=mnt{return Err(stale());}
    file.write_all(&item.compressed).and_then(|_|file.set_permissions(fs::Permissions::from_mode(0o444))).and_then(|_|file.sync_all()).map_err(|_|stale())?;
    file.seek(SeekFrom::Start(0)).map_err(|_|stale())?;let mut raw=vec![];(&mut file).take(OBJECT_MAX+1).read_to_end(&mut raw).map_err(|_|stale())?;
    if raw!=item.compressed||key(&raw)!=item.record.digest||*c.borrow(){return Err(stale());}
    let (objects,dev,mnt)=anchored_objects(ctx,expected)?;let current=fanout(&objects,prefix,expected,dev,mnt)?;
    let created=current.is_none();let d=if let Some(d)=current{d}else{
        let name=CString::new(prefix).map_err(|_|stale())?;if unsafe{libc::mkdirat(objects.as_raw_fd(),name.as_ptr(),0o755)}!=0{return Err(stale());}
        sync_dir(&objects)?;let d=objects.open_dir_nofollow(prefix).map_err(|_|stale())?;let md=d.dir_metadata().map_err(|_|stale())?;
        if !owned(&md,dev)||dir_mount(&d)?!=mnt||d.entries().map_err(|_|stale())?.next().is_some(){return Err(stale());}
        let path=format!(".git/objects/{prefix}");expected.insert(path,Row{dir:true,mode:md.mode()&0o777,id:(md.dev(),md.ino()),size:0,digest:Key([0;32]),stamp:[0;10]});d
    };
    let (again,dev,mnt)=anchored_objects(ctx,expected)?;let bound=fanout(&again,prefix,expected,dev,mnt)?.ok_or_else(stale)?;
    let id=bound.dir_metadata().map_err(|_|stale())?;let dm=d.dir_metadata().map_err(|_|stale())?;if (id.dev(),id.ino())!=(dm.dev(),dm.ino())||*c.borrow(){return Err(stale());}
    absent_at(&bound,leaf)?;let target=CString::new(leaf).map_err(|_|stale())?;
    let mut rc=unsafe{libc::linkat(file.as_raw_fd(),b"\0".as_ptr().cast(),bound.as_raw_fd(),target.as_ptr(),libc::AT_EMPTY_PATH)};
    if rc!=0&&matches!(std::io::Error::last_os_error().raw_os_error(),Some(libc::EPERM)|Some(libc::ENOENT)){
        absent_at(&bound,leaf)?;let path=format!("/proc/self/fd/{}",file.as_raw_fd());let md=fs::metadata(&path).map_err(|_|stale())?;
        if (md.dev(),md.ino(),md.nlink(),md.mode()&0o777)!=(m.dev(),m.ino(),0,0o444){return Err(stale());}
        let path=CString::new(path).map_err(|_|stale())?;rc=unsafe{libc::linkat(libc::AT_FDCWD,path.as_ptr(),bound.as_raw_fd(),target.as_ptr(),libc::AT_SYMLINK_FOLLOW)};
    }
    if rc!=0{return Err(stale());}sync_dir(&bound)?;let actual=stable_image(ctx,locks,c)?;let row=actual.get(&item.rel()).ok_or_else(stale)?;
    if row.dir||row.id!=(m.dev(),m.ino())||row.mode!=0o444||row.size!=item.compressed.len()as u64||row.digest!=item.record.digest{return Err(stale());}
    if created&&bound.entries().map_err(|_|stale())?.count()!=1{return Err(stale());}
    expected.insert(item.rel(),row.clone());if actual!=*expected{return Err(stale());}Ok(())
}
fn sync_note_ref(ctx:&Context,expected:&Image)->Result<()>{
    let root=open_dir(&ctx.cwd)?;let mnt=dir_mount(&root)?;let git=root.open_dir_nofollow(".git").map_err(|_|stale())?;
    let refs=git.open_dir_nofollow("refs").map_err(|_|stale())?;let notes=refs.open_dir_nofollow("notes").map_err(|_|stale())?;
    for (path,d) in [("",&root),(".git",&git),(".git/refs",&refs),(".git/refs/notes",&notes)]{
        let md=d.dir_metadata().map_err(|_|stale())?;if dir_mount(d)?!=mnt||expected.get(path).map(|r|r.id)!=Some((md.dev(),md.ino())){return Err(stale());}
    }
    let mut opts=OpenOptions::new();opts.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
    let file=notes.open_with("commits",&opts).map_err(|_|stale())?.into_std();let md=file.metadata().map_err(|_|stale())?;
    if !md.is_file()||mount(&file)?!=mnt||expected.get(".git/refs/notes/commits").map(|r|r.id)!=Some((md.dev(),md.ino())){return Err(stale());}
    file.sync_all().map_err(|_|stale())?;sync_dir(&notes)?;sync_dir(&refs)?;Ok(())
}
pub(in crate::git) async fn confirm(g:&Git,ctx:&Context,p:&NotePlan,q:OrdinaryNoteConfirm,generation:u64,c:Cancel)->Result<OrdinaryNoteResult>{
    if !q.explicitly_confirmed||q.tree_id!=p.report.tree_id||q.target_oid!=p.report.target_oid||q.candidate_notes_oid!=p.report.candidate_notes_oid||
        q.plan_id!=p.report.plan_id||q.receipt_digest!=p.report.receipt_digest||q.challenge!=p.report.challenge||p.generation.checked_add(1)!=Some(generation){return Err(invalid());}
    let no=BTreeSet::new();preflight(ctx,&c)?;if stable_image(ctx,&no,&c)?!=p.image{return Err(stale());}
    let s=scope(&p.q);let v=vault(&s,ctx,false)?;let store=Store::open(&v,&[&ctx.cwd],p.registration).map_err(|_|stale())?;verify_stored(p,&store,&c)?;
    if key(&selected_bytes(&s,&c)?)!=p.backup.digest{return Err(stale());}let (_pin,native)=private_git(g,ctx)?;
    let mut ledger=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|stale())?;let repository=key(ctx.repo.tree_id.as_bytes());
    let submitted=ledger.submit(&Confirmation{plan:p.plan,dedup:p.plan,fingerprint:digest_image(&p.image),repository,intent:Intent::Commit,resources:vec![repository]}).map_err(|_|stale())?;
    let running=ledger.claim(submitted.ticket.ok_or_else(stale)?).map_err(|_|stale())?;
    let publication=async{
        if *c.borrow()||attest(&native).is_err()||stable_image(ctx,&no,&c)?!=p.image{return Err(stale());}
        let lease=IndexLease::acquire(&ctx.cwd).map_err(|_|stale())?;
        let mut locks=BTreeSet::from([".git/index.lock".to_owned()]);if stable_image(ctx,&locks,&c)?!=p.image{return Err(stale());}
        let log=RefLogSnapshot::read(&ctx.cwd).map_err(|_|stale())?;
        let guard=PreparedStage::pin(&ctx.cwd,&native.exe,"main",&p.q.target_oid,&lease).await.map_err(|_|stale())?;
        locks.extend([".git/HEAD.lock".into(),".git/refs/heads/main.lock".into()]);
        let changed=async{
            let mut expected=p.image.clone();
            for material in &p.materials{if guard.verify().is_err()||attest(&native).is_err(){return Err(stale());}put_object(ctx,&mut expected,material,&locks,&c)?;}
            if *c.borrow()||guard.verify().is_err()||stable_image(ctx,&locks,&c)?!=expected||attest(&native).is_err(){return Err(stale());}
            // Native CAS, fixed exact receipt-bound ref only. Concurrent
            // note winner rejects; already linked objects are never removed.
            let zero="0".repeat(ctx.oid_len);let args=["-c","core.logAllRefUpdates=false","-c","core.hooksPath=/dev/null","update-ref","--no-deref","refs/notes/commits",&q.candidate_notes_oid,&zero].map(str::to_owned);
            let (code,out)=native.run_child(native.command(Some(&ctx.cwd),&args),None,c.clone(),Duration::from_secs(15),true,None,256).await?;
            if code!=Some(0)||!out.is_empty()||guard.verify().is_err()||log.same(&ctx.cwd).is_err(){return Err(stale());}
            let actual=stable_image(ctx,&locks,&c)?;let path=".git/refs/notes/commits";
            let row=actual.get(path).ok_or_else(stale)?;if row.dir||row.size!=q.candidate_notes_oid.len() as u64+1||row.digest!=key(format!("{}\n",q.candidate_notes_oid).as_bytes()){return Err(stale());}
            if !expected.contains_key(".git/refs/notes"){let dir=actual.get(".git/refs/notes").filter(|r|r.dir).ok_or_else(stale)?;expected.insert(".git/refs/notes".into(),dir.clone());}
            expected.insert(path.into(),row.clone());if actual!=expected{return Err(stale());}sync_note_ref(ctx,&expected)?;if stable_image(ctx,&locks,&c)?!=expected{return Err(stale());}Ok(expected)
        }.await;
        let released=guard.abort_verified().await;if !released||log.same(&ctx.cwd).is_err(){return Err(stale());}let expected=changed?;drop(lease);
        // Native child cancellation treats a closed watch channel as a
        // stop request. Retain the sender throughout independent readback;
        // the already attempted transaction cannot reuse request cancellation.
        let (_never_tx,never)=watch::channel(false);
        if stable_image(ctx,&no,&never)?!=expected||attest(&native).is_err(){return Err(stale());}
        let files=super::super::super::maintenance::snapshot(ctx,&q.tree_id,&never,None)?;let check=Box::pin(native.maintenance_copy(ctx,&q.tree_id,&files,&never)).await?;
        Box::pin(private_note_proof(&native,check.path(),&q.target_oid,&q.candidate_notes_oid,&p.report.candidate_tree_oid,&p.report.note_blob_oid,&p.q.note,ctx.oid_len,&never)).await?;
        if stable_image(ctx,&no,&never)?!=expected{return Err(stale());}
        let mut evidence=p.plan.0.to_vec();evidence.extend(digest_image(&expected).0);evidence.extend(q.candidate_notes_oid.as_bytes());
        Ok::<_,Failure>(evidence)
    }.await;
    // Store's exclusive, non-Sync capability stays owned by this worker.
    // Never borrow it into the async native observation; preserve the held
    // lease until synchronous receipt persistence and terminal ledger state.
    let publication=publication.and_then(|evidence|{
        let never=watch::channel(false).1;let id=key(&evidence);let r=spec(Kind::Receipt,id,&evidence);
        store.publish(r,evidence.as_slice(),||false).map_err(|_|stale())?;if read(&store,r,&never)?!=evidence{return Err(stale());}Ok(id)
    });
    let task=ledger.record_outcome(running,publication.map(Outcome::Completed).unwrap_or(Outcome::Unknown)).map_err(|_|stale())?;
    let done=task.state==State::Completed;Ok(OrdinaryNoteResult{query:Some(q),task_id:task.id,state:if done{"completed"}else{"unknown"}.into(),
        verified_notes_oid:if done{p.report.candidate_notes_oid.clone()}else{String::new()},verified_blob_oid:if done{p.report.note_blob_oid.clone()}else{String::new()},
        source_unchanged_except_notes_and_objects:done,independently_readback_verified:done})
}
