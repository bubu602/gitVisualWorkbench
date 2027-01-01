//! A bounded, self-contained backup stream. No Git operations, path
//! resolution or overwrites. The owner supplies private files, synchronizes
//! the file and directory, and independently reconstructs the repository.
//!
//! GDBA v1: header, big-endian u32 canonical manifest size, manifest,
//! unique contents in SHA-256 order, footer and manifest digest. The
//! manifest already commits to every length and content digest. There are
//! no caller-controlled filenames, offsets, compression or trailing data.
use crate::backup_manifest::{copy_checked, ContentRef, Error, Manifest, VerifiedContent,
    MANIFEST_MAX, TOTAL_MAX};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::{self, Read, Seek, SeekFrom, Write}};

const HEADER: &[u8; 5] = b"GDBA\x01";
const FOOTER: &[u8; 5] = b"GEND\x01";
const PREFIX: u64 = HEADER.len() as u64 + 4;
const OVERHEAD: u64 = PREFIX + FOOTER.len() as u64 + 32;
const MAX_SIZE: u64 = OVERHEAD + MANIFEST_MAX as u64 + TOTAL_MAX;

fn seek(stream: &mut impl Seek, offset: SeekFrom) -> Result<u64, Error> {
    stream.seek(offset).map_err(|_| Error::Io)
}

fn read_exact(stream: &mut impl Read, bytes: &mut [u8]) -> Result<(), Error> {
    stream.read_exact(bytes).map_err(|e| match e.kind() {
        io::ErrorKind::UnexpectedEof => Error::DigestMismatch,
        _ => Error::Io,
    })
}

/// Only an empty, exclusively owned output is accepted. A successful return
/// is a stream check, not evidence of filesystem durability. Never publish a
/// failed output or interpret the footer as a restore certificate.
pub fn write_archive<R: Read>(out: &mut (impl Write + Seek), manifest: &Manifest,
    mut open: impl FnMut(&ContentRef) -> io::Result<R>,
    mut canceled: impl FnMut() -> bool) -> Result<VerifiedContent, Error> {
    if canceled() { return Err(Error::Canceled); }
    let bytes = manifest.encode_checked()?;
    let (objects, total_bytes) = manifest.objects()?;
    let manifest_digest: [u8; 32] = Sha256::digest(&bytes).into();
    if seek(out, SeekFrom::End(0))? != 0 { return Err(Error::Invalid); }
    out.write_all(HEADER).and_then(|_| out.write_all(&(bytes.len() as u32).to_be_bytes()))
        .and_then(|_| out.write_all(&bytes)).map_err(|_| Error::Io)?;
    for reference in objects.values() {
        if canceled() { return Err(Error::Canceled); }
        let reader = open(reference).map_err(|_| Error::Io)?;
        copy_checked(reference, reader, out, &mut canceled)?;
    }
    if canceled() { return Err(Error::Canceled); }
    out.write_all(FOOTER).and_then(|_| out.write_all(&manifest_digest))
        .and_then(|_| out.flush()).map_err(|_| Error::Io)?;
    if seek(out, SeekFrom::End(0))? != OVERHEAD + bytes.len() as u64 + total_bytes {
        return Err(Error::DigestMismatch);
    }
    Ok(VerifiedContent { manifest_digest, unique_objects: objects.len(), total_bytes })
}

struct Layout {
    manifest: Manifest,
    report: VerifiedContent,
    // Calculated from the checked manifest, never taken from an offset table.
    ranges: BTreeMap<[u8; 32], (u64, u64)>,
}

