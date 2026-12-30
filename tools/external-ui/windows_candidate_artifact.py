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
import subprocess
import sys
import tempfile

sys.dont_write_bytecode=True
import windows_gd010 as pilot

STAGE_SCHEMA="gitdock-external-native-payload-v1"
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


def require(condition,code):
    pilot.demand(condition,code)


def write_json(path,value):
    with path.open("x",encoding="utf-8") as f:
        json.dump(value,f,indent=2,sort_keys=True);f.write("\n")


def flags():
    return {"signed_candidate_verified":False,"formal_case_verified":False,
            "formal_release_approved":False,"release_eligible":False}


def validate_provenance(stage,package,candidate):
    p=pilot.unique_json(stage/pilot.PROVENANCE)
    require(p.get("schema")=="gitdock-native-candidate-build-v1" and p.get("candidate")==candidate
            and p.get("native_system")=="Windows"
            and str(p.get("native_processor","")).casefold() in ("amd64","x86_64")
            and p.get("compiled_git_sha256")=="" and p.get("formal_release_approved_at_packaging") is False
            and p.get("requires_independent_native_signature_and_v3_acceptance") is True,
            "candidate_provenance_mismatch")
    version=p.get("project_version")
    require(isinstance(version,str) and VERSION.fullmatch(version)
            and package.name.startswith("GitDock-"+version+"-candidate-unsigned-Windows-"),
            "candidate_version_mismatch")
    require(pilot.pe_machine(stage/pilot.UI)==0x8664 and pilot.pe_machine(stage/pilot.CORE)==0x8664,
            "candidate_x64_pe_mismatch")


def payload(root):
    files={name:entry[2] for name,entry in pilot.snapshot(root).items()
           if entry[0]=="file"}
    require(pilot.REQUIRED<=files.keys() and len(files)<=pilot.MAX_FILES and
            all(pilot.relative_member(name) for name in files) and
            len({name.casefold() for name in files})==len(files) and
            not any(name.casefold()=="uninstall.exe" for name in files),
            "invalid_candidate_staged_payload")
    return files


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
    validate_provenance(stage,package,args.candidate)
    files=payload(stage)
    digest=pilot.hash_file(package)
    manifest=dist/"independent-payload.json"
    context=dist/"candidate-artifact.json"
    write_json(manifest,{"schema":STAGE_SCHEMA,"candidate":args.candidate,
                         "package_sha256":digest,"files":files})
    write_json(context,{"schema":CONTEXT_SCHEMA,"candidate":args.candidate,"run_id":args.run_id,
                        "run_attempt":args.run_attempt,"native_arch":"x64",
                        "package_name":package.name,"package_sha256":digest,
                        "manifest_sha256":pilot.hash_file(manifest),
                        "manifest_source":"actual_cpack_nsis_preinstaller_stage",
                        "independent_archive_inspection_verified":False,**flags()})
    require(payload(stage)==files and pilot.hash_file(package)==digest,"build_payload_changed")


def unknown_member_observation(name,fields,files):
    # Only shape diagnostics, no arbitrary archive names or values. Exact
    # known metadata names can be reported literally, while other names are
    # represented by a hash and their role relative to the independent manifest.
    canonical_name=name.removeprefix("$INSTDIR/")
    known={"[NSIS].nsi","$INSTDIR","$PLUGINSDIR","Uninstall.exe","$INSTDIR/Uninstall.exe",INSTALL_OPTIONS_MEMBER}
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


def archive_listing(text,report=None,files=()):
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
        directory=fields.get("Folder")=="+" or fields.get("Attributes","").startswith("D")
        exact_plugin=install_options_blank_size(name,fields)
        if not (directory or fields.get("Size","").isdigit() or exact_plugin):
            if report is not None:
                report["nsis_listing_observation"]={
                    "listing_sha256":hashlib.sha256(text.encode("utf-8")).hexdigest(),
                    "prior_member_count":len(entries),
                    "first_unknown_member":unknown_member_observation(name,fields,files)}
            raise pilot.Refusal("unknown_nsis_member_kind")
        entries[name]={"raw":raw,"directory":directory}
        if exact_plugin:
            entries[name]["verify_install_options"]=True
            if report is not None:
                # A listing match is provisional, never an accepted plugin.
                report["install_options_observation"]={"path":INSTALL_OPTIONS_MEMBER,
                    "listing_shape_matched":True,"official_bytes_verified":False}
        require(len(entries)<=pilot.MAX_FILES+128,"nsis_archive_member_bound")
    require(bool(entries),"empty_nsis_archive")
    return entries


