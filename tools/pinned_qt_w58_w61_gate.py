"""Strict isolated W58–W61 source-only evidence uploader gate.

The six reviewed real source fixtures require twelve exact paired rows and
five explicit scoped captures. No ordinary Unknown capture can substitute.
"""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re
import sys

import source_visual_manifest as visual
import v3_release_gate as gate
from pinned_qt_upload_gate import regular_read,digest,HEX,qt_log_text

LANE="workbench-w58-w61"
FUNCTIONS=('orderedCherryPairActualSecondConflictPrivateOnly', 'internalAskpassDiagnosticActualCredentialConfigAndAudit', 'checkoutStateWorkbenchActualCurrentOnly', 'binaryStagePrivateExportActualBothSidesAndStale', 'threeWayFileActualLateSelectionAndFreshPath', 'selectedPackUnpackStaleRequiresFreshIndependentChoice')
ROWS=(
    'orderedCherryPairActualSecondConflictPrivateOnly:sha1',
    'orderedCherryPairActualSecondConflictPrivateOnly:sha256',
    'internalAskpassDiagnosticActualCredentialConfigAndAudit:sha1',
    'internalAskpassDiagnosticActualCredentialConfigAndAudit:sha256',
    'checkoutStateWorkbenchActualCurrentOnly:sha1',
    'checkoutStateWorkbenchActualCurrentOnly:sha256',
    'binaryStagePrivateExportActualBothSidesAndStale:sha1',
    'binaryStagePrivateExportActualBothSidesAndStale:sha256',
    'threeWayFileActualLateSelectionAndFreshPath:sha1',
    'threeWayFileActualLateSelectionAndFreshPath:sha256',
    'selectedPackUnpackStaleRequiresFreshIndependentChoice:sha1',
    'selectedPackUnpackStaleRequiresFreshIndependentChoice:sha256',
)
REQUIRED_SCOPES=frozenset((
    'GD-197-passive-credential-diagnostic--internalAskpassDiagnosticActualCredentialConfigAndAudit--sha1.png',
    'GD-193-current-state-full-workbench--checkoutStateWorkbenchActualCurrentOnly--sha1.png',
    'GD-193-current-state-narrow-workbench--checkoutStateWorkbenchActualCurrentOnly--sha1.png',
    'GD-205-private-stage-2-export--binaryStagePrivateExportActualBothSidesAndStale--sha1.png',
    'GD-205-private-stage-3-export--binaryStagePrivateExportActualBothSidesAndStale--sha1.png',
))

def validate_w58_w61_partial(actual):
    captures=actual["captures"]
    gate.require(len({x["path"] for x in captures})==len(captures),"duplicate W58–W61 capture")
    for x in captures:
        path=x["path"];observed=x["capture_scope"]
        gate.require(path in REQUIRED_SCOPES,"foreign or Unknown W58–W61 capture")
        scope,surface,logical=visual.SCOPED_FIXTURES[path]
        gate.require(observed["sidecar_verified"] is True and observed["kind"]==scope and observed["surface"]==surface and
                     (logical is None or (observed["logical_width"],observed["logical_height"])==logical),"W58–W61 actual scope or viewport differs")


def validate_w58_w61_success(log,actual):
    gate.require(len(ROWS)==12 and len(REQUIRED_SCOPES)==5 and REQUIRED_SCOPES<=visual.SCOPED_FIXTURES.keys(),"unexpected exact W58–W61 contract")
    # Raw bytes are digest-bound; only LF/CRLF semantic decoding is allowed.
    gate.require(b"\0" not in log,"embedded NUL in W58–W61 raw log")
    text=qt_log_text(log)
    gate.require(not re.search(r"^(?:SKIP|FAIL!|QFATAL)[^\S\r\n]*:",text,re.MULTILINE),"W58–W61 row failed/skipped")
    # Bind each actual invocation to precisely one named test, not a PASS
    # emitted in another row; require explicit Qt no-skip/no-fail totals.
    header=r"^=== actual pinned Qt row ([^\s]+) ===[^\S\r\n]*$"
    blocks=re.split(header,text,flags=re.MULTILINE)
    gate.require(len(blocks)==1+2*len(ROWS) and tuple(blocks[1::2])==ROWS,"W58–W61 exact invocation rows differ")
    pass_pattern=r"^PASS[^\S\r\n]*:[^\S\r\n]*([^\r\n]*)$"
    exit_pattern=r"^actual row ([^\s]+) exit=([0-9]+)[^\S\r\n]*$"
    totals_pattern=r"^Totals:[^\r\n]*$"
    for row,body in zip(blocks[1::2],blocks[2::2]):
        # Match all suites, including an unexpected suite or empty name.
        # The ordered exact lifecycle must precede its own terminal status.
        passes=list(re.finditer(pass_pattern,body,re.MULTILINE))
        expected=("WorkspaceFlowTest::initTestCase()","WorkspaceFlowTest::"+row.replace(":","(",1)+")","WorkspaceFlowTest::cleanupTestCase()")
        gate.require(tuple(m.group(1).strip() for m in passes)==expected,"W58–W61 exact per-row ordered PASS differs")
        exits=list(re.finditer(exit_pattern,body,re.MULTILINE))
        gate.require(len(exits)==1 and exits[0].groups()==(row,"0"),"W58–W61 exact per-row exit differs")
        totals=list(re.finditer(totals_pattern,body,re.MULTILINE))
        gate.require(len(totals)==1 and re.fullmatch(r"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, [0-9]+ms",totals[0].group()) is not None,"W58–W61 exact per-row Qt totals differ")
        gate.require(passes[0].start()<passes[1].start()<passes[2].start()<totals[0].start()<exits[0].start(),"W58–W61 lifecycle or terminal order differs")
    # No stray PASS (of any class), totals or exits outside the invocation
    # blocks. Global counting also catches a foreign prefix before row one.
    gate.require(len(re.findall(pass_pattern,text,re.MULTILINE))==3*len(ROWS) and
                 len(re.findall(exit_pattern,text,re.MULTILINE))==len(ROWS) and
                 len(re.findall(totals_pattern,text,re.MULTILINE))==len(ROWS),"foreign PASS or terminal row")
    captures=actual["captures"]
    gate.require(Counter(x["path"] for x in captures)==Counter(REQUIRED_SCOPES),"W58–W61 exact capture membership differs")
    validate_w58_w61_partial(actual)

