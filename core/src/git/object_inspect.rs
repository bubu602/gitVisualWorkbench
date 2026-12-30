//! GD095 exact object inspection; no moving revision expression, external
//! filters, signature verification, source Git or working tree bytes.
use super::*;
use super::{commit_note::paths,content_search::{tree_entry,snippet}};
use crate::pb::{ObjectInspectQuery,ObjectInspectResult,ObjectInspectField};

fn field(name:&str,value:String,kind:&str,target:String)->ObjectInspectField{
    ObjectInspectField{name:name.into(),value,kind:kind.into(),target_oid:target}
}
fn safe_snippet(bytes:&[u8])->String{
    if std::str::from_utf8(bytes).is_ok_and(super::commit_note::sensitive_note){return "[敏感内容已隐藏]".into();}
    snippet(bytes).0
}
fn headers(raw:&[u8],kind:&str,len:usize)->Result<Vec<ObjectInspectField>>{
    let split=raw.windows(2).position(|w|w==b"\n\n").ok_or_else(unsupported)?;
    let mut out=Vec::new();let mut primary=false;let mut tag_type=None;
    for row in raw[..split].split(|b|*b==b'\n'){
        if let Some(id)=row.strip_prefix(if kind=="commit"{b"tree ".as_slice()}else{b"object ".as_slice()}){
            if primary{return Err(unsupported());}primary=true;
            let id=super::commit_note::strict_oid(id,len)?;
            out.push(field(if kind=="commit"{"tree"}else{"object"},id.clone(),if kind=="commit"{"tree"}else{"object"},id));
        }else if let Some(id)=row.strip_prefix(b"parent "){
            if kind!="commit"{return Err(unsupported());}let id=super::commit_note::strict_oid(id,len)?;out.push(field("parent",id.clone(),"commit",id));
        }else if let Some(t)=row.strip_prefix(b"type "){
            if kind!="tag"||tag_type.is_some(){return Err(unsupported());}
            let t=std::str::from_utf8(t).map_err(|_|unsupported())?;
            if !matches!(t,"commit"|"tag"|"blob"|"tree"){return Err(unsupported());}tag_type=Some(t.to_owned());
        }else if let Some(a)=row.strip_prefix(b"author "){
            if let Some(pos)=a.iter().position(|b|*b==b'<'){
                let name=safe_snippet(&a[..pos]);out.push(field("author",name.trim().to_owned(),"name",String::new()));
            }
        }
        if out.len()>=128{return Err(limited());}
    }
    if !primary{return Err(unsupported());}
    if kind=="tag"{let typ=tag_type.ok_or_else(unsupported)?;out[0].kind=typ;}
    let message=&raw[split+2..];let preview=safe_snippet(message);
    out.push(field("message",preview,"text",String::new()));
    Ok(out)
}
impl Git{
    async fn inspector_command(&self,dir:&Path,args:&[&str],cap:usize,cancel:&Cancel)->Result<Option<Vec<u8>>>{
        let args=args.iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let(code,data)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(15),true,None,cap).await?;
        if code==Some(0){Ok(Some(data))}else{Ok(None)}
    }
    pub async fn object_inspect(&self,ctx:&Context,q:&ObjectInspectQuery,cancel:Cancel)->Result<ObjectInspectResult>{
        if !is_oid(&q.oid,ctx.oid_len)||q.oid.bytes().all(|b|b==b'0')||q.trail.len()>12||
            q.trail.iter().any(|p|!is_oid(p,ctx.oid_len)){return Err(failure(ErrorCode::InvalidRequest,"请输入完整对象标识；不接受缩写或修订表达式"));}
        let(_,objects)=paths(ctx,&q.tree_id)?;
        let config=Box::pin(self.draft_config(ctx,&cancel)).await?;
        let view=self.fixed_object_view(ctx,&objects,&cancel).await?;let dir=view.path();
        let Some(kind)=self.inspector_command(dir,&["cat-file","-t",&q.oid],128,&cancel).await?else{return Err(failure(ErrorCode::Unsupported,"对象缺失或无法读取，请确认完整标识"));};
        let kind=line(&kind)?;if !matches!(kind.as_str(),"commit"|"tree"|"tag"|"blob"){return Err(unsupported());}
        let size=line(&self.inspector_command(dir,&["cat-file","-s",&q.oid],128,&cancel).await?.ok_or_else(failed)?)?.parse::<u64>().map_err(|_|failed())?;
        let mut result=ObjectInspectResult{selection:Some(q.clone()),kind:kind.clone(),size,..Default::default()};
        if !q.size_only{
            match kind.as_str(){
                "commit"|"tag"=>{
                    if size>128*1024{return Err(limited());}
                    let bytes=self.inspector_command(dir,&["cat-file",&kind,&q.oid],128*1024,&cancel).await?.ok_or_else(failed)?;
                    if bytes.len() as u64!=size{return Err(failed());}
                    result.fields=headers(&bytes,&kind,ctx.oid_len)?;
                    let input=result.fields.iter().filter(|f|!f.target_oid.is_empty()).map(|f|format!("{}\n",f.target_oid)).collect::<String>().into_bytes();
                    let args=["cat-file","--batch-check=%(objectname) %(objecttype)"].map(str::to_owned);
                    let(code,raw)=self.run_child(self.command(Some(dir),&args),Some(input),cancel.clone(),Duration::from_secs(15),true,None,16384).await?;
                    if code!=Some(0){return Err(unsupported());}
                    let raw=std::str::from_utf8(&raw).map_err(|_|unsupported())?.strip_suffix('\n').ok_or_else(failed)?;
                    let mut actual=raw.split('\n');
                    for row in result.fields.iter_mut().filter(|f|!f.target_oid.is_empty()){
                        let (id,kind)=actual.next().and_then(|s|s.split_once(' ')).ok_or_else(failed)?;
                        if id!=row.target_oid{return Err(failed());}
                        if kind=="missing"{row.kind="missing".into();row.target_oid.clear();}
                        else if kind!=row.kind{return Err(unsupported());}
                    }
                    if actual.next().is_some(){return Err(failed());}
                }
                "tree"=>{
                    let raw=self.inspector_command(dir,&["ls-tree","-z",&q.oid],OUTPUT_LIMIT,&cancel).await?.ok_or_else(failed)?;
                    if !raw.is_empty(){
                        let body=raw.strip_suffix(b"\0").ok_or_else(failed)?;
                        let mut names=HashSet::new();
                        for(i,row)in body.split(|b|*b==0).enumerate(){
                            if i>=256{return Err(limited());}
                            let(mode,id,key)=tree_entry(row,ctx.oid_len)?;
                            if key.contains(&b'/')||!names.insert(key){return Err(unsupported());}
                            let typ=match mode{0o40000=>"tree",0o160000=>"gitlink",_=>"blob"};
                            let target=if typ=="gitlink"{String::new()}else{id.clone()};
                            result.fields.push(field(&path_display(key),format!("{mode:06o} {id}"),typ,target));
                        }
                    }
                }
                "blob"=>{
                    if size>64*1024{result.fields.push(field("content","[对象内容超过预览预算；仅显示大小]".into(),"unavailable",String::new()));}
                    else{
                        let bytes=self.inspector_command(dir,&["cat-file","blob",&q.oid],64*1024,&cancel).await?.ok_or_else(failed)?;
                        if bytes.len() as u64!=size{return Err(failed());}
                        let preview=safe_snippet(&bytes);result.fields.push(field("content",preview,"text",String::new()));
                    }
                }
                _=>unreachable!()
            }
        }
        paths(ctx,&q.tree_id)?;config.recheck(&cancel).await?;Ok(result)
    }
}
