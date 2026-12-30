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
        let seq=sequence(ctx)?;
        super::fixed_graph::graph_layout(ctx)?;
        let iq=IndexInspectQuery{tree_id:q.tree_id.clone(),path_prefix:q.path_key.clone(),conflicts_only:true};
        let snapshot=Box::pin(self.index_inspect(ctx,&iq,c.clone())).await?;
        if snapshot.snapshot_id!=q.snapshot_id{return Err(stale());}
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
        can_edit&=present;
        let mut candidate_oid=String::new();
        if q.check_draft{
            if !can_edit||q.draft.contains(&0)||std::str::from_utf8(&q.draft).is_err()||q.draft.split(|b|*b==b'\n').any(marker){return Err(failure(ErrorCode::Unsupported,"候选需为无冲突标记的普通文本；不支持二进制或类型冲突草稿"));}
            let (code,raw)=self.run_input(Some(dir),&["hash-object".into(),"--stdin".into()],Some(q.draft.clone()),c.clone()).await?;
            if code!=Some(0){return Err(failed());}candidate_oid=line(&raw)?.into();if !is_oid(&candidate_oid,ctx.oid_len){return Err(failed());}
        }
        let again=Box::pin(self.index_inspect(ctx,&iq,c.clone())).await?;
        if again.snapshot_id!=q.snapshot_id||again.rows.iter().find(|r|r.path_key==q.path_key)!=Some(row)||sequence(ctx)?!=seq{return Err(stale());}
        super::fixed_graph::graph_layout(ctx)?;
        Ok(IndexConflictResult{query:Some(q.clone()),sequence:seq,sides,can_edit,candidate_oid})
    }
}
