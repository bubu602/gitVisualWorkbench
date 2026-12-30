"""Future isolated W52–W54 source-only uploader gate. No CI wiring or execution.

The existing CI77 gates and lanes remain byte-identical. This parallel
lane binds exactly the exact nine real functions and sixteen scoped PNGs.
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

LANE="workbench-w52-w54"
FUNCTIONS=('urlWorkbenchActualMaskedHostAndLateScope', 'liveRefsWorkbenchActualReceiverConsent', 'unbornGuideAbandonDraftAndNewSession', 'versionDiffModesAndMetadataKeepActualSelectedObjects', 'taskAuditActualPendingSwitchKeepsOriginalRecord', 'maintenanceLegacyRoutesToGcPrecheckWithoutExecution', 'patchApplyChangedSelectedFileRejectsAuthenticOldSuccess', 'daemonWorkbenchActualLocalListenerUnknownAndLateScope', 'cvsWorkbenchActualMappingLockedAndAudit')
ROWS=(
    'urlWorkbenchActualMaskedHostAndLateScope:sha1',
    'urlWorkbenchActualMaskedHostAndLateScope:sha256',
    'liveRefsWorkbenchActualReceiverConsent:sha1',
    'liveRefsWorkbenchActualReceiverConsent:sha256',
    'unbornGuideAbandonDraftAndNewSession:sha1',
    'unbornGuideAbandonDraftAndNewSession:sha256',
    'versionDiffModesAndMetadataKeepActualSelectedObjects:sha1',
    'versionDiffModesAndMetadataKeepActualSelectedObjects:sha256',
    'taskAuditActualPendingSwitchKeepsOriginalRecord:sha1',
    'taskAuditActualPendingSwitchKeepsOriginalRecord:sha256',
    'maintenanceLegacyRoutesToGcPrecheckWithoutExecution:sha1',
    'maintenanceLegacyRoutesToGcPrecheckWithoutExecution:sha256',
    'patchApplyChangedSelectedFileRejectsAuthenticOldSuccess:sha1-changed-file',
    'patchApplyChangedSelectedFileRejectsAuthenticOldSuccess:sha1-pending-reselect',
    'patchApplyChangedSelectedFileRejectsAuthenticOldSuccess:sha256-changed-file',
    'patchApplyChangedSelectedFileRejectsAuthenticOldSuccess:sha256-pending-reselect',
    'daemonWorkbenchActualLocalListenerUnknownAndLateScope:sha1',
    'daemonWorkbenchActualLocalListenerUnknownAndLateScope:sha256',
    'cvsWorkbenchActualMappingLockedAndAudit:sha1',
    'cvsWorkbenchActualMappingLockedAndAudit:sha256',
)
REQUIRED_SCOPES=frozenset((
    'GD-051-controlled-empty-workbench-narrow--liveRefsWorkbenchActualReceiverConsent--sha1.png',
    'GD-051-controlled-empty-workbench-wide--liveRefsWorkbenchActualReceiverConsent--sha1.png',
    'GD-051-controlled-observed-workbench-narrow--liveRefsWorkbenchActualReceiverConsent--sha1.png',
    'GD-051-controlled-observed-workbench-wide--liveRefsWorkbenchActualReceiverConsent--sha1.png',
    'GD-119-remote-full-workbench--urlWorkbenchActualMaskedHostAndLateScope--sha1.png',
    'GD-119-remote-narrow-workbench--urlWorkbenchActualMaskedHostAndLateScope--sha1.png',
    'GD-217-abandoned-reopened-workbench-narrow--unbornGuideAbandonDraftAndNewSession--sha1.png',
    'GD-217-abandoned-reopened-workbench-wide--unbornGuideAbandonDraftAndNewSession--sha1.png',
    'GD-148-listener-full-workbench--daemonWorkbenchActualLocalListenerUnknownAndLateScope--sha1.png',
    'GD-148-listener-narrow-workbench--daemonWorkbenchActualLocalListenerUnknownAndLateScope--sha1.png',
    'GD-148-unconfigured-full-workbench--daemonWorkbenchActualLocalListenerUnknownAndLateScope--sha1.png',
    'GD-148-unconfigured-narrow-workbench--daemonWorkbenchActualLocalListenerUnknownAndLateScope--sha1.png',
    'GD-157-local-locked-workbench-narrow--cvsWorkbenchActualMappingLockedAndAudit--sha1.png',
    'GD-157-local-locked-workbench-wide--cvsWorkbenchActualMappingLockedAndAudit--sha1.png',
    'GD-157-local-mapping-workbench-narrow--cvsWorkbenchActualMappingLockedAndAudit--sha1.png',
    'GD-157-local-mapping-workbench-wide--cvsWorkbenchActualMappingLockedAndAudit--sha1.png',
))
LEGACY_UNKNOWN=frozenset((
    'GD-025-binary-metadata--versionDiffModesAndMetadataKeepActualSelectedObjects--sha1.png',
    'GD-025-binary-metadata--versionDiffModesAndMetadataKeepActualSelectedObjects--sha256.png',
    'GD-025-large-metadata--versionDiffModesAndMetadataKeepActualSelectedObjects--sha1.png',
    'GD-025-large-metadata--versionDiffModesAndMetadataKeepActualSelectedObjects--sha256.png',
    'GD-025-text-mode-split--versionDiffModesAndMetadataKeepActualSelectedObjects--sha1.png',
    'GD-025-text-mode-split--versionDiffModesAndMetadataKeepActualSelectedObjects--sha256.png',
    'GD-025-text-mode-unified--versionDiffModesAndMetadataKeepActualSelectedObjects--sha1.png',
    'GD-025-text-mode-unified--versionDiffModesAndMetadataKeepActualSelectedObjects--sha256.png',
    'GD-085-changed-selected-file-fresh-native-refusal-sha1-disk--patchApplyChangedSelectedFileRejectsAuthenticOldSuccess--sha1-changed-file.png',
    'GD-085-changed-selected-file-fresh-native-refusal-sha1-pending--patchApplyChangedSelectedFileRejectsAuthenticOldSuccess--sha1-pending-reselect.png',
    'GD-085-changed-selected-file-fresh-native-refusal-sha256-disk--patchApplyChangedSelectedFileRejectsAuthenticOldSuccess--sha256-changed-file.png',
    'GD-085-changed-selected-file-fresh-native-refusal-sha256-pending--patchApplyChangedSelectedFileRejectsAuthenticOldSuccess--sha256-pending-reselect.png',
    'GD-123--maintenanceLegacyRoutesToGcPrecheckWithoutExecution--sha1.png',
    'GD-123--maintenanceLegacyRoutesToGcPrecheckWithoutExecution--sha256.png',
    'GD-134--maintenanceLegacyRoutesToGcPrecheckWithoutExecution--sha1.png',
    'GD-134--maintenanceLegacyRoutesToGcPrecheckWithoutExecution--sha256.png',
    'GD-231-actual-serialized-switch-old-record--taskAuditActualPendingSwitchKeepsOriginalRecord--sha1.png',
))

def validate_w52_w54_partial(actual):
    captures=actual["captures"]
    gate.require(len({x["path"] for x in captures})==len(captures),"duplicate W52–W54 capture")
    for x in captures:
        path=x["path"];observed=x["capture_scope"]
        if path in LEGACY_UNKNOWN:
            gate.require(observed=={"kind":"unknown","sidecar_verified":False},"legacy capture falsely scoped")
        else:
            gate.require(path in REQUIRED_SCOPES,"foreign W52–W54 capture")
            scope,surface,logical=visual.SCOPED_FIXTURES[path]
            gate.require(observed["sidecar_verified"] is True and observed["kind"]==scope and observed["surface"]==surface and
                         (observed["logical_width"],observed["logical_height"])==logical,"W52–W54 actual scope or viewport differs")

def validate_w52_w54_success(log,actual):
    gate.require(len(ROWS)==20 and len(REQUIRED_SCOPES)==16 and len(LEGACY_UNKNOWN)==17 and not LEGACY_UNKNOWN&visual.SCOPED_FIXTURES.keys() and REQUIRED_SCOPES<=visual.SCOPED_FIXTURES.keys(),"unexpected exact W52–W54 contract")
    # Exact bytes remain digest-bound; reviewed shared parser handles only LF/CRLF.
    text=qt_log_text(log)
    gate.require(not re.search(r"^(?:SKIP|FAIL!|QFATAL)\s*:",text,re.MULTILINE),"W52–W54 row failed/skipped")
    passes=Counter(line.strip() for line in re.findall(r"^PASS[^\S\r\n]*:[^\S\r\n]*WorkspaceFlowTest::([^\r\n]+)$",text,re.MULTILINE)
                   if line.strip() not in ("initTestCase()","cleanupTestCase()"))
    gate.require(passes==Counter(row.replace(":","(",1)+")" for row in ROWS),"W52–W54 exact PASS rows differ")
    exits=Counter((row,code) for row,code in re.findall(r"^actual row ([^\s]+) exit=([0-9]+)[^\S\r\n]*$",text,re.MULTILINE))
    gate.require(exits==Counter((row,"0") for row in ROWS),"W52–W54 exact exit rows differ")
    captures=actual["captures"]
    gate.require(Counter(x["path"] for x in captures)==Counter(REQUIRED_SCOPES|LEGACY_UNKNOWN),"W52–W54 exact capture membership differs")
    validate_w52_w54_partial(actual)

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
        validate_w52_w54_partial(actual)
        if exit_code==0:
            validate_w52_w54_success(log,actual)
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
