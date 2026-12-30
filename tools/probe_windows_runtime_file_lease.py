"""Native Windows FILE_SHARE_READ-only diagnostic on inert, self-created data.

This is not executable trust enrollment, DLL-loader containment, a production
writer, or a crash-durability proof. No external path/executable is accepted.
"""
import argparse
import contextlib
import ctypes as C
from ctypes import wintypes as W
import json
import os
from pathlib import Path
import secrets
import sys
import tempfile

from probe_windows_private_vault import (
    Native, FileId, FileStandard, FileTag, ATTR_REPARSE, ATTR_DIRECTORY,
    READ_ATTR, READ_CONTROL, GENERIC_READ, GENERIC_WRITE, DELETE,
    SHARE_READ, SHARE_WRITE, SHARE_DELETE, require, failure_observation,
)


def identity(n, h, volume):
    i = n.info(h, 18, FileId)
    s = n.info(h, 1, FileStandard)
    t = n.info(h, 9, FileTag)
    require(i.volume == volume and any(i.id) and
            not s.directory and not s.delete_pending and
            not (t.attributes & (ATTR_REPARSE | ATTR_DIRECTORY)) and t.tag == 0,
            "unexpected synthetic runtime object")
    n.verify_acl(h, False)
    return i.volume, bytes(i.id), s.length, s.links


def read(n, h, payload):
    buf, count = C.create_string_buffer(len(payload)+1), W.DWORD()
    n.check(n.k.ReadFile(h, buf, len(buf), C.byref(count), None))
    require(count.value == len(payload) and buf.raw[:count.value] == payload,
            "synthetic runtime bytes differ")


def observe_open(report,label,action):
    """Only attempt handle open/close; never use accepted DELETE/WRITE access.

    An unexpected success is a real failed sharing exclusion. Retain exact
    acceptance separately from denial codes; do not relax the pass criterion.
    """
    try:
        action()
    except OSError as exc:
        report[label+"_open_accepted"]=False
        report[label+"_denial"]=getattr(exc,"winerror",None)
        return report[label+"_denial"]==32
    report[label+"_open_accepted"]=True
    report[label+"_denial"]=None
    return False