def validate(out, lane, candidate, platform, run_id, test_status, visual_bound, exit_code):
    gate.require(lane==LANE and out.name=="pinned-qt-"+lane and
                 out.parent.name=="acceptance" and out.is_absolute() and out.resolve(strict=True)==out and out.is_dir(),
                 "unexpected pinned evidence directory")
    gate.require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}",candidate) and
                 test_status in ("success","failure") and type(visual_bound) is bool and
                 type(exit_code) is int and 0<=exit_code<=255 and test_status==("success" if exit_code==0 else "failure"),"invalid pinned evidence context")
    manifest_raw=regular_read(out/"manifest.json",4096)
    data=json.loads(manifest_raw,object_pairs_hook=visual.unique_object)
    keys={"schema","candidate","source_only","installed_acceptance","production_package","test_status","exit_code",
          "core_sha256","workspace_flow_test_sha256","fixture_git_sha256","log_sha256","source_visual_manifest_sha256"}
    keys.add("hook_interpreter_required")
    gate.require(isinstance(data,dict) and set(data)==keys and
                 data["schema"]=="gitdock-source-only-pinned-qt-"+lane+"-v1" and data["candidate"]==candidate and
                 data["source_only"] is True and data["installed_acceptance"] is False and data["production_package"] is False and
                 type(data["exit_code"]) is int and data["exit_code"]==exit_code and
                 data["test_status"]==("passed" if exit_code==0 else "failed"),"pinned diagnostic manifest mismatch")
    binary_fields=["core_sha256","workspace_flow_test_sha256","fixture_git_sha256"]
    gate.require(data["hook_interpreter_required"] is False,"unexpected hook interpreter requirement")
    gate.require(all(isinstance(data[k],str) and (HEX.fullmatch(data[k]) or (exit_code!=0 and data[k]=="missing")) for k in binary_fields),
                 "invalid pinned binary identity")
    log=regular_read(out/("qt-"+lane+".log"),32*1024*1024)
    gate.require(data["log_sha256"]==digest(log),"pinned diagnostic log digest mismatch")
    if visual_bound:
        bound_dir=out/"visual"
        gate.require(bound_dir.is_dir() and not bound_dir.is_symlink() and bound_dir.resolve(strict=True)==bound_dir,
                     "unsafe pinned visual directory")
        raw=regular_read(bound_dir/"source-visual-manifest.json",4*1024*1024)
        gate.require(data["source_visual_manifest_sha256"]==digest(raw),"pinned source visual manifest digest mismatch")
        previous=json.loads(raw,object_pairs_hook=visual.unique_object)
        actual=visual.manifest(bound_dir,candidate,platform,run_id,test_status,recheck_existing_manifest=True)
        gate.require(previous==actual,"pinned visual subtree changed after binding")
        # A failed source run may preserve true partial evidence, but this
        # lane never accepts a foreign fixture or unbound PNG as its own.
        validate_w58_w61_partial(actual)
        if exit_code==0:
            validate_w58_w61_success(log,actual)
    else:
        # Never inspect or publish an unbound visual directory. Only the
        # independently validated exact manifest and log are eligible.
        gate.require(exit_code!=0 and data["source_visual_manifest_sha256"] is None,
                     "unbound visual subtree cannot have a successful receipt")
    return {"diagnostics_bound":"true","visual_bound":"true" if visual_bound else "false"}


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--directory",type=Path,required=True);p.add_argument("--lane",required=True)
    p.add_argument("--candidate",required=True);p.add_argument("--platform",required=True);p.add_argument("--run-id",required=True)
    p.add_argument("--test-status",choices=("success","failure"),required=True);p.add_argument("--visual-rc",type=int,required=True)
    p.add_argument("--exit-code",type=int,required=True)
    a=p.parse_args()
    try:
        values=validate(a.directory,a.lane,a.candidate,a.platform,a.run_id,a.test_status,a.visual_rc==0,a.exit_code)
        output=os.environ.get("GITHUB_OUTPUT")
        if output:
            with Path(output).open("a",encoding="utf-8") as f:
                f.write("".join(f"{k}={v}\n" for k,v in values.items()))
        print("Pinned source diagnostic files validated; visual subtree "+("bound." if a.visual_rc==0 else "withheld."))
        return 0
    except (OSError,ValueError,KeyError,TypeError):
        # Do not print arbitrary names/values from a rejected artifact.
        print("Pinned source evidence upload gate refused.")
        return 1

if __name__=="__main__":
    sys.exit(main())
