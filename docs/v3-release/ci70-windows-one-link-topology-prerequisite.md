# CI70 Windows file sharing: fixed known names are not installed topology proof

Native Windows source job 163149171246, verified candidate
3b869deb161d91753b313f7907cd79013078d3109b429f707beddc0ab60bb010,
produced the following actual inert NTFS fixture result:

| Held FILE_SHARE_READ-only handle(s) | Original WRITE | Original DELETE | Alias WRITE | Alias DELETE |
| --- | --- | --- | --- | --- |
| Original only | 32 | 32 | 32 | Accepted open |
| Alias only | Not repeated | Accepted open | Not repeated | 32 |
| Both known names together | 32 | 32 | 32 | 32 |

The independent single-link synthetic copy also denied both WRITE and DELETE
opens with error 32, and all controlled fixture identities and bytes were
rechecked. Preexisting writer exclusion was 32. Accepted access was never
used to write, delete, rename or unlink any original/alias file. Primary
mandatory result was false and the diagnostic test failed; no production
authority, installed package, dependency closure, loader containment or
crash durability was established.

The dual-name result is important only for the exact known two-name fixture.
It does not freeze alias enumeration and does not establish one-link
topology for the actual installed Git runtime. A read-only handle, observed
one-link count and digest are insufficient unless additional namespace
protection has been independently established. See CI69 blocker and
Windows ordinary writer next gates for platform boundaries.

## Next independent diagnostic

Separately create a fresh single-link inert file under the existing protected
random NTFS fixture directory. Hold its read-only sharing lease, observe
same exact physical file ID and link count, then attempt one native
CreateHardLinkW for a new name only within that private synthetic directory.
Do not perform any DELETE or WRITE access, do not access a real executable,
and do not remove either name. Report acceptance separately from failure
code, actual link count of the still-held original, and same-file identity
and bytes through actual read-only reopens. An accepted late link is direct
evidence against reliance on one-link count at acquisition. A denied call
is only that tested operation and ACL/profile, not a general freeze.
No supplemental outcome changes the mandatory five primary sharing
exclusion checks or the existing failure return. All installed/production
flags remain false. This supplemental native outcome is not yet observed.

## Fail-closed installed prerequisite

Do not use the current PATH executable or enumerate aliases with the intent
to "fix" a real installed runtime. Before even considering production writer
integration, require independently approved signed/pinned full vendor
distribution, exact local fixed NTFS protected private install root with no
reparse or unsafe component, a reviewed allowlisted complete runtime manifest
and no unexpected executable/helper/library/support inputs. Anchor parent and
all files with no-follow handles, require independent distinct file IDs and
NumberOfLinks==1, verified ACL/owner, complete byte digests, and exact repeated
namespace/identity checks. This is necessary, not sufficient: establish
separate prevention of late aliases, executable and dependency loading
outside approved manifest before code execution, a bounded threat model
(including explicit exclusion of untrusted same-user/admin/kernel actors if
not contained), and independent crash-durability proof. If no effective
namespace/loader enforcement exists, fail closed. Never self-enroll an
observed runtime as trusted or enable broad Windows writes from an inert
diagnostic. No installed topology proof is currently asserted.
