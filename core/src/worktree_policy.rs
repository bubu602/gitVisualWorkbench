//! Conservative initial byte-preserving worktree policy, pure parsing only.
//! Not a file reader, Git config evaluator, snapshot, write authorization or
//! proof of effective source configuration. A future caller must establish
//! actual source config/attribute acquisition and permission/identity checks,
//! index membership, HEAD/index binding, file-mode policy and re-observation.
//! Never execute a filter to determine eligibility.

const MAX_RECORDS:usize=2048;
pub(crate) const MAX_CONFIG_BYTES:usize=64*1024;
pub(crate) const MAX_ATTR_BYTES:usize=64*1024;
pub(crate) const ATTRS:[&[u8];7]=[b"diff",b"filter",b"text",b"eol",b"working-tree-encoding",b"ident",b"crlf"];

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub(crate) enum PolicyError { Malformed, Limit, Unsupported }

/// Local-only explicit mode setting. Absent is not inferred from platform
/// defaults or ignored global/system settings.
#[derive(Clone,Copy,PartialEq,Eq)]
pub(crate) struct LocalPolicy {
    pub(crate) filemode:Option<bool>,
    pub(crate) allow_name_inventory: bool,
}

/// Interpret only NUL records from a *verified isolated* config observation
/// equivalent to `git config --local --no-includes --null --list`. This
/// intentionally rejects even a repeated identical autocrlf value, no explicit
/// false value, include/if directives, alternate attributes, and conversion
/// settings. It does not guess the effect of ignored user/system configs.
pub(crate) fn check_config(records:&[u8])->Result<LocalPolicy,PolicyError>{
    if records.len()>MAX_CONFIG_BYTES{return Err(PolicyError::Limit);}
    let body=records.strip_suffix(&[0]).ok_or(PolicyError::Malformed)?;
    let mut explicit_false=false;let mut filemode=None;
    let mut ignore_case_seen = false;
    let mut allow_name_inventory = true;
    for (i,rec) in body.split(|b|*b==0).enumerate(){
        if i>=MAX_RECORDS{return Err(PolicyError::Limit);}
        // Bare config key (implicit boolean) and unusual subsection syntax
        // are not in this deliberately narrow first policy.
        let split=rec.iter().position(|b|*b==b'\n').ok_or(PolicyError::Unsupported)?;
        let key=&rec[..split];let value=&rec[split+1..];
        if key.is_empty()||key.len()>1024||
            !key.iter().all(|b| b.is_ascii_alphanumeric()||matches!(*b,b'.'|b'-')){
            return Err(PolicyError::Unsupported);
        }
        let key=key.to_ascii_lowercase();
        // Name-only enumeration supports a narrower profile than comparison
        // of an already tracked file. Never silently bypass user exclusions.
        if matches!(key.as_slice(), b"core.excludesfile" | b"core.sparsecheckout" |
            b"core.sparsecheckoutcone" | b"core.precomposeunicode" | b"status.showuntrackedfiles") {
            allow_name_inventory = false;
        }
        if key==b"core.autocrlf"{
            if explicit_false||value!=b"false"{return Err(PolicyError::Unsupported);}
            explicit_false=true;
        }
        // Case-folding changes attribute matching, including whether a
        // path receives conversion rules. The isolated evaluator below the
        // policy selects the case-sensitive profile explicitly.
        if key == b"core.ignorecase" {
            if ignore_case_seen || value != b"false" {
                return Err(PolicyError::Unsupported);
            }
            ignore_case_seen = true;
        }
        if key==b"core.filemode"{
            let value=match value{b"true"=>true,b"false"=>false,_=>return Err(PolicyError::Unsupported)};
            if filemode.replace(value).is_some(){return Err(PolicyError::Unsupported);}
        }
        if matches!(key.as_slice(),b"core.attributesfile"|b"core.eol"|b"core.safecrlf"|
            b"extensions.worktreeconfig"|b"core.worktree")||key.starts_with(b"include.")||
            key.starts_with(b"includeif.")||key.starts_with(b"filter."){
            return Err(PolicyError::Unsupported);
        }
    }
    if !explicit_false{return Err(PolicyError::Unsupported);}
    Ok(LocalPolicy{filemode, allow_name_inventory: allow_name_inventory && ignore_case_seen})
}

