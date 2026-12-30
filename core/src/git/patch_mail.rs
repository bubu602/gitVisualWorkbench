//! Local patch and mail tools. All Git object/index/output writes occur inside
//! fresh private leases. Input byte payloads are explicitly selected by the UI;
//! never interpret caller paths, execute send-email/imap-send/am, or network.
use super::*;
use crate::pb::{PatchExportQuery,PatchExportResult,PatchMailFile,PatchInputQuery,PatchInputResult,PatchInputMode,PatchApplyRow,PatchApplyObservation,PatchApplyCheckEvidence,PatchReceiverState,PatchSplitOutputState,PatchSplitOutputMember,PatchSplitPublication,MailParseDiagnostic,MailTransferCheck as Transfer,MailParseReason as Reason};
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

// Native mailinfo is deliberately permissive (including truncated Base64
// and invalid QP escapes with exit 0). Independently validate only a
// declared, unambiguous top-level single-part transfer syntax; this is not
// a general MIME tree/charset/signature attestation.
#[derive(Clone,Copy)]
struct TransferObservation{check:Transfer,reason:Reason,start:usize,end:usize}
fn transfer_observation(raw:&[u8])->TransferObservation{
    let native=TransferObservation{check:Transfer::NativeOnly,reason:Reason::Unspecified,start:0,end:0};
    let mut at=0usize;let mut headers=0usize;let mut encoding:Option<(usize,Vec<u8>)>=None;let mut content_type:Option<Vec<u8>>=None;let mut active=0u8;let body;
    loop{
        if headers>=160||at>=raw.len()||at>32*1024{return native;}
        let Some(n)=raw[at..].iter().position(|b|*b==b'\n')else{return native;};let next=at+n+1;let row=raw[at..at+n].strip_suffix(b"\r").unwrap_or(&raw[at..at+n]);
        if row.is_empty(){body=next;break;}
        headers+=1;
        if row.first().is_some_and(|b|matches!(*b,b' '|b'\t')){
            if active==1{if let Some((_,value))=encoding.as_mut(){value.push(b' ');value.extend_from_slice(&row.trim_ascii().to_ascii_lowercase());}}
            if active==2{if let Some(value)=content_type.as_mut(){value.push(b' ');value.extend_from_slice(&row.trim_ascii().to_ascii_lowercase());}}
        }else if let Some(colon)=row.iter().position(|b|*b==b':'){
            let name=&row[..colon];let val=row[colon+1..].trim_ascii().to_ascii_lowercase();
            if name.eq_ignore_ascii_case(b"content-transfer-encoding"){
                if encoding.is_some(){return TransferObservation{reason:Reason::AmbiguousTransfer,start:at,end:next,..native};}
                encoding=Some((at,val));active=1;
            }else if name.eq_ignore_ascii_case(b"content-type"){
                if content_type.is_some(){return TransferObservation{reason:Reason::AmbiguousTransfer,start:at,end:next,..native};}
                content_type=Some(val);active=2;
            }else{active=0;}
        }else{active=0;}
        at=next;
    }
    if content_type.as_ref().is_some_and(|v|v.starts_with(b"multipart/")){return native;}
    let Some((_,encoding))=encoding else{return native;};
    let enc=encoding.trim_ascii();
    if enc==b"base64"{
        let base=TransferObservation{check:Transfer::TopLevelBase64,..native};
        let bad=|start,end|TransferObservation{reason:Reason::Base64Malformed,start,end,..base};
        let mut group=[0u8;4];let mut pos=[0usize;4];let mut n=0usize;let mut padded=false;
        for (i,b) in raw.iter().copied().enumerate().skip(body){
            if matches!(b,b' '|b'\t'|b'\r'|b'\n'){continue;}
            if padded{return bad(i,i+1);}
            let value=match b{b'A'..=b'Z'=>b-b'A',b'a'..=b'z'=>b-b'a'+26,b'0'..=b'9'=>b-b'0'+52,b'+'=>62,b'/'=>63,b'='=>64,_=>return bad(i,i+1)};
            group[n]=value;pos[n]=i;n+=1;
            if n==4{
                if group[0]==64||group[1]==64||group[2]==64&&(group[3]!=64||group[1]&15!=0)||group[3]==64&&group[2]!=64&&group[2]&3!=0{return bad(pos[0],pos[3]+1);}
                padded=group[2]==64||group[3]==64;n=0;
            }
        }
        if n!=0{return bad(pos[0],pos[n-1]+1);}return base;
    }
    if enc==b"quoted-printable"{
        let base=TransferObservation{check:Transfer::TopLevelQuotedPrintable,..native};
        let mut i=body;
        while i<raw.len(){if raw[i]!=b'='{i+=1;continue;}
            match raw.get(i+1..){Some(v)if v.starts_with(b"\r\n")=>i+=3,Some(v)if v.starts_with(b"\n")=>i+=2,
                Some(v)if v.len()>=2&&v[0].is_ascii_hexdigit()&&v[1].is_ascii_hexdigit()=>i+=3,
                _=>return TransferObservation{reason:Reason::QuotedPrintableMalformed,start:i,end:(i+3).min(raw.len()),..base}}
        }return base;
    }
    native
}
struct ParsedMail{files:Vec<PatchMailFile>,diagnostic:MailParseDiagnostic}
fn ordinary_text_patch(raw:&[u8])->bool{
    if raw.windows(b"GIT binary patch".len()).any(|w|w==b"GIT binary patch"){return false;}
    for row in raw.split(|b|*b==b'\n'){
        for prefix in [b"new file mode ".as_slice(),b"deleted file mode ",b"old mode ",b"new mode "]{
            if let Some(v)=row.strip_prefix(prefix){if !matches!(v,b"100644"|b"100755"){return false;}}
        }
        if let Some(v)=row.strip_prefix(b"index "){let fields=v.split(|b|b.is_ascii_whitespace()).filter(|f|!f.is_empty()).collect::<Vec<_>>();if fields.len()>1&&!matches!(fields[1],b"100644"|b"100755"){return false;}}
    }true
}
// A native nonverbose failure can identify an old hunk start and path.
// Never publish raw stderr or guess which path passed when the entire
// check failed. Require every diagnostic line to be a recognized exact
// record for the unique native numstat paths. Unsupported quoting, control
// bytes, duplicate paths or unexpected diagnostics leave all unlocated.
fn diagnostic_patch_scope(raw:&[u8])->bool{
    // Native numstat may report only the destination of a rename. Refuse
    // location attribution if *any* declared path header could contain
    // quoting/escaped newline/control bytes in the native failure stream.
    // Harmless unusual paths still receive the aggregate check.
    let mut saw_git_header=false;
    for row in raw.split(|b|*b==b'\n'){
        let row=row.strip_suffix(b"\r").unwrap_or(row);
        for prefix in [b"diff --git ".as_slice(),b"--- ",b"+++ ",b"rename from ",b"rename to ",b"copy from ",b"copy to "]{
            if let Some(path)=row.strip_prefix(prefix){
                saw_git_header|=prefix==b"diff --git ";
                let path=path.strip_suffix(b"\t").unwrap_or(path);
                if path.is_empty()||!path.iter().all(|b|b.is_ascii_alphanumeric()||b"._-/ ".contains(b)){return false;}
                break;
            }
        }
    }
    saw_git_header
}
fn classify_apply_failure(rows:&mut [PatchApplyRow],stderr:&[u8]){
    use PatchApplyObservation as Obs;
    if rows.is_empty()||stderr.is_empty(){return;}
    let safe=|p:&[u8]|super::content_search::valid_path(p)&&p.iter().all(|b|b.is_ascii_alphanumeric()||b"._-/ ".contains(b));
    let mut paths=std::collections::HashMap::new();
    for (i,r) in rows.iter().enumerate(){if !safe(&r.path_key)||paths.insert(r.path_key.as_slice(),i).is_some(){return;}}
    let mut located=vec![Obs::PatchApplyUnlocated;rows.len()];let mut old_lines=vec![Vec::<u32>::new();rows.len()];
    for line in stderr.split(|b|*b==b'\n').filter(|v|!v.is_empty()){
        let line=line.strip_suffix(b"\r").unwrap_or(line);
        if let Some(failed)=line.strip_prefix(b"error: patch failed: "){
            let Some(colon)=failed.iter().rposition(|b|*b==b':')else{return;};
            let Some(&i)=paths.get(&failed[..colon])else{return;};
            let n=&failed[colon+1..];
            if n.is_empty()||!n.iter().all(|b|b.is_ascii_digit()){return;}
            let Some(n)=std::str::from_utf8(n).ok().and_then(|v|v.parse::<u32>().ok())else{return;};
            if old_lines[i].len()>=64||old_lines[i].contains(&n){return;}old_lines[i].push(n);
        }else{
            let Some(error)=line.strip_prefix(b"error: ")else{return;};
            let (path,state)=if let Some(path)=error.strip_suffix(b": patch does not apply"){(path,Obs::PatchApplyFileFailed)}
                else if let Some(path)=error.strip_suffix(b": does not exist in index"){(path,Obs::PatchApplyTargetMissing)}
                else if let Some(path)=error.strip_suffix(b": already exists in index"){(path,Obs::PatchApplyTargetOccupied)}
                else{return;};
            let Some(&i)=paths.get(path)else{return;};
            if located[i]!=Obs::PatchApplyUnlocated&&located[i]!=state{return;}located[i]=state;
        }
    }
    // No hunk location without Git's corresponding exact path failure.
    for i in 0..rows.len(){if !old_lines[i].is_empty()&&located[i]!=Obs::PatchApplyFileFailed{return;}}
    // Release the map of borrowed path slices before mutating row results.
    drop(paths);
    for ((row,state),mut lines) in rows.iter_mut().zip(located).zip(old_lines){
        lines.sort_unstable();
        row.observation=(if !lines.is_empty(){Obs::PatchApplyContextFailed}else{state}) as i32;
        row.failed_old_lines=lines;
    }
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
        if q.explicitly_read_local_receiver&&!q.request_summary{return Err(invalid());}
        let identity=preview_context_identity(ctx)?;
        if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"合入请求所属仓库已改变"));}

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
                if q.explicitly_read_local_receiver{
                    let name=q.remote_ref.strip_prefix("refs/remotes/").and_then(|v|v.strip_suffix("/main"))
                        .filter(|v|super::config_overview::review_remote_name(v)).ok_or_else(invalid)?;
                    let (state,actual)=Box::pin(self.request_local_receiver(ctx,name,&q.tip_oid,&c)).await?;
                    result.receiver_state=state as i32;result.receiver_main_oid=actual;
                    if state!=PatchReceiverState::PatchReceiverUnknown{result.receiver_observed_unix_ms=i64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|_|failed())?.as_millis()).map_err(|_|failed())?;}
                    result.summary.push_str(&format!("\nLocal controlled receiver main: {}\n",match state{
                        PatchReceiverState::PatchReceiverMatch=>"matches expected tip (local only)".into(),
                        PatchReceiverState::PatchReceiverMismatch=>format!("MISMATCH: observed {}",result.receiver_main_oid),
                        PatchReceiverState::PatchReceiverAbsent=>"ABSENT: receiver has no main yet".into(),
                        _=>"UNKNOWN: receiver not verified".into(),
                    }));
                }
                let after=match observe().await{Ok(v)=>v,Err(f) if f.code==ErrorCode::Unsupported as i32=>String::new(),Err(e)=>return Err(e)};if after!=observed{return Err(failure(ErrorCode::StaleContext,"跟踪引用已变化"));}
            }else if q.explicitly_read_local_receiver{return Err(invalid());}
            result.summary.push_str("\nDRAFT ONLY: external publication not verified; not ready to send.\n");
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
        if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"合入请求所属仓库已改变"));}
        Ok(result)
    }
    // Only the existing pinned enrolled local receiver is eligible. No raw
    // URL from caller, network, credential/helper, fetch, push or import.
    async fn request_local_receiver(&self,ctx:&Context,name:&str,expected:&str,c:&Cancel)->Result<(PatchReceiverState,String)>{
        use super::config_overview::{direct_context,live_endpoint};
        let unknown=||(PatchReceiverState::PatchReceiverUnknown,String::new());
        let local=crate::pb::LocalConfigQuery{tree_id:ctx.repo.tree_id.clone()};
        let raw=match Box::pin(self.direct_config_records(ctx,&local,c)).await{
            Ok(v)=>v,Err(e) if e.code==ErrorCode::Unsupported as i32=>return Ok(unknown()),Err(e)=>return Err(e),
        };
        direct_context(ctx,&local.tree_id)?;
        let url=match live_endpoint(&raw,name){Ok(u)=>u,Err(e) if e.code==ErrorCode::Unsupported as i32=>return Ok(unknown()),Err(e)=>return Err(e)};
        let target=match crate::owned_remote::LiveTarget::prepare(self.exe.clone(),url,c.clone()).await{
            Ok(t)=>t,Err(e) if e.code==ErrorCode::Unsupported as i32=>return Ok(unknown()),Err(e)=>return Err(e),
        };
        let first=match target.read(self.exe.clone(),c.clone()).await{
            Ok(v)=>v,Err(e) if e.code==ErrorCode::Unsupported as i32||e.code==ErrorCode::Timeout as i32=>return Ok(unknown()),Err(e)=>return Err(e),
        };
        if first.0!=ctx.repo.object_format{return Err(failure(ErrorCode::StaleContext,"接收器对象格式与当前仓库不同"));}
        if Box::pin(self.direct_config_records(ctx,&local,c)).await?!=raw{
            return Err(failure(ErrorCode::StaleContext,"所选接收器配置已变化，请重新生成草稿"));
        }
        let second=match target.read(self.exe.clone(),c.clone()).await{
            Ok(v)=>v,Err(e) if e.code==ErrorCode::Unsupported as i32||e.code==ErrorCode::Timeout as i32=>return Ok(unknown()),Err(e)=>return Err(e),
        };
        if second!=first{
            return Err(failure(ErrorCode::StaleContext,"所选接收器或配置已变化，请重新生成草稿"));
        }
        if *c.borrow(){return Err(canceled());}
        match first.1{
            None=>Ok((PatchReceiverState::PatchReceiverAbsent,String::new())),
            Some(oid) if is_oid(&oid,ctx.oid_len)&&oid.bytes().any(|b|b!=b'0')=>Ok((if oid==expected{PatchReceiverState::PatchReceiverMatch}else{PatchReceiverState::PatchReceiverMismatch},oid)),
            _=>Err(failed()),
        }
    }
    async fn parse_mail(&self,dir:&Path,raw:&[u8],ordinal:usize,c:&Cancel)->Result<ParsedMail>{
        if ordinal>FILES{return Err(limited());}
        let observation=transfer_observation(raw);let folder=format!("mail-parse-{ordinal:04}");let output=dir.join(&folder);
        // Each mail gets a new private namespace. A native failure cannot
        // accidentally report a previous mail's files as its recovered bytes.
        std::fs::create_dir(&output).map_err(|_|failed())?;
        let msg_name=format!("{folder}/message.output");let patch_name=format!("{folder}/patch.output");
        // A bounded native warning is evidence of an incomplete extraction,
        // not permission to trust success. Keep raw stderr private; this
        // diagnostic path alone permits typed warning/partial reporting.
        let args=vec!["mailinfo".to_owned(),msg_name,patch_name];
        let (code,meta,native_warning)=self.run_child_diagnostic(self.command(Some(dir),&args),Some(raw.to_vec()),c.clone(),TIME,true,None,8192,true).await?;
        if *c.borrow(){return Err(canceled());}let code=code.ok_or_else(failed)?;let warning=!native_warning.is_empty();
        let mut subject=String::new();let mut author=String::new();
        for row in meta.split(|b|*b==b'\n'){if let Some(v)=row.strip_prefix(b"Subject: "){subject=safe_metadata(v);}if let Some(v)=row.strip_prefix(b"Author: "){author=safe_metadata(v);}}
        let read=|name:&str,cap:usize|->Result<Option<Vec<u8>>>{let path=output.join(name);match std::fs::symlink_metadata(&path){
            Ok(_)=>Ok(Some(read_private(&path,cap)?)),Err(e)if e.kind()==std::io::ErrorKind::NotFound=>Ok(None),Err(_)=>Err(failed())}};
        let msg=read("message.output",BYTES)?;let patch=read("patch.output",BYTES-msg.as_ref().map_or(0,Vec::len))?;
        if subject.is_empty()&&author.is_empty()&&patch.as_ref().is_none_or(Vec::is_empty){return Err(failure(ErrorCode::InvalidRequest,"未识别有效邮件头或补丁正文"));}
        let partial=code!=0||warning||observation.reason!=Reason::Unspecified||msg.is_none()||patch.is_none();
        let reason=if observation.reason!=Reason::Unspecified{observation.reason}else if code!=0{Reason::NativeRejected}else if warning{Reason::NativeWarning}else if partial{Reason::OutputIncomplete}else{Reason::Unspecified};
        let diagnostic=MailParseDiagnostic{partial,native_exit_known:true,native_exit_code:code,transfer_check:observation.check as i32,reason:reason as i32,
            range_start:observation.start as u64,range_end_exclusive:observation.end as u64,message_present:msg.is_some(),patch_present:patch.is_some(),recognized_author:author.clone(),recognized_subject:subject.clone(),native_warning_observed:warning};
        let hints=recipient_hints(raw);let mut files=Vec::new();
        for (name,data) in [("message.txt",msg),("patch.diff",patch)]{if let Some(data)=data{files.push(PatchMailFile{name:name.into(),subject:subject.clone(),author:author.clone(),embedded_addresses:!hints.is_empty(),recipient_hints:hints.clone(),data,status:if partial{"partial_unverified".into()}else{String::new()},..Default::default()});}}
        Ok(ParsedMail{files,diagnostic})
    }
    fn publish_split_members(&self,ctx:&Context,q:&PatchInputQuery,private:&Path,files:&[PatchMailFile],identity:[(u64,u64);3],c:&Cancel)->Result<PatchSplitPublication>{
        use crate::backup_destination::Destination;
        use PatchSplitOutputState as State;
        let mut receipt=PatchSplitPublication{destination_directory:q.destination_directory.clone(),..Default::default()};
        let roots=[PathBuf::from(&ctx.repo.root),PathBuf::from(&ctx.repo.git_dir),PathBuf::from(&ctx.repo.common_dir)];
        let parent=Path::new(&q.destination_directory);
        for (i,f) in files.iter().enumerate(){
            let name=format!("{:04}.eml",i+1);if f.name!=name||f.data.is_empty(){return Err(failed());}
            receipt.members.push(PatchSplitOutputMember{file_name:name,sha256:digest(&f.data),bytes:f.data.len() as u64,..Default::default()});
        }
        // Every sibling prepared with the existing protected destination
        // capability before publishing any file. This inherits canonical,
        // source/mount/ancestor, owner-mode and case-alias occupancy checks.
        let mut destinations:Vec<Option<Destination>>=Vec::new();let mut blocked=false;
        for (i,f) in files.iter().enumerate(){
            let path=parent.join(&f.name);let path=path.to_str().ok_or_else(invalid)?;
            match Destination::prepare_numbered_mail(path,&roots,c,i+1){
                Ok(d)=>destinations.push(Some(d)),Err(_)=>{blocked=true;destinations.push(None);receipt.members[i].state=State::PatchSplitBlocked as i32;}
            }
        }
        if blocked{return Ok(receipt);}
        let destinations=destinations.into_iter().collect::<Option<Vec<_>>>().ok_or_else(failed)?;
        if destinations.iter().any(|d|!destinations[0].same_mail_parent(d)){
            receipt.members[0].state=State::PatchSplitBlocked as i32;return Ok(receipt);
        }
        let source_gate=||->Result<()>{
            if *c.borrow(){return Err(canceled());}
            if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"拆分源仓库已变化"));}
            super::fixed_graph::graph_layout(ctx)
        };
        for (i,(dest,f)) in destinations.iter().zip(files).enumerate(){
            let actual=private.join("mail-parts").join(format!("{:04}",i+1));
            let attempt=dest.publish_numbered_mail(&actual,&f.data,c,||{
                source_gate()?;for next in &destinations[i+1..]{next.recheck_numbered_mail(c)?;}Ok(())
            });
            match attempt{
                Ok(p) if p.verified&&p.sha256==receipt.members[i].sha256&&p.bytes==receipt.members[i].bytes=>receipt.members[i].state=State::PatchSplitPublishedVerified as i32,
                Ok(_)=>{receipt.members[i].state=State::PatchSplitPublishedUnverified as i32;break;},
                Err(_)=>{receipt.members[i].state=State::PatchSplitBlocked as i32;break;},
            }
        }
        // Earlier output might have been altered while a later sibling was
        // processed. Downgrade only, never write/retry/delete a final name.
        for (i,d) in destinations.iter().enumerate(){
            if receipt.members[i].state==State::PatchSplitPublishedVerified as i32&&d.verify_numbered_mail(&files[i].data,c).is_err(){
                receipt.members[i].state=State::PatchSplitPublishedUnverified as i32;
            }
        }
        Ok(receipt)
    }
    pub async fn patch_input(&self,ctx:&Context,q:&PatchInputQuery,c:Cancel)->Result<PatchInputResult>{
        if q.tree_id!=ctx.repo.tree_id{return Err(failure(ErrorCode::StaleContext,"工作树已切换"));}
        if q.input.len()>BYTES{return Err(invalid());}
        let mode=PatchInputMode::try_from(q.mode).map_err(|_|invalid())?;
        if q.explicitly_publish_split{
            if mode!=PatchInputMode::PatchMailSplit||!q.oid.is_empty()||q.destination_directory.is_empty()||q.expected_split_sha256.is_empty()||q.expected_split_sha256.len()>FILES||q.expected_split_sha256.iter().any(|v|!is_oid(v,64)){return Err(invalid());}
            #[cfg(not(target_os="linux"))]
            return Err(failure(ErrorCode::Unsupported,"当前平台未核验严格编号邮件输出，只支持拆分预览"));
        }else if !q.destination_directory.is_empty()||!q.expected_split_sha256.is_empty(){return Err(invalid());}
        if q.input.is_empty()&&!matches!(mode,PatchInputMode::PatchIdInput|PatchInputMode::PatchTrailers|PatchInputMode::PatchStripspace){return Err(invalid());}
        if matches!(mode,PatchInputMode::PatchIdInput|PatchInputMode::PatchTrailers|PatchInputMode::PatchStripspace)&&!q.oid.is_empty(){return Err(invalid());}
        let identity=preview_context_identity(ctx)?;
        if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"补丁输入所属仓库已改变"));}
        super::fixed_graph::graph_layout(ctx)?;let cfg=Box::pin(self.draft_config(ctx,&c)).await?;self.check_context(ctx,&q.tree_id,&c).await?;
        let private=self.private_object_view(ctx,&c).await?;let dir=private.path();
        let mut result=PatchInputResult{tree_id:q.tree_id.clone(),mode:q.mode,oid:q.oid.clone(),input_digest:digest(&q.input),..Default::default()};
        match mode{
            PatchInputMode::PatchApplyCheck=>{
                use PatchApplyObservation as Obs;
                if !ordinary_text_patch(&q.input){return Err(failure(ErrorCode::Unsupported,"二进制或特殊文件模式补丁暂不提供应用检查"));}
                if !is_oid(&q.oid,ctx.oid_len)||line(&self.query(dir,&["cat-file","-t",&q.oid],&c).await?)?!="commit"{return Err(invalid());}
                let (code,commit)=self.mail_call(dir,&["cat-file","commit",&q.oid],None,&c,BYTES).await?;
                if code!=Some(0){return Err(failed());}
                let (code,id)=self.mail_call(dir,&["hash-object","-t","commit","--stdin"],Some(commit),&c,256).await?;
                if code!=Some(0)||line(&id)?!=q.oid{return Err(failed());}
                let (code,raw)=self.mail_call(dir,&["apply","--numstat","-z","--allow-empty","-"],Some(q.input.clone()),&c,OUTPUT_LIMIT).await?;
                if code!=Some(0){return Err(failure(ErrorCode::InvalidRequest,"补丁格式无效或路径无法解析"));}
                let files=parse_stats(&raw)?;
                for f in files{
                    if !super::content_search::valid_path(&f.path_key){return Err(invalid());}
                    result.rows.push(PatchApplyRow{path_key:f.path_key,display_path:f.display_path,added:f.added,deleted:f.deleted,binary:f.binary,..Default::default()});
                }
                if result.rows.is_empty(){result.status="empty_patch".into();}
                else{
                    // Index belongs only to the private bare view. Read back
                    // its exact bytes before and after native --check.
                    let (code,_)=self.mail_call(dir,&["read-tree",&q.oid],None,&c,256).await?;if code!=Some(0){return Err(failed());}
                    let index=dir.join("index");let before=read_private(&index,8*1024*1024)?;
                    let args=["apply","--check","--cached","--whitespace=nowarn","-"].map(str::to_string);
                    // No verbose raw context / whitespace echo. Bounded
                    // stderr is used solely for exact native location proof.
                    let (code,out,err)=self.run_child_diagnostic(self.command(Some(dir),&args),Some(q.input.clone()),c.clone(),TIME,true,None,256,false).await?;
                    let code=code.ok_or_else(failed)?;
                    if !out.is_empty()||read_private(&index,8*1024*1024)?!=before{return Err(failed());}
                    result.apply_check=Some(PatchApplyCheckEvidence{native_exit_code:code,private_index_unchanged:true});
                    result.applicable=code==0;result.status=if result.applicable{"applicable"}else{"rejected"}.into();
                    if result.applicable{for f in &mut result.rows{f.checked=true;f.observation=Obs::PatchApplyPassed as i32;}}
                    else if diagnostic_patch_scope(&q.input){classify_apply_failure(&mut result.rows,&err);}
                }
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
                for (ordinal,file) in files.iter_mut().enumerate(){
                    if halted{file.status="pending".into();continue;}
                    if Instant::now()>=deadline{return Err(limited());}
                    let parsed=match Box::pin(self.parse_mail(dir,&file.data,ordinal,&c)).await{Ok(v)=>v,Err(e) if e.code==ErrorCode::InvalidRequest as i32=>{file.status="parse_failed".into();halted=true;continue;},Err(e)=>return Err(e)};
                    file.subject=parsed.diagnostic.recognized_subject.clone();file.author=parsed.diagnostic.recognized_author.clone();
                    if parsed.diagnostic.partial{file.status="parse_failed".into();halted=true;continue;}
                    let patch=&parsed.files.get(1).ok_or_else(failed)?.data;if patch.is_empty(){file.status="no_patch".into();continue;}
                    // Text-only application; never expand arbitrary compressed
                    // binary literal/delta payloads in the private cache.
                    if !ordinary_text_patch(patch){file.status="unsupported_patch".into();halted=true;continue;}
                    let (code,_)=self.mail_call(dir,&["apply","--cached","-"],Some(patch.clone()),&c,256).await?;
                    if code!=Some(0){file.status="rejected".into();halted=true;continue;}file.status="applied_private_index".into();
                }
                let (code,out)=self.mail_call(dir,&["write-tree"],None,&c,256).await?;if code!=Some(0){return Err(failed());}
                let oid=line(&out)?;if !is_oid(&oid,ctx.oid_len){return Err(failed());}result.ephemeral_tree_oid=oid;result.files=files;result.status=if halted{"paused_private_preview"}else{"private_preview_complete"}.into();
            },
            PatchInputMode::PatchMailParse=>{let parsed=Box::pin(self.parse_mail(dir,&q.input,0,&c)).await?;result.status=if parsed.diagnostic.partial{"parsed_partial"}else{"parsed"}.into();result.files=parsed.files;result.mail_parse=Some(parsed.diagnostic);},
            PatchInputMode::PatchMailSplit=>{
                let files=Box::pin(self.split_mail(dir,q.input.clone(),&c)).await?;
                if q.explicitly_publish_split{
                    if files.len()!=q.expected_split_sha256.len()||files.iter().zip(&q.expected_split_sha256).any(|(f,h)|digest(&f.data)!=*h){return Err(failure(ErrorCode::StaleContext,"实际邮件拆分字节与先前复核清单不一致；未公布文件"));}
                    cfg.recheck(&c).await?;self.check_context(ctx,&q.tree_id,&c).await?;super::fixed_graph::graph_layout(ctx)?;
                    if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"拆分源仓库已变化"));}
                    let mut receipt=self.publish_split_members(ctx,q,dir,&files,identity,&c)?;
                    // Once an output may exist, never replace its authoritative
                    // receipt with a generic canceled/stale error.
                    receipt.source_rechecked=cfg.recheck(&c).await.is_ok()&&self.check_context(ctx,&q.tree_id,&c).await.is_ok()&&
                        super::fixed_graph::graph_layout(ctx).is_ok()&&preview_context_identity(ctx).ok()==Some(identity);
                    result.split_publication=Some(receipt);result.status="split_publication".into();return Ok(result);
                }
                result.files=files;result.status="split".into();
            },
            PatchInputMode::PatchIdInput=>{
                // patch-id alone can hash a bare diff header or a truncated
                // hunk. Require independent native evidence of actual change:
                // parsed additions/deletions/binary or structural summary
                // (e.g. mode-only or empty-file creation/deletion/rename).
                // Both apply invocations are output-only; never apply/check
                // contents against the live index or worktree.
                result.status="not_computable".into();
                let (code,stats)=self.mail_call(dir,&["apply","--numstat","-z","--allow-empty","-"],Some(q.input.clone()),&c,OUTPUT_LIMIT).await?;
                if code==Some(0){
                    let files=parse_stats(&stats)?;
                    let mut changed=files.iter().any(|f|f.binary||f.added>0||f.deleted>0);
                    if !changed&&!files.is_empty(){
                        let (code,summary)=self.mail_call(dir,&["apply","--summary","--allow-empty","-"],Some(q.input.clone()),&c,BYTES).await?;
                        changed=code==Some(0)&&!summary.is_empty();
                    }
                    if changed{
                        let (code,out)=self.mail_call(dir,&["patch-id","--stable"],Some(q.input.clone()),&c,BYTES).await?;
                        if code!=Some(0){return Err(failed());}
                        if !out.is_empty(){
                            let text=std::str::from_utf8(&out).map_err(|_|unsupported())?;
                            let body=text.strip_suffix('\n').ok_or_else(failed)?;
                            for row in body.split('\n'){
                                let (id,source)=row.split_once(' ').ok_or_else(failed)?;
                                if !is_oid(id,ctx.oid_len)||id.bytes().all(|b|b==b'0')||!is_oid(source,ctx.oid_len){return Err(failed());}
                            }
                            result.preview_text=text.to_owned();result.status="ready".into();
                        }
                    }
                }else if !matches!(code,Some(1)|Some(128)){return Err(failed());}
            },
            PatchInputMode::PatchTrailers|PatchInputMode::PatchStripspace=>{
                let args=if mode==PatchInputMode::PatchTrailers{vec!["interpret-trailers","--parse"]}else if q.strip_comments{vec!["stripspace","--strip-comments"]}else{vec!["stripspace"]};
                let (code,out)=self.mail_call(dir,&args,Some(q.input.clone()),&c,BYTES).await?;if code!=Some(0){return Err(failed());}
                result.preview_text=String::from_utf8(out).map_err(|_|unsupported())?;
                result.status=if result.preview_text.trim().is_empty(){if mode==PatchInputMode::PatchTrailers{"no_trailers"}else{"empty_normalized"}}else{"ready"}.into();
            },
            _=>return Err(invalid())
        }
        self.check_context(ctx,&q.tree_id,&c).await?;cfg.recheck(&c).await?;super::fixed_graph::graph_layout(ctx)?;
        if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"补丁输入所属仓库已改变"));}
        Ok(result)
    }
}

