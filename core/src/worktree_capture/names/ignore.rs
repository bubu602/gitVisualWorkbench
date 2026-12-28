//! Small, bounded, case-sensitive subset of Git ignore syntax. Apply rules
//! while walking from parent to child, so a negation is never allowed to
//! re-include something below an already excluded directory. No raw rule,
//! source name or matched path is put into an error message.
use super::*;

const MAX_RULE_BYTES: usize = 64 * 1024;
const MAX_RULES: usize = 512;
const MAX_STEPS: usize = 8 * 1024 * 1024;

struct Rule {
    relative: usize,
    basename: bool,
    directory: bool,
    exclude: bool,
    parts: Vec<Vec<u8>>,
}

impl Rule {
    fn parse(mut line: &[u8], parent: &[u8]) -> Result<Option<Self>> {
        if line.starts_with(b"#") { return Ok(None); }
        while let Some(trimmed) = line.strip_suffix(b" ") { line = trimmed; }
        if line.is_empty() { return Ok(None); }
        let exclude = !line.starts_with(b"!");
        if !exclude { line = &line[1..]; }
        if line.starts_with(b"\\#") || line.starts_with(b"\\!") { line = &line[1..]; }
        // Unsupported escaping or bracket syntax must not be approximated
        // with a literal or accidentally allow an ignored name through.
        if line.iter().any(|b| matches!(*b, b'\\' | b'[' | b']' | b'\r' | 0)) {
            return Err(exclusions());
        }
        let directory = line.ends_with(b"/");
        if directory { line = &line[..line.len() - 1]; }
        let basename = !line.contains(&b'/');
        if let Some(anchored) = line.strip_prefix(b"/") { line = anchored; }
        let mut parts = Vec::new();
        for part in line.split(|byte| *byte == b'/') {
            if part.is_empty() || (part != b"**" && part.windows(2).any(|w| w == b"**")) {
                return Err(exclusions());
            }
            if part == b"**" && parts.last().is_some_and(|p: &Vec<u8>| p == b"**") {
                return Err(exclusions());
            }
            parts.push(part.to_vec());
        }
        Ok(Some(Self {
            relative: if parent.is_empty() { 0 } else { parent.split(|b| *b == b'/').count() },
            basename, directory, exclude, parts,
        }))
    }
}

fn step(remaining: &mut usize) -> Result<()> {
    *remaining = remaining.checked_sub(1).ok_or_else(limited)?;
    Ok(())
}

fn component(pattern: &[u8], name: &[u8], remaining: &mut usize) -> Result<bool> {
    let (mut p, mut n) = (0, 0);
    let mut star = None;
    while n < name.len() {
        step(remaining)?;
        match pattern.get(p) {
            Some(b'*') => { p += 1; star = Some((p, n)); }
            Some(b) if *b == b'?' || *b == name[n] => { p += 1; n += 1; }
            _ => match star {
                Some((after, start)) => {
                    p = after;
                    n = start + 1;
                    star = Some((after, n));
                }
                None => return Ok(false),
            },
        }
    }
    Ok(pattern[p..].is_empty() || &pattern[p..] == b"*")
}

fn path_matches(parts: &[Vec<u8>], path: &[&[u8]], remaining: &mut usize) -> Result<bool> {
    let (mut p, mut n) = (0, 0);
    let mut double_star = None;
    while n < path.len() {
        step(remaining)?;
        if p < parts.len() && parts[p] == b"**" {
            p += 1;
            if p == parts.len() { return Ok(true); } // trailing /** needs a descendant
            double_star = Some((p, n));
        } else if p < parts.len() && component(&parts[p], path[n], remaining)? {
            p += 1;
            n += 1;
        } else if let Some((after, start)) = double_star {
            p = after;
            n = start + 1;
            double_star = Some((after, n));
        } else {
            return Ok(false);
        }
    }
    Ok(p == parts.len())
}

pub(super) struct Rules {
    active: Vec<Rule>,
    bytes: usize,
    count: usize,
    remaining: usize,
}

