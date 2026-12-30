#!/usr/bin/env python3
"""Unsigned Windows candidate build-payload binding and independent NSIS inspection.

No installer execution here. The separate normal-GUI pilot installs only after
this exact archive/staging identity check and explicit disposable desktop gate.
"""
import argparse
import ctypes as C
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
import threading
import time

sys.dont_write_bytecode=True
import windows_gd010 as pilot

STAGE_SCHEMA="gitdock-external-native-payload-v2"
CONTEXT_SCHEMA="gitdock-windows-unsigned-candidate-artifact-v1"
REPORT_SCHEMA="gitdock-windows-unsigned-package-inspection-v1"
VERSION=re.compile(r"[0-9]+\.[0-9]+\.[0-9]+\Z")
RUN=re.compile(r"[1-9][0-9]*\Z")
# Independently read from the exact pinned official NSIS 3.13 ZIP
# (ba63dffc4410ee89193e1cb5a41989991bd77c61068da17e3156d136b7b0b3d8).
# Only the unicode x86 installer plugin; this is not installed app payload.
INSTALL_OPTIONS_MEMBER="$PLUGINSDIR/InstallOptions.dll"
INSTALL_OPTIONS_BYTES=15872
INSTALL_OPTIONS_SHA256="a778d3d9855d5c28a0ffcbc7d21c33a99beef4bf9587a7d7a65c65745801a29c"
INSTALL_OPTIONS_FIELDS={"Path","Size","Packed Size","Attributes","Method","Offset","Solid","Modified"}
# Exact second CI72-observed member, independently extracted from the same
# official pinned Unicode x86 NSIS 3.13 ZIP and the immutable candidate.
START_MENU_MEMBER="$PLUGINSDIR/StartMenu.dll"
START_MENU_BYTES=7680
START_MENU_SHA256="39870682e7d1c026cd2b33ca25591db28250dde17de7eb1feec404222d534ffc"
START_MENU_FIELDS={"Path","Size","Packed Size","Attributes","Method","Offset","Solid","Modified"}
SYSTEM_MEMBER="$PLUGINSDIR/System.dll"
SYSTEM_BYTES=12288
SYSTEM_SHA256="afe032f942e2ed0bf7494ec08ba813f5739fb522c640bde81d30ecaf9f894432"
USER_INFO_MEMBER="$PLUGINSDIR/UserInfo.dll"
USER_INFO_BYTES=4096
USER_INFO_SHA256="c6b9748fbe62c736231fa18a4660ac8a80b62fc5f1afd90326dc699e47c086a7"
# Closed exact literal set; no namespace or suffix matching. Every one
# was independently extracted from CI72 and matched the official Unicode
# x86 bytes. Four other observed blank-size members remain unrecognized.
EXTRA_PLUGIN_KEYS={START_MENU_MEMBER:"start_menu",SYSTEM_MEMBER:"system",USER_INFO_MEMBER:"user_info"}
# Separate exact inert assets; none are admitted through the DLL rule.
IO_SPECIAL_MEMBER="$PLUGINSDIR/ioSpecial.ini"
IO_SPECIAL_BYTES=211
IO_SPECIAL_SHA256="d95aed234f932a1c48a2b1b0d98c60ca31f962310c03158e2884ab4ddd3ea1e0"
WIZARD_BITMAP_MEMBER="$PLUGINSDIR/modern-wizard.bmp"
WIZARD_BITMAP_BYTES=26494
WIZARD_BITMAP_SHA256="3ad2dc318056d0a2024af1804ea741146cfc18cc404649a44610cbf8b2056cf2"
HEADER_BITMAP_MEMBER="$PLUGINSDIR/modern-header.bmp"
HEADER_BITMAP_BYTES=9744
HEADER_BITMAP_SHA256="766a893fe962aefd27c574cb05f25cf895d3fc70a00db5a6fa73d573f571aefc"
# Official CMake v4.5.0/v4.5.1 NSIS.InstallOptions.ini.in exact template
# SHA256 8875db4e5bf7815cea267bce87cb947994a2e55e09e0edf0f728871bb5cffd7e.
# Both CPACK_PACKAGE_NAME and formal CPACK_PACKAGE_INSTALL_DIRECTORY are
# fixed "GitDock" in the actual candidate source, rendered CRLF. This is
# the one independently derived byte pin, not a generic INI parser rule.
CPACK_OPTIONS_MEMBER="$PLUGINSDIR/NSIS.InstallOptions.ini"
CPACK_OPTIONS_BYTES=646
CPACK_OPTIONS_SHA256="ad2e6d3658af5a73d384d117d0342b81345dadceaa3c91709b43b9aae62d884f"
INERT_RESOURCE_KEYS={IO_SPECIAL_MEMBER:"io_special",WIZARD_BITMAP_MEMBER:"wizard_bitmap",
                     HEADER_BITMAP_MEMBER:"header_bitmap",CPACK_OPTIONS_MEMBER:"cpack_options"}



def require(condition,code):
    pilot.demand(condition,code)


def write_json(path,value):
    with path.open("x",encoding="utf-8") as f:
        json.dump(value,f,indent=2,sort_keys=True);f.write("\n")


def flags():
    return {"signed_candidate_verified":False,"formal_case_verified":False,
            "formal_release_approved":False,"release_eligible":False}


def validate_provenance_fields(p,package,candidate):
    require(isinstance(p,dict) and p.get("schema")=="gitdock-native-candidate-build-v1" and p.get("candidate")==candidate
            and p.get("native_system")=="Windows"
            and str(p.get("native_processor","")).casefold() in ("amd64","x86_64")
            and p.get("compiled_git_sha256")=="" and p.get("formal_release_approved_at_packaging") is False
            and p.get("requires_independent_native_signature_and_v3_acceptance") is True,
            "candidate_provenance_mismatch")
    version=p.get("project_version")
    require(isinstance(version,str) and VERSION.fullmatch(version)
            and package.name.startswith("GitDock-"+version+"-candidate-unsigned-Windows-"),
            "candidate_version_mismatch")


