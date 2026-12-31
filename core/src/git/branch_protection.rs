//! GD215/216: exact source ref/worktree review with actual private reference
//! mutations and readback. Never executes a local source ref mutation.
use super::*;
use crate::pb::{BranchProtectionQuery,BranchProtectionResult,WorktreeListQuery};
use sha2::{Digest,Sha256};
use std::collections::BTreeMap;
fn name_ok(name:&str)->bool{
    !name.is_empty()&&name.len()<=240&&!name.starts_with("refs/")&&!name.eq_ignore_ascii_case("HEAD")&&name.split('/').count()<=16&&
    name.split('/').all(|p|{
        let lower=p.to_ascii_lowercase();let stem=lower.split('.').next().unwrap_or("");
        !p.is_empty()&&!p.starts_with(['-','.'])&&!p.ends_with('.')&&!lower.ends_with(".lock")&&!p.contains("..")&&
        !matches!(stem,"con"|"prn"|"aux"|"nul")&&!(stem.len()==4&&(stem.starts_with("com")||stem.starts_with("lpt"))&&stem.as_bytes()[3].is_ascii_digit())&&
        p.bytes().all(|b|b.is_ascii_alphanumeric()||b"-_.".contains(&b))
    })
}
fn ref_ok(s:&str)->bool{
    s.strip_prefix("refs/heads/").or_else(||s.strip_prefix("refs/remotes/")).is_some_and(name_ok)
}
fn collision(a:&str,b:&str)->bool{
    let a=a.to_ascii_lowercase();let b=b.to_ascii_lowercase();
    a==b||a.strip_prefix(&b).is_some_and(|x|x.starts_with('/'))||b.strip_prefix(&a).is_some_and(|x|x.starts_with('/'))
}
type Refs=BTreeMap<String,(String,String)>;
impl Git{
    async fn protection_refs(&self,dir:&Path,len:usize,c:&Cancel)->Result<Refs>{
        let args=["for-each-ref","--format=%(refname)%00%(objectname)%00%(symref)","refs/heads/","refs/remotes/"].map(str::to_owned);
        let (code,raw)=Box::pin(self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(10),true,None,128*1024)).await?;
        if code!=Some(0){return Err(failed());}
        let mut refs=Refs::new();if raw.is_empty(){return Ok(refs);}
        for row in raw.strip_suffix(b"\n").ok_or_else(failed)?.split(|x|*x==b'\n'){
            let f=std::str::from_utf8(row).map_err(|_|unsupported())?.split('\0').collect::<Vec<_>>();
            if f.len()!=3||!ref_ok(f[0])||!is_oid(f[1],len)||(!f[2].is_empty()&&(!ref_ok(f[2])||!f[0].starts_with("refs/remotes/")))||refs.len()>=200{return Err(unsupported());}
            if refs.insert(f[0].into(),(f[1].into(),f[2].into())).is_some(){return Err(failed());}
        }
        for (oid,sym) in refs.values(){if !sym.is_empty()&&refs.get(sym).is_none_or(|(target,nested)|target!=oid||!nested.is_empty()){return Err(unsupported());}}
        Ok(refs)
    }
    pub async fn branch_protection(&self,ctx:&Context,q:&BranchProtectionQuery,c:Cancel)->Result<BranchProtectionResult>{
        let stale=||failure(ErrorCode::StaleContext,"引用、工作树占用或 HEAD 已变化，请重新复核");
        if !name_ok(&q.branch_name)||q.expected_head_oid!=ctx.repo.head_oid||!is_oid(&q.expected_tip_oid,ctx.oid_len)||q.rehearse&&q.expected_lease.len()!=64||!q.rehearse&&!q.expected_lease.is_empty(){return Err(invalid());}
        self.check_context(ctx,&q.tree_id,&c).await?;self.verify_staged_head(ctx,&c).await?;
        if ctx.repo.bare||ctx.repo.head_oid.is_empty(){return Err(unsupported());}
        super::fixed_graph::graph_layout(ctx)?;self.graph_shallow_guard(ctx,&c).await?;
        let cfg=Box::pin(self.draft_config(ctx,&c)).await?;
        let refs=Box::pin(self.protection_refs(&ctx.cwd,ctx.oid_len,&c)).await?;
        let iq=WorktreeListQuery{tree_id:q.tree_id.clone(),..Default::default()};let worktrees=Box::pin(self.worktree_list(ctx,&iq,c.clone())).await?;
        if worktrees.truncated||!worktrees.entries.iter().any(|w|w.current_path){return Err(unsupported());}
        let full=format!("refs/heads/{}",q.branch_name);
        let mut result=BranchProtectionResult{query:Some(q.clone()),..Default::default()};
        let mut hash=Sha256::new();hash.update(b"gitdock/branch-protection/v1");hash.update(q.tree_id.as_bytes());hash.update(q.expected_head_oid.as_bytes());hash.update(ctx.head_ref_raw.as_bytes());hash.update(full.as_bytes());hash.update([q.preserve_detached as u8]);
        for (name,(oid,sym)) in &refs{for v in [name,oid,sym]{hash.update((v.len() as u64).to_be_bytes());hash.update(v.as_bytes());}}
        hash.update(worktrees.encode_to_vec());result.lease=format!("{:x}",hash.finalize());
        if q.rehearse&&q.expected_lease!=result.lease{return Err(stale());}
        let scratch=Box::pin(self.private_object_view(ctx,&c)).await?;let dir=scratch.path();
        if q.preserve_detached{
            if !ctx.head_ref_raw.is_empty()||q.expected_tip_oid!=ctx.repo.head_oid{return Err(stale());}
            result.observed_tip_oid=ctx.repo.head_oid.clone();
            result.status=if refs.keys().any(|n|collision(n,&full)){"name_collision"}else{"ready"}.into();
        }else{
            if ctx.head_ref_raw.is_empty(){return Err(unsupported());}
            let (tip,sym)=refs.get(&full).ok_or_else(stale)?;
            if tip!=&q.expected_tip_oid||!sym.is_empty(){return Err(stale());}
            result.observed_tip_oid=tip.clone();
            result.occupied_paths=worktrees.entries.iter().filter(|w|w.branch==full).map(|w|w.display_path.clone()).collect();
            let bases=Box::pin(self.fixed_bases(ctx,dir,&ctx.repo.head_oid,tip,&c)).await?;
            result.merged=bases.len()==1&&bases[0]==*tip;
            result.status=if !result.occupied_paths.is_empty()||full==ctx.head_ref_raw{"occupied"}else if !result.merged{"unmerged"}else{"ready"}.into();
        }
        if q.rehearse&&result.status=="ready"{
            // Mirror only direct local/remote references in the isolated object
            // namespace. No source config/worktree, no remote or checkout.
            let mut input=String::new();for (name,(oid,sym)) in &refs{if sym.is_empty(){input.push_str(&format!("create {name} {oid}\n"));}}
            if !input.is_empty(){let (code,_)=self.run_input(Some(dir),&["update-ref".into(),"--stdin".into()],Some(input.into_bytes()),c.clone()).await?;if code!=Some(0){return Err(failed());}}
            for (name,(_,sym)) in &refs{if !sym.is_empty(){self.query(dir,&["symbolic-ref",name,sym],&c).await?;}}
            if Box::pin(self.protection_refs(dir,ctx.oid_len,&c)).await?!=refs{return Err(failed());}
            let mut expected=refs.clone();
            if q.preserve_detached{
                self.query(dir,&["update-ref","--no-deref","HEAD",&ctx.repo.head_oid],&c).await?;
                self.query(dir,&["update-ref",&full,&q.expected_tip_oid,&"0".repeat(ctx.oid_len)],&c).await?;
                self.query(dir,&["symbolic-ref","HEAD",&full],&c).await?;
                expected.insert(full.clone(),(q.expected_tip_oid.clone(),String::new()));
                if line(&self.query(dir,&["symbolic-ref","HEAD"],&c).await?)?!=full{return Err(failed());}
            }else{
                self.query(dir,&["symbolic-ref","HEAD",&ctx.head_ref_raw],&c).await?;
                self.query(dir,&["update-ref","-d",&full,&q.expected_tip_oid],&c).await?;
                expected.remove(&full);
            }
            if line(&self.query(dir,&["rev-parse","--verify","HEAD^{commit}"],&c).await?)?!=ctx.repo.head_oid||Box::pin(self.protection_refs(dir,ctx.oid_len,&c)).await?!=expected{return Err(failed());}
            result.remote_refs_preserved=expected.keys().filter(|n|n.starts_with("refs/remotes/")).count() as u32;
            result.private_ref_readback=true;result.status="rehearsed".into();
        }
        if Box::pin(self.protection_refs(&ctx.cwd,ctx.oid_len,&c)).await?!=refs||Box::pin(self.worktree_list(ctx,&iq,c.clone())).await?!=worktrees{return Err(stale());}
        self.verify_staged_head(ctx,&c).await?;self.check_context(ctx,&q.tree_id,&c).await?;cfg.recheck(&c).await?;super::fixed_graph::graph_layout(ctx)?;
        Ok(result)
    }
}

mod flow08;
