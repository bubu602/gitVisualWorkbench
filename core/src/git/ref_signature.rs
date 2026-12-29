//! Fixed local ref resolution and signature presence, not cryptographic verification.
use super::*;
use crate::pb::{ExactRefQuery,ExactRefResults,ExactRefRow,SignatureMetadataQuery,SignatureMetadata};

fn safe_name(name:&str)->bool{
    !name.is_empty() && name.len()<=240 && !name.starts_with('-') && name.trim()==name &&
        !name.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')) &&
        !name.contains(['~','^',':','?','*','[','\\']) && !name.contains("..") && !name.contains("@{")
}
fn armor(raw:&[u8])->&'static str{
    if raw==b"-----BEGIN PGP SIGNATURE-----"{ "openpgp" }
    else if raw==b"-----BEGIN SSH SIGNATURE-----"{ "ssh" }
    else if raw==b"-----BEGIN SIGNED MESSAGE-----"{ "x509" }
    else {"unknown"}
}
impl Git{
    pub async fn exact_refs(&self,ctx:&Context,q:&ExactRefQuery,cancel:Cancel)->Result<ExactRefResults>{
        if q.inputs.is_empty()||q.inputs.len()>10{return Err(invalid());}
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        let scratch=self.private_object_view(ctx,&cancel).await?;
        let private=scratch.path();
        let mut result=ExactRefResults{tree_id:q.tree_id.clone(),rows:vec![]};
        for name in &q.inputs{
            let mut row=ExactRefRow{input:name.clone(),..Default::default()};
            if is_oid(name,ctx.oid_len){
                row.oid=name.clone();
                let (code,_)=self.run_status(Some(private),&["cat-file".into(),"-t".into(),name.clone()],cancel.clone()).await?;
                if code!=Some(0){result.rows.push(row);continue;}
                let args=["for-each-ref","--count=21","--format=%(refname)",&format!("--points-at={name}"),"refs/heads","refs/tags"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
                let (code,raw)=self.run_status(Some(&ctx.cwd),&args,cancel.clone()).await?;
                if code!=Some(0){return Err(failed());}
                if !raw.is_empty(){
                    for n in line(&raw)?.split('\n'){
                        if !safe_name(n)||!n.starts_with("refs/heads/")&&!n.starts_with("refs/tags/"){return Err(unsupported());}
                        if row.names.len()==20{row.truncated=true;break;}
                        row.names.push(n.into());
                    }
                }
            }else{
                if !safe_name(name)||name.starts_with("refs/")&&!name.starts_with("refs/heads/")&&!name.starts_with("refs/tags/"){return Err(invalid());}
                let names=if name.starts_with("refs/"){vec![name.clone()]}else{vec![format!("refs/heads/{name}"),format!("refs/tags/{name}")]};
                for candidate in names{
                    let (code,_)=self.run_status(Some(private),&["check-ref-format".into(),candidate.clone()],cancel.clone()).await?;
                    if code!=Some(0){return Err(invalid());}
                    let (exists,_)=self.run_status(Some(&ctx.cwd),&["show-ref".into(),"--exists".into(),candidate.clone()],cancel.clone()).await?;
                    if exists==Some(2){continue;}
                    if exists!=Some(0){return Err(failed());}
                    let (code,raw)=self.run_status(Some(&ctx.cwd),&["show-ref".into(),"--verify".into(),"--hash".into(),candidate.clone()],cancel.clone()).await?;
                    if code!=Some(0){return Err(failed());}
                    let value=line(&raw)?;
                    if !is_oid(&value,ctx.oid_len){return Err(failed());}
                    if !row.names.is_empty(){row.ambiguous=true;row.oid.clear();}
                    else{row.oid=value;}
                    row.names.push(candidate);
                }
            }
            if !row.oid.is_empty(){
                let (code,raw)=self.run_status(Some(private),&["cat-file".into(),"-t".into(),row.oid.clone()],cancel.clone()).await?;
                if code==Some(0){
                    row.object_type=line(&raw)?;
                    if !matches!(row.object_type.as_str(),"commit"|"tag"|"tree"|"blob"){return Err(unsupported());}
                    if row.object_type=="commit"{row.commit_oid=row.oid.clone();}
                    if row.object_type=="tag"{
                        let expr=format!("{}^{{commit}}",row.oid);
                        let (code,raw)=self.run_status(Some(private),&["rev-parse".into(),"--verify".into(),expr],cancel.clone()).await?;
                        if code==Some(0){let id=line(&raw)?;if !is_oid(&id,ctx.oid_len){return Err(failed());}row.commit_oid=id;}
                    }
                }else if !row.names.is_empty(){return Err(failed());}
            }
            result.rows.push(row);
        }
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        Ok(result)
    }
    pub async fn signature_metadata(&self,ctx:&Context,q:&SignatureMetadataQuery,cancel:Cancel)->Result<SignatureMetadata>{
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if !is_oid(&q.oid,ctx.oid_len){return Err(invalid());}
        let scratch=self.private_object_view(ctx,&cancel).await?;
        let private=scratch.path();
        let kind=line(&self.query(private,&["cat-file","-t",&q.oid],&cancel).await?)?;
        if !matches!(kind.as_str(),"commit"|"tag"){return Err(unsupported());}
        let size=line(&self.query(private,&["cat-file","-s",&q.oid],&cancel).await?)?.parse::<usize>().map_err(|_|failed())?;
        if size>128*1024{return Err(limited());}
        let args=["cat-file",kind.as_str(),&q.oid].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,raw)=self.run_child(self.command(Some(private),&args),None,cancel.clone(),Duration::from_secs(15),true,None,128*1024).await?;
        if code!=Some(0)||raw.len()!=size{return Err(failed());}
        let split=raw.windows(2).position(|w|w==b"\n\n").ok_or_else(failed)?;
        let header=&raw[..split];let body=&raw[split+2..];
        let mut result=SignatureMetadata{tree_id:q.tree_id.clone(),oid:q.oid.clone(),object_type:kind.clone(),..Default::default()};
        if kind=="commit"{
            for row in header.split(|b|*b==b'\n'){
                if let Some(value)=row.strip_prefix(b"gpgsig ").or_else(||row.strip_prefix(b"gpgsig-sha256 ")){
                    let hint=armor(value);
                    if result.present&&result.format_hint!=hint{result.format_hint="unknown".into();}
                    else{result.format_hint=hint.into();}
                    result.present=true;
                }
            }
        }else{
            let target=header.split(|b|*b==b'\n').next().and_then(|r|r.strip_prefix(b"object ")).ok_or_else(failed)?;
            let target=std::str::from_utf8(target).map_err(|_|failed())?;
            if !is_oid(target,ctx.oid_len){return Err(failed());}
            let _=self.query(private,&["cat-file","-t",target],&cancel).await?;
            result.target_oid=target.into();
            // Only an exact terminal matching armor envelope is a tag marker.
            // A prose mention or a truncated begin line is not a signature.
            let trimmed=body.strip_suffix(b"\n").unwrap_or(body);
            let mut lines=trimmed.rsplit(|b|*b==b'\n');
            let hint=match lines.next(){
                Some(b"-----END PGP SIGNATURE-----")=>"openpgp",
                Some(b"-----END SSH SIGNATURE-----")=>"ssh",
                Some(b"-----END SIGNED MESSAGE-----")=>"x509",
                _=>"unknown",
            };
            if hint!="unknown"&&lines.any(|row|armor(row)==hint){
                result.present=true;result.format_hint=hint.into();
            }
        }
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        Ok(result)
    }
}