def validate_provenance(stage,package,candidate):
    validate_provenance_fields(pilot.unique_json(stage/pilot.PROVENANCE),package,candidate)
    require(pilot.pe_machine(stage/pilot.UI)==0x8664 and pilot.pe_machine(stage/pilot.CORE)==0x8664,
            "candidate_x64_pe_mismatch")


def payload_files(observed):
    files={name:entry[2] for name,entry in observed.items() if entry[0]=="file"}
    require(pilot.REQUIRED<=files.keys() and len(files)<=pilot.MAX_FILES and
            all(pilot.relative_member(name) for name in files) and
            len({name.casefold() for name in files})==len(files) and
            not any(name.casefold()=="uninstall.exe" for name in files),
            "invalid_candidate_staged_payload")
    return files


def payload(root):
    return payload_files(pilot.snapshot(root))


def sized_payload(observed):
    files=payload_files(observed)
    sizes={name:pilot.file_identity_size(entry[1]) for name,entry in observed.items() if entry[0]=="file"}
    pilot.validate_manifest_sizes(files,sizes)
    require(0<sizes[pilot.PROVENANCE]<=2**20 and sizes[pilot.UI]>=64 and sizes[pilot.CORE]>=64,
            "unsafe_staged_payload_sizes")
    return files,sizes


def prepare(args):
    require(os.name=="nt" and pilot.COMMIT.fullmatch(args.candidate) and RUN.fullmatch(args.run_id)
            and RUN.fullmatch(args.run_attempt),"native_candidate_context_invalid")
    dist=pilot.canonical(args.dist,True)
    stage_parent=pilot.canonical(args.cpack_stage_parent,True)
    packages=list(dist.glob("*.exe"))
    require(len(packages)==1 and pilot.PKG.fullmatch(packages[0].name),"unique_unsigned_candidate_missing")
    package=pilot.canonical(packages[0])
    # The actual CPack-generated staging directory, not an install performed
    # by the UI runner and not a self-derived expected manifest.
    stages=[p for p in stage_parent.glob("*/NSIS/*")
            if p.is_dir() and (p/pilot.PROVENANCE).is_file()]
    require(len(stages)==1,"unique_cpack_payload_stage_missing")
    stage=pilot.canonical(stages[0],True)
    observed_stage=pilot.snapshot(stage)
    files,sizes=sized_payload(observed_stage)
    validate_provenance(stage,package,args.candidate)
    require(pilot.snapshot(stage)==observed_stage,"build_payload_changed")
    package_identity=input_identity(package)
    digest=pilot.hash_file(package,expected=package_identity)
    manifest=dist/"independent-payload.json"
    context=dist/"candidate-artifact.json"
    write_json(manifest,{"schema":STAGE_SCHEMA,"candidate":args.candidate,
                         "package_sha256":digest,"files":files,"sizes":sizes})
    write_json(context,{"schema":CONTEXT_SCHEMA,"candidate":args.candidate,"run_id":args.run_id,
                        "run_attempt":args.run_attempt,"native_arch":"x64",
                        "package_name":package.name,"package_sha256":digest,
                        "manifest_sha256":pilot.hash_file(manifest),
                        "manifest_source":"actual_cpack_nsis_preinstaller_stage",
                        "independent_archive_inspection_verified":False,**flags()})
    require(pilot.snapshot(stage)==observed_stage and verified_input(package,digest)==package_identity,"build_payload_changed")


def unknown_member_observation(name,fields,files):
    # Only shape diagnostics, no arbitrary archive names or values. Exact
    # known metadata names can be reported literally, while other names are
    # represented by a hash and their role relative to the independent manifest.
    canonical_name=name.removeprefix("$INSTDIR/")
    known={"[NSIS].nsi","$INSTDIR","$PLUGINSDIR","Uninstall.exe","$INSTDIR/Uninstall.exe",INSTALL_OPTIONS_MEMBER,*EXTRA_PLUGIN_KEYS,*INERT_RESOURCE_KEYS}
    role=("known_metadata" if name in known else
          "manifest_payload" if canonical_name in files else
          "plugin_member" if name.startswith("$PLUGINSDIR/") else "unrecognized")
    keys=("Path","Size","Packed Size","Folder","Attributes","Method","Offset",
          "Solid","CRC","Block","Modified","Created","Accessed","Comment")
    return {"path_sha256":hashlib.sha256(name.encode("utf-8")).hexdigest(),
            "role":role,
            **({"known_metadata_name":name} if name in known else {}),
            "known_fields":[key for key in keys if key in fields],
            "unknown_field_count":sum(key not in keys for key in fields),
            "size_kind":("absent" if "Size" not in fields else "empty" if fields["Size"]=="" else
                         "decimal" if fields["Size"].isascii() and fields["Size"].isdigit() else "other"),
            "packed_size_kind":("absent" if "Packed Size" not in fields else
                                "empty" if fields["Packed Size"]=="" else
                                "decimal" if fields["Packed Size"].isascii() and fields["Packed Size"].isdigit()
                                else "other"),
            "folder_kind":("absent" if "Folder" not in fields else "directory" if fields["Folder"]=="+"
                           else "file" if fields["Folder"]=="-" else "other"),
            "attributes_kind":("absent" if "Attributes" not in fields else
                               "empty" if fields["Attributes"]=="" else
                               "directory_prefix" if fields["Attributes"].startswith("D") else "other")}


def install_options_blank_size(name,fields):
    # Exact CI71 observed technical listing shape: no folder field, empty
    # Size and Attributes, decimal Packed Size, and precisely these fields.
    # Do not treat packed size as an unpacked size. Mark only this literal
    # member for actual independent extraction/official digest verification.
    packed=fields.get("Packed Size","")
    return (name==INSTALL_OPTIONS_MEMBER and set(fields)==INSTALL_OPTIONS_FIELDS and
            fields["Size"]=="" and fields["Attributes"]=="" and
            packed.isascii() and packed.isdecimal() and len(packed)<=10 and
            0<int(packed)<=pilot.MAX_BYTES and
            all(len(fields[k])<=128 and all(0x20<=ord(c)<0x7f for c in fields[k])
                for k in ("Method","Offset","Solid","Modified")))


