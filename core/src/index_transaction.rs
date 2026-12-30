//! Selected-line index transaction coordinator. No filesystem, Git command,
//! IPC or production executor here. Only the disposable test adapter implements
//! locking and publication. A verified backup is never an execution permit.
use crate::backup_archive::Archive;
use crate::backup_manifest::{self as backup, ContentRef, EntryKind, IndexEntry, Manifest,
    ObjectFormat, Platform, RefState, WorktreeEntry};
use crate::selection::{self, Binding, Blob, EditId, Intent, Plan, Side, Snapshot};
use crate::task_ledger::{self as ledger, Confirmation, Key, Ledger, Outcome, State, Task};
use sha2::{Digest, Sha256};
use std::io::{Read, Seek};

mod restore;
pub use restore::{restore_independent, IndependentImage, RestoreTarget};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Stale, Unsupported, Invalid, Busy, Canceled, Unverified,
    Backup(backup::Error), Selection(selection::Error), Ledger(ledger::Error),
}
impl From<ledger::Error> for Error {
    fn from(e: ledger::Error) -> Self { Self::Ledger(e) }
}
impl From<backup::Error> for Error {
    fn from(e: backup::Error) -> Self { Self::Backup(e) }
}
pub type Result<T> = std::result::Result<T, Error>;

fn key(domain: &[u8], fields: &[&[u8]]) -> Key {
    let mut digest = Sha256::new();
    digest.update(b"gitdock/selected-index/v1/");
    digest.update(domain);
    for field in fields {
        digest.update((field.len() as u64).to_be_bytes());
        digest.update(field);
    }
    Key(digest.finalize().into())
}

// Preserve the original resource-key domain and bytes for persisted
// selected-index receipts; new commit transactions reserve the same resources.
pub(crate) fn resource_keys(repository:Key,tree:Key)->(Key,Key){
    (key(b"objects",&[&repository.0]),key(b"index",&[&tree.0]))
}
fn content(blob: &Blob) -> Result<(u32, ContentRef)> {
    match blob {
        Blob::Regular { mode, bytes } if matches!(mode, 0o100644 | 0o100755) &&
            bytes.len() as u64 <= backup::BLOB_MAX => Ok((*mode, ContentRef {
                length: bytes.len() as u64, digest: Sha256::digest(bytes).to_vec(),
            })),
        _ => Err(Error::Unsupported),
    }
}

/// Collected by a trusted adapter from a complete, ordinary stage-0 index,
/// verified blobs and full worktree catalog. No partial or filtered lists.
/// Repository and tree identify stable directories; safeguards binds config,
/// attributes, installation, sequence and other eligibility observations.
/// index_image is the digest of the exact index file, not just its entries.
/// Deliberately neither serializable nor Debug.
pub struct Image {
    pub repository: Key,
    pub tree: Key,
    pub safeguards: Key,
    pub index_image: Key,
    pub format: ObjectFormat,
    pub platform: Platform,
    pub head_ref: Vec<u8>,
    pub head_oid: Vec<u8>,
    pub refs: Vec<RefState>,
    pub index: Vec<IndexEntry>,
    pub files: Vec<WorktreeEntry>,
    pub path: Vec<u8>,
    pub head_blob: Blob,
    pub index_blob: Blob,
    pub live_blob: Blob,
}

impl Image {
    // Stable trusted tree ID from the original preview, separate from
    // filesystem identities in safeguards and the common object store.
    pub fn tree_key(repository: Key, tree_id: &str) -> Key {
        key(b"tree", &[&repository.0, tree_id.as_bytes()])
    }

    pub(crate) fn catalog(&self) -> Manifest {
        Manifest {
            version: 1, object_format: self.format as i32, platform: self.platform as i32,
            head_oid: self.head_oid.clone(), head_ref: self.head_ref.clone(), target_oid: self.head_oid.clone(),
            refs: self.refs.clone(), index: self.index.clone(), worktree: self.files.clone(),
            ..Default::default()
        }
    }

