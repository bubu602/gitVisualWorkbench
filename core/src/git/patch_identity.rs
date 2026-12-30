use super::*;
use crate::pb::{PatchEquivalence, PatchEquivalenceQuery, PatchIdentity, PatchIdentityQuery, PatchRangeQuery, PatchRangeComparison};

const STEP_TIMEOUT: Duration = Duration::from_secs(8);
const QUERY_TIMEOUT: Duration = Duration::from_secs(60);
const TOTAL_BLOB_BUDGET: u64 = 128 * 1024 * 1024;

struct PatchBudget { deadline: Instant, remaining_bytes: u64 }
impl PatchBudget {
    fn new() -> Self {
        Self { deadline: Instant::now()+QUERY_TIMEOUT, remaining_bytes: TOTAL_BLOB_BUDGET }
    }
    fn step(&self)->Result<Duration>{
        self.deadline.checked_duration_since(Instant::now()).filter(|d|!d.is_zero())
            .map(|d|d.min(STEP_TIMEOUT))
            .ok_or_else(||failure(ErrorCode::Timeout,"补丁查询总预算已耗尽；请缩小范围"))
    }
    fn charge(&mut self, sizes:&[u8], count:usize)->Result<()> {
        if !within_blob_budget(sizes,count){return Err(limited());}
        let total=std::str::from_utf8(sizes).map_err(|_|failed())?.lines()
            .map(|line|line.strip_prefix("blob ").and_then(|n|n.parse::<u64>().ok()).ok_or_else(failed))
            .try_fold(0u64,|sum,n|Ok::<_,Failure>(sum+n?))?;
        self.remaining_bytes=self.remaining_bytes.checked_sub(total).ok_or_else(limited)?;
        Ok(())
    }
}

impl Git {
    async fn patch_step(&self, private:&Path, args:&[&str], input:Option<Vec<u8>>, cancel:&Cancel, budget:&PatchBudget)->Result<Vec<u8>> {
        let args=args.iter().map(|s|s.to_string()).collect::<Vec<_>>();
        self.run_index_command(private,&args,input,cancel.clone(),None,budget.step()?).await
    }

    // Read exact, bounded commit object bytes (not a peeled tag or revision
    // walk), and verify their hash against the requested OID. The hash-object
    // command lacks -w; it cannot publish to an object database.
    async fn patch_parents(&self,ctx:&Context,private:&Path,oid:&str,cancel:&Cancel,budget:&PatchBudget)->Result<Vec<String>> {
        if self.patch_step(private,&["cat-file","-t",oid],None,cancel,budget).await? != b"commit\n" {return Err(invalid());}
        let raw=self.patch_step(private,&["cat-file","commit",oid],None,cancel,budget).await?;
        let header=raw.windows(2).position(|w|w==b"\n\n").ok_or_else(failed)?;
        let mut lines=raw[..header].split(|&b|b==b'\n');
        let tree=lines.next().and_then(|s|s.strip_prefix(b"tree ")).and_then(|s|std::str::from_utf8(s).ok()).ok_or_else(failed)?;
        if !is_oid(tree,ctx.oid_len){return Err(failed());}
        let tree=tree.to_owned();
        let mut parents=Vec::new();
        for line in lines {
            if let Some(raw_parent)=line.strip_prefix(b"parent "){
                let parent=std::str::from_utf8(raw_parent).map_err(|_|failed())?;
                if !is_oid(parent,ctx.oid_len){return Err(failed());}
                parents.push(parent.to_owned());
                if parents.len()>100{return Err(limited());}
            }
        }
        let actual=self.patch_step(private,&["hash-object","-t","commit","--stdin"],Some(raw),cancel,budget).await?;
        if line(&actual)?!=oid{return Err(failed());}
        // Validate the immediate tree object too; full descendant tree
        // verification is deliberately not a repository-wide fsck.
        let content=self.patch_step(private,&["cat-file","tree",&tree],None,cancel,budget).await?;
        let actual=self.patch_step(private,&["hash-object","-t","tree","--stdin"],Some(content),cancel,budget).await?;
        if line(&actual)?!=tree{return Err(failed());}
        Ok(parents)
    }

