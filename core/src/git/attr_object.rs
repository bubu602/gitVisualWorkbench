//! Immutable object metadata and committed attributes in an isolated view.
use super::*;
use crate::pb::{CommitAttribute, CommitAttributes, CommitAttributesQuery, ObjectMetadata, ObjectMetadataQuery};
use super::content_search::{valid_path, literal_os_path, path_blob, snippet};

fn parse_attributes(raw:&[u8], path:&[u8])->Result<Vec<CommitAttribute>> {
    if raw.is_empty(){return Ok(vec![]);}
    let body=raw.strip_suffix(&[0]).ok_or_else(failed)?;
    let rows=body.split(|b|*b==0).collect::<Vec<_>>();
    if rows.len()%3!=0{return Err(failed());}
    if rows.len()>768{return Err(limited());}
    let mut names=HashSet::new();let mut result=Vec::new();
    for row in rows.chunks_exact(3){
        if row[0]!=path||row[1].is_empty()||row[1].len()>128||!row[1].iter().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'-'|b'_'|b'.'))||!names.insert(row[1]) {return Err(failed());}
        let name=std::str::from_utf8(row[1]).map_err(|_|failed())?;
        let (value,masked)=snippet(row[2]);
        // Match credential-bearing attribute names across separator variants.
        // Also conceal URI-like values and raw control characters rather than
        // turning a potentially credential-bearing endpoint into display text.
        let compact=name.to_ascii_lowercase().replace(['-','_','.'],"");
        let suspect=["password","passwd","token","secret","credential","authorization","privatekey","apikey","accesskey","clientsecret","bearer"]
            .iter().any(|s|compact.contains(s))||compact=="auth"||
            row[2].windows(3).any(|b|b==b"://")||
            std::str::from_utf8(row[2]).map(|v|v.chars().any(|c|c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))).unwrap_or(true);
        result.push(CommitAttribute{name:name.into(),value:if suspect{"[敏感内容已隐藏]".into()}else{value},masked:masked||suspect});
    }
    Ok(result)
}

