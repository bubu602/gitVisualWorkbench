//! GD053–059 local private simulations/observations. No source worktree byte
//! access, network, user output directory, unapproved repository mutation.
use super::*;
mod recursive_gitlink;
use super::{commit_note::{paths,strict_oid,sensitive_note,optional},ref_diagnostics::{refs,Snapshot,Ref},
    config_overview::records,private_index_ops::safe_path};
use crate::pb::{CollaborationLocalQuery,CollaborationLocalResult,CollaborationLocalRow,MissingObjectObservation,MissingObjectObservationState,LocalConfigQuery,SparseIndexMembership,SparseIndexChange,SparseIndexReview,
    RevisionResolveQuery,SnapshotExportQuery,SnapshotExportResult,WorktreeAddReviewQuery,WorktreeAddReviewResult};
use std::{collections::{BTreeMap,BTreeSet},io::Write};
use cap_fs_ext::{DirExt,MetadataExt as CapMetadataExt};
use cap_std::{ambient_authority,fs::Dir};
const MEMBERS:usize=4096;
const ARTIFACT_CAP:usize=PREVIEW_BLOB_LIMIT;

const MISSING_OBSERVATION_LIMIT:usize=200;
fn validate_missing_observations(q:&CollaborationLocalQuery,len:usize)->Result<()> {
    if q.previous_missing_oids.is_empty(){return Ok(());}
    if q.screen!=56||q.previous_missing_oids.len()>MISSING_OBSERVATION_LIMIT||q.batch_size!=500||
        !q.path_key.is_empty()||!q.rules.is_empty()||q.cone||!q.from_revision.is_empty()||q.sparse_only||q.boundary||q.initialize||q.recursive||q.observe_recursive_local||
        !is_oid(&q.revision,len)||q.revision.bytes().all(|b|b==b'0'){return Err(invalid());}
    if q.previous_missing_oids.iter().any(|id|!is_oid(id,len)||id.bytes().all(|b|b==b'0'))||
        q.previous_missing_oids.windows(2).any(|w|w[0]>=w[1]){return Err(invalid());}
    Ok(())
}
// Direct records are a local marker only. A conflicting or unrecognized
// direct promisor value must not justify an optional prior observation.
fn strict_prior_promisor(records:&[(&[u8],&[u8])])->Result<bool>{
    let mut direct=BTreeMap::new();
    for (key,value) in records{
        if !key.starts_with(b"remote.")||!key.ends_with(b".promisor"){continue;}
        let enabled=match value.to_ascii_lowercase().as_slice(){
            b"true"|b"yes"|b"on"|b"1"=>true,
            b"false"|b"no"|b"off"|b"0"=>false,
            _=>return Err(unsupported()),
        };
        if direct.insert(*key,enabled).is_some_and(|old|old!=enabled){return Err(unsupported());}
    }
    Ok(direct.values().any(|value|*value))
}
// Optional repeat observation also requires the original opened physical
// repository and exact direct attached/detached HEAD. Never ask source Git
// to interpret symbolic refs or included configuration.
fn missing_observation_head(ctx:&Context,snapshot:&Snapshot,all:&BTreeMap<String,Ref>)->Result<()>{
    let changed=||failure(ErrorCode::StaleContext,"仓库或 HEAD 已变化；请重新打开后扫描");
    if ctx.opened_identity!=Some(repository_identity(&ctx.repo)?)||!is_oid(&ctx.repo.head_oid,ctx.oid_len)||ctx.repo.head_oid.bytes().all(|b|b==b'0'){return Err(changed());}
    let head=snapshot.get("HEAD").ok_or_else(changed)?.strip_suffix(b"\n").ok_or_else(changed)?;
    if ctx.head_ref_raw.is_empty(){
        if head!=ctx.repo.head_oid.as_bytes(){return Err(changed());}
    }else{
        if !ctx.head_ref_raw.starts_with("refs/heads/")||head!=format!("ref: {}",ctx.head_ref_raw).as_bytes()||
            all.get(&ctx.head_ref_raw).is_none_or(|r|r.state!="direct"||r.oid!=ctx.repo.head_oid){return Err(changed());}
    }Ok(())
}
// Exact native graph intersection only; absent prior IDs are NOT_OBSERVED,
// even when they happen to exist in the local object store. Keep the old
// default scan parser exactly on requests that supply no prior IDs.
fn missing_observation_scan(raw:&[u8],prior:&[String],len:usize)->Result<(BTreeSet<String>,BTreeSet<String>)>{
    let body=raw.strip_suffix(b"\n").ok_or_else(failed)?;
    if body.is_empty(){return Err(failed());}
    let mut missing=BTreeSet::new();let mut encountered=BTreeSet::new();
    for line in body.split(|b|*b==b'\n'){
        if let Some(raw_id)=line.strip_prefix(b"?"){
            let id=strict_oid(raw_id,len)?;
            if encountered.contains(&id)||!missing.insert(id){return Err(failed());}
        }else{
            let id=strict_oid(line,len)?;
            if prior.binary_search(&id).is_ok(){
                if missing.contains(&id){return Err(failed());}
                encountered.insert(id);
            }
        }
    }Ok((missing,encountered))
}
fn verify_missing_headers(expected:&BTreeSet<String>,code:Option<i32>,raw:&[u8],stderr:&[u8])->Result<()>{
    let changed=||failure(ErrorCode::StaleContext,"本地对象头部观察不完整或已变化；请重新扫描");
    if code!=Some(0)||!stderr.is_empty()||expected.is_empty(){return Err(changed());}
    let body=raw.strip_suffix(b"\n").ok_or_else(changed)?;
    let mut records=body.split(|b|*b==b'\n');
    for id in expected{
        let row=records.next().ok_or_else(changed)?;
        let pos=row.iter().position(|b|*b==b' ').ok_or_else(changed)?;let(head,suffix)=row.split_at(pos);let kind=&suffix[1..];
        if head!=id.as_bytes()||!matches!(kind,b"commit"|b"tree"|b"blob"|b"tag"){return Err(changed());}
    }
    if records.next().is_some(){return Err(changed());}Ok(())
}
#[cfg(test)]
#[test]
fn missing_observation_headers_and_graph_are_literal_bounded_and_scope_limited(){
    assert!(strict_prior_promisor(&[(b"remote.origin.promisor",b"true"),(b"remote.other.promisor",b"false")]).unwrap());
    assert!(!strict_prior_promisor(&[(b"remote.origin.promisor",b"false")]).unwrap());
    assert!(strict_prior_promisor(&[(b"remote.origin.promisor",b"true"),(b"remote.origin.promisor",b"false")]).is_err());
    assert!(strict_prior_promisor(&[(b"remote.origin.promisor",b"true"),(b"remote.other.promisor",b"unknown")]).is_err());
    for len in [40,64]{
        let a="1".repeat(len);let b="2".repeat(len);let c="3".repeat(len);
        let prior=vec![a.clone(),b.clone(),c.clone()];
        let raw=format!("{a}\n?{b}\n");
        let(missing,present)=missing_observation_scan(raw.as_bytes(),&prior,len).unwrap();
        assert_eq!(missing,BTreeSet::from([b.clone()]));assert_eq!(present,BTreeSet::from([a.clone()]));
        assert!(verify_missing_headers(&present,Some(0),format!("{a} blob\n").as_bytes(),b"").is_ok());
        let two=BTreeSet::from([a.clone(),b.clone()]);
        assert!(verify_missing_headers(&two,Some(0),format!("{a} blob\n{b} tree\n").as_bytes(),b"").is_ok());
        for bad in [format!("{b} tree\n{a} blob\n"),format!("{a} blob\n{a} blob\n"),format!("{a} blob\n"),format!("{a} blob\n{b} missing\n")]{assert!(verify_missing_headers(&two,Some(0),bad.as_bytes(),b"").is_err());}
        for malformed in [format!("{a} missing\n"),format!("{a} blob extra\n"),format!("{b} blob\n"),format!("{a} blob"),format!("{a} blob\n{a} blob\n"),format!("{a} blob\r\n"),format!("{a} blob\n\n")]{
            assert!(verify_missing_headers(&present,Some(0),malformed.as_bytes(),b"").is_err());
        }
        assert!(verify_missing_headers(&present,Some(1),format!("{a} blob\n").as_bytes(),b"").is_err());
        assert!(verify_missing_headers(&present,Some(0),format!("{a} blob\n").as_bytes(),b"warning").is_err());
        for bad in [format!("{a}\n?{a}\n"),format!("?{a}\n{a}\n"),format!("?{b}\n?{b}\n"),format!("{a}\n\n"),format!("{a}"),format!("{a}\n?{}\n","0".repeat(len)),format!("-{a}\n")]{
            assert!(missing_observation_scan(bad.as_bytes(),&prior,len).is_err());
        }
        let q=CollaborationLocalQuery{screen:56,batch_size:500,revision:a.clone(),previous_missing_oids:prior,..Default::default()};
        assert!(validate_missing_observations(&q,len).is_ok());
        for ids in [vec![b.clone(),a.clone()],vec![a.clone(),a.clone()],vec!["0".repeat(len)],vec!["a".repeat(len-1)],vec!["A".repeat(len)],vec![a.clone();201]]{
            assert!(validate_missing_observations(&CollaborationLocalQuery{previous_missing_oids:ids,..q.clone()},len).is_err());
        }
        assert!(validate_missing_observations(&CollaborationLocalQuery{screen:55,..q.clone()},len).is_err());
        assert!(validate_missing_observations(&CollaborationLocalQuery{from_revision:b,..q.clone()},len).is_err());
        assert!(validate_missing_observations(&CollaborationLocalQuery{boundary:true,..q.clone()},len).is_err());
    }
}

