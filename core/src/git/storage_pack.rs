//! Bounded Git object-pack export, strict pack indexing and unpack preflight.
//! Source files and all refs remain untouched; caller supplies explicit OIDs
//! or bounded user-selected pack bytes, never an arbitrary path or argument.
use super::*;
use super::maintenance::{snapshot,read_file,names,hex};
use crate::pb::{StoragePackQuery,StoragePackInput,StoragePackResult,StoragePackInputRow,StoragePackInputState as InputState,StorageIndexResult,StorageIndexCheckState as IndexState,StorageUnpackResult,StoragePackPublishQuery,StoragePackPublishResult,StoragePackMemberReceipt,SelectedPackUnpackQuery,SelectedPackUnpackReview,SelectedPackUnpackState as SelectedState};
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
pub(super) struct PackExportPlan{generation:u64,token:Vec<u8>,pack_id:String,pack:Option<Vec<u8>>,index:Vec<u8>,input_sha:String,object_digest:Option<[u8;32]>,roots:super::maintenance_integrity::Roots,identity:[(u64,u64);3]}
impl Context{pub fn discard_storage_pack_export(&mut self){self.storage_pack_export=None;}}
fn pack_export_source(ctx:&Context,p:&PackExportPlan,c:&Cancel)->Result<()> {
    if *c.borrow(){return Err(canceled());}if ctx.opened_identity!=Some(p.identity)||preview_context_identity(ctx)?!=p.identity||super::maintenance_integrity::capture_roots(ctx,&ctx.repo.tree_id,true,c)?!=p.roots{return Err(failure(ErrorCode::StaleContext,"对象包输出的源仓库或引用快照已变化；重新核验"));}
    if let Some(digest)=p.object_digest{if super::storage_diagnostics::files_digest(&snapshot(ctx,&ctx.repo.tree_id,c,None)?)!=digest{return Err(failure(ErrorCode::StaleContext,"对象库已变化；重新生成包"));}}
    Ok(())
}
#[cfg(target_os="linux")]
fn pack_export_plan(ctx:&Context,generation:u64,id:String,pack:Option<Vec<u8>>,index:Vec<u8>,input_sha:String,object_digest:Option<[u8;32]>,c:&Cancel)->Result<PackExportPlan>{
    use std::io::Read;let identity=ctx.opened_identity.ok_or_else(unsupported)?;let mut token=vec![0;32];std::fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut token)).map_err(|_|failed())?;
    let p=PackExportPlan{generation,token,pack_id:id,pack,index,input_sha,object_digest,roots:super::maintenance_integrity::capture_roots(ctx,&ctx.repo.tree_id,true,c)?,identity};pack_export_source(ctx,&p,c)?;Ok(p)
}
fn member_receipt(name:String,p:crate::backup_destination::Published)->StoragePackMemberReceipt{StoragePackMemberReceipt{file_name:name,sha256:p.sha256,bytes:p.bytes,created:true,verified:p.verified}}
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
        Box::pin(self.storage_check_pack_detailed(ctx,raw,cancel)).await?.ok_or_else(||failure(ErrorCode::GitFailed,"对象包严格校验失败；未发布索引或导入对象"))
    }
    async fn storage_check_pack_detailed(&self,ctx:&Context,raw:&[u8],cancel:&Cancel)->Result<Option<CheckedPack>>{
        let count=pack_header(raw,ctx.oid_len)?;
        let scratch=self.storage_scratch(ctx,cancel).await?;let path=scratch.path();
        // No thin-pack fixing, alternate objects, source import or replace refs.
        let args=vec!["index-pack".into(),"--strict".into(),"--stdin".into()];
        let (code,out)=self.run_child(self.command(Some(path),&args),Some(raw.to_vec()),cancel.clone(),Duration::from_secs(20),true,Some(path),1024).await?;
        if *cancel.borrow(){return Err(canceled());}
        match code{Some(0)=>(),Some(_)=>return Ok(None),None=>return Err(failed())}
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
        Ok(Some(CheckedPack{pack_id:id.into(),index,count,oids}))
    }
    pub async fn storage_pack(&self,ctx:&mut Context,q:&StoragePackQuery,generation:u64,cancel:Cancel)->Result<StoragePackResult>{
        ctx.storage_pack_export=None;
        if q.commit_oids.is_empty()||q.commit_oids.len()>16{return Err(invalid());}
        let mut seen=BTreeSet::new();
        for oid in &q.commit_oids{if !hex(oid,ctx.oid_len)||oid.bytes().all(|b|b==b'0')||!seen.insert(oid){return Err(invalid());}}
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;
        self.storage_bound_objects(ctx,scratch.path(),&cancel).await?;
        // Read native type/missing observations for the exact full selected
        // OIDs from the bounded private snapshot. No raw error text or
        // fabricated missing object state; malformed/native failure is an error.
        let input=format!("{}\n",q.commit_oids.join("\n")).into_bytes();
        let check=vec!["cat-file".into(),"--batch-check=%(objectname) %(objecttype)".into()];
        let (code,raw)=self.run_child(self.command(Some(scratch.path()),&check),Some(input.clone()),cancel.clone(),Duration::from_secs(15),true,None,2048).await?;
        if code!=Some(0){return Err(failure(ErrorCode::GitFailed,"选定对象类型查询未完成；未生成对象包"));}
        let text=std::str::from_utf8(&raw).map_err(|_|failed())?;let mut lines=text.lines();let mut input_rows=Vec::new();let mut inputs_rejected=false;
        for oid in &q.commit_oids{
            let record=lines.next().ok_or_else(failed)?;let (observed,kind)=record.split_once(' ').ok_or_else(failed)?;
            if observed!=oid.as_str(){return Err(failed());}
            let (state,object_type)=match kind{"commit"=>(InputState::PackInputCommit,"commit"),"missing"=>(InputState::PackInputMissing,""),"tree"|"blob"|"tag"=>(InputState::PackInputNotCommit,kind),_=>return Err(failed())};
            inputs_rejected|=state!=InputState::PackInputCommit;
            input_rows.push(StoragePackInputRow{oid:oid.clone(),state:state as i32,object_type:object_type.into()});
        }
        if lines.next().is_some(){return Err(failed());}
        if inputs_rejected{
            if snapshot(ctx,&q.tree_id,&cancel,None)?!=files{return Err(failure(ErrorCode::StaleContext,"源对象库已变化，旧输入核对无效"));}
            return Ok(StoragePackResult{tree_id:q.tree_id.clone(),commit_oids:q.commit_oids.clone(),input_rows,inputs_rejected:true,source_snapshot_rechecked:true,..Default::default()});
        }
        // Preserve existing per-object immutable native check before packing.
        for oid in &q.commit_oids{
            if self.immutable_object_type(scratch.path(),oid,ctx.oid_len,&cancel).await?!="commit"{return Err(invalid());}
        }
        let args=vec!["pack-objects".into(),"--stdout".into(),"--revs".into(),"--no-progress".into()];
        let (code,pack)=self.run_child(self.command(Some(scratch.path()),&args),Some(input),cancel.clone(),Duration::from_secs(20),true,None,PACK_CAP).await?;
        if code!=Some(0){return Err(failure(ErrorCode::GitFailed,"对象闭包打包失败；未生成可交付包"));}
        let verified=self.storage_check_pack(ctx,&pack,&cancel).await?;
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files{return Err(failure(ErrorCode::StaleContext,"源对象库已变化，旧对象包未公布"));}
        let mut result=StoragePackResult{tree_id:q.tree_id.clone(),commit_oids:q.commit_oids.clone(),pack_id:verified.pack_id,objects:verified.count,
            pack_sha256:sha256(&pack),index_sha256:sha256(&verified.index),pack,index:verified.index,input_rows,source_snapshot_rechecked:true,packing_attempted:true,..Default::default()};
        #[cfg(target_os="linux")]{if let Ok(plan)=pack_export_plan(ctx,generation,result.pack_id.clone(),Some(result.pack.clone()),result.index.clone(),result.pack_sha256.clone(),Some(super::storage_diagnostics::files_digest(&files)),&cancel){result.export_plan_id=plan.token.clone();ctx.storage_pack_export=Some(Arc::new(plan));}}
        Ok(result)
    }
    pub async fn storage_index(&self,ctx:&mut Context,q:&StoragePackInput,generation:u64,cancel:Cancel)->Result<StorageIndexResult>{
        ctx.storage_pack_export=None;super::config_overview::direct_context(ctx,&q.tree_id)?;
        let raw=&q.pack;let width=ctx.oid_len/2;
        if raw.len()>PACK_CAP||!matches!(width,20|32){return Err(limited());}
        let mut result=StorageIndexResult{tree_id:q.tree_id.clone(),pack_sha256:sha256(raw),input_bytes:raw.len()as u64,..Default::default()};
        if raw.len()<12+width{result.state=IndexState::IndexInputTruncated as i32;}
        else if !raw.starts_with(b"PACK"){result.state=IndexState::IndexInputMagicInvalid as i32;}
        else{
            let version=u32::from_be_bytes(raw[4..8].try_into().map_err(|_|failed())?);
            result.declared_objects=u32::from_be_bytes(raw[8..12].try_into().map_err(|_|failed())?);
            if !matches!(version,2|3){result.state=IndexState::IndexInputVersionUnsupported as i32;}
            else if result.declared_objects==0||result.declared_objects>OBJECT_CAP{result.state=IndexState::IndexInputCountUnsupported as i32;}
            else{
                let end=raw.len()-width;result.checksum_checked=true;
                result.checksum_matches=match width{20=>crate::staged_index::index_sha1(&raw[..end]).as_slice()==&raw[end..],32=>Sha256::digest(&raw[..end]).as_slice()==&raw[end..],_=>return Err(unsupported())};
                if !result.checksum_matches{result.state=IndexState::IndexInputChecksumMismatch as i32;}
                else{
                    // The native process operates only in storage_scratch;
                    // a real nonzero strict exit never returns partial bytes.
                    result.native_strict_attempted=true;
                    if let Some(checked)=Box::pin(self.storage_check_pack_detailed(ctx,raw,&cancel)).await?{
                        result.state=IndexState::IndexInputVerified as i32;result.native_strict_verified=true;
                        result.pack_id=checked.pack_id;result.objects=checked.count;result.index_sha256=sha256(&checked.index);result.index=checked.index;
                    }else{result.state=IndexState::IndexInputNativeStrictRejected as i32;}
                }
            }
        }
        if *cancel.borrow(){return Err(canceled());}
        super::config_overview::direct_context(ctx,&q.tree_id)?;result.source_context_rechecked=true;
        if result.native_strict_verified{
            #[cfg(target_os="linux")]
            if let Ok(plan)=pack_export_plan(ctx,generation,result.pack_id.clone(),None,result.index.clone(),result.pack_sha256.clone(),None,&cancel){result.export_plan_id=plan.token.clone();ctx.storage_pack_export=Some(Arc::new(plan));}
        }
        Ok(result)
    }
    pub async fn storage_pack_publish(&self,ctx:&mut Context,q:&StoragePackPublishQuery,generation:u64,c:Cancel)->Result<StoragePackPublishResult>{
        let plan=ctx.storage_pack_export.take().ok_or_else(||failure(ErrorCode::StaleContext,"对象包输出计划不存在或已消费"))?;
        if !q.explicitly_publish_local||!(q.publish_pack||q.publish_index)||q.publish_pack&&plan.pack.is_none()||q.tree_id!=ctx.repo.tree_id||q.export_plan_id!=plan.token||q.pack_id!=plan.pack_id||plan.generation.checked_add(1)!=Some(generation)||q.expected_pack_sha256!=plan.input_sha||q.expected_index_sha256!=sha256(&plan.index)||q.expected_pack_bytes!=plan.pack.as_ref().map_or(0,|x|x.len()as u64)||q.expected_index_bytes!=plan.index.len()as u64{return Err(failure(ErrorCode::StaleContext,"对象包输出授权或候选摘要不匹配；重新核验"));}
        if q.file_id.is_empty()||q.file_id.len()>48||!q.file_id.as_bytes()[0].is_ascii_alphanumeric()||!q.file_id.bytes().all(|b|b.is_ascii_alphanumeric()||b"_-".contains(&b)){return Err(invalid());}
        pack_export_source(ctx,&plan,&c)?;
        let roots=[PathBuf::from(&ctx.repo.root),PathBuf::from(&ctx.repo.git_dir),PathBuf::from(&ctx.repo.common_dir)];let dir=Path::new(&q.destination_directory);
        let pack_name=format!("gitdock-pack-{}-{}.pack",q.file_id,plan.pack_id);let index_name=format!("gitdock-pack-{}-{}.idx",q.file_id,plan.pack_id);
        let pack_destination=if q.publish_pack{Some(crate::backup_destination::Destination::prepare_storage_artifact(dir.join(&pack_name).to_str().ok_or_else(invalid)?,&roots,&c,&plan.pack_id,false)?)}else{None};
        let index_destination=if q.publish_index{Some(crate::backup_destination::Destination::prepare_storage_artifact(dir.join(&index_name).to_str().ok_or_else(invalid)?,&roots,&c,&plan.pack_id,true)?)}else{None};
        let scratch=Self::private_git_cache(ctx,None)?;use std::io::Write;
        let write=|name:&str,data:&[u8]|->Result<PathBuf>{let path=scratch.path().join(name);std::fs::OpenOptions::new().write(true).create_new(true).open(&path).and_then(|mut f|{f.write_all(data)?;f.sync_all()}).map_err(|_|failed())?;Ok(path)};
        let pack_path=if q.publish_pack{Some(write("verified.pack",plan.pack.as_deref().ok_or_else(invalid)?)?)}else{None};let index_path=if q.publish_index{Some(write("verified.idx",&plan.index)?)}else{None};
        let mut result=StoragePackPublishResult{tree_id:q.tree_id.clone(),export_plan_id:q.export_plan_id.clone(),pack_id:q.pack_id.clone(),..Default::default()};
        if let Some(dest)=pack_destination.as_ref(){let receipt=dest.publish_storage_artifact(pack_path.as_deref().ok_or_else(invalid)?,plan.pack.as_deref().ok_or_else(invalid)?,&c,||{pack_export_source(ctx,&plan,&c)?;if let Some(other)=index_destination.as_ref(){other.recheck_storage_artifact(&c)?;}Ok(())})?;result.pack=Some(member_receipt(pack_name,receipt));}
        // If the first member exists but its readback failed, do not publish
        // a dependent index. After a first successful link, a later failure
        // is a partial outcome, never a generic clean failure or a replay.
        if result.pack.as_ref().is_none_or(|p|p.verified){if let Some(dest)=index_destination.as_ref(){
            let next=dest.publish_storage_artifact(index_path.as_deref().ok_or_else(invalid)?,&plan.index,&c,||pack_export_source(ctx,&plan,&c));
            match next{Ok(receipt)=>result.index=Some(member_receipt(index_name,receipt)),Err(e)if result.pack.is_none()=>return Err(e),Err(_)=>result.index=Some(StoragePackMemberReceipt{file_name:index_name,..Default::default()})}
        }}
        let never=watch::channel(false).1;
        if let (Some(receipt),Some(dest),Some(bytes))=(result.pack.as_mut(),pack_destination.as_ref(),plan.pack.as_deref()){receipt.verified&=dest.verify_storage_artifact(bytes,&never).is_ok();}
        if let (Some(receipt),Some(dest))=(result.index.as_mut(),index_destination.as_ref()){if receipt.created{receipt.verified&=dest.verify_storage_artifact(&plan.index,&never).is_ok();}}
        result.source_snapshot_rechecked=pack_export_source(ctx,&plan,&never).is_ok();
        result.complete=result.source_snapshot_rechecked&&(!q.publish_pack||result.pack.as_ref().is_some_and(|p|p.verified&&p.created&&p.sha256==q.expected_pack_sha256&&p.bytes==q.expected_pack_bytes))&&(!q.publish_index||result.index.as_ref().is_some_and(|p|p.verified&&p.created&&p.sha256==q.expected_index_sha256&&p.bytes==q.expected_index_bytes));Ok(result)
    }
    pub async fn selected_pack_unpack(&self,ctx:&Context,q:&SelectedPackUnpackQuery,c:Cancel)->Result<SelectedPackUnpackReview>{
        if !q.explicitly_read_selected||(!q.expected_observation_id.is_empty()&&!is_oid(&q.expected_observation_id,64)){return Err(invalid());}
        super::config_overview::direct_context(ctx,&q.tree_id)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(failure(ErrorCode::StaleContext,"源仓库身份已变化，重新核对对象包"));}
        #[cfg(target_os="linux")]
        {Box::pin(self.selected_pack_unpack_linux(ctx,q,c)).await}
        #[cfg(not(target_os="linux"))]
        {let _=c;Err(failure(ErrorCode::Unsupported,"此平台尚未验证所选对象包的无链接物理身份，不能复用旧预检"))}
    }
    #[cfg(target_os="linux")]
    async fn selected_pack_unpack_linux(&self,ctx:&Context,q:&SelectedPackUnpackQuery,c:Cancel)->Result<SelectedPackUnpackReview>{
        use prost::Message;
        let stale=||failure(ErrorCode::StaleContext,"对象包字节、输入身份或目标对象库无法再次核验；旧预检已失效，请重新选择并检查");
        // Reopening an old selected input may be impossible without an
        // observed byte difference. Preserve real cancellation, resource,
        // timeout, Busy and process errors; do not label them stale.
        let unavailable=|e:&Failure|matches!(e.code,x if x==ErrorCode::InvalidRequest as i32||x==ErrorCode::Unsupported as i32||x==ErrorCode::GitFailed as i32||x==ErrorCode::StaleContext as i32);
        let (file_seal,bytes)=super::migration_readiness::selected_pack_file(ctx,&q.pack_path,&c).map_err(|e|if !q.expected_observation_id.is_empty()&&unavailable(&e){stale()}else{e})?;
        let files=snapshot(ctx,&q.tree_id,&c,None)?;let source_digest=super::storage_diagnostics::files_digest(&files);drop(files);
        let roots=super::maintenance_integrity::capture_roots(ctx,&q.tree_id,true,&c)?;let identity=ctx.opened_identity.ok_or_else(stale)?;
        if !roots.matches_opened_head(ctx)||preview_context_identity(ctx)?!=identity{return Err(stale());}
        let mut query=q.clone();query.expected_observation_id.clear();let mut h=Sha256::new();h.update(b"gitdock/selected-pack-unpack/v1");h.update(query.encode_to_vec());h.update(file_seal.as_bytes());h.update(source_digest);h.update(format!("{:?}{:?}",roots,identity).as_bytes());
        let observation=format!("{:x}",h.finalize());if !q.expected_observation_id.is_empty()&&q.expected_observation_id!=observation{return Err(stale());}
        let mut result=SelectedPackUnpackReview{selection:Some(q.clone()),input_sha256:sha256(&bytes),input_bytes:bytes.len()as u64,..Default::default()};
        let width=ctx.oid_len/2;let length=bytes.len();
        if length<12+width{
            result.state=SelectedState::Truncated as i32;result.range_end_exclusive=length as u64;
        }else if !bytes.starts_with(b"PACK"){
            result.state=SelectedState::MagicInvalid as i32;result.range_end_exclusive=4;
        }else{
            let version=u32::from_be_bytes(bytes[4..8].try_into().map_err(|_|failed())?);let count=u32::from_be_bytes(bytes[8..12].try_into().map_err(|_|failed())?);result.declared_objects=count;
            if !matches!(version,2|3){result.state=SelectedState::VersionUnsupported as i32;result.range_start=4;result.range_end_exclusive=8;}
            else if count==0||count>OBJECT_CAP{result.state=SelectedState::CountUnsupported as i32;result.range_start=8;result.range_end_exclusive=12;}
            else{
                let trailer=length-width;result.trailer_start=trailer as u64;result.checksum_checked=true;
                result.checksum_matches=match width{20=>crate::owned_first::index_sha1(&bytes[..trailer]).as_slice()==&bytes[trailer..],32=>Sha256::digest(&bytes[..trailer]).as_slice()==&bytes[trailer..],_=>return Err(unsupported())};
                if !result.checksum_matches{
                    // Only relationship failure: the body or recorded digest
                    // may be damaged. Do not invent a particular object/byte.
                    result.state=SelectedState::ChecksumMismatch as i32;result.range_end_exclusive=length as u64;
                }else{
                    result.native_strict_attempted=true;
                    if let Some(checked)=Box::pin(self.storage_check_pack_detailed(ctx,&bytes,&c)).await?{
                        result.native_strict_verified=true;let input=StoragePackInput{tree_id:q.tree_id.clone(),pack:bytes.clone()};
                        let readback=Box::pin(self.storage_unpack_checked(ctx,&input,checked,c.clone())).await?;
                        if !readback.verified||readback.objects!=count||readback.pack_sha256!=result.input_sha256{return Err(failed());}
                        result.state=SelectedState::Verified as i32;result.private_unpack_verified=true;result.pack_id=readback.pack_id;result.existing_objects=readback.existing_objects;result.missing_objects=readback.missing_objects;result.observation_id=observation;
                    }else{
                        // A real strict native process exited nonzero, but
                        // the exact failed object is unknown. No assertion
                        // about the cause, nor any unpack/import continuation.
                        result.state=SelectedState::NativeStrictRejected as i32;result.range_start=12;result.range_end_exclusive=trailer as u64;
                    }
                }
            }
        }
        let (after_seal,after_bytes)=super::migration_readiness::selected_pack_file(ctx,&q.pack_path,&c).map_err(|e|if unavailable(&e){stale()}else{e})?;
        if file_seal!=after_seal||bytes!=after_bytes||ctx.opened_identity!=Some(identity)||preview_context_identity(ctx)?!=identity||super::maintenance_integrity::capture_roots(ctx,&q.tree_id,true,&c)?!=roots||super::storage_diagnostics::files_digest(&snapshot(ctx,&q.tree_id,&c,None)?)!=source_digest{return Err(stale());}
        result.selected_input_rechecked=true;result.target_snapshot_rechecked=true;if *c.borrow(){return Err(canceled());}Ok(result)
    }
    pub async fn storage_unpack(&self,ctx:&Context,q:&StoragePackInput,cancel:Cancel)->Result<StorageUnpackResult>{
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        let checked=self.storage_check_pack(ctx,&q.pack,&cancel).await?;
        Box::pin(self.storage_unpack_checked(ctx,q,checked,cancel)).await
    }
    async fn storage_unpack_checked(&self,ctx:&Context,q:&StoragePackInput,checked:CheckedPack,cancel:Cancel)->Result<StorageUnpackResult>{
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