def run(report):
    n = Native()
    base = Path(tempfile.gettempdir()).absolute()
    require(base.drive and len(base.drive)==2 and base.drive[1]==":" and
            n.k.GetDriveTypeW(base.anchor)==3, "local fixed drive required")
    with contextlib.ExitStack() as stack:
        volume = None
        for part in reversed((base,*base.parents)):
            parent = stack.enter_context(n.open(part, READ_ATTR, SHARE_READ|SHARE_WRITE))
            volume = n.verify(parent, True, volume, private=False)[0]
        fs, flags, component = C.create_unicode_buffer(64), W.DWORD(), W.DWORD()
        n.check(n.k.GetVolumeInformationByHandleW(parent,None,0,None,
                C.byref(component),C.byref(flags),fs,len(fs)))
        report["filesystem"]=fs.value
        require(fs.value=="NTFS" and flags.value&8,"local ACL-capable NTFS required")
        root = base/("gitdock-runtime-lease-"+secrets.token_hex(16))
        with n.security(True) as sd:
            n.check(n.k.CreateDirectoryW(str(root),C.byref(sd)))
        rh=stack.enter_context(n.open(root,GENERIC_READ|READ_CONTROL,SHARE_READ|SHARE_WRITE))
        root_id=n.verify(rh,True,volume)[:2]
        original, alias, copied = root/"runtime.dat",root/"runtime-alias.dat",root/"private-copy.dat"
        payload=b"synthetic inert runtime file - never loaded or executed\n"
        for path in (original,copied):
            with n.create(path) as file:
                n.write(file,payload)
        n.check(n.k.CreateHardLinkW(str(alias),str(original),None))
        # Prove a pre-existing writable opener prevents obtaining a read-only
        # sharing lease, not just that the digest happens to match.
        def open_and_close(path,access,share):
            with n.open(path,access,share): pass
        exclusions=[]
        with n.open(alias,GENERIC_WRITE,SHARE_READ|SHARE_WRITE|SHARE_DELETE):
            exclusions.append(observe_open(report,"preexisting_writer",
                lambda:open_and_close(original,GENERIC_READ|READ_CONTROL,SHARE_READ)))
        with n.open(original,GENERIC_READ|READ_CONTROL,SHARE_READ) as held:
            first=identity(n,held,volume);require(first[3]==2,"expected actual two hardlinks")
            read(n,held,payload)
            # Alias reopen must identify the same underlying file. Access is
            # read-only; no WRITE/DELETE action is called even on failed proof.
            with n.open(alias,GENERIC_READ|READ_CONTROL,SHARE_READ) as other:
                require(identity(n,other,volume)==first,"hardlink identity differs")
                read(n,other,payload)
            for label,path in (("original",original),("alias",alias)):
                for operation,access in (("write",GENERIC_WRITE),("delete",DELETE)):
                    exclusions.append(observe_open(report,label+"_"+operation,
                        lambda:open_and_close(path,access,SHARE_READ|SHARE_WRITE|SHARE_DELETE)))
            with n.open(copied,GENERIC_READ|READ_CONTROL,SHARE_READ) as fresh:
                distinct=identity(n,fresh,volume)
                require(distinct[1]!=first[1] and distinct[3]==1,"copy not independent")
                read(n,fresh,payload)
            require(identity(n,held,volume)==first,"leased identity changed")
            for path in (original,alias):
                with n.open(path,GENERIC_READ|READ_CONTROL,SHARE_READ) as fresh:
                    require(identity(n,fresh,volume)==first,"independent reopen changed")
                    read(n,fresh,payload)
        # Separate experiments, not a substitute for single-name exclusion.
        # NTFS can distinguish link share-access from data-stream sharing.
        # Reverse the single-name observation, then hold *both* known names
        # simultaneously. These two names are exhaustive only for this newly
        # created fixture: both handles confirm NumberOfLinks==2. This does
        # not establish an atomic enumeration/freeze for an installed file.
        pair = report["supplemental_name_lease_observations"]
        pair["attempted"]=True
        with n.open(alias,GENERIC_READ|READ_CONTROL,SHARE_READ) as reverse:
            require(identity(n,reverse,volume)==first,"reverse lease changed identity")
            read(n,reverse,payload)
            for label,path in (("reverse_original",original),("reverse_alias",alias)):
                observe_open(pair,label+"_delete",
                    lambda:open_and_close(path,DELETE,SHARE_READ|SHARE_WRITE|SHARE_DELETE))
            require(identity(n,reverse,volume)==first,"reverse lease identity changed")
        both_exclusions=[]
        with n.open(original,GENERIC_READ|READ_CONTROL,SHARE_READ) as original_held, \
             n.open(alias,GENERIC_READ|READ_CONTROL,SHARE_READ) as alias_held:
            require(identity(n,original_held,volume)==first and identity(n,alias_held,volume)==first
                    and first[3]==2,"known dual-name lease identity/count differs")
            read(n,original_held,payload);read(n,alias_held,payload)
            for label,path in (("dual_original",original),("dual_alias",alias)):
                for operation,access in (("write",GENERIC_WRITE),("delete",DELETE)):
                    both_exclusions.append(observe_open(pair,label+"_"+operation,
                        lambda:open_and_close(path,access,SHARE_READ|SHARE_WRITE|SHARE_DELETE)))
            require(identity(n,original_held,volume)==first and identity(n,alias_held,volume)==first,
                    "known dual-name leased identity changed")
        pair["dual_name_all_sharing_exclusions_verified"]=len(both_exclusions)==4 and all(both_exclusions)
        # A single-link independent runtime copy is the narrower candidate
        # for future proof, not a credential to enable production writes.
        # Observe exact same-handle sharing checks on its sole known name.
        copy_exclusions=[]
        with n.open(copied,GENERIC_READ|READ_CONTROL,SHARE_READ) as copy_held:
            require(identity(n,copy_held,volume)==distinct and distinct[3]==1,
                    "single-link copy lease identity/count differs")
            read(n,copy_held,payload)
            for operation,access in (("write",GENERIC_WRITE),("delete",DELETE)):
                copy_exclusions.append(observe_open(pair,"single_copy_"+operation,
                    lambda:open_and_close(copied,access,SHARE_READ|SHARE_WRITE|SHARE_DELETE)))
            require(identity(n,copy_held,volume)==distinct,"single-link copied identity changed")
        pair["single_copy_all_sharing_exclusions_verified"]=len(copy_exclusions)==2 and all(copy_exclusions)
        for path,expected in ((original,first),(alias,first),(copied,distinct)):
            with n.open(path,GENERIC_READ|READ_CONTROL,SHARE_READ) as fresh:
                require(identity(n,fresh,volume)==expected,"supplemental fresh identity differs")
                read(n,fresh,payload)
        pair["identity_and_bytes_rechecked"]=True
        # No held alias experiment can convert a previously accepted DELETE
        # open into a denial or certify exclusion of creation of a new alias.
        pair["all_installed_links_frozen"]=False
        pair["production_authority"]=False

        # CI70 proved sharing exclusions for both *existing* known names
        # and an independent one-link copy. It did not test whether a new
        # hardlink can be created while that sole pathname is leased. Use a
        # different newly created inert object in the same private directory.
        # This intentionally attempts only synthetic link creation; no installed
        # executable, source repository, deletion, rename or content write.
        topology=report["supplemental_one_link_topology"]
        topology_file=root/"topology-fresh.dat"
        topology_alias=root/"topology-late-alias.dat"
        with n.create(topology_file) as file:
            n.write(file,payload)
        with n.open(topology_file,GENERIC_READ|READ_CONTROL,SHARE_READ) as topology_held:
            prior=identity(n,topology_held,volume)
            require(prior[3]==1 and prior[1] not in (first[1],distinct[1]),
                    "topology object not distinct single link")
            read(n,topology_held,payload)
            topology["initial_single_link_verified"]=True
            topology["synthetic_hardlink_creation_requested"]=True
            try:
                n.check(n.k.CreateHardLinkW(str(topology_alias),str(topology_file),None))
            except OSError as exc:
                topology["late_link_creation_accepted"]=False
                topology["late_link_creation_denial"]=getattr(exc,"winerror",None)
            else:
                topology["late_link_creation_accepted"]=True
                topology["late_link_creation_denial"]=None
            final=identity(n,topology_held,volume)
            accepted=topology["late_link_creation_accepted"]
            topology["held_link_count_after"]=final[3]
            require(final[:3]==prior[:3] and final[3]==(2 if accepted else 1),
                    "topology held identity or link count changed unexpectedly")
            expected_topology_names={"topology-fresh.dat"}
            if accepted:
                expected_topology_names.add("topology-late-alias.dat")
                with n.open(topology_alias,GENERIC_READ|READ_CONTROL,SHARE_READ) as reopened:
                    require(identity(n,reopened,volume)==final,"late alias identity mismatch")
                    read(n,reopened,payload)
                topology["late_alias_same_file_verified"]=True
            with n.open(topology_file,GENERIC_READ|READ_CONTROL,SHARE_READ) as reopened:
                require(identity(n,reopened,volume)==final,"fresh topology readback differs")
                read(n,reopened,payload)
            topology["identity_and_bytes_rechecked"]=True
        # Even a denied attempt proves only this tested call under this fixture
        # ACL and sharing profile, not inability of another principal/loader/
        # namespace operation to create aliases. No production gate follows.
        topology["installed_one_link_topology_verified"]=False
        topology["production_authority"]=False

        # Positive control: same inert file is write-openable after lease close;
        # no write is actually issued. Distinguish sharing violation from ACL.
        open_and_close(alias,GENERIC_WRITE,SHARE_READ|SHARE_WRITE|SHARE_DELETE)
        require(n.verify(rh,True,volume)[:2]==root_id,"protected parent identity changed")
        require(set(os.listdir(root))=={"runtime.dat","runtime-alias.dat","private-copy.dat"}|expected_topology_names,
                "synthetic namespace changed")
        report["fixture_hardlink_count"]=first[3]
        report["independent_copy_single_link"]=True
        report["post_release_writer_openable"]=True
        report["namespace_and_identity_readback_verified"]=True
        report["all_sharing_exclusions_verified"]=len(exclusions)==5 and all(exclusions)
        # CI59 actually allowed alias DELETE open. Keep this an explicit failed
        # primitive even when all bytes and the namespace remain unchanged.
        require(report["all_sharing_exclusions_verified"],"runtime sharing exclusion incomplete; no mutation requested")
        # Tiny protected synthetic fixture left in runner temp. Never delete
        # after uncertainty, never touch an actual installed executable.


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--report",type=Path,required=True)
    args=parser.parse_args()
    require(args.report.is_absolute(),"report path must be absolute and new")
    result={"schema":2,"platform":sys.platform,"fixture_only":True,
            "alias_file_mutation_or_unlink_requested":False,"all_sharing_exclusions_verified":False,
            "namespace_and_identity_readback_verified":False,
            "primitive_observations_passed":False,"dependency_trust_closure_verified":False,
            "loader_containment_verified":False,"namespace_crash_durability_verified":False,
            "production_writes_authorized":False,"installed_package_verified":False,
            "supplemental_one_link_topology":{"initial_single_link_verified":False,
                "synthetic_hardlink_creation_requested":False,"late_alias_same_file_verified":False,
                "identity_and_bytes_rechecked":False,"installed_one_link_topology_verified":False,
                "production_authority":False},
            "supplemental_name_lease_observations":{"attempted":False,
                "dual_name_all_sharing_exclusions_verified":False,
                "single_copy_all_sharing_exclusions_verified":False,
                "identity_and_bytes_rechecked":False,
                "all_installed_links_frozen":False,"production_authority":False}}
    with args.report.open("x",encoding="utf-8") as out:
        try:
            run(result)
            result["primitive_observations_passed"]=True
        except Exception as exc:
            result["failure"]=failure_observation(exc)
        json.dump(result,out,indent=2,sort_keys=True);out.write("\n")
    return 0 if result["primitive_observations_passed"] else 1


if __name__=="__main__":
    sys.exit(main())
