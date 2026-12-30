//! Last path change as observed in a fixed commit, not filesystem timestamps.
use super::*;
use super::content_search::{valid_path,literal_os_path,tree_entry};
use crate::pb::{LastModifiedQuery,LastModifiedResult,LastModifiedRow};

impl Git{
    pub async fn last_modified(&self,ctx:&Context,q:&LastModifiedQuery,c:Cancel)->Result<LastModifiedResult>{
        if !is_oid(&q.oid,ctx.oid_len)||(!q.directory.is_empty()&&!valid_path(&q.directory)){return Err(invalid());}
        if ctx.repo.tree_id!=q.tree_id{return Err(failure(ErrorCode::StaleContext,"仓库已切换"));}
        super::fixed_graph::graph_layout(ctx)?;
        let cfg=self.draft_config(ctx,&c).await?;
        self.check_context(ctx,&q.tree_id,&c).await?;self.graph_shallow_guard(ctx,&c).await?;
        let scratch=self.private_object_view(ctx,&c).await?;let p=scratch.path();
        if line(&self.query(p,&["cat-file","-t",&q.oid],&c).await?)?!="commit"{return Err(unsupported());}
        let mut args=vec!["--literal-pathspecs","ls-tree","-z","--full-tree"];
        if q.recursive||!q.directory.is_empty(){args.push("-r");}if q.directories||!q.directory.is_empty(){args.push("-t");}
        args.extend([&q.oid,"--"]);
        let mut cmd=self.command(Some(p),&args.iter().map(|x|x.to_string()).collect::<Vec<_>>());
        if !q.directory.is_empty(){cmd.arg(literal_os_path(&q.directory)?);}
        let (code,raw)=self.run_child(cmd,None,c.clone(),Duration::from_secs(8),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        if !q.directory.is_empty(){
            let args=["--literal-pathspecs","ls-tree","-z","--full-tree",&q.oid,"--"].map(str::to_owned);
            let mut cmd=self.command(Some(p),&args);cmd.arg(literal_os_path(&q.directory)?);
            let (code,raw)=self.run_child(cmd,None,c.clone(),Duration::from_secs(5),true,None,OUTPUT_LIMIT).await?;
            if code!=Some(0){return Err(failed());}
            if !raw.is_empty(){let (mode,_,path)=tree_entry(raw.strip_suffix(b"\0").ok_or_else(failed)?,ctx.oid_len)?;if mode!=0o040000||path!=q.directory{return Err(invalid());}}
        }
        let mut entries=vec![];let mut seen=HashSet::new();
        if !raw.is_empty(){
            for row in raw.strip_suffix(b"\0").ok_or_else(failed)?.split(|b|*b==0){
                let (mode,_,path)=tree_entry(row,ctx.oid_len)?;
                if !seen.insert(path.to_vec()){return Err(failed());}
                if seen.len()>10000{return Err(limited());}
                if !q.directory.is_empty()&&path!=q.directory&&!path.strip_prefix(q.directory.as_slice()).is_some_and(|r|r.starts_with(b"/")){return Err(failed());}
                if path==q.directory&&mode==0o040000{continue;}
                if !q.recursive&& !q.directory.is_empty(){let prefix=q.directory.len()+1;if path.len()>prefix&&path[prefix..].contains(&b'/'){continue;}}
                if mode!=0o040000||q.directories{entries.push((path.to_vec(),mode));}
            }
        }
        // For nonrecursive subdirectories enumerate one level using recursive
        // tree listing; filter descendants before requesting path history.
        let total=entries.len();
        if total>100{return Err(failure(ErrorCode::ResourceLimit,"目录超过 100 项，请选择较小目录"));}
        let deadline=Instant::now()+Duration::from_secs(20);
        let mut rows=vec![];
        for (path,mode) in entries{
            if Instant::now()>=deadline{return Err(limited());}
            let args=["--literal-pathspecs","log","-z","-1","--no-show-signature","--no-notes","--no-decorate",FORMAT,&q.oid,"--"].map(str::to_owned);
            let mut cmd=self.command(Some(p),&args);cmd.arg(literal_os_path(&path)?);
            let (code,data)=self.run_child(cmd,None,c.clone(),Duration::from_secs(5),true,None,OUTPUT_LIMIT).await?;
            if code!=Some(0){return Err(failed());}
            let rs=parse_revisions(&data,ctx.oid_len)?;if rs.len()!=1{return Err(failed());}
            rows.push(LastModifiedRow{path_key:path.clone(),display_path:path_display(&path),mode,revision:rs.into_iter().next()});
        }
        self.graph_shallow_guard(ctx,&c).await?;self.check_context(ctx,&q.tree_id,&c).await?;cfg.recheck(&c).await?;super::fixed_graph::graph_layout(ctx)?;
        Ok(LastModifiedResult{query:Some(q.clone()),rows,path_missing:seen.is_empty()&&!q.directory.is_empty()})
    }
}

impl Git{
    pub async fn historical_changes(&self,ctx:&Context,q:&crate::pb::HistoricalChangesQuery,c:Cancel)->Result<crate::pb::HistoricalChanges>{
        if !is_oid(&q.oid,ctx.oid_len)||q.limit==0||q.limit>30||(!q.path.is_empty()&&!valid_path(&q.path)){return Err(invalid());}
        if ctx.repo.tree_id!=q.tree_id{return Err(failure(ErrorCode::StaleContext,"仓库已切换"));}
        let identity=preview_context_identity(ctx)?;
        if ctx.opened_identity!=Some(identity){return Err(failure(ErrorCode::StaleContext,"历史文件仓库已改变，请重新打开"));}
        super::fixed_graph::graph_layout(ctx)?;let cfg=self.draft_config(ctx,&c).await?;
        self.check_context(ctx,&q.tree_id,&c).await?;self.graph_shallow_guard(ctx,&c).await?;
        let scratch=self.private_object_view(ctx,&c).await?;let dir=scratch.path();
        if line(&self.query(dir,&["cat-file","-t",&q.oid],&c).await?)?!="commit"{return Err(unsupported());}
        let lim=format!("--max-count={}",q.limit);
        let args=["--literal-pathspecs","log","-z","--no-merges",&lim,"--no-show-signature","--no-notes","--no-decorate",FORMAT,&q.oid,"--"].map(str::to_owned);
        let mut cmd=self.command(Some(dir),&args);if !q.path.is_empty(){cmd.arg(literal_os_path(&q.path)?);}
        let (code,out)=self.run_child(cmd,None,c.clone(),Duration::from_secs(8),true,None,OUTPUT_LIMIT).await?;
        if code!=Some(0){return Err(failed());}
        let revisions=parse_revisions(&out,ctx.oid_len)?;if revisions.len()>q.limit as usize{return Err(failed());}
        let deadline=Instant::now()+Duration::from_secs(20);
        let mut rows=vec![];
        for rev in revisions{
            if Instant::now()>=deadline{return Err(limited());}
            if rev.parents.len()>1{return Err(failed());}
            let args=["--literal-pathspecs","diff-tree","--root","--no-commit-id","-r","--name-status","-z","--no-renames","--no-textconv","--no-ext-diff",&rev.oid,"--"].map(str::to_owned);
            let mut cmd=self.command(Some(dir),&args);if !q.path.is_empty(){cmd.arg(literal_os_path(&q.path)?);}
            let (code,out)=self.run_child(cmd,None,c.clone(),Duration::from_secs(8),true,None,OUTPUT_LIMIT).await?;if code!=Some(0){return Err(failed());}
            if out.is_empty(){continue;}
            let chunks=out.strip_suffix(b"\0").ok_or_else(failed)?.split(|b|*b==0).collect::<Vec<_>>();
            if chunks.len()%2!=0{return Err(failed());}
            let mut seen=HashSet::new();
            for pair in chunks.chunks_exact(2){
                let kind=match pair[0]{b"A"=>"A",b"D"=>"D",b"M"=>"M",b"T"=>"T",_=>return Err(failed())};
                if !valid_path(pair[1])||!seen.insert(pair[1]){return Err(failed());}
                if q.deletions_only&&kind!="D"{continue;}
                if rows.len()==200{return Err(limited());}
                rows.push(crate::pb::HistoricalChange{commit_oid:rev.oid.clone(),parent_oid:rev.parents.first().cloned().unwrap_or_default(),path_key:pair[1].to_vec(),display_path:path_display(pair[1]),status:kind.into()});
            }
        }
        self.graph_shallow_guard(ctx,&c).await?;self.check_context(ctx,&q.tree_id,&c).await?;cfg.recheck(&c).await?;super::fixed_graph::graph_layout(ctx)?;
        if preview_context_identity(ctx)?!=identity{return Err(failure(ErrorCode::StaleContext,"历史文件仓库已改变，请重新打开"));}
        Ok(crate::pb::HistoricalChanges{query:Some(q.clone()),rows})
    }
}
