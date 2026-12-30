# GD042 / FLOW11 explicit mainline private candidate (partial)

The previous ambiguous merge revert route continues to refuse merge commits.
An explicit request now binds the observed current HEAD, selected two-parent
merge OID, one-based mainline number, exact parent OID and positive selection.
The desktop presents a separate chooser with complete parent IDs and no
preselected parent; prior comparison choice never authorizes a mainline.

The new Linux-only bounded path requires build-pinned Git, direct ordinary
repository identity and complete non-shallow graph, no external alternates or
grafts, and a separate captured object-store copy (no source alternate).
It accepts bounded regular portable ASCII root paths, no attributes, links,
gitlinks, nested path or case aliases. Native `revert --no-commit -m N` runs
only in a fresh private worktree with isolated fixed config, no external
helpers/hooks and no ambient author/signing. An independent native
`merge-tree --merge-base=<merge> <current-head> <selected-parent>` computation
must exactly agree with the actual index's candidate tree or ordered conflict
stages. Clean candidates get a deterministic ephemeral commit with exactly
current HEAD as its parent, checked separately with native revision/tree
queries. Conflict candidates expose actual independently matched stages and
no commit/tree ID. Source object snapshot, physical identity, current HEAD,
config and graph boundary are rechecked. No source index/worktree is used
for the operation and no source refs, objects, remote, history or config
are written. No confirmation ticket, publication, continue or abort route
is issued. Any actual source write would require a separate reviewed,
fresh authorization mechanism not provided here.

The existing FLOW11 dual-format protocol fixture includes both mainline
choices on a published local disposable merge, inconsistent parent and
ambiguous decline, and later actual conflict compared to exact 1/2/3 stage
object IDs. It verifies source and bare receiver snapshots unchanged around
all product queries. A compiled Git pin is required for the positive path;
the mandatory pinned suite rejects missing pin. Existing external fixture
writes remain explicitly external, not app progress.

Actual standalone native Git 2.56.1 disposable primitive: 6/6 passed
(SHA1/SHA256 × mainline1 clean, mainline2 clean, later mainline1 conflict).
The exact product IPC and Qt route have not been built/run in this source-only
wave, and no installed, signed or full FLOW11 acceptance is claimed.

## Exact integrated native proof

Wave21 exact source `e95bc9cbbe93d1699878677080d07d0d45be424deaeee0e3eb1405fb1205d13d`, actual pinned normal core `flow11_merge_revert::` 1/1 passed in 12.67s both SHA formats. Both explicit selected parent mainlines produce independently verified native private candidates; ambiguous/wrong parent and old selection refuse, later actual conflict is represented by exact native stages, entire ordinary source and controlled receiver unchanged. Product SHA256 `576455e868e0f6c6451a14799a06ce465bca57c44ed6770082556a9d02791c8d`, protocol `7aff728af3ef38a61066fca31f1ecd15f8715cc6c88cd1cec6cd218e4f57123f`. Private candidate proof only, not an ordinary app source inverse commit or full installed workflow.
