//! Maintenance diagnostics run on an independent bounded object-store copy.
//! Only exact object filenames from the opened ordinary repository are read.
use super::*;
use crate::pb::{MaintenanceSpaceQuery,MaintenanceSpace,MaintenancePackQuery,MaintenancePack,MaintenancePackRow};
use cap_fs_ext::{DirExt,FollowSymlinks,OpenOptionsFollowExt};
use cap_std::fs::{Dir,OpenOptions};
use std::{collections::BTreeMap,io::{Read,Write}};
const BYTE_CAP:u64=64*1024*1024;
const FILE_CAP:usize=10000;
const ROW_CAP:usize=5000;
fn inaccessible()->Failure{failure(ErrorCode::GitFailed,"对象目录或文件不可读，请检查权限与路径；未生成统计结果")}


fn hex(s:&str,n:usize)->bool{s.len()==n&&s.bytes().all(|b|matches!(b,b'0'..=b'9'|b'a'..=b'f'))}
fn read_file(dir:&Dir,name:&str,budget:&mut u64)->Result<Vec<u8>>{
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
fn names(dir:&Dir)->Result<Vec<String>>{
    let mut names=Vec::new();
    for entry in dir.entries().map_err(|_|inaccessible())?{
        if names.len()>=FILE_CAP{return Err(limited());}
        names.push(entry.map_err(|_|failed())?.file_name().into_string().map_err(|_|unsupported())?);
    }
    names.sort();Ok(names)
}
fn snapshot(ctx:&Context,id:&str,cancel:&Cancel,only:Option<&str>)->Result<BTreeMap<String,Vec<u8>>>{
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
impl Git{
    async fn maintenance_copy(&self,ctx:&Context,id:&str,files:&BTreeMap<String,Vec<u8>>,cancel:&Cancel)->Result<cache_lease::Cache>{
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
    pub async fn maintenance_pack(&self,ctx:&Context,q:&MaintenancePackQuery,cancel:Cancel)->Result<MaintenancePack>{
        if !hex(&q.pack_id,ctx.oid_len){return Err(invalid());}
        let files=snapshot(ctx,&q.tree_id,&cancel,Some(&q.pack_id))?;
        let mut out=MaintenancePack{tree_id:q.tree_id.clone(),pack_id:q.pack_id.clone(),..Default::default()};
        if !files.contains_key(&format!("pack/pack-{}.idx",q.pack_id))||!files.contains_key(&format!("pack/pack-{}.pack",q.pack_id)){out.missing_pair=true;return Ok(out);}
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;
        let idx=format!("objects/pack/pack-{}.idx",q.pack_id);
        let args=vec!["verify-pack".into(),"-v".into(),idx];
        let (code,raw)=self.run_child(self.command(Some(scratch.path()),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code==Some(0){
            let text=std::str::from_utf8(&raw).map_err(|_|failed())?;
            for line in text.lines(){
                let cols=line.split_ascii_whitespace().collect::<Vec<_>>();
                if cols.is_empty()||!hex(cols[0],ctx.oid_len){continue;}
                if cols.len()<5||!matches!(cols[1],"commit"|"tree"|"blob"|"tag"){return Err(failed());}
                if out.rows.len()>=ROW_CAP{return Err(limited());}
                let number=|i:usize|cols[i].parse::<u64>().map_err(|_|failed());
                out.rows.push(MaintenancePackRow{oid:cols[0].into(),object_type:cols[1].into(),bytes:number(2)?,packed_bytes:number(3)?,offset:number(4)?});
            }
            if out.rows.is_empty(){return Err(failed());}
            out.verified=true;
        }
        if snapshot(ctx,&q.tree_id,&cancel,Some(&q.pack_id))?!=files{return Err(failure(ErrorCode::StaleContext,"包文件已变化，请刷新"));}
        Ok(out)
    }
}
