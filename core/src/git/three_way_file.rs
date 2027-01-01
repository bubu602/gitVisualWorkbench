//! Read-only file-level diff3, only for the exact retained conflict path.
//! Inputs and subprocess files are private leases; no source/index/ref writes.
use super::*;
use crate::pb::{MergeConflictQuery,ThreeWayFileResult,CommitSourceLine,MergeConflictSideState,ConflictPreference};
use crate::commit_review::{self,ContentHint};
const MAX:usize=128*1024;
const MARKER:usize=32;
pub(super) fn marker(line:&[u8])->Option<u8>{
    let c=*line.first()?;if matches!(c,b'<'|b'|'|b'='|b'>')&&line.len()>=MARKER&&line[..MARKER].iter().all(|v|*v==c){Some(c)}else{None}
}
impl Git{
    pub async fn three_way_file(&self,ctx:&Context,q:&MergeConflictQuery,c:Cancel)->Result<ThreeWayFileResult>{
        let preference=ConflictPreference::try_from(q.preference).map_err(|_|invalid())?;
        if q.offset!=0||(preference!=ConflictPreference::None&&q.include_reuse){return Err(invalid());}
        let sides=Box::pin(self.merge_conflict(ctx,q,c.clone())).await?;
        if sides.sides.len()!=3||sides.sides.iter().any(|v|v.state!=MergeConflictSideState::ConflictSideText as i32){
            return Err(failure(ErrorCode::Unsupported,"必须有三个可用的普通 UTF-8 历史文件，缺失基准、二进制或超预算无法执行文本合并"));
        }
        if q.expected_base_blob!=sides.sides[0].object_oid||q.expected_left_blob!=sides.sides[1].object_oid||q.expected_right_blob!=sides.sides[2].object_oid{return Err(failure(ErrorCode::StaleContext,"三方文件对象已变化，请重新读取冲突来源"));}
        super::fixed_graph::graph_layout(ctx)?;let cfg=Box::pin(self.draft_config(ctx,&c)).await?;
        if q.direction.is_some()&&!cfg.files_backend{return Err(unsupported());}
        super::merge_direction::recheck(ctx,&q.tree_id,&q.left_oid,&q.right_oid,q.direction.as_ref(),&c)?;
        let private=self.private_object_view(ctx,&c).await?;let dir=private.path();
        use std::io::Write;
        let filenames=["base.input","left.input","right.input"];
        let mut suspect=false;
        for (side,name) in sides.sides.iter().zip(filenames){
            let selection::Blob::Regular{bytes,..}=Box::pin(self.preview_blob_bounded(dir,side.mode,&side.object_oid,MAX,&c)).await?else{return Err(unsupported());};
            if bytes.len() as u64!=side.byte_length||commit_review::content_hint(&bytes)==ContentHint::Unchecked{return Err(unsupported());}
            if bytes.split(|b|*b==b'\n').any(|v|marker(v).is_some()){return Err(failure(ErrorCode::Unsupported,"源文本含保留的冲突标记，未生成三方结果"));}
            suspect|=commit_review::content_hint(&bytes)==ContentHint::Suspect;
            let mut f=std::fs::OpenOptions::new().create_new(true).write(true).open(dir.join(name)).map_err(|_|failed())?;
            f.write_all(&bytes).map_err(|_|failed())?;
        }
        let args=["merge-file","--stdout","--diff3","--marker-size=32","-L","TARGET","-L","BASE","-L","SOURCE","left.input","base.input","right.input"].map(str::to_owned);
        let (code,raw)=Box::pin(self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(8),true,None,512*1024)).await?;
        let n=code.filter(|v|(0..=127).contains(v)).ok_or_else(failed)? as u32;
        suspect|=commit_review::content_hint(&raw)!=ContentHint::Clear;
        let body=raw.strip_suffix(b"\n").unwrap_or(&raw);
        let mut count=0u32;let mut state=0;let mut lines=vec![];let mut total=0u32;
        if !raw.is_empty(){for row in body.split(|b|*b==b'\n'){
            total+=1;if total>65_536{return Err(limited());}
            let m=marker(row);
            if let Some(mark)=m{
                match (state,mark){
                    (0,b'<') if row==format!("{} TARGET","<".repeat(MARKER)).as_bytes()=>{state=1;count+=1;}
                    (1,b'|') if row==format!("{} BASE","|".repeat(MARKER)).as_bytes()=>state=2,
                    (2,b'=') if row== "=".repeat(MARKER).as_bytes()=>state=3,
                    (3,b'>') if row==format!("{} SOURCE",">".repeat(MARKER)).as_bytes()=>state=0,
                    _=>return Err(failed()),
                }
            }
            if lines.len()<400{
                let (text,masked)=if m.is_none()&&suspect{("[敏感内容已隐藏]".into(),true)}else{super::content_search::snippet(row)};
                lines.push(CommitSourceLine{line:total,text,masked});
            }
        }}
        if count!=n||state!=0{return Err(failed());}
        let original_conflicts=count;
        if preference!=ConflictPreference::None {
            let switch=if preference==ConflictPreference::Target{"--ours"}else{"--theirs"};
            let args=["merge-file","--stdout",switch,"--marker-size=32","-L","TARGET","-L","BASE","-L","SOURCE","left.input","base.input","right.input"].map(str::to_owned);
            let (code,favored)=Box::pin(self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(8),true,None,512*1024)).await?;
            if code!=Some(0)||favored.split(|b|*b==b'\n').any(|v|marker(v).is_some()){return Err(failed());}
            suspect|=commit_review::content_hint(&favored)!=ContentHint::Clear;
            let body=favored.strip_suffix(b"\n").unwrap_or(&favored);
            count=0;lines.clear();total=0;
            if !favored.is_empty(){for row in body.split(|b|*b==b'\n'){
                total+=1;if total>65_536{return Err(limited());}
                if lines.len()<400{let (text,masked)=if suspect{("[敏感内容已隐藏]".into(),true)}else{super::content_search::snippet(row)};lines.push(CommitSourceLine{line:total,text,masked});}
            }}
        }
        let reuse=if q.include_reuse&&count>0{let canonical=super::reuse_observation::canonical_diff3(&raw)?;let common=ctx.repo.common_dir.clone();let len=ctx.oid_len;let worker=c.clone();Some(tokio::task::spawn_blocking(move||super::reuse_observation::observe_reuse(&common,len,&canonical,&worker)).await.map_err(|_|failed())??)}else if q.include_reuse{Some(crate::pb::ReuseCandidate{status:"no_conflict".into(),..Default::default()})}else{None};
        self.graph_shallow_guard(ctx,&c).await?;self.check_context(ctx,&q.tree_id,&c).await?;cfg.recheck(&c).await?;super::fixed_graph::graph_layout(ctx)?;
        super::merge_direction::recheck(ctx,&q.tree_id,&q.left_oid,&q.right_oid,q.direction.as_ref(),&c)?;
        Ok(ThreeWayFileResult{query:Some(q.clone()),base_blob:sides.sides[0].object_oid.clone(),left_blob:sides.sides[1].object_oid.clone(),right_blob:sides.sides[2].object_oid.clone(),conflicts:count,total_lines:total,truncated:total>400,lines,reuse,original_conflicts})
    }
}
