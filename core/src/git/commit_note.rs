//! Inspect only refs/notes/commits. No Git subprocess runs in the source.
use super::*;
use crate::pb::{CommitNote, CommitNoteQuery};
use cap_fs_ext::{DirExt,FollowSymlinks,OpenOptionsFollowExt};
use cap_std::{ambient_authority,fs::{Dir,OpenOptions}};
use std::io::{Read,Write,ErrorKind};

pub(super) fn optional<T>(r:std::io::Result<T>)->Result<Option<T>>{
    match r{Ok(v)=>Ok(Some(v)),Err(e) if e.kind()==ErrorKind::NotFound=>Ok(None),Err(_)=>Err(unsupported())}
}
pub(super) fn read_plain(dir:&Dir,name:&str,limit:u64)->Result<Option<Vec<u8>>>{
    let Some(meta)=optional(dir.symlink_metadata(name))? else{return Ok(None)};
    if !meta.is_file(){return Err(unsupported());}
    if meta.len()>limit{return Err(limited());}
    let mut options=OpenOptions::new();options.read(true).follow(FollowSymlinks::No);
    #[cfg(unix)]{use cap_std::fs::OpenOptionsExt;options.custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);}
    let file=dir.open_with(name,&options).map_err(|_|unsupported())?;
    if !file.metadata().map_err(|_|failed())?.is_file(){return Err(unsupported());}
    let mut bytes=Vec::new();Read::take(file,limit+1).read_to_end(&mut bytes).map_err(|_|failed())?;
    if bytes.len() as u64>limit{return Err(limited());} Ok(Some(bytes))
}
pub(super) fn strict_oid(raw:&[u8],len:usize)->Result<String>{
    let value=std::str::from_utf8(raw).map_err(|_|unsupported())?;
    if !is_oid(value,len)||value.bytes().all(|b|b==b'0'){return Err(unsupported());}Ok(value.to_owned())
}
// A fixed lookup can succeed through a case alias on Windows or macOS.
// Only authorize the exact component spelled in the Git files namespace.
pub(super) fn exact_if_present(dir:&Dir,name:&str)->Result<()>{
    if optional(dir.symlink_metadata(name))?.is_none(){return Ok(());}
    for (i,entry) in dir.entries().map_err(|_|unsupported())?.enumerate(){
        if i>=20000{return Err(limited());}
        if entry.map_err(|_|unsupported())?.file_name()==std::ffi::OsStr::new(name){return Ok(());}
    }
    Err(unsupported())
}
fn tip(root:&Dir,len:usize)->Result<Option<String>>{
    exact_if_present(root,"refs")?;exact_if_present(root,"packed-refs")?;
    let refs=root.open_dir_nofollow("refs").map_err(|_|unsupported())?;
    exact_if_present(&refs,"notes")?;let notes=optional(refs.open_dir_nofollow("notes"))?;
    let loose=if let Some(notes)=notes{exact_if_present(&notes,"commits")?;read_plain(&notes,"commits",128)?}else{None};
    let mut packed=None;
    if let Some(raw)=read_plain(root,"packed-refs",2*1024*1024)?{
        let mut rows=0;
        for row in raw.split(|b|*b==b'\n'){
            if row.is_empty()||row.starts_with(b"#")||row.starts_with(b"^"){continue;}
            rows+=1;if rows>20000{return Err(limited());}
            let pos=row.iter().position(|b|*b==b' ').ok_or_else(unsupported)?;
            if &row[pos+1..]==b"refs/notes/commits" {
                if packed.is_some(){return Err(unsupported());}
                packed=Some(strict_oid(&row[..pos],len)?);
            }
        }
    }
    match loose{
        Some(raw)=>Ok(Some(strict_oid(raw.strip_suffix(b"\n").unwrap_or(&raw),len)?)),None=>Ok(packed)
    }
}
pub(super) fn paths(ctx:&Context,id:&str)->Result<(Dir,PathBuf)>{
    super::config_overview::direct_context(ctx,id)?;
    let common=Path::new(&ctx.repo.common_dir);
    let parent=Dir::open_ambient_dir(common.parent().ok_or_else(unsupported)?,ambient_authority()).map_err(|_|unsupported())?;
    let root=parent.open_dir_nofollow(common.file_name().ok_or_else(unsupported)?).map_err(|_|unsupported())?;
    if optional(root.symlink_metadata("reftable"))?.is_some(){return Err(unsupported());}
    exact_if_present(&root,"objects")?;
    let objects=root.open_dir_nofollow("objects").map_err(|_|unsupported())?;
    if let Some(info)=optional(objects.open_dir_nofollow("info"))?{
        for name in ["alternates","http-alternates"] {if optional(info.symlink_metadata(name))?.is_some(){return Err(unsupported());}}
    }
    let expected=common.join("objects");
    let object_path=expected.canonicalize().map_err(|_|unsupported())?;
    if expected!=object_path{return Err(unsupported());}
    Ok((root,object_path))
}
// Normalize common credential assignments, including JSON/YAML and whitespace.
// Do not partially disclose a note when any line looks sensitive.
pub(super) fn sensitive_note(text:&str)->bool{
    if !matches!(crate::commit_review::content_hint(text.as_bytes()),crate::commit_review::ContentHint::Clear)
        ||text.contains("://")||display(text,512)=="[敏感内容已隐藏]"{return true;}
    text.lines().any(|line|{
        let normalized=line.to_ascii_lowercase().replace([' ', '\t','_', '-', '"','\''],"");
        ["password","passwd","apikey","secret","token","privatekey","credential","authorization","accesskey"]
            .iter().any(|k|normalized.contains(&format!("{k}="))||normalized.contains(&format!("{k}:")))
    })
}
fn find_blob(raw:&[u8],oid:&str,len:usize)->Result<Option<String>>{
    let mut found=None;if raw.is_empty(){return Ok(None);}
    let body=raw.strip_suffix(b"\0").ok_or_else(failed)?;
    for (i,row) in body.split(|b|*b==0).enumerate(){
        if i>=4096{return Err(limited());}
        let tab=row.iter().position(|b|*b==b'\t').ok_or_else(failed)?;
        let name=&row[tab+1..];
        if !name.iter().copied().filter(|b|*b!=b'/').eq(oid.bytes()){continue;}
        let components=name.split(|b|*b==b'/').collect::<Vec<_>>();
        if components.iter().any(|s|s.is_empty()) || components[..components.len()-1].iter().any(|s|s.len()!=2){return Err(unsupported());}
        let id=row[..tab].strip_prefix(b"100644 blob ").ok_or_else(unsupported)?;
        if found.replace(strict_oid(id,len)?).is_some(){return Err(unsupported());}
    }
    Ok(found)
}
impl Git{
    pub(super) async fn fixed_object_view(&self,ctx:&Context,objects:&Path,cancel:&Cancel)->Result<cache_lease::Cache>{
        let scratch=Self::private_git_cache(ctx,Some(objects))?;let dir=scratch.path();
        let format=format!("--object-format={}",ctx.repo.object_format);
        self.query(dir,&["init","--bare","--template=","--initial-branch=main",&format,"."],&cancel).await?;
        let line_path=crate::history_index::git_path(objects)?;
        if line_path.chars().any(char::is_control){return Err(unsupported());}
        {let mut f=std::fs::OpenOptions::new().create_new(true).write(true).open(dir.join("objects/info/alternates")).map_err(|_|failed())?;
        writeln!(f,"{line_path}").map_err(|_|failed())?;}
        Ok(scratch)
    }
    async fn bounded_note_query(&self,dir:&Path,args:&[&str],limit:usize,cancel:&Cancel)->Result<Vec<u8>>{
        let args=args.iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(15),true,None,limit).await?;
        if code!=Some(0){return Err(unsupported());}Ok(raw)
    }
    pub async fn commit_note(&self,ctx:&Context,q:&CommitNoteQuery,cancel:Cancel)->Result<CommitNote>{
        strict_oid(q.oid.as_bytes(),ctx.oid_len).map_err(|_|invalid())?;
        let (root,objects)=paths(ctx,&q.tree_id)?;
        let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
        if !config.files_backend{return Err(unsupported());}
        let pinned=tip(&root,ctx.oid_len)?;
        let scratch=self.fixed_object_view(ctx,&objects,&cancel).await?;let dir=scratch.path();
        if self.immutable_object_type(dir,&q.oid,ctx.oid_len,&cancel).await?!="commit"{return Err(invalid());}
        let mut result=CommitNote{tree_id:q.tree_id.clone(),oid:q.oid.clone(),..Default::default()};
        if let Some(ref id)=pinned{
            if self.immutable_object_type(dir,id,ctx.oid_len,&cancel).await?!="commit"{return Err(unsupported());}
            result.notes_tip=id.clone();
            let raw=self.bounded_note_query(dir,&["ls-tree","-r","-z","--full-tree",id],OUTPUT_LIMIT,&cancel).await?;
            if let Some(blob)=find_blob(&raw,&q.oid,ctx.oid_len)?{
                if self.immutable_object_type(dir,&blob,ctx.oid_len,&cancel).await?!="blob"{return Err(unsupported());}
                let size=line(&self.bounded_note_query(dir,&["cat-file","-s",&blob],128,&cancel).await?)?.parse::<usize>().map_err(|_|failed())?;
                if size>65536{return Err(limited());}
                let bytes=self.bounded_note_query(dir,&["cat-file","blob",&blob],65536,&cancel).await?;
                if bytes.len()!=size{return Err(failed());}
                let text=std::str::from_utf8(&bytes).map_err(|_|unsupported())?;
                if text.chars().any(|c|c.is_control()&&!matches!(c,'\t'|'\n'|'\r')||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')){return Err(unsupported());}
                result.blob_oid=blob;
                result.masked=sensitive_note(text);
                if !result.masked{result.text=text.into();}
            }
        }
        let (again,obj)=paths(ctx,&q.tree_id)?;
        if objects!=obj||pinned!=tip(&again,ctx.oid_len)?{return Err(failure(ErrorCode::StaleContext,"注释引用已变化，请重试"));}
        config.recheck(&cancel).await?;
        Ok(result)
    }
}
