use super::*;
#[test]
fn index_stage_inspection_real_protocol_both_formats(){
    use gitdock_core::pb::IndexInspectQuery;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::create_dir(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/conflict"),b"first").unwrap();std::fs::write(dir.join("ordinary"),b"normal").unwrap();
        git(dir,&["add","."]);git(dir,&["commit","-qm","base"]);
        let blob=String::from_utf8(git(dir,&["rev-parse","HEAD:src/conflict"])).unwrap().trim().to_owned();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let req=|path:&str,conflicts_only|Action::IndexInspect(IndexInspectQuery{tree_id:repo.tree_id.clone(),path_prefix:path.as_bytes().to_vec(),conflicts_only});
        git(dir,&["update-index","--force-remove","--","src/conflict"]);
        let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
        let mut child=cmd.current_dir(dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"})
            .args(["update-index","--index-info"]).stdin(Stdio::piped()).spawn().unwrap();
        let mut input=child.stdin.take().unwrap();
        writeln!(input,"100644 {blob} 1\tsrc/conflict\n100644 {blob} 3\tsrc/conflict").unwrap();drop(input);assert!(child.wait().unwrap().success());
        let before=snapshot(dir);
        let Reply::IndexInspect(v)=c.call(req("src/",true))else{panic!("index")};
        assert!(v.index_present);assert_eq!(v.rows.len(),1);assert_eq!(v.rows[0].path_key,b"src/conflict");
        assert_eq!(v.rows[0].stages.iter().map(|s|s.stage).collect::<Vec<_>>(),vec![1,3]);assert_eq!(v.rows[0].stages[0].oid,blob);
        let Reply::IndexInspect(v)=c.call(req("",false))else{panic!("all")};assert_eq!(v.rows.len(),2);assert_eq!(v.rows[0].stages[0].stage,0);
        let Reply::IndexInspect(v)=c.call(req("other",true))else{panic!("scope")};assert!(v.rows.is_empty());
        assert_eq!(before,snapshot(dir));for bad in ["../src","/"]{assert!(matches!(c.call(req(bad,false)),Reply::Failure(_)));}
        git(dir,&["config","include.path","outside"]);assert!(matches!(c.call(req("",false)),Reply::Failure(_)));
    }
}
#[test]
fn inspector_commit_tree_blob_tag_navigation_real_protocol_both_formats(){
    use gitdock_core::pb::ObjectInspectQuery;
    for fmt in ["sha1","sha256"]{
        let d=workspace_fixture(fmt);let dir=d.path();std::fs::write(dir.join("f"),br#"{"api_key":"fixture-value"}"#).unwrap();
        git(dir,&["add","."]);git(dir,&["commit","-qm","base"]);let head=oid(dir);git(dir,&["tag","-am","tag fixture","annotated"]);
        let tag=String::from_utf8(git(dir,&["rev-parse","refs/tags/annotated"])).unwrap().trim().to_owned();
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let req=|oid:&str,trail:Vec<String>,size_only|Action::ObjectInspect(ObjectInspectQuery{tree_id:repo.tree_id.clone(),oid:oid.into(),trail,size_only});
        let before=snapshot(dir);
        let Reply::ObjectInspect(v)=c.call(req(&head,vec![],false))else{panic!("commit")};assert_eq!(v.kind,"commit");
        let tree=v.fields.iter().find(|r|r.name=="tree").unwrap().target_oid.clone();assert!(!tree.is_empty());
        assert!(v.fields.iter().all(|r|!r.value.contains("@example.invalid")));
        let Reply::ObjectInspect(v)=c.call(req(&tree,vec![head.clone()],false))else{panic!("tree")};assert_eq!(v.kind,"tree");
        assert_eq!(v.selection.unwrap().trail,[head.clone()]);assert_eq!(v.fields[0].name,"f");
        let blob=v.fields[0].target_oid.clone();
        let Reply::ObjectInspect(v)=c.call(req(&blob,vec![head.clone(),tree],false))else{panic!("blob")};assert_eq!(v.kind,"blob");
        assert!(v.fields[0].value.contains("敏感")&&!v.fields[0].value.contains("fixture-value"));
        let Reply::ObjectInspect(v)=c.call(req(&tag,vec![],false))else{panic!("tag")};assert_eq!(v.kind,"tag");assert_eq!(v.fields[0].target_oid,head);
        let Reply::ObjectInspect(v)=c.call(req(&blob,vec![],true))else{panic!("size")};assert!(v.size>0&&v.fields.is_empty());
        for bad in [&head[..8],"HEAD",&"1".repeat(head.len())]{assert!(matches!(c.call(req(bad,vec![],false)),Reply::Failure(_)));}
        assert_eq!(before,snapshot(dir));
    }
}

#[test]
fn object_prefix_real_ambiguous_unique_missing_capped_ref_isolation_both_formats(){
    use gitdock_core::pb::{ObjectPrefixQuery,ObjectPrefixState,ObjectInspectQuery};
    // Offline preselected disposable payload counters. Each collision is
    // independently established by real native Git writes and an independent
    // direct --disambiguate lookup; no hash or candidate is fabricated.
    const SHA1:[u32;65]=[7594,51838,77644,83997,170921,245032,277169,352224,421290,724723,781317,846696,855032,891346,924272,948440,1018147,1163550,1268140,1354231,1404112,1536622,1659537,1690898,1794156,1957591,1983267,2000771,2055338,2155202,2160852,2237760,2351351,2356597,2537552,2579510,2584985,2615684,2623440,2771739,2801041,2855038,2925606,2951587,2957318,2988761,3016576,3094625,3106620,3141158,3275483,3374330,3710960,3732166,3742046,3956624,4132968,4147500,4221297,4266215,4318588,4335113,4357286,4397931,4442757];
    const SHA256:[u32;65]=[4174,184062,249325,252719,343874,368113,553368,681782,778824,791439,816915,831686,873886,888764,976567,1075602,1102613,1140469,1199249,1329941,1368068,1405893,1556395,1754715,1798054,1825217,1862047,1947951,1958679,1975314,1978223,2023293,2026436,2121835,2202843,2224990,2242648,2267490,2300826,2349502,2509293,2544064,2592803,2604534,2673445,2840258,2897604,3100018,3123191,3126880,3148684,3192498,3198703,3314036,3373905,3387395,3397901,3440869,3460506,3485544,3501024,3532535,3577984,3633226,3748660];
    for (fmt,len,seeds) in [("sha1",40,&SHA1),("sha256",64,&SHA256)]{
        let fixture=workspace_fixture(fmt);let dir=fixture.path();
        std::fs::write(dir.join("focus.txt"),b"base\n").unwrap();git(dir,&["add","focus.txt"]);git(dir,&["commit","-qm","GD095 prefix fixture"]);
        let head=oid(dir);
        std::fs::write(dir.join("focus.txt"),b"staged\n").unwrap();git(dir,&["add","focus.txt"]);std::fs::write(dir.join("focus.txt"),b"working\n").unwrap();
        let write=|seeds:&[u32]|{
            let mut names=Vec::new();
            for n in seeds{
                let name=format!("gd095-prefix-obj-{n:07}");
                std::fs::write(dir.join(&name),format!("gd095-prefix-fixture-{n:07}")).unwrap();
                names.push(name);
            }
            let mut cmd=Command::new(executable());for(k,_)in std::env::vars_os(){if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_"){cmd.env_remove(k);}}
            let mut child=cmd.current_dir(dir).env("GIT_CONFIG_NOSYSTEM","1").env("GIT_CONFIG_GLOBAL",if cfg!(windows){"NUL"}else{"/dev/null"}).env("GIT_OPTIONAL_LOCKS","0")
                .args(["-c","maintenance.auto=false","-c","gc.auto=0","hash-object","-w","--no-filters","--stdin-paths"])
                .stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
            {let mut input=child.stdin.take().unwrap();for n in &names{writeln!(input,"{n}").unwrap();}}
            let out=child.wait_with_output().unwrap();assert!(out.status.success());
            for n in names{std::fs::remove_file(dir.join(n)).unwrap();}
            let ids=String::from_utf8(out.stdout).unwrap().lines().map(str::to_owned).collect::<Vec<_>>();
            assert_eq!(ids.len(),seeds.len());assert!(ids.iter().all(|id|id.len()==len&&id.starts_with("fe01")));
            assert_eq!(ids.iter().collect::<std::collections::BTreeSet<_>>().len(),ids.len());ids
        };
        let oracle=|prefix:&str|{
            let raw=git(dir,&["rev-parse",&format!("--disambiguate={prefix}")]);
            let mut ids=String::from_utf8(raw).unwrap().lines().map(str::to_owned).collect::<Vec<_>>();
            ids.sort();ids
        };
        let written=write(&seeds[..2]);
        // Independent native lookup determines the fixture's complete actual
        // set, even if an unrelated fixture commit happens to share 4 hex.
        let unique=(12..len).map(|n|&written[0][..n]).find(|p|oracle(p)==vec![written[0].clone()]).expect("unique native prefix");
        let missing=["deadbeef","deadbeee","deadbeed"].into_iter().find(|p|oracle(p).is_empty()).expect("missing native prefix");
        // Same-named refs deliberately point at the repository HEAD instead
        // of the candidate blobs. They must never become object-prefix rows.
        for name in ["fe01",unique,missing]{git(dir,&["update-ref",&format!("refs/tags/{name}"),&head]);}
        let ambiguous=oracle("fe01");assert!(ambiguous.len()>=2&&ambiguous.len()<=64&&written.iter().all(|id|ambiguous.contains(id)));
        assert_eq!(oracle(unique),vec![written[0].clone()]);assert!(oracle(missing).is_empty());
        let before=snapshot(dir);
        let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("open")};
        let req=|prefix:&str|ObjectPrefixQuery{tree_id:repo.tree_id.clone(),object_format:fmt.into(),prefix:prefix.into(),explicitly_lookup_local:true};
        for (prefix,state,expected) in [("fe01",ObjectPrefixState::ObjectPrefixAmbiguous,oracle("fe01")),(unique,ObjectPrefixState::ObjectPrefixUnique,oracle(unique)),(missing,ObjectPrefixState::ObjectPrefixMissing,vec![])]{
            let q=req(prefix);let Reply::ObjectPrefix(r)=c.call(Action::ObjectPrefix(q.clone()))else{panic!("prefix")};
            assert_eq!(r.selection,Some(q));assert_eq!(r.state,state as i32);assert_eq!(r.candidate_limit,64);assert_eq!(r.candidate_oids,expected);
            if !head.starts_with(prefix){assert!(!r.candidate_oids.contains(&head));}
        }
        for bad in ["","abc","HEAD","refs/tags/fe01","fe01^{}","fe01~1","--all","fe01\n","FE01",written[0].as_str()]{
            assert!(matches!(c.call(Action::ObjectPrefix(req(bad))),Reply::Failure(_)));
        }
        let mut bad=req("fe01");bad.object_format=(if fmt=="sha1"{"sha256"}else{"sha1"}).into();
        assert!(matches!(c.call(Action::ObjectPrefix(bad)),Reply::Failure(_)));
        let mut bad=req("fe01");bad.tree_id="wrong-context".into();assert!(matches!(c.call(Action::ObjectPrefix(bad)),Reply::Failure(_)));
        let mut bad=req("fe01");bad.explicitly_lookup_local=false;assert!(matches!(c.call(Action::ObjectPrefix(bad)),Reply::Failure(_)));
        // Prefix observation is not ObjectInspect authorization or a new
        // selection implicitly applied to the current workbench. Old API
        // still requires a full ID; read the explicitly chosen full blob.
        let inspect=|name:&str|Action::ObjectInspect(ObjectInspectQuery{tree_id:repo.tree_id.clone(),oid:name.into(),size_only:true,trail:vec![]});
        assert!(matches!(c.call(inspect("fe01")),Reply::Failure(_)));
        let Reply::ObjectInspect(r)=c.call(inspect(&written[0]))else{panic!("explicit full object")};
        assert_eq!(r.selection.unwrap().oid,written[0]);assert_eq!(r.kind,"blob");assert_eq!(r.size,format!("gd095-prefix-fixture-{:07}",seeds[0]).len() as u64);
        assert_eq!(before,snapshot(dir));drop(c);
        // Fixture actor adds 63 genuine object IDs then opens a fresh client.
        // More than the candidate limit yields zero selectable partial rows.
        let more=write(&seeds[2..]);assert_eq!(more.len(),63);let mut all=written.clone();all.extend(more);let capped_actual=oracle("fe01");assert!(capped_actual.len()>=65&&all.iter().all(|id|capped_actual.contains(id)));
        let capped_before=snapshot(dir);let mut c=Client::new();c.hello();let Reply::Repository(repo)=c.open(dir,true)else{panic!("reopen")};
        let q=ObjectPrefixQuery{tree_id:repo.tree_id.clone(),object_format:fmt.into(),prefix:"fe01".into(),explicitly_lookup_local:true};
        let Reply::ObjectPrefix(r)=c.call(Action::ObjectPrefix(q.clone()))else{panic!("capped")};
        assert_eq!(r.selection,Some(q.clone()));assert_eq!(r.state,ObjectPrefixState::ObjectPrefixCapped as i32);assert_eq!(r.candidate_limit,64);assert!(r.candidate_oids.is_empty());
        assert_eq!(capped_before,snapshot(dir));

        // A format drift in the same physical config must refuse the old
        // context rather than query the objects in the previously opened format.
        let config_path=dir.join(".git/config");let original_config=std::fs::read(&config_path).unwrap();
        if fmt=="sha1"{git(dir,&["config","--local","core.repositoryformatversion","1"]);git(dir,&["config","--local","extensions.objectformat","sha256"]);}
        else{git(dir,&["config","--local","extensions.objectformat","sha1"]);}
        let drift=snapshot(dir);
        assert!(matches!(c.call(Action::ObjectPrefix(q.clone())),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_eq!(drift,snapshot(dir));std::fs::write(&config_path,&original_config).unwrap();
        assert_eq!(capped_before,snapshot(dir));

        // A different actual object database is not part of the trusted
        // direct object view. The fixture actor alone introduces the alternate.
        let other=workspace_fixture(fmt);let other_dir=other.path();
        std::fs::write(other_dir.join("other.txt"),b"unrelated fixture\n").unwrap();git(other_dir,&["add","other.txt"]);git(other_dir,&["commit","-qm","other source"]);
        let alternate=dir.join(".git/objects/info/alternates");
        std::fs::write(&alternate,format!("{}\n",other_dir.join(".git/objects").display())).unwrap();
        let with_alternate=snapshot(dir);assert!(matches!(c.call(Action::ObjectPrefix(q.clone())),Reply::Failure(_)));
        assert_eq!(with_alternate,snapshot(dir));std::fs::remove_file(&alternate).unwrap();assert_eq!(capped_before,snapshot(dir));

        // Same canonical path, different actual git/common identity. A
        // complete replacement at the old path cannot borrow the old Open.
        let parked=dir.join(".fixture-old-git");
        std::fs::rename(dir.join(".git"),&parked).unwrap();
        std::fs::rename(other_dir.join(".git"),dir.join(".git")).unwrap();
        let replaced=snapshot(dir);assert!(matches!(c.call(Action::ObjectPrefix(q.clone())),Reply::Failure(f) if f.code==ErrorCode::StaleContext as i32));
        assert_eq!(replaced,snapshot(dir));
        std::fs::rename(dir.join(".git"),other_dir.join(".git")).unwrap();
        std::fs::rename(&parked,dir.join(".git")).unwrap();
        assert_eq!(capped_before,snapshot(dir));
    }
}
