# GD027 ordinary selected move — actual private proof, source write blocked

## Native blocker: even an existing protected destination directory is not sufficient

The original GD027-A asks that a selected tracked source path disappear,
new target exists, and the real source index reflect the path move.
Linux anchored `renameat2(..., RENAME_NOREPLACE)` atomically refuses an
occupied **destination**. It does not take the expected **source** inode or
content as a compare-and-swap argument. A retained no-follow regular source
FD and exact same-mount protected parent descriptors do not bind the name
to that inode after the last pre-syscall comparison. A routine external
editor's atomic replacement in the interval can make the app remove/move
a different source inode, even though target was genuinely absent. Neither
cooperating Git HEAD/index locks nor a new-only backup prevents this;
detecting the wrong inode after moving it is already too late. An exchange
or compensating rename can displace another subsequent external winner.
This is the same reason the existing ordinary file-delete review has no
source unlink/rename entry. An app-owned same-UID directory is not a
separate OS-exclusive filesystem writer boundary against external editors.

Further, moving the filesystem name and publishing the index are two
separate irreversible steps. A durable Unknown record can describe partial
outcome after interruption but cannot make these operations one atomic
multi-resource transaction. New parent directory creation adds another
persistent state; narrowing to an existing empty parent still does not
solve the source inode CAS.

Actual deterministic disposable diagnostic:
`python tools/probe_ordinary_move_source_cas.py -v` — **3/3 passed**.
The expected destination winner is untouched (EEXIST); exact source
descriptor remains readable but NOREPLACE moves a different replacement
inode; actual SHA1 and SHA256 Git index remains original after filesystem
move with the index lock held. The diagnostic treats the observed hazard
as evidence of the missing native safety primitive, not product success.
No actual ordinary source rename, move, index write, cleanup or rollback
is offered or implemented. No existing write authorization is weakened.

## Selected private native evidence (stronger than generic fixture)

The new normal read-only action accepts one exact selected regular indexed
source and one distinct destination under an already existing empty,
owner-controlled, same-mount ordinary directory. Source and destination
literal raw path keys, exact parent identity and metadata, no case aliases,
no index overlap, source index/object/type and selected working bytes/mode,
both paths' attribute absence, fixed installation Git, repository metadata
and complete raw index are verified. Only selected working bytes are read;
unselected destination contents are not read. No new directory in source.

A generated private repository copies the actual raw index and selected
blob material. The real native `git mv -- <selected> <target>` executes
only there (no force). Actual new native index catalog and raw records
must retain every unrelated entry byte-for-byte; old selected path absent,
new index entry exactly original selected blob OID and mode, and private
file identity/bytes retained across the move. Native HEAD remains fixed
in the original candidate. Private inode/stat fields may differ in an
independent replay; no raw selected-stat equality is claimed.

Explicit private empty 0700 vault stores bounded original raw index,
selected object bytes, original target/parent and source digest bindings
and immutable private receipt. A separate native private repo reconstructs
the raw original index and selected blob from the **stored** archive
without source alternate, replays private native move, and independently
confirms the exact logical path/object/mode and all unrelated index entries.
This is a durable selected raw-index/selected-blob backup, **not full GDA**
or a source execution ticket. Explicit one-shot fresh read-only recheck
verifies durable material and the exact original source/destination
conditions; stale source or target reports mismatch without any mutation.
Every response carries execution_allowed=false; no source confirmation or
execute endpoint exists. Qt attaches this route to actual selected-path
preflight only, then explicit consent, private backup and recheck.

Standalone native SHA1/SHA256 private move primitive passed 2/2 for an
index with a staged selected executable blob and another unchanged index
member, without a source alternate in reconstructed repository. Product
IPC source test:
`ordinary_file_delete::ordinary_selected_private_native_move_durable_recheck_no_source_write_both_formats`.
Includes occupied destination refusal, exact selected staged blob and
mode, private native move proof, independent durable raw backup, recheck
single use, external target-directory content change and source snapshot
unchanged. Product native/Qt/install testing pending; original actual
source-move GD027-A remains blocked, never counted complete.

Actual exact normal pinned native `d84a29fec89442fd308ab8897dd41988ae5751a471d667124db0670ec7cd8881` dual-format private selected move/replay and source preservation passed (4/4 group 26.49s). Core SHA-256 `76606b418a4f5de4575b17b664927faa69897547dab6b4df2ccfa066e57d483f`, protocol harness `5ba851f586dc955917dcd10be66e9e33f58a9092abeaf2bea38cb2b54040b004`. This verifies actual private native path and independently reopened durable archive, exact existing source/destination and no source mutation. It does not satisfy original live GD027-A: absence-only rename cannot guarantee source inode against concurrent replacement and source/index cannot be atomically committed. Existing fixture-only A remains unchanged; execution remains disabled and no formal acceptance.
