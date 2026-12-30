//! GD110–112: bounded files-backend snapshot copied into an application-owned
//! private object view. No Git command interprets the source's refs or config.
use super::*;
use super::commit_note::{paths,optional,exact_if_present,strict_oid};
use cap_fs_ext::{DirExt,FollowSymlinks,OpenOptionsFollowExt,MetadataExt as CapMetadataExt};
use cap_std::fs::{Dir,OpenOptions};
use crate::worktree_capture::{same_volume_directory,same_volume_regular_file};
use crate::pb::{RefStorageQuery,RefStorageResult,RefStorageIssue,RefLookupQuery,RefLookupResult,RefLookupRow};
use std::{collections::BTreeMap,io::Read};

pub(super) type Snapshot=BTreeMap<String,Vec<u8>>;
fn read_bounded(dir:&Dir,name:&str,limit:usize)->Result<Option<Vec<u8>>>{
    let Some(meta)=optional(dir.symlink_metadata(name))?else{return Ok(None)};
    if !meta.is_file()||CapMetadataExt::nlink(&meta)!=1{return Err(unsupported());}
    if meta.len()>limit as u64{return Err(limited());}
    let mut opts=OpenOptions::new();opts.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]{use cap_std::fs::OpenOptionsExt;opts.custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);}
    let file=dir.open_with(name,&opts).map_err(|_|unsupported())?;
    same_volume_regular_file(dir,&file)?;
    let opened=file.metadata().map_err(|_|failed())?;
    if CapMetadataExt::ino(&meta)!=CapMetadataExt::ino(&opened)||CapMetadataExt::dev(&meta)!=CapMetadataExt::dev(&opened)||meta.len()!=opened.len(){return Err(unsupported());}
    let mut bytes=Vec::new();file.take(limit as u64+1).read_to_end(&mut bytes).map_err(|_|failed())?;
    if bytes.len()>limit{return Err(limited());}if bytes.len() as u64!=opened.len(){return Err(failed());}Ok(Some(bytes))
}
fn valid_key(path:&str)->bool{
    path.len()<=512&&!path.chars().any(char::is_control)&&crate::backup_manifest::validate_path(path.as_bytes(),
        if cfg!(windows){crate::backup_manifest::Platform::Windows}else{crate::backup_manifest::Platform::Unix}).is_ok()
}
fn read_refs(dir:&Dir,prefix:&str,depth:usize,snapshot:&mut Snapshot,bytes:&mut usize,count:&mut usize,cancel:&Cancel)->Result<()>{
    if depth>16{return Err(limited());}
    for entry in dir.entries().map_err(|_|unsupported())?{
        if *cancel.borrow(){return Err(canceled());}
        *count+=1;if *count>4096{return Err(limited());}
        let name=entry.map_err(|_|unsupported())?.file_name().into_string().map_err(|_|unsupported())?;
        if name.ends_with(".lock"){return Err(failure(ErrorCode::Busy,"引用锁存在；不会自动移除"));}
        let full=format!("{prefix}/{name}");if !valid_key(&full){return Err(unsupported());}
        let md=dir.symlink_metadata(&name).map_err(|_|unsupported())?;
        if md.is_dir(){
            let child=dir.open_dir_nofollow(&name).map_err(|_|unsupported())?;same_volume_directory(dir,&child)?;
            read_refs(&child,&full,depth+1,snapshot,bytes,count,cancel)?;
        }else if md.is_file(){
            let data=read_bounded(dir,&name,4096)?.ok_or_else(unsupported)?;
            *bytes+=data.len();if *bytes>2*1024*1024{return Err(limited());}
            if snapshot.insert(full,data).is_some(){return Err(unsupported());}
        }else{return Err(unsupported());}
    }
    Ok(())
}
pub(super) fn capture(root:&Dir,cancel:&Cancel)->Result<Snapshot>{
    for lock in ["HEAD.lock","packed-refs.lock"]{if optional(root.symlink_metadata(lock))?.is_some(){return Err(failure(ErrorCode::Busy,"引用锁存在；不会自动移除"));}}
    let mut snapshot=Snapshot::new();
    exact_if_present(root,"HEAD")?;exact_if_present(root,"packed-refs")?;
    let head=read_bounded(root,"HEAD",4096)?.ok_or_else(unsupported)?;snapshot.insert("HEAD".into(),head);
    if let Some(packed)=read_bounded(root,"packed-refs",2*1024*1024)?{snapshot.insert("packed-refs".into(),packed);}
    exact_if_present(root,"refs")?;
    let refs=root.open_dir_nofollow("refs").map_err(|_|unsupported())?;same_volume_directory(root,&refs)?;
    read_refs(&refs,"refs",0,&mut snapshot,&mut 0,&mut 0,cancel)?;
    Ok(snapshot)
}
fn dangerous_symbolic(snapshot:&Snapshot)->Option<String>{
    for(name,raw)in snapshot.iter().filter(|(n,_)|n.as_str()!="packed-refs"){
        if raw.starts_with(b"ref:")&&!raw.starts_with(b"ref: "){return Some(path_display(name.as_bytes()));}
        if let Some(target)=raw.strip_prefix(b"ref: "){
            let target=target.strip_suffix(b"\n").unwrap_or(target);
            if !std::str::from_utf8(target).is_ok_and(|s|s.starts_with("refs/")&&valid_key(s)&&!s.contains("..")){
                return Some(path_display(name.as_bytes()));
            }
        }
    }None
}
fn copy_snapshot(dir:&Path,snapshot:&Snapshot)->Result<()>{
    if dangerous_symbolic(snapshot).is_some(){return Err(unsupported());}
    for (name,bytes) in snapshot{
        if !valid_key(name){return Err(unsupported());}
        let path=dir.join(name);
        if name=="HEAD"{std::fs::write(&path,bytes).map_err(|_|failed())?;}
        else{
            std::fs::create_dir_all(path.parent().ok_or_else(failed)?).map_err(|_|failed())?;
            use std::io::Write;
            let mut f=std::fs::OpenOptions::new().create_new(true).write(true).open(&path).map_err(|_|failed())?;
            f.write_all(bytes).map_err(|_|failed())?;
        }
    }
    Ok(())
}
#[derive(Clone,Default)]
pub(super) struct Ref{pub(super) oid:String,pub(super) state:String,peeled:String}
pub(super) fn refs(snapshot:&Snapshot,len:usize)->Result<BTreeMap<String,Ref>>{
    let mut refs=BTreeMap::new();
    if let Some(payload)=snapshot.get("packed-refs"){
        let mut last=None::<String>;
        for (i,line) in payload.split(|b|*b==b'\n').enumerate(){
            if i>20000{return Err(limited());}
            if line.is_empty()||line.starts_with(b"#"){last=None;continue;}
            if let Some(id)=line.strip_prefix(b"^"){
                let key=last.take().ok_or_else(unsupported)?;
                let row: &mut Ref=refs.get_mut(&key).ok_or_else(unsupported)?;
                row.peeled=strict_oid(id,len)?;continue;
            }
            let sep=line.iter().position(|b|*b==b' ').ok_or_else(unsupported)?;
            let name=std::str::from_utf8(&line[sep+1..]).map_err(|_|unsupported())?;
            if !name.starts_with("refs/")||!valid_key(name){return Err(unsupported());}
            let oid=strict_oid(&line[..sep],len)?;
            if refs.insert(name.to_owned(),Ref{oid,state:"direct".into(),peeled:String::new()}).is_some(){return Err(unsupported());}
            last=Some(name.to_owned());if refs.len()>4096{return Err(limited());}
        }
    }
    for(name,bytes)in snapshot.iter().filter(|(n,_)|n.starts_with("refs/")){
        if name.ends_with(".lock"){return Err(failure(ErrorCode::Busy,"引用锁存在；不会读取为引用或移除"));}
        let line=bytes.strip_suffix(b"\n").unwrap_or(bytes);
        let value=if let Ok(oid)=strict_oid(line,len){Ref{oid,state:"direct".into(),peeled:String::new()}}
            else if line.starts_with(b"ref: "){Ref{state:"symbolic".into(),..Default::default()}}else{Ref{state:"broken".into(),..Default::default()}};
        refs.insert(name.clone(),value);if refs.len()>4096{return Err(limited());}
    }
    Ok(refs)
}
// Native verifier output may contain arbitrary malformed source contents. Never
// expose it. Associate only exact observed names and a bounded diagnostic class.
fn issue_lines(data:&[u8],snapshot:&Snapshot)->Result<Vec<RefStorageIssue>>{
    let mut issues=Vec::new();
    for line in data.split(|b|*b==b'\n'){
        let(severity,body)=if let Some(s)=line.strip_prefix(b"error: "){("error",s)}
            else if let Some(s)=line.strip_prefix(b"warning: "){("warning",s)}
            else{continue;};
        if issues.len()>=128{return Err(limited());}
        let name_end=body.windows(2).position(|p|p==b": ");
        let mut name=String::new();let mut code="diagnostic".to_owned();
        if let Some(pos)=name_end{
            if let Ok(n)=std::str::from_utf8(&body[..pos]){
                if snapshot.contains_key(n){name=path_display(n.as_bytes());}
            }
            let rest=&body[pos+2..];let token=rest.split(|b|*b==b':').next().unwrap_or_default();
            if [b"badRefContent".as_slice(),b"badRefName",b"badPackedRefEntry",b"badPackedRefHeader",b"badPackedRefPeeled",b"badSymbolicRef",b"badSymbolicRefTarget",b"symrefTargetIsNotARef",b"refMissingNewline",b"trailingRefContent",b"packedRefUnsorted"].contains(&token){
                code=String::from_utf8(token.to_vec()).map_err(|_|failed())?;
            }
        }
        issues.push(RefStorageIssue{display_name:name,severity:severity.into(),diagnostic_code:code});
    }Ok(issues)
}
impl Git{
    // The common runner deliberately suppresses raw stderr. This fixed
    // verifier-only adapter keeps it private for classification and bounded.
    async fn ref_verifier(&self,dir:&Path,args:&[&str],mut cancel:Cancel)->Result<(Option<i32>,Vec<u8>)>{
        if *cancel.borrow(){return Err(canceled());}
        let args=args.iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let mut command=self.command(Some(dir),&args);command.env("GIT_DIR",crate::history_index::git_path(dir)?);
        let (mut child,mut isolation)=process_isolation::spawn(command).await.map_err(|_|failed())?;
        let observation=isolation.resource_observation(&child).map_err(|_|failure(ErrorCode::ResourceLimit,"无法核验隔离 Git 进程资源观察"))?;
        let stdout=child.stdout.take().ok_or_else(failed)?;let stderr=child.stderr.take().ok_or_else(failed)?;
        let outcome=tokio::select!{
            biased;
            _=cancel.changed()=>Err(canceled()),
            done=tokio::time::timeout(Duration::from_secs(20),async{
                let(out,err,status)=tokio::try_join!(collect(stdout,32768),collect(stderr,65536),async{isolation.wait(&mut child).await.map_err(|_|failed())})?;
                let mut data=out;data.push(b'\n');data.extend(err);Ok((status.code(),data))
            })=>done.unwrap_or_else(|_|Err(failure(ErrorCode::Timeout,"引用校验超时"))),
            checked=history_index::watch_resources(observation,None,true)=>checked
        };
        if outcome.is_err(){let _=isolation.stop();let _=child.start_kill();let _=child.wait().await;}outcome
    }
    pub async fn ref_storage(&self,ctx:&Context,q:&RefStorageQuery,cancel:Cancel)->Result<RefStorageResult>{
        let(root,objects)=paths(ctx,&q.tree_id)?;let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
        if !config.files_backend{return Err(failure(ErrorCode::Unsupported,"当前引用后端不在已支持 files 范围内"));}
        let snapshot=capture(&root,&cancel)?;
        let view=self.fixed_object_view(ctx,&objects,&cancel).await?;
        let(_,help)=self.ref_verifier(view.path(),&["refs","verify","-h"],cancel.clone()).await?;
        let available=help.windows(b"git refs verify".len()).any(|w|w==b"git refs verify");
        let mut result=RefStorageResult{tree_id:q.tree_id.clone(),strict:q.strict,backend:"files".into(),available,..Default::default()};
        if available{
            if let Some(name)=dangerous_symbolic(&snapshot){
                result.issues.push(RefStorageIssue{display_name:name,severity:"error".into(),diagnostic_code:"badSymbolicTarget".into()});
                result.status="failed".into();
            }else{
            copy_snapshot(view.path(),&snapshot)?;
            let mut args=vec!["refs","verify","--verbose"];if q.strict{args.push("--strict");}
            let(code,raw)=self.ref_verifier(view.path(),&args,cancel.clone()).await?;
            result.issues=issue_lines(&raw,&snapshot)?;
            if code!=Some(0)&&result.issues.is_empty(){result.issues.push(RefStorageIssue{display_name:String::new(),severity:"error".into(),diagnostic_code:"unclassifiedVerificationFailure".into()});}
            result.status=if code!=Some(0)||result.issues.iter().any(|i|i.severity=="error"){"failed"}else if result.issues.is_empty(){"passed"}else{"warnings"}.into();
            }
        }else{result.status="unavailable".into();}
        result.observed_files=snapshot.len() as u32;
        let(again,_)=paths(ctx,&q.tree_id)?;if capture(&again,&cancel)?!=snapshot{return Err(failure(ErrorCode::StaleContext,"引用存储已变化，请重试"));}
        config.recheck(&cancel).await?;Ok(result)
    }
    pub async fn ref_lookup(&self,ctx:&Context,q:&RefLookupQuery,cancel:Cancel)->Result<RefLookupResult>{
        if q.name.is_empty()||q.name.len()>240||q.name.chars().any(char::is_control)||q.name.starts_with('-')||q.name.contains("..")||q.name.contains(['*','?','[','\\','~','^',':']){return Err(invalid());}
        if q.enumerate&&!q.name.starts_with("refs/"){return Err(invalid());}
        if !q.enumerate&&q.exact&&!(q.name.starts_with("refs/heads/")||q.name.starts_with("refs/tags/")){return Err(invalid());}
        if !q.enumerate&&q.merged_only{return Err(invalid());}
        let(root,objects)=paths(ctx,&q.tree_id)?;let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
        if !config.files_backend{return Err(unsupported());}
        let snapshot=capture(&root,&cancel)?;
        let refs=refs(&snapshot,ctx.oid_len)?;
        let mut result=RefLookupResult{selection:Some(q.clone()),..Default::default()};
        let view=self.fixed_object_view(ctx,&objects,&cancel).await?;
        if !q.enumerate{
            let full=if q.exact{q.name.clone()}else{format!("refs/heads/{}",q.name)};
            let (code,_)=self.run_child(self.command(Some(view.path()),&["check-ref-format".into(),full]),None,cancel.clone(),Duration::from_secs(15),true,None,128).await?;
            if code!=Some(0){return Err(invalid());}
        }
        if q.enumerate{
            // Exact lexicographic prefix prefilter means an empty result never
            // broadens to all refs; sorting/merge filtering runs on copied refs.
            let filter=q.name.clone();
            copy_snapshot(view.path(),&snapshot)?;
            let mut args=vec!["for-each-ref".to_owned(),"--format=%(refname)%00%(objectname)%00%(committerdate:unix)".to_owned(),
                if q.newest_first{"--sort=-committerdate"}else{"--sort=refname"}.into()];
            if q.merged_only{
                if ctx.repo.head_oid.is_empty(){return Err(unsupported());}
                args.push(format!("--merged={}",ctx.repo.head_oid));result.merged_target=ctx.repo.head_oid.clone();
            }
            args.push("--".into());args.push(filter.clone());
            let mut command=self.command(Some(view.path()),&args);command.env("GIT_DIR",crate::history_index::git_path(view.path())?);
            let(code,raw)=self.run_child(command,None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
            if code!=Some(0){return Err(unsupported());}
            for line in raw.split(|b|*b==b'\n').filter(|s|!s.is_empty()){
                let fields=line.split(|b|*b==0).collect::<Vec<_>>();if fields.len()!=3{return Err(failed());}
                let name=std::str::from_utf8(fields[0]).map_err(|_|failed())?;
                if !name.starts_with(&filter){continue;}
                let oid=strict_oid(fields[1],ctx.oid_len)?;
                let entry=refs.get(name).ok_or_else(failed)?;
                if entry.state!="direct"||entry.oid!=oid{return Err(unsupported());}
                if result.rows.len()>=256{return Err(limited());}
                let date=std::str::from_utf8(fields[2]).map_err(|_|failed())?;
                if !date.is_empty()&&date.parse::<i64>().is_err(){return Err(failed());}
                result.rows.push(RefLookupRow{name:path_display(name.as_bytes()),oid,state:"direct".into(),date:date.into(),..Default::default()});
            }
        }else{
            let scope=|name:&str|name.starts_with("refs/heads/")||name.starts_with("refs/tags/");
            let mut candidates=refs.iter().filter(|(name,_)|scope(name)&&if q.exact{name.as_str()==q.name}else{name.strip_suffix(q.name.as_str()).is_some_and(|prefix|prefix.ends_with('/'))});
            while let Some((name,entry))=candidates.next(){
                if result.rows.len()>=256{return Err(limited());}
                result.rows.push(RefLookupRow{name:path_display(name.as_bytes()),oid:entry.oid.clone(),state:entry.state.clone(),..Default::default()});
            }
            let ids=result.rows.iter().filter(|r|r.state=="direct").map(|r|format!("{}\n",r.oid)).collect::<String>();
            if !ids.is_empty(){
                let args=["cat-file","--batch-check=%(objectname) %(objecttype)"].map(str::to_owned);
                let(code,raw)=self.run_child(self.command(Some(view.path()),&args),Some(ids.into_bytes()),cancel.clone(),Duration::from_secs(15),true,None,32768).await?;
                if code!=Some(0){return Err(unsupported());}
                let body=std::str::from_utf8(&raw).map_err(|_|failed())?.strip_suffix('\n').ok_or_else(failed)?;
                let mut lines=body.split('\n');
                for row in result.rows.iter_mut().filter(|r|r.state=="direct"){
                    let(id,kind)=lines.next().and_then(|l|l.split_once(' ')).ok_or_else(failed)?;
                    if id!=row.oid||!matches!(kind,"commit"|"tag"|"tree"|"blob"|"missing"){return Err(failed());}
                    if kind=="missing"{row.state="missing_object".into();}
                    else if q.include_peeled&&kind=="tag"{
                        let expr=format!("{}^{{}}",row.oid);let (code,raw)=self.run_child(self.command(Some(view.path()),&["rev-parse".into(),"--verify".into(),expr]),None,cancel.clone(),Duration::from_secs(15),true,None,128).await?;
                        if code==Some(0){row.peeled_oid=strict_oid(raw.strip_suffix(b"\n").ok_or_else(failed)?,ctx.oid_len)?;}else{row.state="broken".into();}
                    }
                }if lines.next().is_some(){return Err(failed());}
            }
        }
        let(again,_)=paths(ctx,&q.tree_id)?;if capture(&again,&cancel)?!=snapshot{return Err(failure(ErrorCode::StaleContext,"引用存储已变化，请重试"));}
        config.recheck(&cancel).await?;Ok(result)
    }
}