def select_archive_payload(entries,files):
    # Support only two observed/documented layout shapes; do not guess by
    # basename. Other archive shapes fail closed for reviewer investigation.
    choices=[prefix for prefix in ("","$INSTDIR/") if
             all(prefix+key in entries and not entries[prefix+key]["directory"] for key in files)]
    require(len(choices)==1,"ambiguous_or_incomplete_nsis_payload_layout")
    prefix=choices[0]
    selected={prefix+key for key in files}
    ancestors={str(Path(key).parent).replace("\\","/") for key in selected}
    ancestors|={part for key in selected for part in
                ["/".join(key.split("/")[:i]) for i in range(1,len(key.split("/")))]}
    for key,entry in entries.items():
        if key in selected:continue
        if entry["directory"] and key in ancestors:continue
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
    result=subprocess.run([str(item) for item in command],cwd=cwd,stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE,stderr=subprocess.DEVNULL,timeout=180,check=False)
    require(result.returncode==0 and len(result.stdout)<=8*1024**2,"native_7zip_inspection_failed")
    return result.stdout.decode("utf-8",errors="strict")


def verify_install_options(root):
    root=pilot.canonical(root,True)
    first=pilot.snapshot(root)
    require(set(first)=={".","$PLUGINSDIR",INSTALL_OPTIONS_MEMBER} and
            first["."][0]=="dir" and first["$PLUGINSDIR"][0]=="dir" and
            first[INSTALL_OPTIONS_MEMBER][0]=="file","unexpected_install_options_extraction")
    plugin=pilot.canonical(root/INSTALL_OPTIONS_MEMBER)
    require(plugin.stat().st_size==INSTALL_OPTIONS_BYTES and
            first[INSTALL_OPTIONS_MEMBER][2]==INSTALL_OPTIONS_SHA256 and
            pilot.pe_machine(plugin)==0x14c and pilot.snapshot(root)==first,
            "official_install_options_bytes_mismatch")
    return {"path":INSTALL_OPTIONS_MEMBER,"listing_shape_matched":True,
            "official_bytes_verified":True,"size":INSTALL_OPTIONS_BYTES,
            "sha256":INSTALL_OPTIONS_SHA256,"pe_machine":"x86"}


def inspect(args,report):
    require(os.name=="nt" and pilot.COMMIT.fullmatch(args.candidate) and
            RUN.fullmatch(args.run_id) and RUN.fullmatch(args.run_attempt),"native_inspection_context_invalid")
    dist=pilot.canonical(args.dist,True)
    context=pilot.unique_json(dist/"candidate-artifact.json")
    require(context.get("schema")==CONTEXT_SCHEMA and context.get("candidate")==args.candidate
            and context.get("run_id")==args.run_id and context.get("run_attempt")==args.run_attempt
            and context.get("native_arch")=="x64" and context.get("manifest_source")=="actual_cpack_nsis_preinstaller_stage"
            and context.get("independent_archive_inspection_verified") is False
            and all(context.get(k) is False for k in flags())
            and context.get("package_sha256")==args.package_sha256
            and context.get("manifest_sha256")==args.manifest_sha256,
            "download_artifact_context_mismatch")
    name=context.get("package_name")
    require(isinstance(name,str) and pilot.PKG.fullmatch(name)
            and set(p.name for p in dist.iterdir())=={name,"candidate-artifact.json","independent-payload.json"},
            "unexpected_candidate_artifact_members")
    package=pilot.canonical(dist/name)
    manifest=pilot.canonical(dist/"independent-payload.json")
    data=pilot.load_manifest(manifest,args.manifest_sha256,args.candidate,package)
    require(data["package_sha256"]==args.package_sha256,"candidate_package_digest_mismatch")
    seven=native_7z()
    report["archive_inspector_sha256"]=pilot.hash_file(seven)
    temp=Path(tempfile.mkdtemp(prefix="gitdock-nsis-review-"))
    extracted=temp/"payload";extracted.mkdir()
    text=bounded_command([seven,"l","-slt","-sccUTF-8","--",package],temp)
    entries=archive_listing(text,report,data["files"])
    prefix,members=select_archive_payload(entries,data["files"])
    if entries.get(INSTALL_OPTIONS_MEMBER,{}).get("verify_install_options"):
        # Unpacked size was absent from the listing. Extract only the exact
        # independently pinned literal plugin into a separate fresh directory.
        # Never execute it and never include it in the app payload closure.
        plugin_root=temp/"installer-plugin";plugin_root.mkdir()
        plugin_list=temp/"known-plugin.txt"
        plugin_list.write_text(entries[INSTALL_OPTIONS_MEMBER]["raw"]+"\n",encoding="utf-8")
        bounded_command([seven,"x","-y","-spd","-scsUTF-8","-sccUTF-8","-o"+str(plugin_root),package,"@"+str(plugin_list)],temp)
        report["install_options_observation"]=verify_install_options(plugin_root)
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
    require(pilot.hash_file(seven)==report["archive_inspector_sha256"]
            and pilot.hash_file(package)==args.package_sha256 and pilot.hash_file(manifest)==args.manifest_sha256,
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
