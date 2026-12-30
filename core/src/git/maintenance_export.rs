//! Local-only diagnostic payload preparation. No raw Git diagnose/bugreport,
//! no source path, config, identity, ref name, OID, environment or credentials.
//! The core cannot receive an output filename or write a user destination.
use super::*;
use crate::pb::{MaintenanceSpaceQuery,MaintenanceSpace,MaintenanceDiagnosticArchive,MaintenanceDiagnosticEntry,MaintenanceDiagnosticPrivacy,MaintenanceIssueDraft};
use sha2::{Digest,Sha256};
const ZIP_CAP:usize=64*1024;

fn digest(raw:&[u8])->String{format!("{:x}",Sha256::digest(raw))}
fn version_number(raw:&str)->String{
    let Some(body)=raw.strip_prefix("git version ")else{return "unknown".into()};
    let Some(word)=body.split_ascii_whitespace().next()else{return "unknown".into()};
    let fields=word.split('.').take(3).collect::<Vec<_>>();
    if fields.len()<2||fields.iter().any(|s|s.is_empty()||s.len()>6||!s.bytes().all(|b|b.is_ascii_digit())){"unknown".into()}
    else{fields.join(".")}
}
fn stats_json(format:&str,git:&str,stats:Option<&MaintenanceSpace>,disk:Option<u64>)->String{
    let counts=if let Some(v)=stats{
        format!(",\n  \"loose_objects\": {},\n  \"loose_logical_bytes\": {},\n  \"packed_objects\": {},\n  \"pack_files\": {},\n  \"pack_logical_bytes\": {}",v.loose_count,v.loose_bytes,v.packed_count,v.pack_count,v.pack_bytes)
    }else{String::new()};
    let disk_field=match disk{Some(bytes)=>format!(",\n  \"observed_volume_free_bytes\": {bytes}"),None=>String::new()};
    format!("{{\n  \"schema\": 1,\n  \"mode\": \"statistics-only\",\n  \"git_version_numeric\": \"{git}\",\n  \"object_format\": \"{format}\",\n  \"platform\": \"{}\",\n  \"architecture\": \"{}\",\n  \"stats_available\": {}{counts}{disk_field}\n}}\n",std::env::consts::OS,std::env::consts::ARCH,stats.is_some())
}
// Small deterministic, store-only ZIP. Fixed filename entries; no external
// compressor, metadata, directory paths, archive comments or extra fields.
fn crc32(data:&[u8])->u32{
    let mut crc=0xffff_ffffu32;
    for b in data{crc^=u32::from(*b);for _ in 0..8{crc=(crc>>1)^(0xedb8_8320u32&(0u32.wrapping_sub(crc&1)));}}
    !crc
}
fn u16le(v:&mut Vec<u8>,n:u16){v.extend_from_slice(&n.to_le_bytes());}
fn u32le(v:&mut Vec<u8>,n:u32){v.extend_from_slice(&n.to_le_bytes());}
fn read16(raw:&[u8],at:usize)->Result<u16>{Ok(u16::from_le_bytes(raw.get(at..at+2).ok_or_else(failed)?.try_into().map_err(|_|failed())?))}
fn read32(raw:&[u8],at:usize)->Result<u32>{Ok(u32::from_le_bytes(raw.get(at..at+4).ok_or_else(failed)?.try_into().map_err(|_|failed())?))}
fn fixed_entry(name:&str)->bool{matches!(name,"summary.json"|"README.txt")}
fn zip_store(entries:&[(&str,Vec<u8>)])->Result<Vec<u8>>{zip_store_checked(entries,fixed_entry)}
pub(super) fn static_metadata_zip(refs:Vec<u8>,packs:Vec<u8>)->Result<Vec<u8>>{
    zip_store_checked(&[("info/refs",refs),("objects/info/packs",packs)],|name|matches!(name,"info/refs"|"objects/info/packs"))
}
fn zip_store_checked(entries:&[(&str,Vec<u8>)],allowed:impl Fn(&str)->bool)->Result<Vec<u8>>{
    let mut archive=Vec::new();let mut central=Vec::new();
    if entries.len()!=2{return Err(invalid());}
    for (name,data) in entries{
        if !allowed(name)||data.len()>ZIP_CAP{return Err(limited());}
        let offset=archive.len() as u32;let crc=crc32(data);let size=data.len() as u32;let n=name.len() as u16;
        u32le(&mut archive,0x04034b50);u16le(&mut archive,20);u16le(&mut archive,0);u16le(&mut archive,0);
        u16le(&mut archive,0);u16le(&mut archive,0x21);u32le(&mut archive,crc);u32le(&mut archive,size);u32le(&mut archive,size);
        u16le(&mut archive,n);u16le(&mut archive,0);archive.extend_from_slice(name.as_bytes());archive.extend_from_slice(data);
        u32le(&mut central,0x02014b50);u16le(&mut central,20);u16le(&mut central,20);u16le(&mut central,0);u16le(&mut central,0);
        u16le(&mut central,0);u16le(&mut central,0x21);u32le(&mut central,crc);u32le(&mut central,size);u32le(&mut central,size);
        u16le(&mut central,n);u16le(&mut central,0);u16le(&mut central,0);u16le(&mut central,0);u16le(&mut central,0);u32le(&mut central,0);
        u32le(&mut central,offset);central.extend_from_slice(name.as_bytes());
    }
    let offset=archive.len() as u32;let central_size=central.len() as u32;archive.extend(central);
    u32le(&mut archive,0x06054b50);u16le(&mut archive,0);u16le(&mut archive,0);
    u16le(&mut archive,entries.len() as u16);u16le(&mut archive,entries.len() as u16);u32le(&mut archive,central_size);u32le(&mut archive,offset);u16le(&mut archive,0);
    if archive.len()>ZIP_CAP{return Err(limited());}
    // Read back both directories, payloads, sizes and CRCs before publishing.
    verify_zip(&archive,entries)?;Ok(archive)
}
fn verify_zip(raw:&[u8],entries:&[(&str,Vec<u8>)])->Result<()>{
    let mut at=0usize;let mut offsets=Vec::new();
    for (name,data) in entries{
        offsets.push(at as u32);
        if read32(raw,at)?!=0x04034b50||read16(raw,at+6)?!=0||read16(raw,at+8)?!=0||read32(raw,at+14)?!=crc32(data)||
            read32(raw,at+18)?!=data.len() as u32||read32(raw,at+22)?!=data.len() as u32||read16(raw,at+26)? as usize!=name.len()||read16(raw,at+28)?!=0{
            return Err(failed());
        }
        at+=30;if raw.get(at..at+name.len())!=Some(name.as_bytes()){return Err(failed());}
        at+=name.len();if raw.get(at..at+data.len())!=Some(data.as_slice()){return Err(failed());}at+=data.len();
    }
    let start=at;
    for ((name,data),offset) in entries.iter().zip(offsets){
        if read32(raw,at)?!=0x02014b50||read16(raw,at+8)?!=0||read16(raw,at+10)?!=0||read32(raw,at+16)?!=crc32(data)||
            read32(raw,at+20)?!=data.len() as u32||read32(raw,at+24)?!=data.len() as u32||read16(raw,at+28)? as usize!=name.len()||
            read16(raw,at+30)?!=0||read16(raw,at+32)?!=0||read32(raw,at+42)?!=offset{return Err(failed());}
        at+=46;if raw.get(at..at+name.len())!=Some(name.as_bytes()){return Err(failed());}at+=name.len();
    }
    if read32(raw,at)?!=0x06054b50||read16(raw,at+4)?!=0||read16(raw,at+6)?!=0||read16(raw,at+8)? as usize!=entries.len()||
        read16(raw,at+10)? as usize!=entries.len()||read32(raw,at+12)? as usize!=at-start||read32(raw,at+16)? as usize!=start||read16(raw,at+20)?!=0||at+22!=raw.len(){return Err(failed());}
    Ok(())
}
impl Git{
    async fn report_stats(&self,ctx:&Context,q:&MaintenanceSpaceQuery,cancel:&Cancel)->Result<Option<MaintenanceSpace>>{
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        match Box::pin(self.maintenance_space(ctx,q,cancel.clone())).await{
            Ok(v)=>Ok(Some(v)),
            // A bounded diagnostics report may explicitly record statistics
            // unavailable, but never reports false zeros or stale/canceled data.
            Err(e) if matches!(e.code,k if k==ErrorCode::Unsupported as i32||k==ErrorCode::GitFailed as i32||k==ErrorCode::ResourceLimit as i32)=>Ok(None),
            Err(e)=>Err(e),
        }
    }
    pub async fn maintenance_diagnostic_archive(&self,ctx:&Context,q:&MaintenanceSpaceQuery,cancel:Cancel)->Result<MaintenanceDiagnosticArchive>{
        let stats=self.report_stats(ctx,q,&cancel).await?;
        let version=version_number(&self.version);
        let disk=fs2::available_space(Path::new(&ctx.repo.common_dir)).ok();
        let summary=stats_json(&ctx.repo.object_format,&version,stats.as_ref(),disk);
        let readme="GitDock 统计级诊断包。未包含 Git diagnose 原始输出、路径、引用、对象标识、日志、凭据或配置。库大小、可用空间、平台、架构、对象格式和数字版本仍可能识别环境；无法保证匿名化或彻底清除敏感信息。只允许保存到本机，禁止直接分享。未执行上传或分享。不可用的统计不是零。\n";
        let entries=[("summary.json",summary.into_bytes()),("README.txt",readme.as_bytes().to_vec())];
        let archive=zip_store(&entries)?;
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        if *cancel.borrow(){return Err(canceled());}
        Ok(MaintenanceDiagnosticArchive{tree_id:q.tree_id.clone(),sha256:digest(&archive),data:archive,stats_available:stats.is_some(),privacy:MaintenanceDiagnosticPrivacy::DiagnosticMetadataReviewRequired as i32,volume_free_observed:disk.is_some(),
            entries:entries.into_iter().map(|(name,data)|MaintenanceDiagnosticEntry{name:name.into(),bytes:data.len() as u32,sha256:digest(&data)}).collect()})
    }
    pub async fn maintenance_issue_draft(&self,ctx:&Context,q:&MaintenanceSpaceQuery,cancel:Cancel)->Result<MaintenanceIssueDraft>{
        let stats=self.report_stats(ctx,q,&cancel).await?;
        let summary=stats_json(&ctx.repo.object_format,&version_number(&self.version),stats.as_ref(),fs2::available_space(Path::new(&ctx.repo.common_dir)).ok());
        let text=format!("# GitDock 本地问题报告草稿\n\n## 实际现象\n请补充。\n\n## 期望结果\n请补充。\n\n## 复现步骤（Reproduction steps）\n1. \n2. \n3. \n\n## 统计级环境\n```json\n{summary}```\n\n## 附件\n未选择附件。分享前请核对草稿及附件中的隐私信息。未执行提交或上传。\n");
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        if *cancel.borrow(){return Err(canceled());}
        Ok(MaintenanceIssueDraft{tree_id:q.tree_id.clone(),sha256:digest(text.as_bytes()),text,stats_available:stats.is_some()})
    }
}