    // Read parents from the private object graph. A missing parent fails
    // rather than turning a shallow boundary into a root commit.
    async fn fixed_patch(
        &self, ctx: &Context, private: &Path, oid: &str, cancel: &Cancel, budget:&mut PatchBudget,
    ) -> Result<PatchIdentity> {
        let parents=Box::pin(self.patch_parents(ctx,private,oid,cancel,budget)).await?;
        if parents.len()>1{return Err(failure(ErrorCode::Unsupported,"合并提交有多个父提交，无法确定唯一补丁"));}
        let parent=parents.first().map(String::as_str).unwrap_or("");
        if !parent.is_empty(){
            Box::pin(self.patch_parents(ctx,private,parent,cancel,budget)).await?;
        }

        let attr = format!("--attr-source={oid}");
        let diff = |options: &[&str]| -> Vec<String> {
            let base = if parent.is_empty() { "--root" } else { parent };
            [attr.as_str(), "diff-tree", "-r", "--no-commit-id", "--no-renames",
             "--no-ext-diff", "--no-textconv", "--no-color"]
                .into_iter().chain(options.iter().copied()).chain([base, oid, "--"])
                .map(str::to_owned).collect()
        };
        let raw = self.run_index_command(private, &diff(&["--raw", "-z", "--no-abbrev"]),
            None, cancel.clone(), None, budget.step()?).await?;
        let (_, objects) = parse_raw(&raw, ctx.oid_len)?;
        // Gitlink targets belong to a different object namespace, even if a
        // malicious gitlink happens to use an extant blob's object ID.
        for header in raw.split(|&b|b==0).step_by(2).filter(|h|!h.is_empty()){
            let text=std::str::from_utf8(header).map_err(|_|failed())?;
            let mut modes=text.strip_prefix(':').ok_or_else(failed)?.split_ascii_whitespace();
            for _ in 0..2 {
                if !matches!(modes.next(),Some("000000"|"100644"|"100755"|"120000")){return Err(unsupported());}
            }
        }
        if objects.is_empty() { return Err(failure(ErrorCode::Unsupported, "无有效差异，补丁标识不可计算（空提交）")); }
        let ids = objects.iter().map(|id| format!("{id}\n")).collect::<String>().into_bytes();
        let sizes = self.run_index_command(private,
            &["cat-file".into(), "--batch-check=%(objecttype) %(objectsize)".into()],
            Some(ids), cancel.clone(), None, budget.step()?).await?;
        budget.charge(&sizes,objects.len())?;
        // A successful cat-file size lookup does not rehash the data. Check
        // each changed blob under the same remaining deadline before diffing.
        for (id, size) in objects.iter().zip(std::str::from_utf8(&sizes).map_err(|_|failed())?.lines()) {
            let n=size.strip_prefix("blob ").and_then(|n|n.parse::<usize>().ok()).ok_or_else(failed)?;
            let args=["cat-file".to_string(),"blob".to_string(),id.clone()];
            let (status,bytes)=self.run_child(self.command(Some(private),&args),None,cancel.clone(),budget.step()?,true,None,n).await?;
            if status!=Some(0)||bytes.len()!=n{return Err(failed());}
            let actual=Box::pin(self.patch_step(private,&["hash-object","-t","blob","--stdin"],Some(bytes),cancel,budget)).await?;
            if line(&actual)?!=*id{return Err(failed());}
        }

        // Only a bounded in-memory patch passes between the isolated programs.
        // No raw bytes, paths, stdout or stderr go into a protocol reply.
        let patch = self.run_index_command(private,
            &diff(&["-p", "--binary", "--full-index", "--diff-algorithm=myers"]),
            None, cancel.clone(), None, budget.step()?).await?;
        let out = self.run_index_command(private, &["patch-id".into(), "--stable".into()],
            Some(patch), cancel.clone(), None, budget.step()?).await?;
        if out.is_empty(){return Err(failure(ErrorCode::Unsupported,"无有效差异，补丁标识不可计算"));}
        let record = line(&out)?;
        let (id, source) = record.split_once(' ').ok_or_else(failed)?;
        if !is_oid(id, ctx.oid_len) || id.bytes().all(|v|v==b'0') || source.len() != ctx.oid_len || !source.bytes().all(|b| b == b'0') {
            return Err(failed());
        }
        Ok(PatchIdentity {
            tree_id: ctx.repo.tree_id.clone(), oid: oid.into(), parent_oid: parent.into(), stable_id: id.into(),
        })
    }

