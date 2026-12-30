//! P0-04 bounded independent-backup manifest and content verification.
//! No source repository access, no filesystem mutation, no Git execution and
//! no authorization to reset/rebase. The future collector/store must use
//! private capability directories and validate the actual repository state.
use prost::Message;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::{self, Read, Write}};

pub const MANIFEST_MAX: usize = 4 * 1024 * 1024;
pub const ENTRIES_MAX: usize = 10_000;
pub const BLOB_MAX: u64 = 4 * 1024 * 1024;
pub const BUNDLE_MAX: u64 = 128 * 1024 * 1024;
pub const RAW_INDEX_MAX: u64 = 32 * 1024 * 1024;
pub const TOTAL_MAX: u64 = 256 * 1024 * 1024;
/// Separate, strict profile for a truly unborn repository with no refs/history.
pub const UNBORN_VERSION: u32 = 2;
const PATH_MAX: usize = 8192;
const DEPTH_MAX: usize = 64;
const REF_MAX: usize = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error { Invalid, Unsupported, Limit, DigestMismatch, Io, Stale, Canceled }

/// Full content SHA-256 (not a Git object ID), and authenticated byte length.
/// Reference identities are verified against actual input, not a user digest.
#[derive(Clone, PartialEq, Message)]
pub struct ContentRef {
    #[prost(bytes="vec",tag="1")]
    pub digest: Vec<u8>,
    #[prost(uint64,tag="2")]
    pub length: u64,
}
#[derive(Clone, PartialEq, Message)]
pub struct RefState {
    #[prost(bytes="vec",tag="1")]
    pub name: Vec<u8>,
    #[prost(bytes="vec",tag="2")]
    pub oid: Vec<u8>,
}
#[derive(Clone, PartialEq, Message)]
pub struct IndexEntry {
    #[prost(bytes="vec",tag="1")]
    pub path_key: Vec<u8>,
    #[prost(uint32,tag="2")]
    pub mode: u32,
    #[prost(bytes="vec",tag="3")]
    pub oid: Vec<u8>,
    #[prost(message,optional,tag="4")]
    pub blob: Option<ContentRef>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, prost::Enumeration)]
#[repr(i32)]
pub enum EntryKind { Unspecified=0, Directory=1, Regular=2, Symlink=3 }
#[derive(Clone, PartialEq, Message)]
pub struct WorktreeEntry {
    #[prost(bytes="vec",tag="1")]
    pub path_key: Vec<u8>,
    #[prost(enumeration="EntryKind",tag="2")]
    pub kind: i32,
    #[prost(uint32,tag="3")]
    pub mode: u32,
    #[prost(message,optional,tag="4")]
    pub content: Option<ContentRef>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, prost::Enumeration)]
#[repr(i32)]
pub enum ObjectFormat { Unspecified=0, Sha1=1, Sha256=2 }
#[derive(Clone, Copy, PartialEq, Eq, Debug, prost::Enumeration)]
#[repr(i32)]
pub enum Platform { Unspecified=0, Unix=1, Windows=2 }

/// Sorted, canonical, private data. Path bytes are source identity only;
/// never derive an executable path from this manifest without OS validation.
/// No commands, remote URL, credentials, original absolute paths or alternates.
#[derive(Clone, PartialEq, Message)]
pub struct Manifest {
    #[prost(uint32,tag="1")]
    pub version: u32,
    #[prost(enumeration="ObjectFormat",tag="2")]
    pub object_format: i32,
    #[prost(enumeration="Platform",tag="3")]
    pub platform: i32,
    #[prost(bytes="vec",tag="4")]
    pub repository_key: Vec<u8>,
    #[prost(bytes="vec",tag="5")]
    pub plan_key: Vec<u8>,
    #[prost(bytes="vec",tag="6")]
    pub fingerprint: Vec<u8>,
    #[prost(bytes="vec",tag="7")]
    pub head_oid: Vec<u8>,
    #[prost(bytes="vec",tag="8")]
    pub head_ref: Vec<u8>,
    #[prost(bytes="vec",tag="9")]
    pub target_oid: Vec<u8>,
    #[prost(message,repeated,tag="10")]
    pub refs: Vec<RefState>,
    #[prost(message,repeated,tag="11")]
    pub index: Vec<IndexEntry>,
    #[prost(message,repeated,tag="12")]
    pub worktree: Vec<WorktreeEntry>,
    #[prost(message,optional,tag="13")]
    pub bundle: Option<ContentRef>,
    /// Optional exact physical index bytes; only the durable bounded v1 collector uses this.
    #[prost(message,optional,tag="14")]
    pub raw_index: Option<ContentRef>,
}

