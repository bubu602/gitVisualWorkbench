//! GD-013. Observe only fixed Git path/ref-format queries. A linked worktree
//! must be selected by exact registered raw key and separately trusted; never
//! open every returned registration or alter the current repository context.
use super::*;
use crate::pb::{RepositoryStructure,RepositoryStructureQuery,WorktreeListQuery,WorktreeList};

fn stale_structure()->Failure{failure(ErrorCode::StaleContext,"仓库结构或工作树注册已变化；请重新查询")}
fn ref_format(raw:&[u8])->String{
    match line(raw).as_deref(){Ok("files")=>"files".into(),Ok("reftable")=>"reftable".into(),_=>String::new()}
}
fn path_field(raw:&[u8])->String{
    line(raw).ok().filter(|s|s.len()<=8192&&!s.contains('\0')&&Path::new(s).is_absolute()).unwrap_or_default()
}
impl Git{
    async fn observed_structure(&self,ctx:&Context,cancel:&Cancel)->Result<RepositoryStructure>{
        Box::pin(self.check_context(ctx,&ctx.repo.tree_id,cancel)).await?;
        let common=canonical_path(&Box::pin(self.query(&ctx.cwd,&["rev-parse","--path-format=absolute","--git-common-dir"],cancel)).await?)?;
        let git_dir=canonical_path(&Box::pin(self.query(&ctx.cwd,&["rev-parse","--absolute-git-dir"],cancel)).await?)?;
        let bare=boolean(&Box::pin(self.query(&ctx.cwd,&["rev-parse","--is-bare-repository"],cancel)).await?)?;
        let root=if bare{git_dir.clone()}else{canonical_path(&Box::pin(self.query(&ctx.cwd,&["rev-parse","--show-toplevel"],cancel)).await?)?};
        if path_string(&common)?!=ctx.repo.common_dir||path_string(&git_dir)?!=ctx.repo.git_dir||
            path_string(&root)?!=ctx.repo.root||bare!=ctx.repo.bare{return Err(stale_structure());}
        let object_format=line(&Box::pin(self.query(&ctx.cwd,&["rev-parse","--show-object-format"],cancel)).await?)?;
        if object_format!=ctx.repo.object_format{return Err(stale_structure());}
        // These Git-resolved paths need not exist yet (especially unborn index).
        // Failed/unsupported probes remain unknown instead of guessed paths.
        let index_path=if bare{String::new()}else{Box::pin(self.optional(&ctx.cwd,&["rev-parse","--path-format=absolute","--git-path","index"],cancel)).await?.map_or(String::new(),|v|path_field(&v))};
        let object_dir=Box::pin(self.optional(&ctx.cwd,&["rev-parse","--path-format=absolute","--git-path","objects"],cancel)).await?.and_then(|v|canonical_path(&v).ok()).and_then(|v|path_string(&v).ok()).unwrap_or_default();
        let ref_storage=Box::pin(self.optional(&ctx.cwd,&["rev-parse","--show-ref-format"],cancel)).await?.map_or(String::new(),|v|ref_format(&v));
        Box::pin(self.check_context(ctx,&ctx.repo.tree_id,cancel)).await?;
        Ok(RepositoryStructure{tree_id:ctx.repo.tree_id.clone(),observed_tree_id:ctx.repo.tree_id.clone(),
            root:ctx.repo.root.clone(),git_dir:ctx.repo.git_dir.clone(),common_dir:ctx.repo.common_dir.clone(),
            index_path,object_dir,object_format,ref_storage,bare,linked:ctx.repo.git_dir!=ctx.repo.common_dir,
            selected_path_key:Vec::new(),associated:None})
    }

