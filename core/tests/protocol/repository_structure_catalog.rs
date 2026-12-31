//! Developer-side core IPC regression, never a GUI/installed/formal claim.
//! The large native fixture runs only on Linux; both supported object formats
//! use actual registered worktrees, not manufactured porcelain or mock replies.
use super::*;
use gitdock_core::pb::{RepositoryStructureQuery,WorktreeListQuery,WorktreeList,WorktreeInfo};

#[derive(Clone,PartialEq,prost::Message)]
struct LegacyListQuery{#[prost(string,tag="1")] tree_id:String}
#[derive(Clone,PartialEq,prost::Message)]
struct LegacyListResult{
    #[prost(string,tag="1")] tree_id:String,
    #[prost(message,repeated,tag="2")] entries:Vec<WorktreeInfo>,
    #[prost(uint32,tag="3")] total:u32,
    #[prost(bool,tag="4")] truncated:bool,
}
#[derive(Clone,PartialEq,prost::Message)]
struct LegacyStructureQuery{
    #[prost(string,tag="1")] tree_id:String,
    #[prost(bool,tag="2")] include_worktrees:bool,
    #[prost(bytes="vec",tag="3")] selected_path_key:Vec<u8>,
    #[prost(bool,tag="4")] trust_selected:bool,
    #[prost(bool,tag="5")] capture_probe_receipt:bool,
}
#[test]
fn related_catalog_default_wire_keeps_exact_legacy_shape(){
    let old=LegacyListQuery{tree_id:"fixture-tree".into()};
    let v=WorktreeListQuery{tree_id:old.tree_id.clone(),..Default::default()};
    assert_eq!(old.encode_to_vec(),v.encode_to_vec());
    assert_eq!(WorktreeListQuery::decode(old.encode_to_vec().as_slice()).unwrap(),v);
    let old=LegacyListResult{tree_id:"fixture-tree".into(),entries:vec![WorktreeInfo{path_key:b"/fixture".to_vec(),..Default::default()}],total:1,truncated:false};
    let v=WorktreeList{tree_id:old.tree_id.clone(),entries:old.entries.clone(),total:old.total,truncated:old.truncated,..Default::default()};
    assert_eq!(old.encode_to_vec(),v.encode_to_vec());
    assert_eq!(WorktreeList::decode(old.encode_to_vec().as_slice()).unwrap(),v);
    let old=LegacyStructureQuery{tree_id:"fixture-tree".into(),include_worktrees:true,selected_path_key:b"/fixture".to_vec(),trust_selected:true,capture_probe_receipt:true};
    let v=RepositoryStructureQuery{tree_id:old.tree_id.clone(),include_worktrees:old.include_worktrees,selected_path_key:old.selected_path_key.clone(),trust_selected:old.trust_selected,capture_probe_receipt:old.capture_probe_receipt,..Default::default()};
    assert_eq!(old.encode_to_vec(),v.encode_to_vec());
    assert_eq!(RepositoryStructureQuery::decode(old.encode_to_vec().as_slice()).unwrap(),v);
}
#[cfg(target_os="linux")]
mod actual{
    use super::*;
    use std::{collections::{BTreeMap,BTreeSet},fs,os::unix::{ffi::OsStrExt,fs::PermissionsExt}};
    const PAGE:u32=200;
    const LINKED:usize=201;
    #[derive(Debug,PartialEq,Eq)]
    enum Entry{Dir(u32),File(u32,Vec<u8>),Link(u32,PathBuf)}
    fn seal(root:&Path)->BTreeMap<PathBuf,Entry>{
        fn walk(root:&Path,p:&Path,out:&mut BTreeMap<PathBuf,Entry>){
            let meta=fs::symlink_metadata(p).unwrap();let mode=meta.permissions().mode();
            let entry=if meta.file_type().is_symlink(){Entry::Link(mode,fs::read_link(p).unwrap())}
                else if meta.is_dir(){Entry::Dir(mode)}
                else{assert!(meta.is_file());Entry::File(mode,fs::read(p).unwrap())};
            assert!(out.insert(p.strip_prefix(root).unwrap().to_path_buf(),entry).is_none());
            if meta.is_dir(){for item in fs::read_dir(p).unwrap(){walk(root,&item.unwrap().path(),out);}}
        }
        let mut out=BTreeMap::new();walk(root,root,&mut out);out
    }
    fn actual_list(dir:&Path)->Vec<Vec<u8>>{
        let raw=git(dir,&["worktree","list","--porcelain","-z"]);
        assert!(raw.ends_with(b"\0\0"));
        let mut keys=Vec::new();
        for record in raw[..raw.len()-1].split(|b|*b==0){
            if let Some(key)=record.strip_prefix(b"worktree "){assert!(!key.is_empty());keys.push(key.to_vec());}
        }
        assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(),keys.len());keys
    }
    fn list(c:&mut Client,q:WorktreeListQuery)->WorktreeList{
        let Reply::WorktreeList(v)=c.call(Action::WorktreeList(q))else{panic!("actual related worktree catalog")};v
    }
    fn structure(c:&mut Client,q:RepositoryStructureQuery)->gitdock_core::pb::RepositoryStructure{
        let Reply::RepositoryStructure(v)=c.call(Action::RepositoryStructure(q))else{panic!("selected actual catalog structure")};v
    }
    fn fail(c:&mut Client,q:Action,code:ErrorCode){
        assert!(matches!(c.call(q),Reply::Failure(f) if f.code==code as i32));
    }
    fn first(tree:&str)->WorktreeListQuery{
        WorktreeListQuery{tree_id:tree.into(),capture_catalog:true,..Default::default()}
    }
    fn next(tree:&str,snapshot:&[u8],offset:u32)->WorktreeListQuery{
        WorktreeListQuery{tree_id:tree.into(),capture_catalog:true,catalog_snapshot:snapshot.to_vec(),page_offset:offset}
    }
    fn path(dir:&Path,args:&[&str])->PathBuf{
        let raw=git(dir,args);PathBuf::from(std::str::from_utf8(raw.strip_suffix(b"\n").unwrap_or(&raw)).unwrap())
    }
    #[test]
    fn related_catalog_actual_paging_and_later_selection_stale_trust_both_formats(){
        for fmt in ["sha1","sha256"]{
            let main=workspace_fixture(fmt);let repo=main.path();let linked_home=TempDir::new().unwrap();
            // All real registrations, with actual independent indexes. Keep
            // the native page limit at 200. No user or external repository.
            fs::write(repo.join("source"),b"base\n").unwrap();git(repo,&["add","source"]);git(repo,&["commit","-qm","base"]);
            for i in 0..LINKED{
                let dest=linked_home.path().join(format!("catalog-{i:04}"));
                git(repo,&["worktree","add","-q","--detach",dest.to_str().unwrap(),"HEAD"]);
            }
            let unregistered=linked_home.path().join("not-registered");fs::create_dir(&unregistered).unwrap();
            fs::write(repo.join("source"),b"staged\n").unwrap();git(repo,&["add","source"]);
            fs::write(repo.join("source"),b"unstaged\n").unwrap();fs::write(repo.join("untracked"),b"fixture\n").unwrap();
            let before=seal(repo);let linked_before=seal(linked_home.path());
            let native=actual_list(repo);assert_eq!(native.len(),LINKED+1);
            let root=repo.canonicalize().unwrap();let key=root.as_os_str().as_bytes();
            let mut ordered=native.clone();ordered.sort_by(|a,b|(a.as_slice()!=key,a).cmp(&(b.as_slice()!=key,b)));
            let mut c=Client::new();c.hello();
            let Reply::Repository(opened)=c.open(repo,true)else{panic!("actual open")};
            let tree=&opened.tree_id;
            // Default old query returns exactly the native-order first page and
            // no new wire fields, even when the actual catalogue exceeds 200.
            let legacy=list(&mut c,WorktreeListQuery{tree_id:tree.clone(),..Default::default()});
            assert_eq!(legacy.entries.iter().map(|e|e.path_key.clone()).collect::<Vec<_>>(),native[..PAGE as usize]);
            assert_eq!(legacy.total,LINKED as u32+1);assert!(legacy.truncated&&legacy.catalog_snapshot.is_empty()&&legacy.page_offset==0);
            assert_eq!(LegacyListResult::decode(legacy.encode_to_vec().as_slice()).unwrap().encode_to_vec(),legacy.encode_to_vec());
            let page1=list(&mut c,first(tree));
            assert_eq!(page1.tree_id,*tree);assert_eq!(page1.entries.len(),PAGE as usize);
            assert_eq!(page1.total,legacy.total);assert!(page1.truncated);assert_eq!(page1.page_offset,0);
            assert_eq!(page1.catalog_snapshot.len(),32);
            let token=page1.catalog_snapshot.clone();
            let page2=list(&mut c,next(tree,&token,PAGE));
            assert_eq!((page2.total,page2.page_offset,page2.truncated),(legacy.total,PAGE,false));
            assert_eq!(page2.catalog_snapshot,token);
            assert_eq!(page2.entries.len(),LINKED+1-PAGE as usize);
            let seen=page1.entries.iter().chain(&page2.entries).map(|e|e.path_key.clone()).collect::<Vec<_>>();
            assert_eq!(seen,ordered);assert_eq!(seen.iter().collect::<BTreeSet<_>>().len(),LINKED+1);
            assert_eq!(list(&mut c,next(tree,&token,PAGE)),page2);
            let mut malformed=next(tree,&token,u32::MAX);fail(&mut c,Action::WorktreeList(malformed.clone()),ErrorCode::InvalidRequest);
            malformed.page_offset=PAGE+1;fail(&mut c,Action::WorktreeList(malformed.clone()),ErrorCode::InvalidRequest);
            malformed.page_offset=PAGE*2;fail(&mut c,Action::WorktreeList(malformed.clone()),ErrorCode::InvalidRequest);
            malformed.page_offset=PAGE;malformed.catalog_snapshot.clear();fail(&mut c,Action::WorktreeList(malformed.clone()),ErrorCode::InvalidRequest);
            malformed.catalog_snapshot=vec![1;31];fail(&mut c,Action::WorktreeList(malformed.clone()),ErrorCode::InvalidRequest);
            malformed.catalog_snapshot=token.clone();malformed.capture_catalog=false;fail(&mut c,Action::WorktreeList(malformed.clone()),ErrorCode::InvalidRequest);
            let mut stale=next(tree,&token,PAGE);stale.tree_id.push_str("-stale");fail(&mut c,Action::WorktreeList(stale),ErrorCode::StaleContext);
            let mut wrong=next(tree,&token,PAGE);wrong.catalog_snapshot[0]^=1;fail(&mut c,Action::WorktreeList(wrong),ErrorCode::StaleContext);
            // First structure result binds the same native catalog snapshot.
            let q=RepositoryStructureQuery{tree_id:tree.clone(),include_worktrees:true,capture_associated_catalog:true,..Default::default()};
            let initial=structure(&mut c,q.clone());assert_eq!(initial.associated.as_ref(),Some(&page1));
            let selected=page2.entries.last().unwrap();let key=selected.path_key.clone();
            let dest=PathBuf::from(std::str::from_utf8(&key).unwrap());
            assert!(selected.detached&&!selected.prunable&&dest.join(".git").is_file());
            assert!(!page1.entries.iter().any(|e|e.path_key==key));
            let mut choose=q.clone();choose.selected_path_key=key.clone();choose.associated_catalog_snapshot=token.clone();
            fail(&mut c,Action::RepositoryStructure(choose.clone()),ErrorCode::InvalidRequest); // fresh explicit trust is still mandatory
            choose.trust_selected=true;choose.associated_catalog_snapshot.clear();
            fail(&mut c,Action::RepositoryStructure(choose.clone()),ErrorCode::InvalidRequest);
            choose.associated_catalog_snapshot=token.clone();
            let mut old=choose.clone();old.capture_associated_catalog=false;old.associated_catalog_snapshot.clear();
            old.selected_path_key=native.last().unwrap().clone(); // actually outside the legacy native-order page
            fail(&mut c,Action::RepositoryStructure(old),ErrorCode::StaleContext); // no broader legacy authority
            let mut other=choose.clone();other.selected_path_key=unregistered.as_os_str().as_bytes().to_vec();
            fail(&mut c,Action::RepositoryStructure(other),ErrorCode::StaleContext); // never probe unregistered input
            let actual=structure(&mut c,choose.clone());
            assert_eq!(actual.selected_path_key,key);assert_eq!(actual.associated.as_ref(),Some(&page1));
            assert_ne!(actual.observed_tree_id,opened.tree_id);assert_eq!(PathBuf::from(&actual.root),dest.canonicalize().unwrap());
            assert_eq!(PathBuf::from(&actual.git_dir),path(&dest,&["rev-parse","--absolute-git-dir"]).canonicalize().unwrap());
            assert_eq!(PathBuf::from(&actual.index_path),path(&dest,&["rev-parse","--path-format=absolute","--git-path","index"]));
            assert_ne!(actual.index_path,initial.index_path);assert!(Path::new(&actual.index_path).is_file());assert!(Path::new(&initial.index_path).is_file());
            assert_eq!(actual.common_dir,initial.common_dir);assert_eq!(actual.object_dir,initial.object_dir);assert_eq!(actual.ref_storage,initial.ref_storage);
            assert!(matches!(c.call(Action::History(History{tree_id:tree.clone(),scope:String::new(),offset:0,limit:10,index_id:0})),Reply::History(_)));
            // Same snapshot may not cross even another actual current worktree.
            let mut other_client=Client::new();other_client.hello();
            let Reply::Repository(other_repo)=other_client.open(&dest,true)else{panic!("actual linked open")};
            assert_ne!(other_repo.tree_id,*tree);
            fail(&mut other_client,Action::WorktreeList(next(&other_repo.tree_id,&token,PAGE)),ErrorCode::StaleContext);
            other_client.close_cleanly();
            assert_eq!(seal(repo),before);assert_eq!(seal(linked_home.path()),linked_before);
            // The harness alone modifies a real later-page registration lock.
            // The native total remains unchanged; old snapshot MUST become stale
            // even though the first 200 opted-in records are otherwise unmodified.
            git(repo,&["worktree","lock","--reason","actual fixture registration change",dest.to_str().unwrap()]);
            let changed_before=seal(repo);let changed_linked=seal(linked_home.path());
            fail(&mut c,Action::WorktreeList(next(tree,&token,PAGE)),ErrorCode::StaleContext);
            fail(&mut c,Action::RepositoryStructure(choose.clone()),ErrorCode::StaleContext);
            let refreshed=list(&mut c,first(tree));assert_eq!(refreshed.total,page1.total);
            assert_eq!(refreshed.entries,page1.entries);assert_ne!(refreshed.catalog_snapshot,token);
            let tail=list(&mut c,next(tree,&refreshed.catalog_snapshot,PAGE));
            assert!(tail.entries.iter().any(|e|e.path_key==key&&e.locked));
            assert_eq!(seal(repo),changed_before);assert_eq!(seal(linked_home.path()),changed_linked);
            git(repo,&["worktree","unlock",dest.to_str().unwrap()]);
            // A new exact raw observation can equal initial again. This is
            // observation identity, not proof against transient external ABA.
            assert_eq!(list(&mut c,first(tree)),page1);
            assert_eq!(seal(repo),before);assert_eq!(seal(linked_home.path()),linked_before);

            // The harness now advances its own current raw ref without
            // changing the commit, then advances the commit. A previously
            // opened scope must not receive a new token for the changed HEAD.
            // Two actual long branch names share their entire 256-char
            // display prefix: exact raw branch comparison matters.
            let prefix=format!("{}/{}/{}","a".repeat(120),"b".repeat(120),"c".repeat(30));
            let long_a=format!("{prefix}-one");let long_b=format!("{prefix}-two");
            git(repo,&["switch","-q","-c",&long_a]);
            let branch_a_before=seal(repo);
            fail(&mut c,Action::WorktreeList(first(tree)),ErrorCode::StaleContext);
            fail(&mut c,Action::RepositoryStructure(q.clone()),ErrorCode::StaleContext);
            let legacy_a=list(&mut c,WorktreeListQuery{tree_id:tree.clone(),..Default::default()});
            let current_a=legacy_a.entries.iter().find(|entry|entry.current_path).unwrap();
            assert_eq!(current_a.head_oid,opened.head_oid);
            assert!(legacy_a.catalog_snapshot.is_empty());assert_eq!(seal(repo),branch_a_before);
            let Reply::Repository(opened_a)=c.open(repo,true)else{panic!("actual fresh branch A open")};
            let fresh_a=list(&mut c,first(&opened_a.tree_id));
            assert_ne!(fresh_a.catalog_snapshot,token);

            git(repo,&["switch","-q","-c",&long_b]);
            let branch_b_before=seal(repo);
            assert_eq!(git(repo,&["symbolic-ref","HEAD"]),format!("refs/heads/{long_b}\n").into_bytes());
            fail(&mut c,Action::WorktreeList(first(&opened_a.tree_id)),ErrorCode::StaleContext);
            let legacy_b=list(&mut c,WorktreeListQuery{tree_id:opened_a.tree_id.clone(),..Default::default()});
            let current_b=legacy_b.entries.iter().find(|entry|entry.current_path).unwrap();
            assert_eq!(current_b.head_oid,opened_a.head_oid);
            assert_eq!(current_b.branch,current_a.branch); // identical lossy labels, different actual raw refs
            assert_eq!(seal(repo),branch_b_before);
            let Reply::Repository(opened_b)=c.open(repo,true)else{panic!("actual fresh branch B open")};
            let fresh_b=list(&mut c,first(&opened_b.tree_id));assert_ne!(fresh_b.catalog_snapshot,fresh_a.catalog_snapshot);

            git(repo,&["commit","--allow-empty","-qm","actual changed current HEAD"]);
            let head_before=seal(repo);
            fail(&mut c,Action::WorktreeList(first(&opened_b.tree_id)),ErrorCode::StaleContext);
            fail(&mut c,Action::RepositoryStructure(RepositoryStructureQuery{
                tree_id:opened_b.tree_id.clone(),include_worktrees:true,capture_associated_catalog:true,..Default::default()
            }),ErrorCode::StaleContext);
            let legacy_head=list(&mut c,WorktreeListQuery{tree_id:opened_b.tree_id.clone(),..Default::default()});
            let current_head=legacy_head.entries.iter().find(|entry|entry.current_path).unwrap();
            assert_ne!(current_head.head_oid,opened_b.head_oid);assert_eq!(current_head.branch,opened_b.head_ref);
            assert!(legacy_head.catalog_snapshot.is_empty());assert_eq!(seal(repo),head_before);
            let Reply::Repository(new_opened)=c.open(repo,true)else{panic!("actual updated HEAD open")};
            let latest=list(&mut c,first(&new_opened.tree_id));assert_ne!(latest.catalog_snapshot,fresh_b.catalog_snapshot);
            c.close_cleanly();assert_eq!(seal(repo),head_before);assert_eq!(seal(linked_home.path()),linked_before);
        }
    }

