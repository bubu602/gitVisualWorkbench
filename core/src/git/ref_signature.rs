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
