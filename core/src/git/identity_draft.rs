//! GD015 explicitly selected direct local identity only. Never read effective
//! environment/global identities or save configuration / execute a commit.
use super::*;
use super::config_overview::{records,is_include};
use crate::pb::{IdentityLocalDraftReadQuery,IdentityLocalDraftReadResult,IdentityNativeObservation,DirectIdentityField,DirectIdentitySigning,LocalConfigQuery};

fn name_valid(v:&str)->bool{
    !v.is_empty()&&v.len()<=256&&v.trim()==v&&!v.chars().any(|c|c.is_control()||matches!(c,'<'|'>'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200e}'|'\u{200f}'))
}
fn email_valid(v:&str)->bool{
    if v.len()>256||v.trim()!=v{return false;}
    let Some((local,domain))=v.split_once('@')else{return false;};
    !local.is_empty()&&local.bytes().all(|b|b.is_ascii_alphanumeric()||b"._+-".contains(&b))&&
        !domain.is_empty()&&domain.split('.').all(|part|!part.is_empty()&&part.len()<=63&&part.as_bytes()[0].is_ascii_alphanumeric()&&part.as_bytes()[part.len()-1].is_ascii_alphanumeric()&&part.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'-'))
}
fn field(values:&[&[u8]],valid:fn(&str)->bool)->(DirectIdentityField,String){
    match values{
        []=>(DirectIdentityField::DirectIdentityMissing,String::new()),
        [v] if v.is_empty()=>(DirectIdentityField::DirectIdentityMissing,String::new()),
        [v]=>match std::str::from_utf8(v).ok().filter(|s|valid(s)){
            Some(v)=>(DirectIdentityField::DirectIdentityValid,v.into()),None=>(DirectIdentityField::DirectIdentityInvalid,String::new())
        },
        _=>(DirectIdentityField::DirectIdentityAmbiguous,String::new()),
    }
}
const PRIVATE_IDENT_DATE:&str="@1700000000 +0000";
fn native_observation(stage:&str,code:Option<i32>,out:&[u8],err:&[u8])->IdentityNativeObservation{
    IdentityNativeObservation{stage:stage.into(),exit_observed:code.is_some(),exit_status:code.unwrap_or_default(),stdout_bytes:out.len() as u32,stderr_bytes:err.len() as u32}
}
fn verified_identity(code:Option<i32>,out:&[u8],err:&[u8],expected:&str)->bool{
    code==Some(0)&&err.is_empty()&&std::str::from_utf8(out).ok().is_some_and(|v|
        v.strip_suffix("\r\n").or_else(||v.strip_suffix('\n')).is_some_and(|line|line==expected))
}
impl Git {
    pub async fn identity_local_draft_read(&self,ctx:&Context,q:&IdentityLocalDraftReadQuery,cancel:Cancel)->Result<IdentityLocalDraftReadResult>{
        if !q.explicitly_read_direct_identity{return Err(failure(ErrorCode::TrustRequired,"读取直接本地个人身份字段须明确确认"));}
        let request=LocalConfigQuery{tree_id:q.tree_id.clone()};
        let (raw,seal)=Box::pin(self.direct_config_records_observed(ctx,&request,&cancel)).await?;
        let rows=records(&raw)?;
        let selected=|key:&[u8]|rows.iter().filter(|(k,_)|*k==key).map(|(_,v)|*v).collect::<Vec<_>>();
        let names=selected(b"user.name");let emails=selected(b"user.email");let signing=selected(b"commit.gpgsign");
        let (name_state,local_name)=field(&names,name_valid);let (email_state,local_email)=field(&emails,email_valid);
        let signing_state=match signing.as_slice(){
            []=>DirectIdentitySigning::Missing,
            [v] if *v==b"true"=>DirectIdentitySigning::True,
            [v] if *v==b"false"=>DirectIdentitySigning::False,
            [_]=>DirectIdentitySigning::OtherHidden,
            _=>DirectIdentitySigning::Ambiguous,
        };
        let mut result=IdentityLocalDraftReadResult{tree_id:q.tree_id.clone(),direct_scope_observed:true,
            name_state:name_state as i32,email_state:email_state as i32,local_name,local_email,name_count:names.len() as u32,email_count:emails.len() as u32,
            signing_state:signing_state as i32,include_count:rows.iter().filter(|(k,_)|is_include(k)).count() as u32,
            ..Default::default()};
        if name_state==DirectIdentityField::DirectIdentityValid&&email_state==DirectIdentityField::DirectIdentityValid {
            let scratch=Self::private_git_cache(ctx,None)?;let path=scratch.path();
            let config=path.join("empty-global-identity");std::fs::OpenOptions::new().write(true).create_new(true).open(&config).map_err(|_|failed())?;
            // Git for Windows does not consistently interpret Rust's extended
            // canonical path prefix in Git-facing environment variables. Use
            // the same native absolute path conversion as GIT_DIR everywhere.
            let native_path=crate::history_index::git_path(path)?;
            let native_config=crate::history_index::git_path(&config)?;
            let isolated=|args:&[String]|{
                let mut command=self.command(Some(path),args);
                command.env("HOME",&native_path).env("USERPROFILE",&native_path).env("XDG_CONFIG_HOME",&native_path).env("GIT_CONFIG_GLOBAL",&native_config);
                command
            };
            let args=["init","--bare","--quiet","--template=","--initial-branch=main",&format!("--object-format={}",ctx.repo.object_format),"."].map(str::to_owned);
            let (status,out,err)=Box::pin(self.run_child_diagnostic(isolated(&args),None,cancel.clone(),Duration::from_secs(8),true,None,2048,true)).await?;
            result.native_observations.push(native_observation("init",status,&out,&err));
            if status==Some(0)&&err.is_empty()&&out.is_empty(){
                // This is literal validation in a private repository, not
                // actual author/committer selection, timestamp or effective identity.
                let expected=format!("{} <{}> 1700000000 +0000",result.local_name,result.local_email);
                result.native_check_attempted=true;
                for (var,stage,author) in [("GIT_AUTHOR_IDENT","author",true),("GIT_COMMITTER_IDENT","committer",false)]{
                    let args=["var".to_owned(),var.to_owned()];let mut command=isolated(&args);
                    command.env("GIT_DIR",&native_path)
                        .env("GIT_AUTHOR_NAME",&result.local_name).env("GIT_AUTHOR_EMAIL",&result.local_email).env("GIT_AUTHOR_DATE",PRIVATE_IDENT_DATE)
                        .env("GIT_COMMITTER_NAME",&result.local_name).env("GIT_COMMITTER_EMAIL",&result.local_email).env("GIT_COMMITTER_DATE",PRIVATE_IDENT_DATE);
                    let (code,output,err)=Box::pin(self.run_child_diagnostic(command,None,cancel.clone(),Duration::from_secs(8),true,None,2048,true)).await?;
                    result.native_observations.push(native_observation(stage,code,&output,&err));
                    let verified=verified_identity(code,&output,&err,&expected);
                    if author{result.native_author_verified=verified;}else{result.native_committer_verified=verified;}
                }
            }
        }
        let (again,again_seal)=Box::pin(self.direct_config_records_observed(ctx,&request,&cancel)).await?;
        if raw!=again||seal!=again_seal{return Err(failure(ErrorCode::StaleContext,"实际直接身份配置已变化；请重新读取"));}
        Ok(result)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test] fn native_identity_requires_exact_single_line_and_clean_success(){
        let expected="Fixture Author <fixture@example.invalid> 1700000000 +0000";
        let lf=format!("{expected}\n");let crlf=format!("{expected}\r\n");
        assert!(verified_identity(Some(0),lf.as_bytes(),b"",expected));
        assert!(verified_identity(Some(0),crlf.as_bytes(),b"",expected));
        assert!(!verified_identity(Some(1),lf.as_bytes(),b"",expected));
        assert!(!verified_identity(Some(0),lf.as_bytes(),b"warning",expected));
        assert!(!verified_identity(Some(0),expected.as_bytes(),b"",expected));
        assert!(!verified_identity(Some(0),format!("{expected}\nextra\n").as_bytes(),b"",expected));
        assert!(!verified_identity(Some(0),b"Fixture Other <fixture@example.invalid> 1700000000 +0000\n",b"",expected));
    }
    #[test] fn literal_fields_are_bounded_and_duplicate_values_hidden(){
        assert!(name_valid("Fixture Author"));assert!(email_valid("fixture+test@example.invalid"));
        for bad in [""," bad","line\nbreak","bad<name","bad\u{202e}"]{assert!(!name_valid(bad));}
        for bad in ["","no-at","x@y@z","x@-bad.example","x y@domain"]{assert!(!email_valid(bad));}
        assert_eq!(field(&[b"a",b"b"],name_valid),(DirectIdentityField::DirectIdentityAmbiguous,String::new()));
    }
}
