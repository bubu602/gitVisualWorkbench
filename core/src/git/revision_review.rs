//! GD113–116: typed review and immutable revision resolution. There is no
//! production update-ref call, no unchecked revision grammar and no source Git.
use super::*;
use super::{commit_note::{paths,strict_oid,optional},ref_diagnostics::{Snapshot,Ref,capture,refs},draft_guard::DraftConfig};
use crate::pb::{RefUpdateQuery,RefUpdateReview,SymbolicQuery,SymbolicResult,SymbolicStep,RevisionResolveQuery,RevisionResolveResult,RevisionRangeQuery,RevisionRangeResult,RangeCommit};
use std::collections::{BTreeMap,BTreeSet};

fn safe_ref(s:&str)->bool{
    s.starts_with("refs/")&&s.len()<=240&&!s.contains("..")&&!s.contains([' ','\\','~','^',':','?','*','[','@'])&&
    !s.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))&&s.split('/').all(|p|!p.is_empty()&&!p.starts_with('.')&&!p.ends_with('.')&&!p.ends_with(".lock"))
}
fn stale()->Failure{failure(ErrorCode::StaleContext,"引用或配置已变化，请重试")}
fn symbolic(name:&str,recursive:bool,snapshot:&Snapshot,all:&BTreeMap<String,Ref>,len:usize)->(String,String,Vec<SymbolicStep>){
    let mut current=name.to_owned();let mut seen=BTreeSet::new();let mut steps=Vec::new();
    for _ in 0..16{
        if !seen.insert(current.clone()){return ("cycle".into(),String::new(),steps);}
        if let Some(raw)=snapshot.get(&current){
            let raw=raw.strip_suffix(b"\n").unwrap_or(raw);
            if let Some(target)=raw.strip_prefix(b"ref: "){
                let Ok(target)=std::str::from_utf8(target)else{return ("broken".into(),String::new(),steps)};
                if !safe_ref(target){return ("broken".into(),String::new(),steps);}
                steps.push(SymbolicStep{name:current.clone(),target:target.into(),kind:"symbolic".into()});
                if !recursive{return ("symbolic".into(),String::new(),steps);}
                current=target.into();continue;
            }
            if let Ok(id)=strict_oid(raw,len){
                let status=if current=="HEAD"&&steps.is_empty(){"detached"}else{"resolved"};
                steps.push(SymbolicStep{name:current.clone(),target:id.clone(),kind:"direct".into()});
                return(status.into(),id,steps);
            }return ("broken".into(),String::new(),steps);
        }
        if let Some(row)=all.get(&current){
            if row.state=="direct"{
                steps.push(SymbolicStep{name:current.clone(),target:row.oid.clone(),kind:"direct".into()});
                return ("resolved".into(),row.oid.clone(),steps);
            }
            return ("broken".into(),String::new(),steps);
        }
        return (if steps.is_empty(){"missing"}else{"dangling"}.into(),String::new(),steps);
    }
    ("depth_limit".into(),String::new(),steps)
}
fn split_expr(expr:&str)->Result<(&str,&str)>{
    if expr.is_empty()||expr.len()>256||expr.starts_with('-')||expr.chars().any(|c|c.is_control()||c.is_whitespace()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))||expr.contains("..")||expr.contains([':', '@','\\','*','?','[']) {return Err(invalid());}
    let pos=expr.find(['~','^']).unwrap_or(expr.len());let(base,suffix)=expr.split_at(pos);
    if base.is_empty(){return Err(invalid());}
    let mut rest=suffix;let mut hops=0;let mut total=0u32;
    while !rest.is_empty(){
        hops+=1;if hops>8{return Err(limited());}
        let op=rest.as_bytes()[0];if !matches!(op,b'~'|b'^'){return Err(invalid());}rest=&rest[1..];
        if op==b'^'&&rest.starts_with('{'){
            if !matches!(rest,"{commit}"|"{tree}"|"{blob}"|"{tag}"|"{object}"|"{}"){return Err(invalid());}
            break;
        }
        let n=rest.bytes().take_while(u8::is_ascii_digit).count();
        let value=if n==0{1}else{rest[..n].parse::<u32>().map_err(|_|limited())?};
        if (op==b'^'&&value>32)||(op==b'~'&&value>1000){return Err(limited());}
        total=total.checked_add(value).ok_or_else(limited)?;if total>1000{return Err(limited());}
        rest=&rest[n..];
    }Ok((base,suffix))
}
fn graph_guard(ctx:&Context,root:&cap_std::fs::Dir)->Result<()>{
    if ctx.repo.shallow||optional(root.symlink_metadata("shallow"))?.is_some(){return Err(failure(ErrorCode::Unsupported,"浅克隆无法证明完整拓扑关系"));}
    use cap_fs_ext::DirExt;
    if let Some(info)=optional(root.open_dir_nofollow("info"))?{
        crate::worktree_capture::same_volume_directory(root,&info)?;
        if optional(info.symlink_metadata("grafts"))?.is_some(){return Err(unsupported());}
    }Ok(())
}
impl Git{
    pub(super) async fn revision_context(&self,ctx:&Context,id:&str,graph:bool,cancel:&Cancel)->Result<(Snapshot,DraftConfig,cache_lease::Cache)>{
        let(root,objects)=paths(ctx,id)?;let config=Box::pin(self.draft_config(ctx,cancel)).await?;
        if !config.files_backend{return Err(unsupported());}if graph{graph_guard(ctx,&root)?;}
        let snapshot=capture(&root,cancel)?;
        let view=self.fixed_object_view(ctx,&objects,cancel).await?;
        Ok((snapshot,config,view))
    }
    pub(super) async fn revision_recheck(&self,ctx:&Context,id:&str,graph:bool,snapshot:&Snapshot,config:&DraftConfig,cancel:&Cancel)->Result<()>{
        let(again,_)=paths(ctx,id)?;if graph{graph_guard(ctx,&again)?;}
        if capture(&again,cancel)?!=*snapshot{return Err(stale());}config.recheck(cancel).await
    }
    async fn fixed_rev_parse(&self,dir:&Path,expr:&str,len:usize,cancel:&Cancel)->Result<Option<String>>{
        let args=["rev-parse","--verify","--end-of-options",expr].map(str::to_owned);
        let(code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(12),true,None,128).await?;
        if code==Some(0){Ok(Some(strict_oid(raw.strip_suffix(b"\n").ok_or_else(failed)?,len)?))}else{Ok(None)}
    }
    pub(super) async fn resolve_in(&self,dir:&Path,ctx:&Context,snapshot:&Snapshot,all:&BTreeMap<String,Ref>,q:&RevisionResolveQuery,cancel:&Cancel)->Result<RevisionResolveResult>{
        if !matches!(q.expected_type.as_str(),"commit"|"tree"|"blob"|"tag"|"object"){return Err(invalid());}
        let(base,suffix)=split_expr(&q.expression)?;
        let mut result=RevisionResolveResult{selection:Some(q.clone()),..Default::default()};
        let mut names=Vec::new();
        if base=="HEAD"{names.push("HEAD".into());}
        else if base.starts_with("refs/"){if !safe_ref(base){return Err(invalid());}if all.contains_key(base){names.push(base.to_owned());}}
        else{
            for candidate in [format!("refs/{base}"),format!("refs/heads/{base}"),format!("refs/tags/{base}"),format!("refs/remotes/{base}"),format!("refs/remotes/{base}/HEAD")]{
                if safe_ref(&candidate)&&all.contains_key(&candidate)&&!names.contains(&candidate){names.push(candidate);}
            }
        }
        let mut object_ids=Vec::new();
        if base.len()>=4&&base.len()<=ctx.oid_len&&base.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){
            // A complete object ID is an explicit object selection; a ref
            // with the same bare name must be selected by its complete path.
            if base.len()==ctx.oid_len{names.clear();object_ids.push(base.to_owned());}
            else{
                let opt=format!("--disambiguate={base}");
                let args=["rev-parse".to_owned(),opt];let(code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(12),true,None,8192).await?;
                if code!=Some(0){return Err(unsupported());}
                for row in raw.split(|b|*b==b'\n').filter(|r|!r.is_empty()){
                    if object_ids.len()>=64{return Err(limited());}object_ids.push(strict_oid(row,ctx.oid_len)?);
                }
            }
        }
        if names.len()+object_ids.len()>1{
            result.status="ambiguous".into();result.candidates=names.into_iter().map(|v|path_display(v.as_bytes())).chain(object_ids).collect();return Ok(result);
        }
        let base_id=if let Some(name)=names.first(){
            let(status,id,_)=symbolic(name,true,snapshot,all,ctx.oid_len);
            if !matches!(status.as_str(),"resolved"|"detached"){result.status=status;return Ok(result);}id
        }else if let Some(id)=object_ids.first(){id.clone()}else{result.status="missing".into();return Ok(result)};
        let Some(base_oid)=self.fixed_rev_parse(dir,&format!("{base_id}^{{object}}"),ctx.oid_len,cancel).await?else{result.status="missing".into();return Ok(result)};
        result.base_oid=base_oid.clone();
        let Some(resolved)=self.fixed_rev_parse(dir,&format!("{base_oid}{suffix}^{{object}}"),ctx.oid_len,cancel).await?else{result.status="expression_invalid".into();return Ok(result)};
        let Some(oid)=self.fixed_rev_parse(dir,&format!("{resolved}^{{{}}}",q.expected_type),ctx.oid_len,cancel).await?else{result.status="type_mismatch".into();return Ok(result)};
        result.object_type=self.immutable_object_type(dir,&oid,ctx.oid_len,cancel).await?;
        if q.expected_type!="object"&&result.object_type!=q.expected_type{return Err(unsupported());}
        result.status="resolved".into();result.oid=oid;Ok(result)
    }
    pub async fn revision_resolve(&self,ctx:&Context,q:&RevisionResolveQuery,cancel:Cancel)->Result<RevisionResolveResult>{
        let(snapshot,config,view)=self.revision_context(ctx,&q.tree_id,true,&cancel).await?;
        let all=refs(&snapshot,ctx.oid_len)?;
        let result=self.resolve_in(view.path(),ctx,&snapshot,&all,q,&cancel).await?;
        self.revision_recheck(ctx,&q.tree_id,true,&snapshot,&config,&cancel).await?;Ok(result)
    }
    pub async fn symbolic_query(&self,ctx:&Context,q:&SymbolicQuery,cancel:Cancel)->Result<SymbolicResult>{
        if q.name!="HEAD"&&!safe_ref(&q.name){return Err(invalid());}
        let(snapshot,config,view)=self.revision_context(ctx,&q.tree_id,false,&cancel).await?;
        let all=refs(&snapshot,ctx.oid_len)?;
        let(mut status,mut oid,mut steps)=symbolic(&q.name,q.recursive,&snapshot,&all,ctx.oid_len);
        let mut kind=String::new();
        if !oid.is_empty(){
            match self.immutable_object_type(view.path(),&oid,ctx.oid_len,&cancel).await{
                Ok(t)=>{kind=t;if q.name=="HEAD"&&kind!="commit"{return Err(unsupported());}},
                Err(e) if e.code==ErrorCode::GitFailed as i32=>{status="missing_object".into();oid.clear();},
                Err(e)=>return Err(e)
            }
        }
        let short_name=steps.first().filter(|s|s.kind=="symbolic").map(|s|s.target.strip_prefix("refs/heads/").or_else(||s.target.strip_prefix("refs/tags/")).unwrap_or(&s.target).to_owned()).unwrap_or_default();
        let short_name=path_display(short_name.as_bytes());
        for step in &mut steps{step.name=path_display(step.name.as_bytes());if step.kind=="symbolic"{step.target=path_display(step.target.as_bytes());}}
        self.revision_recheck(ctx,&q.tree_id,false,&snapshot,&config,&cancel).await?;
        Ok(SymbolicResult{selection:Some(q.clone()),status,oid,object_type:kind,short_name,steps})
    }
    pub async fn ref_update_review(&self,ctx:&Context,q:&RefUpdateQuery,cancel:Cancel)->Result<RefUpdateReview>{
        if !safe_ref(&q.name)||!q.name.starts_with("refs/heads/")||!is_oid(&q.expected_old,ctx.oid_len)||!is_oid(&q.target_oid,ctx.oid_len)||
            [&q.expected_old,&q.target_oid].iter().any(|s|s.bytes().all(|b|b==b'0')){return Err(invalid());}
        let(snapshot,config,view)=self.revision_context(ctx,&q.tree_id,false,&cancel).await?;
        let all=refs(&snapshot,ctx.oid_len)?;
        let (code,_)=self.run_child(self.command(Some(view.path()),&["check-ref-format".into(),q.name.clone()]),None,cancel.clone(),Duration::from_secs(12),true,None,128).await?;
        if code!=Some(0){return Err(invalid());}
        let mut result=RefUpdateReview{selection:Some(q.clone()),write_enabled:false,..Default::default()};
        let (head_state,_,chain)=symbolic("HEAD",true,&snapshot,&all,ctx.oid_len);
        let(root,_)=paths(ctx,&q.tree_id)?;
        let linked=optional(root.symlink_metadata("worktrees"))?.is_some();
        result.checked_out=chain.iter().any(|s|s.name==q.name||s.kind=="symbolic"&&s.target==q.name)&&!ctx.repo.bare;
        result.occupancy_known=!linked&&matches!(head_state.as_str(),"resolved"|"detached"|"dangling");
        result.target_exists=self.fixed_rev_parse(view.path(),&format!("{}^{{object}}",q.target_oid),ctx.oid_len,&cancel).await?.is_some();
        if result.target_exists{result.target_commit=self.immutable_object_type(view.path(),&q.target_oid,ctx.oid_len,&cancel).await?=="commit";}
        result.status=if let Some(row)=all.get(&q.name){
            if row.state!="direct"{"not_direct"}else{
                result.current_oid=row.oid.clone();result.old_matches=result.current_oid==q.expected_old;
                if !result.old_matches{"stale_old"}
                else if !result.target_commit{"invalid_target"}
                else if result.checked_out{"checked_out"}
                else if !result.occupancy_known{"occupancy_unknown"}
                else if self.immutable_object_type(view.path(),&row.oid,ctx.oid_len,&cancel).await?!="commit"{"invalid_current"}
                else{"review_ready"}
            }
        }else{"missing"}.into();
        let(root,_)=paths(ctx,&q.tree_id)?;
        if linked!=optional(root.symlink_metadata("worktrees"))?.is_some(){return Err(stale());}
        self.revision_recheck(ctx,&q.tree_id,false,&snapshot,&config,&cancel).await?;Ok(result)
    }
    pub async fn revision_range(&self,ctx:&Context,q:&RevisionRangeQuery,cancel:Cancel)->Result<RevisionRangeResult>{
        if q.offset>1000||q.limit==0||q.limit>100||q.offset>0&&(q.pinned_start.is_empty()||q.pinned_end.is_empty()){return Err(invalid());}
        let(snapshot,config,view)=self.revision_context(ctx,&q.tree_id,true,&cancel).await?;
        let all=refs(&snapshot,ctx.oid_len)?;let mut result=RevisionRangeResult{selection:Some(q.clone()),..Default::default()};
        let resolve=|expr:&str|RevisionResolveQuery{tree_id:q.tree_id.clone(),expression:expr.into(),expected_type:"commit".into()};
        let start=match self.resolve_in(view.path(),ctx,&snapshot,&all,&resolve(&q.start),&cancel).await{
            Ok(v)=>v,Err(e)if e.code==ErrorCode::InvalidRequest as i32=>RevisionResolveResult{status:"invalid".into(),..Default::default()},Err(e)=>return Err(e)};
        let end=match self.resolve_in(view.path(),ctx,&snapshot,&all,&resolve(&q.end),&cancel).await{
            Ok(v)=>v,Err(e)if e.code==ErrorCode::InvalidRequest as i32=>RevisionResolveResult{status:"invalid".into(),..Default::default()},Err(e)=>return Err(e)};
        if q.offset>0&&(start.status!="resolved"||end.status!="resolved"){return Err(stale());}
        if start.status!="resolved"{result.status="invalid_start".into();}
        else if end.status!="resolved"{result.status="invalid_end".into();}
        else{
            result.start_oid=start.oid;result.end_oid=end.oid;
            if q.offset>0&&(q.pinned_start!=result.start_oid||q.pinned_end!=result.end_oid){return Err(stale());}
            let args=["merge-base".to_owned(),result.start_oid.clone(),result.end_oid.clone()];
            let(code,_)=self.run_child(self.command(Some(view.path()),&args),None,cancel.clone(),Duration::from_secs(12),true,None,128).await?;
            if code==Some(1){result.status="unrelated".into();}
            else if code!=Some(0){return Err(unsupported());}
            else{
                let mut args=vec!["rev-list".to_owned(),"--parents".into(),"--topo-order".into(),format!("--skip={}",q.offset),format!("--max-count={}",q.limit+1)];
                if q.merges_only{args.push("--merges".into());}
                args.extend([result.end_oid.clone(),format!("^{}",result.start_oid),"--".into()]);
                let(code,raw)=self.run_child(self.command(Some(view.path()),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
                if code!=Some(0){return Err(unsupported());}
                for line in raw.split(|b|*b==b'\n').filter(|l|!l.is_empty()){
                    let ids=line.split(|b|*b==b' ').map(|id|strict_oid(id,ctx.oid_len)).collect::<Result<Vec<_>>>()?;
                    if ids.is_empty()||ids.len()>33||q.merges_only&&ids.len()<3{return Err(unsupported());}
                    if result.rows.len()>=q.limit as usize{result.more=true;break;}
                    result.rows.push(RangeCommit{oid:ids[0].clone(),parents:ids[1..].to_vec()});
                }
                result.status=if result.rows.is_empty(){"empty"}else{"ok"}.into();
                result.next_offset=q.offset+result.rows.len() as u32;
                if result.more&&result.next_offset>1000{result.more=false;result.status="bounded".into();}
            }
        }
        self.revision_recheck(ctx,&q.tree_id,true,&snapshot,&config,&cancel).await?;Ok(result)
    }
}
