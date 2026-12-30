//! GD206/207: a single final ordinary plain-pick pause. Recreate independently
//! from immutable commits; never copy runnable source sequencer metadata.
use super::*;
use crate::pb::{OrdinaryRebaseActionQuery,OrdinaryRebaseActionReview};
use crate::worktree_capture::{Observation,Body};
const FIELDS:[&str;23]=["HEAD","ORIG_HEAD","REBASE_HEAD","rebase-merge/head-name","rebase-merge/orig-head","rebase-merge/onto","rebase-merge/stopped-sha","rebase-merge/msgnum","rebase-merge/end","rebase-merge/done","rebase-merge/git-rebase-todo","rebase-merge/author-script","rebase-merge/message","rebase-merge/patch","rebase-merge/git-rebase-todo.backup","rebase-merge/interactive","rebase-merge/drop_redundant_commits","rebase-merge/no-reschedule-failed-exec","rebase-merge/quiet","rebase-merge/verbose","rebase-merge/keep_redundant_commits","AUTO_MERGE","MERGE_MSG"];
fn blocked()->Failure{failure(ErrorCode::Unsupported,"仅支持普通合并后端最后一个明确 pick 的独立私有演练；未知现场不复制、不重放")}
fn ascii_only()->Failure{failure(ErrorCode::Unsupported,"此配置下私有变基仅允许完整 ASCII 仓库及路径；不会执行 Unicode 路径规范化")}
fn changed()->Failure{failure(ErrorCode::StaleContext,"变基序列、分支或索引已改变；请重新核对，不执行旧预演")}
fn body(o:&Observation)->Result<&[u8]>{match &o.body{Body::Regular{bytes,..}=>Ok(bytes),_=>Err(blocked())}}
fn absent(path:&Path)->Result<()>{match std::fs::symlink_metadata(path){Err(e)if e.kind()==std::io::ErrorKind::NotFound=>Ok(()),_=>Err(blocked())}}
fn observe(reader:&Reader,gd:&Path,c:&Cancel)->Result<Vec<Observation>>{
    let m=std::fs::symlink_metadata(gd.join("rebase-merge")).map_err(|_|blocked())?;
    if !m.is_dir()||m.file_type().is_symlink(){return Err(blocked());}
    for item in std::fs::read_dir(gd.join("rebase-merge")).map_err(|_|blocked())?{
        let n=item.map_err(|_|blocked())?.file_name();let n=n.to_str().ok_or_else(blocked)?;
        if !FIELDS.iter().any(|key|key.strip_prefix("rebase-merge/")==Some(n)){return Err(blocked());}
    }
    for p in ["rebase-apply","MERGE_HEAD","REVERT_HEAD","CHERRY_PICK_HEAD","sequencer","BISECT_LOG","HEAD.lock","ORIG_HEAD.lock","REBASE_HEAD.lock","config.lock","packed-refs.lock","index.lock"]{absent(&gd.join(p))?;}
    absent(&gd.join("info/attributes"))?;
    FIELDS.iter().map(|p|reader.capture(p.as_bytes(),c)).collect()
}
fn plain_pick(raw:&[u8],oid:&str)->bool{
    let Some(row)=raw.strip_suffix(b"\n")else{return false};
    if row.contains(&b'\n'){return false;}
    row.strip_prefix(b"pick ").and_then(|r|r.split(|b|*b==b' ').next())==Some(oid.as_bytes())
}
fn seal(ctx:&Context,obs:&[Observation],cap:&StagedCapture,config:[u8;32])->Result<String>{
    let mut h=Sha256::new();h.update(b"GD206/207-v1\0");h.update(ctx.repo.tree_id.as_bytes());h.update(config);h.update(cap.digest.ok_or_else(blocked)?);
    for o in obs{match &o.body{Body::Missing=>h.update([0]),Body::Regular{bytes,digest,..}=>{h.update([1]);h.update((bytes.len() as u64).to_be_bytes());h.update(digest);}}}Ok(format!("{:x}",h.finalize()))
}
fn attrs_absent(reader:&Reader,tree:&Tree,c:&Cancel)->Result<()> {
    let mut paths=BTreeSet::from([b".gitattributes".to_vec()]);
    for key in tree.keys(){for (i,b) in key.iter().enumerate(){if *b==b'/'{let mut path=key[..=i].to_vec();path.extend(b".gitattributes");paths.insert(path);}}}
    for path in paths{if reader.observe_entry_metadata(&path,c)?.kind!=EntryKind::Missing{return Err(blocked());}}Ok(())
}
type Index=BTreeMap<Vec<u8>,BTreeMap<u8,(u32,String)>>;
fn index(raw:&[u8],len:usize,shape:&Tree)->Result<Index>{
    let mut out=Index::new();
    for row in raw.strip_suffix(&[0]).ok_or_else(blocked)?.split(|x|*x==0){
        let tab=row.iter().position(|b|*b==b'\t').ok_or_else(blocked)?;let k=&row[tab+1..];key_ok(k)?;
        let entry=shape.get(k).ok_or_else(blocked)?;let fields=std::str::from_utf8(&row[..tab]).map_err(|_|blocked())?.split(' ').collect::<Vec<_>>();
        if fields.len()!=3||fields[0]!=format!("{:o}",entry.mode)||!is_oid(fields[1],len){return Err(blocked());}
        let stage=fields[2].parse::<u8>().map_err(|_|blocked())?;if stage>3{return Err(blocked());}
        if out.entry(k.to_vec()).or_default().insert(stage,(entry.mode,fields[1].into())).is_some(){return Err(blocked());}
    }
    if out.len()!=shape.len()||out.values().any(|v|!(v.len()==1&&v.contains_key(&0)||v.len()==3&&(1..=3).all(|s|v.contains_key(&s)))){return Err(blocked());}Ok(out)
}
impl Git{
    async fn ordinary_rebase_ref(&self,ctx:&Context,name:&str,oid:&str,c:&Cancel)->Result<()>{
        if !ref_name(name){return Err(blocked());}absent(&Path::new(&ctx.repo.git_dir).join(format!("{name}.lock")))?;
        let args=["symbolic-ref","--quiet","--no-recurse",name].map(str::to_owned);
        if self.run_status(Some(&ctx.cwd),&args,c.clone()).await?.0!=Some(1){return Err(blocked());}
        if line(&self.query(&ctx.cwd,&["show-ref","--verify","--hash",name],c).await?)?!=oid{return Err(changed());}Ok(())
    }
    async fn ordinary_rebase_config(&self,cap:&StagedCapture,local:&LocalConfigObservation,c:&Cancel)->Result<bool> {
        // Source local configuration is parsed only from observed bytes in an
        // app-owned private Git directory, never used by the replay process.
        let args=["config","--file","-","--no-includes","--null","--list"].map(str::to_owned);
        let mut command=self.command(Some(cap.scratch.path()),&args);command.env("GIT_DIR",cap.scratch.path());
        let (code,raw)=self.run_child(command,Some(local.bytes()?.to_vec()),c.clone(),Duration::from_secs(10),true,None,64*1024).await?;
        if code!=Some(0){return Err(blocked());}let mut seen=BTreeSet::new();let mut precompose=false;
        for row in raw.strip_suffix(&[0]).ok_or_else(blocked)?.split(|b|*b==0){
            let sep=row.iter().position(|b|*b==b'\n').ok_or_else(blocked)?;let key=row[..sep].to_ascii_lowercase();let v=&row[sep+1..];
            if !seen.insert(key.clone()){return Err(blocked());}
            match key.as_slice(){
                b"core.repositoryformatversion"|b"core.filemode"|b"core.logallrefupdates"|b"core.symlinks"|b"user.name"|b"user.email"|b"extensions.objectformat"=>(),
                b"core.bare"|b"core.autocrlf"|b"core.ignorecase"|b"commit.gpgsign" if v==b"false"=>(),
                // Native macOS Git init may record this exact boolean.
                // Never transfer it into the private replay's config and
                // never assume Unicode path-equivalence. Even explicit
                // false uses the conservative ASCII-only profile because a
                // fresh private macOS Git init may otherwise choose true.
                b"core.precomposeunicode" if matches!(v,b"true"|b"false")=>precompose=true,
                _=>return Err(blocked()),
            }
        }
        if !seen.contains(b"core.autocrlf".as_slice()){return Err(blocked());}Ok(precompose)
    }
    pub async fn ordinary_rebase_action(&self,ctx:&Context,q:&OrdinaryRebaseActionQuery,c:Cancel)->Result<OrdinaryRebaseActionReview>{
        if !q.confirm_private_review||!matches!(q.operation.as_str(),"continue"|"skip"){return Err(failure(ErrorCode::TrustRequired,"请明确选择仅私有继续或跳过复核"));}
        let identity=self.ordinary_identity(ctx,&q.tree_id)?;super::super::super::fixed_graph::graph_layout(ctx)?;
        self.graph_shallow_guard(ctx,&c).await?;
        let (config,local,config_hash)=Box::pin(self.ordinary_config(ctx,&c)).await?;
        let gd=Path::new(&ctx.repo.git_dir);let reader=Reader::fixed_metadata_root(gd)?;let obs=observe(&reader,gd,&c)?;
        let head=line(body(&obs[0])?)?;let orig=line(body(&obs[4])?)?;let onto=line(body(&obs[5])?)?;let stopped=line(body(&obs[6])?)?;let name=line(body(&obs[3])?)?;
        if ![&head,&orig,&onto,&stopped].iter().all(|v|is_oid(v,ctx.oid_len))||head!=onto||head!=ctx.repo.head_oid||!ctx.head_ref_raw.is_empty()||orig!=stopped||
            line(body(&obs[1])?)?!=orig||line(body(&obs[2])?)?!=stopped||line(body(&obs[7])?)?!="1"||line(body(&obs[8])?)?!="1"||!plain_pick(body(&obs[9])?,&stopped)||!body(&obs[10])?.is_empty(){return Err(blocked());}
        if q.expected_current_oid!=stopped||q.expected_onto_oid!=onto||q.expected_original_oid!=orig{return Err(changed());}
        Box::pin(self.ordinary_rebase_ref(ctx,&name,&orig,&c)).await?;
        let cap=Box::pin(self.capture_staged(ctx,&q.tree_id,c.clone())).await?;let view=cap.scratch.path();
        if cap.identity!=identity||cap.digest.is_none(){return Err(changed());}
        let precompose=Box::pin(self.ordinary_rebase_config(&cap,&local,&c)).await?;
        if precompose&&(!ctx.repo.root.is_ascii()||!ctx.repo.git_dir.is_ascii()||!ctx.repo.common_dir.is_ascii()
            ||!view.to_str().is_some_and(str::is_ascii)){return Err(ascii_only());}
        let parents=Box::pin(self.flow10_parents(view,&orig,ctx.oid_len,&c)).await?;if parents.len()!=1{return Err(blocked());}let base=&parents[0];
        if self.fixed_bases(ctx,view,base,&onto,&c).await?!=vec![base.clone()]{return Err(blocked());}
        let (bt,bn)=Box::pin(self.flow10_tree(view,base,ctx.oid_len,&c)).await?;let (ot,on)=Box::pin(self.flow10_tree(view,&orig,ctx.oid_len,&c)).await?;let (tt,tn)=Box::pin(self.flow10_tree(view,&onto,ctx.oid_len,&c)).await?;
        if bt.len()>32||bn+on+tn>MAX_TREE_BYTES||!same_shape(&bt,&ot)||!same_shape(&bt,&tt){return Err(blocked());}
        if precompose&&[&bt,&ot,&tt].into_iter().any(|t|t.keys().any(|k|!k.is_ascii())){return Err(ascii_only());}
        let workreader=Reader::open(Path::new(&ctx.repo.root),gd,Path::new(&ctx.repo.common_dir))?;workreader.require_bound_identity(identity)?;attrs_absent(&workreader,&tt,&c)?;
        let patch=bt.iter().filter(|(k,v)|ot.get(*k)!=Some(*v)).map(|(k,_)|k.clone()).collect::<BTreeSet<_>>();
        if patch.is_empty()||patch.len()>MAX_CHANGED{return Err(blocked());}
        let mut checked=BTreeSet::new();for k in &patch{for t in [&bt,&ot,&tt]{let e=t.get(k).ok_or_else(blocked)?;if checked.insert(e.oid.clone()){self.preview_blob_bounded(view,e.mode,&e.oid,MAX_BLOB,&c).await?;}}}
        let source=index(&self.query(view,&["ls-files","--stage","-z"],&c).await?,ctx.oid_len,&tt)?;
        if precompose&&source.keys().any(|k|!k.is_ascii()){return Err(ascii_only());}
        let flags=self.query(view,&["ls-files","-v","-z"],&c).await?;
        if flags.strip_suffix(&[0]).ok_or_else(blocked)?.split(|b|*b==0).any(|r|r.len()<3||!matches!(&r[..2],b"H "|b"M ")){return Err(blocked());}
        let count=source.values().filter(|r|!r.contains_key(&0)).count();
        if (q.operation=="continue"&&count!=0)||(q.operation=="skip"&&count==0){return Err(blocked());}
        let mut total=0usize;for (k,rows) in &source{if let Some((mode,id))=rows.get(&0){
            let (present,member)=Box::pin(self.ordinary_exact_index(ctx,&cap,k,&c)).await?;
            if !present||!member.is_some_and(|m|m.mode==*mode&&m.oid==id.as_bytes()){return Err(blocked());}
            let selection::Blob::Regular{bytes,..}=self.preview_blob_bounded(view,*mode,id,MAX_BLOB,&c).await? else{return Err(blocked());};total=total.checked_add(bytes.len()).ok_or_else(limited)?;if total>MAX_TREE_BYTES as usize{return Err(limited());}
        }}
        let snapshot=format!("{:x}",Sha256::digest(format!("{}:{}",q.operation,seal(ctx,&obs,&cap,config_hash)?)));if !q.expected_snapshot.is_empty()&&q.expected_snapshot!=snapshot{return Err(changed());}
        let mut result=OrdinaryRebaseActionReview{query:Some(q.clone()),snapshot,affected_paths:patch.iter().map(|k|path_display(k)).collect(),source_unmerged:count as u32,source_staged_paths:source.iter().filter(|(k,r)|r.get(&0).is_some_and(|(_,oid)|tt.get(*k).is_some_and(|e|&e.oid!=oid))).count() as u32,remaining_after_current:0,source_metadata_rechecked:false,source_worktree_not_read:true,execution_allowed:false,..Default::default()};
        if !q.expected_snapshot.is_empty(){
            let objects=Path::new(&ctx.repo.common_dir).join("objects").canonicalize().map_err(|_|changed())?;
            let alternate=line(&self.query(&ctx.cwd,&["rev-parse","--path-format=absolute","--git-path","objects"],&c).await?)?;
            if alternate.chars().any(char::is_control)||!Path::new(&alternate).is_absolute()||Path::new(&alternate).canonicalize().map_err(|_|changed())?!=objects{return Err(blocked());}
            let scratch=Self::private_git_cache(ctx,Some(&objects))?;
            if precompose&&(!alternate.is_ascii()||!scratch.path().to_str().is_some_and(str::is_ascii)){return Err(ascii_only());}
            if fs2::available_space(scratch.path()).map_err(|_|failed())?<super::super::super::merge_preview::DISK_MIN{return Err(limited());}let p=scratch.path().join("repo");std::fs::create_dir(&p).map_err(|_|failed())?;
            self.query(&p,&["init","-q","--template=","-b","review",&format!("--object-format={}",ctx.repo.object_format),"."],&c).await?;
            let pg=p.join(".git");{use std::io::Write;let mut f=std::fs::OpenOptions::new().create_new(true).write(true).open(pg.join("objects/info/alternates")).map_err(|_|failed())?;writeln!(f,"{alternate}").map_err(|_|failed())?;}
            for (k,v) in [("user.name","GitDock Private"),("user.email","private@example.invalid"),("core.autocrlf","false"),("core.ignorecase","false"),("commit.gpgsign","false"),("rerere.enabled","false"),("merge.renames","false")]{self.query(&p,&["config","--local",k,v],&c).await?;}
            if precompose{self.query(&p,&["config","--local","core.precomposeunicode","false"],&c).await?;}
            self.query(&p,&["checkout","-q","-B","review",&orig],&c).await?;
            let (code,_)=self.lab_run(&p,&["rebase","--merge","--onto",&onto,base,"review"],&c).await?;
            if code!=Some(1)||line(&self.query(&p,&["rev-parse","HEAD"],&c).await?)?!=onto||line(&self.query(&p,&["rev-parse","REBASE_HEAD"],&c).await?)?!=orig{return Err(blocked());}
            let paused=index(&self.query(&p,&["ls-files","--stage","-z"],&c).await?,ctx.oid_len,&tt)?;
            let conflicts=paused.iter().filter(|(_,v)|!v.contains_key(&0)).collect::<Vec<_>>();if conflicts.is_empty()||conflicts.iter().any(|(k,_)|!patch.contains(*k)){return Err(blocked());}
            for (k,rows) in &paused{
                let actual=source.get(k).ok_or_else(blocked)?;
                if rows.contains_key(&0)||q.operation=="skip"{if actual!=rows{return Err(blocked());}}
                else if !actual.contains_key(&0){return Err(blocked());}
            }
            if q.operation=="continue"{
                // Recreate only proven staged resolution, never source live bytes.
                for (k,_) in conflicts{let (mode,id)=source[k].get(&0).ok_or_else(blocked)?;
                    let mut input=format!("0 {}\t","0".repeat(ctx.oid_len)).into_bytes();input.extend(k);input.push(0);input.extend(format!("{:o} {}\t",mode,id).as_bytes());input.extend(k);input.push(0);
                    self.run_index_command(&p,&["update-index".into(),"-z".into(),"--index-info".into()],Some(input),c.clone(),Some(&p),Duration::from_secs(15)).await?;
                }
                self.query(&p,&["checkout-index","-a","-f"],&c).await?;
                if index(&self.query(&p,&["ls-files","--stage","-z"],&c).await?,ctx.oid_len,&tt)?!=source{return Err(blocked());}
            }
            let expected_tree=if q.operation=="skip"{line(&self.query(&p,&["rev-parse",&format!("{onto}^{{tree}}")],&c).await?)?}else{line(&self.query(&p,&["write-tree"],&c).await?)?};
            let action=if q.operation=="skip"{"--skip"}else{"--continue"};self.lab_git(&p,&["rebase",action],&c).await?;
            let final_oid=line(&self.query(&p,&["rev-parse","HEAD"],&c).await?)?;
            if !is_oid(&final_oid,ctx.oid_len)||line(&self.query(&p,&["symbolic-ref","HEAD"],&c).await?)?!="refs/heads/review"||
                line(&self.query(&p,&["rev-parse","refs/heads/review"],&c).await?)?!=final_oid||self.query(&p,&["for-each-ref","--format=%(refname)"],&c).await?!=b"refs/heads/review\n"||line(&self.query(&p,&["write-tree"],&c).await?)?!=expected_tree||
                line(&self.query(&p,&["rev-parse","HEAD^{tree}"],&c).await?)?!=expected_tree||!self.query(&p,&["status","--porcelain=v1","-z","--untracked-files=all"],&c).await?.is_empty(){return Err(blocked());}
            if q.operation=="skip"{if final_oid!=onto{return Err(blocked());}}else if Box::pin(self.flow10_parents(&p,&final_oid,ctx.oid_len,&c)).await?!=vec![onto.clone()]{return Err(blocked());}
            for n in ["rebase-merge","rebase-apply","index.lock","sequencer"]{absent(&pg.join(n))?;}
            // Git 2.47 and 2.56 leave REBASE_HEAD after successful rebase.
            // Only the exact stopped OID is tolerated as an inert residue;
            // no command removes it, and no active sequence is inferred.
            let residue=Reader::fixed_metadata_root(&pg)?.capture(b"REBASE_HEAD",&c)?;
            match &residue.body{Body::Missing=>(),Body::Regular{bytes,..}if line(bytes)?==orig=>result.private_rebase_head_residue=true,_=>return Err(blocked())}
            super::super::super::merge_preview::scratch_budget(&pg.join("objects"))?;
            result.private_head_oid=final_oid;result.private_tree_oid=expected_tree;result.private_completed=true;
        }
        Self::verify_private_index_state(&cap,&c).await?;self.verify_staged_capture(ctx,&cap,&c).await?;config.recheck(&c).await?;local.recheck(&c)?;
        Box::pin(self.ordinary_rebase_ref(ctx,&name,&orig,&c)).await?;super::super::super::fixed_graph::graph_layout(ctx)?;self.graph_shallow_guard(ctx,&c).await?;attrs_absent(&workreader,&tt,&c)?;
        if observe(&reader,gd,&c)?!=obs||self.ordinary_identity(ctx,&q.tree_id)?!=identity||*c.borrow(){return Err(changed());}
        result.source_metadata_rechecked=true;Ok(result)
    }
}
