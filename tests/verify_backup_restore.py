"""P0-04 feasibility probe: independent verified backup and restoration.

Only creates and mutates disposable Git fixtures under its own TemporaryDirectory.
No CLI argument, external path, user repository or production GitDock write API.
Not a hardened concurrent-filesystem implementation or permission model.
"""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import tempfile

MAX_BYTES = 16 * 1024 * 1024
MAX_SINGLE = 1024 * 1024
MAX_PATHS = 256
MAX_DEPTH = 32
DIGEST = re.compile(r"^[0-9a-f]{64}$")

def sha(data):
    return hashlib.sha256(data).hexdigest()

def canonical(value):
    return json.dumps(value, ensure_ascii=True, sort_keys=True, separators=(",",":")).encode()

def git(root, *args, data=None, local_bundle=False):
    env = {k:v for k,v in os.environ.items() if not k.upper().startswith("GIT_")}
    env.update(LC_ALL="C", GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
               GIT_OPTIONAL_LOCKS="0", GIT_TERMINAL_PROMPT="0",
               GIT_ALLOW_PROTOCOL="file" if local_bundle else "")
    result = subprocess.run(["git","--no-pager","--no-replace-objects",
        "-c","maintenance.auto=false","-c","gc.auto=0","-c","core.autocrlf=false",
        "-c","core.safecrlf=false","-c","core.fsmonitor=false",
        "-c","user.name=Fixture","-c","user.email=fixture@example.invalid",
        "-c","commit.gpgsign=false",*map(str,args)], cwd=root, env=env,
        input=data, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=90)
    if result.returncode:
        raise RuntimeError(f"fixture Git {args[0]} failed: {result.stderr.decode(errors='replace')}")
    return result.stdout

def fsync_directory(path):
    if os.name != "nt":
        fd=os.open(path, os.O_RDONLY | getattr(os,"O_DIRECTORY",0))
        try:
            os.fsync(fd)
        finally:
            os.close(fd)

def write_new(path, content):
    with path.open("xb") as stream:
        stream.write(content)
        stream.flush()
        os.fsync(stream.fileno())

def path_bytes(parts):
    raw=b"/".join(os.fsencode(p) for p in parts)
    checked_parts(raw.hex())
    return raw.hex()

def checked_parts(encoded):
    raw=bytes.fromhex(encoded)
    components=raw.split(b"/")
    if len(raw)>8192 or len(components)>MAX_DEPTH or any(
        not p or p in (b".",b"..") or p.lower()==b".git" or b"\0" in p or b"\\" in p or b":" in p
        for p in components):
        raise ValueError("unsafe backup path")
    parts=tuple(os.fsdecode(p) for p in components)
    if b"/".join(os.fsencode(p) for p in parts)!=raw:
        raise ValueError("non-roundtrip path")
    if os.name=="nt" and any(p.endswith((" ",".")) or
        any(ord(c)<32 or c in '<>"|?*' for c in p) or
        p.split(".")[0].upper() in {"CON","PRN","AUX","NUL",*(f"COM{i}" for i in range(1,10)),*(f"LPT{i}" for i in range(1,10))}
        for p in parts):
        raise ValueError("unsupported Windows name")
    return parts

def regular_bytes(path):
    md=path.lstat()
    if not stat.S_ISREG(md.st_mode) or md.st_nlink!=1 or md.st_size>MAX_SINGLE:
        raise ValueError("unsupported or over-budget regular file")
    flags=os.O_RDONLY | getattr(os,"O_BINARY",0) | getattr(os,"O_NOFOLLOW",0)
    fd=os.open(path,flags)
    try:
        before=os.fstat(fd)
        if (before.st_dev,before.st_ino)!= (md.st_dev,md.st_ino):
            raise ValueError("file changed before read")
        with os.fdopen(fd,"rb",closefd=False) as stream:
            content=stream.read(MAX_SINGLE+1)
        after=os.fstat(fd)
        stamp=lambda m:(m.st_dev,m.st_ino,m.st_size,m.st_mtime_ns,m.st_mode)
        if len(content)!=md.st_size or stamp(md)!=stamp(before) or stamp(before)!=stamp(after):
            raise ValueError("file changed while read")
        return content
    finally:
        os.close(fd)

