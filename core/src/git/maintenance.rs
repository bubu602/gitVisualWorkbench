//! Maintenance diagnostics run on an independent bounded object-store copy.
//! Only exact object filenames from the opened ordinary repository are read.
use super::*;
use crate::pb::{MaintenanceSpaceQuery,MaintenanceSpace,MaintenancePackQuery,MaintenancePack,MaintenancePackRow,MaintenancePackFileState as PackState,MaintenanceIndex,MaintenanceIndexRow,MaintenancePackIndexState as IndexState,MaintenancePrunePacked,MaintenancePrunePackedQuery,MaintenancePrunePackedRow,MaintenanceGraphQuery,MaintenanceIndexDiagnostic,MaintenanceIndexLayer,MaintenanceIndexCheck,MaintenanceVerifierState as Verifier};
use cap_fs_ext::{DirExt,FollowSymlinks,OpenOptionsFollowExt};
use cap_std::fs::{Dir,OpenOptions};
use std::{collections::BTreeMap,io::{Read,Write}};
const BYTE_CAP:u64=64*1024*1024;
const FILE_CAP:usize=10000;
const ROW_CAP:usize=5000;
fn inaccessible()->Failure{failure(ErrorCode::GitFailed,"对象目录或文件不可读，请检查权限与路径；未生成统计结果")}


pub(super) fn hex(s:&str,n:usize)->bool{s.len()==n&&s.bytes().all(|b|matches!(b,b'0'..=b'9'|b'a'..=b'f'))}
pub(super) fn read_file(dir:&Dir,name:&str,budget:&mut u64)->Result<Vec<u8>>{
    let mut opt=OpenOptions::new();opt.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]{use cap_std::fs::OpenOptionsExt;opt.custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);}
    let md=dir.symlink_metadata(name).map_err(|_|inaccessible())?;
    if !md.is_file(){return Err(unsupported());}
    if md.len()>*budget{return Err(limited());}
    let f=dir.open_with(name,&opt).map_err(|_|inaccessible())?;
    if !f.metadata().map_err(|_|failed())?.is_file(){return Err(unsupported());}
    let mut data=Vec::new();f.take(*budget+1).read_to_end(&mut data).map_err(|_|failed())?;
    if data.len() as u64!=md.len()||data.len() as u64>*budget{return Err(limited());}
    *budget-=data.len() as u64;Ok(data)
}
pub(super) fn names(dir:&Dir)->Result<Vec<String>>{
    let mut names=Vec::new();
    for entry in dir.entries().map_err(|_|inaccessible())?{
        if names.len()>=FILE_CAP{return Err(limited());}
        names.push(entry.map_err(|_|failed())?.file_name().into_string().map_err(|_|unsupported())?);
    }
    names.sort();Ok(names)
}
pub(super) fn snapshot(ctx:&Context,id:&str,cancel:&Cancel,only:Option<&str>)->Result<BTreeMap<String,Vec<u8>>>{
    super::config_overview::direct_context(ctx,id)?;
    std::fs::symlink_metadata(Path::new(&ctx.repo.common_dir).join("objects")).map_err(|_|inaccessible())?;
    let (common,_)=super::commit_note::paths(ctx,id)?;
    let root=common.open_dir_nofollow("objects").map_err(|_|inaccessible())?;
    let mut result=BTreeMap::new();let mut budget=BYTE_CAP;
    for name in names(&root)?{
        if *cancel.borrow(){return Err(canceled());}
        if name=="info"{continue;}
        if name=="pack"||only.is_none()&&hex(&name,2){
            let dir=root.open_dir_nofollow(&name).map_err(|_|unsupported())?;
            for leaf in names(&dir)?{
                if *cancel.borrow(){return Err(canceled());}
                let accepted=if name=="pack"{
                    // Derived indexes have separate explicit diagnostics.
                    if leaf=="multi-pack-index"{continue;}
                    if let Some(oid)=leaf.strip_prefix("multi-pack-index-").and_then(|s|s.strip_suffix(".bitmap")){
                        if hex(oid,ctx.oid_len){continue;}else{return Err(unsupported());}
                    }
                    let Some((prefix,ext))=leaf.rsplit_once('.') else{return Err(unsupported())};
                    let Some(oid)=prefix.strip_prefix("pack-") else{return Err(unsupported())};
                    // Auxiliary indices may alter Git interpretation; fail closed.
                    if !hex(oid,ctx.oid_len)||!matches!(ext,"pack"|"idx"|"rev"|"bitmap"){return Err(unsupported());}
                    only.is_none_or(|selected|selected==oid)
                }else{
                    if !hex(&leaf,ctx.oid_len-2){return Err(unsupported());}true
                };
                if accepted{
                    if result.len()>=FILE_CAP{return Err(limited());}
                    result.insert(format!("{name}/{leaf}"),read_file(&dir,&leaf,&mut budget)?);
                }
            }
        }else if !hex(&name,2){return Err(unsupported());}
    }
    Ok(result)
}

