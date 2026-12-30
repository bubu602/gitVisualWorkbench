//! Bounded one-tip history stream export and strict compatible-stream
//! preflight. No fast-import features that can read/write external mark
//! files, configure commands, change arbitrary refs or publish source data.
use super::*;
use super::maintenance::{snapshot,hex};
use super::storage_pack::sha256;
use crate::pb::{StorageStreamQuery,StorageStreamInput,StorageStreamResult,StorageStreamImportResult,StorageStreamPublishQuery,StorageStreamPublishResult};
use std::collections::BTreeSet;
const STREAM_CAP:usize=384*1024;
const COMMAND_CAP:usize=40000;
const MARK_CAP:u32=20000;
struct Shape{target:String,commits:u32,blobs:u32}
pub(super) struct StreamExportPlan{generation:u64,token:Vec<u8>,bytes:Vec<u8>,object_digest:[u8;32],roots:super::maintenance_integrity::Roots,identity:[(u64,u64);3]}
impl Context{pub fn discard_storage_stream_export(&mut self){self.storage_stream_export=None;}}
fn source_match(ctx:&Context,p:&StreamExportPlan,c:&Cancel)->Result<()>{
    if *c.borrow(){return Err(canceled());}
    if ctx.opened_identity!=Some(p.identity)||preview_context_identity(ctx)?!=p.identity||super::maintenance_integrity::capture_roots(ctx,&ctx.repo.tree_id,true,c)?!=p.roots||super::storage_diagnostics::files_digest(&snapshot(ctx,&ctx.repo.tree_id,c,None)?)!=p.object_digest{return Err(failure(ErrorCode::StaleContext,"历史流源仓库或对象快照已变化；重新生成"));}
    Ok(())
}
struct Readback{target:String,tip:String,commits:u32,blobs:u32}

