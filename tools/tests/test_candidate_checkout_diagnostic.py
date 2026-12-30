import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from check_candidate_checkout import audit

class CandidateCheckout(unittest.TestCase):
    def git(self,p,*a):
        return subprocess.run(["git","-C",str(p),*a],check=True,capture_output=True).stdout.decode().strip()
    def test_exact_identity_dirty_and_generated_boundary(self):
        for fmt in ("sha1","sha256"):
            with self.subTest(fmt=fmt),tempfile.TemporaryDirectory() as d:
                root=Path(d).resolve();self.git(root,"init","-q","--template=","--object-format="+fmt)
                self.git(root,"config","user.name","Fixture");self.git(root,"config","user.email","fixture@example.invalid")
                self.git(root,"config","commit.gpgsign","false")
                (root/"core").mkdir();(root/"core/Cargo.lock").write_text("fixture\n")
                self.git(root,"add","--","core/Cargo.lock");self.git(root,"commit","-qm","fixture")
                head=self.git(root,"rev-parse","HEAD")
                self.assertEqual(audit(root,head,fmt)["state"],"clean")
                self.assertFalse(audit(root,"0"*len(head),fmt)["verified"])
                generated=root/"aqtinstall.log";generated.write_text("inert fixture")
                self.assertFalse(audit(root,head,fmt)["verified"])
                self.assertEqual(audit(root,head,fmt,True)["state"],"known_generated_only")
                unknown=root/"unexpected";unknown.write_text("foreign")
                self.assertFalse(audit(root,head,fmt,True)["verified"]);self.assertEqual(unknown.read_text(),"foreign")
                unknown.unlink()
                (root/"core/Cargo.lock").write_text("modified")
                self.assertFalse(audit(root,head,fmt,True)["verified"]);self.assertEqual(generated.read_text(),"inert fixture")
                self.git(root,"restore","--","core/Cargo.lock")
                if os.name!="nt":
                    generated.unlink();generated.symlink_to(root/"core/Cargo.lock")
                    self.assertFalse(audit(root,head,fmt,True)["verified"])
    def test_separate_detached_source_preserves_original(self):
        for fmt in ("sha1","sha256"):
            with self.subTest(fmt=fmt),tempfile.TemporaryDirectory() as d:
                base=Path(d).resolve();root=base/"original source";root.mkdir();hooks=base/"empty hooks";hooks.mkdir();selected=base/"detached source"
                self.git(root,"init","-q","--template=","--object-format="+fmt)
                self.git(root,"config","user.name","Fixture");self.git(root,"config","user.email","fixture@example.invalid");self.git(root,"config","commit.gpgsign","false")
                (root/"core").mkdir();(root/"core/Cargo.lock").write_text("fixture\\n")
                (root/".gitignore").write_text("ignored.txt\\n")
                self.git(root,"add","--","core/Cargo.lock",".gitignore");self.git(root,"commit","-qm","fixture")
                head=self.git(root,"rev-parse","HEAD");generated=root/"aqtinstall.log";generated.write_bytes(b"preserve original generated log")
                self.assertEqual(audit(root,head,fmt,True)["state"],"known_generated_only")
                ignored=root/"ignored.txt";ignored.write_bytes(b"unknown ignored file")
                self.assertFalse(audit(root,head,fmt,True)["verified"]);self.assertEqual(ignored.read_bytes(),b"unknown ignored file");ignored.unlink()
                alias=base/"generated hardlink";os.link(generated,alias)
                self.assertFalse(audit(root,head,fmt,True)["verified"]);alias.unlink()
                self.git(root,"-c","core.hooksPath="+str(hooks),"worktree","add","--detach",str(selected),head)
                self.assertEqual(audit(selected.resolve(),head,fmt)["state"],"clean")
                self.assertEqual(audit(root,head,fmt,True)["state"],"known_generated_only")
                self.assertEqual(generated.read_bytes(),b"preserve original generated log");self.assertFalse((selected/"aqtinstall.log").exists());self.assertEqual(list(hooks.iterdir()),[])
                self.assertEqual(self.git(selected,"rev-parse","HEAD"),head)
                self.git(root,"worktree","remove",str(selected))
if __name__=="__main__":unittest.main()