def exact_extra_plugin_blank_size(name,fields):
    # Match only the three individually proven, exact literal members.
    packed=fields.get("Packed Size","")
    return (name in EXTRA_PLUGIN_KEYS and set(fields)==START_MENU_FIELDS and
            fields["Size"]=="" and fields["Attributes"]=="" and
            packed.isascii() and packed.isdecimal() and len(packed)<=10 and
            0<int(packed)<=pilot.MAX_BYTES and
            all(len(fields[k])<=128 and all(0x20<=ord(c)<0x7f for c in fields[k])
                for k in ("Method","Offset","Solid","Modified")))


def exact_inert_resource_blank_size(name,fields):
    # Only four separately pinned inert resources, no generic metadata,
    # suffix or plugin namespace acceptance.
    packed=fields.get("Packed Size","")
    return (name in INERT_RESOURCE_KEYS and set(fields)==START_MENU_FIELDS and
            fields["Size"]=="" and fields["Attributes"]=="" and
            packed.isascii() and packed.isdecimal() and len(packed)<=10 and
            0<int(packed)<=pilot.MAX_BYTES and
            all(len(fields[k])<=128 and all(0x20<=ord(c)<0x7f for c in fields[k])
                for k in ("Method","Offset","Solid","Modified")))


def exact_manifest_stream_shape(name,fields,sizes):
    key=name.removeprefix("$INSTDIR/")
    if key not in sizes or not pilot.relative_member(key) or set(fields)!=START_MENU_FIELDS:return False
    size=fields["Size"];packed=fields["Packed Size"]
    return (fields["Attributes"]=="" and
            (size=="" or (size.isascii() and size.isdecimal() and len(size)<=10 and int(size)==sizes[key])) and
            packed.isascii() and packed.isdecimal() and len(packed)<=10 and 0<int(packed)<=pilot.MAX_BYTES and
            all(len(fields[k])<=128 and all(0x20<=ord(c)<0x7f for c in fields[k])
                for k in ("Method","Offset","Solid","Modified")))


def archive_listing(text,report=None,files=(),sizes=None):
    if sizes is not None:pilot.validate_manifest_sizes(files,sizes)
    # 7z technical listing's archive header and member blocks. Refuse an
    # unfamiliar layout, nested archives, ambiguous or alternate components.
    marker="----------"
    header,sep,rows=text.partition(marker)
    require(sep and re.search(r"(?m)^Type = Nsis\s*$",header),"not_native_nsis_archive")
    entries={}
    for block in re.split(r"\r?\n\s*\r?\n",rows.strip()):
        if not block.strip():continue
        fields={}
        for line in block.splitlines():
            key,delim,value=line.partition(" = ")
            require(delim and key not in fields,"invalid_nsis_listing_fields")
            fields[key]=value
        raw=fields.get("Path")
        require(isinstance(raw,str) and raw and len(raw)<=1024,"invalid_nsis_member_path")
        name=raw.replace("\\","/")
        require(name not in entries and name.casefold() not in {x.casefold() for x in entries},
                "duplicate_nsis_archive_member")
        # The only accepted special prefixes are known inert NSIS internals.
        canonical_name=name.removeprefix("$INSTDIR/")
        safe=(pilot.relative_member(canonical_name) or name=="[NSIS].nsi" or
              (name.startswith("$PLUGINSDIR/") and pilot.relative_member(name.removeprefix("$PLUGINSDIR/")))
              or name=="$INSTDIR" or name=="$PLUGINSDIR")
        require(safe,"unsafe_nsis_member_name")
        folder=fields.get("Folder");attrs=fields.get("Attributes","")
        require(folder in (None,"+","-") and not (folder=="-" and attrs.startswith("D")) and
                not (folder=="+" and attrs not in ("","D")),"contradictory_nsis_directory_metadata")
        directory=folder=="+" or attrs.startswith("D")
        if directory:
            # Streaming needs no explicit directory rows. For legacy v1,
            # permit only a demonstrably zero-data ancestor, not a positive
            # size, contradictory attributes, or unfamiliar metadata.
            require(sizes is None,"unexpected_nsis_stream_directory")
            require(set(fields)<=START_MENU_FIELDS|{"Folder"} and attrs in ("","D") and
                    fields.get("Size")=="0" and fields.get("Packed Size","") in ("","0") and
                    all(fields.get(k,"")=="" for k in ("Method","Offset","Solid")) and
                    len(fields.get("Modified",""))<=128 and all(0x20<=ord(c)<0x7f for c in fields.get("Modified","")),
                    "invalid_nsis_directory_metadata")
        exact_plugin=install_options_blank_size(name,fields)
        exact_extra=exact_extra_plugin_blank_size(name,fields)
        exact_resource=exact_inert_resource_blank_size(name,fields)
        staged_member=sizes is not None and canonical_name in sizes
        exact_stream=staged_member and exact_manifest_stream_shape(name,fields,sizes)
        if ((staged_member and not exact_stream) or (name==INSTALL_OPTIONS_MEMBER and not exact_plugin) or (name in EXTRA_PLUGIN_KEYS and not exact_extra) or
                (name in INERT_RESOURCE_KEYS and not exact_resource) or
                not (directory or fields.get("Size","").isdigit() or exact_plugin or exact_extra or exact_resource or exact_stream)):
            if report is not None:
                report["nsis_listing_observation"]={
                    "listing_sha256":hashlib.sha256(text.encode("utf-8")).hexdigest(),
                    "prior_member_count":len(entries),
                    "first_unknown_member":unknown_member_observation(name,fields,files)}
            raise pilot.Refusal("unknown_nsis_member_kind")
        entries[name]={"raw":raw,"directory":directory}
        if exact_stream:entries[name]["verify_manifest_stream"]=True
        if exact_plugin:
            entries[name]["verify_install_options"]=True
            if report is not None:
                # A listing match is provisional, never an accepted plugin.
                report["install_options_observation"]={"path":INSTALL_OPTIONS_MEMBER,
                    "listing_shape_matched":True,"official_bytes_verified":False}
        if exact_extra:
            key=EXTRA_PLUGIN_KEYS[name]
            entries[name]["verify_"+key]=True
            if report is not None:
                report[key+"_observation"]={"path":name,
                    "listing_shape_matched":True,"official_bytes_verified":False}
        if exact_resource:
            key=INERT_RESOURCE_KEYS[name]
            entries[name]["verify_"+key]=True
            if report is not None:
                report[key+"_observation"]={"path":name,"listing_shape_matched":True,
                    "pinned_bytes_verified":False}
        require(len(entries)<=pilot.MAX_FILES+128,"nsis_archive_member_bound")
    require(bool(entries),"empty_nsis_archive")
    return entries


