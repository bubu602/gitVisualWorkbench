"""Future isolated W49–W51 source-only uploader gate. No CI wiring or execution.

The existing CI76 gates and lanes remain byte-identical. This parallel
lane binds exactly the seven workbench screens and seven real functions.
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

LANE="workbench-w49-w51"
FUNCTIONS=('revisionRangeWorkbenchActualMergePagingAndLateScope', 'remoteConfigWorkbenchActualPrivateCandidate', 'rewriteWorkbenchActualSelectedScope', 'revisionResolveWorkbenchActualParentAmbiguityAndLateScope', 'fetchReviewWorkbenchActualLocalRecheck', 'revisionFormatWorkbenchActualRecordsAndLateScope', 'pullReviewWorkbenchActualDivergence')
ROWS=tuple(f"{fn}:{fmt}" for fn in FUNCTIONS for fmt in ("sha1","sha256"))
REQUIRED_SCOPES=frozenset((
    'GD-047-private-push-workbench-narrow--remoteConfigWorkbenchActualPrivateCandidate--sha1.png',
    'GD-047-private-push-workbench-wide--remoteConfigWorkbenchActualPrivateCandidate--sha1.png',
    'GD-047-private-remove-workbench-narrow--remoteConfigWorkbenchActualPrivateCandidate--sha1.png',
    'GD-047-private-remove-workbench-wide--remoteConfigWorkbenchActualPrivateCandidate--sha1.png',
    'GD-048-local-changed-workbench-narrow--fetchReviewWorkbenchActualLocalRecheck--sha1.png',
    'GD-048-local-changed-workbench-wide--fetchReviewWorkbenchActualLocalRecheck--sha1.png',
    'GD-048-local-initial-workbench-narrow--fetchReviewWorkbenchActualLocalRecheck--sha1.png',
    'GD-048-local-initial-workbench-wide--fetchReviewWorkbenchActualLocalRecheck--sha1.png',
    'GD-049-local-divergence-workbench-narrow--pullReviewWorkbenchActualDivergence--sha1.png',
    'GD-049-local-divergence-workbench-wide--pullReviewWorkbenchActualDivergence--sha1.png',
    'GD-115-merges-full-workbench--revisionRangeWorkbenchActualMergePagingAndLateScope--sha1.png',
    'GD-115-merges-narrow-workbench--revisionRangeWorkbenchActualMergePagingAndLateScope--sha1.png',
    'GD-116-parent-full-workbench--revisionResolveWorkbenchActualParentAmbiguityAndLateScope--sha1.png',
    'GD-116-parent-narrow-workbench--revisionResolveWorkbenchActualParentAmbiguityAndLateScope--sha1.png',
    'GD-117-records-full-workbench--revisionFormatWorkbenchActualRecordsAndLateScope--sha1.png',
    'GD-117-records-narrow-workbench--revisionFormatWorkbenchActualRecordsAndLateScope--sha1.png',
    'GD-158-no-range-full-workbench-sha1--rewriteWorkbenchActualSelectedScope--sha1.png',
    'GD-158-no-range-full-workbench-sha256--rewriteWorkbenchActualSelectedScope--sha256.png',
    'GD-158-no-range-narrow-workbench-sha1--rewriteWorkbenchActualSelectedScope--sha1.png',
    'GD-158-no-range-narrow-workbench-sha256--rewriteWorkbenchActualSelectedScope--sha256.png',
    'GD-158-selected-full-workbench-sha1--rewriteWorkbenchActualSelectedScope--sha1.png',
    'GD-158-selected-full-workbench-sha256--rewriteWorkbenchActualSelectedScope--sha256.png',
    'GD-158-selected-narrow-workbench-sha1--rewriteWorkbenchActualSelectedScope--sha1.png',
    'GD-158-selected-narrow-workbench-sha256--rewriteWorkbenchActualSelectedScope--sha256.png',
))

def validate_w49_w51_partial(actual):
    captures=actual["captures"]
    gate.require(all(x["path"] in REQUIRED_SCOPES and x["capture_scope"]["sidecar_verified"] is True for x in captures),
                 "unexpected or unbound W49–W51 evidence member")
    gate.require(len({x["path"] for x in captures})==len(captures),"duplicate W49–W51 capture")

def validate_w49_w51_success(log,actual):
    gate.require(len(ROWS)==14 and len(REQUIRED_SCOPES)==24 and REQUIRED_SCOPES<=visual.SCOPED_FIXTURES.keys(),"unexpected exact W49–W51 contract")
    # Exact bytes remain digest-bound; reviewed shared parser handles only LF/CRLF.
    text=qt_log_text(log)
    gate.require(not re.search(r"^(?:SKIP|FAIL!|QFATAL)\s*:",text,re.MULTILINE),"W49–W51 row failed/skipped")
    passes=Counter(line.strip() for line in re.findall(r"^PASS[^\S\r\n]*:[^\S\r\n]*WorkspaceFlowTest::([^\r\n]+)$",text,re.MULTILINE)
                   if line.strip() not in ("initTestCase()","cleanupTestCase()"))
    gate.require(passes==Counter(row.replace(":","(",1)+")" for row in ROWS),"W49–W51 exact PASS rows differ")
    exits=Counter((row,code) for row,code in re.findall(r"^actual row ([^\s]+) exit=([0-9]+)[^\S\r\n]*$",text,re.MULTILINE))
    gate.require(exits==Counter((row,"0") for row in ROWS),"W49–W51 exact exit rows differ")
    captures=actual["captures"]
    gate.require(Counter(x["path"] for x in captures)==Counter(REQUIRED_SCOPES),"W49–W51 exact capture membership differs")
    for x in captures:
        scope,surface,logical=visual.SCOPED_FIXTURES[x["path"]];observed=x["capture_scope"]
        gate.require(observed["sidecar_verified"] is True and observed["kind"]==scope and observed["surface"]==surface and
                     (observed["logical_width"],observed["logical_height"])==logical,"W49–W51 actual scope or viewport differs")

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
        validate_w49_w51_partial(actual)
        if exit_code==0:
            validate_w49_w51_success(log,actual)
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
