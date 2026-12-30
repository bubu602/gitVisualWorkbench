use super::*;
use crate::pb::{EnvironmentQuery,EnvironmentResult,EnvironmentCapability};

const COMMANDS: &[(&str,&str)] = &[
    ("log","GD-001 / GD-060"),("status","GD-021"),("init","GD-012"),
    ("clone","GD-011"),("check-ref-format","GD-082"),("hash-object","GD-096"),
    ("verify-pack","GD-132"),("range-diff","GD-069"),("maintenance","GD-122"),
    ("worktree","GD-052"),("for-each-repo","GD-020"),("credential","GD-164"),
    ("lfs","GD-157"),("scalar","GD-019"),
];

fn build_fields(raw:&[u8],version:&str)->Option<String> {
    let text=std::str::from_utf8(raw).ok()?;
    let mut lines=text.lines();
    if lines.next()?!=version || text.len()>16384 {return None}
    let mut safe=vec![version.to_owned()];
    for l in lines {
        let Some((k,v))=l.split_once(": ") else { continue };
        // Only normalized fixed build metadata; hide paths and unknown arbitrary values.
        let enum_value=match k {
            "cpu"=>matches!(v,"x86_64"|"aarch64"|"arm64"|"i686"|"i386"|"arm"|"ppc64le"|"riscv64"),
            "sizeof-long"|"sizeof-size_t"=>matches!(v,"4"|"8"|"16"),
            "rust"|"gettext"=>matches!(v,"enabled"|"disabled"),
            "default-ref-format"=>matches!(v,"files"|"reftable"),
            "default-hash"=>matches!(v,"sha1"|"sha256"),
            "SHA-1"=>matches!(v,"SHA1_DC"|"SHA1_OPENSSL"|"SHA1_BLK"|"SHA1_APPLE"),
            "SHA-256"=>matches!(v,"SHA256_BLK"|"SHA256_OPENSSL"|"SHA256_NETTLE"|"SHA256_GCRYPT"),
            "feature"=>matches!(v,"fsmonitor--daemon"),
            _=>false
        };
        if enum_value {safe.push(format!("{k}: {v}"))}
        else {safe.push("[redacted build field]".to_owned())}
    }
    Some(safe.join("\n"))
}

impl Git {
    pub async fn environment(&self,q:&EnvironmentQuery,cancel:Cancel)->Result<EnvironmentResult> {
        let builtin=self.run(None,&["--list-cmds=builtins".into()],cancel.clone()).await?;
        let text=std::str::from_utf8(&builtin).map_err(|_|failed())?;
        if text.len()>16384 || !text.lines().all(|v| !v.is_empty()&&v.len()<=80&&v.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'-')) {return Err(failed())}
        let actual:std::collections::HashSet<&str>=text.lines().collect();
        if !actual.contains("log") || !actual.contains("status") {return Err(failed())}
        let capabilities=COMMANDS.iter().map(|(name,entry)|EnvironmentCapability{
            command:(*name).into(),entry:(*entry).into(),
            state:if actual.contains(name) {"builtin"} else {"unknown_external"}.into()
        }).collect();
        let mut result=EnvironmentResult{git_version:self.version.clone(),capabilities,..Default::default()};
        if q.build_options {
            // Fixed built-in only, never execute programs listed by Git config.
            let b=self.run(None,&["version".into(),"--build-options".into()],cancel).await?;
            result.redacted_build_output=build_fields(&b,&self.version).ok_or_else(failed)?;
            result.build_options_observed=true;
        }
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]fn redacts_unrecognized_and_path_fields(){
        let raw=b"git version 2.56.1\ncpu: x86_64\nshell-path: /home/secret/bin\nlib: TOKEN\nSHA-1: SHA1_DC\n";
        let r=build_fields(raw,"git version 2.56.1").unwrap();
        assert!(r.contains("cpu: x86_64")&&r.contains("SHA-1: SHA1_DC"));assert!(!r.contains("secret")&&!r.contains("TOKEN"));
        assert!(build_fields(raw,"git version 9.9").is_none());
    }
}
