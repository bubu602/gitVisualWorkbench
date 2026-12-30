//! Local patch and mail tools. All Git object/index/output writes occur inside
//! fresh private leases. Input byte payloads are explicitly selected by the UI;
//! never interpret caller paths, execute send-email/imap-send/am, or network.
use super::*;
use crate::pb::{PatchExportQuery,PatchExportResult,PatchMailFile,PatchInputQuery,PatchInputResult,PatchInputMode,PatchApplyRow};
use sha2::{Digest,Sha256};
const BYTES:usize=384*1024;
const FILES:usize=9;
const TIME:Duration=Duration::from_secs(8);
fn digest(bytes:&[u8])->String{format!("{:x}",Sha256::digest(bytes))}
fn safe_metadata(bytes:&[u8])->String{
    // Header labels/subjects are summaries; raw bytes are delivered only as
    // explicitly generated/extracted local files, never implicitly shown.
    display(&String::from_utf8_lossy(bytes),256)
}
fn read_private(path:&Path,cap:usize)->Result<Vec<u8>>{
    use std::io::Read;
    let m=std::fs::symlink_metadata(path).map_err(|_|failed())?;
    if !m.file_type().is_file()||m.len()>cap as u64{return Err(limited());}
    let mut file=std::fs::File::open(path).map_err(|_|failed())?;let mut data=vec![];
    file.by_ref().take(cap as u64+1).read_to_end(&mut data).map_err(|_|failed())?;
    if data.len()>cap||data.len() as u64!=m.len(){return Err(failed());}Ok(data)
}
fn header_subject(mail:&[u8])->String{
    for row in mail.split(|b|*b==b'\n').take(80){
        if row.is_empty()||row==b"\r"{break;}
        if let Some(v)=row.strip_prefix(b"Subject:"){return safe_metadata(v.strip_prefix(b" ").unwrap_or(v));}
    }String::new()
}
fn recipient_hints(mail:&[u8])->Vec<String>{
    let mut hints=vec![];
    for row in mail.split(|b|*b==b'\n').take(200){
        if row.starts_with(b"diff --git "){break;}let l=row.to_ascii_lowercase();
        if row.contains(&b'@')&&[b"to:".as_slice(),b"cc:",b"bcc:",b"signed-off-by:",b"reviewed-by:",b"acked-by:"].iter().any(|s|l.starts_with(s)){
            if hints.len()==8{break;}hints.push(safe_metadata(row));
        }
    }hints
}

