"""Strict source-only W66–W67: four named rows and four exact SHA1 scopes."""
import argparse
import struct
import zlib
import json
import os
from pathlib import Path
import re
import sys

import source_visual_manifest as visual
import v3_release_gate as gate
from pinned_qt_upload_gate import regular_read, digest, HEX, qt_log_text

LANE="workbench-w66-w67"
FUNCTIONS=("contributorWorkbenchActualFixedRangeAndStaleScope",
           "integrityWorkbenchActualDanglingAndLateScope")
REQUIRED_SCOPES={
    f"GD-{gd}-{variant}--{fn}--sha1.png":(scope,surface,dims)
    for gd,stem,fn,surface in (
        ("065","verified-contributor",FUNCTIONS[0],"contributor_verified_group_page"),
        ("124","dangling",FUNCTIONS[1],"integrity_dangling_local_page"))
    for label,scope,dims in (("full-workbench","workbench_wide",(1600,900)),
                             ("narrow-workbench","workbench_narrow",(1100,650)))
    for variant in (stem+"-"+label,)
}
ROWS=tuple(f"{fn}:{fmt}" for fn in FUNCTIONS for fmt in ("sha1","sha256"))
HEADER=r"^=== actual pinned Qt row ([^\s]+) ===[^\S\r\n]*$"
PASS=r"^PASS[^\S\r\n]*:[^\S\r\n]*([^\r\n]*)$"
EXIT=r"^actual row ([^\s]+) exit=([0-9]+)[^\S\r\n]*$"
TOTAL=r"^Totals:[^\r\n]*$"
GOOD_TOTAL=r"Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, [0-9]+ms"


def validate_rows(log, success):
    gate.require(b"\0" not in log,"embedded NUL in W66–W67 raw log")
    text=qt_log_text(log)
    gate.require(not success or not re.search(r"^(?:SKIP|FAIL!|QFATAL)[^\S\r\n]*:",text,re.MULTILINE),"W66–W67 failed/skipped row")
    blocks=re.split(HEADER,text,flags=re.MULTILINE)
    rows=tuple(blocks[1::2])
    gate.require(len(re.findall(r"^=== actual pinned Qt row.*$",text,re.MULTILINE))==len(rows),
                 "malformed W66–W67 invocation header")
    gate.require(len(ROWS)==4 and rows==ROWS[:len(rows)] and (not success or rows==ROWS),
                 "W66–W67 exact invocation rows differ")
    totals_seen=passes_seen=exits_seen=0
    for row,body in zip(rows,blocks[2::2]):
        passes=list(re.finditer(PASS,body,re.MULTILINE))
        expected=("WorkspaceFlowTest::initTestCase()",
                  "WorkspaceFlowTest::"+row.replace(":","(",1)+")",
                  "WorkspaceFlowTest::cleanupTestCase()")
        actual=tuple(m.group(1).strip() for m in passes)
        gate.require(len(set(actual))==len(actual) and actual==tuple(x for x in expected if x in actual),
                     "W66–W67 foreign or disordered PASS")
        exits=list(re.finditer(EXIT,body,re.MULTILINE))
        gate.require(len(exits)==1 and exits[0].group(1)==row and 0<=int(exits[0].group(2))<=255,
                     "W66–W67 exact per-row exit differs")
        totals=list(re.finditer(TOTAL,body,re.MULTILINE))
        gate.require(len(totals)<=1 and all(m.start()<exits[0].start() for m in passes+totals)
                     and (not totals or all(m.start()<totals[0].start() for m in passes)),
                     "W66–W67 lifecycle or terminal order differs")
        if success:
            gate.require(actual==expected and exits[0].group(2)=="0" and len(totals)==1 and
                         re.fullmatch(GOOD_TOTAL,totals[0].group()) is not None and
                         not re.search(r"^(?:FAIL!|QFATAL)[^\S\r\n]*:",body,re.MULTILINE),
                         "W66–W67 actual successful terminal differs")
        passes_seen+=len(passes);exits_seen+=len(exits);totals_seen+=len(totals)
    gate.require(len(re.findall(PASS,text,re.MULTILINE))==passes_seen and
                 len(re.findall(EXIT,text,re.MULTILINE))==exits_seen and
                 len(re.findall(TOTAL,text,re.MULTILINE))==totals_seen and
                 len(re.findall(r"^actual row.*$",text,re.MULTILINE))==exits_seen,
                 "foreign PASS or terminal outside invocation")


