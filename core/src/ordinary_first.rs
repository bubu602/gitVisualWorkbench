// Narrow ordinary unborn first-commit candidate. Intentionally not a
// general repository writer. The ordinary Open identity is mandatory.
use super::*;
use std::os::fd::AsRawFd;
const ORD_PREFIX:&str="gitdock-ordinary-first-";
const RAW_CAP:u64=1024*1024;
include!("ordinary_hook.inc.rs");
fn od()->pb::Failure{failure(pb::ErrorCode::Unsupported,"只支持已打开的受信任 Linux 严格未出生仓库；不扩大写权限")}
fn bad()->pb::Failure{failure(pb::ErrorCode::StaleContext,"首次提交候选或备份已变化；不自动重放")}
fn mount(p:&Path,dir:bool)->Result<u64>{
    let mut o=fs::OpenOptions::new();o.read(true).custom_flags(libc::O_NOFOLLOW|libc::O_NONBLOCK|if dir{libc::O_DIRECTORY}else{0});
    let f=o.open(p).map_err(|_|bad())?;let m=f.metadata().map_err(|_|bad())?;
    let l=fs::symlink_metadata(p).map_err(|_|bad())?;if (m.dev(),m.ino())!=(l.dev(),l.ino())||m.is_dir()!=dir||(!dir&&!m.is_file()){return Err(bad());}
    let mut s=std::mem::MaybeUninit::<libc::statx>::zeroed();
    if unsafe{libc::statx(f.as_raw_fd(),b"\0".as_ptr().cast(),libc::AT_EMPTY_PATH|libc::AT_STATX_SYNC_AS_STAT,libc::STATX_MNT_ID,s.as_mut_ptr())}!=0{return Err(od());}
    let s=unsafe{s.assume_init()};if s.stx_mask&libc::STATX_MNT_ID==0{return Err(od());}Ok(s.stx_mnt_id)
}
fn absent(p:&Path)->Result<()>{
    if matches!(fs::symlink_metadata(p),Err(e) if e.kind()==std::io::ErrorKind::NotFound){Ok(())}else{Err(od())}
}
fn leaf(s:&str)->bool{
    !s.is_empty()&&s.len()<=80&&s.as_bytes()[0].is_ascii_alphanumeric()&&s.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))&&
        !s.ends_with('.')&&!s.to_ascii_lowercase().ends_with(".lock")&&bm::validate_path(s.as_bytes(),Platform::Unix).is_ok()
}
fn member_name(s:&str,multi:bool)->bool{leaf(s)||(multi&&s==".gitignore")}
fn selected_names(paths:Vec<Vec<u8>>,multi:bool)->Result<Vec<String>>{
    if paths.is_empty()||paths.len()>(if multi{4}else{1}){return Err(od());}
    let mut names=paths.into_iter().map(|v|String::from_utf8(v).map_err(|_|od())).collect::<Result<Vec<_>>>()?;
    if names.iter().any(|v|!member_name(v,multi)){return Err(od());}names.sort();
    if names.windows(2).any(|v|v[0]==v[1]){return Err(od());}Ok(names)
}
fn author(name:&str,email:&str)->Result<String>{
    if name.len()>80||name.trim()!=name||name.is_empty()||!name.bytes().all(|b|b.is_ascii_alphanumeric()||b" ._-'".contains(&b))||
        email.len()>128||email.split('@').count()!=2||email.starts_with('@')||email.ends_with('@')||!email.bytes().all(|b|b.is_ascii_alphanumeric()||b"._+-@".contains(&b)){return Err(od());}
    Ok(format!("{name} <{email}>"))
}
fn config_ok(b:&[u8],fmt:ObjectFormat)->bool{
    let Ok(s)=std::str::from_utf8(b)else{return false};let mut section="";let mut seen=std::collections::BTreeSet::new();
    for l in s.lines().map(str::trim).filter(|l|!l.is_empty()){
        if l=="[core]"{section="core";continue;}if l=="[extensions]"{section="extensions";continue;}
        let Some((k,v))=l.split_once('=')else{return false};let (k,v)=(k.trim(),v.trim());
        if !seen.insert((section,k))||!match(section,k,v){
            ("core","repositoryformatversion","0")=>fmt==ObjectFormat::Sha1,
            ("core","repositoryformatversion","1")=>fmt==ObjectFormat::Sha256,
            ("core","filemode","true")|("core","bare","false")|("core","logallrefupdates","true")|
            ("core","autocrlf","false")|("core","ignorecase","false")=>true,
            ("extensions","objectformat","sha256")=>fmt==ObjectFormat::Sha256,_=>false
        }{return false;}
    }
    [("core","repositoryformatversion"),("core","filemode"),("core","bare")].iter().all(|k|seen.contains(k))&&
        (fmt!=ObjectFormat::Sha256||seen.contains(&("extensions","objectformat")))
}
#[derive(Clone)]
struct Member{file:String,identity:(u64,u64),mode:u32}
#[derive(Clone)]
struct OrdinarySource{
    root:PathBuf,identity:[(u64,u64);3],repository:Key,tree:Key,objects:Key,heads:Key,config:Key,format:ObjectFormat,
    members:Vec<Member>,multi:bool,born:bool,extra:Option<Member>,hook:Option<HookSeal>,index_identity:(u64,u64),index_mode:u32,mnt:u64,raw:Key
}
impl OrdinarySource{
    fn enroll(repo:&pb::Repository,identity:[(u64,u64);3],names:Vec<String>,multi:bool,c:&Cancel)->Result<Self>{
        Self::enroll_profile(repo,identity,names,multi,false,None,false,c)
    }
    fn enroll_born(repo:&pb::Repository,identity:[(u64,u64);3],names:Vec<String>,c:&Cancel)->Result<Self>{
        Self::enroll_profile(repo,identity,names,true,true,None,false,c)
    }
    fn enroll_four(repo:&pb::Repository,identity:[(u64,u64);3],names:Vec<String>,extra:String,c:&Cancel)->Result<Self>{Self::enroll_profile(repo,identity,names,true,false,Some(extra),false,c)}
    fn enroll_born_four(repo:&pb::Repository,identity:[(u64,u64);3],names:Vec<String>,extra:String,c:&Cancel)->Result<Self>{Self::enroll_profile(repo,identity,names,true,true,Some(extra),false,c)}
    fn enroll_profile(repo:&pb::Repository,identity:[(u64,u64);3],names:Vec<String>,multi:bool,born:bool,extra_name:Option<String>,audited:bool,c:&Cancel)->Result<Self>{
        if repo.bare||repo.shallow||!repo.sequence.is_empty()||repo.head_ref!="refs/heads/main"||repo.git_dir!=repo.common_dir||identity[1]!=identity[2]||
            names.is_empty()||names.len()>(if multi{4}else{1})||names.iter().any(|v|!member_name(v,multi))||names.windows(2).any(|v|v[0]>=v[1]){return Err(od());}
        if let Some(extra)=&extra_name{if !multi||names.len()!=3||!names.iter().any(|v|v==".gitignore")||!leaf(extra)||names.iter().any(|v|v.eq_ignore_ascii_case(extra))||names.iter().enumerate().any(|(i,v)|names[..i].iter().any(|w|w.eq_ignore_ascii_case(v))){return Err(od());}}
        if born{
            if repo.head_oid.is_empty()||repo.branches.len()!=1||repo.branches[0].name!="refs/heads/main"||repo.branches[0].oid!=repo.head_oid{return Err(od());}
        }else if !repo.head_oid.is_empty()||!repo.branches.is_empty(){return Err(od());}
        let root=PathBuf::from(&repo.root);let g=root.join(".git");
        if root.canonicalize().map_err(|_|bad())?!=root||Path::new(&repo.git_dir)!=g{return Err(od());}
        let hook=if audited{if extra_name.is_none()||born{return Err(od());}Some(HookSeal::capture(&g,c)?)}else{None};
        let p=if audited{crate::enrollment_preflight::preflight_audited_commit_msg(repo.clone(),identity,c)?}else{crate::enrollment_preflight::preflight(pb::EnrollmentPreflightQuery{tree_id:repo.tree_id.clone()},repo.clone(),identity,"refs/heads/main".into(),c)?};
        if !p.structural_candidate||!p.index_present{return Err(od());}
        let format=format(&repo.object_format)?;
        let cfg=regular(&g.join("config"),64*1024)?;if !config_ok(&cfg,format){return Err(od());}
        let mut members=Vec::new();
        for file in names{let md=fs::symlink_metadata(root.join(&file)).map_err(|_|bad())?;
            if !md.is_file()||md.nlink()!=1{return Err(od());}
            members.push(Member{file,identity:(md.dev(),md.ino()),mode:md.mode()&0o7777});
        }
        let extra=if let Some(file)=extra_name{let md=fs::symlink_metadata(root.join(&file)).map_err(|_|bad())?;if !md.is_file()||md.nlink()!=1{return Err(od());}Some(Member{file,identity:(md.dev(),md.ino()),mode:md.mode()&0o7777})}else{None};
        let ix=fs::symlink_metadata(g.join("index")).map_err(|_|bad())?;
        let source=Self{repository:dir_key(&g)?,tree:dir_key(&root)?,objects:dir_key(&g.join("objects"))?,heads:dir_key(&g.join("refs/heads"))?,
            config:key(&cfg),format,members,multi,born,extra,hook,index_identity:(ix.dev(),ix.ino()),index_mode:ix.mode()&0o7777,mnt:mount(&root,true)?,raw:key(&regular(&g.join("index"),RAW_CAP)?),root,identity};
        source.check(false,c)?;Ok(source)
    }
    // For the new four-root scope use anchored capability reads for every
    // explicitly selected working member, including the retained extra. The
    // leaf identity/mode must match enrollment; no path-follow fallback.
    fn member_bytes(&self,m:&Member,c:&Cancel)->Result<Vec<u8>>{
        if self.extra.is_none(){return regular(&self.root.join(&m.file),MAX_TEXT as u64);}
        use crate::worktree_capture::{Reader,Body};
        let g=self.root.join(".git");let reader=Reader::open(&self.root,&g,&g)?;reader.require_bound_identity(self.identity)?;
        let observed=reader.capture(m.file.as_bytes(),c)?;reader.recheck(m.file.as_bytes(),&observed,c)?;
        match observed.body{Body::Regular{bytes,identity,mode:Some(mode),..} if identity==m.identity&&mode==m.mode&&bytes.len()<=MAX_TEXT=>Ok(bytes),_=>Err(bad())}
    }
    fn check(&self,locks:bool,c:&Cancel)->Result<()>{self.check_profile(locks,false,c)}
    fn check_profile(&self,locks:bool,stash:bool,c:&Cancel)->Result<()>{
        let root=&self.root;let g=root.join(".git");
        if root.canonicalize().map_err(|_|bad())?!=*root||mount(root,true)?!=self.mnt||dir_key(root)?!=self.tree||dir_key(&g)?!=self.repository||
            dir_key(&g.join("objects"))?!=self.objects||dir_key(&g.join("refs/heads"))?!=self.heads{return Err(bad());}
        let rm=fs::symlink_metadata(root).map_err(|_|bad())?;let gm=fs::symlink_metadata(&g).map_err(|_|bad())?;
        if (rm.dev(),rm.ino())!=self.identity[0]||(gm.dev(),gm.ino())!=self.identity[1]||rm.uid()!=unsafe{libc::geteuid()}||rm.mode()&0o022!=0{return Err(bad());}
        let mut count=0;
        fn walk(p:&Path,root:&Path,dev:u64,mnt:u64,locks:bool,stash:bool,depth:usize,count:&mut usize,c:&Cancel)->Result<()>{
            *count+=1;if *count>512||depth>12||*c.borrow(){return Err(od());}
            let m=fs::symlink_metadata(p).map_err(|_|bad())?;
            if !(m.is_dir()||(m.is_file()&&m.nlink()==1))||m.dev()!=dev||m.uid()!=unsafe{libc::geteuid()}||m.mode()&0o022!=0||mount(p,m.is_dir())?!=mnt{return Err(od());}
            let name=p.file_name().and_then(|n|n.to_str()).ok_or_else(od)?;
            if name.ends_with(".lock"){
                let part=p.strip_prefix(root).map_err(|_|bad())?;
                if !locks||(![Path::new("index.lock"),Path::new("HEAD.lock"),Path::new("refs/heads/main.lock")].contains(&part)&&!(stash&&part==Path::new("refs/stash.lock"))){return Err(od());}
            }
            if name.starts_with("sharedindex.")||name.ends_with(".promisor"){return Err(od());}
            if m.is_dir(){for e in fs::read_dir(p).map_err(|_|bad())?{walk(&e.map_err(|_|bad())?.path(),root,dev,mnt,locks,stash,depth+1,count,c)?;}}
            else if !m.is_file()||m.nlink()!=1{return Err(od());}
            Ok(())
        }
        walk(&g,&g,rm.dev(),self.mnt,locks,stash,0,&mut count,c)?;
        for name in ["commondir","worktrees","reftable","objects/info/alternates","info/attributes","config.worktree","packed-refs","shallow","MERGE_HEAD","CHERRY_PICK_HEAD","REVERT_HEAD","sequencer","rebase-merge","rebase-apply","modules","refs/replace","info/grafts","info/sparse-checkout","objects/info/packs"]{absent(&g.join(name))?;}
        if let Some(hook)=&self.hook{hook.same(&g,c)?;}else if let Ok(_)=fs::symlink_metadata(g.join("hooks")){if fs::read_dir(g.join("hooks")).map_err(|_|bad())?.next().is_some(){return Err(od());}}
        let ix=fs::symlink_metadata(g.join("index")).map_err(|_|bad())?;
        if !ix.is_file()||(ix.dev(),ix.ino())!=self.index_identity||ix.mode()&0o7777!=self.index_mode{return Err(bad());}
        if regular(&g.join("HEAD"),1024)?!=b"ref: refs/heads/main\n"||key(&regular(&g.join("config"),64*1024)?)!=self.config||key(&regular(&g.join("index"),RAW_CAP)?)!=self.raw{return Err(bad());}
        let paths=fs::read_dir(root).map_err(|_|bad())?.map(|e|e.map(|e|e.file_name())).collect::<std::io::Result<Vec<_>>>().map_err(|_|bad())?;
        if paths.len()!=self.members.len()+1+self.extra.is_some() as usize||!paths.iter().any(|p|p==".git")||self.members.iter().chain(self.extra.iter()).any(|m|!paths.iter().any(|p|p==m.file.as_str())){return Err(od());}
        for member in self.members.iter().chain(self.extra.iter()){
            let permitted_mode=if self.extra.is_some()&&member.file==".gitignore"{member.mode==0o600}else if self.extra.as_ref().is_some_and(|e|e.file==member.file){matches!(member.mode,0o600|0o644)}else{matches!(member.mode,0o644|0o755)};
            let f=root.join(&member.file);let md=fs::symlink_metadata(&f).map_err(|_|bad())?;
            if !md.is_file()||md.uid()!=unsafe{libc::geteuid()}||md.nlink()!=1||md.dev()!=rm.dev()||mount(&f,false)?!=self.mnt||(md.dev(),md.ino())!=member.identity||
                md.mode()&0o7777!=member.mode||!permitted_mode{return Err(od());}
        }
        Ok(())
    }
}
// Git's v2 SHA-1 index trailer is a raw (not object-framed) SHA-1.
// This is format validation only. Transaction integrity uses SHA-256.
pub(crate) fn index_sha1(b:&[u8])->[u8;20]{
    let mut bytes=b.to_vec();bytes.push(0x80);while bytes.len()%64!=56{bytes.push(0);}bytes.extend((b.len() as u64*8).to_be_bytes());
    let mut h=[0x67452301u32,0xefcdab89,0x98badcfe,0x10325476,0xc3d2e1f0];
    for block in bytes.chunks_exact(64){
        let mut w=[0u32;80];for (i,part) in block.chunks_exact(4).enumerate(){w[i]=u32::from_be_bytes(part.try_into().expect("fixed word"));}
        for i in 16..80{w[i]=(w[i-3]^w[i-8]^w[i-14]^w[i-16]).rotate_left(1);}
        let [mut a,mut b,mut c,mut d,mut e]=h;
        for (i,v) in w.into_iter().enumerate(){
            let (f,k)=match i{0..=19=>((b&c)|(!b&d),0x5a827999),20..=39=>(b^c^d,0x6ed9eba1),40..=59=>((b&c)|(b&d)|(c&d),0x8f1bbcdc),_=>(b^c^d,0xca62c1d6)};
            let t=a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(v);
            e=d;d=c;c=b.rotate_left(30);b=a;a=t;
        }
        for (o,v) in h.iter_mut().zip([a,b,c,d,e]){*o=o.wrapping_add(v);}
    }
    let mut result=[0u8;20];for (i,v) in h.into_iter().enumerate(){result[i*4..i*4+4].copy_from_slice(&v.to_be_bytes());}result
}
#[cfg(test)]
#[test]
fn raw_sha1_index_checksum_vectors(){
    assert_eq!(hex(&index_sha1(b"")),"da39a3ee5e6b4b0d3255bfef95601890afd80709");
    assert_eq!(hex(&index_sha1(b"abc")),"a9993e364706816aba3e25717850c26c9cd0d89d");
}
fn native_index_lines(index:&[IndexEntry])->Result<Vec<u8>>{
    let mut lines=Vec::new();
    for e in index{let path=std::str::from_utf8(&e.path_key).map_err(|_|bad())?;let oid=std::str::from_utf8(&e.oid).map_err(|_|bad())?;
        lines.extend(format!("{:o} {oid} 0\t{path}\0",e.mode).as_bytes());}
    Ok(lines)
}
fn native_tree_lines(index:&[IndexEntry])->Result<Vec<u8>>{
    let mut lines=Vec::new();
    for e in index{let path=std::str::from_utf8(&e.path_key).map_err(|_|bad())?;let oid=std::str::from_utf8(&e.oid).map_err(|_|bad())?;
        lines.extend(format!("{:o} blob {oid}\t{path}\0",e.mode).as_bytes());}
    Ok(lines)
}
#[derive(Clone)]
struct ParsedIndexEntry{file:String,mode:u32,oid:String}
fn parse_bounded_index(raw:&[u8],fmt:ObjectFormat,multi:bool,born:bool)->Result<Vec<ParsedIndexEntry>>{
    let oid_len=if fmt==ObjectFormat::Sha1{40}else{64};let width=oid_len/2;
    if raw.len()<12+42+width+1+width||raw.len()>RAW_CAP as usize||&raw[..4]!=b"DIRC"||&raw[4..8]!=[0,0,0,2]{return Err(od());}
    let count=u32::from_be_bytes(raw[8..12].try_into().map_err(|_|bad())?) as usize;
    if count==0||count>(if multi{4}else{1}){return Err(od());}
    let end=raw.len()-width;
    if (width==20&&index_sha1(&raw[..end]).as_slice()!=&raw[end..])||(width==32&&key(&raw[..end]).0.as_slice()!=&raw[end..]){return Err(od());}
    let mut start=12usize;let mut entries:Vec<ParsedIndexEntry>=Vec::new();
    for _ in 0..count{
        let header=start.checked_add(42+width).ok_or_else(bad)?;if header>=end{return Err(od());}
        let n=raw[header..end].iter().position(|b|*b==0).ok_or_else(od)?;
        let file=std::str::from_utf8(&raw[header..header+n]).map_err(|_|od())?.to_owned();
        if !member_name(&file,multi)||entries.last().is_some_and(|e|e.file>=file){return Err(od());}
        let used=header+n+1-start;let padded=(used+7)&!7;
        if start+padded>end||raw[header+n+1..start+padded].iter().any(|b|*b!=0){return Err(od());}
        let flags=u16::from_be_bytes(raw[header-2..header].try_into().map_err(|_|bad())?);if flags!=n as u16{return Err(od());}
        let mode=u32::from_be_bytes(raw[start+24..start+28].try_into().map_err(|_|bad())?);
        if !matches!(mode,0o100644|0o100755){return Err(od());}
        let oid=hex(&raw[start+40..start+40+width]);if oid.bytes().all(|b|b==b'0'){return Err(od());}
        entries.push(ParsedIndexEntry{file,mode,oid});start+=padded;
    }
    // A normal native Git add in a born flat repo may invalidate the root
    // cache tree. Accept only that exact empty root TREE record, never
    // arbitrary optional/split/sparse extensions; first profiles unchanged.
    if start!=end&&!(born&&&raw[start..end]==b"TREE\0\0\0\x06\0-1 0\n"){return Err(od());}
    Ok(entries)
}
fn source_safeguard(s:&OrdinarySource)->Vec<u8>{
    let mut safeguard=Vec::new();for k in [s.config,s.objects,s.heads]{safeguard.extend(k.0);}
    if s.multi{safeguard.extend(if s.born{b"born-v1".as_slice()}else{b"multi-v1".as_slice()});safeguard.push(s.members.len() as u8);for member in &s.members{safeguard.extend((member.file.len() as u16).to_be_bytes());safeguard.extend(member.file.as_bytes());safeguard.extend(member.identity.0.to_be_bytes());safeguard.extend(member.identity.1.to_be_bytes());safeguard.extend(member.mode.to_be_bytes());}}
    else{let member=&s.members[0];safeguard.extend(member.identity.0.to_be_bytes());safeguard.extend(member.identity.1.to_be_bytes());}
    if let Some(extra)=&s.extra{safeguard.extend(b"four-root-v1\0");safeguard.extend((extra.file.len() as u16).to_be_bytes());safeguard.extend(extra.file.as_bytes());safeguard.extend(extra.identity.0.to_be_bytes());safeguard.extend(extra.identity.1.to_be_bytes());safeguard.extend(extra.mode.to_be_bytes());}
    if let Some(hook)=&s.hook{safeguard.extend(hook.binding());}
    safeguard.extend(s.mnt.to_be_bytes());safeguard.extend(s.index_identity.0.to_be_bytes());safeguard.extend(s.index_identity.1.to_be_bytes());safeguard.extend(s.index_mode.to_be_bytes());
    safeguard
}
fn ordinary_observe(n:&Native,s:&OrdinarySource,locks:bool,c:&Cancel)->Result<(Image,Contents,Vec<u8>)>{ordinary_observe_profile(n,s,locks,false,c).map(|(i,b,r,_)|(i,b,r))}
fn ordinary_observe_profile(n:&Native,s:&OrdinarySource,locks:bool,stash:bool,c:&Cancel)->Result<(Image,Contents,Vec<u8>,Option<String>)>{
    s.check_profile(locks,stash,c)?;let g=s.root.join(".git");let raw=regular(&g.join("index"),RAW_CAP)?;
    let log_seal=if stash{Some(crate::first_commit_cli::RefLogSnapshot::read(&s.root).map_err(map)?)}else{None};
    let oid_len=if s.format==ObjectFormat::Sha1{40}else{64};
    let parsed=parse_bounded_index(&raw,s.format,s.multi,s.born)?;
    if parsed.len()!=s.members.len(){return Err(od());}
    let mut index=Vec::new();let mut worktree=Vec::new();let mut contents=BTreeMap::new();let mut live_bytes=Vec::new();
    for (e,member) in parsed.into_iter().zip(&s.members){
        let git_mode=if s.extra.is_some()&&member.file==".gitignore"&&member.mode==0o600{0o100644}else{0o100000|member.mode};
        if e.file!=member.file||e.mode!=git_mode{return Err(od());}
        let data=n.run(&s.root,&["cat-file","blob",&e.oid],None,c)?;
        let live=s.member_bytes(member,c)?;
        if data.len()>MAX_TEXT||live.len()>MAX_TEXT||(!s.multi&&data!=live){return Err(od());}
        if let Some(extra)=&s.extra{if member.file==".gitignore"&&(data!=format!("/{}\n",extra.file).as_bytes()||live!=data){return Err(od());}}
        index.push(IndexEntry{path_key:member.file.as_bytes().to_vec(),mode:e.mode,oid:e.oid.as_bytes().to_vec(),blob:Some(content(&data))});
        worktree.push(WorktreeEntry{path_key:member.file.as_bytes().to_vec(),kind:EntryKind::Regular as i32,mode:member.mode,content:Some(content(&live))});
        contents.insert(key(&data).0.to_vec(),data);contents.insert(key(&live).0.to_vec(),live.clone());live_bytes.push(live);
    }
    let extra_bytes=if let Some(extra)=&s.extra{
        let live=s.member_bytes(extra,c)?;
        // An exact ignored, non-indexed fourth root file is included in the
        // independently restored worktree catalog, never the commit tree.
        worktree.push(WorktreeEntry{path_key:extra.file.as_bytes().to_vec(),kind:EntryKind::Regular as i32,mode:extra.mode,content:Some(content(&live))});
        contents.insert(key(&live).0.to_vec(),live.clone());worktree.sort_by(|a,b|a.path_key.cmp(&b.path_key));Some(live)
    }else{None};
    if n.run(&s.root,&["ls-files","--stage","-z"],None,c)?!=native_index_lines(&index)?{return Err(bad());}
    if let Some(extra)=&s.extra{
        // Pinned native check: exact literal shared rule accounts for the
        // ignored fourth file. The complete index inventory above excludes it.
        let mut input=extra.file.as_bytes().to_vec();input.push(0);
        let actual=n.run(&s.root,&["-c","core.excludesFile=/dev/null","check-ignore","-v","-z","--no-index","--stdin"],Some(&input),c)?;
        let expected=format!(".gitignore\0{}\0/{}\0{}\0",1,extra.file,extra.file);
        if actual!=expected.as_bytes(){return Err(od());}
    }
    let mut refs=n.run(&s.root,&["for-each-ref","--format=%(refname) %(objectname)"],None,c)?;
    let stash_oid=if stash{
        if !s.born{return Err(od());}
        let body=refs.strip_suffix(b"\n").ok_or_else(bad)?;
        let mut rows=body.split(|b|*b==b'\n');
        let head=rows.next().ok_or_else(bad)?;
        let found=if let Some(row)=rows.next(){
            let oid=row.strip_prefix(b"refs/stash ").ok_or_else(od)?;
            if oid.len()!=oid_len||!oid.iter().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(b))||rows.next().is_some(){return Err(od());}
            let oid=String::from_utf8(oid.to_vec()).map_err(|_|bad())?;
            if regular(&g.join("refs/stash"),128)?!=format!("{oid}\n").as_bytes(){return Err(bad());}
            Some(oid)
        }else{absent(&g.join("refs/stash"))?;absent(&g.join("logs/refs/stash"))?;None};
        refs=[head,b"\n"].concat();found
    }else{None};
    let (head,refs,commit)=if refs.is_empty(){if s.born{return Err(od());}(Vec::new(),Vec::new(),None)}else{
        let row=line(refs)?;let (name,oid)=row.split_once(' ').ok_or_else(bad)?;
        if name!="refs/heads/main"||oid.len()!=oid_len||!oid.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)){return Err(od());}
        let stamp=stamp(n,&s.root,oid,c)?;let head=oid.as_bytes().to_vec();
        (head.clone(),vec![bm::RefState{name:name.as_bytes().to_vec(),oid:head}],Some(stamp))
    };
    let catalog=Manifest{version:if head.is_empty(){UNBORN_VERSION}else{1},object_format:s.format as i32,platform:Platform::Unix as i32,
        head_oid:head.clone(),target_oid:head,head_ref:b"refs/heads/main".to_vec(),refs,index,worktree,..Default::default()};
    if regular(&g.join("index"),RAW_CAP)?!=raw{return Err(bad());}
    for (member,live) in s.members.iter().zip(&live_bytes){if s.member_bytes(member,c)?!=*live{return Err(bad());}}
    if let (Some(extra),Some(bytes))=(&s.extra,&extra_bytes){if s.member_bytes(extra,c)?!=*bytes{return Err(bad());}}
    s.check_profile(locks,stash,c)?;
    let mut safeguard=source_safeguard(s);
    if let Some(logs)=&log_seal{
        let tip=std::str::from_utf8(&catalog.head_oid).map_err(|_|bad())?;
        if !logs.valid_tip(tip){return Err(od());}
        logs.same(&s.root).map_err(map)?;safeguard.extend(logs.seal());
    }
    let mut seal=key(&safeguard);
    if let Some(oid)=&stash_oid{
        let old=commit.as_ref().ok_or_else(bad)?;
        let (stamp,index_stamp)=born::observed_stash(n,s,old,oid,&catalog,c)?;
        seal=crate::born_commit::stash_safeguard(seal,&stamp,&index_stamp);
        if regular(&g.join("refs/stash"),128)?!=format!("{oid}\n").as_bytes()||regular(&g.join("index"),RAW_CAP)?!=raw{return Err(bad());}
        for (member,live) in s.members.iter().zip(&live_bytes){if regular(&s.root.join(&member.file),MAX_TEXT as u64)?!=*live{return Err(bad());}}
        s.check_profile(locks,stash,c)?;
        log_seal.as_ref().ok_or_else(bad)?.same(&s.root).map_err(map)?;
    }
    Ok((Image{repository:s.repository,tree:s.tree,safeguards:seal,index_image:key(&raw),catalog,commit},contents,raw,stash_oid))
}
struct OrdinaryDestination<'a>{n:&'a Native,root:PathBuf,names:Vec<String>,multi:bool,extra:Option<String>,fmt:ObjectFormat,c:Cancel}
impl UnbornRestoreTarget for OrdinaryDestination<'_>{
    fn identity(&self)->TxResult<(Key,Key)>{Ok((tx(dir_key(&self.root.join(".git")))?,tx(dir_key(&self.root))?))}
    fn add_index(&mut self,e:&IndexEntry,b:&[u8])->TxResult<()>{
        let file=std::str::from_utf8(&e.path_key).map_err(|_|Error::Unsupported)?;
        if !self.names.iter().any(|v|v==file)||!matches!(e.mode,0o100644|0o100755){return Err(Error::Unsupported);}
        let oid=tx(line(tx(self.n.run(&self.root,&["hash-object","-w","--stdin"],Some(b),&self.c))?))?;
        if oid.as_bytes()!=e.oid{return Err(Error::Unverified);}
        tx(self.n.run(&self.root,&["update-index","--add","--cacheinfo",&format!("{:o},{oid},{}",e.mode,file)],None,&self.c))?;Ok(())
    }
    fn create_worktree(&mut self,e:&WorktreeEntry,b:Option<&[u8]>)->TxResult<()>{
        let file=std::str::from_utf8(&e.path_key).map_err(|_|Error::Unsupported)?;
        let allowed=if self.extra.as_deref()==Some(file){matches!(e.mode,0o600|0o644)}else if self.extra.is_some()&&file==".gitignore"{e.mode==0o600}else{self.names.iter().any(|v|v==file)&&matches!(e.mode,0o644|0o755)};
        if !allowed||e.kind()!=EntryKind::Regular{return Err(Error::Unsupported);}
        let p=self.root.join(file);let mut f=fs::OpenOptions::new().create_new(true).write(true).mode(e.mode).open(&p).map_err(|_|Error::Unverified)?;
        f.write_all(b.ok_or(Error::Invalid)?).and_then(|_|f.sync_all()).map_err(|_|Error::Unverified)?;
        fs::set_permissions(&p,fs::Permissions::from_mode(e.mode)).map_err(|_|Error::Unverified)?;Ok(())
    }
    fn read_back(self)->TxResult<UnbornImage>{
        let g=self.root.join(".git");let md=fs::symlink_metadata(&self.root).map_err(|_|Error::Unverified)?;let gm=fs::symlink_metadata(&g).map_err(|_|Error::Unverified)?;
        let repo=pb::Repository{root:self.root.to_string_lossy().into_owned(),git_dir:g.to_string_lossy().into_owned(),common_dir:g.to_string_lossy().into_owned(),
            tree_id:g.to_string_lossy().into_owned(),object_format:format_text(self.fmt).into(),head_ref:"refs/heads/main".into(),..Default::default()};
        let identity=[(md.dev(),md.ino()),(gm.dev(),gm.ino()),(gm.dev(),gm.ino())];
        let s=tx(if let Some(extra)=self.extra{OrdinarySource::enroll_four(&repo,identity,self.names.clone(),extra,&self.c)}else{OrdinarySource::enroll(&repo,identity,self.names.clone(),self.multi,&self.c)})?;
        let (i,_,_)=tx(ordinary_observe(self.n,&s,false,&self.c))?;
        tx(self.n.run(&self.root,&["fsck","--full","--strict"],None,&self.c))?;
        Ok(UnbornImage{repository:i.repository,tree:i.tree,catalog:i.catalog})
    }
}
pub struct OrdinaryFirstSession{
    id:String,n:Native,source:OrdinarySource,stamp:CommitStamp,pack:Vec<u8>,author_name:String,author_email:String,prepared:Option<fc::Prepared>,
    receipt:fc::Receipt,store:Store,ledger:Option<Ledger>,records:Records,raw_record:RecordSpec,challenge:[u8;32],generation:u64,task:Option<i64>,hook_message:Option<String>,hook_before:Option<Key>,hook_attempted:bool,hook_outcome:Option<i32>
}
fn raw_spec(plan:Key,raw:&[u8])->RecordSpec{let mut b=b"gitdock/ordinary-first/raw-index".to_vec();b.extend(plan.0);spec(Kind::Backup,key(&b),raw)}
fn write_new_sync(p:&Path,b:&[u8])->Result<()>{
    let mut f=fs::OpenOptions::new().create_new(true).write(true).custom_flags(libc::O_NOFOLLOW).mode(0o600).open(p).map_err(|_|bad())?;
    f.write_all(b).and_then(|_|f.sync_all()).map_err(|_|bad())?;Ok(())
}
struct PlanInput{tree_id:String,names:Vec<String>,author_name:String,author_email:String,message:String,multi:bool,extra:Option<String>,audited:bool}
impl OrdinaryFirstSession{
    pub async fn prepare(exe:PathBuf,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstPlanRequest,generation:u64,c:Cancel)->Result<(pb::OrdinaryFirstPlan,Self)>{
        if !q.explicitly_review||!q.explicitly_private_backup{return Err(od());}
        let input=PlanInput{tree_id:q.tree_id,names:selected_names(vec![q.path_key],false)?,author_name:q.author_name,author_email:q.author_email,message:q.message,multi:false,extra:None,audited:false};
        tokio::task::spawn_blocking(move||Self::prepare_sync(exe,repo,identity,input,generation,c)).await.map_err(|_|bad())?
    }
    pub async fn prepare_multi(exe:PathBuf,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstMultiPlanRequest,generation:u64,c:Cancel)->Result<(pb::OrdinaryFirstPlan,Self)>{
        if !q.explicitly_all_staged||!q.explicitly_private_backup||!q.explicitly_preserve_live{return Err(od());}
        let input=PlanInput{tree_id:q.tree_id,names:selected_names(q.path_keys,true)?,author_name:q.author_name,author_email:q.author_email,message:q.message,multi:true,extra:None,audited:false};
        tokio::task::spawn_blocking(move||Self::prepare_sync(exe,repo,identity,input,generation,c)).await.map_err(|_|bad())?
    }
    pub async fn prepare_four(exe:PathBuf,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstFourPlanRequest,generation:u64,c:Cancel)->Result<(pb::OrdinaryFirstPlan,Self)>{
        if !q.explicitly_all_staged||!q.explicitly_private_backup||!q.explicitly_preserve_live||!q.explicitly_preserve_fourth{return Err(od());}
        let extra=String::from_utf8(q.kept_path).map_err(|_|od())?;
        let input=PlanInput{tree_id:q.tree_id,names:selected_names(q.path_keys,true)?,author_name:q.author_name,author_email:q.author_email,message:q.message,multi:true,extra:Some(extra),audited:false};
        tokio::task::spawn_blocking(move||Self::prepare_sync(exe,repo,identity,input,generation,c)).await.map_err(|_|bad())?
    }
    pub async fn prepare_hook(exe:PathBuf,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstHookPlanRequest,generation:u64,c:Cancel)->Result<(pb::OrdinaryFirstHookPlan,Self)>{
        if !q.explicitly_run_audited_commit_msg{return Err(od());}let q=q.scope.ok_or_else(od)?;
        if !q.explicitly_all_staged||!q.explicitly_private_backup||!q.explicitly_preserve_live||!q.explicitly_preserve_fourth{return Err(od());}
        let extra=String::from_utf8(q.kept_path).map_err(|_|od())?;
        let input=PlanInput{tree_id:q.tree_id,names:selected_names(q.path_keys,true)?,author_name:q.author_name,author_email:q.author_email,message:q.message,multi:true,extra:Some(extra),audited:true};
        tokio::task::spawn_blocking(move||{let(plan,s)=Self::prepare_sync(exe,repo,identity,input,generation,c)?;let hook=s.source.hook.as_ref().ok_or_else(bad)?;Ok((pb::OrdinaryFirstHookPlan{plan:Some(plan),hook_digest:key(AUDITED_COMMIT_MSG).0.to_vec(),interpreter_digest:hook.shell_digest.0.to_vec(),exact_policy_verified:true,hook_run_pending:true},s))}).await.map_err(|_|bad())?
    }
    fn prepare_sync(exe:PathBuf,repo:pb::Repository,identity:[(u64,u64);3],q:PlanInput,generation:u64,c:Cancel)->Result<(pb::OrdinaryFirstPlan,Self)>{
        Native::check_pin()?;if generation==0||q.tree_id!=repo.tree_id{return Err(od());}
        crate::commit_review::validate_message(&q.message)?;
        let author=author(&q.author_name,&q.author_email)?;
        let source=if q.audited{OrdinarySource::enroll_profile(&repo,identity,q.names.clone(),true,false,q.extra.clone(),true,&c)?}else if let Some(extra)=&q.extra{OrdinarySource::enroll_four(&repo,identity,q.names.clone(),extra.clone(),&c)?}else{OrdinarySource::enroll(&repo,identity,q.names.clone(),q.multi,&c)?};
        let parent=root_dir()?;let temp=tempfile::Builder::new().prefix(ORD_PREFIX).rand_bytes(16).permissions(fs::Permissions::from_mode(0o700)).tempdir_in(parent).map_err(|_|bad())?;
        let root=temp.path().canonicalize().map_err(|_|bad())?;private_dir(&root)?;
        if root.starts_with(&source.root)||source.root.starts_with(&root){return Err(od());}
        let id=root.file_name().and_then(|n|n.to_str()).and_then(|n|n.strip_prefix(ORD_PREFIX)).ok_or_else(bad)?.to_owned();
        if !name_valid(&id){return Err(bad());}
        let n=Native::install(&exe,&root)?;
        let (before,contents,raw)=ordinary_observe(&n,&source,false,&c)?;
        if before.commit.is_some()||before.catalog.index.len()!=source.members.len(){return Err(od());}
        let candidate_path=root.join("candidate");let restore_path=root.join("independent-restore");let vault=root.join("vault");
        n.init(&candidate_path,source.format,&c)?;make_dir(&vault)?;
        for entry in &before.catalog.index{
            let blob=contents.get(&entry.blob.as_ref().ok_or_else(bad)?.digest).ok_or_else(bad)?;
            let oid=line(n.run(&candidate_path,&["hash-object","-w","--stdin"],Some(blob),&c)?)?;
            if oid.as_bytes()!=entry.oid{return Err(bad());}
        }
        // Original raw source index is copied as-is only to the private
        // candidate. Native Git derives the complete tree from those bytes.
        write_new_sync(&candidate_path.join(".git/index"),&raw)?;
        if n.run(&candidate_path,&["ls-files","--stage","-z"],None,&c)?!=native_index_lines(&before.catalog.index)?{return Err(bad());}
        let tree=line(n.run(&candidate_path,&["write-tree"],None,&c)?)?;
        if n.run(&candidate_path,&["ls-tree","-r","-z",&tree],None,&c)?!=native_tree_lines(&before.catalog.index)?{return Err(bad());}
        let time=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_|bad())?.as_secs();
        let payload=format!("tree {tree}\nauthor {author} {time} +0000\ncommitter {author} {time} +0000\n\n{}",q.message);
        let candidate=line(n.run(&candidate_path,&["hash-object","-w","-t","commit","--stdin"],Some(payload.as_bytes()),&c)?)?;
        if n.run(&candidate_path,&["cat-file","commit",&candidate],None,&c)?!=payload.as_bytes(){return Err(bad());}
        let stamp=stamp(&n,&candidate_path,&candidate,&c)?;let pack=n.run(&candidate_path,&["pack-objects","--stdout","--revs"],Some(format!("{candidate}\n").as_bytes()),&c)?;
        let review=fc::Review::prepare(&before,&q.message,stamp.clone()).map_err(map)?;
        let manifest=review.manifest(&before).map_err(map)?;let mut archive=Cursor::new(Vec::new());
        let report=write_archive(&mut archive,&manifest,|r|contents.get(&r.digest).cloned().map(Cursor::new).ok_or_else(||std::io::Error::other("missing exact staged content")),||*c.borrow()).map_err(|e|map(e.into()))?;
        let plan=Key(manifest.plan_key.as_slice().try_into().map_err(|_|bad())?);
        let store=Store::create(&vault,&[&source.root,&candidate_path]).map_err(|_|bad())?;
        let bytes=archive.into_inner();let backup=spec(Kind::Backup,plan,&bytes);
        store.publish(backup,Cursor::new(bytes),||*c.borrow()).map_err(|_|bad())?;
        let raw_record=raw_spec(plan,&raw);store.publish(raw_record,Cursor::new(raw.clone()),||*c.borrow()).map_err(|_|bad())?;
        let mut archive=Archive::open(store.read(backup,||*c.borrow()).map_err(|_|bad())?,||*c.borrow()).map_err(|e|map(e.into()))?;
        let restored=restore_unborn(&mut archive,report.manifest_digest,|f,_,_|{
            tx(n.init(&restore_path,f,&c))?;
            Ok(OrdinaryDestination{n:&n,root:restore_path.clone(),names:q.names.clone(),multi:q.multi,extra:q.extra.clone(),fmt:f,c:c.clone()})
        },||*c.borrow()).map_err(map)?;
        if line(n.run(&restore_path,&["write-tree"],None,&c)?)?!=tree{return Err(bad());}
        let prepared=review.verify(&before,&restored,&mut archive,||*c.borrow()).map_err(map)?;
        let receipt=prepared.receipt().clone();let bytes=receipt.encode();let stored=spec(Kind::Receipt,plan,&bytes);
        store.publish(stored,Cursor::new(bytes),||*c.borrow()).map_err(|_|bad())?;
        let ledger=Ledger::create_private(&vault.join("tasks.sqlite")).map_err(|_|bad())?;
        // Durable registration binds only opaque identities and immutable
        // records, no absolute user repository paths. Recovery must reopen
        // the same physical repository through trusted ordinary Open.
        let mut enrolled=if source.hook.is_some(){b"GDOF\x05".to_vec()}else if source.extra.is_some(){b"GDOF\x04".to_vec()}else if source.multi{b"GDOF\x03".to_vec()}else{b"GDOF\x02".to_vec()};for k in [dir_key(&root)?,source.repository,source.tree,source.objects,source.heads,source.config,source.raw,store.registration(),plan]{enrolled.extend(k.0);}
        for r in [backup,stored,raw_record]{enrolled.extend(r.id.0);enrolled.extend(r.len.to_be_bytes());enrolled.extend(r.digest.0);}
        if source.multi{
            enrolled.push(source.members.len() as u8);
            for m in &source.members{enrolled.extend((m.file.len() as u16).to_be_bytes());enrolled.extend(m.file.as_bytes());enrolled.extend(m.identity.0.to_be_bytes());enrolled.extend(m.identity.1.to_be_bytes());enrolled.extend(m.mode.to_be_bytes());}
        }else{
            let m=&source.members[0];enrolled.extend((m.file.len() as u16).to_be_bytes());enrolled.extend(m.file.as_bytes());enrolled.extend(m.identity.0.to_be_bytes());enrolled.extend(m.identity.1.to_be_bytes());enrolled.extend(m.mode.to_be_bytes());
        }
        if let Some(m)=&source.extra{enrolled.extend((m.file.len() as u16).to_be_bytes());enrolled.extend(m.file.as_bytes());enrolled.extend(m.identity.0.to_be_bytes());enrolled.extend(m.identity.1.to_be_bytes());enrolled.extend(m.mode.to_be_bytes());}
        if let Some(hook)=&source.hook{let binding=hook.binding();enrolled.extend((binding.len() as u16).to_be_bytes());enrolled.extend(binding);enrolled.extend(key(q.message.as_bytes()).0);}
        enrolled.extend(source.mnt.to_be_bytes());enrolled.extend(source.index_identity.0.to_be_bytes());enrolled.extend(source.index_identity.1.to_be_bytes());enrolled.extend(source.index_mode.to_be_bytes());
        write_new_sync(&root.join("enrollment"),&enrolled)?;
        let mut challenge=[0;32];fs::File::open("/dev/urandom").and_then(|mut f|f.read_exact(&mut challenge)).map_err(|_|bad())?;
        if ordinary_observe(&n,&source,false,&c)?.0.fingerprint().map_err(map)?!=before.fingerprint().map_err(map)?{return Err(bad());}
        fs::File::open(&root).and_then(|f|f.sync_all()).map_err(|_|bad())?;
        fs::File::open(root.parent().ok_or_else(bad)?).and_then(|f|f.sync_all()).map_err(|_|bad())?;
        if temp.into_path()!=root{return Err(bad());}
        let members=if q.multi{
            before.catalog.index.iter().map(|i|{let w=before.catalog.worktree.iter().find(|w|w.path_key==i.path_key).ok_or_else(bad)?;
                let staged=i.blob.as_ref().ok_or_else(bad)?;let live=w.content.as_ref().ok_or_else(bad)?;
                Ok(pb::OrdinaryFirstMember{path_key:i.path_key.clone(),staged_oid:String::from_utf8(i.oid.clone()).map_err(|_|bad())?,staged_bytes:staged.length,live_bytes:live.length,live_differs:staged.digest!=live.digest})
            }).collect::<Result<Vec<_>>>()?
        }else{Vec::new()};
        let hook_message=if q.audited{Some(q.message.clone())}else{None};let hook_before=if q.audited{Some(before.fingerprint().map_err(map)?)}else{None};
        let p=pb::OrdinaryFirstPlan{tree_id:q.tree_id,vault_id:id.clone(),plan_id:plan.0.to_vec(),receipt_digest:stored.digest.0.to_vec(),challenge:challenge.to_vec(),
            candidate_oid:candidate,tree_oid:tree,author,message:q.message,path_key:if q.multi{Vec::new()}else{source.members[0].file.as_bytes().to_vec()},raw_index_digest:source.raw.0.to_vec(),
            independently_restored:true,source_unchanged:true,publication_authorized:true,members,explicit_multi_scope:q.multi,
            kept_path:source.extra.as_ref().map(|m|m.file.as_bytes().to_vec()).unwrap_or_default(),kept_mode:source.extra.as_ref().map(|m|m.mode).unwrap_or_default(),
            kept_bytes:source.extra.as_ref().and_then(|m|before.catalog.worktree.iter().find(|w|w.path_key==m.file.as_bytes())).and_then(|w|w.content.as_ref()).map(|r|r.length).unwrap_or_default(),exact_fourth_verified:source.extra.is_some()};
        Ok((p,Self{id,n,source,stamp,pack,author_name:q.author_name,author_email:q.author_email,prepared:Some(prepared),receipt,store,ledger:Some(ledger),records:Records{backup,receipt:stored},raw_record,challenge,generation,task:None,hook_message,hook_before,hook_attempted:false,hook_outcome:None}))
    }
}
// Publication and recovery are separately scoped to the already opened
// physical source. The vault never contains a pathname capability.
struct OrdinaryGuard<'a>{s:&'a OrdinaryFirstSession,c:Cancel}
fn verify_raw(store:&Store,raw:RecordSpec,source:&OrdinarySource,c:&Cancel)->TxResult<()>{
    let mut bytes=Vec::new();store.read(raw,||*c.borrow()).map_err(|_|Error::Unverified)?.read_to_end(&mut bytes).map_err(|_|Error::Unverified)?;
    if key(&bytes)!=source.raw||tx(regular(&source.root.join(".git/index"),RAW_CAP))?!=bytes{return Err(Error::Stale);}Ok(())
}
impl fc::RecoveryGuard for OrdinaryGuard<'_>{
    fn verify_backup(&self,r:&fc::Receipt)->TxResult<fc::CheckedBackup>{
        verify_raw(&self.s.store,self.s.raw_record,&self.s.source,&self.c)?;
        if let (Some(hook),Some(message))=(&self.s.source.hook,&self.s.hook_message){verify_hook_record(&self.s.store,self.s.receipt.plan_key(),hook,key(message.as_bytes()),0,&self.c).map_err(|_|Error::Unverified)?;}
        r.recheck_backup(self.s.store.read(self.s.records.backup,||*self.c.borrow()).map_err(|_|Error::Unverified)?,||*self.c.borrow())
    }
    fn observe_after_stop(&self,_:Task)->TxResult<Image>{Ok(tx(ordinary_observe(&self.s.n,&self.s.source,false,&self.c))?.0)}
}
struct OrdinaryPublisher<'a>{guard:OrdinaryGuard<'a>,lease:IndexLease,before:Key}
impl fc::LockedFirstCommit for OrdinaryPublisher<'_>{
    fn observe(&self)->TxResult<Image>{Ok(tx(ordinary_observe(&self.guard.s.n,&self.guard.s.source,true,&self.guard.c))?.0)}
    fn verify_backup(&self,r:&fc::Receipt)->TxResult<fc::CheckedBackup>{fc::RecoveryGuard::verify_backup(&self.guard,r)}
    fn prepare(&mut self,c:&CommitStamp)->TxResult<()>{
        if c!=&self.guard.s.stamp||self.observe()?.fingerprint()?!=self.before{return Err(Error::Stale);}Ok(())
    }
    fn publish(self)->Publication{
        let s=self.guard.s;let c=&self.guard.c;
        let Ok(initial)=self.observe()else{return Publication::Rejected;};
        if *c.borrow()||initial.fingerprint()!=Ok(self.before)||s.n.attest().is_err(){return Publication::Rejected;}
        // The exact privately constructed Git pack contains only the
        // candidate root commit, its complete reviewed tree and blobs.
        if s.n.run(&s.source.root,&["unpack-objects"],Some(&s.pack),c).is_err(){return Publication::Unknown;}
        let Ok(oid)=std::str::from_utf8(&s.stamp.oid)else{return Publication::Unknown;};
        let Ok(tree)=std::str::from_utf8(&s.stamp.tree_oid)else{return Publication::Unknown;};
        if stamp(&s.n,&s.source.root,oid,c).ok().as_ref()!=Some(&s.stamp){return Publication::Unknown;}
        let (Ok(expected),Ok(staged))=(s.n.run(&s.source.root,&["ls-tree","-r","-z",tree],None,c),s.n.run(&s.source.root,&["ls-files","--stage","-z"],None,c))else{return Publication::Unknown;};
        if native_tree_lines(&initial.catalog.index).ok()!=Some(expected)||native_index_lines(&initial.catalog.index).ok()!=Some(staged){return Publication::Unknown;}
        if self.observe().and_then(|i|i.fingerprint())!=Ok(self.before)||*c.borrow()||s.n.attest().is_err(){return Publication::Unknown;}
        let rt=match tokio::runtime::Builder::new_current_thread().enable_all().build(){Ok(v)=>v,Err(_)=>return Publication::Unknown};
        let result=rt.block_on(async{
            let Ok(pin)=AbsentCreate::pin(&s.source.root,&s.n.exe,"main",&s.stamp,&self.lease).and_then(|p|p.explicit_reflog_identity(&s.author_name,&s.author_email))else{return Publication::Unknown;};
            let Ok(p)=pin.prepare().await else{return Publication::Unknown;};
            let n=s.n.clone();let source=s.source.clone();let cancel=c.clone();let before=self.before;
            let reread=tokio::task::spawn_blocking(move||ordinary_observe(&n,&source,true,&cancel).ok().and_then(|(i,_,_)|i.fingerprint().ok())).await.ok().flatten();
            if reread!=Some(before)||*c.borrow()||s.n.attest().is_err()||p.verify_locks().is_err()||fc::LockedFirstCommit::verify_backup(&self,&s.receipt).is_err(){p.abort().await;return Publication::Unknown;}
            p.commit().await
        });
        if s.n.attest().is_err(){Publication::Unknown}else{result}
    }
}
fn ordinary_verified(receipt:&fc::Receipt,store:&Store,records:Records,raw:RecordSpec,n:&Native,s:&OrdinarySource,c:&Cancel)->Result<String>{
    verify_raw(store,raw,s,c).map_err(map)?;
    receipt.recheck_backup(store.read(records.backup,||*c.borrow()).map_err(|_|bad())?,||*c.borrow()).map_err(map)?;
    let (i,_,_)=ordinary_observe(n,s,false,c)?;
    if !receipt.matches_completed_image(&i).map_err(map)?{return Err(bad());}
    String::from_utf8(i.catalog.head_oid).map_err(|_|bad())
}
impl OrdinaryFirstSession{
    pub async fn confirm(self,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstConfirmRequest,generation:u64,c:Cancel)->(Result<pb::OwnedFirstStatus>,Self){
        self.confirm_profile(repo,identity,q,generation,false,false,false,c).await
    }
    pub async fn confirm_multi(self,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstConfirmRequest,generation:u64,c:Cancel)->(Result<pb::OwnedFirstStatus>,Self){
        self.confirm_profile(repo,identity,q,generation,true,false,false,c).await
    }
    pub async fn confirm_four(self,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstConfirmRequest,generation:u64,c:Cancel)->(Result<pb::OwnedFirstStatus>,Self){self.confirm_profile(repo,identity,q,generation,true,true,false,c).await}
    async fn confirm_profile(self,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstConfirmRequest,generation:u64,multi:bool,four:bool,audited:bool,c:Cancel)->(Result<pb::OwnedFirstStatus>,Self){
        tokio::task::spawn_blocking(move||{let mut s=self;let r=s.confirm_sync(repo,identity,q,generation,multi,four,audited,c);(r,s)}).await.expect("ordinary first worker stopped; no replay")
    }
    fn confirm_sync(&mut self,repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstConfirmRequest,generation:u64,multi:bool,four:bool,audited:bool,c:Cancel)->Result<pb::OwnedFirstStatus>{
        if audited!=self.source.hook.is_some()||(audited&&self.hook_outcome!=Some(0))||four!=self.source.extra.is_some()||multi!=self.source.multi||generation!=self.generation||q.tree_id!=repo.tree_id||identity!=self.source.identity||Path::new(&repo.root)!=self.source.root||
            Path::new(&repo.git_dir)!=self.source.root.join(".git")||q.vault_id!=self.id||q.plan_id!=self.receipt.plan_key().0||
            q.receipt_digest!=self.records.receipt.digest.0||q.challenge!=self.challenge||!q.explicitly_confirmed{return Err(od());}
        let mut ledger=self.ledger.take().ok_or_else(bad)?;
        let result=(||{
            if let Some(id)=self.task{
                let t=ledger.get(id).map_err(|_|bad())?;
                let oid=if t.state==State::Completed{ordinary_verified(&self.receipt,&self.store,self.records,self.raw_record,&self.n,&self.source,&c)?}else{String::new()};
                return Ok(status(self.id.clone(),self.receipt.plan_key(),t,oid));
            }
            // Consume this explicitly confirmed in-memory ticket before any
            // preflight. Neither refusals nor uncertain publications replay.
            let prepared=self.prepared.take().ok_or_else(bad)?;
            // Recheck all source structure and external locks before granting
            // a ticket; no stale preview can authorize object publication.
            let (i,_,_)=ordinary_observe(&self.n,&self.source,false,&c)?;
            if i.commit.is_some(){return Err(bad());}
            verify_raw(&self.store,self.raw_record,&self.source,&c).map_err(map)?;
            if let (Some(hook),Some(message))=(&self.source.hook,&self.hook_message){verify_hook_record(&self.store,self.receipt.plan_key(),hook,key(message.as_bytes()),0,&c)?;}
            let mut stored=Vec::new();self.store.read(self.records.receipt,||*c.borrow()).map_err(|_|bad())?.read_to_end(&mut stored).map_err(|_|bad())?;
            let (t,pending)=prepared.confirm(&mut ledger,&stored).map_err(map)?;self.task=Some(t.id);
            let before=i.fingerprint().map_err(map)?;
            let t=if let Some(p)=pending{p.claim(&mut ledger).map_err(map)?.execute(&mut ledger,
                ||Ok(OrdinaryPublisher{guard:OrdinaryGuard{s:self,c:c.clone()},lease:IndexLease::acquire(&self.source.root)?,before}),
                ||Ok(tx(ordinary_observe(&self.n,&self.source,false,&c))?.0)).map_err(map)?}else{t};
            let oid=if t.state==State::Completed{ordinary_verified(&self.receipt,&self.store,self.records,self.raw_record,&self.n,&self.source,&c)?}else{String::new()};
            Ok(status(self.id.clone(),self.receipt.plan_key(),t,oid))
        })();self.ledger=Some(ledger);result
    }
    pub async fn recover(repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstRecoverRequest,c:Cancel)->Result<pb::OwnedFirstStatus>{
        tokio::task::spawn_blocking(move||recover_ordinary(repo,identity,q,false,false,false,c)).await.map_err(|_|bad())?
    }
    pub async fn recover_multi(repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstRecoverRequest,c:Cancel)->Result<pb::OwnedFirstStatus>{
        tokio::task::spawn_blocking(move||recover_ordinary(repo,identity,q,true,false,false,c)).await.map_err(|_|bad())?
    }
    pub async fn recover_four(repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstRecoverRequest,c:Cancel)->Result<pb::OwnedFirstStatus>{tokio::task::spawn_blocking(move||recover_ordinary(repo,identity,q,true,true,false,c)).await.map_err(|_|bad())?}
}
struct OrdinaryRecovered<'a>{n:&'a Native,s:&'a OrdinarySource,store:&'a Store,records:Records,raw:RecordSpec,c:Cancel}
impl fc::RecoveryGuard for OrdinaryRecovered<'_>{
    fn verify_backup(&self,r:&fc::Receipt)->TxResult<fc::CheckedBackup>{verify_raw(self.store,self.raw,self.s,&self.c)?;
        r.recheck_backup(self.store.read(self.records.backup,||*self.c.borrow()).map_err(|_|Error::Unverified)?,||*self.c.borrow())}
    fn observe_after_stop(&self,_:Task)->TxResult<Image>{Ok(tx(ordinary_observe(self.n,self.s,false,&self.c))?.0)}
}
fn read_first_enrollment(root:&Path,repo:&pb::Repository,identity:[(u64,u64);3],multi:bool,four:bool)->Result<(OrdinarySource,Key,Key,Records,RecordSpec)>{
    let(s,reg,plan,records,raw,msg)=read_first_enrollment_profile(root,repo,identity,multi,four,false,None)?;if msg.is_some()||s.hook.is_some(){return Err(bad());}Ok((s,reg,plan,records,raw))
}
fn read_first_enrollment_profile(root:&Path,repo:&pb::Repository,identity:[(u64,u64);3],multi:bool,four:bool,audited:bool,c:Option<&Cancel>)->Result<(OrdinarySource,Key,Key,Records,RecordSpec,Option<Key>)>{
    if audited&&(!multi||!four||c.is_none()){return Err(bad());}
    let e=regular(&root.join("enrollment"),2048)?;let e=e.strip_prefix(if audited{b"GDOF\x05"}else if four{b"GDOF\x04"}else if multi{b"GDOF\x03"}else{b"GDOF\x02"}).ok_or_else(bad)?;
    if e.len()<9*32+3*72+2+48{return Err(bad());}
    let mut k=e[..9*32].chunks_exact(32);let mut get=||k.next().and_then(|b|b.try_into().ok()).map(Key).ok_or_else(bad);
    if get()?!=dir_key(&root)?{return Err(bad());}
    let repository=get()?;let tree=get()?;let objects=get()?;let heads=get()?;let config=get()?;let raw=get()?;let reg=get()?;let plan=get()?;
    let mut records=e[9*32..9*32+3*72].chunks_exact(72);let mut rec=|kind|->Result<RecordSpec>{
        let b=records.next().ok_or_else(bad)?;Ok(RecordSpec{kind,id:Key(b[..32].try_into().map_err(|_|bad())?),len:u64::from_be_bytes(b[32..40].try_into().map_err(|_|bad())?),digest:Key(b[40..].try_into().map_err(|_|bad())?)})
    };
    let backup=rec(Kind::Backup)?;let receipt=rec(Kind::Receipt)?;let raw_record=rec(Kind::Backup)?;
    if backup.id!=plan||receipt.id!=plan||raw_record.digest!=raw{return Err(bad());}
    let data=&e[9*32+3*72..];
    let mut offset=0;let count=if multi{offset=1;*data.first().ok_or_else(bad)? as usize}else{1};
    if count==0||(four&&count!=3)||count>(if multi{4}else{1}){return Err(bad());}
    let mut members:Vec<Member>=Vec::new();
    for _ in 0..count{
        let len=u16::from_be_bytes(data.get(offset..offset+2).ok_or_else(bad)?.try_into().map_err(|_|bad())?) as usize;offset+=2;
        let file=String::from_utf8(data.get(offset..offset+len).ok_or_else(bad)?.to_vec()).map_err(|_|bad())?;offset+=len;
        if !member_name(&file,multi)||members.last().is_some_and(|m|m.file>=file){return Err(od());}
        let r=data.get(offset..offset+20).ok_or_else(bad)?;offset+=20;
        let identity=(u64::from_be_bytes(r[..8].try_into().map_err(|_|bad())?),u64::from_be_bytes(r[8..16].try_into().map_err(|_|bad())?));
        let mode=u32::from_be_bytes(r[16..20].try_into().map_err(|_|bad())?);
        members.push(Member{file,identity,mode});
    }
    let extra=if four{
        let len=u16::from_be_bytes(data.get(offset..offset+2).ok_or_else(bad)?.try_into().map_err(|_|bad())?) as usize;offset+=2;
        let file=String::from_utf8(data.get(offset..offset+len).ok_or_else(bad)?.to_vec()).map_err(|_|bad())?;offset+=len;
        if !leaf(&file)||members.iter().any(|m|m.file.eq_ignore_ascii_case(&file))||!members.iter().any(|m|m.file==".gitignore")||members.iter().enumerate().any(|(i,m)|members[..i].iter().any(|w|w.file.eq_ignore_ascii_case(&m.file))){return Err(bad());}
        let r=data.get(offset..offset+20).ok_or_else(bad)?;offset+=20;let identity=(u64::from_be_bytes(r[..8].try_into().map_err(|_|bad())?),u64::from_be_bytes(r[8..16].try_into().map_err(|_|bad())?));let mode=u32::from_be_bytes(r[16..20].try_into().map_err(|_|bad())?);Some(Member{file,identity,mode})
    }else{None};
    let (hook,hook_message)=if audited{let len=u16::from_be_bytes(data.get(offset..offset+2).ok_or_else(bad)?.try_into().map_err(|_|bad())?) as usize;offset+=2;let binding=data.get(offset..offset+len).ok_or_else(bad)?;offset+=len;
        let hook=HookSeal::capture(Path::new(&repo.git_dir),c.ok_or_else(bad)?)?;if hook.binding()!=binding{return Err(bad());}let msg=Key(data.get(offset..offset+32).ok_or_else(bad)?.try_into().map_err(|_|bad())?);offset+=32;(Some(hook),Some(msg))}else{(None,None)};
    let r=data.get(offset..).ok_or_else(bad)?;if r.len()!=28{return Err(bad());}
    let mnt=u64::from_be_bytes(r[..8].try_into().map_err(|_|bad())?);let index_identity=(u64::from_be_bytes(r[8..16].try_into().map_err(|_|bad())?),u64::from_be_bytes(r[16..24].try_into().map_err(|_|bad())?));let index_mode=u32::from_be_bytes(r[24..].try_into().map_err(|_|bad())?);
    let s=OrdinarySource{root:PathBuf::from(&repo.root),identity,repository,tree,objects,heads,config,format:format(&repo.object_format)?,members,multi,born:false,extra,hook,index_identity,index_mode,mnt,raw};
    Ok((s,reg,plan,Records{backup,receipt},raw_record,hook_message))
}
fn recover_ordinary(repo:pb::Repository,identity:[(u64,u64);3],q:pb::OrdinaryFirstRecoverRequest,multi:bool,four:bool,audited:bool,c:Cancel)->Result<pb::OwnedFirstStatus>{
    Native::check_pin()?;if !name_valid(&q.vault_id)||q.tree_id!=repo.tree_id||repo.bare||repo.shallow||!repo.sequence.is_empty()||
        repo.head_ref!="refs/heads/main"||repo.git_dir!=repo.common_dir||identity[1]!=identity[2]||Path::new(&repo.git_dir)!=Path::new(&repo.root).join(".git"){return Err(od());}
    let root=root_dir()?.join(format!("{ORD_PREFIX}{}",q.vault_id));private_dir(&root)?;
    let (s,reg,plan,records,raw_record,hook_message)=read_first_enrollment_profile(&root,&repo,identity,multi,four,audited,Some(&c))?;
    let Records{backup,receipt}=records;
    s.check(false,&c)?;let n=Native{exe:root.join("pinned-git"),home:root.join("home")};n.attest()?;
    let vault=root.join("vault");let store=Store::open(&vault,&[&s.root],reg).map_err(|_|bad())?;
    if let (Some(hook),Some(msg))=(&s.hook,hook_message){verify_hook_record(&store,plan,hook,msg,0,&c)?;}
    let mut ledger=Ledger::open_private(&vault.join("tasks.sqlite")).map_err(|_|bad())?;
    let mut bytes=Vec::new();store.read(receipt,||*c.borrow()).map_err(|_|bad())?.read_to_end(&mut bytes).map_err(|_|bad())?;
    let (r,mut t)=fc::Receipt::load_record(&ledger,&bytes).map_err(map)?;
    if r.plan_key()!=plan{return Err(bad());}
    let records=Records{backup,receipt};
    if matches!(t.state,State::Running|State::CancelRequested|State::Unknown|State::Partial){
        t=r.reconcile(&mut ledger,t.id,&OrdinaryRecovered{n:&n,s:&s,store:&store,records,raw:raw_record,c:c.clone()}).map_err(map)?;
    }
    let oid=if t.state==State::Completed{ordinary_verified(&r,&store,records,raw_record,&n,&s,&c)?}else{String::new()};
    Ok(status(q.vault_id,plan,t,oid))
}

pub(crate) mod born { include!("ordinary_born.rs"); }