fn derived_snapshot(ctx:&Context,id:&str,cancel:&Cancel,graph:bool)->Result<(BTreeMap<String,Vec<u8>>,Vec<String>)>{
    let mut files=snapshot(ctx,id,cancel,None)?;
    let (common,_)=super::commit_note::paths(ctx,id)?;
    let object_dir=common.open_dir_nofollow("objects").map_err(|_|inaccessible())?;
    let mut budget=BYTE_CAP-files.values().map(|raw|raw.len() as u64).sum::<u64>();
    let mut layers=Vec::new();
    if graph{
        let Some(info)=super::commit_note::optional(object_dir.open_dir_nofollow("info"))?else{return Ok((files,layers))};
        let single=super::commit_note::optional(info.symlink_metadata("commit-graph"))?.is_some();
        let chain=super::commit_note::optional(info.open_dir_nofollow("commit-graphs"))?;
        if single{
            super::commit_note::exact_if_present(&info,"commit-graph")?;
            if chain.is_some(){return Err(unsupported());}
            files.insert("info/commit-graph".into(),read_file(&info,"commit-graph",&mut budget)?);
            layers.push("commit-graph".into());
        }else if let Some(chain)=chain{
            let Some(_)=super::commit_note::optional(chain.symlink_metadata("commit-graph-chain"))?else{return Ok((files,layers))};
            super::commit_note::exact_if_present(&info,"commit-graphs")?;
            super::commit_note::exact_if_present(&chain,"commit-graph-chain")?;
            let raw=read_file(&chain,"commit-graph-chain",&mut budget)?;
            let text=std::str::from_utf8(&raw).map_err(|_|unsupported())?;
            for oid in text.lines(){
                if *cancel.borrow(){return Err(canceled());}
                if !hex(oid,ctx.oid_len)||layers.iter().any(|v|v==oid)||layers.len()>=16{return Err(unsupported());}
                let name=format!("graph-{oid}.graph");
                super::commit_note::exact_if_present(&chain,&name)?;
                files.insert(format!("info/commit-graphs/{name}"),read_file(&chain,&name,&mut budget)?);
                layers.push(oid.into());
            }
            if layers.is_empty(){return Err(unsupported());}
            files.insert("info/commit-graphs/commit-graph-chain".into(),raw);
        }
    }else if let Some(pack)=super::commit_note::optional(object_dir.open_dir_nofollow("pack"))?{
        if super::commit_note::optional(pack.symlink_metadata("multi-pack-index"))?.is_some(){
            super::commit_note::exact_if_present(&pack,"multi-pack-index")?;
            let raw=read_file(&pack,"multi-pack-index",&mut budget)?;
            layers=midx_names(&raw,ctx.oid_len,&files)?;
            files.insert("pack/multi-pack-index".into(),raw);
        }
    }
    if files.len()>FILE_CAP{return Err(limited());}
    Ok((files,layers))
}
// PNAM is the only MIDX path-bearing chunk. Validate its entire table
// before handing data to Git, so an index cannot route out of private storage.
fn midx_names(raw:&[u8],len:usize,files:&BTreeMap<String,Vec<u8>>)->Result<Vec<String>>{
    if raw.len()<12+len/2||!raw.starts_with(b"MIDX")||raw[4]!=1||raw[5]!=(if len==40{1}else{2})||raw[7]!=0{return Err(unsupported());}
    // Hash version here corresponds to oid length in hex; checksum bytes are half.
    let chunks=raw[6] as usize;
    let count=u32::from_be_bytes(raw[8..12].try_into().map_err(|_|failed())?) as usize;
    if count==0||count>FILE_CAP||chunks==0||chunks>64{return Err(unsupported());}
    let table_end=12+(chunks+1)*12;
    if raw.len()<table_end+len/2{return Err(unsupported());}
    let mut seen=std::collections::BTreeSet::new();let mut offsets=Vec::new();let mut pnam=None;
    for i in 0..=chunks{
        let at=12+i*12;let key=&raw[at..at+4];
        let off=u64::from_be_bytes(raw[at+4..at+12].try_into().map_err(|_|failed())?);
        let offset:usize=off.try_into().map_err(|_|unsupported())?;
        if offset<table_end||offset>raw.len()-len/2||offsets.last().is_some_and(|last|*last>offset){return Err(unsupported());}
        if i==chunks{if key!=[0,0,0,0]||offset!=raw.len()-len/2{return Err(unsupported());}}
        else if key==[0,0,0,0]||!seen.insert(key){return Err(unsupported());}
        if key==b"PNAM"{pnam=Some(i);}
        offsets.push(offset);
    }
    let at=pnam.ok_or_else(unsupported)?;
    let names=&raw[offsets[at]..offsets[at+1]];
    let mut records=names.split(|b|*b==0);let mut ids:Vec<String>=Vec::new();
    for _ in 0..count{
        let name=std::str::from_utf8(records.next().ok_or_else(unsupported)?).map_err(|_|unsupported())?;
        let oid=name.strip_prefix("pack-").and_then(|s|s.strip_suffix(".idx")).ok_or_else(unsupported)?;
        if !hex(oid,len)||ids.last().is_some_and(|last|last.as_str()>=oid)||!files.contains_key(&format!("pack/{name}"))||!files.contains_key(&format!("pack/pack-{oid}.pack")){return Err(unsupported());}
        ids.push(oid.to_owned());
    }
    // The PNAM chunk must have a terminating NUL and only alignment padding.
    let padding=records.collect::<Vec<_>>();
    if padding.is_empty()||padding.iter().any(|part|!part.is_empty()){return Err(unsupported());}
    Ok(ids)
}
// MIDX verification is read-only. Compare every copied byte and exact
// object-store member before/after its native process; no new writer or
// source path enters the verifier.
fn midx_private_read(dir:&Dir,name:&str,budget:&mut u64)->Result<Vec<u8>>{
    let mut options=OpenOptions::new();options.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]{use cap_std::fs::OpenOptionsExt;options.custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);}
    let file=dir.open_with(name,&options).map_err(|_|inaccessible())?;
    crate::worktree_capture::same_volume_regular_file(dir,&file)?;
    let len=file.metadata().map_err(|_|failed())?.len();if len>*budget{return Err(limited());}
    let mut data=Vec::new();file.take(*budget+1).read_to_end(&mut data).map_err(|_|failed())?;
    if data.len() as u64!=len{return Err(failed());}*budget-=len;Ok(data)
}
fn midx_private_bytes(root:&Dir,expected:&BTreeMap<String,Vec<u8>>,cancel:&Cancel)->Result<BTreeMap<String,Vec<u8>>>{
    // Known generated bare layout; no foreign metadata, config, refs or logs
    // may join the observed verifier inputs. The held application lease is
    // not an input and is not reopened or claimed byte-identical here.
    if names(root)?!=[".gitdock-cache-lease-v2","HEAD","config","objects","refs"].map(str::to_owned){return Err(unsupported());}
    let refs=root.open_dir_nofollow("refs").map_err(|_|unsupported())?;crate::worktree_capture::same_volume_directory(root,&refs)?;
    if names(&refs)?!=["heads","tags"].map(str::to_owned){return Err(unsupported());}
    for name in ["heads","tags"]{let child=refs.open_dir_nofollow(name).map_err(|_|unsupported())?;crate::worktree_capture::same_volume_directory(&refs,&child)?;if !names(&child)?.is_empty(){return Err(unsupported());}}
    let objects=root.open_dir_nofollow("objects").map_err(|_|inaccessible())?;crate::worktree_capture::same_volume_directory(root,&objects)?;
    let mut actual=BTreeMap::new();let mut budget=BYTE_CAP;
    for dir in names(&objects)?{
        if *cancel.borrow(){return Err(canceled());}
        if dir!="info"&&dir!="pack"&&!hex(&dir,2){return Err(unsupported());}
        let child=objects.open_dir_nofollow(&dir).map_err(|_|unsupported())?;crate::worktree_capture::same_volume_directory(&objects,&child)?;
        for leaf in names(&child)?{
            if *cancel.borrow(){return Err(canceled());}
            let key=format!("{dir}/{leaf}");
            if !expected.contains_key(&key)||actual.len()>=FILE_CAP{return Err(unsupported());}
            actual.insert(key,midx_private_read(&child,&leaf,&mut budget)?);
        }
    }
    if &actual!=expected{return Err(failure(ErrorCode::StaleContext,"独立多包索引副本字节变化，未发布验证结果"));}
    let mut meta=BTreeMap::new();let mut bound=64*1024;
    for name in ["HEAD","config"]{meta.insert(name.to_owned(),midx_private_read(root,name,&mut bound)?);}
    Ok(meta)
}
fn midx_source_digest(files:&BTreeMap<String,Vec<u8>>)->[u8;32]{
    use sha2::{Digest,Sha256};
    let mut h=Sha256::new();h.update(b"GitDock/selected-midx-verification/v1\0");
    for(name,bytes) in files{h.update((name.len() as u64).to_be_bytes());h.update(name.as_bytes());h.update((bytes.len() as u64).to_be_bytes());h.update(bytes);}
    h.finalize().into()
}
pub(super) fn verify_midx_source_observation(ctx:&Context,id:&str,expected:[u8;32],cancel:&Cancel)->Result<()>{
    if midx_source_digest(&derived_snapshot(ctx,id,cancel,false)?.0)!=expected{return Err(failure(ErrorCode::StaleContext,"实际多包索引验证输入已变化，请刷新"));}
    Ok(())
}
impl Git{
    pub(super) async fn maintenance_copy(&self,ctx:&Context,id:&str,files:&BTreeMap<String,Vec<u8>>,cancel:&Cancel)->Result<cache_lease::Cache>{
        super::config_overview::direct_context(ctx,id)?;
        let scratch=Self::private_git_cache(ctx,None)?;
        let fmt=format!("--object-format={}",ctx.repo.object_format);
        self.query(scratch.path(),&["init","--bare","--template=","--initial-branch=main",&fmt,"."],cancel).await?;
        for (name,bytes) in files{
            if *cancel.borrow(){return Err(canceled());}
            let path=scratch.path().join("objects").join(name);
            std::fs::create_dir_all(path.parent().ok_or_else(failed)?).map_err(|_|failed())?;
            std::fs::OpenOptions::new().create_new(true).write(true).open(path).and_then(|mut f|f.write_all(bytes)).map_err(|_|failed())?;
        }
        Ok(scratch)
    }
    pub async fn maintenance_space(&self,ctx:&Context,q:&MaintenanceSpaceQuery,cancel:Cancel)->Result<MaintenanceSpace>{
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;
        let raw=self.query(scratch.path(),&["count-objects","-v"],&cancel).await?;
        let text=std::str::from_utf8(&raw).map_err(|_|failed())?;
        let mut fields=BTreeMap::new();
        for line in text.lines(){let (key,v)=line.split_once(": ").ok_or_else(failed)?;
            if fields.insert(key,v.parse::<u64>().map_err(|_|failed())?).is_some(){return Err(failed());}}
        let get=|key|fields.get(key).copied().ok_or_else(failed);
        if get("garbage")?!=0{return Err(unsupported());}
        let mut out=MaintenanceSpace{tree_id:q.tree_id.clone(),loose_count:get("count")?,packed_count:get("in-pack")?,pack_count:get("packs")?,prune_packable:get("prune-packable")?,..Default::default()};
        for (name,bytes) in &files{
            if let Some(name)=name.strip_prefix("pack/pack-"){
                out.pack_bytes+=bytes.len() as u64;
                if let Some(id)=name.strip_suffix(".idx"){out.pack_ids.push(id.into());}
            }else{out.loose_bytes+=bytes.len() as u64;}
        }
        if out.pack_ids.len() as u64!=out.pack_count||files.keys().filter(|n|!n.starts_with("pack/")).count() as u64!=out.loose_count||files.keys().filter(|n|n.ends_with(".pack")).count() as u64!=out.pack_count{return Err(unsupported());}
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files{return Err(failure(ErrorCode::StaleContext,"对象目录已变化，请刷新"));}
        Ok(out)
    }

