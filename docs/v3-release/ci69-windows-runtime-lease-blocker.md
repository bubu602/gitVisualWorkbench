# CI69 Windows runtime sharing remained blocked

Actual CI69 Windows source job 163132101730 observed NTFS and an installed
Git executable link count of four. In the separate inert two-link fixture,
the preexisting writable opener and original WRITE/DELETE requests were
denied with Win32 error 32, as was the alias WRITE request. The alias
DELETE-capable open was accepted. No accepted handle was used to mutate,
rename, or unlink a file. Byte/identity and namespace readback remained
unchanged. The mandatory original primitive result and all executable,
loader, crash-durability, installed-package and production write authority
flags remained false.

Microsoft's [IoCheckLinkShareAccess documentation](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/wdm/nf-wdm-iochecklinkshareaccess)
describes a distinct link-sharing access structure and a kernel-mode flag
that can force ordinary stream-sharing delete checks independently of link
sharing. This is not an additional user-mode CreateFileW sharing flag.
[FindFirstFileNameW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-findfirstfilenamew)
enumerates hardlink names; enumeration is not an atomic namespace freeze.
The CI evidence is consistent with link-specific DELETE exclusion and
stream-level WRITE exclusion; it does not prove the rules for every NTFS
configuration or actual unlink/rename semantics.

The supplemental diagnostic keeps both original mandatory sharing checks
and their failure semantics unchanged. It records reverse alias-only
DELETE opens, simultaneous read leases on the two known names (identity
and link count checked), and independent single-link-copy WRITE/DELETE
sharing checks. Each attempted open is independently recorded as accepted
or denied, with exact denial code. Native outcome is not yet observed.
These tests use only newly-created inert fixture data, never a runtime
executable or user path, and issue no mutation through probe handles.
Even a positive dual-name result would establish only the fixed fixture
while both names are held, not that new aliases cannot appear or that
every real runtime path, DLL dependency, or loader identity is frozen.
The next production design must separately establish a protected
single-link runtime/dependency set, complete trusted identities,
loader containment, exclusion, crash/readback proof, and independent
installation approval. Do not enable Windows ordinary writes based on
either the supplemental experiment or the successful byte readbacks.
