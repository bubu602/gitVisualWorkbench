"""Actual Win32 namespace/identity observations in a NEW synthetic temp vault.

No production IPC or repository path input. A successful observation is NOT a
crash-durability certificate. No volume flush, privileges, or ACL relaxation.
"""
import argparse
import contextlib
import ctypes as C
from ctypes import wintypes as W
import hashlib
import json
import os
from pathlib import Path
import secrets
import sys
import tempfile

GENERIC_READ, GENERIC_WRITE, DELETE = 0x80000000, 0x40000000, 0x10000
READ_CONTROL, READ_ATTR, FILE_TRAVERSE = 0x20000, 0x80, 0x20
STATUS_OBJECT_NAME_COLLISION = 0xC0000035
SHARE_READ, SHARE_WRITE, SHARE_DELETE = 1, 2, 4
CREATE_NEW, OPEN_EXISTING = 1, 3
BACKUP, NO_REPARSE = 0x02000000, 0x00200000
ATTR_DIRECTORY, ATTR_REPARSE = 0x10, 0x400
INVALID = C.c_void_p(-1).value
FILE_ALL_ACCESS = 0x1f01ff


class SecurityAttributes(C.Structure):
    _fields_ = [("length", W.DWORD), ("descriptor", C.c_void_p), ("inherit", W.BOOL)]


class FileId(C.Structure):
    _fields_ = [("volume", C.c_uint64), ("id", C.c_ubyte * 16)]


class FileStandard(C.Structure):
    _fields_ = [("allocation", C.c_int64), ("length", C.c_int64),
                ("links", W.DWORD), ("delete_pending", C.c_ubyte),
                ("directory", C.c_ubyte)]


class FileTag(C.Structure):
    _fields_ = [("attributes", W.DWORD), ("tag", W.DWORD)]


class Rename(C.Structure):
    # Native union occupies four bytes even for legacy ReplaceIfExists BOOLEAN.
    _fields_ = [("flags", W.DWORD), ("root", W.HANDLE),
                ("name_bytes", W.DWORD), ("name", W.WCHAR * 1)]


class IoStatusBlock(C.Structure):
    # IO_STATUS_BLOCK union is pointer-sized; Information is ULONG_PTR.
    _fields_ = [("status_or_pointer", C.c_void_p), ("information", C.c_size_t)]


class NativeNtError(RuntimeError):
    def __init__(self, status):
        super().__init__("native NtSetInformationFile failed")
        self.ntstatus = status


class UnexpectedDenial(RuntimeError):
    def __init__(self, domain, code):
        super().__init__("unexpected native denial, not a successful no-replace proof")
        self.winerror = code if domain == "win32" else None
        self.ntstatus = code if domain == "ntstatus" else None


class Acl(C.Structure):
    _fields_ = [("revision", C.c_ubyte), ("unused", C.c_ubyte),
                ("size", W.WORD), ("count", W.WORD), ("unused2", W.WORD)]


class Ace(C.Structure):
    _fields_ = [("type", C.c_ubyte), ("flags", C.c_ubyte), ("size", W.WORD),
                ("mask", W.DWORD), ("sid_start", W.DWORD)]


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def denial(action, accepted_errors, domain="win32"):
    try:
        action()
    except (OSError, NativeNtError) as exc:
        actual_domain = "ntstatus" if isinstance(exc, NativeNtError) else "win32"
        code = exc.ntstatus if actual_domain == "ntstatus" else exc.winerror
        if actual_domain != domain or code not in accepted_errors:
            raise UnexpectedDenial(actual_domain, code) from None
        return code
    raise RuntimeError("native operation unexpectedly accepted")


def failure_observation(exc):
    return {"type": type(exc).__name__,
            "message": str(exc) if isinstance(exc, RuntimeError) else "native diagnostic failed",
            "winerror": getattr(exc, "winerror", None), "ntstatus": getattr(exc, "ntstatus", None),
            "errno": getattr(exc, "errno", None)}


