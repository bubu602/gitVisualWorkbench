"""Strict source-only W77: six named rows and six exact SHA1 scopes."""
import argparse
import json
import os
from pathlib import Path
import re
import sys

import source_visual_manifest as visual
import v3_release_gate as gate
from pinned_qt_upload_gate import regular_read, digest, HEX, qt_log_text

LANE="workbench-w77"
FUNCTIONS=('snapshotZipSelectedCollisionAndCancel','extractWorkbenchActualCollisionAlternate','submoduleComponentWorkbenchActualSelectedAndPassiveAudit')
# Real modal metadata check and two full workbenches: no installed/formal credit.
REQUIRED_SCOPES={
    "GD-059-selected-existing-zip-collision--snapshotZipSelectedCollisionAndCancel--sha1.png":
        ("modal_dialog","snapshot_zip_selected_collision_modal",None),
    "GD-059-selected-alternate-zip-no-publication--snapshotZipSelectedCollisionAndCancel--sha1.png":
        ("modal_dialog","snapshot_zip_alternate_no_publication_modal",None),
}
REQUIRED_SCOPES.update({
    f"{prefix}-{variant}-workbench--{fn}--sha1.png": (scope,surface,dims)
    for fn,prefix,surface in (
        (FUNCTIONS[1],"GD-105-private-collision","extract_private_collision_preserved_page"),
        (FUNCTIONS[2],"GD-195-selected-pointer","submodule_component_selected_pointer_page"))
    for variant,scope,dims in (("full","workbench_wide",(1600,900)),
                               ("narrow","workbench_narrow",(1100,650)))
})
ROWS=tuple(f"{fn}:{fmt}" for fn in FUNCTIONS for fmt in ("sha1","sha256"))
HEADER=r"^=== actual pinned Qt row ([^\s]+) ===[^\S\r\n]*$"
PASS=r"^PASS[^\S\r\n]*:[^\S\r\n]*([^\r\n]*)$"
EXIT=r"^actual row ([^\s]+) exit=([0-9]+)[^\S\r\n]*$"
TOTAL=r"^Totals:[^\r\n]*$"
GOOD_TOTAL=r"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, [0-9]+ms"


def validate_rows(log, success):
    gate.require(b"\0" not in log,"embedded NUL in W77 raw log")
    text=qt_log_text(log)
    gate.require(not success or not re.search(r"^(?:SKIP|FAIL!|QFATAL)[^\S\r\n]*:",text,re.MULTILINE),"W77 failed/skipped row")
    blocks=re.split(HEADER,text,flags=re.MULTILINE)
    rows=tuple(blocks[1::2])
    gate.require(len(re.findall(r"^=== actual pinned Qt row.*$",text,re.MULTILINE))==len(rows),
                 "malformed W77 invocation header")
    gate.require(len(ROWS)==6 and rows==ROWS[:len(rows)] and (not success or rows==ROWS),
                 "W77 exact invocation rows differ")
    totals_seen=passes_seen=exits_seen=0
    for row,body in zip(rows,blocks[2::2]):
        passes=list(re.finditer(PASS,body,re.MULTILINE))
        expected=("WorkspaceFlowTest::initTestCase()",
                  "WorkspaceFlowTest::"+row.replace(":","(",1)+")",
                  "WorkspaceFlowTest::cleanupTestCase()")
        actual=tuple(m.group(1).strip() for m in passes)
        gate.require(len(set(actual))==len(actual) and actual==tuple(x for x in expected if x in actual),
                     "W77 foreign or disordered PASS")
        exits=list(re.finditer(EXIT,body,re.MULTILINE))
        gate.require(len(exits)==1 and exits[0].group(1)==row and 0<=int(exits[0].group(2))<=255,
                     "W77 exact per-row exit differs")
        totals=list(re.finditer(TOTAL,body,re.MULTILINE))
        gate.require(len(totals)<=1 and all(m.start()<exits[0].start() for m in passes+totals)
                     and (not totals or all(m.start()<totals[0].start() for m in passes)),
                     "W77 lifecycle or terminal order differs")
        if success:
            gate.require(actual==expected and exits[0].group(2)=="0" and len(totals)==1 and
                         re.fullmatch(GOOD_TOTAL,totals[0].group()) is not None and
                         not re.search(r"^(?:FAIL!|QFATAL)[^\S\r\n]*:",body,re.MULTILINE),
                         "W77 actual successful terminal differs")
        passes_seen+=len(passes);exits_seen+=len(exits);totals_seen+=len(totals)
    gate.require(len(re.findall(PASS,text,re.MULTILINE))==passes_seen and
                 len(re.findall(EXIT,text,re.MULTILINE))==exits_seen and
                 len(re.findall(TOTAL,text,re.MULTILINE))==totals_seen and
                 len(re.findall(r"^actual row.*$",text,re.MULTILINE))==exits_seen,
                 "foreign PASS or terminal outside invocation")


