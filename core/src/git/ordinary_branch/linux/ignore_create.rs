//! Strict actual unborn shared-ignore creation. A literal root filename,
//! no replacement, no staging, no remote, and no writes to Git metadata.
//! Complete bounded preimage is durably saved and independently reconstructed
//! in private storage. Only O_TMPFILE + no-replace link publishes the rule.
use super::*;
use crate::pb::{OrdinaryIgnoreCreatePrepare,OrdinaryIgnoreCreatePlan,OrdinaryIgnoreCreateConfirm,OrdinaryIgnoreCreateResult};
use std::os::fd::FromRawFd;

fn refuse()->Failure{failure(ErrorCode::Unsupported,"仅支持未出生 main、存在原始索引、缺失共享 .gitignore 和选中的单个根文件；不会替换或自动暂存")}
fn valid_path(s:&str)->bool{!s.is_empty()&&s.len()<=80&&!s.starts_with('.')&&!s.starts_with('-')&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))&&!s.to_ascii_lowercase().ends_with(".lock")}
fn validate(ctx:&Context,q:&OrdinaryIgnoreCreatePrepare,hook:Option<&crate::enrollment_preflight::AuditedHookPresence>,c:&Cancel)->Result<Image>{
    if q.tree_id!=ctx.repo.tree_id||!q.missing_shared_only||!q.explicitly_approve_vault||!valid_path(&q.literal_path){return Err(invalid());}
    if !ctx.repo.head_oid.is_empty()||ctx.head_ref_raw!="refs/heads/main"||ctx.repo.branches_truncated||!ctx.repo.branches.is_empty(){return Err(refuse());}
    if let Some(h)=hook{let id=ctx.opened_identity.ok_or_else(stale)?;h.same(&ctx.repo,id,c)?;let p=crate::enrollment_preflight::preflight_audited_commit_msg(ctx.repo.clone(),id,c)?;if !p.structural_candidate||!p.index_present{return Err(refuse());}}else{preflight(ctx,c)?;}
    let i=stable_image(ctx,&BTreeSet::new(),c)?;
    if i.keys().any(|p|p.eq_ignore_ascii_case(".gitignore")||p.starts_with(".git/logs/")||p.starts_with(".git/worktrees/")||p.starts_with(".git/refs/")&&!i[p].dir)
      ||i.get(&q.literal_path).is_none_or(|r|r.dir)||i.get(".git/index").is_none_or(|r|r.dir){return Err(refuse());}
    if i.keys().any(|p|[".git/BISECT_",".git/MERGE_",".git/REBASE_HEAD",".git/AUTO_MERGE",".git/CHERRY_PICK_HEAD",".git/REVERT_HEAD",".git/ORIG_HEAD",".git/FETCH_HEAD",".git/SQUASH_MSG",".git/rr-cache",".git/sequencer",".git/rebase-"].iter().any(|m|p.starts_with(*m))){return Err(refuse());}
    if let Some(h)=hook{h.same(&ctx.repo,ctx.opened_identity.ok_or_else(stale)?,c)?;}Ok(i)
}
fn selected_vault(ctx:&Context,path:&str,new:bool)->Result<PathBuf>{
    let v=canonical(Path::new(path))?;
    if v.starts_with(&ctx.cwd)||ctx.cwd.starts_with(&v){return Err(refuse());}
    let root=open_dir(&ctx.cwd)?;let d=open_dir(&v)?;let a=root.dir_metadata().map_err(|_|refuse())?;let m=d.dir_metadata().map_err(|_|refuse())?;
    if m.uid()!=unsafe{libc::geteuid()}||m.mode()&0o777!=0o700||(a.dev(),a.ino())==(m.dev(),m.ino())||a.dev()==m.dev()&&dir_mount(&root)?!=dir_mount(&d)?||new&&d.entries().map_err(|_|refuse())?.next().is_some(){return Err(refuse());}Ok(v)
}
fn source_file(ctx:&Context,p:&str,row:&Row,c:&Cancel)->Result<Vec<u8>>{
    if *c.borrow(){return Err(canceled());}let mut d=open_dir(&ctx.cwd)?;let parts=p.split('/').collect::<Vec<_>>();
    for part in &parts[..parts.len()-1]{d=d.open_dir_nofollow(part).map_err(|_|stale())?;}
    let leaf=parts.last().ok_or_else(stale)?;let mut opt=OpenOptions::new();opt.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);
    let mut f=d.open_with(leaf,&opt).map_err(|_|stale())?;let m=f.metadata().map_err(|_|stale())?;
    if stamp(&m)!=row.stamp||!m.is_file(){return Err(stale());}let mut bytes=Vec::new();(&mut f).take(row.size+1).read_to_end(&mut bytes).map_err(|_|stale())?;
    if bytes.len() as u64!=row.size||key(&bytes)!=row.digest||stamp(&f.metadata().map_err(|_|stale())?)!=row.stamp||stamp(&d.symlink_metadata(leaf).map_err(|_|stale())?)!=row.stamp{return Err(stale());}Ok(bytes)
}
fn archive(ctx:&Context,i:&Image,c:&Cancel)->Result<Vec<u8>>{
    // Canonical ordered catalog includes directory presence, file modes and
    // exact contents, including physical index and object files. No .gitignore
    // entry is serialized; restore independently proves exact absence.
    let mut out=b"GDIGNOREABSENCE\x01".to_vec();out.extend(digest_image(i).0);
    for(p,r)in i{out.extend((p.len() as u32).to_be_bytes());out.extend(p.as_bytes());out.push(r.dir as u8);out.extend(r.mode.to_be_bytes());out.extend(r.size.to_be_bytes());if !r.dir{out.extend(source_file(ctx,p,r,c)?);}}
    if stable_image(ctx,&BTreeSet::new(),c)?!=*i{return Err(stale());}Ok(out)
}
fn take<'a>(data:&mut &'a[u8],n:usize)->Result<&'a[u8]>{if n>data.len(){return Err(stale());}let(v,rest)=data.split_at(n);*data=rest;Ok(v)}
fn restore(data:&[u8],i:&Image,root:&Path,c:&Cancel)->Result<()>{
    let mut input=data;if take(&mut input,16)?!=b"GDIGNOREABSENCE\x01"||take(&mut input,32)?!=digest_image(i).0{return Err(stale());}
    fs::create_dir(root).map_err(|_|failed())?;
    for(p,r)in i{
        if *c.borrow(){return Err(canceled());}let n=u32::from_be_bytes(take(&mut input,4)?.try_into().map_err(|_|stale())?) as usize;
        if take(&mut input,n)?!=p.as_bytes()||take(&mut input,1)?!=[r.dir as u8]||take(&mut input,4)?!=r.mode.to_be_bytes()||take(&mut input,8)?!=r.size.to_be_bytes(){return Err(stale());}
        let path=root.join(p);if r.dir{if !p.is_empty(){fs::create_dir(&path).map_err(|_|failed())?;}}else{let bytes=take(&mut input,r.size as usize)?;if key(bytes)!=r.digest{return Err(stale());}let mut f=fs::OpenOptions::new().write(true).create_new(true).mode(r.mode).open(&path).map_err(|_|failed())?;f.write_all(bytes).and_then(|_|f.set_permissions(fs::Permissions::from_mode(r.mode))).and_then(|_|f.sync_all()).map_err(|_|failed())?;}
    }
    if !input.is_empty(){return Err(stale());}
    let d=open_dir(root)?;let m=d.dir_metadata().map_err(|_|stale())?;let mut found=Image::new();let mut limit=LIMIT;walk(&d,"",0,m.dev(),dir_mount(&d)?,&mut found,&mut limit,&BTreeSet::new(),c)?;
    if found.len()!=i.len()||i.iter().any(|(p,r)|found.get(p).is_none_or(|f|f.dir!=r.dir||!r.dir&&(f.digest!=r.digest||f.mode!=r.mode||f.size!=r.size)))||root.join(".gitignore").exists(){return Err(stale());}Ok(())
}
async fn observed(g:&Git,root:&Path,path:&str,rule:bool,c:&Cancel)->Result<bool>{
    attest(g)?;if line(&g.query(root,&["-c","core.hooksPath=/dev/null","symbolic-ref","HEAD"],c).await?)?!="refs/heads/main"||!g.query(root,&["-c","core.hooksPath=/dev/null","for-each-ref","--format=%(refname)"],c).await?.is_empty(){return Err(stale());}
    let index=g.query(root,&["-c","core.hooksPath=/dev/null","ls-files","--stage","-z"],c).await?;
    let mut tracked=false;for row in index.split(|b|*b==0).filter(|v|!v.is_empty()){let tab=row.iter().position(|b|*b==b'\t').ok_or_else(stale)?;let k=&row[tab+1..];if k.eq_ignore_ascii_case(b".gitignore"){return Err(refuse());}let fields=std::str::from_utf8(&row[..tab]).map_err(|_|stale())?.split_ascii_whitespace().collect::<Vec<_>>();if fields.len()!=3||fields[2]!="0"||!matches!(fields[0],"100644"|"100755"){return Err(refuse());}if k==path.as_bytes(){tracked=true;}}
    for ignore_index in [true,false]{let mut args=vec!["-c","core.hooksPath=/dev/null","-c","core.excludesFile=/dev/null","check-ignore","-q"];if ignore_index{args.push("--no-index");}args.extend(["--",path]);let (status,raw)=g.run_status(Some(root),&args.into_iter().map(str::to_owned).collect::<Vec<_>>(),c.clone()).await?;let expected=if rule&&(ignore_index||!tracked){0}else{1};if status!=Some(expected)||!raw.is_empty(){return Err(refuse());}}
    if rule{let args=["-c","core.hooksPath=/dev/null","-c","core.excludesFile=/dev/null","check-ignore","--no-index","-v","-z","--stdin"].map(str::to_owned);let mut input=path.as_bytes().to_vec();input.push(0);let (status,raw)=g.run_input(Some(root),&args,Some(input),c.clone()).await?;let mut exact=b".gitignore\x001\0".to_vec();exact.extend(format!("/{path}").as_bytes());exact.push(0);exact.extend(path.as_bytes());exact.push(0);if status!=Some(0)||raw!=exact{return Err(refuse());}}
    Ok(tracked)
}
async fn private_proof(g:&Git,ctx:&Context,i:&Image,data:&[u8],path:&str,c:&Cancel)->Result<bool>{
    let t=private_temp(ctx)?;let root=t.path().join("independent");restore(data,i,&root,c)?;
    // Native Git validates and reads actual restored raw index and objects.
    g.query(&root,&["-c","core.hooksPath=/dev/null","fsck","--full","--strict","--no-reflogs"],c).await?;
    let tracked=observed(g,&root,path,false,c).await?;
    let mut f=fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(root.join(".gitignore")).map_err(|_|failed())?;f.write_all(format!("/{path}\n").as_bytes()).and_then(|_|f.sync_all()).map_err(|_|failed())?;drop(f);
    if observed(g,&root,path,true,c).await?!=tracked||fs::read(root.join(".git/index")).map_err(|_|stale()).map(|v|key(&v))?!=i[".git/index"].digest{return Err(stale());}Ok(tracked)
}

