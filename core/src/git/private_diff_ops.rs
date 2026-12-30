//! GD107–109: bounded typed diff metadata and selected safe patch previews
//! in private immutable object/index views; never read worktree contents.
use super::*;
use super::{commit_note::{strict_oid,sensitive_note},private_index_ops::{safe_path,digest_label},content_search::literal_os_path};
use crate::pb::{TreeIndexDiffQuery,TreeIndexDiffResult,ObjectDiffRow,ObjectPairDiffQuery,ObjectPairDiffResult,ObjectPair,ObjectPairRow};
use std::collections::BTreeMap;

fn safe_patch(raw:&[u8])->String{
    let Ok(s)=std::str::from_utf8(raw)else{return "[非 UTF-8 或二进制差异未展示]".into()};
    if sensitive_note(s)||s.chars().any(|c|c.is_control()&&!matches!(c,'\n'|'\r'|'\t')||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')){
        return "[敏感或不安全差异已隐藏]".into();
    }s.to_string()
}
fn pair_records(raw:&[u8],len:usize)->std::result::Result<Vec<ObjectPair>,(u32,u32)>{
    let mut remaining=raw;let mut rows=Vec::new();let mut offset=0usize;
    while !remaining.is_empty(){
        let err=(rows.len() as u32+1,offset as u32);
        if rows.len()>=8{return Err(err);}
        let split=remaining.iter().position(|b|*b==0).ok_or(err)?;
        let header=std::str::from_utf8(&remaining[..split]).map_err(|_|err)?;
        let fields=header.split_ascii_whitespace().collect::<Vec<_>>();
        if fields.len()!=5||fields[0]!=":100644"||fields[1]!="100644"||fields[4]!="M"{return Err(err);}
        let old_oid=strict_oid(fields[2].as_bytes(),len).map_err(|_|err)?;
        let new_oid=strict_oid(fields[3].as_bytes(),len).map_err(|_|err)?;
        let path=&remaining[split+1..];let end=path.iter().position(|b|*b==0).ok_or(err)?;
        let key=&path[..end];safe_path(key).map_err(|_|err)?;
        rows.push(ObjectPair{old_oid,new_oid,path_key:key.to_vec()});
        let consumed=split+1+end+1;remaining=&remaining[consumed..];offset+=consumed;
    }
    if rows.is_empty(){return Err((1,0));}Ok(rows)
}
impl Git{
    async fn valid_diff_tree(&self,dir:&Path,id:&str,len:usize,cancel:&Cancel)->Result<bool>{
        if !is_oid(id,len){return Ok(false);}
        match self.immutable_object_type(dir,id,len,cancel).await{
            Ok(kind)=>Ok(kind=="tree"),
            Err(e)if matches!(e.code,x if x==ErrorCode::GitFailed as i32||x==ErrorCode::InvalidRequest as i32)=>Ok(false),
            Err(e)=>Err(e)
        }
    }
    async fn tree_diff_call(&self,dir:&Path,index:bool,left:&str,right:&str,format:&str,ignore_space:bool,path:&[u8],cap:usize,cancel:&Cancel)->Result<Vec<u8>>{
        let mut args=vec!["--literal-pathspecs".to_owned(),if index{"diff"}else{"diff-tree"}.into()];
        if index{args.push("--cached".into());args.push("--ita-invisible-in-index".into());}else{args.push("-r".into());}
        args.extend([format,"--no-abbrev","--no-renames","--no-ext-diff","--no-textconv","--no-color","--ignore-submodules=dirty"].map(str::to_owned));
        if format!="--patch"{args.push("-z".into());}
        if ignore_space{args.push("--ignore-all-space".into());}
        args.push(left.into());if !index{args.push(right.into());}args.push("--".into());
        let mut command=self.command(Some(dir),&args);
        command.env("GIT_DIR",history_index::git_path(dir)?).env("GIT_INDEX_FILE",history_index::git_path(&dir.join("index"))?);
        if !path.is_empty(){command.arg(literal_os_path(path)?);}
        let(code,raw)=self.run_child(command,None,cancel.clone(),Duration::from_secs(15),true,None,cap).await?;
        if code!=Some(0){return Err(unsupported());}Ok(raw)
    }
    pub async fn tree_index_diff(&self,ctx:&Context,q:&TreeIndexDiffQuery,cancel:Cancel)->Result<TreeIndexDiffResult>{
        let index=q.mode=="index";if !index&&q.mode!="tree"{return Err(invalid());}
        if !q.path_key.is_empty(){safe_path(&q.path_key)?;}
        let(view,config,digest)=self.private_index_context(ctx,&q.tree_id,index,&cancel).await?;let dir=view.path();
        let snapshot=digest_label(digest);
        if index&&!q.expected_snapshot.is_empty()&&q.expected_snapshot!=snapshot{return Err(failure(ErrorCode::StaleContext,"实际索引快照已变化"));}
        let mut result=TreeIndexDiffResult{selection:Some(q.clone()),snapshot_id:snapshot,..Default::default()};
        if index{
            if digest.is_none(){result.status="index_absent".into();self.private_index_recheck(ctx,&q.tree_id,&config,index,digest,&cancel).await?;return Ok(result);}
            let rows=self.index_rows(dir,ctx.oid_len,&cancel).await?;
            result.conflicts=rows.into_iter().filter(|r|r.stages.iter().any(|s|s.stage!=0)).map(|r|r.display_path).collect();
            if !result.conflicts.is_empty(){result.status="conflict".into();self.private_index_recheck(ctx,&q.tree_id,&config,index,digest,&cancel).await?;return Ok(result);}
        }
        let left=if index&&ctx.repo.head_oid.is_empty()&&(q.left_tree.is_empty()||q.left_tree=="HEAD"){
            let args=["mktree".to_owned()];let(code,raw)=self.run_child(self.command(Some(dir),&args),Some(Vec::new()),cancel.clone(),Duration::from_secs(12),true,None,128).await?;
            if code!=Some(0){return Err(failed());}strict_oid(raw.strip_suffix(b"\n").ok_or_else(failed)?,ctx.oid_len)?
        }else if index&&q.left_tree=="HEAD"{
            let expr=format!("{}^{{tree}}",ctx.repo.head_oid);
            let args=["rev-parse".to_owned(),"--verify".into(),expr];
            let(code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(12),true,None,128).await?;
            if code!=Some(0){return Err(unsupported());}strict_oid(raw.strip_suffix(b"\n").ok_or_else(failed)?,ctx.oid_len)?
        }else{
            if !self.valid_diff_tree(dir,&q.left_tree,ctx.oid_len,&cancel).await?{result.status="invalid_left".into();self.private_index_recheck(ctx,&q.tree_id,&config,index,digest,&cancel).await?;return Ok(result);}
            q.left_tree.clone()
        };
        result.left_tree=left.clone();
        if !index{
            if !self.valid_diff_tree(dir,&q.right_tree,ctx.oid_len,&cancel).await?{result.status="invalid_right".into();self.private_index_recheck(ctx,&q.tree_id,&config,index,digest,&cancel).await?;return Ok(result);}
            result.right_tree=q.right_tree.clone();
        }
        let raw=self.tree_diff_call(dir,index,&left,&q.right_tree,"--raw",q.ignore_space,b"",OUTPUT_LIMIT,&cancel).await?;
        let changes=parse_staged(&raw,ctx.oid_len)?;
        if changes.len()>256{return Err(limited());}
        let raw_stats=self.tree_diff_call(dir,index,&left,&q.right_tree,"--numstat",q.ignore_space,b"",OUTPUT_LIMIT,&cancel).await?;
        let mut stats=BTreeMap::new();for stat in parse_stats(&raw_stats)?{if stats.insert(stat.path_key.clone(),stat).is_some(){return Err(failed());}}
        for change in changes{
            safe_path(&change.path_key)?;
            let stat=stats.remove(&change.path_key);result.rows.push(ObjectDiffRow{change:Some(change),stat});
        }
        if !stats.is_empty(){return Err(unsupported());}
        if !q.path_key.is_empty(){
            if !result.rows.iter().any(|row|row.change.as_ref().is_some_and(|c|c.path_key==q.path_key)){return Err(invalid());}
            let patch=self.tree_diff_call(dir,index,&left,&q.right_tree,"--patch",q.ignore_space,&q.path_key,65536,&cancel).await?;
            result.patch=safe_patch(&patch);
        }
        result.status=if result.rows.is_empty(){"empty"}else{"ok"}.into();
        self.private_index_recheck(ctx,&q.tree_id,&config,index,digest,&cancel).await?;Ok(result)
    }
    pub async fn object_pair_diff(&self,ctx:&Context,q:&ObjectPairDiffQuery,cancel:Cancel)->Result<ObjectPairDiffResult>{
        let(view,config,_)=self.private_index_context(ctx,&q.tree_id,false,&cancel).await?;let dir=view.path();
        let mut result=ObjectPairDiffResult{tree_id:q.tree_id.clone(),..Default::default()};
        let pairs=if !q.input_blob_oid.is_empty(){
            if !q.pairs.is_empty(){return Err(invalid());}
            let bytes=self.read_presentation_blob(dir,&q.input_blob_oid,ctx.oid_len,65536,&cancel).await?;
            match pair_records(&bytes,ctx.oid_len){Ok(v)=>v,Err((row,offset))=>{result.status="invalid_record".into();result.failed_pair=row;result.failed_offset=offset;return Ok(result);}}
        }else{if q.pairs.is_empty()||q.pairs.len()>8{return Err(invalid());}q.pairs.clone()};
        // Prevalidate every pair before executing any comparison.
        for(i,p)in pairs.iter().enumerate(){
            if safe_path(&p.path_key).is_err()||strict_oid(p.old_oid.as_bytes(),ctx.oid_len).is_err()||strict_oid(p.new_oid.as_bytes(),ctx.oid_len).is_err(){
                result.status="invalid_record".into();result.failed_pair=(i+1)as u32;return Ok(result);
            }
            for id in [&p.old_oid,&p.new_oid]{
                if self.immutable_object_type(dir,id,ctx.oid_len,&cancel).await?!="blob"{return Err(unsupported());}
            }
        }
        let started=Instant::now();
        for (i,pair)in pairs.into_iter().enumerate(){
            if started.elapsed()>Duration::from_secs(30){return Err(limited());}
            let mut input=format!(":100644 100644 {} {} M\0",pair.old_oid,pair.new_oid).into_bytes();input.extend_from_slice(&pair.path_key);input.push(0);
            let args=["diff-pairs","-z","--numstat","--no-ext-diff","--no-textconv","--no-color"].map(str::to_owned);
            let(code,raw)=self.run_child(self.command(Some(dir),&args),Some(input.clone()),cancel.clone(),Duration::from_secs(12),true,None,16384).await?;
            if code!=Some(0){result.rows.clear();result.status="native_unavailable_or_failed".into();return Ok(result);}
            let stats=parse_stats(&raw)?;
            if stats.len()>1||stats.first().is_some_and(|s|s.path_key!=pair.path_key){return Err(failed());}
            let display_path=path_display(&pair.path_key);let mut row=ObjectPairRow{pair:Some(pair),display_path,line:(i+1)as u32,stat:stats.into_iter().next(),..Default::default()};
            if q.include_patch{
                let args=["diff-pairs","-z","--patch","--no-ext-diff","--no-textconv","--no-color"].map(str::to_owned);
                let(code,patch)=self.run_child(self.command(Some(dir),&args),Some(input),cancel.clone(),Duration::from_secs(12),true,None,32768).await?;
                if code!=Some(0){return Err(unsupported());}row.patch=safe_patch(&patch);
            }
            result.rows.push(row);
        }
        result.status="ok".into();self.private_index_recheck(ctx,&q.tree_id,&config,false,None,&cancel).await?;Ok(result)
    }
}