class Native:
    def __init__(self):
        require(os.name == "nt", "Windows native runner required")
        self.k = C.WinDLL("kernel32", use_last_error=True)
        self.a = C.WinDLL("advapi32", use_last_error=True)
        self.nt = C.WinDLL("ntdll")
        self.bind(self.nt, "NtSetInformationFile", C.c_int32, W.HANDLE,
                  C.POINTER(IoStatusBlock), C.c_void_p, W.DWORD, C.c_int)
        self.bind(self.k, "CreateFileW", W.HANDLE, W.LPCWSTR, W.DWORD, W.DWORD,
                  C.POINTER(SecurityAttributes), W.DWORD, W.DWORD, W.HANDLE)
        self.bind(self.k, "CreateDirectoryW", W.BOOL, W.LPCWSTR, C.POINTER(SecurityAttributes))
        self.bind(self.k, "CloseHandle", W.BOOL, W.HANDLE)
        self.bind(self.k, "LocalFree", C.c_void_p, C.c_void_p)
        self.bind(self.k, "GetCurrentProcess", W.HANDLE)
        self.bind(self.k, "GetDriveTypeW", W.UINT, W.LPCWSTR)
        self.bind(self.k, "GetVolumeInformationByHandleW", W.BOOL, W.HANDLE, W.LPWSTR,
                  W.DWORD, C.c_void_p, C.POINTER(W.DWORD), C.POINTER(W.DWORD),
                  W.LPWSTR, W.DWORD)
        self.bind(self.k, "GetFileInformationByHandleEx", W.BOOL, W.HANDLE, C.c_int,
                  C.c_void_p, W.DWORD)
        self.bind(self.k, "SetFileInformationByHandle", W.BOOL, W.HANDLE, C.c_int,
                  C.c_void_p, W.DWORD)
        self.bind(self.k, "WriteFile", W.BOOL, W.HANDLE, C.c_void_p, W.DWORD,
                  C.POINTER(W.DWORD), C.c_void_p)
        self.bind(self.k, "ReadFile", W.BOOL, W.HANDLE, C.c_void_p, W.DWORD,
                  C.POINTER(W.DWORD), C.c_void_p)
        self.bind(self.k, "FlushFileBuffers", W.BOOL, W.HANDLE)
        self.bind(self.k, "CreateSymbolicLinkW", C.c_ubyte, W.LPCWSTR, W.LPCWSTR, W.DWORD)
        self.bind(self.k, "CreateHardLinkW", W.BOOL, W.LPCWSTR, W.LPCWSTR, C.c_void_p)
        self.bind(self.a, "OpenProcessToken", W.BOOL, W.HANDLE, W.DWORD, C.POINTER(W.HANDLE))
        self.bind(self.a, "GetTokenInformation", W.BOOL, W.HANDLE, C.c_int, C.c_void_p,
                  W.DWORD, C.POINTER(W.DWORD))
        self.bind(self.a, "ConvertSidToStringSidW", W.BOOL, C.c_void_p, C.POINTER(C.c_void_p))
        self.bind(self.a, "ConvertStringSecurityDescriptorToSecurityDescriptorW", W.BOOL,
                  W.LPCWSTR, W.DWORD, C.POINTER(C.c_void_p), C.c_void_p)
        self.bind(self.a, "GetSecurityInfo", W.DWORD, W.HANDLE, C.c_int, W.DWORD,
                  C.POINTER(C.c_void_p), C.c_void_p, C.POINTER(C.c_void_p),
                  C.c_void_p, C.POINTER(C.c_void_p))
        self.bind(self.a, "GetSecurityDescriptorControl", W.BOOL, C.c_void_p,
                  C.POINTER(W.WORD), C.POINTER(W.DWORD))
        self.bind(self.a, "GetAce", W.BOOL, C.c_void_p, W.DWORD, C.POINTER(C.c_void_p))
        self.bind(self.a, "IsValidSid", W.BOOL, C.c_void_p)
        self.bind(self.a, "GetLengthSid", W.DWORD, C.c_void_p)
        self.user = self.token_user()

    @staticmethod
    def bind(dll, name, result, *args):
        func = getattr(dll, name)
        func.restype, func.argtypes = result, args

    @staticmethod
    def check(ok):
        if not ok:
            raise C.WinError(C.get_last_error())

    @contextlib.contextmanager
    def handle(self, handle):
        if handle is None or handle in (0, INVALID):
            raise C.WinError(C.get_last_error())
        try:
            yield handle
        finally:
            self.check(self.k.CloseHandle(handle))

    def sid_text(self, sid):
        require(sid and self.a.IsValidSid(sid), "invalid SID")
        string = C.c_void_p()
        self.check(self.a.ConvertSidToStringSidW(sid, C.byref(string)))
        try:
            return C.wstring_at(string)
        finally:
            self.k.LocalFree(string)

    def token_user(self):
        token = W.HANDLE()
        self.check(self.a.OpenProcessToken(self.k.GetCurrentProcess(), 8, C.byref(token)))
        with self.handle(token.value):
            length = W.DWORD()
            self.a.GetTokenInformation(token, 1, None, 0, C.byref(length))
            require(0 < length.value <= 65536, "unexpected token-user length")
            buf = C.create_string_buffer(length.value)
            self.check(self.a.GetTokenInformation(token, 1, buf, length, C.byref(length)))
            return self.sid_text(C.c_void_p.from_buffer(buf).value)

    @contextlib.contextmanager
    def security(self, directory):
        flags = "OICI" if directory else ""
        sddl = f"O:{self.user}D:P(A;{flags};FA;;;{self.user})"
        if self.user != "S-1-5-18":
            sddl += f"(A;{flags};FA;;;SY)"
        sd = C.c_void_p()
        self.check(self.a.ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl, 1, C.byref(sd), None))
        try:
            yield SecurityAttributes(C.sizeof(SecurityAttributes), sd, 0)
        finally:
            self.k.LocalFree(sd)

    def verify_acl(self, handle, directory):
        owner, dacl, sd = C.c_void_p(), C.c_void_p(), C.c_void_p()
        status = self.a.GetSecurityInfo(handle, 1, 5, C.byref(owner), None,
                                        C.byref(dacl), None, C.byref(sd))
        try:
            if status:
                raise C.WinError(status)
            require(self.sid_text(owner) == self.user and dacl.value, "owner/DACL mismatch")
            control, revision = W.WORD(), W.DWORD()
            self.check(self.a.GetSecurityDescriptorControl(sd, C.byref(control), C.byref(revision)))
            require(control.value & 0x1000 and control.value & 4, "DACL not protected/present")
            expected = {self.user, "S-1-5-18"}
            acl = Acl.from_address(dacl.value)
            require(acl.count == len(expected), "unexpected ACE count")
            found = set()
            for i in range(acl.count):
                ptr = C.c_void_p()
                self.check(self.a.GetAce(dacl, i, C.byref(ptr)))
                require(ptr.value and dacl.value <= ptr.value <= dacl.value + acl.size - C.sizeof(Ace),
                        "ACE outside ACL")
                ace = Ace.from_address(ptr.value)
                require(ace.type == 0 and ace.flags == (3 if directory else 0)
                        and ace.mask == FILE_ALL_ACCESS and ace.size >= C.sizeof(Ace)
                        and ptr.value + ace.size <= dacl.value + acl.size, "unexpected ACE type/mask/flags")
                sid = ptr.value + Ace.sid_start.offset
                require(self.a.IsValidSid(sid) and Ace.sid_start.offset + self.a.GetLengthSid(sid) == ace.size,
                        "invalid ACE SID")
                value = self.sid_text(sid)
                require(value not in found, "duplicate ACE")
                found.add(value)
            require(found == expected, "unexpected DACL principals")
        finally:
            if sd.value:
                self.k.LocalFree(sd)

    def info(self, h, kind, typ):
        data = typ()
        self.check(self.k.GetFileInformationByHandleEx(h, kind, C.byref(data), C.sizeof(data)))
        return data

    def verify(self, h, directory, volume=None, private=True):
        ident = self.info(h, 18, FileId)
        std = self.info(h, 1, FileStandard)
        tag = self.info(h, 9, FileTag)
        require(not (tag.attributes & ATTR_REPARSE) and tag.tag == 0, "reparse rejected")
        require(bool(tag.attributes & ATTR_DIRECTORY) == directory and bool(std.directory) == directory
                and not std.delete_pending, "unexpected object type")
        require(directory or std.links == 1, "multiple file links rejected")
        require(volume is None or ident.volume == volume, "different volume rejected")
        if private:
            self.verify_acl(h, directory)
        return ident.volume, bytes(ident.id).hex(), std.length

    def open(self, path, access, share=SHARE_READ | SHARE_WRITE | SHARE_DELETE, new=False, sd=None):
        raw = self.k.CreateFileW(str(path), access, share,
                                C.byref(sd) if sd else None, CREATE_NEW if new else OPEN_EXISTING,
                                NO_REPARSE | BACKUP, None)
        # Capture last-error before security-descriptor cleanup/another API call.
        if raw is None or raw in (0, INVALID):
            raise C.WinError(C.get_last_error())
        return self.handle(raw)

    def create(self, path):
        with self.security(False) as sd:
            return self.open(path, GENERIC_READ | GENERIC_WRITE | DELETE | READ_CONTROL,
                             SHARE_READ, new=True, sd=sd)

    def readback(self, path, volume, expected, payload):
        with self.open(path, GENERIC_READ | READ_CONTROL) as h:
            require(self.verify(h, False, volume) == expected, "independent file identity differs")
            buf, n = C.create_string_buffer(len(payload) + 1), W.DWORD()
            self.check(self.k.ReadFile(h, buf, len(buf), C.byref(n), None))
            require(n.value == len(payload) and buf.raw[:n.value] == payload, "independent content differs")

    def write(self, h, payload):
        n = W.DWORD()
        self.check(self.k.WriteFile(h, payload, len(payload), C.byref(n), None))
        require(n.value == len(payload), "short native write")
        self.check(self.k.FlushFileBuffers(h))

    def rename(self, h, parent, leaf, method):
        require(leaf in ("published", "foreign", "FOREIGN"), "unapproved test leaf")
        require(method in ("nt_same_directory", "win32_root_relative"), "unknown native rename method")
        require(C.sizeof(W.DWORD)==4 and C.sizeof(W.WCHAR)==2 and
                Rename.root.offset==(8 if C.sizeof(C.c_void_p)==8 else 4) and
                Rename.name.offset==(20 if C.sizeof(C.c_void_p)==8 else 12),
                "unexpected Windows rename ABI")
        name = leaf.encode("utf-16-le")
        # WDK FILE_RENAME_INFORMATION requires >= sizeof(struct)+name bytes.
        # Keep extra NUL and full alignment, not just offsetof(FileName).
        data = C.create_string_buffer(C.sizeof(Rename) + len(name) + 2)
        header = Rename.from_buffer(data)
        header.flags, header.root, header.name_bytes = 0, (
            None if method=="nt_same_directory" else parent), len(name)
        C.memmove(C.addressof(data) + Rename.name.offset, name, len(name))
        if method=="nt_same_directory":
            # Native kernel semantics explicitly anchor a simple leaf with
            # NULL RootDirectory to the source file's existing directory.
            # Do not call the Win32 path translator with a relative path.
            io = IoStatusBlock()
            status = self.nt.NtSetInformationFile(h, C.byref(io), data, C.sizeof(data), 10) & 0xffffffff
            if status != 0:
                raise NativeNtError(status)
            require((io.status_or_pointer or 0)&0xffffffff==0,"native rename completion not verified")
        else:
            self.check(self.k.SetFileInformationByHandle(h, 3, data, C.sizeof(data)))


