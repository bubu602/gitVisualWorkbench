//! GD015 explicitly selected direct local identity only. Never read effective
//! environment/global identities or save configuration / execute a commit.
use super::*;
use super::config_overview::{records,is_include};
use crate::pb::{IdentityLocalDraftReadQuery,IdentityLocalDraftReadResult,DirectIdentityField,DirectIdentitySigning,LocalConfigQuery};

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
            let isolated=|args:&[String]|{
                let mut command=self.command(Some(path),args);
                command.env("HOME",path).env("USERPROFILE",path).env("XDG_CONFIG_HOME",path).env("GIT_CONFIG_GLOBAL",&config);
                command
            };
            let args=["init","--bare","--template=","--initial-branch=main",&format!("--object-format={}",ctx.repo.object_format),"."].map(str::to_owned);
            let (status,_)=Box::pin(self.run_child(isolated(&args),None,cancel.clone(),Duration::from_secs(8),true,None,2048)).await?;
            if status==Some(0){
                let expected=format!("{} <{}> ",result.local_name,result.local_email);
                result.native_check_attempted=true;
                for (var,author) in [("GIT_AUTHOR_IDENT",true),("GIT_COMMITTER_IDENT",false)]{
                    let args=["var".to_owned(),var.to_owned()];let mut command=isolated(&args);
                    command.env("GIT_DIR",crate::history_index::git_path(path)?)
                        .env("GIT_AUTHOR_NAME",&result.local_name).env("GIT_AUTHOR_EMAIL",&result.local_email)
                        .env("GIT_COMMITTER_NAME",&result.local_name).env("GIT_COMMITTER_EMAIL",&result.local_email);
                    let (code,output)=Box::pin(self.run_child(command,None,cancel.clone(),Duration::from_secs(8),true,None,2048)).await?;
                    let verified=code==Some(0)&&std::str::from_utf8(&output).ok().is_some_and(|v|v.lines().count()==1&&v.starts_with(&expected));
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
    #[test] fn literal_fields_are_bounded_and_duplicate_values_hidden(){
        assert!(name_valid("Fixture Author"));assert!(email_valid("fixture+test@example.invalid"));
        for bad in [""," bad","line\nbreak","bad<name","bad\u{202e}"]{assert!(!name_valid(bad));}
        for bad in ["","no-at","x@y@z","x@-bad.example","x y@domain"]{assert!(!email_valid(bad));}
        assert_eq!(field(&[b"a",b"b"],name_valid),(DirectIdentityField::DirectIdentityAmbiguous,String::new()));
    }
}
