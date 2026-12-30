# GD048 / GD230 — Controlled ordinary missing-object fetch
This separate ordinary-source capability begins only after actual enrolled local
receiver advertisement and real private PACK transfer. The selected source's
strict direct ordinary profile must pass, local main/HEAD remains pinned, and
the remote candidate must be observed **missing** by native source object
query; external URLs, arbitrary source config, existing candidate replacement,
force/deletion or network transport are unsupported.

A fresh native receiver independently indexes the real full PACK, reads its
exact immutable pack and idx files, and verifies the candidate closure. A
second isolated receiver independently reproduces the exact pack/idx bytes,
runs strict index-pack verification and fsck, and checks any existing tracking
tip is a strict ancestor by native merge-base/count. The user separately
approves storing actual pack/idx bytes, a durable exact receipt, original
tracking value/absence and intended absent pack/idx names in the enrolled
private vault **outside the selected source**. Preparation never writes source
objects. A new one-time explicit confirmation is required.

The source object layout is narrowly checked: anchored in-place directory
capabilities, same mount and owner, no symlink/hardlinked/foreign/writable
metadata, bounded loose SHA object names and paired existing pack/idx filenames
(with an optional existing native reverse index only for an existing complete
pair). The import never publishes a reverse index; private native reproduction
explicitly disables reverse-index output. No alternates, promisor/multi-pack/commit-graph or unknown object directory
entries. Exact object and pack directory identities and existing entry metadata
are bound to the receipt. Any existing intended file, including identical
material, is rejected; unrelated existing pairs are never altered.

Linux anonymous O_TMPFILE stages both independently verified files in the
anchored pack directory without a named temporary path; both are fsynced,
read back, set read-only, and checked before the durable one-shot task claim.
Each final file is linked with an atomic no-replace native operation; pack
first, idx second, destination directory fsynced at each step. Unsupported
anonymous/no-replace primitives fail closed. Once linked, the product will
never remove or retry that object, even if the second link fails. The native
source must reproduce a verified candidate closure after actual pack/idx
publication and before the existing expected-old tracking lock/CAS with pinned
source HEAD; no source config, HEAD, index, worktree, existing objects or other
refs are modified.

The persistent task ledger records the single claimed attempt and exact receipt.
A partial object-only publication is Unknown. A restart readback verifies the
actual intended pack/idx independently, reports which immutable files exist
with exact bytes, verifies source closure if both are present, and reconciles
completion only if the actual tracking ref already equals the verified
candidate. It never imports, rolls back, deletes or retries on readback.