def select_archive_payload(entries,files,strict_stream=False):
    # Support only two observed/documented layout shapes; do not guess by
    # basename. Other archive shapes fail closed for reviewer investigation.
    choices=[prefix for prefix in ("","$INSTDIR/") if
             all(prefix+key in entries and not entries[prefix+key]["directory"] for key in files)]
    require(len(choices)==1,"ambiguous_or_incomplete_nsis_payload_layout")
    prefix=choices[0]
    selected={prefix+key for key in files}
    if strict_stream:require(all(entries[name].get("verify_manifest_stream") is True for name in selected),"unverified_staged_stream_member")
    ancestors={str(Path(key).parent).replace("\\","/") for key in selected}
    ancestors|={part for key in selected for part in
                ["/".join(key.split("/")[:i]) for i in range(1,len(key.split("/")))]}
    for key,entry in entries.items():
        if key in selected:continue
        if entry["directory"]:
            if not strict_stream and key in ancestors:continue
            raise pilot.Refusal("unexpected_additional_nsis_directory")
        if strict_stream:
            known={INSTALL_OPTIONS_MEMBER:"install_options",**EXTRA_PLUGIN_KEYS,**INERT_RESOURCE_KEYS}
            if key in known and entry.get("verify_"+known[key]) is True:continue
        else:
            if key=="[NSIS].nsi" or key=="$PLUGINSDIR" or key.startswith("$PLUGINSDIR/"):continue
            if key==prefix+"Uninstall.exe":continue
        raise pilot.Refusal("unexpected_additional_nsis_payload")
    return prefix,[entries[name]["raw"] for name in sorted(selected)]


def native_7z():
    found=shutil.which("7z.exe")
    if not found:
        found=str(Path(os.environ.get("ProgramFiles",r"C:\Program Files"))/"7-Zip"/"7z.exe")
    require(Path(found).is_file(),"native_7zip_unavailable")
    return pilot.canonical(Path(found).resolve(strict=True))


def bounded_command(command,cwd):
    # The technical listing/status text also has a hard incremental stdout
    # bound, rather than buffering arbitrary process output before checking.
    return bounded_stdout(command,cwd,8*1024**2,8*1024**2,180).decode("utf-8",errors="strict")


def verify_install_options(root):
    root=pilot.canonical(root,True)
    first=pilot.snapshot(root)
    require(set(first)=={".","$PLUGINSDIR",INSTALL_OPTIONS_MEMBER} and
            first["."][0]=="dir" and first["$PLUGINSDIR"][0]=="dir" and
            first[INSTALL_OPTIONS_MEMBER][0]=="file","unexpected_install_options_extraction")
    plugin=pilot.canonical(root/INSTALL_OPTIONS_MEMBER)
    require(plugin.stat().st_size==INSTALL_OPTIONS_BYTES and
            first[INSTALL_OPTIONS_MEMBER][2]==INSTALL_OPTIONS_SHA256,
            "official_install_options_bytes_mismatch")
    actual,body=read_pinned_small_resource(plugin,first[INSTALL_OPTIONS_MEMBER][1],INSTALL_OPTIONS_BYTES)
    require(actual==INSTALL_OPTIONS_SHA256 and x86_pe_bytes(body) and pilot.snapshot(root)==first,
            "official_install_options_bytes_mismatch")
    return {"path":INSTALL_OPTIONS_MEMBER,"listing_shape_matched":True,
            "official_bytes_verified":True,"size":INSTALL_OPTIONS_BYTES,
            "sha256":INSTALL_OPTIONS_SHA256,"pe_machine":"x86"}


def verify_exact_extra_plugin(root,name,size,digest,key):
    # Called only by the three fixed wrappers below. No caller-supplied
    # installer/plugin name is admitted; all readback uses exact snapshots.
    require(EXTRA_PLUGIN_KEYS.get(name)==key,"unrecognized_pinned_plugin")
    root=pilot.canonical(root,True)
    first=pilot.snapshot(root)
    require(set(first)=={".","$PLUGINSDIR",name} and
            first["."][0]=="dir" and first["$PLUGINSDIR"][0]=="dir" and
            first[name][0]=="file","unexpected_"+key+"_extraction")
    plugin=pilot.canonical(root/name)
    require(plugin.stat().st_size==size and first[name][2]==digest,
            "official_"+key+"_bytes_mismatch")
    actual,body=read_pinned_small_resource(plugin,first[name][1],size)
    require(actual==digest and x86_pe_bytes(body) and pilot.snapshot(root)==first,
            "official_"+key+"_bytes_mismatch")
    return {"path":name,"listing_shape_matched":True,
            "official_bytes_verified":True,"size":size,
            "sha256":digest,"pe_machine":"x86"}


def verify_start_menu(root):
    return verify_exact_extra_plugin(root,START_MENU_MEMBER,START_MENU_BYTES,START_MENU_SHA256,"start_menu")


def verify_system(root):
    return verify_exact_extra_plugin(root,SYSTEM_MEMBER,SYSTEM_BYTES,SYSTEM_SHA256,"system")


def verify_user_info(root):
    return verify_exact_extra_plugin(root,USER_INFO_MEMBER,USER_INFO_BYTES,USER_INFO_SHA256,"user_info")