# Reuse the independent bounded binary digest implementation unchanged.
from pinned_qt_w62_w65_gate import binary_digest


# Use the unchanged bounded complete decoder already independently reviewed.
from pinned_qt_w66_w67_gate import validate_png_stream


def checked_png(path,width,height,expected):
    raw=regular_read(path,32*1024*1024)
    gate.require(digest(raw)==expected,"PNG actual digest differs")
    validate_png_stream(raw,width,height)


def validate_captures(actual,images,success):
    gate.require(len(REQUIRED_SCOPES)==6 and all(visual.SCOPED_FIXTURES.get(name)==expected
                 for name,expected in REQUIRED_SCOPES.items()),"W77 registry differs")
    captures=actual["captures"]
    names={x["path"] for x in captures}
    gate.require(len(names)==len(captures) and names<=REQUIRED_SCOPES.keys() and
                 (not success or names==REQUIRED_SCOPES.keys()),"W77 exact capture membership differs")
    gate.require(len({x["sha256"] for x in captures})==len(captures),"duplicate capture digest")
    for x in captures:
        name=x["path"];observed=x["capture_scope"];scope,surface,dims=REQUIRED_SCOPES[name]
        gate.require(observed.get("sidecar_verified") is True,"W77 actual scope unverified")
        lw,lh=observed["logical_width"],observed["logical_height"]
        gate.require((dims is None and scope=="modal_dialog" and 600<=lw<=1600 and 350<=lh<=1200) or dims==(lw,lh), "W77 logical scope differs")
        pw,ph=x["width"],x["height"]
        gate.require(observed["sidecar_verified"] is True and observed["kind"]==scope and observed["surface"]==surface and
                     (observed["pixel_width"],observed["pixel_height"])==(pw,ph) and
                     x["id"]==name[:6] and x["reference_kind"]=="page" and x["visual_review"]=="pending",
                     "W77 actual scope differs")
        # The source sidecar binds logical and actual PNG pixel dimensions,
        # not a device-reported DPR. Require a consistent derived scale (one
        # pixel rounding tolerance) without claiming visual fidelity.
        gate.require(lw<=pw<=4*lw and lh<=ph<=4*lh and abs(pw*lh-ph*lw)<=max(lw,lh),
                     "W77 inconsistent logical/pixel scale")
        checked_png(images/name,pw,ph,x["sha256"])
    return len(captures)


