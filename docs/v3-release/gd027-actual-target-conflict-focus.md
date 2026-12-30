# GD027-B/C: actual occupied or changed move target, return focus

Original physical page 68 / SPEC GD027 requires existing target be refused
without overwrite, focus return to the new path, and stale/occupied target
be displayed without deleting original files. Existing guarded native
private-index and anchored metadata preflight already observes exact source
and target but "修改选择" discarded the move selection and target, and generic
stale recheck returned only an error.

Retain existing ordinary source guard and no-overwrite policy. Actual
occupied/index-overlapping/unsafe target now explicitly blocks overwrite and
never offers the independent private move when target has a conflict. A
return-to-target action requests a *fresh* actual tracked key inventory,
retains the exact original source raw key only if still present and the
exact UTF-8 roundtrippable target, chooses move mode and focuses/selects
the target input. Missing source or unrepresentable target is not guessed;
raw read consent is not reused. An overwrite option is visibly unchecked
and disabled.

Separate metadata-only target comparison (request 902/response 903) binds
the exact original native preflight ID and full selected move input. It
reuses the same private native index, anchored selected path metadata,
config/identity and fixed-lock rechecks. Compare previous vs freshly
observed target seals/flags and other scope evidence. Expose only actual
previous and current target metadata, or explicit current unavailable
if guarded recapture fails; no invented current target or fresh plan.
Retire the original read-only plan; no source/private move, overwrite,
cleanup, backup or retry authorization. The dialog names actual source
and exact selected conflict target and can return to a freshly observed
target form. Existing generic stale recheck unchanged.

Metadata-only proof does not read target contents or prove identical file
bytes, does not inventory target parent siblings or certify an empty target
directory. The separate strict actual private move remains responsible for
its own empty-parent and source/index checks; actual source move still
disabled (GD027-A incomplete).

Added dual-format actual native disposable tests: occupied target,
wrong-ID/no-explicit-read refusal, unchanged occupied observation, old-plan
retirement, exact missing target appears via external fixture actor, actual
current regular metadata and no content disclosure or source changes.
Added dual-format Qt source fixture real occupied plan and explicit
no-overwrite; return target focus and original selected source via new
native inventory, external actor creates previously absent exact target,
typed actual old/current conflict and retired original, return exact
target focus again, cancel. Capture GD-027-occupied-target-blocked and
GD-027-target-appeared-conflict after actual receipt and control assertions.
Existing raw-consent/generic stale-target test preserved. Protobuf descriptor
and git diff checks pass; integrated native execution pending, no heavy
build or installed/formal release claim.
