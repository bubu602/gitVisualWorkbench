//! GD206 multi-step actual staged-path inventory. This is not continue
//! authority. Immutable copied Git objects/index only; never source Git.
use super::*;
use crate::pb::{RebaseStagedContinueQuery,RebaseStagedContinueReview,RebaseStagedContinuePath};
use std::collections::BTreeMap;
type Catalog=BTreeMap<Vec<u8>,(u32,String)>;
const MAX:usize=64;
fn deny()->Failure{failure(ErrorCode::Unsupported,"仅核对普通 merge 变基当前已解决的完整暂存索引；不执行实际继续")}
fn extra(ctx:&Context,c:&Cancel)->Result<Vec<Observation>>{
    let r=Reader::fixed_metadata_root(Path::new(&ctx.repo.git_dir))?;
    let names=["rebase-merge/done","rebase-merge/git-rebase-todo","rebase-merge/git-rebase-todo.backup","rebase-merge/patch","rebase-merge/message","rebase-merge/author-script","rebase-merge/autostash","MERGE_AUTOSTASH"];
    let rows=names.iter().map(|p|field(&r,p,c)).collect::<Result<Vec<_>>>()?;
    if !matches!(rows[6].body,Body::Missing)||!matches!(rows[7].body,Body::Missing)||rows[..3].iter().any(|v|bytes(v).is_err()){return Err(deny());}Ok(rows)
}
fn insert(d:&mut Catalog,p:&[u8],mode:u32,id:String,n:usize)->Result<()>{
    if d.len()>=MAX||!matches!(mode,0o100644|0o100755)||!is_oid(&id,n)||id.bytes().all(|b|b==b'0')||
        crate::backup_manifest::validate_path(p,crate::backup_manifest::Platform::Unix).is_err()||d.insert(p.to_vec(),(mode,id)).is_some(){return Err(deny());}Ok(())
}
fn rows(raw:&[u8])->Result<impl Iterator<Item=&[u8]>>{
    if raw.len()>256*1024{return Err(limited());}
    if !raw.is_empty()&&!raw.ends_with(&[0]){return Err(deny());}
    Ok(raw.strip_suffix(&[0]).unwrap_or(raw).split(|b|*b==0).filter(|r|!r.is_empty()))
}
fn tree(raw:&[u8],n:usize)->Result<Catalog>{
    let mut result=Catalog::new();for r in rows(raw)?{let(mode,id,p)=super::super::content_search::tree_entry(r,n)?;insert(&mut result,p,mode,id,n)?;}Ok(result)
}
fn index(raw:&[u8],n:usize)->Result<Catalog>{
    let mut result=Catalog::new();for r in rows(raw)?{
        let tab=r.iter().position(|b|*b==b'\t').ok_or_else(deny)?;let f=std::str::from_utf8(&r[..tab]).map_err(|_|deny())?.split_ascii_whitespace().collect::<Vec<_>>();
        if f.len()!=3||f[2]!="0"{return Err(deny());}
        let mode=u32::from_str_radix(f[0],8).map_err(|_|deny())?;insert(&mut result,&r[tab+1..],mode,f[1].to_owned(),n)?;
    }Ok(result)
}
fn compare(old:&Catalog,new:&Catalog,n:usize)->Result<(Vec<RebaseStagedContinuePath>,Vec<u8>)>{
    let mut expected=vec![];let mut paths=vec![];
    for p in old.keys().chain(new.keys()).collect::<BTreeSet<_>>(){
        let a=old.get(p);let b=new.get(p);if a==b{continue;}
        let status=match(a,b){(None,Some(_))=>"A",(Some(_),None)=>"D",(Some(_),Some(_))=>"M",_=>return Err(deny())};
        let old_mode=a.map(|x|x.0).unwrap_or(0);let new_mode=b.map(|x|x.0).unwrap_or(0);
        let zero="0".repeat(n);let old_id=a.map(|x|x.1.as_str()).unwrap_or(&zero);let new_id=b.map(|x|x.1.as_str()).unwrap_or(&zero);
        expected.extend(format!(":{old_mode:06o} {new_mode:06o} {old_id} {new_id} {status}\0").as_bytes());expected.extend(p);expected.push(0);
        paths.push(RebaseStagedContinuePath{path_key:p.to_vec(),display_path:path_display(p),old_oid:a.map(|x|x.1.clone()).unwrap_or_default(),new_oid:b.map(|x|x.1.clone()).unwrap_or_default(),old_mode,new_mode,status:status.into()});
    }
    if paths.is_empty(){return Err(deny());}Ok((paths,expected))
}
impl Git{
    pub async fn rebase_staged_continue(&self,ctx:&Context,q:&RebaseStagedContinueQuery,c:Cancel)->Result<RebaseStagedContinueReview>{
        if !q.explicitly_review_staged||!is_oid(&q.index_snapshot_id,64){return Err(deny());}
        let id=identity(ctx,&q.tree_id)?;let markers=marker(ctx,&c)?;if !markers.active||!ctx.head_ref_raw.is_empty(){return Err(deny());}
        let branch=text(&markers.rows[0])?;let pre=stable(ctx,&q.tree_id,&branch,&c)?;if pre.markers!=markers{return Err(stale());}
        let head=detached(&pre,ctx.oid_len)?;let current=oid(&markers.rows[3],ctx.oid_len)?;let orig=oid(&markers.rows[1],ctx.oid_len)?;let onto=oid(&markers.rows[2],ctx.oid_len)?;
        let step=text(&markers.rows[4])?.parse::<u32>().map_err(|_|deny())?;let total=text(&markers.rows[5])?.parse::<u32>().map_err(|_|deny())?;
        if step==0||step>total||total>100||head!=ctx.repo.head_oid||head!=q.expected_head_oid||current!=q.expected_current_oid||orig!=q.expected_original_oid||onto!=q.expected_onto_oid||step!=q.expected_step||total!=q.expected_total||
            ref_oid(&pre,&branch,ctx.oid_len)?!=orig||oid(&markers.rows[6],ctx.oid_len)?!=orig||oid(&markers.rows[7],ctx.oid_len)?!=current||super::super::private_index_ops::digest_label(Some(pre.index))!=q.index_snapshot_id{return Err(stale());}
        let seq=extra(ctx,&c)?;let physical=staged_index::capture_physical(Path::new(&ctx.repo.git_dir),None,&c)?.ok_or_else(deny)?;
        if physical.digest!=pre.index{return Err(stale());}
        let objects=super::super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?;let view=self.maintenance_copy(ctx,&q.tree_id,&objects,&c).await?;
        for v in [&head,&current,&orig,&onto]{exact_commit(self,view.path(),v,&c).await?;}
        ancestor(self,view.path(),&onto,&head,&c).await?;ancestor(self,view.path(),&current,&orig,&c).await?;
        index_check(self,ctx,view.path(),pre.index,&head,&c,false).await?;
        if !self.query(view.path(),&["ls-files","--unmerged","-z"],&c).await?.is_empty(){return Err(deny());}
        let old=tree(&self.query(view.path(),&["ls-tree","-r","-z","--full-tree",&head,"--"],&c).await?,ctx.oid_len)?;
        let new=index(&self.query(view.path(),&["ls-files","--stage","-z"],&c).await?,ctx.oid_len)?;
        let (paths,expected)=compare(&old,&new,ctx.oid_len)?;
        let actual=self.query(view.path(),&["diff-index","--cached","--raw","-z","--no-abbrev","--no-renames","--no-ext-diff","--no-textconv","--ignore-submodules=dirty",&head,"--"],&c).await?;
        if actual!=expected{return Err(stale());}
        let ids=new.values().chain(old.values()).map(|x|x.1.as_str()).collect::<BTreeSet<_>>();
        let input=ids.iter().map(|id|format!("{id}\n")).collect::<String>();let output=ids.iter().map(|id|format!("{id} blob\n")).collect::<String>();
        let(cmd,raw)=self.run_input(Some(view.path()),&["cat-file","--batch-check=%(objectname) %(objecttype)"].map(str::to_owned),Some(input.into_bytes()),c.clone()).await?;
        if cmd!=Some(0)||raw!=output.as_bytes(){return Err(deny());}
        if Sha256::digest(std::fs::read(view.path().join("index")).map_err(|_|stale())?).as_slice()!=pre.index||
            stable(ctx,&q.tree_id,&branch,&c)?!=pre||extra(ctx,&c)?!=seq||staged_index::capture_physical(Path::new(&ctx.repo.git_dir),None,&c)?.as_ref()!=Some(&physical)||
            super::super::maintenance::snapshot(ctx,&q.tree_id,&c,None)?!=objects||identity(ctx,&q.tree_id)?!=id||*c.borrow(){return Err(stale());}
        Ok(RebaseStagedContinueReview{query:Some(q.clone()),paths,remaining_after_current:total-step,source_metadata_rechecked:true,source_worktree_not_read:true,execution_allowed:false,complete_index_catalog:true})
    }
}
