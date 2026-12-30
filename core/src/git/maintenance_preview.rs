//! Simulate repack/pack-refs solely on private verified object snapshots.
//! Source storage is observed again, not locked or authorized for execution.
use super::*;
use super::maintenance::{snapshot,names,read_file,hex};
use super::maintenance_integrity::{capture_roots,Roots};
use crate::pb::{MaintenanceSpaceQuery,MaintenanceRepackPreview,MaintenanceRepackRow,MaintenancePackRefsPreview,MaintenancePackRefsRow};
use cap_std::{ambient_authority,fs::Dir};
use std::collections::BTreeMap;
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
fn read_pack_files(path:&Path,len:usize)->Result<BTreeMap<String,Vec<u8>>>{
    let dir=Dir::open_ambient_dir(path.join("objects/pack"),ambient_authority()).map_err(|_|failed())?;
    let mut out=BTreeMap::new();let mut budget=128*MIB;
    for name in names(&dir)?{
        let (prefix,ext)=name.rsplit_once('.').ok_or_else(unsupported)?;
        let id=prefix.strip_prefix("pack-").ok_or_else(unsupported)?;
        if !hex(id,len)||!matches!(ext,"pack"|"idx"|"rev"|"bitmap"){return Err(unsupported());}
        let raw=read_file(&dir,&name,&mut budget)?;out.insert(name,raw);
    }
    Ok(out)
}
fn pack_pairs(files:&BTreeMap<String,Vec<u8>>,prefix:&str)->Result<Vec<String>>{
    let ids=files.keys().filter_map(|name|name.strip_prefix(prefix).and_then(|s|s.strip_suffix(".idx"))).map(str::to_owned).collect::<Vec<_>>();
    let packs=files.keys().filter(|name|name.starts_with(prefix)&&name.ends_with(".pack")).count();
    if ids.len()!=packs||ids.iter().any(|id|!files.contains_key(&format!("{prefix}{id}.pack"))){return Err(unsupported());}
    if packs>PACK_LIMIT{return Err(limited());}
    Ok(ids)
}
impl Git{
    pub async fn maintenance_repack_preview(&self,ctx:&Context,q:&MaintenanceSpaceQuery,cancel:Cancel)->Result<MaintenanceRepackPreview>{
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let roots=capture_roots(ctx,&q.tree_id,false,&cancel)?;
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
        let args=vec!["repack".into(),"-a".into(),"-q".into()];
        let (code,_)=self.run_child(self.command(Some(path),&args),None,cancel.clone(),Duration::from_secs(20),true,Some(path),OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failure(ErrorCode::GitFailed,"私有模拟重新打包未完成；源仓库未修改"));}
        let after=read_pack_files(path,ctx.oid_len)?;
        let after_ids=pack_pairs(&after,"pack-")?;
        // The no-delete policy is independently checked in the scratch.
        for id in &before_ids{
            for ext in ["pack","idx"]{
                let name=format!("pack-{id}.{ext}");
                if after.get(&name)!=files.get(&format!("pack/{name}")){return Err(failed());}
            }
        }
        let mut packs=Vec::new();let mut verified_objects=0usize;
        for id in after_ids{
            let Some(rows)=self.verify_capture(ctx,&id,path,&cancel).await?else{return Err(failure(ErrorCode::GitFailed,"模拟所得包未通过校验；源仓库未修改"))};
            verified_objects+=rows.len();if verified_objects>ROW_LIMIT{return Err(limited());}
            packs.push(MaintenanceRepackRow{existing:before_ids.contains(&id),bytes:after[&format!("pack-{id}.pack")].len() as u64+after[&format!("pack-{id}.idx")].len() as u64,
                pack_id:id,objects:rows.len() as u32});
        }
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files||capture_roots(ctx,&q.tree_id,false,&cancel)?!=roots||
            (!ctx.repo.bare&&crate::staged_index::capture(Path::new(&ctx.repo.git_dir),None,&cancel)?!=index){
            return Err(failure(ErrorCode::StaleContext,"源对象或引用、暂存索引已变化，模拟结果失效"));
        }
        Ok(MaintenanceRepackPreview{tree_id:q.tree_id.clone(),verified:true,available_bytes:available,
            before_bytes:files.iter().filter(|(n,_)|n.ends_with(".pack")||n.ends_with(".idx")).map(|(_,v)|v.len() as u64).sum(),
            after_bytes:after.iter().filter(|(n,_)|n.ends_with(".pack")||n.ends_with(".idx")).map(|(_,v)|v.len() as u64).sum(),packs})
    }
    pub async fn maintenance_pack_refs_preview(&self,ctx:&Context,q:&MaintenanceSpaceQuery,cancel:Cancel)->Result<MaintenancePackRefsPreview>{
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let roots=capture_roots(ctx,&q.tree_id,true,&cancel)?;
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
        if !expected.is_empty(){
            let before=self.query(path,&["show-ref"],&cancel).await?;
            let args=vec!["pack-refs".into(),"--all".into(),"--no-prune".into()];
            let (code,_)=self.run_child(self.command(Some(path),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
            if code!=Some(0){return Err(failure(ErrorCode::GitFailed,"私有引用打包模拟未完成；源仓库未修改"));}
            let after=self.query(path,&["show-ref"],&cancel).await?;
            if before!=after{return Err(failed());}
            for (key,oid) in &expected{if std::fs::read(path.join(key)).map_err(|_|failed())?!=format!("{oid}\n").as_bytes(){return Err(failed());}}
            let packed=std::fs::read_to_string(path.join("packed-refs")).map_err(|_|failed())?;
            let mut observed=BTreeMap::new();
            for line in packed.lines(){
                if line.starts_with('#')||line.starts_with('^'){continue;}
                let (oid,name)=line.split_once(' ').ok_or_else(failed)?;
                if !hex(oid,ctx.oid_len)||observed.insert(name.into(),oid.into()).is_some(){return Err(failed());}
            }
            if observed!=expected{return Err(failed());}
        }
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files||capture_roots(ctx,&q.tree_id,true,&cancel)?!=roots{
            return Err(failure(ErrorCode::StaleContext,"源对象或引用已变化，模拟结果失效"));
        }
        Ok(MaintenancePackRefsPreview{tree_id:q.tree_id.clone(),verified:true,direct_count:expected.len() as u32,rows})
    }
}
