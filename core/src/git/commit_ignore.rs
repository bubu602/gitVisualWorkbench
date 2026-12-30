//! GD033: evaluate only committed .gitignore files on an immutable selected
//! commit in an independent bounded worktree, with real Git index membership.
use super::*;
use crate::pb::{CommitIgnoreQuery,CommitIgnore};
use super::content_search::{path_blob,snippet};
use super::maintenance::{snapshot,hex};

fn safe_path(path:&str)->bool{
    if path.is_empty()||path.len()>512||path.split('/').count()>16{return false;}
    path.split('/').all(|part|{
        if part.is_empty()||part.starts_with('.')&&part!=".gitignore"||part.ends_with('.')||part.contains("..")||
            !part.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'.'|b'_'|b'-')){return false;}
        let name=part.split('.').next().unwrap_or("").to_ascii_uppercase();
        !matches!(name.as_str(),"CON"|"PRN"|"AUX"|"NUL"|"COM1"|"COM2"|"COM3"|"COM4"|"COM5"|"COM6"|"COM7"|"COM8"|"COM9"|
            "LPT1"|"LPT2"|"LPT3"|"LPT4"|"LPT5"|"LPT6"|"LPT7"|"LPT8"|"LPT9")
    })
}
impl Git{
    async fn ignore_tree_entry(&self,dir:&Path,oid:&str,path:&str,len:usize,cancel:&Cancel)->Result<Option<(u32,String)>>{
        let args=["--literal-pathspecs","ls-tree","-z","--full-tree",oid,"--",path].map(str::to_owned);
        let (code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(15),true,Some(dir),64*1024).await?;
        if code!=Some(0){return Err(failed());}if raw.is_empty(){return Ok(None);}
        // Exact path lookup only. A directory or submodule is unsupported.
        let (mode,object)=path_blob(&raw,path.as_bytes(),len)?;Ok(Some((mode,object)))
    }
    pub async fn commit_ignore(&self,ctx:&Context,q:&CommitIgnoreQuery,cancel:Cancel)->Result<CommitIgnore>{
        if !hex(&q.oid,ctx.oid_len)||!safe_path(&q.path){return Err(invalid());}
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;let dir=scratch.path();
        self.storage_bound_objects(ctx,dir,&cancel).await?;
        if self.immutable_object_type(dir,&q.oid,ctx.oid_len,&cancel).await?!="commit"{return Err(invalid());}
        let mut r=CommitIgnore{tree_id:q.tree_id.clone(),oid:q.oid.clone(),path:q.path.clone(),..Default::default()};
        if self.ignore_tree_entry(dir,&q.oid,&q.path,ctx.oid_len,&cancel).await?.is_some(){
            r.tracked=true;
        }else{
            // Copy only fixed .gitignore names for the selected path's
            // ancestors. No other repository files, live local excludes,
            // global config or file contents are consulted.
            let work=dir.join("ignore-worktree");std::fs::create_dir(&work).map_err(|_|failed())?;
            let parts=q.path.split('/').collect::<Vec<_>>();let mut ancestors=vec![".gitignore".to_owned()];
            let mut prefix=String::new();
            for part in &parts[..parts.len()-1]{
                if !prefix.is_empty(){prefix.push('/');}prefix.push_str(part);ancestors.push(format!("{prefix}/.gitignore"));
            }
            let mut loaded=HashSet::new();let mut total=0usize;
            for name in ancestors{
                if let Some((mode,oid))=self.ignore_tree_entry(dir,&q.oid,&name,ctx.oid_len,&cancel).await?{
                    if !matches!(mode,0o100644|0o100755)||self.immutable_object_type(dir,&oid,ctx.oid_len,&cancel).await?!="blob"{return Err(unsupported());}
                    let args=["cat-file","blob",&oid].map(str::to_owned);
                    let (code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(15),true,Some(dir),64*1024).await?;
                    if code!=Some(0)||raw.contains(&0){return Err(unsupported());}
                    total=total.checked_add(raw.len()).ok_or_else(limited)?;if total>256*1024{return Err(limited());}
                    let target=work.join(&name);std::fs::create_dir_all(target.parent().ok_or_else(failed)?).map_err(|_|failed())?;
                    use std::io::Write;let mut options=std::fs::OpenOptions::new();options.create_new(true).write(true);super::recovery_lab::nofollow(&mut options);
                    let mut f=options.open(target).map_err(|_|failed())?;f.write_all(&raw).map_err(|_|failed())?;loaded.insert(name);
                }
            }
            let full=work.join(&q.path);std::fs::create_dir_all(full.parent().ok_or_else(failed)?).map_err(|_|failed())?;
            // One path via stdin, independent verbose and quiet exit status.
            let mut input=q.path.as_bytes().to_vec();input.push(0);
            // The private cache uses Rust canonical paths, including the
            // Windows extended-prefix form. Git for Windows expects native
            // C:/ or UNC syntax in these explicit option values; use the
            // same normalizer as the other private object/index commands.
            let work_arg=format!("--work-tree={}",crate::history_index::git_path(&work)?);
            let git_arg=format!("--git-dir={}",crate::history_index::git_path(dir)?);
            // The object copy was initialized bare. Explicitly switch only
            // this isolated invocation to worktree semantics.
            let args=[git_arg.as_str(),work_arg.as_str(),"-c","core.bare=false","-c",if cfg!(windows){"core.excludesFile=NUL"}else{"core.excludesFile=/dev/null"},
                "check-ignore","--no-index","-v","-z","--non-matching","--stdin"].map(str::to_owned);
            let (code,raw)=self.run_child(self.command(Some(&work),&args),Some(input.clone()),cancel.clone(),Duration::from_secs(15),true,Some(dir),64*1024).await?;
            if !matches!(code,Some(0)|Some(1)){return Err(failed());}
            let raw=raw.strip_suffix(&[0]).ok_or_else(failed)?;let rows=raw.split(|b|*b==0).collect::<Vec<_>>();
            if rows.len()!=4||rows[3]!=q.path.as_bytes(){return Err(failed());}
            if !rows[0].is_empty(){
                let source=std::str::from_utf8(rows[0]).map_err(|_|failed())?;
                if !loaded.contains(source){return Err(unsupported());}
                r.rule_line=std::str::from_utf8(rows[1]).map_err(|_|failed())?.parse().map_err(|_|failed())?;
                if r.rule_line==0{return Err(failed());}
                r.matched_rule=true;r.rule_file=source.into();let (pattern,masked)=snippet(rows[2]);r.pattern=pattern;r.masked=masked;
            }else if !rows[1].is_empty()||!rows[2].is_empty(){return Err(failed());}
            let args=[git_arg.as_str(),work_arg.as_str(),"-c","core.bare=false","-c",if cfg!(windows){"core.excludesFile=NUL"}else{"core.excludesFile=/dev/null"},
                "check-ignore","--no-index","-q","-z","--stdin"].map(str::to_owned);
            let (code,_)=self.run_child(self.command(Some(&work),&args),Some(input),cancel.clone(),Duration::from_secs(15),true,Some(dir),1024).await?;
            r.ignored=match code{Some(0)=>true,Some(1)=>false,_=>return Err(failed())};
            if r.ignored&&!r.matched_rule{return Err(failed());}
        }
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files{return Err(failure(ErrorCode::StaleContext,"源对象变化，请重新查询固定提交规则"));}
        Ok(r)
    }
}


// GD033 current local-only scope. No source Git invocation: the source
// HEAD/refs/index/config and ancestor rule bytes are anchored observations;
// native index/ignore operations run only in a generated private repository.
pub(super) mod live;
