#!/usr/bin/env python3
"""Pinned official portable NSIS ZIP for unsigned Windows diagnostic CI."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import struct
import sys
import zipfile

PIN="ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8"
URL="https://downloads.sourceforge.net/project/nsis/NSIS%203/3.13/nsis-3.13.zip"
ROOT="nsis-3.13"
EXE=ROOT+"/makensis.exe"
BIN_EXE=ROOT+"/Bin/makensis.exe"
# Exact official 3.13 ZIP members, independently measured from the pinned
# archive. The top-level entry is the only selected compiler entrypoint;
# its native Bin sibling is part of the complete verified runtime.
OFFICIAL_COMPILERS={
    EXE:{"size":2560,"sha256":"4ec390d0f96f9728507fbc2f4e91311dd90bfc6c8ddfe2159357b3651ae151c0"},
    BIN_EXE:{"size":468992,"sha256":"65343c225ec88393cc4453b0963caf63f763f42f48cb55736d51893ff2e29d4a"},
}
MAX_ARCHIVE=64*1024*1024
MAX_EXPANDED=256*1024*1024
DEVICES={"con","prn","aux","nul","conin$","conout$",*[f"com{i}" for i in range(1,10)],*[f"lpt{i}" for i in range(1,10)]}


class GuardError(ValueError):
    """Fixed internal guard reasons only; never forward arbitrary paths/errors."""


def require(ok,message):
    if not ok:raise GuardError(message)


def plain(path,directory):
    require(path.is_absolute(),"absolute path required")
    for node in reversed((path,*path.parents)):
        st=node.lstat()
        require(not stat.S_ISLNK(st.st_mode) and not getattr(st,"st_file_attributes",0)&0x400,"reparse refused")
        require(stat.S_ISDIR(st.st_mode) if node!=path or directory else stat.S_ISREG(st.st_mode) and st.st_nlink==1,"unexpected path kind or hardlink")


def raw_header_names(z,infos):
    """Check encoded central and local names before any extraction root exists.

    ZipInfo.filename is normalized on Windows. orig_filename is its decoded
    central name, but independently verify the actual raw names from both
    headers: never accept a sanitized backslash, NUL, or local/central alias.
    The selected archive is fixed-size/hash checked before this read.
    """
    f=z.fp;require(f is not None,"closed archive")
    f.seek(0,os.SEEK_END);end=f.tell();central=z.start_dir
    require(0<=central<end<=MAX_ARCHIVE,"central directory bounds")
    cursor=central
    for x in infos:
        f.seek(cursor);head=f.read(46)
        require(len(head)==46 and head[:4]==b"PK\x01\x02","central directory header")
        n,extra,comment=struct.unpack_from("<HHH",head,28)
        require(0<n<=240 and cursor+46+n+extra+comment<=end,"central filename bounds")
        raw=f.read(n)
        require(len(raw)==n and 92 not in raw and b"\0" not in raw and all(32<=c<=126 for c in raw),"unsafe raw central filename")
        # ASCII-only profile; no alternate decoded spelling or platform normalization.
        require(raw.decode("ascii")==x.orig_filename==x.filename,"normalized central filename")
        cursor+=46+n+extra+comment
        off=x.header_offset;require(0<=off and off+30<=central,"local header bounds")
        f.seek(off);local=f.read(30)
        require(len(local)==30 and local[:4]==b"PK\x03\x04","local file header")
        ln,le=struct.unpack_from("<HH",local,26)
        require(ln==n and off+30+ln+le<=central,"local filename bounds")
        local_raw=f.read(ln)
        require(local_raw==raw,"local and central filenames differ")
def entries(z):
    files={};dirs=set();aliases={};explicit=set();total=0
    infos=z.infolist();require(0<len(infos)<=8192,"archive member bound")
    raw_header_names(z,infos)
    def alias(name):
        require(aliases.setdefault(name.casefold(),name)==name,"case alias")
    for x in infos:
        raw=x.orig_filename;directory=x.is_dir()
        require(raw==x.filename and 0<len(raw)<=240 and "\\" not in raw,"invalid path")
        name=raw[:-1] if directory else raw;parts=name.split("/")
        require(parts[0]==ROOT and all(0<len(p)<=120 and p not in (".","..") and not p.endswith((" ",".")) and not p.startswith(" ") and
            all(32<=ord(c)<=126 and c not in '<>:"|?*~' for c in p) and p.split(".",1)[0].casefold() not in DEVICES for p in parts),"unsafe path")
        require(len(parts)>1 or directory,"root file")
        mode=(x.external_attr>>16)&0xffff;dos=x.external_attr&0xffff
        require(not dos&0x400 and stat.S_IFMT(mode) in (0,stat.S_IFDIR if directory else stat.S_IFREG) and
            (not dos&0x10 or directory) and not x.flag_bits&1 and x.compress_type in (zipfile.ZIP_STORED,zipfile.ZIP_DEFLATED),"unsafe type")
        require(x.file_size>=0 and (not directory or x.file_size==0),"invalid size")
        alias(name);require(name not in explicit,"duplicate member");explicit.add(name)
        for i in range(1,len(parts)):
            parent="/".join(parts[:i]);alias(parent);require(parent not in files,"file-dir conflict");dirs.add(parent)
        if directory:
            require(name not in files,"file-dir conflict");dirs.add(name)
        else:
            require(name not in dirs and name not in files,"file-dir conflict")
            total+=x.file_size;require(total<=MAX_EXPANDED,"expanded size bound");files[name]=x
    # The immutable actual archive has two different exact executables,
    # root entrypoint and Bin sibling. No other spelling/location is allowed.
    require(ROOT in dirs and {n for n in files if n.rsplit("/",1)[-1].casefold()=="makensis.exe"}=={EXE,BIN_EXE},"exact official makensis layout differs")
    return files,dirs


def digest(f,limit,target=None):
    h=hashlib.sha256();size=0
    while data:=f.read(65536):
        size+=len(data);require(size<=limit,"file size bound");h.update(data)
        if target is not None:target.write(data)
    return size,h.hexdigest()


def process(archive,root,extract=False,pin=PIN):
    # Pure inert-fixture test seam only. Production CLI never accepts a pin.
    plain(archive,False);plain(root.parent,True)
    if extract:require(not root.exists() and not root.is_symlink(),"new extraction root required")
    else:plain(root,True)
    with archive.open("rb") as f:
        size,actual=digest(f,MAX_ARCHIVE);require(actual==pin,"official ZIP SHA256 mismatch");f.seek(0)
        with zipfile.ZipFile(f) as z:
            files,dirs=entries(z)
            if extract:
                root.mkdir()
                for name in sorted(dirs,key=lambda n:(n.count("/"),n)):
                    path=root/name;plain(path.parent,True);path.mkdir();plain(path,True)
            manifest={}
            for name,info in sorted(files.items()):
                path=root/name;plain(path.parent,True)
                with z.open(info) as reader:
                    if extract:
                        with path.open("xb") as target:
                            expected=digest(reader,info.file_size,target);target.flush();os.fsync(target.fileno())
                    else:expected=digest(reader,info.file_size)
                require(expected[0]==info.file_size,"member size mismatch");plain(path,False)
                with path.open("rb") as out:require(digest(out,info.file_size)==expected,"runtime bytes differ")
                manifest[name]={"size":expected[0],"sha256":expected[1]}
            if pin==PIN:
                require({name:manifest[name] for name in OFFICIAL_COMPILERS}==OFFICIAL_COMPILERS,"official compiler member bytes differ")
            actual_files=set();actual_dirs=set()
            for base,subdirs,names in os.walk(root,followlinks=False):
                base=Path(base);plain(base,True)
                for name in subdirs:
                    entry=base/name;plain(entry,True);actual_dirs.add(entry.relative_to(root).as_posix())
                for name in names:
                    entry=base/name;plain(entry,False);actual_files.add(entry.relative_to(root).as_posix())
            require(actual_files==set(files) and actual_dirs==dirs,"runtime namespace differs")
        f.seek(0);require(digest(f,MAX_ARCHIVE)==(size,actual),"archive bytes changed")
    return {"archive_sha256":actual,"archive_bytes":size,"runtime_manifest_sha256":hashlib.sha256(json.dumps(manifest,sort_keys=True,separators=(",",":")).encode()).hexdigest(),
            "file_count":len(files),"makensis_relative":EXE,"makensis_sha256":manifest[EXE]["sha256"],"makensis_size":manifest[EXE]["size"],
            "makensis_bin_relative":BIN_EXE,"makensis_bin_sha256":manifest[BIN_EXE]["sha256"],"makensis_bin_size":manifest[BIN_EXE]["size"]}


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("phase",choices=("prepare","verify"))
    for name in ("archive","root","report"):p.add_argument("--"+name,type=Path,required=True)
    for name in ("candidate","run-id","run-attempt"):p.add_argument("--"+name,required=True)
    q=p.parse_args();require(os.name=="nt","native Windows CI required")
    require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}",q.candidate) and re.fullmatch(r"[1-9][0-9]*",q.run_id) and re.fullmatch(r"[1-9][0-9]*",q.run_attempt),"invalid build context")
    plain(q.report.parent,True)
    with q.report.open("x",encoding="utf-8") as out:
        result={"schema":"gitdock-pinned-nsis-toolchain-v1","phase":q.phase,"candidate":q.candidate,"run_id":q.run_id,"run_attempt":q.run_attempt,"version_expected":"3.13","source_url":URL,"official_zip_hash_expected":PIN,"scope":"unsigned-diagnostic-build-only","release_eligible":False,"production_writes_authorized":False,"verified":False}
        try:result.update(process(q.archive,q.root,q.phase=="prepare"));result["verified"]=True
        except GuardError as exc:
            # All GuardError messages originate from fixed require() call
            # sites, not untrusted member names, filesystem paths or text.
            result["failure_type"]="ValueError";result["failure_guard"]=str(exc)
        except Exception as exc:result["failure_type"]=type(exc).__name__
        json.dump(result,out,sort_keys=True,indent=2);out.write("\n")
    return 0 if result["verified"] else 1

if __name__=="__main__":sys.exit(main())
