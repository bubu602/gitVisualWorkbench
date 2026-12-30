# GD-129 / GD-130: existing derived-index verification

Reviewed V3 physical pages 170–171. The ordinary repository sidebar
maintenance entry opens actual statistics and then **验证提交图索引** or
**验证多包索引**. Neither endpoint creates, rewrites, expires or repairs
an index. The UI distinguishes absent, verified, top-only and unverified
states, and displays actual layer / referenced pack identifiers.

## Bounds and authorization

- Same direct, ordinary in-place object storage and 64 MiB / 10000 total
  source-file limits as prior diagnostics. No source Git config, refs,
  alternate stores, hooks or network. Exact no-follow captures into
  new private Git storage, then compare the source capture again.
- GD-129 supports a single existing commit-graph or split chain of at most
  16 exact hash-named layers. No arbitrary paths are accepted. The source
  chain only identifies exact in-place files. `git commit-graph verify
  --object-dir=objects --no-progress` runs within the copy; top-only adds
  `--shallow` and prior layers are explicitly marked not checked.
- GD-130 supports a single existing MIDX v1 (incremental MIDX chains are
  unsupported). Validate the bounded chunk directory and complete PNAM
  path table first; only exact captured hash-named pack/index pairs pass.
  A malformed/path-bearing compact index is rejected before Git sees it.
  `git multi-pack-index verify --object-dir=objects --no-progress`
  runs against the isolated copy. Results show actual indexed pack count
  and exact IDs, not a guessed count from directory contents.
- Aggregate verify failure does not claim individual layer/pack success.
  No raw stderr, path-bearing records or content are emitted. Detailed
  source progress, graph-node/parent-edge counts, and named individual
  failure localization require additional safe diagnostics and are not
  represented as completed V3 functionality.

## Acceptance mapping

- GD129-A: dual-format fixture creates actual split chain, verifies full
  and top-only, checks layer flags. Qt test observes existing graph verify.
- GD129-B: dual-format and actual Qt missing state; no index auto-created.
- GD129-C: generation-bound requests, actual UI late navigation, source
  snapshot and index/worktree byte assertions.
- GD130-A: actual dual-format MIDX write in test fixture and verification
  in independent diagnostic copy; actual Qt existing-index dialog.
- GD130-B: missing state in core and Qt without generating index.
- GD130-C: generation-bound UI and byte snapshots; malicious PNAM path
  fixture refused, original malformed store unchanged.

Native integrated Qt and package verification remain required for final V3
acceptance. The design's richer summaries and raw/progress views remain
explicitly limited as described above.
