//! GD096 bounded explicit single-file raw-byte blob digest. No filters, writes,
//! source Git subprocess or implicit discovery of other live worktree content.
use super::*;
use super::commit_note::paths;
use super::content_search::{valid_path,literal_os_path,path_blob};
use crate::{pb::{FileHashQuery,FileHashResult},worktree_capture::{Reader,Body}};

impl Git{
    pub async fn file_hash(&self,ctx:&Context,q:&FileHashQuery,cancel:Cancel)->Result<FileHashResult>{
        // Formal live acquisition is developed/tested separately; ordinary
        // installations must not gain worktree byte access via this endpoint.
        self.file_hash_with_scope(ctx,q,cancel,false).await
    }
    async fn file_hash_with_scope(&self,ctx:&Context,q:&FileHashQuery,cancel:Cancel,allow_live:bool)->Result<FileHashResult>{
        if !q.committed_only&&!allow_live{return Err(failure(ErrorCode::Unsupported,"当前安装尚未授权读取实时工作树文件；请选择已提交版本"));}
        if !q.confirm_raw||q.use_filters||q.write_object||ctx.repo.bare||!valid_path(&q.path_key)||ctx.repo.head_oid.is_empty(){
            return Err(failure(ErrorCode::Unsupported,"仅支持明确选择的已提交普通文件原始字节，不执行过滤器、不写对象库"));
        }
        crate::backup_manifest::validate_path(&q.path_key,if cfg!(windows){crate::backup_manifest::Platform::Windows}else{crate::backup_manifest::Platform::Unix}).map_err(|_|invalid())?;
        let(_,objects)=paths(ctx,&q.tree_id)?;
        let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
        let view=self.fixed_object_view(ctx,&objects,&cancel).await?;
        let args=["--literal-pathspecs","ls-tree","-z","--full-tree",&ctx.repo.head_oid,"--"].map(str::to_owned);
        let mut command=self.command(Some(view.path()),&args);command.arg(literal_os_path(&q.path_key)?);
        let(code,raw)=self.run_child(command,None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let(_,blob)=path_blob(&raw,&q.path_key,ctx.oid_len)?;
        if self.immutable_object_type(view.path(),&blob,ctx.oid_len,&cancel).await?!="blob"{return Err(unsupported());}
        let (bytes,live)=if q.committed_only {
            let args=["cat-file","-s",&blob].map(str::to_owned);
            let (code,size_raw)=self.run_child(self.command(Some(view.path()),&args),None,cancel.clone(),Duration::from_secs(15),true,None,128).await?;
            if code!=Some(0){return Err(failed());}
            let size=line(&size_raw)?.parse::<usize>().map_err(|_|failed())?;
            if size>4*1024*1024{return Err(limited());}
            let args=["cat-file","blob",&blob].map(str::to_owned);
            let (code,bytes)=self.run_child(self.command(Some(view.path()),&args),None,cancel.clone(),Duration::from_secs(15),true,None,4*1024*1024).await?;
            if code!=Some(0)||bytes.len()!=size{return Err(failed());}
            (bytes,None)
        }else {
            let root=ctx.cwd.clone();let meta=PathBuf::from(&ctx.repo.git_dir);let common=PathBuf::from(&ctx.repo.common_dir);
            let key=q.path_key.clone();let worker=cancel.clone();
            let(reader,first)=tokio::task::spawn_blocking(move||{
                let reader=Reader::open(&root,&meta,&common)?;
                let observed=reader.capture(&key,&worker)?;Ok::<_,Failure>((reader,observed))
            }).await.map_err(|_|failed())??;
            let Body::Regular{bytes,..}=&first.body else{return Err(unsupported())};
            (bytes.clone(),Some((reader,first)))
        };
        let size=bytes.len() as u64;
        let args=["hash-object","-t","blob","--no-filters","--stdin"].map(str::to_owned);
        let(code,raw)=self.run_child(self.command(Some(view.path()),&args),Some(bytes),cancel.clone(),Duration::from_secs(15),true,None,128).await?;
        if code!=Some(0){return Err(failed());}
        let oid=line(&raw)?;if !is_oid(&oid,ctx.oid_len)||q.committed_only&&oid!=blob{return Err(failed());}
        if let Some((reader,first))=live{
            let key=q.path_key.clone();let worker=cancel.clone();
            tokio::task::spawn_blocking(move||reader.recheck(&key,&first,&worker)).await.map_err(|_|failed())??;
        }
        paths(ctx,&q.tree_id)?;config.recheck(&cancel).await?;
        Ok(FileHashResult{tree_id:q.tree_id.clone(),path_key:q.path_key.clone(),oid,size,object_format:ctx.repo.object_format.clone(),committed_only:q.committed_only})
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[tokio::test]
    async fn development_fixture_live_hash_both_formats(){
        let path=std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|p|p.join(if cfg!(windows){"git.exe"}else{"git"})).find(|p|p.is_file()).unwrap().canonicalize().unwrap();
        let (_sender,cancel)=watch::channel(false);
        let g=Git::probe(path.to_str().unwrap(),cancel.clone()).await.unwrap();
        for format in ["sha1","sha256"]{
            let temp=tempfile::tempdir().unwrap();let dir=temp.path().canonicalize().unwrap();
            let cmd=|args:&[&str]|{
                let mut c=std::process::Command::new(&path);
                for(k,_) in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){c.env_remove(k);}}
                let out=c.current_dir(&dir).args(["-c","user.name=Fixture","-c","user.email=fixture@example.invalid","-c","commit.gpgsign=false","-c","core.autocrlf=false","-c","gc.auto=0"])
                    .args(args).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).output().unwrap();
                assert!(out.status.success());out.stdout
            };
            cmd(&["init","-q","--template=","-b","main",&format!("--object-format={format}")]);
            let file=dir.join("focus.txt");std::fs::write(&file,b"head\n").unwrap();
            cmd(&["add","focus.txt"]);cmd(&["commit","-qm","base"]);
            let ctx=g.open(dir.to_str().unwrap(),true,cancel.clone()).await.unwrap();
            std::fs::write(&file,b"live\r\n").unwrap();
            let expected=line(&cmd(&["hash-object","--no-filters","focus.txt"])).unwrap();
            let q=FileHashQuery{tree_id:ctx.repo.tree_id.clone(),path_key:b"focus.txt".to_vec(),confirm_raw:true,..Default::default()};
            assert!(g.file_hash(&ctx,&q,cancel.clone()).await.is_err());
            let before=std::fs::read(dir.join(".git/index")).unwrap();
            let actual=g.file_hash_with_scope(&ctx,&q,cancel.clone(),true).await.unwrap();
            assert_eq!(actual.oid,expected);assert_eq!(actual.size,6);assert!(!actual.committed_only);
            assert_eq!(before,std::fs::read(dir.join(".git/index")).unwrap());assert_eq!(std::fs::read(&file).unwrap(),b"live\r\n");
            std::fs::write(&file,vec![b'x';4*1024*1024+1]).unwrap();assert!(g.file_hash_with_scope(&ctx,&q,cancel.clone(),true).await.is_err());
        }
    }
    // Deterministically mutate exactly the observed disposable file between
    // capture and publication, rather than relying on timing a subprocess.
    #[test]
    fn hash_observation_rejects_intervening_content_change(){
        let temp=tempfile::tempdir().unwrap();
        let root=temp.path().canonicalize().unwrap().join("worktree");std::fs::create_dir(&root).unwrap();
        let meta=root.join(".git");std::fs::create_dir(&meta).unwrap();
        let file=root.join("focus.txt");std::fs::write(&file,b"first").unwrap();
        let (_sender,cancel)=watch::channel(false);let reader=Reader::open(&root,&meta,&meta).unwrap();
        let first=reader.capture(b"focus.txt",&cancel).unwrap();
        std::fs::write(&file,b"other").unwrap();
        assert_eq!(reader.recheck(b"focus.txt",&first,&cancel).unwrap_err().code,ErrorCode::StaleContext as i32);
    }
}
