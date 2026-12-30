//! Bounded integrity diagnostics, not a general health certificate.
//! Only validated OID roots from the direct files ref/log layout are replayed
//! in synthetic private refs. No source ref names, messages or identities
//! are given to Git, returned in IPC, or copied to disk.
use super::*;
use super::maintenance::{read_file,names,snapshot,hex};
use crate::pb::{MaintenanceIntegrity,MaintenanceIntegrityQuery,MaintenanceIntegrityRow,MaintenanceIntegrityKind as K};
use cap_fs_ext::DirExt;
use cap_std::fs::Dir;
use sha2::{Digest,Sha256};
use std::collections::{BTreeMap,BTreeSet};
const META_CAP:u64=8*1024*1024;
const ROOT_CAP:usize=4096;
const ROW_CAP:usize=4000;

fn safe_component(s:&str)->bool{
    !s.is_empty()&&s.len()<=255&&!s.starts_with('.')&&!s.ends_with('.')&&!s.ends_with(".lock")&&
    !s.contains("..")&&!s.contains("@{")&&!s.chars().any(|c|c.is_control()||c.is_whitespace()||matches!(c,'~'|'^'|':'|'?'|'*'|'['|'\\'))
}
fn valid_ref(s:&str)->bool{
    s.starts_with("refs/")&&s.len()<=1024&&s.split('/').all(safe_component)&&s!="refs/"
}
#[derive(Clone,Debug,Eq,PartialEq)]
pub(super) struct Roots{
    observed:BTreeMap<String,[u8;32]>,
    pub(super) ids:BTreeSet<String>,
    pub(super) head:Option<String>,
    pub(super) effective:BTreeMap<String,(String,bool,bool,bool)>,
}
impl Roots{
    // Deterministic bounded raw reference inventory digest; no paths or raw
    // contents leave the native reader. Reflogs are included only if captured.
    pub(super) fn observation_digest(&self)->[u8;32]{
        let mut h=Sha256::new();h.update(b"gitdock/observed-roots/v1");
        for (name,digest) in &self.observed{h.update((name.len() as u64).to_be_bytes());h.update(name.as_bytes());h.update(digest);}
        h.finalize().into()
    }

