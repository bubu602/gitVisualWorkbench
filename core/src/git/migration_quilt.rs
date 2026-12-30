//! GD-153: selected bounded Quilt series bytes and safe relative names,
//! actual sequential Git apply in an independent cached index. No quilt
//! script or external importer launch; no commits or source writes.
use super::*;
use super::maintenance::{snapshot,hex};
use crate::pb::{MigrationQuiltQuery,MigrationQuilt,MigrationQuiltRow};
use std::collections::{BTreeMap,BTreeSet};

fn safe_name(name:&str)->bool{
    !name.is_empty()&&name.len()<=512&&!name.starts_with('/')&&name.split('/').all(|part|
        !part.is_empty()&&!part.starts_with('.')&&!part.ends_with('.')&&!part.contains("..")&&
        part.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'.'|b'_'|b'-')))
}
fn series(raw:&[u8])->Result<Vec<(u32,String)>>{
    if raw.len()>16*1024{return Err(limited());}
    let text=std::str::from_utf8(raw).map_err(|_|unsupported())?;
    let mut rows=Vec::new();let mut seen=BTreeSet::new();
    for (i,line) in text.lines().enumerate(){
        let line=line.trim();if line.is_empty()||line.starts_with('#'){continue;}
        let cols=line.split_ascii_whitespace().collect::<Vec<_>>();
        if cols.is_empty()||cols.len()>2||cols.len()==2&&cols[1]!="-p1"||!safe_name(cols[0])||!seen.insert(cols[0]){
            return Err(failure(ErrorCode::InvalidRequest,&format!("series 第 {} 行路径、选项或重复项不安全，停止队列",i+1)));
        }
        if rows.len()>=32{return Err(limited());}
        rows.push(((i+1) as u32,cols[0].into()));
    }
    if rows.is_empty(){return Err(invalid());}Ok(rows)
}
fn patch_subject(data:&[u8])->(bool,bool,String){
    let mut subject=String::new();let mut author=false;
    for line in data.split(|b|*b==b'\n').take(100){
        if line.starts_with(b"diff --git ")||line.starts_with(b"--- "){break;}
        if let Some(raw)=line.strip_prefix(b"Subject: "){subject=display(&String::from_utf8_lossy(raw),160);}
        if let Some(raw)=line.strip_prefix(b"From: "){author=!raw.is_empty();}
    }
    (!subject.is_empty(),author,subject)
}
impl Git{
    pub async fn migration_quilt(&self,ctx:&Context,q:&MigrationQuiltQuery,cancel:Cancel)->Result<MigrationQuilt>{
        if !hex(&q.base_oid,ctx.oid_len)||q.patches.len()>32{return Err(invalid());}
        let order=series(&q.series)?;
        let mut content=BTreeMap::new();let mut size=0usize;
        for item in &q.patches{
            if !safe_name(&item.name)||content.insert(item.name.as_str(),item.data.as_slice()).is_some(){return Err(invalid());}
            size=size.checked_add(item.data.len()).ok_or_else(limited)?;
            if size>512*1024||item.data.len()>128*1024{return Err(limited());}
        }
        for (line,name) in &order{
            if !content.contains_key(name.as_str()){return Err(failure(ErrorCode::InvalidRequest,&format!("series 第 {line} 行缺少所选补丁，停止整个队列")));}
        }
        if order.len()!=content.len(){return Err(invalid());}
        let files=snapshot(ctx,&q.tree_id,&cancel,None)?;
        let scratch=self.maintenance_copy(ctx,&q.tree_id,&files,&cancel).await?;let path=scratch.path();
        self.storage_bound_objects(ctx,path,&cancel).await?;
        if self.immutable_object_type(path,&q.base_oid,ctx.oid_len,&cancel).await?!="commit"{return Err(invalid());}
        self.query(path,&["read-tree",&q.base_oid],&cancel).await?;
        let mut rows=Vec::new();let mut failed_line=0;
        for (line,name) in order{
            if *cancel.borrow(){return Err(canceled());}
            let data=content[name.as_str()];
            let (subject_present,author_present,subject)=patch_subject(data);
            let mut row=MigrationQuiltRow{line,name,subject_present,author_present,subject,..Default::default()};
            if failed_line!=0{rows.push(row);continue;}
            if data.iter().all(u8::is_ascii_whitespace){
                if q.skip_empty{row.skipped=true;}else{failed_line=line;}
                rows.push(row);continue;
            }
            for check in [true,false]{
                let mut args=vec!["apply".into(),"--cached".into(),"--whitespace=nowarn".into(),"-p1".into()];
                if check{args.push("--check".into());}
                let (code,_)=self.run_child(self.command(Some(path),&args),Some(data.to_vec()),cancel.clone(),Duration::from_secs(15),true,Some(path),OUTPUT_LIMIT).await?;
                if code!=Some(0){failed_line=line;break;}
            }
            row.checked=failed_line==0;rows.push(row);
            if failed_line==0{self.storage_bound_objects(ctx,path,&cancel).await?;}
        }
        let mut private_tree_oid=String::new();
        if failed_line==0{
            private_tree_oid=line(&self.query(path,&["write-tree"],&cancel).await?)?;
            if !hex(&private_tree_oid,ctx.oid_len){return Err(failed());}
        }
        if snapshot(ctx,&q.tree_id,&cancel,None)?!=files{return Err(failure(ErrorCode::StaleContext,"源对象变化，旧补丁队列预检失效"));}
        Ok(MigrationQuilt{tree_id:q.tree_id.clone(),base_oid:q.base_oid.clone(),skip_empty:q.skip_empty,complete:failed_line==0,rows,private_tree_oid,failed_line})
    }
}
