//! Parse complete, bounded results from private-index `ls-files` queries.
//! Both exact-key and inventory queries use `--stage --debug --sparse -z`.
//! Require the recognized version-sensitive debug grammar and a successful
//! command. The callers verify their private and source index observations.
//! Candidate headers carry neither filesystem authority nor write permission.

use crate::backup_manifest::{validate_path, Platform};
use std::collections::BTreeMap;

pub(crate) const MAX_OUTPUT: usize = 16 * 1024;
pub(crate) const MAX_INVENTORY_OUTPUT: usize = 512 * 1024;
const MAX_INVENTORY_RECORDS: usize = 4_096;
const MAX_KEY: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MemberError { Missing, Malformed, Unsupported, Limit }

/// Deliberately contains no source path or bytes.
pub(crate) struct Member {
    pub(crate) mode: u32,
    pub(crate) oid: Vec<u8>,
}

fn decimal(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.len() <= 20 && bytes.iter().all(u8::is_ascii_digit)
}
fn pair(line: &[u8], prefix: &[u8], separator: &[u8]) -> bool {
    let Some(body) = line.strip_prefix(prefix) else { return false; };
    let Some(i) = body.windows(separator.len()).position(|w| w == separator) else { return false; };
    decimal(&body[..i]) && decimal(&body[i + separator.len()..])
}

struct IndexRecord<'a> {
    key: &'a [u8],
    mode: u32,
    oid: &'a [u8],
    stage: u8,
    flags: &'a [u8],
}

fn index_record(output: &[u8], oid_len: usize) -> Result<(IndexRecord<'_>, &[u8]), MemberError> {
    if !matches!(oid_len, 40 | 64) {
        return Err(MemberError::Malformed);
    }
    let end = output.iter().position(|b| *b == 0).ok_or(MemberError::Malformed)?;
    let record = &output[..end];
    let tab = record.iter().position(|b| *b == b'\t').ok_or(MemberError::Malformed)?;
    let key = &record[tab + 1..];
    let mut fields = record[..tab].split(|b| *b == b' ');
    let mode = match fields.next() {
        Some(b"100644") => 0o100644,
        Some(b"100755") => 0o100755,
        Some(b"120000") => 0o120000,
        Some(b"160000") => 0o160000,
        Some(b"040000") => 0o040000,
        _ => return Err(MemberError::Unsupported),
    };
    let oid = fields.next().ok_or(MemberError::Malformed)?;
    if oid.len() != oid_len || !oid.iter().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b)) ||
        oid.iter().all(|b| *b == b'0') {
        return Err(MemberError::Malformed);
    }
    let stage = match fields.next() {
        Some([stage @ b'0'..=b'3']) => *stage - b'0',
        _ => return Err(MemberError::Unsupported),
    };
    if fields.next().is_some() {
        return Err(MemberError::Malformed);
    }

    // NUL terminates the raw path. The five newline-terminated debug lines
    // that follow are required even when an entry cannot become a candidate.
    let mut lines = output[end + 1..].splitn(6, |b| *b == b'\n');
    for (prefix, separator) in [
        (b"  ctime: ".as_slice(), b":".as_slice()),
        (b"  mtime: ", b":"),
        (b"  dev: ", b"\tino: "),
        (b"  uid: ", b"\tgid: "),
    ] {
        if !pair(lines.next().ok_or(MemberError::Malformed)?, prefix, separator) {
            return Err(MemberError::Malformed);
        }
    }
    let flags_line = lines.next().ok_or(MemberError::Malformed)?;
    let body = flags_line.strip_prefix(b"  size: ").ok_or(MemberError::Malformed)?;
    let separator = b"\tflags: ";
    let i = body.windows(separator.len()).position(|w| w == separator).ok_or(MemberError::Malformed)?;
    if !decimal(&body[..i]) {
        return Err(MemberError::Malformed);
    }
    let flags = &body[i + separator.len()..];
    if flags.is_empty() || flags.len() > 8 ||
        !flags.iter().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b)) {
        return Err(MemberError::Unsupported);
    }
    let rest = lines.next().ok_or(MemberError::Malformed)?;
    Ok((IndexRecord { key, mode, oid, stage, flags }, rest))
}

