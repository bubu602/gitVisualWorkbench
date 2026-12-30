//! Distinct source fixtures for twelve original C-case query boundaries.
//! These are sequential native IPC scope tests, not assertions of UI late-
//! response suppression. Each actual typed action gets distinct selected
//! commits/paths and a newly opened independent repository, then rejects
//! obsolete tree identity. The original request is submitted anew with a
//! fresh framing ID to test stale tree scope, not asynchronous delivery.
use super::*;
use gitdock_core::pb::{
    BranchComparisonQuery, CherryReviewQuery, CommitAncestorsQuery, CommitBlameQuery,
    CommitContentSearchQuery, ContributorQuery, ExactRefQuery, HistoricalChangesQuery,
    LastModifiedQuery, PatchRangeQuery, VersionQuery,
};

#[derive(Clone, Copy)]
enum Selected { Main, Side }
impl Selected {
    fn name(self) -> &'static str {
        match self { Self::Main => "main", Self::Side => "side" }
    }
    fn other(self) -> Self {
        match self { Self::Main => Self::Side, Self::Side => Self::Main }
    }
}

struct Fixture {
    dir: TempDir,
    label: String,
    base: String,
    main: String,
    side: String,
}
impl Fixture {
    fn new(format: &str, label: &str) -> Self {
        let dir = workspace_fixture(format);
        let p = dir.path();
        std::fs::write(p.join("focus.txt"), format!("base {label}\nunchanged {label}\n")).unwrap();
        for name in ["main", "side"] {
            std::fs::write(p.join(format!("delete-{name}.txt")), format!("original {name} {label}\n")).unwrap();
        }
        git(p, &["add", "--", "."]);
        git(p, &["commit", "-qm", &format!("base {label}")]);
        let base = oid(p);
        git(p, &["branch", "anchor", &base]);
        git(p, &["branch", "side", &base]);

        let commit = |branch: &str| -> String {
            git(p, &["config", "user.name", &format!("Author {label} {branch}")]);
            std::fs::write(p.join("focus.txt"), format!("{branch} {label} selected-marker\nunchanged {label}\n")).unwrap();
            git(p, &["rm", "--", &format!("delete-{branch}.txt")]);
            git(p, &["add", "--", "focus.txt"]);
            git(p, &["commit", "-qm", &format!("change {label} {branch}")]);
            let tip = oid(p);
            git(p, &["tag", &format!("v-{label}-{branch}"), &tip]);
            tip
        };
        let main = commit("main");
        git(p, &["switch", "-q", "side"]);
        let side = commit("side");
        git(p, &["switch", "-q", "main"]);
        // Same file has distinct committed, staged, and live bytes; non-
        // selected untracked data must also survive every read-only action.
        std::fs::write(p.join("focus.txt"), format!("staged {label}\n")).unwrap();
        git(p, &["add", "--", "focus.txt"]);
        std::fs::write(p.join("focus.txt"), format!("live {label}\n")).unwrap();
        std::fs::write(p.join("untracked.txt"), format!("untracked {label}\n")).unwrap();
        assert_ne!(base, main);
        assert_ne!(base, side);
        assert_ne!(main, side);
        Self { dir, label: label.into(), base, main, side }
    }
    fn id(&self, selected: Selected) -> &str {
        match selected { Selected::Main => &self.main, Selected::Side => &self.side }
    }
    fn text(&self, selected: Selected) -> String {
        format!("{} {} selected-marker", selected.name(), self.label)
    }
    fn author(&self, selected: Selected) -> String {
        format!("Author {} {}", self.label, selected.name())
    }
    fn tag(&self, selected: Selected) -> String {
        format!("v-{}-{}", self.label, selected.name())
    }
    fn deleted(&self, selected: Selected) -> String {
        format!("delete-{}.txt", selected.name())
    }
}

fn open(c: &mut Client, f: &Fixture) -> gitdock_core::pb::Repository {
    let reply = c.open(f.dir.path(), true);
    let Reply::Repository(repo) = reply else { panic!("actual scope open: {reply:?}") };
    assert_eq!(repo.head_oid, f.main);
    assert_eq!(repo.root, f.dir.path().canonicalize().unwrap().to_str().unwrap());
    repo
}

