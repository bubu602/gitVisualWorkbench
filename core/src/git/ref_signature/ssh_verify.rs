//! GD080-A: selected public Ed25519 key, immutable commit payload only.
//! No conventional signer identity, effective Git signing config or trust
//! decision. The one native verifier is fixed OS-managed ssh-keygen, never
//! repository-selected, PATH-selected, an agent, a key server or shell.
use super::*;
use crate::pb::{CommitSshVerification,CommitSshVerifyQuery};
use sha2::{Digest,Sha256};

const SIG_CAP:usize=8192;
fn stale()->Failure{failure(ErrorCode::StaleContext,"所选签名对象所属仓库已变化；请重新选择") }
const KEY_PREFIX:&str="ssh-ed25519 ";
const BASE64:&[u8]=b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn hex_sha(raw:&[u8])->String{Sha256::digest(raw).iter().map(|b|format!("{b:02x}")).collect()}
fn b64_decode(raw:&[u8])->Option<Vec<u8>>{
    if raw.is_empty()||raw.len()>SIG_CAP||raw.len()%4!=0{return None;}
    let pad=raw.iter().rev().take_while(|b|**b==b'=').count();
    if pad>2{return None;}let end=raw.len()-pad;
    let mut acc=0u32;let mut bits=0u32;let mut out=Vec::with_capacity(raw.len()/4*3);
    for b in &raw[..end]{
        let digit=BASE64.iter().position(|c|c==b)? as u32;acc=(acc<<6)|digit;bits+=6;
        if bits>=8{bits-=8;out.push((acc>>bits) as u8);acc&=(1u32<<bits)-1;}
    }
    if acc!=0||bits!=(if pad==0{0}else if pad==1{2}else{4}){return None;}
    Some(out)
}
fn b64_no_pad(raw:&[u8])->String{
    let mut out=String::new();let mut acc=0u32;let mut bits=0u32;
    for &b in raw{acc=(acc<<8)|u32::from(b);bits+=8;while bits>=6{bits-=6;out.push(BASE64[((acc>>bits)&63)as usize]as char);}acc&=(1u32<<bits)-1;}
    if bits!=0{out.push(BASE64[((acc<<(6-bits))&63)as usize]as char);}out
}
fn u32_field(p:&mut &[u8])->Option<u32>{
    let raw=*p;let a=raw.get(..4)?;let v=u32::from_be_bytes(a.try_into().ok()?);*p=&raw[4..];Some(v)
}
fn field<'a>(p:&mut &'a [u8])->Option<&'a [u8]>{
    let n=u32_field(p)? as usize;let raw=*p;let a=raw.get(..n)?;*p=&raw[n..];Some(a)
}
fn ed25519_key(raw:&[u8])->bool{
    if raw.len()!=51{return false;}let mut p=raw;
    field(&mut p)==Some(b"ssh-ed25519")&&field(&mut p).is_some_and(|v|v.len()==32)&&p.is_empty()
}
fn selected_key(text:&str)->Option<Vec<u8>>{
    let b=text.strip_prefix(KEY_PREFIX)?.as_bytes();if b.len()!=68{return None;}
    let raw=b64_decode(b)?;ed25519_key(&raw).then_some(raw)
}
enum Signed { Unsigned, Unsupported, Malformed, Ssh{payload:Vec<u8>,armor:Vec<u8>,key:Vec<u8>} }
fn exact_signed(raw:&[u8],oid_len:usize)->Signed{
    let Some(sep)=raw.windows(2).position(|w|w==b"\n\n")else{return Signed::Malformed;};
    let mut offset=0usize;let mut range=None;let mut armor=Vec::new();let mut continuing=false;
    let expected=if oid_len==40{b"gpgsig ".as_slice()}else if oid_len==64{b"gpgsig-sha256 ".as_slice()}else{return Signed::Malformed;};
    for row in raw[..sep+1].split_inclusive(|b|*b==b'\n'){
        let start=offset;offset+=row.len();
        if row.starts_with(b"gpgsig ")||row.starts_with(b"gpgsig-sha256 "){
            if range.is_some(){return Signed::Unsupported;}
            if !row.starts_with(expected){return Signed::Unsupported;}
            let first=&row[expected.len()..];if first!=b"-----BEGIN SSH SIGNATURE-----\n"{return Signed::Unsupported;}
            armor.extend_from_slice(first);range=Some((start,offset));continuing=true;
        }else if continuing&&row.starts_with(b" "){
            armor.extend_from_slice(&row[1..]);range.as_mut().unwrap().1=offset;
        }else{
            if row.starts_with(b"gpgsig"){return Signed::Malformed;}
            continuing=false;
        }
        if armor.len()>SIG_CAP{return Signed::Malformed;}
    }
    let Some((start,end))=range else{return Signed::Unsigned;};
    let Some(body)=armor.strip_prefix(b"-----BEGIN SSH SIGNATURE-----\n").and_then(|v|v.strip_suffix(b"-----END SSH SIGNATURE-----\n"))else{return Signed::Malformed;};
    let mut compact=Vec::new();
    for row in body.split_inclusive(|b|*b==b'\n'){
        let Some(line)=row.strip_suffix(b"\n")else{return Signed::Malformed;};
        if line.is_empty()||line.len()>76{return Signed::Malformed;}compact.extend_from_slice(line);
    }
    let Some(wire)=b64_decode(&compact)else{return Signed::Malformed;};
    let Some(mut p)=wire.strip_prefix(b"SSHSIG")else{return Signed::Malformed;};
    if u32_field(&mut p)!=Some(1){return Signed::Unsupported;}
    let Some(key)=field(&mut p)else{return Signed::Malformed;};
    if !ed25519_key(key){return Signed::Unsupported;}
    if field(&mut p)!=Some(b"git")||field(&mut p)!=Some(b""){return Signed::Unsupported;}
    if !matches!(field(&mut p),Some(b"sha256")|Some(b"sha512")){return Signed::Unsupported;}
    let Some(mut signature)=field(&mut p)else{return Signed::Malformed;};
    if !p.is_empty()||field(&mut signature)!=Some(b"ssh-ed25519")||!field(&mut signature).is_some_and(|v|v.len()==64)||!signature.is_empty(){return Signed::Malformed;}
    let mut payload=raw[..start].to_vec();payload.extend_from_slice(&raw[end..]);
    Signed::Ssh{payload,armor,key:key.to_vec()}
}
#[cfg(target_os="linux")]
mod os_provider{
    use super::*;
    use std::fs::{File,OpenOptions,Metadata};
    use std::io::{Read,Seek,SeekFrom,Write};
    use std::os::unix::fs::{OpenOptionsExt,MetadataExt};
    const PATH:&str="/usr/bin/ssh-keygen";
    const MAX_PROVIDER:u64=16*1024*1024;
    #[derive(Clone,PartialEq,Eq)]
    struct Stamp(u64,u64,u64,u32,i64,i64,i64,i64);
    fn stamp(m:&Metadata)->Option<Stamp>{
        if !m.is_file()||m.uid()!=0||m.mode()&0o7022!=0||m.mode()&0o111==0||m.len()<64||m.len()>MAX_PROVIDER{return None;}
        Some(Stamp(m.dev(),m.ino(),m.len(),m.mode(),m.mtime(),m.mtime_nsec(),m.ctime(),m.ctime_nsec()))
    }
    fn rooted_dir(path:&str)->bool{
        std::fs::symlink_metadata(path).ok().is_some_and(|m|m.is_dir()&&m.uid()==0&&m.mode()&0o022==0)
    }
    fn system_scope()->bool{
        // Do not attempt a root execution or a mutable path/provider.
        if unsafe{libc::geteuid()}==0||!["/","/usr","/usr/bin","/etc"].iter().all(|p|rooted_dir(p)){return false;}
        if std::fs::canonicalize(PATH).ok().as_deref()!=Some(Path::new(PATH)){return false;}
        // No loader preloads; the normal system loader remains the OS trust
        // boundary (not an independent dependency-closure attestation).
        if !matches!(std::fs::symlink_metadata("/etc/ld.so.preload"),Err(e) if e.kind()==std::io::ErrorKind::NotFound){return false;}
        match std::fs::symlink_metadata("/etc/ld.so.cache"){
            Ok(m)=>m.is_file()&&m.uid()==0&&m.mode()&0o022==0,
            Err(e)=>e.kind()==std::io::ErrorKind::NotFound,
        }
    }
    fn held_hash(file:&mut File)->Option<([u8;32],Stamp)>{
        let before=stamp(&file.metadata().ok()?)?;file.seek(SeekFrom::Start(0)).ok()?;
        let mut bytes=Vec::new();(&mut *file).take(MAX_PROVIDER+1).read_to_end(&mut bytes).ok()?;
        if bytes.len() as u64!=before.2||!bytes.starts_with(b"\x7fELF")||stamp(&file.metadata().ok()?)?!=before{return None;}
        Some((Sha256::digest(&bytes).into(),before))
    }
    struct Provider{file:File,digest:[u8;32],identity:Stamp}
    impl Provider{
        fn observe()->Option<Self>{
            if !system_scope(){return None;}
            let mut file=OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW|libc::O_CLOEXEC).open(PATH).ok()?;
            let (digest,identity)=held_hash(&mut file)?;
            if stamp(&std::fs::symlink_metadata(PATH).ok()?)?!=identity{return None;}
            Some(Self{file,digest,identity})
        }
        fn recheck(&mut self)->bool{
            if held_hash(&mut self.file)!=Some((self.digest,self.identity.clone())){return false;}
            Self::observe().is_some_and(|fresh|fresh.digest==self.digest&&fresh.identity==self.identity)
        }
    }
    fn private_file(root:&Path,name:&str,bytes:&[u8])->Result<()>{
        let mut f=OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(libc::O_NOFOLLOW|libc::O_CLOEXEC).open(root.join(name)).map_err(|_|failed())?;
        f.write_all(bytes).map_err(|_|failed())?;f.sync_all().map_err(|_|failed())?;Ok(())
    }
    impl Git{
        pub(super) async fn verify_selected_ssh(&self,ctx:&Context,key:&[u8],public_key:&str,payload:Vec<u8>,armor:&[u8],cancel:Cancel,result:&mut CommitSshVerification)->Result<()>{
            let Some(mut provider)=Provider::observe()else{result.state="provider_unavailable".into();return Ok(());};
            let scratch=Self::private_git_cache(ctx,None)?;let root=scratch.path();
            let allowed=format!("gitdock-selected {public_key}\n");
            private_file(root,"allowed-signers",allowed.as_bytes())?;private_file(root,"signature",armor)?;
            if !provider.recheck(){result.state="provider_unavailable".into();return Ok(());}
            if *cancel.borrow(){return Err(canceled());}
            let mut command=Command::new(PATH);
            command.current_dir(root).env_clear().env("HOME",root).env("XDG_CONFIG_HOME",root).env("LC_ALL","C")
                .args(["-Y","verify","-f","allowed-signers","-I","gitdock-selected","-n","git","-s","signature"])
                .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
            result.provider_attempted=true;
            let observed=self.run_child_diagnostic(command,Some(payload),cancel.clone(),Duration::from_secs(12),true,None,4096,false).await;
            if *cancel.borrow(){return Err(canceled());}
            if !provider.recheck(){result.state="provider_changed".into();return Ok(());}
            let Ok((code,out,err))=observed else{result.state="verification_error".into();return Ok(());};
            result.verifier_completed=code.is_some();
            let expected=format!("Good \"git\" signature for gitdock-selected with ED25519 key SHA256:{}\n",b64_no_pad(&Sha256::digest(key)));
            result.state=if code==Some(0)&&out==expected.as_bytes()&&err.is_empty(){"verified_selected_key"}
                else if code==Some(1)&&out==b"Could not verify signature.\n"&&err==b"Signature verification failed: incorrect signature\n"{"invalid_signature"}
                else{"verification_error"}.into();
            Ok(())
        }
    }
}
impl Git{
    pub async fn commit_ssh_verify(&self,ctx:&Context,q:&CommitSshVerifyQuery,cancel:Cancel)->Result<CommitSshVerification>{
        if !q.explicitly_selected_public_key||!is_oid(&q.oid,ctx.oid_len)||q.oid.bytes().all(|b|b==b'0'){return Err(invalid());}
        let key=selected_key(&q.selected_public_key).ok_or_else(invalid)?;
        let mut result=CommitSshVerification{tree_id:q.tree_id.clone(),oid:q.oid.clone(),selected_key_sha256:hex_sha(&key),..Default::default()};
        self.check_context(ctx,&q.tree_id,&cancel).await?;
        let identity=preview_context_identity(ctx)?;
        if ctx.opened_identity!=Some(identity){return Err(stale());}
        // Existing direct-only isolation guard rejects includes and external
        // object layout. No signing value is ever used for verification.
        super::super::fixed_graph::graph_layout(ctx)?;
        let cfg=Box::pin(self.draft_config(ctx,&cancel)).await?;
        if cfg.partial_clone_markers||cfg.object_format!=Some(ctx.repo.object_format.as_str()){return Err(unsupported());}
        let scratch=self.private_object_view(ctx,&cancel).await?;
        let private=scratch.path();
        if line(&self.query(private,&["cat-file","-t",&q.oid],&cancel).await?)?!="commit"{return Err(unsupported());}
        let (kind,raw)=Box::pin(self.signature_verified_object(private,&q.oid,&cancel)).await?;
        if kind!="commit"{return Err(stale());}
        result.object_hash_verified=true;
        match exact_signed(&raw,ctx.oid_len){
            Signed::Unsigned=>result.state="unsigned".into(),
            Signed::Unsupported=>result.state="unsupported_signature".into(),
            Signed::Malformed=>result.state="malformed_signature".into(),
            Signed::Ssh{payload,armor,key:embedded}=>{
                result.embedded_key_sha256=hex_sha(&embedded);
                if embedded!=key{result.state="selected_key_mismatch".into();}
                else{
                    #[cfg(target_os="linux")]
                    Box::pin(self.verify_selected_ssh(ctx,&key,&q.selected_public_key,payload,&armor,cancel.clone(),&mut result)).await?;
                    #[cfg(not(target_os="linux"))]
                    {let _=(payload,armor);result.state="provider_unavailable".into();}
                }
            }
        }
        self.check_context(ctx,&q.tree_id,&cancel).await?;cfg.recheck(&cancel).await?;super::super::fixed_graph::graph_layout(ctx)?;
        if preview_context_identity(ctx)?!=identity{return Err(stale());}
        if *cancel.borrow(){return Err(canceled());}
        Ok(result)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    fn push(p:&mut Vec<u8>,v:&[u8]){p.extend_from_slice(&(v.len()as u32).to_be_bytes());p.extend_from_slice(v);}
    fn blob()->Vec<u8>{let mut key=vec![];push(&mut key,b"ssh-ed25519");push(&mut key,&[7;32]);key}
    fn envelope(namespace:&[u8])->Vec<u8>{
        let mut wire=b"SSHSIG\0\0\0\x01".to_vec();push(&mut wire,&blob());push(&mut wire,namespace);push(&mut wire,b"");push(&mut wire,b"sha512");
        let mut sig=vec![];push(&mut sig,b"ssh-ed25519");push(&mut sig,&[8;64]);push(&mut wire,&sig);
        let mut text=b64_no_pad(&wire);while text.len()%4!=0{text.push('=');}
        let mut out=b"-----BEGIN SSH SIGNATURE-----\n".to_vec();for line in text.as_bytes().chunks(70){out.extend_from_slice(b" ");out.extend_from_slice(line);out.push(b'\n');}out.extend_from_slice(b" -----END SSH SIGNATURE-----\n");out
    }
    #[test] fn exact_payload_and_selected_key_are_bounded(){
        let key=blob();assert_eq!(selected_key(&format!("{KEY_PREFIX}{}",b64_no_pad(&key))),Some(key.clone()));
        assert!(selected_key(&format!("{KEY_PREFIX}{} comment",b64_no_pad(&key))).is_none());
        assert!(b64_decode(b"AB==").is_none());assert_eq!(b64_decode(b"AA=="),Some(vec![0]));
        for (len,header) in [(40,b"gpgsig ".as_slice()),(64,b"gpgsig-sha256 ".as_slice())]{
            let start=b"tree fixture\nauthor fixture\n";let body=b"committer fixture\n\nmessage\0bytes\n";
            let mut raw=start.to_vec();raw.extend_from_slice(header);raw.extend_from_slice(&envelope(b"git"));raw.extend_from_slice(body);
            let Signed::Ssh{payload,key:embedded,..}=exact_signed(&raw,len)else{panic!("valid bounded envelope")};
            assert_eq!(embedded,key);assert_eq!(payload,[start.as_slice(),body.as_slice()].concat());
            let mut bad=start.to_vec();bad.extend_from_slice(header);bad.extend_from_slice(&envelope(b"file"));bad.extend_from_slice(body);assert!(matches!(exact_signed(&bad,len),Signed::Unsupported));
            let mut double=raw.clone();double.splice(start.len()..start.len(),[header,&envelope(b"git")].concat());assert!(matches!(exact_signed(&double,len),Signed::Unsupported));
        }
        assert!(matches!(exact_signed(b"tree fixture\n\nunsigned\n",40),Signed::Unsigned));
    }
}