class Store:
    def __init__(self, root, budget=MAX_BYTES, interrupt=False):
        self.root=root
        root.mkdir()
        self.objects=root/"objects"
        self.objects.mkdir()
        self.used=0
        self.budget=budget
        self.interrupt=interrupt
    def put(self,data):
        if len(data)>MAX_SINGLE:
            raise ValueError("object budget")
        digest=sha(data)
        out=self.objects/digest
        if out.exists():
            if regular_bytes(out)!=data:
                raise ValueError("invalid existing fixture object")
        else:
            if self.used+len(data)>self.budget:
                raise ValueError("backup budget exhausted")
            write_new(out,data)
            self.used+=len(data)
            if self.interrupt:
                raise RuntimeError("injected interruption before certification")
        return digest

def put(store,data):
    return store.put(data) if store else sha(data)

def snapshot(root, store=None):
    head=git(root,"rev-parse","HEAD").decode().strip()
    fmt=git(root,"rev-parse","--show-object-format").decode().strip()
    refs=git(root,"for-each-ref","--format=%(refname) %(objectname)","refs/heads").decode().splitlines()
    branch=git(root,"symbolic-ref","HEAD").decode().strip()
    if fmt not in ("sha1","sha256") or branch!="refs/heads/main":
        raise ValueError("unsupported fixture repository")
    index=[]
    raw=git(root,"ls-files","--stage","-z")
    flags=git(root,"ls-files","-v","-z")
    if any(not p.startswith(b"H ") for p in flags.split(b"\0") if p):
        raise ValueError("unsupported index flags")
    for item in raw.split(b"\0"):
        if not item:
            continue
        header,path=item.split(b"\t",1)
        mode,oid,stage=header.decode().split(" ")
        if stage!="0" or mode not in ("100644","100755","120000"):
            raise ValueError("unsupported index entry")
        checked_parts(path.hex())
        size=int(git(root,"cat-file","-s",oid))
        if size>MAX_SINGLE:
            raise ValueError("index object too large")
        content=git(root,"cat-file","blob",oid)
        if len(content)!=size:
            raise ValueError("index object size changed")
        index.append({"path":path.hex(),"mode":mode,"oid":oid,"blob":put(store,content)})
    entries=[]
    total=0
    def walk(directory,parts):
        nonlocal total
        for child in sorted(directory.iterdir(),key=lambda p:os.fsencode(p.name)):
            if not parts and child.name==".git":
                continue
            sub=(*parts,child.name)
            path=path_bytes(sub)
            md=child.lstat()
            if len(entries)>=MAX_PATHS:
                raise ValueError("path budget exhausted")
            mode=stat.S_IMODE(md.st_mode)
            if stat.S_ISLNK(md.st_mode):
                value=os.fsencode(os.readlink(child))
                total+=len(value)
                entries.append({"path":path,"kind":"link","mode":mode,"blob":put(store,value)})
            elif stat.S_ISDIR(md.st_mode):
                entries.append({"path":path,"kind":"directory","mode":mode})
                walk(child,sub)
            elif stat.S_ISREG(md.st_mode):
                value=regular_bytes(child)
                total+=len(value)
                entries.append({"path":path,"kind":"file","mode":mode,"blob":put(store,value)})
            else:
                raise ValueError("unsupported file type")
            if total>MAX_BYTES:
                raise ValueError("worktree budget exhausted")
    walk(root,())
    if len(index)>MAX_PATHS:
        raise ValueError("index path budget")
    return {"version":1,"format":fmt,"head":head,"branch":branch,"refs":refs,"index":index,"worktree":entries}

def create_backup(source, backup, budget=MAX_BYTES, interrupt=False):
    store=Store(backup,budget,interrupt)
    first=snapshot(source,store)
    # Fixture's local branches only. No alternate/references to source storage
    # are used by restored repo. The index's uncommitted blobs are separate.
    bundle=backup/"history.bundle"
    assert [r.split(" ")[0] for r in first["refs"]]==["refs/heads/main","refs/heads/target"]
    git(source,"bundle","create",bundle,"refs/heads/main","refs/heads/target")
    b=regular_bytes(bundle)
    with bundle.open("rb+") as stream:
        os.fsync(stream.fileno())
    if store.used+len(b)>budget:
        raise ValueError("bundle exceeds backup budget")
    if snapshot(source)!=first:
        raise ValueError("source changed during backup")
    manifest={**first,"bundle":sha(b)}
    data=canonical(manifest)
    if store.used+len(b)+len(data)+64>budget:
        raise ValueError("manifest exceeds backup budget")
    write_new(backup/"manifest.json",data)
    fsync_directory(store.objects); fsync_directory(backup)
    # Publish only after independent verification below. The fixture verifies
    # bundle reconstruction in a fresh empty Git DB before certification.
    independent_verify(backup,manifest)
    write_new(backup/"CERTIFIED",sha(data).encode())
    fsync_directory(backup)
    return sha(data)

