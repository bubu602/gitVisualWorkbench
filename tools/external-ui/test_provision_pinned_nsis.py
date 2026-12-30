import hashlib
import os
from pathlib import Path
import stat
import tempfile
import unittest
import zipfile
import provision_pinned_nsis as n

class PinnedNsis(unittest.TestCase):
    def fixture(self,base,extra=()):
        path=base/"fixture.zip"
        with zipfile.ZipFile(path,"w") as z:
            z.writestr(n.EXE,b"inert fixture");z.writestr(n.ROOT+"/Include/fixture.nsh",b"fixture")
            for entry,data in extra:z.writestr(entry,data)
        return path,hashlib.sha256(path.read_bytes()).hexdigest()
    def test_exact_hash_new_only_readback(self):
        with tempfile.TemporaryDirectory() as p:
            b=Path(p).absolute();a,pin=self.fixture(b);root=b/"out"
            with self.assertRaises(ValueError):n.process(a,root,True)
            self.assertFalse(root.exists());r=n.process(a,root,True,pin);self.assertEqual(r,n.process(a,root,False,pin))
            with self.assertRaises(ValueError):n.process(a,root,True,pin)
            (root/n.EXE).write_bytes(b"tampered")
            with self.assertRaises(ValueError):n.process(a,root,False,pin)
    def test_unsafe_names_and_types(self):
        for name in ("../escape","/absolute","nsis-3.13/../escape","nsis-3.13/a\\b","nsis-3.13/a:b","nsis-3.13/CON.txt","nsis-3.13/name.","nsis-3.13/INCLUDE/other","nsis-3.13/include","nsis-3.13/sub/makensis.exe","nsis-3.13/short~1"):
            with self.subTest(name=name),tempfile.TemporaryDirectory() as p:
                b=Path(p).absolute();a,pin=self.fixture(b,[(name,b"foreign")])
                with self.assertRaises(ValueError):n.process(a,b/"out",True,pin)
                self.assertFalse((b/"out").exists())
        for mode in (stat.S_IFLNK|0o777,stat.S_IFIFO|0o600):
            with tempfile.TemporaryDirectory() as p:
                b=Path(p).absolute();info=zipfile.ZipInfo(n.ROOT+"/bad");info.create_system=3;info.external_attr=mode<<16
                a,pin=self.fixture(b,[(info,b"foreign")])
                with self.assertRaises(ValueError):n.process(a,b/"out",True,pin)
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