    // The reconstructed backup has new directory identities and a different
    // physical index. Compare all logical layers independently of those.
    fn layers(&self, replacement: Option<(&Blob, &[u8])>) -> Result<Key> {
        backup::validate_path(&self.path, self.platform)?;
        if self.index.len() > backup::ENTRIES_MAX || self.files.len() > backup::ENTRIES_MAX ||
            self.refs.len() > 256 || self.head_oid.is_empty() || self.head_ref.is_empty() ||
            self.index.iter().any(|e| !matches!(e.mode, 0o100644 | 0o100755)) ||
            self.files.iter().any(|e| !matches!(e.kind(), EntryKind::Regular | EntryKind::Directory)) {
            return Err(Error::Unsupported);
        }
        let mut catalog = self.catalog();
        let entry = catalog.index.iter_mut().find(|e| e.path_key == self.path).ok_or(Error::Stale)?;
        let file = self.files.iter().find(|f| f.path_key == self.path).ok_or(Error::Stale)?;
        let (index_mode, index) = content(&self.index_blob)?;
        let (live_mode, live) = content(&self.live_blob)?;
        let (head_mode, head) = content(&self.head_blob)?;
        let mode_verified = match self.platform {
            Platform::Unix => (file.mode & 0o111 == 0 || file.mode & 0o100 != 0) &&
                (if file.mode & 0o100 != 0 { 0o100755 } else { 0o100644 }) == live_mode,
            Platform::Windows => live_mode == 0o100644,
            Platform::Unspecified => false,
        };
        if !mode_verified || entry.blob.as_ref() != Some(&index) || entry.mode != index_mode ||
            file.kind() != EntryKind::Regular || file.content.as_ref() != Some(&live) ||
            index_mode != live_mode || head_mode != index_mode {
            return Err(Error::Stale);
        }
        if let Some((blob, oid)) = replacement {
            let (mode, result) = content(blob)?;
            if mode != index_mode { return Err(Error::Unsupported); }
            entry.oid = oid.to_vec();
            entry.blob = Some(result);
        }
        // Reuse the full canonical catalog checks, including duplicates,
        // platform aliases, parent ordering, refs and object ID widths.
        let encoded = catalog.encode_layers()?;
        Ok(key(b"layers", &[&self.path, &head_mode.to_be_bytes(), &head.digest, &encoded]))
    }

    fn state(&self, layers: Key) -> Key {
        key(b"state", &[&self.repository.0, &self.tree.0, &self.safeguards.0, &layers.0])
    }

    fn fingerprint(&self, layers: Key) -> Key {
        key(b"before", &[&self.state(layers).0, &self.index_image.0])
    }
}

/// The caller obtains a full object ID by hashing the planned bytes without
/// writing an object. This ID alone cannot authorize or verify publication.
pub struct Review {
    result: Plan,
    initial_layers: Key,
    before: Key,
    expected: Key,
    plan_key: Key,
    intent: ledger::Intent,
}

impl Review {
    pub fn plan_key(&self) -> Key { self.plan_key }