def object_bytes(backup,key):
    if not isinstance(key,str) or not DIGEST.fullmatch(key):
        raise ValueError("invalid object identifier")
    content=regular_bytes(backup/"objects"/key)
    if sha(content)!=key:
        raise ValueError("backup object digest mismatch")
    return content

def verify_manifest(backup, certified=True):
    data=regular_bytes(backup/"manifest.json")
    if certified and regular_bytes(backup/"CERTIFIED")!=sha(data).encode():
        raise ValueError("uncertified backup")
    manifest=json.loads(data)
    if canonical(manifest)!=data or manifest["version"]!=1 or manifest["format"] not in ("sha1","sha256"):
        raise ValueError("unknown manifest")
    if sha(regular_bytes(backup/"history.bundle"))!=manifest["bundle"]:
        raise ValueError("bundle digest mismatch")
    if len(manifest["index"])>MAX_PATHS or len(manifest["worktree"])>MAX_PATHS:
        raise ValueError("manifest path cap")
    oidlen=40 if manifest["format"]=="sha1" else 64
    valid_oid=lambda oid: isinstance(oid,str) and re.fullmatch(f"[0-9a-f]{{{oidlen}}}",oid)
    if manifest["branch"]!="refs/heads/main" or not valid_oid(manifest["head"]):
        raise ValueError("invalid head")
    refs=[line.split(" ") for line in manifest["refs"]]
    if [(r[0]) for r in refs]!=["refs/heads/main","refs/heads/target"] or not all(len(r)==2 and valid_oid(r[1]) for r in refs):
        raise ValueError("invalid reference scope")
    if refs[0][1]!=manifest["head"]:
        raise ValueError("head/ref mismatch")
    index_paths=set()
    for item in manifest["index"]:
        parts=checked_parts(item["path"])
        if parts in index_paths or item["mode"] not in ("100644","100755","120000") or not valid_oid(item["oid"]):
            raise ValueError("invalid index entry")
        index_paths.add(parts)
        object_bytes(backup,item["blob"])
    worktree_paths={}
    for item in manifest["worktree"]:
        parts=checked_parts(item["path"])
        if parts in worktree_paths or item["kind"] not in ("directory","file","link") or not 0<=item["mode"]<=0o777:
            raise ValueError("invalid worktree entry")
        worktree_paths[parts]=item["kind"]
        if item["kind"]!="directory":
            object_bytes(backup,item["blob"])
    for parts in worktree_paths:
        if any(worktree_paths.get(parts[:i])!="directory" for i in range(1,len(parts))):
            raise ValueError("path traverses missing/non-directory parent")
    return manifest

def restore(backup, dest, certified=True, interrupt_after_file=False):
    # Verify every object BEFORE creating the destination. Destination must
    # be new, never a preexisting worktree, never the original source.
    manifest=verify_manifest(backup,certified)
    dest.mkdir()
    git(dest,"init","-q","-b","restore-bootstrap",f"--object-format={manifest['format']}")
    git(dest,"fetch","--no-tags",backup/"history.bundle",
        "refs/heads/main:refs/heads/main","refs/heads/target:refs/heads/target",local_bundle=True)
    git(dest,"symbolic-ref","HEAD",manifest["branch"])
    if git(dest,"rev-parse","HEAD").decode().strip()!=manifest["head"]:
        raise ValueError("restored HEAD differs")
    git(dest,"read-tree","--empty")
    records=[]
    for item in manifest["index"]:
        oid=git(dest,"hash-object","-w","--stdin",data=object_bytes(backup,item["blob"])).decode().strip()
        if oid!=item["oid"]:
            raise ValueError("staged blob hash differs")
        records.append(f"{item['mode']} {oid}\t".encode()+bytes.fromhex(item["path"])+b"\0")
    git(dest,"update-index","-z","--index-info",data=b"".join(records))
    for item in sorted(manifest["worktree"],key=lambda v: len(checked_parts(v["path"]))):
        if item["kind"]=="directory":
            dest.joinpath(*checked_parts(item["path"])).mkdir()
    for item in manifest["worktree"]:
        path=dest.joinpath(*checked_parts(item["path"]))
        if item["kind"]=="file":
            write_new(path,object_bytes(backup,item["blob"]))
            os.chmod(path,item["mode"])
            if interrupt_after_file:
                raise RuntimeError("injected interruption in new recovery tree")
    # Symlinks last and never traversed. Exact link target, not target contents.
    for item in manifest["worktree"]:
        if item["kind"]=="link":
            path=dest.joinpath(*checked_parts(item["path"]))
            os.symlink(os.fsdecode(object_bytes(backup,item["blob"])),path)
    for item in reversed(manifest["worktree"]):
        if item["kind"]=="directory":
            os.chmod(dest.joinpath(*checked_parts(item["path"])),item["mode"])
    restored=snapshot(dest)
    if restored!={k:v for k,v in manifest.items() if k!="bundle"}:
        raise ValueError("restored layer snapshots differ")
    return restored

