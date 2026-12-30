//! Explicit parent-bound merge revert. Native revert runs only in a fresh
//! private worktree with a complete bounded independent object-store copy.
//! The result is compared to an independent three-tree computation; no
//! source object/ref/index/worktree writes or execution ticket.
use super::*;
use crate::pb::{CommitReplayPreview,CommitReplayQuery};
#[cfg(target_os="linux")]
use crate::pb::{MergeRevertConflictStage,MergePreviewStatus as Status,MergePreviewChange as Change,MergePreviewEntry};

#[cfg(target_os="linux")]
mod ordered_guard;
#[cfg(target_os="linux")]
mod linux {
    use super::*;
    use std::{collections::BTreeSet,io::{Read,Write},os::unix::fs::{OpenOptionsExt,PermissionsExt,MetadataExt}};
    use super::super::merge_preview::{tree_budget,parse_changes,scratch_budget,INPUT_MAX,DISK_MIN};
    const PIN:&str=match option_env!("GITDOCK_OWNED_GIT_SHA256"){Some(v)=>v,None=>""};
    const MAX_EXE:u64=64*1024*1024;
    fn denied()->Failure{failure(ErrorCode::Unsupported,"合并还原仅支持固定 Git、普通根文件和完整独立对象副本；未写入源仓库")}
    fn stale()->Failure{failure(ErrorCode::StaleContext,"合并还原的源仓库身份或对象已变化；请刷新")}
    // A fixed phase label is useful for strict refusal without exposing any
    // path, config value, executable bytes or raw command output. Preserve
    // the original typed error code and its existing safe diagnostic.
    fn ordered_stage(mut error:Failure,phase:&'static str)->Failure{
        error.message.push_str("（双项预演：");error.message.push_str(phase);error.message.push('）');error
    }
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
    async fn diagnostic(g:&Git,dir:&Path,args:&[&str],c:&Cancel,work:bool)->Result<(Option<i32>,Vec<u8>,Vec<u8>)>{
        let mut av=vec!["-c".into(),"core.hooksPath=/dev/null".into(),"-c".into(),"commit.gpgsign=false".into(),"-c".into(),"rerere.enabled=false".into()];
        if work{av.extend(["--git-dir=.".into(),"--work-tree=review-worktree".into(),"-c".into(),"core.bare=false".into()]);}
        av.extend(args.iter().map(|x|x.to_string()));
        let mut cmd=g.command(Some(dir),&av);
        cmd.env("GIT_EXEC_PATH",dir.join("no-programs")).env("GIT_AUTHOR_NAME","Private Preview").env("GIT_AUTHOR_EMAIL","preview@example.invalid").env("GIT_COMMITTER_NAME","Private Preview").env("GIT_COMMITTER_EMAIL","preview@example.invalid")
            .env("GIT_AUTHOR_DATE","2000-01-01T00:00:00Z").env("GIT_COMMITTER_DATE","2000-01-01T00:00:00Z").env("GIT_EDITOR","false");
        g.run_child_diagnostic(cmd,None,c.clone(),Duration::from_secs(15),true,Some(dir),OUTPUT_LIMIT,true).await
    }
    async fn call(g:&Git,dir:&Path,args:&[&str],c:&Cancel,work:bool)->Result<(Option<i32>,Vec<u8>)>{
        let (code,out,_)=diagnostic(g,dir,args,c,work).await?;Ok((code,out))
    }
    async fn ok(g:&Git,dir:&Path,args:&[&str],c:&Cancel,work:bool)->Result<Vec<u8>>{
        let (status,raw)=call(g,dir,args,c,work).await?;if status!=Some(0){return Err(failed());}Ok(raw)
    }
    struct OrderedNative<'a>{g:&'a Git,dir:&'a Path,pin:&'a super::ordered_guard::PinSeal,seal:&'a super::ordered_guard::PrivateSeal,c:&'a Cancel}
    impl OrderedNative<'_>{
        async fn call(&self,args:&[&str],work:bool)->Result<(Option<i32>,Vec<u8>,Vec<u8>)>{
            self.pin.check(&self.g.exe)?;executable_bytes(&self.g.exe,true)?;self.seal.check(self.dir,work,self.c)?;
            let (code,out,err)=diagnostic(self.g,self.dir,args,self.c,work).await?;
            self.pin.check(&self.g.exe)?;self.seal.check(self.dir,work,self.c)?;
            if code==Some(0)&&!err.is_empty(){return Err(denied());}Ok((code,out,err))
        }
        async fn ok(&self,args:&[&str],work:bool)->Result<Vec<u8>>{
            let (code,out,_)=self.call(args,work).await?;if code!=Some(0){return Err(denied());}Ok(out)
        }
        async fn bootstrap_detached_head(&self,target:&str,len:usize)->Result<()>{
            if !is_oid(target,len)||target.bytes().all(|b|b==b'0'){return Err(denied());}
            let symbolic=b"ref: refs/heads/main\n";let direct=format!("{target}\n");
            let zero="0".repeat(len);
            self.seal.require_bootstrap_refs(self.dir,symbolic,None,self.c)?;
            if self.ok(&["symbolic-ref","HEAD"],false).await?!=b"refs/heads/main\n"{return Err(denied());}
            let absent=self.call(&["show-ref","--verify","--quiet","refs/heads/main"],false).await?;
            if absent.0!=Some(1)||!absent.1.is_empty()||!absent.2.is_empty(){return Err(denied());}
            self.seal.require_bootstrap_refs(self.dir,symbolic,None,self.c)?;
            // A newly initialized HEAD is an existing dangling symref, not
            // a missing direct ref. First CAS-create its exact private branch
            // from absence, then CAS-detach using the verified target as old.
            if !self.ok(&["update-ref","--no-deref","refs/heads/main",target,&zero],false).await?.is_empty(){return Err(denied());}
            self.seal.require_bootstrap_refs(self.dir,symbolic,Some(direct.as_bytes()),self.c)?;
            if self.ok(&["rev-parse","HEAD"],false).await?!=direct.as_bytes(){return Err(denied());}
            if !self.ok(&["update-ref","--no-deref","HEAD",target,target],false).await?.is_empty(){return Err(denied());}
            self.seal.require_bootstrap_refs(self.dir,direct.as_bytes(),Some(direct.as_bytes()),self.c)?;
            let detached=self.call(&["symbolic-ref","-q","HEAD"],false).await?;
            if detached.0!=Some(1)||!detached.1.is_empty()||!detached.2.is_empty()||self.ok(&["rev-parse","HEAD"],false).await?!=direct.as_bytes(){return Err(denied());}
            if !self.ok(&["update-ref","--no-deref","-d","refs/heads/main",target],false).await?.is_empty(){return Err(denied());}
            let absent=self.call(&["show-ref","--verify","--quiet","refs/heads/main"],false).await?;
            let detached=self.call(&["symbolic-ref","-q","HEAD"],false).await?;
            if absent.0!=Some(1)||!absent.1.is_empty()||!absent.2.is_empty()||detached.0!=Some(1)||!detached.1.is_empty()||!detached.2.is_empty()||self.ok(&["rev-parse","HEAD"],false).await?!=direct.as_bytes(){return Err(denied());}
            self.seal.require_bootstrap_refs(self.dir,direct.as_bytes(),None,self.c)
        }
    }
    fn expected_cherry_conflict(raw:&[u8],oid:&str,subject:&[u8])->bool{
        let Some(raw)=raw.strip_suffix(b"\n")else{return false;};
        let mut lines=raw.split(|b|*b==b'\n');
        let Some(line)=lines.next().and_then(|s|s.strip_prefix(b"error: could not apply "))else{return false;};
        let Some(at)=line.windows(4).position(|s|s==b"... ")else{return false;};
        let abbrev=&line[..at];
        if abbrev.len()<7||abbrev.len()>oid.len()||!oid.as_bytes().starts_with(abbrev)||&line[at+4..]!=subject{return false;}
        // Git's fixed conflict advice can be suppressed; accept only its
        // exact two-line known no-commit text if present, no other warnings.
        let hints=lines.collect::<Vec<_>>();
        hints.is_empty()||hints==[b"hint: after resolving the conflicts, mark the corrected paths".as_slice(),b"hint: with 'git add <paths>' or 'git rm <paths>'".as_slice()]
    }
    #[cfg(test)]
    #[test]
    fn ordered_conflict_diagnostics_are_exact(){
        let id="abcdef0123456789abcdef0123456789abcdef01";
        assert!(expected_cherry_conflict(b"error: could not apply abcdef0... fixture\n",id,b"fixture"));
        assert!(!expected_cherry_conflict(b"warning: extra\nerror: could not apply abcdef0... fixture\n",id,b"fixture"));
        assert!(!expected_cherry_conflict(b"error: could not apply abcdef1... fixture\n",id,b"fixture"));
        assert!(!expected_cherry_conflict(b"error: could not apply abcdef0... other\n",id,b"fixture"));
    }
    // Exactly two contiguous ordinary commits in an independent private
    // copy. Unlike a source sequencer, these candidates are destroyed at
    // reply time, including the first candidate when the second conflicts.
    pub(super) async fn ordered_pair(g:&Git,ctx:&Context,q:&CommitReplayQuery,c:Cancel)->Result<CommitReplayPreview>{
        use crate::pb::OrderedCherryStep;
        if ctx.repo.bare||q.ordered_commit_oids.len()!=2||!q.explicitly_preview_ordered_pair{return Err(denied());}
        use super::ordered_guard::{SourceImage,PinSeal,PrivateSeal,strict_config,strict_private_config};
        if q.tree_id!=ctx.repo.tree_id||q.head_oid!=ctx.repo.head_oid{return Err(stale());}
        // No original/native Git call in the source directory: physical raw
        // metadata/objects capture and exact pin precede any private command.
        let image=SourceImage::capture(ctx,&c).map_err(|e|ordered_stage(e,"源快照"))?;
        let binary=Git::private_git_cache(ctx,None)?;
        let original=g.exe.canonicalize().map_err(|_|denied())?;
        let path=binary.path().join("pinned-git");let bytes=executable_bytes(&original,false)?;
        let mut f=std::fs::OpenOptions::new().create_new(true).write(true).mode(0o500).open(&path).map_err(|_|failed())?;
        f.write_all(&bytes).and_then(|_|f.sync_all()).map_err(|_|failed())?;drop(f);drop(bytes);
        let mut native=g.clone();native.exe=path;executable_bytes(&native.exe,true)?;
        let pin=PinSeal::capture(&native.exe).map_err(|e|ordered_stage(e,"固定程序身份"))?;
        let scratch=Git::private_git_cache(ctx,None)?;let dir=scratch.path();
        if fs2::available_space(dir).map_err(|_|failed())?<DISK_MIN{return Err(limited());}
        // Parse only the physically sealed raw bytes, in private cwd, with
        // includes disabled and strict allowlist. Never load source config.
        let args=["config","--file","-","--no-includes","--null","--list"].map(str::to_owned);
        let mut cmd=native.command(Some(dir),&args);cmd.env("GIT_DIR",dir);
        pin.check(&native.exe)?;
        let(code,records)=native.run_child(cmd,Some(image.config()?.to_vec()),c.clone(),Duration::from_secs(8),true,None,65536).await?;
        if code!=Some(0){return Err(denied());}strict_config(&records,&ctx.repo.object_format).map_err(|e|ordered_stage(e,"源配置"))?;
        let fmt=format!("--object-format={}",ctx.repo.object_format);
        let args=["init","--quiet","--bare","--template=","--ref-format=files","--initial-branch=main",&fmt,"."].map(str::to_owned);
        pin.check(&native.exe)?;executable_bytes(&native.exe,true)?;
        let(code,out)=native.run_child(native.command(Some(dir),&args),None,c.clone(),Duration::from_secs(8),true,Some(dir),1024).await?;
        if code!=Some(0)||!out.is_empty(){return Err(denied());}
        let seal=PrivateSeal::capture(dir,&c).map_err(|e|ordered_stage(e,"私有配置身份"))?;
        let args=["config","--file","-","--no-includes","--null","--list"].map(str::to_owned);
        let mut cmd=native.command(Some(dir),&args);cmd.env("GIT_DIR",dir);
        pin.check(&native.exe)?;executable_bytes(&native.exe,true)?;seal.check(dir,false,&c)?;
        let(code,records)=native.run_child(cmd,Some(seal.config()?.to_vec()),c.clone(),Duration::from_secs(8),true,Some(dir),65536).await?;
        if code!=Some(0){return Err(denied());}strict_private_config(&records,&ctx.repo.object_format).map_err(|e|ordered_stage(e,"私有配置"))?;
        seal.check(dir,false,&c)?;image.copy_loose(dir,&c).map_err(|e|ordered_stage(e,"松散对象独立副本"))?;
        if SourceImage::capture(ctx,&c).map_err(|e|ordered_stage(e,"源快照复核"))?!=image{return Err(stale());}
        let guarded=OrderedNative{g:&native,dir,pin:&pin,seal:&seal,c:&c};
        let selected=&q.ordered_commit_oids;
        let mut parents=Vec::with_capacity(2);
        for oid in selected{
            if guarded.ok(&["cat-file","-t",oid],false).await?!=b"commit\n"{return Err(denied());}
            let raw=line(&guarded.ok(&["rev-list","--parents","-n","1",oid],false).await?)?;
            let ids=raw.split_ascii_whitespace().collect::<Vec<_>>();
            if ids.len()!=2||ids[0]!=oid.as_str()||!is_oid(ids[1],ctx.oid_len){return Err(denied());}
            parents.push(ids[1].to_owned());
        }
        // A reversible arbitrary ordering is not implied. Require the actual
        // second selected commit to be the direct child of the first.
        if parents[1]!=selected[0]{return Err(denied());}
        let mut total=0u64;let mut all_paths=BTreeSet::new();let mut seen=BTreeSet::new();
        for oid in [&q.head_oid,&parents[0],&selected[0],&selected[1]]{
            if !seen.insert(oid){continue;}
            if guarded.ok(&["cat-file","-t",oid],false).await?!=b"commit\n"{return Err(denied());}
            let raw=guarded.ok(&["ls-tree","-r","-l","-z",oid,"--"],false).await?;
            total=total.checked_add(tree_budget(&raw,ctx.oid_len)?).ok_or_else(limited)?;
            if total>INPUT_MAX{return Err(limited());}all_paths.extend(tree_paths(&raw)?);
        }
        if all_paths.len()>200||all_paths.iter().map(|v|v.to_ascii_lowercase()).collect::<BTreeSet<_>>().len()!=all_paths.len(){return Err(denied());}
        guarded.bootstrap_detached_head(&q.head_oid,ctx.oid_len).await.map_err(|e|ordered_stage(e,"私有 HEAD 初始化"))?;
        // No source alternate or selected source config is interpreted. A
        // bounded monitored native fsck checks the independent copied object
        // identities before any private checkout or generated object. Refuse
        // unexpected output or warnings rather than deeming them verified.
        let (fsck,out,err)=guarded.call(&["fsck","--strict","--full","--no-reflogs","--no-dangling","--no-progress",&q.head_oid,&selected[0],&selected[1]],false).await?;
        if fsck!=Some(0)||!out.is_empty()||!err.is_empty(){return Err(denied());}
        std::fs::create_dir(dir.join("review-worktree")).map_err(|_|failed())?;
        guarded.ok(&["read-tree","--reset","-u",&q.head_oid],true).await?;
        let mut input=q.head_oid.clone();let mut rows=Vec::with_capacity(2);
        for (index,(oid,parent)) in selected.iter().zip(parents.iter()).enumerate(){
            let base=format!("--merge-base={parent}");
            let (expected_code,raw,merge_err)=guarded.call(&["merge-tree","--write-tree","--no-messages","-z",&base,&input,oid],false).await?;
            if !matches!(expected_code,Some(0)|Some(1))||!merge_err.is_empty(){return Err(denied());}
            let split=raw.iter().position(|b|*b==0).ok_or_else(failed)?;
            let expected_tree=std::str::from_utf8(&raw[..split]).map_err(|_|failed())?.to_owned();
            if !is_oid(&expected_tree,ctx.oid_len){return Err(denied());}
            let expected=stages(&raw[split+1..],ctx.oid_len)?;
            if (expected_code==Some(0))!=expected.is_empty(){return Err(denied());}
            // Do not manufacture a second-row result when the first cannot
            // complete. This narrow prerequisite only models a completed
            // first private candidate and clean/conflicted second item.
            if index==0&&expected_code!=Some(0){return Err(denied());}
            if line(&guarded.ok(&["rev-parse","HEAD"],false).await?)?!=input{return Err(denied());}
            let subject=guarded.ok(&["show","-s","--no-show-signature","--no-notes","--format=%s",oid],false).await?;
            let subject=subject.strip_suffix(b"\n").ok_or_else(denied)?;
            if subject.is_empty()||subject.len()>256||!subject.iter().all(|b|matches!(*b,32..=126)){return Err(denied());}
            let (code,_,cherry_err)=guarded.call(&["-c","advice.resolveConflict=false","-c","advice.mergeConflict=false","cherry-pick","--no-commit","--no-rerere-autoupdate",oid],true).await?;
            if code==Some(1)&&!expected_cherry_conflict(&cherry_err,oid,subject){return Err(ordered_stage(denied(),"私有冲突诊断"));}
            if code!=expected_code||line(&guarded.ok(&["rev-parse","HEAD"],false).await?)?!=input{return Err(denied());}
            let actual=stages(&guarded.ok(&["ls-files","-u","-z"],true).await?,ctx.oid_len)?;
            if actual!=expected{return Err(denied());}
            let mut row=OrderedCherryStep{original_oid:oid.clone(),original_parent_oid:parent.clone(),input_commit_oid:input.clone(),..Default::default()};
            if code==Some(1){
                let paths=actual.iter().map(|s|s.path_key.clone()).collect::<BTreeSet<_>>();
                if paths.is_empty()||paths.len()>200||paths.iter().any(|p|!all_paths.contains(p)){return Err(denied());}
                row.status=Status::MergePreviewConflict as i32;
                row.entries=paths.into_iter().map(|p|MergePreviewEntry{display_path:path_display(&p),path_key:p,kind:Change::MergeChangeConflict as i32}).collect();
                row.conflict_stages=actual;
            }else{
                let tree=line(&guarded.ok(&["write-tree"],true).await?)?;
                if tree!=expected_tree{return Err(denied());}
                let raw=guarded.ok(&["ls-tree","-r","-l","-z",&tree,"--"],false).await?;
                total=total.checked_add(tree_budget(&raw,ctx.oid_len)?).ok_or_else(limited)?;
                if total>INPUT_MAX||tree_paths(&raw)?.iter().any(|p|!all_paths.contains(p)){return Err(denied());}
                let changes=guarded.ok(&["diff-tree","--no-commit-id","--name-status","-r","-z","--no-renames","--no-textconv","--no-ext-diff",&input,&tree,"--"],false).await?;
                let (entries,count)=parse_changes(&changes)?;
                if count==0||count>200||entries.iter().any(|p|!all_paths.contains(&p.path_key)){return Err(denied());}
                let message=format!("Private ordered cherry candidate {} of 2: {} (source parent {})",index+1,oid,parent);
                let candidate=line(&guarded.ok(&["commit-tree",&tree,"-p",&input,"-m",&message],false).await?)?;
                if !is_oid(&candidate,ctx.oid_len)||candidate==*oid||candidate==input||
                    line(&guarded.ok(&["rev-list","--parents","-n","1",&candidate],false).await?)?!=format!("{candidate} {input}")||
                    line(&guarded.ok(&["rev-parse",&format!("{candidate}^{{tree}}")],false).await?)?!=tree{return Err(denied());}
                let commit=guarded.ok(&["cat-file","commit",&candidate],false).await?;
                let body=commit.windows(2).position(|s|s==b"\n\n").ok_or_else(failed)?;
                if &commit[body+2..]!=format!("{message}\n").as_bytes(){return Err(denied());}
                // CAS only the detached HEAD of this independent cache. The
                // first candidate becomes the exact input of the second step.
                guarded.ok(&["update-ref","--no-deref","HEAD",&candidate,&input],false).await?;
                if line(&guarded.ok(&["rev-parse","HEAD"],false).await?)?!=candidate{return Err(denied());}
                row.status=Status::MergePreviewClean as i32;row.entries=entries;row.private_tree_oid=tree;
                row.private_commit_oid=candidate.clone();input=candidate;
            }
            rows.push(row);scratch_budget(&dir.join("objects"))?;
        }
        // Actual private HEAD still names the completed first candidate on a
        // second conflict, otherwise the second. No resume ticket or durable
        // source result survives the independent cache.
        if rows.len()!=2||rows[0].private_commit_oid.is_empty()||
            rows[1].input_commit_oid!=rows[0].private_commit_oid||
            line(&guarded.ok(&["rev-parse","HEAD"],false).await?)?!=input{return Err(denied());}
        pin.check(&native.exe)?;executable_bytes(&native.exe,true)?;seal.check(dir,true,&c)?;
        if SourceImage::capture(ctx,&c).map_err(|e|ordered_stage(e,"源快照复核"))?!=image{return Err(stale());}
        Ok(CommitReplayPreview{tree_id:q.tree_id.clone(),head_oid:q.head_oid.clone(),ordered_steps:rows,ordered_private_preview_verified:true,..Default::default()})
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
    pub(super) async fn ordered_cherry_pair_preview(&self,ctx:&Context,q:&CommitReplayQuery,c:Cancel)->Result<CommitReplayPreview>{
        #[cfg(target_os="linux")]{
            tokio::time::timeout(Duration::from_secs(75),Box::pin(linux::ordered_pair(self,ctx,q,c))).await
                .map_err(|_|failure(ErrorCode::ResourceLimit,"双项私有预演超时；未生成执行凭据"))?
        }
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,c);Err(failure(ErrorCode::Unsupported,"当前平台尚未验证双项隔离预演；未执行"))}
    }
    pub(super) async fn explicit_mainline_revert(&self,ctx:&Context,q:&CommitReplayQuery,c:Cancel)->Result<CommitReplayPreview>{
        #[cfg(target_os="linux")]{Box::pin(linux::run(self,ctx,q,c)).await}
        #[cfg(not(target_os="linux"))]{let _=(ctx,q,c);Err(failure(ErrorCode::Unsupported,"当前平台尚未验证隔离合并还原；未执行"))}
    }
}