def run_fixture(report, method, adversarial_checks):
    report["rename_method"] = method
    report["collision_code_domain"] = "ntstatus" if method=="nt_same_directory" else "win32"
    collision = {STATUS_OBJECT_NAME_COLLISION} if method=="nt_same_directory" else {80,183}
    domain = report["collision_code_domain"]
    n = Native()
    # No caller-selected fixture directory. No repository operation. Keep each
    # ancestor open without delete-sharing and reject reparse points/volume changes.
    base = Path(tempfile.gettempdir()).absolute()
    require(base.drive and len(base.drive) == 2 and base.drive[1] == ":" and
            n.k.GetDriveTypeW(base.anchor) == 3, "local fixed drive required")
    with contextlib.ExitStack() as stack:
        parent = None
        volume = None
        for part in reversed((base, *base.parents)):
            parent = stack.enter_context(n.open(part, READ_ATTR, SHARE_READ | SHARE_WRITE))
            volume = n.verify(parent, True, volume, private=False)[0]
        fs, flags = C.create_unicode_buffer(64), W.DWORD()
        max_component = W.DWORD()
        n.check(n.k.GetVolumeInformationByHandleW(parent, None, 0, None,
                 C.byref(max_component), C.byref(flags), fs, len(fs)))
        report["filesystem"] = fs.value
        require(fs.value == "NTFS" and flags.value & 8, "local ACL-capable NTFS required")
        root = base / ("gitdock-vault-probe-" + secrets.token_hex(16))
        with n.security(True) as sd:
            n.check(n.k.CreateDirectoryW(str(root), C.byref(sd)))
        # Never recursive-delete on unknown failure. Tiny synthetic fixture
        # remains in runner temp; root contains no user content or secrets.
        root_handle = stack.enter_context(n.open(root, GENERIC_READ | GENERIC_WRITE | READ_CONTROL,
                                                 SHARE_READ | SHARE_WRITE))
        root_id = n.verify(root_handle, True, volume)
        # The WDK describes traverse/read-attributes on a separate target
        # directory handle to avoid sharing conflicts. The NT same-directory
        # mode does not consume this handle, but retains root protection.
        rename_root=stack.enter_context(n.open(root, FILE_TRAVERSE|READ_ATTR|READ_CONTROL,
                                                SHARE_READ|SHARE_WRITE))
        require(n.verify(rename_root, True, volume)[:2]==root_id[:2], "rename parent identity changed")
        report["observations"]["protected_same_volume_directory"] = True
        source, target, foreign = root / "pending", root / "published", root / "foreign"
        payload, foreign_data = b"GitDock synthetic pending receipt\n", b"FOREIGN immutable sentinel\n"
        # Create protected files with explicit ACL and CREATE_NEW; never open
        # an old foreign target with WRITE access.
        publication_handle = stack.enter_context(contextlib.ExitStack())
        h = publication_handle.enter_context(n.create(source))
        n.verify(h, False, volume)
        n.write(h, payload)
        source_id = n.verify(h, False, volume)
        n.readback(source, volume, source_id, payload)
        report["observations"]["create_new_file_flush_readback"] = True
        def duplicate():
            with n.create(source):
                pass
        report["duplicate_create_error"] = denial(duplicate, {80, 183})
        with n.create(foreign) as f:
            n.write(f, foreign_data)
            foreign_id = n.verify(f, False, volume)
        # No open handle to foreign: denial must come from no-replace semantics,
        # not a sharing violation. Exercise case alias too on default NTFS.
        report["foreign_rename_error"] = denial(lambda: n.rename(h, rename_root, "foreign", method), collision, domain)
        n.readback(foreign, volume, foreign_id, foreign_data)
        n.readback(source, volume, source_id, payload)
        report["case_alias_error"] = denial(lambda: n.rename(h, rename_root, "FOREIGN", method), collision, domain)
        n.readback(foreign, volume, foreign_id, foreign_data)
        report["observations"]["foreign_target_preserved"] = True
        n.rename(h, rename_root, "published", method)
        n.check(n.k.FlushFileBuffers(h))
        require(n.verify(h, False, volume) == source_id, "published live handle changed")
        n.readback(target, volume, source_id, payload)
        publication_handle.close()
        # Independent pathname reopen after closing the original writer.
        n.readback(target, volume, source_id, payload)
        def old_name():
            with n.open(source, READ_ATTR):
                pass
        report["old_name_error"] = denial(old_name, {2, 3})
        n.readback(foreign, volume, foreign_id, foreign_data)
        require(n.verify(root_handle, True, volume)[:2] == root_id[:2], "root changed")
        with n.open(root, READ_ATTR | READ_CONTROL) as reopened_root:
            require(n.verify(reopened_root, True, volume)[:2] == root_id[:2], "root reopen differs")
        require(set(os.listdir(root)) == {"published", "foreign"}, "unexpected namespace changes")
        report["observations"]["handle_anchored_no_replace_publication"] = True
        report["payload_sha256"] = hashlib.sha256(payload).hexdigest()
        # Actual directory flush HRESULT/Win32 error, not an inference about
        # crash persistence, and never an elevated full-volume flush.
        ok = n.k.FlushFileBuffers(root_handle)
        report["directory_flush"] = {"returned_success": bool(ok),
                                      "win32_error": 0 if ok else C.get_last_error()}
        if not adversarial_checks:
            return
        # Actual adversarial fixture: symlink open must expose the link itself
        # rather than resolving target; unavailable symlink privilege is a
        # diagnostic failure, never a passing case.
        link = root / "reparse-test"
        link_target = root / "reparse-target"
        with n.security(True) as target_sd:
            n.check(n.k.CreateDirectoryW(str(link_target), C.byref(target_sd)))
        n.check(n.k.CreateSymbolicLinkW(str(link), str(link_target), 3))
        with n.open(link, READ_ATTR) as link_h:
            tag = n.info(link_h, 9, FileTag)
            require(tag.attributes & ATTR_REPARSE, "native no-follow open resolved reparse")
            try:
                n.verify(link_h, True, volume, private=False)
            except RuntimeError as exc:
                require(str(exc) == "reparse rejected", "unexpected link rejection")
            else:
                raise RuntimeError("reparse accepted")
        report["observations"]["reparse_rejected"] = True
        # Create a genuine foreign duplicate link to a separate fixture file.
        # No publication from a multi-link source is allowed.
        linked = root / "hardlink-source"
        with n.create(linked) as file:
            n.write(file, payload)
        n.check(n.k.CreateHardLinkW(str(root / "hardlink-alias"), str(linked), None))
        with n.open(linked, READ_ATTR | READ_CONTROL) as file:
            try:
                n.verify(file, False, volume)
            except RuntimeError as exc:
                require(str(exc) == "multiple file links rejected", "unexpected hardlink rejection")
            else:
                raise RuntimeError("multi-link source accepted")
        report["observations"]["hardlink_rejected"] = True
        inherited = root / "inherited-dacl"
        # No security descriptor supplied: must not confuse an inherited ACL
        # with an explicitly protected vault ACL.
        n.check(n.k.CreateDirectoryW(str(inherited), None))
        with n.open(inherited, READ_ATTR | READ_CONTROL) as file:
            try:
                n.verify(file, True, volume)
            except RuntimeError as exc:
                require(str(exc) in ("owner/DACL mismatch", "DACL not protected/present",
                                     "unexpected ACE type/mask/flags", "unexpected ACE count"),
                        "unexpected inherited ACL rejection")
            else:
                raise RuntimeError("inherited DACL accepted")
        report["observations"]["inherited_dacl_rejected"] = True