# Reuse the independent bounded binary digest implementation unchanged.
from pinned_qt_w62_w65_gate import binary_digest


def validate_png_stream(raw,width,height):
    """Bounded actual PNG structural decode, limited to Qt-observed RGB/RGBA8.

    CI83 prior source PNGs use RGB8, non-interlaced, with optional pHYs
    metadata and contiguous IDAT. This does not certify visual fidelity.
    Reject other encodings/metadata rather than mistaking them for proof.
    """
    gate.require(0<len(raw)<=32*1024*1024 and raw[:8]==b"\x89PNG\r\n\x1a\n",
                 "invalid PNG signature or bounded size")
    pos=8;chunks=0;ihdr=False;phys=False;idat=False;end=False
    decoder=None;row_bytes=expected=decoded=0
    while pos<len(raw):
        chunks+=1
        gate.require(chunks<=8192 and len(raw)-pos>=12,"truncated or excessive PNG chunks")
        n=struct.unpack(">I",raw[pos:pos+4])[0];typ=raw[pos+4:pos+8];stop=pos+12+n
        gate.require(stop<=len(raw),"truncated PNG payload")
        payload=raw[pos+8:pos+8+n]
        crc=struct.unpack(">I",raw[pos+8+n:stop])[0]
        gate.require(zlib.crc32(typ+payload)==crc,"PNG chunk CRC differs")
        if not ihdr:
            gate.require(typ==b"IHDR" and n==13,"invalid PNG IHDR")
            w,h,depth,color,compression,filter_method,interlace=struct.unpack(">IIBBBBB",payload)
            gate.require((w,h)==(width,height) and 1<=w<=8192 and 1<=h<=8192 and depth==8 and color in (2,6)
                         and compression==filter_method==interlace==0,"unsupported PNG IHDR encoding/dimensions")
            row_bytes=1+w*(3 if color==2 else 4);expected=row_bytes*h
            gate.require(expected<=96*1024*1024,"PNG decoded byte limit exceeded")
            decoder=zlib.decompressobj();ihdr=True
        elif typ==b"pHYs":
            gate.require(not phys and not idat and n==9,"invalid PNG physical metadata order")
            x,y,unit=struct.unpack(">IIB",payload)
            gate.require(x>0 and y>0 and unit in (0,1),"invalid PNG physical metadata")
            phys=True
        elif typ==b"IDAT":
            gate.require(n>0 and not decoder.eof,"empty IDAT or extra PNG compressed stream")
            idat=True;pending=payload
            while pending:
                old_len=len(pending)
                try:
                    # At most 1 MiB decoded per call; one sentinel byte
                    # catches expansion beyond exact expected scanline size.
                    data=decoder.decompress(pending,min(1024*1024,expected-decoded+1))
                except zlib.error:
                    gate.require(False,"invalid PNG deflate stream")
                pending=decoder.unconsumed_tail
                gate.require(not decoder.unused_data and len(data)<=expected-decoded,
                             "PNG deflate trailing stream or decoded overflow")
                # Every scanline begins with a valid filter byte. Offsets
                # are absolute across IDAT/output boundaries.
                first=(-decoded)%row_bytes
                gate.require(all(v<=4 for v in data[first::row_bytes]),"invalid PNG scanline filter")
                decoded+=len(data)
                gate.require(not pending or len(pending)<old_len or bool(data),"PNG decoder made no progress")
                if decoder.eof:
                    gate.require(not pending and not decoder.unused_data,"extra PNG compressed bytes")
        elif typ==b"IEND":
            gate.require(n==0 and stop==len(raw) and idat and decoder.eof and
                         not decoder.unconsumed_tail and not decoder.unused_data and decoded==expected,
                         "incomplete PNG compressed stream or terminal")
            end=True;break
        else:
            # Exactly the bounded Qt source grammar; this also rejects
            # non-contiguous IDAT, palette/interlace or unknown chunks.
            gate.require(False,"unsupported PNG chunk")
        pos=stop
    gate.require(ihdr and idat and end,"incomplete PNG")


