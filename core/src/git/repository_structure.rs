//! GD-013. Observe only fixed Git path/ref-format queries. A linked worktree
//! must be selected by exact registered raw key and separately trusted; never
//! open every returned registration or alter the current repository context.
use super::*;
use crate::pb::{RepositoryStructure,RepositoryStructureQuery,WorktreeListQuery,WorktreeList,
    RepositoryStructureProbe,RepositoryStructureProbeReceipt,StructureProbeKind as Kind,
    StructureProbePass as Pass,StructureProbeExecution as Execution,StructureProbeValue as Value,
    StructureProbeOutput as Output};

fn stale_structure()->Failure{failure(ErrorCode::StaleContext,"仓库结构或工作树注册已变化；请重新查询")}
fn ref_format(raw:&[u8])->String{
    match line(raw).as_deref(){Ok("files")=>"files".into(),Ok("reftable")=>"reftable".into(),_=>String::new()}
}
fn path_field(raw:&[u8])->String{
    line(raw).ok().filter(|s|s.len()<=8192&&!s.contains('\0')&&Path::new(s).is_absolute()).unwrap_or_default()
}
const RECEIPT_ROWS: usize = 16;
const RECEIPT_LIMIT: usize = 2048;

fn probe_args(kind:Kind)->Result<&'static [&'static str]>{
    Ok(match kind{
        Kind::Common=>&["rev-parse","--path-format=absolute","--git-common-dir"],
        Kind::GitDir=>&["rev-parse","--absolute-git-dir"],
        Kind::Bare=>&["rev-parse","--is-bare-repository"],
        Kind::Root=>&["rev-parse","--show-toplevel"],
        Kind::ObjectFormat=>&["rev-parse","--show-object-format"],
        Kind::Index=>&["rev-parse","--path-format=absolute","--git-path","index"],
        Kind::Objects=>&["rev-parse","--path-format=absolute","--git-path","objects"],
        Kind::RefFormat=>&["rev-parse","--show-ref-format"],
        Kind::Unspecified=>return Err(invalid()),
    })
}
fn safe_literal(kind:Kind,raw:&[u8])->bool{
    raw.len()<=16 && match kind{
        Kind::Bare=>matches!(raw,b"true"|b"true\n"|b"false"|b"false\n"),
        Kind::ObjectFormat=>matches!(raw,b"sha1"|b"sha1\n"|b"sha256"|b"sha256\n"),
        Kind::RefFormat=>matches!(raw,b"files"|b"files\n"|b"reftable"|b"reftable\n"),
        _=>false,
    }
}
fn path_probe(kind:Kind)->bool{
    matches!(kind,Kind::Common|Kind::GitDir|Kind::Root|Kind::Index|Kind::Objects)
}

