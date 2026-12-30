# GD046 first native replacement mapping: private-only safety boundary

The existing GD046 inventory reads direct loose and packed replacement refs and
raw original/replacement types without applying a mapping. It remains
unchanged. A new separate explicit typed preview (802/803) accepts only two
complete nonzero object IDs in the same currently opened ordinary repository;
no revision expansion, command line, overwrite, ref-name input or source
execution capability is accepted.

On the existing bounded direct Linux/Git 2.56 native private-preview profile,
the executable is copied and attested against the build-pinned SHA-256. The
complete source tree and metadata are captured before/after with bounded
no-follow physical identity + byte digests. The independent generated bare
cache has no source alternate, source config, source refs, index or
worktree. It uses copied bounded actual object files (matching captured
source bytes), a private synthetic current-tip ref, native complete object
catalog and native strict fsck. Each selected existing object has independent
raw type/size/content and native hash-object verification, and its SHA-256
payload proof is returned. Missing/mixed-type objects, occupied source
mapping and selected replacement chain cycle are typed refusal statuses.
Any existing mappings prohibit first-map native preview even if the selected
mapping is otherwise absent.

For the only supported positive case, the private native `git replace`
builtin creates the exact absent `refs/replace/<original>` without force,
with hooks disabled and the normal global `--no-replace-objects` flag still
enabled. The resulting private direct ref bytes and native ref readback are
checked against the expected one-ref delta. Both raw objects and the entire
object ID catalog are rechecked, and private strict fsck passes. Complete
source image, direct mapping inventory, current HEAD and config are rechecked.
The private mapping is intentionally ephemeral; its cache is released on
return. Every result states `source_execution_allowed=false`. The existing
Qt inventory retains its disabled source write control and adds two full-OID
inputs, explicit private-only consent, actual typed preview and readback or
refusal details. Repeated previews may create separate disposable caches,
not source tasks.

## Why there is no source writer

A real `refs/replace` namespace changes external Git history/tree/blob
interpretation. Ordinary enrollment, first/born commit, ordinary index and
conflict writers, linked-stage guard, remote execution and rebase completion
all explicitly refuse this namespace; the existing verified backup/post-read
profile thus does not survive a source replacement publication. Dot's normal
Git commands deliberately use `--no-replace-objects`; that remains unchanged.
No safe general writer, post-publication GDA scope, durability policy, or
history-sharing proof is established for an arbitrary ordinary source. A
new-only ref CAS alone cannot solve those broader semantic/trust problems.
Production source write and overwrite remain closed. This does **not** meet
GD046-A actual source publication or GD046-C durable execution deduplication.

## Evidence and remaining actual verification

Pinned native disposable independent object-copy diagnostic: 4/4, SHA1 and
SHA256 × commit and blob pair. Actual private native absent ref readback,
raw rehash/readback, strict fsck, complete unchanged private object bytes
and source snapshot; duplicate native create refuses. A separate external
diagnostic native read in the disposable private cache (not a Dot command)
confirmed replacement interpretation differs when deliberately enabled.
Schema descriptor and whitespace checks passed.

New mandatory product source test
`replacements::actual_first_replacement_private_ref_readback_raw_objects_source_unchanged_both_formats`
covers actual repeated private-only request, selected raw hash/type oracle,
missing/mismatch/self-cycle, actual externally established occupied and reverse
cycle, existing direct inventory and complete source snapshots. Existing
inventory test remains unchanged. New exact product binary/Qt execution and
formal installed acceptance remain unverified; no native build in this wave.
