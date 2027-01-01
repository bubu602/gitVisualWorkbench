//! Exact copied-index conflict stage review and non-writing candidate hash.
//! No source path access, checkout, external tool, stage update or object write.
use super::*;
use crate::pb::{IndexConflictQuery,IndexConflictResult,IndexConflictSide,IndexInspectQuery,CommitSourceLine};
use crate::commit_review::{self,ContentHint};
fn sequence(ctx:&Context)->Result<String>{
    let mut found=vec![];
    for (p,label,is_dir) in [("rebase-merge","rebase",true),("rebase-apply","rebase/apply",true),("MERGE_HEAD","merge",false),("CHERRY_PICK_HEAD","cherry-pick",false),("REVERT_HEAD","revert",false)]{
        match std::fs::symlink_metadata(Path::new(&ctx.repo.git_dir).join(p)){
            Ok(m) if (is_dir&&m.is_dir())||(!is_dir&&m.is_file()) => found.push(label),
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>(),
            _=>return Err(unsupported()),
        }
    }
    // Rebase can have a simultaneous cherry-pick marker. Report all, not
    // guessed branch labels. The ordered stages retain Git's own identity.
    Ok(found.join(" + "))
}
fn marker(s:&[u8])->bool{
    s.len()>=7&&matches!(s[0],b'<'|b'='|b'>'|b'|')&&s[..7].iter().all(|b|*b==s[0])
}
impl Git{
    pub async fn index_conflict(&self,ctx:&Context,q:&IndexConflictQuery,c:Cancel)->Result<IndexConflictResult>{
        if !super::content_search::valid_path(&q.path_key)||q.snapshot_id.len()!=64||!q.snapshot_id.bytes().all(|b|b.is_ascii_hexdigit())||q.draft.len()>64*1024||(!q.check_draft&&!q.draft.is_empty()){return Err(invalid());}
        let stale=||failure(ErrorCode::StaleContext,"冲突索引已变化或该路径已处理，请重新读取索引");
        let identity=preview_context_identity(ctx)?;if ctx.opened_identity!=Some(identity){return Err(stale());}
        let physical=Box::pin(self.physical_index_preview(ctx,&c)).await?.ok_or_else(stale)?;
        let seq=sequence(ctx)?;
        super::fixed_graph::graph_layout(ctx)?;
        let iq=IndexInspectQuery{tree_id:q.tree_id.clone(),path_prefix:q.path_key.clone(),conflicts_only:true};
        let snapshot=Box::pin(self.index_inspect(ctx,&iq,c.clone())).await?;
        if snapshot.snapshot_id!=q.snapshot_id||super::private_index_ops::digest_label(Some(physical.digest))!=q.snapshot_id||snapshot.index_identity!=physical.identity_token()||(!q.expected_index_identity.is_empty()&&q.expected_index_identity!=snapshot.index_identity){return Err(stale());}
        let row=snapshot.rows.iter().find(|r|r.path_key==q.path_key).ok_or_else(stale)?;
        let scratch=Box::pin(self.private_object_view(ctx,&c)).await?;let dir=scratch.path();
        let mut sides=vec![];let mut can_edit=true;let mut present=false;
        for n in 1..=3{
            let mut result=IndexConflictSide{stage:n,status:"missing".into(),..Default::default()};
            if let Some(s)=row.stages.iter().find(|s|s.stage==n){
                present=true;result.mode=s.mode;result.oid=s.oid.clone();result.status="metadata".into();
                if matches!(s.mode,0o100644|0o100755|0o120000){
                    let (code,meta)=self.run_input(Some(dir),&["cat-file".into(),"--batch-check=%(objecttype) %(objectsize)".into()],Some(format!("{}\n",s.oid).into_bytes()),c.clone()).await?;
                    if code!=Some(0){return Err(unsupported());}
                    result.byte_length=line(&meta)?.strip_prefix("blob ").ok_or_else(unsupported)?.parse::<u64>().map_err(|_|failed())?;
                    if result.byte_length<=64*1024&&s.mode!=0o120000{
                        let selection::Blob::Regular{bytes,..}=Box::pin(self.preview_blob_bounded(dir,s.mode,&s.oid,64*1024,&c)).await?else{return Err(unsupported());};
                        if bytes.len() as u64!=result.byte_length{return Err(failed());}
                        let hint=commit_review::content_hint(&bytes);
                        if hint!=ContentHint::Unchecked{
                            result.status="text".into();
                            let body=bytes.strip_suffix(b"\n").unwrap_or(&bytes);
                            if !bytes.is_empty(){for (i,v) in body.split(|b|*b==b'\n').enumerate(){
                                result.total_lines+=1;
                                if i<200{let (text,masked)=if hint==ContentHint::Suspect{("[敏感内容已隐藏]".into(),true)}else{super::content_search::snippet(v)};result.lines.push(CommitSourceLine{line:i as u32+1,text,masked});}
                            }}
                        }
                    }
                }
                can_edit&=result.status=="text";
            }
            sides.push(result);
        }
        // Delete/modify is a whole-path choice, not a textual draft.
        can_edit&=present&&sides[1].status=="text"&&sides[2].status=="text";
        let mut candidate_oid=String::new();
        if q.check_draft{
            if !can_edit||q.draft.contains(&0)||std::str::from_utf8(&q.draft).is_err()||q.draft.split(|b|*b==b'\n').any(marker){return Err(failure(ErrorCode::Unsupported,"候选需为无冲突标记的普通文本；不支持删除/修改、二进制或类型冲突草稿"));}
            let (code,raw)=self.run_input(Some(dir),&["hash-object".into(),"--stdin".into()],Some(q.draft.clone()),c.clone()).await?;
            if code!=Some(0){return Err(failed());}candidate_oid=line(&raw)?.into();if !is_oid(&candidate_oid,ctx.oid_len){return Err(failed());}
        }
        let again=Box::pin(self.index_inspect(ctx,&iq,c.clone())).await?;
        if again.snapshot_id!=q.snapshot_id||again.rows.iter().find(|r|r.path_key==q.path_key)!=Some(row)||sequence(ctx)?!=seq||
            Box::pin(self.physical_index_preview(ctx,&c)).await?.as_ref()!=Some(&physical)||preview_context_identity(ctx)?!=identity{return Err(stale());}
        super::fixed_graph::graph_layout(ctx)?;
        Ok(IndexConflictResult{query:Some(q.clone()),sequence:seq,sides,can_edit,candidate_oid})
    }
}

