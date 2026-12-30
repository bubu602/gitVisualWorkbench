"""Validate exact pinned Qt diagnostic files and the optional bound visual subtree.

No installer or artifact upload here. On CI, emit only fixed boolean outputs
for the workflow's exact upload paths. A rejected visual subtree stays local.
"""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import sys

import source_visual_manifest as visual
import v3_release_gate as gate

LANE=re.compile(r"(?:flow(?:0[1-9]|1[0-5])|transaction-views|workbench-prototypes)\Z")
HEX=re.compile(r"[0-9a-f]{64}\Z")

# The six actual W44/W45 workbench tests. Selected auth uses a generated
# private Linux loopback fixture only; the other five are ordinary native
# read/preview functions also discovered by cross-platform CTest.
WORKBENCH_FUNCTIONS=(
    "fixedLineAttributionWorkbenchActualScopes",
    "storagePackWorkbenchActualPrivateFormAndReceipt",
    "maintenanceWorkbenchActualNativeReadOnly",
    "attributesPageActualShellAndSelection",
    "selectedRemoteAuthActualLoopbackRedactedOneShot",
    "webWorkbenchActualDirectConfigAndScopedRoute",
)
WORKBENCH_ROWS=tuple(f"{fn}:{fmt}" for fn in WORKBENCH_FUNCTIONS for fmt in ("sha1","sha256"))
WORKBENCH_REQUIRED_SCOPES=frozenset(
    name for name in visual.SCOPED_FIXTURES
    if any(f"--{fn}--" in name for fn in WORKBENCH_FUNCTIONS)
)


FLOW03_POLICY_SCOPES=frozenset(
    f"GD-{gd}-actual-workbench-{size}--pinnedFlow03ActualGeneratedPolicyPreview--sha1.png"
    for gd in (143,145) for size in ("wide","narrow")
)


def qt_log_text(log):
    # The manifest still hashes the exact original diagnostic bytes. Qt or
    # Windows text fixtures can emit CRLF; normalize only that complete line
    # terminator for strict row parsing, never arbitrary control separators.
    text=log.decode("utf-8",errors="strict").replace("\r\n","\n")
    gate.require("\r" not in text,"malformed pinned Qt log line termination")
    return text


def validate_flow03_policy_scope(log, actual):
    """Require explicit scoped pages from the actual generated-policy PASS rows.

    The legacy modal source images remain separate. Failed actual executions
    can retain independently validated partial diagnostic evidence.
    """
    text=qt_log_text(log)
    passes=Counter(re.findall(
        r"^PASS[^\S\r\n]*:[^\S\r\n]*WorkspaceFlowTest::pinnedFlow03ActualGeneratedPolicyPreview\(([^\r\n]+)\)[^\S\r\n]*$",
        text,re.MULTILINE))
    gate.require(passes==Counter({"sha1":1,"sha256":1}) and
                 not re.search(r"^(?:SKIP|FAIL!|QFATAL)\s*:",text,re.MULTILINE),
                 "FLOW03 generated-policy exact actual PASS rows differ")
    scoped={entry["path"]:entry["capture_scope"] for entry in actual["captures"]
            if entry["capture_scope"]["sidecar_verified"]}
    gate.require(FLOW03_POLICY_SCOPES <= scoped.keys(),"FLOW03 generated-policy explicit scopes missing")
    for name in FLOW03_POLICY_SCOPES:
        kind,surface,logical=visual.SCOPED_FIXTURES[name]
        observed=scoped[name]
        gate.require(observed["kind"]==kind and observed["surface"]==surface and
                     (observed["logical_width"],observed["logical_height"])==logical,
                     "FLOW03 generated-policy explicit viewport scope mismatch")


