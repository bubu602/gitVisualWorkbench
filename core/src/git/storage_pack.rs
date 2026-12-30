//! Bounded Git object-pack export, strict pack indexing and unpack preflight.
//! Source files and all refs remain untouched; caller supplies explicit OIDs
//! or bounded user-selected pack bytes, never an arbitrary path or argument.
use super::*;
use super::maintenance::{snapshot,read_file,names,hex};
use crate::pb::{StoragePackQuery,StoragePackInput,StoragePackResult,StorageIndexResult,StorageUnpackResult};
use cap_std::{ambient_authority,fs::Dir};
use sha2::{Digest,Sha256};
use std::collections::BTreeSet;

pub(super) const PACK_CAP:usize=384*1024;
const INDEX_CAP:usize=192*1024;
const OBJECT_CAP:u32=5000;
pub(super) fn sha256(raw:&[u8])->String{format!("{:x}",Sha256::digest(raw))}
fn pack_header(raw:&[u8],oid_len:usize)->Result<u32>{
    if raw.len()<12+oid_len/2||raw.len()>PACK_CAP||!raw.starts_with(b"PACK"){return Err(invalid());}
    let version=u32::from_be_bytes(raw[4..8].try_into().map_err(|_|failed())?);
    let count=u32::from_be_bytes(raw[8..12].try_into().map_err(|_|failed())?);
    if !matches!(version,2|3)||count==0||count>OBJECT_CAP{return Err(unsupported());}
    Ok(count)
}
struct CheckedPack{pack_id:String,index:Vec<u8>,count:u32,oids:Vec<String>}
impl Git{
    pub(super) async fn storage_scratch(&self,ctx:&Context,cancel:&Cancel)->Result<cache_lease::Cache>{
        let scratch=Self::private_git_cache(ctx,None)?;let fmt=format!("--object-format={}",ctx.repo.object_format);
        self.query(scratch.path(),&["init","--bare","--template=","--initial-branch=main",&fmt,"."],cancel).await?;
        Ok(scratch)
    }
    pub(super) async fn storage_bound_objects(&self,ctx:&Context,path:&Path,cancel:&Cancel)->Result<()>{
        let raw=self.query(path,&["cat-file","--batch-all-objects","--batch-check=%(objectname) %(objecttype) %(objectsize)"],cancel).await?;
        let text=std::str::from_utf8(&raw).map_err(|_|failed())?;let mut total=0u64;let mut count=0u32;
        for line in text.lines(){
            let cols=line.split_ascii_whitespace().collect::<Vec<_>>();
            if cols.len()!=3||!hex(cols[0],ctx.oid_len)||!matches!(cols[1],"commit"|"tree"|"blob"|"tag"){return Err(failed());}
            total=total.checked_add(cols[2].parse::<u64>().map_err(|_|failed())?).ok_or_else(limited)?;count+=1;
            if total>128*1024*1024||count>OBJECT_CAP{return Err(limited());}
        }
        Ok(())
    }
    async fn storage_check_pack(&self,ctx:&Context,raw:&[u8],cancel:&Cancel)->Result<CheckedPack>{
        let count=pack_header(raw,ctx.oid_len)?;
        let scratch=self.storage_scratch(ctx,cancel).await?;let path=scratch.path();
        // No thin-pack fixing, alternate objects, source import or replace refs.
        let args=vec!["index-pack".into(),"--strict".into(),"--stdin".into()];
        let (code,out)=self.run_child(self.command(Some(path),&args),Some(raw.to_vec()),cancel.clone(),Duration::from_secs(20),true,Some(path),1024).await?;
        if code!=Some(0){return Err(failure(ErrorCode::GitFailed,"对象包严格校验失败；未发布索引或导入对象"));}
        let output=line(&out)?;let id=output.strip_prefix("pack\t").ok_or_else(failed)?;
        let trailer=raw[raw.len()-ctx.oid_len/2..].iter().map(|b|format!("{b:02x}")).collect::<String>();
        if !hex(id,ctx.oid_len)||id!=trailer{return Err(failed());}
        let dir=Dir::open_ambient_dir(path.join("objects/pack"),ambient_authority()).map_err(|_|failed())?;
        let mut budget=(PACK_CAP+INDEX_CAP) as u64;
        let pack=read_file(&dir,&format!("pack-{id}.pack"),&mut budget)?;
        let index=read_file(&dir,&format!("pack-{id}.idx"),&mut budget)?;
        if pack!=raw||index.len()>INDEX_CAP{return Err(failed());}
        let Some(rows)=self.verify_capture(ctx,id,path,cancel).await?else{return Err(failed())};
        if rows.len()!=count as usize{return Err(failed());}
        self.storage_bound_objects(ctx,path,cancel).await?;
        let oids=rows.into_iter().map(|r|r.oid).collect::<Vec<_>>();
        if oids.iter().collect::<BTreeSet<_>>().len()!=count as usize{return Err(failed());}
        Ok(CheckedPack{pack_id:id.into(),index,count,oids})
    }
    pub async fn storage_pack(&self,ctx:&Context,q:&StoragePackQuery,cancel:Cancel)->Result<StoragePackResult>{
        if q.commit_oids.is_empty()||q.commit_oids.len()>16{return Err(invalid());}
        let mut seen=BTreeSet::new();
        for oid in &q.commit_oids{if !hex(oid,ctx.oid_len)||!seen.insert(oid){return Err(invalid());}}
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;
        self.storage_bound_objects(ctx,scratch.path(),&cancel).await?;
        for oid in &q.commit_oids{
            if self.immutable_object_type(scratch.path(),oid,ctx.oid_len,&cancel).await?!="commit"{return Err(invalid());}
        }
        let args=vec!["pack-objects".into(),"--stdout".into(),"--revs".into(),"--no-progress".into()];
        let input=format!("{}\n",q.commit_oids.join("\n")).into_bytes();
        let (code,pack)=self.run_child(self.command(Some(scratch.path()),&args),Some(input),cancel.clone(),Duration::from_secs(20),true,None,PACK_CAP).await?;
        if code!=Some(0){return Err(failure(ErrorCode::GitFailed,"对象闭包打包失败；未生成可交付包"));}
        let verified=self.storage_check_pack(ctx,&pack,&cancel).await?;
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files{return Err(failure(ErrorCode::StaleContext,"源对象库已变化，旧对象包未公布"));}
        Ok(StoragePackResult{tree_id:q.tree_id.clone(),commit_oids:q.commit_oids.clone(),pack_id:verified.pack_id,objects:verified.count,
            pack_sha256:sha256(&pack),index_sha256:sha256(&verified.index),pack,index:verified.index})
    }
    pub async fn storage_index(&self,ctx:&Context,q:&StoragePackInput,cancel:Cancel)->Result<StorageIndexResult>{
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        let checked=self.storage_check_pack(ctx,&q.pack,&cancel).await?;
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        Ok(StorageIndexResult{tree_id:q.tree_id.clone(),pack_id:checked.pack_id,objects:checked.count,
            pack_sha256:sha256(&q.pack),index_sha256:sha256(&checked.index),index:checked.index})
    }
    pub async fn storage_unpack(&self,ctx:&Context,q:&StoragePackInput,cancel:Cancel)->Result<StorageUnpackResult>{
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        let checked=self.storage_check_pack(ctx,&q.pack,&cancel).await?;
        // Independently compare verified OIDs with the captured current target
        // object store. The actual dry run below still uses an empty private target.
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let target=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;
        let args=vec!["cat-file".into(),"--batch-check=%(objectname) %(objecttype) %(objectsize)".into()];
        let (code,raw)=self.run_child(self.command(Some(target.path()),&args),Some(format!("{}\n",checked.oids.join("\n")).into_bytes()),cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let text=std::str::from_utf8(&raw).map_err(|_|failed())?;
        let lines=text.lines().collect::<Vec<_>>();
        if lines.len()!=checked.oids.len(){return Err(failed());}
        let mut existing=0u32;let mut missing=0u32;
        for (line,oid) in lines.into_iter().zip(&checked.oids){
            let cols=line.split_ascii_whitespace().collect::<Vec<_>>();
            match cols.as_slice(){
                [id,"missing"] if *id==oid.as_str()=>missing+=1,
                [id,typ,size] if *id==oid.as_str()&&matches!(*typ,"commit"|"tree"|"blob"|"tag")&&size.parse::<u64>().is_ok()=>existing+=1,
                _=>return Err(failed()),
            }
        }
        // Fresh empty target: the already-verified private pack is not here,
        // so dry-run cannot be silently skipped as "already in target".
        let scratch=self.storage_scratch(ctx,&cancel).await?;let path=scratch.path();
        let args=vec!["unpack-objects".into(),"-n".into(),"--strict".into(),"-q".into()];
        let (code,_)=self.run_child(self.command(Some(path),&args),Some(q.pack.clone()),cancel.clone(),Duration::from_secs(20),true,Some(path),OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failure(ErrorCode::GitFailed,"独立解包预检未通过；未导入对象"));}
        let objects=Dir::open_ambient_dir(path.join("objects"),ambient_authority()).map_err(|_|failed())?;
        for name in names(&objects)?{if !matches!(name.as_str(),"info"|"pack"){return Err(failed());}}
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files{return Err(failure(ErrorCode::StaleContext,"目标对象库已变化，旧预检失效"));}
        Ok(StorageUnpackResult{tree_id:q.tree_id.clone(),pack_id:checked.pack_id,pack_sha256:sha256(&q.pack),objects:checked.count,verified:true,existing_objects:existing,missing_objects:missing})
    }
}
