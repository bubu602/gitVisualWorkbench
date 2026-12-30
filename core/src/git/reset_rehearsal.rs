//! Bounded, deliberately narrow root-file Unix backup/reset rehearsal. A GDBA
//! stream is independently reopened and reconstructed; all writes target fresh
//! private leases. Not durable production backup or write authorization.
use super::*;
use crate::{backup_archive::{Archive,write_archive},backup_manifest::{Manifest,ContentRef,EntryKind,IndexEntry,WorktreeEntry,RefState,ObjectFormat,Platform},worktree_capture::{Reader,Body,Observation},pb::{ResetRehearsalQuery,ResetRehearsalResult,ResetRehearsalPath}};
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
    async fn restore_rehearsal(&self,ctx:&Context,dir:&Path,archive:&mut Archive<std::fs::File>,c:&Cancel)->Result<()>{
        let m=archive.manifest().clone();std::fs::create_dir(dir).map_err(|_|failed())?;
        self.query(dir,&["init","--template=","--initial-branch=private-rehearsal",&format!("--object-format={}",ctx.repo.object_format),"."],c).await?;
        let bundle=dir.parent().ok_or_else(failed)?.join(format!("{}.bundle",dir.file_name().and_then(|x|x.to_str()).ok_or_else(failed)?));
        let mut f=std::fs::OpenOptions::new().create_new(true).write(true).open(&bundle).map_err(|_|failed())?;
        archive.copy_to(m.bundle.as_ref().ok_or_else(failed)?,&mut f,||*c.borrow()).map_err(|_|failed())?;f.sync_all().map_err(|_|failed())?;drop(f);
        let bundle=bundle.to_str().ok_or_else(unsupported)?;
        self.query(dir,&["bundle","verify",bundle],c).await?;self.query(dir,&["bundle","unbundle",bundle],c).await?;
        let head=std::str::from_utf8(&m.head_oid).map_err(|_|failed())?;
        let head_ref=std::str::from_utf8(&m.head_ref).map_err(|_|failed())?;
        if head_ref.is_empty(){self.query(dir,&["update-ref","--no-deref","HEAD",head],c).await?;}
        else{
            if !head_ref.starts_with("refs/heads/"){return Err(unsupported());}
            self.query(dir,&["update-ref",head_ref,head,&"0".repeat(ctx.oid_len)],c).await?;
            self.query(dir,&["symbolic-ref","HEAD",head_ref],c).await?;
        }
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
        if self.rehearsal_index(dir,ctx.oid_len,c).await?!=index||private_files(dir)?!=expected{return Err(failed());}
        // Explicit independence: no alternate object mapping; both original
        // history and staged blobs exist in this freshly generated repo.
        if dir.join(".git/objects/info/alternates").exists(){return Err(failed());}
        archive.verify(||*c.borrow()).map_err(|_|failed())?;Ok(())
    }
    async fn verify_private_rehearsal_head(&self,dir:&Path,expected:&str,head_ref:&str,c:&Cancel)->Result<()>{
        let (code,raw)=self.run_status(Some(dir),&["symbolic-ref".into(),"--quiet".into(),"HEAD".into()],c.clone()).await?;
        if head_ref.is_empty(){if code!=Some(1)||!raw.is_empty(){return Err(failed());}}
        else if code!=Some(0)||line(&raw)?!=head_ref||line(&self.query(dir,&["rev-parse","--verify",head_ref],c).await?)?!=expected{return Err(failed());}
        if line(&self.query(dir,&["rev-parse","--verify","HEAD^{commit}"],c).await?)?!=expected{return Err(failed());}Ok(())
    }
    pub async fn reset_rehearsal(&self,ctx:&Context,q:&ResetRehearsalQuery,c:Cancel)->Result<ResetRehearsalResult>{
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
        if q.rehearse&&q.expected_lease!=lease{return Err(failure(ErrorCode::StaleContext,"源文件或索引快照已变化，请重新核验"));}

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
            head_oid:q.head_oid.as_bytes().to_vec(),head_ref:ctx.head_ref_raw.as_bytes().to_vec(),target_oid:q.target_oid.as_bytes().to_vec(),refs,index:manifest_index,worktree,bundle:Some(history)};
        let archive_path=private.join("rehearsal.gda");let mut f=std::fs::OpenOptions::new().create_new(true).write(true).open(&archive_path).map_err(|_|failed())?;
        let report=write_archive(&mut f,&manifest,|r|objects.remove(&r.digest).map(Cursor::new).ok_or_else(||std::io::Error::other("missing content")),||*c.borrow()).map_err(|_|failed())?;
        f.sync_all().map_err(|_|failed())?;drop(f);drop(objects);
        let mut archive=Archive::open(std::fs::File::open(&archive_path).map_err(|_|failed())?,||*c.borrow()).map_err(|_|failed())?;
        if archive.initial_report()!=report{return Err(failed());}
        let restore=Self::private_git_cache(ctx,None)?;let root=restore.path().join("before");
        Box::pin(self.restore_rehearsal(ctx,&root,&mut archive,&c)).await?;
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
            let second=restore.path().join("recovered");Box::pin(self.restore_rehearsal(ctx,&second,&mut archive,&c)).await?;result.second_restore_verified=true;
        }
        for key in paths{
            let before=match &observations[&key].body{Body::Missing=>String::new(),Body::Regular{digest,..}=>hex(digest)};
            result.paths.push(ResetRehearsalPath{path_key:key.clone(),before_index_oid:index.get(&key).map(|x|x.1.clone()).unwrap_or_default(),before_worktree_digest:before,
                target_index_oid:target.get(&key).map(|x|x.1.clone()).unwrap_or_default(),after_worktree_digest:after.get(&key).map(|x|hex(&x.1)).unwrap_or_default()});
        }
        // Re-observe source after every private operation. The archive is
        // deliberately ephemeral, not a durable write ticket.
        for (key,obs) in &observations{reader.recheck(key,obs,&c)?;}
        if self.rehearsal_others(ctx,&c).await?!=other{return Err(failure(ErrorCode::StaleContext,"未跟踪文件清单变化，请重新核验"));}
        self.verify_staged_capture(ctx,&cap,&c).await?;self.reset_guard(ctx,&c).await?;cfg.recheck(&c).await?;super::fixed_graph::graph_layout(ctx)?;
        archive.verify(||*c.borrow()).map_err(|_|failed())?;
        Ok(result)
    }
}
