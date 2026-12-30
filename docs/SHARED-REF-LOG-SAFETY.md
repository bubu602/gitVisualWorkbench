# Shared native ref guard and reflog safety correction

A genuine ordinary staged-only stash runtime test caught the native files
backend committing a verification of the current branch alongside a new
reference update and appending an unintended old-main to zero entry to the
HEAD reflog. Disposable direct Git probes confirmed this also occurs without
the global create-reflog flag, with logAllRefUpdates=false and an already
existing HEAD log. The ordinary branch profile already rejects existing
HEAD/main logs; the generated application-owned branch and tag profiles
needed separate protection.

The branch create/rename native command now mutates only the explicitly named
noncurrent references. A distinct native prepared verification transaction
holds the current main and HEAD lock identities throughout and is **always
aborted**, never committed. Tag creation likewise retains a distinct
prepared main+other verification guard and commits a transaction containing
only the requested absent tag creation. No application writes/truncates
reflogs or fabricates Git ref locks. Both existing HEAD/main logs are read
boundedly before and after, including physical identity, and any failed
abort/release or mismatching log state is Unknown. Product-owned branch
receipt safeguards bind both preexisting logs; old unsafe receipt fingerprints
cannot be treated as current verified states.

For same-tip switch/detach, native HEAD update is intentional, so an existing
HEAD reflog legitimately receives a single oldOID→sameOID entry. The pinned
application identity and exact message are fixed. Existing main log must
remain exact, HEAD previous bytes must be exact prefix with same file
identity, and the new suffix is exactly one same-tip record. If HEAD log
was absent, no new log is generated in this strict no-log profile. The v2
owned-navigation receipt stores a bounded cryptographic binding to the
preexisting HEAD log and checks expected post-state separately; main log
identity/content remains part of normalized image fingerprint. Legacy nav
receipts lacking this proof fail closed. An already invalid live-tip log
(e.g. an earlier zero new oid) is preserved and refused, not repaired.

Disposable actual Git CLI primitive verification passed in both SHA-1 and
SHA-256 for split branch creation and rename with prior logs unchanged,
split tag creation with all guard locks present and logs exact, and the
two legitimate same-tip HEAD append operations. Source regression tests
assert corresponding exact bytes in the native primitive and normal
app-owned product flow, incl. refusal after intentional fixture log
tampering. Full product native build/runtime validation of this patch is
pending the shared target lease. No live user repository tests or remote
writes were performed.

## Actual normal executable validation

Exact tested checkpoint `ecbbd87444ba5cf21a6ad1fd1a966a713f46b272ecafc7f6a412519e2d769a51`.
Linux pinned normal executable, Git 2.56.1: focused
`owned_first_runtime::real_owned_selected_content_stage_and_recovery`
**1 passed / 0 failed / 0 ignored**, 188.33s, exercising both real SHA-1
and SHA-256 app-owned disposable repository lineages. The test includes
independent first commit, selected stage/ordinary born commit, noncurrent
branch create and atomic rename, lightweight and annotated tag, same-tip
symbolic switch and detach, exact original HEAD/main reflog preservation
through branch/tag operations, one legitimate same-tip append for each
navigation, receipt re-open/readback and failure after deliberate later
fixture log tampering. It verifies source raw index and worktree bytes
remain as expected throughout. This is actual normal executable proof, not
only the standalone native primitive probe. Full integrated CI and
cross-platform formal release acceptance are still separate.