fn path_rows(raw:&[u8],len:usize)->Result<Vec<CollaborationLocalRow>>{
    let mut rows=Vec::new();let mut seen=BTreeSet::new();
    if raw.is_empty(){return Ok(rows);}
    for row in raw.strip_suffix(b"\0").ok_or_else(failed)?.split(|b|*b==0){
        let tab=row.iter().position(|b|*b==b'\t').ok_or_else(failed)?;
        let key=&row[tab+1..];safe_path(key)?;
        if !seen.insert(key.to_vec())||seen.len()>MEMBERS{return Err(limited());}
        let fields=std::str::from_utf8(&row[..tab]).map_err(|_|unsupported())?.split_ascii_whitespace().collect::<Vec<_>>();
        if fields.len()!=3{return Err(failed());}
        let id=strict_oid(fields[2].as_bytes(),len)?;
        let state=match(fields[0],fields[1]){("100644"|"100755","blob")=>"file",("120000","blob")=>"symlink",("160000","commit")=>"gitlink",_=>return Err(unsupported())};
        rows.push(CollaborationLocalRow{path_key:key.to_vec(),display_path:path_display(key),oid:id,state:state.into(),..Default::default()});
    }Ok(rows)
}
fn name_ok(s:&str)->bool{!s.is_empty()&&s.len()<=100&&s.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'_'|b'-'|b'.'))&&!s.starts_with('.')&&!s.ends_with('.')&&!s.contains("..")}
fn pointer(bytes:&[u8])->Option<(String,u64)>{
    let text=std::str::from_utf8(bytes).ok()?;let mut lines=text.lines();
    if lines.next()? !="version https://git-lfs.github.com/spec/v1"{return None;}
    let hash=lines.next()?.strip_prefix("oid sha256:")?;
    if hash.len()!=64||!hash.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return None;}
    let size=lines.next()?.strip_prefix("size ")?;
    if size.is_empty()||!size.bytes().all(|b|b.is_ascii_digit())||lines.next().is_some(){return None;}
    Some((hash.into(),size.parse().ok()?))
}
// Preserve the original typed failure, without native stderr/paths/values.
fn pointer_stage(stage:&'static str,mut failure:Failure)->Failure{
    failure.message=format!("LFS 固定对象核对：{stage}");failure
}
fn catalog_observation(code:Option<i32>,out:&[u8],stderr:&[u8])->Option<bool>{
    if code!=Some(0)||!stderr.is_empty()||out.is_empty(){return None;}
    let body=out.strip_suffix(b"\n")?;let mut found=false;
    for row in body.split(|b|*b==b'\n'){
        let row=row.strip_suffix(b"\r").unwrap_or(row);
        if row.is_empty()||row.len()>256||!row.iter().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'_'|b'-'|b'.')){return None;}
        found|=row==b"lfs";
    }
    Some(found)
}
#[cfg(test)]
#[test]
fn lfs_catalog_unknown_is_not_absence_and_pointer_keeps_literal_bytes(){
    assert_eq!(catalog_observation(Some(0),b"add\nlfs\n",b""),Some(true));
    assert_eq!(catalog_observation(Some(0),b"add\r\nstatus\r\n",b""),Some(false));
    for (code,out,err) in [(Some(1),b"add\nlfs\n".as_slice(),b"".as_slice()),(Some(0),b"add\nlfs\n",b"warning"),(Some(0),b"",b""),(Some(0),b"add\0lfs\n",b""),(Some(0),b"add\nlfs",b"")]{assert_eq!(catalog_observation(code,out,err),None);}
    let oid="a".repeat(64);let pointer_text=format!("version https://git-lfs.github.com/spec/v1\r\noid sha256:{oid}\r\nsize 6\r\n");assert_eq!(pointer(pointer_text.as_bytes()),Some((oid,6)));
    assert!(pointer(b"version https://git-lfs.github.com/spec/v1\noid sha256:bad\nsize 6\n").is_none());
}
fn lfs_local_state(ctx:&Context,id:&str,size:u64)->Result<String>{
    use cap_fs_ext::DirExt;
    let(root,_)=paths(ctx,&ctx.repo.tree_id)?;
    let mut dir=root;
    for part in ["lfs","objects",&id[..2],&id[2..4]]{
        let Some(sub)=optional(dir.open_dir_nofollow(part))?else{return Ok("missing".into())};
        crate::worktree_capture::same_volume_directory(&dir,&sub)?;dir=sub;
    }
    let Some(md)=optional(dir.symlink_metadata(id))?else{return Ok("missing".into())};
    if !md.is_file(){return Ok("unsafe".into());}
    Ok(if md.len()==size{"present_size_only"}else{"size_mismatch"}.into())
}
// A target is an explicitly selected absolute path. Never read contents,
// create/delete target entries, or use this observation to authorize writes.
#[derive(Debug,PartialEq,Eq)]
struct TargetSeal{
    parent_id:(u64,u64), target:Option<((u64,u64),std::time::SystemTime)>, state:&'static str,
}
fn target_identity(m:&cap_std::fs::Metadata)->(u64,u64){(CapMetadataExt::dev(m),CapMetadataExt::ino(m))}
fn target_preflight(ctx:&Context,raw:&str)->Result<TargetSeal>{
    use std::path::Component;
    if raw.is_empty()||raw.len()>8192||raw.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')){return Err(invalid());}
    let input=Path::new(raw);
    if !input.is_absolute()||input.components().any(|c|matches!(c,Component::CurDir|Component::ParentDir)){return Err(invalid());}
    let leaf=input.file_name().ok_or_else(invalid)?;
    let leaf=leaf.to_str().ok_or_else(invalid)?;
    safe_path(leaf.as_bytes())?;
    let parent=input.parent().ok_or_else(invalid)?;
    let canon=parent.canonicalize().map_err(|_|failure(ErrorCode::StaleContext,"目标父目录无法定位，请重新选择"))?;
    // No parent symlink or alias; platform path normalization is limited to
    // the existing Git path adapter, not case folding or guessed spelling.
    if history_index::git_path(parent)?!=history_index::git_path(&canon)?{return Err(failure(ErrorCode::Unsupported,"目标父目录不是已规范化的物理路径，请重新选择"));}
    let target=canon.join(leaf);
    for source in [&ctx.repo.root,&ctx.repo.git_dir,&ctx.repo.common_dir]{
        let p=Path::new(source);if target.starts_with(p)||p.starts_with(&target){return Err(failure(ErrorCode::Unsupported,"目标目录与源仓库或元数据目录重叠"));}
    }
    let dir=Dir::open_ambient_dir(&canon,ambient_authority()).map_err(|_|unsupported())?;
    let parent_md=dir.dir_metadata().map_err(|_|failed())?;let parent_id=target_identity(&parent_md);
    let state=match optional(dir.symlink_metadata(leaf))?{
        None=>TargetSeal{parent_id,target:None,state:"absent"},
        Some(md) if !md.is_dir()=>TargetSeal{parent_id,target:None,state:"blocked_not_plain_directory"},
        Some(md)=>{
            let child=dir.open_dir_nofollow(leaf).map_err(|_|unsupported())?;
            crate::worktree_capture::same_volume_directory(&dir,&child)?;
            let before=child.dir_metadata().map_err(|_|failed())?;
            if target_identity(&md)!=target_identity(&before){return Err(failure(ErrorCode::StaleContext,"目标目录已变化"));}
            let nonempty=match child.entries().map_err(|_|unsupported())?.next(){Some(entry)=>{entry.map_err(|_|unsupported())?;true},None=>false};
            let after=child.dir_metadata().map_err(|_|failed())?;
            let modified=after.modified().map_err(|_|failed())?.into_std();
            if target_identity(&before)!=target_identity(&after)||before.modified().map_err(|_|failed())?.into_std()!=modified{return Err(failure(ErrorCode::StaleContext,"目标目录内容已变化"));}
            TargetSeal{parent_id,target:Some((target_identity(&after),modified)),state:if nonempty{"blocked_nonempty"}else{"empty"}}
        }
    };
    let again=Dir::open_ambient_dir(&canon,ambient_authority()).map_err(|_|unsupported())?;
    if canon!=parent.canonicalize().map_err(|_|unsupported())?||target_identity(&again.dir_metadata().map_err(|_|failed())?)!=parent_id{return Err(failure(ErrorCode::StaleContext,"目标父目录已变化"));}
    Ok(state)
}
fn target_recheck(ctx:&Context,raw:&str,before:&TargetSeal)->Result<()>{
    if &target_preflight(ctx,raw)?!=before{return Err(failure(ErrorCode::StaleContext,"目标路径或内容已变化，请重新预检"));}
    Ok(())
}
// Git for Windows may report an ordinary drive path spelling while Rust
// holds an extended canonical private path. A textual mismatch is accepted
// only for the exact generated private leaf after parent and leaf identity
// verification; this is never applied to a caller-selected target path.
fn private_worktree_match(record:&[u8],expected:&Path)->Result<bool>{
    let Some(raw)=record.strip_prefix(b"worktree ")else{return Ok(false)};
    let text=std::str::from_utf8(raw).map_err(|_|failed())?;
    let same_text=text==history_index::git_path(expected)?;
    let p=expected.parent().ok_or_else(failed)?.canonicalize().map_err(|_|failed())?;
    if !same_text {
        #[cfg(not(windows))]
        return Ok(false);
        #[cfg(windows)]
        {
            let got=Path::new(text);
            if !got.is_absolute()||got.file_name()!=expected.file_name(){return Ok(false);}
            let Some(other)=got.parent()else{return Ok(false)};
            if other.canonicalize().ok().as_ref()!=Some(&p){return Ok(false);}
            let actual=expected.canonicalize().map_err(|_|failed())?;
            if got.canonicalize().ok().as_ref()!=Some(&actual){return Ok(false);}
        }
    }
    let parent=Dir::open_ambient_dir(&p,ambient_authority()).map_err(|_|failed())?;
    let leaf=expected.file_name().ok_or_else(failed)?;
    let child=parent.open_dir_nofollow(leaf).map_err(|_|failed())?;
    crate::worktree_capture::same_volume_directory(&parent,&child)?;
    let md=child.dir_metadata().map_err(|_|failed())?;
    let named=parent.symlink_metadata(leaf).map_err(|_|failed())?;
    if !md.is_dir()||!named.is_dir()||target_identity(&md)!=target_identity(&named){return Err(failed());}
    Ok(true)
}
#[cfg(test)]
#[test]
fn private_worktree_reporting_keeps_generated_physical_leaf(){
    let temp=tempfile::tempdir().unwrap();let base=temp.path().canonicalize().unwrap();let expected=base.join("candidate-worktree");
    std::fs::create_dir(&expected).unwrap();
    let exact=format!("worktree {}",history_index::git_path(&expected).unwrap());
    assert!(private_worktree_match(exact.as_bytes(),&expected).unwrap());
    #[cfg(windows)]
    {
        let extended=format!("worktree {}",expected.to_str().unwrap());
        assert!(private_worktree_match(extended.as_bytes(),&expected).unwrap());
    }
    // A separately existing same-named directory is not equivalent.
    let foreign=tempfile::tempdir().unwrap();let other=foreign.path().canonicalize().unwrap().join("candidate-worktree");std::fs::create_dir(&other).unwrap();
    let reported=format!("worktree {}",history_index::git_path(&other).unwrap());
    assert!(!private_worktree_match(reported.as_bytes(),&expected).unwrap());
}
impl Git{
    async fn local_resolve(&self,ctx:&Context,dir:&Path,snapshot:&Snapshot,all:&BTreeMap<String,Ref>,expr:&str,expected:&str,cancel:&Cancel)->Result<String>{
        let q=RevisionResolveQuery{tree_id:ctx.repo.tree_id.clone(),expression:expr.into(),expected_type:expected.into()};
        let v=Box::pin(self.resolve_in(dir,ctx,snapshot,all,&q,cancel)).await?;
        if v.status!="resolved"{return Err(failure(ErrorCode::InvalidRequest,"修订不唯一、缺失或类型不匹配，请重新选择"));}
        Ok(v.oid)
    }
    async fn collab_rows(&self,dir:&Path,id:&str,len:usize,cancel:&Cancel)->Result<Vec<CollaborationLocalRow>>{
        let args=["ls-tree","-r","-z","--full-tree",id].map(str::to_owned);
        let(code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}path_rows(&raw,len)
    }
    pub async fn collaboration_local(&self,ctx:&Context,q:&CollaborationLocalQuery,cancel:Cancel)->Result<CollaborationLocalResult>{
        if !matches!(q.screen,54..=57)||q.observe_recursive_local&&q.screen!=54{return Err(invalid());}
        if q.observe_sparse_index&&(q.screen!=55||q.revision!=ctx.repo.head_oid||ctx.repo.bare||!q.path_key.is_empty()||!q.from_revision.is_empty()||q.batch_size!=0||q.sparse_only||q.boundary||q.initialize||q.recursive||q.observe_recursive_local||!q.previous_missing_oids.is_empty()){return Err(invalid());}
        validate_missing_observations(q,ctx.oid_len)?;
        let(snapshot,config,view)=self.revision_context(ctx,&q.tree_id,true,&cancel).await.map_err(|e|if q.screen==57{pointer_stage("固定仓库与私有对象目录",e)}else{e})?;let dir=view.path();
        let all=refs(&snapshot,ctx.oid_len).map_err(|e|if q.screen==57{pointer_stage("固定引用目录",e)}else{e})?;
        if !q.previous_missing_oids.is_empty(){
            if config.object_format!=Some(ctx.repo.object_format.as_str()){return Err(failure(ErrorCode::StaleContext,"仓库对象格式已变化或不明确；请重新打开"));}
            missing_observation_head(ctx,&snapshot,&all)?;
        }
        if q.observe_sparse_index{
            if config.partial_clone_markers||config.object_format!=Some(ctx.repo.object_format.as_str()){return Err(unsupported());}
            missing_observation_head(ctx,&snapshot,&all)?;
        }
        let mut sparse_physical=None;
        let oid=self.local_resolve(ctx,dir,&snapshot,&all,&q.revision,"commit",&cancel).await.map_err(|e|if q.screen==57{pointer_stage("固定提交解析",e)}else{e})?;
        if !q.previous_missing_oids.is_empty()&&oid!=q.revision{return Err(invalid());}
        let mut v=CollaborationLocalResult{tree_id:q.tree_id.clone(),screen:q.screen,resolved_oid:oid.clone(),..Default::default()};
        match q.screen{
            54=>{
                safe_path(&q.path_key)?;
                let rows=self.collab_rows(dir,&oid,ctx.oid_len,&cancel).await?;
                let row=rows.iter().find(|r|r.path_key==q.path_key&&r.state=="gitlink").ok_or_else(invalid)?;
                v.rows.push(row.clone());v.total=1;v.status="recorded_gitlink_only".into();
                if let Some(modules)=rows.iter().find(|r|r.path_key==b".gitmodules"&&r.state=="file"){
                    let raw=self.read_presentation_blob(dir,&modules.oid,ctx.oid_len,65536,&cancel).await?;
                    let args=["config","--file","-","--no-includes","--null","--list"].map(str::to_owned);
                    let (code,out)=self.run_child(self.command(Some(dir),&args),Some(raw),cancel.clone(),Duration::from_secs(10),true,None,65536).await?;
                    if code!=Some(0){return Err(unsupported());}
                    let rec=records(&out)?;let mut match_key=None;
                    for (k,value) in &rec{
                        if k.starts_with(b"submodule.")&&k.ends_with(b".path")&&*value==q.path_key.as_slice(){
                            if match_key.replace(&k[..k.len()-5]).is_some(){return Err(unsupported());}
                        }
                    }
                    if let Some(key)=match_key{
                        let mut urlkey=key.to_vec();urlkey.extend_from_slice(b".url");
                        let urls=rec.iter().filter(|(k,_)|*k==urlkey.as_slice()).map(|(_,v)|*v).collect::<Vec<_>>();
                        if urls.len()==1{
                            let url=urls[0];v.transport=if url.starts_with(b"https://"){"https"}else if url.starts_with(b"http://"){"http"}
                                else if url.starts_with(b"ssh://"){"ssh"}else if url.starts_with(b"git://"){"git"}else if url.starts_with(b"../")||url.starts_with(b"./"){"relative_unresolved"}else{"other_hidden"}.into();
                        }else if urls.len()>1{v.transport="ambiguous".into();}
                    }
                }
                if q.observe_recursive_local{Box::pin(self.recursive_local_preflight(ctx,q,&mut v,&cancel)).await?;}
            }
            55=>{
                if q.rules.is_empty()||q.rules.len()>32{return Err(invalid());}
                let mut rules=Vec::new();let mut unique=BTreeSet::new();
                for rule in &q.rules{
                    if rule.is_empty()||rule.len()>512||rule.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))||!unique.insert(rule){return Err(invalid());}
                    if q.cone{safe_path(rule.as_bytes())?;if rule.starts_with(['-','!'])||rule.contains(['*','?','[','\\']){return Err(invalid());}}
                    rules.extend_from_slice(rule.as_bytes());rules.push(b'\n');
                }
                let mut rows=self.collab_rows(dir,&oid,ctx.oid_len,&cancel).await?;
                if q.cone&&q.rules.iter().any(|r|!rows.iter().any(|p|p.path_key.starts_with(format!("{r}/").as_bytes()))){return Err(failure(ErrorCode::InvalidRequest,"目录不在固定树中"));}
                let path=dir.join("fixed-sparse-rules");std::fs::OpenOptions::new().create_new(true).write(true).open(&path).map_err(|_|failed())?.write_all(&rules).map_err(|_|failed())?;
                let mut input=Vec::new();for row in &rows{input.extend_from_slice(&row.path_key);input.push(0);}
                let mut staged=Vec::new();
                let mut universe=BTreeSet::<Vec<u8>>::new();
                if q.observe_sparse_index{
                    // All native index interpretation is in the leased private object view.
                    if rows.len()>200||oid!=q.revision{return Err(limited());}
                    universe.extend(rows.iter().map(|row|row.path_key.clone()));
                    let expected=ctx.opened_identity.ok_or_else(failed)?[1];
                    let src=PathBuf::from(&ctx.repo.git_dir);let dest=dir.join("index");let worker=cancel.clone();
                    let physical=tokio::task::spawn_blocking(move||staged_index::capture_physical_bound(&src,expected,Some(&dest),&worker)).await.map_err(|_|failed())??.ok_or_else(unsupported)?;
                    let inventory=self.index_rows(dir,ctx.oid_len,&cancel).await?;
                    if inventory.len()>4096||inventory.iter().any(|r|r.stages.len()!=1||r.stages[0].stage!=0||!matches!(r.stages[0].mode,0o100644|0o100755)){return Err(unsupported());}
                    let args=["diff","--cached","--raw","-z","--no-abbrev","--no-renames","--no-ext-diff","--no-textconv","--no-color","--ita-invisible-in-index","--ignore-submodules=dirty",&oid,"--"].map(str::to_owned);
                    let(code,raw)=self.private_index_cmd(dir,&args,None,OUTPUT_LIMIT,&cancel).await?;
                    if code!=Some(0){return Err(unsupported());}
                    staged=parse_staged(&raw,ctx.oid_len)?;
                    if staged.len()>200{return Err(limited());}
                    for row in &staged{
                        safe_path(&row.path_key)?;
                        if row.path_key.len()>512||!matches!(row.old_mode,0|0o100644|0o100755)||!matches!(row.new_mode,0|0o100644|0o100755)||
                            !matches!(StagedChangeKind::try_from(row.kind),Ok(StagedChangeKind::StagedAdded|StagedChangeKind::StagedModified|StagedChangeKind::StagedDeleted)){return Err(unsupported());}
                        if universe.insert(row.path_key.clone()){input.extend_from_slice(&row.path_key);input.push(0);}
                    }
                    if input.len()>256*1024{return Err(limited());}
                    sparse_physical=Some(physical);
                }
                let args=["sparse-checkout".to_owned(),"check-rules".into(),"-z".into(),if q.cone{"--cone".into()}else{"--no-cone".into()},format!("--rules-file={}",history_index::git_path(&path)?)];
                let(code,out)=self.run_child(self.command(Some(dir),&args),Some(input),cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
                if code!=Some(0){if q.observe_sparse_index{return Err(unsupported());}v.status="native_unavailable_or_invalid".into();}
                else{
                    let mut kept=BTreeSet::new();if !out.is_empty(){for key in out.strip_suffix(b"\0").ok_or_else(failed)?.split(|b|*b==0){if !kept.insert(key.to_vec())||(if q.observe_sparse_index{!universe.contains(key)}else{!rows.iter().any(|r|r.path_key==key)}){return Err(failed());}}}
                    for row in &mut rows{row.state=if kept.contains(&row.path_key){"included"}else{"excluded_not_deleted"}.into();}
                    if let Some(physical)=&sparse_physical{
                        let changes=staged.into_iter().map(|row|SparseIndexChange{
                            membership:(if kept.contains(&row.path_key){SparseIndexMembership::SparseIndexIncluded}else{SparseIndexMembership::SparseIndexExcluded}) as i32,
                            path_key:row.path_key,display_path:row.display_path,kind:row.kind,
                        }).collect();
                        v.sparse_index_review=Some(SparseIndexReview{selection:Some(q.clone()),physical_snapshot_id:physical.identity_token(),changes});
                    }
                    v.total=rows.len() as u32;v.truncated=rows.len()>200;rows.truncate(200);v.rows=rows;v.status="immutable_rule_preview".into();
                }
            }
            56=>{
                if q.batch_size==0||q.batch_size>100000||q.sparse_only{return Err(failure(ErrorCode::Unsupported,"只支持固定完整修订范围的本地缺失对象估算；稀疏范围与下载未开放"));}
                let local=self.direct_config_records(ctx,&LocalConfigQuery{tree_id:q.tree_id.clone()},&cancel).await?;
                let direct=records(&local)?;
                v.local_promisor_configured=direct.iter().any(|(k,val)|k.starts_with(b"remote.")&&k.ends_with(b".promisor")&&matches!(val.to_ascii_lowercase().as_slice(),b"true"|b"yes"|b"on"|b"1"));
                if !q.previous_missing_oids.is_empty()&&(!strict_prior_promisor(&direct)?||!v.local_promisor_configured){return Err(failure(ErrorCode::Unsupported,"未确认无矛盾的直接 promisor 配置；不提供上次缺失标识观察"));}
                let mut args=vec!["rev-list".into(),"--objects".into(),"--no-object-names".into(),"--missing=print".into()];
                if q.boundary{args.push("--boundary".into());}
                args.push(oid.clone());if !q.from_revision.is_empty(){let from=self.local_resolve(ctx,dir,&snapshot,&all,&q.from_revision,"commit",&cancel).await?;args.push(format!("^{from}"));}
                let(code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(20),true,None,OUTPUT_LIMIT).await?;
                if code!=Some(0){v.status="incomplete_scan".into();}
                else{
                    let missing=if q.previous_missing_oids.is_empty(){
                        let mut missing=BTreeSet::new();
                        for line in raw.split(|b|*b==b'\n').filter(|b|!b.is_empty()){
                            if let Some(id)=line.strip_prefix(b"?"){if !missing.insert(strict_oid(id,ctx.oid_len)?){return Err(failed());}}
                            else{strict_oid(line.strip_prefix(b"-").unwrap_or(line),ctx.oid_len)?;}
                        }missing
                    }else{
                        let(missing,encountered)=missing_observation_scan(&raw,&q.previous_missing_oids,ctx.oid_len)?;
                        if !encountered.is_empty(){
                            let input=encountered.iter().map(|id|format!("{id}\n")).collect::<String>().into_bytes();
                            let args=["cat-file","--batch-check=%(objectname) %(objecttype)"].map(str::to_owned);
                            let(code,headers,stderr)=self.run_child_diagnostic(self.command(Some(dir),&args),Some(input),cancel.clone(),Duration::from_secs(12),true,None,16384,false).await?;
                            verify_missing_headers(&encountered,code,&headers,&stderr)?;
                        }
                        for id in &q.previous_missing_oids{
                            let state=if missing.contains(id){MissingObjectObservationState::MissingLocal}else if encountered.contains(id){MissingObjectObservationState::LocalHeaderPresent}else{MissingObjectObservationState::NotObserved};
                            v.previous_missing_observations.push(MissingObjectObservation{oid:id.clone(),state:state as i32});
                        }
                        missing
                    };
                    v.total=missing.len() as u32;v.truncated=missing.len()>200;
                    v.rows=missing.into_iter().take(200).map(|oid|CollaborationLocalRow{oid,state:"missing_local".into(),..Default::default()}).collect();
                    v.status=if v.local_promisor_configured{"local_missing_estimate"}else{"not_confirmed_partial_clone"}.into();
                }
            }
            57=>{
                safe_path(&q.path_key).map_err(|e|pointer_stage("所选路径",e))?;
                let rows=self.collab_rows(dir,&oid,ctx.oid_len,&cancel).await.map_err(|e|pointer_stage("提交文件目录",e))?;let row=rows.iter().find(|r|r.path_key==q.path_key&&r.state=="file").ok_or_else(||pointer_stage("未找到所选普通文件",invalid()))?;
                v.rows.push(row.clone());v.total=1;
                let args=["cat-file","-s",&row.oid].map(str::to_owned);let raw=self.run(Some(dir),&args,cancel.clone()).await.map_err(|e|pointer_stage("固定 blob 大小",e))?;
                let size=line(&raw).map_err(|e|pointer_stage("固定 blob 大小格式",e))?.parse::<usize>().map_err(|_|pointer_stage("固定 blob 大小格式",failed()))?;
                if size<=4096{
                    let data=self.read_presentation_blob(dir,&row.oid,ctx.oid_len,4096,&cancel).await.map_err(|e|pointer_stage("固定 blob 原始字节",e))?;
                    if let Some((hash,size))=pointer(&data){
                        v.pointer_hash=hash;v.pointer_size=size;
                        v.local_object_state=lfs_local_state(ctx,&v.pointer_hash,size).unwrap_or_else(|_|"unknown_or_unsafe".into());v.status="pointer".into();
                    }else{v.status="not_pointer".into();}
                }else{v.status="not_small_pointer".into();}
                // Attribute selection is from the exact same committed tree
                // in this isolated view; never use live .gitattributes,
                // global attributes, filter commands, or LFS executable.
                let source=format!("--source={oid}");
                // There is exactly one safe tree-derived path. Use the native
                // fixed literal operand after --; no Windows stdin pipe or
                // path reinterpretation. Check the same exact returned bytes.
                let args=["check-attr",&source,"-z","filter","--"].map(str::to_owned);
                let mut command=self.command(Some(dir),&args);command.arg(super::content_search::literal_os_path(&q.path_key).map_err(|e|pointer_stage("提交属性路径",e))?);
                let(code,raw)=self.run_child(command,None,cancel.clone(),Duration::from_secs(12),true,None,8192).await.map_err(|e|pointer_stage("固定提交属性原生查询",e))?;
                v.committed_filter=if code!=Some(0){"unavailable".into()}else{
                    let parts=raw.strip_suffix(b"\0").ok_or_else(||pointer_stage("固定提交属性终止符",failed()))?.split(|b|*b==0).collect::<Vec<_>>();
                    if parts.len()!=3||parts[0]!=q.path_key||parts[1]!=b"filter"{return Err(pointer_stage("固定提交属性路径/属性名不一致",failed()));}
                    match parts[2]{b"lfs"=>"lfs",b"unspecified"=>"unspecified",b"unset"=>"unset",b"set"=>"set",_=>"other_hidden"}.into()
                };
                // Optional local command discovery is independent of the
                // immutable pointer and fixed committed attribute observations.
                // A normally unsuccessful/unclean catalog cannot establish
                // absence. A resource, timeout, isolation or canceled process
                // remains a typed failure; never execute a helper.
                let args=["--list-cmds=main,others".to_owned()];let mut catalog=self.command(Some(dir),&args);catalog.env("GIT_DIR",history_index::git_path(dir).map_err(|e|pointer_stage("私有目录定位",e))?);
                match self.run_child_diagnostic(catalog,None,cancel.clone(),Duration::from_secs(10),false,None,65536,false).await{
                    Ok((code,raw,stderr))=>if let Some(listed)=catalog_observation(code,&raw,&stderr){v.lfs_catalog_known=true;v.lfs_catalog_listed=listed;},
                    Err(e)=>return Err(pointer_stage("本机命令目录资源/进程核对",e)),
                }
                if *cancel.borrow(){return Err(canceled());}
            }
            _=>return Err(invalid())
        }
        self.revision_recheck(ctx,&q.tree_id,true,&snapshot,&config,&cancel).await.map_err(|e|if q.screen==57{pointer_stage("最终源引用/配置核对",e)}else{e})?;
        if !q.previous_missing_oids.is_empty(){
            // revision_recheck above rechecks the exact initial direct
            // config bytes and refs; the parsed format remains tied to it.
            if config.object_format!=Some(ctx.repo.object_format.as_str()){return Err(failure(ErrorCode::StaleContext,"仓库对象格式已变化或不明确；请重新打开"));}
            missing_observation_head(ctx,&snapshot,&all)?;if *cancel.borrow(){return Err(canceled());}
        }
        if let Some(physical)=sparse_physical{
            let expected=ctx.opened_identity.ok_or_else(failed)?[1];
            let src=PathBuf::from(&ctx.repo.git_dir);let private=dir.to_path_buf();let worker=cancel.clone();
            let (again,copied)=tokio::task::spawn_blocking(move||->Result<_>{
                Ok((staged_index::capture_physical_bound(&src,expected,None,&worker)?,staged_index::capture(&private,None,&worker)?))
            }).await.map_err(|_|failed())??;
            if again.as_ref()!=Some(&physical)||copied!=Some(physical.digest){return Err(failure(ErrorCode::StaleContext,"暂存索引已变化；例外未知，请重新核对"));}
            self.revision_recheck(ctx,&q.tree_id,true,&snapshot,&config,&cancel).await?;
            missing_observation_head(ctx,&snapshot,&all)?;
            if *cancel.borrow(){return Err(canceled());}
        }
        Ok(v)
    }
    pub async fn snapshot_export(&self,ctx:&Context,q:&SnapshotExportQuery,cancel:Cancel)->Result<SnapshotExportResult>{
        if !q.confirm_private||q.external_destination||q.include_worktree||!name_ok(&q.file_name)||!matches!(q.mode.as_str(),"bundle"|"zip"){return Err(unsupported());}
        if ctx.private_exports.lock().map_err(|_|failed())?.len()>=4{return Err(limited());}
        let(snapshot,config,view)=self.revision_context(ctx,&q.tree_id,true,&cancel).await?;let dir=view.path();let all=refs(&snapshot,ctx.oid_len)?;
        let output=Self::private_git_cache(ctx,None)?;let path=output.path().join(&q.file_name);
        let mut result=SnapshotExportResult{tree_id:q.tree_id.clone(),private_only:true,..Default::default()};
        let bytes=if q.mode=="zip"{
            if q.all_refs||!q.from_revision.is_empty()||!q.file_name.to_ascii_lowercase().ends_with(".zip"){return Err(invalid());}
            if !q.prefix.is_empty(){let s=q.prefix.strip_suffix('/').ok_or_else(invalid)?;safe_path(s.as_bytes())?;if !name_ok(s){return Err(invalid());}}
            let id=self.local_resolve(ctx,dir,&snapshot,&all,&q.revision,"commit",&cancel).await?;
            let args=["archive".to_owned(),"--format=zip".into(),"-0".into(),format!("--prefix={}",q.prefix),id.clone()];
            let(code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(25),true,None,ARTIFACT_CAP).await?;
            if code!=Some(0){return Err(failed());}
            result.archive_paths=verify_zip(&raw,&q.prefix,&id)?;result.resolved_oid=id;result.verified=true;raw
        }else{
            if !q.file_name.to_ascii_lowercase().ends_with(".bundle")||!q.prefix.is_empty(){return Err(invalid());}
            let mut args=vec!["bundle".into(),"create".into(),"-".into()];
            // Materialize only checked direct refs into the private object
            // view; no source config, remote, reflog or ref updates.
            let selected:BTreeMap<String,Ref>=if q.all_refs{
                if !q.revision.is_empty()||!q.from_revision.is_empty(){return Err(invalid());}all.clone()
            }else{
                if !q.revision.starts_with("refs/"){return Err(invalid());}
                let row=all.get(&q.revision).ok_or_else(invalid)?;
                BTreeMap::from([(q.revision.clone(),row.clone())])
            };
            if selected.is_empty()||selected.len()>128{return Err(limited());}
            for(name,row)in &selected{
                if row.state!="direct"||name.starts_with("refs/replace/"){return Err(unsupported());}
                safe_path(name.as_bytes())?;
                let args=["update-ref".to_owned(),"--no-deref".into(),name.clone(),row.oid.clone()];
                self.run(Some(dir),&args,cancel.clone()).await?;
            }
            if q.all_refs{args.push("--all".into());}else{args.push(q.revision.clone());}
            if !q.from_revision.is_empty(){let id=self.local_resolve(ctx,dir,&snapshot,&all,&q.from_revision,"commit",&cancel).await?;args.push(format!("^{id}"));}
            let(code,bytes)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(30),true,None,ARTIFACT_CAP).await?;
            if code!=Some(0){return Err(failed());}
            // Write only a new candidate. Native bundle verify and list-heads
            // are then invoked against the same verified private object view.
            write_new(&path,&bytes)?;
            let file=history_index::git_path(&path)?;
            let args=["bundle","verify",&file].map(str::to_owned);
            let(code,_)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(20),false,None,OUTPUT_LIMIT).await?;
            if code!=Some(0){return Err(failed());}
            let args=["bundle","list-heads",&file].map(str::to_owned);
            let raw=self.run(Some(dir),&args,cancel.clone()).await?;
            let mut seen=BTreeSet::new();
            for line in raw.split(|b|*b==b'\n').filter(|x|!x.is_empty()){
                let pos=line.iter().position(|b|*b==b' ').ok_or_else(failed)?;
                let oid=strict_oid(&line[..pos],ctx.oid_len)?;let name=std::str::from_utf8(&line[pos+1..]).map_err(|_|failed())?;
                if name=="HEAD"{if !selected.values().any(|r|r.oid==oid){return Err(failed());}continue;}
                if selected.get(name).is_none_or(|r|r.oid!=oid)||!seen.insert(name.to_owned()){return Err(failed());}
            }
            if seen.is_empty()||q.from_revision.is_empty()&&seen.len()!=selected.len(){return Err(failed());}
            result.refs=seen.into_iter().map(|n|path_display(n.as_bytes())).collect();
            result.prerequisites=bundle_prerequisites(&bytes,ctx.oid_len)?;
            result.verified=true;bytes
        };
        if q.mode=="zip"{write_new(&path,&bytes)?;}
        self.revision_recheck(ctx,&q.tree_id,true,&snapshot,&config,&cancel).await?;
        if *cancel.borrow(){return Err(canceled());}
        result.sha256=Sha256::digest(&bytes).iter().map(|b|format!("{b:02x}")).collect();result.size=bytes.len() as u64;
        result.output_path=path_string(&path)?;result.status="verified_private_candidate".into();
        let mut retained=ctx.private_exports.lock().map_err(|_|failed())?;if retained.len()>=4{return Err(limited());}retained.push(output);Ok(result)
    }
    pub async fn worktree_add_review(&self,ctx:&Context,q:&WorktreeAddReviewQuery,cancel:Cancel)->Result<WorktreeAddReviewResult>{
        if !q.confirm_private||q.branch.is_empty()||q.branch.starts_with('-')||q.branch.len()>240||sensitive_note(&q.branch){return Err(invalid());}
        let(snapshot,config,view)=self.revision_context(ctx,&q.tree_id,true,&cancel).await?;let dir=view.path();let all=refs(&snapshot,ctx.oid_len)?;
        let name=format!("refs/heads/{}",q.branch);safe_path(name.as_bytes())?;
        let args=["check-ref-format".to_owned(),name.clone()];self.run(Some(dir),&args,cancel.clone()).await?;
        let mut v=WorktreeAddReviewResult{tree_id:q.tree_id.clone(),branch:q.branch.clone(),private_only:true,..Default::default()};
        if q.inspect_target!=!q.target_directory.is_empty(){return Err(invalid());}
        let target=if q.inspect_target{Some(target_preflight(ctx,&q.target_directory)?)}else{None};
        v.target_state=target.as_ref().map(|t|t.state).unwrap_or("unobserved").into();
        if v.target_state.starts_with("blocked_"){
            v.status="target_blocked".into();
            if let Some(t)=&target{target_recheck(ctx,&q.target_directory,t)?;}
            self.revision_recheck(ctx,&q.tree_id,true,&snapshot,&config,&cancel).await?;return Ok(v);
        }

        if ctx.head_ref_raw==name&&!q.new_branch{v.status="current_branch_occupied".into();}
        else if q.new_branch&&all.contains_key(&name){v.status="branch_exists".into();}
        else{
            let id=if q.new_branch{self.local_resolve(ctx,dir,&snapshot,&all,&q.revision,"commit",&cancel).await?}
                else{if !q.revision.is_empty(){return Err(invalid());}self.local_resolve(ctx,dir,&snapshot,&all,&name,"commit",&cancel).await?};
            let output=Self::private_git_cache(ctx,None)?;let wt=output.path().join("candidate-worktree");
            if !q.new_branch{
                let args=["update-ref".to_owned(),"--no-deref".into(),name.clone(),id.clone()];self.run(Some(dir),&args,cancel.clone()).await?;
            }
            let mut args=vec!["worktree".to_owned(),"add".into(),"--no-checkout".into()];
            if q.lock_after{args.push("--lock".into());}
            if q.new_branch{args.extend(["-b".into(),q.branch.clone()]);}
            args.push(history_index::git_path(&wt)?);args.push(if q.new_branch{id.clone()}else{q.branch.clone()});
            let(code,_)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(20),false,None,OUTPUT_LIMIT).await
                .map_err(|mut f|{f.message="私有 worktree add 子进程未通过核验".into();f})?;
            if code!=Some(0){return Err(failure(ErrorCode::GitFailed,"私有 worktree add 未成功")); }
            let args=["worktree".to_owned(),"list".into(),"--porcelain".into(),"-z".into()];let raw=self.run(Some(dir),&args,cancel.clone()).await
                .map_err(|mut f|{f.message="私有 worktree list 子进程未通过核验".into();f})?;
            let branch=format!("branch {name}");let head=format!("HEAD {id}");
            let records=raw.split(|b|*b==0).collect::<Vec<_>>();
            let mut entry=None;for (i,r) in records.iter().enumerate(){if private_worktree_match(r,&wt)?&&entry.replace(i).is_some(){return Err(failed());}}
            let entry=entry.ok_or_else(||failure(ErrorCode::GitFailed,"私有 worktree 注册路径未通过核验"))?;
            let end=records[entry..].iter().position(|r|r.is_empty()).ok_or_else(failed)?+entry;
            let record=&records[entry..end];if !record.iter().any(|r|*r==branch.as_bytes())||!record.iter().any(|r|*r==head.as_bytes()){return Err(failed());}
            v.locked=record.iter().any(|r|*r==b"locked"||r.starts_with(b"locked "));
            if v.locked!=q.lock_after{return Err(failed());}
            v.oid=id;v.status="private_registered_no_checkout".into();
        }
        if let Some(t)=&target{target_recheck(ctx,&q.target_directory,t)?;}
        self.revision_recheck(ctx,&q.tree_id,true,&snapshot,&config,&cancel).await?;Ok(v)
    }
}
fn write_new(path:&Path,data:&[u8])->Result<()>{
    let mut opts=std::fs::OpenOptions::new();opts.create_new(true).write(true);
    #[cfg(unix)]{use std::os::unix::fs::OpenOptionsExt;opts.mode(0o600);}
    let mut file=opts.open(path).map_err(|_|failed())?;file.write_all(data).map_err(|_|failed())?;file.sync_all().map_err(|_|failed())?;Ok(())
}
fn bundle_prerequisites(bytes:&[u8],len:usize)->Result<Vec<String>>{
    let mut result=Vec::new();let end=bytes.windows(2).position(|p|p==b"\n\n").ok_or_else(failed)?;
    if end>65536{return Err(limited());}
    for row in bytes[..end].split(|b|*b==b'\n'){
        if let Some(row)=row.strip_prefix(b"-"){let pos=row.iter().position(|b|*b==b' ').ok_or_else(failed)?;result.push(strict_oid(&row[..pos],len)?);}
    }Ok(result)
}
fn le16(data:&[u8],p:usize)->Result<usize>{Ok(u16::from_le_bytes(data.get(p..p+2).ok_or_else(failed)?.try_into().map_err(|_|failed())?) as usize)}
fn le32(data:&[u8],p:usize)->Result<usize>{Ok(u32::from_le_bytes(data.get(p..p+4).ok_or_else(failed)?.try_into().map_err(|_|failed())?) as usize)}
fn crc32(data:&[u8])->u32{
    let mut crc=!0u32;for b in data{crc^=*b as u32;for _ in 0..8{crc=(crc>>1)^(0xedb88320u32&0u32.wrapping_sub(crc&1));}}!crc
}
// Verify native store-only ZIP: central directory + local headers, exact
// ranges, CRC, unique safe names, expected commit in the archive comment.
fn verify_zip(data:&[u8],prefix:&str,oid:&str)->Result<Vec<String>>{
    let tail_len=22+oid.len();let e=data.len().checked_sub(tail_len).ok_or_else(failed)?;
    if data.get(e..e+4)!=Some(b"PK\x05\x06")||le16(data,e+4)?!=0||le16(data,e+6)?!=0||le16(data,e+20)?!=oid.len()||data.get(e+22..)!=Some(oid.as_bytes()){return Err(failed());}
    let count=le16(data,e+10)?;let start=le32(data,e+16)?;let size=le32(data,e+12)?;
    if count>MEMBERS||le16(data,e+8)?!=count||start.checked_add(size)!=Some(e){return Err(failed());}
    let mut cur=start;let mut seen=BTreeSet::new();let mut ranges=Vec::new();let mut paths=Vec::new();
    for _ in 0..count{
        if data.get(cur..cur+4)!=Some(b"PK\x01\x02")||le16(data,cur+10)?!=0||le16(data,cur+34)?!=0{return Err(failed());}
        let flags=le16(data,cur+8)?;if flags&!0x800!=0{return Err(unsupported());}
        let checksum=le32(data,cur+16)?;let length=le32(data,cur+24)?;
        if le32(data,cur+20)?!=length{return Err(failed());}
        let n=le16(data,cur+28)?;let extra=le16(data,cur+30)?;let comment=le16(data,cur+32)?;let offset=le32(data,cur+42)?;
        let name=data.get(cur+46..cur+46+n).ok_or_else(failed)?;
        let s=std::str::from_utf8(name).map_err(|_|unsupported())?;
        let plain=s.strip_suffix('/').unwrap_or(s);safe_path(plain.as_bytes())?;
        if !s.starts_with(prefix)||!seen.insert(name.to_vec()){return Err(unsupported());}
        if data.get(offset..offset+4)!=Some(b"PK\x03\x04")||le16(data,offset+6)?!=flags||le16(data,offset+8)?!=0||le32(data,offset+14)?!=checksum||le32(data,offset+18)?!=length||le32(data,offset+22)?!=length||le16(data,offset+26)?!=n{return Err(failed());}
        if data.get(offset+30..offset+30+n)!=Some(name){return Err(failed());}
        let body=offset+30+n+le16(data,offset+28)?;let end=body.checked_add(length).ok_or_else(failed)?;
        if end>start||crc32(data.get(body..end).ok_or_else(failed)?) as usize!=checksum{return Err(failed());}
        ranges.push((offset,end));paths.push(path_display(name));cur=cur.checked_add(46+n+extra+comment).ok_or_else(failed)?;
        if cur>e{return Err(failed());}
    }
    ranges.sort_unstable();let mut end=0;for (a,b) in ranges{if a!=end{return Err(failed());}end=b;}
    if end!=start||cur!=e{return Err(failed());}
    Ok(paths)
}
