//! P0-02: byte-exact, bounded selected-line planning. Pure computation only:
//! no filesystem access, Git invocation, patch application, index lock, or IPC.
//! The caller must obtain the two actual layer snapshots and a fresh comparison
//! before using a plan. A later transaction must recheck them under its lock.

use std::fmt;

const BLOB_MAX: usize = 4 * 1024 * 1024;
const DIFF_MAX: usize = 512 * 1024; // Existing core stdout budget.
const LINE_MAX: usize = 64 * 1024;
const LINES_MAX: usize = 100_000;
const EDITS_MAX: usize = 20_000;
const PATH_MAX: usize = 8192;
const PREVIEW_PAGE_MAX: usize = 200;
const DISPLAY_CHARS_MAX: usize = 240;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error { Stale, Unsupported, Limit, InvalidDiff, InvalidSelection, NoChange }

/// Stage = index -> worktree. Unstage = index -> HEAD (empty for unborn HEAD).
/// ReadOnly is an immutable commit comparison and can never yield a write plan.
/// Diff generation must use these ordered inputs, not reverse selected IDs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Intent { Stage, Unstage, ReadOnly }

/// Opaque repository/session snapshot identifiers supplied by the trusted core.
/// Path bytes are for identity only: this module never constructs a path.
#[derive(Clone, Eq, PartialEq)]
pub struct Binding {
    pub repository: String,
    pub snapshot: String,
    pub generation: u64,
    pub path_key: Vec<u8>,
    pub intent: Intent,
}

