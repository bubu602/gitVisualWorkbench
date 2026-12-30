# GD151–163 migration and external tools: bounded local evidence

This addition implements five typed request/reply pairs (181–185), real Qt input/result dialogs and real Git or OS observations. It is a **preflight-only subset**, not a claim of full connector or external application support.

| Screen | Actual supported scope | Explicitly unavailable / fail-closed |
|---|---|---|
| GD151 SVN | Source kind is locally validated, layout selection, command and executable presence, existing target emptiness | No remote access, clone, verified remote mapping or write |
| GD152 Perforce | Current snapshot/all revisions selection, local depot syntax, dependency observations and target emptiness | No server connection, revision count, sync or service write |
| GD153 Quilt | Explicit bounded series and patch bytes, safe relative names, exact order, author-presence flag, actual private Git cached apply-check/apply and private tree readback | Missing, unsafe, duplicate, unsupported option, oversized or failed items stop the queue; no commits, original index/files/refs unmodified; no quiltimport script |
| GD154 GNU Arch | Source identifier input, local command and tla file presence, target emptiness | No archive script or real archive content access |
| GD155 CVS import | Local cvs/cvsps observations, bounded author map row/duplicate/malformed line numbers (never return identity), target emptiness | No import or module history access |
| GD156 CVS export | Actual single-commit Git file and numstat observations, selected CVS/Entries marker visible locally | No target version match, conflict resolution, overwrite, CVS export, remote commit or multi-parent export |
| GD157 CVS service | Installed command / PATH file visibility | No service launch or configuration/history claim |
| GD158 filter-branch | Installed command / PATH file visibility and related local branch-comparison view | No history rewrite; branch comparison is not an equivalent replacement |
| GD159/160/161 | gui/gitk/citool local command and PATH visibility, related built-in workspace/history views | No external GUI launch, completion or history assertion |
| GD162 instaweb | Explicit local port, actual instantaneous IPv4 loopback bind/drop, command / server-file visibility | No retained listener, server process, browser, LAN or guarantee of future port availability |
| GD163 gitweb | Local command and PATH visibility, local preview-preflight entry | No deployment, service, public URL or history claim |

Every core call is repository-tree-bound. Source addresses/credentials and target paths are not sent to core. Dependency queries use a private Git context and fixed command names; no connector or other executable is invoked. The only network-related operation is an explicitly requested loopback bind/drop without accept or retained socket. Author identities are not returned. Quilt uses a bounded immutable private object copy with source snapshot verification and per-command cancellation, private cached index, strict sequence validation before apply. File input is explicitly selected by the user; no target file is written. Changing inputs requires a fresh result; no execution control is provided, so stale preflight cannot authorize execution.

Tests: actual SHA-1/SHA-256 local command evidence, author line diagnostics, strict Quilt sequence and tree equivalent to real fixture commit, refusal of traversal/missing/incorrect patches and explicit whitespace skip, actual CVS commit numstat, occupied/released loopback and invalid range, unchanged source snapshot. Native Qt runs are separately recorded; no non-Linux or release package claim.