    pub fn prepare(snapshot: &Snapshot, binding: &Binding, selected: &[EditId], image: &Image,
        object_id: impl FnOnce(&[u8]) -> Result<Vec<u8>>) -> Result<Self> {
        if image.path != binding.path_key || binding.generation == 0 ||
            Image::tree_key(image.repository, &binding.repository) != image.tree {
            return Err(Error::Stale);
        }
        let (intent, target, order) = match binding.intent {
            Intent::Stage => (ledger::Intent::Stage, &image.live_blob, 1u8),
            Intent::Unstage => (ledger::Intent::Unstage, &image.head_blob, 2u8),
            Intent::ReadOnly => return Err(Error::Unsupported),
        };
        let initial_layers = image.layers(None)?;
        let before = image.fingerprint(initial_layers);
        let result = snapshot.plan(binding, &image.index_blob, target, selected).map_err(Error::Selection)?;
        let Blob::Regular { bytes, .. } = &result.result else { return Err(Error::Unsupported); };
        let oid = object_id(bytes)?;
        if oid.iter().all(|b| *b == b'0') { return Err(Error::Invalid); }
        let expected = image.state(image.layers(Some((&result.result, &oid)))?);
        let mut edits = selected.to_vec();
        edits.sort_unstable();
        let mut anchors = Vec::with_capacity(edits.len() * 9);
        for edit in edits {
            anchors.extend_from_slice(&edit.hunk.to_be_bytes());
            anchors.push(if edit.side == Side::Remove { 1 } else { 2 });
            anchors.extend_from_slice(&edit.ordinal.to_be_bytes());
        }
        let plan_key = key(b"plan", &[&before.0, &expected.0, &[order], binding.repository.as_bytes(),
            binding.snapshot.as_bytes(), &binding.generation.to_be_bytes(), &binding.path_key, &anchors]);
        Ok(Self { result, initial_layers, before, expected, plan_key, intent })
    }

    pub fn manifest(&self, image: &Image, bundle: ContentRef) -> Result<Manifest> {
        if image.fingerprint(image.layers(None)?) != self.before { return Err(Error::Stale); }
        let mut manifest = image.catalog();
        manifest.repository_key = image.repository.0.to_vec();
        manifest.plan_key = self.plan_key.0.to_vec();
        manifest.fingerprint = self.before.0.to_vec();
        manifest.bundle = Some(bundle);
        manifest.encode_checked()?;
        Ok(manifest)
    }

    /// Require both an independent reconstruction and a complete verification
    /// of the persisted manifest and all of its content before confirmation.
    pub fn verify<R: Read + Seek>(self, source: &Image, restored: &IndependentImage, archive: &mut Archive<R>,
        canceled: impl FnMut() -> bool) -> Result<Prepared> {
        if restored.digest != archive.initial_report().manifest_digest ||
            source.repository == restored.image.repository || source.tree == restored.image.tree {
            return Err(Error::Unverified);
        }
        let manifest = archive.manifest();
        let bundle = manifest.bundle.clone().ok_or(Error::Unverified)?;
        if *manifest != self.manifest(source, bundle)? || restored.image.layers(None)? != self.initial_layers {
            return Err(Error::Unverified);
        }
        let verified = archive.verify(canceled)?;
        let receipt = Receipt {
            repository: source.repository, tree: source.tree, plan: self.plan_key,
            before: self.before, expected: self.expected, backup: Key(verified.manifest_digest), intent: self.intent,
        };
        Ok(Prepared { receipt, result: self.result })
    }
}

/// Durable recovery metadata. No raw paths, Git arguments, bytes, capability
/// or selected IDs. The ledger binds every byte, including backup identity.
#[derive(Clone)]
pub struct Receipt {
    repository: Key, tree: Key, plan: Key, before: Key, expected: Key, backup: Key, intent: ledger::Intent,
}
const MAGIC: &[u8] = b"GDIX\x01";

impl Receipt {
    pub fn plan_key(&self) -> Key { self.plan }

