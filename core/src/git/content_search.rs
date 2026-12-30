//! Bounded, literal immutable-commit search and exact source-line context.
//! All content queries use a private bare object view, never the user's
//! working tree or live index. No external text conversion or network.
use super::*;
use crate::pb::{CommitContentHit,CommitContentSearch,CommitContentSearchQuery,
    CommitFileContext,CommitFileContextQuery,CommitSourceLine,CommitTreeQuery,CommitTreePage,CommitTreeEntry,CommitBlameQuery,CommitBlame,CommitBlameBlock};
use std::collections::HashMap;
use crate::commit_review::{self,ContentHint};

const MAX_HITS:usize=100;
const MAX_SOURCE_BYTES:usize=128*1024;
const MAX_SOURCE_LINES:usize=65_536;

pub(super) fn valid_path(path:&[u8])->bool{
    !path.is_empty()&&path.len()<=4096&&!path.contains(&0)&&
        path.split(|b|*b==b'/').all(|p|!p.is_empty()&&p!=b"."&&p!=b"..")
}
pub(super) fn literal_os_path(path:&[u8])->Result<std::ffi::OsString>{
    if !valid_path(path){return Err(invalid());}
    #[cfg(unix)]{use std::os::unix::ffi::OsStringExt;Ok(std::ffi::OsString::from_vec(path.to_vec()))}
    #[cfg(not(unix))]{Ok(std::ffi::OsString::from(std::str::from_utf8(path).map_err(|_|unsupported())?))}
}
fn take_until(data:&[u8],separator:u8)->Result<(&[u8],&[u8])>{
    let n=data.iter().position(|b|*b==separator).ok_or_else(failed)?;Ok((&data[..n],&data[n+1..]))
}
pub(super) fn snippet(bytes:&[u8])->(String,bool){
    if bytes.len()>MAX_SOURCE_BYTES{return ("[行过长，未读取显示]".into(),true);}
    match commit_review::content_hint(bytes){
        ContentHint::Suspect=>("[敏感内容已隐藏]".into(),true),
        ContentHint::Unchecked=>("[非 UTF-8 或二进制内容未展示]".into(),true),
        ContentHint::Clear=>{
            let value=display(&String::from_utf8_lossy(bytes.strip_suffix(b"\r").unwrap_or(bytes)),512);
            let masked=value=="[敏感内容已隐藏]";(value,masked)
        }
    }
}
fn parse_hits(mut data:&[u8],oid:&str)->Result<(Vec<CommitContentHit>,bool)>{
    let prefix=format!("{oid}:");let mut hits=Vec::new();let mut seen=HashSet::new();let mut truncated=false;
    while !data.is_empty(){
        let (target,rest)=take_until(data,0)?;
        let path=target.strip_prefix(prefix.as_bytes()).ok_or_else(failed)?;
        if !valid_path(path){return Err(failed());}
        let (number,rest)=take_until(rest,0)?;
        if number.is_empty()||number.len()>10||!number.iter().all(u8::is_ascii_digit){return Err(failed());}
        let line=std::str::from_utf8(number).map_err(|_|failed())?.parse::<u32>().map_err(|_|failed())?;
        if line==0{return Err(failed());}
        let (body,rest)=take_until(rest,b'\n')?;data=rest;
        if body.contains(&0){return Err(unsupported());}
        // Retain at most 100 exact keys and rows; the subprocess output has
        // a separate 512 KiB limit so even non-retained matches are bounded.
        if hits.len()>=MAX_HITS{truncated=true;continue;}
        if !seen.insert((path.to_vec(),line)){return Err(failed());}
        let (shown,_)=snippet(body);
        hits.push(CommitContentHit{path_key:path.to_vec(),display_path:path_display(path),line,snippet:shown});
    }
    Ok((hits,truncated))
}
// Validate the ls-tree type against the mode instead of treating arbitrary
// names as a filesystem path. Symlinks/gitlinks are metadata-only.
pub(super) fn tree_entry(row:&[u8],oid_len:usize)->Result<(u32,String,&[u8])>{
    let (header,key)=take_until(row,b'\t')?;
    if !valid_path(key){return Err(failed());}
    let header=std::str::from_utf8(header).map_err(|_|failed())?;
    let fields:Vec<_>=header.split_whitespace().collect();
    if fields.len()!=3||!is_oid(fields[2],oid_len){return Err(failed());}
    let mode=match (fields[0],fields[1]){
        ("040000","tree")=>0o040000,("100644","blob")=>0o100644,("100755","blob")=>0o100755,
        ("120000","blob")=>0o120000,("160000","commit")=>0o160000,_=>return Err(unsupported())
    };
    Ok((mode,fields[2].into(),key))
}
const TREE_PAGE:usize=100;
const TREE_ENTRIES_MAX:usize=10_000;
fn tree_page(data:&[u8],dir:&[u8],oid_len:usize,offset:usize)->Result<(Vec<CommitTreeEntry>,u32)>{
    if data.is_empty(){return if offset==0{Ok((vec![],0))}else{Err(invalid())};}
    let body=data.strip_suffix(&[0]).ok_or_else(failed)?;
    let mut keys=HashSet::new();let mut rows=Vec::new();let mut count=0usize;
    for row in body.split(|b|*b==0){
        let (mode,oid,name)=tree_entry(row,oid_len)?;
        if name.contains(&b'/')||!keys.insert(name){return Err(failed());}
        let mut path=dir.to_vec();if !path.is_empty(){path.push(b'/');}path.extend_from_slice(name);
        if !valid_path(&path){return Err(limited());}
        if count>=offset&&rows.len()<TREE_PAGE{
            rows.push(CommitTreeEntry{path_key:path.clone(),display_path:path_display(&path),oid,mode});
        }
        count+=1;
        if count>TREE_ENTRIES_MAX{return Err(limited());}
    }
    if offset>=count{return Err(invalid());}
    Ok((rows,count as u32))
}
pub(super) fn path_blob(data:&[u8],path:&[u8],oid_len:usize)->Result<(u32,String)>{
    let row=data.strip_suffix(&[0]).ok_or_else(unsupported)?;
    if row.contains(&0){return Err(failed());}
    let (header,key)=take_until(row,b'\t')?;
    if key!=path{return Err(failure(ErrorCode::StaleContext,"文件路径与固定提交对象不一致"));}
    let header=std::str::from_utf8(header).map_err(|_|failed())?;
    let fields:Vec<_>=header.split_whitespace().collect();
    if fields.len()!=3||fields[1]!="blob"||!is_oid(fields[2],oid_len){return Err(unsupported());}
    let mode=match fields[0]{"100644"=>0o100644,"100755"=>0o100755,_=>return Err(unsupported())};
    Ok((mode,fields[2].into()))
}

