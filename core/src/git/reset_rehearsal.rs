//! Bounded, deliberately narrow root-file Unix backup/reset rehearsal. A GDBA
//! stream is independently reopened and reconstructed; all writes target fresh
//! private leases. Not durable production backup or write authorization.
use super::*;
pub(super) mod readback;
use crate::{backup_archive::{Archive,write_archive},backup_manifest::{Manifest,ContentRef,EntryKind,IndexEntry,WorktreeEntry,RefState,ObjectFormat,Platform},worktree_capture::{Reader,Body,Observation},backup_destination::{Destination,Selected},backup_restore_destination::{DirectoryDestination,catalog as restore_catalog},pb::{ResetRehearsalQuery,ResetRehearsalResult,ResetRehearsalPath,DurableBackupExportQuery,DurableBackupExportResult,DurableBackupRestoreQuery,DurableBackupRestoreResult,DurableRestoreTargetQuery,DurableRestoreTargetResult,BackupRestorePrecheckQuery,BackupTargetState}};
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,BTreeSet},io::Cursor};
const PATHS:usize=64;
const BYTES:usize=8*1024*1024;
type Index=BTreeMap<Vec<u8>,(u32,String)>;
fn reference(bytes:&[u8])->ContentRef{ContentRef{digest:Sha256::digest(bytes).to_vec(),length:bytes.len() as u64}}
fn hex(bytes:&[u8])->String{bytes.iter().map(|b|format!("{b:02x}")).collect()}
fn path_ok(p:&[u8])->bool{
    !p.is_empty()&&p.len()<=100&&p.iter().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(b))&&!p.eq_ignore_ascii_case(b".git")&&p!=b"."&&p!=b".."&&!p.eq_ignore_ascii_case(b".gitattributes")&&!p.eq_ignore_ascii_case(b".gitmodules")&&crate::backup_manifest::validate_path(p,Platform::Unix).is_ok()
}
fn key_path(root:&Path,p:&[u8])->Result<PathBuf>{if !path_ok(p){return Err(unsupported());}Ok(root.join(std::str::from_utf8(p).map_err(|_|unsupported())?))}
fn index_parse(raw:&[u8],len:usize)->Result<Index>{
    let mut index=Index::new();
    if raw.is_empty(){return Ok(index);}
    for row in raw.strip_suffix(&[0]).ok_or_else(failed)?.split(|b|*b==0){
        let tab=row.iter().position(|b|*b==b'\t').ok_or_else(failed)?;
        let f=std::str::from_utf8(&row[..tab]).map_err(|_|unsupported())?.split_ascii_whitespace().collect::<Vec<_>>();
        let p=&row[tab+1..];if f.len()!=3||f[2]!="0"||!path_ok(p)||!is_oid(f[1],len)||f[1].bytes().all(|b|b==b'0'){return Err(unsupported());}
        let mode=match f[0]{"100644"=>0o100644,"100755"=>0o100755,_=>return Err(unsupported())};
        if index.len()>=PATHS||index.insert(p.to_vec(),(mode,f[1].into())).is_some(){return Err(limited());}
    }Ok(index)
}
fn put(objects:&mut BTreeMap<Vec<u8>,Vec<u8>>,bytes:Vec<u8>)->Result<ContentRef>{
    let r=reference(&bytes);objects.entry(r.digest.clone()).or_insert(bytes);
    if objects.values().map(Vec::len).sum::<usize>()>BYTES*4{return Err(limited());}Ok(r)
}
fn fs_mode(path:&Path)->Result<u32>{
    #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;Ok(std::fs::symlink_metadata(path).map_err(|_|failed())?.permissions().mode()&0o7777)}
    #[cfg(not(unix))]{let _=path;Err(unsupported())}
}
fn private_files(dir:&Path)->Result<BTreeMap<Vec<u8>,(u32,Vec<u8>)>>{
    let mut files=BTreeMap::new();let mut sum=0;
    for e in std::fs::read_dir(dir).map_err(|_|failed())?{
        let e=e.map_err(|_|failed())?;let name=e.file_name();if name==".git"{continue;}
        let key=name.to_str().ok_or_else(unsupported)?.as_bytes().to_vec();
        if !path_ok(&key)||!e.file_type().map_err(|_|failed())?.is_file()||files.len()>=PATHS{return Err(unsupported());}
        let md=e.metadata().map_err(|_|failed())?;if md.len()>crate::backup_manifest::BLOB_MAX{return Err(limited());}
        let b=std::fs::read(e.path()).map_err(|_|failed())?;sum+=b.len();if sum>BYTES{return Err(limited());}
        files.insert(key,(fs_mode(&e.path())?,reference(&b).digest));
    }Ok(files)
}
impl Git{
    async fn rehearsal_index(&self,dir:&Path,len:usize,c:&Cancel)->Result<Index>{
        let raw=self.query(dir,&["ls-files","--stage","-z"],c).await?;index_parse(&raw,len)
    }
    async fn rehearsal_tree(&self,dir:&Path,oid:&str,len:usize,c:&Cancel)->Result<Index>{
        if line(&self.query(dir,&["cat-file","-t",oid],c).await?)?!="commit"{return Err(invalid());}
        let raw=self.query(dir,&["ls-tree","-r","-z","--full-tree",oid,"--"],c).await?;let mut result=Index::new();
        if raw.is_empty(){return Ok(result);}
        for row in raw.strip_suffix(&[0]).ok_or_else(failed)?.split(|b|*b==0){
            let (mode,id,path)=super::content_search::tree_entry(row,len)?;
            if !matches!(mode,0o100644|0o100755)||!path_ok(path)||result.len()>=PATHS||result.insert(path.to_vec(),(mode,id)).is_some(){return Err(unsupported());}
        }Ok(result)
    }
    async fn rehearsal_others(&self,ctx:&Context,c:&Cancel)->Result<BTreeSet<Vec<u8>>>{
        // No excludes: include ignored untracked files that a hard reset
        // might overwrite. Never fall back to a partial inventory.
        let raw=self.query(&ctx.cwd,&["ls-files","--others","-z"],c).await?;let mut out=BTreeSet::new();
        if !raw.is_empty(){for p in raw.strip_suffix(&[0]).ok_or_else(failed)?.split(|b|*b==0){
            if !path_ok(p)||out.len()>=PATHS||!out.insert(p.to_vec()){return Err(unsupported());}
        }}Ok(out)
    }
    pub(super) async fn restore_rehearsal(&self,dir:&Path,archive:&mut Archive<std::fs::File>,c:&Cancel)->Result<bool>{
        Box::pin(self.restore_rehearsal_refs(dir,archive,None,c)).await
    }
    // Dedicated ref-only rename proof path. Generic backup restoration still
    // accepts exactly its original one ref (or detached HEAD) only.
    pub(super) async fn restore_rehearsal_refs(&self,dir:&Path,archive:&mut Archive<std::fs::File>,extra_old:Option<&str>,c:&Cancel)->Result<bool>{Box::pin(self.restore_rehearsal_scope(dir,archive,extra_old,None,c)).await}
    pub(super) async fn restore_rehearsal_detached(&self,dir:&Path,archive:&mut Archive<std::fs::File>,main:Option<&str>,c:&Cancel)->Result<bool>{if !archive.manifest().head_ref.is_empty()||archive.manifest().head_oid!=archive.manifest().target_oid{return Err(unsupported());}Box::pin(self.restore_rehearsal_scope(dir,archive,None,main,c)).await}
    async fn restore_rehearsal_scope(&self,dir:&Path,archive:&mut Archive<std::fs::File>,extra_old:Option<&str>,detached_main:Option<&str>,c:&Cancel)->Result<bool>{
        let m=archive.manifest().clone();
        let (format,len)=match m.object_format(){ObjectFormat::Sha1=>("sha1",40),ObjectFormat::Sha256=>("sha256",64),_=>return Err(unsupported())};
        let head=std::str::from_utf8(&m.head_oid).map_err(|_|failed())?;
        let target=std::str::from_utf8(&m.target_oid).map_err(|_|failed())?;
        let head_ref=std::str::from_utf8(&m.head_ref).map_err(|_|failed())?;
        let mut expected_refs=if head_ref.is_empty(){vec![]}else{vec![RefState{name:m.head_ref.clone(),oid:m.head_oid.clone()}]};
        let extra=if let Some(main)=detached_main{if extra_old.is_some()||!head_ref.is_empty()||head!=target||main==head||!is_oid(main,len){return Err(unsupported());}let full="refs/heads/main".to_owned();expected_refs.push(RefState{name:full.as_bytes().to_vec(),oid:main.as_bytes().to_vec()});Some((full,main.to_owned()))}else if let Some(old)=extra_old{if head_ref!="refs/heads/main"||target!=head||old.is_empty()||old.len()>80||old.eq_ignore_ascii_case("main")||old.eq_ignore_ascii_case("HEAD")||old.starts_with(['.','-'])||old.ends_with('.')||old.contains("..")||old.to_ascii_lowercase().ends_with(".lock")||!old.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b)){return Err(unsupported());}let full=format!("refs/heads/{old}");expected_refs.push(RefState{name:full.as_bytes().to_vec(),oid:m.head_oid.clone()});expected_refs.sort_by(|a,b|a.name.cmp(&b.name));Some((full,head.to_owned()))}else{None};
        let paths=m.index.iter().map(|e|e.path_key.clone()).chain(m.worktree.iter().map(|e|e.path_key.clone())).collect::<BTreeSet<_>>();
        if m.version!=1||m.platform()!=Platform::Unix||m.refs!=expected_refs||!is_oid(head,len)||!is_oid(target,len)||
            paths.len()>PATHS||paths.iter().any(|p|!path_ok(p))||paths.iter().map(|p|p.to_ascii_lowercase()).collect::<BTreeSet<_>>().len()!=paths.len()||
            m.index.iter().any(|e|!matches!(e.mode,0o100644|0o100755))||m.worktree.iter().any(|e|e.kind()!=EntryKind::Regular)||
            archive.initial_report().total_bytes>32*1024*1024||m.bundle.as_ref().is_none_or(|b|b.length>16*1024*1024){return Err(unsupported());}
        std::fs::create_dir(dir).map_err(|_|failed())?;
        self.query(dir,&["init","--template=","--initial-branch=private-rehearsal",&format!("--object-format={format}"),"."],c).await?;
        let bundle=dir.parent().ok_or_else(failed)?.join(format!("{}.bundle",dir.file_name().and_then(|x|x.to_str()).ok_or_else(failed)?));
        let mut f=std::fs::OpenOptions::new().create_new(true).write(true).open(&bundle).map_err(|_|failed())?;
        archive.copy_to(m.bundle.as_ref().ok_or_else(failed)?,&mut f,||*c.borrow()).map_err(|_|failed())?;f.sync_all().map_err(|_|failed())?;drop(f);
        let bundle=bundle.to_str().ok_or_else(unsupported)?;
        let refs=self.query(dir,&["bundle","list-heads",bundle],c).await?;
        let found=std::str::from_utf8(&refs).map_err(|_|failed())?.lines().collect::<BTreeSet<_>>();
        let head_line=format!("{head} refs/heads/gd-backup-head");let target_line=format!("{target} refs/heads/gd-backup-target");
        if found!=BTreeSet::from([head_line.as_str(),target_line.as_str()]){return Err(unsupported());}
        self.query(dir,&["bundle","verify",bundle],c).await?;
        let args=["bundle","unbundle",bundle].map(str::to_owned);
        let (code,_)=Box::pin(self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(30),true,Some(&dir.join(".git")),OUTPUT_LIMIT)).await?;
        if code!=Some(0){return Err(failed());}
        let stats=self.query(dir,&["count-objects","-v"],c).await?;
        let stats=std::str::from_utf8(&stats).map_err(|_|failed())?;
        let get=|key:&str|stats.lines().find_map(|l|l.strip_prefix(key)).and_then(|n|n.parse::<u64>().ok()).ok_or_else(failed);
        if get("count: ")?.saturating_add(get("in-pack: ")? )>5000||get("size: ")?.saturating_add(get("size-pack: ")? )>64*1024{return Err(limited());}
        if head_ref.is_empty(){self.query(dir,&["update-ref","--no-deref","HEAD",head],c).await?;}
        else{
            if !head_ref.starts_with("refs/heads/"){return Err(unsupported());}
            self.query(dir,&["update-ref",head_ref,head,&"0".repeat(len)],c).await?;
            self.query(dir,&["symbolic-ref","HEAD",head_ref],c).await?;
        }
        if let Some((old,oid))=&extra{if detached_main.is_some(){self.query(dir,&["merge-base","--is-ancestor",oid,head],c).await?;}self.query(dir,&["-c","core.logAllRefUpdates=false","update-ref","--no-deref",old,oid,&"0".repeat(len)],c).await?;
            let expected=expected_refs.iter().map(|r|format!("{} {}\n",String::from_utf8_lossy(&r.name),String::from_utf8_lossy(&r.oid))).collect::<String>();
            if self.query(dir,&["for-each-ref","--sort=refname","--format=%(refname) %(objectname)"],c).await?!=expected.as_bytes(){return Err(failed());}}
        if head_ref.is_empty()&&extra.is_none()&&!self.query(dir,&["for-each-ref","--format=%(refname)"],c).await?.is_empty(){return Err(failed());}
        let mut index_input=Vec::new();let mut index=Index::new();
        for e in &m.index{
            let mut bytes=vec![];archive.copy_to(e.blob.as_ref().ok_or_else(failed)?,&mut bytes,||*c.borrow()).map_err(|_|failed())?;
            let (code,raw)=self.run_input(Some(dir),&["hash-object".into(),"-w".into(),"--stdin".into()],Some(bytes),c.clone()).await?;
            let oid=std::str::from_utf8(&e.oid).map_err(|_|failed())?;
            if code!=Some(0)||line(&raw)?!=oid{return Err(failed());}
            index_input.extend(format!("{:o} {oid}\t",e.mode).as_bytes());index_input.extend(&e.path_key);index_input.push(0);
            index.insert(e.path_key.clone(),(e.mode,oid.to_string()));
        }
        if !index_input.is_empty(){let (code,_)=self.run_input(Some(dir),&["update-index".into(),"-z".into(),"--index-info".into()],Some(index_input),c.clone()).await?;if code!=Some(0){return Err(failed());}}
        let mut expected=BTreeMap::new();
        for e in &m.worktree{
            let target=key_path(dir,&e.path_key)?;let r=e.content.as_ref().ok_or_else(failed)?;
            let mut f=std::fs::OpenOptions::new().create_new(true).write(true).open(&target).map_err(|_|failed())?;
            archive.copy_to(r,&mut f,||*c.borrow()).map_err(|_|failed())?;f.sync_all().map_err(|_|failed())?;drop(f);
            #[cfg(unix)]{use std::os::unix::fs::PermissionsExt;std::fs::set_permissions(&target,std::fs::Permissions::from_mode(e.mode)).map_err(|_|failed())?;}
            expected.insert(e.path_key.clone(),(e.mode,r.digest.clone()));
        }
        self.verify_private_rehearsal_head(dir,head,head_ref,c).await?;
        if self.rehearsal_index(dir,len,c).await?!=index||private_files(dir)?!=expected{return Err(failed());}
        // Explicit independence: no alternate object mapping; both original
        // history and staged blobs exist in this freshly generated repo.
        if dir.join(".git/objects/info/alternates").exists(){return Err(failed());}
        let raw_verified=if let Some(raw)=&m.raw_index{
            let raw_path=dir.join(".git/raw-index-archive");
            let mut f=std::fs::OpenOptions::new().create_new(true).write(true).open(&raw_path).map_err(|_|failed())?;
            archive.copy_to(raw,&mut f,||*c.borrow()).map_err(|_|failed())?;f.sync_all().map_err(|_|failed())?;drop(f);
            let before=std::fs::read(&raw_path).map_err(|_|failed())?;
            if reference(&before)!=*raw{return Err(failed());}
            // Read the archived physical index in a separate fixed private
            // index file; never replace the independent logical index.
            let args=["ls-files","--stage","-z"].map(str::to_owned);
            let mut command=self.command(Some(dir),&args);command.env("GIT_INDEX_FILE",&raw_path);
            let (code,bytes)=Box::pin(self.run_child(command,None,c.clone(),Duration::from_secs(10),true,None,OUTPUT_LIMIT)).await?;
            if code!=Some(0)||index_parse(&bytes,len)?!=index{return Err(failed());}
            let args=["ls-files","--debug"].map(str::to_owned);let mut command=self.command(Some(dir),&args);command.env("GIT_INDEX_FILE",&raw_path);
            let (code,debug)=Box::pin(self.run_child(command,None,c.clone(),Duration::from_secs(10),true,None,OUTPUT_LIMIT)).await?;
            let debug=std::str::from_utf8(&debug).map_err(|_|failed())?;
            let flags=debug.lines().filter_map(|row|row.rsplit_once("flags: ").map(|(_,v)|v)).collect::<Vec<_>>();
            if code!=Some(0)||flags.len()!=index.len()||flags.iter().any(|v|*v!="0")||std::fs::read(&raw_path).map_err(|_|failed())?!=before{return Err(failed());}
            true
        }else{false};
        archive.verify(||*c.borrow()).map_err(|_|failed())?;Ok(raw_verified)
    }
    async fn verify_private_rehearsal_head(&self,dir:&Path,expected:&str,head_ref:&str,c:&Cancel)->Result<()>{
        let (code,raw)=self.run_status(Some(dir),&["symbolic-ref".into(),"--quiet".into(),"HEAD".into()],c.clone()).await?;
        if head_ref.is_empty(){if code!=Some(1)||!raw.is_empty(){return Err(failed());}}
        else if code!=Some(0)||line(&raw)?!=head_ref||line(&self.query(dir,&["rev-parse","--verify",head_ref],c).await?)?!=expected{return Err(failed());}
        if line(&self.query(dir,&["rev-parse","--verify","HEAD^{commit}"],c).await?)?!=expected{return Err(failed());}Ok(())
    }
    pub async fn reset_rehearsal(&self,ctx:&Context,q:&ResetRehearsalQuery,c:Cancel)->Result<ResetRehearsalResult>{
        Box::pin(self.backup_rehearsal_inner(ctx,q,None,c)).await.map(|v|v.0)
    }
    pub async fn durable_backup_export(&self,ctx:&Context,q:&DurableBackupExportQuery,c:Cancel)->Result<DurableBackupExportResult>{
        if !q.explicitly_selected||q.expected_lease.len()!=64||q.tree_id!=ctx.repo.tree_id||q.head_oid!=ctx.repo.head_oid||!is_oid(&q.target_oid,ctx.oid_len)||ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(invalid());}
        let roots=vec![ctx.cwd.clone(),PathBuf::from(&ctx.repo.git_dir),PathBuf::from(&ctx.repo.common_dir),PathBuf::from(&ctx.repo.common_dir).join("objects")];
        let dest=Destination::prepare(&q.destination_path,&roots,&c)?;
        let capture=ResetRehearsalQuery{tree_id:q.tree_id.clone(),head_oid:q.head_oid.clone(),target_oid:q.target_oid.clone(),..Default::default()};
        Box::pin(self.backup_rehearsal_inner(ctx,&capture,Some((q,dest)),c)).await?.1.ok_or_else(failed)
    }
    pub async fn durable_backup_restore(&self,ctx:&Context,q:&DurableBackupRestoreQuery,c:Cancel)->Result<DurableBackupRestoreResult>{
        let input=q.backup.as_ref().ok_or_else(invalid)?;
        if !cfg!(unix)||!input.explicitly_selected||input.tree_id!=ctx.repo.tree_id||q.expected_manifest_digest.len()!=32||ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(invalid());}
        self.check_context(ctx,&input.tree_id,&c).await?;
        let mut selected=Selected::open(&input.archive_path,&c)?;
        let report=selected.recheck(&c)?;
        if report.manifest_digest.as_slice()!=q.expected_manifest_digest{return Err(failure(ErrorCode::StaleContext,"备份清单已改变，请重新检查"));}
        let m=selected.archive.manifest().clone();let raw=m.raw_index.as_ref().ok_or_else(unsupported)?;
        let scratch=Self::private_git_cache(ctx,None)?;let root=scratch.path().join("durable-restore-test");
        if !Box::pin(self.restore_rehearsal(&root,&mut selected.archive,&c)).await?{return Err(failed());}
        if selected.recheck(&c)?!=report||ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(failure(ErrorCode::StaleContext,"备份或已打开仓库身份已改变"));}
        self.check_context(ctx,&input.tree_id,&c).await?;
        Ok(DurableBackupRestoreResult{query:Some(q.clone()),manifest_digest:hex(&report.manifest_digest),raw_index_digest:hex(&raw.digest),raw_index_verified:true,logical_restore_verified:true,head_oid:std::str::from_utf8(&m.head_oid).map_err(|_|failed())?.into(),index_entries:m.index.len() as u32,worktree_entries:m.worktree.len() as u32})
    }
    pub async fn durable_restore_target(&self,ctx:&Context,q:&DurableRestoreTargetQuery,c:Cancel)->Result<DurableRestoreTargetResult>{
        let input=q.backup.as_ref().ok_or_else(invalid)?;
        if !q.explicitly_selected||!input.explicitly_selected||input.tree_id!=ctx.repo.tree_id||q.expected_manifest_digest.len()!=32||
            (q.execute&&q.expected_lease.len()!=64)||(!q.execute&&!q.expected_lease.is_empty())||ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(invalid());}
        self.check_context(ctx,&input.tree_id,&c).await?;
        let roots=vec![ctx.cwd.clone(),PathBuf::from(&ctx.repo.git_dir),PathBuf::from(&ctx.repo.common_dir),PathBuf::from(&ctx.repo.common_dir).join("objects")];
        // Reuse existing no-write archive/target/branch rules, then pin the
        // stricter owner-safe parent and selected archive for this workflow.
        let pre=BackupRestorePrecheckQuery{backup:Some(input.clone()),expected_manifest_digest:q.expected_manifest_digest.clone(),tree_id:input.tree_id.clone(),
            target_parent:q.target_parent.clone(),target_leaf:q.target_leaf.clone(),branch_name:q.branch_name.clone(),explicitly_selected:true};
        let prechecked=self.backup_restore_precheck(ctx,pre,c.clone()).await?;
        if prechecked.target_state!=BackupTargetState::AvailableObservation as i32||!prechecked.branch_name_eligible||prechecked.branch_collision_in_archive{
            return Err(failure(ErrorCode::Unsupported,"新恢复目录已占用、重叠或分支名冲突；未创建目录"));
        }
        let dest=DirectoryDestination::prepare(&q.target_parent,&q.target_leaf,&roots,&input.archive_path,&c)?;
        let mut selected=Selected::open(&input.archive_path,&c)?;
        let report=selected.recheck(&c)?;
        if report.manifest_digest.as_slice()!=q.expected_manifest_digest{return Err(failure(ErrorCode::StaleContext,"备份清单已改变，请重新检查"));}
        let m=selected.archive.manifest().clone();let raw=m.raw_index.as_ref().ok_or_else(unsupported)?;
        let mut lease=Sha256::new();lease.update(b"gitdock/durable-restore-target/v1");lease.update(report.manifest_digest);
        for v in [selected.identity_token(),dest.identity_token(),q.branch_name.clone(),input.tree_id.clone()]{lease.update((v.len() as u64).to_be_bytes());lease.update(v.as_bytes());}
        let lease=hex(&lease.finalize());
        if q.execute&&q.expected_lease!=lease{return Err(failure(ErrorCode::StaleContext,"恢复目录、备份文件身份或分支选择已变化，请重新核验"));}
        let scratch=Self::private_git_cache(ctx,None)?;let root=scratch.path().join("verified-new-repository");
        if !Box::pin(self.restore_rehearsal(&root,&mut selected.archive,&c)).await?{return Err(failed());}
        let len=match m.object_format(){ObjectFormat::Sha1=>40,ObjectFormat::Sha256=>64,_=>return Err(unsupported())};
        let head=std::str::from_utf8(&m.head_oid).map_err(|_|failed())?;
        let name=format!("refs/heads/{}",q.branch_name);
        self.query(&root,&["check-ref-format",&name],&c).await?;
        let index_before=self.rehearsal_index(&root,len,&c).await?;let files_before=private_files(&root)?;
        // New recovery branch points to the archived head. Preserve the old
        // archived current-branch ref too (or no old ref for detached state).
        self.query(&root,&["update-ref",&name,head,&"0".repeat(len)],&c).await?;
        self.query(&root,&["symbolic-ref","HEAD",&name],&c).await?;
        self.verify_private_rehearsal_head(&root,head,&name,&c).await?;
        if self.rehearsal_index(&root,len,&c).await?!=index_before||private_files(&root)?!=files_before||
            reference(&std::fs::read(root.join(".git/raw-index-archive")).map_err(|_|failed())?)!=*raw{return Err(failed());}
        let raw_refs=self.query(&root,&["for-each-ref","--format=%(refname)%00%(objectname)%00%(symref)"],&c).await?;
        let raw_refs=std::str::from_utf8(&raw_refs).map_err(|_|failed())?;
        let mut refs=BTreeSet::from([format!("{name}\0{head}\0")]);
        for r in &m.refs{refs.insert(format!("{}\0{}\0",std::str::from_utf8(&r.name).map_err(|_|failed())?,std::str::from_utf8(&r.oid).map_err(|_|failed())?));}
        if raw_refs.lines().map(str::to_owned).collect::<BTreeSet<_>>()!=refs{return Err(failed());}
        let expected=restore_catalog(&root,&c)?;
        if selected.recheck(&c)?!=report||ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(failure(ErrorCode::StaleContext,"备份或已打开仓库身份已改变"));}
        self.check_context(ctx,&input.tree_id,&c).await?;
        let mut result=DurableRestoreTargetResult{query:Some(q.clone()),lease,status:"ready".into(),target_path:dest.path(),manifest_digest:hex(&report.manifest_digest),
            raw_index_digest:hex(&raw.digest),head_oid:head.into(),logical_verified:true,raw_index_verified:true,archive_unchanged:true,..Default::default()};
        if q.execute{
            // Copy the complete verified private repo via anchored new-only
            // files into a fresh sibling, atomically publish a directory, and
            // byte-verify every final file. No Git runs in the user destination.
            let publication=dest.publish(&root,&expected,&c,||{
                if selected.recheck(&c)?!=report||ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(failure(ErrorCode::StaleContext,"备份或已打开仓库身份已改变"));}
                Ok(())
            })?;
            result.destination_created=publication.created;result.destination_verified=publication.verified;
            result.staging_path=publication.staging_path;
            result.staging_identity_verified=publication.staging_identity_verified;
            result.failure_phase=publication.failure_phase as i32;result.failure_relative_path=publication.failure_relative_path;
            result.archive_unchanged=selected.recheck(&c).is_ok_and(|v|v==report);
            if publication.created&&publication.verified&&!result.archive_unchanged{result.failure_phase=crate::pb::DurableRestoreFailurePhase::ArchiveRecheck as i32;}
            result.status=if !publication.created{if publication.staging_identity_verified{"partial_staging_retained"}else{"partial_staging_unverified"}}else if publication.verified&&result.archive_unchanged{"published_verified"}else{"published_unverified"}.into();
        }
        Ok(result)
    }
    async fn backup_rehearsal_inner(&self,ctx:&Context,q:&ResetRehearsalQuery,export:Option<(&DurableBackupExportQuery,Destination)>,c:Cancel)->Result<(ResetRehearsalResult,Option<DurableBackupExportResult>)>{
        if !cfg!(unix)||ctx.repo.git_dir!=ctx.repo.common_dir||!is_oid(&q.target_oid,ctx.oid_len)||q.head_oid!=ctx.repo.head_oid||q.rehearse&&q.expected_lease.len()!=64||!q.rehearse&&!q.expected_lease.is_empty(){return Err(unsupported());}
        self.reset_guard(ctx,&c).await?;self.check_context(ctx,&q.tree_id,&c).await?;super::fixed_graph::graph_layout(ctx)?;
        let cfg=Box::pin(self.draft_config(ctx,&c)).await?;
        let cap=Box::pin(self.capture_staged(ctx,&q.tree_id,c.clone())).await?;
        let private=cap.scratch.path();
        let index=self.rehearsal_index(private,ctx.oid_len,&c).await?;
        // Logical index restoration does not reconstruct intent-to-add,
        // skip-worktree, assume-unchanged or fsmonitor extension state.
        // Fail closed unless all actual index entry flags are ordinary.
        let debug=self.query(private,&["ls-files","--debug"],&c).await?;
        let debug=std::str::from_utf8(&debug).map_err(|_|unsupported())?;
        let flags=debug.lines().filter_map(|row|row.rsplit_once("flags: ").map(|(_,v)|v)).collect::<Vec<_>>();
        if flags.len()!=index.len()||flags.iter().any(|v|*v!="0"){return Err(failure(ErrorCode::Unsupported,"特殊索引标记暂不支持独立恢复预演"));}

        let current=self.rehearsal_tree(private,&q.head_oid,ctx.oid_len,&c).await?;
        let target=self.rehearsal_tree(private,&q.target_oid,ctx.oid_len,&c).await?;
        let other=self.rehearsal_others(ctx,&c).await?;
        let paths=index.keys().chain(current.keys()).chain(target.keys()).chain(other.iter()).cloned().collect::<BTreeSet<_>>();
        if paths.iter().map(|p|p.to_ascii_lowercase()).collect::<BTreeSet<_>>().len()!=paths.len()||paths.len()>PATHS||fs2::available_space(private).map_err(|_|failed())?<128*1024*1024{return Err(limited());}
        let reader=Reader::open(&ctx.cwd,Path::new(&ctx.repo.git_dir),Path::new(&ctx.repo.common_dir))?;reader.require_bound_identity(cap.identity)?;
        let mut observations=BTreeMap::<Vec<u8>,Observation>::new();let mut objects=BTreeMap::new();let mut worktree=vec![];let mut total=0usize;
        for key in &paths{
            if *c.borrow(){return Err(canceled());}
            let obs=reader.capture(key,&c)?;
            if let Body::Regular{bytes,mode,..}=&obs.body{
                let mode=mode.ok_or_else(unsupported)?;if mode>0o777{return Err(unsupported());}
                total+=bytes.len();if total>BYTES{return Err(limited());}
                worktree.push(WorktreeEntry{path_key:key.clone(),mode,kind:EntryKind::Regular as i32,content:Some(put(&mut objects,bytes.clone())?)});
            }
            observations.insert(key.clone(),obs);
        }
        let mut manifest_index=vec![];
        for (key,(mode,oid)) in &index{
            let selection::Blob::Regular{bytes,..}=Box::pin(self.preview_blob_bounded(private,*mode,oid,crate::backup_manifest::BLOB_MAX as usize,&c)).await?else{return Err(unsupported());};
            total+=bytes.len();if total>BYTES{return Err(limited());}
            manifest_index.push(IndexEntry{path_key:key.clone(),mode:*mode,oid:oid.as_bytes().to_vec(),blob:Some(put(&mut objects,bytes)?)});
        }
        let mut fingerprint=Sha256::new();for v in [q.tree_id.as_bytes(),q.head_oid.as_bytes(),q.target_oid.as_bytes(),cap.list.snapshot_id.as_bytes()]{fingerprint.update((v.len() as u64).to_be_bytes());fingerprint.update(v);}
        for (key,obs) in &observations{fingerprint.update((key.len() as u64).to_be_bytes());fingerprint.update(key);match &obs.body{Body::Missing=>fingerprint.update([0]),Body::Regular{digest,mode,identity,..}=>{fingerprint.update([1]);fingerprint.update(digest);fingerprint.update(mode.unwrap_or_default().to_be_bytes());fingerprint.update(identity.0.to_be_bytes());fingerprint.update(identity.1.to_be_bytes());}}}
        let fingerprint:[u8;32]=fingerprint.finalize().into();let lease=hex(&fingerprint);
        if (q.rehearse&&q.expected_lease!=lease)||export.as_ref().is_some_and(|(e,_)|e.expected_lease!=lease){return Err(failure(ErrorCode::StaleContext,"源文件或索引快照已变化，请重新核验"));}
        let raw_index=if export.is_some(){
            let expected=cap.digest.ok_or_else(unsupported)?;
            let raw_path=private.join("index");let md=std::fs::symlink_metadata(&raw_path).map_err(|_|failed())?;
            if !md.is_file()||md.len()>crate::backup_manifest::RAW_INDEX_MAX{return Err(unsupported());}
            let bytes=std::fs::read(&raw_path).map_err(|_|failed())?;
            if Sha256::digest(&bytes).as_slice()!=expected{return Err(failure(ErrorCode::StaleContext,"私有索引字节与观察不符"));}
            Some(put(&mut objects,bytes)?)
        }else{None};

        // Create a bounded history bundle only from synthetic PRIVATE refs
        // pointing at the exact source head and chosen target, no source refs.
        let count=line(&self.query(private,&["rev-list","--count",&q.head_oid,&q.target_oid],&c).await?)?.parse::<u32>().map_err(|_|failed())?;
        if count>500{return Err(limited());}
        let ids=self.query(private,&["rev-list","--objects","--no-object-names",&q.head_oid,&q.target_oid],&c).await?;
        let body=ids.strip_suffix(b"\n").ok_or_else(failed)?;
        let object_count=body.split(|b|*b==b'\n').count();if object_count>5000{return Err(limited());}
        if body.split(|b|*b==b'\n').any(|v|std::str::from_utf8(v).map_or(true,|s|!is_oid(s,ctx.oid_len))){return Err(failed());}
        let (code,sizes)=self.run_input(Some(private),&["cat-file".into(),"--batch-check=%(objecttype) %(objectsize)".into()],Some(ids),c.clone()).await?;
        if code!=Some(0){return Err(failed());}
        let text=std::str::from_utf8(&sizes).map_err(|_|failed())?;if text.lines().count()!=object_count{return Err(failed());}
        let mut history_bytes=0u64;for row in text.lines(){
            let (kind,n)=row.split_once(' ').ok_or_else(failed)?;let n=n.parse::<u64>().map_err(|_|failed())?;
            if !matches!(kind,"commit"|"tree"|"blob")||n>crate::backup_manifest::BLOB_MAX{return Err(limited());}
            history_bytes=history_bytes.checked_add(n).ok_or_else(limited)?;if history_bytes>32*1024*1024{return Err(limited());}
        }
        self.query(private,&["update-ref","refs/heads/gd-backup-head",&q.head_oid],&c).await?;
        self.query(private,&["update-ref","refs/heads/gd-backup-target",&q.target_oid],&c).await?;
        let bundle=private.join("history.bundle");let bpath=bundle.to_str().ok_or_else(unsupported)?;
        let args=["bundle","create",bpath,"refs/heads/gd-backup-head","refs/heads/gd-backup-target"].map(str::to_owned);
        let (code,_)=Box::pin(self.run_child(self.command(Some(private),&args),None,c.clone(),Duration::from_secs(30),true,Some(private),1024)).await?;
        if code!=Some(0)||std::fs::metadata(&bundle).map_err(|_|failed())?.len()>16*1024*1024{return Err(limited());}
        let history=put(&mut objects,std::fs::read(&bundle).map_err(|_|failed())?)?;
        let refs=if ctx.head_ref_raw.is_empty(){vec![]}else{vec![RefState{name:ctx.head_ref_raw.as_bytes().to_vec(),oid:q.head_oid.as_bytes().to_vec()}]};
        let manifest=Manifest{version:1,object_format:if ctx.oid_len==40{ObjectFormat::Sha1 as i32}else{ObjectFormat::Sha256 as i32},platform:Platform::Unix as i32,
            repository_key:Sha256::digest(q.tree_id.as_bytes()).to_vec(),plan_key:Sha256::digest(q.target_oid.as_bytes()).to_vec(),fingerprint:fingerprint.to_vec(),
            head_oid:q.head_oid.as_bytes().to_vec(),head_ref:ctx.head_ref_raw.as_bytes().to_vec(),target_oid:q.target_oid.as_bytes().to_vec(),refs,index:manifest_index,worktree,bundle:Some(history),raw_index};
        let archive_path=private.join("rehearsal.gda");let mut f=std::fs::OpenOptions::new().create_new(true).write(true).open(&archive_path).map_err(|_|failed())?;
        let report=write_archive(&mut f,&manifest,|r|objects.remove(&r.digest).map(Cursor::new).ok_or_else(||std::io::Error::other("missing content")),||*c.borrow()).map_err(|_|failed())?;
        f.sync_all().map_err(|_|failed())?;drop(f);drop(objects);
        let mut archive=Archive::open(std::fs::File::open(&archive_path).map_err(|_|failed())?,||*c.borrow()).map_err(|_|failed())?;
        if archive.initial_report()!=report{return Err(failed());}
        let restore=Self::private_git_cache(ctx,None)?;let root=restore.path().join("before");
        let raw_verified=Box::pin(self.restore_rehearsal(&root,&mut archive,&c)).await?;
        let mut result=ResetRehearsalResult{query:Some(q.clone()),lease,manifest_digest:hex(&report.manifest_digest),archive_verified:true,independent_restore_verified:true,index_entries:index.len() as u32,worktree_entries:manifest.worktree.len() as u32,..Default::default()};
        let mut after=BTreeMap::new();
        if q.rehearse{
            // Native reset in generated private repository with no alternates,
            // no user hooks, filters, nested paths, symlinks or submodules.
            self.query(&root,&["-c","core.autocrlf=false","reset","--hard",&q.target_oid],&c).await?;
            self.verify_private_rehearsal_head(&root,&q.target_oid,&ctx.head_ref_raw,&c).await?;
            if self.rehearsal_index(&root,ctx.oid_len,&c).await?!=target{return Err(failed());}
            after=private_files(&root)?;if after.keys().any(|key|!paths.contains(key)){return Err(failed());}
            for (key,(mode,oid)) in &target{
                let selection::Blob::Regular{bytes,..}=Box::pin(self.preview_blob_bounded(&root,*mode,oid,crate::backup_manifest::BLOB_MAX as usize,&c)).await?else{return Err(unsupported());};
                let actual=after.get(key).ok_or_else(failed)?;
                if actual.1!=reference(&bytes).digest||(*mode==0o100755)!=(actual.0&0o111!=0){return Err(failed());}
            }
            result.private_reset_verified=true;
            let second=restore.path().join("recovered");Box::pin(self.restore_rehearsal(&second,&mut archive,&c)).await?;result.second_restore_verified=true;
        }
        for key in paths{
            let before=match &observations[&key].body{Body::Missing=>String::new(),Body::Regular{digest,..}=>hex(digest)};
            result.paths.push(ResetRehearsalPath{path_key:key.clone(),before_index_oid:index.get(&key).map(|x|x.1.clone()).unwrap_or_default(),before_worktree_digest:before,
                target_index_oid:target.get(&key).map(|x|x.1.clone()).unwrap_or_default(),after_worktree_digest:after.get(&key).map(|x|hex(&x.1)).unwrap_or_default()});
        }
        // Independent restoration and exact fresh source observation must
        // finish before any explicitly named external backup is published.
        let check_source=||async{
            for (key,obs) in &observations{reader.recheck(key,obs,&c)?;}
            if self.rehearsal_others(ctx,&c).await?!=other{return Err(failure(ErrorCode::StaleContext,"未跟踪文件清单变化，请重新核验"));}
            self.verify_staged_capture(ctx,&cap,&c).await?;self.reset_guard(ctx,&c).await?;cfg.recheck(&c).await?;super::fixed_graph::graph_layout(ctx)?;Ok(())
        };
        check_source().await?;archive.verify(||*c.borrow()).map_err(|_|failed())?;
        let published=if let Some((request,dest))=export{
            if !raw_verified{return Err(failed());}
            let raw=manifest.raw_index.as_ref().ok_or_else(failed)?;
            let p=dest.publish(&archive_path,report,&c)?;
            // Once publication is reached the file is retained even if the
            // source changes during readback. Never claim fresh source match.
            let source_match=check_source().await.is_ok();
            Some(DurableBackupExportResult{query:Some(request.clone()),status:if p.verified{"published_verified"}else{"published_unverified"}.into(),manifest_digest:hex(&report.manifest_digest),archive_sha256:p.sha256,archive_bytes:p.bytes,raw_index_digest:hex(&raw.digest),raw_index_verified:raw_verified&&p.verified,logical_restore_verified:p.verified,source_match_at_readback:p.verified&&source_match})
        }else{None};
        Ok((result,published))
    }
}