fn scan(stream: &mut (impl Read + Seek), expected: Option<[u8;32]>, mut canceled: impl FnMut() -> bool) -> Result<Layout, Error> {
    if canceled() { return Err(Error::Canceled); }
    let size = seek(stream, SeekFrom::End(0))?;
    if size > MAX_SIZE { return Err(Error::Limit); }
    if size < OVERHEAD { return Err(Error::Invalid); }
    seek(stream, SeekFrom::Start(0))?;
    let mut header = [0; HEADER.len()];
    read_exact(stream, &mut header)?;
    if header != *HEADER { return Err(Error::Unsupported); }
    let mut length = [0; 4];
    read_exact(stream, &mut length)?;
    let length = u32::from_be_bytes(length) as usize;
    if length > MANIFEST_MAX { return Err(Error::Limit); }
    if length == 0 || OVERHEAD + length as u64 > size { return Err(Error::Invalid); }
    let mut bytes = vec![0; length];
    for chunk in bytes.chunks_mut(32 * 1024) {
        if canceled() { return Err(Error::Canceled); }
        read_exact(stream, chunk)?;
    }
    // Bound readers reject even a different valid manifest before decoding
    // its contents or touching any archive body.
    if expected.is_some_and(|digest| Sha256::digest(&bytes).as_slice()!=digest.as_slice()) { return Err(Error::Stale); }
    let manifest = Manifest::decode_checked(&bytes)?;
    let (objects, total_bytes) = manifest.objects()?;
    if size != OVERHEAD + length as u64 + total_bytes { return Err(Error::DigestMismatch); }
    let mut ranges = BTreeMap::new();
    let mut offset = PREFIX + length as u64;
    for (digest, reference) in &objects {
        if canceled() { return Err(Error::Canceled); }
        copy_checked(reference, stream.by_ref().take(reference.length), &mut io::sink(), &mut canceled)?;
        ranges.insert(*digest, (offset, reference.length));
        offset += reference.length;
    }
    let mut footer = [0; FOOTER.len()];
    let mut manifest_digest = [0; 32];
    read_exact(stream, &mut footer)?;
    read_exact(stream, &mut manifest_digest)?;
    if footer != *FOOTER || manifest_digest[..] != Sha256::digest(&bytes)[..] ||
        stream.read(&mut [0; 1]).map_err(|_| Error::Io)? != 0 ||
        seek(stream, SeekFrom::End(0))? != size {
        return Err(Error::DigestMismatch);
    }
    if canceled() { return Err(Error::Canceled); }
    let report = VerifiedContent { manifest_digest, unique_objects: objects.len(), total_bytes };
    Ok(Layout { manifest, report, ranges })
}

/// Owns the already-open input handle. There is no API to reopen names
/// supplied by the archive, or expose a raw path for extraction.
pub struct Archive<R> {
    stream: R,
    layout: Layout,
    expected: Option<[u8;32]>,
}

impl<R: Read + Seek> Archive<R> {
    pub fn open(mut stream: R, canceled: impl FnMut() -> bool) -> Result<Self, Error> {
        let layout = scan(&mut stream, None, canceled)?;
        Ok(Self { stream, layout, expected: None })
    }

    pub(crate) fn open_bound(mut stream:R, expected:[u8;32], canceled:impl FnMut()->bool)->Result<Self,Error>{
        let layout=scan(&mut stream,Some(expected),canceled)?;
        Ok(Self{stream,layout,expected:Some(expected)})
    }

    pub fn manifest(&self) -> &Manifest { &self.layout.manifest }

    pub fn initial_report(&self) -> VerifiedContent { self.layout.report }

    /// Re-read the entire original handle after restore and before use.
    /// Even a second, independently valid archive cannot replace this one.
    pub fn verify(&mut self, canceled: impl FnMut() -> bool) -> Result<VerifiedContent, Error> {
        let current = scan(&mut self.stream, self.expected, canceled)?;
        if current.report != self.layout.report || current.manifest != self.layout.manifest {
            return Err(Error::Stale);
        }
        Ok(current.report)
    }