fn safe_target(raw:&[u8])->Result<String>{
    if raw==b"refs/heads/gitdock-export"{return Ok("refs/heads/gitdock-export".into());}
    let s=std::str::from_utf8(raw).map_err(|_|unsupported())?;
    let n=s.strip_prefix("refs/heads/ref").ok_or_else(unsupported)?;
    if n.is_empty()||n.len()>4||!n.bytes().all(|b|b.is_ascii_digit()){return Err(unsupported());}
    Ok(s.into())
}
fn mark(raw:&[u8])->Result<u32>{
    let n=raw.strip_prefix(b":").ok_or_else(unsupported)?;
    if n.is_empty()||n.len()>5||!n.iter().all(u8::is_ascii_digit){return Err(unsupported());}
    let n=std::str::from_utf8(n).map_err(|_|unsupported())?.parse::<u32>().map_err(|_|unsupported())?;
    if n==0||n>MARK_CAP{return Err(limited());}Ok(n)
}
fn safe_tree_path(raw:&[u8])->bool{
    !raw.is_empty()&&raw.len()<=4096&&!raw.starts_with(b"/")&&!raw.starts_with(b"../")&&!raw.iter().any(|b|*b==0||*b<32)
}
// Parse exact data lengths, not line-search across binary blob contents.
// Only the subset emitted by our one-tip fast-export is imported privately.
fn shape(raw:&[u8],oid_len:usize)->Result<Shape>{
    if raw.is_empty()||raw.len()>STREAM_CAP{return Err(limited());}
    let mut at=0usize;let mut commands=0;let mut feature=false;let mut done=false;let mut target=None;
    let mut commits=0u32;let mut blobs=0u32;let mut marks=BTreeSet::new();
    while at<raw.len(){
        let end=raw[at..].iter().position(|b|*b==b'\n').ok_or_else(unsupported)?+at;
        let line=&raw[at..end];at=end+1;
        if line.is_empty(){continue;}
        commands+=1;if commands>COMMAND_CAP{return Err(limited());}
        if done{return Err(unsupported());}
        if !feature{
            if line!=b"feature done"{return Err(unsupported());}
            feature=true;continue;
        }
        if line==b"done"{done=true;continue;}
        if line==b"blob"{blobs+=1;if blobs>MARK_CAP{return Err(limited());}continue;}
        if line==b"deleteall"{continue;}
        if let Some(name)=line.strip_prefix(b"commit ").or_else(||line.strip_prefix(b"reset ")){
            let name=safe_target(name)?;
            if target.as_ref().is_some_and(|old|old!=&name){return Err(unsupported());}
            target=Some(name);if line.starts_with(b"commit "){commits+=1;if commits>5000{return Err(limited());}}continue;
        }
        if let Some(m)=line.strip_prefix(b"mark "){if !marks.insert(mark(m)?){return Err(unsupported());}continue;}
        if let Some(m)=line.strip_prefix(b"from ").or_else(||line.strip_prefix(b"merge ")){
            if !marks.contains(&mark(m)?){return Err(unsupported());}continue;
        }
        if let Some(value)=line.strip_prefix(b"data "){
            if value.is_empty()||value.len()>6||!value.iter().all(u8::is_ascii_digit){return Err(unsupported());}
            let size=std::str::from_utf8(value).map_err(|_|unsupported())?.parse::<usize>().map_err(|_|unsupported())?;
            at=at.checked_add(size).filter(|n|*n<=raw.len()).ok_or_else(unsupported)?;
            if raw.get(at)==Some(&b'\n'){at+=1;}continue;
        }
        if let Some(value)=line.strip_prefix(b"author ").or_else(||line.strip_prefix(b"committer ")).or_else(||line.strip_prefix(b"encoding ")){
            if value.is_empty()||value.len()>4096||value.contains(&0)||value.contains(&b'\r'){return Err(unsupported());}continue;
        }
        if let Some(value)=line.strip_prefix(b"M "){
            let mut cols=value.splitn(3,|b|*b==b' ');
            let mode=cols.next().ok_or_else(unsupported)?;let reference=cols.next().ok_or_else(unsupported)?;let path=cols.next().ok_or_else(unsupported)?;
            if !matches!(mode,b"100644"|b"100755"|b"120000"|b"160000")||!safe_tree_path(path){return Err(unsupported());}
            if mode==b"160000"{
                let oid=std::str::from_utf8(reference).map_err(|_|unsupported())?;
                if !hex(oid,oid_len){return Err(unsupported());}
            }else if !marks.contains(&mark(reference)?){return Err(unsupported());}
            continue;
        }
        if let Some(path)=line.strip_prefix(b"D "){if !safe_tree_path(path){return Err(unsupported());}continue;}
        // Unknown features/options, arbitrary refs, tags/notes, external mark
        // import/export, inline data instructions, progress/checkpoints,
        // ls/cat-blob/get-mark and every other unsupported command fail closed.
        return Err(unsupported());
    }
    if !feature||!done||commits==0{return Err(unsupported());}
    Ok(Shape{target:target.ok_or_else(unsupported)?,commits,blobs})
}
impl Git{
    async fn stream_readback(&self,ctx:&Context,raw:&[u8],cancel:&Cancel)->Result<Readback>{
        let parsed=shape(raw,ctx.oid_len)?;
        let scratch=self.storage_scratch(ctx,cancel).await?;let path=scratch.path();
        let args=vec!["fast-import".into(),"--done".into(),"--quiet".into()];
        let (code,_)=self.run_child(self.command(Some(path),&args),Some(raw.to_vec()),cancel.clone(),Duration::from_secs(20),true,Some(path),OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failure(ErrorCode::GitFailed,"独立空目标历史流预检失败；未导入当前仓库"));}
        let refs=self.query(path,&["show-ref","--heads"],cancel).await?;
        let line_refs=line(&refs)?;let cols=line_refs.split_ascii_whitespace().collect::<Vec<_>>();
        if cols.len()!=2||!hex(cols[0],ctx.oid_len)||cols[1]!=parsed.target{return Err(failed());}
        let tip=cols[0].to_owned();
        let count=self.query(path,&["rev-list","--count",&tip],cancel).await?;
        let count=line(&count)?.parse::<u32>().map_err(|_|failed())?;
        if count==0||count>parsed.commits{return Err(failed());}
        self.storage_bound_objects(ctx,path,cancel).await?;
        Ok(Readback{target:parsed.target,tip,commits:count,blobs:parsed.blobs})
    }
    pub async fn storage_stream(&self,ctx:&mut Context,q:&StorageStreamQuery,generation:u64,cancel:Cancel)->Result<StorageStreamResult>{
        ctx.storage_stream_export=None;
        if !hex(&q.commit_oid,ctx.oid_len){return Err(invalid());}
        #[cfg(target_os="linux")]
        let roots=super::maintenance_integrity::capture_roots(ctx,&q.tree_id,true,&cancel)?;
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;let path=scratch.path();
        self.storage_bound_objects(ctx,path,&cancel).await?;
        if self.immutable_object_type(path,&q.commit_oid,ctx.oid_len,&cancel).await?!="commit"{return Err(invalid());}
        std::fs::write(path.join("refs/heads/gitdock-export"),format!("{}\n",q.commit_oid)).map_err(|_|failed())?;
        let mut args=vec!["fast-export".into(),"--use-done-feature".into(),"--signed-tags=strip".into()];
        if q.anonymize{args.push("--anonymize".into());}
        args.push("refs/heads/gitdock-export".into());
        let (code,stream)=self.run_child(self.command(Some(path),&args),None,cancel.clone(),Duration::from_secs(20),true,None,STREAM_CAP).await?;
        if code!=Some(0){return Err(failure(ErrorCode::GitFailed,"历史流未完整生成；未公布文件"));}
        let verified=self.stream_readback(ctx,&stream,&cancel).await?;
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files{return Err(failure(ErrorCode::StaleContext,"源对象变化，旧导出流失效"));}
        let mut result=StorageStreamResult{tree_id:q.tree_id.clone(),commit_oid:q.commit_oid.clone(),anonymize:q.anonymize,
            sha256:sha256(&stream),stream,synthetic_ref:verified.target,private_tip:verified.tip,commits:verified.commits,blobs:verified.blobs,..Default::default()};
        #[cfg(target_os="linux")]
        if let Some(identity)=ctx.opened_identity{
            if super::maintenance_integrity::capture_roots(ctx,&q.tree_id,true,&cancel)?!=roots{return Err(failure(ErrorCode::StaleContext,"源引用变化，旧导出流失效"));}
            use std::io::Read;
            let mut token=vec![0;32];std::fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut token)).map_err(|_|failed())?;
            let p=StreamExportPlan{generation,token:token.clone(),bytes:result.stream.clone(),object_digest:super::storage_diagnostics::files_digest(&files),roots,identity};
            source_match(ctx,&p,&cancel)?;ctx.storage_stream_export=Some(Arc::new(p));result.export_plan_id=token;
        }
        Ok(result)
    }
    pub async fn storage_stream_publish(&self,ctx:&mut Context,q:&StorageStreamPublishQuery,generation:u64,c:Cancel)->Result<StorageStreamPublishResult>{
        let p=ctx.storage_stream_export.take().ok_or_else(||failure(ErrorCode::StaleContext,"历史流计划已消费或失效；重新生成"))?;
        if !q.explicitly_publish_local||q.tree_id!=ctx.repo.tree_id||p.token!=q.export_plan_id||p.generation.checked_add(1)!=Some(generation)||sha256(&p.bytes)!=q.expected_sha256||p.bytes.len()as u64!=q.expected_bytes{return Err(failure(ErrorCode::StaleContext,"历史流授权或候选摘要不匹配；未公布文件"));}
        source_match(ctx,&p,&c)?;
        let roots=[PathBuf::from(&ctx.repo.root),PathBuf::from(&ctx.repo.git_dir),PathBuf::from(&ctx.repo.common_dir)];
        let dest=crate::backup_destination::Destination::prepare_stream(&q.destination_path,&roots,&c)?;
        let scratch=Self::private_git_cache(ctx,None)?;let private=scratch.path().join("verified.stream");
        use std::io::Write;
        std::fs::OpenOptions::new().write(true).create_new(true).open(&private).and_then(|mut f|{f.write_all(&p.bytes)?;f.sync_all()}).map_err(|_|failure(ErrorCode::GitFailed,"私有流候选写入失败；未公布迁移源"))?;
        let receipt=dest.publish_stream(&private,&p.bytes,&c,||source_match(ctx,&p,&c))?;
        let source_ok=source_match(ctx,&p,&watch::channel(false).1).is_ok();
        Ok(StorageStreamPublishResult{tree_id:q.tree_id.clone(),export_plan_id:q.export_plan_id.clone(),sha256:receipt.sha256,bytes:receipt.bytes,destination_created:true,published_verified:receipt.verified&&source_ok,source_snapshot_rechecked:source_ok})
    }
    pub async fn storage_stream_import(&self,ctx:&Context,q:&StorageStreamInput,cancel:Cancel)->Result<StorageStreamImportResult>{
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        let checked=self.stream_readback(ctx,&q.stream,&cancel).await?;
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        Ok(StorageStreamImportResult{tree_id:q.tree_id.clone(),sha256:sha256(&q.stream),synthetic_ref:checked.target,private_tip:checked.tip,
            commits:checked.commits,blobs:checked.blobs,verified:true})
    }
}
