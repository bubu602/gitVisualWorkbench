"""Separate GD017 workbench scopes and isolated viewer behavior-only pinned evidence."""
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

CASES={"workbench":"gitHelpWorkbenchActualSelectedNativeAndLateScope",
       "viewer":"gitHelpWorkbenchActualIsolatedViewerMetadataAndLateScope"}
FORMATS=("sha1","sha256")
REQUIRED_SCOPES={
    f"GD-017-selected-native-{variant}-workbench--{CASES['workbench']}--sha1.png":
        (scope,"git_help_selected_native_page",dims)
    for variant,scope,dims in (("full","workbench_wide",(1600,900)),
                               ("narrow","workbench_narrow",(1100,650)))
}
from pinned_qt_w66_w67_gate import validate_png_stream
RAW_NAMES={name for fmt in FORMATS for name in (f"qt-{fmt}.log",f"qt-{fmt}.log.functions")}


def validate_row(raw,lane,fmt):
    gate.require(lane in CASES and fmt in FORMATS and b"\0" not in raw,"invalid GD017 row")
    text=qt_log_text(raw)
    terminals=re.findall(r"^(PASS[ \t]*:[^\n]*|FAIL![ \t]*:[^\n]*|SKIP[ \t]*:[^\n]*|QFATAL[ \t]*:[^\n]*|XFAIL[ \t]*:[^\n]*|XPASS[ \t]*:[^\n]*|BPASS[ \t]*:[^\n]*|BFAIL!?[ \t]*:[^\n]*|BXFAIL[ \t]*:[^\n]*|BXPASS[ \t]*:[^\n]*|BSKIP!?[ \t]*:[^\n]*|Totals:[^\n]*)$",text,re.MULTILINE)
    gate.require(len(terminals)==4,"GD017 exact lifecycle count differs")
    expected=("WorkspaceFlowTest::initTestCase()",
              f"WorkspaceFlowTest::{CASES[lane]}({fmt})",
              "WorkspaceFlowTest::cleanupTestCase()")
    for line,want in zip(terminals[:3],expected):
        gate.require(re.fullmatch(r"PASS[ \t]*:[ \t]*"+re.escape(want),line) is not None,
                     "GD017 exact PASS or row order differs")
    total=re.fullmatch(r"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, ([0-9]+)ms",terminals[3])
    gate.require(total is not None and len(total.group(1))<=6 and int(total.group(1))<=160000,
                 "GD017 exact terminal or time differs")
    return int(total.group(1))


def validate_discovery(raw):
    gate.require(b"\0" not in raw and raw.endswith(b"\n"),"invalid GD017 discovery bytes")
    names=qt_log_text(raw).split("\n")[:-1]
    gate.require(bool(names) and len(names)==len(set(names)) and all(names.count(case)==1 for case in CASES.values()) and
                 all(re.fullmatch(r"[A-Za-z][A-Za-z0-9_]*",name) for name in names),
                 "GD017 absent, duplicate or malformed discovery")
    return names


def checked_png(path,width,height,expected):
    raw=regular_read(path,32*1024*1024)
    gate.require(digest(raw)==expected,"PNG actual digest differs")
    validate_png_stream(raw,width,height)


def validate_captures(actual,images):
    gate.require(len(REQUIRED_SCOPES)==2 and all(visual.SCOPED_FIXTURES.get(name)==expected
                 for name,expected in REQUIRED_SCOPES.items()),"GD017 registry differs")
    captures=actual["captures"]
    names={x["path"] for x in captures}
    gate.require(len(names)==len(captures) and names<=REQUIRED_SCOPES.keys() and
                 names==REQUIRED_SCOPES.keys(),"GD017 exact capture membership differs")
    gate.require(len({x["sha256"] for x in captures})==len(captures),"duplicate capture digest")
    for x in captures:
        name=x["path"];observed=x["capture_scope"];scope,surface,(lw,lh)=REQUIRED_SCOPES[name]
        pw,ph=x["width"],x["height"]
        gate.require(observed["sidecar_verified"] is True and observed["kind"]==scope and observed["surface"]==surface and
                     (observed["logical_width"],observed["logical_height"])==(lw,lh) and
                     (observed["pixel_width"],observed["pixel_height"])==(pw,ph) and
                     x["id"]==name[:6] and x["reference_kind"]=="page" and x["visual_review"]=="pending",
                     "GD017 actual scope differs")
        # The source sidecar binds logical and actual PNG pixel dimensions,
        # not a device-reported DPR. Require a consistent derived scale (one
        # pixel rounding tolerance) without claiming visual fidelity.
        gate.require(lw<=pw<=4*lw and lh<=ph<=4*lh and abs(pw*lh-ph*lw)<=max(lw,lh),
                     "GD017 inconsistent logical/pixel scale")
        checked_png(images/name,pw,ph,x["sha256"])
    return len(captures)