    #[test]
    fn related_catalog_actual_unborn_and_unobservable_bare_scope_both_formats(){
        for format in ["sha1","sha256"]{
            let unborn=workspace_fixture(format);let before=seal(unborn.path());let mut c=Client::new();c.hello();
            let Reply::Repository(repo)=c.open(unborn.path(),true)else{panic!("actual unborn open")};
            assert!(repo.head_oid.is_empty()&&!repo.head_ref.is_empty()&&!repo.bare);
            let page=list(&mut c,first(&repo.tree_id));
            assert_eq!((page.total,page.page_offset,page.truncated),(1,0,false));assert_eq!(page.catalog_snapshot.len(),32);
            assert!(page.entries[0].current_path&&page.entries[0].unborn&&!page.entries[0].detached&&!page.entries[0].bare);
            let v=structure(&mut c,RepositoryStructureQuery{tree_id:repo.tree_id,include_worktrees:true,capture_associated_catalog:true,..Default::default()});
            assert_eq!(v.associated,Some(page));c.close_cleanly();assert_eq!(seal(unborn.path()),before);
            let bare=TempDir::new().unwrap();
            git(bare.path(),&["init","-q","--template=","--bare","-b","main",&format!("--object-format={format}")]);
            let before=seal(bare.path());let mut c=Client::new();c.hello();
            let Reply::Repository(repo)=c.open(bare.path(),true)else{panic!("actual bare open")};
            assert!(repo.bare);
            let legacy=list(&mut c,WorktreeListQuery{tree_id:repo.tree_id.clone(),..Default::default()});
            assert_eq!(legacy.entries.len(),1);assert!(legacy.entries[0].bare&&legacy.catalog_snapshot.is_empty());
            // Bare porcelain row lacks HEAD/ref evidence, no opt-in snapshot.
            // Ordinary structure still reads actual bare info with association
            // unavailable rather than presenting a guessed catalog token.
            fail(&mut c,Action::WorktreeList(first(&repo.tree_id)),ErrorCode::Unsupported);
            let v=structure(&mut c,RepositoryStructureQuery{tree_id:repo.tree_id,include_worktrees:true,capture_associated_catalog:true,..Default::default()});
            assert!(v.bare&&v.associated.is_none());c.close_cleanly();assert_eq!(seal(bare.path()),before);
        }
    }
}