/// Require the exact raw path and one distinct result for every requested
/// attribute. A missing/unknown value is never silently treated as default.
pub(crate) fn check_attributes(raw_key:&[u8],records:&[u8])->Result<(),PolicyError>{
    if records.len()>MAX_ATTR_BYTES||raw_key.len()>4096{return Err(PolicyError::Limit);}
    if raw_key.is_empty()||raw_key.contains(&0){return Err(PolicyError::Malformed);}
    let body=records.strip_suffix(&[0]).ok_or(PolicyError::Malformed)?;
    let mut parts=body.split(|b|*b==0);
    let mut seen=[false;ATTRS.len()];
    while let Some(path)=parts.next(){
        let attribute=parts.next().ok_or(PolicyError::Malformed)?;
        let value=parts.next().ok_or(PolicyError::Malformed)?;
        if path!=raw_key{return Err(PolicyError::Malformed);}
        let n=ATTRS.iter().position(|a|*a==attribute).ok_or(PolicyError::Malformed)?;
        if seen[n]{return Err(PolicyError::Malformed);}
        seen[n]=true;
        let supported=if attribute==b"diff"{value==b"set"||value==b"unspecified"}
            else{value==b"unspecified"};
        if !supported{return Err(PolicyError::Unsupported);}
    }
    if !seen.iter().all(|x|*x){return Err(PolicyError::Malformed);}
    Ok(())
}

/// Success is a candidate for raw-byte comparison *only if* the observation
/// evidence was independently established. Not connected to any IPC or write.
pub(crate) fn raw_candidate(raw_key:&[u8],config:&[u8],attrs:&[u8])->Result<(),PolicyError>{
    check_config(config)?;
    check_attributes(raw_key,attrs)
}

