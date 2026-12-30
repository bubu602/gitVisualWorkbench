//! Independent reconstruction of a selected-index snapshot. The only
//! adapter lives in the disposable integration fixture. No source path,
//! overwrite option, Git command or publication capability is accepted here.
use super::{Archive, EntryKind, Error, Image, IndexEntry, Key, ObjectFormat, Platform,
    RefState, Result, WorktreeEntry};
use std::io::{Read, Seek, Write};

/// A trusted adapter owns a new, private, empty destination with a separate
/// object store. It must reject aliases, links, existing paths and external
/// programs, and must never use the source as a fallback. Drop on error must
/// leave the backup intact. No method may operate on the original repository.
pub trait RestoreTarget {
    /// Path keys plus a live destination seal. Return `Unverified` when the
    /// directory cannot be identified. Stage checks cannot exclude a swap
    /// that happens between a successful check and the following write.
    fn identity(&self) -> Result<(Key, Key)>;
    /// Fresh private scratch stream. It must not be imported until the core
    /// finishes copying and validating the entire bundle.
    fn bundle_sink(&mut self) -> Result<&mut dyn Write>;
    fn import_history(&mut self, head_ref: &[u8], head_oid: &[u8], refs: &[RefState]) -> Result<()>;
    fn add_index(&mut self, entry: &IndexEntry, data: &[u8]) -> Result<()>;
    fn create_worktree(&mut self, entry: &WorktreeEntry, data: Option<&[u8]>) -> Result<()>;
    /// Read all layers from the reconstructed repository, not from the inputs.
    fn read_back(self) -> Result<Image>;
}

/// Created only after full independent readback and final archive recheck.
/// This is neither a persisted authorization nor a permit to modify Git.
pub struct IndependentImage {
    pub(super) image: Image,
    pub(super) digest: [u8; 32],
}

impl IndependentImage {
    pub fn image(&self) -> &Image { &self.image }
    pub fn digest(&self) -> [u8;32] {self.digest}
}

/// The expected digest must come from the original backup record. A failed
/// attempt cannot be resumed into the same directory. Start with a fresh
/// destination after checking the archive again.
pub fn restore_independent<R: Read + Seek, D: RestoreTarget>(
    archive: &mut Archive<R>, expected_digest: [u8; 32],
    create: impl FnOnce(ObjectFormat, Platform) -> Result<D>,
    mut canceled: impl FnMut() -> bool,
) -> Result<IndependentImage> {
    if canceled() { return Err(Error::Canceled); }
    if archive.initial_report().manifest_digest != expected_digest { return Err(Error::Unverified); }
    archive.verify(&mut canceled)?;
    let mut catalog = archive.manifest().clone();
    // Only the regular-file, stage-0 transaction profile is eligible.
    if catalog.version!=1 || catalog.head_ref.is_empty() || catalog.target_oid != catalog.head_oid ||
        catalog.index.iter().any(|e| !matches!(e.mode, 0o100644 | 0o100755)) ||
        catalog.worktree.iter().any(|e| !matches!(e.kind(), EntryKind::Regular | EntryKind::Directory)) {
        return Err(Error::Unsupported);
    }
    let bundle = catalog.bundle.take().ok_or(Error::Unverified)?;
    let repository = Key(catalog.repository_key.as_slice().try_into().map_err(|_| Error::Unverified)?);
    catalog.repository_key.clear();
    catalog.plan_key.clear();
    catalog.fingerprint.clear();
    catalog.encode_layers()?;
    if canceled() { return Err(Error::Canceled); }
    let mut target = create(catalog.object_format(), catalog.platform())?;
    let identity = target.identity()?;
    if identity.0 == repository { return Err(Error::Unverified); }
    let mut sink = target.bundle_sink()?;
    archive.copy_to(&bundle, &mut sink, &mut canceled)?;
    sink.flush().map_err(|_| Error::Unverified)?;
    if canceled() { return Err(Error::Canceled); }
    if target.identity()? != identity { return Err(Error::Unverified); }
    target.import_history(&catalog.head_ref, &catalog.head_oid, &catalog.refs)?;
    if target.identity()? != identity { return Err(Error::Unverified); }
    // Bound resident data to one manifest-checked blob. The adapter receives
    // bytes only after the length and digest for that object match.
    let mut data = Vec::new();
    for entry in &catalog.index {
        data.clear();
        let blob = entry.blob.as_ref().ok_or(Error::Unverified)?;
        archive.copy_to(blob, &mut data, &mut canceled)?;
        if canceled() { return Err(Error::Canceled); }
        if target.identity()? != identity { return Err(Error::Unverified); }
        target.add_index(entry, &data)?;
    }
    if target.identity()? != identity { return Err(Error::Unverified); }
    for entry in &catalog.worktree {
        data.clear();
        if let Some(content) = &entry.content {
            archive.copy_to(content, &mut data, &mut canceled)?;
        }
        if canceled() { return Err(Error::Canceled); }
        if target.identity()? != identity { return Err(Error::Unverified); }
        target.create_worktree(entry, entry.content.as_ref().map(|_| data.as_slice()))?;
    }
    if canceled() { return Err(Error::Canceled); }
    if target.identity()? != identity { return Err(Error::Unverified); }
    let image = target.read_back()?;
    // read_back consumes the adapter, so the destination seal is checked
    // again through the reconstructed image keys. A swap after this point
    // is outside the restore call.
    if (image.repository, image.tree) != identity || image.catalog() != catalog {
        return Err(Error::Unverified);
    }
    image.layers(None)?;
    archive.verify(canceled)?;
    Ok(IndependentImage { image, digest: expected_digest })
}