fn assert_stale(reply: Reply, allow_unknown_branch_before_tree: bool) {
    let Reply::Failure(failure) = reply else { panic!("obsolete tree admitted: {reply:?}") };
    let code = failure.code;
    assert!(code == ErrorCode::StaleContext as i32 ||
        allow_unknown_branch_before_tree && code == ErrorCode::InvalidRequest as i32,
        "unexpected obsolete scope rejection: {failure:?}");
}

// Each case is a separately named test with its own dual-format pair. A
// single shared fixture constructor does not reuse a prior result or a
// previously passing synthetic response: every verification consumes actual
// native IPC with the selected action's concrete query and result variants.
fn exercise(
    query: impl Fn(&Fixture, &str, Selected) -> Action,
    verify: impl Fn(Reply, &Fixture, &str, Selected),
    branch_first_check: bool,
) {
    for format in ["sha1", "sha256"] {
        let a = Fixture::new(format, "scope-a");
        let b = Fixture::new(format, "scope-b");
        for old in [&a.base, &a.main, &a.side] {
            for new in [&b.base, &b.main, &b.side] { assert_ne!(old, new); }
        }
        let before_a = snapshot(a.dir.path());
        let before_b = snapshot(b.dir.path());
        let check = || {
            assert_unchanged(&before_a, a.dir.path());
            assert_unchanged(&before_b, b.dir.path());
        };
        let mut c = Client::new();
        c.hello();
        let old = open(&mut c, &a);
        check();
        // Same current context, two independently selected immutable values.
        verify(c.call(query(&a, &old.tree_id, Selected::Main)), &a, &old.tree_id, Selected::Main);
        check();
        verify(c.call(query(&a, &old.tree_id, Selected::Side)), &a, &old.tree_id, Selected::Side);
        check();

        let current = open(&mut c, &b);
        assert_ne!(old.tree_id, current.tree_id);
        assert_ne!(old.repo_id, current.repo_id);
        check();
        verify(c.call(query(&b, &current.tree_id, Selected::Main)), &b, &current.tree_id, Selected::Main);
        check();

        // Old exact request under the new core context: no old tree
        // traversal or result. Branch comparison validates known OIDs
        // before tree id, so a foreign OID can be invalid instead of stale.
        assert_stale(c.call(query(&a, &old.tree_id, Selected::Main)), branch_first_check);
        check();
        // Keep the obsolete tree but use a valid CURRENT selected object
        // and parameters, isolating the tree guard from unknown OID failure.
        assert_stale(c.call(query(&b, &old.tree_id, Selected::Side)), false);
        check();

        verify(c.call(query(&b, &current.tree_id, Selected::Side)), &b, &current.tree_id, Selected::Side);
        check();
        c.close_cleanly();
        check();
    }
}

#[test]
fn history_c_gd061_exact_origin_selected_scope_both_formats() {
    exercise(
        |f, tree, s| Action::CommitBlame(CommitBlameQuery {
            tree_id: tree.into(), oid: f.id(s).into(), path_key: b"focus.txt".to_vec(),
            start_line: 1, end_line: 1, ..Default::default()
        }),
        |reply, f, tree, s| {
            let Reply::CommitBlame(v) = reply else { panic!("GD061: {reply:?}") };
            assert_eq!(v.tree_id, tree);
            assert_eq!(v.oid, f.id(s));
            assert_eq!(v.path_key, b"focus.txt");
            assert_eq!((v.start_line, v.end_line), (1, 1));
            assert_eq!(v.blocks.len(), 1);
            let block = &v.blocks[0];
            assert_eq!((block.first_line, block.line_count, block.original_line), (1, 1, 1));
            assert_eq!(block.origin_oid, f.id(s));
            assert_eq!(block.author, f.author(s));
            assert_eq!(block.origin_path_key, b"focus.txt");
        }, false);
}

