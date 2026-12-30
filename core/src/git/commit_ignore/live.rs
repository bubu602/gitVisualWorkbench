//! Current ordinary selected path, local ignore sources only. Raw index and
//! rule bytes are copied independently; no source object store, commands,
//! worktree content, config, or outside user/global ignore file is copied.
use super::super::*;
use super::super::{config_overview,content_search::snippet,ref_diagnostics};
use crate::{pb::{LiveIgnoreQuery,LiveIgnoreResult},worktree_capture::{Reader,Body,Observation,EntryKind,EntryMetadata,LocalConfigObservation}};
use std::{collections::{BTreeMap,BTreeSet},io::Write};
const RULE_CAP:usize=64*1024;
fn stale()->Failure{failure(ErrorCode::StaleContext,"当前工作树、索引或忽略规则已变化，请重新选择")}
fn safe(path:&str)->bool{
    if path.is_empty()||path.len()>512||path.split('/').count()>16{return false;}
    path.split('/').all(|p|{
        !p.is_empty()&&p!="."&&p!=".."&&!p.eq_ignore_ascii_case(".git")&&!p.ends_with(['.',' '])&&
        p.bytes().all(|b|b.is_ascii_alphanumeric()||b"._- ".contains(&b))&&
        !matches!(p.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase().as_str(),"CON"|"PRN"|"AUX"|"NUL"|"COM1"|"COM2"|"COM3"|"COM4"|"COM5"|"COM6"|"COM7"|"COM8"|"COM9"|"LPT1"|"LPT2"|"LPT3"|"LPT4"|"LPT5"|"LPT6"|"LPT7"|"LPT8"|"LPT9")
    })
}
pub(in crate::git) fn content(o:&Observation)->Option<&[u8]>{match &o.body{Body::Regular{bytes,..}=>Some(bytes),Body::Missing=>None}}
fn checked_rule(o:&Observation,total:&mut usize)->Result<()>{if let Some(raw)=content(o){if raw.len()>RULE_CAP||raw.contains(&0){return Err(unsupported());}*total=total.checked_add(raw.len()).ok_or_else(limited)?;if *total>256*1024{return Err(limited());}}Ok(())}
pub(in crate::git) fn write_new(path:&Path,bytes:&[u8])->Result<()>{
    let parent=path.parent().ok_or_else(failed)?;std::fs::create_dir_all(parent).map_err(|_|failed())?;
    let mut o=std::fs::OpenOptions::new();o.create_new(true).write(true);super::super::recovery_lab::nofollow(&mut o);
    o.open(path).and_then(|mut f|f.write_all(bytes)).map_err(|_|failed())
}
fn metadata(ctx:&Context,c:&Cancel)->Result<ref_diagnostics::Snapshot>{
    let root=crate::worktree_capture::open_root(Path::new(&ctx.repo.git_dir))?;
    let refs=ref_diagnostics::capture(&root,c)?;
    let all=ref_diagnostics::refs(&refs,ctx.oid_len)?;
    let head=refs.get("HEAD").ok_or_else(stale)?;
    if ctx.head_ref_raw.is_empty(){
        if ctx.repo.head_oid.is_empty()||head!=format!("{}\n",ctx.repo.head_oid).as_bytes(){return Err(stale());}
    }else{
        if !ctx.head_ref_raw.starts_with("refs/heads/")||head!=format!("ref: {}\n",ctx.head_ref_raw).as_bytes(){return Err(stale());}
        match all.get(&ctx.head_ref_raw){Some(r) if r.state=="direct"&&r.oid==ctx.repo.head_oid&&!r.oid.is_empty()=>(),None if ctx.repo.head_oid.is_empty()=>(),_=>return Err(stale())}
    }
    Ok(refs)
}
fn index_checksum(raw:&[u8],width:usize)->Result<()>{
    if raw.len()<12+width||&raw[..4]!=b"DIRC"||!matches!(u32::from_be_bytes(raw[4..8].try_into().unwrap()),2|3|4)||
       u32::from_be_bytes(raw[8..12].try_into().unwrap())>20000{return Err(unsupported());}
    let (body,hash)=raw.split_at(raw.len()-width);
    if !(match width{20=>crate::staged_index::index_sha1(body).as_slice()==hash,32=>Sha256::digest(body).as_slice()==hash,_=>false}){return Err(unsupported());}Ok(())
}
pub(in crate::git) fn tracked(raw:&[u8],selected:&str,len:usize)->Result<bool>{
    if raw.is_empty(){return Ok(false);}
    let mut members=BTreeSet::new();let mut found=false;let wanted=selected.as_bytes();let lower=selected.to_ascii_lowercase();
    for row in raw.strip_suffix(b"\0").ok_or_else(failed)?.split(|b|*b==0){
        let split=row.iter().position(|b|*b==b'\t').ok_or_else(failed)?;let (header,path)=(&row[..split],&row[split+1..]);
        let fields=header.split(|b|*b==b' ').collect::<Vec<_>>();
        if fields.len()!=3||!matches!(fields[0],b"100644"|b"100755"|b"120000"|b"160000")||fields[2]!=b"0"||
           super::super::commit_note::strict_oid(fields[1],len).is_err()||path.is_empty()||!members.insert(path)||members.len()>20000{return Err(unsupported());}
        // Refuse alias or directory/ancestor ambiguity for the selected path.
        let alias=path.to_ascii_lowercase();let lower=lower.as_bytes();
        if path==wanted{if !matches!(fields[0],b"100644"|b"100755"){return Err(unsupported());}found=true;}
        else if alias==lower||alias.starts_with(&[lower,b"/"].concat())||lower.starts_with(&[alias.as_slice(),b"/"].concat()){return Err(unsupported());}
    }
    Ok(found)
}
pub(in crate::git) struct Bound{
    reader:Reader,meta:Reader,pub(in crate::git) rules:BTreeMap<String,Observation>,pub(in crate::git) local:Observation,pub(in crate::git) index:Observation,pub(in crate::git) target:EntryMetadata,refs:ref_diagnostics::Snapshot,local_key:&'static [u8],
    config:LocalConfigObservation,identity:[(u64,u64);3]
}
#[derive(Clone,Copy)]
pub(in crate::git) enum RuleKind{Ignore,Attributes}
pub(in crate::git) fn rule_names(path:&str,kind:RuleKind)->Vec<String>{
    let name=match kind{RuleKind::Ignore=>".gitignore",RuleKind::Attributes=>".gitattributes"};
    let mut names=vec![name.to_owned()];let mut prefix=String::new();let parts=path.split('/').collect::<Vec<_>>();
    for part in &parts[..parts.len()-1]{if !prefix.is_empty(){prefix.push('/');}prefix.push_str(part);names.push(format!("{prefix}/{name}"));}names
}
impl Bound{
    fn capture(ctx:&Context,q:&LiveIgnoreQuery,c:&Cancel)->Result<Self>{Self::capture_scope(ctx,&q.tree_id,&q.path,q.explicitly_local_rules_only,RuleKind::Ignore,true,c)}
    pub(in crate::git) fn capture_scope(ctx:&Context,tree:&str,path:&str,explicit:bool,kind:RuleKind,live_rules:bool,c:&Cancel)->Result<Self>{
        config_overview::direct_context(ctx,tree)?;
        if ctx.repo.bare||!ctx.repo.sequence.is_empty()||!explicit||!safe(path){return Err(unsupported());}
        let identity=ctx.opened_identity.ok_or_else(stale)?;
        if preview_context_identity(ctx)?!=identity{return Err(stale());}
        Git::staged_lock_free(ctx)?;
        let root=Path::new(&ctx.repo.root);let gd=Path::new(&ctx.repo.git_dir);
        let reader=Reader::open(root,gd,gd)?;reader.require_bound_identity(identity)?;
        let meta=Reader::fixed_metadata_root(gd)?;
        let config=LocalConfigObservation::capture(gd,gd,c)?;
        let refs=metadata(ctx,c)?;
        let index=meta.capture(b"index",c)?;
        if let Some(raw)=content(&index){index_checksum(raw,ctx.oid_len/2)?;}
        else if !ctx.repo.head_oid.is_empty(){return Err(unsupported());}
        let target=reader.observe_entry_metadata(path.as_bytes(),c)?;
        if !matches!(target.kind,EntryKind::Missing|EntryKind::Regular){return Err(unsupported());}
        let local_key=match kind{RuleKind::Ignore=>b"info/exclude".as_slice(),RuleKind::Attributes=>b"info/attributes".as_slice()};
        let mut rules=BTreeMap::new();let mut total=0;
        if live_rules{for name in rule_names(path,kind){let v=reader.capture(name.as_bytes(),c)?;checked_rule(&v,&mut total)?;rules.insert(name,v);}}
        let local=meta.capture(local_key,c)?;checked_rule(&local,&mut total)?;
        let bound=Self{reader,meta,rules,local,index,target,refs,config,identity,local_key};bound.recheck_scope(ctx,tree,path,c)?;Ok(bound)
    }
    fn recheck(&self,ctx:&Context,q:&LiveIgnoreQuery,c:&Cancel)->Result<()>{self.recheck_scope(ctx,&q.tree_id,&q.path,c)}
    pub(in crate::git) fn recheck_scope(&self,ctx:&Context,tree:&str,path:&str,c:&Cancel)->Result<()>{
        config_overview::direct_context(ctx,tree)?;Git::staged_lock_free(ctx)?;
        self.reader.require_bound_identity(self.identity)?;
        if preview_context_identity(ctx)?!=self.identity||metadata(ctx,c)?!=self.refs||self.reader.observe_entry_metadata(path.as_bytes(),c)?!=self.target{return Err(stale());}
        self.meta.recheck(b"index",&self.index,c)?;self.meta.recheck(self.local_key,&self.local,c)?;
        for(name,o)in &self.rules{self.reader.recheck(name.as_bytes(),o,c)?;}
        self.config.recheck(c)?;Git::staged_lock_free(ctx)?;Ok(())
    }
}
impl Git{
    pub(in crate::git) async fn live_ignore_config(&self,ctx:&Context,b:&Bound,c:&Cancel)->Result<()>{
        let scratch=Self::private_git_cache(ctx,None)?;
        let mut cmd=self.command(Some(scratch.path()),&["config","--file","-","--no-includes","--null","--list"].map(str::to_owned));cmd.env("GIT_DIR",crate::history_index::git_path(scratch.path())?);
        let bytes=b.config.bytes()?;if bytes.contains(&0){return Err(unsupported());}
        let (code,records)=self.run_child(cmd,Some(bytes.to_vec()),c.clone(),Duration::from_secs(15),true,None,64*1024).await?;
        if code!=Some(0){return Err(unsupported());}
        let mut sensitive=BTreeSet::new();
        for rec in records.strip_suffix(b"\0").ok_or_else(unsupported)?.split(|b|*b==0){
            let key=rec.split(|b|*b==b'\n').next().ok_or_else(unsupported)?.to_ascii_lowercase();
            let value=rec.splitn(2,|b|*b==b'\n').nth(1);
            if key.starts_with(b"include.")||key.starts_with(b"includeif.")||matches!(key.as_slice(),b"core.worktree"|b"extensions.worktreeconfig"|b"core.sparsecheckout"|b"core.sparsecheckoutcone"|b"index.sparse"){return Err(unsupported());}
            if key==b"core.ignorecase"&&(!sensitive.insert(key.clone())||value!=Some(b"false".as_slice())){return Err(unsupported());}
            if key==b"extensions.refstorage"&&value!=Some(b"files".as_slice()){return Err(unsupported());}
            if key==b"extensions.objectformat"&&value!=Some(ctx.repo.object_format.as_bytes()){return Err(unsupported());}
            if key.starts_with(b"extensions.")&&!matches!(key.as_slice(),b"extensions.refstorage"|b"extensions.objectformat"){return Err(unsupported());}
        }
        b.config.recheck(c)?;Ok(())
    }
    async fn live_ignore_native(&self,root:&Path,path:&str,no_index:bool,verbose:bool,c:&Cancel)->Result<(Option<i32>,Vec<u8>)>{
        let mut args=vec!["-c","core.hooksPath=/dev/null","-c","core.ignorecase=false","-c",if cfg!(windows){"core.excludesFile=NUL"}else{"core.excludesFile=/dev/null"},"check-ignore"];
        if no_index{args.push("--no-index");}
        if verbose{args.extend(["-v","--non-matching"]);}else{args.push("-q");}args.extend(["-z","--stdin"]);
        let mut input=path.as_bytes().to_vec();input.push(0);
        let(code,raw)=self.run_child(self.command(Some(root),&args.into_iter().map(str::to_owned).collect::<Vec<_>>()),Some(input),c.clone(),Duration::from_secs(15),true,Some(root),64*1024).await?;
        if !matches!(code,Some(0)|Some(1)){return Err(unsupported());}Ok((code,raw))
    }
    pub async fn live_ignore(&self,ctx:&Context,q:&LiveIgnoreQuery,c:Cancel)->Result<LiveIgnoreResult>{
        let b=Bound::capture(ctx,q,&c)?;Box::pin(self.live_ignore_config(ctx,&b,&c)).await?;
        let cache=Self::private_git_cache(ctx,None)?;let root=cache.path();
        self.query(root,&["init","-q","--template=","-b","main",&format!("--object-format={}",ctx.repo.object_format),"."],&c).await?;
        for(name,o) in &b.rules{if let Some(bytes)=content(o){write_new(&root.join(name),bytes)?;}}
        if let Some(bytes)=content(&b.local){write_new(&root.join(".git/info/exclude"),bytes)?;}
        let index_present=content(&b.index).is_some();
        if let Some(bytes)=content(&b.index){write_new(&root.join(".git/index"),bytes)?;}
        let full=root.join(&q.path);std::fs::create_dir_all(full.parent().ok_or_else(failed)?).map_err(|_|failed())?;
        if b.target.kind==EntryKind::Regular&&!full.exists(){write_new(&full,b"")?;}
        let rows=self.query(root,&["ls-files","--stage","--sparse","-z"],&c).await?;
        let member=tracked(&rows,&q.path,ctx.oid_len)?;
        let(_,raw)=self.live_ignore_native(root,&q.path,true,true,&c).await?;
        let fields=raw.strip_suffix(b"\0").ok_or_else(failed)?.split(|b|*b==0).collect::<Vec<_>>();
        if fields.len()!=4||fields[3]!=q.path.as_bytes(){return Err(failed());}
        let (rule_code,_) =self.live_ignore_native(root,&q.path,true,false,&c).await?;
        let (actual_code,_) =self.live_ignore_native(root,&q.path,false,false,&c).await?;
        let ignored_by_rule=rule_code==Some(0);let actual=actual_code==Some(0);
        if actual!=(ignored_by_rule&&!member){return Err(unsupported());}
        let mut result=LiveIgnoreResult{selection:Some(q.clone()),head_oid:ctx.repo.head_oid.clone(),unborn:ctx.repo.head_oid.is_empty(),
            index_present,raw_index_sha256:content(&b.index).map(|raw|format!("{:x}",Sha256::digest(raw))).unwrap_or_default(),tracked:member,
            ignored_by_rule,ignored:if q.ignore_index{ignored_by_rule}else{actual},external_rules_excluded:true,target_present:b.target.kind==EntryKind::Regular,..Default::default()};
        if !fields[0].is_empty(){
            let source=std::str::from_utf8(fields[0]).map_err(|_|failed())?;
            let rule=if source==".git/info/exclude"{content(&b.local)}else{b.rules.get(source).and_then(content)}.ok_or_else(failed)?;
            let line_no=std::str::from_utf8(fields[1]).map_err(|_|failed())?.parse::<u32>().map_err(|_|failed())?;
            if line_no==0||line_no as usize>rule.split(|x|*x==b'\n').count()||fields[2].is_empty(){return Err(failed());}
            let (pattern,masked)=snippet(fields[2]);result.matched_rule=true;result.rule_file=source.into();result.rule_line=line_no;result.pattern=pattern;result.masked=masked;result.rule_file_sha256=format!("{:x}",Sha256::digest(rule));
        }else if !fields[1].is_empty()||!fields[2].is_empty()||ignored_by_rule{return Err(failed());}
        // The copied native index must not be rewritten or materialize a
        // split/sparse backing index. Source bytes/identity are rechecked.
        let private=Reader::fixed_metadata_root(&root.join(".git"))?;
        let private_index=private.capture(b"index",&c)?;
        if content(&private_index)!=content(&b.index){return Err(failed());}
        b.recheck(ctx,q,&c)?;result.source_unchanged=true;Ok(result)
    }
}