def x86_pe_bytes(body):
    if len(body)<64 or body[:2]!=b"MZ":return False
    offset=struct.unpack_from("<I",body,0x3c)[0]
    return 64<=offset<=len(body)-6 and body[offset:offset+4]==b"PE\0\0" and struct.unpack_from("<H",body,offset+4)[0]==0x14c


def read_pinned_small_resource(path,identity,size):
    # The Windows path uses the same no-follow physical handle and bounded
    # readback as the payload hash verifier, with an explicit tiny capture.
    # A Unix source test uses O_NOFOLLOW + identity-bound fstat.
    require(0<size<=32768,"small_resource_bound")
    if os.name=="nt":
        digest,body=pilot.windows_observation(path,read=True,expect=identity,capture_small=True)
    else:
        require(hasattr(os,"O_NOFOLLOW"),"small_resource_nofollow_unavailable")
        fd=os.open(path,os.O_RDONLY|os.O_NOFOLLOW)
        try:
            require(stat.S_ISREG(os.fstat(fd).st_mode) and pilot.stamp(os.fstat(fd))==identity,
                    "small_resource_identity_changed")
            with os.fdopen(os.dup(fd),"rb") as reader:body=reader.read(size+1)
            require(pilot.stamp(os.fstat(fd))==identity and pilot.stamp(path.lstat())==identity,
                    "small_resource_identity_changed")
        finally:os.close(fd)
        digest=hashlib.sha256(body).hexdigest()
    require(len(body)==size,"small_resource_size_mismatch")
    return digest,body


def verify_inert_type(body,size,key,kind,dimensions=None):
    if kind=="bmp":
        require(len(body)>=54 and body[:2]==b"BM" and struct.unpack_from("<I",body,2)[0]==size and
                struct.unpack_from("<I",body,14)[0]==40 and
                struct.unpack_from("<ii",body,18)==dimensions and struct.unpack_from("<H",body,26)[0]==1,
                "pinned_"+key+"_type_mismatch")
    else:
        require(kind=="ini" and body.startswith(b"[Settings]\r\n") and
                all(ch in (9,10,13) or 32<=ch<127 for ch in body) and
                body.count(b"\n")==body.count(b"\r\n")==body.count(b"\r"),
                "pinned_"+key+"_type_mismatch")


def verify_inert_resource(root,name,size,digest,key,kind,dimensions=None):
    require(INERT_RESOURCE_KEYS.get(name)==key,"unrecognized_pinned_resource")
    root=pilot.canonical(root,True);first=pilot.snapshot(root)
    require(set(first)=={".","$PLUGINSDIR",name} and first["."][0]=="dir" and
            first["$PLUGINSDIR"][0]=="dir" and first[name][0]=="file",
            "unexpected_"+key+"_extraction")
    path=pilot.canonical(root/name)
    require(path.stat().st_size==size and first[name][2]==digest,"pinned_"+key+"_bytes_mismatch")
    actual,body=read_pinned_small_resource(path,first[name][1],size)
    require(actual==digest,"pinned_"+key+"_bytes_mismatch")
    verify_inert_type(body,size,key,kind,dimensions)
    require(pilot.snapshot(root)==first,"pinned_"+key+"_bytes_mismatch")
    return {"path":name,"listing_shape_matched":True,"pinned_bytes_verified":True,
            "size":size,"sha256":digest,"resource_type":kind,
            **({"dimensions":list(dimensions)} if dimensions else {})}


def verify_io_special(root):
    return verify_inert_resource(root,IO_SPECIAL_MEMBER,IO_SPECIAL_BYTES,IO_SPECIAL_SHA256,"io_special","ini")


def verify_wizard_bitmap(root):
    return verify_inert_resource(root,WIZARD_BITMAP_MEMBER,WIZARD_BITMAP_BYTES,WIZARD_BITMAP_SHA256,"wizard_bitmap","bmp",(164,314))


def verify_header_bitmap(root):
    return verify_inert_resource(root,HEADER_BITMAP_MEMBER,HEADER_BITMAP_BYTES,HEADER_BITMAP_SHA256,"header_bitmap","bmp",(150,57))


def verify_cpack_options(root):
    return verify_inert_resource(root,CPACK_OPTIONS_MEMBER,CPACK_OPTIONS_BYTES,CPACK_OPTIONS_SHA256,"cpack_options","ini")


def bounded_stdout(command,cwd,limit,capture_limit,timeout,expected_digest=None,exact=False):
    """Bound output before buffering, never materialize app paths.

    A dedicated raw-pipe reader consumes at most limit+1 bytes.
    The controlling thread bounds execution/drain and always kills/reaps
    its own direct extractor on failure. The trusted 7z command has no
    shell, no output destination, and no external-command switches.
    """
    require(type(limit) is int and 0<=limit<=pilot.STREAM_MEMBER_BYTES and
            type(capture_limit) is int and 0<=capture_limit<=8*1024**2 and 0<timeout<=180 and
            (not exact or (isinstance(expected_digest,str) and pilot.HEX64.fullmatch(expected_digest))),
            "invalid_member_stream_bound")
    deadline=time.monotonic()+timeout
    proc=subprocess.Popen([str(item) for item in command],cwd=cwd,stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,bufsize=0,
                          creationflags=getattr(subprocess,"CREATE_NO_WINDOW",0) if os.name=="nt" else 0)
    result={}
    def drain():
        h=hashlib.sha256();count=0;captured=bytearray()
        try:
            while True:
                block=proc.stdout.read(min(65536,limit-count+1))
                if not block:break
                count+=len(block)
                require(count<=limit,"member_stream_size_exceeded")
                h.update(block)
                if len(captured)<capture_limit:captured.extend(block[:capture_limit-len(captured)])
            result.update({"size":count,"sha256":h.hexdigest(),"captured":bytes(captured)})
        except pilot.Refusal as e:result["error"]=str(e)
        except BaseException:result["error"]="member_stream_read_failed"
    reader=threading.Thread(target=drain,daemon=True)
    started=False
    try:
        reader.start();started=True
        reader.join(max(0,deadline-time.monotonic()))
        require(not reader.is_alive(),"member_stream_timeout")
        require("error" not in result,result.get("error","member_stream_read_failed"))
        remaining=deadline-time.monotonic();require(remaining>0,"member_stream_timeout")
        try:status=proc.wait(timeout=remaining)
        except subprocess.TimeoutExpired:raise pilot.Refusal("member_stream_timeout") from None
        require(status==0,"member_stream_extractor_failed")
        if exact:
            require(result.get("size")==limit,"member_stream_size_mismatch")
            require(result.get("sha256")==expected_digest,"member_stream_digest_mismatch")
        return result["captured"]
    finally:
        cleanup_ok=True
        if proc.poll() is None:
            try:proc.kill()
            except OSError:cleanup_ok=False
        try:proc.wait(timeout=5)
        except (OSError,subprocess.TimeoutExpired):cleanup_ok=False
        if started and reader.is_alive():reader.join(5)
        # A pipe writer that cannot be drained/reaped is a hard stop. Do not
        # wait indefinitely on a blocked file object or continue review.
        if started and reader.is_alive():cleanup_ok=False
        else:proc.stdout.close()
        require(cleanup_ok,"member_stream_cleanup_unavailable")


