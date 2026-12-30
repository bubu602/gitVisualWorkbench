# Formal V3 object and reference wave — scope and evidence

Reference: supplied GitDock-V3 PDF physical pages 123 and 137 and corresponding GD-082 / GD-096 SPEC sections. Both reference pages rendered and visually inspected. This is a functional Qt dialog adaptation, not a pixel-complete implementation of the full workbench layout.

## GD-082 — reference name check

Two explicit modes, local branch and full branch/tag reference. Git's fixed grammar validator is run outside the source repository with no user-controlled options; no special checkout expression or automatic normalization. Bounded files-backend loose/packed namespace observation distinguishes no known collision, exact, case-fold and hierarchy conflict. Collision does not imply creation authorization. External config includes and unsupported metadata layouts fail closed. Results identify the requested tree, mode and name; the UI discards a response outside its original active history page/session. No creation or ref updates.

Acceptance coverage: dual-format IPC fixture validates legal canonical name, packed collision, case/hierarchy conflicts, illegal expressions/fragments, late include rejection and source snapshots; Qt real button/input/result tests exercise legal and illegal input. The query/result are separate dialogs in this iteration: in-place validation and visual layout parity remain incomplete. The follow-up diagnostics wave adds a real delayed-result test covering this query.

## GD-096 — file object identifier (partial, safe fallback)

Normal installation reads only the exact ordinary blob at the already-opened immutable HEAD path, via a private Git object view. It hashes bounded raw bytes with a fixed `hash-object -t blob --no-filters --stdin` invocation, validates the resulting full OID against the immutable tree entry, and returns size/type and copyable identifier. The source worktree or index is not read or modified. No filters, content display, object creation or arbitrary command/options.

The intended raw live-file implementation is behind an unconditional normal-install deny gate: only an internal unit test directly exercises it in disposable repositories. The live path requires explicit confirmation, exact regular path membership in the opened immutable HEAD, capability-rooted bounded (4 MiB) capture with symlink / mount / metadata checks and a full recheck before publication. A deterministic unit test changes the observed file between capture and final recheck. Do not treat this as permission to open the live-worktree path in ordinary IPC; formal review of independent file authorization, identity and Windows/macOS behavior remains required. B (live change/stale), real desktop live path, repository filtering and the standard layout are not release-complete.

The normal dual-format IPC fixture checks committed OID while the live file differs, live-read denial, filtering/write denial, late include refusal and unchanged source/index snapshot. Qt copies the complete committed OID. This partial status must not be recorded as full GD-096 acceptance.