def evidence(out,lane,candidate,platform,run_id,attempt,source_core,source_qt,git_exe,work,expected_pins,with_manifest):
    gate.require(out.is_absolute() and out.resolve(strict=True)==out and out.is_dir() and
                 lane in CASES and out.name=="pinned-qt-gd017-"+lane and out.parent.name=="acceptance","unexpected GD017 evidence directory")
    gate.require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}",candidate) and platform=="ubuntu-24.04" and
                 re.fullmatch(r"[1-9][0-9]{0,19}",run_id) and re.fullmatch(r"[1-9][0-9]{0,5}",attempt),
                 "invalid GD017 evidence identity")
    expected_members=RAW_NAMES|({"manifest.json"} if with_manifest else set())|({"visual"} if lane=="workbench" else set())
    gate.require({p.name for p in out.iterdir()}==expected_members,"unexpected GD017 evidence member")
    gate.require(work.is_absolute() and work.resolve(strict=True)==work and work.is_dir(),"unsafe GD017 runtime directory")
    pins={}
    for field,path,copy,expected in (
        ("core_sha256",source_core,work/"gitdock-core",expected_pins[0]),
        ("workspace_flow_test_sha256",source_qt,work/"workspace_flow_test",expected_pins[1]),
        ("fixture_git_sha256",git_exe,None,expected_pins[2])):
        gate.require(HEX.fullmatch(expected) is not None and binary_digest(path)==expected and
                     (copy is None or binary_digest(copy)==expected),"GD017 pinned binary digest differs")
        pins[field]=expected
    rows=[]
    first=None
    for fmt in FORMATS:
        log=regular_read(out/f"qt-{fmt}.log",32*1024*1024)
        discovery=regular_read(out/f"qt-{fmt}.log.functions",64*1024)
        names=validate_discovery(discovery)
        gate.require(first is None or (first==discovery),"GD017 discovery changed between rows")
        first=discovery
        rows.append(dict(row=f"{CASES[lane]}:{fmt}",exit_code=0,elapsed_ms=validate_row(log,lane,fmt),
                         log_sha256=digest(log),discovery_sha256=digest(discovery),
                         discovered_functions=len(names)))
    capture_count=0
    visual_manifest_sha256=None
    if lane=="workbench":
        images=out/"visual"
        gate.require(images.resolve(strict=True)==images and images.is_dir(),"unsafe GD017 visual directory")
        actual=visual.manifest(images,candidate,platform,run_id,"success",recheck_existing_manifest=with_manifest)
        validate_captures(actual,images)
        capture_count=len(actual["captures"])
        if with_manifest:
            bound=regular_read(images/"source-visual-manifest.json",4*1024*1024)
            gate.require(json.loads(bound,object_pairs_hook=visual.unique_object)==actual,"GD017 capture manifest changed")
            visual_manifest_sha256=digest(bound)
        else:
            visual_manifest_sha256=digest(json.dumps(actual,indent=2,ensure_ascii=False).encode("utf-8"))
    return dict(schema="gitdock-source-only-pinned-qt-gd017-"+lane+"-v1",candidate=candidate,
                platform=platform,run_id=run_id,run_attempt=attempt,source_only=True,
                installed_acceptance=False,production_package=False,visual_credit=False,
                capture_count=capture_count,source_visual_manifest_sha256=visual_manifest_sha256,
                test_status="passed",exit_code=0,rows=rows,**pins)


def bind(out,**context):
    actual=evidence(out,with_manifest=False,**context)
    if context["lane"]=="workbench":
        images=out/"visual"
        current=visual.manifest(images,context["candidate"],context["platform"],context["run_id"],"success")
        validate_captures(current,images)
        raw=json.dumps(current,indent=2,ensure_ascii=False).encode("utf-8")
        gate.require(digest(raw)==actual["source_visual_manifest_sha256"],"GD017 source capture changed before binding")
        with (images/"source-visual-manifest.json").open("xb") as f:
            f.write(raw)
    path=out/"manifest.json"
    with path.open("x",encoding="utf-8") as f:
        json.dump(actual,f,indent=2)
    saved=json.loads(regular_read(path,8192),object_pairs_hook=visual.unique_object)
    gate.require(saved==actual==evidence(out,with_manifest=True,**context),
                 "GD017 manifest or raw evidence changed during binding")
    return saved


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("directory","source-core","source-qt","git-exe","work"):
        p.add_argument("--"+name,type=Path,required=True)
    for name in ("lane","candidate","platform","run-id","attempt","core-pin","qt-pin","git-pin"):
        p.add_argument("--"+name,required=True)
    a=p.parse_args()
    try:
        bind(a.directory,lane=a.lane,candidate=a.candidate,platform=a.platform,run_id=a.run_id,attempt=a.attempt,
             source_core=a.source_core,source_qt=a.source_qt,git_exe=a.git_exe,work=a.work,
             expected_pins=(a.core_pin,a.qt_pin,a.git_pin))
        if os.environ.get("GITHUB_OUTPUT"):
            with Path(os.environ["GITHUB_OUTPUT"]).open("a",encoding="utf-8") as f:
                f.write("diagnostics_bound=true\n")
                f.write("visual_bound="+("true" if a.lane=="workbench" else "false")+"\n")
        print("Pinned GD017 exact native source rows and scoped diagnostics bound; no installed/formal credit.")
        return 0
    except (OSError,ValueError,KeyError,TypeError):
        print("Pinned GD017 diagnostic binding refused.")
        return 1


if __name__=="__main__":
    sys.exit(main())