    pub(super) async fn verify_capture(&self,ctx:&Context,pack_id:&str,scratch:&Path,cancel:&Cancel)->Result<Option<Vec<MaintenancePackRow>>>{
        let idx=format!("objects/pack/pack-{pack_id}.idx");
        let args=vec!["verify-pack".into(),"-v".into(),idx];
        let (code,raw)=self.run_child(self.command(Some(scratch),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Ok(None);}
        let text=std::str::from_utf8(&raw).map_err(|_|failed())?;
        let mut rows=Vec::new();
        for line in text.lines(){
            let cols=line.split_ascii_whitespace().collect::<Vec<_>>();
            if cols.is_empty()||!hex(cols[0],ctx.oid_len){continue;}
            if cols.len()<5||!matches!(cols[1],"commit"|"tree"|"blob"|"tag"){return Err(failed());}
            if rows.len()>=ROW_CAP{return Err(limited());}
            let number=|i:usize|cols[i].parse::<u64>().map_err(|_|failed());
            rows.push(MaintenancePackRow{oid:cols[0].into(),object_type:cols[1].into(),bytes:number(2)?,packed_bytes:number(3)?,offset:number(4)?});
        }
        if rows.is_empty(){return Err(failed());}
        Ok(Some(rows))
    }
    pub async fn maintenance_pack(&self,ctx:&Context,q:&MaintenancePackQuery,cancel:Cancel)->Result<MaintenancePack>{
        use sha2::{Digest,Sha256};
        if !hex(&q.pack_id,ctx.oid_len){return Err(invalid());}
        let files=snapshot(ctx,&q.tree_id,&cancel,Some(&q.pack_id))?;
        let mut out=MaintenancePack{tree_id:q.tree_id.clone(),pack_id:q.pack_id.clone(),..Default::default()};
        let idx=files.get(&format!("pack/pack-{}.idx",q.pack_id));let pack=files.get(&format!("pack/pack-{}.pack",q.pack_id));
        out.index_present=idx.is_some();out.pack_present=pack.is_some();out.observed_index_bytes=idx.map_or(0,|b|b.len()as u64);out.observed_pack_bytes=pack.map_or(0,|b|b.len()as u64);
        {
            if let Some(index)=idx{
                let mut diagnostic=MaintenanceIndex::default();Self::index_v2_diagnostic(ctx,index,&mut diagnostic)?;out.index_state=diagnostic.state;
            }
            if let Some(raw)=pack{
                let width=ctx.oid_len/2;
                if raw.len()<12+width||!raw.starts_with(b"PACK")||!matches!(u32::from_be_bytes(raw[4..8].try_into().map_err(|_|failed())?),2|3){
                    out.state=PackState::PackFileHeaderInvalid as i32;
                }else{
                    out.declared_objects=u32::from_be_bytes(raw[8..12].try_into().map_err(|_|failed())?);
                    if out.declared_objects==0{out.state=PackState::PackFileHeaderInvalid as i32;}
                    else{
                        let end=raw.len()-width;out.pack_checksum_checked=true;
                        out.pack_checksum_matches=match width{20=>crate::staged_index::index_sha1(&raw[..end]).as_slice()==&raw[end..],32=>Sha256::digest(&raw[..end]).as_slice()==&raw[end..],_=>return Err(unsupported())};
                        if !out.pack_checksum_matches{out.state=PackState::PackFileChecksumMismatch as i32;}
                        else if raw[end..].iter().map(|b|format!("{b:02x}")).collect::<String>()!=q.pack_id{out.state=PackState::PackFileNameIdMismatch as i32;}
                    }
                }
            }
            // Mark the exact missing member even if another member is damaged.
            // A matching trailer alone does not establish object validity.
            if !out.index_present||!out.pack_present{out.missing_pair=true;out.state=PackState::PackFilePairMissing as i32;}
            else if out.state==0&&out.index_state!=0{out.state=PackState::PackFileIndexRejected as i32;}
            if out.state==0{
                let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;
                out.state=PackState::PackFileNativePairRejected as i32;
                if let Some(rows)=self.verify_capture(ctx,&q.pack_id,scratch.path(),&cancel).await?{
                    let unique=rows.iter().map(|r|r.oid.as_str()).collect::<std::collections::BTreeSet<_>>();
                    let limit=out.observed_pack_bytes-(ctx.oid_len/2)as u64;
                    if rows.len()==out.declared_objects as usize&&unique.len()==rows.len()&&rows.iter().all(|r|r.offset>=12&&r.packed_bytes>0&&r.offset.checked_add(r.packed_bytes).is_some_and(|end|end<=limit)){
                        out.rows=rows;out.verified=true;out.state=PackState::PackFileVerified as i32;
                    }
                }
            }
        }
        if snapshot(ctx,&q.tree_id,&cancel,Some(&q.pack_id))?!=files{return Err(failure(ErrorCode::StaleContext,"包文件已变化，请刷新"));}
        Ok(out)
    }
    // Independent bounded v2 layout/checksum observation. No offset is
    // published from a rejected captured file; never infer which byte was
    // changed or claim the pack healthy from a matching index checksum.
    fn index_v2_diagnostic(ctx:&Context,idx:&[u8],out:&mut MaintenanceIndex)->Result<()>{
        use sha2::{Digest,Sha256};
        let width=ctx.oid_len/2;
        if !matches!(width,20|32){return Err(unsupported());}
        out.observed_index_bytes=idx.len()as u64;
        if idx.len()<4{out.state=IndexState::PackIndexHeaderShort as i32;out.required_minimum_bytes=4;return Ok(());}
        if !idx.starts_with(b"\xfftOc"){return Ok(());} // legacy v1: native only
        if idx.len()<8{out.state=IndexState::PackIndexHeaderShort as i32;out.required_minimum_bytes=8;return Ok(());}
        if u32::from_be_bytes(idx[4..8].try_into().map_err(|_|failed())?)!=2{return Ok(());}
        const FANOUT:usize=8+256*4;
        let minimum=FANOUT+2*width;
        if idx.len()<minimum{out.state=IndexState::PackIndexV2LengthMismatch as i32;out.required_minimum_bytes=minimum as u64;return Ok(());}
        let count=u32::from_be_bytes(idx[FANOUT-4..FANOUT].try_into().map_err(|_|failed())?)as u64;
        let minimum=FANOUT as u64+count*(width as u64+8)+2*width as u64;
        out.required_minimum_bytes=minimum;
        if (idx.len()as u64)<minimum{out.state=IndexState::PackIndexV2LengthMismatch as i32;return Ok(());}
        // Account for actual high-bit markers in the fixed 32-bit offset
        // table, without dereferencing or exposing any suspect offset.
        let offsets=FANOUT+count as usize*(width+4);
        let mut large=0u64;
        for word in idx[offsets..offsets+count as usize*4].chunks_exact(4){if word[0]&0x80!=0{large+=1;}}
        out.required_minimum_bytes=minimum+large*8;
        if (idx.len()as u64)<out.required_minimum_bytes{out.state=IndexState::PackIndexV2LengthMismatch as i32;return Ok(());}
        let end=idx.len()-width;out.v2_checksum_checked=true;
        out.v2_checksum_matches=match width{20=>crate::staged_index::index_sha1(&idx[..end]).as_slice()==&idx[end..],32=>Sha256::digest(&idx[..end]).as_slice()==&idx[end..],_=>false};
        if !out.v2_checksum_matches{out.state=IndexState::PackIndexV2ChecksumMismatch as i32;}
        Ok(())
    }
    pub async fn maintenance_index(&self,ctx:&Context,q:&MaintenancePackQuery,cancel:Cancel)->Result<MaintenanceIndex>{
        if !hex(&q.pack_id,ctx.oid_len){return Err(invalid());}
        let files=snapshot(ctx,&q.tree_id,&cancel,Some(&q.pack_id))?;
        let mut out=MaintenanceIndex{tree_id:q.tree_id.clone(),pack_id:q.pack_id.clone(),..Default::default()};
        let idx=files.get(&format!("pack/pack-{}.idx",q.pack_id));out.index_present=idx.is_some();
        out.pack_present=files.contains_key(&format!("pack/pack-{}.pack",q.pack_id));
        if !out.index_present||!out.pack_present{
            out.missing_pair=true;out.state=IndexState::PackIndexPairMissing as i32;out.observed_index_bytes=idx.map_or(0,|v|v.len()as u64);
            if snapshot(ctx,&q.tree_id,&cancel,Some(&q.pack_id))?!=files{return Err(failure(ErrorCode::StaleContext,"包索引已变化，请刷新"));}
            return Ok(out);
        }
        let idx=idx.ok_or_else(failed)?;
        Self::index_v2_diagnostic(ctx,idx,&mut out)?;
        if out.state!=0{
            if snapshot(ctx,&q.tree_id,&cancel,Some(&q.pack_id))?!=files{return Err(failure(ErrorCode::StaleContext,"包索引已变化，请刷新"));}
            return Ok(out);
        }
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;
        let verified=self.verify_capture(ctx,&q.pack_id,scratch.path(),&cancel).await?;
        out.state=IndexState::PackIndexNativePairRejected as i32;
        if let Some(rows)=verified{
            let mut expected:BTreeMap<_,_>=rows.iter().map(|row|(row.oid.as_str(),row)).collect();
            if expected.len()!=rows.len(){return Err(failed());}
            // Decode only the exact captured index. Verify-pack already read
            // the associated complete pack in the same immutable copy.
            out.state=IndexState::PackIndexNativeDecodeRejected as i32;
            let args=vec!["show-index".into(),format!("--object-format={}",ctx.repo.object_format)];
            let (code,raw)=self.run_child(self.command(Some(scratch.path()),&args),Some(idx.clone()),cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
            if code==Some(0){
                let text=std::str::from_utf8(&raw).map_err(|_|failed())?;
                for line in text.lines(){
                    let cols=line.split_ascii_whitespace().collect::<Vec<_>>();
                    if !(2..=3).contains(&cols.len())||!hex(cols[1],ctx.oid_len){return Err(failed());}
                    let row=expected.remove(cols[1]).ok_or_else(failed)?;
                    let offset=cols[0].parse::<u64>().map_err(|_|failed())?;
                    if offset!=row.offset{return Err(failed());}
                    let crc=match cols.get(2){
                        None=>"",
                        Some(s)=>{let value=s.strip_prefix('(').and_then(|v|v.strip_suffix(')')).ok_or_else(failed)?;
                            if !hex(value,8){return Err(failed());}value}
                    };
                    out.rows.push(MaintenanceIndexRow{oid:row.oid.clone(),offset,crc32:crc.into(),object_type:row.object_type.clone(),bytes:row.bytes});
                }
                if !expected.is_empty(){return Err(failed());}
                out.verified=true;out.state=IndexState::PackIndexVerified as i32;
            }
        }
        if snapshot(ctx,&q.tree_id,&cancel,Some(&q.pack_id))?!=files{return Err(failure(ErrorCode::StaleContext,"包索引已变化，请刷新"));}
        Ok(out)
    }

    pub async fn maintenance_prune_packed(&self,ctx:&Context,q:&MaintenancePrunePackedQuery,cancel:Cancel)->Result<MaintenancePrunePacked>{
        use sha2::{Digest,Sha256};
        use super::maintenance_integrity::capture_roots;
        let stale=||failure(ErrorCode::StaleContext,"已观察对象或仓库范围发生变化；旧副本预演失效，请重新检查");
        if !q.expected_observation_id.is_empty()&&(!q.bind_observation||!hex(&q.expected_observation_id,64)){return Err(invalid());}
        if *cancel.borrow(){return Err(canceled());}
        // Opt-in guard only; historical unbound dry-run and internal expiry
        // call retain their original read-only scope and wire field 1.
        let scope=if q.bind_observation{
            let identity=preview_context_identity(ctx)?;
            if ctx.opened_identity!=Some(identity){return Err(stale());}
            let roots=capture_roots(ctx,&q.tree_id,true,&cancel)?;
            if !roots.matches_opened_head(ctx)||preview_context_identity(ctx)?!=identity{return Err(stale());}
            Some((identity,roots))
        }else{None};
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let observation_id=if let Some((identity,roots))=&scope{
            let mut h=Sha256::new();h.update(b"gitdock/prune-packed/read-observation/v1");
            h.update((q.tree_id.len() as u64).to_be_bytes());h.update(q.tree_id.as_bytes());
            for (dev,ino) in identity{h.update(dev.to_be_bytes());h.update(ino.to_be_bytes());}
            h.update(roots.observation_digest());h.update((files.len() as u64).to_be_bytes());
            for (name,bytes) in &files{
                if *cancel.borrow(){return Err(canceled());}
                h.update((name.len() as u64).to_be_bytes());h.update(name.as_bytes());h.update((bytes.len() as u64).to_be_bytes());h.update(bytes);
            }
            let id=format!("{:x}",h.finalize());
            // Old input cannot become a fresh preview implicitly. No private
            // native command is executed on mismatch, still less source write.
            if !q.expected_observation_id.is_empty()&&q.expected_observation_id!=id{return Err(stale());}
            id
        }else{String::new()};
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;
        let pack_ids=files.keys().filter_map(|name|name.strip_prefix("pack/pack-").and_then(|s|s.strip_suffix(".idx"))).collect::<Vec<_>>();
        let packs=files.keys().filter(|name|name.ends_with(".pack")).count();
        // Do not use an index-only observation as authority to remove anything.
        // Incomplete, damaged or unsupported pairs block the entire preview.
        if pack_ids.len()!=packs{return Err(failure(ErrorCode::GitFailed,"包索引或关联包缺失，停止副本预演"));}
        if packs>8{return Err(limited());}
        let start=Instant::now();let mut packed=BTreeMap::new();
        let mut verified_rows=0;
        for id in pack_ids{
            if *cancel.borrow(){return Err(canceled());}
            if start.elapsed()>Duration::from_secs(20){return Err(limited());}
            let Some(rows)=self.verify_capture(ctx,id,scratch.path(),&cancel).await?else{return Err(failure(ErrorCode::GitFailed,"对象包未通过完整校验，停止副本预演"))};
            verified_rows+=rows.len();if verified_rows>ROW_CAP{return Err(limited());}
            for row in rows{packed.entry(row.oid).or_insert(id.to_owned());}
        }
        let mut loose=BTreeMap::new();
        for name in files.keys().filter(|n|!n.starts_with("pack/")){
            let oid=name.replace('/',"");
            if !hex(&oid,ctx.oid_len){return Err(failed());}
            loose.insert(oid,name.as_str());
        }
        if loose.len()>ROW_CAP{return Err(limited());}
        // Only the dry-run form is ever invoked, against an independent copy.
        let args=vec!["prune-packed".into(),"-n".into()];
        let (code,raw)=self.run_child(self.command(Some(scratch.path()),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let text=std::str::from_utf8(&raw).map_err(|_|failed())?;
        let mut actual=std::collections::BTreeSet::new();
        for line in text.lines(){
            let path=line.strip_prefix("rm -f ").ok_or_else(failed)?.replace('\\',"/");
            let name=path.rsplit_once("/objects/").map(|(_,s)|s).or_else(||path.strip_prefix("objects/")).ok_or_else(failed)?;
            let oid=name.replace('/',"");
            if loose.get(&oid).copied()!=Some(name)||!packed.contains_key(&oid)||!actual.insert(oid){return Err(failed());}
        }
        let expected:std::collections::BTreeSet<_>=loose.keys().filter(|oid|packed.contains_key(*oid)).cloned().collect();
        if actual!=expected{return Err(failed());}
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files{return Err(failure(ErrorCode::StaleContext,"对象目录已变化；旧预演无效，请刷新"));}
        if let Some((identity,roots))=&scope{
            let after=capture_roots(ctx,&q.tree_id,true,&cancel)?;
            if &after!=roots||!after.matches_opened_head(ctx)||preview_context_identity(ctx)?!=*identity{return Err(stale());}
        }
        if *cancel.borrow(){return Err(canceled());}
        let rows=loose.into_keys().map(|oid|{let pack=packed.get(&oid).cloned().unwrap_or_default();
            MaintenancePrunePackedRow{candidate:actual.contains(&oid),oid,verified_pack_id:pack}}).collect();
        Ok(MaintenancePrunePacked{tree_id:q.tree_id.clone(),rows,candidate_count:actual.len() as u32,verified:true,observation_id})
    }

    pub async fn maintenance_graph(&self,ctx:&Context,q:&MaintenanceGraphQuery,cancel:Cancel)->Result<MaintenanceIndexDiagnostic>{
        let (files,ids)=derived_snapshot(ctx,&q.tree_id,&cancel,true)?;
        let mut out=MaintenanceIndexDiagnostic{tree_id:q.tree_id.clone(),top_only:q.top_only,exists:!ids.is_empty(),..Default::default()};
        if ids.is_empty(){return Ok(out);}
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;
        let mut args=vec!["commit-graph".into(),"verify".into(),"--no-progress".into(),"--object-dir=objects".into()];
        if q.top_only{args.push("--shallow".into());}
        let (code,_)=self.run_child(self.command(Some(scratch.path()),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        out.verified=code==Some(0);let n=ids.len();
        out.layers=ids.into_iter().enumerate().map(|(i,display_id)|MaintenanceIndexLayer{
            display_id,check:if q.top_only&&i+1<n{MaintenanceIndexCheck::NotChecked as i32}
            else if out.verified{MaintenanceIndexCheck::Verified as i32}
            else{MaintenanceIndexCheck::Failed as i32}}).collect();
        if derived_snapshot(ctx,&q.tree_id,&cancel,true)?.0!=files{return Err(failure(ErrorCode::StaleContext,"提交图已变化，请刷新"));}
        Ok(out)
    }
    pub async fn maintenance_midx(&self,ctx:&Context,q:&MaintenanceSpaceQuery,cancel:Cancel)->Result<MaintenanceIndexDiagnostic>{
        Box::pin(self.maintenance_midx_observed(ctx,q,cancel)).await.map(|(v,_)|v)
    }
    pub(super) async fn maintenance_midx_observed(&self,ctx:&Context,q:&MaintenanceSpaceQuery,cancel:Cancel)->Result<(MaintenanceIndexDiagnostic,[u8;32])>{
        use cap_fs_ext::MetadataExt as CapMetadataExt;
        let stale=||failure(ErrorCode::StaleContext,"多包索引所在仓库或独立副本已变化，请刷新");
        let identity=ctx.opened_identity.ok_or_else(stale)?;
        if preview_context_identity(ctx)?!=identity{return Err(stale());}
        let (files,ids)=derived_snapshot(ctx,&q.tree_id,&cancel,false)?;let digest=midx_source_digest(&files);
        let mut out=MaintenanceIndexDiagnostic{tree_id:q.tree_id.clone(),exists:!ids.is_empty(),pack_count:ids.len() as u32,
            verification_state:Verifier::NotRun as i32,..Default::default()};
        if ids.is_empty(){
            if preview_context_identity(ctx)?!=identity||derived_snapshot(ctx,&q.tree_id,&cancel,false)?.0!=files{return Err(stale());}
            out.source_unchanged=true;return Ok((out,digest));
        }
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;
        let held=crate::worktree_capture::open_root(scratch.path())?;
        let md=held.dir_metadata().map_err(|_|stale())?;let physical=(CapMetadataExt::dev(&md),CapMetadataExt::ino(&md));
        let mount=crate::worktree_capture::dir_mount(&held)?;
        let current=||->Result<()>{
            let fresh=crate::worktree_capture::open_root(scratch.path())?;let md=fresh.dir_metadata().map_err(|_|stale())?;
            if (CapMetadataExt::dev(&md),CapMetadataExt::ino(&md))!=physical||crate::worktree_capture::dir_mount(&fresh)?!=mount{return Err(stale());}Ok(())
        };
        current()?;let before=midx_private_bytes(&held,&files,&cancel)?;current()?;
        let args=vec!["multi-pack-index".into(),"verify".into(),"--object-dir=objects".into(),"--no-progress".into()];
        let (code,_)=self.run_child(self.command(Some(scratch.path()),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        current()?;if midx_private_bytes(&held,&files,&cancel)?!=before{return Err(stale());}current()?;
        if preview_context_identity(ctx)?!=identity||derived_snapshot(ctx,&q.tree_id,&cancel,false)?.0!=files{return Err(stale());}
        if *cancel.borrow(){return Err(canceled());}
        out.native_verify_attempted=true;out.native_verify_exit_code_known=code.is_some();out.native_verify_exit_code=code.unwrap_or_default();
        out.private_verifier_inputs_unchanged=true;out.source_unchanged=true;out.verified=code==Some(0);
        out.verification_state=match code{Some(0)=>Verifier::Passed,Some(_)=>Verifier::NativeRejected,None=>Verifier::Unknown} as i32;
        out.layers=ids.into_iter().map(|display_id|MaintenanceIndexLayer{display_id,check:if out.verified{MaintenanceIndexCheck::Verified as i32}else if code.is_some(){MaintenanceIndexCheck::Failed as i32}else{MaintenanceIndexCheck::NotChecked as i32}}).collect();
        Ok((out,digest))
    }
}