fn ordinary_text_patch(raw:&[u8])->bool{
    if raw.windows(b"GIT binary patch".len()).any(|w|w==b"GIT binary patch"){return false;}
    for row in raw.split(|b|*b==b'\n'){
        for prefix in [b"new file mode ".as_slice(),b"deleted file mode ",b"old mode ",b"new mode "]{
            if let Some(v)=row.strip_prefix(prefix){if !matches!(v,b"100644"|b"100755"){return false;}}
        }
        if let Some(v)=row.strip_prefix(b"index "){let fields=v.split(|b|b.is_ascii_whitespace()).filter(|f|!f.is_empty()).collect::<Vec<_>>();if fields.len()>1&&!matches!(fields[1],b"100644"|b"100755"){return false;}}
    }true
}
impl Git{
    async fn mail_call(&self,dir:&Path,args:&[&str],input:Option<Vec<u8>>,c:&Cancel,cap:usize)->Result<(Option<i32>,Vec<u8>)>{
        let args=args.iter().map(|x|x.to_string()).collect::<Vec<_>>();
        Box::pin(self.run_child(self.command(Some(dir),&args),input,c.clone(),TIME,true,None,cap)).await
    }
    async fn split_mail(&self,dir:&Path,raw:Vec<u8>,c:&Cancel)->Result<Vec<PatchMailFile>>{
        if raw.is_empty()||raw.len()>BYTES{return Err(invalid());}
        if raw.split(|b|*b==b'\n').filter(|row|row.starts_with(b"From ")).count()>FILES{return Err(limited());}
        let folder=dir.join("mail-parts");std::fs::create_dir(&folder).map_err(|_|failed())?;
        // The subprocess cwd is this verified private cache. A fixed relative
        // output directory avoids passing Rust's Windows extended canonical
        // path (\\?\...) to Git, which constructs output files with '/NNNN'.
        // No caller-controlled pathname or arbitrary destination is accepted.
        let (code,out)=self.mail_call(dir,&["mailsplit","--mboxrd","-omail-parts"],Some(raw),c,128).await
            .map_err(|mut f|{f.message="私有 mailsplit 子进程未通过核验".into();f})?;
        if code!=Some(0){return Err(failure(ErrorCode::InvalidRequest,"邮箱文件格式无法拆分；源文件未修改"));}
        let n=line(&out)?.parse::<usize>().map_err(|_|failed())?;
        if n==0||n>FILES{return Err(limited());}
        let mut files=vec![];let mut total=0usize;
        for i in 1..=n{
            let bytes=read_private(&folder.join(format!("{i:04}")),BYTES-total)?;total+=bytes.len();
            let hints=recipient_hints(&bytes);files.push(PatchMailFile{name:format!("{i:04}.eml"),subject:header_subject(&bytes),embedded_addresses:!hints.is_empty(),recipient_hints:hints,data:bytes,..Default::default()});
        }
        let count=std::fs::read_dir(folder).map_err(|_|failed())?.count();if count!=n{return Err(failed());}
        Ok(files)
    }
    pub async fn patch_export(&self,ctx:&Context,q:&PatchExportQuery,c:Cancel)->Result<PatchExportResult>{
        if ctx.repo.tree_id!=q.tree_id{return Err(failure(ErrorCode::StaleContext,"工作树已切换"));}
        if !is_oid(&q.base_oid,ctx.oid_len)||!is_oid(&q.tip_oid,ctx.oid_len){return Err(invalid());}
        super::fixed_graph::graph_layout(ctx)?;let cfg=Box::pin(self.draft_config(ctx,&c)).await?;self.check_context(ctx,&q.tree_id,&c).await?;self.graph_shallow_guard(ctx,&c).await?;
        let private=self.private_object_view(ctx,&c).await?;let dir=private.path();
        for id in [&q.base_oid,&q.tip_oid]{if line(&self.query(dir,&["cat-file","-t",id],&c).await?)?!="commit"{return Err(invalid());}}
        let (code,raw)=self.mail_call(dir,&["rev-list","--first-parent","--max-count=9",&q.tip_oid,"--"],None,&c,2048).await?;
        if code!=Some(0){return Err(failed());}
        let ids=std::str::from_utf8(&raw).map_err(|_|failed())?.lines().collect::<Vec<_>>();
        let n=ids.iter().position(|v|*v==q.base_oid).ok_or_else(||failure(ErrorCode::ResourceLimit,"仅支持最多8条线性提交的补丁系列"))?;
        let range=format!("{}..{}",q.base_oid,q.tip_oid);
        let (code,merges)=self.mail_call(dir,&["rev-list","--merges","--max-count=1",&range,"--"],None,&c,256).await?;
        if code!=Some(0)||!merges.is_empty(){return Err(unsupported());}
        let mut result=PatchExportResult{query:Some(q.clone()),..Default::default()};
        if q.request_summary{
            let args=["log","-z","--reverse","--max-count=9","--no-notes","--no-show-signature","--no-decorate",FORMAT,&range,"--"].map(str::to_owned);
            let raw=self.run_index_command(dir,&args,None,c.clone(),None,TIME).await?;let rs=parse_revisions(&raw,ctx.oid_len)?;if rs.len()!=n{return Err(failed());}
            result.summary=format!("Local merge request draft\nBase: {}\nTip: {}\n\n",q.base_oid,q.tip_oid);
            for rev in rs{result.summary.push_str(&format!("- {} ({})\n",rev.subject,&rev.oid[..12]));}
            let (code,stat)=self.mail_call(dir,&["diff","--stat","--no-ext-diff","--no-textconv","--no-renames",&q.base_oid,&q.tip_oid,"--"],None,&c,8192).await?;
            if code!=Some(0){return Err(failed());}
            result.summary.push_str("\nChanged paths (local):\n");for row in stat.split(|b|*b==b'\n'){result.summary.push_str(&safe_metadata(row));result.summary.push('\n');}
            // No network or URL. Direct local remote tracking observation is
            // not a statement of remote publication.
            if !q.remote_ref.is_empty(){
                if !super::fixed_graph::remote_ok(&q.remote_ref){return Err(invalid());}
                let tr=crate::pb::TrackingDraftQuery{tree_id:q.tree_id.clone(),local_oid:q.tip_oid.clone(),remote_ref:q.remote_ref.clone()};
                let observe=||Box::pin(self.observed_tracking(ctx,&tr,&c));
                let observed=match observe().await{Ok(v)=>v,Err(f) if f.code==ErrorCode::Unsupported as i32=>String::new(),Err(e)=>return Err(e)};
                result.observed_remote_oid=observed.clone();
                result.local_tracking_matches=observed==q.tip_oid;
                let after=match observe().await{Ok(v)=>v,Err(f) if f.code==ErrorCode::Unsupported as i32=>String::new(),Err(e)=>return Err(e)};if after!=observed{return Err(failure(ErrorCode::StaleContext,"跟踪引用已变化"));}
            }
        }else{
            if !q.remote_ref.is_empty(){return Err(invalid());}
            if n>0{
                let size_arg=format!("--attr-source={}",q.tip_oid);
                let args=["-c","user.name=GitDock Local Draft","-c","user.email=draft@example.invalid",&size_arg,"format-patch","--stdout","--numbered","--no-signature","--no-notes","--no-ext-diff","--no-textconv","--no-thread","--full-index","--binary",if q.cover_letter{"--cover-letter"}else{"--no-cover-letter"},&range];
                let (code,raw)=self.mail_call(dir,&args,None,&c,BYTES).await
                    .map_err(|mut f|{f.message="私有 format-patch 子进程未通过核验".into();f})?;
                if code!=Some(0){return Err(failure(ErrorCode::GitFailed,"私有 format-patch 未成功"));}
                let mut files=Box::pin(self.split_mail(dir,raw,&c)).await?;
                if files.len()!=n+usize::from(q.cover_letter){return Err(failed());}
                for (i,file) in files.iter_mut().enumerate(){file.cover=q.cover_letter&&i==0;file.name=if file.cover{"0000-cover-letter.patch".into()}else{format!("{:04}.patch",i+usize::from(!q.cover_letter))};}
                if files.iter().map(|f|f.data.len()).sum::<usize>()>BYTES{return Err(limited());}result.files=files;
            }
        }
        self.graph_shallow_guard(ctx,&c).await?;self.check_context(ctx,&q.tree_id,&c).await?;cfg.recheck(&c).await?;super::fixed_graph::graph_layout(ctx)?;
        Ok(result)
    }
    async fn parse_mail(&self,dir:&Path,raw:&[u8],c:&Cancel)->Result<Vec<PatchMailFile>>{
        let (code,meta)=self.mail_call(dir,&["mailinfo","message.output","patch.output"],Some(raw.to_vec()),c,8192).await?;
        if code!=Some(0){return Err(failure(ErrorCode::InvalidRequest,"邮件解析失败；源文件未修改"));}
        let mut subject=String::new();let mut author=String::new();
        for row in meta.split(|b|*b==b'\n'){if let Some(v)=row.strip_prefix(b"Subject: "){subject=safe_metadata(v);}if let Some(v)=row.strip_prefix(b"Author: "){author=safe_metadata(v);}}
        let msg=read_private(&dir.join("message.output"),BYTES)?;let patch=read_private(&dir.join("patch.output"),BYTES-msg.len())?;
        if subject.is_empty()&&author.is_empty()&&patch.is_empty(){return Err(failure(ErrorCode::InvalidRequest,"未识别有效邮件头或补丁正文"));}
        let hints=recipient_hints(raw);Ok(vec![PatchMailFile{name:"message.txt".into(),subject:subject.clone(),author:author.clone(),embedded_addresses:!hints.is_empty(),recipient_hints:hints.clone(),data:msg,..Default::default()},PatchMailFile{name:"patch.diff".into(),subject,author,embedded_addresses:!hints.is_empty(),recipient_hints:hints,data:patch,..Default::default()}])
    }
    pub async fn patch_input(&self,ctx:&Context,q:&PatchInputQuery,c:Cancel)->Result<PatchInputResult>{
        if q.tree_id!=ctx.repo.tree_id{return Err(failure(ErrorCode::StaleContext,"工作树已切换"));}
        if q.input.is_empty()||q.input.len()>BYTES{return Err(invalid());}
        super::fixed_graph::graph_layout(ctx)?;let cfg=Box::pin(self.draft_config(ctx,&c)).await?;self.check_context(ctx,&q.tree_id,&c).await?;
        let private=self.private_object_view(ctx,&c).await?;let dir=private.path();
        let mode=PatchInputMode::try_from(q.mode).map_err(|_|invalid())?;
        let mut result=PatchInputResult{tree_id:q.tree_id.clone(),mode:q.mode,oid:q.oid.clone(),input_digest:digest(&q.input),..Default::default()};
        match mode{
            PatchInputMode::PatchApplyCheck=>{
                if !ordinary_text_patch(&q.input){return Err(failure(ErrorCode::Unsupported,"二进制或特殊文件模式补丁暂不提供应用检查"));}
                if !is_oid(&q.oid,ctx.oid_len)||line(&self.query(dir,&["cat-file","-t",&q.oid],&c).await?)?!="commit"{return Err(invalid());}
                // Index belongs to the private bare repository; no live worktree is used.
                let (code,_)=self.mail_call(dir,&["read-tree",&q.oid],None,&c,256).await?;if code!=Some(0){return Err(failed());}
                let (code,raw)=self.mail_call(dir,&["apply","--numstat","-z","--allow-empty","-"],Some(q.input.clone()),&c,OUTPUT_LIMIT).await?;
                if code!=Some(0){return Err(failure(ErrorCode::InvalidRequest,"补丁格式无效或路径无法解析"));}
                let files=parse_stats(&raw)?;for f in files{result.rows.push(PatchApplyRow{path_key:f.path_key,display_path:f.display_path,added:f.added,deleted:f.deleted,binary:f.binary,checked:false});}
                if result.rows.is_empty(){result.status="empty_patch".into();}
                else{let (code,_)=self.mail_call(dir,&["apply","--check","--cached","-"],Some(q.input.clone()),&c,256).await?;result.applicable=code==Some(0);result.status=if result.applicable{"applicable"}else{"rejected"}.into();for f in &mut result.rows{f.checked=result.applicable;}}
            },
            PatchInputMode::PatchMailImportCheck=>{
                if !is_oid(&q.oid,ctx.oid_len)||line(&self.query(dir,&["cat-file","-t",&q.oid],&c).await?)?!="commit"{return Err(invalid());}
                // Bound the private index at the immutable selected commit.
                let (code,tree)=self.mail_call(dir,&["ls-tree","-r","-l","-z",&q.oid,"--"],None,&c,OUTPUT_LIMIT).await?;
                if code!=Some(0){return Err(failed());}
                let mut total=0u64;let mut count=0;
                for row in tree.split(|b|*b==0).filter(|v|!v.is_empty()){
                    count+=1;if count>2000{return Err(limited());}
                    let tab=row.iter().position(|b|*b==b'\t').ok_or_else(failed)?;
                    let header=std::str::from_utf8(&row[..tab]).map_err(|_|failed())?.split_whitespace().collect::<Vec<_>>();
                    if header.len()!=4||header[1]!="blob"||!matches!(header[0],"100644"|"100755"){return Err(unsupported());}
                    let size=header[3].parse::<u64>().map_err(|_|failed())?;if size>2*1024*1024{return Err(limited());}total=total.checked_add(size).ok_or_else(limited)?;if total>32*1024*1024{return Err(limited());}
                }
                let (code,_)=self.mail_call(dir,&["read-tree",&q.oid],None,&c,256).await?;if code!=Some(0){return Err(failed());}
                let mut files=Box::pin(self.split_mail(dir,q.input.clone(),&c)).await?;let mut halted=false;let deadline=Instant::now()+Duration::from_secs(25);
                for file in &mut files{
                    if halted{file.status="pending".into();continue;}
                    if Instant::now()>=deadline{return Err(limited());}
                    let parsed=match Box::pin(self.parse_mail(dir,&file.data,&c)).await{Ok(v)=>v,Err(e) if e.code==ErrorCode::InvalidRequest as i32=>{file.status="parse_failed".into();halted=true;continue;},Err(e)=>return Err(e)};
                    file.subject=parsed[1].subject.clone();file.author=parsed[1].author.clone();
                    let patch=&parsed[1].data;if patch.is_empty(){file.status="no_patch".into();continue;}
                    // Text-only application; never expand arbitrary compressed
                    // binary literal/delta payloads in the private cache.
                    if !ordinary_text_patch(patch){file.status="unsupported_patch".into();halted=true;continue;}
                    let (code,_)=self.mail_call(dir,&["apply","--cached","-"],Some(patch.clone()),&c,256).await?;
                    if code!=Some(0){file.status="rejected".into();halted=true;continue;}file.status="applied_private_index".into();
                }
                let (code,out)=self.mail_call(dir,&["write-tree"],None,&c,256).await?;if code!=Some(0){return Err(failed());}
                let oid=line(&out)?;if !is_oid(&oid,ctx.oid_len){return Err(failed());}result.ephemeral_tree_oid=oid;result.files=files;result.status=if halted{"paused_private_preview"}else{"private_preview_complete"}.into();
            },
            PatchInputMode::PatchMailParse=>{result.files=Box::pin(self.parse_mail(dir,&q.input,&c)).await?;result.status="parsed".into();},
            PatchInputMode::PatchMailSplit=>{result.files=Box::pin(self.split_mail(dir,q.input.clone(),&c)).await?;result.status="split".into();},
            PatchInputMode::PatchTrailers|PatchInputMode::PatchStripspace|PatchInputMode::PatchIdInput=>{
                let args=match mode{PatchInputMode::PatchTrailers=>vec!["interpret-trailers","--parse"],PatchInputMode::PatchStripspace=>if q.strip_comments{vec!["stripspace","--strip-comments"]}else{vec!["stripspace"]},_=>vec!["patch-id","--stable"]};
                let (code,out)=self.mail_call(dir,&args,Some(q.input.clone()),&c,BYTES).await?;if code!=Some(0){return Err(failed());}
                result.preview_text=String::from_utf8(out).map_err(|_|unsupported())?;result.status=if result.preview_text.trim().is_empty(){"empty"}else{"ready"}.into();
            },
            _=>return Err(invalid())
        }
        self.check_context(ctx,&q.tree_id,&c).await?;cfg.recheck(&c).await?;super::fixed_graph::graph_layout(ctx)?;Ok(result)
    }
}