impl Rules {
    pub(super) fn new() -> Self {
        Self { active: Vec::new(), bytes: 0, count: 0, remaining: MAX_STEPS }
    }

    pub(super) fn checkpoint(&self) -> usize { self.active.len() }
    pub(super) fn leave(&mut self, offset: usize) { self.active.truncate(offset); }

    pub(super) fn capture(&mut self, reader: &Reader, key: &[u8], parent: &[u8],
        cancel: &Cancel) -> Result<ObservationSeal> {
        let source = reader.capture_with_limit(key, (MAX_RULE_BYTES - self.bytes) as u64, cancel)?;
        if let Body::Regular { bytes, .. } = &source.body {
            self.push(bytes, parent)?;
        } else if key != b"info/exclude" {
            return Err(stale());
        }
        Ok(source.seal())
    }

    fn push(&mut self, data: &[u8], parent: &[u8]) -> Result<()> {
        self.bytes += data.len();
        if self.bytes > MAX_RULE_BYTES { return Err(limited()); }
        if data.contains(&0) { return Err(exclusions()); }
        let data = data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data);
        for raw in data.split(|byte| *byte == b'\n') {
            if raw.len() > 4096 { return Err(limited()); }
            if let Some(rule) = Rule::parse(raw.strip_suffix(b"\r").unwrap_or(raw), parent)? {
                self.count += 1;
                if self.count > MAX_RULES { return Err(limited()); }
                self.active.push(rule);
            }
        }
        Ok(())
    }

    pub(super) fn ignored(&mut self, key: &[u8], directory: bool) -> Result<bool> {
        let path: Vec<_> = key.split(|b| *b == b'/').collect();
        let name = path.last().ok_or_else(exclusions)?;
        // Later rules in the same file, then deeper files, take priority.
        for rule in self.active.iter().rev() {
            step(&mut self.remaining)?;
            if rule.directory && !directory { continue; }
            let matched = if rule.basename {
                component(&rule.parts[0], name, &mut self.remaining)?
            } else {
                let relative = path.get(rule.relative..).ok_or_else(stale)?;
                path_matches(&rule.parts, relative, &mut self.remaining)?
            };
            if matched { return Ok(rule.exclude); }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_limits_unsupported_syntax_and_priority() {
        for bad in [b"[a-z]".as_slice(), b"**x", b"a\0b", b"a//b", b"foo\\ ", b"!", b"/"] {
            assert!(matches!(Rules::new().push(bad, b""), Err(e) if e.code == ErrorCode::Unsupported as i32));
        }
        for bad in [b"rule\n".repeat(MAX_RULES + 1), vec![b'#'; MAX_RULE_BYTES + 1]] {
            assert!(matches!(Rules::new().push(&bad, b""), Err(e) if e.code == ErrorCode::ResourceLimit as i32));
        }
        let mut rules = Rules::new();
        rules.push(b"\xef\xbb\xbf*.tmp   \r\n!visible.tmp\nfoo/**/a?b\n/dir/\n", b"").unwrap();
        assert!(rules.ignored(b"dir", true).unwrap());
        assert!(!rules.ignored(b"dir", false).unwrap());
        assert!(!rules.ignored(b"sub/dir", true).unwrap());
        assert!(rules.ignored(b"foo/axb", false).unwrap());
        assert!(rules.ignored(b"foo/s/t/a-b", false).unwrap());
        assert!(!rules.ignored(b"foo/s/t/a/b", false).unwrap());
        assert!(!rules.ignored(b"foo/visible.tmp", false).unwrap());
        let checkpoint = rules.checkpoint();
        rules.push(b"/visible.tmp\n", b"foo").unwrap();
        assert!(rules.ignored(b"foo/visible.tmp", false).unwrap());
        assert!(!rules.ignored(b"foo/nested/visible.tmp", false).unwrap());
        rules.leave(checkpoint);
        assert!(!rules.ignored(b"foo/visible.tmp", false).unwrap());
        rules.remaining = 1;
        assert!(matches!(rules.ignored(b"foo/visible.tmp", false), Err(e) if e.code == ErrorCode::ResourceLimit as i32));
    }
}