/// The caller must reject filters/conversions, conflicts, type changes,
/// unsupported attributes and untrusted worktrees before collecting raw bytes.
/// Absence is deliberately distinct from a present empty regular file.
#[derive(Clone, Eq, PartialEq)]
pub enum Blob {
    Missing,
    Regular { mode: u32, bytes: Vec<u8> },
}
impl Blob {
    fn bytes(&self) -> &[u8] {
        match self { Self::Missing => &[], Self::Regular { bytes, .. } => bytes }
    }
    fn mode(&self) -> Option<u32> {
        match self { Self::Missing => None, Self::Regular { mode, .. } => Some(*mode) }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Side { Remove, Add }

/// IDs are scoped to one immutable snapshot, not display or wrapped-line indices.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct EditId { pub hunk: u32, pub side: Side, pub ordinal: u32 }
#[derive(Clone, Copy, Debug)]
struct Edit { id: EditId, line: usize }
#[derive(Debug)]
struct Hunk { old_start: usize, old_end: usize, edits: Vec<Edit>, whitespace_only: bool }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LineEnding { Lf, CrLf, NoFinalNewline }
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DisplayKind { Text, Masked, NonUtf8 }

/// A presentation-only row. The side and original line number, not the
/// visible text, identify the source line. No raw bytes or patch are exposed.
#[derive(Clone, Eq, PartialEq)]
pub struct PreviewLine {
    pub id: EditId,
    pub source_line: u32,
    pub ending: LineEnding,
    pub kind: DisplayKind,
    pub display_text: Option<String>,
    pub truncated: bool,
    pub escaped_controls: bool,
    /// True only for equal-length paired hunks with equivalent bytes after
    /// ignoring ASCII whitespace. A view may hide these rows, but the
    /// selected IDs, raw patch, and underlying plan must not change.
    pub whitespace_only_hunk: bool,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PreviewPage {
    pub binding: Binding,
    pub offset: usize,
    pub next_offset: usize,
    pub total_edits: usize,
    pub lines: Vec<PreviewLine>,
}

/// A computed result is not permission to write or a reusable patch.
#[derive(Debug, Eq, PartialEq)]
pub struct Plan {
    pub binding: Binding,
    pub result: Blob,
}

pub struct Snapshot {
    binding: Binding,
    old: Blob,
    new: Blob,
    hunks: Vec<Hunk>,
    edits: usize,
    mask_all: bool,
}

// Error/debug output must not accidentally serialize source content, raw
// path bytes or display strings. Keep only shape, counts and nonsecret enums.
impl fmt::Debug for Binding {
    fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {
        f.debug_struct("Binding").field("generation",&self.generation).field("intent",&self.intent)
            .field("path_bytes",&self.path_key.len()).finish_non_exhaustive()
    }
}
impl fmt::Debug for Blob {
    fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {
        match self {
            Self::Missing=>f.write_str("Missing"),
            Self::Regular{mode,bytes}=>f.debug_struct("Regular").field("mode",mode)
                .field("byte_count",&bytes.len()).finish_non_exhaustive(),
        }
    }
}
impl fmt::Debug for Snapshot {
    fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {
        f.debug_struct("Snapshot").field("binding",&self.binding).field("old",&self.old)
            .field("new",&self.new).field("hunk_count",&self.hunks.len())
            .field("edit_count",&self.edits).finish_non_exhaustive()
    }
}
impl fmt::Debug for PreviewLine {
    fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {
        f.debug_struct("PreviewLine").field("id",&self.id).field("source_line",&self.source_line)
            .field("ending",&self.ending).field("kind",&self.kind).field("truncated",&self.truncated)
            .field("escaped_controls",&self.escaped_controls).field("whitespace_only_hunk",&self.whitespace_only_hunk)
            .finish_non_exhaustive()
    }
}

fn binding_valid(binding: &Binding) -> bool {
    let path = &binding.path_key;
    !binding.repository.is_empty() && binding.repository.len() <= PATH_MAX &&
    !binding.snapshot.is_empty() && binding.snapshot.len() <= PATH_MAX &&
    !path.is_empty() && path.len() <= PATH_MAX && !path.contains(&0) &&
    path.split(|b| *b == b'/').all(|p| !p.is_empty() && p != b"." && p != b"..")
}

fn lines(bytes: &[u8], limit: usize, max_lines: usize) -> Result<Vec<&[u8]>, Error> {
    if bytes.len() > limit { return Err(Error::Limit); }
    if bytes.contains(&0) { return Err(Error::Unsupported); }
    let mut out = Vec::new();
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        if line.len() > LINE_MAX + 1 || out.len() == max_lines { return Err(Error::Limit); }
        out.push(line);
    }
    Ok(out)
}

fn blob_lines(blob: &Blob) -> Result<Vec<&[u8]>, Error> {
    if let Some(mode) = blob.mode() {
        if !matches!(mode, 0o100644 | 0o100755) { return Err(Error::Unsupported); }
    }
    let result = lines(blob.bytes(), BLOB_MAX, LINES_MAX)?;
    if result.iter().any(|line| line.len() > LINE_MAX) { return Err(Error::Limit); }
    Ok(result)
}

fn number(bytes: &[u8]) -> Result<usize, Error> {
    if bytes.is_empty() || bytes.len() > 6 || !bytes.iter().all(u8::is_ascii_digit) {
        return Err(Error::InvalidDiff);
    }
    let mut n = 0usize;
    for b in bytes { n = n * 10 + usize::from(*b - b'0'); }
    if n > LINES_MAX { return Err(Error::Limit); }
    Ok(n)
}

fn range(token: &[u8], prefix: u8) -> Result<(usize, usize), Error> {
    if token.first() != Some(&prefix) { return Err(Error::InvalidDiff); }
    let mut items = token[1..].split(|b| *b == b',');
    let position = number(items.next().ok_or(Error::InvalidDiff)?)?;
    let count = match items.next() { Some(v) => number(v)?, None => 1 };
    if items.next().is_some() { return Err(Error::InvalidDiff); }
    let start = if count == 0 { position } else { position.checked_sub(1).ok_or(Error::InvalidDiff)? };
    Ok((start, count))
}

fn hunk_ranges(line: &[u8]) -> Result<((usize, usize), (usize, usize)), Error> {
    let body = line.strip_suffix(b"\n").ok_or(Error::InvalidDiff)?;
    let mut parts = body.splitn(5, |b| *b == b' ');
    if parts.next() != Some(&b"@@"[..]) { return Err(Error::InvalidDiff); }
    let lhs = range(parts.next().ok_or(Error::InvalidDiff)?, b'-')?;
    let rhs = range(parts.next().ok_or(Error::InvalidDiff)?, b'+')?;
    if parts.next() != Some(&b"@@"[..]) || (lhs.1 == 0 && rhs.1 == 0) {
        return Err(Error::InvalidDiff);
    }
    Ok((lhs, rhs))
}

fn contains_ascii_case(bytes: &[u8], needle: &[u8]) -> bool {
    bytes.windows(needle.len()).any(|w| w.eq_ignore_ascii_case(needle))
}
fn sensitive_line(bytes: &[u8]) -> bool {
    // Conservative hints, not a complete secret detector. Mask the complete
    // row before truncating; a secret beyond the display limit must not leak.
    if [b"password".as_slice(), b"passwd", b"secret", b"token", b"authorization",
        b"api_key", b"api-key", b"apikey", b"credential", b"private key",
        b"bearer ", b"https://", b"http://"].iter().any(|p|contains_ascii_case(bytes,p)) {
        return true;
    }
    // Catch a class of unlabeled tokens. Long ordinary identifiers can be
    // false positives; never claim that an unmasked row contains no secret.
    let mut run=0usize;
    let mut letters=false;
    let mut digits=false;
    for &byte in bytes {
        if byte.is_ascii_alphanumeric() || b"-_+/=".contains(&byte) {
            run+=1;
            letters|=byte.is_ascii_alphabetic();
            digits|=byte.is_ascii_digit();
            if run>=32 && letters && digits {return true;}
        } else {run=0;letters=false;digits=false;}
    }
    false
}
fn display_row(raw: &[u8], mask_all: bool, edit: &Edit, whitespace_only: bool) -> PreviewLine {
    let (body,ending)=if let Some(line)=raw.strip_suffix(b"\r\n") {(line,LineEnding::CrLf)}
        else if let Some(line)=raw.strip_suffix(b"\n") {(line,LineEnding::Lf)}
        else {(raw,LineEnding::NoFinalNewline)};
    let mut row=PreviewLine {id:edit.id,source_line:(edit.line+1) as u32,ending,kind:DisplayKind::Text,
        display_text:None,truncated:false,escaped_controls:false,whitespace_only_hunk:whitespace_only};
    if mask_all || sensitive_line(body) {row.kind=DisplayKind::Masked;return row;}
    let Ok(value)=std::str::from_utf8(body) else {row.kind=DisplayKind::NonUtf8;return row;};
    let mut shown=String::new();
    let mut chars=value.chars();
    for c in chars.by_ref().take(DISPLAY_CHARS_MAX) {
        if c=='\t' { shown.push_str("\\t");row.escaped_controls=true; }
        else if c.is_control()||matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200e}'|'\u{200f}') {
            shown.push('�');row.escaped_controls=true;
        } else {shown.push(c);}
    }
    row.truncated=chars.next().is_some();
    row.display_text=Some(shown);
    row
}
fn whitespace_equivalent(a: &[&[u8]], b: &[&[u8]]) -> bool {
    a.len()==b.len() && a.iter().zip(b).all(|(x,y)|
        x.iter().filter(|c|!c.is_ascii_whitespace()).eq(y.iter().filter(|c|!c.is_ascii_whitespace())))
}

