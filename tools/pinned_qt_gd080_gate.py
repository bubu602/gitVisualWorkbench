"""Dedicated GD080 selected SSH Ed25519 public-key verification and retired receipt behavior-only pinned source evidence."""
import argparse
import json
import os
from pathlib import Path
import re
import sys

import source_visual_manifest as visual
import v3_release_gate as gate
from pinned_qt_upload_gate import regular_read, digest, HEX, qt_log_text
from pinned_qt_w62_w65_gate import binary_digest

SYSTEM_VERIFIER=Path("/usr/bin/ssh-keygen")
LANE="pinned-qt-gd080"
CASE="commitSshActualSelectedKeyVerificationAndRetiredReceipt"
FORMATS=("sha1","sha256")
ROWS=tuple(f"{CASE}:{fmt}" for fmt in FORMATS)
RAW_NAMES={name for fmt in FORMATS for name in (f"qt-{fmt}.log",f"qt-{fmt}.log.functions")} | {"row-exits.tsv"}


def validate_row(raw,fmt):
    gate.require(fmt in FORMATS and b"\0" not in raw and raw.endswith(b"\n"),"invalid GD080 row")
    text=qt_log_text(raw)
    lines=text.split("\n")[:-1]
    start="********* Start testing of WorkspaceFlowTest *********"
    finish="********* Finished testing of WorkspaceFlowTest *********"
    frames=[line for line in lines if re.fullmatch(r"[ \t]*\*+[ \t]+(?:Start|Finished)[ \t]+testing[ \t]+of.*",line)]
    gate.require(len(lines)>=6 and lines[0]==start and lines[-1]==finish and frames==[start,finish],
                 "GD080 exact outermost Qt frame differs")
    terminal=re.compile(r"^[ \t]*((?:PASS!?|FAIL!?|SKIP!?|QFATAL!?|XFAIL!?|XPASS!?|BPASS!?|BFAIL!?|BXFAIL!?|BXPASS!?|BSKIP!?)[ \t]*:[^\n]*|Totals:[^\n]*)$",re.MULTILINE)
    terminals=[match.group(0) for match in terminal.finditer(text)]
    gate.require(len(terminals)==4,"GD080 exact lifecycle count differs")
    expected=("WorkspaceFlowTest::initTestCase()",
              f"WorkspaceFlowTest::{CASE}({fmt})",
              "WorkspaceFlowTest::cleanupTestCase()")
    for line,want in zip(terminals[:3],expected):
        gate.require(re.fullmatch(r"PASS[ \t]*:[ \t]*"+re.escape(want),line) is not None,
                     "GD080 exact PASS or row order differs")
    gate.require(lines[-2]==terminals[3],"GD080 Totals must immediately precede final frame")
    total=re.fullmatch(r"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, ([0-9]+)ms",terminals[3])
    gate.require(total is not None and len(total.group(1))<=6 and int(total.group(1))<=160000,
                 "GD080 exact terminal or time differs")
    return int(total.group(1))


def validate_discovery(raw):
    gate.require(b"\0" not in raw and raw.endswith(b"\n"),"invalid GD080 discovery bytes")
    names=qt_log_text(raw).split("\n")[:-1]
    gate.require(bool(names) and len(names)==len(set(names)) and names.count(CASE)==1 and
                 all(re.fullmatch(r"[A-Za-z][A-Za-z0-9_]*",name) for name in names),
                 "GD080 absent, duplicate or malformed discovery")
    return names


