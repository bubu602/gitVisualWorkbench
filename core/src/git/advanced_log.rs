//! GD234/GD235: isolated native log only. Exact token boundaries preserved;
//! no arbitrary command, shell, program, config, filter, network or live path.
use super::*;
use super::{commit_note::sensitive_note,content_search::{literal_os_path,snippet},private_index_ops::safe_path,ref_diagnostics::refs};
use crate::pb::{AdvancedLogQuery,AdvancedLogResult,RevisionResolveQuery};
use std::{ffi::OsString,process::ExitStatus};

enum Token{Fixed(String),Revision(String),Path(Vec<u8>),Boundary}
struct Plan{tokens:Vec<Token>,revision:String,limit:usize}
fn denied()->Failure{failure(ErrorCode::Unsupported,"未识别的高级参数不具备只读保证；不会执行或转交 Shell")}
fn count(raw:&[u8])->Result<usize>{
    if raw.is_empty()||raw.len()>10||!raw.iter().all(u8::is_ascii_digit){return Err(invalid());}
    let value=std::str::from_utf8(raw).map_err(|_|invalid())?.parse::<usize>().map_err(|_|invalid())?;
    if value==0||value>100{return Err(limited());}Ok(value)
}
fn parse(args:&[Vec<u8>])->Result<Plan>{
    if args.len()<3||args.len()>16||args[0]!=b"log"{return Err(denied());}
    let mut tokens=Vec::new();let mut revision=None;let mut max=None;let mut oneline=false;let mut paths=false;let mut npaths=0;
    let mut i=1;
    while i<args.len(){
        let raw=&args[i];if raw.is_empty()||raw.len()>4096||raw.contains(&0){return Err(invalid());}
        if paths{
            safe_path(raw)?;npaths+=1;if npaths>4{return Err(limited());}
            tokens.push(Token::Path(raw.clone()));
        }else if raw==b"--"{
            paths=true;tokens.push(Token::Boundary);
        }else if raw==b"--oneline"{
            oneline=true;tokens.push(Token::Fixed("--oneline".into()));
        }else if let Some(n)=raw.strip_prefix(b"--max-count="){
            max=Some(count(n)?);tokens.push(Token::Fixed(std::str::from_utf8(raw).map_err(|_|invalid())?.into()));
        }else if raw==b"--max-count"{
            i+=1;let n=args.get(i).ok_or_else(invalid)?;
            max=Some(count(n)?);tokens.push(Token::Fixed("--max-count".into()));
            tokens.push(Token::Fixed(std::str::from_utf8(n).map_err(|_|invalid())?.into()));
        }else if raw.starts_with(b"-"){
            return Err(denied());
        }else{
            if revision.is_some(){return Err(denied());}
            let text=std::str::from_utf8(raw).map_err(|_|invalid())?;
            if text.chars().any(|c|c.is_control()||c.is_whitespace())||text.len()>256||sensitive_note(text){return Err(denied());}
            // The immutable revision resolver later applies its own complete
            // restricted grammar (no raw range, reflog, path or option).
            revision=Some(text.to_owned());tokens.push(Token::Revision(text.to_owned()));
        }
        i+=1;
    }
    if !oneline||max.is_none()||paths&&npaths==0{return Err(denied());}
    Ok(Plan{tokens,revision:revision.unwrap_or_else(||"HEAD".into()),limit:max.unwrap()})
}
fn actual_tokens(plan:&Plan,oid:&str)->Result<Vec<OsString>>{
    let mut args=vec![];let mut explicit=false;
    for token in &plan.tokens{
        match token{
            Token::Fixed(s)=>args.push(s.into()),
            Token::Revision(original)=>{if original!=&plan.revision||explicit{return Err(invalid());}args.push(oid.into());explicit=true;},
            Token::Boundary=>{if !explicit{args.push(oid.into());explicit=true;}args.push("--".into());},
            Token::Path(raw)=>args.push(literal_os_path(raw)?)
        }
    }
    if !explicit{args.push(oid.into());}
    // Prevent an implicit filename from ever becoming a revision/pathspec
    // outside the typed grammar; the revision is now a complete immutable ID.
    if !plan.tokens.iter().any(|t|matches!(t,Token::Boundary)){args.push("--".into());}
    Ok(args)
}
fn display_stdout(raw:&[u8],bound:usize,oid_len:usize)->(String,bool,u32){
    let mut out=String::new();let mut masked=false;let mut lines=0;
    for line in raw.split(|b|*b==b'\n').filter(|row|!row.is_empty()){
        lines+=1;if lines>bound{masked=true;break;}
        let rendered=if let Some(pos)=line.iter().position(|b|*b==b' '){
            let id=&line[..pos];let subject=&line[pos+1..];
            if id.len()<4||id.len()>oid_len||!id.iter().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(b)){
                masked=true;"[非预期输出已隐藏]".into()
            }else{
                let (mut text,hidden)=snippet(subject);
                if std::str::from_utf8(subject).is_ok_and(sensitive_note){text="[敏感内容已隐藏]".into();masked=true;}
                masked|=hidden||subject.len()>512;
                format!("{} {}",String::from_utf8_lossy(id),text)
            }
        }else{masked=true;"[非预期输出已隐藏]".into()};
        out.push_str(&rendered);out.push('\n');
    }
    (out,masked,lines as u32)
}
fn display_stderr(raw:&[u8])->(String,u32){
    // Never forward unreviewed Git stderr (may contain private temp paths,
    // config/URLs, arbitrary output or control sequences). Preserve observed
    // native severity and count, redact message body.
    let mut out=String::new();let mut count=0;
    for row in raw.split(|b|*b==b'\n').filter(|row|!row.is_empty()){
        count+=1;if count>128{break;}
        let class=if row.starts_with(b"fatal:"){"fatal"}else if row.starts_with(b"error:"){"error"}else if row.starts_with(b"warning:"){"warning"}else{"stderr"};
        out.push_str(class);out.push_str(": [原始诊断内容已隐藏]\n");
    }
    (out,count)
}
impl Git{
    async fn run_log_output(&self,command:Command,mut cancel:Cancel)->Result<(ExitStatus,Vec<u8>,Vec<u8>)>{
        if *cancel.borrow(){return Err(canceled());}
        let (mut child,mut isolation)=process_isolation::spawn(command).await.map_err(|_|failure(ErrorCode::GitUnavailable,"无法启动受资源约束的 Git 进程"))?;
        let observation=isolation.resource_observation(&child).map_err(|_|failure(ErrorCode::ResourceLimit,"无法核验隔离 Git 进程资源观察"))?;
        let stdout=child.stdout.take().ok_or_else(failed)?;let stderr=child.stderr.take().ok_or_else(failed)?;
        let result=tokio::select!{
            biased;
            _=cancel.changed()=>Err(canceled()),
            result=tokio::time::timeout(Duration::from_secs(15),async{
                let(out,err,status)=tokio::try_join!(collect(stdout,128*1024),collect(stderr,8*1024),async{isolation.wait(&mut child).await.map_err(|_|failed())})?;
                Ok((status,out,err))
            })=>result.unwrap_or_else(|_|Err(failure(ErrorCode::Timeout,"只读查询超时，未重试"))),
            resource=history_index::watch_resources(observation,None,true)=>match resource{Err(e)=>Err(e),Ok(_)=>Err(failed())}
        };
        if result.is_err(){let _=isolation.stop();let _=child.start_kill();let _=child.wait().await;}
        result
    }
    pub async fn advanced_log(&self,ctx:&Context,q:&AdvancedLogQuery,cancel:Cancel)->Result<AdvancedLogResult>{
        if q.session_id==0{return Err(invalid());}
        let plan=parse(&q.arguments)?;
        let(snapshot,config,view)=self.revision_context(ctx,&q.tree_id,true,&cancel).await?;let all=refs(&snapshot,ctx.oid_len)?;
        let request=RevisionResolveQuery{tree_id:q.tree_id.clone(),expression:plan.revision.clone(),expected_type:"commit".into()};
        let resolved=Box::pin(self.resolve_in(view.path(),ctx,&snapshot,&all,&request,&cancel)).await?;
        if resolved.status!="resolved"{return Err(failure(ErrorCode::InvalidRequest,"修订不唯一、不可用或不是提交；未执行日志命令"));}
        let fixed=["--literal-pathspecs","log","--no-color","--no-decorate","--no-notes","--no-show-signature","--no-patch"].map(str::to_owned);
        let mut cmd=self.command(Some(view.path()),&fixed);cmd.args(actual_tokens(&plan,&resolved.oid)?);
        let(status,raw,err)=Box::pin(self.run_log_output(cmd,cancel.clone())).await?;
        self.revision_recheck(ctx,&q.tree_id,true,&snapshot,&config,&cancel).await?;
        let(stdout_display,redacted,stdout_lines)=display_stdout(&raw,plan.limit,ctx.oid_len);
        let(stderr_display,stderr_lines)=display_stderr(&err);
        let code=status.code();
        Ok(AdvancedLogResult{tree_id:q.tree_id.clone(),session_id:q.session_id,resolved_oid:resolved.oid,argument_count:q.arguments.len() as u32,
            stdout_display,stderr_display,has_exit_code:code.is_some(),exit_code:code.unwrap_or_default(),
            status:if status.success(){"exited_ok"}else if code.is_some(){"exited_nonzero"}else{"terminated_without_code"}.into(),
            output_redacted:redacted||!err.is_empty(),stdout_lines,stderr_lines})
    }
}
