//! GD034 actual local index and worktree attribute observation. Native
//! check-attr evaluates independent copies; never executes an attribute driver.
use super::super::*;
use super::parse_attributes;
use super::super::commit_ignore::live::{self as rules,Bound,RuleKind};
use crate::{pb::{LiveAttributesQuery,LiveAttributesResult,LiveAttributeValue,LiveAttributeRule},worktree_capture::{Reader,EntryKind}};
use std::collections::BTreeMap;
const FIXED:[&str;9]=["diff","text","binary","filter","merge","eol","working-tree-encoding","ident","crlf"];
const RULE_CAP:usize=64*1024;

fn row_blob(raw:&[u8],path:&str,len:usize)->Result<Option<String>>{
    if !rules::tracked(raw,path,len)?{return Ok(None);}
    for row in raw.split(|b|*b==0){
        let Some(tab)=row.iter().position(|b|*b==b'\t')else{continue;};
        if &row[tab+1..]==path.as_bytes(){
            let fields=row[..tab].split(|b|*b==b' ').collect::<Vec<_>>();
            return Ok(Some(super::super::commit_note::strict_oid(fields[1],len)?));
        }
    }
    Err(failed())
}
fn proof(path:&str,layer:&str,raw:Option<&[u8]>,blob:Option<&str>)->Result<LiveAttributeRule>{
    let mut p=LiveAttributeRule{path:path.into(),layer:layer.into(),present:raw.is_some(),staged_blob_oid:blob.unwrap_or("").into(),..Default::default()};
    if let Some(bytes)=raw{
        if bytes.len()>RULE_CAP||bytes.contains(&0){return Err(unsupported());}
        p.raw_sha256=format!("{:x}",Sha256::digest(bytes));
        for (i,line) in bytes.split(|b|*b==b'\n').enumerate(){
            if i>=32{p.lines_truncated=true;break;}
            let text=std::str::from_utf8(line).ok();
            let masked=text.is_none_or(super::super::commit_note::sensitive_note);
            let (value,_)=if masked{("[敏感或非文本内容已隐藏]".into(),true)}else{super::super::content_search::snippet(line)};
            let (line,truncated)=if value.chars().count()>160{(value.chars().take(160).collect::<String>(),true)}else{(value,false)};
            p.lines_truncated|=truncated;p.redacted_lines.push(format!("{}: {}",i+1,line));
        }
    }Ok(p)
}
fn merge_rows(all:&[u8],fixed:&[u8],path:&[u8])->Result<(Vec<LiveAttributeValue>,u32)>{
    let a=parse_attributes(all,path)?;let f=parse_attributes(fixed,path)?;
    let count=a.len() as u32;
    let mut values=BTreeMap::new();
    for row in a{
        let state=if row.masked{"masked"}else{match row.value.as_str(){"set"=>"native_set_token","unset"=>"native_unset_token",_=>"value"}};
        let mapped=LiveAttributeValue{name:row.name.clone(),value:row.value,native_state:state.into(),masked:row.masked};
        if values.insert(row.name,mapped).is_some(){return Err(failed());}
    }
    if f.len()!=FIXED.len(){return Err(failed());}
    for row in f{
        if !FIXED.contains(&row.name.as_str()){return Err(failed());}
        if let Some(old)=values.get(&row.name){if old.value!=row.value||old.masked!=row.masked{return Err(failed());}}
        else{
            // --all omits unspecified attrs, while explicitly named native
            // lookup returns "unspecified". Literal values matching special
            // native tokens are never silently interpreted as booleans.
            if row.masked||row.value!="unspecified"{return Err(failed());}
            values.insert(row.name.clone(),LiveAttributeValue{name:row.name,value:row.value,native_state:"unspecified".into(),masked:false});
        }
    }
    Ok((values.into_values().collect(),count))
}
impl Git{
    async fn native_live_attrs(&self,dir:&Path,work:&Path,path:&str,cached:bool,c:&Cancel)->Result<(Vec<LiveAttributeValue>,u32)>{
        let ga=format!("--git-dir={}",crate::history_index::git_path(dir)?);let wa=format!("--work-tree={}",crate::history_index::git_path(work)?);
        let mut base=vec![ga.as_str(),wa.as_str(),"-c","core.bare=false","-c","core.ignorecase=false","check-attr"];
        if cached{base.push("--cached");}
        let mut input=path.as_bytes().to_vec();input.push(0);
        let mut a=base.clone();a.extend(["--all","-z","--stdin"]);
        let (code,all)=self.run_child(self.command(Some(work),&a.into_iter().map(str::to_owned).collect::<Vec<_>>()),Some(input.clone()),c.clone(),Duration::from_secs(15),true,Some(dir),65536).await?;
        if code!=Some(0){return Err(unsupported());}
        base.extend(["-z","--stdin"]);base.extend(FIXED);
        let(code,fixed)=self.run_child(self.command(Some(work),&base.into_iter().map(str::to_owned).collect::<Vec<_>>()),Some(input),c.clone(),Duration::from_secs(15),true,Some(dir),65536).await?;
        if code!=Some(0){return Err(unsupported());}
        merge_rows(&all,&fixed,path.as_bytes())
    }
    pub async fn live_attributes(&self,ctx:&Context,q:&LiveAttributesQuery,c:Cancel)->Result<LiveAttributesResult>{
        let b=Bound::capture_scope(ctx,&q.tree_id,&q.path,q.explicitly_local_rules_only,RuleKind::Attributes,!q.staged_only,&c)?;
        Box::pin(self.live_ignore_config(ctx,&b,&c)).await?;
        let files=super::super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?;
        let cache=Box::pin(self.maintenance_copy(ctx,&q.tree_id,&files,&c)).await?;let dir=cache.path();
        self.storage_bound_objects(ctx,dir,&c).await?;
        let work=dir.join("attribute-worktree");std::fs::create_dir(&work).map_err(|_|failed())?;
        if let Some(raw)=rules::content(&b.index){rules::write_new(&dir.join("index"),raw)?;}
        if let Some(raw)=rules::content(&b.local){rules::write_new(&dir.join("info/attributes"),raw)?;}
        for(name,o)in &b.rules{if let Some(raw)=rules::content(o){rules::write_new(&work.join(name),raw)?;}}
        let leaf=work.join(&q.path);std::fs::create_dir_all(leaf.parent().ok_or_else(failed)?).map_err(|_|failed())?;
        if b.target.kind==EntryKind::Regular&&!leaf.exists(){rules::write_new(&leaf,b"")?;}
        let ga=format!("--git-dir={}",crate::history_index::git_path(dir)?);let wa=format!("--work-tree={}",crate::history_index::git_path(&work)?);
        let rows=self.query(&work,&[&ga,&wa,"-c","core.bare=false","ls-files","--stage","--sparse","-z"],&c).await?;
        let tracked=rules::tracked(&rows,&q.path,ctx.oid_len)?;
        let mut sources=Vec::new();let mut total=0usize;
        for name in rules::rule_names(&q.path,RuleKind::Attributes){
            let oid=row_blob(&rows,&name,ctx.oid_len)?;
            let raw=if let Some(id)=&oid{
                if self.immutable_object_type(dir,id,ctx.oid_len,&c).await?!="blob"{return Err(unsupported());}
                let size=line(&self.query(dir,&["cat-file","-s",id],&c).await?)?.parse::<usize>().map_err(|_|failed())?;
                if size>RULE_CAP{return Err(limited());}
                let raw=self.query(dir,&["cat-file","blob",id],&c).await?;
                if raw.len()!=size{return Err(failed());}
                let(code,hash)=self.run_input(Some(dir),&["hash-object".into(),"-t".into(),"blob".into(),"--stdin".into()],Some(raw.clone()),c.clone()).await?;
                if code!=Some(0)||line(&hash)?!=*id{return Err(failed());}
                total=total.checked_add(raw.len()).ok_or_else(limited)?;if total>256*1024{return Err(limited());}Some(raw)
            }else{None};
            sources.push(proof(&name,"index",raw.as_deref(),oid.as_deref())?);
            if !q.staged_only{
                let live=b.rules.get(&name).ok_or_else(failed)?;
                sources.push(proof(&name,"worktree",rules::content(live),None)?);
            }
        }
        sources.push(proof(".git/info/attributes","local",rules::content(&b.local),None)?);
        let(staged,staged_specified)=Box::pin(self.native_live_attrs(dir,&work,&q.path,true,&c)).await?;
        let(working,working_specified)=if q.staged_only{(Vec::new(),0)}else{Box::pin(self.native_live_attrs(dir,&work,&q.path,false,&c)).await?};
        let private=Reader::fixed_metadata_root(dir)?;let index=private.capture(b"index",&c)?;
        if rules::content(&index)!=rules::content(&b.index)||super::super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?!=files{return Err(failure(ErrorCode::StaleContext,"属性来源对象或索引变化；请重新查询"));}
        b.recheck_scope(ctx,&q.tree_id,&q.path,&c)?;
        Ok(LiveAttributesResult{selection:Some(q.clone()),head_oid:ctx.repo.head_oid.clone(),unborn:ctx.repo.head_oid.is_empty(),index_present:rules::content(&b.index).is_some(),raw_index_sha256:rules::content(&b.index).map(|raw|format!("{:x}",Sha256::digest(raw))).unwrap_or_default(),tracked,target_present:b.target.kind==EntryKind::Regular,staged,working,staged_specified,working_specified,rule_sources:sources,external_rules_excluded:true,source_unchanged:true,worktree_checked:!q.staged_only})
    }
}
