//! Commit preparation is strictly a bounded metadata review. The message is
//! neither persisted nor echoed; no write/commit plan or authority is issued.
use crate::git::failure;
use crate::pb::{CommitReview,CommitReviewIssue,CommitReviewIssueKind as Kind,ErrorCode,Failure,StagedChangeKind,StagedList};
use sha2::{Digest,Sha256};

type Result<T> = std::result::Result<T,Failure>;
const MSG_MAX:usize=4096;

pub(crate) fn validate_message(message:&str)->Result<()> {
    if message.trim().is_empty() || message.len()>MSG_MAX ||
       message.chars().any(|c| (c.is_control() && !matches!(c,'\n'|'\t')) ||
          matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')) {
        return Err(failure(ErrorCode::InvalidRequest,"提交草稿内容为空、包含不安全控制字符或超过 4096 UTF-8 字节"));
    }
    Ok(())
}

// Only a heuristic about paths that will be present in the new index. No
// blob content is read or claimed safe. Raw bytes keep identity exact even
// when display paths have been escaped/masked. Lowercase only ASCII bytes.
fn sensitive_name(path:&[u8])->bool {
    let lower=path.to_ascii_lowercase();
    let segments:Vec<&[u8]>=lower.split(|&b|b==b'/').collect();
    let Some(name)=segments.last().copied() else{return false};
    segments.iter().any(|p|matches!(*p,b".ssh"|b".aws"|b"secrets")) ||
        matches!(name,b".env"|b".netrc"|b".npmrc"|b"credentials"|b"credentials.json"|b"id_rsa"|b"id_ed25519"|b"id_ecdsa"|b"id_dsa") ||
        [b".env.".as_slice(),b"secrets.",b"secret."].iter().any(|prefix|name.starts_with(prefix)) ||
        [b".pem".as_slice(),b".key",b".p12",b".pfx",b".jks",b".kdbx"].iter().any(|suffix|name.ends_with(suffix))
}

pub(crate) fn review(list:&StagedList,message:&str,sequence:bool)->Result<CommitReview>{
    validate_message(message)?;
    if list.files.len()>1000 {return Err(failure(ErrorCode::ResourceLimit,"暂存文件数超过复核预算"));}
    let mut issues=Vec::new();
    let mut note=|kind:Kind,file_index:u32|issues.push(CommitReviewIssue{kind:kind as i32,file_index});
    if list.files.is_empty(){note(Kind::CommitReviewEmpty,0);}
    if sequence{note(Kind::CommitReviewSequence,0);}
    for (i,file) in list.files.iter().enumerate(){
        let row=(i+1) as u32;
        if file.kind==StagedChangeKind::StagedUnmerged as i32 {note(Kind::CommitReviewConflict,row);}
        if file.new_mode!=0 && !matches!(file.new_mode,0o100644|0o100755){note(Kind::CommitReviewSpecialMode,row);}
        if file.new_mode!=0 && sensitive_name(&file.path_key){note(Kind::CommitReviewSensitiveName,row);}
    }
    let mut d=Sha256::new();d.update(b"gitdock:commit-review-only:v1\0");d.update([u8::from(sequence)]);
    for value in [list.tree_id.as_bytes(),list.snapshot_id.as_bytes(),list.head_oid.as_bytes(),message.as_bytes()]{
        d.update((value.len() as u64).to_be_bytes());d.update(value);
    }
    Ok(CommitReview{tree_id:list.tree_id.clone(),staged_snapshot_id:list.snapshot_id.clone(),head_oid:list.head_oid.clone(),
        file_count:list.files.len() as u32,first_commit:list.head_oid.is_empty(),issues,draft_digest:format!("{:x}",d.finalize())})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sensitive_path_hint_is_conservative_and_does_not_parse_display_labels(){
        for name in [b"src/.ENV.local".as_slice(),b".ssh/id_rsa",b"k/KEY.PEM",b".aws/config",b"secrets/value",b"credentials.json"]{
            assert!(sensitive_name(name));
        }
        for name in [b"README.md".as_slice(),b"secrets-guide.md",b".envish",b"public.key.txt",b"a/id_rsa.pub"]{
            assert!(!sensitive_name(name));
        }
    }
    #[test]
    fn draft_input_limits_do_not_strip_or_echo(){
        assert!(validate_message("first commit\n\n正文\tline").is_ok());
        for value in [""," \n","x\0y","x\r","x\u{202e}"] {assert!(validate_message(value).is_err());}
        assert!(validate_message(&"a".repeat(MSG_MAX)).is_ok());
        assert!(validate_message(&"a".repeat(MSG_MAX+1)).is_err());
    }
}