// Real selected ordinary repository stage read + isolated whole-object
// candidate proof. Unlike the generated recovery lab, all input stages are
// obtained from the user's explicitly selected copied raw index.
const BINARY_METADATA_FIELDS:[&str;15]=[
    "HEAD","MERGE_HEAD","CHERRY_PICK_HEAD","REVERT_HEAD","REBASE_HEAD",
    "rebase-merge/msgnum","rebase-merge/end","rebase-merge/stopped-sha","rebase-merge/orig-head","rebase-merge/onto",
    "rebase-apply/next","rebase-apply/last","rebase-apply/original-commit","rebase-apply/orig-head","rebase-apply/onto"
];
fn binary_stale()->Failure{failure(ErrorCode::StaleContext,"HEAD、变基现场或冲突索引已变化；请重新读取并选择")}
fn metadata_bytes(v:&crate::worktree_capture::Observation)->Option<&[u8]>{
    match &v.body{crate::worktree_capture::Body::Missing=>None,crate::worktree_capture::Body::Regular{bytes,..}=>Some(bytes)}
}
fn binary_metadata(ctx:&Context,reader:&crate::worktree_capture::Reader,c:&Cancel)->Result<Vec<crate::worktree_capture::Observation>>{
    let mut result=BINARY_METADATA_FIELDS.iter().map(|field|reader.capture(field.as_bytes(),c)).collect::<Result<Vec<_>>>()?;
    let head=metadata_bytes(&result[0]).ok_or_else(binary_stale)?;
    if ctx.repo.head_oid.is_empty()||!is_oid(&ctx.repo.head_oid,ctx.oid_len){return Err(unsupported());}
    if ctx.head_ref_raw.is_empty(){
        if line(head)?!=ctx.repo.head_oid{return Err(binary_stale());}
    }else{
        if !ctx.head_ref_raw.starts_with("refs/heads/")||line(head)?!=format!("ref: {}",ctx.head_ref_raw){return Err(binary_stale());}
        super::private_index_ops::safe_path(ctx.head_ref_raw.as_bytes())?;
        let branch=reader.capture(ctx.head_ref_raw.as_bytes(),c)?;
        // Packed-only HEAD is intentionally unsupported in this first
        // direct-snapshot profile. Do not resolve it against current config.
        if line(metadata_bytes(&branch).ok_or_else(unsupported)?)?!=ctx.repo.head_oid{return Err(binary_stale());}
        result.push(branch);
    }
    Ok(result)
}
// A rebase has separate onto and current detached HEAD: after earlier
// picks the latter is the base for this pick. Never infer stage labels
// from the user's branch name or a partial/ambiguous rebase marker.
// Only the bounded copied object store is queried, with literal paths.
impl Git{
    async fn verified_rebase_direction(&self,ctx:&Context,dir:&Path,seq:&str,meta:&[crate::worktree_capture::Observation],
        path:&[u8],sides:&[crate::pb::BinaryConflictSide],c:&Cancel)->Result<Option<crate::pb::RebaseConflictDirection>>{
        if seq!="rebase"||!ctx.head_ref_raw.is_empty()||meta.len()!=BINARY_METADATA_FIELDS.len()||sides.len()!=3{return Ok(None);}
        let oid=|n:usize|metadata_bytes(&meta[n]).and_then(|bytes|bytes.strip_suffix(b"\n"))
            .and_then(|bytes|std::str::from_utf8(bytes).ok()).filter(|s|is_oid(s,ctx.oid_len)&&s.bytes().any(|b|b!=b'0'));
        let (Some(replay),Some(stopped),Some(onto),Some(original))=(oid(4),oid(7),oid(9),oid(8))else{return Ok(None);};
        // Canonical positive progress fields identify an actual bounded
        // merge-backend step, not a directory name alone.
        let progress=|n:usize|metadata_bytes(&meta[n]).and_then(|b|b.strip_suffix(b"\n"))
            .filter(|b|!b.is_empty()&&b[0]!=b'0'&&b.iter().all(u8::is_ascii_digit))
            .and_then(|b|std::str::from_utf8(b).ok()).and_then(|s|s.parse::<u32>().ok()).filter(|n|(1..=100000).contains(n));
        let (Some(step),Some(total))=(progress(5),progress(6))else{return Ok(None);};
        if step>total{return Ok(None);}
        let head=ctx.repo.head_oid.as_str();
        if replay!=stopped||replay==head||!is_oid(head,ctx.oid_len)||head.bytes().all(|b|b==b'0'){return Ok(None);}
        let path=match std::str::from_utf8(path){Ok(p)=>p,Err(_)=>return Ok(None)};
        // Require a single-parent stopped commit and real commit objects
        // in the independently captured object store. No rev expansion
        // from arbitrary input, replacement refs, or source Git traversal.
        for commit in [head,replay,onto,original]{
            if self.query(dir,&["cat-file","-t",commit],c).await?!=b"commit\n"{return Ok(None);}
        }
        // Both ancestry relations must be true in the fixed copied
        // graph: initial onto -> current accumulated HEAD and stopped
        // replay -> original pre-rebase tip. Nonzero is Unknown.
        self.query(dir,&["merge-base","--is-ancestor",onto,head],c).await?;
        self.query(dir,&["merge-base","--is-ancestor",replay,original],c).await?;
        let parent=self.query(dir,&["rev-list","--parents","-n","1",replay],c).await?;
        let parent=line(&parent)?;
        let mut tokens=parent.split(' ');
        if tokens.next()!=Some(replay){return Ok(None);}
        let Some(parent)=tokens.next().filter(|p|is_oid(p,ctx.oid_len)&&p.bytes().any(|b|b!=b'0'))else{return Ok(None);};
        if tokens.next().is_some()||self.query(dir,&["cat-file","-t",parent],c).await?!=b"commit\n"{return Ok(None);}
        // Prove each actual index stage corresponds to the exact same path
        // in the named commit, not merely an assumption from rebase syntax.
        // Renames, missing sides, submodules and other unsupported profiles
        // retain raw stage numbers and explicitly unknown named direction.
        for (i,commit) in [parent,head,replay].into_iter().enumerate(){
            let side=&sides[i];
            if side.stage!=(i+1) as u32||!matches!(side.mode,0o100644|0o100755)||!is_oid(&side.oid,ctx.oid_len)||side.oid.bytes().all(|b|b==b'0'){return Ok(None);}
            let expected=format!("{:06o} blob {}\t{}\0",side.mode,side.oid,path).into_bytes();
            let raw=self.query(dir,&["--literal-pathspecs","ls-tree","-z","--full-tree",commit,"--",path],c).await?;
            if raw!=expected{return Ok(None);}
        }
        Ok(Some(crate::pb::RebaseConflictDirection{base_head_oid:head.into(),replay_oid:replay.into(),onto_oid:onto.into(),replay_parent_oid:parent.into()}))
    }
}
fn binding(ctx:&Context,identity:[(u64,u64);3],snapshot:&str,index_identity:&str,path:&[u8],seq:&str,meta:&[crate::worktree_capture::Observation],sides:&[crate::pb::BinaryConflictSide])->Vec<u8>{
    let mut h=Sha256::new();h.update(b"gitdock/binary-conflict-preview/v2");
    fn add(h:&mut Sha256,b:&[u8]){h.update((b.len() as u64).to_be_bytes());h.update(b);}
    for(a,b)in identity{h.update(a.to_be_bytes());h.update(b.to_be_bytes());}
    for b in [ctx.repo.tree_id.as_bytes(),ctx.repo.head_oid.as_bytes(),snapshot.as_bytes(),index_identity.as_bytes(),path,seq.as_bytes()]{add(&mut h,b);}
    for v in meta{match metadata_bytes(v){Some(b)=>{h.update([1]);add(&mut h,b)},None=>h.update([0])}}
    for v in sides{h.update(v.stage.to_be_bytes());h.update(v.mode.to_be_bytes());h.update(v.byte_length.to_be_bytes());add(&mut h,v.oid.as_bytes());add(&mut h,&v.sha256);add(&mut h,v.status.as_bytes());}
    h.finalize().to_vec()
}
impl Git{
    pub async fn binary_conflict_preview(&self,ctx:&Context,q:&crate::pb::BinaryConflictQuery,c:Cancel)->Result<crate::pb::BinaryConflictPreview>{
        Box::pin(self.binary_conflict_inner(ctx,q,c,None,None,None,None)).await
    }
    async fn binary_conflict_inner(&self,ctx:&Context,q:&crate::pb::BinaryConflictQuery,c:Cancel,manual:Option<&[u8]>,
        attribute_keys:Option<&[Vec<u8>]>,text_sides:Option<&mut Vec<crate::pb::TextConflictSide>>,
        direction_metadata:Option<&mut Option<Vec<crate::worktree_capture::Observation>>>)->Result<crate::pb::BinaryConflictPreview>{
        use crate::pb::{BinaryConflictPreview,BinaryConflictSide,BinaryConflictChoice as C,IndexStage};
        use super::private_index_ops::{safe_path,digest_label};
        let choice=C::try_from(q.choice).map_err(|_|invalid())?;
        if !q.explicit_review||q.snapshot_id.len()!=64||!q.snapshot_id.bytes().all(|b|b.is_ascii_hexdigit())||
            (choice==C::BinaryConflictObserve&&!q.expected_binding.is_empty())||(choice!=C::BinaryConflictObserve&&q.expected_binding.len()!=32){return Err(invalid());}
        safe_path(&q.path_key)?;
        let identity=repository_identity(&ctx.repo)?;
        if ctx.opened_identity!=Some(identity){return Err(binary_stale());}
        if ctx.repo.shallow||super::commit_note::optional(std::fs::symlink_metadata(Path::new(&ctx.repo.common_dir).join("shallow")))?.is_some(){return Err(unsupported());}
        super::fixed_graph::graph_layout(ctx)?;
        let seq=sequence(ctx)?;let reader=crate::worktree_capture::Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?;
        let meta=binary_metadata(ctx,&reader,&c)?;
        let config=Box::pin(self.draft_config(ctx,&c)).await?;
        if !config.files_backend{return Err(unsupported());}
        // An independently copied bounded object store, not a live
        // alternate. Native Git never gets a source path, including if
        // another process replaces an object with a symlink during review.
        // The existing maintenance snapshot accepts only real known object
        // filenames and no-follow reads; derived indexes are not copied.
        let objects=super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?;
        let view=Box::pin(self.maintenance_copy(ctx,&q.tree_id,&objects,&c)).await?;
        Self::staged_lock_free(ctx)?;
        let src=PathBuf::from(&ctx.repo.git_dir);let dst=view.path().join("index");let worker=c.clone();
        let physical=tokio::task::spawn_blocking(move||staged_index::capture_physical(&src,Some(&dst),&worker)).await.map_err(|_|failed())??.ok_or_else(binary_stale)?;
        let digest=Some(physical.digest);
        if digest_label(digest)!=q.snapshot_id{return Err(binary_stale());}
        let dir=view.path();
        let before=Box::pin(self.index_rows(dir,ctx.oid_len,&c)).await?;
        if let Some(keys)=attribute_keys{
            for key in keys{
                if before.iter().any(|r|r.path_key==*key){return Err(unsupported());}
                let path=std::str::from_utf8(key).map_err(|_|unsupported())?;
                if !self.query(dir,&["--literal-pathspecs","ls-tree","-z","--full-tree",&ctx.repo.head_oid,"--",path],&c).await?.is_empty(){return Err(unsupported());}
            }
        }
        let debug_args=["ls-files","--stage","--debug","--sparse","-z"].map(str::to_owned);
        let(code,debug_before)=self.private_index_cmd(dir,&debug_args,None,crate::worktree_member::MAX_INVENTORY_OUTPUT,&c).await?;
        if code!=Some(0){return Err(unsupported());}
        let other_before=crate::worktree_member::conflict_other_records(&debug_before,&q.path_key,ctx.oid_len).map_err(|_|unsupported())?;
        let row=before.iter().find(|r|r.path_key==q.path_key).filter(|r|!r.stages.is_empty()&&r.stages.iter().all(|s|s.stage!=0)).ok_or_else(binary_stale)?;
        let before_count=before.iter().filter(|r|r.stages.iter().any(|s|s.stage!=0)).count() as u32;
        let mut sides=Vec::with_capacity(3);let mut payloads=Vec::with_capacity(3);
        for n in 1..=3{
            let mut out=BinaryConflictSide{stage:n,status:"missing".into(),..Default::default()};let mut payload=None;
            if let Some(s)=row.stages.iter().find(|s|s.stage==n){
                out.mode=s.mode;out.oid=s.oid.clone();out.status="unsupported_type".into();
                if matches!(s.mode,0o100644|0o100755|0o120000){
                    let(code,m)=self.run_input(Some(dir),&["cat-file".into(),"--batch-check=%(objecttype) %(objectsize)".into()],Some(format!("{}\n",s.oid).into_bytes()),c.clone()).await?;
                    if code!=Some(0){return Err(unsupported());}
                    out.byte_length=line(&m)?.strip_prefix("blob ").ok_or_else(unsupported)?.parse::<u64>().map_err(|_|failed())?;
                    if s.mode!=0o120000{
                        if out.byte_length>PREVIEW_BLOB_LIMIT as u64{out.status="over_limit".into();}
                        else{
                            let selection::Blob::Regular{bytes,..}=Box::pin(self.preview_blob_bounded(dir,s.mode,&s.oid,PREVIEW_BLOB_LIMIT,&c)).await?else{return Err(unsupported());};
                            if bytes.len() as u64!=out.byte_length{return Err(failed());}
                            out.sha256=Sha256::digest(&bytes).to_vec();
                            out.status=if bytes.contains(&0)||std::str::from_utf8(&bytes).is_err(){"verified_binary"}else{"verified_whole"}.into();
                            payload=Some(bytes);
                        }
                    }
                }
            }
            sides.push(out);payloads.push(payload);
        }
        if let Some(output)=text_sides{
            for (i,payload) in payloads.iter().enumerate(){
                let mut item=crate::pb::TextConflictSide{stage:i as u32+1,..Default::default()};
                if let Some(bytes)=payload.as_ref().filter(|b|lf_text(b)){
                    let(lines,total)=safe_text_lines(bytes);
                    item.lines=lines;item.total_lines=total;item.text_available=true;
                }
                output.push(item);
            }
        }
        // Presentation enrichment is optional and never grants candidate or
        // index authority. Unknown on unsupported native observations.
        let rebase_direction=match self.verified_rebase_direction(ctx,dir,&seq,&meta,&q.path_key,&sides,&c).await{
            Ok(v)=>v,Err(e) if e.code==ErrorCode::Canceled as i32=>return Err(e),Err(_)=>None
        };
        let expected=binding(ctx,identity,&q.snapshot_id,&physical.identity_token(),&q.path_key,&seq,&meta,&sides);
        if choice!=C::BinaryConflictObserve&&q.expected_binding!=expected{return Err(binary_stale());}
        let mut result=BinaryConflictPreview{query:Some(q.clone()),binding:expected,sequence:seq.clone(),head_oid:ctx.repo.head_oid.clone(),sides,
            before_conflicts:before_count,after_conflicts:before_count,display_path:row.display_path.clone(),rebase_direction,..Default::default()};
        if choice!=C::BinaryConflictObserve{
            let mut expected_after=before.clone();
            let at=expected_after.iter().position(|r|r.path_key==q.path_key).ok_or_else(binary_stale)?;
            // Delete all existing stages before adding exactly one selected
            // stage-zero record, only in the copied private index.
            let mut input=format!("0 {}\t","0".repeat(ctx.oid_len)).into_bytes();input.extend_from_slice(&q.path_key);input.push(0);
            if choice==C::BinaryConflictDelete{
                expected_after.remove(at);result.deletion=true;
            }else{
                let i=if choice==C::BinaryConflictStage2{1}else if choice==C::BinaryConflictStage3{2}else{return Err(invalid());};
                let side=&result.sides[i];let selected=payloads[i].as_ref().ok_or_else(||failure(ErrorCode::Unsupported,"该阶段缺失、类型不支持或超限；不能视为可选空文件"))?;
                let (bytes,expected_oid)=if let Some(draft)=manual{
                    if choice!=C::BinaryConflictStage2||attribute_keys.is_none()||!lf_text(draft)||draft.split(|b|*b==b'\n').any(marker)||
                        result.sides[1].mode!=result.sides[2].mode||!payloads[1].as_ref().is_some_and(|b|lf_text(b))||!payloads[2].as_ref().is_some_and(|b|lf_text(b)){return Err(unsupported());}
                    // Actual new object written only to the independent
                    // copied object database, no source alternate.
                    let(code,raw)=self.run_input(Some(dir),&["hash-object".into(),"-w".into(),"--stdin".into()],Some(draft.to_vec()),c.clone()).await?;
                    let id=line(&raw)?;if code!=Some(0)||!is_oid(&id,ctx.oid_len){return Err(failed());}
                    let selection::Blob::Regular{bytes,..}=Box::pin(self.preview_blob_bounded(dir,side.mode,&id,TEXT_LIMIT,&c)).await?else{return Err(failed());};
                    if bytes!=draft{return Err(failed());}
                    (draft,id)
                }else{(selected.as_slice(),side.oid.clone())};
                let proof=dir.join("gitdock-conflict-whole-proof");
                use std::io::Write;
                let mut file=std::fs::OpenOptions::new().create_new(true).write(true).open(&proof).map_err(|_|failed())?;
                file.write_all(bytes).and_then(|_|file.sync_all()).map_err(|_|failed())?;drop(file);
                let actual=std::fs::read(&proof).map_err(|_|failed())?;
                let expected_sha=Sha256::digest(bytes).to_vec();
                if actual!=bytes||Sha256::digest(&actual).as_slice()!=expected_sha{return Err(failed());}
                if manual.is_none()&&expected_sha!=side.sha256{return Err(failed());}
                let(code,oid)=self.run_input(Some(dir),&["hash-object".into(),"--stdin".into()],Some(actual),c.clone()).await?;
                if code!=Some(0)||line(&oid)?!=expected_oid{return Err(failed());}
                input.extend(format!("{:06o} {}\t",side.mode,expected_oid).as_bytes());input.extend_from_slice(&q.path_key);input.push(0);
                expected_after[at].stages=vec![IndexStage{stage:0,mode:side.mode,oid:expected_oid.clone()}];
                result.candidate_oid=expected_oid;result.candidate_mode=side.mode;result.candidate_sha256=expected_sha;
            }
            let args=["update-index","-z","--index-info"].map(str::to_owned);
            let(code,_)=self.private_index_cmd(dir,&args,Some(input),128,&c).await?;
            if code!=Some(0){return Err(unsupported());}
            let after=Box::pin(self.index_rows(dir,ctx.oid_len,&c)).await?;
            let after_count=after.iter().filter(|r|r.stages.iter().any(|s|s.stage!=0)).count() as u32;
            let(code,debug_after)=self.private_index_cmd(dir,&debug_args,None,crate::worktree_member::MAX_INVENTORY_OUTPUT,&c).await?;
            if code!=Some(0)||after!=expected_after||after_count+1!=before_count||
                crate::worktree_member::conflict_other_records(&debug_after,&q.path_key,ctx.oid_len).map_err(|_|unsupported())?!=other_before{return Err(failed());}
            result.candidate_verified=true;result.other_paths_unchanged=true;result.after_conflicts=after_count;
        }
        Box::pin(self.private_index_recheck(ctx,&q.tree_id,&config,true,digest,&c)).await?;
        if binary_metadata(ctx,&reader,&c)?!=meta||sequence(ctx)?!=seq||repository_identity(&ctx.repo)?!=identity{return Err(binary_stale());}
        super::fixed_graph::graph_layout(ctx)?;
        if super::commit_note::optional(std::fs::symlink_metadata(Path::new(&ctx.repo.common_dir).join("shallow")))?.is_some()||
            super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?!=objects{return Err(binary_stale());}
        Box::pin(self.private_index_recheck(ctx,&q.tree_id,&config,true,digest,&c)).await?;
        if binary_metadata(ctx,&reader,&c)?!=meta||sequence(ctx)?!=seq||repository_identity(&ctx.repo)?!=identity{return Err(binary_stale());}
        if Box::pin(self.physical_index_preview(ctx,&c)).await?.as_ref()!=Some(&physical){return Err(binary_stale());}
        // The last index capture awaited; re-read the exact metadata after
        // that suspension so the named roles cannot survive late drift.
        if result.rebase_direction.is_some()&&(binary_metadata(ctx,&reader,&c)?!=meta||sequence(ctx)?!=seq||repository_identity(&ctx.repo)?!=identity){return Err(binary_stale());}
        if let Some(output)=direction_metadata{*output=if result.rebase_direction.is_some(){Some(meta)}else{None};}
        if *c.borrow(){return Err(canceled());}
        result.source_index_head_rechecked=true;result.execution_allowed=false;Ok(result)
    }
}