/// A manifest digest and byte verification report only. This is deliberately
/// NOT a restored-backup certificate or a write/execute permission: independent
/// Git reconstruction, stage/working-tree comparison, and real durability
/// evidence are separate required gates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct VerifiedContent {
    pub manifest_digest: [u8;32],
    pub unique_objects: usize,
    pub total_bytes: u64,
}

fn hex_oid(oid:&[u8],len:usize)->bool {
    oid.len()==len && oid.iter().any(|b|*b!=b'0') &&
        oid.iter().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(b))
}
fn key(bytes:&[u8])->bool { bytes.len()==32 }

fn reference(name:&[u8])->bool {
    if name.len()>PATH_MAX || !name.starts_with(b"refs/heads/") ||
        name.ends_with(b".") || name.windows(2).any(|p| p==b".." || p==b"@{") ||
        name.iter().any(|b|*b<=b' '||*b==127||b"~^:?*[\\".contains(b)) { return false; }
    name.split(|b|*b==b'/').all(|p|!p.is_empty() && !p.starts_with(b".") && !p.ends_with(b".lock"))
}

/// Initial cross-platform safe subset. A filename that this code cannot
/// represent is unsupported, never silently dropped. Windows reserved names,
/// lossy encoding, separators and potential drive/ADS syntax are rejected.
pub(crate) fn validate_path(path:&[u8], platform: Platform)->Result<Vec<u8>,Error> {
    if path.is_empty() || path.len()>PATH_MAX { return Err(Error::Limit); }
    let mut depth=0;
    let mut folded=Vec::with_capacity(path.len());
    for part in path.split(|b|*b==b'/') {
        depth+=1;
        if depth>DEPTH_MAX { return Err(Error::Limit); }
        if part.is_empty() || part==b"." || part==b".." || part.eq_ignore_ascii_case(b".git") ||
            part.contains(&0) || part.contains(&b'\\') || part.contains(&b':') {
            return Err(Error::Unsupported);
        }
        if !folded.is_empty() { folded.push(b'/'); }
        if platform==Platform::Windows {
            let value=std::str::from_utf8(part).map_err(|_|Error::Unsupported)?;
            if value.ends_with(' ') || value.ends_with('.') ||
                value.chars().any(|c| c<' ' || "<>\"|?*".contains(c)) {
                return Err(Error::Unsupported);
            }
            // Reject reserved device aliases including superscript digits.
            // NTFS/Win32 exact case aliases and short-name collision checks
            // also belong to the restore filesystem preflight.
            let base=value.split('.').next().ok_or(Error::Unsupported)?.trim_end_matches(' ').to_ascii_uppercase();
            if matches!(base.as_str(),"CON"|"PRN"|"AUX"|"NUL"|"CONIN$"|"CONOUT$"|"CLOCK$"|
                "COM0"|"COM1"|"COM2"|"COM3"|"COM4"|"COM5"|"COM6"|"COM7"|"COM8"|"COM9"|
                "LPT0"|"LPT1"|"LPT2"|"LPT3"|"LPT4"|"LPT5"|"LPT6"|"LPT7"|"LPT8"|"LPT9"|
                "COM¹"|"COM²"|"COM³"|"LPT¹"|"LPT²"|"LPT³") {
                return Err(Error::Unsupported);
            }
            folded.extend_from_slice(value.to_lowercase().as_bytes());
        } else {
            // Unix non-UTF-8 byte paths are preserved. Actual restoration must
            // still check destination case-folding and filesystem aliases.
            folded.extend_from_slice(part);
        }
    }
    Ok(folded)
}

