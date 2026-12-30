//! GD044/045: experimental Git may generate objects only in a bounded,
//! independent bare object-store copy. No source alternate/config/ref/index,
//! no user command/flags/editor, no executable update-ref output returned.
use super::*;
use super::{maintenance,ref_diagnostics,commit_note::{paths,strict_oid}};
use crate::pb::{NativeHistorySplitQuery,NativeHistorySplit,NativeReplayQuery,NativeReplay,NativeReplayCommit};
use cap_fs_ext::{DirExt,FollowSymlinks,OpenOptionsFollowExt,MetadataExt as CapMetadataExt};
use cap_std::fs::{Dir,OpenOptions};
use std::{collections::{BTreeMap,BTreeSet},io::Read,time::SystemTime};
const SNAP_BYTES:u64=64*1024*1024;const SNAP_ENTRIES:usize=6000;
const PATH_MAX:usize=1000;const SELECTED_MAX:usize=32;const REPLAY_MAX:usize=16;
const PRIVATE_REF:&str="refs/heads/gitdock-experimental-preview";
fn stale_source()->Failure{failure(ErrorCode::StaleContext,"源仓库内容、身份或元数据已变化；私有预演结果作废")}
fn no_native()->Failure{failure(ErrorCode::Unsupported,"当前 Git 或仓库不具备已核验的实验性私有预演能力；仅保留只读草稿")}
#[derive(PartialEq,Eq)]
struct SourceEntry{dev:u64,ino:u64,len:u64,modified:SystemTime,readonly:bool,mode:u32,digest:Option<[u8;32]>}
type SourceSnapshot=BTreeMap<String,SourceEntry>;
fn stamp(md:&cap_std::fs::Metadata,digest:Option<[u8;32]>)->Result<SourceEntry>{
    #[cfg(unix)] let mode={use cap_std::fs::PermissionsExt;md.permissions().mode()};
    #[cfg(not(unix))] let mode=0;
    Ok(SourceEntry{dev:md.dev(),ino:md.ino(),len:if md.is_dir(){0}else{md.len()},modified:md.modified().map_err(|_|failed())?.into_std(),readonly:md.permissions().readonly(),mode,digest})
}
fn collect_source(dir:&Dir,prefix:&str,depth:usize,remaining:&mut u64,out:&mut SourceSnapshot,c:&Cancel)->Result<()>{
    if depth>32{return Err(limited());}if *c.borrow(){return Err(canceled());}
    let before=dir.dir_metadata().map_err(|_|failed())?;
    let mut names=Vec::new();for entry in dir.entries().map_err(|_|unsupported())?{
        let name=entry.map_err(|_|unsupported())?.file_name().into_string().map_err(|_|unsupported())?;
        if names.len()+out.len()>=SNAP_ENTRIES{return Err(limited());}if name.is_empty()||name.len()>512||name.chars().any(char::is_control){return Err(unsupported());}names.push(name);
    }names.sort();
    for name in names{
        if *c.borrow(){return Err(canceled());}if out.len()>=SNAP_ENTRIES{return Err(limited());}
        let key=if prefix.is_empty(){name.clone()}else{format!("{prefix}/{name}")};if key.len()>4096{return Err(limited());}
        if name.eq_ignore_ascii_case(".git")&&key!=".git"{return Err(unsupported());}
        if key.starts_with(".git/")&&(name.ends_with(".lock")||name=="gc.pid"){return Err(failure(ErrorCode::Busy,"源仓库含锁；未开始私有预演"));}
        let md=dir.symlink_metadata(&name).map_err(|_|stale_source())?;
        if md.is_dir(){
            let child=dir.open_dir_nofollow(&name).map_err(|_|unsupported())?;crate::worktree_capture::same_volume_directory(dir,&child)?;
            let opened=child.dir_metadata().map_err(|_|failed())?;if stamp(&md,None)?!=stamp(&opened,None)?{return Err(stale_source());}
            if out.insert(key.clone(),stamp(&md,None)?).is_some(){return Err(failed());}collect_source(&child,&key,depth+1,remaining,out,c)?;
        }else if md.is_file()&&md.nlink()==1{
            if md.len()>*remaining{return Err(limited());}
            let mut options=OpenOptions::new();options.read(true).follow(FollowSymlinks::No);
            #[cfg(unix)]{use cap_std::fs::OpenOptionsExt;options.custom_flags(libc::O_NONBLOCK|libc::O_NOCTTY);}
            let mut f=dir.open_with(&name,&options).map_err(|_|unsupported())?;crate::worktree_capture::same_volume_regular_file(dir,&f)?;
            let pre=f.metadata().map_err(|_|failed())?;if stamp(&md,None)?!=stamp(&pre,None)?{return Err(stale_source());}
            let mut hash=Sha256::new();let mut n=0u64;let mut buf=[0u8;32768];loop{if *c.borrow(){return Err(canceled());}let count=f.read(&mut buf).map_err(|_|failed())?;if count==0{break;}n=n.checked_add(count as u64).ok_or_else(limited)?;if n>md.len()||n>*remaining{return Err(stale_source());}hash.update(&buf[..count]);}
            let post=f.metadata().map_err(|_|failed())?;let current=dir.symlink_metadata(&name).map_err(|_|stale_source())?;
            if n!=md.len()||stamp(&pre,None)?!=stamp(&post,None)?||stamp(&pre,None)?!=stamp(&current,None)?||!current.is_file()||current.nlink()!=1{return Err(stale_source());}
            *remaining-=n;out.insert(key,stamp(&pre,Some(hash.finalize().into()))?);
        }else{return Err(no_native());}
    }
    if stamp(&before,None)?!=stamp(&dir.dir_metadata().map_err(|_|failed())?,None)?{return Err(stale_source());}Ok(())
}
fn capture_source(root:&Path,c:&Cancel)->Result<SourceSnapshot>{
    let dir=crate::worktree_capture::open_root(root)?;let mut entries=BTreeMap::new();let root_meta=dir.dir_metadata().map_err(|_|failed())?;
    entries.insert(String::new(),stamp(&root_meta,None)?);let mut remaining=SNAP_BYTES;collect_source(&dir,"",0,&mut remaining,&mut entries,c)?;
    let again=crate::worktree_capture::open_root(root)?;if stamp(&again.dir_metadata().map_err(|_|failed())?,None)?!=stamp(&root_meta,None)?{return Err(stale_source());}Ok(entries)
}
async fn observe_source(root:PathBuf,c:Cancel)->Result<SourceSnapshot>{tokio::task::spawn_blocking(move||capture_source(&root,&c)).await.map_err(|_|failed())?}
fn seal(source:&SourceSnapshot)->String{let mut h=Sha256::new();h.update(b"GitDock/native-experimental-source/v1\0");for(k,v)in source{h.update((k.len() as u64).to_be_bytes());h.update(k);h.update(v.dev.to_be_bytes());h.update(v.ino.to_be_bytes());h.update(v.len.to_be_bytes());h.update([v.readonly as u8]);h.update(v.mode.to_be_bytes());let stamp= v.modified.duration_since(SystemTime::UNIX_EPOCH).map(|x|x.as_nanos()).unwrap_or(0);h.update(stamp.to_be_bytes());if let Some(d)=v.digest{h.update([1]);h.update(d);}else{h.update([0]);}}format!("{:x}",h.finalize())}
fn valid_path(raw:&[u8])->Result<&str>{let path=std::str::from_utf8(raw).map_err(|_|no_native())?;if path.is_empty()||raw.len()>1024||path.chars().any(char::is_control)||path.contains(['\\',':','*','?','[',']'])||path.split('/').any(|p|p.is_empty()||p=="."||p==".."||p.eq_ignore_ascii_case(".git")){return Err(no_native());}Ok(path)}
fn print_update(raw:&[u8],expected_ref:&str,expected_old:&str,len:usize,split:bool)->Result<String>{
    let lines=raw.strip_suffix(b"\n").ok_or_else(failed)?.split(|b|*b==b'\n').collect::<Vec<_>>();let last=*lines.last().ok_or_else(failed)?;
    if !split&&lines.len()!=1||lines[..lines.len()-1].iter().any(|l|l.starts_with(b"update ")){return Err(failed());}
    let fields=last.split(|b|*b==b' ').collect::<Vec<_>>();if fields.len()!=4||fields[0]!=b"update"||fields[1]!=expected_ref.as_bytes()||fields[3]!=expected_old.as_bytes(){return Err(failed());}
    let generated=strict_oid(fields[2],len)?;if generated==expected_old{return Err(no_native());}Ok(generated)
}
#[cfg(target_os="linux")]
fn fixed_editor()->Result<&'static str>{use std::os::unix::fs::MetadataExt;let p=Path::new("/usr/bin/true");let md=std::fs::symlink_metadata(p).map_err(|_|no_native())?;
    if !md.is_file()||p.canonicalize().map_err(|_|no_native())?!=p||md.mode()&0o022!=0||md.mode()&0o111==0{return Err(no_native());}Ok("/usr/bin/true")}
