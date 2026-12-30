//! Static server metadata simulation and client-side capability discovery.
//! No source metadata/carried task history or service/network execution.
use super::*;
use super::maintenance::{snapshot,read_file,hex};
use super::maintenance_integrity::{capture_roots,Roots};
use super::storage_pack::sha256;
use crate::pb::{MaintenanceSpaceQuery,StorageStaticInfo,StorageCapabilityQuery,StorageCapability,StorageComponentKind as K,StorageStaticExportQuery,StorageStaticExportResult};
use cap_std::{ambient_authority,fs::Dir};
use std::collections::{BTreeMap,BTreeSet};

fn component(kind:K)->Result<&'static str>{
    Ok(match kind{K::FetchPack=>"fetch-pack",K::SendPack=>"send-pack",K::UploadPack=>"upload-pack",
        K::ReceivePack=>"receive-pack",K::UploadArchive=>"upload-archive",K::Daemon=>"daemon",
        K::HttpBackend=>"http-backend",K::Shell=>"shell",K::Unspecified=>return Err(invalid())})
}
// Linux read-only procfs socket-table observation. Neither bind/connect nor
// source query; only counts for the explicitly selected port are returned.
fn socket_count(raw:&str,port:u16,addr_len:usize)->Option<u32>{
    let mut lines=raw.lines();let head=lines.next()?.split_ascii_whitespace().collect::<Vec<_>>();
    if head.len()<4||head[0]!="sl"||head[1]!="local_address"||!matches!(head[2],"rem_address"|"remote_address")||head[3]!="st"{return None;}
    let mut count=0u32;
    for line in lines{
        let mut cols=line.split_ascii_whitespace();let slot=cols.next()?;
        if !slot.ends_with(':'){return None;}
        let local=cols.next()?;let _remote=cols.next()?;let state=cols.next()?;
        let (addr,hex_port)=local.split_once(':')?;
        if addr.len()!=addr_len||!addr.bytes().all(|x|x.is_ascii_hexdigit())||hex_port.len()!=4||!hex_port.bytes().all(|x|x.is_ascii_hexdigit())||state.len()!=2||!state.bytes().all(|x|x.is_ascii_hexdigit()){return None;}
        if u16::from_str_radix(hex_port,16).ok()?==port&&state.eq_ignore_ascii_case("0A"){count=count.checked_add(1)?;}
    }Some(count)
}
#[cfg(target_os="linux")]
fn local_listeners(port:u16)->(Option<u32>,Option<u32>){
    use std::io::Read;
    fn read(path:&str,port:u16,len:usize)->Option<u32>{
        const MAX:u64=1024*1024;
        let mut bytes=Vec::new();std::fs::File::open(path).ok()?.take(MAX+1).read_to_end(&mut bytes).ok()?;
        if bytes.len()as u64>MAX||!bytes.ends_with(b"\n"){return None;}
        socket_count(std::str::from_utf8(&bytes).ok()?,port,len)
    }
    (read("/proc/net/tcp",port,8),read("/proc/net/tcp6",port,32))
}
#[cfg(not(target_os="linux"))]
fn local_listeners(_port:u16)->(Option<u32>,Option<u32>){(None,None)}

