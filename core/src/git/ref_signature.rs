//! Fixed local ref resolution and signature presence, not cryptographic verification.
use super::*;
mod ssh_verify;
use crate::pb::{ExactRefQuery,ExactRefResults,ExactRefRow,SignatureMetadataQuery,SignatureMetadata};

fn safe_name(name:&str)->bool{
    !name.is_empty() && name.len()<=240 && !name.starts_with('-') && name.trim()==name &&
        !name.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')) &&
        !name.contains(['~','^',':','?','*','[','\\']) && !name.contains("..") && !name.contains("@{")
}
// Exact, non-secret, ordinary direct tag scope. Never use a display
// label (which can be masked/truncated) as a command operand.
pub(super) fn safe_tag_ref(name:&str)->bool {
    let Some(tail)=name.strip_prefix("refs/tags/")else{return false;};
    safe_name(name)&&display(name,240)==name&&
        tail.split('/').all(|part|!part.is_empty()&&!part.starts_with('.')&&!part.ends_with('.')&&!part.to_ascii_lowercase().ends_with(".lock")&&
            part.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b)))
}
fn armor(raw:&[u8])->&'static str{
    if raw==b"-----BEGIN PGP SIGNATURE-----"{ "openpgp" }
    else if raw==b"-----BEGIN SSH SIGNATURE-----"{ "ssh" }
    else if raw==b"-----BEGIN SIGNED MESSAGE-----"{ "x509" }
    else {"unknown"}
}
// Read only the verified annotated object's display body, never its
// header/tagger, signature armor or raw bytes. Unknown/non-UTF8 material and
// suspected credentials are withheld as a whole; this is a bounded preview,
// not a claim that all sensitive material can be detected.
fn annotation_excerpt(raw:&[u8])->Result<(String,bool,bool)>{
    let split=raw.windows(2).position(|w|w==b"\n\n").ok_or_else(failed)?;
    let body=&raw[split+2..];let mut offset=0usize;let mut end=body.len();
    for line in body.split_inclusive(|b|*b==b'\n'){
        let text=line.strip_suffix(b"\n").unwrap_or(line);
        let trimmed=&text[text.iter().position(|b|!b.is_ascii_whitespace()).unwrap_or(text.len())..];
        // Even malformed or unfamiliar armor is not annotation display.
        let marker=trimmed.to_ascii_uppercase();if marker.windows(8).any(|w|w==b"-----END"){return Ok((String::new(),true,false));}if marker.windows(10).any(|w|w==b"-----BEGIN"){end=offset;break;}offset+=line.len();
    }
    let body=&body[..end];let body=body.strip_suffix(b"\n").unwrap_or(body);
    let Ok(text)=std::str::from_utf8(body)else{return Ok((String::new(),true,false));};
    if crate::commit_review::content_hint(body)!=crate::commit_review::ContentHint::Clear||body.contains(&b'@')||display(text,512)=="[敏感内容已隐藏]"{return Ok((String::new(),true,false));}
    let mut result=String::new();let mut remaining=512usize;let mut truncated=false;
    for (i,line) in text.split('\n').enumerate(){
        if i==8||remaining==0{truncated=true;break;}
        if i>0{result.push('\n');remaining-=1;}
        let shown=display(line,remaining);if line.chars().count()>remaining{
            // display's ellipsis is a display marker, not proof of raw length.
            result.extend(shown.chars().take(remaining));truncated=true;break;
        }
        remaining=remaining.saturating_sub(shown.chars().count());result.push_str(&shown);
    }
    Ok((result,false,truncated))
}
#[cfg(test)]
mod annotation_tests{
    use super::*;
    #[test]
    fn bounded_annotation_never_includes_armor_or_suspect_body(){
        let valid=b"object fixture\n\npublic note\n-----BEGIN PGP SIGNATURE-----\nfixture-payload\n-----END PGP SIGNATURE-----\n";
        assert_eq!(annotation_excerpt(valid).unwrap(),("public note".into(),false,false));
        let malformed=b"object fixture\n\nunknown payload\n-----END SSH SIGNATURE-----\n";
        assert_eq!(annotation_excerpt(malformed).unwrap(),(String::new(),true,false));
        assert_eq!(annotation_excerpt(b"object fixture\n\nordinary\ntoken=fixture-secret\n").unwrap(),(String::new(),true,false));
        let long=format!("object fixture\n\n{}\n","x".repeat(700));assert_eq!(annotation_excerpt(long.as_bytes()).unwrap(),("x".repeat(512),false,true));
    }
}
impl Git{
    pub async fn exact_refs(&self,ctx:&Context,q:&ExactRefQuery,cancel:Cancel)->Result<ExactRefResults>{
        if q.inputs.is_empty()||q.inputs.len()>10||q.tags_only&&!q.reachable{return Err(invalid());}
        if q.reachable{return Box::pin(self.reachable_ref_names(ctx,q,cancel)).await;}
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        let scratch=self.private_object_view(ctx,&cancel).await?;
        let private=scratch.path();
        let mut result=ExactRefResults{tree_id:q.tree_id.clone(),rows:vec![],..Default::default()};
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
    async fn reachable_ref_names(&self,ctx:&Context,q:&ExactRefQuery,c:Cancel)->Result<ExactRefResults>{
        if q.inputs.iter().any(|s|!is_oid(s,ctx.oid_len)){return Err(invalid());}
        if ctx.repo.tree_id!=q.tree_id{return Err(failure(ErrorCode::StaleContext,"工作树已切换"));}
        super::fixed_graph::graph_layout(ctx)?;let cfg=self.draft_config(ctx,&c).await?;
        self.check_context(ctx,&q.tree_id,&c).await?;self.graph_shallow_guard(ctx,&c).await?;
        let view=self.private_object_view(ctx,&c).await?;let dir=view.path();
        let mut args=vec!["for-each-ref","--sort=refname","--count=201","--format=%(refname)%00%(objectname)%00%(symref)","refs/tags"];
        if !q.tags_only{args.extend(["refs/heads","refs/remotes"]);}
        let raw=self.query(&ctx.cwd,&args,&c).await?;
        let mut seed=vec![];let mut seen=HashSet::new();
        for line in raw.split(|b|*b==b'\n').filter(|v|!v.is_empty()){
            if seen.len()==200{return Err(limited());}
            let f=line.split(|b|*b==0).collect::<Vec<_>>();if f.len()!=3{return Err(failed());}
            let name=std::str::from_utf8(f[0]).map_err(|_|unsupported())?;let id=std::str::from_utf8(f[1]).map_err(|_|failed())?;
            if !safe_name(name)||display(name,240)!=name||name.bytes().any(|b|b.is_ascii_whitespace())||!is_oid(id,ctx.oid_len)||!seen.insert(name){return Err(unsupported());}
            if !f[2].is_empty(){continue;}
            seed.extend_from_slice(format!("create {name} {id}\n").as_bytes());
        }
        if !seed.is_empty(){let (code,_)=self.run_child(self.command(Some(dir),&["update-ref".into(),"--stdin".into()]),Some(seed),c.clone(),Duration::from_secs(8),true,None,4096).await?;
            if code!=Some(0){return Err(failed());}}
        let mut result=ExactRefResults{tree_id:q.tree_id.clone(),rows:vec![],reachable:true,tags_only:q.tags_only};
        for oid in &q.inputs{
            let mut row=ExactRefRow{input:oid.clone(),oid:oid.clone(),..Default::default()};
            let (code,raw)=self.run_status(Some(dir),&["cat-file".into(),"-t".into(),oid.clone()],c.clone()).await?;
            if code!=Some(0){result.rows.push(row);continue;}
            row.object_type=line(&raw)?;if row.object_type!="commit"{result.rows.push(row);continue;}
            row.commit_oid=oid.clone();
            let value=line(&self.query(dir,&["name-rev","--name-only",oid],&c).await?)?;
            if value!="undefined"||seen.contains("refs/heads/undefined"){
                let split=value.find(['~','^']).unwrap_or(value.len());let base=&value[..split];
                if !safe_name(base)||display(&value,512)!=value||value.len()>512{return Err(unsupported());}
                let mut rest=&value[split..];let mut distance=0u32;
                while !rest.is_empty(){
                    let op=rest.as_bytes()[0];rest=&rest[1..];let end=rest.find(['~','^']).unwrap_or(rest.len());let num=&rest[..end];
                    let count=num.parse::<u32>().ok().filter(|v|*v<=100000).ok_or_else(failed)?;
                    distance=distance.checked_add(if op==b'~'{count}else{u32::from(count!=0)}).ok_or_else(limited)?;rest=&rest[end..];
                }
                if distance>100000{return Err(limited());}
                let expr=format!("{value}^{{commit}}");let out=self.query(dir,&["rev-parse","--verify",&expr],&c).await?;
                if line(&out)?!=*oid{return Err(failed());}row.reachable_name=value;row.distance=distance;
            }
            result.rows.push(row);
        }
        if self.query(&ctx.cwd,&args,&c).await?!=raw{return Err(failure(ErrorCode::StaleContext,"引用已变化，请刷新"));}
        self.graph_shallow_guard(ctx,&c).await?;self.check_context(ctx,&q.tree_id,&c).await?;cfg.recheck(&c).await?;super::fixed_graph::graph_layout(ctx)?;
        Ok(result)
    }
    async fn signature_verified_object(&self,private:&Path,oid:&str,cancel:&Cancel)->Result<(String,Vec<u8>)>{
        let kind=line(&self.query(private,&["cat-file","-t",oid],cancel).await?)?;
        if !matches!(kind.as_str(),"commit"|"tag"|"tree"|"blob"){return Err(unsupported());}
        let size=line(&self.query(private,&["cat-file","-s",oid],cancel).await?)?.parse::<usize>().map_err(|_|failed())?;
        if size>128*1024{return Err(limited());}
        let args=["cat-file",kind.as_str(),oid].map(str::to_owned);
        let (code,raw)=self.run_child(self.command(Some(private),&args),None,cancel.clone(),Duration::from_secs(15),true,None,128*1024).await?;
        if code!=Some(0)||raw.len()!=size{return Err(failed());}
        let args=["hash-object","-t",&kind,"--stdin"].map(str::to_owned);
        let (code,digest)=Box::pin(self.run_child(self.command(Some(private),&args),Some(raw.clone()),cancel.clone(),Duration::from_secs(8),true,None,256)).await?;
        if code!=Some(0)||line(&digest)?!=oid{return Err(failure(ErrorCode::Unsupported,"对象内容哈希与选中标识不一致"));}
        Ok((kind,raw))
    }
    pub async fn signature_metadata(&self,ctx:&Context,q:&SignatureMetadataQuery,cancel:Cancel)->Result<SignatureMetadata>{
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        if !is_oid(&q.oid,ctx.oid_len){return Err(invalid());}
        let identity=preview_context_identity(ctx)?;
        if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"签名对象所属仓库已改变"));}
        super::fixed_graph::graph_layout(ctx)?;let cfg=Box::pin(self.draft_config(ctx,&cancel)).await?;
        let scratch=self.private_object_view(ctx,&cancel).await?;
        let private=scratch.path();
        // Refuse non-signature object types before reading bytes. Exact
        // lightweight-tag target proof uses the separate tagged route.
        let expected=line(&self.query(private,&["cat-file","-t",&q.oid],&cancel).await?)?;
        if !matches!(expected.as_str(),"commit"|"tag"){return Err(unsupported());}
        let (kind,raw)=Box::pin(self.signature_verified_object(private,&q.oid,&cancel)).await?;
        if kind!=expected{return Err(failed());}
        let split=raw.windows(2).position(|w|w==b"\n\n").ok_or_else(failed)?;
        let header=&raw[..split];let body=&raw[split+2..];
        let mut result=SignatureMetadata{tree_id:q.tree_id.clone(),oid:q.oid.clone(),object_type:kind.clone(),object_hash_verified:true,..Default::default()};
        if kind=="commit"{
            let rows=header.split(|b|*b==b'\n').collect::<Vec<_>>();
            for (i,row) in rows.iter().enumerate(){
                if let Some(value)=row.strip_prefix(b"gpgsig ").or_else(||row.strip_prefix(b"gpgsig-sha256 ")){
                    let hint=armor(value);let closing=match hint{"openpgp"=>b"-----END PGP SIGNATURE-----".as_slice(),"ssh"=>b"-----END SSH SIGNATURE-----","x509"=>b"-----END SIGNED MESSAGE-----",_=>b""};
                    let continuations=rows[i+1..].iter().take_while(|v|v.starts_with(b" ")).collect::<Vec<_>>();
                    let complete=!closing.is_empty()&&continuations.last().is_some_and(|v|v.strip_prefix(b" ")==Some(closing));
                    if result.present{result.envelope_complete=false;result.format_hint="unknown".into();}else{result.format_hint=hint.into();result.envelope_complete=complete;}
                    result.present=true;
                }
            }
        }else{
            let target=header.split(|b|*b==b'\n').next().and_then(|r|r.strip_prefix(b"object ")).ok_or_else(failed)?;
            let target=std::str::from_utf8(target).map_err(|_|failed())?;
            if !is_oid(target,ctx.oid_len){return Err(failed());}
            let actual=line(&self.query(private,&["cat-file","-t",target],&cancel).await?)?;
            let declared=header.split(|b|*b==b'\n').nth(1).and_then(|v|v.strip_prefix(b"type ")).ok_or_else(failed)?;if declared!=actual.as_bytes(){return Err(failed());}result.target_type=actual;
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
                result.present=true;result.format_hint=hint.into();result.envelope_complete=true;
            }
        }
        result.verification_state=(if !result.present{"unsigned"}else if result.format_hint=="unknown"{"unknown_format"}else if !result.envelope_complete{"malformed_envelope"}else{"unverified"}).into();
        self.check_context(ctx,&q.tree_id,&cancel).await?;cfg.recheck(&cancel).await?;super::fixed_graph::graph_layout(ctx)?;
        if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"签名对象所属仓库已改变"));}
        if *cancel.borrow(){return Err(canceled());}
        Ok(result)
    }

    pub async fn tag_signature_review(&self,ctx:&Context,q:&crate::pb::TagSignatureReviewQuery,cancel:Cancel)->Result<crate::pb::TagSignatureReview>{
        use crate::pb::TagSignatureReview;
        let valid_kind=|s:&str|matches!(s,"commit"|"tag"|"tree"|"blob");
        let stale=||failure(ErrorCode::StaleContext,"所选标签、对象或仓库已变化，请重新选择");
        if !safe_tag_ref(&q.exact_ref)||!is_oid(&q.expected_oid,ctx.oid_len)||!valid_kind(&q.expected_type)||
            (!q.expected_commit_oid.is_empty()&&!is_oid(&q.expected_commit_oid,ctx.oid_len)){return Err(invalid());}
        if q.tree_id!=ctx.repo.tree_id{return Err(stale());}
        let identity=preview_context_identity(ctx)?;
        if ctx.opened_identity!=Some(identity){return Err(stale());}
        super::fixed_graph::graph_layout(ctx)?;let cfg=Box::pin(self.draft_config(ctx,&cancel)).await?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        let scratch=self.private_object_view(ctx,&cancel).await?;let private=scratch.path();
        self.query(private,&["check-ref-format",&q.exact_ref],&cancel).await?;
        let args=["for-each-ref","--sort=refname","--count=2","--format=%(refname)%00%(objectname)%00%(objecttype)%00%(*objectname)%00%(*objecttype)%00%(symref)",&q.exact_ref];
        let initial=self.query(&ctx.cwd,&args,&cancel).await?;
        let record=initial.strip_suffix(b"\n").ok_or_else(stale)?;
        if record.contains(&b'\n'){return Err(stale());}
        let fields=record.split(|b|*b==0).collect::<Vec<_>>();
        if fields.len()!=6||fields[0]!=q.exact_ref.as_bytes()||fields[1]!=q.expected_oid.as_bytes()||fields[2]!=q.expected_type.as_bytes()||!fields[5].is_empty(){return Err(stale());}
        let peeled=std::str::from_utf8(fields[3]).map_err(|_|failed())?;
        let peeled_kind=std::str::from_utf8(fields[4]).map_err(|_|failed())?;
        if peeled.is_empty()!=peeled_kind.is_empty()||(!peeled.is_empty()&&(!is_oid(peeled,ctx.oid_len)||!valid_kind(peeled_kind))){return Err(stale());}
        let commit=if q.expected_type=="commit"{q.expected_oid.as_str()}else if q.expected_type=="tag"&&peeled_kind=="commit"{peeled}else{""};
        if commit!=q.expected_commit_oid{return Err(stale());}
        let (target,kind,metadata,annotation)=if q.expected_type=="tag"{
            let signed=Box::pin(self.signature_metadata(ctx,&SignatureMetadataQuery{tree_id:q.tree_id.clone(),oid:q.expected_oid.clone()},cancel.clone())).await?;
            if signed.object_type!="tag"||signed.target_oid!=peeled||signed.target_type!=peeled_kind||signed.helper_executed||!signed.object_hash_verified{return Err(stale());}
            let (kind,_)=Box::pin(self.signature_verified_object(private,&signed.target_oid,&cancel)).await?;
            if kind!=signed.target_type{return Err(stale());}
            let (tag_type,raw)=Box::pin(self.signature_verified_object(private,&q.expected_oid,&cancel)).await?;if tag_type!="tag"{return Err(stale());}
            let excerpt=annotation_excerpt(&raw)?;
            (signed.target_oid.clone(),kind,Some(signed),Some(excerpt))
        }else{
            if !peeled.is_empty(){return Err(stale());}
            // A lightweight tag directly points to an object. Hash that
            // object but do NOT parse or attribute its commit signature.
            let (kind,_)=Box::pin(self.signature_verified_object(private,&q.expected_oid,&cancel)).await?;
            if kind!=q.expected_type{return Err(stale());}
            (q.expected_oid.clone(),kind,None,None)
        };
        self.check_context(ctx,&q.tree_id,&cancel).await?;cfg.recheck(&cancel).await?;super::fixed_graph::graph_layout(ctx)?;
        if self.query(&ctx.cwd,&args,&cancel).await?!=initial||preview_context_identity(ctx)?!=identity{return Err(stale());}
        if *cancel.borrow(){return Err(canceled());}
        let annotation_observed=annotation.is_some();let (annotation_excerpt,annotation_redacted,annotation_truncated)=annotation.unwrap_or_default();
        Ok(TagSignatureReview{query:Some(q.clone()),has_tag_object:metadata.is_some(),target_oid:target,target_type:kind,
            target_hash_verified:true,tag_metadata:metadata,verifier_executed:false,annotation_observed,annotation_excerpt,annotation_redacted,annotation_truncated})
    }
}