/// Only the exact fixed-name, zero-context diff generated between two
/// materialized byte snapshots is accepted. Header paths are never used.
/// Git's exit status and attribute/filter/binary eligibility are caller gates.
impl Snapshot {
    pub fn parse(binding: Binding, old: Blob, new: Blob, diff: &[u8]) -> Result<Self, Error> {
        if !binding_valid(&binding) { return Err(Error::Unsupported); }
        if old == new { return Err(Error::NoChange); }
        if let (Some(a), Some(b)) = (old.mode(), new.mode()) {
            if a != b { return Err(Error::Unsupported); }
        }
        // Changes that only affect presence/mode, including empty-file creation,
        // cannot be selected by line. Never silently authorize whole-file writes.
        if old.bytes() == new.bytes() { return Err(Error::Unsupported); }
        let a = blob_lines(&old)?;
        let b = blob_lines(&new)?;
        let raw = lines(diff, DIFF_MAX, EDITS_MAX * 3 + 4)?;
        if raw.len() < 5 || raw[0] != b"diff --git a/old b/new\n" ||
            !raw[1].starts_with(b"index ") || !raw[1].ends_with(b"\n") ||
            raw[2] != b"--- a/old\n" || raw[3] != b"+++ b/new\n" {
            return Err(Error::InvalidDiff);
        }
        let mut ac = 0usize;
        let mut bc = 0usize;
        let mut i = 4usize;
        let mut hunks = Vec::new();
        let mut edit_count = 0usize;
        while i < raw.len() {
            let ((a0, an), (b0, bn)) = hunk_ranges(raw[i])?;
            i += 1;
            let ae = a0.checked_add(an).ok_or(Error::InvalidDiff)?;
            let be = b0.checked_add(bn).ok_or(Error::InvalidDiff)?;
            if a0 < ac || b0 < bc || ae > a.len() || be > b.len() || a[ac..a0] != b[bc..b0] {
                return Err(Error::InvalidDiff);
            }
            ac = a0;
            bc = b0;
            let mut edits = Vec::new();
            // Git zero-context text diff emits removals then additions. Reject
            // any unexpected ordering instead of assigning ambiguous line IDs.
            let mut added = false;
            while i < raw.len() && !raw[i].starts_with(b"@@ ") {
                let line = raw[i];
                i += 1;
                let mut content = line.get(1..).ok_or(Error::InvalidDiff)?;
                if !content.ends_with(b"\n") { return Err(Error::InvalidDiff); }
                if i < raw.len() && raw[i] == b"\\ No newline at end of file\n" {
                    content = &content[..content.len() - 1];
                    i += 1;
                }
                let (side, ordinal, pos) = match line.first() {
                    Some(b'-') if !added && ac < ae && a[ac] == content => {
                        let pos = ac; ac += 1; (Side::Remove, pos - a0, pos)
                    }
                    Some(b'+') if bc < be && b[bc] == content => {
                        added = true;
                        let pos = bc; bc += 1; (Side::Add, pos - b0, pos)
                    }
                    _ => return Err(Error::InvalidDiff),
                };
                edit_count += 1;
                if edit_count > EDITS_MAX { return Err(Error::Limit); }
                edits.push(Edit { id: EditId { hunk: hunks.len() as u32, side, ordinal: ordinal as u32 }, line: pos });
            }
            if ac != ae || bc != be || edits.is_empty() { return Err(Error::InvalidDiff); }
            hunks.push(Hunk { old_start: a0, old_end: ae, edits, whitespace_only: whitespace_equivalent(&a[a0..ae],&b[b0..be]) });
        }
        if hunks.is_empty() || a[ac..] != b[bc..] { return Err(Error::InvalidDiff); }
        // Private-key headers may be in an unchanged context or only one
        // version. Conservatively mask both sides for the entire snapshot.
        let mask_all=contains_ascii_case(old.bytes(),b"private key")||contains_ascii_case(new.bytes(),b"private key");
        Ok(Self { binding, old, new, hunks, edits: edit_count, mask_all })
    }