    /// Use a fresh, private scratch destination and discard it on failure.
    /// Content is checked again while streaming, even after a full scan.
    pub fn copy_to(&mut self, reference: &ContentRef, out: &mut impl Write,
        mut canceled: impl FnMut() -> bool) -> Result<(), Error> {
        if canceled() { return Err(Error::Canceled); }
        let &(offset, length) = self.layout.ranges.get(reference.digest.as_slice()).ok_or(Error::Invalid)?;
        if length != reference.length { return Err(Error::Invalid); }
        if seek(&mut self.stream, SeekFrom::Start(offset))? != offset { return Err(Error::Io); }
        copy_checked(reference, self.stream.by_ref().take(length), out, &mut canceled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup_manifest::{EntryKind, IndexEntry, ObjectFormat, Platform, RefState, WorktreeEntry};
    use std::io::Cursor;

    const BODY: &[u8] = b"\x00one shared blob\r\n";
    const HISTORY: &[u8] = b"synthetic history for stream tests";
    fn reference(bytes: &[u8]) -> ContentRef {
        ContentRef { digest: Sha256::digest(bytes).to_vec(), length: bytes.len() as u64 }
    }
    fn fixture() -> Manifest {
        let main = b"refs/heads/main".to_vec();
        let head = vec![b'a'; 40];
        Manifest {
            version: 1, object_format: ObjectFormat::Sha1 as i32, platform: Platform::Unix as i32,
            repository_key: vec![1; 32], plan_key: vec![2; 32], fingerprint: vec![3; 32],
            head_oid: head.clone(), head_ref: main.clone(), target_oid: head.clone(),
            refs: vec![RefState { name: main, oid: head }],
            index: vec![IndexEntry { path_key: b"a".to_vec(), mode: 0o100644, oid: vec![b'b'; 40],
                blob: Some(reference(BODY)) }],
            worktree: vec![
                WorktreeEntry { path_key: b"a".to_vec(), mode: 0o644, kind: EntryKind::Regular as i32,
                    content: Some(reference(BODY)) },
                WorktreeEntry { path_key: b"empty".to_vec(), mode: 0o644, kind: EntryKind::Regular as i32,
                    content: Some(reference(b"")) },
            ],
            bundle: Some(reference(HISTORY)),raw_index:None,
        }
    }
    fn object(r: &ContentRef) -> io::Result<Cursor<&'static [u8]>> {
        let data = [BODY, HISTORY, b""].into_iter().find(|bytes| reference(bytes) == *r).unwrap();
        Ok(Cursor::new(data))
    }
    fn encoded(m: &Manifest) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        let mut opens = 0;
        let report = write_archive(&mut out, m, |r| { opens += 1; object(r) }, || false).unwrap();
        assert_eq!(opens, 3);
        assert_eq!(report.unique_objects, 3);
        assert_eq!(report.total_bytes, (BODY.len() + HISTORY.len()) as u64);
        assert_eq!(out.position(), OVERHEAD + m.encode_checked().unwrap().len() as u64 + report.total_bytes);
        out.into_inner()
    }

    #[test]
    fn bound_scan_rejects_changed_valid_manifest_before_body_on_open_and_verify(){
        use std::{cell::{Cell,RefCell},rc::Rc};
        struct Changing{data:Rc<RefCell<Vec<u8>>>,position:u64,limit:Rc<Cell<u64>>,body:Rc<Cell<bool>>}
        impl Read for Changing {
            fn read(&mut self,out:&mut [u8])->io::Result<usize>{
                if self.position>=self.limit.get()&&!out.is_empty(){self.body.set(true);return Err(io::ErrorKind::PermissionDenied.into());}
                let data=self.data.borrow();let mut cursor=Cursor::new(data.as_slice());cursor.set_position(self.position);
                let n=cursor.read(out)?;self.position=cursor.position();Ok(n)
            }
        }
        impl Seek for Changing {
            fn seek(&mut self,next:SeekFrom)->io::Result<u64>{
                let data=self.data.borrow();let mut cursor=Cursor::new(data.as_slice());cursor.set_position(self.position);
                self.position=cursor.seek(next)?;Ok(self.position)
            }
        }
        let original=fixture();let mut other=original.clone();other.plan_key=vec![7;32];
        let expected:[u8;32]=Sha256::digest(original.encode_checked().unwrap()).into();
        let wrong=encoded(&other);let prefix=PREFIX+other.encode_checked().unwrap().len() as u64;
        let state=Rc::new(RefCell::new(wrong.clone()));let limit=Rc::new(Cell::new(prefix));let body=Rc::new(Cell::new(false));
        let stream=||Changing{data:state.clone(),position:0,limit:limit.clone(),body:body.clone()};
        assert!(matches!(Archive::open_bound(stream(),expected,||false),Err(Error::Stale)));
        assert!(!body.get());
        *state.borrow_mut()=encoded(&original);limit.set(u64::MAX);
        let mut archive=Archive::open_bound(stream(),expected,||false).unwrap();
        assert_eq!(archive.verify(||false).unwrap().manifest_digest,expected);
        *state.borrow_mut()=wrong;limit.set(prefix);
        assert_eq!(archive.verify(||false),Err(Error::Stale));assert!(!body.get());
    }