// No source text or email is returned by incremental attribution. Metadata
// tags appear only once per origin in normal output. Blocks arrive out of
// order; validate exact nonoverlapping coverage before exposing any row.
const BLAME_LINE_MAX:u32=101;
#[derive(Clone,PartialEq,Eq)]
struct AttributionMeta{author:String,time:i64,summary:String,previous:Option<(String,Vec<u8>)>}
fn blame_path(raw:&[u8])->Result<Vec<u8>>{
    if !raw.starts_with(b"\""){if !valid_path(raw){return Err(failed());}return Ok(raw.to_vec());}
    let body=raw.strip_prefix(b"\"").and_then(|s|s.strip_suffix(b"\"")).ok_or_else(failed)?;let mut out=vec![];let mut i=0;
    while i<body.len(){let b=body[i];i+=1;if b!=b'\\'{out.push(b);continue;}let c=*body.get(i).ok_or_else(failed)?;i+=1;let v=match c{b'a'=>7,b'b'=>8,b'f'=>12,b'n'=>10,b'r'=>13,b't'=>9,b'v'=>11,b'\\'=>92,b'\"'=>34,b'0'..=b'3'=>{let e=body.get(i..i+2).ok_or_else(failed)?;if !e.iter().all(|b|matches!(b,b'0'..=b'7')){return Err(failed());}i+=2;(c-b'0')*64+(e[0]-b'0')*8+(e[1]-b'0')},_=>return Err(failed())};out.push(v);}
    if !valid_path(&out){return Err(failed());}Ok(out)
}
fn parse_blame(data:&[u8],oid_len:usize,start:u32,end:u32)->Result<Vec<CommitBlameBlock>>{
    let body=data.strip_suffix(b"\n").ok_or_else(failed)?;
    let mut input=body.split(|b|*b==b'\n');
    let mut meta=HashMap::<String,AttributionMeta>::new();let mut blocks=Vec::new();
    while let Some(header)=input.next(){
        let header=std::str::from_utf8(header).map_err(|_|failed())?;
        let parts=header.split_ascii_whitespace().collect::<Vec<_>>();
        if parts.len()!=4||!is_oid(parts[0],oid_len)||parts[0].bytes().all(|b|b==b'0'){return Err(failed());}
        let positive=|value:&str|->Result<u32>{
            if value.is_empty()||value.len()>10||!value.bytes().all(|b|b.is_ascii_digit()){return Err(failed());}
            let n=value.parse::<u32>().map_err(|_|failed())?;if n==0{return Err(failed());}Ok(n)
        };
        let origin=positive(parts[1])?;let first=positive(parts[2])?;let count=positive(parts[3])?;
        let last=first.checked_add(count-1).ok_or_else(failed)?;
        if first<start||last>end||origin.checked_add(count-1).is_none()||count>BLAME_LINE_MAX||blocks.len()>=BLAME_LINE_MAX as usize{return Err(failed());}
        let mut author=None;let mut time=None;let mut summary=None;let mut previous=None;
        let origin_path=loop{
            let line=input.next().ok_or_else(failed)?;
            if let Some(path)=line.strip_prefix(b"filename "){break blame_path(path)?;}
            if let Some(value)=line.strip_prefix(b"author "){
                if author.is_some(){return Err(failed());}
                author=Some(display(&String::from_utf8_lossy(value),128));
            }else if let Some(value)=line.strip_prefix(b"author-time "){
                if time.is_some(){return Err(failed());}
                let t=std::str::from_utf8(value).map_err(|_|failed())?.parse::<i64>().map_err(|_|failed())?;
                // Keep dates within Qt's ISO display calendar (year 1-9999).
                if !(-62_135_596_800..=253_402_300_799).contains(&t){return Err(unsupported());}
                time=Some(t);
            }else if let Some(value)=line.strip_prefix(b"summary "){
                if summary.is_some(){return Err(failed());}
                summary=Some(display(&String::from_utf8_lossy(value),256));
            }else if let Some(value)=line.strip_prefix(b"previous "){
                let (id,path)=take_until(value,b' ')?;let id=std::str::from_utf8(id).map_err(|_|failed())?;if !is_oid(id,oid_len)||previous.is_some(){return Err(failed());}previous=Some((id.into(),blame_path(path)?));
            }else if [b"author-mail ".as_slice(),b"author-tz ",b"committer ",b"committer-mail ",b"committer-time ",b"committer-tz "]
                .iter().any(|prefix|line.starts_with(prefix)){
                // Discard addresses, original filename, and committer details.
            }else{
                // A boundary despite --root, unknown tag, or broken frame
                // cannot be asserted as complete history attribution.
                return Err(unsupported());
            }
        };
        let known=match (author,time,summary){
            (Some(author),Some(time),Some(summary))=>{
                let value=AttributionMeta{author,time,summary,previous};
                if let Some(prior)=meta.get(parts[0]){if prior!=&value{return Err(failed());}}
                meta.insert(parts[0].into(),value.clone());value
            },
            (None,None,None)=>{let v=meta.get(parts[0]).cloned().ok_or_else(failed)?;if previous.is_some()&&previous!=v.previous{return Err(failed());}v},
            _=>return Err(failed()),
        };
        blocks.push(CommitBlameBlock{first_line:first,line_count:count,original_line:origin,origin_oid:parts[0].into(),
            author:known.author,authored_at:known.time,summary:known.summary,origin_path_key:origin_path,previous:known.previous.map(|(oid,path_key)|crate::pb::PreviousBlameSource{oid,path_key,..Default::default()})});
    }
    blocks.sort_by_key(|b|b.first_line);
    let mut next=start;
    for block in &blocks{if block.first_line!=next{return Err(failed());}next=next.checked_add(block.line_count).ok_or_else(failed)?;}
    if next!=end.checked_add(1).ok_or_else(failed)?{return Err(failed());}
    Ok(blocks)
}

