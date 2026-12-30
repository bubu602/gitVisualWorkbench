"""Pure helper checks only; no simulated UI, package, or acceptance proof."""
import importlib.util
from pathlib import Path
import struct
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('pilot', Path(__file__).resolve().parents[1] / 'native_gd010_pilot.py')
pilot = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pilot)

class PilotHelpers(unittest.TestCase):
    def test_inventory_bytes_paths_modes_and_rejects_escaping_link(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp); f = root / 'fixture'; f.write_bytes(b'a')
            original = pilot.inventory(root)
            f.write_bytes(b'b')
            self.assertNotEqual(original, pilot.inventory(root))
            f.write_bytes(b'a'); self.assertEqual(original, pilot.inventory(root))
            f.chmod(0o700); self.assertNotEqual(original, pilot.inventory(root))
            (root / 'outside').symlink_to('/etc/passwd')
            with self.assertRaises(pilot.PilotError): pilot.inventory(root)

    def test_provenance_fail_closed(self):
        candidate='a'*40; git='b'*64
        record={'schema':'gitdock-native-candidate-build-v1','candidate':candidate,'native_system':'Linux','compiled_git_sha256':git,
                'formal_release_approved_at_packaging':False,'requires_independent_native_signature_and_v3_acceptance':True}
        pilot.validate_provenance(record,candidate,git)
        for key,value in [('candidate','c'*40),('compiled_git_sha256','d'*64),('formal_release_approved_at_packaging',True),('native_system','Windows')]:
            changed=dict(record);changed[key]=value
            with self.assertRaises(pilot.PilotError): pilot.validate_provenance(changed,candidate,git)

    def test_png_header_not_an_image_generation_test(self):
        with tempfile.TemporaryDirectory() as tmp:
            p=Path(tmp)/'header';p.write_bytes(b'\x89PNG\r\n\x1a\n'+struct.pack('>I',13)+b'IHDR'+struct.pack('>II',1600,900))
            self.assertEqual(pilot.png_dimensions(p),(1600,900))
            p.write_bytes(b'not PNG')
            with self.assertRaises(pilot.PilotError): pilot.png_dimensions(p)

if __name__ == '__main__': unittest.main()
