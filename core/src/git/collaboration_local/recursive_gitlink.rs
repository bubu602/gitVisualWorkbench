//! GD054 local prerequisite, not submodule update. Never resolve a URL or
//! execute Git in an embedded module's directory. A deliberately small direct
//! loose-object-only profile is copied through read-only physical handles.
use super::*;

#[cfg(target_os="linux")]
mod linux {
    use super::*;
    use cap_std::fs::Dir;
    use cap_fs_ext::{DirExt,MetadataExt as CapMetadataExt};
    use crate::worktree_capture::{Reader,Observation,Body,EntryKind,EntryMetadata,open_root,same_volume_directory,dir_mount};
    use std::os::unix::fs::{MetadataExt,PermissionsExt};
    const CAP:usize=4*1024*1024;
    const MAX_OBJECTS:usize=96;

    fn blocked()->Failure{failure(ErrorCode::Unsupported,"所选模块不是受支持的直接本机嵌入式仓库，或其权限/对象目录无法安全核验")}
    fn stale_module()->Failure{failure(ErrorCode::StaleContext,"所选模块路径、对象或索引已变化；当前递归观察已失效")}
    fn check(c:&Cancel)->Result<()>{if *c.borrow(){Err(canceled())}else{Ok(())}}
    fn leaf(s:&str)->bool{s.len()<=80&&!s.is_empty()&&s.as_bytes()[0].is_ascii_alphanumeric()&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))&&!s.contains("..")&&!s.ends_with('.')}
    fn id(d:&Dir)->Result<(u64,u64)>{let m=d.dir_metadata().map_err(|_|blocked())?;Ok((CapMetadataExt::dev(&m),CapMetadataExt::ino(&m)))}
    fn owned(d:&Dir)->Result<()>{
        let m=d.try_clone().map_err(|_|blocked())?.into_std_file().metadata().map_err(|_|blocked())?;
        if !m.is_dir()||m.uid()!=unsafe{libc::geteuid()}||m.permissions().mode()&0o022!=0||m.permissions().mode()&0o500!=0o500{return Err(blocked());}Ok(())
    }
    fn child(parent:&Dir,name:&str)->Result<Dir>{
        // Exact spelling, no file indirection, no symlink, no mount crossing.
        let mut exact=false;for (i,entry) in parent.entries().map_err(|_|blocked())?.enumerate(){if i>=512{return Err(limited());}exact|=entry.map_err(|_|blocked())?.file_name().as_os_str()==std::ffi::OsStr::new(name);}
        if !exact{return Err(blocked());}
        let md=parent.symlink_metadata(name).map_err(|_|blocked())?;if !md.is_dir(){return Err(blocked());}
        let child=parent.open_dir_nofollow(name).map_err(|_|blocked())?;same_volume_directory(parent,&child)?;owned(&child)?;
        if id(&child)?!=(CapMetadataExt::dev(&md),CapMetadataExt::ino(&md)){return Err(stale_module());}Ok(child)
    }
    fn names(d:&Dir)->Result<Vec<String>>{
        let mut out=Vec::new();for entry in d.entries().map_err(|_|blocked())?{if out.len()>=128{return Err(limited());}out.push(entry.map_err(|_|blocked())?.file_name().into_string().map_err(|_|blocked())?);}
        out.sort();Ok(out)
    }
    fn get<'a>(map:&'a BTreeMap<String,Observation>,name:&str)->Result<&'a [u8]>{
        match &map.get(name).ok_or_else(blocked)?.body{Body::Regular{bytes,..}=>Ok(bytes),Body::Missing=>Err(blocked())}
    }
    fn observe(reader:&Reader,map:&mut BTreeMap<String,Observation>,name:&str,budget:&mut usize,c:&Cancel,required:bool)->Result<()>{
        if map.contains_key(name){return Err(blocked());}check(c)?;
        let m=reader.observe_entry_metadata(name.as_bytes(),c)?;
        if m.size>*budget as u64{return Err(limited());}
        if required&&(m.kind!=EntryKind::Regular||m.size==0)||m.kind==EntryKind::Unsafe||m.kind==EntryKind::Directory{return Err(blocked());}
        let o=reader.capture_owned_bounded(name.as_bytes(),*budget as u64,c)?;
        match &o.body{Body::Regular{bytes,..}=>{*budget=budget.checked_sub(bytes.len()).ok_or_else(limited)?;},Body::Missing if required=>return Err(stale_module()),_=>{}}
        map.insert(name.into(),o);Ok(())
    }
    #[derive(PartialEq,Eq)]
    struct Image{
        root:(u64,u64),meta:(u64,u64),mount:u64,dirs:BTreeMap<String,(u64,u64)>,
        files:BTreeMap<String,Observation>,absent:BTreeMap<String,EntryMetadata>,head:String,loose:Vec<String>,
    }
    fn anchors(ctx:&Context,path:&str)->Result<(PathBuf,Dir,Dir)>{
        let root=Path::new(&ctx.repo.root);let mut d=open_root(root)?;owned(&d)?;
        let expected=ctx.opened_identity.ok_or_else(blocked)?;
        if expected[0]!=id(&d)?||expected[1]!=expected[2]||id(&child(&d,".git")?)?!=expected[1]{return Err(stale_module());}
        let mut full=root.to_path_buf();let mut count=0;
        for part in path.split('/'){count+=1;if count>2||!leaf(part){return Err(blocked());}d=child(&d,part)?;full.push(part);}
        let meta=child(&d,".git")?;
        if full.canonicalize().ok().as_ref()!=Some(&full)||full.join(".git").canonicalize().ok().as_ref()!=Some(&full.join(".git")){return Err(stale_module());}
        Ok((full,d,meta))
    }
    fn image(ctx:&Context,path:&str,c:&Cancel)->Result<Image>{
        let(full,root,meta)=anchors(ctx,path)?;let root_id=id(&root)?;let meta_id=id(&meta)?;let mount=dir_mount(&meta)?;
        // A pinned metadata capability may read only literal files below
        // this exact cached root; never a gitfile or guessed Git directory.
        let reader=Reader::fixed_metadata_root(&full.join(".git"))?;
        reader.require_fixed_root_identity(meta_id,mount)?;
        let mut files=BTreeMap::new();let mut budget=CAP;
        for name in ["HEAD","config","index"]{observe(&reader,&mut files,name,&mut budget,c,true)?;}
        let mut absent=BTreeMap::new();
        for name in ["index.lock","HEAD.lock","config.lock","packed-refs","commondir","shallow","refs/heads/main.lock"]{
            let m=reader.observe_entry_metadata(name.as_bytes(),c)?;if m.kind!=EntryKind::Missing{return Err(blocked());}absent.insert(name.to_string(),m);
        }
        let raw=get(&files,"HEAD")?;
        let head=if raw==b"ref: refs/heads/main\n"{
            observe(&reader,&mut files,"refs/heads/main",&mut budget,c,true)?;
            strict_oid(get(&files,"refs/heads/main")?.strip_suffix(b"\n").ok_or_else(blocked)?,ctx.oid_len)?
        }else{strict_oid(raw.strip_suffix(b"\n").ok_or_else(blocked)?,ctx.oid_len)?};
        let objects=child(&meta,"objects")?;let mut dirs=BTreeMap::from([("objects".into(),id(&objects)?)]);let mut loose=Vec::new();
        for name in names(&objects)?{check(c)?;
            let d=child(&objects,&name)?;dirs.insert(format!("objects/{name}"),id(&d)?);
            let members=names(&d)?;
            if name=="info"||name=="pack"{if !members.is_empty(){return Err(blocked());}continue;}
            if !crate::git::maintenance::hex(&name,2){return Err(blocked());}
            for f in members{if loose.len()>=MAX_OBJECTS{return Err(limited());}if !crate::git::maintenance::hex(&f,ctx.oid_len-2){return Err(blocked());}
                let key=format!("objects/{name}/{f}");observe(&reader,&mut files,&key,&mut budget,c,true)?;loose.push(key);}
        }
        if loose.is_empty(){return Err(blocked());}reader.require_fixed_root_identity(meta_id,mount)?;
        let (_,again_root,again_meta)=anchors(ctx,path)?;
        if id(&again_root)?!=root_id||id(&again_meta)?!=meta_id||dir_mount(&again_meta)?!=mount{return Err(stale_module());}
        Ok(Image{root:root_id,meta:meta_id,mount,dirs,files,absent,head,loose})
    }
    fn config_profile(raw:&[u8],format:&str)->Result<()>{
        let records=records(raw)?;let mut seen=BTreeSet::new();let mut version=None;let mut bare=false;let mut object_format=None;
        for(k,v)in records{if !seen.insert(k){return Err(blocked());}
            match k{
                b"core.repositoryformatversion"=>version=Some(v),
                b"core.bare" if v==b"false"=>bare=true,
                b"extensions.objectformat"=>object_format=Some(v),
                b"core.filemode"|b"core.logallrefupdates" if matches!(v,b"true"|b"false")=>(),
                b"core.autocrlf"|b"commit.gpgsign" if v==b"false"=>(),
                b"user.name"|b"user.email" if v.len()<=256=>(),
                _=>return Err(blocked()),
            }}
        if !bare||!(format=="sha1"&&version==Some(b"0".as_slice())&&object_format.is_none()||format=="sha256"&&version==Some(b"1".as_slice())&&object_format==Some(b"sha256".as_slice())){return Err(blocked());}Ok(())
    }
    // A complete zlib stream must decode into this fixed-size envelope.
    // The native size header alone is insufficient: reject trailing bytes,
    // truncated streams, noncanonical Git headers and mismatching lengths.
    fn loose_envelope(raw:&[u8])->Result<(String,usize,usize)>{
        use miniz_oxide::inflate::{TINFLStatus,core::{decompress,DecompressorOxide,inflate_flags}};
        const MAX_DECODED:usize=512*1024;
        let mut state=DecompressorOxide::new();let mut bytes=vec![0u8;MAX_DECODED+64];
        let flags=inflate_flags::TINFL_FLAG_PARSE_ZLIB_HEADER|inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
        let(status,consumed,written)=decompress(&mut state,raw,&mut bytes,0,flags);
        if status==TINFLStatus::HasMoreOutput{return Err(limited());}
        if status!=TINFLStatus::Done||consumed!=raw.len()||written>bytes.len(){return Err(blocked());}
        bytes.truncate(written);let split=bytes.iter().position(|b|*b==0).ok_or_else(blocked)?;
        if split==0||split>63{return Err(blocked());}let header=std::str::from_utf8(&bytes[..split]).map_err(|_|blocked())?;
        let(kind,n)=header.split_once(' ').ok_or_else(blocked)?;
        if !matches!(kind,"commit"|"tree"|"blob"|"tag")||n.is_empty()||n.len()>7||n.len()>1&&n.starts_with('0')||!n.bytes().all(|b|b.is_ascii_digit()){return Err(blocked());}
        let size=n.parse::<usize>().map_err(|_|blocked())?;if size>MAX_DECODED{return Err(limited());}
        if bytes.len()-split-1!=size{return Err(blocked());}Ok((kind.into(),size,written))
    }
    type Inventory=BTreeMap<Vec<u8>,(u32,String)>;
    fn tree_inventory(raw:&[u8],len:usize)->Result<Inventory>{
        let mut out=BTreeMap::new();if raw.is_empty(){return Ok(out);}
        for r in raw.strip_suffix(b"\0").ok_or_else(blocked)?.split(|b|*b==0){
            if out.len()>=16{return Err(limited());}
            let(mode,oid,key)=crate::git::content_search::tree_entry(r,len)?;
            safe_path(key)?;strict_oid(oid.as_bytes(),len)?;
            if mode==0o040000||out.insert(key.to_vec(),(mode,oid)).is_some(){return Err(blocked());}
        }Ok(out)
    }
    fn index_inventory(raw:&[u8],len:usize)->Result<Option<Inventory>>{
        let rows=crate::git::index_inspect::parse_rows(raw,len,b"",false)?;if rows.len()>16{return Err(limited());}
        let mut out=BTreeMap::new();for row in rows{
            if row.stages.len()!=1||row.stages[0].stage!=0||row.stages[0].mode==0o040000{return Ok(None);}
            let stage=&row.stages[0];safe_path(&row.path_key)?;strict_oid(stage.oid.as_bytes(),len)?;
            if out.insert(row.path_key,(stage.mode,stage.oid.clone())).is_some(){return Err(blocked());}
        }Ok(Some(out))
    }
    fn private_file(root:&Path,key:&str,raw:&[u8])->Result<()>{
        let dest=root.join(key);std::fs::create_dir_all(dest.parent().ok_or_else(failed)?).map_err(|_|failed())?;
        std::fs::OpenOptions::new().create_new(true).write(true).open(dest).map_err(|_|failed())?.write_all(raw).map_err(|_|failed())
    }
    #[cfg(test)]
    #[test]
    fn exact_loose_envelope_and_stage_inventory_refuse_ambiguous_input(){
        use miniz_oxide::deflate::compress_to_vec_zlib;
        let valid=compress_to_vec_zlib(b"blob 3\0abc",6);assert_eq!(loose_envelope(&valid).unwrap().0,"blob");
        let mut trailing=valid.clone();trailing.push(0);assert!(loose_envelope(&trailing).is_err());assert!(loose_envelope(&valid[..valid.len()-1]).is_err());
        for body in [b"blob 03\0abc".as_slice(),b"blob 4\0abc".as_slice(),b"unknown 3\0abc".as_slice()]{assert!(loose_envelope(&compress_to_vec_zlib(body,6)).is_err());}
        let n=600*1024;let mut large=format!("blob {n}\0").into_bytes();large.resize(large.len()+n,b'a');assert!(matches!(loose_envelope(&compress_to_vec_zlib(&large,6)),Err(e) if e.code==ErrorCode::ResourceLimit as i32));
        for len in [40,64]{let id="a".repeat(len);let index=format!("100644 {id} 0\tf\0");let tree=format!("100644 blob {id}\tf\0");
            assert_eq!(index_inventory(index.as_bytes(),len).unwrap().unwrap(),tree_inventory(tree.as_bytes(),len).unwrap());
            assert!(index_inventory(format!("100644 {id} 2\tf\0").as_bytes(),len).unwrap().is_none());
            assert!(index_inventory(format!("040000 {id} 0\tdir/\0").as_bytes(),len).unwrap().is_none());
            assert!(index_inventory(format!("100644 {id} 0\tf\0{index}").as_bytes(),len).is_err());}
    }
    struct WorkSeal{reader:Reader,files:Vec<(Vec<u8>,Observation)>}
    struct Checked{image:Image,work:Option<WorkSeal>,children:Vec<CollaborationLocalRow>}
    impl Git{
        async fn local_module_checked(&self,ctx:&Context,path:&str,row:&mut CollaborationLocalRow,c:&Cancel)->Result<Checked>{
            let img=image(ctx,path,c)?;let scratch=Self::private_git_cache(ctx,None)?;let dir=scratch.path();
            let fmt=format!("--object-format={}",ctx.repo.object_format);
            let args=["init","--quiet","--bare","--template=","--ref-format=files","--initial-branch=main",&fmt,"."].map(str::to_owned);
            let(code,out)=self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(8),true,Some(dir),1024).await?;
            if code!=Some(0)||!out.is_empty(){return Err(blocked());}
            let args=["config","--file","-","--no-includes","--null","--list"].map(str::to_owned);
            let(code,raw)=self.run_child(self.command(Some(dir),&args),Some(get(&img.files,"config")?.to_vec()),c.clone(),Duration::from_secs(5),true,Some(dir),65536).await?;
            if code!=Some(0){return Err(blocked());}config_profile(&raw,&ctx.repo.object_format)?;
            let mut ids=Vec::new();let mut input=Vec::new();let mut decoded=0usize;
            for key in &img.loose{check(c)?;let compressed=get(&img.files,key)?;
                let(kind,size,written)=loose_envelope(compressed)?;decoded=decoded.checked_add(written).ok_or_else(limited)?;
                if decoded>CAP{return Err(limited());}
                let oid=key.strip_prefix("objects/").ok_or_else(blocked)?.replace('/',"");strict_oid(oid.as_bytes(),ctx.oid_len)?;
                private_file(dir,key,compressed)?;input.extend_from_slice(oid.as_bytes());input.push(b'\n');ids.push((oid,kind,size));}
            let args=["cat-file","--batch-check=%(objectname) %(objecttype) %(objectsize)"].map(str::to_owned);
            let(code,raw)=self.run_child(self.command(Some(dir),&args),Some(input),c.clone(),Duration::from_secs(8),true,Some(dir),16384).await?;
            if code!=Some(0){return Err(blocked());}
            let raw=std::str::from_utf8(&raw).map_err(|_|blocked())?;let rows=raw.strip_suffix('\n').ok_or_else(blocked)?.split('\n').collect::<Vec<_>>();
            if rows.len()!=ids.len(){return Err(blocked());}
            for (line,(id,kind,size)) in rows.into_iter().zip(&ids){let fields=line.split(' ').collect::<Vec<_>>();
                if fields.len()!=3||fields[0]!=id.as_str()||fields[1]!=kind.as_str()||fields[2]!=size.to_string().as_str(){return Err(blocked());}
            }
            // Check actual native object types and full ordinary object
            // closure independently in the isolated copy, not source Git.
            for oid in [&row.oid,&img.head]{if !ids.iter().any(|(id,kind,_)|id==oid&&kind=="commit"){return Err(blocked());}}
            // Remove the expected unborn-HEAD fsck notice with a private
            // fixed ref only; any other warning/failure remains refused.
            private_file(dir,"refs/heads/main",format!("{}\n",img.head).as_bytes())?;
            let args=["fsck","--strict","--no-reflogs","--no-dangling","--no-progress",&row.oid,&img.head].map(str::to_owned);
            let(code,out)=self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(15),true,Some(dir),16384).await?;
            if code!=Some(0)||!out.is_empty(){return Err(blocked());}
            let args=["ls-tree","-r","-z","--full-tree",&img.head].map(str::to_owned);
            let(code,actual_raw)=self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(10),true,Some(dir),65536).await?;
            if code!=Some(0){return Err(blocked());}let actual_map=tree_inventory(&actual_raw,ctx.oid_len)?;
            let actual_rows=path_rows(&actual_raw,ctx.oid_len)?;
            let args=["ls-tree","-r","-z","--full-tree",&row.oid].map(str::to_owned);
            let(code,recorded_raw)=self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(10),true,Some(dir),65536).await?;
            if code!=Some(0){return Err(blocked());}tree_inventory(&recorded_raw,ctx.oid_len)?;
            let recorded_rows=path_rows(&recorded_raw,ctx.oid_len)?;
            private_file(dir,"index",get(&img.files,"index")?)?;
            // Do not trust cache-tree or sparse/split-index shortcuts as
            // evidence of equality. Compare exact native visible stage-0
            // path/mode/OID inventory; conflicts/sparse remain unknown.
            let args=["ls-files","--stage","--sparse","-z"].map(str::to_owned);
            let(code,raw)=self.run_child(self.command(Some(dir),&args),None,c.clone(),Duration::from_secs(10),true,Some(dir),65536).await?;
            if code!=Some(0){return Err(blocked());}let staged=index_inventory(&raw,ctx.oid_len)?;
            row.local_head_oid=img.head.clone();row.local_observation=if row.oid==img.head{"head_matches_recorded"}else{"head_differs_recorded"}.into();
            row.staged_observation=match staged{Some(map) if map==actual_map=>"index_inventory_matches_head",Some(_)=>"index_inventory_differs_head",None=>"unknown"}.into();
            row.working_observation="unknown".into();
            let(full,_,_)=anchors(ctx,path)?;let metadata=full.join(".git");let reader=Reader::open(&full,&metadata,&metadata)?;
            reader.require_bound_identity([img.root,img.meta,img.meta])?;
            let mut file_seals=Vec::new();let mut differs=false;
            // Only selected committed ordinary root files, no filters or
            // interpretation of untracked/ignored files or executable bits.
            let files=actual_rows.iter().filter(|r|r.state=="file").collect::<Vec<_>>();
            if !files.is_empty()&&files.len()<=8&&files.iter().all(|r|std::str::from_utf8(&r.path_key).is_ok_and(leaf)){
                let mut total=0usize;for f in files{let expected=self.read_presentation_blob(dir,&f.oid,ctx.oid_len,65536,c).await?;
                    let metadata=reader.observe_entry_metadata(&f.path_key,c)?;if metadata.size>65536{return Err(limited());}if metadata.kind==EntryKind::Unsafe||metadata.kind==EntryKind::Directory{return Err(blocked());}
                    let o=reader.capture_owned_bounded(&f.path_key,65536,c)?;match &o.body{
                        Body::Missing=>differs=true,
                        Body::Regular{bytes,..}=>{total=total.checked_add(bytes.len()).ok_or_else(limited)?;if total>256*1024{return Err(limited());}differs|=*bytes!=expected;},
                    }file_seals.push((f.path_key.clone(),o));}
                row.working_observation=if differs{"tracked_raw_difference"}else{"tracked_raw_match_cleanliness_unknown"}.into();
            }
            let children=if row.oid==img.head{recorded_rows.into_iter().filter(|r|r.state=="gitlink").collect()}else{Vec::new()};
            if image(ctx,path,c)?!=img{return Err(stale_module());}
            for (key,o) in &file_seals{if reader.capture_owned_bounded(key,65536,c)?!=*o{return Err(stale_module());}}
            Ok(Checked{image:img,work:Some(WorkSeal{reader,files:file_seals}),children})
        }
        pub(in crate::git::collaboration_local) async fn recursive_local_preflight(&self,ctx:&Context,q:&CollaborationLocalQuery,v:&mut CollaborationLocalResult,c:&Cancel)->Result<()>{
            if v.resolved_oid!=ctx.repo.head_oid||ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale_module());}
            if q.initialize||!q.recursive||q.revision!="HEAD"||v.rows.len()!=1||ctx.repo.bare||ctx.repo.git_dir!=ctx.repo.common_dir||Path::new(&ctx.repo.git_dir)!=Path::new(&ctx.repo.root).join(".git"){return Err(blocked());}
            let top=std::str::from_utf8(&q.path_key).map_err(|_|blocked())?.to_owned();if !leaf(&top){return Err(blocked());}
            // Accept the exact first selected embedded module and at most
            // one child gitlink (not arbitrary other modules or paths).
            let mut checked=Vec::new();let mut path=top;
            for level in 0..2{
                let row=v.rows.last_mut().ok_or_else(blocked)?;
                match Box::pin(self.local_module_checked(ctx,&path,row,c)).await{
                    Ok(mut proof)=>{
                        if proof.children.len()>1||level==1&&!proof.children.is_empty(){return Err(limited());}
                        let next=proof.children.pop();checked.push((path.clone(),proof));
                        if let Some(mut next)=next{let name=std::str::from_utf8(&next.path_key).map_err(|_|blocked())?;if !leaf(name){return Err(blocked());}
                            path=format!("{path}/{name}");next.path_key=path.as_bytes().to_vec();next.display_path=path.clone();v.rows.push(next);
                        }else{break;}
                    }
                    Err(e) if matches!(ErrorCode::try_from(e.code),Ok(ErrorCode::Unsupported|ErrorCode::GitFailed|ErrorCode::NotRepository))=>{
                        row.local_head_oid.clear();row.local_observation="unavailable_or_unsafe".into();row.staged_observation="unknown".into();row.working_observation="unknown".into();break;
                    }
                    Err(e)=>return Err(e),
                }
            }
            // Both levels must still match after the complete observation.
            for (path,proof) in checked{
                if image(ctx,&path,c).map_err(|e|if matches!(ErrorCode::try_from(e.code),Ok(ErrorCode::Canceled|ErrorCode::ResourceLimit|ErrorCode::Timeout)){e}else{stale_module()})?!=proof.image{return Err(stale_module());}
                if let Some(w)=proof.work{w.reader.require_bound_identity([proof.image.root,proof.image.meta,proof.image.meta])?;for(key,o)in w.files{if w.reader.capture_owned_bounded(&key,65536,c)?!=o{return Err(stale_module());}}}
            }
            check(c)?;if ctx.opened_identity!=Some(preview_context_identity(ctx)?){return Err(stale_module());}v.total=v.rows.len()as u32;v.status="recursive_local_preflight".into();v.recursive_local_observed=true;Ok(())
        }
    }
}
#[cfg(not(target_os="linux"))]
impl Git{
    pub(super) async fn recursive_local_preflight(&self,_:&Context,_:&CollaborationLocalQuery,_:&mut CollaborationLocalResult,_:&Cancel)->Result<()>{
        Err(failure(ErrorCode::Unsupported,"当前平台未提供此严格本机嵌入式模块递归读取"))
    }
}