    #[test]
    fn canonical_deduplication_and_bounded_extraction_include_empty_content() {
        let m = fixture();
        let bytes = encoded(&m);
        assert_eq!(bytes, encoded(&m));
        let mut archive = Archive::open(Cursor::new(bytes), || false).unwrap();
        assert_eq!(archive.manifest(), &m);
        let report = archive.initial_report();
        assert_eq!(report, m.verify_contents(object, || false).unwrap());
        for data in [BODY, HISTORY, b"", BODY] {
            let mut out = Vec::new();
            archive.copy_to(&reference(data), &mut out, || false).unwrap();
            assert_eq!(out, data);
        }
        let mut wrong = reference(BODY);
        wrong.length += 1;
        for r in [wrong, reference(b"other")] {
            let mut out = Vec::new();
            assert_eq!(archive.copy_to(&r, &mut out, || false), Err(Error::Invalid));
            assert!(out.is_empty());
        }
        assert_eq!(archive.verify(|| false).unwrap(), report);
    }

    #[test]
    fn invalid_lengths_truncation_overwrites_and_trailing_bytes_are_refused() {
        let m = fixture();
        let bytes = encoded(&m);
        let mut occupied = Cursor::new(bytes.clone());
        assert_eq!(write_archive(&mut occupied, &m, object, || false), Err(Error::Invalid));
        assert_eq!(occupied.into_inner(), bytes);
        for len in 0..bytes.len() {
            assert!(Archive::open(Cursor::new(&bytes[..len]), || false).is_err());
        }
        for position in [0, 4, 8, 9, 15, bytes.len() - 38, bytes.len() - 37, bytes.len() - 1] {
            let mut bad = bytes.clone();
            bad[position] ^= 1;
            assert!(Archive::open(Cursor::new(bad), || false).is_err());
        }
        let mut extended = bytes.clone();
        extended.push(0);
        assert!(Archive::open(Cursor::new(extended), || false).is_err());
        let mut oversized = bytes;
        oversized[5..9].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(matches!(Archive::open(Cursor::new(oversized), || false), Err(Error::Limit)));
    }

    #[test]
    fn changed_data_or_a_different_valid_archive_cannot_reuse_the_original_check() {
        let mut m = fixture();
        let mut archive = Archive::open(Cursor::new(encoded(&m)), || false).unwrap();
        let offset = archive.layout.ranges[reference(BODY).digest.as_slice()].0 as usize;
        archive.stream.get_mut()[offset] ^= 1;
        assert_eq!(archive.copy_to(&reference(BODY), &mut Vec::new(), || false), Err(Error::DigestMismatch));
        assert_eq!(archive.verify(|| false), Err(Error::DigestMismatch));
        m.plan_key[1] ^= 1;
        archive.stream = Cursor::new(encoded(&m));
        assert_eq!(archive.verify(|| false), Err(Error::Stale));
    }

    struct LimitedOutput(Cursor<Vec<u8>>, usize);
    impl Write for LimitedOutput {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let remaining = self.1.saturating_sub(self.0.position() as usize);
            if remaining == 0 { return Err(io::Error::other("fixture storage exhausted")); }
            self.0.write(&bytes[..remaining.min(bytes.len())])
        }
        fn flush(&mut self) -> io::Result<()> { Ok(()) }
    }
    impl Seek for LimitedOutput {
        fn seek(&mut self, offset: SeekFrom) -> io::Result<u64> { self.0.seek(offset) }
    }

    #[test]
    fn interrupted_writes_invalid_sources_and_space_failure_leave_no_readable_archive() {
        let m = fixture();
        let size = encoded(&m).len();
        for max in [1, 8, size - 40, size - 1] {
            let mut out = LimitedOutput(Cursor::new(Vec::new()), max);
            assert_eq!(write_archive(&mut out, &m, object, || false), Err(Error::Io));
            assert!(Archive::open(out.0, || false).is_err());
        }
        for bytes in [b"".as_slice(), b"wrong length", b"extra bytes in a source object"] {
            let mut out = Cursor::new(Vec::new());
            assert_eq!(write_archive(&mut out, &m, |_| Ok(Cursor::new(bytes)), || false),
                Err(Error::DigestMismatch));
            assert!(Archive::open(out, || false).is_err());
        }
        let mut out = Cursor::new(Vec::new());
        let mut ticks = 0;
        assert_eq!(write_archive(&mut out, &m, object, || { ticks += 1; ticks >= 5 }), Err(Error::Canceled));
        assert!(Archive::open(out, || false).is_err());
        let mut archive = Archive::open(Cursor::new(encoded(&m)), || false).unwrap();
        assert_eq!(archive.verify(|| true), Err(Error::Canceled));
        assert_eq!(archive.copy_to(&reference(BODY), &mut Vec::new(), || true), Err(Error::Canceled));
        assert_eq!(archive.verify(|| false).unwrap().unique_objects, 3);
    }
}