def independent_verify(backup, manifest):
    # Before certification: restore in a separate, empty repository without
    # using the source object library. Remove only the test-owned temp tree.
    with tempfile.TemporaryDirectory(prefix="gitdock-backup-verify-") as td:
        recovered=restore(backup,Path(td)/"recovered",certified=False)
        assert recovered=={k:v for k,v in manifest.items() if k!="bundle"}

def setup(source, fmt):
    source.mkdir()
    git(source,"init","-q","-b","main",f"--object-format={fmt}")
    (source/".gitignore").write_bytes(b"ignored.txt\n")
    (source/"dual.txt").write_bytes(b"base\n")
    (source/"tracked.txt").write_bytes(b"original\n")
    git(source,"add","--",".gitignore","dual.txt","tracked.txt")
    git(source,"commit","-qm","base")
    git(source,"checkout","-qb","target")
    (source/"collision.txt").write_bytes(b"target file\n")
    (source/"ignored.txt").write_bytes(b"target ignored file\n")
    git(source,"add","--","collision.txt")
    git(source,"add","-f","--","ignored.txt")
    git(source,"commit","-qm","target")
    git(source,"checkout","-q","main")
    (source/"dual.txt").write_bytes(b"staged bytes\r\n")
    git(source,"add","--","dual.txt")
    (source/"dual.txt").write_bytes(b"worktree bytes without LF")
    (source/"tracked.txt").unlink()
    (source/"collision.txt").write_bytes(b"untracked collision\n")
    (source/"ignored.txt").write_bytes(b"ignored local secret fixture\n")
    (source/"空 格.txt").write_bytes(b"content\x00with binary\n")
    (source/"empty directory").mkdir()
    (source/"sub").mkdir()
    (source/"sub"/"name.txt").write_bytes(b"nested\r\n")
    if os.name!="nt":
        os.symlink("dual.txt",source/"symbolic-link")
        git(source,"add","--","symbolic-link")
        (source/"symbolic-link").unlink()
        os.symlink("tracked.txt",source/"symbolic-link")
        os.chmod(source/"sub"/"name.txt",0o755)
    return git(source,"rev-parse","refs/heads/target").decode().strip()

def expect_failure(function):
    try:
        function()
    except (OSError,RuntimeError,ValueError):
        return
    raise AssertionError("unexpected success")

