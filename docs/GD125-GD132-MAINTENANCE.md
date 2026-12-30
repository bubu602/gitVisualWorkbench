# GD-125 / GD-132 bounded maintenance diagnostics

V3 reference physical pages 166 and 173 were reviewed. The actual desktop route
is the sidebar **维护诊断 · 对象空间 / 校验包**, which opens a split query/results
dialog and allows the user to choose a discovered pack index. The application
does not provide a free-form path input. It never executes maintenance or
writes any result into the repository.

## Scope and safety

- Ordinary in-place bare or non-bare Git layout and direct object storage only;
  shared worktree metadata, alternate stores, reftable, unsupported filenames
  or layouts, and inaccessible paths fail closed. Replaced objects aren't applied.
- At most 64 MiB / 10000 source files in a no-follow bounded capture. Git runs
  on a newly initialized independent bare copy, not the source. No source
  Git config, ref, hooks or remote are used for diagnostics. Git command and
  process budgets still apply. After querying, capture is repeated and a
  changed store is rejected.
- GD-125 reports loose and packed file **logical byte lengths**, not guessed
  filesystem allocation. Git count-objects determines object/pack counts and
  prune-packable count. Units are presentation choices over captured data.
  Nonzero/unrecognized garbage is rejected, never shown as zero.
- GD-132 runs bounded verify-pack -v for a strictly selected hash-named pack
  and its associated index. A missing or corrupt pair never publishes verified
  object rows/offsets. Output is normalized to safe numeric and OID fields;
  no raw Git stderr, repository content or external paths are exposed.
- Existing cancellation and repository generation guards apply. Leaving
  the history page suppresses late dialogs; new selections use fresh queries.

## Acceptance evidence to execute

- GD-125-A: actual Qt unit change on identical captured pack count and bytes;
  real-protocol loose/packed tests in SHA-1 and SHA-256.
- GD-125-B: real-protocol inaccessible object directory returns failure, not
  capacity zero. The desktop presents the core error in existing status area.
- GD-125-C: actual Qt navigation away discards late dialog; real-protocol
  stale tree ID rejected. Core fixtures assert source files unchanged.
- GD-132-A: actual Qt pack selection and report with positive byte offsets;
  dual-format real-protocol successful verification.
- GD-132-B: dual-format real-protocol truncated and missing packs publish no
  verified rows; actual UI renders the typed failure with selected pack name.
- GD-132-C: same session generation/navigation checks and no-source-change
  assertions as GD-125. Full cross-platform UI visual and failure-path testing
  is still needed before marking the screens V3 accepted.

These are bounded diagnostic slices, not full GD-124 integrity, GD-133 index
reading, GD-122 maintenance, or support for all large and shared repositories.
