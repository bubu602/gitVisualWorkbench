//! GD102–104: actual native object creation confined to a disposable private
//! object store. No source object writes, ref creation, signing or identity
//! discovery. Returned OIDs are verified simulation results, not publication.
use super::*;
use super::{commit_note::{paths,strict_oid},private_index_ops::safe_path,content_search::tree_entry};
use crate::pb::{TreeConstructQuery,TreeConstructResult,TreeMember,TreeConstructIssue,CommitConstructQuery,CommitConstructResult};
use std::collections::{BTreeMap,BTreeSet};

fn member_type(mode:u32)->Result<&'static str>{
    match mode{0o100644|0o100755|0o120000=>Ok("blob"),0o40000=>Ok("tree"),0o160000=>Ok("commit"),_=>Err(unsupported())}
}
impl Git{
    pub async fn tree_construct(&self,ctx:&Context,q:&TreeConstructQuery,cancel:Cancel)->Result<TreeConstructResult>{
        if q.production_write||q.allow_missing||q.members.len()>128{return Err(unsupported());}
        let(_,objects)=paths(ctx,&q.tree_id)?;let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
        let view=self.fixed_object_view(ctx,&objects,&cancel).await?;let dir=view.path();
        let mut expected=BTreeMap::new();let mut folded=BTreeSet::new();let mut input=Vec::new();let started=Instant::now();let mut issues=Vec::new();
        let identity=repository_identity(&ctx.repo)?;
        if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"仓库身份已变化"));}
        for (i,row) in q.members.iter().enumerate(){
            if started.elapsed()>Duration::from_secs(30){return Err(limited());}
            if *cancel.borrow(){return Err(canceled());}
            let issue=|reason:&str,expected_type:&str,actual_type:&str|TreeConstructIssue{row:(i+1) as u32,reason:reason.into(),expected_type:expected_type.into(),actual_type:actual_type.into()};
            if row.name.is_empty()||row.name.len()>255||row.name.contains('/')||row.name.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))||safe_path(row.name.as_bytes()).is_err(){issues.push(issue("invalid_name","",""));continue;}
            let Ok(kind)=member_type(row.mode)else{issues.push(issue("invalid_mode","",""));continue;};
            if strict_oid(row.oid.as_bytes(),ctx.oid_len).is_err(){issues.push(issue("invalid_oid",kind,""));continue;}
            let actual=self.immutable_object_type(dir,&row.oid,ctx.oid_len,&cancel).await?;
            if actual!=kind{issues.push(issue("type_mismatch",kind,&actual));continue;}
            if expected.contains_key(row.name.as_bytes())||!folded.insert(row.name.to_lowercase()){issues.push(issue("duplicate_name","",""));continue;}
            expected.insert(row.name.as_bytes().to_vec(),(row.mode,row.oid.clone()));
            input.extend(format!("{:06o} {kind} {}\t{}",row.mode,row.oid,row.name).into_bytes());input.push(0);
        }
        if !issues.is_empty(){paths(ctx,&q.tree_id)?;config.recheck(&cancel).await?;if repository_identity(&ctx.repo)?!=identity{return Err(failure(ErrorCode::StaleContext,"仓库身份已变化"));}return Ok(TreeConstructResult{tree_id:q.tree_id.clone(),private_only:true,issues,..Default::default()});}
        let args=["mktree","-z"].map(str::to_owned);
        let(code,raw)=self.run_child(self.command(Some(dir),&args),Some(input),cancel.clone(),Duration::from_secs(15),true,None,128).await?;
        if code!=Some(0){return Err(unsupported());}
        let oid=strict_oid(raw.strip_suffix(b"\n").ok_or_else(failed)?,ctx.oid_len)?;
        if self.immutable_object_type(dir,&oid,ctx.oid_len,&cancel).await?!="tree"{return Err(failed());}
        let args=["ls-tree","-z",&oid].map(str::to_owned);
        let(code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let mut members=Vec::new();let mut actual=BTreeMap::new();
        if !raw.is_empty(){
            let body=raw.strip_suffix(b"\0").ok_or_else(failed)?;
            for row in body.split(|b|*b==0){
                let(mode,id,name)=tree_entry(row,ctx.oid_len)?;
                if actual.insert(name.to_vec(),(mode,id.clone())).is_some(){return Err(failed());}
                members.push(TreeMember{name:std::str::from_utf8(name).map_err(|_|failed())?.into(),mode,oid:id});
            }
        }
        if actual!=expected{return Err(failed());}
        let args=["cat-file","tree",&oid].map(str::to_owned);
        let(code,bytes)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(12),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let args=["hash-object","-t","tree","--stdin"].map(str::to_owned);
        let(code,raw)=self.run_child(self.command(Some(dir),&args),Some(bytes),cancel.clone(),Duration::from_secs(12),true,None,128).await?;
        if code!=Some(0)||strict_oid(raw.strip_suffix(b"\n").ok_or_else(failed)?,ctx.oid_len)?!=oid{return Err(failed());}
        paths(ctx,&q.tree_id)?;config.recheck(&cancel).await?;
        if repository_identity(&ctx.repo)?!=identity{return Err(failure(ErrorCode::StaleContext,"仓库身份已变化"));}
        Ok(TreeConstructResult{tree_id:q.tree_id.clone(),tree_oid:oid,members,private_only:true,object_readback_verified:true,..Default::default()})
    }
    pub async fn commit_construct(&self,ctx:&Context,q:&CommitConstructQuery,cancel:Cancel)->Result<CommitConstructResult>{
        if q.production_write||!matches!(q.mode.as_str(),"commit"|"tag"){return Err(unsupported());}
        if q.sign{return Err(failure(ErrorCode::Unsupported,"此私有对象预览不执行签名，未生成对象或进入引用更新"));}
        if q.from_private_index{
            if q.mode!="commit"||q.expected_index_snapshot.len()!=64||!q.expected_index_snapshot.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(invalid());}
        }else if !q.expected_index_snapshot.is_empty(){return Err(invalid());}
        crate::commit_review::validate_message(&q.message)?;
        let preview=if q.from_private_index{
            let proof=ctx.private_tree_preview.lock().map_err(|_|failed())?.clone().ok_or_else(||failure(ErrorCode::StaleContext,"请先生成私有暂存树"))?;
            if proof.tree_id!=q.tree_id||proof.tree_oid!=q.tree_oid||ctx.opened_identity!=Some(proof.repository)
                ||super::private_index_ops::digest_label(Some(proof.physical.digest))!=q.expected_index_snapshot
                ||self.physical_index_preview(ctx,&cancel).await?.as_ref()!=Some(&proof.physical){
                return Err(failure(ErrorCode::StaleContext,"原暂存树或物理索引快照已变化"));
            }
            Some(proof)
        }else{None};
        let (view,config,index_digest)=if q.from_private_index{
            // GD101's private tree object is deliberately not published or
            // retained in a shared object database. Re-create the exact
            // object from the same captured staged source, and compare both
            // the full index snapshot hash and native tree OID.
            let (view,config,copied_physical)=self.private_index_context_physical(ctx,&q.tree_id,true,&cancel).await?;
            let digest=copied_physical.as_ref().map(|p|p.digest);
            if copied_physical.as_ref()!=preview.as_ref().map(|p|&p.physical)||digest.is_none()||super::private_index_ops::digest_label(digest)!=q.expected_index_snapshot{return Err(failure(ErrorCode::StaleContext,"原暂存快照已变化；请重新生成私有树"));}
            strict_oid(q.tree_oid.as_bytes(),ctx.oid_len).map_err(|_|invalid())?;
            let (state,_,tree)=self.write_private_index_tree(view.path(),ctx.oid_len,&cancel).await?;
            if state!="private_tree"{return Err(unsupported());}
            if tree!=q.tree_oid{return Err(failure(ErrorCode::StaleContext,"原暂存树标识不一致；请重新生成私有树"));}
            (view,config,digest)
        }else{
            let(_,objects)=paths(ctx,&q.tree_id)?;let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
            (self.fixed_object_view(ctx,&objects,&cancel).await?,config,None)
        };
        let dir=view.path();
        let identity=repository_identity(&ctx.repo)?;if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"仓库身份已变化"));}
        let mut result=CommitConstructResult{tree_id:q.tree_id.clone(),mode:q.mode.clone(),private_only:true,identity:"GitDock Preview (synthetic)".into(),..Default::default()};
        let (args,input,expected_headers)=if q.mode=="commit"{
            if q.parents.len()>8||q.parents.is_empty()&&!q.allow_root||!q.target_oid.is_empty()||!q.tag_name.is_empty()||!q.expected_target_type.is_empty(){return Err(failure(ErrorCode::InvalidRequest,"父提交清单或根提交选择无效"));}
            strict_oid(q.tree_oid.as_bytes(),ctx.oid_len).map_err(|_|invalid())?;
            if self.immutable_object_type(dir,&q.tree_oid,ctx.oid_len,&cancel).await?!="tree"{return Err(failure(ErrorCode::Unsupported,"树标识必须指向实际 tree 对象"));}
            let mut args=vec!["-c".to_owned(),"commit.gpgsign=false".into(),"commit-tree".into(),q.tree_oid.clone()];
            let mut seen=HashSet::new();let mut headers=vec![format!("tree {}",q.tree_oid)];
            for (i,parent) in q.parents.iter().enumerate(){
                let invalid_parent=||failure(ErrorCode::InvalidRequest,&format!("第 {} 个父提交：标识无效、重复或实际类型不是 commit",i+1));
                strict_oid(parent.as_bytes(),ctx.oid_len).map_err(|_|invalid_parent())?;
                if !seen.insert(parent)||self.immutable_object_type(dir,parent,ctx.oid_len,&cancel).await?!="commit"{return Err(invalid_parent());}
                args.extend(["-p".into(),parent.clone()]);headers.push(format!("parent {parent}"));
            }
            result.tree_oid=q.tree_oid.clone();result.parents=q.parents.clone();(args,q.message.as_bytes().to_vec(),headers)
        }else{
            if !q.tree_oid.is_empty()||!q.parents.is_empty()||q.allow_root||q.tag_name.is_empty()||q.tag_name.len()>240||q.tag_name.starts_with('-')||q.tag_name.starts_with("refs/")||q.tag_name.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')){return Err(failure(ErrorCode::InvalidRequest,"标签名称或对象字段无效"));}
            strict_oid(q.target_oid.as_bytes(),ctx.oid_len).map_err(|_|failure(ErrorCode::InvalidRequest,"目标对象完整标识无效"))?;
            if !matches!(q.expected_target_type.as_str(),""|"commit"|"tree"|"blob"|"tag"){return Err(failure(ErrorCode::InvalidRequest,"目标类型选择无效"));}
            let kind=self.immutable_object_type(dir,&q.target_oid,ctx.oid_len,&cancel).await?;
            if !q.expected_target_type.is_empty()&&q.expected_target_type!=kind{return Err(failure(ErrorCode::InvalidRequest,"目标对象实际类型与所选类型不符"));}
            let args=["check-ref-format".to_owned(),format!("refs/tags/{}",q.tag_name)];
            let(code,_)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(12),true,None,128).await?;
            if code!=Some(0){return Err(failure(ErrorCode::InvalidRequest,"标签名称未通过严格引用格式检查"));}
            let headers=vec![format!("object {}",q.target_oid),format!("type {kind}"),format!("tag {}",q.tag_name)];
            let data=format!("{}\ntagger GitDock Preview <preview@example.invalid> 946684800 +0000\n\n{}\n",headers.join("\n"),q.message.trim_end_matches('\n'));
            result.target_oid=q.target_oid.clone();result.target_type=kind;result.tag_name=q.tag_name.clone();
            (vec!["mktag".to_owned()],data.into_bytes(),headers)
        };
        let expected=if q.mode=="commit"{
            let mut bytes=expected_headers.join("\n").into_bytes();
            bytes.extend_from_slice(b"\nauthor GitDock Preview <preview@example.invalid> 946684800 +0000\ncommitter GitDock Preview <preview@example.invalid> 946684800 +0000\n\n");
            bytes.extend_from_slice(q.message.as_bytes());bytes
        }else{input.clone()};
        let mut command=self.command(Some(dir),&args);
        command.env("GIT_AUTHOR_NAME","GitDock Preview").env("GIT_AUTHOR_EMAIL","preview@example.invalid")
            .env("GIT_COMMITTER_NAME","GitDock Preview").env("GIT_COMMITTER_EMAIL","preview@example.invalid")
            .env("GIT_AUTHOR_DATE","2000-01-01T00:00:00+0000").env("GIT_COMMITTER_DATE","2000-01-01T00:00:00+0000");
        let(code,raw)=self.run_child(command,Some(input),cancel.clone(),Duration::from_secs(15),true,None,128).await?;
        if code!=Some(0){return Err(unsupported());}
        let oid=strict_oid(raw.strip_suffix(b"\n").ok_or_else(failed)?,ctx.oid_len)?;
        if self.immutable_object_type(dir,&oid,ctx.oid_len,&cancel).await?!=q.mode{return Err(failed());}
        let args=["cat-file",&q.mode,&oid].map(str::to_owned);
        let(code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(15),true,None,16384).await?;
        if code!=Some(0){return Err(failed());}
        if raw!=expected{return Err(failed());}
        result.raw_sha256=format!("{:x}",Sha256::digest(&raw));
        let args=["hash-object","-t",&q.mode,"--stdin"].map(str::to_owned);
        let(code,verified)=self.run_child(self.command(Some(dir),&args),Some(raw),cancel.clone(),Duration::from_secs(12),true,None,128).await?;
        if code!=Some(0)||strict_oid(verified.strip_suffix(b"\n").ok_or_else(failed)?,ctx.oid_len)?!=oid{return Err(failed());}
        if q.from_private_index{
            self.private_index_recheck(ctx,&q.tree_id,&config,true,index_digest,&cancel).await?;
            if self.physical_index_preview(ctx,&cancel).await?.as_ref()!=preview.as_ref().map(|p|&p.physical)
                ||*ctx.private_tree_preview.lock().map_err(|_|failed())?!=preview{
                return Err(failure(ErrorCode::StaleContext,"原暂存树或物理索引快照已变化"));
            }
        }else{paths(ctx,&q.tree_id)?;config.recheck(&cancel).await?;}
        if repository_identity(&ctx.repo)?!=identity{return Err(failure(ErrorCode::StaleContext,"仓库身份已变化"));}
        result.oid=oid;result.object_readback_verified=true;Ok(result)
    }
}
