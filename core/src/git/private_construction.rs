//! GD102–104: actual native object creation confined to a disposable private
//! object store. No source object writes, ref creation, signing or identity
//! discovery. Returned OIDs are verified simulation results, not publication.
use super::*;
use super::{commit_note::{paths,strict_oid},private_index_ops::safe_path,content_search::tree_entry};
use crate::pb::{TreeConstructQuery,TreeConstructResult,TreeMember,CommitConstructQuery,CommitConstructResult};
use std::collections::{BTreeMap,BTreeSet};

fn member_type(mode:u32)->Result<&'static str>{
    match mode{0o100644|0o100755|0o120000=>Ok("blob"),0o40000=>Ok("tree"),0o160000=>Ok("commit"),_=>Err(unsupported())}
}
impl Git{
    pub async fn tree_construct(&self,ctx:&Context,q:&TreeConstructQuery,cancel:Cancel)->Result<TreeConstructResult>{
        if q.production_write||q.allow_missing||q.members.len()>128{return Err(unsupported());}
        let(_,objects)=paths(ctx,&q.tree_id)?;let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
        let view=self.fixed_object_view(ctx,&objects,&cancel).await?;let dir=view.path();
        let mut expected=BTreeMap::new();let mut folded=BTreeSet::new();let mut input=Vec::new();let started=Instant::now();
        for row in &q.members{
            if started.elapsed()>Duration::from_secs(30){return Err(limited());}
            if *cancel.borrow(){return Err(canceled());}
            if row.name.is_empty()||row.name.len()>255||row.name.contains('/')||row.name.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')){return Err(invalid());}
            safe_path(row.name.as_bytes())?;
            let kind=member_type(row.mode)?;
            strict_oid(row.oid.as_bytes(),ctx.oid_len).map_err(|_|invalid())?;
            if self.immutable_object_type(dir,&row.oid,ctx.oid_len,&cancel).await?!=kind{return Err(unsupported());}
            if expected.insert(row.name.as_bytes().to_vec(),(row.mode,row.oid.clone())).is_some()||!folded.insert(row.name.to_lowercase()){return Err(invalid());}
            input.extend(format!("{:06o} {kind} {}\t{}",row.mode,row.oid,row.name).into_bytes());input.push(0);
        }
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
        if actual!=expected{return Err(failed());}paths(ctx,&q.tree_id)?;config.recheck(&cancel).await?;
        Ok(TreeConstructResult{tree_id:q.tree_id.clone(),tree_oid:oid,members,private_only:true})
    }
    pub async fn commit_construct(&self,ctx:&Context,q:&CommitConstructQuery,cancel:Cancel)->Result<CommitConstructResult>{
        if q.production_write||q.sign||!matches!(q.mode.as_str(),"commit"|"tag"){return Err(unsupported());}
        crate::commit_review::validate_message(&q.message)?;
        let(_,objects)=paths(ctx,&q.tree_id)?;let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
        let view=self.fixed_object_view(ctx,&objects,&cancel).await?;let dir=view.path();
        let mut result=CommitConstructResult{tree_id:q.tree_id.clone(),mode:q.mode.clone(),private_only:true,identity:"GitDock Preview (synthetic)".into(),..Default::default()};
        let (args,input,expected_headers)=if q.mode=="commit"{
            if q.parents.len()>8||q.parents.is_empty()&&!q.allow_root||!q.target_oid.is_empty()||!q.tag_name.is_empty(){return Err(invalid());}
            strict_oid(q.tree_oid.as_bytes(),ctx.oid_len).map_err(|_|invalid())?;
            if self.immutable_object_type(dir,&q.tree_oid,ctx.oid_len,&cancel).await?!="tree"{return Err(unsupported());}
            let mut args=vec!["-c".to_owned(),"commit.gpgsign=false".into(),"commit-tree".into(),q.tree_oid.clone()];
            let mut seen=HashSet::new();let mut headers=vec![format!("tree {}",q.tree_oid)];
            for parent in &q.parents{
                strict_oid(parent.as_bytes(),ctx.oid_len).map_err(|_|invalid())?;
                if !seen.insert(parent)||self.immutable_object_type(dir,parent,ctx.oid_len,&cancel).await?!="commit"{return Err(unsupported());}
                args.extend(["-p".into(),parent.clone()]);headers.push(format!("parent {parent}"));
            }
            result.tree_oid=q.tree_oid.clone();result.parents=q.parents.clone();(args,q.message.as_bytes().to_vec(),headers)
        }else{
            if !q.tree_oid.is_empty()||!q.parents.is_empty()||q.allow_root||q.tag_name.is_empty()||q.tag_name.len()>240||q.tag_name.starts_with('-')||q.tag_name.starts_with("refs/")||q.tag_name.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')){return Err(invalid());}
            strict_oid(q.target_oid.as_bytes(),ctx.oid_len).map_err(|_|invalid())?;
            let kind=self.immutable_object_type(dir,&q.target_oid,ctx.oid_len,&cancel).await?;
            let args=["check-ref-format".to_owned(),format!("refs/tags/{}",q.tag_name)];
            let(code,_)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(12),true,None,128).await?;
            if code!=Some(0){return Err(invalid());}
            let headers=vec![format!("object {}",q.target_oid),format!("type {kind}"),format!("tag {}",q.tag_name)];
            let data=format!("{}\ntagger GitDock Preview <preview@example.invalid> 946684800 +0000\n\n{}\n",headers.join("\n"),q.message.trim_end_matches('\n'));
            result.target_oid=q.target_oid.clone();result.target_type=kind;result.tag_name=q.tag_name.clone();
            (vec!["mktag".to_owned()],data.into_bytes(),headers)
        };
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
        let mut lines=raw.split(|b|*b==b'\n');for expected in expected_headers{if lines.next()!=Some(expected.as_bytes()){return Err(failed());}}
        result.oid=oid;paths(ctx,&q.tree_id)?;config.recheck(&cancel).await?;Ok(result)
    }
}
