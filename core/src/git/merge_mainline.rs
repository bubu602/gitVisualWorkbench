//! Explicit parent-bound merge revert. Native revert runs only in a fresh
//! private worktree with a complete bounded independent object-store copy.
//! The result is compared to an independent three-tree computation; no
//! source object/ref/index/worktree writes or execution ticket.
use super::*;
use crate::pb::{CommitReplayPreview,CommitReplayQuery};
#[cfg(target_os="linux")]
use crate::pb::{MergeRevertConflictStage,MergePreviewStatus as Status,MergePreviewChange as Change,MergePreviewEntry};

#[cfg(target_os="linux")]
mod linux {
    use super::*;
    use std::{collections::BTreeSet,io::{Read,Write},os::unix::fs::{OpenOptionsExt,PermissionsExt,MetadataExt}};
    use super::super::merge_preview::{tree_budget,parse_changes,scratch_budget,INPUT_MAX,DISK_MIN};
    const PIN:&str=match option_env!("GITDOCK_OWNED_GIT_SHA256"){Some(v)=>v,None=>""};
    const MAX_EXE:u64=64*1024*1024;
    fn denied()->Failure{failure(ErrorCode::Unsupported,"合并还原仅支持固定 Git、普通根文件和完整独立对象副本；未写入源仓库")}
    fn stale()->Failure{failure(ErrorCode::StaleContext,"合并还原的源仓库身份或对象已变化；请刷新")}
    fn digest(b:&[u8])->String{Sha256::digest(b).iter().map(|n|format!("{n:02x}")).collect()}
    fn executable_bytes(p:&Path,private:bool)->Result<Vec<u8>>{
        let mut f=std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK).open(p).map_err(|_|denied())?;
        let m=f.metadata().map_err(|_|denied())?;
        if !m.is_file()||m.len()>MAX_EXE||private&&(m.uid()!=unsafe{libc::geteuid()}||m.mode()&0o777!=0o500||m.nlink()!=1){return Err(denied());}
        let mut b=Vec::new();(&mut f).take(MAX_EXE+1).read_to_end(&mut b).map_err(|_|denied())?;
        if b.len() as u64!=m.len()||!is_oid(PIN,64)||digest(&b)!=PIN{return Err(denied());}Ok(b)
    }
    // Restrict to single-component, ordinary, portable paths. Disallow all
    // special attribute/git metadata names; no filters, drivers or symlinks.
    fn key_ok(p:&[u8])->bool{
        !p.is_empty()&&p.len()<=100&&p.iter().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(b))&&
        !p.starts_with(b".")&&!p.ends_with(b".")&&!p.eq_ignore_ascii_case(b".git")&&
        crate::backup_manifest::validate_path(p,crate::backup_manifest::Platform::Unix).is_ok()
    }
    fn tree_paths(raw:&[u8])->Result<BTreeSet<Vec<u8>>>{
        let mut paths=BTreeSet::new();if raw.is_empty(){return Ok(paths);}
        for row in raw.strip_suffix(&[0]).ok_or_else(failed)?.split(|b|*b==0){
            let tab=row.iter().position(|b|*b==b'\t').ok_or_else(failed)?;
            let key=&row[tab+1..];if !key_ok(key)||!paths.insert(key.to_vec()){return Err(denied());}
        }Ok(paths)
    }
    fn stages(raw:&[u8],len:usize)->Result<Vec<MergeRevertConflictStage>>{
        let mut seen=BTreeSet::new();let mut result=vec![];
        if raw.is_empty(){return Ok(result);}
        for row in raw.strip_suffix(&[0]).ok_or_else(failed)?.split(|b|*b==0){
            let tab=row.iter().position(|b|*b==b'\t').ok_or_else(failed)?;
            let path=&row[tab+1..];let fields=std::str::from_utf8(&row[..tab]).map_err(|_|failed())?.split_ascii_whitespace().collect::<Vec<_>>();
            if fields.len()!=3||!key_ok(path)||!is_oid(fields[1],len)||fields[1].bytes().all(|b|b==b'0'){return Err(denied());}
            let mode=match fields[0]{"100644"=>0o100644,"100755"=>0o100755,_=>return Err(denied())};
            let stage=match fields[2]{"1"=>1,"2"=>2,"3"=>3,_=>return Err(denied())};
            if !seen.insert((path.to_vec(),stage))||result.len()>=6000{return Err(denied());}
            result.push(MergeRevertConflictStage{path_key:path.to_vec(),stage,mode,oid:fields[1].into()});
        }
        result.sort_by(|a,b|a.path_key.cmp(&b.path_key).then(a.stage.cmp(&b.stage)));Ok(result)
    }
    async fn call(g:&Git,dir:&Path,args:&[&str],c:&Cancel,work:bool)->Result<(Option<i32>,Vec<u8>)>{
        let mut av=vec!["-c".into(),"core.hooksPath=/dev/null".into(),"-c".into(),"commit.gpgsign=false".into(),"-c".into(),"rerere.enabled=false".into()];
        if work{av.extend(["--git-dir=.".into(),"--work-tree=review-worktree".into(),"-c".into(),"core.bare=false".into()]);}
        av.extend(args.iter().map(|x|x.to_string()));
        let mut cmd=g.command(Some(dir),&av);
        cmd.env("GIT_EXEC_PATH",dir.join("no-programs")).env("GIT_AUTHOR_NAME","Private Preview").env("GIT_AUTHOR_EMAIL","preview@example.invalid").env("GIT_COMMITTER_NAME","Private Preview").env("GIT_COMMITTER_EMAIL","preview@example.invalid")
            .env("GIT_AUTHOR_DATE","2000-01-01T00:00:00Z").env("GIT_COMMITTER_DATE","2000-01-01T00:00:00Z").env("GIT_EDITOR","false");
        let (code,out,_)=g.run_child_diagnostic(cmd,None,c.clone(),Duration::from_secs(15),true,Some(dir),OUTPUT_LIMIT,true).await?;
        Ok((code,out))
    }
    async fn ok(g:&Git,dir:&Path,args:&[&str],c:&Cancel,work:bool)->Result<Vec<u8>>{
        let (status,raw)=call(g,dir,args,c,work).await?;if status!=Some(0){return Err(failed());}Ok(raw)
    }
    pub(super) async fn run(g:&Git,ctx:&Context,q:&CommitReplayQuery,c:Cancel)->Result<CommitReplayPreview>{
        if ctx.repo.bare||q.mainline_index>2||q.mainline_index==0||!q.explicitly_selected_mainline{return Err(denied());}
        let id=ctx.opened_identity.ok_or_else(stale)?;
        if preview_context_identity(ctx)?!=id{return Err(stale());}
        super::super::config_overview::direct_context(ctx,&q.tree_id)?;super::super::fixed_graph::graph_layout(ctx)?;
        g.check_context(ctx,&q.tree_id,&c).await?;g.verify_staged_head(ctx,&c).await?;g.graph_shallow_guard(ctx,&c).await?;
        let cfg=Box::pin(g.draft_config(ctx,&c)).await?;
        // Separate pinned executable cache; no private working tree is ever
        // entered using the original installation after attestation.
        let bin=Git::private_git_cache(ctx,None)?;
        let original=g.exe.canonicalize().map_err(|_|denied())?;
        let path=bin.path().join("pinned-git");let bytes=executable_bytes(&original,false)?;
        let mut f=std::fs::OpenOptions::new().create_new(true).write(true).mode(0o500).open(&path).map_err(|_|failed())?;
        f.write_all(&bytes).and_then(|_|f.sync_all()).map_err(|_|failed())?;drop(f);drop(bytes);
        let mut native=g.clone();native.exe=path;executable_bytes(&native.exe,true)?;
        let image=super::super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?;
        let scratch=Box::pin(native.maintenance_copy(ctx,&q.tree_id,&image,&c)).await?;let dir=scratch.path();
        if fs2::available_space(dir).map_err(|_|failed())?<DISK_MIN{return Err(limited());}
        let parents=line(&ok(&native,dir,&["rev-list","--parents","-n","1",&q.commit_oid],&c,false).await?)?;
        let ids=parents.split_ascii_whitespace().collect::<Vec<_>>();
        if ids.len()!=3||ids[0]!=q.commit_oid||ids[1]==ids[2]||ids[q.mainline_index as usize]!=q.mainline_parent_oid||
            ids.iter().any(|v|!is_oid(v,ctx.oid_len)){return Err(denied());}
        let parent=&q.mainline_parent_oid;
        if call(&native,dir,&["merge-base","--is-ancestor",&q.commit_oid,&q.head_oid],&c,false).await?.0!=Some(0){return Err(denied());}
        let mut total=0u64;let mut all_paths=BTreeSet::new();
        for oid in [&q.head_oid,&q.commit_oid,parent]{
            if ok(&native,dir,&["cat-file","-t",oid],&c,false).await?!=b"commit\n"{return Err(denied());}
            let raw=ok(&native,dir,&["ls-tree","-r","-l","-z",oid,"--"],&c,false).await?;
            total=total.checked_add(tree_budget(&raw,ctx.oid_len)?).ok_or_else(limited)?;if total>INPUT_MAX{return Err(limited());}
            all_paths.extend(tree_paths(&raw)?);
        }
        if all_paths.iter().map(|v|v.to_ascii_lowercase()).collect::<BTreeSet<_>>().len()!=all_paths.len(){return Err(denied());}
        let base=format!("--merge-base={}",q.commit_oid);
        let (expected_code,raw)=call(&native,dir,&["merge-tree","--write-tree","--no-messages","-z",&base,&q.head_oid,parent],&c,false).await?;
        if !matches!(expected_code,Some(0)|Some(1)){return Err(denied());}
        let split=raw.iter().position(|b|*b==0).ok_or_else(failed)?;
        let tree=std::str::from_utf8(&raw[..split]).map_err(|_|failed())?.to_owned();
        if !is_oid(&tree,ctx.oid_len){return Err(failed());}
        let expected=stages(&raw[split+1..],ctx.oid_len)?;
        if (expected_code==Some(0))!=expected.is_empty(){return Err(denied());}
        std::fs::create_dir(dir.join("review-worktree")).map_err(|_|failed())?;
        ok(&native,dir,&["update-ref","--no-deref","HEAD",&q.head_oid],&c,false).await?;
        ok(&native,dir,&["read-tree","--reset","-u",&q.head_oid],&c,true).await?;
        let index=q.mainline_index.to_string();
        let (code,_)=call(&native,dir,&["revert","--no-commit","-m",&index,&q.commit_oid],&c,true).await?;
        if code!=expected_code||line(&ok(&native,dir,&["rev-parse","HEAD"],&c,false).await?)?!=q.head_oid{return Err(denied());}
        let actual=stages(&ok(&native,dir,&["ls-files","-u","-z"],&c,true).await?,ctx.oid_len)?;
        if actual!=expected{return Err(denied());}
        let mut result=CommitReplayPreview{tree_id:q.tree_id.clone(),head_oid:q.head_oid.clone(),commit_oid:q.commit_oid.clone(),parent_oid:parent.clone(),mainline_index:q.mainline_index,native_private_verified:true,..Default::default()};
        if code==Some(1){
            if line(&ok(&native,dir,&["rev-parse","REVERT_HEAD"],&c,false).await?)?!=q.commit_oid{return Err(denied());}
            let paths=actual.iter().map(|s|s.path_key.clone()).collect::<BTreeSet<_>>();
            if paths.is_empty()||paths.len()>200||paths.iter().any(|p|!all_paths.contains(p)){return Err(denied());}
            result.status=Status::MergePreviewConflict as i32;result.total=paths.len() as u32;
            result.entries=paths.into_iter().map(|p|MergePreviewEntry{display_path:path_display(&p),path_key:p,kind:Change::MergeChangeConflict as i32}).collect();
            result.conflict_stages=actual;
        }else{
            let actual_tree=line(&ok(&native,dir,&["write-tree"],&c,true).await?)?;
            if actual_tree!=tree{return Err(denied());}
            let raw=ok(&native,dir,&["diff-tree","--no-commit-id","--name-status","-r","-z","--no-renames","--no-textconv","--no-ext-diff",&q.head_oid,&tree,"--"],&c,false).await?;
            let (entries,count)=parse_changes(&raw)?;
            if count>200||entries.iter().any(|p|!all_paths.contains(&p.path_key)){return Err(denied());}
            let message=format!("Private merge revert candidate: {} mainline {} {}",q.commit_oid,q.mainline_index,parent);
            let commit=line(&ok(&native,dir,&["commit-tree",&tree,"-p",&q.head_oid,"-m",&message],&c,false).await?)?;
            if !is_oid(&commit,ctx.oid_len)||line(&ok(&native,dir,&["rev-list","--parents","-n","1",&commit],&c,false).await?)?!=format!("{commit} {}",q.head_oid)||
               line(&ok(&native,dir,&["rev-parse",&format!("{commit}^{{tree}}")],&c,false).await?)?!=tree{return Err(denied());}
            result.status=Status::MergePreviewClean as i32;result.total=count;result.entries=entries;result.candidate_tree_oid=tree;result.private_commit_oid=commit;
        }
        scratch_budget(&dir.join("objects"))?;executable_bytes(&native.exe,true)?;
        if preview_context_identity(ctx)?!=id||super::super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?!=image{return Err(stale());}
        cfg.recheck(&c).await?;g.graph_shallow_guard(ctx,&c).await?;g.verify_staged_head(ctx,&c).await?;g.check_context(ctx,&q.tree_id,&c).await?;
        super::super::fixed_graph::graph_layout(ctx)?;Ok(result)
    }
}
impl Git{
    pub(super) async fn explicit_mainline_revert(&self,ctx:&Context,q:&CommitReplayQuery,c:Cancel)->Result<CommitReplayPreview>{
        #[cfg(target_os="linux")]{Box::pin(linux::run(self,ctx,q,c)).await}
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,c);Err(failure(ErrorCode::Unsupported,"当前平台尚未验证隔离合并还原；未执行"))}
    }
}