    pub async fn patch_identity(&self, ctx: &Context, q: &PatchIdentityQuery, cancel: Cancel) -> Result<PatchIdentity> {
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        if !is_oid(&q.oid, ctx.oid_len) { return Err(invalid()); }
        let view = self.private_object_view(ctx, &cancel).await?;
        let mut budget=PatchBudget::new();
        let result = Box::pin(self.fixed_patch(ctx, view.path(), &q.oid, &cancel,&mut budget)).await?;
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        Ok(result)
    }

    pub async fn patch_equivalence(&self, ctx: &Context, q: &PatchEquivalenceQuery, cancel: Cancel) -> Result<PatchEquivalence> {
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        if !is_oid(&q.left_oid, ctx.oid_len) || !is_oid(&q.right_oid, ctx.oid_len) { return Err(invalid()); }
        let view = self.private_object_view(ctx, &cancel).await?;
        let mut budget=PatchBudget::new();
        let left = Box::pin(self.fixed_patch(ctx, view.path(), &q.left_oid, &cancel,&mut budget)).await?;
        let right = if q.right_oid == q.left_oid { left.clone() } else {
            Box::pin(self.fixed_patch(ctx, view.path(), &q.right_oid, &cancel,&mut budget)).await?
        };
        self.check_context(ctx, &q.tree_id, &cancel).await?;
        Ok(PatchEquivalence {
            equivalent: left.stable_id == right.stable_id, left: Some(left), right: Some(right),
        })
    }

    async fn collect_range(&self, ctx:&Context, private:&Path, base:&str, tip:&str, cancel:&Cancel,budget:&mut PatchBudget) -> Result<Vec<PatchIdentity>> {
        const RANGE_MAX: usize=8;
        // Base may be a merge because it is excluded, but an empty range
        // still must identify an actual commit rather than a forged object.
        Box::pin(self.patch_parents(ctx,private,base,cancel,budget)).await?;
        if base==tip{return Ok(Vec::new());}
        if self.patch_step(private,&["cat-file","-t",tip],None,cancel,budget).await? != b"commit\n" { return Err(invalid()); }
        let raw=self.patch_step(private,&["rev-list","--first-parent","--max-count=9",tip,"--"],None,cancel,budget).await?;
        let ids:Vec<_>=std::str::from_utf8(&raw).map_err(|_|failed())?.lines().collect();
        if ids.len()>RANGE_MAX+1 || ids.first()!=Some(&tip) || ids.iter().any(|oid|!is_oid(oid,ctx.oid_len)) {return Err(failed());}
        let count=ids.iter().position(|oid|*oid==base).ok_or_else(||failure(ErrorCode::ResourceLimit,"基准不在前 8 个第一父提交范围内"))?;
        let mut result=Vec::with_capacity(count);
        for oid in ids[..count].iter().rev(){
            let entry=Box::pin(self.fixed_patch(ctx,private,oid,cancel,budget)).await?;
            let expected=result.last().map(|p:&PatchIdentity| p.oid.as_str()).unwrap_or(base);
            if entry.parent_oid!=expected { return Err(failed()); }
            result.push(entry);
        }
        Ok(result)
    }

    pub async fn patch_range(&self,ctx:&Context,q:&PatchRangeQuery,cancel:Cancel)->Result<PatchRangeComparison>{
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        for oid in [&q.left_base,&q.left_tip,&q.right_base,&q.right_tip] {
            if !is_oid(oid,ctx.oid_len){return Err(invalid());}
        }
        let view=self.private_object_view(ctx,&cancel).await?;
        let result=Box::pin(self.range_diff_private(ctx,view.path(),q,&cancel)).await?;
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        Ok(result)
    }
    // The GD209 adapter has already captured and independently copied the
    // complete bounded object store; it must not reopen or run Git on source.
    pub(super) async fn range_diff_private(&self,ctx:&Context,view:&Path,q:&PatchRangeQuery,cancel:&Cancel)->Result<PatchRangeComparison>{
        // Each child uses the remaining shared deadline so timeout/cancel
        // follows run_child's explicit stop-and-reap path, not future drop.
        let mut budget=PatchBudget::new();
        let left=Box::pin(self.collect_range(ctx,view,&q.left_base,&q.left_tip,&cancel,&mut budget)).await?;
        let right=Box::pin(self.collect_range(ctx,view,&q.right_base,&q.right_tip,&cancel,&mut budget)).await?;
        let pairs=if left.is_empty()||right.is_empty(){
            let left_pairs=left.iter().enumerate().map(|(i,p)|crate::pb::PatchRangePair{left_index:i as u32+1,left_oid:p.oid.clone(),relation:"<".into(),..Default::default()});
            let right_pairs=right.iter().enumerate().map(|(i,p)|crate::pb::PatchRangePair{right_index:i as u32+1,right_oid:p.oid.clone(),relation:">".into(),..Default::default()});
            left_pairs.chain(right_pairs).collect()
        }else{
            let l=format!("{}..{}",q.left_base,q.left_tip);let r=format!("{}..{}",q.right_base,q.right_tip);let abbr=format!("--abbrev={}",ctx.oid_len);
            let raw=Box::pin(self.patch_step(view,&["range-diff","--no-color","--no-dual-color","--no-notes","--no-ext-diff","--no-textconv",&abbr,&l,&r],None,&cancel,&budget)).await?;
            parse_range_diff(&raw,&left,&right,ctx.oid_len)?
        };
        Ok(PatchRangeComparison{query:Some(q.clone()),left,right,pairs})
    }
}