impl IndexRecord<'_> {
    fn regular_candidate(&self) -> bool {
        matches!(self.mode, 0o100644 | 0o100755) && self.stage == 0 && self.flags == b"0"
    }

    fn member(&self) -> Member {
        Member { mode: self.mode, oid: self.oid.to_vec() }
    }
}

pub(crate) fn exact_member(key: &[u8], oid_len: usize, output: &[u8]) -> Result<Member, MemberError> {
    if key.len() > MAX_KEY || output.len() > MAX_OUTPUT {
        return Err(MemberError::Limit);
    }
    if key.is_empty() || key.contains(&0) ||
        key.split(|b| *b == b'/').any(|c| c.is_empty() || c == b"." || c == b"..") ||
        !matches!(oid_len, 40 | 64) {
        return Err(MemberError::Malformed);
    }
    if output.is_empty() {
        return Err(MemberError::Missing);
    }
    let (record, remaining) = index_record(output, oid_len)?;
    if record.key != key || !record.regular_candidate() {
        return Err(MemberError::Unsupported);
    }
    if !remaining.is_empty() {
        return Err(MemberError::Malformed);
    }
    Ok(record.member())
}

/// Exact logical record readback of all unselected entries, including native
/// stat/debug flags, in order. Only a single ordinary selected stage-0 record
/// is elided. The caller compares complete before/after private index views.
pub(crate) fn other_records(mut output:&[u8],key:&[u8],oid_len:usize)->Result<Vec<Vec<u8>>,MemberError>{
    if output.len()>MAX_INVENTORY_OUTPUT||key.is_empty(){return Err(MemberError::Limit);}
    let mut others=Vec::new();let mut selected=false;let mut count=0;
    while !output.is_empty(){
        count+=1;if count>MAX_INVENTORY_RECORDS{return Err(MemberError::Limit);}
        let(record,rest)=index_record(output,oid_len)?;
        let size=output.len()-rest.len();
        if record.key==key{
            if selected||!record.regular_candidate(){return Err(MemberError::Unsupported);}selected=true;
        }else{others.push(output[..size].to_vec());}
        output=rest;
    }
    if !selected{return Err(MemberError::Missing);}
    Ok(others)
}

/// Only for a private whole-conflict candidate: exact native stat/debug
/// records outside the selected path, plus a conservative ordinary index
/// flag profile. Missing selected entries after explicit deletion are valid
/// and the caller compares the complete stage catalog separately.
pub(crate) fn conflict_other_records(mut output:&[u8],key:&[u8],oid_len:usize)->Result<Vec<Vec<u8>>,MemberError>{
    if output.len()>MAX_INVENTORY_OUTPUT||key.is_empty(){return Err(MemberError::Limit);}
    let mut others=Vec::new();let mut count=0;
    while !output.is_empty(){
        count+=1;if count>MAX_INVENTORY_RECORDS{return Err(MemberError::Limit);}
        let(record,rest)=index_record(output,oid_len)?;
        let size=output.len()-rest.len();
        let flag=match record.stage{0=>b"0".as_slice(),1=>b"1000",2=>b"2000",3=>b"3000",_=>return Err(MemberError::Unsupported)};
        if record.flags!=flag||record.mode==0o040000{return Err(MemberError::Unsupported);}
        if record.key!=key{others.push(output[..size].to_vec());}
        output=rest;
    }
    Ok(others)
}

/// A raw key and index header from a verified private index. The caller must
/// still verify its exact membership, blob and worktree policy before use.
pub(crate) struct TrackedCandidate {
    pub(crate) key: Vec<u8>,
    pub(crate) member: Member,
}

/// Metadata only. A group with no stage zero must not be turned into a
/// candidate by choosing "ours" or "theirs", even for a one-sided conflict.
pub(crate) struct Exception {
    pub(crate) key: Vec<u8>,
    pub(crate) kind: crate::pb::IndexExceptionKind,
    pub(crate) stages: Vec<(u8, Member)>,
}