def bounded_member_stream(command,cwd,expected_size,expected_digest,capture_limit=0,timeout=30):
    require(type(capture_limit) is int and 0<=capture_limit<=2**20+6 and 0<timeout<=30,
            "invalid_member_stream_bound")
    return bounded_stdout(command,cwd,expected_size,capture_limit,timeout,expected_digest,exact=True)


def input_identity(path):
    path=pilot.canonical(path)
    return pilot.windows_observation(path) if os.name=="nt" else pilot.stamp(path.lstat())


def verified_input(path,digest):
    identity=input_identity(path)
    require(pilot.hash_file(path,expected=identity)==digest and input_identity(path)==identity,
            "inspected_candidate_input_changed")
    return identity


def streamed_pe_machine(body):
    require(len(body)>=64 and body[:2]==b"MZ","candidate_x64_pe_mismatch")
    offset=struct.unpack_from("<I",body,0x3c)[0]
    require(64<=offset<=2**20 and offset+6<=len(body) and body[offset:offset+4]==b"PE\0\0",
            "candidate_x64_pe_mismatch")
    return struct.unpack_from("<H",body,offset+4)[0]


def verify_streamed_payload(seven,package,manifest,entries,prefix,data,candidate,tool_digest,package_digest,manifest_digest,cwd,expected_observed=None):
    require(data.get("schema")==STAGE_SCHEMA,"sized_manifest_required")
    require(pilot.load_manifest(manifest,manifest_digest,candidate,package)==data,"candidate_package_mismatch")
    files,sizes=data["files"],data["sizes"];pilot.validate_manifest_sizes(files,sizes)
    selected_prefix,_=select_archive_payload(entries,files,strict_stream=True)
    require(prefix==selected_prefix and 0<sizes[pilot.PROVENANCE]<=2**20,
            "invalid_stream_payload_selection")
    observed=[(seven,tool_digest,verified_input(seven,tool_digest)),
              (package,package_digest,verified_input(package,package_digest)),
              (manifest,manifest_digest,verified_input(manifest,manifest_digest))]
    if expected_observed is not None:
        require(len(expected_observed)>=3 and expected_observed[:3]==observed and
                all(verified_input(path,digest)==identity for path,digest,identity in expected_observed),
                "inspected_candidate_input_changed")
        observed=list(expected_observed)
    deadline=time.monotonic()+300;proof={};captured={};total=0
    for key in sorted(files):
        name=prefix+key;entry=entries[name];raw=entry["raw"]
        require(entry.get("verify_manifest_stream") is True and not entry["directory"] and
                raw.replace("\\","/")==name and pilot.relative_member(key),
                "invalid_stream_payload_selection")
        require(all(input_identity(path)==identity for path,_,identity in observed),"inspected_candidate_input_changed")
        remaining=deadline-time.monotonic();require(remaining>0,"payload_stream_deadline")
        size=sizes[key]
        # Only the bounded provenance and two PE header prefixes are ever
        # retained in memory. Every other member is hashed and discarded.
        limit=size if key==pilot.PROVENANCE else min(size,2**20+6) if key in (pilot.UI,pilot.CORE) else 0
        body=bounded_member_stream([seven,"x","-so","-spd","-sccUTF-8","--",package,raw],cwd,
                                   size,files[key],limit,min(30,remaining))
        if limit:captured[key]=body
        proof[key]=files[key];total+=size
        require(total<=pilot.STREAM_TOTAL_BYTES and all(input_identity(path)==identity for path,_,identity in observed),
                "inspected_candidate_input_changed")
    require(proof==files and total==sum(sizes.values()) and set(captured)=={pilot.PROVENANCE,pilot.UI,pilot.CORE},
            "independent_archive_payload_mismatch")
    try:p=pilot.unique_json_text(captured[pilot.PROVENANCE].decode("utf-8"))
    except (UnicodeError,ValueError):raise pilot.Refusal("candidate_provenance_mismatch") from None
    validate_provenance_fields(p,package,candidate)
    require(streamed_pe_machine(captured[pilot.UI])==0x8664 and streamed_pe_machine(captured[pilot.CORE])==0x8664,
            "candidate_x64_pe_mismatch")
    require(all(verified_input(path,digest)==identity for path,digest,identity in observed),"inspected_candidate_input_changed")
    return {"payload_stream_member_count":len(proof),"payload_stream_bytes_verified":total,
            "payload_stream_exact_sizes_verified":True,"payload_written_to_disk":False}


