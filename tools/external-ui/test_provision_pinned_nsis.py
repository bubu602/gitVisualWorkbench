import hashlib
import os
from pathlib import Path
import stat
import struct
import tempfile
import unittest
import zipfile
import provision_pinned_nsis as n

class PinnedNsis(unittest.TestCase):
    def fixture(self,base,extra=()):
        path=base/"fixture.zip"
        with zipfile.ZipFile(path,"w") as z:
            z.writestr(n.EXE,b"inert fixture");z.writestr(n.BIN_EXE,b"inert native sibling");z.writestr(n.ROOT+"/Include/fixture.nsh",b"fixture")
            for entry,data in extra:z.writestr(entry,data)
        return path,hashlib.sha256(path.read_bytes()).hexdigest()
    def test_exact_hash_new_only_readback(self):
        with tempfile.TemporaryDirectory() as p:
            b=Path(p).absolute();a,pin=self.fixture(b);root=b/"out"
            with self.assertRaises(ValueError):n.process(a,root,True)
            self.assertFalse(root.exists());r=n.process(a,root,True,pin);self.assertEqual(r,n.process(a,root,False,pin))
            self.assertEqual(r["makensis_relative"],n.EXE)
            self.assertEqual(r["makensis_bin_relative"],n.BIN_EXE)
            self.assertEqual(r["makensis_sha256"],hashlib.sha256(b"inert fixture").hexdigest())
            self.assertEqual(r["makensis_bin_sha256"],hashlib.sha256(b"inert native sibling").hexdigest())
            self.assertEqual(r["makensis_size"],len(b"inert fixture"))
            self.assertEqual(r["makensis_bin_size"],len(b"inert native sibling"))
            (root/n.BIN_EXE).write_bytes(b"modified sibling")
            with self.assertRaisesRegex(ValueError,"runtime bytes differ|file size bound"):n.process(a,root,False,pin)
            (root/n.BIN_EXE).write_bytes(b"inert native sibling")
            with self.assertRaises(ValueError):n.process(a,root,True,pin)
            (root/n.EXE).write_bytes(b"tampered")
            with self.assertRaises(ValueError):n.process(a,root,False,pin)
    def test_exact_two_compiler_members_only(self):
        for bad in (None,n.ROOT+"/bin/makensis.exe",n.ROOT+"/Bin/MakeNSIS.exe",n.ROOT+"/sub/makensis.exe"):
            with self.subTest(bad=bad),tempfile.TemporaryDirectory() as p:
                b=Path(p).absolute();a=b/"fixture.zip"
                with zipfile.ZipFile(a,"w") as z:
                    z.writestr(n.EXE,b"entrypoint")
                    if bad is not None:z.writestr(bad,b"foreign")
                root=b/"out";pin=hashlib.sha256(a.read_bytes()).hexdigest()
                with self.assertRaisesRegex(ValueError,"exact official makensis layout differs"):n.process(a,root,True,pin)
                self.assertFalse(root.exists())
    def test_unsafe_names_and_types(self):
        for name in ("../escape","/absolute","nsis-3.13/../escape","nsis-3.13/a:b","nsis-3.13/CON.txt","nsis-3.13/name.","nsis-3.13/INCLUDE/other","nsis-3.13/include","nsis-3.13/sub/makensis.exe","nsis-3.13/short~1"):
            with self.subTest(name=name),tempfile.TemporaryDirectory() as p:
                b=Path(p).absolute();a,pin=self.fixture(b,[(name,b"foreign")])
                with self.assertRaises(ValueError):n.process(a,b/"out",True,pin)
                self.assertFalse((b/"out").exists())
        for mode in (stat.S_IFLNK|0o777,stat.S_IFIFO|0o600):
            with tempfile.TemporaryDirectory() as p:
                b=Path(p).absolute();info=zipfile.ZipInfo(n.ROOT+"/bad");info.create_system=3;info.external_attr=mode<<16
                a,pin=self.fixture(b,[(info,b"foreign")])
                with self.assertRaises(ValueError):n.process(a,b/"out",True,pin)
    def test_raw_backslash_and_local_central_mismatch(self):
        # ZipInfo construction/writestr sanitizes Windows separators. Patch
        # exactly the ZIP filename bytes in the real central/local headers
        # AFTER creation, same length; never rely on OS-specific normalization.
        good=n.ROOT+"/a/b";good_raw=good.encode("ascii");bad_raw=good_raw.replace(b"a/b",b"a\\b")
        self.assertNotEqual(good_raw,bad_raw);self.assertEqual(len(good_raw),len(bad_raw))
        for central_bad,local_bad in ((True,True),(True,False),(False,True)):
            with self.subTest(central=central_bad,local=local_bad),tempfile.TemporaryDirectory() as p:
                b=Path(p).absolute();archive,_=self.fixture(b,[(good,b"foreign")])
                data=bytearray(archive.read_bytes())
                with zipfile.ZipFile(archive) as z:
                    info=z.getinfo(good);local=info.header_offset+30;cursor=z.start_dir;central=None
                    for item in z.infolist():
                        self.assertEqual(data[cursor:cursor+4],b"PK\x01\x02")
                        ln,extra,comment=struct.unpack_from("<HHH",data,cursor+28)
                        if item.filename==good:central=cursor+46;self.assertEqual(ln,len(good_raw))
                        cursor+=46+ln+extra+comment
                self.assertIsNotNone(central)
                self.assertEqual(data[local:local+len(good_raw)],good_raw)
                self.assertEqual(data[central:central+len(good_raw)],good_raw)
                if local_bad:data[local:local+len(good_raw)]=bad_raw
                if central_bad:data[central:central+len(good_raw)]=bad_raw
                archive.write_bytes(data)
                self.assertEqual(archive.read_bytes()[central:central+len(good_raw)],bad_raw if central_bad else good_raw)
                self.assertEqual(archive.read_bytes()[local:local+len(good_raw)],bad_raw if local_bad else good_raw)
                pin=hashlib.sha256(data).hexdigest();root=b/"out"
                with self.assertRaisesRegex(ValueError,"raw central filename|local and central filenames differ|normalized central filename"):
                    n.process(archive,root,True,pin)
                self.assertFalse(root.exists())
    def test_extra_namespace_rejected(self):
        with tempfile.TemporaryDirectory() as p:
            b=Path(p).absolute();a,pin=self.fixture(b);root=b/"out";n.process(a,root,True,pin)
            (root/"foreign").write_bytes(b"foreign")
            with self.assertRaises(ValueError):n.process(a,root,False,pin)
            (root/"foreign").unlink()
            if os.name!="nt":
                (root/"foreign").symlink_to(b)
                with self.assertRaises(ValueError):n.process(a,root,False,pin)
if __name__=="__main__":unittest.main()