#[cfg(not(target_os="linux"))]
fn fixed_editor()->Result<&'static str>{Err(no_native())}
struct PrivatePlan{scratch:cache_lease::Cache,source:SourceSnapshot,source_ref:String,refs:ref_diagnostics::Snapshot,objects:BTreeSet<String>}
impl Git{
    async fn native_plan_prepare(&self,ctx:&Context,id:&str,c:&Cancel)->Result<PrivatePlan>{
        // Current production support is limited to the audited Linux Git CLI;
        // Windows/macOS and older/unknown experimental revisions fail closed.
        if !cfg!(target_os="linux")||ctx.repo.bare||ctx.repo.shallow||!ctx.repo.sequence.is_empty()||ctx.repo.head_oid.is_empty()||!ctx.head_ref_raw.starts_with("refs/heads/")||ctx.head_ref_raw!=ctx.repo.head_ref{return Err(no_native());}
        if self.version.split_whitespace().nth(2).and_then(|v|{let mut p=v.split('.');Some((p.next()?.parse::<u32>().ok()?,p.next()?.parse::<u32>().ok()?))})!=Some((2,56)){return Err(no_native());}
        let root=Path::new(&ctx.repo.root);if ctx.cwd!=root||Path::new(&ctx.repo.git_dir)!=root.join(".git")||ctx.repo.common_dir!=ctx.repo.git_dir{return Err(no_native());}
        self.check_context(ctx,id,c).await?;self.verify_staged_head(ctx,c).await?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale_source());}
        let source=observe_source(root.to_path_buf(),c.clone()).await?;
        // Guard direct file-reference observation and reject source alternates.
        let(git_dir,_)=paths(ctx,id)?;let refs=ref_diagnostics::capture(&git_dir,c)?;let all=ref_diagnostics::refs(&refs,ctx.oid_len)?;
        let wanted=format!("ref: {}\n",ctx.head_ref_raw);if refs.get("HEAD").map(Vec::as_slice)!=Some(wanted.as_bytes())||!all.get(&ctx.head_ref_raw).is_some_and(|v|v.state=="direct"&&v.oid==ctx.repo.head_oid){return Err(stale_source());}
        // Never let experimental Git write even through an alternate.
        let files=maintenance::snapshot(ctx,id,c,None)?;
        for(k,v)in &files{if source.get(&format!(".git/objects/{k}")).and_then(|e|e.digest)!=Some(Sha256::digest(v).into()){return Err(stale_source());}}
        if observe_source(root.to_path_buf(),c.clone()).await?!=source{return Err(stale_source());}
        let scratch=Box::pin(self.maintenance_copy(ctx,id,&files,c)).await?;let dir=scratch.path();
        if fs2::available_space(dir).map_err(|_|failed())?<512*1024*1024{return Err(limited());}
        self.query(dir,&["symbolic-ref","HEAD",PRIVATE_REF],c).await?;self.query(dir,&["update-ref",PRIVATE_REF,&ctx.repo.head_oid],c).await?;
        // Real Git object verification and a strict input expansion budget,
        // independent of the source's refs/index/config/worktree.
        let objects=self.native_object_ids(dir,ctx.oid_len,c).await?;
        self.native_fsck(dir,c).await?;
        let private=crate::worktree_capture::open_root(dir)?;let refs=ref_diagnostics::capture(&private,c)?;
        Ok(PrivatePlan{scratch,source,source_ref:ctx.head_ref_raw.clone(),refs,objects})
    }
    async fn native_object_ids(&self,p:&Path,len:usize,c:&Cancel)->Result<BTreeSet<String>>{
        let raw=self.query(p,&["cat-file","--batch-all-objects","--batch-check=%(objectname) %(objecttype) %(objectsize)"],c).await?;let mut ids=BTreeSet::new();let mut total=0u64;
        for line in raw.split(|b|*b==b'\n').filter(|v|!v.is_empty()){let fields=line.split(|b|*b==b' ').collect::<Vec<_>>();if fields.len()!=3||!matches!(fields[1],b"commit"|b"tree"|b"blob"|b"tag"){return Err(failed());}
            let id=strict_oid(fields[0],len)?;if !ids.insert(id)||ids.len()>6000{return Err(limited());}let size=std::str::from_utf8(fields[2]).map_err(|_|failed())?.parse::<u64>().map_err(|_|failed())?;total=total.checked_add(size).ok_or_else(limited)?;if size>16*1024*1024||total>128*1024*1024{return Err(limited());}}
        if ids.is_empty(){return Err(no_native());}Ok(ids)
    }
    async fn native_fsck(&self,p:&Path,c:&Cancel)->Result<()>{let args=["fsck","--full","--strict","--no-reflogs","--no-progress"].map(str::to_owned);let(code,_)=self.run_child(self.command(Some(p),&args),None,c.clone(),Duration::from_secs(15),true,Some(p),OUTPUT_LIMIT).await?;if code!=Some(0){return Err(no_native());}Ok(())}
    async fn native_finish(&self,ctx:&Context,id:&str,view:&PrivatePlan,c:&Cancel)->Result<String>{
        if observe_source(ctx.cwd.clone(),c.clone()).await?!=view.source||ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale_source());}
        self.check_context(ctx,id,c).await?;self.verify_staged_head(ctx,c).await?;let private=crate::worktree_capture::open_root(view.scratch.path())?;
        if ref_diagnostics::capture(&private,c)?!=view.refs{return Err(failed());}if *c.borrow(){return Err(canceled());}Ok(seal(&view.source))
    }
    async fn native_commit(&self,p:&Path,oid:&str,len:usize,c:&Cancel)->Result<(String,Vec<String>)>{
        strict_oid(oid.as_bytes(),len)?;let raw=self.query(p,&["cat-file","commit",oid],c).await?;if raw.len()>128*1024{return Err(limited());}
        let header=raw.windows(2).position(|v|v==b"\n\n").ok_or_else(failed)?;let mut tree=None;let mut parents=Vec::new();for l in raw[..header].split(|b|*b==b'\n'){
            if let Some(id)=l.strip_prefix(b"tree "){if tree.replace(strict_oid(id,len)?).is_some(){return Err(failed());}}
            if let Some(id)=l.strip_prefix(b"parent "){parents.push(strict_oid(id,len)?);if parents.len()>32{return Err(limited());}}}
        let (code,hash)=self.run_input(Some(p),&["hash-object".into(),"-t".into(),"commit".into(),"--stdin".into()],Some(raw),c.clone()).await?;
        if code!=Some(0)||line(&hash)?!=oid{return Err(failed());}Ok((tree.ok_or_else(failed)?,parents))
    }
    async fn native_tree(&self,p:&Path,oid:&str,len:usize,c:&Cancel)->Result<u64>{
        let raw=self.query(p,&["ls-tree","-r","-l","-z","--full-tree",oid,"--"],c).await?;let mut total=0u64;let mut seen=HashSet::new();
        if raw.is_empty(){return Ok(0);}let body=raw.strip_suffix(b"\0").ok_or_else(failed)?;
        for row in body.split(|b|*b==0){let tab=row.iter().position(|b|*b==b'\t').ok_or_else(failed)?;let key=&row[tab+1..];let path=valid_path(key)?;if !seen.insert(key)||seen.len()>PATH_MAX{return Err(limited());}if path.split('/').any(|v|v==".gitattributes"||v==".gitmodules"){return Err(no_native());}
            let fields=std::str::from_utf8(&row[..tab]).map_err(|_|failed())?.split_ascii_whitespace().collect::<Vec<_>>();if fields.len()!=4||!matches!(fields[0],"100644"|"100755")||fields[1]!="blob"||!is_oid(fields[2],len){return Err(no_native());}
            let size=fields[3].parse::<u64>().map_err(|_|failed())?;if size>512*1024{return Err(limited());}total=total.checked_add(size).ok_or_else(limited)?;if total>16*1024*1024{return Err(limited());}}
        Ok(total)
    }
    async fn native_diff_paths(&self,p:&Path,left:&str,right:&str,c:&Cancel)->Result<BTreeSet<Vec<u8>>>{
        let raw=self.query(p,&["diff-tree","--no-commit-id","--name-only","-r","-z","--no-renames","--no-textconv","--no-ext-diff",left,right,"--"],c).await?;let mut set=BTreeSet::new();if raw.is_empty(){return Ok(set);}
        for path in raw.strip_suffix(b"\0").ok_or_else(failed)?.split(|b|*b==0){valid_path(path)?;if !set.insert(path.to_vec())||set.len()>PATH_MAX{return Err(limited());}}Ok(set)
    }
    async fn native_linear(&self,p:&Path,start:&str,end:&str,len:usize,c:&Cancel)->Result<Vec<String>>{
        let range=format!("{start}..{end}");let max=format!("--max-count={}",REPLAY_MAX+1);let raw=self.query(p,&["rev-list","--reverse","--topo-order","--parents",&max,&range,"--"],c).await?;
        let mut parsed=Vec::new();for line in raw.split(|v|*v==b'\n').filter(|v|!v.is_empty()){
            let parts=line.split(|b|*b==b' ').map(|part|strict_oid(part,len)).collect::<Result<Vec<_>>>()?;
            if parts.is_empty()||parts.len()>33{return Err(no_native());}parsed.push(parts);if parsed.len()>REPLAY_MAX{return Err(limited());}}
        // Report a concrete merge before any incidental topological gap.
        if let Some(row)=parsed.iter().find(|p|p.len()>2){return Err(failure(ErrorCode::Unsupported,&format!("范围包含合并提交 {}；不会自动线性化",row[0])));}
        let mut previous=start.to_owned();let mut rows=Vec::new();for parts in parsed{if parts.len()!=2||parts[1]!=previous{return Err(no_native());}previous=parts[0].clone();rows.push(previous.clone());}
        if rows.is_empty()||previous!=end{return Err(no_native());}Ok(rows)
    }
    pub async fn native_history_split(&self,ctx:&Context,q:&NativeHistorySplitQuery,c:Cancel)->Result<NativeHistorySplit>{
        if q.commit_oid!=ctx.repo.head_oid||q.selected_paths.is_empty()||q.selected_paths.len()>SELECTED_MAX{return Err(invalid());}
        strict_oid(q.commit_oid.as_bytes(),ctx.oid_len)?;let mut selected=BTreeSet::new();for path in &q.selected_paths{valid_path(path)?;if !selected.insert(path.clone()){return Err(invalid());}}
        let editor=fixed_editor()?;let view=Box::pin(self.native_plan_prepare(ctx,&q.tree_id,&c)).await?;let p=view.scratch.path();let len=ctx.oid_len;
        let work=async{
            let(old_tree,parents)=self.native_commit(p,&q.commit_oid,len,&c).await?;if parents.len()!=1{return Err(no_native());}let parent=parents[0].clone();
            if self.native_tree(p,&parent,len,&c).await?+self.native_tree(p,&q.commit_oid,len,&c).await?>16*1024*1024{return Err(limited());}
            let actual=self.native_diff_paths(p,&parent,&q.commit_oid,&c).await?;if !selected.is_subset(&actual)||selected.len()==actual.len(){return Err(invalid());}
            let mut args=vec!["--literal-pathspecs".into(),"-c".into(),"core.hooksPath=/dev/null".into(),"-c".into(),"commit.gpgSign=false".into(),"-c".into(),"user.name=GitDock Private Preview".into(),"-c".into(),"user.email=preview@example.invalid".into(),"history".into(),"split".into(),q.commit_oid.clone(),"--dry-run".into(),"--update-refs=head".into(),"--".into()];
            for path in &selected{args.push(valid_path(path)?.to_owned());}let mut command=self.command(Some(p),&args);command.env("GIT_EDITOR",editor);
            // Only all hunks of the literal approved paths. Verify exact full
            // path partition independently; never return raw interactive diff.
            let (code,raw)=self.run_child(command,Some(b"a\n".repeat(SELECTED_MAX)),c.clone(),Duration::from_secs(20),true,Some(p),PREVIEW_BLOB_LIMIT).await?;
            if code!=Some(0){return Err(no_native());}let second=print_update(&raw,"HEAD",&q.commit_oid,len,true)?;
            let(second_tree,second_parents)=self.native_commit(p,&second,len,&c).await?;if second_tree!=old_tree||second_parents.len()!=1||view.objects.contains(&second){return Err(failed());}
            let first=second_parents[0].clone();let(first_tree,first_parents)=self.native_commit(p,&first,len,&c).await?;if first_parents!=[parent.clone()]||view.objects.contains(&first)||first==second{return Err(failed());}
            let first_paths=self.native_diff_paths(p,&parent,&first,&c).await?;let second_paths=self.native_diff_paths(p,&first,&second,&c).await?;
            let complement=actual.difference(&selected).cloned().collect::<BTreeSet<_>>();if first_paths!=selected||second_paths!=complement{return Err(no_native());}
            let after=self.native_object_ids(p,len,&c).await?;if !after.contains(&first)||!after.contains(&second){return Err(failed());}self.native_fsck(p,&c).await?;
            Ok(NativeHistorySplit{selection:Some(q.clone()),parent_oid:parent,first_oid:first,second_oid:second.clone(),first_tree_oid:first_tree,second_tree_oid:second_tree,first_paths:first_paths.into_iter().collect(),second_paths:second_paths.into_iter().collect(),printed_ref:"HEAD".into(),printed_old_oid:q.commit_oid.clone(),printed_new_oid:second,observed_source_ref:view.source_ref.clone(),source_snapshot_sha256:String::new(),source_unchanged:false,private_refs_unchanged:false,ephemeral_objects:true})
        }.await;
        let sha=self.native_finish(ctx,&q.tree_id,&view,&c).await?;let mut result=work?;result.source_snapshot_sha256=sha;result.source_unchanged=true;result.private_refs_unchanged=true;Ok(result)
    }
    pub async fn native_replay(&self,ctx:&Context,q:&NativeReplayQuery,c:Cancel)->Result<NativeReplay>{
        let len=ctx.oid_len;for id in [&q.start_oid,&q.end_oid,&q.onto_oid]{strict_oid(id.as_bytes(),len)?;}if q.end_oid!=ctx.repo.head_oid||q.start_oid==q.end_oid||q.onto_oid==q.start_oid||q.onto_oid==q.end_oid{return Err(invalid());}
        let view=Box::pin(self.native_plan_prepare(ctx,&q.tree_id,&c)).await?;let p=view.scratch.path();
        let work=async{
            let originals=self.native_linear(p,&q.start_oid,&q.end_oid,len,&c).await?;self.native_commit(p,&q.onto_oid,len,&c).await?;
            let mut total=self.native_tree(p,&q.start_oid,len,&c).await?+self.native_tree(p,&q.onto_oid,len,&c).await?;
            for oid in &originals{total=total.checked_add(self.native_tree(p,oid,len,&c).await?).ok_or_else(limited)?;if total>32*1024*1024{return Err(limited());}}
            let args=vec!["-c".into(),"core.hooksPath=/dev/null".into(),"-c".into(),"commit.gpgSign=false".into(),"-c".into(),"user.name=GitDock Private Preview".into(),"-c".into(),"user.email=preview@example.invalid".into(),"replay".into(),"--ref-action=print".into(),format!("--onto={}",q.onto_oid),format!("--ref={PRIVATE_REF}"),format!("{}..{}",q.start_oid,q.end_oid)];
            let (code,raw)=self.run_child(self.command(Some(p),&args),None,c.clone(),Duration::from_secs(20),true,Some(p),OUTPUT_LIMIT).await?;if code!=Some(0){return Err(failure(ErrorCode::Unsupported,"私有 Git replay 未生成无冲突的打印计划；未自动切换策略"));}
            let new_tip=print_update(&raw,PRIVATE_REF,&q.end_oid,len,false)?;let generated=self.native_linear(p,&q.onto_oid,&new_tip,len,&c).await?;if generated.len()!=originals.len(){return Err(no_native());}
            let mut commits=Vec::new();let mut old_parent=q.start_oid.clone();let mut new_parent=q.onto_oid.clone();
            for (old,new) in originals.iter().zip(generated.iter()){
                if view.objects.contains(new){return Err(no_native());}let(tree,parents)=self.native_commit(p,new,len,&c).await?;if parents!=[new_parent.clone()]{return Err(failed());}
                // Independently verify the generated tree using a fixed
                // explicit-base three-tree replay, not a guessed new hash.
                let base_arg=format!("--merge-base={old_parent}");let verify=["merge-tree","--write-tree","--name-only","--no-messages","-z",&base_arg,&new_parent,old].map(str::to_owned);
                let(code,answer)=self.run_child(self.command(Some(p),&verify),None,c.clone(),Duration::from_secs(15),true,Some(p),OUTPUT_LIMIT).await?;
                if code!=Some(0)||answer.strip_suffix(b"\0")!=Some(tree.as_bytes()){return Err(no_native());}
                commits.push(NativeReplayCommit{original_oid:old.clone(),generated_oid:new.clone(),generated_parent_oid:new_parent.clone(),generated_tree_oid:tree});old_parent=old.clone();new_parent=new.clone();
            }
            let after=self.native_object_ids(p,len,&c).await?;if generated.iter().any(|id|!after.contains(id)){return Err(failed());}self.native_fsck(p,&c).await?;
            Ok(NativeReplay{selection:Some(q.clone()),commits,printed_ref:PRIVATE_REF.into(),printed_old_oid:q.end_oid.clone(),printed_new_oid:new_tip,observed_source_ref:view.source_ref.clone(),source_snapshot_sha256:String::new(),source_unchanged:false,private_refs_unchanged:false,ephemeral_objects:true})
        }.await;
        let sha=self.native_finish(ctx,&q.tree_id,&view,&c).await?;let mut result=work?;result.source_snapshot_sha256=sha;result.source_unchanged=true;result.private_refs_unchanged=true;Ok(result)
    }
}


