//! A narrow local-config observation for draft metadata queries. No external
//! includes, no worktree config, no source-path config parser invocation.
use super::*;
use crate::worktree_capture::LocalConfigObservation;

pub(super) struct DraftConfig {
    observed:LocalConfigObservation,
    pub(super) signing_hint:bool,
    pub(super) files_backend:bool,
    // Conservative direct marker presence; only detached ancestry opts in.
    pub(super) partial_clone_markers:bool,
    // Optional strict observation; old draft callers keep their prior
    // behavior. Prefix lookup requires an exact current format match.
    pub(super) object_format:Option<&'static str>,
}
impl DraftConfig {
    pub(super) async fn recheck(&self,cancel:&Cancel)->Result<()> {
        // Bounded metadata check, no await points inside the observation.
        self.observed.recheck(cancel)
    }
}
impl Git {
    pub(super) async fn draft_config(&self,ctx:&Context,cancel:&Cancel)->Result<DraftConfig>{
        let git_dir=PathBuf::from(&ctx.repo.git_dir);
        let common=PathBuf::from(&ctx.repo.common_dir);
        let worker=cancel.clone();
        let observed=tokio::task::spawn_blocking(move||LocalConfigObservation::capture(&git_dir,&common,&worker))
            .await.map_err(|_|failed())??;
        let scratch=Self::private_git_cache(ctx,None)?;
        let bytes=observed.bytes()?;
        if bytes.contains(&0){return Err(unsupported());}
        let mut command=self.command(Some(scratch.path()),&["config","--file","-","--no-includes","--null","--list"].map(str::to_string));
        command.env("GIT_DIR",scratch.path());
        let (code,records)=self.run_child(command,Some(bytes.to_vec()),cancel.clone(),Duration::from_secs(15),true,None,64*1024).await?;
        if code!=Some(0){return Err(unsupported());}
        let mut hint=false;let mut files_backend=true;let mut partial_clone_markers=false;
        let(mut version_seen,mut format_seen,mut format_valid)=(false,false,true);
        let mut version=None;let mut format=Some("sha1");
        for record in records.strip_suffix(b"\0").ok_or_else(unsupported)?.split(|b|*b==0){
            let key=record.split(|b|*b==b'\n').next().ok_or_else(unsupported)?.to_ascii_lowercase();
            if key.is_empty()||key.starts_with(b"include.")||key.starts_with(b"includeif.")||
                matches!(key.as_slice(),b"extensions.worktreeconfig"|b"core.worktree"){
                return Err(failure(ErrorCode::Unsupported,"草稿不读取外部配置、工作树专属配置或重定向工作树"));
            }
            partial_clone_markers|=key==b"extensions.partialclone"||key.starts_with(b"remote.")&&(key.ends_with(b".promisor")||key.ends_with(b".partialclonefilter"));
            if key==b"extensions.refstorage" {files_backend &= record.splitn(2,|b|*b==b'\n').nth(1)==Some(b"files".as_slice());}
            if key==b"core.repositoryformatversion"{
                if version_seen{format_valid=false;}version_seen=true;
                version=match record.splitn(2,|b|*b==b'\n').nth(1){Some(b"0")=>Some(0),Some(b"1")=>Some(1),_=>None};
            }
            if key==b"extensions.objectformat"{
                if format_seen{format_valid=false;}format_seen=true;
                format=match record.splitn(2,|b|*b==b'\n').nth(1){Some(b"sha1")=>Some("sha1"),Some(b"sha256")=>Some("sha256"),_=>None};
            }
            hint|=matches!(key.as_slice(),b"tag.gpgsign"|b"tag.forcesignannotated"|b"gpg.format"|b"gpg.program"|b"user.signingkey")||key.starts_with(b"gpg.");
        }
        observed.recheck(cancel)?;
        let object_format=if !format_valid{None}else{match(version,format,format_seen){
            (Some(0),Some("sha1"),false)=>Some("sha1"),
            (Some(1),Some("sha1"),_)=>Some("sha1"),
            (Some(1),Some("sha256"),true)=>Some("sha256"),
            _=>None,
        }};
        Ok(DraftConfig{observed,signing_hint:hint,files_backend,partial_clone_markers,object_format})
    }
    // A raw tree delta's mode does not prove referenced object type. Require
    // actual blob type for regular/symlink data; gitlinks remain foreign OIDs.
    pub(super) async fn verify_draft_delta_objects(&self,private:&Path,files:&[StagedFile],cancel:&Cancel)->Result<()>{
        let mut seen=HashSet::new();let mut ids=Vec::new();
        for f in files {
            for (mode,oid) in [(f.old_mode,&f.old_oid),(f.new_mode,&f.new_oid)] {
                if mode==0||mode==0o160000 {continue;}
                if !matches!(mode,0o100644|0o100755|0o120000){return Err(unsupported());}
                if seen.insert(oid){ids.push(oid);}
            }
        }
        if ids.is_empty(){return Ok(());}
        let input=ids.iter().map(|id|format!("{id}\n")).collect::<String>().into_bytes();
        let (code,raw)=self.run_input(Some(private),&["cat-file".into(),"--batch-check=%(objectname) %(objecttype)".into()],Some(input),cancel.clone()).await?;
        if code!=Some(0){return Err(failed());}
        let expected=ids.into_iter().map(|id|format!("{id} blob\n")).collect::<String>();
        if raw!=expected.as_bytes(){return Err(failure(ErrorCode::Unsupported,"树差异对象类型与路径模式不一致或对象缺失"));}
        Ok(())
    }
}
