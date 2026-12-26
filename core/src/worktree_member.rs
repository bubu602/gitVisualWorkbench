//! Narrow index-member candidate parser, not an index reader or authorization.
//! Accept only the complete successful bounded response of an isolated
//! `git --literal-pathspecs ls-files --stage --debug --sparse -z -- <key>`
//! query over a verified private index copy. The debug grammar is explicitly
//! version-sensitive: reject any unrecognized output. Do not run against the
//! source index, infer effective attributes, or use this as write permission.

pub(crate) const MAX_OUTPUT: usize = 16 * 1024;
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

pub(crate) fn exact_member(key: &[u8], oid_len: usize, output: &[u8]) -> Result<Member, MemberError> {
    if key.len() > MAX_KEY || output.len() > MAX_OUTPUT { return Err(MemberError::Limit); }
    if key.is_empty() || key.contains(&0) ||
        key.split(|b| *b == b'/').any(|c| c.is_empty() || c == b"." || c == b"..") ||
        !matches!(oid_len, 40 | 64) { return Err(MemberError::Malformed); }
    if output.is_empty() { return Err(MemberError::Missing); }
    let end = output.iter().position(|b| *b == 0).ok_or(MemberError::Malformed)?;
    let record = &output[..end];
    let tab = record.iter().position(|b| *b == b'\t').ok_or(MemberError::Malformed)?;
    if &record[tab + 1..] != key { return Err(MemberError::Unsupported); }
    let mut fields = record[..tab].split(|b| *b == b' ');
    let mode = match fields.next() {
        Some(b"100644") => 0o100644,
        Some(b"100755") => 0o100755,
        _ => return Err(MemberError::Unsupported),
    };
    let oid = fields.next().ok_or(MemberError::Malformed)?;
    if oid.len() != oid_len || !oid.iter().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b)) ||
        oid.iter().all(|b| *b == b'0') { return Err(MemberError::Malformed); }
    if fields.next() != Some(b"0".as_slice()) { return Err(MemberError::Unsupported); }
    if fields.next().is_some() { return Err(MemberError::Malformed); }

    // The raw path ends at NUL, so path Tabs/newlines cannot spoof the
    // following five debug lines. Require all five and nothing else.
    let mut lines = output[end + 1..].split(|b| *b == b'\n');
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
    if !decimal(&body[..i]) { return Err(MemberError::Malformed); }
    // Reject ALL nonzero flags, including intent-to-add, skip-worktree,
    // assume-unchanged and unknown future flags. Never infer ITA from empty
    // blob IDs or stat metadata, since actual tracked empty files are valid.
    if &body[i + separator.len()..] != b"0" { return Err(MemberError::Unsupported); }
    if lines.next() != Some(b"".as_slice()) || lines.next().is_some() { return Err(MemberError::Malformed); }
    Ok(Member { mode, oid: oid.to_vec() })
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
