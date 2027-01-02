//! GD011: real clone from an explicitly selected immutable local branch,
//! using a native verified private bundle and a new private destination only.
use super::*;
use super::{ref_diagnostics::refs,commit_note::strict_oid,private_index_ops::safe_path};
use crate::pb::{PrivateCloneQuery,PrivateCloneResult};
use sha2::{Digest,Sha256};
use std::{collections::BTreeSet,io::Write};

fn branch_ok(s:&str)->bool{
 !s.is_empty()&&s.len()<=64&&s.as_bytes()[0].is_ascii_alphanumeric()&&s.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'-'|b'_'|b'.'))&&!s.contains("..")&&!s.ends_with('.')&&!s.ends_with(".lock")
}
fn validate_rows(raw:&[u8],len:usize)->Result<(Vec<(String,String,u64)>,u64)>{
 let mut rows=Vec::new();let mut total=0u64;let mut seen=BTreeSet::new();
 if raw.is_empty(){return Ok((rows,total))}
 for item in raw.strip_suffix(b"\0").ok_or_else(failed)?.split(|b|*b==0){
  let tab=item.iter().position(|b|*b==b'\t').ok_or_else(failed)?;let path=&item[tab+1..];safe_path(path)?;crate::backup_manifest::validate_path(path,crate::backup_manifest::Platform::Windows).map_err(|_|unsupported())?;
  let path=std::str::from_utf8(path).map_err(|_|unsupported())?;
  // Portable, narrowly scoped regular file names; no symlinks/gitlinks,
  // device names, special case-insensitive metadata or control characters.
  if path.len()>240||!path.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'/'|b'-'|b'_'|b'.'|b' '))||
   path.split('/').any(|p|p.is_empty()||p.eq_ignore_ascii_case(".git")||p.ends_with('.')||p.ends_with(' ')){return Err(unsupported())}
  if !seen.insert(path.to_ascii_lowercase())||seen.len()>128{return Err(limited())}
  let v=std::str::from_utf8(&item[..tab]).map_err(|_|failed())?.split_ascii_whitespace().collect::<Vec<_>>();
  if v.len()!=4||v[0]!="100644"||v[1]!="blob"{return Err(unsupported())}
  let id=strict_oid(v[2].as_bytes(),len)?;let size=v[3].parse::<u64>().map_err(|_|failed())?;
  if size>2*1024*1024{return Err(limited())}
  total=total.checked_add(size).ok_or_else(limited)?;if total>16*1024*1024{return Err(limited())}
  rows.push((path.to_owned(),id,size));
 }
 Ok((rows,total))
}
// This preflight is deliberately separate from the legacy clone. No Git
// child, object-view/cache allocation, write-tree, destination, cleanup or
// permission to proceed is created here. Only the exact selected loose ref
// in an opened physical files repository is read; packed/unsafe is Unknown.
fn observe_preflight(ctx:&Context,q:&PrivateCloneQuery,c:&Cancel)->Result<&'static str>{
 use crate::worktree_capture::{Reader,Body,EntryKind,dir_mount};
 use cap_fs_ext::MetadataExt as CapMetadataExt;
 super::config_overview::direct_context(ctx,&q.tree_id)?;
 let original=ctx.opened_identity.ok_or_else(unsupported)?;
 if ctx.repo.bare||ctx.repo.shallow||ctx.repo.branches_truncated||original[1]!=original[2]||original!=repository_identity(&ctx.repo)?{return Err(unsupported());}
 let head=ctx.head_ref_raw.strip_prefix("refs/heads/").filter(|v|branch_ok(v)).ok_or_else(unsupported)?;
 let root=crate::worktree_capture::open_root(Path::new(&ctx.repo.git_dir))?;
 let meta=root.dir_metadata().map_err(|_|failed())?;
 let id=(CapMetadataExt::dev(&meta),CapMetadataExt::ino(&meta));let mount=dir_mount(&root)?;
 if id!=original[1]{return Err(unsupported());}
 let reader=Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?;reader.require_fixed_root_identity(id,mount)?;
 let selected=format!("refs/heads/{}",q.branch);
 let locks=["HEAD.lock".to_owned(),"packed-refs".to_owned(),"packed-refs.lock".to_owned(),"reftable".to_owned(),
             format!("refs/heads/{head}.lock"),format!("{selected}.lock")];
 let guarded=||->Result<()>{
     for lock in &locks{if reader.observe_entry_metadata(lock.as_bytes(),c)?.kind!=EntryKind::Missing{return Err(unsupported());}}
     for name in [b"refs".as_slice(),b"refs/heads".as_slice()]{if reader.observe_entry_metadata(name,c)?.kind!=EntryKind::Directory{return Err(unsupported());}}
     Ok(())
 };
 guarded()?;
 let keys=["HEAD",ctx.head_ref_raw.as_str(),selected.as_str()];
 let observed=keys.iter().map(|name|reader.capture_merge_direct_ref(name.as_bytes(),c)).collect::<Result<Vec<_>>>()?;
 let expected_head=format!("ref: {}\n",ctx.head_ref_raw);let expected_tip=format!("{}\n",ctx.repo.head_oid);
 if !is_oid(&ctx.repo.head_oid,ctx.oid_len)||ctx.repo.head_oid.bytes().all(|b|b==b'0')||
    !matches!(&observed[0].body,Body::Regular{bytes,..} if bytes==expected_head.as_bytes())||
    !matches!(&observed[1].body,Body::Regular{bytes,..} if bytes==expected_tip.as_bytes()){return Err(unsupported());}
 let result=match &observed[2].body{
   Body::Missing=>"missing",
   Body::Regular{bytes,..} if bytes.ends_with(b"\n")&&strict_oid(&bytes[..bytes.len()-1],ctx.oid_len).is_ok()=>"present",
   _=>return Err(unsupported())
 };
 for (key,v) in keys.iter().zip(observed.iter()){if reader.capture_merge_direct_ref(key.as_bytes(),c)?!=*v{return Err(unsupported());}}
 guarded()?;reader.require_fixed_root_identity(id,mount)?;
 super::config_overview::direct_context(ctx,&q.tree_id)?;
 if original!=repository_identity(&ctx.repo)?{return Err(unsupported());}
 if *c.borrow(){return Err(canceled());}
 Ok(result)
}
fn private_clone_preflight(ctx:&Context,q:&PrivateCloneQuery,c:&Cancel,request:u64,generation:u64)->Failure{
 use crate::pb::PrivateClonePreflightReceipt;
 if !q.preflight_only||q.confirm_private||q.network||q.recurse_submodules||!branch_ok(&q.branch)||q.tree_id!=ctx.repo.tree_id||request==0||generation==0{return invalid();}
 let (mut failure,observed)=match observe_preflight(ctx,q,c){
   Ok("missing")=>(failure(ErrorCode::StaleContext,"本次只读分支预检未观察到所选直接引用；未启动克隆"),"missing"),
   Ok("present")=>(failure(ErrorCode::Unsupported,"本次只读分支预检观察到所选直接引用；未启动克隆"),"present"),
   Ok(_)=>(unsupported(),"unknown"),
   Err(e)=>(e,"unknown"),
 };
 failure.private_clone_preflight=Some(PrivateClonePreflightReceipt{tree_id:q.tree_id.clone(),branch:q.branch.clone(),attempt_request:request,
     attempt_generation:generation,selected_direct_ref:observed.into(),native_clone_dispatched:false,private_directory_created:false});
 failure
}
impl Git{
 pub fn private_clone_preflight(&self,ctx:&Context,q:&PrivateCloneQuery,c:&Cancel,request:u64,generation:u64)->Failure{private_clone_preflight(ctx,q,c,request,generation)}
 pub async fn private_clone(&self,ctx:&Context,q:&PrivateCloneQuery,cancel:Cancel)->Result<PrivateCloneResult>{
  if q.preflight_only||!q.confirm_private||!branch_ok(&q.branch)||q.network||q.recurse_submodules{return Err(unsupported())}
  if ctx.private_exports.lock().map_err(|_|failed())?.len()>=4{return Err(limited())}
  let (snapshot,config,view)=self.revision_context(ctx,&q.tree_id,true,&cancel).await?;
  let all=refs(&snapshot,ctx.oid_len)?;let name=format!("refs/heads/{}",q.branch);
  let item=all.get(&name).filter(|v|v.state=="direct").ok_or_else(invalid)?;
  let id=strict_oid(item.oid.as_bytes(),ctx.oid_len)?;
  if self.immutable_object_type(view.path(),&id,ctx.oid_len,&cancel).await?!="commit"{return Err(unsupported())}
  let args=["ls-tree".into(),"-r".into(),"-l".into(),"-z".into(),id.clone()];
  let raw=self.run(Some(view.path()),&args,cancel.clone()).await?;let (rows,total)=validate_rows(&raw,ctx.oid_len)?;
  let root=Self::private_git_cache(ctx,None)?;let bundle=root.path().join("verified.bundle");
  let template=root.path().join("empty-template");std::fs::create_dir(&template).map_err(|_|failed())?;
  let target=root.path().join("clone");let bundlepath=history_index::git_path(&bundle)?;let targetpath=history_index::git_path(&target)?;
  let templatepath=history_index::git_path(&template)?;
  let args=["update-ref".into(),"--no-deref".into(),name.clone(),id.clone()];self.run(Some(view.path()),&args,cancel.clone()).await?;
  let args=["bundle".into(),"create".into(),"-".into(),name.clone()];
  let (code,bytes)=self.run_child(self.command(Some(view.path()),&args),None,cancel.clone(),Duration::from_secs(30),true,None,4*1024*1024).await?;
  if code!=Some(0)||bytes.is_empty(){return Err(failed())}
  let mut options=std::fs::OpenOptions::new();options.create_new(true).write(true);
  #[cfg(unix)]{use std::os::unix::fs::OpenOptionsExt;options.mode(0o600);}
  let mut file=options.open(&bundle).map_err(|_|failed())?;file.write_all(&bytes).map_err(|_|failed())?;file.sync_all().map_err(|_|failed())?;drop(file);
  let args=["bundle".into(),"verify".into(),"--quiet".into(),bundlepath.clone()];
  // Git emits the successful fixed-path verification line on stderr.
  // Accept only that known line, never arbitrary warning/output.
  let (code,_,stderr)=self.run_child_diagnostic(self.command(Some(view.path()),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT,true).await?;
  if code!=Some(0)||(!stderr.is_empty()&&stderr!=format!("{bundlepath} is okay\n").as_bytes()){return Err(failure(ErrorCode::GitFailed,"私有对象包核验未通过"))}
  let args=["bundle".into(),"list-heads".into(),bundlepath.clone()];let refs=self.run(Some(view.path()),&args,cancel.clone()).await?;
  if refs!=format!("{id} {name}\n").as_bytes(){return Err(failed())}
  let args=["-c".into(),"protocol.file.allow=always".into(),"clone".into(),"--quiet".into(),"--single-branch".into(),"--no-tags".into(),"--no-recurse-submodules".into(),format!("--template={templatepath}"),"--branch".into(),q.branch.clone(),"--".into(),bundlepath,targetpath];
  let mut command=self.command(Some(root.path()),&args);command.env("GIT_ALLOW_PROTOCOL","file");
  let (code,_)=self.run_child(command,None,cancel.clone(),Duration::from_secs(40),true,Some(root.path()),OUTPUT_LIMIT).await?;
  if code!=Some(0){return Err(failure(ErrorCode::Unsupported,"私有本地克隆未成功；未发布临时目录"))}
  let head=self.run(Some(&target),&["rev-parse".into(),"HEAD".into()],cancel.clone()).await?;
  let branch=self.run(Some(&target),&["symbolic-ref".into(),"HEAD".into()],cancel.clone()).await?;
  if head!=format!("{id}\n").as_bytes()||branch!=format!("{name}\n").as_bytes(){return Err(failed())}
  let tree=self.run(Some(view.path()),&["rev-parse".into(),format!("{id}^{{tree}}")],cancel.clone()).await?;
  let observed=self.run(Some(&target),&["write-tree".into()],cancel.clone()).await?;if tree!=observed{return Err(failed())}
  let format=self.run(Some(&target),&["rev-parse".into(),"--show-object-format".into()],cancel.clone()).await?;
  if format!=format!("{}\n",ctx.repo.object_format).as_bytes(){return Err(failed())}
  for (path,oid,size) in &rows{
   if *cancel.borrow(){return Err(canceled())}
   let pathbuf=target.join(path);let md=std::fs::symlink_metadata(&pathbuf).map_err(|_|failed())?;
   if !md.is_file()||md.len()!=*size||!pathbuf.canonicalize().map_err(|_|failed())?.starts_with(&target){return Err(failed())}
   let args=["hash-object".into(),"--no-filters".into(),"--".into(),path.clone()];
   if self.run(Some(&target),&args,cancel.clone()).await?!=format!("{oid}\n").as_bytes(){return Err(failed())}
  }
  self.revision_recheck(ctx,&q.tree_id,true,&snapshot,&config,&cancel).await?;
  if *cancel.borrow(){return Err(canceled())}
  let out=PrivateCloneResult{tree_id:q.tree_id.clone(),branch:q.branch.clone(),commit_oid:id,tree_oid:line(&tree)?.into(),object_format:ctx.repo.object_format.clone(),
       output_path:path_string(&target)?,file_count:rows.len() as u32,file_bytes:total,verified:true,private_only:true,
       bundle_sha256:Sha256::digest(&bytes).iter().map(|b|format!("{b:02x}")).collect(),..Default::default()};
  let mut retained=ctx.private_exports.lock().map_err(|_|failed())?;if retained.len()>=4{return Err(limited())}retained.push(root);Ok(out)
 }
}