def checked_png(path,width,height,expected):
    raw=regular_read(path,32*1024*1024)
    gate.require(digest(raw)==expected,"PNG actual digest differs")
    validate_png_stream(raw,width,height)


def validate_captures(actual,images,success):
    gate.require(len(REQUIRED_SCOPES)==4 and all(visual.SCOPED_FIXTURES.get(name)==expected
                 for name,expected in REQUIRED_SCOPES.items()),"W66–W67 registry differs")
    captures=actual["captures"]
    names={x["path"] for x in captures}
    gate.require(len(names)==len(captures) and names<=REQUIRED_SCOPES.keys() and
                 (not success or names==REQUIRED_SCOPES.keys()),"W66–W67 exact capture membership differs")
    gate.require(len({x["sha256"] for x in captures})==len(captures),"duplicate capture digest")
    for x in captures:
        name=x["path"];observed=x["capture_scope"];scope,surface,(lw,lh)=REQUIRED_SCOPES[name]
        pw,ph=x["width"],x["height"]
        gate.require(observed["sidecar_verified"] is True and observed["kind"]==scope and observed["surface"]==surface and
                     (observed["logical_width"],observed["logical_height"])==(lw,lh) and
                     (observed["pixel_width"],observed["pixel_height"])==(pw,ph) and
                     x["id"]==name[:6] and x["reference_kind"]=="page" and x["visual_review"]=="pending",
                     "W66–W67 actual scope differs")
        # The source sidecar binds logical and actual PNG pixel dimensions,
        # not a device-reported DPR. Require a consistent derived scale (one
        # pixel rounding tolerance) without claiming visual fidelity.
        gate.require(lw<=pw<=4*lw and lh<=ph<=4*lh and abs(pw*lh-ph*lw)<=max(lw,lh),
                     "W66–W67 inconsistent logical/pixel scale")
        checked_png(images/name,pw,ph,x["sha256"])
    return len(captures)


def validate(out,candidate,platform,run_id,attempt,exit_code,source_core,source_qt,git_exe,work,visual_bound):
    gate.require(out.is_absolute() and out.resolve(strict=True)==out and out.is_dir() and
                 out.name=="pinned-qt-"+LANE and out.parent.name=="acceptance",
                 "unexpected W66–W67 evidence directory")
    gate.require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}",candidate) and platform=="ubuntu-24.04" and
                 re.fullmatch(r"[1-9][0-9]{0,19}",run_id) and re.fullmatch(r"[1-9][0-9]{0,5}",attempt) and
                 type(exit_code) is int and 0<=exit_code<=255,"invalid W66–W67 identity")
    gate.require({p.name for p in out.iterdir()}=={"manifest.json","qt-"+LANE+".log","visual"},
                 "unexpected W66–W67 diagnostic member")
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
                 "W66–W67 manifest identity differs")
    gate.require(work.is_absolute() and work.resolve(strict=True)==work and work.is_dir(),"unsafe isolated executable directory")
    for field,path,copy in (("core_sha256",source_core,work/"gitdock-core"),
                            ("workspace_flow_test_sha256",source_qt,work/"workspace_flow_test"),
                            ("fixture_git_sha256",git_exe,None)):
        expected=data[field]
        gate.require(isinstance(expected,str) and HEX.fullmatch(expected) and binary_digest(path)==expected and
                     (copy is None or binary_digest(copy)==expected),"pinned binary digest differs")
    log=regular_read(out/("qt-"+LANE+".log"),32*1024*1024)
    gate.require(data["log_sha256"]==digest(log),"W66–W67 raw log digest differs")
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
        print("Pinned W66–W67 source-only diagnostic files validated; visual subtree "+("bound." if a.visual_bound=="true" else "withheld.") )
        return 0
    except (OSError,ValueError,KeyError,TypeError):
        print("Pinned W66–W67 source evidence gate refused.")
        return 1

if __name__=="__main__":sys.exit(main())