def run(fmt):
    with tempfile.TemporaryDirectory(prefix="gitdock-backup-fixture-") as td:
        root=Path(td)
        source=root/"source"
        target=setup(source,fmt)
        original=snapshot(source)
        operations=0
        def verified_reset(backup, manifest_digest):
            nonlocal operations
            manifest=verify_manifest(backup)
            if sha(regular_bytes(backup/"manifest.json"))!=manifest_digest or snapshot(source)!={k:v for k,v in manifest.items() if k!="bundle"}:
                raise ValueError("confirmation stale")
            # Source is a hard-coded disposable child, never caller supplied.
            assert source.parent==root and source.name=="source" and source.exists()
            operations+=1
            git(source,"reset","--hard",target)
        incomplete=root/"incomplete"
        expect_failure(lambda:create_backup(source,incomplete,interrupt=True))
        expect_failure(lambda:verified_reset(incomplete,"invalid"))
        full=root/"budget"
        expect_failure(lambda:create_backup(source,full,budget=8))
        expect_failure(lambda:verified_reset(full,"invalid"))
        assert operations==0 and snapshot(source)==original
        backup=root/"verified"
        certificate=create_backup(source,backup)
        (source/"dual.txt").write_bytes(b"changed after confirmation")
        expect_failure(lambda:verified_reset(backup,certificate))
        assert operations==0
        (source/"dual.txt").write_bytes(b"worktree bytes without LF")
        assert snapshot(source)==original
        # Backups do not automatically authorize retry; fresh explicit
        # confirmation/backup after the changed state, even if bytes reverted.
        backup2=root/"confirmed-again"
        certificate2=create_backup(source,backup2)
        verified_reset(backup2,certificate2)
        assert operations==1 and snapshot(source)!=original
        assert (source/"collision.txt").read_bytes()==b"target file\n"
        assert (source/"ignored.txt").read_bytes()==b"target ignored file\n"
        # Remove all disposable source data before restore: no alternate,
        # source object db, worktree, or original index may be used.
        # This is ONLY the disposable source fixture allocated above. The
        # restored repository cannot rely even on renamed source objects.
        assert source.parent==root and source.name=="source" and not source.is_symlink()
        if os.name=="nt":
            owned_root=source.resolve(strict=True)
            def remove_fixture_readonly(function,name,error):
                candidate=Path(name)
                # Git for Windows marks loose objects read-only. Only clear
                # that attribute on a regular, non-reparse object inside the
                # test-owned source being intentionally destroyed. Do not
                # swallow sharing, access, directory or unrelated errors.
                if not isinstance(error,PermissionError) or function not in (os.unlink,os.remove):
                    raise error
                md=candidate.lstat()
                if (not stat.S_ISREG(md.st_mode) or md.st_mode&stat.S_IWRITE or
                    getattr(md,"st_file_attributes",0)&0x400 or
                    not candidate.resolve(strict=True).is_relative_to(owned_root)):
                    raise error
                os.chmod(candidate,md.st_mode|stat.S_IWRITE)
                function(name)
            if sys.version_info>=(3,12):
                shutil.rmtree(source,onexc=remove_fixture_readonly)
            else:
                shutil.rmtree(source,onerror=lambda f,n,info:remove_fixture_readonly(f,n,info[1]))
        else:
            shutil.rmtree(source)
        assert not source.exists()
        partial=root/"partial-restore"
        expect_failure(lambda:restore(backup2,partial,interrupt_after_file=True))
        assert partial.exists() and verify_manifest(backup2)["head"]==original["head"]
        recovered=root/"recovered"
        assert restore(backup2,recovered)==original
        expect_failure(lambda:restore(backup2,recovered))
        assert snapshot(recovered)==original
        assert (recovered/"dual.txt").read_bytes()==b"worktree bytes without LF"
        assert git(recovered,"show",":dual.txt")==b"staged bytes\r\n"
        assert (recovered/"collision.txt").read_bytes()==b"untracked collision\n"
        assert (recovered/"ignored.txt").read_bytes()==b"ignored local secret fixture\n"
        assert git(recovered,"check-ignore","ignored.txt").strip()==b"ignored.txt"
        if os.name!="nt":
            assert os.readlink(recovered/"symbolic-link")=="tracked.txt"
            assert git(recovered,"show",":symbolic-link")==b"dual.txt"
        # Even a checksum-consistent malformed fixture manifest cannot address
        # a parent or .git path. The digest is integrity, not authorization.
        tampered=root/"tampered"
        shutil.copytree(backup2,tampered)
        malformed=verify_manifest(tampered)
        malformed["worktree"][0]["path"]=b"../escape".hex()
        modified=canonical(malformed)
        (tampered/"manifest.json").write_bytes(modified)
        (tampered/"CERTIFIED").write_bytes(sha(modified).encode())
        rejected_path=root/"malformed-restore"
        expect_failure(lambda:restore(tampered,rejected_path))
        assert not rejected_path.exists() and not (root/"escape").exists()
        # Corrupt independent copy: verification must reject before destination creation.
        manifest=verify_manifest(backup2)
        object_path=backup2/"objects"/manifest["index"][0]["blob"]
        object_path.write_bytes(b"corruption")
        rejected=root/"must-not-create"
        expect_failure(lambda:restore(backup2,rejected))
        assert not rejected.exists()
        assert snapshot(recovered)==original
        print(f"PASS {fmt}: verified independent backup, stale confirmation, interrupted/budget failure, real fixture reset, interrupted recovery, exact three-layer restore, corrupted backup rejection")

if __name__=="__main__":
    if len(sys.argv)!=1:
        raise SystemExit("fixture-only; no input path")
    for fmt in ("sha1","sha256"):
        run(fmt)