fn parse_range_diff(raw:&[u8],left:&[PatchIdentity],right:&[PatchIdentity],len:usize)->Result<Vec<crate::pb::PatchRangePair>>{
    let mut seen_l=HashSet::new();let mut seen_r=HashSet::new();let mut rows:Vec<crate::pb::PatchRangePair>=vec![];
    let body=raw.strip_suffix(b"\n").ok_or_else(failed)?;
    let masked=crate::commit_review::content_hint(body)!=crate::commit_review::ContentHint::Clear;
    for line in body.split(|b|*b==b'\n'){
        if line.is_empty(){continue;}
        if line[0].is_ascii_whitespace(){
            let row=rows.last_mut().filter(|p|p.relation=="!").ok_or_else(failed)?;
            if row.difference.len()==160{row.truncated=true;continue;}
            // Raw author addresses and suspected credentials are not a product
            // output. Preserve line structure while masking sensitive chunks.
            let value=if masked||line.contains(&b'@'){"[敏感内容已隐藏]".into()}
                else{super::content_search::snippet(line).0};
            row.difference.push(value);continue;
        }
        let text=std::str::from_utf8(line).map_err(|_|unsupported())?;
        let f=text.split_ascii_whitespace().collect::<Vec<_>>();
        if f.len()<5||!matches!(f[2],"="|"!"|"<"|">"){return Err(failed());}
        let side=|n:&str,id:&str,entries:&[PatchIdentity],seen:&mut HashSet<u32>|->Result<(u32,String)>{
            let n=n.strip_suffix(':').ok_or_else(failed)?;
            if n=="-"&&id.len()==len&&id.bytes().all(|b|b==b'-'){return Ok((0,String::new()));}
            let i=n.parse::<u32>().ok().filter(|i|*i>0&&(*i as usize)<=entries.len()).ok_or_else(failed)?;
            if entries[i as usize-1].oid!=id||!seen.insert(i){return Err(failed());}Ok((i,id.into()))
        };
        let (li,lo)=side(f[0],f[1],left,&mut seen_l)?;let (ri,ro)=side(f[3],f[4],right,&mut seen_r)?;
        if !match f[2]{"<"=>li>0&&ri==0,">"=>li==0&&ri>0,_=>li>0&&ri>0}{return Err(failed());}
        let subject=if masked||f[5..].iter().any(|v|v.contains('@')){"[敏感内容已隐藏]".into()}else{display(&f[5..].join(" "),256)};
        rows.push(crate::pb::PatchRangePair{left_index:li,right_index:ri,left_oid:lo,right_oid:ro,relation:f[2].into(),subject,..Default::default()});
    }
    if seen_l.len()!=left.len()||seen_r.len()!=right.len(){return Err(failed());}Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn combined_patch_budget_rejects_aggregate_and_expired_steps() {
        let mut budget=PatchBudget::new();
        let packet="blob 4194304\n".repeat(16);
        budget.charge(packet.as_bytes(),16).unwrap();
        budget.charge(packet.as_bytes(),16).unwrap();
        assert_eq!(budget.charge(b"blob 1\n",1).unwrap_err().code,ErrorCode::ResourceLimit as i32);
        budget.deadline=Instant::now();
        assert_eq!(budget.step().unwrap_err().code,ErrorCode::Timeout as i32);
    }
}