#[derive(Default)]
pub(crate) struct Inventory {
    pub(crate) candidates: Vec<TrackedCandidate>,
    pub(crate) excluded: u32,
    pub(crate) exceptions: Vec<Exception>,
}

pub(crate) fn tracked_candidates(
    mut output: &[u8],
    oid_len: usize,
    platform: Platform,
) -> Result<Inventory, MemberError> {
    use crate::pb::IndexExceptionKind::*;
    if output.len() > MAX_INVENTORY_OUTPUT {
        return Err(MemberError::Limit);
    }
    if !matches!(oid_len, 40 | 64) {
        return Err(MemberError::Malformed);
    }
    let mut groups = BTreeMap::new();
    for _ in 0..MAX_INVENTORY_RECORDS {
        if output.is_empty() {
            break;
        }
        let (record, remaining) = index_record(output, oid_len)?;
        output = remaining;
        if record.key.is_empty() {
            return Err(MemberError::Malformed);
        }
        if record.key.len() > MAX_KEY {
            return Err(MemberError::Limit);
        }
        let bit = 1u8 << record.stage;
        let (seen, records) = groups.entry(record.key).or_insert_with(|| (0u8, Vec::new()));
        // It is unsafe to pick a regular entry from an ambiguous key.
        // Conflict groups contain only distinct nonzero stages.
        if *seen & bit != 0 || (*seen != 0 && (*seen & 1 != 0 || bit == 1)) {
            return Err(MemberError::Malformed);
        }
        *seen |= bit;
        records.push(record);
    }
    if !output.is_empty() {
        return Err(MemberError::Limit);
    }
    let mut inventory = Inventory::default();
    for (key, (_, mut records)) in groups {
        if std::str::from_utf8(key).is_err() || validate_path(key, platform).is_err() ||
            records.iter().any(|record| record.mode == 0o040000) {
            inventory.excluded += 1;
            continue;
        }
        let entry = &records[0];
        if entry.regular_candidate() {
            inventory.candidates.push(TrackedCandidate { key: key.to_vec(), member: entry.member() });
            continue;
        }
        inventory.excluded += 1;
        let kind = match (entry.stage, entry.mode, entry.flags) {
            (1..=3, _, _) => IndexConflict,
            (_, 0o120000, _) => IndexSymlink,
            (_, 0o160000, _) => IndexSubmodule,
            (_, _, b"20004000") => IndexIntentToAdd,
            (_, _, b"40004000") => IndexSkipWorktree,
            (_, _, b"8000") => IndexAssumeUnchanged,
            _ => IndexOtherFlags,
        };
        records.sort_unstable_by_key(|record| record.stage);
        inventory.exceptions.push(Exception {
            key: key.to_vec(), kind,
            stages: records.iter().map(|record| (record.stage, record.member())).collect(),
        });
    }
    Ok(inventory)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(key: &[u8], oid_len: usize, mode: &str, stage: u8, flags: &str) -> Vec<u8> {
        let mut out = format!("{mode} {} {stage}\t", "a".repeat(oid_len)).into_bytes();
        out.extend_from_slice(key);
        out.push(0);
        out.extend_from_slice(format!(
            "  ctime: 123:0\n  mtime: 456:1\n  dev: 1\tino: 2\n  uid: 0\tgid: 0\n  size: 0\tflags: {flags}\n"
        ).as_bytes());
        out
    }

    #[test]
    fn raw_key_regular_stage_zero_and_full_object_format() {
        let key = b"nested/[literal]\tline\n\xff";
        for len in [40, 64] {
            for (mode, expected) in [("100644", 0o100644), ("100755", 0o100755)] {
                let r = record(key, len, mode, 0, "0");
                let m = exact_member(key, len, &r).unwrap();
                assert_eq!(m.mode, expected);
                assert_eq!(m.oid, vec![b'a'; len]);
                assert!(matches!(exact_member(key, if len == 40 {64} else {40}, &r), Err(MemberError::Malformed)));
                assert!(matches!(exact_member(b"nested", len, &r), Err(MemberError::Unsupported)));
            }
        }
    }

    #[test]
    fn inventory_filters_non_candidates_and_rejects_ambiguous_frames() {
        for oid_len in [40, 64] {
            let normal = record(b"nested/tab\tline\nfile", oid_len, "100644", 0, "0");
            let flagged = record(b"intent", oid_len, "100644", 0, "20004000");
            let sparse = record(b"sparse/", oid_len, "040000", 0, "40004000");
            let symlink = record(b"symlink", oid_len, "120000", 0, "0");
            let conflict1 = record(b"conflict", oid_len, "100644", 1, "1000");
            let conflict2 = record(b"conflict", oid_len, "100644", 2, "2000");
            let invalid_key = record(b"nested/../escape", oid_len, "100644", 0, "0");
            let output = [normal.as_slice(), &flagged, &sparse, &symlink, &conflict1,
                &conflict2, &invalid_key].concat();
            let inventory = tracked_candidates(&output, oid_len, Platform::Unix).unwrap();
            let entries = inventory.candidates;
            assert_eq!(inventory.excluded, 5);
            let exceptions = inventory.exceptions;
            use crate::pb::IndexExceptionKind::*;
            assert_eq!(exceptions.len(), 3);
            assert_eq!(exceptions[0].kind, IndexConflict);
            assert_eq!(exceptions[0].key, b"conflict");
            assert_eq!(exceptions[0].stages.iter().map(|(stage, _)| *stage).collect::<Vec<_>>(), [1, 2]);
            assert_eq!(exceptions[1].kind, IndexIntentToAdd);
            assert_eq!(exceptions[2].kind, IndexSymlink);
            assert_eq!(entries.len(), 1);
            assert_eq!(entries[0].key, b"nested/tab\tline\nfile");
            assert_eq!(entries[0].member.oid.len(), oid_len);
            for malformed in [
                [normal.as_slice(), &normal].concat(),
                [record(b"conflict", oid_len, "100644", 0, "0"), conflict1].concat(),
                output[..output.len() - 1].to_vec(),
            ] {
                assert!(tracked_candidates(&malformed, oid_len, Platform::Unix).is_err());
            }
        }
        assert!(matches!(
            tracked_candidates(&vec![0; MAX_INVENTORY_OUTPUT + 1], 40, Platform::Unix),
            Err(MemberError::Limit)
        ));
    }

    #[test]
    fn rejects_missing_flags_conflicts_modes_and_ambiguous_output() {
        let key = b"file";
        let good = record(key, 40, "100644", 0, "0");
        assert!(matches!(exact_member(key, 40, b""), Err(MemberError::Missing)));
        for flags in ["8000", "40004000", "20004000", "1", "00", "unknown", ""] {
            assert!(matches!(exact_member(key, 40, &record(key, 40, "100644", 0, flags)), Err(MemberError::Unsupported)));
        }
        for mode in ["040000", "120000", "160000", "100664"] {
            assert!(matches!(exact_member(key, 40, &record(key, 40, mode, 0, "0")), Err(MemberError::Unsupported)));
        }
        for stage in [1, 2, 3] {
            assert!(matches!(exact_member(key, 40, &record(key, 40, "100644", stage, "0")), Err(MemberError::Unsupported)));
        }
        for i in 0..good.len() {
            assert!(exact_member(key, 40, &good[..i]).is_err());
        }
        let mut duplicate = good.clone();
        duplicate.extend_from_slice(&good);
        assert!(exact_member(key, 40, &duplicate).is_err());
        let mut zero = good.clone();
        zero[7..47].fill(b'0');
        assert!(exact_member(key, 40, &zero).is_err());
        let mut malformed = good.clone();
        let n = malformed.iter().position(|b| *b == 0).unwrap();
        malformed[n+1] = b'x';
        assert!(exact_member(key, 40, &malformed).is_err());
        assert!(matches!(exact_member(key, 40, &vec![0; MAX_OUTPUT + 1]), Err(MemberError::Limit)));
    }
}