def validate(out,candidate,platform,run_id,attempt,exit_code,source_core,source_qt,git_exe,work,visual_bound):
    gate.require(out.is_absolute() and out.resolve(strict=True)==out and out.is_dir() and
                 out.name=="pinned-qt-"+LANE and out.parent.name=="acceptance",
                 "unexpected W77 evidence directory")
    gate.require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}",candidate) and platform=="ubuntu-24.04" and
                 re.fullmatch(r"[1-9][0-9]{0,19}",run_id) and re.fullmatch(r"[1-9][0-9]{0,5}",attempt) and
                 type(exit_code) is int and 0<=exit_code<=255,"invalid W77 identity")
    gate.require({p.name for p in out.iterdir()}=={"manifest.json","qt-"+LANE+".log","visual"},
                 "unexpected W77 diagnostic member")
    images=out/"visual"
    gate.require(type(visual_bound) is bool,"invalid visual binding status")
    raw=regular_read(out/"manifest.json",4096)
    data=json.loads(raw,object_pairs_hook=visual.unique_object)
    keys={"schema","candidate","platform","run_id","run_attempt","source_only","installed_acceptance",
          "production_package","test_status","exit_code","core_sha256","workspace_flow_test_sha256",
          "fixture_git_sha256","log_sha256","capture_count","source_visual_manifest_sha256","hook_interpreter_required"}
    gate.require(isinstance(data,dict) and set(data)==keys and data["schema"]=="gitdock-source-only-pinned-qt-"+LANE+"-v1"
                 and data["candidate"]==candidate and data["platform"]==platform and data["run_id"]==run_id and data["run_attempt"]==attempt
                 and data["source_only"] is True and data["installed_acceptance"] is False and data["production_package"] is False
                 and data["hook_interpreter_required"] is False
                 and type(data["exit_code"]) is int and data["exit_code"]==exit_code and data["test_status"]==("passed" if exit_code==0 else "failed"),
                 "W77 manifest identity differs")
    gate.require(work.is_absolute() and work.resolve(strict=True)==work and work.is_dir(),"unsafe isolated executable directory")
    for field,path,copy in (("core_sha256",source_core,work/"gitdock-core"),
                            ("workspace_flow_test_sha256",source_qt,work/"workspace_flow_test"),
                            ("fixture_git_sha256",git_exe,None)):
        expected=data[field]
        gate.require(isinstance(expected,str) and HEX.fullmatch(expected) and binary_digest(path)==expected and
                     (copy is None or binary_digest(copy)==expected),"pinned binary digest differs")
    log=regular_read(out/("qt-"+LANE+".log"),32*1024*1024)
    gate.require(data["log_sha256"]==digest(log),"W77 raw log digest differs")
    validate_rows(log,exit_code==0)
    if visual_bound:
        gate.require(images.is_dir() and images.resolve(strict=True)==images,"unsafe visual evidence directory")
        bound_raw=regular_read(images/"source-visual-manifest.json",4*1024*1024)
        gate.require(data["source_visual_manifest_sha256"]==digest(bound_raw),"source visual manifest digest differs")
        previous=json.loads(bound_raw,object_pairs_hook=visual.unique_object)
        actual=visual.manifest(images,candidate,platform,run_id,"success" if exit_code==0 else "failure",recheck_existing_manifest=True)
        gate.require(previous==actual,"visual evidence changed after binding")
        count=validate_captures(actual,images,exit_code==0)
        gate.require(type(data["capture_count"]) is int and data["capture_count"]==count,"capture count mismatch")
    else:
        # Invalid/unbound images are never uploaded, including failure runs.
        gate.require(exit_code!=0 and data["source_visual_manifest_sha256"] is None and data["capture_count"] is None,
                     "unbound visual cannot authorize a successful result")
    return {"diagnostics_bound":"true","visual_bound":"true" if visual_bound else "false"}


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ("directory","source-core","source-qt","git-exe","work"):p.add_argument("--"+name,type=Path,required=True)
    for name in ("candidate","platform","run-id","attempt"):p.add_argument("--"+name,required=True)
    p.add_argument("--exit-code",type=int,required=True)
    p.add_argument("--visual-bound",choices=("true","false"),required=True)
    a=p.parse_args()
    try:
        values=validate(a.directory,a.candidate,a.platform,a.run_id,a.attempt,a.exit_code,a.source_core,a.source_qt,a.git_exe,a.work,a.visual_bound=="true")
        if os.environ.get("GITHUB_OUTPUT"):
            with Path(os.environ["GITHUB_OUTPUT"]).open("a",encoding="utf-8") as f:
                f.write("".join(f"{k}={v}\n" for k,v in values.items()))
        print("Pinned W77 source-only diagnostic files validated; visual subtree "+("bound." if a.visual_bound=="true" else "withheld.") )
        return 0
    except (OSError,ValueError,KeyError,TypeError):
        print("Pinned W77 source evidence gate refused.")
        return 1

if __name__=="__main__":sys.exit(main())
