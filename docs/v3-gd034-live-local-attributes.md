# GD034 current local index/worktree attributes

The immutable commitment/tree attribute query is unchanged. New typed 858/859
read-only current-path query selects an actual direct ordinary files-backend
worktree including unborn, bounded missing/regular selected path with internal
ASCII spaces and exact case, and explicit local-rule scope. It reuses the
GD033 anchored local-rule/index observation with only fixed attribute-specific
names instead of ignore names: ancestor .gitattributes files and
.git/info/attributes. No generic user rule path, source Git process,
source target content read, external/user/global/system attribute file or
driver/filter execution. The existing GD033 query's semantics are unchanged.
Unsupported case-folding, sparse, includes, redirected worktree, bare,
sequence, symlink/alias/directory ambiguity and foreign locks refuse.

Raw DIRC index (or genuinely absent unborn index), direct HEAD/ref state,
physical identities, selected path metadata, fixed local config and applicable
live attribute files are captured and rechecked; complete bounded source
object files are copied and rechecked. Independent native bare object copy
(no alternates, source config/index/refs/target data) gets exact raw index,
a generated worktree, applicable raw live rule files and local info/attributes.
For every staged ancestor attribute file, native index membership, selected
stage-0 regular blob OID, raw type/size/native hash-object and bounded rule
bytes are verified. The source files are never executed. Native
check-attr --cached and normal check-attr --all, plus explicit fixed
diff/text/binary/filter/merge/eol/encoding/ident/crlf lookups, produce
strict selected-path NUL rows. Native cached/live lookup correctly uses
staged attribute fallback when the live rule file is missing. Staged-only
does not capture current live rule contents; it still observes selected
path metadata, current index, local info attributes and context.

Each scope returns all specified rows and explicit fixed unspecified states,
with existing attribute redaction and bounded source rule digest/blob/
presence and conservative redacted line excerpts. Rule-file inventory
is applicable source files, not a claim of precise rule provenance per
attribute (native check-attr does not supply that). The native "set"/"unset"
tokens may also be explicitly assigned string literals; label the actual
native token rather than infer a boolean. Explicit assigned "unspecified"
visible in --all is distinct from an unspecified fixed name omitted by --all.
None of driver, conversion, or binary classification behavior is performed
or inferred merely from an absent text setting. Local-only scope explicitly
excludes external/system/user attributes even if configured.

Qt real current-file attribute entry, selected path and consent/staged-only,
index vs working native values, generic driver meaning (not execution),
separate empty-state, bounded redacted source-rule view and decoded/redacted
native fields without rerun. Response requires exact current request/tree/
HEAD/selection mode; old responses never authorize a write.

## Evidence

Actual independent native disposable source-vs-copy oracle **8/8**:
SHA1/SHA256 × staged/working × all/fixed fields, with staged root differs
from live root, missing nested live .gitattributes falling back to staged
blob, info/attributes priority, literal set and unspecified values, and raw
index remaining exact. Native primitive only.

Mandatory product test source
`attr_object::actual_live_index_and_worktree_attribute_layers_local_only_both_formats`
covers unborn missing index, actual staged/live divergence and fallback,
typed fixed and all fields, masked sensitive rule/attribute, configured
external attribute/driver not executed, no-rule, staged-only including
unsafe live rule not read, invalid context/path/locks, born reopen and
complete source snapshots. Real Qt source test
`liveAttributeLayersActualNative` has both hash rows and optional actual
source-built GD-034 capture, including observed staged-vs-live difference
and actual rule-file evidence. Schema descriptor/diff checks passed.
New exact native product and Qt execution remain pending; no formal installed
acceptance claim.