pub(super) struct ReplacementOffer { generation:u64,report:crate::pb::ReplacementPrivateResult }
impl Context { pub fn discard_replacement_offer(&mut self){self.replacement_offer=None;} }

// GD046: actual create-only replacement reference in the independently copied
// private store. Never apply a replacement to general native reads, and never
// authorize the source ref: a live refs/replace namespace would invalidate
// ordinary source enrollment/readback and alter external Git interpretation.
#[cfg(target_os="linux")]
impl Git{
    async fn replacement_raw(&self,p:&Path,oid:&str,len:usize,c:&Cancel)->Result<(String,Vec<u8>)>{
        strict_oid(oid.as_bytes(),len)?;
        let kind=line(&self.query(p,&["cat-file","-t",oid],c).await?)?.to_owned();
        if !matches!(kind.as_str(),"commit"|"tree"|"blob"|"tag"){return Err(no_native());}
        let size=line(&self.query(p,&["cat-file","-s",oid],c).await?)?.parse::<usize>().map_err(|_|failed())?;
        if size>512*1024{return Err(limited());}
        let raw=self.query(p,&["cat-file",&kind,oid],c).await?;
        if raw.len()!=size{return Err(failed());}
        let (code,hash)=self.run_input(Some(p),&["hash-object".into(),"-t".into(),kind.clone(),"--stdin".into()],Some(raw.clone()),c.clone()).await?;
        if code!=Some(0)||line(&hash)?!=oid{return Err(failed());}
        Ok((kind,raw))
    }
    pub async fn replacement_private(&self,ctx:&mut Context,q:&crate::pb::ReplacementPrivateQuery,generation:u64,c:Cancel)->Result<crate::pb::ReplacementPrivateResult>{
        let len=ctx.oid_len;
        let offer=ctx.replacement_offer.take();
        if !q.explicitly_private_only||generation==0||q.prepare_only!=q.expected_plan_id.is_empty()||(!q.prepare_only&&q.expected_plan_id.len()!=32){return Err(invalid());}
        let prior=if q.prepare_only{None}else{
            let plan=offer.as_ref().ok_or_else(stale_source)?;
            let selected=plan.report.selection.as_ref().ok_or_else(failed)?;
            if plan.generation.checked_add(1)!=Some(generation)||plan.report.plan_id!=q.expected_plan_id||selected.tree_id!=q.tree_id||selected.original_oid!=q.original_oid||selected.replacement_oid!=q.replacement_oid||plan.report.status!="private_ready"||!plan.report.source_unchanged{return Err(stale_source());}
            Some(&plan.report)
        };
        strict_oid(q.original_oid.as_bytes(),len)?;strict_oid(q.replacement_oid.as_bytes(),len)?;
        let config=Box::pin(self.draft_config(ctx,&c)).await?;
        if !config.files_backend{return Err(no_native());}
        let (root,_)=paths(ctx,&q.tree_id)?;
        let maps=super::replacements::mappings(&root,len,&c)?;
        let (_pin,native)=super::ordinary_branch::private_preview_git(self,ctx)?;
        let mut view=Box::pin(native.native_plan_prepare(ctx,&q.tree_id,&c)).await?;
        let path=view.scratch.path();
        let a=if view.objects.contains(&q.original_oid){Some(native.replacement_raw(path,&q.original_oid,len,&c).await?)}else{None};
        let b=if view.objects.contains(&q.replacement_oid){Some(native.replacement_raw(path,&q.replacement_oid,len,&c).await?)}else{None};
        let mut chain=BTreeSet::new();let mut cursor=&q.replacement_oid;let mut cycle=false;
        loop{if cursor==&q.original_oid||!chain.insert(cursor.clone()){cycle=true;break;}if let Some(next)=maps.get(cursor){cursor=next;}else{break;}}
        let occupied=maps.get(&q.original_oid).cloned().unwrap_or_default();
        let mut result=crate::pb::ReplacementPrivateResult{selection:Some(q.clone()),existing_mapping_count:maps.len() as u32,
            occupied_target_oid:occupied,cycle_risk:cycle,source_execution_allowed:false,..Default::default()};
        if let Some((kind,raw))=&a{result.original_type=kind.clone();result.original_raw_sha256=format!("{:x}",Sha256::digest(raw));result.original_bytes=raw.len() as u64;}
        if let Some((kind,raw))=&b{result.replacement_type=kind.clone();result.replacement_raw_sha256=format!("{:x}",Sha256::digest(raw));result.replacement_bytes=raw.len() as u64;}
        result.original_objects_verified=a.is_some()&&b.is_some();
        result.status=if a.is_none()||b.is_none(){"missing"}else if result.original_type!=result.replacement_type{"type_mismatch"}else if !result.occupied_target_oid.is_empty(){"occupied"}else if cycle{"cycle"}else if !maps.is_empty(){"existing_mappings"}else{"private_only"}.into();
        if let Some(previous)=prior{
            if result.status!="private_only"||previous.source_snapshot_sha256!=seal(&view.source)||previous.original_type!=result.original_type||previous.replacement_type!=result.replacement_type||
                previous.original_raw_sha256!=result.original_raw_sha256||previous.replacement_raw_sha256!=result.replacement_raw_sha256||previous.original_bytes!=result.original_bytes||previous.replacement_bytes!=result.replacement_bytes||previous.existing_mapping_count!=result.existing_mapping_count{return Err(stale_source());}
            result.plan_id=previous.plan_id.clone();result.one_shot_consumed=true;
        }
        if result.status=="private_only"&&q.prepare_only{
            // Preflight is read-only with respect to the intended mapping.
            // A random token identifies this exact one-shot session offer.
            result.status="private_ready".into();let mut token=[0u8;32];
            std::fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut token)).map_err(|_|failed())?;
            result.plan_id=token.to_vec();
        }else if result.status=="private_only"{
            // Even the private action is first-mapping only. Git's replace
            // builtin is invoked without --force; no executable command is
            // returned and the global --no-replace-objects flag stays on.
            super::ordinary_branch::attest_private_preview_git(&native)?;
            native.query(path,&["-c","core.hooksPath=/dev/null","replace",&q.original_oid,&q.replacement_oid],&c).await?;
            let reference=format!("refs/replace/{}",q.original_oid);
            let mut expected=view.refs.clone();if expected.insert(reference.clone(),format!("{}\n",q.replacement_oid).into_bytes()).is_some(){return Err(failed());}
            let private=crate::worktree_capture::open_root(path)?;
            if ref_diagnostics::capture(&private,&c)?!=expected||native.query(path,&["show-ref","--verify","--hash",&reference],&c).await?!=format!("{}\n",q.replacement_oid).as_bytes(){return Err(failed());}
            if Some(native.replacement_raw(path,&q.original_oid,len,&c).await?)!=a||Some(native.replacement_raw(path,&q.replacement_oid,len,&c).await?)!=b||native.native_object_ids(path,len,&c).await?!=view.objects{return Err(failed());}
            native.native_fsck(path,&c).await?;
            result.private_ref=reference;result.private_ref_target=q.replacement_oid.clone();result.private_native_ref_verified=true;
            view.refs=expected;
        }
        super::ordinary_branch::attest_private_preview_git(&native)?;
        result.source_snapshot_sha256=native.native_finish(ctx,&q.tree_id,&view,&c).await?;
        let (again,_)=paths(ctx,&q.tree_id)?;
        if maps!=super::replacements::mappings(&again,len,&c)?{return Err(stale_source());}
        config.recheck(&c).await?;
        result.source_unchanged=true;
        if result.status=="private_ready"{
            ctx.replacement_offer=Some(Arc::new(ReplacementOffer{generation,report:result.clone()}));
        }
        Ok(result)
    }
}
#[cfg(not(target_os="linux"))]
impl Git{
    pub async fn replacement_private(&self,_:&mut Context,_:&crate::pb::ReplacementPrivateQuery,_:u64,_:Cancel)->Result<crate::pb::ReplacementPrivateResult>{Err(no_native())}
}
