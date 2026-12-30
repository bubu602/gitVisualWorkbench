# GD-122 actual private maintenance task simulation

The V3 page 163's task selector, task rows, and readback state have an
actual repository sidebar entry. It deliberately provides **independent
copy simulation / existing-index verification**, not source maintenance,
background scheduling or a source task ledger.

- Select existing multi-pack-index verification or a real Git
  `maintenance run --task=commit-graph --quiet --no-detach` task.
- For graph simulation capture bounded direct objects and validated
  ref/reflog OIDs, check visible source activity locks, create a new
  private bare copy, replay synthetic ref roots, and run the actual
  selected maintenance task. Read back generated graph layer files
  (bounded to 16 layers / 8 MiB) and verify the privately generated
  graph with real Git commit-graph verify. Missing output, unsuccessful
  task or readback is not presented as success.
- Existing multi-pack-index task uses the independently captured,
  path-validated GD130 verification. An absent MIDX is reported absent,
  never generated automatically. No external source path or raw process
  output is published.
- Compare source objects, roots and source index observations after the
  task. No source graph, refs, index, worktree, maintenance config or
  scheduling is written. No external writer protection guarantee.
- UI shows actual capture/task/readback stage outcomes; source history is
  explicitly not collected. The schedule checkbox is disabled, no
  auto-follow-up or source execute button.

A: real SHA-1/SHA-256 private commit-graph maintenance task generates and
verifies layers; source graph does not appear. Qt drives actual selector
and result. B: active fixture index lock produces typed paused result
before simulation, existing source bytes and lock unchanged. C: absent
or unverified readback never starts dependent writes, source snapshots
compared; native generation guard applies. Actual source task execution,
durable task history, concurrent maintenance coordination and scheduling
remain outside this bounded simulation and must not be called accepted.
