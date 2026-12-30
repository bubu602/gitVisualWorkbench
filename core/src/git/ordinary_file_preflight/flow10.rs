//! FLOW-10 real selected ordinary stash simulation in a disposable, clean
//! fixed-target worktree. No source live reads or source writes, no pop,
//! switch, stage, reset, configured merge driver, network or replay.
use super::*;
use crate::pb::{Flow10StashPreviewQuery,Flow10StashPreview,Flow10StashConflict};
use std::collections::{BTreeMap,BTreeSet};
const MAX_FILES:usize=128;
const MAX_CHANGED:usize=16;
const MAX_TREE_BYTES:u64=32*1024*1024;
const MAX_BLOB:usize=2*1024*1024;
#[derive(Clone,PartialEq,Eq)]
struct Entry{mode:u32,oid:String,size:u64}
type Tree=BTreeMap<Vec<u8>,Entry>;
fn stale()->Failure{failure(ErrorCode::StaleContext,"贮藏、目标引用、HEAD 或原始索引变化；请重新选择，不会重放")}
fn denied()->Failure{failure(ErrorCode::Unsupported,"私有贮藏预演仅支持常规两父提交及有限同路径同模式普通文件树；未执行源仓库操作")}
fn ref_name(s:&str)->bool{
    s.strip_prefix("refs/heads/").is_some_and(|v| !v.is_empty()&&v.len()<=240&&v.split('/').count()<=16&&v.split('/').all(|p|
        !p.is_empty()&&!p.starts_with(['.','-'])&&!p.ends_with('.')&&!p.to_ascii_lowercase().ends_with(".lock")&&!p.contains("..")&&
        p.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_.".contains(&b))))
}
fn key_ok(key:&[u8])->Result<Vec<u8>>{
    let path=std::str::from_utf8(key).map_err(|_|denied())?;
    if key.len()>512||path.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))||
        key.split(|b|*b==b'/').count()>16||key.split(|b|*b==b'/').any(|p|p.eq_ignore_ascii_case(b".gitattributes")||p.eq_ignore_ascii_case(b".gitmodules")){return Err(denied());}
    // Apply the stricter portable name profile on all platforms. Actual
    // independent checkout is still native Git, never a path reconstruction.
    backup_manifest::validate_path(key,Platform::Windows).map_err(|_|denied())
}
fn tree_parse(raw:&[u8],oid_len:usize)->Result<(Tree,u64)>{
    let budget=super::super::merge_preview::tree_budget(raw,oid_len)?;
    if raw.is_empty(){return Err(denied());}
    let mut tree=Tree::new();let mut folded=BTreeSet::new();
    for row in raw.strip_suffix(&[0]).ok_or_else(failed)?.split(|x|*x==0){
        let tab=row.iter().position(|b|*b==b'\t').ok_or_else(failed)?;let key=&row[tab+1..];
        if tree.len()>=MAX_FILES||!folded.insert(key_ok(key)?){return Err(denied());}
        let fields=std::str::from_utf8(&row[..tab]).map_err(|_|denied())?.split_whitespace().collect::<Vec<_>>();
        if fields.len()!=4||fields[1]!="blob"||!is_oid(fields[2],oid_len){return Err(denied());}
        let mode=match fields[0]{"100644"=>0o100644,"100755"=>0o100755,_=>return Err(denied())};
        let size=fields[3].parse::<u64>().map_err(|_|denied())?;if size>MAX_BLOB as u64{return Err(limited());}
        if tree.insert(key.to_vec(),Entry{mode,oid:fields[2].into(),size}).is_some(){return Err(denied());}
    }
    Ok((tree,budget))
}
fn same_shape(a:&Tree,b:&Tree)->bool{
    a.len()==b.len()&&a.iter().all(|(key,x)|b.get(key).is_some_and(|v|v.mode==x.mode))
}
fn status_paths(raw:&[u8])->Result<BTreeSet<Vec<u8>>>{
    let mut paths=BTreeSet::new();if raw.is_empty(){return Ok(paths);}
    for row in raw.strip_suffix(&[0]).ok_or_else(failed)?.split(|b|*b==0){
        if row.len()<4||row[2]!=b' '||!matches!(row[0],b' '|b'M'|b'U')||!matches!(row[1],b' '|b'M'|b'U')||row[..2]==*b"  "{return Err(denied());}
        let key=&row[3..];key_ok(key)?;if !paths.insert(key.to_vec())||paths.len()>MAX_CHANGED{return Err(denied());}
    }Ok(paths)
}
fn conflict_rows(raw:&[u8],len:usize,base:&Tree,target:&Tree,stash:&Tree,changed:&BTreeSet<Vec<u8>>)->Result<Vec<Flow10StashConflict>>{
    if raw.is_empty(){return Ok(Vec::new());}
    let mut groups=BTreeMap::<Vec<u8>,BTreeMap<u32,String>>::new();
    for row in raw.strip_suffix(&[0]).ok_or_else(failed)?.split(|b|*b==0){
        let tab=row.iter().position(|b|*b==b'\t').ok_or_else(failed)?;let key=&row[tab+1..];key_ok(key)?;
        if !changed.contains(key){return Err(denied());}
        let fields=std::str::from_utf8(&row[..tab]).map_err(|_|denied())?.split(' ').collect::<Vec<_>>();
        if fields.len()!=3||!is_oid(fields[1],len){return Err(denied());}
        let stage=match fields[2]{"1"=>1,"2"=>2,"3"=>3,_=>return Err(denied())};
        let expected=match stage{1=>base,2=>target,_=>stash}.get(key).ok_or_else(denied)?;
        if fields[0]!=format!("{:o}",expected.mode)||fields[1]!=expected.oid{return Err(denied());}
        let g=groups.entry(key.to_vec()).or_default();if g.insert(stage,fields[1].into()).is_some(){return Err(denied());}
    }
    if groups.len()>MAX_CHANGED{return Err(limited());}
    let mut out=Vec::new();for(key,stages)in groups{
        if stages.len()!=3{return Err(denied());}
        let b=base.get(&key).ok_or_else(denied)?;let t=target.get(&key).ok_or_else(denied)?;let s=stash.get(&key).ok_or_else(denied)?;
        if b.oid==t.oid||b.oid==s.oid||t.oid==s.oid{return Err(denied());}
        out.push(Flow10StashConflict{display_path:path_display(&key),path_key:key,base_oid:stages[&1].clone(),
            target_oid:stages[&2].clone(),stash_oid:stages[&3].clone(),mode:b.mode});
    }Ok(out)
}
impl Git{
    async fn flow10_target(&self,ctx:&Context,q:&Flow10StashPreviewQuery,c:&Cancel)->Result<String>{
        if !ref_name(&q.target_ref)||!is_oid(&q.target_oid,ctx.oid_len){return Err(invalid());}
        if !ctx.repo.branches.iter().any(|b|b.name==q.target_ref&&b.oid==q.target_oid){return Err(stale());}
        let lock=Path::new(&ctx.repo.git_dir).join(format!("{}.lock",q.target_ref));
        match std::fs::symlink_metadata(lock){Err(e)if e.kind()==std::io::ErrorKind::NotFound=>(),Ok(_)=>return Err(failure(ErrorCode::Busy,"目标分支占用；不执行预演")),Err(_)=>return Err(failed())}
        let args=["symbolic-ref","--quiet","--no-recurse",&q.target_ref].map(str::to_owned);
        if self.run_status(Some(&ctx.cwd),&args,c.clone()).await?.0!=Some(1){return Err(denied());}
        let args=["show-ref","--verify","--hash",&q.target_ref].map(str::to_owned);
        let(code,raw)=self.run_status(Some(&ctx.cwd),&args,c.clone()).await?;
        if code!=Some(0)||line(&raw)?!=q.target_oid{return Err(stale());}
        Ok(q.target_oid.clone())
    }
    async fn flow10_parents(&self,dir:&Path,oid:&str,len:usize,c:&Cancel)->Result<Vec<String>>{
        if !is_oid(oid,len)||line(&self.query(dir,&["cat-file","-t",oid],c).await?)?!="commit"{return Err(denied());}
        let raw=self.query(dir,&["rev-list","--parents","--max-count=1",oid,"--"],c).await?;
        let value=line(&raw)?;let mut rows=value.split(' ');
        if rows.next()!=Some(oid){return Err(denied());}let rest=rows.map(str::to_owned).collect::<Vec<_>>();
        if rest.len()>2||rest.iter().any(|p|!is_oid(p,len)){return Err(denied());}Ok(rest)
    }
    async fn flow10_tree(&self,dir:&Path,oid:&str,len:usize,c:&Cancel)->Result<(Tree,u64)>{
        if line(&self.query(dir,&["cat-file","-t",oid],c).await?)?!="commit"{return Err(denied());}
        let args=["ls-tree","-r","-l","-z","--full-tree",oid,"--"].map(str::to_owned);
        let(code,raw)=self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(15),true,None,256*1024).await?;
        if code!=Some(0){return Err(failed());}tree_parse(&raw,len)
    }
    pub async fn flow10_stash_preview(&self,ctx:&Context,q:&Flow10StashPreviewQuery,c:Cancel)->Result<Flow10StashPreview>{
        if !q.confirm_private_simulation{return Err(failure(ErrorCode::TrustRequired,"请明确授权固定目标上的私有贮藏预演"));}
        if q.expected_head_oid!=ctx.repo.head_oid{return Err(stale());}
        if !is_oid(&q.stash_oid,ctx.oid_len){return Err(invalid());}
        let identity=self.ordinary_identity(ctx,&q.tree_id)?;
        super::super::fixed_graph::graph_layout(ctx)?;
        let(config,local,_)=Box::pin(self.ordinary_config(ctx,&c)).await?;
        self.graph_shallow_guard(ctx,&c).await?;self.reset_guard(ctx,&c).await?;
        let locks=lock_markers(ctx)?;if locks.iter().any(|v|*v){return Err(failure(ErrorCode::Busy,"原仓库存在固定操作或锁；未执行"));}
        let target=Box::pin(self.flow10_target(ctx,q,&c)).await?;
        let stash_observed=Box::pin(self.ordinary_stash_list(ctx,&q.tree_id,&c)).await?;
        if stash_observed.truncated{return Err(limited());}
        let stash=stash_observed.choices.iter().find(|v|v.oid==q.stash_oid).ok_or_else(stale)?;
        if stash.parents.len()!=2{return Err(denied());}
        let cap=Box::pin(self.capture_staged(ctx,&q.tree_id,c.clone())).await?;
        if cap.identity!=identity||cap.digest.is_none()||cap.list.files.iter().any(|v|v.kind==StagedChangeKind::StagedUnmerged as i32){return Err(unsupported());}
        let view=cap.scratch.path();
        let parents=Box::pin(self.flow10_parents(view,&q.stash_oid,ctx.oid_len,&c)).await?;
        if parents!=stash.parents||parents[0]==parents[1]||Box::pin(self.flow10_parents(view,&parents[1],ctx.oid_len,&c)).await?!=vec![parents[0].clone()]{return Err(denied());}
        let(base,bn)=Box::pin(self.flow10_tree(view,&parents[0],ctx.oid_len,&c)).await?;
        let(index,inb)=Box::pin(self.flow10_tree(view,&parents[1],ctx.oid_len,&c)).await?;
        let(work,wn)=Box::pin(self.flow10_tree(view,&q.stash_oid,ctx.oid_len,&c)).await?;
        let(target_tree,tn)=Box::pin(self.flow10_tree(view,&target,ctx.oid_len,&c)).await?;
        if bn+inb+wn+tn>MAX_TREE_BYTES||!same_shape(&base,&index)||!same_shape(&base,&work)||!same_shape(&base,&target_tree){return Err(denied());}
        let changed=base.iter().filter(|(k,v)|work.get(*k)!=Some(*v)).map(|(k,_)|k.clone()).collect::<BTreeSet<_>>();
        if changed.is_empty()||changed.len()>MAX_CHANGED{return Err(limited());}
        // Reject an index-only stash change absent from the working tree,
        // this profile does not restore the index boundary (--index).
        if base.iter().any(|(k,v)|index.get(k)!=Some(v)&&!changed.contains(k)){return Err(denied());}
        let mut seen=BTreeSet::new();
        for key in &changed{for tree in [&base,&index,&work,&target_tree]{
            let row=tree.get(key).ok_or_else(denied)?;
            if seen.insert(row.oid.clone()){self.preview_blob_bounded(view,row.mode,&row.oid,MAX_BLOB,&c).await?;}
        }}
        Self::verify_private_index_state(&cap,&c).await?;self.verify_staged_capture(ctx,&cap,&c).await?;config.recheck(&c).await?;local.recheck(&c)?;
        if Box::pin(self.ordinary_stash_list(ctx,&q.tree_id,&c)).await?!=stash_observed||Box::pin(self.flow10_target(ctx,q,&c)).await?!=target{return Err(stale());}
        // Native independent worktree. Cache lease is in the private parent,
        // not the checked-out worktree, so initial status must really be clean.
        // Match the existing private object-view convention: Git's own
        // conventional absolute spelling, checked against the canonical
        // trusted source object directory. In particular do not write a
        // Rust verbatim Windows path into Git's alternates file.
        let objects=Path::new(&ctx.repo.common_dir).join("objects");
        let expected=objects.canonicalize().map_err(|_|stale())?;
        let alternate=line(&self.query(&ctx.cwd,&["rev-parse","--path-format=absolute","--git-path","objects"],&c).await?)?;
        if alternate.is_empty()||alternate.len()>8192||alternate.chars().any(char::is_control)||!Path::new(&alternate).is_absolute()||
            Path::new(&alternate).canonicalize().map_err(|_|stale())?!=expected{return Err(denied());}
        let scratch=Self::private_git_cache(ctx,Some(&expected))?;let private=scratch.path().join("worktree");
        if fs2::available_space(scratch.path()).map_err(|_|failed())?<super::super::merge_preview::DISK_MIN{return Err(limited());}
        std::fs::create_dir(&private).map_err(|_|failed())?;
        let fmt=format!("--object-format={}",ctx.repo.object_format);
        self.query(&private,&["init","-q","--template=","-b","main",&fmt,"."],&c).await?;
        let git=private.join(".git");
        {use std::io::Write;let mut f=std::fs::OpenOptions::new().create_new(true).write(true)
            .open(git.join("objects/info/alternates")).map_err(|_|failed())?;writeln!(f,"{alternate}").map_err(|_|failed())?;}
        self.query(&private,&["-c","core.autocrlf=false","-c","core.ignorecase=false","checkout","-q","--detach",&target],&c).await?;
        if line(&self.query(&private,&["rev-parse","--verify","HEAD"],&c).await?)?!=target||
            !self.query(&private,&["status","--porcelain=v1","-z","--untracked-files=all"],&c).await?.is_empty(){return Err(denied());}
        let target_tree_oid=line(&self.query(view,&["rev-parse","--verify",&format!("{target}^{{tree}}")],&c).await?)?;
        if line(&self.query(&private,&["write-tree"],&c).await?)?!=target_tree_oid{return Err(denied());}
        let args=["-c","core.autocrlf=false","-c","core.ignorecase=false","-c","merge.renames=false","-c","diff.renames=false",
            "stash","apply","--quiet",&q.stash_oid].map(str::to_owned);
        let(code,_)=self.run_child(self.command(Some(&private),&args),None,c.clone(),Duration::from_secs(25),true,None,64*1024).await?;
        let raw=self.query(&private,&["ls-files","--unmerged","-z"],&c).await?;
        let conflicts=conflict_rows(&raw,ctx.oid_len,&base,&target_tree,&work,&changed)?;
        let status=if code==Some(0)&&conflicts.is_empty(){"clean_private"}else if code==Some(1)&&!conflicts.is_empty(){"conflict_private"}else{return Err(denied());};
        let paths=status_paths(&self.query(&private,&["status","--porcelain=v1","-z","--untracked-files=all"],&c).await?)?;
        if !paths.is_subset(&changed)||conflicts.iter().any(|r|!paths.contains(&r.path_key)){return Err(denied());}
        if line(&self.query(&private,&["rev-parse","--verify","HEAD"],&c).await?)?!=target{return Err(denied());}
        let args=["show-ref","--verify","--quiet","refs/stash"].map(str::to_owned);
        if self.run_status(Some(&private),&args,c.clone()).await?.0!=Some(1){return Err(denied());}
        for name in ["MERGE_HEAD","REVERT_HEAD","CHERRY_PICK_HEAD","sequencer","rebase-merge","rebase-apply"]{
            match std::fs::symlink_metadata(git.join(name)){Err(e)if e.kind()==std::io::ErrorKind::NotFound=>(),_=>return Err(denied())}
        }
        super::super::merge_preview::scratch_budget(&git.join("objects"))?;
        // Source never uses its worktree bytes; re-observe source metadata
        // and original staged index only. No native source write or pop.
        Self::verify_private_index_state(&cap,&c).await?;self.verify_staged_capture(ctx,&cap,&c).await?;self.reset_guard(ctx,&c).await?;config.recheck(&c).await?;local.recheck(&c)?;
        super::super::fixed_graph::graph_layout(ctx)?;self.graph_shallow_guard(ctx,&c).await?;
        if self.ordinary_identity(ctx,&q.tree_id)?!=identity||lock_markers(ctx)?!=locks||
            Box::pin(self.ordinary_stash_list(ctx,&q.tree_id,&c)).await?!=stash_observed||Box::pin(self.flow10_target(ctx,q,&c)).await?!=target||
            *c.borrow(){return Err(stale());}
        let stash_paths=changed.into_iter().map(|key|OrdinaryFileKey{display_path:path_display(&key),path_key:key,..Default::default()}).collect();
        Ok(Flow10StashPreview{query:Some(q.clone()),stash_parents:parents,target_oid:target,status:status.into(),stash_paths,conflicts,
            private_head_verified:true,private_stash_ref_absent:true,source_stash_retained:true,source_metadata_rechecked:true,
            source_worktree_not_read:true,merge_abort_applicable:false,execution_allowed:false})
    }
}
mod recovery_action;