#[test]
fn history_c_gd062_exact_annotation_lines_selected_scope_both_formats() {
    exercise(
        |f, tree, s| Action::CommitBlame(CommitBlameQuery {
            tree_id: tree.into(), oid: f.id(s).into(), path_key: b"focus.txt".to_vec(),
            start_line: 1, end_line: 2, ..Default::default()
        }),
        |reply, f, tree, s| {
            let Reply::CommitBlame(v) = reply else { panic!("GD062: {reply:?}") };
            assert_eq!((v.tree_id.as_str(), v.oid.as_str()), (tree, f.id(s)));
            assert_eq!(v.path_key, b"focus.txt");
            assert_eq!((v.start_line, v.end_line), (1, 2));
            assert_eq!(v.source_lines.len(), 2);
            assert_eq!((v.source_lines[0].line, v.source_lines[0].text.as_str()), (1, f.text(s).as_str()));
            assert_eq!((v.source_lines[1].line, v.source_lines[1].text.as_str()), (2, format!("unchanged {}", f.label).as_str()));
            assert!(v.source_lines.iter().all(|row| !row.masked));
            assert_eq!(v.blocks.len(), 2);
            assert_eq!((v.blocks[0].first_line, v.blocks[0].origin_oid.as_str()), (1, f.id(s)));
            assert_eq!((v.blocks[1].first_line, v.blocks[1].origin_oid.as_str()), (2, f.base.as_str()));
        }, false);
}

#[test]
fn history_c_gd063_exact_search_hit_selected_scope_both_formats() {
    exercise(
        |f, tree, s| Action::CommitContentSearch(CommitContentSearchQuery {
            tree_id: tree.into(), oid: f.id(s).into(), literal: "selected-marker".into(),
            case_sensitive: true, path: b"focus.txt".to_vec(), ..Default::default()
        }),
        |reply, f, tree, s| {
            let Reply::CommitContentSearch(v) = reply else { panic!("GD063: {reply:?}") };
            assert_eq!((v.tree_id.as_str(), v.oid.as_str()), (tree, f.id(s)));
            let q = v.query.as_ref().unwrap();
            assert_eq!((q.tree_id.as_str(), q.oid.as_str(), q.literal.as_str()), (tree, f.id(s), "selected-marker"));
            assert_eq!(q.path, b"focus.txt");
            assert!(q.case_sensitive && !q.regex && !v.truncated);
            assert_eq!(v.hits.len(), 1);
            assert_eq!(v.hits[0].path_key, b"focus.txt");
            assert_eq!(v.hits[0].line, 1);
            assert_eq!(v.hits[0].snippet, f.text(s));
        }, false);
}

#[test]
fn history_c_gd065_exact_contributor_range_selected_scope_both_formats() {
    exercise(
        |f, tree, s| Action::Contributors(ContributorQuery {
            tree_id: tree.into(), sample_limit: 10, base_oid: f.base.clone(), tip_oid: f.id(s).into(), ..Default::default()
        }),
        |reply, f, tree, s| {
            let Reply::Contributors(v) = reply else { panic!("GD065: {reply:?}") };
            assert_eq!(v.tree_id, tree);
            assert_eq!(v.base_oid, f.base);
            assert_eq!(v.tip_oid, f.id(s));
            assert_eq!(v.sampled, 1);
            assert!(!v.truncated && !v.committer);
            assert_eq!(v.groups.len(), 1);
            assert_eq!(v.groups[0].display_author, f.author(s));
            assert_eq!(v.groups[0].commit_oids, vec![f.id(s).to_owned()]);
        }, false);
}

#[test]
fn history_c_gd066_exact_tag_description_selected_scope_both_formats() {
    exercise(
        |f, tree, s| Action::VersionDescription(VersionQuery {
            tree_id: tree.into(), oid: f.id(s).into(), force_long: true, ..Default::default()
        }),
        |reply, f, tree, s| {
            let Reply::VersionDescription(v) = reply else { panic!("GD066: {reply:?}") };
            assert_eq!((v.tree_id.as_str(), v.oid.as_str()), (tree, f.id(s)));
            assert_eq!(v.tag, f.tag(s));
            assert_eq!(v.distance, 0);
            assert!(v.force_long && !v.annotated_only && v.abbreviation.len() >= 12);
            assert!(f.id(s).starts_with(&v.abbreviation));
            assert_eq!(v.description, format!("{}-0-g{}", f.tag(s), v.abbreviation));
        }, false);
}