fn parents(path:&[u8])->impl Iterator<Item=&[u8]> {
    path.iter().enumerate().filter(|(_,b)|**b==b'/').map(move |(i,_)|&path[..i])
}
pub(crate) type Objects=BTreeMap<[u8;32],ContentRef>;
fn register(objects:&mut Objects, total:&mut u64, content:&ContentRef, limit:u64)->Result<(),Error> {
    let digest: [u8;32]=content.digest.as_slice().try_into().map_err(|_|Error::Invalid)?;
    if content.length>limit { return Err(Error::Limit); }
    if let Some(previous)=objects.get(&digest) {
        if previous.length!=content.length { return Err(Error::Invalid); }
    } else {
        *total=total.checked_add(content.length).ok_or(Error::Limit)?;
        if *total>TOTAL_MAX { return Err(Error::Limit); }
        objects.insert(digest,content.clone());
    }
    Ok(())
}
fn sorted(previous:&mut Option<Vec<u8>>,current:&[u8])->Result<(),Error> {
    if previous.as_ref().is_some_and(|v|v.as_slice()>=current) { return Err(Error::Invalid); }
    *previous=Some(current.to_vec());
    Ok(())
}
impl Manifest {
    pub(crate) fn objects(&self)->Result<(Objects,u64),Error> {
        if !key(&self.repository_key)||!key(&self.plan_key)||!key(&self.fingerprint) {
            return Err(Error::Invalid);
        }
        let (mut objects,mut total)=self.layer_objects()?;
        if self.version==UNBORN_VERSION { return Ok((objects,total)); }
        let bundle=self.bundle.as_ref().ok_or(Error::Invalid)?;
        if bundle.length==0 { return Err(Error::Invalid); }
        register(&mut objects,&mut total,bundle,BUNDLE_MAX)?;
        if let Some(raw)=&self.raw_index{if raw.length<12{return Err(Error::Invalid);}register(&mut objects,&mut total,raw,RAW_INDEX_MAX)?;}
        Ok((objects,total))
    }
    /// Canonical logical catalog for comparing independently rebuilt layers.
    /// A catalog has no transaction binding or bundle and is not a backup.
    pub(crate) fn encode_layers(&self)->Result<Vec<u8>,Error> {
        if !self.repository_key.is_empty() || !self.plan_key.is_empty() ||
            !self.fingerprint.is_empty() || self.bundle.is_some() || self.raw_index.is_some() { return Err(Error::Invalid); }
        self.layer_objects()?;
        Ok(self.encode_to_vec())
    }
    fn layer_objects(&self)->Result<(Objects,u64),Error> {
        if !matches!(self.version,1|UNBORN_VERSION) { return Err(Error::Invalid); }
        let oid_len=match ObjectFormat::try_from(self.object_format) {
            Ok(ObjectFormat::Sha1)=>40, Ok(ObjectFormat::Sha256)=>64, _=>return Err(Error::Unsupported)
        };
        let platform=Platform::try_from(self.platform).map_err(|_|Error::Unsupported)?;
        if platform==Platform::Unspecified { return Err(Error::Unsupported); }
        let unborn=self.version==UNBORN_VERSION;
        if unborn {
            // No synthetic zero OID, detached unborn HEAD, other refs or
            // optional history bundle. Those are separate unsupported profiles.
            if !self.head_oid.is_empty()||!self.target_oid.is_empty()||!reference(&self.head_ref)||
                !self.refs.is_empty()||self.bundle.is_some()||self.raw_index.is_some(){return Err(Error::Invalid);}
            if self.index.iter().any(|e|!matches!(e.mode,0o100644|0o100755))||
                self.worktree.iter().any(|e|!matches!(e.kind(),EntryKind::Regular|EntryKind::Directory)){
                return Err(Error::Unsupported);
            }
        } else if !hex_oid(&self.head_oid,oid_len)||!hex_oid(&self.target_oid,oid_len) ||
            !self.head_ref.is_empty()&&!reference(&self.head_ref) { return Err(Error::Invalid); }
        if self.refs.len()>REF_MAX || self.index.len()>ENTRIES_MAX || self.worktree.len()>ENTRIES_MAX ||
            self.encoded_len()>MANIFEST_MAX { return Err(Error::Limit); }
        let mut previous=None;
        let mut head_found=unborn||self.head_ref.is_empty(); // v2 has no ref; v1 may be detached
        for state in &self.refs {
            sorted(&mut previous,&state.name)?;
            if !reference(&state.name)||!hex_oid(&state.oid,oid_len) { return Err(Error::Invalid); }
            if state.name==self.head_ref {
                if state.oid!=self.head_oid { return Err(Error::Invalid); }
                head_found=true;
            }
        }
        if !head_found { return Err(Error::Invalid); }
        // A branch cannot also be the parent directory of another branch.
        for state in &self.refs {
            if parents(&state.name).any(|parent| self.refs.binary_search_by(
                |r|r.name.as_slice().cmp(parent)).is_ok()) { return Err(Error::Invalid); }
        }
        let mut objects=Objects::new();
        let mut total=0;
        let mut index_paths=BTreeMap::new();
        previous=None;
        for entry in &self.index {
            sorted(&mut previous,&entry.path_key)?;
            let path=validate_path(&entry.path_key,platform)?;
            if !matches!(entry.mode,0o100644|0o100755|0o120000)||!hex_oid(&entry.oid,oid_len) {
                return Err(Error::Unsupported);
            }
            if index_paths.insert(path,()).is_some() { return Err(Error::Invalid); }
            register(&mut objects,&mut total,entry.blob.as_ref().ok_or(Error::Invalid)?,BLOB_MAX)?;
        }
        for path in index_paths.keys() {
            if parents(path).any(|p|index_paths.contains_key(p)) { return Err(Error::Invalid); }
        }
        let mut worktree_paths=BTreeMap::new();
        previous=None;
        for entry in &self.worktree {
            sorted(&mut previous,&entry.path_key)?;
            let path=validate_path(&entry.path_key,platform)?;
            let kind=EntryKind::try_from(entry.kind).map_err(|_|Error::Unsupported)?;
            if entry.mode>0o777 || kind==EntryKind::Unspecified || worktree_paths.insert(path,kind).is_some() {
                return Err(Error::Unsupported);
            }
            match kind {
                EntryKind::Directory if entry.content.is_none()=>{},
                EntryKind::Regular|EntryKind::Symlink=>{
                    register(&mut objects,&mut total,entry.content.as_ref().ok_or(Error::Invalid)?,BLOB_MAX)?;
                },
                _=>return Err(Error::Invalid)
            }
        }
        for path in worktree_paths.keys() {
            if parents(path).any(|p|worktree_paths.get(p)!=Some(&EntryKind::Directory)) {
                return Err(Error::Invalid);
            }
        }
        Ok((objects,total))
    }
    pub fn encode_checked(&self)->Result<Vec<u8>,Error> {
        let _=self.objects()?;
        Ok(self.encode_to_vec())
    }
    pub fn decode_checked(bytes:&[u8])->Result<Self,Error> {
        if bytes.len()>MANIFEST_MAX { return Err(Error::Limit); }
        let result=Self::decode(bytes).map_err(|_|Error::Invalid)?;
        let encoded=result.encode_checked()?;
        // Reject unknown/duplicate/out-of-order fields, noncanonical varints,
        // and unrecognized schema extensions rather than ignoring them.
        if encoded.as_slice()!=bytes { return Err(Error::Invalid); }
        Ok(result)
    }
    /// Trusted core must supply a fresh fingerprint of real captured state,
    /// not simply echo the previous plan or user input. No permission minted.
    pub fn check_binding(&self,repo:&[u8;32],plan:&[u8;32],fingerprint:&[u8;32])->Result<(),Error> {
        if self.repository_key.as_slice()!=&repo[..] || self.plan_key.as_slice()!=&plan[..] || self.fingerprint.as_slice()!=&fingerprint[..] {
            return Err(Error::Stale);
        }
        Ok(())
    }
    /// Verify every referenced byte with a bounded stream, using only
    /// content digest/length identities. No manifest-controlled path access.
    /// Does NOT verify that the bundle actually reconstructs the Git state.
    pub fn verify_contents<R:Read>(&self,mut open:impl FnMut(&ContentRef)->io::Result<R>,
        mut canceled:impl FnMut()->bool)->Result<VerifiedContent,Error> {
        if canceled() { return Err(Error::Canceled); }
        let (objects,total)=self.objects()?;
        for reference in objects.values() {
            if canceled() { return Err(Error::Canceled); }
            let reader=open(reference).map_err(|_|Error::Io)?;
            copy_checked(reference,reader,&mut io::sink(),&mut canceled)?;
        }
        let manifest_digest=Sha256::digest(self.encode_to_vec()).into();
        Ok(VerifiedContent{manifest_digest,unique_objects:objects.len(),total_bytes:total})
    }
}