// Raw bytes live only long enough to run the original parser and form a
// bounded safe receipt row. Never expose raw paths or stderr, even for success.
struct NativeProbe{kind:Kind,pass:Pass,code:Option<i32>,stdout:Vec<u8>}
impl NativeProbe{
    fn required(&self)->Result<&[u8]>{self.optional().ok_or_else(failed)}
    fn optional(&self)->Option<&[u8]>{(self.code==Some(0)).then_some(self.stdout.as_slice())}
    fn record(self,rows:&mut Option<Vec<RepositoryStructureProbe>>,validated:bool){
        let Some(rows)=rows.as_mut() else{return};
        let value=if self.code!=Some(0){Value::UnknownNativeExit}
            else if validated{Value::Validated}else{Value::UnknownUnverified};
        let literal=value==Value::Validated&&safe_literal(self.kind,&self.stdout);
        let output=if path_probe(self.kind){Output::PathWithheld}
            else if literal{Output::Literal}else{Output::Unavailable};
        rows.push(RepositoryStructureProbe{
            kind:self.kind as i32,pass:self.pass as i32,
            execution:if self.code.is_some(){Execution::Exited as i32}else{Execution::NoExitCode as i32},
            has_exit_code:self.code.is_some(),exit_code:self.code.unwrap_or_default(),
            value:value as i32,output:output as i32,
            literal_stdout:if literal{self.stdout}else{Vec::new()},
        });
    }
}
fn not_run(rows:&mut Option<Vec<RepositoryStructureProbe>>,kind:Kind,pass:Pass,value:Value){
    if let Some(rows)=rows{
        rows.push(RepositoryStructureProbe{kind:kind as i32,pass:pass as i32,
            execution:Execution::NotRun as i32,has_exit_code:false,exit_code:0,
            value:value as i32,output:Output::NotRun as i32,literal_stdout:Vec::new()});
    }
}
impl Git{
    async fn structure_probe(&self,ctx:&Context,kind:Kind,pass:Pass,cancel:&Cancel)->Result<NativeProbe>{
        // Same runner, argv/cwd, bounds and cancellation as query/optional;
        // keep only the existing actual exit status instead of discarding it.
        let args=probe_args(kind)?.iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,stdout)=self.run_status(Some(&ctx.cwd),&args,cancel.clone()).await?;
        Ok(NativeProbe{kind,pass,code,stdout})
    }
    async fn observed_structure(&self,ctx:&Context,cancel:&Cancel,pass:Pass,
        rows:&mut Option<Vec<RepositoryStructureProbe>>)->Result<RepositoryStructure>{
        Box::pin(self.check_context(ctx,&ctx.repo.tree_id,cancel)).await?;
        let p=Box::pin(self.structure_probe(ctx,Kind::Common,pass,cancel)).await?;
        let common=canonical_path(p.required()?)?;p.record(rows,true);
        let p=Box::pin(self.structure_probe(ctx,Kind::GitDir,pass,cancel)).await?;
        let git_dir=canonical_path(p.required()?)?;p.record(rows,true);
        let p=Box::pin(self.structure_probe(ctx,Kind::Bare,pass,cancel)).await?;
        let bare=boolean(p.required()?)?;p.record(rows,true);
        let root=if bare{
            not_run(rows,Kind::Root,pass,Value::DerivedBareRoot);git_dir.clone()
        }else{
            let p=Box::pin(self.structure_probe(ctx,Kind::Root,pass,cancel)).await?;
            let root=canonical_path(p.required()?)?;p.record(rows,true);root
        };
        if path_string(&common)?!=ctx.repo.common_dir||path_string(&git_dir)?!=ctx.repo.git_dir||
            path_string(&root)?!=ctx.repo.root||bare!=ctx.repo.bare{return Err(stale_structure());}
        let p=Box::pin(self.structure_probe(ctx,Kind::ObjectFormat,pass,cancel)).await?;
        let object_format=line(p.required()?)?;
        if object_format!=ctx.repo.object_format{return Err(stale_structure());}
        p.record(rows,true);
        // Failed/unsupported/unrepresentable optional probes remain unknown,
        // with no guess about why a native executable rejected the option.
        let index_path=if bare{
            not_run(rows,Kind::Index,pass,Value::NotApplicable);String::new()
        }else{
            let p=Box::pin(self.structure_probe(ctx,Kind::Index,pass,cancel)).await?;
            let path=p.optional().map_or(String::new(),path_field);p.record(rows,!path.is_empty());path
        };
        let p=Box::pin(self.structure_probe(ctx,Kind::Objects,pass,cancel)).await?;
        let object_dir=p.optional().and_then(|v|canonical_path(v).ok()).and_then(|v|path_string(&v).ok()).unwrap_or_default();
        p.record(rows,!object_dir.is_empty());
        let p=Box::pin(self.structure_probe(ctx,Kind::RefFormat,pass,cancel)).await?;
        let ref_storage=p.optional().map_or(String::new(),ref_format);p.record(rows,!ref_storage.is_empty());
        Box::pin(self.check_context(ctx,&ctx.repo.tree_id,cancel)).await?;
        Ok(RepositoryStructure{tree_id:ctx.repo.tree_id.clone(),observed_tree_id:ctx.repo.tree_id.clone(),
            root:ctx.repo.root.clone(),git_dir:ctx.repo.git_dir.clone(),common_dir:ctx.repo.common_dir.clone(),
            index_path,object_dir,object_format,ref_storage,bare,linked:ctx.repo.git_dir!=ctx.repo.common_dir,
            selected_path_key:Vec::new(),associated:None,probe_receipt:None})
    }

    // Keep the composed call state heap allocated: real dispatcher worker threads
    // have smaller stacks than direct current-thread unit tests.
    pub async fn repository_structure(&self,ctx:&Context,q:&RepositoryStructureQuery,cancel:Cancel)->Result<RepositoryStructure>{
        Box::pin(self.check_context(ctx,&q.tree_id,&cancel)).await?;
        if q.selected_path_key.len()>8192||(!q.selected_path_key.is_empty()&&(!q.trust_selected||!q.include_worktrees)){
            return Err(invalid());
        }
        // A new catalog snapshot is observation only. A selected later-page
        // key still requires the original explicit trust plus the exact
        // previous snapshot, never just a caller-supplied path or offset.
        if (q.capture_associated_catalog&&!q.include_worktrees)
            ||(!q.capture_associated_catalog&&!q.associated_catalog_snapshot.is_empty())
            ||(q.capture_associated_catalog&&
                ((!q.selected_path_key.is_empty()&&q.associated_catalog_snapshot.len()!=32)
                    ||(q.selected_path_key.is_empty()&&!q.associated_catalog_snapshot.is_empty()))){
            return Err(invalid());
        }
        let mut catalog=None;
        let registrations=if q.include_worktrees&&q.capture_associated_catalog{
            match Box::pin(self.worktree_catalog(ctx,&q.tree_id,&cancel)).await{
                Ok(v)=>{
                    if !q.associated_catalog_snapshot.is_empty()&&!v.matches_snapshot(&q.associated_catalog_snapshot){
                        return Err(stale_structure());
                    }
                    let page=v.page(&q.tree_id,0)?;catalog=Some(v);Some(page)
                }
                Err(e) if q.selected_path_key.is_empty()&&e.code!=ErrorCode::Canceled as i32&&e.code!=ErrorCode::StaleContext as i32=>None,
                Err(e)=>return Err(e),
            }
        }else if q.include_worktrees{
            match Box::pin(self.worktree_list(ctx,&WorktreeListQuery{tree_id:q.tree_id.clone(),..Default::default()},cancel.clone())).await{
                Ok(v)=>Some(v),
                Err(e) if q.selected_path_key.is_empty()&&e.code!=ErrorCode::Canceled as i32&&e.code!=ErrorCode::StaleContext as i32=>None,
                Err(e)=>return Err(e),
            }
        }else{None};
        let selected=if q.selected_path_key.is_empty(){None}else{
            let list=registrations.as_ref().ok_or_else(stale_structure)?;
            let entries=catalog.as_ref().map_or(list.entries.as_slice(),|v|v.entries.as_slice());
            let observed=entries.iter().find(|e|e.path_key==q.selected_path_key&&!e.prunable).ok_or_else(stale_structure)?;
            if catalog.is_some()&&observed.bare{return Err(failure(ErrorCode::Unsupported,"裸库登记未给出 HEAD 或引用证据；无法核验所选目录"));}
            let path=std::str::from_utf8(&observed.path_key).map_err(|_|unsupported())?;
            if q.capture_associated_catalog&&!Path::new(path).is_absolute(){return Err(stale_structure());}
            let actual=Path::new(path).canonicalize().map_err(|_|stale_structure())?;
            // Explicit independent trust, verified registration membership, then
            // actual Git root/common readback. Never persist the selected context.
            let linked=Box::pin(self.open(path,true,cancel.clone())).await?;
            if linked.repo.common_dir!=ctx.repo.common_dir||path_string(&actual)?!=linked.repo.root{return Err(stale_structure());}
            if let Some(catalog)=&catalog{
                if !catalog.matches_opened(observed,&linked,&ctx.repo.object_format){return Err(stale_structure());}
            }
            Some(linked)
        };
        let target=selected.as_ref().unwrap_or(ctx);
        let mut observations=q.capture_probe_receipt.then(||Vec::with_capacity(RECEIPT_ROWS));
        let mut result=Box::pin(self.observed_structure(target,&cancel,Pass::Initial,&mut observations)).await?;
        // Re-read the fixed semantic fields exactly as before; retain both passes'
        // actual statuses independently. Distinct optional failure modes may both
        // mean Unknown, not identical literal evidence.
        if result!=Box::pin(self.observed_structure(target,&cancel,Pass::Recheck,&mut observations)).await?{return Err(stale_structure());}
        Box::pin(self.check_context(ctx,&q.tree_id,&cancel)).await?;
        if let Some(first)=&catalog{
            // Compare the complete validated catalog, including native bytes
            // beyond the visible first page, before publishing either view.
            let second=Box::pin(self.worktree_catalog(ctx,&q.tree_id,&cancel)).await?;
            if first!=&second{return Err(stale_structure());}
        }else if let Some(first)=&registrations{
            let second:WorktreeList=Box::pin(self.worktree_list(ctx,&WorktreeListQuery{tree_id:q.tree_id.clone(),..Default::default()},cancel.clone())).await?;
            if first!=&second{return Err(stale_structure());}
        }
        result.tree_id=q.tree_id.clone();result.selected_path_key=q.selected_path_key.clone();result.associated=registrations;
        // Publish only after all original authority/readback checks. A failure,
        // cancellation or stale result never carries locally accumulated evidence.
        if let Some(observations)=observations{
            let receipt=RepositoryStructureProbeReceipt{version:1,observations};
            if receipt.observations.len()!=RECEIPT_ROWS||receipt.encoded_len()>RECEIPT_LIMIT{return Err(limited());}
            result.probe_receipt=Some(receipt);
        }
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
    #[test]
    fn native_probe_receipt_withholds_paths_and_unverified_output(){
        let mut rows=Some(Vec::new());
        let capture=|rows:&mut Option<Vec<RepositoryStructureProbe>>,kind,code,raw:&[u8],validated|{
            NativeProbe{kind,pass:Pass::Initial,code,stdout:raw.to_vec()}.record(rows,validated)
        };
        // These are sanitizer inputs, not native subprocess evidence.
        for raw in [b"/fixture/token=a-secret\n".as_slice(),b"/fixture/\xff",b"/fixture/\0",b"/fixture/\nnew-line"]{
            capture(&mut rows,Kind::Objects,Some(0),raw,true);
        }
        for raw in [b"files\n".as_slice(),b"files",b"reftable\n",b"reftable"]{
            capture(&mut rows,Kind::RefFormat,Some(0),raw,true);
            assert_eq!(rows.as_ref().unwrap().last().unwrap().literal_stdout,raw);
        }
        for raw in [b"--show-ref-format\n".as_slice(),b"files\r\n",b"files\nsecret",b"files\x00"]{
            capture(&mut rows,Kind::RefFormat,Some(0),raw,false);
        }
        capture(&mut rows,Kind::RefFormat,Some(17),b"files\n",false);
        capture(&mut rows,Kind::RefFormat,None,b"files\n",false);
        capture(&mut rows,Kind::RefFormat,Some(0),b"files\n",false);
        not_run(&mut rows,Kind::Root,Pass::Initial,Value::DerivedBareRoot);
        not_run(&mut rows,Kind::Index,Pass::Initial,Value::NotApplicable);
        let rows=rows.unwrap();
        for v in &rows[..4]{assert_eq!(v.output,Output::PathWithheld as i32);assert!(v.literal_stdout.is_empty());}
        for v in &rows[8..]{assert!(v.literal_stdout.is_empty());}
        assert_eq!(rows[12].value,Value::UnknownNativeExit as i32);
        assert!(rows[12].has_exit_code);assert_eq!(rows[12].exit_code,17);
        assert_eq!(rows[13].execution,Execution::NoExitCode as i32);
        assert!(!rows[13].has_exit_code);
        assert_eq!(rows[14].value,Value::UnknownUnverified as i32);
        assert_eq!(rows[15].value,Value::DerivedBareRoot as i32);
        assert_eq!(rows[16].value,Value::NotApplicable as i32);
        assert!(rows[15..].iter().all(|v|v.execution==Execution::NotRun as i32&&!v.has_exit_code));
        let mut disabled=None;
        capture(&mut disabled,Kind::RefFormat,Some(0),b"files\n",true);
        assert!(disabled.is_none());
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
        let mut q=RepositoryStructureQuery{tree_id:ctx.repo.tree_id.clone(),include_worktrees:true,selected_path_key:Vec::new(),trust_selected:false,capture_probe_receipt:false,..Default::default()};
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