#[test]
fn history_c_gd067_exact_branch_membership_selected_scope_both_formats() {
    exercise(
        |f, tree, s| Action::BranchComparison(BranchComparisonQuery {
            tree_id: tree.into(), left_oid: f.base.clone(), right_oid: f.id(s).into(), head_reflog_row:0
        }),
        |reply, f, tree, s| {
            let Reply::BranchComparison(v) = reply else { panic!("GD067: {reply:?}") };
            assert_eq!((v.tree_id.as_str(), v.left_oid.as_str(), v.right_oid.as_str()), (tree, f.base.as_str(), f.id(s)));
            assert_eq!((v.left_only, v.right_only), (0, 1));
            assert_eq!(v.merge_bases, vec![f.base.clone()]);
            assert!(!v.shallow && !v.membership_truncated);
            assert_eq!(v.membership.len(), 2);
            assert!(v.membership.iter().any(|row| row.oid == f.base && row.left && row.right));
            assert!(v.membership.iter().any(|row| row.oid == f.id(s) && !row.left && row.right));
            assert!(!v.membership.iter().any(|row| row.oid == f.id(s.other())));
        }, true);
}

#[test]
fn history_c_gd068_exact_unapplied_patch_selected_scope_both_formats() {
    exercise(
        |f, tree, s| Action::CherryReview(CherryReviewQuery {
            tree_id: tree.into(), upstream_oid: f.base.clone(), target_oid: f.id(s).into()
        }),
        |reply, f, tree, s| {
            let Reply::CherryReview(v) = reply else { panic!("GD068: {reply:?}") };
            let q = v.query.as_ref().unwrap();
            assert_eq!((q.tree_id.as_str(), q.upstream_oid.as_str(), q.target_oid.as_str()), (tree, f.base.as_str(), f.id(s)));
            assert_eq!(v.rows.len(), 1);
            assert_eq!(v.rows[0].oid, f.id(s));
            assert!(!v.rows[0].equivalent);
            assert_eq!(v.rows[0].subject, format!("change {} {}", f.label, s.name()));
        }, false);
}

#[test]
fn history_c_gd069_exact_range_pair_selected_scope_both_formats() {
    exercise(
        // Compare the exact same single-commit round on both sides, then
        // change both fixed ranges to the other independent branch.
        |f, tree, s| Action::PatchRange(PatchRangeQuery {
            tree_id: tree.into(), left_base: f.base.clone(), right_base: f.base.clone(),
            left_tip: f.id(s).into(), right_tip: f.id(s).into()
        }),
        |reply, f, tree, s| {
            let Reply::PatchRange(v) = reply else { panic!("GD069: {reply:?}") };
            let q = v.query.as_ref().unwrap();
            assert_eq!((q.tree_id.as_str(), q.left_base.as_str(), q.right_base.as_str()), (tree, f.base.as_str(), f.base.as_str()));
            assert_eq!((q.left_tip.as_str(), q.right_tip.as_str()), (f.id(s), f.id(s)));
            assert_eq!((v.left.len(), v.right.len(), v.pairs.len()), (1, 1, 1));
            for p in [&v.left[0], &v.right[0]] {
                assert_eq!(p.oid, f.id(s));
                assert_eq!(p.parent_oid, f.base);
                assert!(!p.stable_id.is_empty());
            }
            assert_eq!(v.left[0].stable_id, v.right[0].stable_id);
            let row = &v.pairs[0];
            assert_eq!((row.left_index, row.right_index), (1, 1));
            assert_eq!((row.left_oid.as_str(), row.right_oid.as_str()), (f.id(s), f.id(s)));
            assert_eq!(row.relation, "=");
            assert!(!row.truncated);
        }, false);
}

