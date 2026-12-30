//! Direct bounded files-backend replacement inventory. Never apply a mapping.
use super::*;
use super::commit_note::{exact_if_present,optional,paths,read_plain,strict_oid};
use cap_fs_ext::DirExt;
use cap_std::fs::Dir;
use crate::pb::{ReplacementQuery,ReplacementOverview,ReplacementRow};
use std::collections::{BTreeMap,BTreeSet};

const MAX_MAPPINGS:usize=2048;
const DISPLAY:usize=100;
pub(super) fn mappings(root:&Dir,len:usize,cancel:&Cancel)->Result<BTreeMap<String,String>>{
    exact_if_present(root,"refs")?;exact_if_present(root,"packed-refs")?;
    let mut rows=BTreeMap::new();
    if let Some(raw)=read_plain(root,"packed-refs",2*1024*1024)?{
        for (i,line) in raw.split(|b|*b==b'\n').enumerate(){
            if *cancel.borrow(){return Err(canceled());}
            if i>20000{return Err(limited());}
            if line.is_empty()||line.starts_with(b"#")||line.starts_with(b"^"){continue;}
            let pos=line.iter().position(|b|*b==b' ').ok_or_else(unsupported)?;
            if let Some(name)=line[pos+1..].strip_prefix(b"refs/replace/"){
                if rows.insert(strict_oid(name,len)?,strict_oid(&line[..pos],len)?).is_some(){return Err(unsupported());}
                if rows.len()>MAX_MAPPINGS{return Err(limited());}
            }
        }
    }
    let refs=root.open_dir_nofollow("refs").map_err(|_|unsupported())?;
    exact_if_present(&refs,"replace")?;
    if let Some(dir)=optional(refs.open_dir_nofollow("replace"))?{
        for (i,ent) in dir.entries().map_err(|_|unsupported())?.enumerate(){
            if *cancel.borrow(){return Err(canceled());}
            if i>=MAX_MAPPINGS{return Err(limited());}
            let name=ent.map_err(|_|unsupported())?.file_name().into_string().map_err(|_|unsupported())?;
            let source=strict_oid(name.as_bytes(),len)?;
            let value=read_plain(&dir,&name,128)?.ok_or_else(unsupported)?;
            rows.insert(source,strict_oid(value.strip_suffix(b"\n").unwrap_or(&value),len)?);
            if rows.len()>MAX_MAPPINGS{return Err(limited());}
        }
    }
    Ok(rows)
}
impl Git{
    pub async fn replacements(&self,ctx:&Context,q:&ReplacementQuery,cancel:Cancel)->Result<ReplacementOverview>{
        let (root,objects)=paths(ctx,&q.tree_id)?;
        let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
        if !config.files_backend{return Err(unsupported());}
        let observed=mappings(&root,ctx.oid_len,&cancel)?;
        let sample=observed.iter().take(DISPLAY).collect::<Vec<_>>();
        let mut ids=BTreeSet::new();
        for &(a,b) in &sample{ids.insert(a);ids.insert(b);}
        let mut types=BTreeMap::<String,String>::new();
        if !ids.is_empty(){
            let scratch=self.fixed_object_view(ctx,&objects,&cancel).await?;
            let args=["cat-file","--batch-check=%(objectname) %(objecttype)"].map(str::to_owned);
            let input=ids.iter().map(|id|format!("{id}\n")).collect::<String>().into_bytes();
            let (status,out)=self.run_child(self.command(Some(scratch.path()),&args),Some(input),cancel.clone(),Duration::from_secs(15),true,None,32768).await?;
            if status!=Some(0){return Err(unsupported());}
            let mut lines=std::str::from_utf8(&out).map_err(|_|failed())?.strip_suffix('\n').ok_or_else(failed)?.split('\n');
            for id in ids{
                let (reported,kind)=lines.next().and_then(|s|s.split_once(' ')).ok_or_else(failed)?;
                if reported!=id||!matches!(kind,"tree"|"commit"|"blob"|"tag"|"missing"){return Err(unsupported());}
                types.insert(id.clone(),if kind=="missing"{String::new()}else{kind.into()});
            }
            if lines.next().is_some(){return Err(failed());}
        }
        let result=ReplacementOverview{tree_id:q.tree_id.clone(),total:observed.len() as u32,
            rows:sample.into_iter().map(|(a,b)|ReplacementRow{original:a.clone(),replacement:b.clone(),original_type:types[a].clone(),replacement_type:types[b].clone()}).collect()};
        let (again,obj)=paths(ctx,&q.tree_id)?;
        if objects!=obj||observed!=mappings(&again,ctx.oid_len,&cancel)?{return Err(failure(ErrorCode::StaleContext,"替换引用已变化，请重试"));}
        config.recheck(&cancel).await?;Ok(result)
    }
}