#[cfg(test)]
mod listener_tests{
    use super::socket_count;
    #[test]
    fn exact_port_and_listen_only_with_unknown_on_malformed_table(){
        let header="  sl local_address rem_address st tx_queue
";
        let data=format!("{header} 0: 0100007F:24CA 00000000:0000 0A 0
 1: 00000000:24CA 00000000:0000 01 0
 2: 00000000:24CB 00000000:0000 0A 0
");
        assert_eq!(socket_count(&data,9418,8),Some(1));assert_eq!(socket_count(&data,9419,8),Some(1));assert_eq!(socket_count(&data,9420,8),Some(0));
        assert_eq!(socket_count(&format!("{data}bad row
"),9418,8),None);assert_eq!(socket_count("not a socket table
",9418,8),None);
    }
}
// Parse both native show-ref --dereference (space) and generated info/refs
// (tab). Only exact surrogate names are legal; verify the complete peeled
// name-to-object map, not merely the presence of a suffix on a known ref.
fn static_ref_rows(raw:&[u8],separator:char,len:usize,refs:&BTreeMap<String,String>)
    ->Result<(BTreeMap<String,String>,BTreeMap<String,String>)>{
    let mut direct=BTreeMap::new();let mut peeled=BTreeMap::new();
    if !raw.is_empty()&&!raw.ends_with(b"\n"){return Err(failed());}
    for line in std::str::from_utf8(raw).map_err(|_|failed())?.lines(){
        let (oid,name)=line.split_once(separator).ok_or_else(failed)?;
        if !hex(oid,len)||oid.bytes().all(|b|b==b'0'){return Err(failed());}
        if let Some(base)=name.strip_suffix("^{}"){
            if !refs.contains_key(base)||peeled.insert(base.to_owned(),oid.to_owned()).is_some(){return Err(failed());}
        }else if !refs.contains_key(name)||direct.insert(name.to_owned(),oid.to_owned()).is_some(){return Err(failed());}
    }
    if direct!=*refs{return Err(failure(ErrorCode::GitFailed,"私有引用目录与固定映射不一致"));}
    Ok((direct,peeled))
}
pub(super) struct StaticExportPlan{
    generation:u64,token:Vec<u8>,zip:Vec<u8>,files_digest:[u8;32],roots:Roots,identity:[(u64,u64);3],
}
pub(super) fn files_digest(files:&BTreeMap<String,Vec<u8>>)->[u8;32]{
    let mut h=Sha256::new();h.update(b"gitdock-static-object-catalog-v1");
    for (name,data) in files{h.update((name.len()as u64).to_be_bytes());h.update(name.as_bytes());h.update((data.len()as u64).to_be_bytes());h.update(data);}
    h.finalize().into()
}
impl Context{
    pub fn discard_static_export(&mut self){self.static_export=None;}
}
fn static_source_match(ctx:&Context,plan:&StaticExportPlan,c:&Cancel)->Result<()>{
    if *c.borrow(){return Err(canceled());}
    if preview_context_identity(ctx)?!=plan.identity||ctx.opened_identity!=Some(plan.identity)||
       files_digest(&snapshot(ctx,&ctx.repo.tree_id,c,None)?)!=plan.files_digest||capture_roots(ctx,&ctx.repo.tree_id,true,c)?!=plan.roots{
        return Err(failure(ErrorCode::StaleContext,"对象或引用目录已变化；重新生成静态元数据复核"));
    }Ok(())
}
impl Git{
    pub async fn storage_static_info(&self,ctx:&mut Context,q:&MaintenanceSpaceQuery,generation:u64,cancel:Cancel)->Result<StorageStaticInfo>{
        ctx.static_export=None;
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
        // Obtain the actual native ref catalog, including recursive tag
        // peeling, before generating the static metadata. An absent or
        // inconsistent object is a failure; output is never read from source.
        let show_args=vec!["show-ref".into(),"--dereference".into()];
        let (catalog_code,catalog_raw)=Box::pin(self.run_status(Some(path),&show_args,cancel.clone())).await?;
        if catalog_code!=Some(0)&&!(refs.is_empty()&&catalog_code==Some(1)&&catalog_raw.is_empty()){
            return Err(failure(ErrorCode::GitFailed,"独立副本引用目录核验未通过"));
        }
        let catalog=static_ref_rows(&catalog_raw,' ',ctx.oid_len,&refs)?;
        let args=vec!["update-server-info".into()];
        let (code,_)=self.run_child(self.command(Some(path),&args),None,cancel.clone(),Duration::from_secs(15),true,Some(path),OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failure(ErrorCode::GitFailed,"独立副本静态元数据模拟未完成"));}
        let info=Dir::open_ambient_dir(path.join("info"),ambient_authority()).map_err(|_|failed())?;
        let objects=Dir::open_ambient_dir(path.join("objects/info"),ambient_authority()).map_err(|_|failed())?;
        let mut cap=OUTPUT_LIMIT as u64;
        let raw_refs=read_file(&info,"refs",&mut cap)?;let raw_packs=read_file(&objects,"packs",&mut cap)?;
        let observed=static_ref_rows(&raw_refs,'\t',ctx.oid_len,&refs)?;
        // Reread the native catalog independently after writing metadata.
        // Both exact direct refs and recursive tag target identities must match.
        let (after_code,after_raw)=Box::pin(self.run_status(Some(path),&show_args,cancel.clone())).await?;
        if after_code!=catalog_code||static_ref_rows(&after_raw,' ',ctx.oid_len,&refs)?!=catalog||observed!=catalog{
            return Err(failure(ErrorCode::GitFailed,"静态引用及剥离对象读回不完整"));
        }
        let mut observed_packs=BTreeSet::new();
        for line in std::str::from_utf8(&raw_packs).map_err(|_|failed())?.lines().filter(|v|!v.is_empty()){
            let name=line.strip_prefix("P ").ok_or_else(failed)?;
            if !pack_names.contains(name)||!observed_packs.insert(name.to_owned()){return Err(failed());}
        }
        if observed_packs!=pack_names{return Err(failure(ErrorCode::GitFailed,"静态元数据模拟读回不完整"));}
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files||capture_roots(ctx,&q.tree_id,true,&cancel)?!=roots{return Err(failure(ErrorCode::StaleContext,"源对象或引用变化，模拟结果失效"));}
        let mut result=StorageStaticInfo{tree_id:q.tree_id.clone(),verified:true,direct_refs:refs.len() as u32,packs:pack_names.len() as u32,
            info_refs_sha256:sha256(&raw_refs),info_packs_sha256:sha256(&raw_packs),peeled_refs:observed.1.len() as u32,info_refs_bytes:raw_refs.len() as u64,info_packs_bytes:raw_packs.len() as u64,independent_ref_catalog_verified:true,source_snapshot_rechecked:true,..Default::default()};
        #[cfg(target_os="linux")]
        {
            // Other platforms and over-budget ZIPs retain observation only.
            // No OID or pack names leave this validated private context until
            // the user separately selects and confirms a protected output.
            if let (Ok(zip),Some(identity))=(super::maintenance_export::static_metadata_zip(raw_refs,raw_packs),ctx.opened_identity){
                use std::io::Read;
                let mut token=vec![0u8;32];std::fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut token)).map_err(|_|failed())?;
                let plan=StaticExportPlan{generation,token:token.clone(),zip,files_digest:files_digest(&files),roots,identity};
                static_source_match(ctx,&plan,&cancel)?;
                result.export_plan_id=token;result.export_zip_sha256=sha256(&plan.zip);result.export_zip_bytes=plan.zip.len()as u64;
                ctx.static_export=Some(Arc::new(plan));
            }
        }
        Ok(result)
    }
    pub async fn storage_static_export(&self,ctx:&mut Context,q:&StorageStaticExportQuery,generation:u64,cancel:Cancel)->Result<StorageStaticExportResult>{
        let plan=ctx.static_export.take().ok_or_else(||failure(ErrorCode::StaleContext,"静态元数据复核不存在或已消费"))?;
        if !q.explicitly_publish_local||q.export_plan_id!=plan.token||q.tree_id!=ctx.repo.tree_id||plan.generation.checked_add(1)!=Some(generation)||q.expected_zip_sha256!=sha256(&plan.zip)||q.expected_zip_bytes!=plan.zip.len()as u64{
            return Err(failure(ErrorCode::StaleContext,"静态元数据输出授权不匹配；重新复核"));
        }
        static_source_match(ctx,&plan,&cancel)?;
        let roots=[PathBuf::from(&ctx.repo.root),PathBuf::from(&ctx.repo.git_dir),PathBuf::from(&ctx.repo.common_dir)];
        let dest=crate::backup_destination::Destination::prepare_static_zip(&q.destination_path,&roots,&cancel)?;
        let scratch=Self::private_git_cache(ctx,None)?;let private=scratch.path().join("static-metadata.zip");
        use std::io::Write;
        std::fs::OpenOptions::new().write(true).create_new(true).open(&private).and_then(|mut f|{f.write_all(&plan.zip)?;f.sync_all()}).map_err(|_|failed())?;
        let receipt=dest.publish_static_zip(&private,&plan.zip,&cancel,||static_source_match(ctx,&plan,&cancel))?;
        let never=watch::channel(false).1;
        let source_ok=static_source_match(ctx,&plan,&never).is_ok();
        Ok(StorageStaticExportResult{tree_id:q.tree_id.clone(),export_plan_id:q.export_plan_id.clone(),
            zip_sha256:receipt.sha256,zip_bytes:receipt.bytes,destination_created:true,
            published_verified:receipt.verified&&source_ok,source_snapshot_rechecked:source_ok})
    }
    pub async fn storage_capability(&self,ctx:&Context,q:&StorageCapabilityQuery,cancel:Cancel)->Result<StorageCapability>{
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        let kind=K::try_from(q.kind).map_err(|_|invalid())?;let command=component(kind)?;
        if q.listener_port>65535||(q.listener_port!=0&&kind!=K::Daemon){return Err(invalid());}
        let scratch=Self::private_git_cache(ctx,None)?;
        let raw=self.query(scratch.path(),&["--list-cmds=builtins,main"],&cancel).await?;
        let list=std::str::from_utf8(&raw).map_err(|_|failed())?;
        let command_present=list.split_ascii_whitespace().any(|name|name==command);
        let (ipv4,ipv6)=if q.listener_port==0{(None,None)}else{local_listeners(q.listener_port as u16)};
        if *cancel.borrow(){return Err(canceled());}
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        Ok(StorageCapability{tree_id:q.tree_id.clone(),kind:q.kind,command:command.into(),checked:true,command_present,history_collected:false,git_version:self.version.clone(),
            listener_port:q.listener_port,ipv4_observed:ipv4.is_some(),ipv6_observed:ipv6.is_some(),ipv4_listening:ipv4.unwrap_or(0),ipv6_listening:ipv6.unwrap_or(0)})
    }
}
