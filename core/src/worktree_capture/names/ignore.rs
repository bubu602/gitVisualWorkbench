//! Small, bounded, case-sensitive subset of Git ignore syntax. Apply rules
//! while walking from parent to child, so a negation is never allowed to
//! re-include something below an already excluded directory. No raw rule,
//! source name or matched path is put into an error message.
//!
//! Supported escapes quote the next byte, matching Git for spaces, `*`, `?`,
//! `\`, `#`, `!` and other literals. Unescaped character classes, dangling
//! backslashes and unescaped `**` outside a whole path segment still stop.
use super::*;

const MAX_RULE_BYTES: usize = 64 * 1024;
const MAX_RULES: usize = 512;
const MAX_STEPS: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Atom {
    Lit(u8),
    Star,
    Quest,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Token {
    Slash,
    Atom(Atom),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Part {
    DoubleStar,
    Glob(Vec<Atom>),
}

struct Rule {
    relative: usize,
    basename: bool,
    directory: bool,
    exclude: bool,
    parts: Vec<Part>,
}

fn escaped_at(line: &[u8], index: usize) -> bool {
    let mut slash = 0;
    let mut i = index;
    while i > 0 && line[i - 1] == b'\\' {
        slash += 1;
        i -= 1;
    }
    slash % 2 == 1
}

fn trim_trailing_spaces(mut line: &[u8]) -> &[u8] {
    while line.last() == Some(&b' ') && !escaped_at(line, line.len() - 1) {
        line = &line[..line.len() - 1];
    }
    line
}

fn decode(line: &[u8]) -> Result<Vec<Token>> {
    let mut tokens = Vec::with_capacity(line.len());
    let mut i = 0;
    while i < line.len() {
        match line[i] {
            b'\\' => {
                let next = *line.get(i + 1).ok_or_else(exclusions)?;
                if matches!(next, b'\r' | 0) { return Err(exclusions()); }
                tokens.push(Token::Atom(Atom::Lit(next)));
                i += 2;
            }
            b'/' => { tokens.push(Token::Slash); i += 1; }
            b'*' => { tokens.push(Token::Atom(Atom::Star)); i += 1; }
            b'?' => { tokens.push(Token::Atom(Atom::Quest)); i += 1; }
            b'[' | b']' | b'\r' | 0 => return Err(exclusions()),
            b => { tokens.push(Token::Atom(Atom::Lit(b))); i += 1; }
        }
    }
    Ok(tokens)
}

fn parts_from(tokens: &[Token]) -> Result<Vec<Part>> {
    let mut parts = Vec::new();
    let mut current = Vec::new();
    for token in tokens {
        match token {
            Token::Slash => {
                if current.is_empty() { return Err(exclusions()); }
                parts.push(finish_part(std::mem::take(&mut current))?);
            }
            Token::Atom(atom) => current.push(*atom),
        }
    }
    if current.is_empty() { return Err(exclusions()); }
    parts.push(finish_part(current)?);
    Ok(parts)
}

fn finish_part(atoms: Vec<Atom>) -> Result<Part> {
    if atoms == [Atom::Star, Atom::Star] { return Ok(Part::DoubleStar); }
    if atoms.windows(2).any(|pair| pair == [Atom::Star, Atom::Star]) {
        return Err(exclusions());
    }
    Ok(Part::Glob(atoms))
}

impl Rule {
    fn parse(mut line: &[u8], parent: &[u8]) -> Result<Option<Self>> {
        if line.starts_with(b"#") { return Ok(None); }
        line = trim_trailing_spaces(line);
        if line.is_empty() { return Ok(None); }
        let exclude = !line.starts_with(b"!");
        if !exclude { line = &line[1..]; }
        let mut tokens = decode(line)?;
        if tokens.is_empty() { return Err(exclusions()); }
        let directory = tokens.last() == Some(&Token::Slash);
        if directory { tokens.pop(); }
        if tokens.is_empty() { return Err(exclusions()); }
        // A leading slash anchors the rule; it still counts as a path separator
        // so `/dir` does not become a basename match in nested directories.
        let basename = !tokens.iter().any(|token| matches!(token, Token::Slash));
        let anchored = tokens.first() == Some(&Token::Slash);
        if anchored { tokens.remove(0); }
        if tokens.is_empty() { return Err(exclusions()); }
        let parts = parts_from(&tokens)?;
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

fn component(pattern: &[Atom], name: &[u8], remaining: &mut usize) -> Result<bool> {
    let (mut p, mut n) = (0, 0);
    let mut star = None;
    while n < name.len() {
        step(remaining)?;
        match pattern.get(p) {
            Some(Atom::Star) => { p += 1; star = Some((p, n)); }
            Some(Atom::Quest) => { p += 1; n += 1; }
            Some(Atom::Lit(b)) if *b == name[n] => { p += 1; n += 1; }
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
    Ok(pattern[p..].iter().all(|atom| matches!(atom, Atom::Star)))
}

fn part_matches(part: &Part, name: &[u8], remaining: &mut usize) -> Result<bool> {
    match part {
        Part::DoubleStar => Ok(true),
        Part::Glob(atoms) => component(atoms, name, remaining),
    }
}

fn path_matches(parts: &[Part], path: &[&[u8]], remaining: &mut usize) -> Result<bool> {
    let (mut p, mut n) = (0, 0);
    let mut double_star = None;
    while n < path.len() {
        step(remaining)?;
        if p < parts.len() && parts[p] == Part::DoubleStar {
            p += 1;
            if p == parts.len() { return Ok(true); } // trailing /** needs a descendant
            double_star = Some((p, n));
        } else if p < parts.len() && part_matches(&parts[p], path[n], remaining)? {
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

pub(crate) struct Rules {
    active: Vec<Rule>,
    bytes: usize,
    count: usize,
    remaining: usize,
}

impl Rules {
    pub(crate) fn new() -> Self {
        Self { active: Vec::new(), bytes: 0, count: 0, remaining: MAX_STEPS }
    }

    pub(crate) fn checkpoint(&self) -> usize { self.active.len() }
    pub(crate) fn leave(&mut self, offset: usize) { self.active.truncate(offset); }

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

    pub(crate) fn push(&mut self, data: &[u8], parent: &[u8]) -> Result<()> {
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

    pub(crate) fn ignored(&mut self, key: &[u8], directory: bool) -> Result<bool> {
        let path: Vec<_> = key.split(|b| *b == b'/').collect();
        let name = path.last().ok_or_else(exclusions)?;
        // Later rules in the same file, then deeper files, take priority.
        for rule in self.active.iter().rev() {
            step(&mut self.remaining)?;
            if rule.directory && !directory { continue; }
            let matched = if rule.basename {
                match &rule.parts[0] {
                    Part::DoubleStar => true,
                    Part::Glob(atoms) => component(atoms, name, &mut self.remaining)?,
                }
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
        for bad in [b"[a-z]".as_slice(), b"**x", b"a\0b", b"a//b", b"foo\\", b"\\", b"!", b"/",
            b"foo\\ bar\\", b"*[a]", b"a\rb"] {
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

    #[test]
    fn escaped_literals_trailing_spaces_and_negation() {
        let mut rules = Rules::new();
        rules.push(b"foo\\ bar\n\\*.txt\n\\?.x\nfoo\\\\bar\nliteral\\*star\nkeep\\ \ntrail   \n\\#secret\n\\!bang\n\\[ab\\]\n", b"").unwrap();
        assert!(rules.ignored(b"foo bar", false).unwrap());
        assert!(!rules.ignored(b"foobar", false).unwrap());
        assert!(rules.ignored(b"*.txt", false).unwrap());
        assert!(!rules.ignored(b"a.txt", false).unwrap());
        assert!(rules.ignored(b"?.x", false).unwrap());
        assert!(!rules.ignored(b"a.x", false).unwrap());
        assert!(rules.ignored(b"foo\\bar", false).unwrap());
        assert!(!rules.ignored(b"foobar", false).unwrap());
        assert!(rules.ignored(b"literal*star", false).unwrap());
        assert!(!rules.ignored(b"literalXstar", false).unwrap());
        assert!(rules.ignored(b"keep ", false).unwrap());
        assert!(!rules.ignored(b"keep", false).unwrap());
        assert!(rules.ignored(b"trail", false).unwrap());
        assert!(!rules.ignored(b"trail ", false).unwrap());
        assert!(rules.ignored(b"#secret", false).unwrap());
        assert!(rules.ignored(b"!bang", false).unwrap());
        assert!(rules.ignored(b"[ab]", false).unwrap());
        assert!(!rules.ignored(b"a", false).unwrap());
        rules.push(b"!keep\\ bar\n", b"").unwrap();
        rules.push(b"\\*.log\n!keep\\*.log\n", b"").unwrap();
        assert!(rules.ignored(b"*.log", false).unwrap());
        assert!(!rules.ignored(b"keep*.log", false).unwrap());
        let checkpoint = rules.checkpoint();
        rules.push(b"foo\\ bar\n!src/keep\\ bar\n", b"src").unwrap();
        assert!(rules.ignored(b"src/foo bar", false).unwrap());
        rules.leave(checkpoint);
        rules.push(b"\\*\\*\n", b"").unwrap();
        assert!(rules.ignored(b"**", false).unwrap());
        assert!(!rules.ignored(b"ab", false).unwrap());
        rules.push(b"foo/**/\\*.txt\n", b"").unwrap();
        assert!(rules.ignored(b"foo/*.txt", false).unwrap());
        assert!(rules.ignored(b"foo/a/*.txt", false).unwrap());
        assert!(!rules.ignored(b"foo/a/b.txt", false).unwrap());
        rules.push("中文\\ 名\n".as_bytes(), b"").unwrap();
        assert!(rules.ignored("中文 名".as_bytes(), false).unwrap());
        assert!(!rules.ignored("中文名".as_bytes(), false).unwrap());
        rules.push(b"my\\ dir/\n", b"").unwrap();
        assert!(rules.ignored(b"my dir", true).unwrap());
        assert!(!rules.ignored(b"my dir", false).unwrap());
        rules.push(b"/anchored\\ only\n", b"").unwrap();
        assert!(rules.ignored(b"anchored only", false).unwrap());
        assert!(!rules.ignored(b"sub/anchored only", false).unwrap());
    }
}