    /// Resolve a previously observed queue entry without ever submitting it.
    /// Reject a stale listing even if the original plan is still present.
    pub fn load_unresolved(ledger: &Ledger, entry: &ledger::Unresolved, stored: &[u8]) -> Result<Self> {
        let receipt = Self::decode(stored)?;
        if receipt.plan != entry.plan || receipt.intent != entry.intent ||
            ledger.verify_identity(entry.task.id, &receipt.confirmation())? != entry.task {
            return Err(Error::Stale);
        }
        Ok(receipt)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut encoded = MAGIC.to_vec();
        encoded.push(if self.intent == ledger::Intent::Stage { 1 } else { 2 });
        for field in [self.repository, self.tree, self.plan, self.before, self.expected, self.backup] {
            encoded.extend_from_slice(&field.0);
        }
        encoded
    }

    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let fields = bytes.strip_prefix(MAGIC).ok_or(Error::Invalid)?;
        if fields.len() != 1 + 32 * 6 { return Err(Error::Invalid); }
        let intent = match fields[0] {
            1 => ledger::Intent::Stage, 2 => ledger::Intent::Unstage, _ => return Err(Error::Invalid),
        };
        let mut keys = fields[1..].chunks_exact(32);
        let mut next = || keys.next().and_then(|b| b.try_into().ok()).map(Key).ok_or(Error::Invalid);
        Ok(Self {
            repository: next()?, tree: next()?, plan: next()?, before: next()?,
            expected: next()?, backup: next()?, intent,
        })
    }

    fn confirmation(&self) -> Confirmation {
        let (objects,index)=resource_keys(self.repository,self.tree);
        Confirmation {
            plan: self.plan, dedup: key(b"receipt", &[&self.encode()]), fingerprint: self.before,
            repository: self.repository, intent: self.intent,
            resources: vec![objects,index],
        }
    }

    pub fn recheck_backup(&self, stream: impl Read + Seek,
        canceled: impl FnMut() -> bool) -> Result<CheckedBackup> {
        let archive = Archive::open(stream, canceled)?;
        archive.manifest().check_binding(&self.repository.0, &self.plan.0, &self.before.0)?;
        if Key(archive.initial_report().manifest_digest) != self.backup { return Err(Error::Unverified); }
        Ok(CheckedBackup(self.backup))
    }
}

pub struct CheckedBackup(Key);
pub struct Prepared { receipt: Receipt, result: Plan }
pub struct Pending { receipt: Receipt, result: Plan, ticket: ledger::Ticket }
pub struct Active { receipt: Receipt, result: Plan, running: ledger::Running }

impl Prepared {
    pub fn receipt(&self) -> &Receipt { &self.receipt }

    // A persisted receipt must round-trip before the ledger may issue a
    // permit. Repeated confirmations can only observe the existing task.
    pub fn confirm(self, ledger: &mut Ledger, stored: &[u8]) -> Result<(Task, Option<Pending>)> {
        if stored != self.receipt.encode() { return Err(Error::Unverified); }
        let submission = ledger.submit(&self.receipt.confirmation())?;
        Ok((submission.task, submission.ticket.map(|ticket| Pending {
            receipt: self.receipt, result: self.result, ticket,
        })))
    }
}

impl Pending {
    pub fn claim(self, ledger: &mut Ledger) -> Result<Active> {
        let running = ledger.claim(self.ticket)?;
        Ok(Active { receipt: self.receipt, result: self.result, running })
    }
}

/// Only the adapter holding the original index.lock may implement this.
/// Preparation can stage a replacement in private storage but cannot change
/// the live index, working files, refs or object database. Dropping the guard
/// must never remove somebody else's lock.
pub trait LockedIndex {
    fn observe(&self) -> Result<Image>;
    fn verify_backup(&self, receipt: &Receipt) -> Result<CheckedBackup>;
    fn prepare(&mut self, plan: &Plan) -> Result<()>;
    fn publish(self) -> Publication;
}

pub enum Publication {
    /// The executor is known stopped and reported an atomic publication.
    Published,
    /// An explicit refusal before any effects, with no executor still active.
    Rejected,
    /// Publication or process termination cannot be determined.
    Unknown,
}

/// Recovery requires an exclusive external coordinator. It must establish
/// that the original writer and all descendants can no longer publish. There
/// is deliberately no lock acquisition or publication operation on this API.
pub trait RecoveryGuard {
    fn observe_after_stop(&self, task: Task) -> Result<Image>;
    fn verify_backup(&self, receipt: &Receipt) -> Result<CheckedBackup>;
}

impl Receipt {
    fn evidence(&self, label: &[u8], observed: Key) -> Key {
        key(b"outcome", &[&self.encode(), label, &observed.0])
    }

