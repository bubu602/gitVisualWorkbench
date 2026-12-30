# Additional V3 maintenance slices: GD-127 and GD-133

Reference designs on physical pages 168 and 174 were reviewed. Both are
reachable via the existing object-space diagnostic from the repository sidebar.
They use the same bounded, no-follow, isolated copy used by GD-125 and GD-132.

## GD-133: Read pack index

Runs Git show-index with the captured index as standard input and explicit
SHA-1/SHA-256 format. The associated pack and index must first pass verify-pack
on the same independent copy. Every reported OID and offset is cross-checked
against the complete verified pack rows; CRC32 syntax is validated and legacy
missing CRC is presented as unavailable. A missing, truncated or damaged
pair publishes no OIDs, offsets or CRC values. The full selected OID and its
verified type/size open in a local detail dialog which preserves index rows
and scroll position.

- A: dual-format real-protocol recorded OIDs/offsets/CRCs against verify-pack;
  actual Qt selection and detail test.
- B: dual-format fixture truncates index and removes associated pack; no
  verified records. Actual Qt truncation path asserts no offset rows.
- C: invalid selection is rejected by core, Qt leaves page during request and
  suppresses late result. Source fixture unchanged outside deliberate test
  corruption/restoration.

## GD-127: Preview verified duplicate loose objects

Only the dry-run form of Git prune-packed is invoked on a private bare copy.
Each associated pack must first pass full verification. Dry-run candidates
are independently compared with the intersections of captured loose-object
names and verified pack OIDs. A mismatching result, damaged/missing pair,
unrecognized storage, or changed snapshot blocks preview. Limit: eight packs,
5000 verified objects/loose rows, 64 MiB/10000 files overall. No execution or
deletion, no reusable cleanup authorization, no interaction with unreachable
object pruning. The dialog provides verified candidate locations, retained
loose objects, presentation-only candidate filter, and fresh preview.

- A: SHA-1/SHA-256 fixtures use repack without deletion to leave true
  duplicates, run dry-run and assert original objects still exist and
  the full source snapshot is unchanged. Actual Qt lists candidates and
  checks loose file survival.
- B: broken pack causes refusal rather than index-only inference; tested
  through core and desktop status.
- C: stale repository tree rejected; Qt leaves page before request returns
  and does not apply old dialog. No executable submit is offered; refresh
  always starts fresh.

Native Qt and package acceptance are tracked separately; do not treat code
presence as full visual, platform, or cross-page V3 acceptance.