impl Git{
    pub async fn commit_tree(&self,ctx:&Context,q:&CommitTreeQuery,cancel:Cancel)->Result<CommitTreePage>{
        if (!q.directory.is_empty()&&!valid_path(&q.directory))||q.offset as usize>=TREE_ENTRIES_MAX||q.offset as usize%TREE_PAGE!=0||
            (!q.expected_directory_oid.is_empty()&&(q.directory.is_empty()||!is_oid(&q.expected_directory_oid,ctx.oid_len)||q.expected_directory_oid.bytes().all(|b|b==b'0')||!is_oid(&q.oid,ctx.oid_len)||q.oid.bytes().all(|b|b==b'0'))){return Err(invalid());}
        let stale=||failure(ErrorCode::StaleContext,"选定目录对象或仓库已变化，请重新选择");
        if ctx.repo.tree_id!=q.tree_id{return Err(stale());}
        let selected=!q.expected_directory_oid.is_empty();
        let identity=if selected{
            let identity=preview_context_identity(ctx)?;
            if ctx.opened_identity!=Some(identity){return Err(stale());}
            super::fixed_graph::graph_layout(ctx)?;Some(identity)
        }else{None};
        let cfg=if selected{Some(Box::pin(self.draft_config(ctx,&cancel)).await?)}else{None};
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if !selected{self.revision(ctx,&q.oid,&cancel).await?;}
        let scratch=self.private_object_view(ctx,&cancel).await?;
        if selected&&line(&self.query(scratch.path(),&["cat-file","-t",&q.oid],&cancel).await?)?!="commit"{return Err(unsupported());}
        let tree=if q.directory.is_empty(){q.oid.clone()}else{
            let args=["--literal-pathspecs","ls-tree","-z","--full-tree",&q.oid,"--"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
            let mut command=self.command(Some(scratch.path()),&args);command.arg(literal_os_path(&q.directory)?);
            let (code,raw)=self.run_child(command,None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
            if code!=Some(0){return Err(failed());}
            if raw.is_empty()&&selected{return Err(stale());}
            let row=raw.strip_suffix(&[0]).ok_or_else(unsupported)?;
            if row.contains(&0){return Err(failed());}
            let (mode,oid,key)=tree_entry(row,ctx.oid_len)?;
            if key!=q.directory||mode!=0o040000{return Err(unsupported());}
            if selected&&oid!=q.expected_directory_oid{return Err(stale());}
            oid
        };
        // A selected tree may be referenced by its parent while the actual
        // object is absent. Classify only Git's exact batch-check receipt,
        // never infer absence from ls-tree failure or an empty row list.
        let missing=if selected{
            let (code,meta)=self.run_input(Some(scratch.path()),&["cat-file".into(),"--batch-check=%(objecttype) %(objectsize)".into()],Some(format!("{tree}\n").into_bytes()),cancel.clone()).await?;
            if code!=Some(0){return Err(failed());}
            let meta=line(&meta)?;
            if meta==format!("{tree} missing"){true}else{
                meta.strip_prefix("tree ").and_then(|v|v.parse::<u64>().ok()).ok_or_else(unsupported)?;
                false
            }
        }else{false};
        let (entries,total)=if missing{
            if q.offset!=0{return Err(invalid());}
            (vec![],0)
        }else{
            let args=["ls-tree","-z","--full-tree",&tree,"--"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
            let (code,raw)=self.run_child(self.command(Some(scratch.path()),&args),None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
            if code!=Some(0){return Err(failed());}
            tree_page(&raw,&q.directory,ctx.oid_len,q.offset as usize)?
        };
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if let Some(cfg)=cfg{cfg.recheck(&cancel).await?;super::fixed_graph::graph_layout(ctx)?;
            if Some(preview_context_identity(ctx)?)!=identity{return Err(stale());}
        }
        if *cancel.borrow(){return Err(canceled());}
        Ok(CommitTreePage{tree_id:q.tree_id.clone(),oid:q.oid.clone(),directory:q.directory.clone(),
            display_directory:if q.directory.is_empty(){"/".into()}else{path_display(&q.directory)},offset:q.offset,total,entries,
            directory_oid:if q.directory.is_empty(){String::new()}else{tree},missing_directory:missing})
    }
    pub async fn commit_content_search(&self,ctx:&Context,q:&CommitContentSearchQuery,cancel:Cancel)->Result<CommitContentSearch>{
        if !q.path.is_empty()&&!valid_path(&q.path){return Err(invalid());}
        if q.literal.trim().is_empty()||q.literal.len()>256||q.literal.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')){return Err(invalid());}
        if ctx.repo.tree_id!=q.tree_id{return Err(failure(ErrorCode::StaleContext,"工作树已切换"));}
        super::fixed_graph::graph_layout(ctx)?;let cfg=Box::pin(self.draft_config(ctx,&cancel)).await?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        self.revision(ctx,&q.oid,&cancel).await?;
        let scratch=self.private_object_view(ctx,&cancel).await?;
        if q.regex{
            // Validate Git's actual POSIX ERE using a generated empty tree
            // owned by this private lease, independent of source contents.
            let (code,raw)=Box::pin(self.run_child(self.command(Some(scratch.path()),&["mktree".to_owned()]),Some(vec![]),cancel.clone(),Duration::from_secs(5),true,None,256)).await?;
            if code!=Some(0){return Err(failed());}let empty=line(&raw)?;if !is_oid(&empty,ctx.oid_len){return Err(failed());}
            let args=["grep","--quiet","--extended-regexp","-e",&q.literal,&empty,"--"].map(str::to_owned);
            let (code,_)=Box::pin(self.run_child(self.command(Some(scratch.path()),&args),None,cancel.clone(),Duration::from_secs(5),true,None,256)).await?;
            if code==Some(128){return Err(failure(ErrorCode::InvalidRequest,"正则表达式无效"));}if code!=Some(1){return Err(failed());}
        }
        let mut options=vec!["--literal-pathspecs","grep","--no-textconv","--no-recurse-submodules","-I","-n","-z",if q.regex{"--extended-regexp"}else{"--fixed-strings"}];
        if !q.case_sensitive{options.push("--ignore-case");}
        options.extend(["--no-color","--no-heading","--no-break","--full-name","--threads=1","--max-count=101","-e",&q.literal,&q.oid,"--"]);
        let args=options.iter().map(|s|s.to_string()).collect::<Vec<_>>();let mut cmd=self.command(Some(scratch.path()),&args);
        if !q.path.is_empty(){cmd.arg(literal_os_path(&q.path)?);}
        let (code,raw)=self.run_child(cmd,None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        let (hits,truncated)=match code{Some(0)=>parse_hits(&raw,&q.oid)?,Some(1) if raw.is_empty()=>(vec![],false),_=>return Err(failed())};
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        cfg.recheck(&cancel).await?;super::fixed_graph::graph_layout(ctx)?;
        Ok(CommitContentSearch{tree_id:q.tree_id.clone(),oid:q.oid.clone(),hits,truncated,query:Some(q.clone())})
    }
    async fn committed_text(&self,private:&Path,commit:&str,path:&[u8],oid_len:usize,cancel:&Cancel)->Result<Vec<u8>>{
        let args=["--literal-pathspecs","ls-tree","-z","--full-tree",commit,"--"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let mut command=self.command(Some(private),&args);command.arg(literal_os_path(path)?);
        let (code,raw)=self.run_child(command,None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let (mode,oid)=path_blob(&raw,path,oid_len)?;
        let selection::Blob::Regular{bytes,..}=self.preview_blob_bounded(private,mode,&oid,MAX_SOURCE_BYTES,cancel).await? else{return Err(unsupported())};
        if commit_review::content_hint(&bytes)==ContentHint::Unchecked{
            return Err(failure(ErrorCode::Unsupported,"该文件不是有界 UTF-8 文本，未展示内容"));
        }
        Ok(bytes)
    }
    // Metadata-only: do not expose blob bytes or run blame. The actual
    // selected commit tree and exact object size/hash define the range.
    pub async fn commit_line_scope(&self,ctx:&Context,q:&crate::pb::CommitLineScopeQuery,cancel:Cancel)->Result<crate::pb::CommitLineScope>{
        use crate::pb::CommitLineScope;
        if !valid_path(&q.path_key)||!is_oid(&q.oid,ctx.oid_len)||
            (!q.expected_blob_oid.is_empty()&&!is_oid(&q.expected_blob_oid,ctx.oid_len)){return Err(invalid());}
        let stale=||failure(ErrorCode::StaleContext,"选定仓库、路径或对象已变化，请重新选择");
        if ctx.repo.tree_id!=q.tree_id{return Err(stale());}
        let identity=preview_context_identity(ctx)?;
        if ctx.opened_identity!=Some(identity){return Err(stale());}
        super::fixed_graph::graph_layout(ctx)?;let cfg=Box::pin(self.draft_config(ctx,&cancel)).await?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        let shallow=boolean(&self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],&cancel).await?)?;
        if shallow!=ctx.repo.shallow{return Err(stale());}
        let scratch=self.private_object_view(ctx,&cancel).await?;let private=scratch.path();
        if line(&self.query(private,&["cat-file","-t",&q.oid],&cancel).await?)?!="commit"{return Err(unsupported());}
        let args=["--literal-pathspecs","ls-tree","-z","--full-tree",&q.oid,"--"].map(str::to_owned);
        let mut command=self.command(Some(private),&args);command.arg(literal_os_path(&q.path_key)?);
        let (code,raw)=self.run_child(command,None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let mut result=CommitLineScope{query:Some(q.clone()),display_path:path_display(&q.path_key),history_not_shallow:!shallow,..Default::default()};
        if raw.is_empty(){
            if !q.expected_blob_oid.is_empty(){return Err(stale());}
            result.status="missing_path".into();
        }else{
            let (mode,oid,path)=tree_entry(raw.strip_suffix(b"\0").ok_or_else(failed)?,ctx.oid_len)?;
            if path!=q.path_key||(!q.expected_blob_oid.is_empty()&&q.expected_blob_oid!=oid){return Err(stale());}
            result.mode=mode;result.blob_oid=oid.clone();
            if !matches!(mode,0o100644|0o100755){result.status="unsupported_entry".into();}
            else{
                let (code,meta)=self.run_input(Some(private),&["cat-file".into(),"--batch-check=%(objecttype) %(objectsize)".into()],Some(format!("{oid}\n").into_bytes()),cancel.clone()).await?;
                if code!=Some(0){return Err(failed());}
                let meta=line(&meta)?;
                if meta==format!("{oid} missing"){result.status="missing_object".into();}
                else{
                    let size=meta.strip_prefix("blob ").and_then(|v|v.parse::<u64>().ok()).ok_or_else(unsupported)?;
                    result.byte_size=size;
                    if size>MAX_SOURCE_BYTES as u64{result.status="limited".into();}
                    else{
                        let selection::Blob::Regular{bytes,..}=Box::pin(self.preview_blob_bounded(private,mode,&oid,MAX_SOURCE_BYTES,&cancel)).await?else{return Err(failed());};
                        if bytes.len() as u64!=size{return Err(stale());}
                        result.bytes_verified=true;
                        if bytes.is_empty(){result.status="empty".into();}
                        else if commit_review::content_hint(&bytes)==ContentHint::Unchecked{result.status="binary".into();}
                        else{
                            let count=bytes.strip_suffix(b"\n").unwrap_or(&bytes).split(|b|*b==b'\n').count();
                            if count>MAX_SOURCE_LINES{result.status="limited".into();}
                            else{result.status="text".into();result.total_lines=count as u32;}
                        }
                    }
                }
            }
        }
        self.check_context(ctx,&q.tree_id,&cancel).await?;cfg.recheck(&cancel).await?;super::fixed_graph::graph_layout(ctx)?;
        if preview_context_identity(ctx)?!=identity||boolean(&self.query(&ctx.cwd,&["rev-parse","--is-shallow-repository"],&cancel).await?)?!=shallow{return Err(stale());}
        if *cancel.borrow(){return Err(canceled());}
        Ok(result)
    }
    pub async fn commit_blame(&self,ctx:&Context,q:&CommitBlameQuery,cancel:Cancel)->Result<CommitBlame>{
        if q.start_line==0||q.end_line<q.start_line||q.end_line>MAX_SOURCE_LINES as u32||
            q.end_line-q.start_line+1>BLAME_LINE_MAX||!valid_path(&q.path_key){return Err(invalid());}
        if ctx.repo.tree_id!=q.tree_id{return Err(failure(ErrorCode::StaleContext,"工作树已切换"));}
        let identity=preview_context_identity(ctx)?;if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"行范围仓库已改变，请重新选择"));}
        super::fixed_graph::graph_layout(ctx)?;let cfg=Box::pin(self.draft_config(ctx,&cancel)).await?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;self.graph_shallow_guard(ctx,&cancel).await?;
        if ctx.repo.shallow{return Err(failure(ErrorCode::Unsupported,"浅克隆历史不完整，暂不提供行归属")); }
        self.revision(ctx,&q.oid,&cancel).await?;
        let scratch=self.private_object_view(ctx,&cancel).await?;
        let bytes=self.committed_text(scratch.path(),&q.oid,&q.path_key,ctx.oid_len,&cancel).await?;
        let body=bytes.strip_suffix(b"\n").unwrap_or(&bytes);
        let total=if bytes.is_empty(){0}else{body.split(|b|*b==b'\n').count()};
        if total>MAX_SOURCE_LINES{return Err(limited());}
        if q.end_line as usize>total{return Err(failure(ErrorCode::StaleContext,"固定文件中没有指定行号"));}
        let range=format!("{},{}",q.start_line,q.end_line);
        let mut args=vec!["--literal-pathspecs","blame","--incremental","--no-progress","--root","--no-textconv"];if q.ignore_whitespace{args.push("-w");}args.extend(["-L",&range,&q.oid,"--"]);let args=args.iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let mut command=self.command(Some(scratch.path()),&args);command.arg(literal_os_path(&q.path_key)?);
        let (code,raw)=self.run_child(command,None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let mut blocks=parse_blame(&raw,ctx.oid_len,q.start_line,q.end_line)?;
        let mut budget=16;let deadline=Instant::now()+Duration::from_secs(15);
        for block in &mut blocks{
            let Some(mut prior)=block.previous.take()else{continue;};
            if budget==0||Instant::now()>=deadline{continue;}budget-=1;
            let parents=line(&self.query(scratch.path(),&["rev-list","--parents","-1",&block.origin_oid,"--"],&cancel).await?)?;
            if !parents.split_ascii_whitespace().skip(1).any(|id|id==prior.oid){return Err(failed());}
            let text=match Box::pin(self.committed_text(scratch.path(),&prior.oid,&prior.path_key,ctx.oid_len,&cancel)).await{
                Ok(v)=>v,Err(f) if f.code==ErrorCode::Unsupported as i32||f.code==ErrorCode::ResourceLimit as i32=>continue,Err(e)=>return Err(e)};
            if text.is_empty(){continue;}
            let all=text.strip_suffix(b"\n").unwrap_or(&text).split(|b|*b==b'\n').collect::<Vec<_>>();
            if all.len()>MAX_SOURCE_LINES{continue;}
            let anchor=(block.original_line as usize).min(all.len());prior.anchor_line=anchor as u32;prior.display_path=path_display(&prior.path_key);
            let masked=commit_review::content_hint(&text)==ContentHint::Suspect;
            for line in anchor.saturating_sub(3).max(1)..=(anchor+3).min(all.len()){
                let (text,masked)=if masked{("[敏感内容已隐藏]".into(),true)}else{snippet(all[line-1])};prior.lines.push(CommitSourceLine{line:line as u32,text,masked});
            }
            block.previous=Some(prior);
        }
        let suspect=commit_review::content_hint(&bytes)==ContentHint::Suspect;
        let source_lines=body.split(|b|*b==b'\n').enumerate().filter(|(i,_)|*i+1>=q.start_line as usize&&*i+1<=q.end_line as usize)
          .map(|(i,b)|{let (text,masked)=if suspect{("[敏感内容已隐藏]".into(),true)}else{snippet(b)};CommitSourceLine{line:(i+1) as u32,text,masked}}).collect();
        self.graph_shallow_guard(ctx,&cancel).await?;self.check_context(ctx,&q.tree_id,&cancel).await?;cfg.recheck(&cancel).await?;super::fixed_graph::graph_layout(ctx)?;
        if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"行归属仓库已改变，请重新选择"));}
        Ok(CommitBlame{tree_id:q.tree_id.clone(),oid:q.oid.clone(),path_key:q.path_key.clone(),display_path:path_display(&q.path_key),
            start_line:q.start_line,end_line:q.end_line,blocks,source_lines,ignore_whitespace:q.ignore_whitespace})
    }
    pub async fn commit_file_context(&self,ctx:&Context,q:&CommitFileContextQuery,cancel:Cancel)->Result<CommitFileContext>{
        if q.center_line==0||q.radius==0||q.radius>50||!valid_path(&q.path_key){return Err(invalid());}
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        self.revision(ctx,&q.oid,&cancel).await?;
        let scratch=self.private_object_view(ctx,&cancel).await?;
        let bytes=self.committed_text(scratch.path(),&q.oid,&q.path_key,ctx.oid_len,&cancel).await?;
        let hint=commit_review::content_hint(&bytes);
        let body=bytes.strip_suffix(b"\n").unwrap_or(&bytes);
        let all:Vec<_>=if bytes.is_empty(){vec![]}else{body.split(|b|*b==b'\n').collect()};
        if all.len()>MAX_SOURCE_LINES{return Err(limited());}
        let total_lines=all.len() as u32;
        if total_lines==0&&q.center_line==1{
            self.check_context(ctx,&q.tree_id,&cancel).await?;
            return Ok(CommitFileContext{tree_id:q.tree_id.clone(),oid:q.oid.clone(),path_key:q.path_key.clone(),display_path:path_display(&q.path_key),center_line:1,total_lines:0,lines:vec![]});
        }
        if q.center_line>total_lines{return Err(failure(ErrorCode::StaleContext,"固定文件中没有指定行号"));}
        let start=q.center_line.saturating_sub(q.radius).max(1);let end=(q.center_line+q.radius).min(total_lines);
        let mut lines=Vec::new();
        for line in start..=end{
            let (text,masked)=if hint==ContentHint::Suspect{("[敏感内容已隐藏]".into(),true)}else{snippet(all[line as usize-1])};
            lines.push(CommitSourceLine{line,text,masked});
        }
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        Ok(CommitFileContext{tree_id:q.tree_id.clone(),oid:q.oid.clone(),path_key:q.path_key.clone(),display_path:path_display(&q.path_key),center_line:q.center_line,total_lines,lines})
    }
}

#[cfg(test)]
mod blame_tests{
    use super::*;
    #[test]
    fn incremental_blame_fail_closed_on_overlap_gap_unknown_origin_and_boundary(){
        let a="a".repeat(40);let b="b".repeat(40);
        let meta="author Example\nauthor-mail <private@example.invalid>\nauthor-time 42\nsummary fixture\nfilename file.txt\n";
        let valid=format!("{b} 2 2 1\n{meta}{a} 1 1 1\n{meta}{a} 3 3 1\nfilename file.txt\n");
        let blocks=parse_blame(valid.as_bytes(),40,1,3).unwrap();
        assert_eq!(blocks.iter().map(|x|x.first_line).collect::<Vec<_>>(),vec![1,2,3]);
        assert_eq!(blocks[0].author,"Example");assert_eq!(blocks[0].authored_at,42);
        for bad in [
            format!("{a} 1 1 2\n{meta}{b} 2 2 1\n{meta}"),
            format!("{a} 1 1 1\n{meta}{b} 3 3 1\n{meta}"),
            format!("{a} 1 1 3\nfilename file.txt\n"),
            format!("{a} 1 1 3\nboundary\n{meta}"),
            format!("{a} 1 1 3\nauthor Example\nauthor-time 42\nsummary x\n"),
        ]{assert!(parse_blame(bad.as_bytes(),40,1,3).is_err());}
    }
}