#[test]
fn history_c_gd070_exact_deleted_path_selected_scope_both_formats() {
    exercise(
        |f, tree, s| Action::HistoricalChanges(HistoricalChangesQuery {
            tree_id: tree.into(), oid: f.id(s).into(), limit: 1, deletions_only: true, ..Default::default()
        }),
        |reply, f, tree, s| {
            let Reply::HistoricalChanges(v) = reply else { panic!("GD070: {reply:?}") };
            let q = v.query.as_ref().unwrap();
            assert_eq!((q.tree_id.as_str(), q.oid.as_str(), q.limit, q.deletions_only), (tree, f.id(s), 1, true));
            assert_eq!(v.rows.len(), 1);
            let row = &v.rows[0];
            assert_eq!(row.commit_oid, f.id(s));
            assert_eq!(row.parent_oid, f.base);
            assert_eq!(row.path_key, f.deleted(s).as_bytes());
            assert_eq!(row.status, "D");
        }, false);
}

#[test]
fn history_c_gd071_exact_last_edit_selected_scope_both_formats() {
    exercise(
        |f, tree, s| Action::LastModified(LastModifiedQuery {
            tree_id: tree.into(), oid: f.id(s).into(), recursive: true, ..Default::default()
        }),
        |reply, f, tree, s| {
            let Reply::LastModified(v) = reply else { panic!("GD071: {reply:?}") };
            let q = v.query.as_ref().unwrap();
            assert_eq!((q.tree_id.as_str(), q.oid.as_str()), (tree, f.id(s)));
            assert!(q.recursive && q.directory.is_empty() && !v.path_missing);
            assert_eq!(v.rows.len(), 2);
            let focus = v.rows.iter().find(|row| row.path_key == b"focus.txt").unwrap();
            let survivor = v.rows.iter().find(|row| row.path_key == f.deleted(s.other()).as_bytes()).unwrap();
            assert_eq!(focus.revision.as_ref().unwrap().oid, f.id(s));
            assert_eq!(survivor.revision.as_ref().unwrap().oid, f.base);
            assert!(v.rows.iter().all(|row| row.path_key != f.deleted(s).as_bytes() && row.path_key != b"untracked.txt"));
        }, false);
}

#[test]
fn history_c_gd072_exact_ref_order_selected_scope_both_formats() {
    exercise(
        |f, tree, s| Action::ExactRefs(ExactRefQuery {
            tree_id: tree.into(), inputs: vec![format!("refs/heads/{}", s.name()), f.id(s).into()], ..Default::default()
        }),
        |reply, f, tree, s| {
            let Reply::ExactRefs(v) = reply else { panic!("GD072: {reply:?}") };
            assert_eq!(v.tree_id, tree);
            assert!(!v.reachable && !v.tags_only);
            assert_eq!(v.rows.len(), 2);
            assert_eq!(v.rows[0].input, format!("refs/heads/{}", s.name()));
            assert_eq!(v.rows[1].input, f.id(s));
            assert!(v.rows.iter().all(|row| !row.ambiguous && row.oid == f.id(s) && row.commit_oid == f.id(s)));
            assert!(v.rows[1].names.contains(&format!("refs/heads/{}", s.name())));
            assert!(v.rows[1].names.contains(&format!("refs/tags/{}", f.tag(s))));
        }, false);
}

#[test]
fn history_c_gd073_exact_common_ancestor_selected_scope_both_formats() {
    exercise(
        |f, tree, s| Action::CommitAncestors(CommitAncestorsQuery {
            tree_id: tree.into(), left_oid: f.id(s).into(), right_oid: f.side.clone()
        }),
        |reply, f, tree, s| {
            let Reply::CommitAncestors(v) = reply else { panic!("GD073: {reply:?}") };
            assert_eq!((v.tree_id.as_str(), v.left_oid.as_str(), v.right_oid.as_str()), (tree, f.id(s), f.side.as_str()));
            let expected = match s { Selected::Main => &f.base, Selected::Side => &f.side };
            assert_eq!(v.merge_bases, vec![expected.to_owned()]);
        }, false);
}