#[cfg(test)]
mod tests{
    use super::*;
    const KEY:&[u8]=b"nested/[literal] file.txt";
    const CONFIG:&[u8]=b"core.repositoryformatversion\n0\0core.autocrlf\nfalse\0";
    fn attrs(change:Option<(&[u8],&[u8])>)->Vec<u8>{
        let mut out=Vec::new();
        for k in ATTRS {
            let v=change.filter(|(name,_)|*name==k).map(|(_,v)|v).unwrap_or(b"unspecified");
            for part in [KEY,k,v]{out.extend_from_slice(part);out.push(0);}
        }
        out
    }
    #[test]
    fn explicit_defaults_and_exact_full_attribute_coverage(){
        let a=attrs(None);
        assert_eq!(raw_candidate(KEY,CONFIG,&a),Ok(()));
        assert_eq!(raw_candidate(KEY,CONFIG,&attrs(Some((b"diff",b"set")))),Ok(()));
        assert_eq!(raw_candidate(b"nested/other",CONFIG,&a),Err(PolicyError::Malformed));
        assert_eq!(raw_candidate(KEY,CONFIG,&a[..a.len()-1]),Err(PolicyError::Malformed));
        let mut duplicate=a.clone();duplicate.extend_from_slice(&a);
        assert_eq!(raw_candidate(KEY,CONFIG,&duplicate),Err(PolicyError::Malformed));
        let first_triplet=a.split(|b|*b==0).take(3).map(|p|p.len()+1).sum::<usize>();
        assert_eq!(raw_candidate(KEY,CONFIG,&a[..first_triplet]),Err(PolicyError::Malformed));
        for (attr,value) in [(b"diff".as_slice(),b"unset".as_slice()),(b"filter",b"fixture"),
            (b"text",b"set"),(b"eol",b"lf"),(b"ident",b"set"),(b"crlf",b"auto"),
            (b"working-tree-encoding",b"UTF-16LE")]{
            assert_eq!(raw_candidate(KEY,CONFIG,&attrs(Some((attr,value)))),Err(PolicyError::Unsupported));
        }
    }
    #[test]
    fn local_filemode_must_be_explicit_and_unambiguous(){
        assert!(check_config(CONFIG).ok().is_some_and(|p|p.filemode.is_none()));
        for pair in [ (b"true".as_slice(),true),(b"false".as_slice(),false) ]{
            let mut config=CONFIG.to_vec();config.extend_from_slice(b"core.filemode\n");
            config.extend_from_slice(pair.0);config.push(0);
            assert!(check_config(&config).ok().is_some_and(|p|p.filemode==Some(pair.1)));
        }
        for bad in [b"core.filemode\ntrue\0core.filemode\ntrue\0".as_slice(),
            b"core.filemode\nfalse\0core.filemode\ntrue\0",b"core.filemode\n1\0"]{
            let mut config=CONFIG.to_vec();config.extend_from_slice(bad);
            assert!(matches!(check_config(&config),Err(PolicyError::Unsupported)));
        }
    }
    #[test]
    fn name_inventory_requires_explicit_case_policy_and_no_exclusion_overrides() {
        assert!(!check_config(CONFIG).unwrap().allow_name_inventory);
        let config = [CONFIG, b"core.ignorecase\nfalse\0"].concat();
        assert!(check_config(&config).unwrap().allow_name_inventory);
        for key in ["core.excludesfile", "core.sparsecheckout", "core.precomposeunicode",
                    "status.showuntrackedfiles"] {
            let mut changed = config.clone();
            changed.extend_from_slice(format!("{key}\nvalue\0").as_bytes());
            assert!(!check_config(&changed).unwrap().allow_name_inventory);
        }
    }
    #[test]
    fn attribute_matching_requires_case_sensitive_config() {
        let mut config = CONFIG.to_vec();
        config.extend_from_slice(b"core.ignorecase\nfalse\0");
        assert!(check_config(&config).is_ok());
        for setting in [
            b"core.ignorecase\ntrue\0".as_slice(),
            b"CORE.IGNORECASE\n1\0",
            b"core.ignorecase\nyes\0",
            b"core.ignorecase\0",
            b"core.ignorecase\nfalse\0core.ignorecase\nfalse\0",
        ] {
            let mut config = CONFIG.to_vec();
            config.extend_from_slice(setting);
            assert!(matches!(check_config(&config), Err(PolicyError::Unsupported)));
        }
    }

    #[test]
    fn rejects_ambiguous_or_transforming_config_and_bounds(){
        let a=attrs(None);
        for bad in [b"core.autocrlf\ntrue\0".as_slice(),b"core.autocrlf\ninput\0",
            b"core.autocrlf\nfalse\0core.autocrlf\nfalse\0",
            b"core.repositoryformatversion\n0\0",b"core.autocrlf\0",
            b"core.autocrlf\nfalse\ntrue\0"]{
            assert_eq!(raw_candidate(KEY,bad,&a),Err(PolicyError::Unsupported));
        }
        for bad in [b"include.path\nfixture\0".as_slice(),b"includeif.gitdir.fixture.path\nx\0",
            b"extensions.worktreeconfig\ntrue\0",b"filter.fixture.clean\nunused\0",
            b"core.attributesfile\nfixture\0",b"core.eol\nlf\0",b"core.safecrlf\nwarn\0",
            b"core.worktree\nfixture\0"]{
            let mut c=CONFIG.to_vec();c.extend_from_slice(bad);
            assert_eq!(raw_candidate(KEY,&c,&a),Err(PolicyError::Unsupported));
        }
        assert_eq!(raw_candidate(KEY,&vec![1;MAX_CONFIG_BYTES+1],&a),Err(PolicyError::Limit));
        assert_eq!(raw_candidate(KEY,CONFIG,&vec![1;MAX_ATTR_BYTES+1]),Err(PolicyError::Limit));
    }
}
