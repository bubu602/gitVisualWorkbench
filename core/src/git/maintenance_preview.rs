//! Simulate repack/pack-refs solely on private verified object snapshots.
//! Source storage is observed again, not locked or authorized for execution.
use super::*;
use super::maintenance::{snapshot,names,read_file,hex};
use super::maintenance_integrity::{capture_roots,Roots};
use crate::pb::{MaintenanceSpaceQuery,MaintenanceRepackPreview,MaintenanceRepackRow,MaintenancePackRefsPreview,MaintenancePackRefsRow,MaintenanceRepackVerificationState as State,MaintenancePackRefsVerificationState as RefState};
use std::{collections::{BTreeMap,BTreeSet},io::Read};
use cap_fs_ext::{DirExt,MetadataExt as CapMetadataExt,OpenOptionsFollowExt,FollowSymlinks};
use crate::worktree_capture::{open_root,same_volume_directory,same_volume_regular_file,dir_mount};
const MIB:u64=1024*1024;
const PACK_LIMIT:usize=8;
const ROW_LIMIT:usize=5000;

pub(super) fn write_roots(path:&Path,roots:&Roots,cancel:&Cancel)->Result<()>{
    let dir=path.join("refs/gitdock-preview");std::fs::create_dir_all(&dir).map_err(|_|failed())?;
    for (i,oid) in roots.ids.iter().enumerate(){
        if *cancel.borrow(){return Err(canceled());}
        std::fs::write(dir.join(i.to_string()),format!("{oid}\n")).map_err(|_|failed())?;
    }
    if let Some(head)=&roots.head{std::fs::write(path.join("HEAD"),format!("{head}\n")).map_err(|_|failed())?;}
    Ok(())
}
#[derive(PartialEq,Eq)]
struct PackImage{files:BTreeMap<String,Vec<u8>>,ids:BTreeMap<String,(u64,u64)>,directory:(u64,u64),mount:u64}
fn physical_id(m:&cap_std::fs::Metadata)->(u64,u64){(CapMetadataExt::dev(m),CapMetadataExt::ino(m))}
fn read_pack_files(path:&Path,len:usize,c:&Cancel)->Result<PackImage>{
    let root=open_root(path)?;let objects=root.open_dir_nofollow("objects").map_err(|_|failed())?;same_volume_directory(&root,&objects)?;
    let dir=objects.open_dir_nofollow("pack").map_err(|_|failed())?;same_volume_directory(&objects,&dir)?;
    let directory=physical_id(&dir.dir_metadata().map_err(|_|failed())?);let mount=dir_mount(&dir)?;
    let mut files=BTreeMap::new();let mut ids=BTreeMap::new();let mut budget=128*MIB;
    for name in names(&dir)?{
        if *c.borrow(){return Err(canceled());}
        let (prefix,ext)=name.rsplit_once('.').ok_or_else(unsupported)?;
        let id=prefix.strip_prefix("pack-").ok_or_else(unsupported)?;
        if !hex(id,len)||!matches!(ext,"pack"|"idx"|"rev"|"bitmap"){return Err(unsupported());}
        let before=dir.symlink_metadata(&name).map_err(|_|failed())?;
        if !before.is_file()||before.len()>budget{return Err(if before.is_file(){limited()}else{unsupported()});}
        let mut opts=cap_std::fs::OpenOptions::new();opts.read(true).follow(FollowSymlinks::No);
        #[cfg(unix)]{use cap_std::fs::OpenOptionsExt;opts.custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);}
        let mut f=dir.open_with(&name,&opts).map_err(|_|unsupported())?;same_volume_regular_file(&dir,&f)?;
        let opened=f.metadata().map_err(|_|failed())?;
        let same=|x:&cap_std::fs::Metadata|x.is_file()&&CapMetadataExt::nlink(x)==1&&physical_id(x)==physical_id(&opened)&&x.len()==opened.len()&&x.modified().ok().zip(opened.modified().ok()).is_some_and(|(a,b)|a==b);
        if !same(&before){return Err(failed());}
        let mut raw=Vec::new();let mut buf=[0u8;32*1024];loop{
            if *c.borrow(){return Err(canceled());}let n=f.read(&mut buf).map_err(|_|failed())?;if n==0{break;}
            if raw.len() as u64+n as u64>budget{return Err(limited());}raw.extend_from_slice(&buf[..n]);
        }
        if raw.len() as u64!=opened.len()||!same(&f.metadata().map_err(|_|failed())?)||!same(&dir.symlink_metadata(&name).map_err(|_|failed())?){return Err(failed());}
        budget-=raw.len() as u64;ids.insert(name.clone(),physical_id(&opened));files.insert(name,raw);
    }
    let fresh=root.open_dir_nofollow("objects").map_err(|_|failed())?.open_dir_nofollow("pack").map_err(|_|failed())?;
    if physical_id(&fresh.dir_metadata().map_err(|_|failed())?)!=directory||dir_mount(&fresh)?!=mount{return Err(failed());}
    Ok(PackImage{files,ids,directory,mount})
}
fn pack_pairs(files:&BTreeMap<String,Vec<u8>>,prefix:&str)->Result<Vec<String>>{
    let ids=files.keys().filter_map(|name|name.strip_prefix(prefix).and_then(|s|s.strip_suffix(".idx"))).map(str::to_owned).collect::<Vec<_>>();
    let packs=files.keys().filter(|name|name.starts_with(prefix)&&name.ends_with(".pack")).count();
    if ids.len()!=packs||ids.iter().any(|id|!files.contains_key(&format!("{prefix}{id}.pack"))){return Err(unsupported());}
    if packs>PACK_LIMIT{return Err(limited());}
    Ok(ids)
}
fn parse_required(raw:&[u8],len:usize)->Result<BTreeSet<String>>{
    let body=raw.strip_suffix(b"\n").ok_or_else(unsupported)?;let mut required=BTreeSet::new();
    for row in body.split(|b|*b==b'\n'){
        let oid=std::str::from_utf8(row).map_err(|_|unsupported())?;
        if !hex(oid,len)||oid.bytes().all(|b|b==b'0')||!required.insert(oid.to_owned()){return Err(unsupported());}
        if required.len()>ROW_LIMIT{return Err(limited());}
    }
    if required.is_empty(){return Err(unsupported());}Ok(required)
}
struct OutputAssessment{state:State,packs:Vec<MaintenanceRepackRow>,bytes:u64,missing:u32}
impl OutputAssessment{
    fn refused(state:State,missing:u32)->Self{Self{state,packs:vec![],bytes:0,missing}}
}
// Exact private reference records only. No source filename or raw diagnostic
// leaves this parser. Empty stdout is permitted for a failed show-ref prefix,
// but not a fabricated packed-refs file.
fn private_pack_ref_map(raw:&[u8],len:usize,packed:bool)->Result<BTreeMap<String,String>>{
    let mut observed=BTreeMap::new();
    if raw.is_empty(){return if packed{Err(failed())}else{Ok(observed)};}
    let text=std::str::from_utf8(raw).map_err(|_|failed())?;
    let body=text.strip_suffix('\n').ok_or_else(failed)?;
    let mut header=false;let mut peel=false;
    for line in body.split('\n'){
        if packed&&line.starts_with('#'){
            if header||!observed.is_empty()||!line.starts_with("# pack-refs with:"){return Err(failed());}
            header=true;peel=false;continue;
        }
        if packed&&line.starts_with('^'){
            if !peel||!hex(&line[1..],len){return Err(failed());}
            peel=false;continue;
        }
        let (oid,name)=line.split_once(' ').ok_or_else(failed)?;
        if !hex(oid,len)||oid.bytes().all(|b|b==b'0')||
            !name.strip_prefix("refs/gitdock-pack-preview/").is_some_and(|s|!s.is_empty()&&s.len()<=10&&s.bytes().all(|b|b.is_ascii_digit()))||
            observed.insert(name.into(),oid.into()).is_some()||observed.len()>ROW_LIMIT{return Err(failed());}
        peel=true;
    }
    Ok(observed)
}
fn private_pack_refs_loose_exact(path:&Path,expected:&BTreeMap<String,String>)->Result<()>{
    let root=open_root(path)?;
    let refs=root.open_dir_nofollow("refs").map_err(|_|failed())?;same_volume_directory(&root,&refs)?;
    let dir=refs.open_dir_nofollow("gitdock-pack-preview").map_err(|_|failed())?;same_volume_directory(&refs,&dir)?;
    let actual=names(&dir)?;if actual.len()!=expected.len(){return Err(failed());}
    let mut budget=8*MIB;
    for (key,oid) in expected{
        let leaf=key.strip_prefix("refs/gitdock-pack-preview/").ok_or_else(failed)?;
        if !actual.iter().any(|s|s==leaf)||read_file(&dir,leaf,&mut budget)?!=format!("{oid}\n").as_bytes(){return Err(failed());}
    }
    Ok(())
}
impl Git{
    async fn required_repack_objects(&self,ctx:&Context,path:&Path,roots:&Roots,index:Option<[u8;32]>,c:&Cancel)->Result<BTreeSet<String>>{
        let head=roots.head.as_ref().ok_or_else(unsupported)?;
        if roots.ids.is_empty()||!roots.ids.contains(head){return Err(unsupported());}
        let root=open_root(path)?;let mut budget=1024;
        if read_file(&root,"HEAD",&mut budget)?!=format!("{head}\n").as_bytes(){return Err(unsupported());}
        if crate::staged_index::capture(path,None,c)?!=index{return Err(failure(ErrorCode::StaleContext,"私有索引快照变化；预演不通过"));}
        let args=["for-each-ref","--format=%(refname)%00%(objectname)"].map(str::to_owned);
        let(code,raw)=self.run_child(self.command(Some(path),&args),None,c.clone(),Duration::from_secs(15),true,Some(path),OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(unsupported());}
        let mut observed=BTreeMap::new();
        for row in raw.strip_suffix(b"\n").ok_or_else(unsupported)?.split(|b|*b==b'\n'){
            let mut fields=row.split(|b|*b==0);let name=std::str::from_utf8(fields.next().ok_or_else(unsupported)?).map_err(|_|unsupported())?;
            let oid=std::str::from_utf8(fields.next().ok_or_else(unsupported)?).map_err(|_|unsupported())?;
            if fields.next().is_some()||!hex(oid,ctx.oid_len)||observed.insert(name.to_owned(),oid.to_owned()).is_some()||observed.len()>ROW_LIMIT{return Err(unsupported());}
        }
        let expected=roots.ids.iter().enumerate().map(|(i,oid)|(format!("refs/gitdock-preview/{i}"),oid.clone())).collect::<BTreeMap<_,_>>();
        if observed!=expected{return Err(unsupported());}
        let mut direct=roots.ids.clone();
        if index.is_some(){
            let args=["ls-files","--stage","--sparse","-z"].map(str::to_owned);
            let(code,raw)=self.run_child(self.command(Some(path),&args),None,c.clone(),Duration::from_secs(15),true,Some(path),OUTPUT_LIMIT).await?;
            if code!=Some(0){return Err(unsupported());}
            for row in super::index_inspect::parse_rows(&raw,ctx.oid_len,b"",false)?{
                // This bounded completeness profile refuses ambiguous index
                // layers, sparse trees and foreign gitlink IDs.
                if row.stages.len()!=1||row.stages[0].stage!=0||!matches!(row.stages[0].mode,0o100644|0o100755|0o120000){return Err(unsupported());}
                direct.insert(row.stages[0].oid.clone());
            }
        }
        let mut args=vec!["rev-list".into(),"--objects".into(),"--all".into(),"--no-object-names".into()];
        if index.is_some(){args.push("--indexed-objects".into());}
        let(code,raw)=self.run_child(self.command(Some(path),&args),None,c.clone(),Duration::from_secs(15),true,Some(path),OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(unsupported());}
        let required=parse_required(&raw,ctx.oid_len)?;
        if !direct.is_subset(&required)||crate::staged_index::capture(path,None,c)?!=index{return Err(unsupported());}
        Ok(required)
    }
    async fn verify_repack_output(&self,ctx:&Context,path:&Path,files:&BTreeMap<String,Vec<u8>>,before_ids:&[String],before_image:&PackImage,roots:&Roots,index:Option<[u8;32]>,required:&BTreeSet<String>,c:&Cancel)->Result<OutputAssessment>{
        let after=read_pack_files(path,ctx.oid_len,c)?;
        if after.directory!=before_image.directory||after.mount!=before_image.mount{return Ok(OutputAssessment::refused(State::MaintenanceRepackOutputChanged,0));}
        let after_ids=match pack_pairs(&after.files,"pack-"){
            Ok(ids)=>ids,
            Err(e)if e.code==ErrorCode::Unsupported as i32=>return Ok(OutputAssessment::refused(State::MaintenanceRepackPairIncomplete,0)),
            Err(e)=>return Err(e),
        };
        // A sidecar without its exact primary pack/index pair is an
        // incomplete output too; no ignored orphan auxiliary files.
        if after.files.keys().any(|name|name.strip_suffix(".rev").or_else(||name.strip_suffix(".bitmap")).is_some_and(|prefix|!after.files.contains_key(&format!("{prefix}.pack"))||!after.files.contains_key(&format!("{prefix}.idx")))){
            return Ok(OutputAssessment::refused(State::MaintenanceRepackPairIncomplete,0));
        }
        for id in before_ids{for ext in ["pack","idx"]{
            let name=format!("pack-{id}.{ext}");
            if after.files.get(&name)!=files.get(&format!("pack/{name}"))||after.ids.get(&name)!=before_image.ids.get(&name){return Ok(OutputAssessment::refused(State::MaintenanceRepackRetainedPairChanged,0));}
        }}
        let mut packs=Vec::new();let mut verified_objects=0usize;let mut covered=BTreeSet::new();
        for id in after_ids{
            let Some(rows)=self.verify_capture(ctx,&id,path,c).await?else{return Ok(OutputAssessment::refused(State::MaintenanceRepackOutputVerifyRefused,0))};
            verified_objects=verified_objects.checked_add(rows.len()).ok_or_else(limited)?;if verified_objects>ROW_LIMIT{return Err(limited());}
            let mut pair_objects=BTreeSet::new();
            for row in &rows{if !hex(&row.oid,ctx.oid_len)||row.oid.bytes().all(|b|b==b'0')||!pair_objects.insert(row.oid.clone()){return Ok(OutputAssessment::refused(State::MaintenanceRepackOutputVerifyRefused,0));}}
            if pair_objects.is_empty(){return Ok(OutputAssessment::refused(State::MaintenanceRepackOutputVerifyRefused,0));}
            covered.extend(pair_objects);
            packs.push(MaintenanceRepackRow{existing:before_ids.contains(&id),bytes:after.files[&format!("pack-{id}.pack")].len() as u64+after.files[&format!("pack-{id}.idx")].len() as u64,pack_id:id,objects:rows.len() as u32});
        }
        if read_pack_files(path,ctx.oid_len,c)?!=after{return Ok(OutputAssessment::refused(State::MaintenanceRepackOutputChanged,0));}
        let observed=self.required_repack_objects(ctx,path,roots,index,c).await?;
        if &observed!=required{return Ok(OutputAssessment::refused(State::MaintenanceRepackRequiredSetChanged,0));}
        let missing=required.difference(&covered).count();
        if missing!=0{return Ok(OutputAssessment::refused(State::MaintenanceRepackRequiredObjectMissing,missing as u32));}
        if read_pack_files(path,ctx.oid_len,c)?!=after{return Ok(OutputAssessment::refused(State::MaintenanceRepackOutputChanged,0));}
        Ok(OutputAssessment{state:State::MaintenanceRepackVerified,packs,missing:0,bytes:after.files.iter().filter(|(n,_)|n.ends_with(".pack")||n.ends_with(".idx")).map(|(_,v)|v.len() as u64).sum()})
    }
    pub async fn maintenance_repack_preview(&self,ctx:&Context,q:&MaintenanceSpaceQuery,cancel:Cancel)->Result<MaintenanceRepackPreview>{
        if *cancel.borrow(){return Err(canceled());}
        let identity=preview_context_identity(ctx)?;
        let stale=||failure(ErrorCode::StaleContext,"仓库物理身份或当前 HEAD 已变化，请重新打开；未生成预演结果");
        if ctx.opened_identity!=Some(identity){return Err(stale());}
        if !is_oid(&ctx.repo.head_oid,ctx.oid_len){return Err(unsupported());}
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let roots=capture_roots(ctx,&q.tree_id,false,&cancel)?;
        // Bind the actual raw captured HEAD and physical context to the
        // repository that was opened, not a new same-path repo or new tip.
        if roots.head.as_deref()!=Some(ctx.repo.head_oid.as_str())||preview_context_identity(ctx)?!=identity{return Err(stale());}
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;
        let path=scratch.path();write_roots(path,&roots,&cancel)?;
        let index=if !ctx.repo.bare{crate::staged_index::capture(Path::new(&ctx.repo.git_dir),Some(&path.join("index")),&cancel)?}else{None};
        let before_ids=pack_pairs(&files,"pack/pack-")?;
        for id in &before_ids{
            if self.verify_capture(ctx,id,path,&cancel).await?.is_none(){return Err(failure(ErrorCode::GitFailed,"原包未通过校验，未开始模拟重新打包"));}
        }
        // Verify all object size headers before running potentially expanding
        // compression. Limit aggregate uncompressed bytes and object count.
        let raw=self.query(path,&["cat-file","--batch-all-objects","--batch-check=%(objectname) %(objecttype) %(objectsize)"],&cancel).await?;
        let text=std::str::from_utf8(&raw).map_err(|_|failed())?;
        let mut total=0u64;let mut count=0;
        for line in text.lines(){
            let cols=line.split_ascii_whitespace().collect::<Vec<_>>();
            if cols.len()!=3||!hex(cols[0],ctx.oid_len)||!matches!(cols[1],"commit"|"tree"|"blob"|"tag"){return Err(failed());}
            total=total.checked_add(cols[2].parse::<u64>().map_err(|_|failed())?).ok_or_else(limited)?;count+=1;
            if total>128*MIB||count>ROW_LIMIT{return Err(limited());}
        }
        let available=fs2::available_space(path).map_err(|_|failed())?;
        if available<256*MIB{return Err(failure(ErrorCode::ResourceLimit,"私有模拟空间不足，未开始重新打包"));}
        let before_image=read_pack_files(path,ctx.oid_len,&cancel)?;
        for id in &before_ids{for ext in ["pack","idx"]{let name=format!("pack-{id}.{ext}");if before_image.files.get(&name)!=files.get(&format!("pack/{name}")){return Err(failed());}}}
        let required=self.required_repack_objects(ctx,path,&roots,index,&cancel).await?;
        let args=vec!["repack".into(),"-a".into(),"-q".into()];
        let (code,_)=self.run_child(self.command(Some(path),&args),None,cancel.clone(),Duration::from_secs(20),true,Some(path),OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failure(ErrorCode::GitFailed,"私有模拟重新打包未完成；源仓库未修改"));}
        let assessed=self.verify_repack_output(ctx,path,&files,&before_ids,&before_image,&roots,index,&required,&cancel).await?;
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files||capture_roots(ctx,&q.tree_id,false,&cancel)?!=roots||
            (!ctx.repo.bare&&crate::staged_index::capture(Path::new(&ctx.repo.git_dir),None,&cancel)?!=index)||
            preview_context_identity(ctx)?!=identity{
            return Err(failure(ErrorCode::StaleContext,"源对象或引用、暂存索引或仓库物理身份已变化，模拟结果失效"));
        }
        // This compares root identity and source observations, not every
        // individual source file's physical identity or an external lock.
        if *cancel.borrow(){return Err(canceled());}
        Ok(MaintenanceRepackPreview{tree_id:q.tree_id.clone(),verified:assessed.state==State::MaintenanceRepackVerified,available_bytes:available,
            before_bytes:files.iter().filter(|(n,_)|n.ends_with(".pack")||n.ends_with(".idx")).map(|(_,v)|v.len() as u64).sum(),
            after_bytes:assessed.bytes,packs:assessed.packs,verification_state:assessed.state as i32,required_objects:required.len() as u32,missing_required_objects:assessed.missing})
    }
    pub async fn maintenance_pack_refs_preview(&self,ctx:&Context,q:&MaintenanceSpaceQuery,cancel:Cancel)->Result<MaintenancePackRefsPreview>{
        if *cancel.borrow(){return Err(canceled());}
        let identity=preview_context_identity(ctx)?;
        let stale=||failure(ErrorCode::StaleContext,"源对象、引用或仓库物理身份已变化，模拟结果失效");
        if ctx.opened_identity!=Some(identity){return Err(stale());}
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let roots=capture_roots(ctx,&q.tree_id,true,&cancel)?;
        if !roots.matches_opened_head(ctx)||preview_context_identity(ctx)?!=identity{return Err(stale());}
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;
        let path=scratch.path();let dir=path.join("refs/gitdock-pack-preview");std::fs::create_dir_all(&dir).map_err(|_|failed())?;
        let mut expected=BTreeMap::new();let mut rows=Vec::new();
        for (name,(oid,loose,packed,symbolic)) in &roots.effective{
            if *cancel.borrow(){return Err(canceled());}
            if !*symbolic{
                // Never reuse source filenames as write paths (including
                // OS-specific special names). Every mapping has a safe surrogate.
                let key=format!("refs/gitdock-pack-preview/{}",expected.len());
                std::fs::write(path.join(&key),format!("{oid}\n")).map_err(|_|failed())?;
                expected.insert(key,oid.clone());
            }
            rows.push(MaintenancePackRefsRow{display_name:display(name,256),oid:oid.clone(),loose:*loose,packed:*packed,symbolic:*symbolic,candidate:!*symbolic});
        }
        let mut missing_direct_count=0;
        if !expected.is_empty(){
            private_pack_refs_loose_exact(path,&expected)?;
            let private_root=open_root(path)?;
            match private_root.symlink_metadata("packed-refs"){
                Err(e) if e.kind()==std::io::ErrorKind::NotFound=>{},
                _=>return Err(failed()),
            }
            let show=["show-ref".to_owned()];
            let before=self.run_child_diagnostic(self.command(Some(path),&show),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT,true).await?;
            let before_map=private_pack_ref_map(&before.1,ctx.oid_len,false)?;
            // Existing VERIFIED still requires complete, successful native
            // show-ref. One exact known missing surrogate is permitted to
            // proceed only on this private copy to observe actual incomplete
            // output; all other failures are hard refusals.
            let missing=if before.0==Some(0)&&before.2.is_empty()&&before_map==expected{None}
            else if before.0==Some(128)&&before_map.iter().all(|(key,oid)|expected.get(key)==Some(oid)){
                let key=expected.iter().find_map(|(key,oid)|{
                    let exact=format!("fatal: git show-ref: bad ref {key} ({oid})\n");
                    (before.2==exact.as_bytes()&&!before_map.contains_key(key)).then(||key.clone())
                }).ok_or_else(failed)?;
                Some(key)
            }else{return Err(failed())};
            let args=vec!["pack-refs".into(),"--all".into(),"--no-prune".into()];
            let (code,stdout,stderr)=self.run_child_diagnostic(self.command(Some(path),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT,true).await?;
            if code!=Some(0)||!stdout.is_empty(){return Err(failure(ErrorCode::GitFailed,"私有引用打包模拟未完成；源仓库未修改"));}
            let after=self.run_child_diagnostic(self.command(Some(path),&show),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT,true).await?;
            if before!=after{return Err(failed());}
            private_pack_refs_loose_exact(path,&expected)?;
            let root=open_root(path)?;let mut budget=8*MIB;
            let raw=read_file(&root,"packed-refs",&mut budget)?;
            let observed=private_pack_ref_map(&raw,ctx.oid_len,true)?;
            if let Some(key)=missing{
                let mut partial=expected.clone();partial.remove(&key);
                let exact=format!("error: {key} does not point to a valid object!\n");
                // Only real nonempty strict-subset output with one exact
                // omitted expected mapping and native diagnostic can be
                // called incomplete. No output/candidate rows/filterable
                // IDs or plan authority escape this refusal.
                if partial.is_empty()||observed!=partial||stderr!=exact.as_bytes(){return Err(failed());}
                missing_direct_count=1;
            }else if !stderr.is_empty()||observed!=expected{return Err(failed());}
        }
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files||capture_roots(ctx,&q.tree_id,true,&cancel)?!=roots||
            preview_context_identity(ctx)?!=identity{return Err(stale());}
        if *cancel.borrow(){return Err(canceled());}
        if missing_direct_count!=0{
            return Ok(MaintenancePackRefsPreview{tree_id:q.tree_id.clone(),verified:false,direct_count:0,rows:vec![],
                verification_state:RefState::MaintenancePackRefsOutputIncomplete as i32,missing_direct_count});
        }
        Ok(MaintenancePackRefsPreview{tree_id:q.tree_id.clone(),verified:true,direct_count:expected.len() as u32,rows,
            verification_state:RefState::MaintenancePackRefsVerified as i32,missing_direct_count:0})
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn raw_oid(raw:Vec<u8>)->String{String::from_utf8(raw).unwrap().trim().to_owned()}
    #[tokio::test]
    async fn actual_private_repack_missing_index_and_whole_new_pair_refused_both_formats(){
        use std::{fs,process::Command as FixtureCommand};
        let exe=std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|d|d.join(if cfg!(windows){"git.exe"}else{"git"})).find(|p|p.is_file()).unwrap().canonicalize().unwrap();
        let fixture=|root:&Path,args:&[&str]|{
            let mut command=FixtureCommand::new(&exe);
            for (k,_) in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){command.env_remove(k);}}
            let out=command.current_dir(root).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).env("GIT_ATTR_NOSYSTEM","1").env("GIT_OPTIONAL_LOCKS","0").args(["-c","maintenance.auto=false","-c","gc.auto=0","-c","core.autocrlf=false","-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false"]).args(args).output().unwrap();
            assert!(out.status.success(),"native fixture command failed");out.stdout
        };
        fn seal(root:&Path)->BTreeMap<PathBuf,Option<Vec<u8>>>{
            fn visit(root:&Path,path:&Path,files:&mut BTreeMap<PathBuf,Option<Vec<u8>>>){
                for entry in fs::read_dir(path).unwrap(){let entry=entry.unwrap();let path=entry.path();let key=path.strip_prefix(root).unwrap().to_path_buf();let ty=entry.file_type().unwrap();assert!(!ty.is_symlink());if ty.is_dir(){files.insert(key,None);visit(root,&path,files);}else{files.insert(key,Some(fs::read(path).unwrap()));}}
            }let mut files=BTreeMap::new();visit(root,root,&mut files);files
        }
        let (_send,c)=tokio::sync::watch::channel(false);
        let g=Git::probe(exe.to_str().unwrap(),c.clone()).await.unwrap();
        for format in ["sha1","sha256"]{
            let source=crate::test_repository::TempDir::new().unwrap();let dir=source.path();
            fixture(dir,&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
            fs::write(dir.join("file"),b"original packed source\n").unwrap();fixture(dir,&["add","file"]);fixture(dir,&["commit","-qm","old"]);
            fixture(dir,&["repack","-a"]);fs::write(dir.join("file"),b"new reachable file\n").unwrap();fixture(dir,&["commit","-qam","new"]);
            fs::write(dir.join("staged"),b"distinct staged only object\n").unwrap();fixture(dir,&["add","staged"]);
            let staged=raw_oid(fixture(dir,&["rev-parse","--verify",":staged"]));
            let ctx=g.open(dir.to_str().unwrap(),true,c.clone()).await.unwrap();let tree=ctx.repo.tree_id.clone();
            let source_before=seal(dir);let files=snapshot(&ctx,&tree,&c,None).unwrap();let roots=capture_roots(&ctx,&tree,false,&c).unwrap();
            let scratch=g.maintenance_copy(&ctx,&tree,&files,&c).await.unwrap();let private=scratch.path();write_roots(private,&roots,&c).unwrap();
            let index=crate::staged_index::capture(Path::new(&ctx.repo.git_dir),Some(&private.join("index")),&c).unwrap();
            let before_ids=pack_pairs(&files,"pack/pack-").unwrap();assert!(!before_ids.is_empty());
            let before_image=read_pack_files(private,ctx.oid_len,&c).unwrap();
            let required=g.required_repack_objects(&ctx,private,&roots,index,&c).await.unwrap();assert!(required.contains(&staged));
            let args=["repack","-a","-q"].map(str::to_owned);
            let(code,_)=g.run_child(g.command(Some(private),&args),None,c.clone(),Duration::from_secs(20),true,Some(private),OUTPUT_LIMIT).await.unwrap();assert_eq!(code,Some(0));
            let good=g.verify_repack_output(&ctx,private,&files,&before_ids,&before_image,&roots,index,&required,&c).await.unwrap();
            assert_eq!(good.state,State::MaintenanceRepackVerified);assert_eq!(good.missing,0);assert!(good.bytes>0&&good.packs.iter().any(|p|p.existing));
            let mut selected=None;
            for p in &good.packs{if !p.existing&&g.verify_capture(&ctx,&p.pack_id,private,&c).await.unwrap().unwrap().iter().any(|r|r.oid==staged){selected=Some(p.pack_id.clone());break;}}
            let id=selected.expect("actual new pack contains staged-only object");
            let pack=private.join(format!("objects/pack/pack-{id}.pack"));let idx=private.join(format!("objects/pack/pack-{id}.idx"));
            let pack_raw=fs::read(&pack).unwrap();let idx_raw=fs::read(&idx).unwrap();
            let held_idx=private.join("fixture-held-new-index");let held_pack=private.join("fixture-held-new-pack");
            // Independent fixture actor only: preserve actual output bytes,
            // remove visibility of exactly the NEW index, no source cleanup.
            fs::rename(&idx,&held_idx).unwrap();
            let missing_idx=g.verify_repack_output(&ctx,private,&files,&before_ids,&before_image,&roots,index,&required,&c).await.unwrap();
            assert_eq!(missing_idx.state,State::MaintenanceRepackPairIncomplete);assert!(missing_idx.packs.is_empty()&&missing_idx.bytes==0);
            assert_eq!(fs::read(&held_idx).unwrap(),idx_raw);assert_eq!(fs::read(&pack).unwrap(),pack_raw);
            assert_eq!(seal(dir),source_before);
            fs::rename(&held_idx,&idx).unwrap();
            // A complete remaining old pair must NOT be mistaken for a
            // complete output inventory when the whole new pair is absent.
            fs::rename(&idx,&held_idx).unwrap();fs::rename(&pack,&held_pack).unwrap();
            let mut held_aux=Vec::new();
            for ext in ["rev","bitmap"]{let p=private.join(format!("objects/pack/pack-{id}.{ext}"));if p.exists(){let raw=fs::read(&p).unwrap();let held=private.join(format!("fixture-held-new-{ext}"));fs::rename(p,&held).unwrap();held_aux.push((held,raw));}}
            let missing_pair=g.verify_repack_output(&ctx,private,&files,&before_ids,&before_image,&roots,index,&required,&c).await.unwrap();
            assert_eq!(missing_pair.state,State::MaintenanceRepackRequiredObjectMissing);assert!(missing_pair.missing>0&&missing_pair.packs.is_empty()&&missing_pair.bytes==0);
            let retained=read_pack_files(private,ctx.oid_len,&c).unwrap();
            for old in &before_ids{for ext in ["pack","idx"]{let name=format!("pack-{old}.{ext}");assert_eq!(retained.files.get(&name),before_image.files.get(&name));assert_eq!(retained.ids.get(&name),before_image.ids.get(&name));}}
            assert_eq!(fs::read(&held_pack).unwrap(),pack_raw);assert_eq!(fs::read(&held_idx).unwrap(),idx_raw);for(held,raw)in held_aux{assert_eq!(fs::read(held).unwrap(),raw);}assert_eq!(seal(dir),source_before);
        }
    }
    #[test]
    fn required_repack_ids_reject_truncated_duplicate_or_zero(){
        for len in [40,64]{let id="a".repeat(len);assert_eq!(parse_required(format!("{id}\n").as_bytes(),len).unwrap().len(),1);
            for raw in [id.clone(),format!("{id}\n{id}\n"),format!("{}\n","0".repeat(len)),format!("{id} path\n"),String::new()]{assert!(parse_required(raw.as_bytes(),len).is_err());}}
    }
}
