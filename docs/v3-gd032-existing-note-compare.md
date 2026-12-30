# GD032-B existing default note conflict: actual comparison and retained draft

The existing strict first-default-note source writer is unchanged. Existing
`refs/notes/commits` or its history still refuses create/overwrite/append.
New separate typed 838/839 read-only comparison accepts the previously
observed exact target commit OID, expected default notes tip and expected note
blob OID, and a bounded user-entered draft with explicit compare-only intent.
No force, source ref update, new note object, write plan/receipt/challenge,
overwrite authorization, durable mutation task or replay is available.

The actual direct files-backend source context and physical repo identity,
current source ref snapshot (including exact loose/packed default-note tip),
raw index physical snapshot, fixed local config and bounded complete object
files are captured and rechecked. Native Git runs only in an independent
generated complete copied object store, no source alternate, source index,
source config, or worktree contents. Existing selected target and notes-tip
commit and exact note blob raw bytes are independently native rehashed;
the bounded notes tree has exactly one matching selected target blob.
Only the already observed note tip is installed as a private ref with
hooks disabled and expected-absent, solely to verify actual native
`notes --ref=commits list/show <full-target>` against the independent
raw note object. No note edit is even rehearsed. The source objects, refs,
raw index and config are rechecked. A changed tip or blob refuses; no
automatic refresh or overwrite. The observational scope does not promise a
source lock or a read of unrelated working file contents.

The response binds the draft SHA-256, the original target/tip/blob, and
actual native original verification. Original text is returned only if
allowed by existing note redaction and control-character policy; sensitive
originals remain masked and equality is unavailable (no extra length/digest
disclosure). Sensitive/malformed drafts refuse. No draft content is returned
by the core. Equality is exact UTF-8 payload bytes, not display normalization.

Qt's actual existing note viewer offers a separate original-vs-draft dialog:
original read-only, edited draft plain text, explicit independent compare
and disabled overwrite control. Only one transient tree+commit-scoped
draft is held in that MainWindow instance (not persisted or logged);
it stays available through a stale tip/error and fresh observation of that
same target. On success, current generation/selection/expected tip/blob,
draft digest and typed comparison proof must match. Edits invalidate the
displayed result; repeated compare is read-only, never a source task.
Explicit discard clears the bound draft. New repository/object selections
do not receive the old result or automatically receive the unrelated draft.
An exact source mutation is deliberately not provided.

## Evidence and remaining actual verification

Disposable native independent object copy oracle 4/4 (SHA1/SHA256 × loose/
packed refs): original Chinese UTF-8 with spaces/no forced newline, selected
commit/notes-tip/blob exact raw rehash, private native note list/show, source
complete bytes unchanged despite staged/live divergence. Prototype only.

Mandatory exact product test source:
`commit_note::existing_default_note_exact_original_draft_comparison_never_overwrites_both_formats`
covers actual source native prior note, original/raw proof and identical or
different drafts, repeated read, wrong target binding, sensitive draft,
packed ref, actual external note winner and stale request, fresh query with
same draft, foreign note ref lock and masked original. Complete source
snapshots unchanged around all comparisons. New actual Qt test source
`existingNoteComparisonPreservesDraftAndBlocksOverwrite` has SHA1/SHA256
rows and drives the real product viewer, compare, actual source fixture
winner, stale refusal and fresh retained draft. Schema descriptor and
whitespace checks pass; exact new product/Qt execution remains pending.
This advances GD032-B only, not full existing-note editing or installed
formal acceptance.
