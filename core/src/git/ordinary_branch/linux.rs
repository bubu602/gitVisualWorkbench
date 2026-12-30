//! Bounded Linux direct files backend. Only the current loose main tip, one
//! new ASCII leaf ref, and a selected new-only GDA independently reconstructed.
//! No ordinary checkout/reflog/tracking path. Hostile same-uid processes are
//! outside the OS private-vault access boundary; cooperating Git writers are
//! fenced by native index/HEAD/main/new-ref locks. Unknown is never retried.
use super::*;
use crate::{backup_archive::Archive,backup_destination::Selected,backup_manifest::{Manifest,ObjectFormat,Platform,EntryKind},first_commit_cli::{IndexLease,PreparedBranchRefs,PreparedNavigation},index_transaction::Publication,task_ledger::{Ledger,Key,Confirmation,Intent,Outcome,State},task_store::{Store,RecordSpec,Kind}};
use cap_fs_ext::{DirExt,FollowSymlinks,OpenOptionsFollowExt};
use cap_std::{ambient_authority,fs::{Dir,OpenOptions,MetadataExt,OpenOptionsExt}};
use std::{collections::{BTreeMap,BTreeSet},fs,io::{Read,Write},os::unix::fs::{MetadataExt as StdMeta,OpenOptionsExt as StdOpen,PermissionsExt},os::fd::AsRawFd,path::Path};
const PIN:&str=match option_env!("GITDOCK_OWNED_GIT_SHA256"){Some(v)=>v,None=>""};
const LIMIT:u64=64*1024*1024;
fn stale()->Failure{failure(ErrorCode::StaleContext,"源仓库、备份或分支条件已变化；禁止执行或自动重试")}
fn denied()->Failure{failure(ErrorCode::Unsupported,"不满足普通仓库仅创建分支的安全配置；未执行")}
fn key(b:&[u8])->Key{Key(Sha256::digest(b).into())}
fn hex(b:&[u8])->String{b.iter().map(|a|format!("{a:02x}")).collect()}
fn valid_name(s:&str)->bool{!s.is_empty()&&s.len()<=80&&!s.eq_ignore_ascii_case("main")&&!s.eq_ignore_ascii_case("HEAD")&&!s.starts_with(['-','.'])&&!s.ends_with('.')&&!s.contains("..")&&!s.to_ascii_lowercase().ends_with(".lock")&&s.bytes().all(|a|a.is_ascii_alphanumeric()||b"-_.".contains(&a))}
fn canonical(path:&Path)->Result<PathBuf>{if !path.is_absolute()||path.canonicalize().map_err(|_|denied())?!=path{return Err(denied());}Ok(path.into())}
fn stamp(m:&cap_std::fs::Metadata)->[u64;10]{[m.dev(),m.ino(),m.mode() as u64,m.uid() as u64,m.nlink(),m.len(),m.mtime() as u64,m.mtime_nsec() as u64,m.ctime() as u64,m.ctime_nsec() as u64]}
fn mount(f:&fs::File)->Result<u64>{let mut s=std::mem::MaybeUninit::<libc::statx>::zeroed();let rc=unsafe{libc::statx(f.as_raw_fd(),b"\0".as_ptr().cast(),libc::AT_EMPTY_PATH|libc::AT_STATX_SYNC_AS_STAT,libc::STATX_MNT_ID,s.as_mut_ptr())};if rc!=0{return Err(denied());}let s=unsafe{s.assume_init()};if s.stx_mask&libc::STATX_MNT_ID==0{return Err(denied());}Ok(s.stx_mnt_id)}
fn dir_mount(d:&Dir)->Result<u64>{mount(&d.try_clone().map_err(|_|denied())?.into_std_file())}
fn open_dir(path:&Path)->Result<Dir>{canonical(path)?;let parent=Dir::open_ambient_dir(path.parent().ok_or_else(denied)?,ambient_authority()).map_err(|_|denied())?;parent.open_dir_nofollow(path.file_name().ok_or_else(denied)?).map_err(|_|denied())}
#[derive(Clone,Debug,PartialEq,Eq)]
struct Row{dir:bool,mode:u32,id:(u64,u64),size:u64,digest:Key,stamp:[u64;10]}
type Image=BTreeMap<String,Row>;
fn owned(m:&cap_std::fs::Metadata,dev:u64)->bool{m.dev()==dev&&m.uid()==unsafe{libc::geteuid()}&&m.mode()&0o7022==0&&(m.is_dir()||m.is_file()&&m.nlink()==1)}
fn walk(d:&Dir,prefix:&str,depth:usize,dev:u64,mnt:u64,out:&mut Image,budget:&mut u64,allowed_locks:&BTreeSet<String>,c:&Cancel)->Result<()> {
    if depth>24||out.len()>8192{return Err(limited());}if *c.borrow(){return Err(canceled());}
    let m=d.dir_metadata().map_err(|_|stale())?;if !m.is_dir()||!owned(&m,dev)||dir_mount(d)?!=mnt{return Err(denied());}
    out.insert(prefix.to_owned(),Row{dir:true,mode:m.mode()&0o777,id:(m.dev(),m.ino()),size:0,digest:Key([0;32]),stamp:[0;10]});
    let mut entries=Vec::new();for e in d.entries().map_err(|_|stale())?{if entries.len()>=8192{return Err(limited());}entries.push(e.map_err(|_|stale())?.file_name().into_string().map_err(|_|denied())?);}let mut names=BTreeSet::new();
    for name in entries{if *c.borrow(){return Err(canceled());}if name.is_empty()||!name.is_ascii()||!names.insert(name.to_ascii_lowercase()){return Err(denied());}
        let full=if prefix.is_empty(){name.clone()}else{format!("{prefix}/{name}")};
        if name.to_ascii_lowercase().ends_with(".lock"){if allowed_locks.contains(&full){continue;}return Err(stale());}
        let md=d.symlink_metadata(&name).map_err(|_|stale())?;if !owned(&md,dev){return Err(denied());}
        if md.is_dir(){if prefix.is_empty()&&name!=".git"{return Err(denied());}let child=d.open_dir_nofollow(&name).map_err(|_|denied())?;if stamp(&child.dir_metadata().map_err(|_|stale())?)!=stamp(&md){return Err(stale());}walk(&child,&full,depth+1,dev,mnt,out,budget,allowed_locks,c)?;}
        else{if prefix.is_empty()&&(!name.bytes().all(|a|a.is_ascii_alphanumeric()||b"-_.".contains(&a))||name.eq_ignore_ascii_case(".git")||name.eq_ignore_ascii_case(".gitattributes")||name.eq_ignore_ascii_case(".gitmodules")){return Err(denied());}if md.len()>*budget{return Err(limited());}
            let mut o=OpenOptions::new();o.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);let mut f=d.open_with(&name,&o).map_err(|_|denied())?;
            if stamp(&f.metadata().map_err(|_|stale())?)!=stamp(&md)||mount(&f.try_clone().map_err(|_|stale())?.into_std())?!=mnt{return Err(stale());}
            let mut h=Sha256::new();let mut buffer=[0u8;8192];let mut n=0u64;loop{if *c.borrow(){return Err(canceled());}let k=f.read(&mut buffer).map_err(|_|stale())?;if k==0{break;}n+=k as u64;if n>md.len(){return Err(stale());}h.update(&buffer[..k]);}
            if n!=md.len()||stamp(&f.metadata().map_err(|_|stale())?)!=stamp(&md)||stamp(&d.symlink_metadata(&name).map_err(|_|stale())?)!=stamp(&md){return Err(stale());}*budget-=n;out.insert(full,Row{dir:false,mode:md.mode()&0o777,id:(md.dev(),md.ino()),size:n,digest:Key(h.finalize().into()),stamp:stamp(&md)});
        }
        if out.len()>8192{return Err(limited());}
    }
    if stamp(&d.dir_metadata().map_err(|_|stale())?)!=stamp(&m){return Err(stale());}Ok(())
}
fn image(ctx:&Context,locks:&BTreeSet<String>,c:&Cancel)->Result<Image>{
    let d=open_dir(&ctx.cwd)?;let m=d.dir_metadata().map_err(|_|stale())?;let mut out=Image::new();let mut budget=LIMIT;walk(&d,"",0,m.dev(),dir_mount(&d)?,&mut out,&mut budget,locks,c)?;
    let id=ctx.opened_identity.ok_or_else(stale)?;if out.get("").map(|r|r.id)!=Some(id[0])||out.get(".git").map(|r|r.id)!=Some(id[1])||id[1]!=id[2]||preview_context_identity(ctx)?!=id{return Err(stale());}Ok(out)
}
fn stable_image(ctx:&Context,locks:&BTreeSet<String>,c:&Cancel)->Result<Image>{let a=image(ctx,locks,c)?;if image(ctx,locks,c)?!=a{return Err(stale());}Ok(a)}
fn digest_image(i:&Image)->Key{let mut h=Sha256::new();for (p,r) in i{h.update((p.len() as u64).to_be_bytes());h.update(p);h.update([r.dir as u8]);h.update(r.mode.to_be_bytes());h.update(r.id.0.to_be_bytes());h.update(r.id.1.to_be_bytes());h.update(r.size.to_be_bytes());h.update(r.digest.0);for s in r.stamp{h.update(s.to_be_bytes());}}Key(h.finalize().into())}
fn source_matches(ctx:&Context,i:&Image,m:&Manifest,name:&str)->Result<()> {source_matches_refs(ctx,i,m,name,None,false)}
fn source_matches_refs(ctx:&Context,i:&Image,m:&Manifest,name:&str,old:Option<&str>,backup_has_old:bool)->Result<()> {source_matches_op(ctx,i,m,Some(name),old,backup_has_old)}
fn source_matches_op(ctx:&Context,i:&Image,m:&Manifest,name:Option<&str>,old:Option<&str>,backup_has_old:bool)->Result<()> {
    source_matches_op_profile(ctx,i,m,name,old,backup_has_old,false)
}
fn source_matches_op_profile(ctx:&Context,i:&Image,m:&Manifest,name:Option<&str>,old:Option<&str>,backup_has_old:bool,historical:bool)->Result<()> {
    // Only the separately reviewed historical create route can use existing
    // valid HEAD/main logs; no existing branch route expands.
    if historical&&(old.is_some()||backup_has_old||name.is_none()){return Err(denied());}
    // Native Git's verification of current main can append an existing HEAD
    // reflog even when core.logAllRefUpdates=false. Deny these profiles before
    // allocating a plan, not after publication. Never delete an existing log.
    if !historical&&i.keys().any(|p|p.eq_ignore_ascii_case(".git/logs/HEAD")||p.eq_ignore_ascii_case(".git/logs/refs/heads/main")||old.is_some_and(|o|p.eq_ignore_ascii_case(&format!(".git/logs/refs/heads/{o}")))){return Err(failure(ErrorCode::Unsupported,"仅引用操作要求当前 HEAD、main 和选定旧分支无已有 reflog；原有日志不会删除或修改"));}
    if i.keys().any(|p|[".git/BISECT_",".git/MERGE_",".git/REBASE_HEAD",".git/AUTO_MERGE",".git/CHERRY_PICK_HEAD",".git/REVERT_HEAD",".git/ORIG_HEAD",".git/FETCH_HEAD",".git/SQUASH_MSG",".git/rr-cache",".git/sequencer",".git/rebase-"] .iter().any(|marker|p.starts_with(*marker))){return Err(denied());}
    let fmt=if ctx.oid_len==40{ObjectFormat::Sha1}else{ObjectFormat::Sha256};let oid=&ctx.repo.head_oid;let root=&ctx.repo.root;
    if ctx.head_ref_raw!="refs/heads/main"||!is_oid(oid,ctx.oid_len)||ctx.repo.git_dir!=format!("{root}/.git")||ctx.repo.git_dir!=ctx.repo.common_dir||m.version!=1||m.object_format()!=fmt||m.platform()!=Platform::Unix||m.head_oid!=oid.as_bytes()||m.target_oid!=oid.as_bytes()||m.head_ref!=b"refs/heads/main"||m.repository_key!=key(ctx.repo.tree_id.as_bytes()).0||m.plan_key!=key(oid.as_bytes()).0{return Err(denied());}
    let mut expected_source=vec![".git/refs/heads/main".to_string()];let mut expected_backup=vec![crate::backup_manifest::RefState{name:b"refs/heads/main".to_vec(),oid:oid.as_bytes().to_vec()}];
    if let Some(old)=old{if !valid_name(old)||name.is_some_and(|n|old.eq_ignore_ascii_case(n)){return Err(denied());}let path=format!(".git/refs/heads/{old}");if i.get(&path).map(|r|r.digest)!=Some(key(format!("{oid}\n").as_bytes())){return Err(stale());}expected_source.push(path);if backup_has_old{expected_backup.push(crate::backup_manifest::RefState{name:format!("refs/heads/{old}").into_bytes(),oid:oid.as_bytes().to_vec()});}}
    else if backup_has_old{return Err(denied());}expected_source.sort();expected_backup.sort_by(|a,b|a.name.cmp(&b.name));
    if m.refs!=expected_backup||i.keys().filter(|p|p.starts_with(".git/refs/")&&!i[*p].dir).cloned().collect::<Vec<_>>()!=expected_source||name.is_some_and(|n|i.keys().any(|p|p.eq_ignore_ascii_case(&format!(".git/refs/heads/{n}"))||p.eq_ignore_ascii_case(&format!(".git/logs/refs/heads/{n}")))){return Err(denied());}
    if i.get(".git/HEAD").map(|r|r.digest)!=Some(key(b"ref: refs/heads/main\n"))||i.get(".git/refs/heads/main").map(|r|r.digest)!=Some(key(format!("{oid}\n").as_bytes())){return Err(stale());}
    let raw=m.raw_index.as_ref().ok_or_else(denied)?;let idx=i.get(".git/index").ok_or_else(denied)?;if idx.dir||idx.size!=raw.length||idx.digest.0!=raw.digest.as_slice(){return Err(stale());}
    let work=i.iter().filter(|(p,r)|!p.is_empty()&&!p.starts_with(".git/")&&*p!=".git"&&!r.dir).collect::<Vec<_>>();if work.len()!=m.worktree.len(){return Err(stale());}
    for (p,r) in work{let item=m.worktree.iter().find(|e|e.path_key==p.as_bytes()).ok_or_else(stale)?;let content=item.content.as_ref().ok_or_else(denied)?;if item.kind()!=EntryKind::Regular||item.mode!=r.mode||content.length!=r.size||content.digest!=r.digest.0{return Err(stale());}}
    Ok(())
}
async fn verify_actual_objects(g:&Git,ctx:&Context,before:&Image,m:&Manifest,c:&Cancel)->Result<()> {Box::pin(verify_actual_objects_scope(g,ctx,before,m,None,false,c)).await.map(|_|())}
async fn verify_actual_objects_scope(g:&Git,ctx:&Context,before:&Image,m:&Manifest,ancestor:Option<&str>,count_detached:bool,c:&Cancel)->Result<u32> {
    // Re-open actual source object bytes using the scoped private maintenance
    // reader, then compare each selected byte hash with the frozen complete
    // image. Git verifies reachable HEAD and every staged blob only in the
    // independent generated private object store, never in source.
    let files=super::super::maintenance::snapshot(ctx,&ctx.repo.tree_id,c,None)?;
    for (path,bytes) in &files{let row=before.get(&format!(".git/objects/{path}")).ok_or_else(stale)?;if row.dir||row.size!=bytes.len() as u64||row.digest!=key(bytes){return Err(stale());}}
    if before.iter().any(|(p,row)|!row.dir&&p.strip_prefix(".git/objects/").is_some_and(|v|!files.contains_key(v))){return Err(denied());}
    let scratch=Box::pin(g.maintenance_copy(ctx,&ctx.repo.tree_id,&files,c)).await?;
    g.query(scratch.path(),&["fsck","--full","--strict","--no-reflogs",&ctx.repo.head_oid],c).await?;
    for e in &m.index{let oid=std::str::from_utf8(&e.oid).map_err(|_|denied())?;let content=e.blob.as_ref().ok_or_else(denied)?;if !is_oid(oid,ctx.oid_len)||content.length>crate::backup_manifest::BLOB_MAX{return Err(denied());}
        let selection::Blob::Regular{bytes,..}=Box::pin(g.preview_blob_bounded(scratch.path(),e.mode,oid,crate::backup_manifest::BLOB_MAX as usize,c)).await?else{return Err(denied());};if bytes.len() as u64!=content.length||content.digest!=key(&bytes).0{return Err(stale());}}
    if count_detached{let range=if let Some(main)=ancestor{if main==ctx.repo.head_oid||!is_oid(main,ctx.oid_len){return Err(denied());}let args=["merge-base","--is-ancestor",main,&ctx.repo.head_oid].map(str::to_owned);let (status,output)=g.run_status(Some(scratch.path()),&args,c.clone()).await?;if status!=Some(0)||!output.is_empty(){return Err(failure(ErrorCode::Unsupported,"当前严格保留流程要求唯一 main 是分离尖端的已验证祖先"));}format!("{main}..{}",ctx.repo.head_oid)}else{ctx.repo.head_oid.clone()};let count=line(&g.query(scratch.path(),&["rev-list","--count",&range],c).await?)?.parse::<u32>().map_err(|_|failed())?;if count==0||count>500{return Err(denied());}return Ok(count);}
    Ok(0)
}
fn private_temp(ctx:&Context)->Result<tempfile::TempDir>{
    let root=std::env::temp_dir().canonicalize().map_err(|_|denied())?;
    if root.starts_with(&ctx.cwd){return Err(denied());}
    let source=open_dir(&ctx.cwd)?;let parent=open_dir(&root)?;let a=source.dir_metadata().map_err(|_|denied())?;let b=parent.dir_metadata().map_err(|_|denied())?;
    if (a.dev(),a.ino())==(b.dev(),b.ino())||a.dev()==b.dev()&&dir_mount(&source)?!=dir_mount(&parent)?||b.uid()!=0&&b.uid()!=unsafe{libc::geteuid()}||b.mode()&0o022!=0&&b.mode()&0o1000==0{return Err(denied());}
    let t=tempfile::Builder::new().permissions(fs::Permissions::from_mode(0o700)).tempdir_in(&root).map_err(|_|failed())?;let d=open_dir(t.path())?;let m=d.dir_metadata().map_err(|_|denied())?;let fresh=open_dir(&root)?.dir_metadata().map_err(|_|denied())?;
    if !m.is_dir()||m.mode()&0o777!=0o700||m.uid()!=unsafe{libc::geteuid()}||m.dev()!=b.dev()||dir_mount(&d)?!=dir_mount(&parent)?||(fresh.dev(),fresh.ino())!=(b.dev(),b.ino())||t.path().starts_with(&ctx.cwd){return Err(denied());}Ok(t)
}
pub(super) fn private_git(g:&Git,ctx:&Context)->Result<(tempfile::TempDir,Git)>{if !is_oid(PIN,64){return Err(denied());}let canonical=g.exe.canonicalize().map_err(|_|denied())?;let mut src=fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(canonical).map_err(|_|denied())?;let md=src.metadata().map_err(|_|denied())?;if !md.is_file()||md.len()>LIMIT{return Err(denied());}let mut b=Vec::new();(&mut src).take(LIMIT+1).read_to_end(&mut b).map_err(|_|denied())?;if hex(&key(&b).0)!=PIN{return Err(denied());}let t=private_temp(ctx)?;let path=t.path().join("pinned-git");let mut f=fs::OpenOptions::new().create_new(true).write(true).mode(0o500).open(&path).map_err(|_|failed())?;f.write_all(&b).and_then(|_|f.sync_all()).map_err(|_|failed())?;let mut g=g.clone();g.exe=path;attest(&g)?;Ok((t,g))}
pub(super) fn attest(g:&Git)->Result<()>{let mut f=fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(&g.exe).map_err(|_|denied())?;let m=f.metadata().map_err(|_|denied())?;if !m.is_file()||m.uid()!=unsafe{libc::geteuid()}||m.mode()&0o777!=0o500||m.nlink()!=1||m.len()>LIMIT{return Err(denied());}let mut b=Vec::new();(&mut f).take(LIMIT+1).read_to_end(&mut b).map_err(|_|denied())?;if hex(&key(&b).0)!=PIN{return Err(denied());}Ok(())}
fn selected_bytes(q:&OrdinaryBranchPrepare,c:&Cancel)->Result<Vec<u8>>{
    let path=canonical(Path::new(&q.backup_path))?;let mut selected=Selected::open(&q.backup_path,c)?;let original=selected.recheck(c)?;if hex(&original.manifest_digest)!=q.manifest_digest{return Err(stale());}
    let parent=open_dir(path.parent().ok_or_else(denied)?)?;let mut o=OpenOptions::new();o.read(true).follow(FollowSymlinks::No).custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);let leaf=path.file_name().ok_or_else(denied)?;let mut f=parent.open_with(leaf,&o).map_err(|_|denied())?;let md=f.metadata().map_err(|_|denied())?;if !md.is_file()||md.nlink()!=1||md.len()>LIMIT||md.uid()!=unsafe{libc::geteuid()}||md.mode()&0o777!=0o600{return Err(denied());}let mut b=Vec::new();(&mut f).take(LIMIT+1).read_to_end(&mut b).map_err(|_|failed())?;
    if b.len() as u64!=md.len()||stamp(&parent.symlink_metadata(leaf).map_err(|_|stale())?)!=stamp(&md)||stamp(&f.metadata().map_err(|_|stale())?)!=stamp(&md)||hex(&key(&b).0)!=q.archive_sha256{return Err(stale());}
    let mut archive=Archive::open(std::io::Cursor::new(&b),||*c.borrow()).map_err(|_|denied())?;if archive.verify(||*c.borrow()).map_err(|_|denied())?!=original||archive.manifest()!=selected.archive.manifest()||selected.recheck(c)?!=original{return Err(stale());}Ok(b)
}
fn preflight(ctx:&Context,c:&Cancel)->Result<()>{let id=ctx.opened_identity.ok_or_else(stale)?;let p=crate::enrollment_preflight::preflight(crate::pb::EnrollmentPreflightQuery{tree_id:ctx.repo.tree_id.clone()},ctx.repo.clone(),id,ctx.head_ref_raw.clone(),c)?;if !p.structural_candidate||!p.index_present{return Err(denied());}Ok(())}
fn vault(q:&OrdinaryBranchPrepare,ctx:&Context,new:bool)->Result<PathBuf>{let v=canonical(Path::new(&q.vault_path))?;let b=canonical(Path::new(&q.backup_path))?;if v.starts_with(&ctx.cwd)||ctx.cwd.starts_with(&v)||b.starts_with(&v)||v.starts_with(&b)||b.starts_with(&ctx.cwd){return Err(denied());}let source=open_dir(&ctx.cwd)?;let sm=source.dir_metadata().map_err(|_|denied())?;let vm=open_dir(&v)?;let bm=open_dir(b.parent().ok_or_else(denied)?)?;for candidate in [&vm,&bm]{let md=candidate.dir_metadata().map_err(|_|denied())?;if (md.dev(),md.ino())==(sm.dev(),sm.ino())||md.dev()==sm.dev()&&dir_mount(candidate)?!=dir_mount(&source)?||md.uid()!=unsafe{libc::geteuid()}||md.mode()&0o022!=0{return Err(denied());}}let m=fs::symlink_metadata(&v).map_err(|_|denied())?;if !m.is_dir()||m.mode()&0o777!=0o700||m.uid()!=unsafe{libc::geteuid()}||new&&fs::read_dir(&v).map_err(|_|denied())?.next().is_some(){return Err(denied());}Ok(v)}
fn spec(kind:Kind,id:Key,b:&[u8])->RecordSpec{RecordSpec{kind,id,len:b.len() as u64,digest:key(b)}}
fn read(store:&Store,s:RecordSpec,c:&Cancel)->Result<Vec<u8>>{let mut out=Vec::new();store.read(s,||*c.borrow()).map_err(|_|stale())?.read_to_end(&mut out).map_err(|_|stale())?;if key(&out)!=s.digest{return Err(stale());}Ok(out)}
fn verify_stored(p:&Plan,store:&Store,c:&Cancel)->Result<()> {if read(store,p.receipt,c)?!=p.record||read(store,p.backup,c)?.len() as u64!=p.backup.len{return Err(stale());}Ok(())}
pub(in crate::git) struct Plan{pub(super) report:OrdinaryBranchPlan,tag:bool,query:OrdinaryBranchPrepare,generation:u64,image:Image,registration:Key,backup:RecordSpec,receipt:RecordSpec,record:Vec<u8>,plan:Key}
fn source_matches_create(ctx:&Context,image:&Image,m:&Manifest,name:&str,tag:bool)->Result<()> {
    if !tag{return source_matches(ctx,image,m,name);}
    // Keep exact single-main source/GDA profile and existing no-log gate.
    // Tag namespace must already be an ordinary directory, completely empty.
    if !image.get(".git/refs/tags").is_some_and(|r|r.dir)||
        image.keys().any(|p|p.starts_with(".git/refs/tags/")||p.starts_with(".git/logs/refs/tags/")){
        return Err(failure(ErrorCode::Unsupported,"仅支持尚无标签的严格普通仓库；现有标签和日志不会改动"));
    }
    source_matches_op(ctx,image,m,None,None,false)
}
pub(super) async fn prepare(g:&Git,ctx:&Context,q:OrdinaryBranchPrepare,generation:u64,c:Cancel)->Result<Plan>{Box::pin(prepare_scoped(g,ctx,q,generation,false,c)).await}
pub(super) async fn prepare_tag(g:&Git,ctx:&Context,q:OrdinaryBranchPrepare,generation:u64,c:Cancel)->Result<Plan>{Box::pin(prepare_scoped(g,ctx,q,generation,true,c)).await}
async fn prepare_scoped(g:&Git,ctx:&Context,q:OrdinaryBranchPrepare,generation:u64,tag:bool,c:Cancel)->Result<Plan>{
    if generation==0||!q.explicit_backup_and_vault||!q.create_only||q.tree_id!=ctx.repo.tree_id||q.target_oid!=ctx.repo.head_oid||!valid_name(&q.name)||!is_oid(&q.manifest_digest,64)||!is_oid(&q.archive_sha256,64){return Err(invalid());}
    preflight(ctx,&c)?;let no=BTreeSet::new();let before=stable_image(ctx,&no,&c)?;let v=vault(&q,ctx,true)?;let bytes=selected_bytes(&q,&c)?;let selected=Archive::open(std::io::Cursor::new(&bytes),||*c.borrow()).map_err(|_|denied())?;source_matches_create(ctx,&before,selected.manifest(),&q.name,tag)?;drop(selected);let (_private,native)=private_git(g,ctx)?;
    let store=Store::create(&v,&[&ctx.cwd]).map_err(|_|denied())?;let mut challenge=[0u8;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|failed())?;
    let mut record=if tag{b"ordinary-lightweight-tag-v1\0".to_vec()}else{vec![]};record.extend(q.encode_to_vec());record.extend(challenge);record.extend(digest_image(&before).0);record.extend(key(&bytes).0);let plan=key(&record);let backup=spec(Kind::Backup,plan,&bytes);store.publish(backup,bytes.as_slice(),||*c.borrow()).map_err(|_|failed())?;
    let mut archive=Archive::open(store.read(backup,||*c.borrow()).map_err(|_|failed())?,||*c.borrow()).map_err(|_|denied())?;source_matches_create(ctx,&before,archive.manifest(),&q.name,tag)?;Box::pin(verify_actual_objects(&native,ctx,&before,archive.manifest(),&c)).await?;
    let restore=private_temp(ctx)?;if !Box::pin(native.restore_rehearsal(&restore.path().join("independent"),&mut archive,&c)).await?{return Err(denied());}attest(&native)?;
    preflight(ctx,&c)?;if stable_image(ctx,&no,&c)?!=before||key(&selected_bytes(&q,&c)?)!=backup.digest{return Err(stale());}
    let receipt=spec(Kind::Receipt,plan,&record);store.publish(receipt,record.as_slice(),||*c.borrow()).map_err(|_|failed())?;let _ledger=Ledger::create_private(&v.join("tasks.sqlite")).map_err(|_|failed())?;
    let report=OrdinaryBranchPlan{query:Some(q.clone()),plan_id:plan.0.to_vec(),receipt_digest:receipt.digest.0.to_vec(),challenge:challenge.to_vec(),independent_restore_verified:true,source_match_verified:true};
    let p=Plan{report,tag,query:q,generation,image:before,registration:store.registration(),backup,receipt,record,plan};verify_stored(&p,&store,&c)?;Ok(p)
}
pub(super) async fn confirm(g:&Git,ctx:&Context,p:&Plan,q:OrdinaryBranchConfirm,generation:u64,c:Cancel)->Result<OrdinaryBranchResult>{Box::pin(confirm_scoped(g,ctx,p,q,generation,false,c)).await}
pub(super) async fn confirm_tag(g:&Git,ctx:&Context,p:&Plan,q:OrdinaryBranchConfirm,generation:u64,c:Cancel)->Result<OrdinaryBranchResult>{Box::pin(confirm_scoped(g,ctx,p,q,generation,true,c)).await}
async fn confirm_scoped(g:&Git,ctx:&Context,p:&Plan,q:OrdinaryBranchConfirm,generation:u64,tag:bool,c:Cancel)->Result<OrdinaryBranchResult>{
    if tag!=p.tag||!q.explicitly_confirmed||q.tree_id!=p.query.tree_id||q.name!=p.query.name||q.target_oid!=p.query.target_oid||q.plan_id!=p.plan.0||q.receipt_digest!=p.report.receipt_digest||q.challenge!=p.report.challenge||p.generation.checked_add(1)!=Some(generation){return Err(invalid());}
    let no=BTreeSet::new();preflight(ctx,&c)?;if stable_image(ctx,&no,&c)?!=p.image{return Err(stale());}let v=vault(&p.query,ctx,false)?;let store=Store::open(&v,&[&ctx.cwd],p.registration).map_err(|_|stale())?;verify_stored(p,&store,&c)?;if key(&selected_bytes(&p.query,&c)?)!=p.backup.digest{return Err(stale());}let (_private,native)=private_git(g,ctx)?;
    let mut ledger=Ledger::open_private(&v.join("tasks.sqlite")).map_err(|_|stale())?;let repository=key(ctx.repo.tree_id.as_bytes());let submission=ledger.submit(&Confirmation{plan:p.plan,dedup:p.plan,fingerprint:digest_image(&p.image),repository,intent:Intent::Branch,resources:vec![repository]}).map_err(|_|stale())?;
    let ticket=submission.ticket.ok_or_else(stale)?;let running=ledger.claim(ticket).map_err(|_|stale())?;
    let publication=async{
        if *c.borrow()||attest(&native).is_err()||stable_image(ctx,&no,&c).ok().as_ref()!=Some(&p.image){return Publication::Unknown;}
        let Ok(lease)=IndexLease::acquire(&ctx.cwd)else{return Publication::Unknown;};let mut locks=BTreeSet::from([".git/index.lock".to_owned()]);if stable_image(ctx,&locks,&c).ok().as_ref()!=Some(&p.image){return Publication::Unknown;}
        let oid=&p.query.target_oid;
        if tag{
            let Ok(prepared)=PreparedNavigation::tag_current(&ctx.cwd,&native.exe,oid,&p.query.name,&lease).await else{return Publication::Unknown;};
            locks.extend([".git/HEAD.lock".to_owned(),".git/refs/heads/main.lock".to_owned(),format!(".git/refs/tags/{}.lock",p.query.name)]);
            if *c.borrow()||attest(&native).is_err()||stable_image(ctx,&locks,&c).ok().as_ref()!=Some(&p.image){prepared.abort().await;return Publication::Unknown;}
            return prepared.commit().await;
        }
        let Ok(prepared)=PreparedBranchRefs::pin(&ctx.cwd,&native.exe,oid,None,&p.query.name,oid,&lease).await else{return Publication::Unknown;};
        locks.extend([".git/HEAD.lock".to_owned(),".git/refs/heads/main.lock".to_owned(),format!(".git/refs/heads/{}.lock",p.query.name)]);
        if *c.borrow()||attest(&native).is_err()||stable_image(ctx,&locks,&c).ok().as_ref()!=Some(&p.image){prepared.abort().await;return Publication::Unknown;}
        prepared.commit().await
    }.await;
    // No canceled/unknown publication is retried. Verify exact new ref, no
    // other source delta including raw index/HEAD/worktree/remote metadata.
    let mut verified=None;if matches!(publication,Publication::Published)&&attest(&native).is_ok(){let never=watch::channel(false).1;if let Ok(mut after)=stable_image(ctx,&no,&never){let path=format!(".git/refs/{}/{}",if tag{"tags"}else{"heads"},p.query.name);if let Some(r)=after.remove(&path){if !r.dir&&r.size==p.query.target_oid.len() as u64+1&&r.digest==key(format!("{}\n",p.query.target_oid).as_bytes())&&after==p.image{let mut evidence=p.plan.0.to_vec();evidence.extend(digest_image(&after).0);evidence.extend(r.digest.0);evidence.extend(r.id.0.to_be_bytes());evidence.extend(r.id.1.to_be_bytes());let id=key(&evidence);let spec=spec(Kind::Receipt,id,&evidence);if store.publish(spec,evidence.as_slice(),||false).is_ok()&&read(&store,spec,&never).ok().as_deref()==Some(evidence.as_slice()){verified=Some(id);}}}}}
    let task=ledger.record_outcome(running,verified.map(Outcome::Completed).unwrap_or(Outcome::Unknown)).map_err(|_|stale())?;
    let done=task.state==State::Completed;Ok(OrdinaryBranchResult{query:Some(q),task_id:task.id,confirmed_created:done,state:if done{"completed"}else{"unknown"}.into(),verified_ref:if done{format!("refs/{}/{}",if tag{"tags"}else{"heads"},p.query.name)}else{String::new()},verified_oid:if done{p.query.target_oid.clone()}else{String::new()},index_head_worktree_unchanged:done})
}

pub(in crate::git) mod rename;

pub(in crate::git) mod delete;

pub(in crate::git) mod detached;

pub(in crate::git) mod same_tip_switch;

pub(in crate::git) mod ignore_create;

pub(in crate::git) mod notes;

pub(in crate::git) mod annotated_tag;

pub(in crate::git) mod historical;

pub(in crate::git) mod tag_detach;
