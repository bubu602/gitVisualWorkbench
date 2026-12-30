# GD046-C · one-shot actual private replacement (partial scope)

Existing strict Linux, build-pinned Git 2.56 private first-mapping route only.
The inventory remains read-only; source replacement namespace creation and
overwrite remain disabled. The intended private mapping is not created at
prepare. Exact current raw object identities/types/bytes and physical full
source snapshot are checked in an independently copied private object store.
A positive prepare returns a random opaque session token, not a durable
source task or executable permission.

Confirm must match the exact selected OIDs, repository, token and immediately
following generation. The dispatcher removes the original offer before
starting worker even for an invalid, canceled, or failed confirmation.
Any other query, idle explicit cancel, or newer request during prepare
retires authority. A rapid second confirm while first runs returns BUSY,
not cancellation of the first; after completion it returns stale. Confirm
rechecks the full source seal/raw object types and hashes before the existing
native no-force private replace and verifies exact private ref readback,
raw original objects, object set, fsck and source unchanged. Only one
one-shot-consumed private receipt can be returned per prepared selection.
The private scratch still releases afterward, and no active or durable
source mapping is created.

The UI requires explicit separate confirmation, synchronously retires the
button on its first click, and explicitly discards unused prepared consent
on cancel. Result is an ephemeral native private proof, not a source task.

- Actual standalone Git 2.56.1 SHA-1/SHA-256: both native private first
  mapping, exact raw commit rehash, ref readback, duplicate native no-force
  refusal, complete source bytes unchanged (2/2 primitive only).
- Product IPC source
  `replacements::actual_first_replacement_private_ref_readback_raw_objects_source_unchanged_both_formats`
  now two actual adjacent confirmation frames, exactly one success and
  BUSY/stale second; same token replay refused, forged/idle-canceled/stale
  worktree selection refused, fresh token differs. Existing unsupported
  pin, type mismatch, missing, occupied, cyclic and inventory assertions kept.
- Qt source `replacementPrivateRapidConfirmationActual` both hashes,
  genuine selected native prep and two actual button activations in one
  event turn; synchronous disable, exactly inventory/prep/confirm three
  product requests, one matching consumed native private receipt, actual
  GD046 form/receipt capture, full source snapshot unchanged.
- Diff checks passed; no heavy build, full native IPC/Qt runtime, schema
  descriptor, cross-platform CI and installed formal acceptance pending.