def load_candidate_context(path,args):
    context,digest,identity=pilot.read_bound_json_record(path,None,32768,"candidate_context_read_refused")
    fields={"schema","candidate","run_id","run_attempt","native_arch","manifest_source",
            "independent_archive_inspection_verified","package_name","package_sha256","manifest_sha256"}|set(flags())
    require(isinstance(context,dict) and set(context)==fields and context.get("schema")==CONTEXT_SCHEMA
            and context.get("candidate")==args.candidate and context.get("run_id")==args.run_id
            and context.get("run_attempt")==args.run_attempt and context.get("native_arch")=="x64"
            and context.get("manifest_source")=="actual_cpack_nsis_preinstaller_stage"
            and context.get("independent_archive_inspection_verified") is False
            and all(context.get(k) is False for k in flags())
            and pilot.HEX64.fullmatch(args.package_sha256) and pilot.HEX64.fullmatch(args.manifest_sha256)
            and context.get("package_sha256")==args.package_sha256 and context.get("manifest_sha256")==args.manifest_sha256
            and isinstance(context.get("package_name"),str) and pilot.PKG.fullmatch(context["package_name"]),
            "download_artifact_context_mismatch")
    return context,digest,identity


def verify_internal_streams(seven,package,entries,cwd,observed):
    # Closed exact known members only; each file has its own pinned size,
    # digest and independent structural check on the bounded stdout bytes.
    # No directory extraction, arbitrary output name, DLL load or execution.
    specs=((INSTALL_OPTIONS_MEMBER,"install_options",INSTALL_OPTIONS_BYTES,INSTALL_OPTIONS_SHA256,"pe",None),
           (START_MENU_MEMBER,"start_menu",START_MENU_BYTES,START_MENU_SHA256,"pe",None),
           (SYSTEM_MEMBER,"system",SYSTEM_BYTES,SYSTEM_SHA256,"pe",None),
           (USER_INFO_MEMBER,"user_info",USER_INFO_BYTES,USER_INFO_SHA256,"pe",None),
           (IO_SPECIAL_MEMBER,"io_special",IO_SPECIAL_BYTES,IO_SPECIAL_SHA256,"ini",None),
           (WIZARD_BITMAP_MEMBER,"wizard_bitmap",WIZARD_BITMAP_BYTES,WIZARD_BITMAP_SHA256,"bmp",(164,314)),
           (HEADER_BITMAP_MEMBER,"header_bitmap",HEADER_BITMAP_BYTES,HEADER_BITMAP_SHA256,"bmp",(150,57)),
           (CPACK_OPTIONS_MEMBER,"cpack_options",CPACK_OPTIONS_BYTES,CPACK_OPTIONS_SHA256,"ini",None))
    report={}
    for name,key,size,digest,kind,dimensions in specs:
        if name not in entries:continue
        entry=entries[name];raw=entry["raw"]
        require(entry.get("verify_"+key) is True and not entry["directory"] and raw.replace("\\","/")==name
                and 0<size<=32768,"unverified_internal_stream_member")
        require(all(input_identity(path)==identity for path,_,identity in observed),"inspected_candidate_input_changed")
        body=bounded_member_stream([seven,"x","-so","-spd","-sccUTF-8","--",package,raw],cwd,size,digest,size,30)
        require(len(body)==size and hashlib.sha256(body).hexdigest()==digest,"internal_stream_digest_mismatch")
        if kind=="pe":
            require(x86_pe_bytes(body),"official_"+key+"_bytes_mismatch")
            detail={"official_bytes_verified":True,"pe_machine":"x86"}
        else:
            verify_inert_type(body,size,key,kind,dimensions)
            detail={"pinned_bytes_verified":True,"resource_type":kind,**({"dimensions":list(dimensions)} if dimensions else {})}
        require(all(input_identity(path)==identity for path,_,identity in observed),"inspected_candidate_input_changed")
        report[key+"_observation"]={"path":name,"listing_shape_matched":True,"size":size,"sha256":digest,
                                   "streamed_without_disk":True,**detail}
    return report


def inspect(args,report):
    require(os.name=="nt" and pilot.COMMIT.fullmatch(args.candidate) and
            RUN.fullmatch(args.run_id) and RUN.fullmatch(args.run_attempt),"native_inspection_context_invalid")
    dist=pilot.canonical(args.dist,True)
    context_path=pilot.canonical(dist/"candidate-artifact.json")
    context,context_digest,context_identity=load_candidate_context(context_path,args)
    name=context.get("package_name")
    require(isinstance(name,str) and pilot.PKG.fullmatch(name)
            and set(p.name for p in dist.iterdir())=={name,"candidate-artifact.json","independent-payload.json"},
            "unexpected_candidate_artifact_members")
    package=pilot.canonical(dist/name)
    manifest=pilot.canonical(dist/"independent-payload.json")
    package_identity=input_identity(package);manifest_identity=input_identity(manifest)
    data=pilot.load_manifest(manifest,args.manifest_sha256,args.candidate,package)
    require(data["package_sha256"]==args.package_sha256,"candidate_package_digest_mismatch")
    seven=native_7z()
    report["archive_inspector_sha256"]=pilot.hash_file(seven)
    initial_inputs=[(seven,report["archive_inspector_sha256"],verified_input(seven,report["archive_inspector_sha256"])),
                    (package,args.package_sha256,verified_input(package,args.package_sha256)),
                    (manifest,args.manifest_sha256,verified_input(manifest,args.manifest_sha256)),
                    (context_path,context_digest,verified_input(context_path,context_digest))]
    require(initial_inputs[1][2]==package_identity and initial_inputs[2][2]==manifest_identity and initial_inputs[3][2]==context_identity,"inspected_candidate_input_changed")
    temp=Path(tempfile.mkdtemp(prefix="gitdock-nsis-review-"))
    sized=data.get("schema")==STAGE_SCHEMA
    extracted=temp/"payload"
    if not sized:extracted.mkdir()
    text=bounded_command([seven,"l","-slt","-sccUTF-8","--",package],temp)
    entries=archive_listing(text,report,data["files"],data["sizes"] if sized else None)
    prefix,members=select_archive_payload(entries,data["files"],strict_stream=sized)
    report.update(verify_internal_streams(seven,package,entries,temp,initial_inputs))
    if sized:
        report.update(verify_streamed_payload(seven,package,manifest,entries,prefix,data,args.candidate,
                      report["archive_inspector_sha256"],args.package_sha256,args.manifest_sha256,temp,initial_inputs))
    else:
        # Extract ONLY exact reviewed payload members. No installer invocation,
        # no arbitrary archive paths, wildcard expansion, or metadata extraction.
        selection=temp/"members.txt"
        selection.write_text("\n".join(members)+"\n",encoding="utf-8")
        bounded_command([seven,"x","-y","-spd","-scsUTF-8","-sccUTF-8","-o"+str(extracted),package,"@"+str(selection)],temp)
        root=pilot.canonical(extracted/"$INSTDIR" if prefix else extracted,True)
        require(payload(root)==data["files"],"independent_archive_payload_mismatch")
        outer_files={k for k,v in pilot.snapshot(extracted).items() if v[0]=="file"}
        require(outer_files=={prefix+k for k in data["files"]},"unexpected_archive_extracted_file")
        validate_provenance(root,package,args.candidate)
    require(all(verified_input(path,digest)==identity for path,digest,identity in initial_inputs),
            "inspected_candidate_input_changed")
    report.update({"independent_archive_inspection_verified":True,"package_sha256":args.package_sha256,
                   "manifest_sha256":args.manifest_sha256,"payload_file_count":len(data["files"])})
    # Leave isolated reviewer extraction on disposable runner rather than
    # recursively deleting a path after possible archive anomalies.


