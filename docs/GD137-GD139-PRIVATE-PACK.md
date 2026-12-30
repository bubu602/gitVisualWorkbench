# GD-137 / GD-138 / GD-139 bounded local pack workflows

V3 physical pages 178–180 reviewed. Three actual sidebar routes work on
explicit selected commit OIDs or explicitly selected local pack bytes.
No network, shell, arbitrary backend file paths, source import or
overwriting output is offered.

- GD137 accepts 1–16 unique exact full commit OIDs, not raw revision
  expressions or arbitrary list-file commands. It captures bounded direct
  source object storage and runs actual pack-objects --stdout --revs
  on the private copy. This packages the selected commit closure
  (including reachable history/files) and may contain sensitive content;
  user explicitly chooses roots and explicitly chooses any local output.
  No automatic publication, sharing or upload. The source inventory is
  bounded to 5000 objects / 128 MiB uncompressed size, source capture
  64 MiB / 10000 files, encoded pack 384 KiB and index 192 KiB.
- GD138 accepts explicit user-selected ordinary bounded .pack bytes.
  Qt sends only read snapshot bytes, not an arbitrary path to core.
  Validate PACK header and count; real strict index-pack --stdin on a
  fresh independent empty target, no thin-pack repair or source alternates.
  Check reported hash against pack trailer, read back exact pack bytes
  and index, run actual verify-pack and cross-check object count. Output
  index stays private until explicitly saved to a new local filename.
- GD139 verifies input as above, compares verified object IDs against
  actual private copy of current target store for existing/missing counts,
  then runs unpack-objects -n --strict -q in a *different empty private
  target* and verifies that no loose-object directories were created.
  Recheck source object snapshot after comparison/dry-run. No formal
  unpack button, corruption is not ignored, changed input requires fresh
  preview. This is not a source import plan authorization.
- Generated pack and index each have actual SHA-256 and pack identity.
  The Qt user explicitly selects non-source/non-metadata directory and
  prefix; filenames append verified pack identity; existing files never
  overwritten. Each file is individually published/read back via GD135
  safe new-file output helper. Pair publication is not one atomic
  transaction; the user sees each individual path/status. No file is
  labelled complete if its publication/readback fails.
- Raw object content is included only in explicitly selected local pack
  output, not in diagnostic stats/UI logs. Source repository refs/index/
  worktree are never written.

A/B/C tests: real SHA-1/SHA-256 pack/index/unpack, generated pack/index
hash and object counts, actual current-target existing/missing counts
including an empty target fixture, invalid full OID and corrupted
trailer rejected, source byte snapshots unchanged. Actual Qt selected
commit, pack/index new-only save, external input index generation, unpack
dry-run, same-name collision and corrupted input refusal. Large/binary
streaming scopes, arbitrary object-list files, atomic multi-file group
publication, source import/authorization and native package acceptance
remain outside this bounded slice.