    pub fn edit_ids(&self) -> impl Iterator<Item = EditId> + '_ {
        self.hunks.iter().flat_map(|h| h.edits.iter().map(|e| e.id))
    }

    /// Page only validated edits. Preview order is stable and never changes
    /// merely because a UI hides whitespace-only hunks or masks content.
    /// This is not an authorization and does not re-read a live repository.
    pub fn preview(&self, binding: &Binding, offset: usize, limit: usize) -> Result<PreviewPage,Error> {
        if binding!=&self.binding {return Err(Error::Stale);}
        if limit==0||limit>PREVIEW_PAGE_MAX||offset>self.edits {return Err(Error::Limit);}
        let next_offset=(offset+limit).min(self.edits);
        let lines=self.render_range(offset,next_offset-offset)?;
        Ok(PreviewPage {binding:self.binding.clone(),offset,next_offset,total_edits:self.edits,lines})
    }

    fn render_range(&self,offset:usize,count:usize)->Result<Vec<PreviewLine>,Error>{
        let a=blob_lines(&self.old)?;let b=blob_lines(&self.new)?;
        Ok(self.hunks.iter().flat_map(|h|h.edits.iter().map(move|e|(h,e)))
            .skip(offset).take(count).map(|(h,e)| {
                let raw=match e.id.side {Side::Remove=>a[e.line],Side::Add=>b[e.line]};
                display_row(raw,self.mask_all,e,h.whitespace_only)
            }).collect())
    }
    /// Consume a read-only snapshot to materialize presentation rows only.
    /// This method is internal and never changes the IPC page limit; the raw
    /// blobs and their selection-capable state are dropped before caching.
    pub(crate) fn into_presentation(self)->Result<Vec<PreviewLine>,Error>{
        if self.binding.intent!=Intent::ReadOnly{return Err(Error::Unsupported);}
        self.render_range(0,self.edits)
    }

    /// Recheck the actual byte snapshots AND binding before combining lines.
    /// No caller-provided digest or display label stands in for raw equality.
    pub fn plan(&self, current_binding: &Binding, current_old: &Blob, current_new: &Blob,
        selected: &[EditId]) -> Result<Plan, Error> {
        if &self.binding != current_binding || &self.old != current_old || &self.new != current_new {
            return Err(Error::Stale);
        }
        if self.binding.intent == Intent::ReadOnly { return Err(Error::Unsupported); }
        if selected.is_empty() || selected.len() > self.edits { return Err(Error::InvalidSelection); }
        let mut chosen = selected.to_vec();
        chosen.sort_unstable();
        if chosen.windows(2).any(|pair| pair[0] == pair[1]) { return Err(Error::InvalidSelection); }
        let mut seen = 0usize;
        let a = blob_lines(&self.old)?;
        let b = blob_lines(&self.new)?;
        let mut cursor = 0usize;
        let mut out = Vec::new();
        for hunk in &self.hunks {
            for line in &a[cursor..hunk.old_start] { append(&mut out, line)?; }
            for edit in &hunk.edits {
                let selected = chosen.binary_search(&edit.id).is_ok();
                if selected { seen += 1; }
                match (edit.id.side, selected) {
                    (Side::Remove, false) => append(&mut out, a[edit.line])?,
                    (Side::Add, true) => append(&mut out, b[edit.line])?,
                    _ => {}
                }
            }
            cursor = hunk.old_end;
        }
        for line in &a[cursor..] { append(&mut out, line)?; }
        if seen != chosen.len() { return Err(Error::InvalidSelection); }
        if out.split_inclusive(|b| *b == b'\n').count() > LINES_MAX { return Err(Error::Limit); }
        let result = if seen == self.edits && self.new == Blob::Missing {
            if !out.is_empty() { return Err(Error::InvalidDiff); }
            Blob::Missing
        } else {
            let mode = self.old.mode().or(self.new.mode()).ok_or(Error::Unsupported)?;
            Blob::Regular { mode, bytes: out }
        };
        if result == self.old { return Err(Error::NoChange); }
        Ok(Plan { binding: self.binding.clone(), result })
    }
}

fn append(out: &mut Vec<u8>, line: &[u8]) -> Result<(), Error> {
    if out.last().is_some_and(|b| *b != b'\n') {
        // A selected EOF line cannot be concatenated to another line without
        // inventing a newline; require a different selection.
        return Err(Error::Unsupported);
    }
    if line.len() > BLOB_MAX.saturating_sub(out.len()) { return Err(Error::Limit); }
    out.extend_from_slice(line);
    Ok(())
}