    // Compare the captured raw HEAD spelling (allow the existing parser's
    // optional final LF) and resolved exact commit against the opened scope.
    // No source Git invocation or independent reader is introduced.
    pub(super) fn matches_opened_head(&self,ctx:&Context)->bool{
        let resolved=self.head.as_deref().unwrap_or_default();
        if resolved!=ctx.repo.head_oid.as_str(){return false;}
        let raw=if ctx.head_ref_raw.is_empty(){if resolved.is_empty(){return false;}resolved.to_owned()}else{format!("ref: {}",ctx.head_ref_raw)};
        let a:[u8;32]=Sha256::digest(raw.as_bytes()).into();let b:[u8;32]=Sha256::digest(format!("{raw}\n").as_bytes()).into();
        self.observed.get("HEAD").is_some_and(|v|v==&a||v==&b)
    }
}
fn parse_oid(raw:&str,len:usize)->Result<String>{
    if !hex(raw,len)||raw.bytes().all(|b|b==b'0'){return Err(unsupported());}
    Ok(raw.into())
}
fn file_text(raw:&[u8])->Result<&str>{std::str::from_utf8(raw).map_err(|_|unsupported())}
fn record(roots:&mut Roots,path:&str,raw:&[u8])->Result<()>{
    if roots.observed.len()>=ROOT_CAP||roots.observed.insert(path.into(),Sha256::digest(raw).into()).is_some(){return Err(limited());}
    Ok(())
}
fn collect_file_tree(dir:&Dir,prefix:&str,depth:usize,remaining:&mut u64,roots:&mut Roots,out:&mut BTreeMap<String,Vec<u8>>,cancel:&Cancel)->Result<()>{
    if depth>10{return Err(limited());}
    for name in names(dir)?{
        if *cancel.borrow(){return Err(canceled());}
        if !safe_component(&name){return Err(unsupported());}
        let md=dir.symlink_metadata(&name).map_err(|_|failed())?;
        let path=format!("{prefix}/{name}");
        if md.is_dir(){
            record(roots,&path,&[])?;
            let child=dir.open_dir_nofollow(&name).map_err(|_|unsupported())?;
            collect_file_tree(&child,&path,depth+1,remaining,roots,out,cancel)?;
        }else{
            if !md.is_file(){return Err(unsupported());}
            let raw=read_file(dir,&name,remaining)?;
            record(roots,&path,&raw)?;
            out.insert(path,raw);
        }
    }
    Ok(())
}
fn resolve_ref(name:&str,refs:&BTreeMap<String,String>,len:usize)->Result<Option<String>>{
    let mut current=name;let mut seen=BTreeSet::new();
    for _ in 0..16{
        if !seen.insert(current){return Err(unsupported());}
        let Some(value)=refs.get(current)else{return Ok(None)};
        if let Some(next)=value.strip_prefix("ref: "){
            if !valid_ref(next){return Err(unsupported());}
            current=next
        }else{return Ok(Some(parse_oid(value,len)?))}
    }
    Err(unsupported())
}
pub(super) fn capture_roots(ctx:&Context,id:&str,ignore_logs:bool,cancel:&Cancel)->Result<Roots>{
    super::config_overview::direct_context(ctx,id)?;
    if ctx.repo.shallow{return Err(unsupported());}
    let (root,_)=super::commit_note::paths(ctx,id)?;
    for lock in ["packed-refs.lock","HEAD.lock","index.lock","gc.pid"]{
        if super::commit_note::optional(root.symlink_metadata(lock))?.is_some(){
            return Err(failure(ErrorCode::Busy,"仓库有活动锁或维护记录；未执行完整性查询"));
        }
    }
    if super::commit_note::optional(root.symlink_metadata("shallow"))?.is_some(){return Err(unsupported());}
    let mut roots=Roots{observed:BTreeMap::new(),ids:BTreeSet::new(),head:None,effective:BTreeMap::new()};
    let mut budget=META_CAP;let mut refs=BTreeMap::new();
    if super::commit_note::optional(root.symlink_metadata("packed-refs"))?.is_some(){
        super::commit_note::exact_if_present(&root,"packed-refs")?;
        let raw=read_file(&root,"packed-refs",&mut budget)?;record(&mut roots,"packed-refs",&raw)?;
        let mut previous=false;
        for line in file_text(&raw)?.lines(){
            if line.starts_with('#'){previous=false;continue;}
            if let Some(peeled)=line.strip_prefix('^'){if !previous{return Err(unsupported());}parse_oid(peeled,ctx.oid_len)?;previous=false;continue;}
            let (oid,name)=line.split_once(' ').ok_or_else(unsupported)?;
            if !valid_ref(name)||refs.insert(name.into(),parse_oid(oid,ctx.oid_len)?).is_some(){return Err(unsupported());}
            if refs.len()>ROOT_CAP{return Err(limited());}previous=true;
        }
    }
    let packed_names=refs.keys().cloned().collect::<BTreeSet<_>>();
    let mut loose=BTreeMap::new();
    if let Some(refdir)=super::commit_note::optional(root.open_dir_nofollow("refs"))?{
        super::commit_note::exact_if_present(&root,"refs")?;
        collect_file_tree(&refdir,"refs",0,&mut budget,&mut roots,&mut loose,cancel)?;
    }
    let head=read_file(&root,"HEAD",&mut budget)?;record(&mut roots,"HEAD",&head)?;
    loose.insert("HEAD".into(),head);
    let loose_names=loose.keys().cloned().collect::<BTreeSet<_>>();
    for (name,raw) in loose{
        let line=file_text(&raw)?.strip_suffix('\n').unwrap_or(file_text(&raw)?);
        if line.contains('\n')||line.contains('\r'){return Err(unsupported());}
        if let Some(symbolic)=line.strip_prefix("ref: "){
            if !valid_ref(symbolic){return Err(unsupported());}
        }else{parse_oid(line,ctx.oid_len)?;}
        refs.insert(name,line.into());
    }
    if refs.len()>ROOT_CAP{return Err(limited());}
    for name in refs.keys(){
        if *cancel.borrow(){return Err(canceled());}
        match resolve_ref(name,&refs,ctx.oid_len)?{
            Some(oid)=>{
                if name=="HEAD"{roots.head=Some(oid.clone());}else{
                    roots.effective.insert(name.clone(),(oid.clone(),loose_names.contains(name),packed_names.contains(name),refs[name].starts_with("ref: ")));
                }
                roots.ids.insert(oid);
            }
            None if name=="HEAD"&&ctx.repo.head_oid.is_empty()=>{},
            None=>return Err(unsupported()),
        }
    }
    if !ignore_logs{
        let mut logs=BTreeMap::new();
        if let Some(logdir)=super::commit_note::optional(root.open_dir_nofollow("logs"))?{
            super::commit_note::exact_if_present(&root,"logs")?;
            collect_file_tree(&logdir,"logs",0,&mut budget,&mut roots,&mut logs,cancel)?;
        }
        for (_,raw) in logs{
            for line in raw.split(|b|*b==b'\n').filter(|line|!line.is_empty()){
                if *cancel.borrow(){return Err(canceled());}
                let mut fields=line.splitn(3,|b|*b==b' ');
                for _ in 0..2{
                    let oid=std::str::from_utf8(fields.next().ok_or_else(unsupported)?).map_err(|_|unsupported())?;
                    if !hex(oid,ctx.oid_len){return Err(unsupported());}
                    if !oid.bytes().all(|b|b==b'0'){roots.ids.insert(oid.into());}
                }
                if fields.next().is_none()||roots.ids.len()>ROOT_CAP{return Err(limited());}
            }
        }
    }
    Ok(roots)
}
fn classify(raw:&[u8],len:usize,stderr:bool,rows:&mut BTreeSet<(i32,String,String)>)->Result<bool>{
    let mut problem=false;
    for line in String::from_utf8_lossy(raw).lines(){
        let words=line.split_ascii_whitespace().collect::<Vec<_>>();
        if words.is_empty(){continue;}
        if line.starts_with("notice: HEAD points to an unborn branch")||line.starts_with("notice: No default references"){continue;}
        let explicit=match words[0]{"dangling"=>Some(K::Dangling),"unreachable"=>Some(K::Unreachable),"missing"=>Some(K::Missing),_=>None};
        let (kind,oid,typ)=if let Some(kind)=explicit{
            if words.len()!=3||!matches!(words[1],"commit"|"tree"|"blob"|"tag")||!hex(words[2],len){return Err(failed());}
            (kind,words[2].to_owned(),words[1].to_owned())
        }else{
            let oid_field=if words.len()>1&&words[0]=="error:"{words.get(1)}
                else if words.len()>3&&matches!(words[0],"error"|"warning")&&words[1]=="in"&&matches!(words[2],"commit"|"tree"|"blob"|"tag"){words.get(3)}
                else{None};
            let oid=oid_field.map(|w|w.trim_end_matches(':')).filter(|w|hex(w,len)).unwrap_or("").to_owned();
            let kind=if line.starts_with("error")||line.starts_with("fatal"){K::Damaged}
                else if line.starts_with("warning"){K::Warning}
                else{K::Other};
            // Do not emit raw messages or paths, even when selecting a row.
            (kind,oid,String::new())
        };
        problem|=matches!(kind,K::Missing|K::Damaged|K::Warning|K::Other)||stderr;
        rows.insert((kind as i32,oid,typ));
        if rows.len()>ROW_CAP{return Err(limited());}
    }
    Ok(problem)
}
impl Git{
    pub async fn maintenance_integrity(&self,ctx:&Context,q:&MaintenanceIntegrityQuery,cancel:Cancel)->Result<MaintenanceIntegrity>{
        let identity=preview_context_identity(ctx)?;
        if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"仓库物理身份改变，请重新打开"));}
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let roots=capture_roots(ctx,&q.tree_id,q.ignore_reflogs,&cancel)?;
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;
        let path=scratch.path();let synthetic=path.join("refs/gitdock-integrity");std::fs::create_dir_all(&synthetic).map_err(|_|failed())?;
        for (i,oid) in roots.ids.iter().enumerate(){
            if *cancel.borrow(){return Err(canceled());}
            std::fs::write(synthetic.join(i.to_string()),format!("{oid}\n")).map_err(|_|failed())?;
        }
        if let Some(head)=&roots.head{std::fs::write(path.join("HEAD"),format!("{head}\n")).map_err(|_|failed())?;}
        let index=if !ctx.repo.bare{
            crate::staged_index::capture(Path::new(&ctx.repo.git_dir),Some(&path.join("index")),&cancel)?
        }else{None};
        let mut rows=BTreeSet::new();let mut complete=true;
        for unreachable in [false,true]{
            if unreachable&&(!q.reachability||!complete){break;}
            let mut args=vec!["fsck".into(),"--full".into(),"--no-reflogs".into(),"--no-progress".into()];
            if index.is_some(){args.push("--cache".into());}
            if unreachable{args.push("--unreachable".into());}else if q.reachability{args.push("--dangling".into());}else{args.push("--no-dangling".into());}
            let (code,out,err)=self.run_child_diagnostic(self.command(Some(path),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT,true).await?;
            let stdout_problem=classify(&out,ctx.oid_len,false,&mut rows)?;
            let stderr_problem=classify(&err,ctx.oid_len,true,&mut rows)?;
            complete &= code==Some(0)&&!stdout_problem&&!stderr_problem;
            if !complete&&rows.is_empty(){rows.insert((K::Other as i32,String::new(),String::new()));}
        }
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files||capture_roots(ctx,&q.tree_id,q.ignore_reflogs,&cancel)?!=roots||
            (!ctx.repo.bare&&crate::staged_index::capture(Path::new(&ctx.repo.git_dir),None,&cancel)?!=index)||preview_context_identity(ctx)?!=identity{
            return Err(failure(ErrorCode::StaleContext,"对象、引用或暂存索引发生变化，请刷新"));
        }
        Ok(MaintenanceIntegrity{tree_id:q.tree_id.clone(),ignore_reflogs:q.ignore_reflogs,reachability:q.reachability,root_count:roots.ids.len() as u32,complete,
            rows:rows.into_iter().map(|(kind,oid,object_type)|MaintenanceIntegrityRow{kind,oid,object_type}).collect()})
    }
}
