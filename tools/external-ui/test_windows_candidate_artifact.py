"""Source-only parser, provenance and refusal tests; no native installer/UI."""
import json
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import windows_candidate_artifact as candidate
import windows_gd010 as pilot


def listing(names):
    return "7-Zip synthetic parser fixture only\nType = Nsis\n\n----------\n"+ "\n\n".join(
        "Path = "+name+"\nSize = 10\nAttributes = A" for name in names)+"\n"


class CandidateInspectionSource(unittest.TestCase):
    def test_real_payload_identity_readback_and_replacement_refusal(self):
        # Runs before packaging on the Windows build runner. Actual physical
        # file/handle readback, not a patched stat object or mocked installer.
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory).resolve();p=root/"payload.bin";p.write_bytes(b"exact fixture bytes")
            first=pilot.snapshot(root)
            self.assertEqual(first["payload.bin"][2],hashlib.sha256(b"exact fixture bytes").hexdigest())
            self.assertEqual(pilot.snapshot(root),first)
            self.assertEqual(pilot.hash_file(p, expected=first["payload.bin"][1]),first["payload.bin"][2])
            replacement=root/"new.bin";replacement.write_bytes(p.read_bytes())
            os.replace(replacement,p)
            with self.assertRaises(pilot.Refusal):pilot.hash_file(p,expected=first["payload.bin"][1])
            # Even byte-identical replacement is a different physical file.
            self.assertNotEqual(pilot.snapshot(root)["payload.bin"][1],first["payload.bin"][1])
            alias=root/"alias.bin";os.link(p,alias)
            with self.assertRaises(pilot.Refusal):pilot.hash_file(p)
            alias.unlink()
            self.assertEqual(pilot.hash_file(p),first["payload.bin"][2])

    def test_native_archive_exact_layout_variants(self):
        files={"bin/GitDock.exe":"a"*64,"share/gitdock/candidate-provenance.json":"b"*64}
        for prefix in ("","$INSTDIR/"):
            with self.subTest(prefix=prefix):
                entries=candidate.archive_listing(listing([prefix+x for x in files]+["$PLUGINSDIR/System.dll","[NSIS].nsi"]))
                actual,members=candidate.select_archive_payload(entries,files)
                self.assertEqual(actual,prefix)
                self.assertEqual(set(members),{prefix+x for x in files})

    def test_reject_traversal_alias_unrecognized_archive(self):
        for names in (["../outside"],["bin/GitDock.exe","bin/gitdock.exe"],["bin/x:ads"],["$PLUGINSDIR/../escape"]):
            with self.subTest(names=names),self.assertRaises(pilot.Refusal):
                candidate.archive_listing(listing(names))
        with self.assertRaises(pilot.Refusal):candidate.archive_listing("Type = 7z\n----------\nPath = foo\nSize = 1")

    def test_unknown_kind_diagnostic_never_relaxes_refusal_or_exposes_values(self):
        for name,role in (("[NSIS].nsi","known_metadata"),
                          ("$INSTDIR/bin/GitDock.exe","manifest_payload"),
                          ("$PLUGINSDIR/secret-canary.dll","plugin_member"),
                          ("secret-canary.dll","unrecognized")):
            source=("Type = Nsis\n----------\nPath = "+name+
                    "\nSize = \nPacked Size = 123\nFolder = -\nComment = secret-value\nPrivate = secret-field")
            report={}
            with self.subTest(role=role),self.assertRaisesRegex(pilot.Refusal,"unknown_nsis_member_kind"):
                candidate.archive_listing(source,report,{"bin/GitDock.exe":"a"*64})
            observation=report["nsis_listing_observation"]
            self.assertEqual(observation["listing_sha256"],hashlib.sha256(source.encode()).hexdigest())
            item=observation["first_unknown_member"]
            self.assertEqual(item["role"],role)
            self.assertEqual(item["size_kind"],"empty")
            self.assertEqual(item["packed_size_kind"],"decimal")
            self.assertEqual(item["folder_kind"],"file")
            self.assertEqual(item["unknown_field_count"],1)
            self.assertNotIn("secret",json.dumps(report))
            self.assertEqual("known_metadata_name" in item,role=="known_metadata")

    def test_observed_install_options_blank_size_requires_exact_literal_and_shape(self):
        def blank(name=candidate.INSTALL_OPTIONS_MEMBER,packed="12345",attributes="",extra=""):
            return ("Type = Nsis\n----------\nPath = "+name+"\nSize = \nPacked Size = "+packed+
                    "\nAttributes = "+attributes+"\nMethod = LZMA\nOffset = 0\nSolid = +\nModified = 2026-01-01"+extra+"\n")
        report={}
        values=candidate.archive_listing(blank(),report,{"bin/GitDock.exe":"a"*64})
        self.assertTrue(values[candidate.INSTALL_OPTIONS_MEMBER]["verify_install_options"])
        self.assertFalse(values[candidate.INSTALL_OPTIONS_MEMBER]["directory"])
        self.assertFalse(report["install_options_observation"]["official_bytes_verified"])
        for text in (blank("$PLUGINSDIR/other.dll"),blank("$PLUGINSDIR/installoptions.dll"),
                     blank("bin/GitDock.exe"),blank(packed=""),
                     blank(packed="x"),blank(packed="0"),blank(packed="99999999999"),
                     blank(extra="\nUnknown = private"),blank(extra="\nFolder = -"),
                     blank(attributes="A")):
            with self.subTest(text=text),self.assertRaises(pilot.Refusal):
                candidate.archive_listing(text)
        # Exact known plugin path does not satisfy missing or additional app
        # payload and remains separately excluded from selected app members.
        combined=blank()+"\nPath = bin/GitDock.exe\nSize = 10\nAttributes = A\n"
        prefix,members=candidate.select_archive_payload(candidate.archive_listing(combined),{"bin/GitDock.exe":"a"*64})
        self.assertEqual(prefix,"");self.assertEqual(members,["bin/GitDock.exe"])
        with self.assertRaises(pilot.Refusal):candidate.select_archive_payload(values,{"bin/GitDock.exe":"a"*64})

    def test_install_options_regular_exact_file_and_mismatch_refusal(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory).resolve();(root/"$PLUGINSDIR").mkdir()
            plugin=root/candidate.INSTALL_OPTIONS_MEMBER
            plugin.write_bytes(b"not the official plugin")
            with self.assertRaisesRegex(pilot.Refusal,"official_install_options_bytes_mismatch"):
                candidate.verify_install_options(root)
            # Actual wrong file with exact expected byte count still fails.
            plugin.write_bytes(b"x"*candidate.INSTALL_OPTIONS_BYTES)
            with self.assertRaisesRegex(pilot.Refusal,"official_install_options_bytes_mismatch"):
                candidate.verify_install_options(root)
            # Source guard unit: even a digest matching the regular file
            # cannot bypass the independent native architecture check. Test
            # bytes are synthetic, never an installer or trusted plugin.
            from unittest.mock import patch
            data=bytearray(candidate.INSTALL_OPTIONS_BYTES)
            data[:2]=b"MZ";data[0x3c:0x40]=(64).to_bytes(4,"little")
            data[64:70]=b"PE\0\0\x64\x86" # deliberately x64, not x86
            plugin.write_bytes(data)
            with patch.object(candidate,"INSTALL_OPTIONS_SHA256",hashlib.sha256(data).hexdigest()):
                with self.assertRaisesRegex(pilot.Refusal,"official_install_options_bytes_mismatch"):
                    candidate.verify_install_options(root)
            (root/"extra").write_bytes(b"extra")
            with self.assertRaisesRegex(pilot.Refusal,"unexpected_install_options_extraction"):
                candidate.verify_install_options(root)

    def test_reject_partial_or_additional_runtime(self):
        files={"bin/GitDock.exe":"a"*64,"bin/gitdock-core.exe":"b"*64}
        for names in (["bin/GitDock.exe"],["bin/GitDock.exe","bin/gitdock-core.exe","bin/unknown.dll"],
                      ["bin/GitDock.exe","bin/gitdock-core.exe","$INSTDIR/bin/GitDock.exe","$INSTDIR/bin/gitdock-core.exe"]):
            with self.subTest(names=names),self.assertRaises(pilot.Refusal):
                candidate.select_archive_payload(candidate.archive_listing(listing(names)),files)

    def test_nonapproved_desktop_refuses_before_install(self):
        with tempfile.TemporaryDirectory() as directory:
            report=Path(directory).resolve()/"result.json"
            proc=subprocess.run([sys.executable,"-B",str(Path(candidate.__file__)),"preflight",
                                 "--git-sha256","a"*64,"--report",str(report)],capture_output=True,timeout=20)
            self.assertNotEqual(proc.returncode,0)
            observed=json.loads(report.read_text())
            self.assertEqual(observed["failure"]["code"],"explicit_disposable_desktop_approval_required")
            self.assertFalse(observed["interactive_desktop_observed"])
            self.assertFalse(observed["release_eligible"])
            self.assertFalse(observed["signed_candidate_verified"])

    def test_inspection_requires_real_native_context(self):
        if sys.platform=="win32":self.skipTest("non-Windows source refusal only")
        with tempfile.TemporaryDirectory() as directory:
            path=Path(directory).resolve()
            report=path/"result.json"
            proc=subprocess.run([sys.executable,"-B",str(Path(candidate.__file__)),"inspect","--dist",str(path),
                                "--candidate","1"*64,"--run-id","1","--run-attempt","1","--package-sha256","a"*64,
                                "--manifest-sha256","b"*64,"--report",str(report)],capture_output=True,timeout=20)
            self.assertNotEqual(proc.returncode,0)
            observed=json.loads(report.read_text())
            self.assertFalse(observed["independent_archive_inspection_verified"])
            self.assertFalse(observed["release_eligible"])


if __name__=="__main__":
    unittest.main()
