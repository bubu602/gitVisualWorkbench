# Wave21 history/selection C-case native IPC source fixtures

Base `3482cefdf61563c145551d9396883c5e3ca545ff1f4d096d0b01c50f5d492b50`.
Canonical acceptance CSV: these twelve rows were **unimplemented** in the
base release ledger. This source-only checkpoint adds a separate actual
typed query test for each. No release ledger changes, no product behavior
changes, and no new protocol.

Each independent test constructs **two distinct** native disposable ordinary
repositories for both SHA-1 and SHA-256 with common file/branch names and
different base/tip OIDs, authors, tags and committed contents. In each:
two sibling branches modify the same file, each deletes a different
tracked file, the original current branch is restored, and the fixture
actor makes independent staged, live and untracked bytes. The tests take
complete recursive path/byte snapshots of both repositories including
Git metadata before any product call. Every query/open/rejection and
clean core exit is followed by verification that both snapshots are
unchanged. The actual protocol client requires matching request ID and
generation from the real core subprocess.

The selected query sequence is:
1. Open A with explicit trust, actual old/main selection and changed/side
   selection; validate exact typed values for both.
2. Explicitly open B, require different repo/tree IDs, validate B/main.
3. Submit A's complete obsolete request (with a fresh framing ID) while B
   is open; require StaleContext. GD067's known-branch guard precedes the
   tree check and can reject foreign OIDs as InvalidRequest instead.
4. Keep A's old tree identity but use valid B/side parameters and OIDs;
   require StaleContext for **all** cases. This isolates the tree guard
   from missing/unknown object refusal.
5. Query B/side with correct scope and verify exact B result, without
   altering either repository.

| Canonical row | Test suffix | Exact per-selection evidence |
|---|---|---|
| GD-061-C | gd061_exact_origin_selected_scope_both_formats | selected commit/path/source-line attribution, actual origin and author |
| GD-062-C | gd062_exact_annotation_lines_selected_scope_both_formats | distinct actual committed annotation text, line1 origin selected tip, line2 unchanged base origin; live/index text not returned |
| GD-063-C | gd063_exact_search_hit_selected_scope_both_formats | actual fixed-commit query echo, exact path/line/snippet and selected commit |
| GD-065-C | gd065_exact_contributor_range_selected_scope_both_formats | exact base/exclusive-tip one-commit range, contributor name and immutable selected commit |
| GD-066-C | gd066_exact_tag_description_selected_scope_both_formats | actual selected tag, exact long version description and commit abbreviation |
| GD-067-C | gd067_exact_branch_membership_selected_scope_both_formats | selected tip vs known anchor, exact counts/common base and membership identities |
| GD-068-C | gd068_exact_unapplied_patch_selected_scope_both_formats | actual one not-equivalent cherry-review row, selected commit and subject |
| GD-069-C | gd069_exact_range_pair_selected_scope_both_formats | actual same-round identity pair, exact selected commit, parent, equal stable patch ID; then distinct selected round |
| GD-070-C | gd070_exact_deleted_path_selected_scope_both_formats | actual exact branch deletion path/status and commit/parent |
| GD-071-C | gd071_exact_last_edit_selected_scope_both_formats | exact selected tip for changed file, base for unchanged survivor, no deleted/untracked paths |
| GD-072-C | gd072_exact_ref_order_selected_scope_both_formats | exact ordered branch/Object association and expected branch/tag names |
| GD-073-C | gd073_exact_common_ancestor_selected_scope_both_formats | main/side real common ancestor, then side/side selected tip ancestor |

Test source: `core/tests/protocol/history_c_scope.rs`, each independent
function name begins with `history_c_`. Run on the actual exact source with
the established native platform toolchain:

```sh
cargo test --locked --manifest-path core/Cargo.toml --test protocol history_c_ -- --nocapture
```

A lightweight **native Git-only** disposable fixture experiment performed in
this source wave confirmed both formats produce expected blame origin lines,
tag description, non-equivalent cherry row, same-range equality, last path
change, deletion row and common ancestor. This was not a GitDock core IPC
run or compiled Rust/Qt verification. Diff check passed; the new Rust tests
are awaiting actual native compile/execution.

The original C rows all require **an in-progress query and late response**
not to overwrite a changed selection. This test source exercises a real
sequential request/changed selection and real core tree switch/rejection.
It does not prove pending old asynchronous UI response suppression,
cancellation timing, visual state, or installed runtime acceptance.
A later genuine UI race fixture must exercise the selected OID/input and
tree generation while a real native request is in progress. At most a
partial core-scope evidence level can be considered after these actual
protocol tests pass; never promote a row to complete based on this source
or the Git-only fixture experiment.

## Actual exact retained product verification

The exact test-only child `5f337efa10227c856abc26bdd59d9390c698ee48f6e72702bfc7ad53fa3298dc` adds only these fixtures; retained prior normal pinned exact e95bc9 product SHA256 `576455e868e0f6c6451a14799a06ce465bca57c44ed6770082556a9d02791c8d`, actual test SHA256 `5a056fcf7b261109c8c6f99f7096af0d39ec5a46738d3bd74d5436573851f5f8`. All 12 scoped cases passed with both SHA formats, zero failed/ignored, 34.94s on the retained exact product. Separate same-source rebuild passed12/12 in52.41s; no substituted binary credit. Both actual generated ordinary source snapshots unchanged and old tree rejected even with current valid candidate OIDs. This is actual native scope proof, not GUI late-arrival/cancel or installed acceptance.
