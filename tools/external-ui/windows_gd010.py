#!/usr/bin/env python3
"""External Windows UIA pilot for GD-010-C, unsigned production-identity NSIS only.

Must run on a NEW disposable Windows desktop/VM account (no user repository or
existing product profile). Runs the normal installed GUI with NO preview hooks
or CLI arguments. Fails closed; no formal acceptance/signature claims.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import platform
import struct
import stat
import subprocess
import sys
import tempfile
import time

HEX64 = re.compile(r"[0-9a-f]{64}\Z")
COMMIT = re.compile(r"(?:[0-9a-f]{40}|[0-9a-f]{64})\Z")
PKG = re.compile(r"GitDock-[0-9]+\.[0-9]+\.[0-9]+-candidate-unsigned-Windows-[A-Za-z0-9_-]+\.exe\Z")
REL = re.compile(r"[A-Za-z0-9_. -]+(?:/[A-Za-z0-9_. -]+)*\Z")
SAFE_TYPED_PATH = re.compile(r"[A-Za-z]:[\\A-Za-z0-9_. -]+\Z")
PROVENANCE = "share/gitdock/candidate-provenance.json"
UI = "bin/GitDock.exe"
CORE = "bin/gitdock-core.exe"
REQUIRED = {PROVENANCE, UI, CORE, "bin/Qt6Core.dll", "bin/Qt6Gui.dll", "bin/Qt6Widgets.dll"}
REFERENCE = {
    "page": "GD-010",
    "physical_page": 51,
    "page_row_sha256": "2c278a2a0add4316b7e5a642597d58e8a29d3f5e32f5f6b632fc5b9c67050380",
    "case": "GD-010-C",
    "case_row_sha256": "f0d1afe7c380934b2aeff9776b2cdd25835c7003f6dc8dd6c29e9f20348eef65",
}
MAX_FILES = 4096
MAX_BYTES = 2 * 1024**3
STREAM_MEMBER_BYTES = 128 * 1024**2
STREAM_TOTAL_BYTES = 512 * 1024**2


class Refusal(RuntimeError):
    """Only fixed diagnostic codes, safe to include in JSON."""


def demand(ok, code):
    if not ok:
        raise Refusal(code)


def stamp(md):
    return (md.st_dev, md.st_ino, md.st_size, md.st_mtime_ns, md.st_mode, md.st_nlink)


def windows_observation(path, read=False, expect=None, is_dir=False, capture_small=False, capture_manifest=False):
    """No-follow Win32 handle identity and bounded optional bytes.

    Python's Windows path-stat and fd-stat may report inequivalent metadata
    representations; compare the same native API on each opened handle.
    Do not relax physical identity, type, link count, or mutation checks.
    """
    import ctypes as c
    from ctypes import wintypes as w

    class HandleInfo(c.Structure):
        _fields_ = [("attributes", w.DWORD), ("creation", w.FILETIME),
                    ("access", w.FILETIME), ("write", w.FILETIME),
                    ("volume", w.DWORD), ("size_high", w.DWORD),
                    ("size_low", w.DWORD), ("links", w.DWORD),
                    ("index_high", w.DWORD), ("index_low", w.DWORD)]

    class FileIdInfo(c.Structure):
        _fields_ = [("volume", c.c_uint64), ("identifier", c.c_ubyte * 16)]

    kernel = c.WinDLL("kernel32", use_last_error=True)
    create = kernel.CreateFileW
    create.argtypes = [w.LPCWSTR, w.DWORD, w.DWORD, w.LPVOID,
                       w.DWORD, w.DWORD, w.HANDLE]
    create.restype = w.HANDLE
    close = kernel.CloseHandle
    close.argtypes = [w.HANDLE]
    close.restype = w.BOOL
    file_type = kernel.GetFileType
    file_type.argtypes = [w.HANDLE]
    file_type.restype = w.DWORD
    get = kernel.GetFileInformationByHandle
    get.argtypes = [w.HANDLE, c.POINTER(HandleInfo)]
    get.restype = w.BOOL
    get_id = kernel.GetFileInformationByHandleEx
    get_id.argtypes = [w.HANDLE, c.c_int, w.LPVOID, w.DWORD]
    get_id.restype = w.BOOL
    read_file = kernel.ReadFile
    read_file.argtypes = [w.HANDLE, w.LPVOID, w.DWORD, c.POINTER(w.DWORD), w.LPVOID]
    read_file.restype = w.BOOL

    def observed(handle):
        raw, physical = HandleInfo(), FileIdInfo()
        demand(file_type(handle) == 1 and get(handle, c.byref(raw)) and
               get_id(handle, 18, c.byref(physical), c.sizeof(physical)),
               "native_file_identity_unavailable")
        size = (raw.size_high << 32) | raw.size_low
        identifier = bytes(physical.identifier).hex()
        demand(physical.volume != 0 and any(physical.identifier)
               and not raw.attributes & 0x400
               and bool(raw.attributes & 0x10) == is_dir
               and (is_dir or (raw.links == 1 and size <= MAX_BYTES)),
               "unsafe_or_oversized_native_entry")
        # Use identical kernel-native representation for path observations,
        # reading handle, and subsequent path reopen. Exclude access time.
        return (int(physical.volume), identifier, int(raw.volume),
                (raw.index_high << 32) | raw.index_low, size,
                (raw.creation.dwHighDateTime << 32) | raw.creation.dwLowDateTime,
                (raw.write.dwHighDateTime << 32) | raw.write.dwLowDateTime,
                int(raw.attributes), int(raw.links))

    def opened(want_read):
        # OPEN_EXISTING; do not follow final reparse points. Share only reads
        # while hashing, so ordinary writers/delete cannot enter this name.
        # Independent identity reopen is still required (not write authority).
        handle = create(str(path), 0x80000000 if want_read else 0x80,
                        1 if want_read else 7, None, 3,
                        0x00200000 | 0x02000000, None)
        demand(handle not in (None, c.c_void_p(-1).value), "native_file_open_refused")
        return handle

    capture_bound=32768 if capture_small else 2**20 if capture_manifest else 0
    demand(not (capture_small and capture_manifest) and (not capture_bound or (read and not is_dir)), "invalid_small_native_read")
    handle = opened(read)
    try:
        initial = observed(handle)
        if expect is not None:
            demand(initial == expect, "file_identity_changed")
        if not read:
            return initial
        h = hashlib.sha256()
        total = 0
        if capture_bound:
            demand(initial[4] <= capture_bound, "small_native_read_bound")
        captured = bytearray() if capture_bound else None
        buffer = c.create_string_buffer(32768 if capture_bound else 1024 * 1024)
        while True:
            count = w.DWORD()
            demand(read_file(handle, buffer, len(buffer), c.byref(count), None),
                   "native_file_read_failed")
            if not count.value:
                break
            total += count.value
            demand(total <= initial[4] <= MAX_BYTES, "file_changed_during_read")
            h.update(buffer.raw[:count.value])
            if captured is not None:
                demand(total <= capture_bound, "small_native_read_bound")
                captured.extend(buffer.raw[:count.value])
        demand(total == initial[4] and observed(handle) == initial,
               "file_changed_during_read")
        again = opened(False)
        try:
            demand(observed(again) == initial, "file_path_changed")
        finally:
            close(again)
        return (h.hexdigest(),bytes(captured)) if captured is not None else h.hexdigest()
    finally:
        close(handle)


def hash_file(path, expected=None):
    before = path.lstat()
    demand(stat.S_ISREG(before.st_mode) and not path.is_symlink()
           and not getattr(before, "st_file_attributes", 0) & 0x400
           and before.st_nlink == 1 and before.st_size <= MAX_BYTES, "unsafe_or_oversized_file")
    if os.name == "nt":
        native = windows_observation(path)
        demand(native[4] == before.st_size, "file_identity_changed")
        if expected is not None:
            demand(native == expected, "file_identity_changed")
        return windows_observation(path, read=True, expect=native)
    h = hashlib.sha256()
    if expected is not None:
        demand(stamp(before) == expected, "file_identity_changed")
    with path.open("rb") as f:
        opened = os.fstat(f.fileno())
        demand(stamp(opened) == stamp(before), "file_identity_changed")
        for block in iter(lambda: f.read(1024 * 1024), b""):
            h.update(block)
        demand(stamp(os.fstat(f.fileno())) == stamp(before), "file_changed_during_read")
    demand(stamp(path.lstat()) == stamp(before), "file_path_changed")
    return h.hexdigest()


def canonical(path, is_dir=False):
    demand(path.is_absolute() and path.resolve(strict=True) == path, "noncanonical_path")
    for current in (path, *path.parents):
        md = current.lstat()
        demand(not current.is_symlink() and not getattr(md, "st_file_attributes", 0) & 0x400,
               "reparse_path_rejected")
    demand(path.is_dir() if is_dir else path.is_file(), "unexpected_path_type")
    return path


def snapshot(root):
    # Physical identity + every byte/name of tiny fixed synthetic source or
    # installed payload. No atime comparison (readback is allowed).
    result = {}
    budget = 0
    stack = [root]
    while stack:
        p = stack.pop()
        md = p.lstat()
        demand(not p.is_symlink() and not getattr(md, "st_file_attributes", 0) & 0x400,
               "snapshot_reparse_rejected")
        key = p.relative_to(root).as_posix()
        demand(len(result) < MAX_FILES and len(key) < 1024, "snapshot_bound_exceeded")
        if stat.S_ISDIR(md.st_mode):
            identity = windows_observation(p, is_dir=True) if os.name == "nt" else stamp(md)
            result[key] = ("dir", identity)
            stack.extend(sorted(p.iterdir(), reverse=True))
        else:
            demand(stat.S_ISREG(md.st_mode) and md.st_nlink == 1, "snapshot_unsafe_entry")
            identity = windows_observation(p) if os.name == "nt" else stamp(md)
            if os.name == "nt":
                demand(identity[4] == md.st_size, "file_identity_changed")
            budget += md.st_size
            demand(budget <= MAX_BYTES, "snapshot_byte_bound_exceeded")
            result[key] = ("file", identity, hash_file(p, expected=identity))
    return result


def snapshot_digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def relative_member(name):
    return (isinstance(name, str) and REL.fullmatch(name) and
            all(part not in (".", "..") and not part.endswith((".", " ")) and
                part.split(".")[0].casefold() not in {"con","prn","aux","nul",
                    *("com"+str(i) for i in range(1,10)), *("lpt"+str(i) for i in range(1,10))}
                for part in PurePosixPath(name).parts))


def unique_json_text(text):
    def pairs(entries):
        result={}
        for key,value in entries:
            demand(key not in result,"duplicate_json_key")
            result[key]=value
        return result
    return json.loads(text,object_pairs_hook=pairs)

def unique_json(p):
    return unique_json_text(p.read_text(encoding="utf-8"))


def pe_machine(path):
    with path.open("rb") as f:
        demand(f.read(2)==b"MZ","invalid_portable_executable")
        f.seek(0x3c)
        offset=struct.unpack("<I",f.read(4))[0]
        demand(64<=offset<=1024**2,"invalid_pe_offset")
        f.seek(offset)
        demand(f.read(4)==b"PE\0\0","invalid_pe_signature")
        return struct.unpack("<H",f.read(2))[0]


def file_identity_size(identity):
    # Windows uses the same kernel HandleInfo size in snapshot/readback;
    # Unix uses the exact stat stamp. Never derive expectation from extraction.
    return identity[4] if os.name=="nt" else identity[2]


def validate_manifest_sizes(files,sizes):
    demand(isinstance(files,dict) and isinstance(sizes,dict) and set(files)==set(sizes)
           and len(sizes)<=MAX_FILES and all(relative_member(k) for k in sizes)
           and len({k.casefold() for k in sizes})==len(sizes)
           and all(type(v) is int and 0<=v<=STREAM_MEMBER_BYTES for v in sizes.values())
           and sum(sizes.values())<=STREAM_TOTAL_BYTES,"unsafe_staged_payload_sizes")


def read_bound_json_record(path,expected_digest,limit,code):
    # Only bounded manifest/context reads. Return exact bytes' digest and
    # physical identity alongside parsed JSON, with one no-follow read.
    demand(limit in (32768,2**20),"invalid_json_read_bound")
    path=canonical(path);before=path.lstat()
    demand(stat.S_ISREG(before.st_mode) and before.st_nlink==1 and 0<before.st_size<=limit,code)
    if os.name=="nt":
        identity=windows_observation(path)
        demand(identity[4]==before.st_size,code)
        actual,body=windows_observation(path,read=True,expect=identity,
                                        capture_small=limit==32768,capture_manifest=limit==2**20)
        demand(windows_observation(path)==identity,code)
    else:
        demand(hasattr(os,"O_NOFOLLOW"),"json_nofollow_unavailable")
        identity=stamp(before)
        fd=os.open(path,os.O_RDONLY|os.O_NOFOLLOW)
        try:
            demand(stamp(os.fstat(fd))==identity,code)
            with os.fdopen(os.dup(fd),"rb") as f:body=f.read(limit+1)
            demand(stamp(os.fstat(fd))==identity and stamp(path.lstat())==identity,code)
        finally:os.close(fd)
        actual=hashlib.sha256(body).hexdigest()
    demand(len(body)==before.st_size and (expected_digest is None or actual==expected_digest),code)
    try:return unique_json_text(body.decode("utf-8")),actual,identity
    except (UnicodeError,ValueError):raise Refusal("manifest_json_invalid" if expected_digest is not None else "candidate_context_json_invalid") from None


def read_bound_manifest(path,digest):
    return read_bound_json_record(path,digest,2**20,"manifest_digest_mismatch")[0]


def load_manifest(path, digest, candidate, package):
    demand(HEX64.fullmatch(digest) and COMMIT.fullmatch(candidate), "invalid_expected_digest")
    data = read_bound_manifest(path,digest)
    demand(isinstance(data,dict),"candidate_package_mismatch")
    base={"schema","candidate","package_sha256","files"}
    sized=data.get("schema")=="gitdock-external-native-payload-v2"
    demand(set(data)==(base|{"sizes"} if sized else base)
           and (sized or data.get("schema")=="gitdock-external-native-payload-v1")
           and data["candidate"] == candidate and isinstance(data["package_sha256"],str) and HEX64.fullmatch(data["package_sha256"])
           and hash_file(package) == data["package_sha256"], "candidate_package_mismatch")
    files = data["files"]
    demand(isinstance(files, dict) and REQUIRED <= files.keys() and len(files) <= MAX_FILES,
           "expected_payload_missing")
    demand(all(relative_member(k) and isinstance(v, str) and HEX64.fullmatch(v) for k,v in files.items())
           and len({k.casefold() for k in files}) == len(files)
           and not any(k.casefold() == "uninstall.exe" for k in files), "unsafe_manifest_member")
    if sized:
        validate_manifest_sizes(files,data["sizes"])
        demand(0<data["sizes"][PROVENANCE]<=2**20 and data["sizes"][UI]>=64 and data["sizes"][CORE]>=64,
               "unsafe_staged_payload_sizes")
    return data


def verify_payload(root, data, candidate):
    actual = snapshot(root)
    actual_files = {k:v[2] for k,v in actual.items() if v[0] == "file"}
    # NSIS generates the one known uninstaller; no extra runtime files allowed.
    uninstaller = actual_files.pop("Uninstall.exe", None)
    demand(uninstaller is not None and actual_files == data["files"], "installed_payload_digest_mismatch")
    if data.get("schema")=="gitdock-external-native-payload-v2":
        actual_sizes={k:file_identity_size(v[1]) for k,v in actual.items() if v[0]=="file" and k!="Uninstall.exe"}
        demand(actual_sizes==data["sizes"],"installed_payload_size_mismatch")
    provenance = unique_json(root / PROVENANCE)
    demand(provenance.get("schema") == "gitdock-native-candidate-build-v1"
           and provenance.get("candidate") == candidate
           and provenance.get("native_system") == "Windows"
           and provenance.get("compiled_git_sha256") == ""
           and provenance.get("formal_release_approved_at_packaging") is False
           and provenance.get("requires_independent_native_signature_and_v3_acceptance") is True,
           "installed_provenance_mismatch")
    machine={"amd64":0x8664,"x86_64":0x8664,"arm64":0xaa64,"aarch64":0xaa64}.get(platform.machine().lower())
    demand(machine is not None and pe_machine(root/UI)==machine and pe_machine(root/CORE)==machine
           and provenance.get("native_processor","").lower() in
               ({"amd64","x86_64"} if machine==0x8664 else {"arm64","aarch64"}),
           "installed_native_architecture_mismatch")
    demand(isinstance(provenance.get("project_version"),str),"installed_version_missing")
    return actual


def registry_values():
    import winreg as w
    result = {}
    # Do not enumerate other apps or user data; values are only the three
    # app-specific preferences. Fresh profile required before any launch.
    for hive_name,hive in (("user",w.HKEY_CURRENT_USER),("machine",w.HKEY_LOCAL_MACHINE)):
        for view in (w.KEY_WOW64_32KEY,w.KEY_WOW64_64KEY):
            for key in (r"Software\GitDock",r"Software\GitDock\GitDock"):
                for value in ("recents","recentObserved","recentFavorites"):
                    try:
                        with w.OpenKey(hive,key,0,w.KEY_READ|view) as handle:
                            result[(hive_name,view,key,value)] = w.QueryValueEx(handle,value)
                    except FileNotFoundError:
                        pass
    return result


def assert_fresh_profile():
    import winreg as w
    demand(not registry_values(), "existing_recent_preferences")
    for hive in (w.HKEY_CURRENT_USER,w.HKEY_LOCAL_MACHINE):
        for view in (w.KEY_WOW64_32KEY,w.KEY_WOW64_64KEY):
            for key in (r"Software\GitDock",r"Software\Microsoft\Windows\CurrentVersion\Uninstall\GitDock",
                        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\GitDock Preview"):
                try:
                    with w.OpenKey(hive,key,0,w.KEY_READ|view):
                        raise Refusal("existing_product_registry")
                except FileNotFoundError:
                    pass
    import psutil
    demand(not any((p.info["name"] or "").lower() in {"gitdock.exe","gitdock-core.exe"}
                   for p in psutil.process_iter(["name"])), "existing_product_process")


def isolated_env(git, home, temp):
    # No ambient Git configuration, Qt plugin injection, preview hooks or
    # developer source locations. Keep only the OS essentials in a disposable account.
    env = {k:v for k,v in os.environ.items() if k.upper() in {
        "SYSTEMROOT","WINDIR","COMSPEC","PATHEXT","SYSTEMDRIVE","USERPROFILE",
        "APPDATA","LOCALAPPDATA","PROGRAMDATA","PROGRAMFILES","PROGRAMFILES(X86)"}}
    env.update({"PATH":str(git.parent)+os.pathsep+str(Path(env["SYSTEMROOT"])/"System32"),
                "HOME":str(home),"XDG_CONFIG_HOME":str(home),"TMP":str(temp),"TEMP":str(temp),
                "GIT_CONFIG_NOSYSTEM":"1","GIT_CONFIG_GLOBAL":"NUL","GIT_CONFIG_SYSTEM":"NUL",
                "GIT_ATTR_NOSYSTEM":"1","GIT_OPTIONAL_LOCKS":"0","GIT_ALLOW_PROTOCOL":"",
                "GIT_TERMINAL_PROMPT":"0","GIT_NO_LAZY_FETCH":"1","GIT_PROTOCOL_FROM_USER":"0"})
    return env


def make_fixture(root, git, env):
    root.mkdir()
    def run(*args):
        subprocess.run([str(git),"-c","maintenance.auto=false","-c","gc.auto=0","-c","core.autocrlf=false",
                        "-c","user.name=GD010 Fixture","-c","user.email=fixture@example.invalid",
                        "-c","commit.gpgsign=false",*args],cwd=root,env=env,
                       stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,
                       check=True,timeout=20)
    run("init","-q","--template=","-b","main","--object-format=sha1")
    (root/"tracked.txt").write_bytes(b"committed fixture\n")
    run("add","--","tracked.txt")
    run("commit","-qm","GD010 fixture initial commit")
    (root/"tracked.txt").write_bytes(b"staged fixture\n")
    run("add","--","tracked.txt")
    (root/"tracked.txt").write_bytes(b"unstaged fixture\n")
    (root/"untracked.txt").write_bytes(b"untracked fixture\n")


def eventually(predicate, code, timeout=20):
    end = time.monotonic()+timeout
    while time.monotonic()<end:
        found = predicate()
        if found:
            return found
        time.sleep(.15)
    raise Refusal(code)


class NativeUI:
    TITLE = "GitDock — Git Visual Workbench"

    def __init__(self, exe, env, output):
        import psutil
        import win32gui, win32process, win32con, win32api
        from pywinauto import Desktop, keyboard
        from PIL import ImageGrab
        self.psutil, self.gui, self.process_api, self.con, self.api = psutil,win32gui,win32process,win32con,win32api
        self.desktop,self.keyboard,self.grab = Desktop(backend="uia"),keyboard,ImageGrab
        self.exe,self.env,self.output,self.proc = exe,env,output,None
        # Request physical coordinates before any window observation. If the
        # process cannot become per-monitor-DPI aware, refuse rather than crop wrong pixels.
        import ctypes
        set_dpi = ctypes.WinDLL("user32",use_last_error=True).SetProcessDpiAwarenessContext
        set_dpi.argtypes=[ctypes.c_void_p];set_dpi.restype=ctypes.c_int
        if not set_dpi(ctypes.c_void_p(-4)):
            # pywinauto may already configure DPI; confirm actual per-monitor aware.
            u=ctypes.WinDLL("user32");u.GetThreadDpiAwarenessContext.restype=ctypes.c_void_p
            u.GetAwarenessFromDpiAwarenessContext.argtypes=[ctypes.c_void_p]
            demand(u.GetAwarenessFromDpiAwarenessContext(u.GetThreadDpiAwarenessContext())==2,
                   "dpi_awareness_unavailable")

    def owner(self, hwnd):
        return self.process_api.GetWindowThreadProcessId(hwnd)[1]

    def start(self):
        self.proc = self.psutil.Popen([str(self.exe)],cwd=self.exe.parent,env=self.env)
        def get():
            matches=[]
            def observe(h,_):
                if self.gui.IsWindowVisible(h) and self.owner(h)==self.proc.pid and self.gui.GetWindowText(h)==self.TITLE:
                    matches.append(h)
                return True
            self.gui.EnumWindows(observe,None)
            demand(len(matches)<=1,"ambiguous_main_window")
            return matches[0] if matches else None
        self.main=eventually(get,"native_main_window_missing",30)
        demand(Path(self.proc.exe()).resolve()==self.exe,"launched_executable_mismatch")
        self.desktop.window(handle=self.main).set_focus()
        self.gui.ShowWindow(self.main,self.con.SW_MAXIMIZE)
        eventually(lambda:self.gui.GetForegroundWindow()==self.main,"main_focus_unavailable")
        return self.main

    def foreground(self, hwnd):
        demand(self.proc is not None and self.proc.is_running() and self.gui.GetForegroundWindow()==hwnd
               and self.owner(hwnd)==self.proc.pid and self.gui.IsWindowVisible(hwnd) and not self.gui.IsIconic(hwnd),
               "native_foreground_ownership_lost")

    def modal(self, title):
        def get():
            h=self.gui.GetForegroundWindow()
            if h and self.owner(h)==self.proc.pid and self.gui.GetWindowText(h)==title:
                return h
            return None
        return eventually(get,"expected_native_modal_missing")

    def root(self, hwnd):
        self.foreground(hwnd)
        return self.desktop.window(handle=hwnd).wrapper_object()

    def elements(self, hwnd, name=None, kind=None, parent=None):
        root=parent if parent is not None else self.root(hwnd)
        found=[]
        for item in root.descendants():
            info=item.element_info
            if (name is None or info.name==name) and (kind is None or info.control_type==kind):
                if item.is_visible():
                    r=item.rectangle()
                    if r.width()>0 and r.height()>0: found.append(item)
        return found

    def unique(self, hwnd, name, kind, parent=None):
        found=self.elements(hwnd,name,kind,parent)
        demand(len(found)==1,"uia_control_missing_or_ambiguous")
        return found[0]

    def click(self, hwnd, name, kind="Button"):
        item=self.unique(hwnd,name,kind)
        self.foreground(hwnd)
        demand(item.is_enabled(),"uia_control_disabled")
        point=item.rectangle().mid_point()
        top=self.gui.GetAncestor(self.gui.WindowFromPoint((point.x,point.y)),2)
        demand(top==hwnd,"uia_control_occluded")
        item.click_input()

    def recent_table(self):
        found=[e for e in self.elements(self.main,"最近打开的仓库")
               if e.element_info.control_type in {"Table","DataGrid"}]
        demand(len(found)==1,"native_recent_grid_unavailable")
        return found[0]

    def rows(self, count, names):
        self.foreground(self.main)
        table=self.recent_table()
        demand(table.iface_grid.CurrentRowCount==count,"recent_row_count_differs")
        seen={item.element_info.name for item in table.descendants() if item.is_visible()}
        demand(all(name in seen for name in names),"expected_recent_row_missing")

    def screenshot(self, hwnd, filename):
        self.foreground(hwnd)
        l,t,r,b=self.gui.GetWindowRect(hwnd)
        vx,vy=self.api.GetSystemMetrics(76),self.api.GetSystemMetrics(77)
        vw,vh=self.api.GetSystemMetrics(78),self.api.GetSystemMetrics(79)
        # Maximized DWM windows can have invisible resize borders outside the
        # screen; intersect with real physical bounds, never fabricate pixels.
        l,t,r,b=max(l,vx),max(t,vy),min(r,vx+vw),min(b,vy+vh)
        demand(r-l>=320 and b-t>=180,"visible_window_bounds_unavailable")
        # Reject any visible, non-cloaked top-level window above the target
        # whose rectangle intersects the actual crop, not merely sampled points.
        import ctypes
        dwm=ctypes.WinDLL("dwmapi")
        attr=dwm.DwmGetWindowAttribute
        attr.argtypes=[ctypes.c_void_p,ctypes.c_uint,ctypes.c_void_p,ctypes.c_uint]
        attr.restype=ctypes.c_long
        above=self.gui.GetWindow(hwnd,self.con.GW_HWNDPREV)
        visited=set()
        while above:
            demand(above not in visited and len(visited)<4096,"window_z_order_unavailable")
            visited.add(above)
            if self.gui.IsWindowVisible(above) and not self.gui.IsIconic(above):
                cloaked=ctypes.c_uint()
                demand(attr(above,14,ctypes.byref(cloaked),ctypes.sizeof(cloaked))==0,
                       "window_visibility_unavailable")
                if not cloaked.value:
                    al,at,ar,ab=self.gui.GetWindowRect(above)
                    demand(max(l,al)>=min(r,ar) or max(t,at)>=min(b,ab),"visible_window_occluded")
            above=self.gui.GetWindow(above,self.con.GW_HWNDPREV)
        for fx in (.1,.5,.9):
            for fy in (.1,.5,.9):
                hit=self.gui.WindowFromPoint((int(l+(r-l)*fx),int(t+(b-t)*fy)))
                demand(self.gui.GetAncestor(hit,2)==hwnd,"visible_window_occluded")
        image=self.grab.grab(bbox=(l,t,r,b),all_screens=True)
        self.foreground(hwnd)
        demand(image.size==(r-l,b-t) and any(low<high for low,high in image.convert("RGB").getextrema()),
               "actual_screen_capture_invalid")
        dest=self.output/filename
        with dest.open("xb") as handle:
            image.save(handle,format="PNG")
        return {"file":filename,"sha256":hash_file(dest),"width":r-l,"height":b-t,
                "capture":"actual_visible_native_desktop_crop"}

    def choose(self, fixture, git, approve, evidence):
        demand(SAFE_TYPED_PATH.fullmatch(str(fixture)) is not None,"unsafe_native_keyboard_path")
        self.click(self.main,"选择目录…")
        h=self.modal("选择 Git 仓库目录")
        self.foreground(h)
        self.keyboard.send_keys("%d")
        self.foreground(h)
        # Verify the location edit itself now has UIA focus. No blind typing.
        edits=[e for e in self.elements(h,kind="Edit") if e.has_keyboard_focus()]
        demand(len(edits)==1,"native_location_edit_focus_unavailable")
        self.keyboard.send_keys("^a")
        self.keyboard.send_keys(str(fixture),with_spaces=True,with_tabs=False,with_newlines=False)
        self.foreground(h)
        self.keyboard.send_keys("{ENTER}")
        self.foreground(h)
        names=[name for name in ("Select Folder","选择文件夹") if self.elements(h,name,"Button")]
        demand(len(names)==1,"native_select_folder_missing")
        self.click(h,names[0])
        self.trust(fixture,git,approve,evidence,"authorize" if approve else "cancel")

    def trust(self,fixture,git,approve,evidence,suffix):
        trust=self.modal("确认可信仓库与程序")
        text="\n".join(x.element_info.name for x in self.elements(trust))
        normalized=text.replace("\\","/").casefold()
        demand(str(fixture).replace("\\","/").casefold() in normalized
               and str(git).replace("\\","/").casefold() in normalized
               and "禁止写入" in text,"trust_dialog_identity_not_observed")
        evidence.append(self.screenshot(trust,"GD-010-C-"+suffix+"-prompt.png"))
        options=("Yes","是") if approve else ("Cancel","取消")
        names=[name for name in options if self.elements(trust,name,"Button")]
        demand(len(names)==1,"native_trust_action_missing")
        self.click(trust,names[0])
        eventually(lambda:self.gui.GetForegroundWindow()==self.main,"focus_not_returned")

    def reopen(self, fixture, git, evidence):
        self.rows(1,[fixture.name])
        target=str(fixture).replace("\\","/").casefold()
        demand(any(e.element_info.name.replace("\\","/").casefold()==target
                   for e in self.elements(self.main)), "recent_selected_path_not_observed")
        self.click(self.main,"打开仓库")
        self.trust(fixture,git,True,evidence,"reopen")

    def observed_core(self):
        expected=self.exe.with_name("gitdock-core.exe")
        def find():
            found=[p for p in self.proc.children(recursive=False) if p.name().lower()=="gitdock-core.exe"]
            demand(len(found)<=1,"ambiguous_native_core")
            if found:
                demand(Path(found[0].exe()).resolve()==expected,"native_core_executable_mismatch")
                return found[0]
            return None
        self.core=eventually(find,"installed_native_core_missing")

    def stop(self):
        if self.proc is None:
            return
        if self.proc.is_running():
            self.foreground(self.main)
            self.gui.PostMessage(self.main,self.con.WM_CLOSE,0,0)
            self.proc.wait(timeout=15)
        demand(self.proc.returncode==0,"native_gui_exit_failed")
        if getattr(self,"core",None) is not None:
            eventually(lambda:not self.core.is_running(),"native_core_did_not_exit")
            self.core=None
        self.proc=None

    def emergency_stop(self):
        if self.proc is None:
            return
        # Terminate only the process we spawned and its descendants; no
        # broad taskkill-by-name, no foreign process. A failed UI run stays failed.
        try:
            children=self.proc.children(recursive=True)
            for child in reversed(children):
                child.terminate()
            self.proc.terminate()
            self.psutil.wait_procs(children+[self.proc],timeout=5)
        except self.psutil.NoSuchProcess:
            pass


def run(args, output, result):
    demand(os.name=="nt" and args.disposable_vm,"native_disposable_windows_vm_required")
    package=canonical(args.package)
    manifest=canonical(args.manifest)
    git=canonical(args.git)
    demand(PKG.fullmatch(package.name) and git.name.lower()=="git.exe"
           and HEX64.fullmatch(args.git_sha256) and hash_file(git)==args.git_sha256,
           "unexpected_package_or_git_identity")
    data=load_manifest(manifest,args.manifest_sha256,args.candidate,package)
    assert_fresh_profile()
    # Random local temp roots only; no user-selected install or repository path.
    base=canonical(Path(tempfile.gettempdir()).resolve(),True)
    root=Path(tempfile.mkdtemp(prefix="gitdock-external-gd010-",dir=base))
    install=root/"Installed GitDock"
    install.mkdir()
    home,temp=root/"isolated-home",root/"isolated-temp"
    home.mkdir();temp.mkdir()
    env=isolated_env(git,home,temp)
    fixture_a,fixture_b=root/"GD010 authorized fixture",root/"GD010 canceled fixture"
    make_fixture(fixture_a,git,env);make_fixture(fixture_b,git,env)
    before={p:snapshot(p) for p in (fixture_a,fixture_b)}
    result["fixture_before_sha256"]={p.name:snapshot_digest(v) for p,v in before.items()}
    result["observations"]["isolated_new_fixture_created"]=True
    driver=None
    try:
        # Actual NSIS installation from exact approved unsigned bytes; no
        # path-based existing installation and no modification of package.
        command=subprocess.list2cmdline([str(package),"/S"])+" /D="+str(install)
        subprocess.run(command,executable=str(package),cwd=root,env=env,
                       stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,
                       check=True,timeout=120)
        payload=verify_payload(install,data,args.candidate)
        provenance=unique_json(install/PROVENANCE)
        demand(package.name.startswith("GitDock-"+provenance["project_version"]+"-candidate-unsigned-Windows-"),
               "installer_provenance_version_mismatch")
        demand(hash_file(package)==data["package_sha256"] and hash_file(manifest)==args.manifest_sha256,
               "package_or_manifest_changed")
        result["observations"]["actual_installed_payload_matches_independent_manifest"]=True
        result["provenance"]={"candidate":args.candidate,"manifest_sha256":args.manifest_sha256,
                              "package_sha256":data["package_sha256"],"ui_sha256":data["files"][UI],
                              "core_sha256":data["files"][CORE],"git_sha256":args.git_sha256}
        demand(not registry_values(),"prelaunch_recent_preferences")
        driver=NativeUI(install/UI,env,output)
        driver.start()
        driver.rows(0,[])
        initial=registry_values()
        result["screenshots"].append(driver.screenshot(driver.main,"GD-010-C-initial.png"))
        # Authorize one known fixture, then cancel another and restart GUI.
        driver.choose(fixture_a,git,True,result["screenshots"])
        eventually(lambda:driver.elements(driver.main,fixture_a.name,"Text"),"authorized_repository_not_visible",30)
        driver.observed_core()
        result["observations"]["actual_installed_core_process_observed"]=True
        tabs=[name for name in ("▱  最近仓库","▱ 最近仓库") if driver.elements(driver.main,name,"Button")]
        demand(len(tabs)==1,"recent_navigation_unavailable")
        driver.click(driver.main,tabs[0])
        driver.rows(1,[fixture_a.name])
        persisted=registry_values()
        demand(persisted and persisted!=initial,"validated_recent_not_persisted")
        result["screenshots"].append(driver.screenshot(driver.main,"GD-010-C-approved-recent.png"))
        driver.choose(fixture_b,git,False,result["screenshots"])
        driver.rows(1,[fixture_a.name])
        demand(registry_values()==persisted,"canceled_recent_preference_changed")
        demand(all(snapshot(p)==v for p,v in before.items()),"cancel_changed_source")
        result["observations"]["cancel_retained_only_authorized_recent"]=True
        driver.stop()
        driver.start()
        driver.rows(1,[fixture_a.name])
        demand(registry_values()==persisted,"restart_changed_recent_preferences")
        result["screenshots"].append(driver.screenshot(driver.main,"GD-010-C-after-restart.png"))
        driver.reopen(fixture_a,git,result["screenshots"])
        eventually(lambda:driver.elements(driver.main,fixture_a.name,"Text"),"reopened_repository_not_visible",30)
        driver.observed_core()
        driver.click(driver.main,tabs[0])
        driver.rows(1,[fixture_a.name])
        # Reopening may legitimately update last-observed timestamps, but must
        # not insert the canceled path or change the recents/favorites values.
        final_prefs=registry_values()
        stable=lambda values:{k:v for k,v in values.items() if k[-1] in {"recents","recentFavorites"}}
        demand(stable(final_prefs)==stable(persisted),"reopen_changed_recent_membership")
        result["screenshots"].append(driver.screenshot(driver.main,"GD-010-C-reopened-recent.png"))
        driver.stop()
        demand(verify_payload(install,data,args.candidate)==payload,"installed_payload_changed")
        demand(hash_file(package)==data["package_sha256"] and hash_file(manifest)==args.manifest_sha256
               and hash_file(git)==args.git_sha256,"provenance_input_changed")
        result["observations"]["normal_gui_restart_observed"]=True
    finally:
        try:
            if driver:
                driver.emergency_stop()
        finally:
            after={p:snapshot(p) for p in before}
            result["fixture_after_sha256"]={p.name:snapshot_digest(v) for p,v in after.items()}
            result["observations"]["complete_fixture_source_unchanged"]=after==before
            demand(after==before,"source_fixture_changed")
    # No uninstall here: entire VM is discarded. Never delete unknown files.
    result["pilot_observations_passed"]=True


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--disposable-vm",action="store_true")
    for name in ("package","manifest","git","output"):
        p.add_argument("--"+name,type=Path,required=True)
    for name in ("candidate","manifest-sha256","git-sha256"):
        p.add_argument("--"+name,required=True)
    args=p.parse_args()
    demand(args.output.is_absolute() and args.output.parent.resolve(strict=True)==args.output.parent,
           "new_absolute_output_required")
    canonical(args.output.parent,True)
    demand(not args.output.is_relative_to(Path(__file__).resolve().parents[2]),"output_inside_source_checkout")
    args.output.mkdir()
    report={"schema":"gitdock-external-windows-ui-pilot-v1","reference":REFERENCE,"candidate":args.candidate
            if COMMIT.fullmatch(args.candidate) else None,"signed_candidate_verified":False,
            "formal_case_verified":False,"release_eligible":False,"formal_release_approved":False,
            "pilot_observations_passed":False,"observations":{},"screenshots":[]}
    try:
        run(args,args.output,report)
    except Exception as exc:
        report["failure"]={"type":type(exc).__name__}
        if isinstance(exc,Refusal):report["failure"]["code"]=str(exc)
        if isinstance(exc,OSError):report["failure"]["winerror"]=getattr(exc,"winerror",None)
    with (args.output/"report.json").open("x",encoding="utf-8") as f:
        json.dump(report,f,sort_keys=True,indent=2);f.write("\n")
    return 0 if report["pilot_observations_passed"] else 1


if __name__=="__main__":
    sys.exit(main())