def validate_workbench_success(log, actual):
    """Independent exact successful rows and explicit actual capture scopes.

    Structural validation only; execution and source identity are provided
    by the real isolated test harness and the existing independent manifest.
    """
    gate.require(len(WORKBENCH_ROWS)==12 and len(WORKBENCH_REQUIRED_SCOPES)==34,
                 "unexpected workbench fixture contract")
    text=qt_log_text(log)
    gate.require(not re.search(r"^(?:SKIP|FAIL!|QFATAL)\s*:",text,re.MULTILINE),
                 "workbench row skipped or failed")
    passes=Counter(line.strip() for line in re.findall(r"^PASS[^\S\r\n]*:[^\S\r\n]*WorkspaceFlowTest::([^\r\n]+)$",text,re.MULTILINE)
                   if line.strip() not in ("initTestCase()","cleanupTestCase()"))
    expected=Counter(row.replace(":","(",1)+")" for row in WORKBENCH_ROWS)
    gate.require(passes==expected,"workbench exact required row PASS set differs")
    exits=Counter((row,code) for row,code in re.findall(r"^actual row ([^\s]+) exit=([0-9]+)[^\S\r\n]*$",text,re.MULTILINE))
    gate.require(exits==Counter((row,"0") for row in WORKBENCH_ROWS),"workbench exact row exits differ")
    scoped={entry["path"] for entry in actual["captures"] if entry["capture_scope"]["sidecar_verified"]}
    gate.require(scoped==WORKBENCH_REQUIRED_SCOPES,"workbench required explicit capture scope set differs")
    for entry in actual["captures"]:
        if entry["path"] in WORKBENCH_REQUIRED_SCOPES:
            scope,surface,logical=visual.SCOPED_FIXTURES[entry["path"]]
            observed=entry["capture_scope"]
            gate.require(observed["kind"]==scope and observed["surface"]==surface and
                         observed["logical_width"]==logical[0] and observed["logical_height"]==logical[1],
                         "workbench explicit viewport scope mismatch")


def regular_read(path, limit):
    before=path.lstat()
    gate.require(stat.S_ISREG(before.st_mode) and before.st_nlink==1 and not path.is_symlink() and
                 0<=before.st_size<=limit,"unsafe pinned diagnostic member")
    raw=path.read_bytes()
    after=path.lstat()
    stamp=lambda s:(s.st_dev,s.st_ino,s.st_mode,s.st_nlink,s.st_size,s.st_mtime_ns)
    gate.require(len(raw)==before.st_size and stamp(before)==stamp(after),"pinned diagnostic changed")
    return raw


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def validate(out, lane, candidate, platform, run_id, test_status, visual_bound, exit_code):
    gate.require(LANE.fullmatch(lane) and out.name=="pinned-qt-"+lane and
                 out.parent.name=="acceptance" and out.is_absolute() and out.resolve(strict=True)==out and out.is_dir(),
                 "unexpected pinned evidence directory")
    gate.require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}",candidate) and
                 test_status in ("success","failure") and type(visual_bound) is bool and
                 type(exit_code) is int and 0<=exit_code<=255,"invalid pinned evidence context")
    manifest_raw=regular_read(out/"manifest.json",4096)
    data=json.loads(manifest_raw,object_pairs_hook=visual.unique_object)
    keys={"schema","candidate","source_only","installed_acceptance","production_package","test_status","exit_code",
          "core_sha256","workspace_flow_test_sha256","fixture_git_sha256","log_sha256","source_visual_manifest_sha256"}
    keys.add("fixture_shell_sha256" if lane=="flow01" else "hook_interpreter_required")
    gate.require(isinstance(data,dict) and set(data)==keys and
                 data["schema"]=="gitdock-source-only-pinned-qt-"+lane+"-v1" and data["candidate"]==candidate and
                 data["source_only"] is True and data["installed_acceptance"] is False and data["production_package"] is False and
                 type(data["exit_code"]) is int and data["exit_code"]==exit_code and
                 data["test_status"]==("passed" if exit_code==0 else "failed"),"pinned diagnostic manifest mismatch")
    binary_fields=["core_sha256","workspace_flow_test_sha256","fixture_git_sha256"]
    if lane=="flow01":binary_fields.append("fixture_shell_sha256")
    else:gate.require(data["hook_interpreter_required"] is False,"unexpected hook interpreter requirement")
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
        if lane=="flow03" and exit_code==0:
            validate_flow03_policy_scope(log,actual)
        if lane=="workbench-prototypes" and exit_code==0:
            validate_workbench_success(log,actual)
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