    fn compare(&self, image: &Image, published: bool) -> Result<Outcome> {
        if image.tree != self.tree || image.repository != self.repository {
            return Err(Error::Stale);
        }
        let layers = image.layers(None)?;
        let fingerprint = image.fingerprint(layers);
        if image.state(layers) == self.expected {
            return Ok(Outcome::Completed(self.evidence(b"verified", fingerprint)));
        }
        // A failed response, a stale index or a coincidentally unchanged
        // worktree does not prove that publication never happened.
        if published || fingerprint != self.before {
            return Ok(Outcome::Partial(self.evidence(b"diverged", fingerprint)));
        }
        Ok(Outcome::Unknown)
    }

    pub fn reconcile(&self, ledger: &mut Ledger, id: i64, guard: &impl RecoveryGuard) -> Result<Task> {
        let task = ledger.verify_identity(id, &self.confirmation())?;
        if !matches!(task.state, State::Running | State::CancelRequested | State::Unknown | State::Partial) {
            return Err(Error::Stale);
        }
        if guard.verify_backup(self)?.0 != self.backup { return Err(Error::Unverified); }
        let image = guard.observe_after_stop(task)?;
        let outcome = self.compare(&image, false)?;
        if matches!((&task.state, &outcome),
            (State::Unknown, Outcome::Unknown) | (State::Partial, Outcome::Partial(_) | Outcome::Unknown)) {
            if ledger.get(id)? != task { return Err(Error::Stale); }
            return Ok(task);
        }
        Ok(ledger.reconcile_after_verification(task, outcome)?)
    }
}

impl Active {
    pub fn task_id(&self) -> i64 { self.running.task_id() }

    fn validate(&self, ledger: &Ledger, lock: &impl LockedIndex) -> Result<()> {
        if lock.verify_backup(&self.receipt)?.0 != self.receipt.backup {
            return Err(Error::Unverified);
        }
        let image = lock.observe()?;
        if image.fingerprint(image.layers(None)?) != self.receipt.before {
            return Err(Error::Stale);
        }
        self.check_cancellation(ledger)
    }

    fn check_cancellation(&self, ledger: &Ledger) -> Result<()> {
        match ledger.current_claim(&self.running)?.state {
            State::Running => Ok(()),
            State::CancelRequested => Err(Error::Canceled),
            _ => Err(Error::Stale),
        }
    }

    /// Consume the only running capability. Staging and final publication
    /// are separated by fresh comparisons *under* the same lock. No automatic
    /// fallback to whole-file operations and no retry on a lost receipt.
    pub fn execute<L: LockedIndex>(self, ledger: &mut Ledger, acquire: impl FnOnce() -> Result<L>,
        readback: impl FnOnce() -> Result<Image>) -> Result<Task> {
        let prepared = (|| {
            self.check_cancellation(ledger)?;
            let mut lock = acquire()?;
            self.validate(ledger, &lock)?;
            lock.prepare(&self.result)?;
            self.validate(ledger, &lock)?;
            Ok::<_, Error>(lock)
        })();
        let lock = match prepared {
            Ok(lock) => lock,
            Err(error) => {
                // No publication was attempted, so this task cannot have
                // changed the repository. Preserve the specific rejection.
                let label: &[u8] = match error {
                    Error::Busy => b"busy",
                    Error::Stale => b"stale",
                    Error::Canceled => b"canceled",
                    Error::Backup(_) | Error::Unverified => b"backup",
                    _ => b"preflight",
                };
                let evidence = self.receipt.evidence(label, self.receipt.before);
                let outcome = if error == Error::Canceled { Outcome::Canceled(evidence) }
                    else { Outcome::Failed(evidence) };
                ledger.record_outcome(self.running, outcome)?;
                return Err(error);
            }
        };
        let outcome = match lock.publish() {
            Publication::Unknown => Outcome::Unknown,
            Publication::Rejected => Outcome::Failed(self.receipt.evidence(b"rejected", self.receipt.before)),
            Publication::Published => readback()
                .and_then(|image| self.receipt.compare(&image, true)).unwrap_or(Outcome::Unknown),
        };
        Ok(ledger.record_outcome(self.running, outcome)?)
    }
}
