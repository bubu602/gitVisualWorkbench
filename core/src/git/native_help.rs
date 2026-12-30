//! Native concise usage only. Never run git help/man/browser, an alias,
//! arbitrary command/revision/options, or anything in a source repository.
use super::*;
use crate::pb::{NativeHelpQuery,NativeHelpResult,NativeHelpState};

const TOPICS:&[&str]=&["restore","status","log","diff","switch"];
fn exact_usage(raw:&[u8],topic:&str)->Option<String>{
    if raw.is_empty()||raw.len()>32*1024{return None;}
    let text=std::str::from_utf8(raw).ok()?;
    let mut lines=text.lines();
    let header=lines.next()?;
    let prefix=format!("usage: git {topic}");
    if !(header==prefix||header.strip_prefix(&prefix).is_some_and(|rest|rest.starts_with(' '))){return None;}
    let mut safe=Vec::new();
    for line in text.lines(){
        if line.len()>512||safe.len()>=400||!line.bytes().all(|b|b==b'\t'||(0x20..=0x7e).contains(&b)){return None;}
        // Static installed usage has no source path or config context. Keep
        // normal secret/control redaction as an independent presentation guard.
        safe.push(display(&line.replace('\t',"    "),512));
    }
    Some(safe.join("\n"))
}
impl Git{
    pub async fn native_help(&self,q:&NativeHelpQuery,cancel:Cancel)->Result<NativeHelpResult>{
        if !q.explicitly_read_builtin_usage||!TOPICS.contains(&q.topic.as_str()){return Err(invalid());}
        // An ambient TMPDIR inside a Git repository must not turn a read
        // into new source files. Only metadata checks of the actual temp
        // ancestry, never repository discovery or configuration reads.
        let temp=std::env::temp_dir().canonicalize().map_err(|_|unsupported())?;
        let exists=|path:&Path|->Result<bool>{match std::fs::symlink_metadata(path){Ok(_)=>Ok(true),Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(false),Err(_)=>Err(unsupported())}};
        for parent in temp.ancestors(){
            if exists(&parent.join(".git"))?||(exists(&parent.join("HEAD"))?&&exists(&parent.join("objects"))?&&exists(&parent.join("refs"))?){return Err(unsupported());}
        }
        let scratch=tempfile::Builder::new().prefix("gitdock-native-help-").tempdir_in(&temp).map_err(|_|failed())?;
        let path=scratch.path();if path.parent()!=Some(temp.as_path())||path.canonicalize().map_err(|_|failed())?!=path{return Err(unsupported());}
        let config=path.join("empty-global");
        std::fs::OpenOptions::new().write(true).create_new(true).open(&config).map_err(|_|failed())?;
        let absent=path.join("no-repository");
        let isolated=|args:&[String]|{
            let mut cmd=self.command(Some(path),args);
            cmd.env("GIT_DIR",&absent).env("GIT_CONFIG_GLOBAL",&config).env("HOME",path).env("USERPROFILE",path).env("XDG_CONFIG_HOME",path);
            cmd
        };
        let args=["--list-cmds=builtins".to_owned()];
        let (code,list,err)=self.run_child_diagnostic(isolated(&args),None,cancel.clone(),Duration::from_secs(8),true,None,16*1024,false).await?;
        if code!=Some(0)||!err.is_empty(){return Err(failed());}
        let listed=std::str::from_utf8(&list).map_err(|_|failed())?;
        let mut seen=HashSet::new();
        if listed.is_empty()||!listed.lines().all(|name|!name.is_empty()&&name.len()<=80&&name.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'-')&&seen.insert(name)){return Err(failed());}
        let mut out=NativeHelpResult{topic:q.topic.clone(),git_version:self.version.clone(),state:NativeHelpState::NativeHelpNotListed as i32,..Default::default()};
        if !seen.contains(q.topic.as_str()){return Ok(out);}
        out.builtin_listed=true;out.state=NativeHelpState::NativeHelpUsageUnavailable as i32;
        let args=[q.topic.clone(),"-h".into()];
        let (code,stdout,stderr)=self.run_child_diagnostic(isolated(&args),None,cancel.clone(),Duration::from_secs(8),true,None,32*1024,false).await?;
        if !matches!(code,Some(0|129)){return Ok(out);}
        // Git builtins use either stdout or stderr for usage, not an arbitrary
        // failure diagnostic or multiple output streams.
        let raw=if stderr.is_empty(){&stdout}else if stdout.is_empty(){&stderr}else{return Ok(out);};
        if let Some(usage)=exact_usage(raw,&q.topic){out.state=NativeHelpState::NativeHelpBuiltinUsageObserved as i32;out.usage=usage;}
        if absent.exists(){return Err(failed());}
        if *cancel.borrow(){return Err(canceled());}
        Ok(out)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn concise_usage_requires_exact_topic_and_rejects_diagnostics(){
        assert!(exact_usage(b"usage: git restore [<options>]\n\n    --staged\n","restore").is_some());
        for raw in [b"usage: git reset [<options>]\n".as_slice(),b"usage: git restore-other\n",b"fatal: repository missing\n",b"usage: git restore\n\x1b[31mhidden"]{assert!(exact_usage(raw,"restore").is_none());}
    }
}