def evidence(out,candidate,platform,run_id,attempt,source_core,source_qt,git_exe,work,expected_pins,with_manifest):
    gate.require(out.is_absolute() and out.resolve(strict=True)==out and out.is_dir() and
                 out.name==LANE and out.parent.name=="acceptance","unexpected GD080 evidence directory")
    gate.require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}",candidate) and platform=="ubuntu-24.04" and
                 re.fullmatch(r"[1-9][0-9]{0,19}",run_id) and re.fullmatch(r"[1-9][0-9]{0,5}",attempt),
                 "invalid GD080 evidence identity")
    expected_members=RAW_NAMES|({"manifest.json"} if with_manifest else set())
    gate.require({p.name for p in out.iterdir()}==expected_members,"unexpected GD080 evidence member")
    gate.require(work.is_absolute() and work.resolve(strict=True)==work and work.is_dir(),"unsafe GD080 runtime directory")
    gate.require(len(expected_pins)==4 and SYSTEM_VERIFIER.resolve(strict=True)==SYSTEM_VERIFIER,"GD080 fixed verifier identity differs")
    pins={}
    for field,path,copy,expected in (
        ("core_sha256",source_core,work/"gitdock-core",expected_pins[0]),
        ("workspace_flow_test_sha256",source_qt,work/"workspace_flow_test",expected_pins[1]),
        ("fixture_git_sha256",git_exe,None,expected_pins[2]),
        ("system_ssh_keygen_sha256",SYSTEM_VERIFIER,None,expected_pins[3])):
        gate.require(HEX.fullmatch(expected) is not None and binary_digest(path)==expected and
                     (copy is None or binary_digest(copy)==expected),"GD080 pinned binary digest differs")
        pins[field]=expected
    exits=regular_read(out/"row-exits.tsv",8192)
    gate.require(exits=="".join(f"{row}\t0\n" for row in ROWS).encode("ascii"),"GD080 actual wrapper exits differ")
    rows=[]
    first=None
    for fmt in FORMATS:
        log=regular_read(out/f"qt-{fmt}.log",32*1024*1024)
        discovery=regular_read(out/f"qt-{fmt}.log.functions",64*1024)
        names=validate_discovery(discovery)
        gate.require(first is None or (first==discovery),"GD080 discovery changed between rows")
        first=discovery
        rows.append(dict(row=f"{CASE}:{fmt}",exit_code=0,elapsed_ms=validate_row(log,fmt),
                         log_sha256=digest(log),discovery_sha256=digest(discovery),
                         discovered_functions=len(names)))
    return dict(schema="gitdock-source-only-pinned-qt-gd080-v1",candidate=candidate,
                platform=platform,run_id=run_id,run_attempt=attempt,source_only=True,
                installed_acceptance=False,production_package=False,visual_credit=False,formal_credit=False,
                signer_identity_credit=False,global_trust_credit=False,private_key_access_authorized=False,production_writes_authorized=False,
                row_exits_sha256=digest(exits),
                test_status="passed",exit_code=0,rows=rows,**pins)


def bind(out,**context):
    actual=evidence(out,with_manifest=False,**context)
    path=out/"manifest.json"
    with path.open("x",encoding="utf-8") as f:
        json.dump(actual,f,indent=2)
    saved=json.loads(regular_read(path,8192),object_pairs_hook=visual.unique_object)
    gate.require(saved==actual==evidence(out,with_manifest=True,**context),
                 "GD080 manifest or raw evidence changed during binding")
    return saved


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("directory","source-core","source-qt","git-exe","work"):
        p.add_argument("--"+name,type=Path,required=True)
    for name in ("candidate","platform","run-id","attempt","core-pin","qt-pin","git-pin","ssh-pin"):
        p.add_argument("--"+name,required=True)
    a=p.parse_args()
    try:
        bind(a.directory,candidate=a.candidate,platform=a.platform,run_id=a.run_id,attempt=a.attempt,
             source_core=a.source_core,source_qt=a.source_qt,git_exe=a.git_exe,work=a.work,
             expected_pins=(a.core_pin,a.qt_pin,a.git_pin,a.ssh_pin))
        if os.environ.get("GITHUB_OUTPUT"):
            with Path(os.environ["GITHUB_OUTPUT"]).open("a",encoding="utf-8") as f:
                f.write("diagnostics_bound=true\n")
        print("Pinned GD080 behavior-only rows and exact diagnostics bound; no signer identity, global trust, private key access, visual or formal credit.")
        return 0
    except (OSError,ValueError,KeyError,TypeError):
        print("Pinned GD080 diagnostic binding refused.")
        return 1


if __name__=="__main__":
    sys.exit(main())
