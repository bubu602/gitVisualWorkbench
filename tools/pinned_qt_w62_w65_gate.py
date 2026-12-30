"""Strict source-only W62–W65 evidence gate: eight named rows, no visual evidence."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import sys

import source_visual_manifest as visual
import v3_release_gate as gate
from pinned_qt_upload_gate import regular_read, digest, HEX, qt_log_text

LANE="workbench-w62-w65"
FUNCTIONS=("reuseCandidateActualLateSelectionAndFreshPath",
           "mergeToolDiagnosticActualOriginalLogAndPassiveExit",
           "archiveOriginActualLateSelection",
           "legacyLineDiagnosticActualSelectedLogAndStalePath")
ROWS=tuple(f"{fn}:{fmt}" for fn in FUNCTIONS for fmt in ("sha1","sha256"))
HEADER=r"^=== actual pinned Qt row ([^\s]+) ===[^\S\r\n]*$"
PASS=r"^PASS[^\S\r\n]*:[^\S\r\n]*([^\r\n]*)$"
EXIT=r"^actual row ([^\s]+) exit=([0-9]+)[^\S\r\n]*$"
TOTAL=r"^Totals:[^\r\n]*$"
GOOD_TOTAL=r"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, [0-9]+ms"


def validate_rows(log, success):
    gate.require(b"\0" not in log,"embedded NUL in W62–W65 raw log")
    text=qt_log_text(log)
    gate.require(not success or not re.search(r"^(?:SKIP|FAIL!|QFATAL)[^\S\r\n]*:",text,re.MULTILINE),"W62–W65 failed/skipped row")
    blocks=re.split(HEADER,text,flags=re.MULTILINE)
    rows=tuple(blocks[1::2])
    gate.require(len(re.findall(r"^=== actual pinned Qt row.*$",text,re.MULTILINE))==len(rows),
                 "malformed W62–W65 invocation header")
    gate.require(len(ROWS)==8 and rows==ROWS[:len(rows)] and (not success or rows==ROWS),
                 "W62–W65 exact invocation rows differ")
    totals_seen=passes_seen=exits_seen=0
    for row,body in zip(rows,blocks[2::2]):
        passes=list(re.finditer(PASS,body,re.MULTILINE))
        expected=("WorkspaceFlowTest::initTestCase()",
                  "WorkspaceFlowTest::"+row.replace(":","(",1)+")",
                  "WorkspaceFlowTest::cleanupTestCase()")
        actual=tuple(m.group(1).strip() for m in passes)
        gate.require(len(set(actual))==len(actual) and actual==tuple(x for x in expected if x in actual),
                     "W62–W65 foreign or disordered PASS")
        exits=list(re.finditer(EXIT,body,re.MULTILINE))
        gate.require(len(exits)==1 and exits[0].group(1)==row and 0<=int(exits[0].group(2))<=255,
                     "W62–W65 exact per-row exit differs")
        totals=list(re.finditer(TOTAL,body,re.MULTILINE))
        gate.require(len(totals)<=1 and all(m.start()<exits[0].start() for m in passes+totals)
                     and (not totals or all(m.start()<totals[0].start() for m in passes)),
                     "W62–W65 lifecycle or terminal order differs")
        if success:
            gate.require(actual==expected and exits[0].group(2)=="0" and len(totals)==1 and
                         re.fullmatch(GOOD_TOTAL,totals[0].group()) is not None and
                         not re.search(r"^(?:FAIL!|QFATAL)[^\S\r\n]*:",body,re.MULTILINE),
                         "W62–W65 actual successful terminal differs")
        passes_seen+=len(passes);exits_seen+=len(exits);totals_seen+=len(totals)
    gate.require(len(re.findall(PASS,text,re.MULTILINE))==passes_seen and
                 len(re.findall(EXIT,text,re.MULTILINE))==exits_seen and
                 len(re.findall(TOTAL,text,re.MULTILINE))==totals_seen and
                 len(re.findall(r"^actual row.*$",text,re.MULTILINE))==exits_seen,
                 "foreign PASS or terminal outside invocation")


def windows_binary_digest(path, expected_size):
    """Bounded no-follow digest using one consistent Win32 identity API.

    Python 3.15 Windows path-stat/fd-stat identity representations can differ
    on the same file. Use handle-native observations for the independent path
    open, held read, and final reopen, not a relaxed tuple comparison.
    """
    import ctypes as c
    from ctypes import wintypes as w

    class HandleInfo(c.Structure):
        _fields_=[("attributes",w.DWORD),("creation",w.FILETIME),
                  ("access",w.FILETIME),("write",w.FILETIME),("volume",w.DWORD),
                  ("size_high",w.DWORD),("size_low",w.DWORD),("links",w.DWORD),
                  ("index_high",w.DWORD),("index_low",w.DWORD)]

    class FileIdInfo(c.Structure):
        _fields_=[("volume",c.c_uint64),("identifier",c.c_ubyte*16)]

    kernel=c.WinDLL("kernel32",use_last_error=True)
    create=kernel.CreateFileW
    create.argtypes=[w.LPCWSTR,w.DWORD,w.DWORD,w.LPVOID,w.DWORD,w.DWORD,w.HANDLE]
    create.restype=w.HANDLE
    close=kernel.CloseHandle
    close.argtypes=[w.HANDLE];close.restype=w.BOOL
    file_type=kernel.GetFileType
    file_type.argtypes=[w.HANDLE];file_type.restype=w.DWORD
    get=kernel.GetFileInformationByHandle
    get.argtypes=[w.HANDLE,c.POINTER(HandleInfo)];get.restype=w.BOOL
    get_id=kernel.GetFileInformationByHandleEx
    get_id.argtypes=[w.HANDLE,c.c_int,w.LPVOID,w.DWORD];get_id.restype=w.BOOL
    read=kernel.ReadFile
    read.argtypes=[w.HANDLE,w.LPVOID,w.DWORD,c.POINTER(w.DWORD),w.LPVOID]
    read.restype=w.BOOL

    def observe(handle):
        raw,physical=HandleInfo(),FileIdInfo()
        gate.require(file_type(handle)==1 and get(handle,c.byref(raw)) and
                     get_id(handle,18,c.byref(physical),c.sizeof(physical)),
                     "native pinned binary identity unavailable")
        size=(raw.size_high<<32)|raw.size_low
        gate.require(physical.volume!=0 and any(physical.identifier) and
                     not raw.attributes&0x410 and raw.links==1 and 0<size<=2*1024**3,
                     "unsafe native pinned binary")
        # Access time can change due to the verified read; other identity and
        # observed metadata remain identical using the same kernel API.
        return (physical.volume,bytes(physical.identifier),raw.volume,
                (raw.index_high<<32)|raw.index_low,size,raw.links,raw.attributes,
                (raw.creation.dwHighDateTime<<32)|raw.creation.dwLowDateTime,
                (raw.write.dwHighDateTime<<32)|raw.write.dwLowDateTime)

    def open_named(want_read):
        # OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT | BACKUP_SEMANTICS.
        # During the actual read hold only FILE_SHARE_READ; no mutation.
        h=create(str(path),0x80000000 if want_read else 0x80,
                 1 if want_read else 7,None,3,0x00200000|0x02000000,None)
        gate.require(h not in (None,c.c_void_p(-1).value),"native pinned binary open refused")
        return h

    named=open_named(False)
    try:
        initial=observe(named)
    finally:
        close(named)
    gate.require(initial[4]==expected_size,"native pinned binary size changed")
    held=open_named(True)
    try:
        gate.require(observe(held)==initial,"native pinned binary identity changed")
        h=hashlib.sha256();remaining=expected_size
        buf=c.create_string_buffer(1024*1024)
        while remaining:
            n=w.DWORD()
            gate.require(read(held,buf,min(len(buf),remaining),c.byref(n),None)
                         and 0<n.value<=remaining,"short native pinned binary")
            h.update(buf.raw[:n.value]);remaining-=n.value
        n=w.DWORD()
        gate.require(read(held,buf,1,c.byref(n),None) and n.value==0 and
                     observe(held)==initial,"native pinned binary changed")
        again=open_named(False)
        try:
            gate.require(observe(again)==initial,"native pinned binary name changed")
        finally:
            close(again)
        return h.hexdigest()
    finally:
        close(held)


def binary_digest(path):
    # Streaming bounded direct regular-file observation. Check the handle and
    # its named identity before/after; never follow a substituted final link.
    path=Path(path)
    before=path.lstat()
    stamp=lambda s:(s.st_dev,s.st_ino,s.st_mode,s.st_nlink,s.st_size,s.st_mtime_ns,s.st_ctime_ns)
    gate.require(path.is_absolute() and path.resolve(strict=True)==path and stat.S_ISREG(before.st_mode)
                 and 0<before.st_size<=2*1024**3,"unsafe pinned binary")
    if os.name=="nt":
        gate.require(not path.is_symlink() and not getattr(before,"st_file_attributes",0)&0x400
                     and before.st_nlink==1,"unsafe Windows pinned binary name")
        return windows_binary_digest(path,before.st_size)
    fd=os.open(path,os.O_RDONLY|getattr(os,"O_NOFOLLOW",0))
    with os.fdopen(fd,"rb") as f:
        gate.require(stamp(os.fstat(f.fileno()))==stamp(before),"pinned binary identity changed")
        h=hashlib.sha256();remaining=before.st_size
        while remaining:
            data=f.read(min(1024*1024,remaining))
            gate.require(bool(data),"short pinned binary")
            h.update(data);remaining-=len(data)
        gate.require(not f.read(1) and stamp(os.fstat(f.fileno()))==stamp(before),"pinned binary changed")
    gate.require(stamp(path.lstat())==stamp(before),"pinned binary name changed")
    return h.hexdigest()


def validate(out,candidate,platform,run_id,attempt,exit_code,source_core,source_qt,git_exe,work):
    gate.require(out.is_absolute() and out.resolve(strict=True)==out and out.is_dir() and
                 out.name=="pinned-qt-"+LANE and out.parent.name=="acceptance",
                 "unexpected W62–W65 evidence directory")
    gate.require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}",candidate) and platform=="ubuntu-24.04" and
                 re.fullmatch(r"[1-9][0-9]{0,19}",run_id) and re.fullmatch(r"[1-9][0-9]{0,5}",attempt) and
                 type(exit_code) is int and 0<=exit_code<=255,"invalid W62–W65 identity")
    # Even failure diagnostics do not bind any image, sidecar or other extra
    # member. The visual directory is a quarantine for unexpected captures.
    gate.require({p.name for p in out.iterdir()}=={"manifest.json","qt-"+LANE+".log","visual"},
                 "unexpected W62–W65 diagnostic member")
    images=out/"visual"
    gate.require(images.is_dir() and images.resolve(strict=True)==images and not any(images.iterdir()),
                 "W62–W65 has no capture contract")
    raw=regular_read(out/"manifest.json",4096)
    data=json.loads(raw,object_pairs_hook=visual.unique_object)
    keys={"schema","candidate","platform","run_id","run_attempt","source_only","installed_acceptance",
          "production_package","test_status","exit_code","core_sha256","workspace_flow_test_sha256",
          "fixture_git_sha256","log_sha256","capture_count","hook_interpreter_required"}
    gate.require(isinstance(data,dict) and set(data)==keys and data["schema"]=="gitdock-source-only-pinned-qt-"+LANE+"-v1"
                 and data["candidate"]==candidate and data["platform"]==platform and data["run_id"]==run_id and data["run_attempt"]==attempt
                 and data["source_only"] is True and data["installed_acceptance"] is False and data["production_package"] is False
                 and data["hook_interpreter_required"] is False and type(data["capture_count"]) is int and data["capture_count"]==0
                 and type(data["exit_code"]) is int and data["exit_code"]==exit_code and data["test_status"]==("passed" if exit_code==0 else "failed"),
                 "W62–W65 manifest identity differs")
    gate.require(work.is_absolute() and work.resolve(strict=True)==work and work.is_dir(),"unsafe isolated executable directory")
    for field,path,copy in (("core_sha256",source_core,work/"gitdock-core"),
                            ("workspace_flow_test_sha256",source_qt,work/"workspace_flow_test"),
                            ("fixture_git_sha256",git_exe,None)):
        expected=data[field]
        gate.require(isinstance(expected,str) and HEX.fullmatch(expected) and binary_digest(path)==expected and
                     (copy is None or binary_digest(copy)==expected),"pinned binary digest differs")
    log=regular_read(out/("qt-"+LANE+".log"),32*1024*1024)
    gate.require(data["log_sha256"]==digest(log),"W62–W65 raw log digest differs")
    validate_rows(log,exit_code==0)
    return {"diagnostics_bound":"true","visual_bound":"false"}


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("directory","source-core","source-qt","git-exe","work"):p.add_argument("--"+name,type=Path,required=True)
    for name in ("candidate","platform","run-id","attempt"):p.add_argument("--"+name,required=True)
    p.add_argument("--exit-code",type=int,required=True)
    a=p.parse_args()
    try:
        values=validate(a.directory,a.candidate,a.platform,a.run_id,a.attempt,a.exit_code,a.source_core,a.source_qt,a.git_exe,a.work)
        if os.environ.get("GITHUB_OUTPUT"):
            with Path(os.environ["GITHUB_OUTPUT"]).open("a",encoding="utf-8") as f:
                f.write("".join(f"{k}={v}\n" for k,v in values.items()))
        print("Pinned W62–W65 source diagnostic files validated; no visual evidence.")
        return 0
    except (OSError,ValueError,KeyError,TypeError):
        print("Pinned W62–W65 source evidence gate refused.")
        return 1

if __name__=="__main__":sys.exit(main())