#[cfg(all(test,target_os="linux"))]
mod partial_restore_tests{
    use super::*;
    #[tokio::test]
    async fn actual_gda_partial_restore_catalog_failure_retains_stage_and_archive_both_formats(){
        use std::{fs,process::Command};
        use crate::pb::{BackupInspectQuery,DurableRestoreFailurePhase as Phase};
        let exe=std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|d|d.join("git")).find(|p|p.is_file()).unwrap().canonicalize().unwrap();
        let fixture=|dir:&Path,args:&[&str]|{
            let mut command=Command::new(&exe);
            for (k,_) in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){command.env_remove(k);}}
            let out=command.current_dir(dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL","/dev/null").env("GIT_ATTR_NOSYSTEM","1").env("GIT_OPTIONAL_LOCKS","0").args(["-c","maintenance.auto=false","-c","gc.auto=0","-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false"]).args(args).output().unwrap();
            assert!(out.status.success(),"native fixture command failed");out.stdout
        };
        let (_tx,c)=tokio::sync::watch::channel(false);let g=Git::probe(exe.to_str().unwrap(),c.clone()).await.unwrap();
        for format in ["sha1","sha256"]{
            let source=crate::test_repository::TempDir::new().unwrap();let dir=source.path();
            fixture(dir,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
            for (key,value) in [("core.ignorecase","false"),("core.autocrlf","false"),("core.filemode","true")]{fixture(dir,&["config",key,value]);}
            fs::write(dir.join("changed"),b"target\n").unwrap();fixture(dir,&["add","changed"]);fixture(dir,&["commit","-qm","target"]);
            let target=String::from_utf8(fixture(dir,&["rev-parse","HEAD"])).unwrap().trim().to_owned();
            fs::write(dir.join("changed"),b"head\n").unwrap();fs::write(dir.join("other"),b"retained source\n").unwrap();
            fixture(dir,&["add","changed","other"]);fixture(dir,&["commit","-qm","head"]);
            fs::write(dir.join("changed"),b"staged\n").unwrap();fixture(dir,&["add","changed"]);
            fs::write(dir.join("changed"),b"live archive bytes\n").unwrap();fs::write(dir.join("untracked"),b"untracked archive bytes\n").unwrap();
            let ctx=g.open(dir.to_str().unwrap(),true,c.clone()).await.unwrap();
            let before=restore_catalog(dir,&c).unwrap();
            let q=ResetRehearsalQuery{tree_id:ctx.repo.tree_id.clone(),head_oid:ctx.repo.head_oid.clone(),target_oid:target.clone(),..Default::default()};
            let preview=g.reset_rehearsal(&ctx,&q,c.clone()).await.unwrap();assert!(preview.archive_verified&&preview.independent_restore_verified);
            let archive_parent=crate::test_repository::TempDir::new().unwrap();let arc=archive_parent.path().join("backup.gda");
            let exported=g.durable_backup_export(&ctx,&DurableBackupExportQuery{tree_id:q.tree_id.clone(),head_oid:q.head_oid.clone(),target_oid:target,expected_lease:preview.lease,destination_path:arc.to_str().unwrap().into(),explicitly_selected:true},c.clone()).await.unwrap();
            assert_eq!(exported.status,"published_verified");assert!(exported.raw_index_verified&&exported.logical_restore_verified&&exported.source_match_at_readback);
            let archive_bytes=fs::read(&arc).unwrap();assert!(archive_bytes.starts_with(b"GDBA"));
            let mut selected=Selected::open(arc.to_str().unwrap(),&c).unwrap();let report=selected.recheck(&c).unwrap();
            let scratch=Git::private_git_cache(&ctx,None).unwrap();let private=scratch.path().join("verified-partial-input");
            assert!(g.restore_rehearsal(&private,&mut selected.archive,&c).await.unwrap());
            assert_eq!(fs::read(private.join("changed")).unwrap(),b"live archive bytes\n");assert_eq!(fs::read(private.join("untracked")).unwrap(),b"untracked archive bytes\n");
            let expected=restore_catalog(&private,&c).unwrap();
            let out=crate::test_repository::TempDir::new().unwrap();let parent=out.path().canonicalize().unwrap();
            let roots=vec![ctx.cwd.clone(),PathBuf::from(&ctx.repo.git_dir),PathBuf::from(&ctx.repo.common_dir),PathBuf::from(&ctx.repo.common_dir).join("objects")];
            let dest=DirectoryDestination::prepare(parent.to_str().unwrap(),"new-restored",&roots,arc.to_str().unwrap(),&c).unwrap();
            // Independent fixture actor only: alter one verified private input
            // after capture, then exercise the real production copy/readback gate.
            fs::write(private.join("changed"),b"fixture changed after independent capture\n").unwrap();
            let called=std::cell::Cell::new(false);
            let result=dest.publish(&private,&expected,&c,||{called.set(true);Ok(())}).unwrap();
            assert!(!called.get()&&!result.created&&!result.verified&&result.staging_identity_verified);
            assert_eq!(result.failure_phase,Phase::CopiedCatalog);assert_eq!(result.failure_relative_path,"changed");
            let stage=PathBuf::from(result.staging_path);assert_eq!(stage.parent(),Some(parent.as_path()));assert!(!parent.join("new-restored").exists());
            assert_eq!(fs::read(stage.join("changed")).unwrap(),b"fixture changed after independent capture\n");assert_eq!(fs::read(stage.join("untracked")).unwrap(),b"untracked archive bytes\n");
            assert_eq!(fs::read(&arc).unwrap(),archive_bytes);assert_eq!(restore_catalog(dir,&c).unwrap(),before);
            let restored=g.durable_backup_restore(&ctx,&DurableBackupRestoreQuery{backup:Some(BackupInspectQuery{tree_id:q.tree_id.clone(),archive_path:arc.to_str().unwrap().into(),explicitly_selected:true,..Default::default()}),expected_manifest_digest:report.manifest_digest.to_vec()},c.clone()).await.unwrap();
            assert!(restored.raw_index_verified&&restored.logical_restore_verified);assert_eq!(restored.head_oid,q.head_oid);assert_eq!(restored.manifest_digest,exported.manifest_digest);
            assert_eq!(fs::read(&arc).unwrap(),archive_bytes);assert_eq!(restore_catalog(dir,&c).unwrap(),before);assert!(stage.is_dir()&&!parent.join("new-restored").exists());
        }
    }
}
