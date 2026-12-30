//! Fixed ref-name grammar checks; never pass a user string to a source Git command.
use super::*;
use super::commit_note::{optional,paths,read_plain,exact_if_present};
use cap_std::fs::Dir;
use cap_fs_ext::DirExt;
use crate::worktree_capture::same_volume_directory;
use crate::pb::{RefNameQuery,RefNameCheck};
use std::collections::BTreeSet;

fn candidate(q:&RefNameQuery)->Option<String>{
    let name=&q.name;
    if name.is_empty()||name.len()>240||name.starts_with('-')||name.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))||name.split('/').count()>16{return None;}
    if q.branch{
        if name.starts_with("refs/")||name=="HEAD"||name=="@"{return None;}Some(format!("refs/heads/{name}"))
    }else if name.starts_with("refs/heads/")||name.starts_with("refs/tags/"){Some(name.clone())}else{None}
}
fn collect(dir:&Dir,prefix:&str,depth:usize,budget:&mut usize,rows:&mut BTreeSet<String>,cancel:&Cancel)->Result<()>{
    if depth>16{return Err(limited());}
    for entry in dir.entries().map_err(|_|unsupported())?{
        if *cancel.borrow(){return Err(canceled());}
        *budget+=1;if *budget>4096{return Err(limited());}
        let name=entry.map_err(|_|unsupported())?.file_name().into_string().map_err(|_|unsupported())?;
        let md=dir.symlink_metadata(&name).map_err(|_|unsupported())?;
        let full=format!("{prefix}/{name}");
        if md.is_dir(){
            let child=dir.open_dir_nofollow(&name).map_err(|_|unsupported())?;
            same_volume_directory(dir,&child)?;
            collect(&child,&full,depth+1,budget,rows,cancel)?;
        }else if md.is_file(){rows.insert(full);}else{return Err(unsupported());}
    }
    Ok(())
}
fn names(root:&Dir,cancel:&Cancel)->Result<BTreeSet<String>>{
    let mut rows=BTreeSet::new();
    exact_if_present(root,"packed-refs")?;
    if let Some(raw)=read_plain(root,"packed-refs",2*1024*1024)?{
        for (i,row) in raw.split(|b|*b==b'\n').enumerate(){
            if *cancel.borrow(){return Err(canceled());}if i>20000{return Err(limited());}
            if row.is_empty()||row.starts_with(b"#")||row.starts_with(b"^"){continue;}
            let n=row.iter().position(|b|*b==b' ').ok_or_else(unsupported)?;
            let name=std::str::from_utf8(&row[n+1..]).map_err(|_|unsupported())?;
            if name.starts_with("refs/heads/")||name.starts_with("refs/tags/"){rows.insert(name.into());}
        }
    }
    exact_if_present(root,"refs")?;
    let refs=root.open_dir_nofollow("refs").map_err(|_|unsupported())?;
    same_volume_directory(root,&refs)?;
    let mut budget=0;
    for short in ["heads","tags"]{
        exact_if_present(&refs,short)?;
        if let Some(dir)=optional(refs.open_dir_nofollow(short))?{same_volume_directory(&refs,&dir)?;collect(&dir,&format!("refs/{short}"),0,&mut budget,&mut rows,cancel)?;}
    }
    Ok(rows)
}
fn collision(rows:&BTreeSet<String>,candidate:&str)->String{
    let a=candidate.to_lowercase();
    if rows.contains(candidate){return "exact".into();}
    for r in rows{
        let b=r.to_lowercase();
        if a==b{return "case".into();}
        if a.strip_prefix(b.as_str()).is_some_and(|tail|tail.starts_with('/'))||b.strip_prefix(a.as_str()).is_some_and(|tail|tail.starts_with('/')){return "hierarchy".into();}
    }
    "none".into()
}
impl Git{
    pub async fn ref_name_check(&self,ctx:&Context,q:&RefNameQuery,cancel:Cancel)->Result<RefNameCheck>{
        let(root,_)=paths(ctx,&q.tree_id)?;
        let mut result=RefNameCheck{tree_id:q.tree_id.clone(),name:q.name.clone(),branch:q.branch,..Default::default()};
        let Some(full)=candidate(q)else{return Ok(result)};
        let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
        if !config.files_backend{return Err(unsupported());}
        let scratch=Self::private_git_cache(ctx,None)?;
        let args=["check-ref-format".to_owned(),full.clone()];
        let(code,_)=self.run_child(self.command(Some(scratch.path()),&args),None,cancel.clone(),Duration::from_secs(15),true,None,128).await?;
        if code==Some(1){return Ok(result);}if code!=Some(0){return Err(failed());}
        let first=names(&root,&cancel)?;result.collision=collision(&first,&full);
        let(again,_)=paths(ctx,&q.tree_id)?;
        if collision(&names(&again,&cancel)?,&full)!=result.collision{return Err(failure(ErrorCode::StaleContext,"引用命名空间变化，请重查"));}
        config.recheck(&cancel).await?;
        result.valid=true;result.canonical=full;
        Ok(result)
    }
}