impl Git {
    /// Object type inspection itself may inflate a malicious delta chain.
    /// Apply the same resource watcher and small output cap as graph queries.
    pub(super) async fn immutable_object_type(&self,dir:&Path,oid:&str,len:usize,cancel:&Cancel)->Result<String>{
        if !is_oid(oid,len)||oid.bytes().all(|b|b==b'0'){return Err(invalid());}
        let args=["cat-file","-t",oid].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,raw)=self.run_child(self.command(Some(dir),&args),None,cancel.clone(),Duration::from_secs(15),true,None,128).await?;
        if code!=Some(0){return Err(failed());}
        let kind=line(&raw)?;
        if !matches!(kind.as_str(),"commit"|"tree"|"blob"|"tag"){return Err(failed());}
        Ok(kind)
    }
    pub async fn commit_attributes(&self,ctx:&Context,q:&CommitAttributesQuery,cancel:Cancel)->Result<CommitAttributes>{
        if !is_oid(&q.oid,ctx.oid_len)||!valid_path(&q.path_key){return Err(invalid());}
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        let view=self.private_object_view(ctx,&cancel).await?;let dir=view.path();
        if self.immutable_object_type(dir,&q.oid,ctx.oid_len,&cancel).await?!="commit"{return Err(invalid());}
        let args=["--literal-pathspecs","ls-tree","-z","--full-tree",&q.oid,"--"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let mut command=self.command(Some(dir),&args);command.arg(literal_os_path(&q.path_key)?);
        let (code,raw)=self.run_child(command,None,cancel.clone(),Duration::from_secs(15),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let (_,blob_oid)=path_blob(&raw,&q.path_key,ctx.oid_len)?;
        if self.immutable_object_type(dir,&blob_oid,ctx.oid_len,&cancel).await?!="blob"{return Err(invalid());}
        let source=format!("--source={}",q.oid);
        let args=["check-attr",&source,"--all","-z","--stdin"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let mut input=q.path_key.clone();input.push(0);
        let (code,raw)=self.run_child(self.command(Some(dir),&args),Some(input),cancel.clone(),Duration::from_secs(15),true,None,64*1024).await?;
        if code!=Some(0){return Err(failure(ErrorCode::Unsupported,"固定提交属性查询失败（需要支持 check-attr --source 的 Git）"));}
        let attributes=parse_attributes(&raw,&q.path_key)?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        Ok(CommitAttributes{tree_id:q.tree_id.clone(),oid:q.oid.clone(),path_key:q.path_key.clone(),display_path:path_display(&q.path_key),blob_oid,attributes})
    }
    fn check_preview_metadata_scope(ctx:&Context,q:&ObjectMetadataQuery)->Result<()>{
        let Some(scope)=q.preview.as_ref()else{return Ok(());};
        let stale=||failure(ErrorCode::StaleContext,"原文件差异或所选对象已失效，请重新读取");
        let cached=ctx.preview.as_ref().ok_or_else(stale)?;let h=&cached.header;let change=h.change.as_ref().ok_or_else(stale)?;
        if !h.metadata_only||!cached.rows.is_empty()||h.tree_id!=q.tree_id||h.snapshot_id!=scope.snapshot_id||
            h.oid!=scope.target_oid||h.base_oid!=scope.base_oid||change.path_key!=scope.path_key||
            preview_context_identity(ctx)?!=cached.identity{return Err(stale());}
        let (mode,oid)=if scope.newer{(change.new_mode,&change.new_oid)}else{(change.old_mode,&change.old_oid)};
        if !matches!(mode,0o100644|0o100755)||oid!=&q.oid{return Err(stale());}Ok(())
    }
    pub async fn object_metadata(&self,ctx:&Context,q:&ObjectMetadataQuery,cancel:Cancel)->Result<ObjectMetadata>{
        if !is_oid(&q.oid,ctx.oid_len)||q.oid.bytes().all(|b|b==b'0'){return Err(invalid());}
        self.check_context(ctx,&q.tree_id,&cancel).await?;Self::check_preview_metadata_scope(ctx,q)?;
        let view=self.private_object_view(ctx,&cancel).await?;let dir=view.path();
        let args=["cat-file","--batch-check=%(objectname) %(objecttype) %(objectsize)"].iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,raw)=self.run_child(self.command(Some(dir),&args),Some(format!("{}\n",q.oid).into_bytes()),cancel.clone(),Duration::from_secs(15),true,None,1024).await?;
        if code!=Some(0){return Err(failed());}
        let row=line(&raw)?;let f=row.split_ascii_whitespace().collect::<Vec<_>>();
        if f.len()!=3||f[0]!=q.oid||!matches!(f[1],"commit"|"tree"|"blob"|"tag")||!f[2].bytes().all(|b|b.is_ascii_digit()){return Err(invalid());}
        if q.preview.is_some()&&f[1]!="blob"{return Err(failed());}
        let size=f[2].parse().map_err(|_|failed())?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;Self::check_preview_metadata_scope(ctx,q)?;
        Ok(ObjectMetadata{tree_id:q.tree_id.clone(),oid:q.oid.clone(),object_type:f[1].into(),size,preview:q.preview.clone()})
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn attributes_mask_credential_names_urls_and_control_values(){
        let rows=parse_attributes(b"f\0api_key\0fixture-token\0f\0diff\0http://u:p@fixture.invalid\0f\0label\0bad\tvalue\0f\0text\0set\0",b"f").unwrap();
        assert!(rows[..3].iter().all(|r|r.masked&&r.value=="[敏感内容已隐藏]"));
        assert_eq!(rows[3].value,"set");assert!(!rows[3].masked);
        for bytes in [b"other\0text\0set\0".as_slice(),b"f\0text\0set\0f\0text\0unset\0",b"f\0text\0set",b"f\0attr name\0set\0"]{assert!(parse_attributes(bytes,b"f").is_err());}
        let excess=(0..257).map(|i|format!("f\0attr{i}\0set\0")).collect::<String>();
        assert_eq!(parse_attributes(excess.as_bytes(),b"f").unwrap_err().code,ErrorCode::ResourceLimit as i32);
    }
}

mod live;