    // Keep the composed call state heap allocated: real dispatcher worker threads
    // have smaller stacks than direct current-thread unit tests.
    pub async fn repository_structure(&self,ctx:&Context,q:&RepositoryStructureQuery,cancel:Cancel)->Result<RepositoryStructure>{
        Box::pin(self.check_context(ctx,&q.tree_id,&cancel)).await?;
        if q.selected_path_key.len()>8192||(!q.selected_path_key.is_empty()&&(!q.trust_selected||!q.include_worktrees)){
            return Err(invalid());
        }
        let registrations=if q.include_worktrees{
            match Box::pin(self.worktree_list(ctx,&WorktreeListQuery{tree_id:q.tree_id.clone()},cancel.clone())).await{
                Ok(v)=>Some(v),
                Err(e) if q.selected_path_key.is_empty()&&e.code!=ErrorCode::Canceled as i32&&e.code!=ErrorCode::StaleContext as i32=>None,
                Err(e)=>return Err(e),
            }
        }else{None};
        let selected=if q.selected_path_key.is_empty(){None}else{
            let list=registrations.as_ref().ok_or_else(stale_structure)?;
            let observed=list.entries.iter().find(|e|e.path_key==q.selected_path_key&&!e.prunable).ok_or_else(stale_structure)?;
            let path=std::str::from_utf8(&observed.path_key).map_err(|_|unsupported())?;
            let actual=Path::new(path).canonicalize().map_err(|_|stale_structure())?;
            // Explicit independent trust, verified registration membership, then
            // actual Git root/common readback. Never persist the selected context.
            let linked=Box::pin(self.open(path,true,cancel.clone())).await?;
            if linked.repo.common_dir!=ctx.repo.common_dir||path_string(&actual)?!=linked.repo.root{return Err(stale_structure());}
            Some(linked)
        };
        let target=selected.as_ref().unwrap_or(ctx);
        let mut result=Box::pin(self.observed_structure(target,&cancel)).await?;
        // Re-read all observed fixed fields to reject drift across subprocesses.
        if result!=Box::pin(self.observed_structure(target,&cancel)).await?{return Err(stale_structure());}
        Box::pin(self.check_context(ctx,&q.tree_id,&cancel)).await?;
        if let Some(first)=&registrations{
            let second:WorktreeList=Box::pin(self.worktree_list(ctx,&WorktreeListQuery{tree_id:q.tree_id.clone()},cancel.clone())).await?;
            if first!=&second{return Err(stale_structure());}
        }
        result.tree_id=q.tree_id.clone();result.selected_path_key=q.selected_path_key.clone();result.associated=registrations;
        Ok(result)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use std::{fs,process::Command};
    #[test]
    fn unknown_ref_format_is_not_guessed(){
        for raw in [b"--show-ref-format\n".as_slice(),b"unknown\n",b"files\nreftable\n",b""]{
            assert!(ref_format(raw).is_empty());
        }
        assert_eq!(ref_format(b"files\n"),"files");assert_eq!(ref_format(b"reftable\n"),"reftable");
        assert!(path_field(b"index\n").is_empty());
    }
    #[tokio::test]
    async fn linked_structure_has_independent_index_and_shared_object_directory(){
        let temp=crate::test_repository::TempDir::new().unwrap();
        let main=temp.path().join("main checkout");let linked=temp.path().join("linked checkout");
        fs::create_dir(&main).unwrap();
        let git=std::env::split_paths(&std::env::var_os("PATH").unwrap()).map(|p|p.join(if cfg!(windows){"git.exe"}else{"git"}))
            .find(|p|p.is_file()).unwrap().canonicalize().unwrap();
        let run=|args:&[&str]|{
            let mut c=Command::new(&git);c.current_dir(&main);
            for (k,_) in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){c.env_remove(k);}}
            let o=c.env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
                .args(["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false","-c","core.autocrlf=false"])
                .args(args).output().unwrap();
            assert!(o.status.success(),"fixture Git command failed: {:?}",args);
        };
        run(&["init","-q","--template=","-b","main"]);
        fs::write(main.join("a.txt"),b"existing\n").unwrap();run(&["add","--","a.txt"]);run(&["commit","-qm","base"]);
        run(&["worktree","add","-qb","linked",linked.to_str().unwrap(),"HEAD"]);
        assert!(linked.join(".git").is_file());
        let (_tx,c)=watch::channel(false);
        let g=Git::probe(git.to_str().unwrap(),c.clone()).await.unwrap();
        let ctx=g.open(main.to_str().unwrap(),true,c.clone()).await.unwrap();
        let bytes=fs::read(main.join(".git/index")).unwrap();
        let before=ctx.repo.clone();
        let mut q=RepositoryStructureQuery{tree_id:ctx.repo.tree_id.clone(),include_worktrees:true,selected_path_key:Vec::new(),trust_selected:false};
        let a=g.repository_structure(&ctx,&q,c.clone()).await.unwrap();
        assert!(!a.linked&&!a.bare&&!a.index_path.is_empty()&&!a.object_dir.is_empty());
        let rows=a.associated.as_ref().unwrap();assert_eq!(rows.total,2);
        q.selected_path_key=rows.entries.iter().find(|e|e.branch=="refs/heads/linked").unwrap().path_key.clone();
        assert!(g.repository_structure(&ctx,&q,c.clone()).await.is_err());
        q.trust_selected=true;
        let b=g.repository_structure(&ctx,&q,c.clone()).await.unwrap();
        assert!(b.linked&&b.tree_id==a.tree_id&&b.observed_tree_id!=a.observed_tree_id);
        assert_eq!(a.common_dir,b.common_dir);assert_eq!(a.object_dir,b.object_dir);assert_ne!(a.index_path,b.index_path);
        assert_eq!(a.ref_storage,b.ref_storage);
        assert_eq!(before,ctx.repo);assert_eq!(fs::read(main.join(".git/index")).unwrap(),bytes);
        q.selected_path_key=b"/arbitrary/unregistered".to_vec();assert!(g.repository_structure(&ctx,&q,c.clone()).await.is_err());
    }
}