#[cfg(test)]
mod apply_diagnostic_tests{
    use super::*;
    fn row(path:&[u8])->PatchApplyRow{PatchApplyRow{path_key:path.to_vec(),..Default::default()}}
    #[test]
    fn actual_apply_diagnostic_requires_exact_paired_unique_path_and_no_untrusted_lines(){
        use PatchApplyObservation as Obs;
        assert!(diagnostic_patch_scope(b"diff --git a/spaced file b/spaced file\n--- a/spaced file\t\n+++ b/spaced file\t\n@@ -1 +1 @@\n-old\n+new\n"));
        assert!(!diagnostic_patch_scope(b"diff --git a/f b/f\nrename from \"bad\\nerror: f: patch does not apply\"\nrename to f\n"));
        let exact=b"error: patch failed: f:9\nerror: f: patch does not apply\n";
        let mut rows=[row(b"f"),row(b"g")];classify_apply_failure(&mut rows,exact);
        assert_eq!(rows[0].observation,Obs::PatchApplyContextFailed as i32);assert_eq!(rows[0].failed_old_lines,[9]);assert_eq!(rows[1].observation,Obs::PatchApplyUnlocated as i32);
        for stderr in [b"error: patch failed: f:9\n".as_slice(),b"error: patch failed: f:9\nerror: f: patch does not apply\nunknown text\n",b"error: patch failed: different:9\nerror: different: patch does not apply\n",b"error: patch failed: f:4294967296\nerror: f: patch does not apply\n"]{
            let mut rows=[row(b"f")];classify_apply_failure(&mut rows,stderr);assert_eq!(rows[0].observation,Obs::PatchApplyUnlocated as i32);assert!(rows[0].failed_old_lines.is_empty());
        }
        for mut rows in [[row(b"f"),row(b"f")],[row(b"f"),row(b"bad\nerror: f: patch does not apply")],[row(b"f"),row(b"bracket [fixture]")]]{
            classify_apply_failure(&mut rows,exact);assert!(rows.iter().all(|r|r.observation==Obs::PatchApplyUnlocated as i32&&r.failed_old_lines.is_empty()));
        }
    }
}
