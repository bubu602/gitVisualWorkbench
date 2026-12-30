# GD226 — Actual remote result verification (controlled local endpoint)

The application-owned transfer dialog and its task-audit recovery entry now
offer a separate explicit live remote result check. The target is the fixed
registered bare receiver's refs/heads/main and the expected commit comes from
the durable submitted transfer receipt. Only these opaque workspace/plan IDs
are inputs. The executable must match the installation pin, Linux only; an
ordinary opened repo, missing receipt or unrelated target is rejected.

The operation runs actual native Git ls-remote --exit-code --refs . refs/heads/main
inside the exact enrolled receiver. The file-only transport uses only a
temporary private child-lookup directory of independently pinned Git copies.
No generic URL, SSH/HTTPS, helper, redirect, credential, user-supplied command
or external endpoint is accepted. Native advertisement is independently
compared with a stable actual loose main and strict fsck; the receiver
directory/object/ref identities, metadata and byte snapshot are verified
before and after, with a repeat ls-remote / upload-pack advertisement.

- Match: actual result equals expected commit; use the separate existing task
  receipt verification, then the explicit GD227 upstream review. No resend.
- Changed: actual other commit; return to difference review, never force.
- Absent: native exit 2, empty stdout and independent verified absence; return
  to publication review, no automatic resend.
- Unknown: secure query could not be established, malformed/nonzero result
  other than explicit absence, failed integrity or changed target identity.
  Keep the sent task and expected commit; no claim of absence or success.

The response identifies the target receipt, task sequence and query timestamp.
This query creates no task/ticket, changes no task outcome, writes no existing
repository or remote ref, and never retries a transfer. Existing separate
receipt recovery is still available; a matching live result does not itself
promote the task to Completed. The UI ignores responses for other request IDs
or generations and disables upstream continuation on changed/absent/unknown.
