#!/usr/bin/env python3
"""Labeled exact checkout diagnostics for unsigned native build preparation.

No source edit, cleanup or ignore. A known provisioning log may justify a
separate fresh detached worktree; unknown names or tracked changes refuse.
"""
import argparse
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys

KNOWN={b"aqtinstall.log"}  # name only, not assumed to be present or attribution
MAX=1024*1024


def run(repo,*args):
    p=subprocess.run(["git","-C",str(repo),*args],capture_output=True,timeout=30)
    if p.returncode or len(p.stdout)>MAX:
        raise RuntimeError("Git observation failed: "+args[0]+" exit "+str(p.returncode))
    return p.stdout


def names(raw):
    if not raw:return []
    if not raw.endswith(b"\0"):raise RuntimeError("incomplete path inventory")
    return raw[:-1].split(b"\0")


def audit(repo,candidate,fmt,allow_generated=False):
    report={"candidate":candidate,"expected_object_format":fmt,"verified":False,"state":"refused"}
    fail=lambda reason:dict(report,reason=reason)
    try:
        if not repo.is_absolute() or repo.resolve(strict=True)!=repo:
            return fail("source root is not canonical")
        report["observed_head"]=run(repo,"rev-parse","HEAD").decode("ascii").strip()
        report["observed_object_format"]=run(repo,"rev-parse","--show-object-format").decode("ascii").strip()
        if report["observed_head"]!=candidate or report["observed_object_format"]!=fmt:
            return fail("HEAD or object format mismatch")
        if Path(os.fsdecode(run(repo,"rev-parse","--show-toplevel").strip())).resolve()!=repo:
            return fail("repository top-level mismatch")
        tracked=run(repo,"status","--porcelain=v1","-z","--untracked-files=no","--ignore-submodules=none")
        report["tracked_changes_present"]=bool(tracked)
        if tracked:return fail("tracked working tree or index changed")
        run(repo,"ls-files","--error-unmatch","--","core/Cargo.lock")
        untracked=names(run(repo,"ls-files","--others","--exclude-standard","-z"))
        ignored=names(run(repo,"ls-files","--others","--ignored","--exclude-standard","-z"))
        all_extra=untracked+ignored
        report["untracked_count"]=len(untracked);report["ignored_count"]=len(ignored)
        # Paths only, never file contents. JSON escaping prevents shell/control
        # injection; bounded preview is enough to locate the actual blocker.
        report["untracked_path_preview"]=[os.fsdecode(x)[:200] for x in untracked[:30]]
        report["ignored_path_preview"]=[os.fsdecode(x)[:200] for x in ignored[:30]]
        report["known_generated_count"]=sum(x in KNOWN for x in all_extra)
        report["unknown_extra_count"]=sum(x not in KNOWN for x in all_extra)
        if not all_extra:return dict(report,verified=True,state="clean")
        if not allow_generated or any(x not in KNOWN for x in all_extra) or len(set(all_extra))!=len(all_extra):
            return fail("untracked or ignored files are not an approved generated-only inventory")
        for x in all_extra:
            path=repo/os.fsdecode(x);m=path.lstat()
            if not stat.S_ISREG(m.st_mode) or m.st_nlink!=1 or getattr(m,"st_file_attributes",0)&0x400:
                return fail("known generated name is not a single-link regular file")
        return dict(report,verified=True,state="known_generated_only")
    except (OSError,UnicodeError,RuntimeError,subprocess.TimeoutExpired) as exc:
        return fail("checkout observation failed: "+type(exc).__name__)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--repo",type=Path,required=True)
    p.add_argument("--candidate",required=True);p.add_argument("--format",choices=("sha1","sha256"),required=True)
    p.add_argument("--phase",required=True);p.add_argument("--report",type=Path,required=True)
    p.add_argument("--allow-generated",action="store_true");q=p.parse_args()
    if not re.fullmatch(r"[0-9a-f]{40}" if q.format=="sha1" else r"[0-9a-f]{64}",q.candidate):
        p.error("candidate digest format mismatch")
    # Report is exclusive and outside source; no source status file.
    r=audit(q.repo,q.candidate,q.format,q.allow_generated);r["phase"]=q.phase
    with q.report.open("x",encoding="utf-8") as f:json.dump(r,f,indent=2,ensure_ascii=True);f.write("\n")
    print(json.dumps(r,ensure_ascii=True))
    return 0 if r["verified"] else 1

if __name__=="__main__":sys.exit(main())
