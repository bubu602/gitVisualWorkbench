use super::*;
use gitdock_core::pb::{MaintenanceRegistrationQuery,MaintenanceRegistrationOperation as O,MaintenanceRegistrationClass as C};

#[test]
fn maintenance_registration_native_direct_preview_duplicate_cancel_and_scope_both_formats(){
    for format in ["sha1","sha256"] {
        let d=workspace_fixture(format);let p=d.path();let canonical=p.canonicalize().unwrap();let path=canonical.to_str().unwrap();
        let other=TempDir::new().unwrap();let secret=other.path().join("unselected-private-value");
        git(p,&["config","--add","maintenance.repo",secret.to_str().unwrap()]);
        git(p,&["config","--add","maintenance.repo","relative"]);
        git(p,&["config","--add","maintenance.repo",""]);
        let before=snapshot(p);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(p,true)else{panic!("open")};
        let q=MaintenanceRegistrationQuery{tree_id:repo.tree_id,selected_root:repo.root,operation:O::MaintRegRegister as i32,explicitly_read_local_scope:true};
        assert_eq!(q.selected_root,path);
        let read=|c:&mut Client,q:MaintenanceRegistrationQuery|{let reply=c.call(Action::MaintenanceRegistration(q));let Reply::MaintenanceRegistration(v)=reply else{panic!("registration: {reply:?}")};assert!(v.rechecked&&!v.execution_allowed);v};
        let draft=read(&mut c,q.clone());assert_eq!(draft.disposition,"local_add_preview");assert_eq!((draft.exact_current_count,draft.exact_planned_count),(0,1));
        assert_eq!(draft.rows.iter().map(|r|r.classification).collect::<Vec<_>>(),vec![C::MaintRegOtherAbsolute as i32,C::MaintRegRelativeOrInvalid as i32,C::MaintRegEmpty as i32]);
        assert!(!draft.encode_to_vec().windows(b"unselected-private-value".len()).any(|x|x==b"unselected-private-value"));assert_unchanged(&before,p);
        assert!(matches!(c.call(Action::MaintenanceRegistration(MaintenanceRegistrationQuery{explicitly_read_local_scope:false,..q.clone()})),Reply::Failure(_)));
        assert!(matches!(c.call(Action::MaintenanceRegistration(MaintenanceRegistrationQuery{selected_root:other.path().to_str().unwrap().into(),..q.clone()})),Reply::Failure(_)));
        git(p,&["config","--add","maintenance.repo",&q.selected_root]);let before=snapshot(p);
        let remove=read(&mut c,MaintenanceRegistrationQuery{operation:O::MaintRegRemove as i32,..q.clone()});assert_eq!(remove.disposition,"local_remove_preview");assert_eq!((remove.exact_current_count,remove.exact_planned_count),(1,0));assert_unchanged(&before,p);
        git(p,&["config","--add","maintenance.repo",&q.selected_root]);let before=snapshot(p);
        let duplicate=read(&mut c,q.clone());assert_eq!(duplicate.disposition,"blocked_duplicate");assert_eq!((duplicate.exact_current_count,duplicate.exact_planned_count),(2,2));assert!(duplicate.rows.last().unwrap().repeated_exact_value);assert_unchanged(&before,p);
        git(p,&["config","--add","include.path",secret.to_str().unwrap()]);let before=snapshot(p);
        let blocked=read(&mut c,q.clone());assert_eq!(blocked.disposition,"blocked_include");assert_eq!(blocked.include_count,1);
        let listing=read(&mut c,MaintenanceRegistrationQuery{operation:O::MaintRegList as i32,..q});assert_eq!(listing.disposition,"list_only");assert_eq!(listing.exact_current_count,2);assert_eq!(listing.exact_planned_count,2);assert_unchanged(&before,p);assert!(!secret.exists());
    }
}
