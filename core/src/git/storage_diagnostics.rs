//! Static server metadata simulation and client-side capability discovery.
//! No source metadata/carried task history or service/network execution.
use super::*;
use super::maintenance::{snapshot,read_file,hex};
use super::maintenance_integrity::capture_roots;
use super::storage_pack::sha256;
use crate::pb::{MaintenanceSpaceQuery,StorageStaticInfo,StorageCapabilityQuery,StorageCapability,StorageComponentKind as K};
use cap_std::{ambient_authority,fs::Dir};
use std::collections::{BTreeMap,BTreeSet};

fn component(kind:K)->Result<&'static str>{
    Ok(match kind{K::FetchPack=>"fetch-pack",K::SendPack=>"send-pack",K::UploadPack=>"upload-pack",
        K::ReceivePack=>"receive-pack",K::UploadArchive=>"upload-archive",K::Daemon=>"daemon",
        K::HttpBackend=>"http-backend",K::Shell=>"shell",K::Unspecified=>return Err(invalid())})
}
impl Git{
    pub async fn storage_static_info(&self,ctx:&Context,q:&MaintenanceSpaceQuery,cancel:Cancel)->Result<StorageStaticInfo>{
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let roots=capture_roots(ctx,&q.tree_id,true,&cancel)?;
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;let path=scratch.path();
        let pack_ids=files.keys().filter_map(|n|n.strip_prefix("pack/pack-").and_then(|s|s.strip_suffix(".idx"))).collect::<Vec<_>>();
        let pack_names=files.keys().filter_map(|n|n.strip_prefix("pack/").filter(|s|s.ends_with(".pack"))).map(str::to_owned).collect::<BTreeSet<_>>();
        if pack_ids.len()!=pack_names.len()||pack_ids.len()>8{return Err(unsupported());}
        for id in &pack_ids{
            if self.verify_capture(ctx,id,path,&cancel).await?.is_none(){return Err(failure(ErrorCode::GitFailed,"归档包未通过校验，未更新静态元数据模拟"));}
        }
        // Surrogate names ensure source path/ref spellings are not used as
        // write destinations or published as static server metadata.
        let dir=path.join("refs/gitdock-static");std::fs::create_dir_all(&dir).map_err(|_|failed())?;
        let mut refs=BTreeMap::new();
        for (oid,_,_,symbolic) in roots.effective.values(){
            if *cancel.borrow(){return Err(canceled());}
            if *symbolic{continue;}
            let name=format!("refs/gitdock-static/{}",refs.len());
            std::fs::write(path.join(&name),format!("{oid}\n")).map_err(|_|failed())?;
            refs.insert(name,oid.clone());
        }
        let args=vec!["update-server-info".into()];
        let (code,_)=self.run_child(self.command(Some(path),&args),None,cancel.clone(),Duration::from_secs(15),true,Some(path),OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failure(ErrorCode::GitFailed,"独立副本静态元数据模拟未完成"));}
        let info=Dir::open_ambient_dir(path.join("info"),ambient_authority()).map_err(|_|failed())?;
        let objects=Dir::open_ambient_dir(path.join("objects/info"),ambient_authority()).map_err(|_|failed())?;
        let mut cap=OUTPUT_LIMIT as u64;
        let raw_refs=read_file(&info,"refs",&mut cap)?;let raw_packs=read_file(&objects,"packs",&mut cap)?;
        let mut observed=BTreeMap::new();let mut peeled=BTreeSet::new();
        for line in std::str::from_utf8(&raw_refs).map_err(|_|failed())?.lines(){
            let (oid,name)=line.split_once('\t').ok_or_else(failed)?;
            if !hex(oid,ctx.oid_len){return Err(failed());}
            if let Some(base)=name.strip_suffix("^{}"){
                if !refs.contains_key(base)||!peeled.insert(base){return Err(failed());}
            }else if observed.insert(name.to_owned(),oid.to_owned()).is_some(){return Err(failed());}
        }
        let mut observed_packs=BTreeSet::new();
        for line in std::str::from_utf8(&raw_packs).map_err(|_|failed())?.lines().filter(|v|!v.is_empty()){
            let name=line.strip_prefix("P ").ok_or_else(failed)?;
            if !pack_names.contains(name)||!observed_packs.insert(name.to_owned()){return Err(failed());}
        }
        if observed!=refs||observed_packs!=pack_names{return Err(failure(ErrorCode::GitFailed,"静态元数据模拟读回不完整"));}
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files||capture_roots(ctx,&q.tree_id,true,&cancel)?!=roots{return Err(failure(ErrorCode::StaleContext,"源对象或引用变化，模拟结果失效"));}
        Ok(StorageStaticInfo{tree_id:q.tree_id.clone(),verified:true,direct_refs:refs.len() as u32,packs:pack_names.len() as u32,
            info_refs_sha256:sha256(&raw_refs),info_packs_sha256:sha256(&raw_packs)})
    }
    pub async fn storage_capability(&self,ctx:&Context,q:&StorageCapabilityQuery,cancel:Cancel)->Result<StorageCapability>{
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        let kind=K::try_from(q.kind).map_err(|_|invalid())?;let command=component(kind)?;
        let scratch=Self::private_git_cache(ctx,None)?;
        let raw=self.query(scratch.path(),&["--list-cmds=builtins,main"],&cancel).await?;
        let list=std::str::from_utf8(&raw).map_err(|_|failed())?;
        let command_present=list.split_ascii_whitespace().any(|name|name==command);
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        Ok(StorageCapability{tree_id:q.tree_id.clone(),kind:q.kind,command:command.into(),checked:true,command_present,history_collected:false,git_version:self.version.clone()})
    }
}