def run(report):
    require(os.name=="nt", "Windows native runner required")
    # Separate newly created fixture for the original Win32 method: never
    # recover/retry a possibly partial rename with an alternate API on one
    # source. Keep the precise 87 (or new actual outcome) as a diagnostic.
    comparative={"observations":{},"directory_flush":None,"primitive_observations_passed":False}
    report["win32_root_relative_comparison"]=comparative
    try:
        run_fixture(comparative,"win32_root_relative",False)
        comparative["primitive_observations_passed"]=True
    except Exception as exc:
        comparative["failure"]=failure_observation(exc)
    # Required proof uses source-handle-anchored same-directory native NT
    # semantics; independent real collision + absent publication, no path fallback.
    run_fixture(report,"nt_same_directory",True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report", type=Path, required=True)
    args = parser.parse_args()
    require(args.report.is_absolute(), "report must have absolute new path")
    result = {"schema": 2, "platform": sys.platform, "python_pointer_bits": C.sizeof(C.c_void_p)*8,
              "fixture_only": True, "windows_build": (list(sys.getwindowsversion()) if os.name == "nt" else None),
              "observations": {}, "directory_flush": None,
              "namespace_crash_durability_verified": False, "production_writes_authorized": False,
              "installed_package_verified": False, "primitive_observations_passed": False}
    # Open new report before creating anything, never replace an existing file.
    with args.report.open("x", encoding="utf-8") as out:
        try:
            run(result)
            result["primitive_observations_passed"] = True
        except Exception as exc:
            # Only our fixed diagnostic refusal message or native numeric code;
            # arbitrary OSError strings can contain runner-specific paths.
            result["failure"] = failure_observation(exc)
        json.dump(result, out, indent=2, sort_keys=True)
        out.write("\n")
    return 0 if result["primitive_observations_passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