const TEXT_LIMIT:usize=64*1024;
fn lf_text(bytes:&[u8])->bool{
    bytes.len()<=TEXT_LIMIT&&!bytes.starts_with(b"\xef\xbb\xbf")&&!bytes.contains(&b'\r')&&std::str::from_utf8(bytes).ok().is_some_and(|s|
        !s.chars().any(|c|(c.is_control()&&!matches!(c,'\n'|'\t'))||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')))
}
fn safe_text_lines(bytes:&[u8])->(Vec<CommitSourceLine>,u32){
    if bytes.is_empty(){return (vec![],0);}
    let body=bytes.strip_suffix(b"\n").unwrap_or(bytes);
    let hint=commit_review::content_hint(bytes);
    let mut lines=Vec::new();let mut total=0;
    for(i,v)in body.split(|b|*b==b'\n').enumerate(){
        total+=1;
        if i<200{let(text,masked)=if hint!=ContentHint::Clear{("[敏感内容已隐藏]".into(),true)}else{super::content_search::snippet(v)};lines.push(CommitSourceLine{line:i as u32+1,text,masked});}
    }
    (lines,total)
}
fn text_blocks(bytes:&[u8])->Result<Vec<crate::pb::TextConflictBlock>>{
    use crate::pb::TextConflictBlock;
    let mut blocks=vec![];let mut block=None::<TextConflictBlock>;let mut width=0usize;
    for (i,line) in bytes.split(|b|*b==b'\n').enumerate(){
        if !marker(line){continue;}let n=i as u32+1;
        let count=line.iter().take_while(|b|**b==line[0]).count();
        match line[0]{
            b'<' if block.is_none()=>{width=count;block=Some(TextConflictBlock{start_line:n,..Default::default()});}
            b'|' if count==width&&block.as_ref().is_some_and(|b|b.base_line==0&&b.separator_line==0)=>block.as_mut().unwrap().base_line=n,
            b'=' if count==width&&block.as_ref().is_some_and(|b|b.separator_line==0)&&line.len()==width=>block.as_mut().unwrap().separator_line=n,
            b'>' if count==width&&block.as_ref().is_some_and(|b|b.separator_line!=0)=>{
                let mut b=block.take().unwrap();b.end_line=n;blocks.push(b);if blocks.len()>128{return Err(limited());}
            }
            _=>return Err(failure(ErrorCode::Unsupported,"不是完整的标准冲突标记块；仅保留原工作文件，不猜测边界")),
        }
    }
    if block.is_some()||blocks.is_empty(){return Err(failure(ErrorCode::Unsupported,"未检测到完整标准冲突标记块；不形成私有文本候选"));}
    Ok(blocks)
}
impl Git{
    pub async fn text_conflict_preview(&self,ctx:&Context,q:&crate::pb::TextConflictQuery,c:Cancel)->Result<crate::pb::TextConflictPreview>{
        use crate::pb::{TextConflictPreview,TextConflictChoice as C,BinaryConflictQuery,BinaryConflictChoice as B};
        use crate::worktree_capture::{Reader,AttributeAbsence,Body};
        let choice=C::try_from(q.choice).map_err(|_|invalid())?;
        if !q.explicitly_read_selected||q.snapshot_id.len()!=64||!q.snapshot_id.bytes().all(|b|b.is_ascii_hexdigit())||
            (choice==C::TextConflictObserve&&!q.expected_binding.is_empty())||(choice!=C::TextConflictObserve&&q.expected_binding.len()!=32)||
            (choice!=C::TextConflictManual&&!q.draft.is_empty())||q.draft.len()>TEXT_LIMIT{return Err(invalid());}
        super::private_index_ops::safe_path(&q.path_key)?;
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        let identity=repository_identity(&ctx.repo)?;if ctx.opened_identity!=Some(identity){return Err(binary_stale());}
        let root=Path::new(&ctx.repo.root);let gd=Path::new(&ctx.repo.git_dir);let common=Path::new(&ctx.repo.common_dir);
        let attrs=AttributeAbsence::capture(root,gd,common,&q.path_key,&c)?;
        let reader=Reader::open(root,gd,common)?;reader.require_bound_identity(identity)?;
        let live=reader.capture(&q.path_key,&c)?;
        let Body::Regular{bytes,mode:Some(mode),identity:file_id,..}=&live.body else{return Err(unsupported());};
        if !lf_text(bytes)||!matches!(*mode,0o644|0o755){return Err(unsupported());}
        let blocks=text_blocks(bytes)?;let (live_lines,live_total_lines)=safe_text_lines(bytes);
        let digest=Sha256::digest(bytes).to_vec();let final_newline=bytes.ends_with(b"\n");
        let base=BinaryConflictQuery{tree_id:q.tree_id.clone(),snapshot_id:q.snapshot_id.clone(),path_key:q.path_key.clone(),choice:B::BinaryConflictObserve as i32,explicit_review:true,expected_binding:vec![]};
        let mut text_sides=vec![];let mut direction_metadata=None;
        let mut proof=Box::pin(self.binary_conflict_inner(ctx,&base,c.clone(),None,Some(attrs.keys()),Some(&mut text_sides),Some(&mut direction_metadata))).await?;
        if text_sides.len()!=3{return Err(failed());}
        let mode_ok=|i:usize|text_sides[i].text_available&&proof.sides[i].mode&0o777==*mode;
        let manual_allowed=mode_ok(1)&&mode_ok(2)&&proof.sides[1].mode==proof.sides[2].mode;
        if !mode_ok(1)&&!mode_ok(2){return Err(unsupported());}
        let mut h=Sha256::new();h.update(b"gitdock/text-conflict-preview/v1");h.update(&proof.binding);h.update(&digest);h.update(mode.to_be_bytes());
        h.update(file_id.0.to_be_bytes());h.update(file_id.1.to_be_bytes());let expected=h.finalize().to_vec();
        if choice!=C::TextConflictObserve{
            if q.expected_binding!=expected{return Err(binary_stale());}
            let (selected,manual)=match choice{
                C::TextConflictStage2 if mode_ok(1)=>(B::BinaryConflictStage2,None),
                C::TextConflictStage3 if mode_ok(2)=>(B::BinaryConflictStage3,None),
                C::TextConflictManual if manual_allowed&&lf_text(&q.draft)&&!q.draft.split(|b|*b==b'\n').any(marker)&&
                    (q.draft.is_empty()||q.draft.ends_with(b"\n")==final_newline)=>(B::BinaryConflictStage2,Some(q.draft.as_slice())),
                _=>return Err(failure(ErrorCode::Unsupported,"候选仍有冲突标记、换行/模式不支持或所选阶段不可用；未写入源仓库")),
            };
            let next=BinaryConflictQuery{choice:selected as i32,expected_binding:proof.binding.clone(),..base};
            let initial_direction_metadata=direction_metadata.clone();
            proof=Box::pin(self.binary_conflict_inner(ctx,&next,c.clone(),manual,Some(attrs.keys()),None,Some(&mut direction_metadata))).await?;
            if direction_metadata!=initial_direction_metadata{return Err(binary_stale());}
            if !proof.candidate_verified||!proof.other_paths_unchanged||proof.execution_allowed{return Err(failed());}
        }
        attrs.recheck(&c)?;reader.recheck(&q.path_key,&live,&c)?;
        if proof.rebase_direction.is_some(){
            // Recheck the entire exact metadata observation (physical
            // file identities and bytes), not just the displayed IDs.
            let metadata=Reader::fixed_metadata_root(gd)?;
            if Some(binary_metadata(ctx,&metadata,&c)?)!=direction_metadata||sequence(ctx)?!="rebase"{return Err(binary_stale());}
        }
        if repository_identity(&ctx.repo)?!=identity{return Err(binary_stale());}
        Ok(TextConflictPreview{query:Some(q.clone()),binding:expected,proof:Some(proof),live_size:bytes.len() as u64,live_sha256:digest,
            live_mode:*mode,final_newline,blocks,live_lines,live_total_lines,text_sides,source_working_rechecked:true,manual_allowed,execution_allowed:false})
    }
}