def preflight(git_sha):
    require(os.name=="nt" and pilot.HEX64.fullmatch(git_sha),"independent_native_git_approval_required")
    # Hosted Windows runners can be service/headless. This is a diagnostic
    # boundary; do not install the package until a real active interactive
    # desktop and a fresh GitDock profile have both been observed.
    kernel=C.WinDLL("kernel32",use_last_error=True)
    user=C.WinDLL("user32",use_last_error=True)
    wts=C.WinDLL("wtsapi32",use_last_error=True)
    kernel.ProcessIdToSessionId.argtypes=[C.c_uint,C.POINTER(C.c_uint)]
    kernel.ProcessIdToSessionId.restype=C.c_int
    session=C.c_uint()
    require(kernel.ProcessIdToSessionId(os.getpid(),C.byref(session)) and session.value!=0,
            "noninteractive_windows_session")
    wts.WTSQuerySessionInformationW.argtypes=[C.c_void_p,C.c_uint,C.c_int,C.POINTER(C.c_void_p),C.POINTER(C.c_uint)]
    wts.WTSQuerySessionInformationW.restype=C.c_int
    wts.WTSFreeMemory.argtypes=[C.c_void_p]
    state,length=C.c_void_p(),C.c_uint()
    require(wts.WTSQuerySessionInformationW(None,session.value,8,C.byref(state),C.byref(length)),
            "interactive_session_state_unavailable")
    try:require(length.value>=4 and C.cast(state,C.POINTER(C.c_int)).contents.value==0,"interactive_session_not_active")
    finally:wts.WTSFreeMemory(state)
    user.OpenInputDesktop.argtypes=[C.c_uint,C.c_int,C.c_uint]
    user.OpenInputDesktop.restype=C.c_void_p
    user.CloseDesktop.argtypes=[C.c_void_p]
    user.GetUserObjectInformationW.argtypes=[C.c_void_p,C.c_int,C.c_void_p,C.c_uint,C.POINTER(C.c_uint)]
    user.GetUserObjectInformationW.restype=C.c_int
    desktop=user.OpenInputDesktop(0,False,0x0001|0x0040)
    require(desktop,"interactive_input_desktop_unavailable")
    try:
        name=C.create_unicode_buffer(256);needed=C.c_uint()
        require(user.GetUserObjectInformationW(desktop,2,name,C.sizeof(name),C.byref(needed))
                and name.value.casefold()=="default","locked_or_nondefault_desktop")
    finally:user.CloseDesktop(desktop)
    user.GetForegroundWindow.restype=C.c_void_p
    require(user.GetForegroundWindow(),"interactive_foreground_window_unavailable")
    pilot.assert_fresh_profile()
    sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
    import run_native_ref_probe_runner as native
    git=native.select_native()
    require(pilot.hash_file(git)==git_sha,"approved_native_git_digest_mismatch")
    return git


def main():
    p=argparse.ArgumentParser(description=__doc__)
    sub=p.add_subparsers(dest="mode",required=True)
    for mode in ("prepare","inspect"):
        sp=sub.add_parser(mode)
        sp.add_argument("--dist",type=Path,required=True)
        sp.add_argument("--candidate",required=True)
        sp.add_argument("--run-id",required=True)
        sp.add_argument("--run-attempt",required=True)
        if mode=="prepare":
            sp.add_argument("--cpack-stage-parent",type=Path,required=True)
        else:
            sp.add_argument("--package-sha256",required=True)
            sp.add_argument("--manifest-sha256",required=True)
            sp.add_argument("--report",type=Path,required=True)
    sp=sub.add_parser("preflight")
    sp.add_argument("--git-sha256",required=True)
    sp.add_argument("--report",type=Path,required=True)
    sp.add_argument("--approved-disposable-desktop",action="store_true")
    args=p.parse_args()
    if args.mode=="prepare":
        prepare(args)
        return 0
    report={"schema":REPORT_SCHEMA if args.mode=="inspect" else "gitdock-windows-ui-preflight-v1",
            "independent_archive_inspection_verified":False,"interactive_desktop_observed":False,
            **flags()}
    if args.mode=="inspect":report.update({"candidate":args.candidate,"run_id":args.run_id,"run_attempt":args.run_attempt})
    require(args.report.is_absolute() and not args.report.exists(),"new_absolute_report_required")
    try:
        if args.mode=="inspect":inspect(args,report)
        else:
            require(args.approved_disposable_desktop,"explicit_disposable_desktop_approval_required")
            git=preflight(args.git_sha256)
            report["interactive_desktop_observed"]=True
            report["approved_native_git_sha256"]=args.git_sha256
            # Canonical selected path for this runner only, passed via stdout
            # to the actual driver; not published in the artifact report.
            print(str(git))
    except Exception as exc:
        report["failure"]={"type":type(exc).__name__}
        if isinstance(exc,pilot.Refusal):report["failure"]["code"]=str(exc)
    write_json(args.report,report)
    return int("failure" in report)


if __name__=="__main__":
    sys.exit(main())
