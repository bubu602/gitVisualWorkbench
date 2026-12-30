//! Generated unborn repository ignore editor. Actual rule preview happens in
//! a separate private repository. Only selected fixed fixture docs are saved
//! or staged in the private target; no ordinary source repository writes.
use super::*;
use crate::pb::{IgnoreEditorOpenQuery,IgnoreEditorState,IgnoreEditorPreviewQuery,IgnoreEditorPreview,IgnoreEditorHit,
    IgnoreEditorSaveQuery,IgnoreEditorSave,IgnoreEditorAdvanceQuery,IgnoreEditorTarget as T};
use super::recovery_lab::{read,nofollow,sha};
use super::content_search::snippet;
use std::{collections::BTreeMap,io::Write};
const RULE_CAP:usize=16*1024;
const CANDIDATES:[&str;5]=["local.properties","target/build.tmp","README.md","notes.txt",".gitignore"];
const SHARED:&str=".gitignore";
const LOCAL:&str=".git/info/exclude";
pub(super) struct Editor{cache:cache_lease::Cache,id:String}
impl Editor{fn root(&self)->PathBuf{self.cache.path().join("repo")}}
fn valid_rules(raw:&[u8])->Result<()>{
    if raw.len()>RULE_CAP||std::str::from_utf8(raw).is_err()||raw.contains(&0){return Err(invalid());}
    if raw.split(|b|*b==b'\n').count()>512{return Err(limited());}Ok(())
}
fn write_fixed(root:&Path,name:&str,data:&[u8])->Result<()>{
    if !CANDIDATES.contains(&name)&&name!=LOCAL{return Err(invalid());}
    if data.len()>RULE_CAP||root.canonicalize().map_err(|_|failed())?!=root{return Err(unsupported());}
    let full=root.join(name);let parent=full.parent().ok_or_else(failed)?;
    std::fs::create_dir_all(parent).map_err(|_|failed())?;
    if parent.canonicalize().map_err(|_|failed())?!=parent{return Err(unsupported());}
    let mut options=std::fs::OpenOptions::new();options.write(true).create(true);nofollow(&mut options);
    let mut f=options.open(full).map_err(|_|failed())?;let md=f.metadata().map_err(|_|failed())?;
    if !md.is_file()||md.file_type().is_symlink(){return Err(unsupported());}
    #[cfg(windows)] {use std::os::windows::fs::MetadataExt;if md.file_attributes()&0x400!=0{return Err(unsupported());}}
    f.set_len(0).map_err(|_|failed())?;f.write_all(data).map_err(|_|failed())?;f.sync_all().map_err(|_|failed())
}
fn capture(root:&Path)->Result<Vec<u8>>{
    let mut raw=Vec::new();
    for name in CANDIDATES.into_iter().chain([LOCAL,".git/index",".git/HEAD"]){
        let bytes=read(&root.join(name),64*1024)?;
        raw.extend_from_slice(&(name.len() as u32).to_be_bytes());raw.extend_from_slice(name.as_bytes());
        match bytes{None=>raw.push(0),Some(v)=>{raw.push(1);raw.extend_from_slice(&(v.len() as u32).to_be_bytes());raw.extend(v);}}
        if raw.len()>256*1024{return Err(limited());}
    }Ok(raw)
}
fn tracked_rows(raw:&[u8],len:usize)->Result<BTreeMap<String,String>>{
    let mut rows=BTreeMap::new();
    for row in raw.split(|b|*b==0).filter(|r|!r.is_empty()){
        let tab=row.iter().position(|b|*b==b'\t').ok_or_else(failed)?;
        let key=std::str::from_utf8(&row[tab+1..]).map_err(|_|failed())?;
        if !CANDIDATES.contains(&key){return Err(failed());}
        let m=std::str::from_utf8(&row[..tab]).map_err(|_|failed())?.split_ascii_whitespace().collect::<Vec<_>>();
        if m.len()!=3||m[0]!="100644"||!is_oid(m[1],len)||m[2]!="0"||rows.insert(key.into(),m[1].into()).is_some(){return Err(failed());}
    }Ok(rows)
}
fn digest_plan(q:&IgnoreEditorPreviewQuery,hits:&[IgnoreEditorHit])->String{
    let mut d=Sha256::new();d.update(q.encode_to_vec());for hit in hits{d.update(hit.encode_to_vec());}format!("{:x}",d.finalize())
}
impl Git{
    fn editor<'a>(&self,ctx:&'a Context,tree:&str,session:&str)->Result<&'a Editor>{
        super::config_overview::direct_context(ctx,tree)?;
        let e=ctx.ignore_editor.as_deref().ok_or_else(||failure(ErrorCode::StaleContext,"私有规则编辑器已关闭"))?;
        if session!=e.id{return Err(failure(ErrorCode::StaleContext,"私有规则编辑器已切换"));}Ok(e)
    }
    async fn editor_init(&self,root:&Path,ctx:&Context,cancel:&Cancel)->Result<()>{
        std::fs::create_dir(root).map_err(|_|failed())?;
        let format=format!("--object-format={}",ctx.repo.object_format);
        self.lab_git(root,&["init","-q","--template=","-b","main",&format],cancel).await?;
        self.lab_git(root,&["config","--local","core.autocrlf","false"],cancel).await?;
        self.lab_git(root,&["config","--local","core.excludesFile",if cfg!(windows){"NUL"}else{"/dev/null"}],cancel).await?;Ok(())
    }
    async fn editor_state(&self,ctx:&Context,e:&Editor,cancel:&Cancel)->Result<IgnoreEditorState>{
        let root=e.root();let before=capture(&root)?;
        let (code,_)=self.lab_run(&root,&["show-ref","--verify","--quiet","refs/heads/main"],cancel).await?;
        if code!=Some(1){return Err(failure(ErrorCode::StaleContext,"生成的私有仓库已非未出生状态"));}
        let raw=self.lab_git(&root,&["ls-files","--stage","-z"],cancel).await?;
        let tracked=tracked_rows(&raw,ctx.oid_len)?;
        let shared=read(&root.join(SHARED),RULE_CAP)?;let local=read(&root.join(LOCAL),RULE_CAP)?;
        let shared_present=shared.is_some();let local_present=local.is_some();
        let shared_rules=shared.unwrap_or_default();let local_rules=local.unwrap_or_default();
        valid_rules(&shared_rules)?;valid_rules(&local_rules)?;
        if capture(&root)?!=before{return Err(failure(ErrorCode::StaleContext,"私有规则或索引发生变化"));}
        let mut d=Sha256::new();d.update(e.id.as_bytes());d.update(&before);d.update(&raw);let snapshot=format!("{:x}",d.finalize());
        Ok(IgnoreEditorState{tree_id:ctx.repo.tree_id.clone(),session_id:e.id.clone(),snapshot,index_digest:sha(&raw),
             shared_rules,local_rules,tracked_paths:tracked.into_keys().collect(),unborn:true,shared_present,local_present})
    }
    pub async fn ignore_editor_open(&self,ctx:&mut Context,q:&IgnoreEditorOpenQuery,cancel:Cancel)->Result<IgnoreEditorState>{
        super::config_overview::direct_context(ctx,&q.tree_id)?;
        if let Some(e)=ctx.ignore_editor.as_deref(){return Box::pin(self.editor_state(ctx,e,&cancel)).await;}
        let cache=Self::private_git_cache(ctx,None)?;let root=cache.path().join("repo");self.editor_init(&root,ctx,&cancel).await?;
        for (name,data) in [("local.properties",b"synthetic tracked config\n".as_slice()),("target/build.tmp",b"synthetic build\n"),("README.md",b"synthetic readme\n"),("notes.txt",b"synthetic notes\n")]{write_fixed(&root,name,data)?;}
        self.lab_git(&root,&["add","--","local.properties"],&cancel).await?;
        let id=sha(cache.path().as_os_str().to_string_lossy().as_bytes());let e=Arc::new(Editor{cache,id});
        let state=Box::pin(self.editor_state(ctx,&e,&cancel)).await?;ctx.ignore_editor=Some(e);Ok(state)
    }
    async fn editor_ignore_query(&self,root:&Path,args:&[&str],input:Vec<u8>,cancel:&Cancel)->Result<(Option<i32>,Vec<u8>)>{
        let args=args.iter().map(|s|s.to_string()).collect::<Vec<_>>();
        let (code,out,_)=self.run_child_diagnostic(self.command(Some(root),&args),Some(input),cancel.clone(),Duration::from_secs(15),true,Some(root),64*1024,false).await?;
        if !matches!(code,Some(0)|Some(1)){return Err(failed());}Ok((code,out))
    }
    async fn editor_preview(&self,ctx:&Context,e:&Editor,q:&IgnoreEditorPreviewQuery,cancel:&Cancel)->Result<IgnoreEditorPreview>{
        let state=Box::pin(self.editor_state(ctx,e,cancel)).await?;
        if q.snapshot!=state.snapshot{return Err(failure(ErrorCode::StaleContext,"私有索引或规则变化，旧预演已失效"));}
        let target=T::try_from(q.target).map_err(|_|invalid())?;
        if target==T::Unspecified||target==T::Local&&(q.stage_shared||q.stage_readme)||q.stage_readme&&!q.stage_shared{return Err(invalid());}
        valid_rules(&q.rules)?;
        let preview=Self::private_git_cache(ctx,None)?;let root=preview.path().join("repo");self.editor_init(&root,ctx,cancel).await?;
        let shared=if target==T::Shared{q.rules.as_slice()}else{state.shared_rules.as_slice()};
        let local=if target==T::Local{q.rules.as_slice()}else{state.local_rules.as_slice()};
        write_fixed(&root,SHARED,shared)?;write_fixed(&root,LOCAL,local)?;
        // No source file data transferred, only fixed generated candidate names.
        for p in &CANDIDATES[..4]{write_fixed(&root,p,b"fixture\n")?;}
        let mut hits=Vec::new();
        for path in CANDIDATES{
            let mut input=path.as_bytes().to_vec();input.push(0);
            let (_,raw)=self.editor_ignore_query(&root,&["check-ignore","--no-index","-v","-z","--non-matching","--stdin"],input.clone(),cancel).await?;
            let fields=raw.strip_suffix(&[0]).ok_or_else(failed)?.split(|b|*b==0).collect::<Vec<_>>();
            if fields.len()!=4||fields[3]!=path.as_bytes(){return Err(failed());}
            let (code,_)=self.editor_ignore_query(&root,&["check-ignore","--no-index","-q","-z","--stdin"],input,cancel).await?;
            let mut hit=IgnoreEditorHit{path:path.into(),tracked:state.tracked_paths.iter().any(|v|v==path),ignored_by_rule:code==Some(0),..Default::default()};
            if !fields[0].is_empty(){
                let src=std::str::from_utf8(fields[0]).map_err(|_|failed())?;
                if src!=SHARED&&src!=LOCAL{return Err(unsupported());}
                hit.line=std::str::from_utf8(fields[1]).map_err(|_|failed())?.parse().map_err(|_|failed())?;if hit.line==0{return Err(failed());}
                hit.matched_rule=true;hit.source=src.into();let (pattern,masked)=snippet(fields[2]);hit.pattern=pattern;hit.masked=masked;
            }else if !fields[1].is_empty()||!fields[2].is_empty()||hit.ignored_by_rule{return Err(failed());}
            hits.push(hit);
        }
        if Box::pin(self.editor_state(ctx,e,cancel)).await?.snapshot!=state.snapshot{return Err(failure(ErrorCode::StaleContext,"私有规则或索引变化，重新预演"));}
        Ok(IgnoreEditorPreview{tree_id:q.tree_id.clone(),session_id:q.session_id.clone(),snapshot:q.snapshot.clone(),plan_digest:digest_plan(q,&hits),
            target:q.target,hits,stage_shared:q.stage_shared,stage_readme:q.stage_readme})
    }
    pub async fn ignore_editor_preview(&self,ctx:&Context,q:&IgnoreEditorPreviewQuery,cancel:Cancel)->Result<IgnoreEditorPreview>{
        let e=self.editor(ctx,&q.tree_id,&q.session_id)?;Box::pin(self.editor_preview(ctx,e,q,&cancel)).await
    }
    pub async fn ignore_editor_save(&self,ctx:&Context,q:&IgnoreEditorSaveQuery,cancel:Cancel)->Result<IgnoreEditorSave>{
        let input=q.input.as_ref().ok_or_else(invalid)?;let e=self.editor(ctx,&input.tree_id,&input.session_id)?;
        let plan=Box::pin(self.editor_preview(ctx,e,input,&cancel)).await?;
        if q.plan_digest!=plan.plan_digest{return Err(failure(ErrorCode::StaleContext,"预演标识与当前选择不同，禁止保存"));}
        let root=e.root();let before=Box::pin(self.editor_state(ctx,e,&cancel)).await?;
        if before.snapshot!=input.snapshot{return Err(failure(ErrorCode::StaleContext,"私有索引变化，重新确认"));}
        let target=if input.target==T::Shared as i32{SHARED}else{LOCAL};
        if *cancel.borrow(){return Err(canceled());}
        write_fixed(&root,target,&input.rules)?;
        if read(&root.join(target),RULE_CAP)?.as_deref()!=Some(input.rules.as_slice()){return Err(failed());}
        // Stage each explicitly selected synthetic document separately. An
        // ignored untracked file is never added using force.
        let mut rule_staged=false;let mut readme_staged=false;let mut status="规则已保存；未要求暂存。".to_owned();
        if input.stage_shared{
            let (code,_)=self.lab_run(&root,&["add","--",SHARED],&cancel).await?;
            if code==Some(0){
                let raw=self.lab_git(&root,&["show",":.gitignore"],&cancel).await?;
                rule_staged=raw==input.rules;
            }
            status=if rule_staged{"共享规则已保存并暂存。".into()}else{"共享规则已保存，暂存未通过；可重新预演。".into()};
            if input.stage_readme&&rule_staged{
                let (code,_)=self.lab_run(&root,&["add","--","README.md"],&cancel).await?;
                if code==Some(0){
                    let raw=self.lab_git(&root,&["show",":README.md"],&cancel).await?;
                    readme_staged=read(&root.join("README.md"),RULE_CAP)?.as_deref()==Some(raw.as_slice());
                }
                status.push_str(if readme_staged{"README 已按选择暂存。"}else{"README 未暂存（可能被规则忽略）；未强制加入。"});
            }
        }
        let after=Box::pin(self.editor_state(ctx,e,&cancel)).await?;
        // All previously tracked files stay tracked, particularly local.properties.
        // Only the specifically selected docs may be new tracked entries.
        if !before.tracked_paths.iter().all(|p|after.tracked_paths.contains(p))||
            after.tracked_paths.iter().any(|p|!before.tracked_paths.contains(p)&&!(rule_staged&&p==SHARED)&&!(readme_staged&&p=="README.md"))||
            !input.stage_shared&&before.index_digest!=after.index_digest{return Err(failed());}
        Ok(IgnoreEditorSave{tree_id:input.tree_id.clone(),session_id:input.session_id.clone(),plan_digest:q.plan_digest.clone(),saved:true,
            rule_staged,readme_staged,stage_status:status,state:Some(after)})
    }
    pub async fn ignore_editor_advance(&self,ctx:&Context,q:&IgnoreEditorAdvanceQuery,cancel:Cancel)->Result<IgnoreEditorState>{
        let e=self.editor(ctx,&q.tree_id,&q.session_id)?;let before=Box::pin(self.editor_state(ctx,e,&cancel)).await?;
        if before.snapshot!=q.snapshot{return Err(failure(ErrorCode::StaleContext,"私有索引变化"));}
        // Explicit controlled external-change fixture, only generated notes.
        let root=e.root();let mut data=read(&root.join("notes.txt"),4096)?.ok_or_else(failed)?;
        data.extend_from_slice(b"synthetic external index change\n");if data.len()>4096{return Err(limited());}
        write_fixed(&root,"notes.txt",&data)?;self.lab_git(&root,&["add","-f","--","notes.txt"],&cancel).await?;
        let after=Box::pin(self.editor_state(ctx,e,&cancel)).await?;
        if after.snapshot==before.snapshot||after.index_digest==before.index_digest{return Err(failed());}Ok(after)
    }
}