/// A failed copy may have written unverified bytes. Callers must only use
/// private scratch outputs and discard them on any error.
pub(crate) fn copy_checked(reference: &ContentRef, mut reader: impl Read,
    out: &mut impl Write, canceled: &mut impl FnMut() -> bool) -> Result<(), Error> {
    let mut hasher = Sha256::new();
    let mut remaining = reference.length;
    let mut buf = [0u8; 32 * 1024];
    while remaining > 0 {
        if canceled() { return Err(Error::Canceled); }
        let cap = remaining.min(buf.len() as u64) as usize;
        let read = reader.read(&mut buf[..cap]).map_err(|_| Error::Io)?;
        if read == 0 || read > cap { return Err(Error::DigestMismatch); }
        hasher.update(&buf[..read]);
        out.write_all(&buf[..read]).map_err(|_| Error::Io)?;
        remaining -= read as u64;
    }
    if canceled() { return Err(Error::Canceled); }
    if reader.read(&mut buf[..1]).map_err(|_| Error::Io)? != 0 ||
        &hasher.finalize()[..] != reference.digest.as_slice() {
        return Err(Error::DigestMismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn content(data:&[u8])->ContentRef {
        ContentRef{digest:Sha256::digest(data).to_vec(),length:data.len() as u64}
    }
    fn manifest()->Manifest {
        Manifest{version:1,object_format:ObjectFormat::Sha1 as i32,platform:Platform::Unix as i32,
            repository_key:vec![1;32],plan_key:vec![2;32],fingerprint:vec![3;32],
            head_oid:vec![b'a';40],head_ref:b"refs/heads/main".to_vec(),target_oid:vec![b'b';40],
            refs:vec![RefState{name:b"refs/heads/main".to_vec(),oid:vec![b'a';40]}],
            index:vec![IndexEntry{path_key:b"file".to_vec(),mode:0o100644,oid:vec![b'c';40],blob:Some(content(b"staged\r\n"))}],
            worktree:vec![WorktreeEntry{path_key:b"dir".to_vec(),kind:EntryKind::Directory as i32,mode:0o755,content:None},
                WorktreeEntry{path_key:b"dir/link".to_vec(),kind:EntryKind::Symlink as i32,mode:0o777,content:Some(content(b"../file"))},
                WorktreeEntry{path_key:b"file".to_vec(),kind:EntryKind::Regular as i32,mode:0o644,content:Some(content(b"worktree"))}],
            bundle:Some(content(b"fixture bundle bytes -- not a real Git bundle")),raw_index:None}
    }
    #[test]
    fn canonical_manifest_and_bounded_digest_streams() {
        let m=manifest();
        let encoded=m.encode_checked().unwrap();
        assert_eq!(Manifest::decode_checked(&encoded).unwrap(),m);
        let all=[b"staged\r\n".as_slice(),b"../file",b"worktree",b"fixture bundle bytes -- not a real Git bundle"];
        let checked=m.verify_contents(|reference| {
            let bytes=all.iter().copied().find(|b|content(b).digest==reference.digest).unwrap();
            Ok(io::Cursor::new(bytes))
        },||false).unwrap();
        assert_eq!(checked.unique_objects,4);
        let expected:[u8;32]=Sha256::digest(&encoded).into();
        assert_eq!(checked.manifest_digest,expected);
        assert_eq!(m.verify_contents(|_|Ok(io::Cursor::new(b"incorrect")),||false),Err(Error::DigestMismatch));
        assert_eq!(m.verify_contents(|_|Ok(io::Cursor::new(b"unused")),||true),Err(Error::Canceled));
        assert_eq!(m.check_binding(&[1;32],&[2;32],&[4;32]),Err(Error::Stale));
        let mut malformed=encoded.clone(); malformed.extend_from_slice(&[0xa0,0x06,0x01]);
        assert_eq!(Manifest::decode_checked(&malformed),Err(Error::Invalid));
    }
    #[test]
    fn rejects_traversal_duplicate_path_link_ancestors_and_bad_lengths() {
        let mut m=manifest(); m.target_oid.fill(b'0');
        assert!(m.encode_checked().is_err());
        let mut m=manifest(); m.index[0].oid.fill(b'0');
        assert!(m.encode_checked().is_err());
        let mut m=manifest(); m.refs.push(RefState{name:b"refs/heads/main/topic".to_vec(),oid:m.head_oid.clone()});
        assert!(m.encode_checked().is_err());
        let mut m=manifest(); m.index[0].path_key=b"../escape".to_vec();
        assert!(m.encode_checked().is_err());
        let mut m=manifest(); m.worktree[1].path_key=b"dir/.Git/file".to_vec();
        assert!(m.encode_checked().is_err());
        let mut m=manifest(); m.worktree[0].kind=EntryKind::Symlink as i32; m.worktree[0].content=Some(content(b"file"));
        assert!(m.encode_checked().is_err());
        let mut m=manifest(); m.index.push(m.index[0].clone());
        assert!(m.encode_checked().is_err());
        let mut m=manifest(); m.worktree[2].content=Some(ContentRef{digest:m.index[0].blob.as_ref().unwrap().digest.clone(),length:99});
        assert!(m.encode_checked().is_err());
        let mut m=manifest(); m.bundle.as_mut().unwrap().length=BUNDLE_MAX+1;
        assert_eq!(m.encode_checked(),Err(Error::Limit));
        let mut m=manifest(); m.platform=Platform::Windows as i32; m.index[0].path_key=b"CON.txt".to_vec();
        assert!(m.encode_checked().is_err());
        let mut m=manifest(); m.platform=Platform::Windows as i32; m.index[0].path_key=b"A".to_vec();
        let mut alias=m.index[0].clone(); alias.path_key=b"a".to_vec(); m.index.push(alias);
        assert!(m.encode_checked().is_err());
        let mut m=manifest(); m.object_format=ObjectFormat::Sha256 as i32;
        assert!(m.encode_checked().is_err());
    }
}