pub(in crate::git) struct IgnoreCreatePlan{pub(in crate::git) report:OrdinaryIgnoreCreatePlan,query:OrdinaryIgnoreCreatePrepare,generation:u64,image:Image,registration:Key,backup:RecordSpec,receipt:RecordSpec,record:Vec<u8>,plan:Key,hook:Option<crate::enrollment_preflight::AuditedHookPresence>}
fn stored(p:&IgnoreCreatePlan,store:&Store,c:&Cancel)->Result<Vec<u8>>{if read(store,p.receipt,c)?!=p.record{return Err(stale());}read(store,p.backup,c)}
pub(in crate::git) async fn prepare(g:&Git,ctx:&Context,q:OrdinaryIgnoreCreatePrepare,generation:u64,audited:bool,c:Cancel)->Result<IgnoreCreatePlan>{
    if generation==0{return Err(invalid());}let hook=if audited{Some(crate::enrollment_preflight::AuditedHookPresence::capture(&ctx.repo,ctx.opened_identity.ok_or_else(stale)?,&c)?)}else{None};let before=validate(ctx,&q,hook.as_ref(),&c)?;let vault=selected_vault(ctx,&q.vault_path,true)?;let (_private,native)=private_git(g,ctx)?;
    let bytes=archive(ctx,&before,&c)?;let tracked=Box::pin(private_proof(&native,ctx,&before,&bytes,&q.literal_path,&c)).await?;let store=Store::create(&vault,&[&ctx.cwd]).map_err(|_|refuse())?;
    let mut challenge=[0u8;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|failed())?;
    let mut record=if let Some(h)=&hook{let mut b=b"ordinary-audited-hook-ignore-create-v1\0".to_vec();b.extend(h.binding());b}else{b"ordinary-ignore-create-v1\0".to_vec()};record.extend(q.encode_to_vec());record.extend(challenge);record.extend(digest_image(&before).0);record.extend(key(&bytes).0);
    let plan=key(&record);let backup=spec(Kind::Backup,plan,&bytes);store.publish(backup,bytes.as_slice(),||*c.borrow()).map_err(|_|failed())?;
    let saved=read(&store,backup,&c)?;if saved!=bytes||Box::pin(private_proof(&native,ctx,&before,&saved,&q.literal_path,&c)).await?!=tracked||validate(ctx,&q,hook.as_ref(),&c)?!=before{return Err(stale());}
    let receipt=spec(Kind::Receipt,plan,&record);store.publish(receipt,record.as_slice(),||*c.borrow()).map_err(|_|failed())?;
    let report=OrdinaryIgnoreCreatePlan{query:Some(q.clone()),plan_id:plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),backup_digest:backup.digest.0.to_vec(),exact_rule:format!("/{}\n",q.literal_path),selected_tracked:tracked,independent_absence_restore:true,private_match_verified:true,index_unchanged:true};
    let p=IgnoreCreatePlan{report,query:q,generation,image:before,registration:store.registration(),backup,receipt,record,plan,hook};stored(&p,&store,&c)?;Ok(p)
}
fn anonymous(parent:&Dir,rule:&str)->Result<fs::File>{
    let fd=unsafe{libc::openat(parent.as_raw_fd(),b".\0".as_ptr().cast(),libc::O_TMPFILE|libc::O_RDWR|libc::O_CLOEXEC,0o600)};if fd<0{return Err(refuse());}let mut f=unsafe{fs::File::from_raw_fd(fd)};let m=f.metadata().map_err(|_|stale())?;
    if m.nlink()!=0||m.uid()!=unsafe{libc::geteuid()}||mount(&f)?!=dir_mount(parent)?{return Err(refuse());}
    f.write_all(rule.as_bytes()).and_then(|_|f.set_permissions(fs::Permissions::from_mode(0o600))).and_then(|_|f.sync_all()).map_err(|_|failed())?;Ok(f)
}
fn link(f:&fs::File,parent:&Dir)->Result<bool>{
    let leaf=b".gitignore\0";let rc=unsafe{libc::linkat(f.as_raw_fd(),b"\0".as_ptr().cast(),parent.as_raw_fd(),leaf.as_ptr().cast(),libc::AT_EMPTY_PATH)};
    if rc==0{return Ok(true);}let e=std::io::Error::last_os_error();if !matches!(e.raw_os_error(),Some(libc::ENOENT)|Some(libc::EPERM)){return Ok(false);}
    let fd_path=format!("/proc/self/fd/{}",f.as_raw_fd());let actual=fs::metadata(&fd_path).map_err(|_|stale())?;let expected=f.metadata().map_err(|_|stale())?;
    if (actual.dev(),actual.ino(),actual.mode(),actual.nlink())!=(expected.dev(),expected.ino(),expected.mode(),0){return Err(stale());}
    let path=std::ffi::CString::new(fd_path).map_err(|_|refuse())?;Ok(unsafe{libc::linkat(libc::AT_FDCWD,path.as_ptr(),parent.as_raw_fd(),leaf.as_ptr().cast(),libc::AT_SYMLINK_FOLLOW)}==0)
}
fn sync_parent(parent:&Dir)->Result<()> {let mut o=OpenOptions::new();o.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_DIRECTORY);parent.open_with(".",&o).map_err(|_|stale())?.sync_all().map_err(|_|stale())}
pub(in crate::git) async fn confirm(g:&Git,ctx:&Context,p:&IgnoreCreatePlan,q:OrdinaryIgnoreCreateConfirm,generation:u64,audited:bool,c:Cancel)->Result<OrdinaryIgnoreCreateResult>{
    if p.hook.is_some()!=audited||!q.explicitly_confirmed||!q.missing_shared_only||q.tree_id!=p.query.tree_id||q.plan_id!=p.plan.0||q.receipt_digest!=p.report.receipt_digest||q.challenge!=p.report.challenge||p.generation.checked_add(1)!=Some(generation){return Err(invalid());}
    if validate(ctx,&p.query,p.hook.as_ref(),&c)?!=p.image{return Err(stale());}let vault=selected_vault(ctx,&p.query.vault_path,false)?;let store=Store::open(&vault,&[&ctx.cwd],p.registration).map_err(|_|stale())?;let saved=stored(p,&store,&c)?;let (_private,native)=private_git(g,ctx)?;
    if Box::pin(private_proof(&native,ctx,&p.image,&saved,&p.query.literal_path,&c)).await?!=p.report.selected_tracked{return Err(stale());}
    // Immutable attempt record, created before any source I/O; the plan is
    // also consumed by dispatch. This vault never reissues an attempt.
    let mut attempt=b"ordinary-ignore-attempt-v1\0".to_vec();attempt.extend(p.plan.0);let a=spec(Kind::Receipt,key(&attempt),&attempt);store.publish(a,attempt.as_slice(),||*c.borrow()).map_err(|_|stale())?;
    let published=(||->Result<Option<(u64,u64)>>{
        if validate(ctx,&p.query,p.hook.as_ref(),&c)?!=p.image{return Err(stale());}let lease=IndexLease::acquire(&ctx.cwd).map_err(|_|stale())?;let locks=BTreeSet::from([".git/index.lock".to_owned()]);if stable_image(ctx,&locks,&c)?!=p.image{return Err(stale());}
        let parent=open_dir(&ctx.cwd)?;let f=anonymous(&parent,&p.report.exact_rule)?;let m=f.metadata().map_err(|_|stale())?;let id=(m.dev(),m.ino());
        if stable_image(ctx,&locks,&c)?!=p.image||stored(p,&store,&c)?!=saved||*c.borrow()||attest(&native).is_err(){return Err(stale());}
        let current=open_dir(&ctx.cwd)?.dir_metadata().map_err(|_|stale())?;let anchored=parent.dir_metadata().map_err(|_|stale())?;if (current.dev(),current.ino())!=(anchored.dev(),anchored.ino()){return Err(stale());}
        if let Some(h)=&p.hook{h.same(&ctx.repo,ctx.opened_identity.ok_or_else(stale)?,&c)?;}
        if !link(&f,&parent)?{return Ok(None);} // irreversible point: never remove or retry
        let after=f.metadata().map_err(|_|stale())?;if after.nlink()!=1||after.ino()!=id.1||after.dev()!=id.0{return Err(stale());}sync_parent(&parent)?;drop(lease);Ok(Some(id))
    })();
    let mut result=None;let(never_tx,never)=watch::channel(false);
    if let Ok(Some(id))=published{if let Ok(mut after)=stable_image(ctx,&BTreeSet::new(),&never){if let Some(new)=after.remove(".gitignore"){if !new.dir&&new.id==id&&new.mode==0o600&&new.digest==key(p.report.exact_rule.as_bytes())&&after==p.image{
        if p.hook.as_ref().is_none_or(|h|ctx.opened_identity.is_some_and(|id|h.same(&ctx.repo,id,&never).is_ok()))&&observed(&native,&ctx.cwd,&p.query.literal_path,true,&never).await.ok()==Some(p.report.selected_tracked)&&stored(p,&store,&never).ok().as_deref()==Some(saved.as_slice()){
            if let Ok(mut actual)=stable_image(ctx,&BTreeSet::new(),&never){if actual.remove(".gitignore").as_ref()==Some(&new)&&actual==p.image{
                let mut evidence=b"ordinary-ignore-result-v1\0".to_vec();evidence.extend(p.plan.0);evidence.extend(new.digest.0);evidence.extend(new.id.0.to_be_bytes());evidence.extend(new.id.1.to_be_bytes());evidence.extend(p.backup.digest.0);
                let e=spec(Kind::Receipt,key(&evidence),&evidence);if store.publish(e,evidence.as_slice(),||false).is_ok()&&read(&store,e,&never).ok().as_deref()==Some(evidence.as_slice()){result=Some(e.digest);}
            }}
        }
    }}}}
    let backup_retained=stored(p,&store,&never).ok().as_deref()==Some(saved.as_slice());
    drop(never_tx);if !backup_retained{result=None;}
    let done=result.is_some();Ok(OrdinaryIgnoreCreateResult{query:Some(q),status:if done{"completed"}else{"unknown"}.into(),confirmed_created:done,only_shared_rule_added:done,real_match_verified:done,selected_tracked:p.report.selected_tracked,backup_retained,result_digest:result.map(|k|k.0.to_vec()).unwrap_or_default()})
}
