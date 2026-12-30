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
                entries=candidate.archive_listing(listing([prefix+x for x in files]+["$PLUGINSDIR/ExistingSizedMetadata.dll","[NSIS].nsi"]))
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

    def test_observed_start_menu_requires_exact_literal_shape_and_separate_proof(self):
        def member(name,packed="3230",size="",attrs="",extra=""):
            return ("Path = "+name+"\nSize = "+size+"\nPacked Size = "+packed+
                    "\nModified = \nAttributes = "+attrs+"\nMethod = LZMA:23\nSolid = -\nOffset = 7685"+extra)
        header="Type = Nsis\n----------\n"
        options=member(candidate.INSTALL_OPTIONS_MEMBER,packed="7681")
        start=member(candidate.START_MENU_MEMBER)
        files={"bin/GitDock.exe":"a"*64}
        report={}
        entries=candidate.archive_listing(header+options+"\n\n"+start+"\n\nPath = bin/GitDock.exe\nSize = 10\nAttributes = A\n",report,files)
        self.assertTrue(entries[candidate.INSTALL_OPTIONS_MEMBER]["verify_install_options"])
        self.assertTrue(entries[candidate.START_MENU_MEMBER]["verify_start_menu"])
        self.assertFalse(entries[candidate.START_MENU_MEMBER]["directory"])
        self.assertFalse(report["install_options_observation"]["official_bytes_verified"])
        self.assertFalse(report["start_menu_observation"]["official_bytes_verified"])
        self.assertEqual(candidate.select_archive_payload(entries,files),("",["bin/GitDock.exe"]))
        for wrong in (member("$PLUGINSDIR/startmenu.dll"),member("$PLUGINSDIR/other.dll"),
                      member(candidate.START_MENU_MEMBER,packed="0"),member(candidate.START_MENU_MEMBER,packed=""),
                      member(candidate.START_MENU_MEMBER,packed="not decimal"),
                      member(candidate.START_MENU_MEMBER,packed="99999999999"),
                      member(candidate.START_MENU_MEMBER,attrs="D"),
                      member(candidate.START_MENU_MEMBER,size="7680"),
                      member(candidate.START_MENU_MEMBER,extra="\nFolder = -"),
                      member(candidate.START_MENU_MEMBER,extra="\nUnknown = private")):
            with self.subTest(wrong=wrong),self.assertRaisesRegex(pilot.Refusal,"invalid_nsis_directory_metadata" if "\nAttributes = D" in wrong else "unknown_nsis_member_kind"):
                candidate.archive_listing(header+wrong+"\n")
        report={}
        with self.assertRaisesRegex(pilot.Refusal,"unknown_nsis_member_kind"):
            candidate.archive_listing(header+options+"\n\n"+start+"\n\n"+member("$PLUGINSDIR/unverified.dll"),report)
        self.assertFalse(report["install_options_observation"]["official_bytes_verified"])
        self.assertFalse(report["start_menu_observation"]["official_bytes_verified"])
        self.assertEqual(report["nsis_listing_observation"]["prior_member_count"],2)

    def test_start_menu_regular_exact_file_mismatch_and_architecture_refusal(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory).resolve();(root/"$PLUGINSDIR").mkdir();plugin=root/candidate.START_MENU_MEMBER
            plugin.write_bytes(b"not the official plugin")
            with self.assertRaisesRegex(pilot.Refusal,"official_start_menu_bytes_mismatch"):candidate.verify_start_menu(root)
            plugin.write_bytes(b"x"*candidate.START_MENU_BYTES)
            with self.assertRaisesRegex(pilot.Refusal,"official_start_menu_bytes_mismatch"):candidate.verify_start_menu(root)
            from unittest.mock import patch
            data=bytearray(candidate.START_MENU_BYTES);data[:2]=b"MZ";data[0x3c:0x40]=(64).to_bytes(4,"little")
            data[64:70]=b"PE\0\0\x64\x86";plugin.write_bytes(data)
            with patch.object(candidate,"START_MENU_SHA256",hashlib.sha256(data).hexdigest()):
                with self.assertRaisesRegex(pilot.Refusal,"official_start_menu_bytes_mismatch"):candidate.verify_start_menu(root)
            (root/"extra").write_bytes(b"extra")
            with self.assertRaisesRegex(pilot.Refusal,"unexpected_start_menu_extraction"):candidate.verify_start_menu(root)

    def test_individually_pinned_system_and_user_info_shape_and_bytes(self):
        header="Type = Nsis\n----------\n"
        def member(name,packed="123",size="",attrs="",extra=""):
            return ("Path = "+name+"\nSize = "+size+"\nPacked Size = "+packed+
                    "\nModified = \nAttributes = "+attrs+"\nMethod = LZMA:23\nSolid = -\nOffset = 0"+extra)
        specs=((candidate.SYSTEM_MEMBER,"system",candidate.SYSTEM_BYTES,"SYSTEM_SHA256",candidate.verify_system),
               (candidate.USER_INFO_MEMBER,"user_info",candidate.USER_INFO_BYTES,"USER_INFO_SHA256",candidate.verify_user_info))
        for name,key,size,digest_name,verify in specs:
            with self.subTest(name=name):
                report={};entries=candidate.archive_listing(header+member(name),report)
                self.assertTrue(entries[name]["verify_"+key]);self.assertFalse(report[key+"_observation"]["official_bytes_verified"])
                for wrong in (member("$PLUGINSDIR/"+name.rsplit("/",1)[1].lower()),member(name,packed="0"),member(name,size=str(size)),
                              member(name,attrs="D"),member(name,extra="\nUnknown = private")):
                    with self.assertRaisesRegex(pilot.Refusal,"invalid_nsis_directory_metadata" if "\nAttributes = D" in wrong else "unknown_nsis_member_kind"):candidate.archive_listing(header+wrong)
                with tempfile.TemporaryDirectory() as directory:
                    root=Path(directory).resolve();(root/"$PLUGINSDIR").mkdir();plugin=root/name
                    plugin.write_bytes(b"wrong")
                    with self.assertRaisesRegex(pilot.Refusal,"official_"+key+"_bytes_mismatch"):verify(root)
                    plugin.write_bytes(b"x"*size)
                    with self.assertRaisesRegex(pilot.Refusal,"official_"+key+"_bytes_mismatch"):verify(root)
                    from unittest.mock import patch
                    data=bytearray(size);data[:2]=b"MZ";data[0x3c:0x40]=(64).to_bytes(4,"little");data[64:70]=b"PE\0\0\x64\x86";plugin.write_bytes(data)
                    with patch.object(candidate,digest_name,hashlib.sha256(data).hexdigest()):
                        with self.assertRaisesRegex(pilot.Refusal,"official_"+key+"_bytes_mismatch"):verify(root)
                    (root/"extra").write_bytes(b"extra")
                    with self.assertRaisesRegex(pilot.Refusal,"unexpected_"+key+"_extraction"):verify(root)
        report={}
        source=header+"\n\n".join(member(name) for name in (candidate.INSTALL_OPTIONS_MEMBER,candidate.START_MENU_MEMBER,candidate.SYSTEM_MEMBER,candidate.USER_INFO_MEMBER,"$PLUGINSDIR/unverified.dll"))
        with self.assertRaisesRegex(pilot.Refusal,"unknown_nsis_member_kind"):candidate.archive_listing(source,report)
        for key in ("install_options","start_menu","system","user_info"):self.assertFalse(report[key+"_observation"]["official_bytes_verified"])
        self.assertEqual(report["nsis_listing_observation"]["prior_member_count"],4)

    def test_individually_pinned_inert_resource_shape_and_exact_readback(self):
        header="Type = Nsis\n----------\n"
        def member(name,packed="123",size="",attrs="",extra=""):
            return ("Path = "+name+"\nSize = "+size+"\nPacked Size = "+packed+
                    "\nModified = \nAttributes = "+attrs+"\nMethod = LZMA:23\nSolid = -\nOffset = 0"+extra)
        specs=((candidate.IO_SPECIAL_MEMBER,"io_special",candidate.IO_SPECIAL_BYTES,"IO_SPECIAL_SHA256",candidate.verify_io_special),
               (candidate.WIZARD_BITMAP_MEMBER,"wizard_bitmap",candidate.WIZARD_BITMAP_BYTES,"WIZARD_BITMAP_SHA256",candidate.verify_wizard_bitmap),
               (candidate.HEADER_BITMAP_MEMBER,"header_bitmap",candidate.HEADER_BITMAP_BYTES,"HEADER_BITMAP_SHA256",candidate.verify_header_bitmap),
               (candidate.CPACK_OPTIONS_MEMBER,"cpack_options",candidate.CPACK_OPTIONS_BYTES,"CPACK_OPTIONS_SHA256",candidate.verify_cpack_options))
        for name,key,size,digest_name,verify in specs:
            with self.subTest(name=name):
                report={};entries=candidate.archive_listing(header+member(name),report)
                self.assertTrue(entries[name]["verify_"+key]);self.assertFalse(report[key+"_observation"]["pinned_bytes_verified"])
                for wrong in (member("$PLUGINSDIR/"+name.rsplit("/",1)[1].upper()),member(name,packed="0"),member(name,size=str(size)),member(name,attrs="D"),
                              member(name,extra="\nFolder = -"),member(name,extra="\nUnknown = private")):
                    with self.assertRaisesRegex(pilot.Refusal,"invalid_nsis_directory_metadata" if "\nAttributes = D" in wrong else "unknown_nsis_member_kind"):candidate.archive_listing(header+wrong)
                with tempfile.TemporaryDirectory() as directory:
                    root=Path(directory).resolve();(root/"$PLUGINSDIR").mkdir();p=root/name
                    p.write_bytes(b"wrong")
                    with self.assertRaisesRegex(pilot.Refusal,"pinned_"+key+"_bytes_mismatch"):verify(root)
                    body=b"x"*size;p.write_bytes(body)
                    with self.assertRaisesRegex(pilot.Refusal,"pinned_"+key+"_bytes_mismatch"):verify(root)
                    # Synthetic wrong-kind bytes with a matching patched hash
                    # still fail independent type validation. No trusted
                    # installer/resource output is synthesized in this test.
                    from unittest.mock import patch
                    with patch.object(candidate,digest_name,hashlib.sha256(body).hexdigest()):
                        with self.assertRaisesRegex(pilot.Refusal,"pinned_"+key+"_type_mismatch"):verify(root)
                    (root/"extra").write_bytes(b"extra")
                    with self.assertRaisesRegex(pilot.Refusal,"unexpected_"+key+"_extraction"):verify(root)
                    (root/"extra").unlink()
                    os.link(p,root/"alias")
                    with self.assertRaises(pilot.Refusal):verify(root)
        report={}
        all_names=[candidate.INSTALL_OPTIONS_MEMBER,*candidate.EXTRA_PLUGIN_KEYS,*candidate.INERT_RESOURCE_KEYS]
        source=header+"\n\n".join(member(name) for name in all_names)
        entries=candidate.archive_listing(source+"\n\nPath = bin/GitDock.exe\nSize = 10\nAttributes = A",report)
        self.assertEqual(candidate.select_archive_payload(entries,{"bin/GitDock.exe":"a"*64}),("",["bin/GitDock.exe"]))
        for key in candidate.INERT_RESOURCE_KEYS.values():self.assertFalse(report[key+"_observation"]["pinned_bytes_verified"])
        with self.assertRaisesRegex(pilot.Refusal,"unknown_nsis_member_kind"):candidate.archive_listing(source+"\n\n"+member("$PLUGINSDIR/unverified.bmp"),report)
        self.assertEqual(report["nsis_listing_observation"]["prior_member_count"],8)
        for key in candidate.INERT_RESOURCE_KEYS.values():self.assertFalse(report[key+"_observation"]["pinned_bytes_verified"])

    def test_sized_stage_manifest_exact_physical_snapshot_and_bounds(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory).resolve();stage=root/"stage";stage.mkdir()
            for key in pilot.REQUIRED:
                p=stage/key;p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(b"synthetic staging bytes"*4)
            first=pilot.snapshot(stage);files,sizes=candidate.sized_payload(first)
            self.assertEqual(set(files),pilot.REQUIRED);self.assertEqual(set(sizes),pilot.REQUIRED)
            self.assertTrue(all(v==len(b"synthetic staging bytes"*4) for v in sizes.values()))
            package=root/"GitDock-0.1.0-candidate-unsigned-Windows-AMD64.exe";package.write_bytes(b"not an installer")
            manifest=root/"manifest.json";head="1"*64
            data={"schema":candidate.STAGE_SCHEMA,"candidate":head,"package_sha256":pilot.hash_file(package),"files":files,"sizes":sizes}
            def write(obj):
                manifest.write_text(json.dumps(obj),encoding="utf-8");return pilot.hash_file(manifest)
            self.assertEqual(pilot.load_manifest(manifest,write(data),head,package),data)
            for bad in ({**sizes,"extra.txt":1},{k:v for k,v in sizes.items() if k!=pilot.UI},
                        {**sizes,pilot.UI:True},{**sizes,pilot.UI:-1},
                        {**sizes,pilot.UI:pilot.STREAM_MEMBER_BYTES+1},
                        {k:pilot.STREAM_MEMBER_BYTES for k in sizes},
                        {**sizes,pilot.UI:1},{**sizes,pilot.PROVENANCE:2**20+1}):
                with self.subTest(bad=bad),self.assertRaises(pilot.Refusal):
                    pilot.load_manifest(manifest,write({**data,"sizes":bad}),head,package)
            legacy={k:v for k,v in data.items() if k!="sizes"};legacy["schema"]="gitdock-external-native-payload-v1"
            self.assertEqual(pilot.load_manifest(manifest,write(legacy),head,package),legacy)
            p=stage/pilot.UI;replacement=root/"temporary-replacement";replacement.write_bytes(p.read_bytes());os.replace(replacement,p)
            after=pilot.snapshot(stage);self.assertNotEqual(first,after)
            self.assertEqual(candidate.sized_payload(after),(files,sizes)) # why full identity reread matters

    def test_v2_exact_manifest_stream_shape_and_complete_layout(self):
        header="Type = Nsis\n----------\n"
        def member(name,size="",packed="123",attrs="",extra=""):
            return ("Path = "+name+"\nSize = "+size+"\nPacked Size = "+packed+
                    "\nModified = \nAttributes = "+attrs+"\nMethod = LZMA:23\nSolid = -\nOffset = 0"+extra)
        files={"bin/GitDock.exe":"a"*64,"share/empty.txt":"b"*64};sizes={"bin/GitDock.exe":500,"share/empty.txt":0}
        for prefix in ("","$INSTDIR/"):
            with self.subTest(prefix=prefix):
                text=header+member(prefix+"bin/GitDock.exe")+"\n\n"+member(prefix+"share/empty.txt",size="0")
                with self.assertRaisesRegex(pilot.Refusal,"unknown_nsis_member_kind"):candidate.archive_listing(text,files=files)
                entries=candidate.archive_listing(text,files=files,sizes=sizes)
                self.assertEqual(candidate.select_archive_payload(entries,files,strict_stream=True),(prefix,[prefix+x for x in sorted(files)]))
                for bad in (member(prefix+"bin/GitDock.exe",size="499"),member(prefix+"bin/GitDock.exe",attrs="D"),
                            member(prefix+"bin/GitDock.exe",packed="0"),member(prefix+"bin/GitDock.exe",extra="\nUnknown = private"),
                            member(prefix+"bin/unknown.exe"),member(prefix+"bin/gitdock.exe")):
                    with self.assertRaisesRegex(pilot.Refusal,"unexpected_nsis_stream_directory" if "\nAttributes = D" in bad else "unknown_nsis_member_kind"):
                        candidate.archive_listing(header+bad,files=files,sizes=sizes)
                for extra in (member(prefix+"bin/unexpected.exe",size="10"),member("$PLUGINSDIR/unverified.dll",size="10"),
                              member(prefix+"bin/GitDock.exe"),member(("" if prefix else "$INSTDIR/")+"bin/GitDock.exe")):
                    with self.assertRaises(pilot.Refusal):candidate.select_archive_payload(candidate.archive_listing(text+"\n\n"+extra,files=files,sizes=sizes),files,strict_stream=True)
                with self.assertRaises(pilot.Refusal):candidate.select_archive_payload(candidate.archive_listing(header+member(prefix+"bin/GitDock.exe"),files=files,sizes=sizes),files,strict_stream=True)

    def test_bounded_member_raw_stream_exact_short_overlong_digest_timeout_and_exit(self):
        import time
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory).resolve()
            def run(code,size,digest,capture=0,timeout=10):
                return candidate.bounded_member_stream([sys.executable,"-B","-c",code],root,size,digest,capture,timeout)
            body=b"actual bounded synthetic bytes";digest=hashlib.sha256(body).hexdigest()
            self.assertEqual(run("import sys;sys.stdout.buffer.write("+repr(body)+")",len(body),digest,7),body[:7])
            self.assertEqual(run("pass",0,hashlib.sha256(b"").hexdigest()),b"")
            with self.assertRaisesRegex(pilot.Refusal,"member_stream_size_mismatch"):
                run("import sys;sys.stdout.buffer.write(b'x')",2,hashlib.sha256(b"xx").hexdigest())
            with self.assertRaisesRegex(pilot.Refusal,"member_stream_size_exceeded"):
                run("import sys;sys.stdout.buffer.write(b'x'*1048576);sys.stdout.flush()",1,hashlib.sha256(b"x").hexdigest())
            with self.assertRaisesRegex(pilot.Refusal,"member_stream_digest_mismatch"):
                run("import sys;sys.stdout.buffer.write(b'x')",1,hashlib.sha256(b"y").hexdigest())
            with self.assertRaisesRegex(pilot.Refusal,"member_stream_extractor_failed"):
                run("import sys;sys.exit(9)",0,hashlib.sha256(b"").hexdigest())
            start=time.monotonic()
            with self.assertRaisesRegex(pilot.Refusal,"member_stream_timeout"):
                run("import time;time.sleep(20)",0,hashlib.sha256(b"").hexdigest(),timeout=0.25)
            self.assertLess(time.monotonic()-start,12)
            self.assertEqual(candidate.bounded_stdout([sys.executable,"-B","-c","print('ok')"],root,8,8,10).strip(),b"ok")
            with self.assertRaisesRegex(pilot.Refusal,"member_stream_size_exceeded"):
                candidate.bounded_stdout([sys.executable,"-B","-c","import sys;sys.stdout.buffer.write(b'x'*1048576)"],root,8,8,10)
            self.assertEqual(list(root.iterdir()),[])

    def test_streamed_provenance_and_pe_header_type(self):
        p={"schema":"gitdock-native-candidate-build-v1","candidate":"1"*64,"native_system":"Windows","native_processor":"AMD64",
           "compiled_git_sha256":"","formal_release_approved_at_packaging":False,"requires_independent_native_signature_and_v3_acceptance":True,"project_version":"0.1.0"}
        name=Path("GitDock-0.1.0-candidate-unsigned-Windows-AMD64.exe")
        candidate.validate_provenance_fields(p,name,"1"*64)
        for bad in ({**p,"candidate":"2"*64},{**p,"native_processor":"arm64"},{**p,"formal_release_approved_at_packaging":True}):
            with self.assertRaises(pilot.Refusal):candidate.validate_provenance_fields(bad,name,"1"*64)
        pe=bytearray(128);pe[:2]=b"MZ";pe[0x3c:0x40]=(64).to_bytes(4,"little");pe[64:70]=b"PE\0\0\x64\x86"
        self.assertEqual(candidate.streamed_pe_machine(pe),0x8664)
        with self.assertRaises(pilot.Refusal):candidate.streamed_pe_machine(pe[:65])
        with self.assertRaises(pilot.Refusal):candidate.streamed_pe_machine(b"x"*128)
        pe[68:70]=b"\x4c\x01";self.assertNotEqual(candidate.streamed_pe_machine(pe),0x8664)

    def test_directory_metadata_contradictions_and_unneeded_rows_refused(self):
        header="Type = Nsis\n----------\n";files={"bin/GitDock.exe":"a"*64};sizes={"bin/GitDock.exe":10}
        app="Path = bin/GitDock.exe\nSize = 10\nPacked Size = 10\nAttributes = \nMethod = LZMA:23\nOffset = 0\nSolid = -\nModified = 2026-01-01"
        def directory(name="bin",size="0",packed="0",folder="+",attrs="D",extra=""):
            return "Path = "+name+"\nSize = "+size+"\nPacked Size = "+packed+"\nFolder = "+folder+"\nAttributes = "+attrs+extra
        for bad in (directory(folder="-"),directory(attrs="A"),directory(folder="?")):
            with self.assertRaisesRegex(pilot.Refusal,"contradictory_nsis_directory_metadata"):candidate.archive_listing(header+bad)
        for bad in (directory(size="1"),directory(size=""),directory(packed="1"),directory(extra="\nUnknown = x"),directory(extra="\nMethod = LZMA")):
            with self.assertRaisesRegex(pilot.Refusal,"invalid_nsis_directory_metadata"):candidate.archive_listing(header+bad)
        valid=header+directory()+"\n\n"+app
        self.assertEqual(candidate.select_archive_payload(candidate.archive_listing(valid),files),("",["bin/GitDock.exe"]))
        with self.assertRaisesRegex(pilot.Refusal,"unexpected_nsis_stream_directory"):
            candidate.archive_listing(valid,files=files,sizes=sizes)
        for extra in ("unneeded","$PLUGINSDIR"):
            with self.assertRaisesRegex(pilot.Refusal,"unexpected_additional_nsis_directory"):
                candidate.select_archive_payload(candidate.archive_listing(header+directory(extra)+"\n\n"+app),files)

    def test_pinned_internal_stream_exact_bound_overflow_and_type_refusal(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory).resolve();package=root/"candidate.exe";package.write_bytes(b"synthetic not installer")
            seven=Path(sys.executable).resolve();observed=[(package,pilot.hash_file(package),candidate.input_identity(package))]
            actual=candidate.bounded_member_stream
            for name,key,size,digest_name in ((candidate.INSTALL_OPTIONS_MEMBER,"install_options",candidate.INSTALL_OPTIONS_BYTES,"INSTALL_OPTIONS_SHA256"),
                                              (candidate.START_MENU_MEMBER,"start_menu",candidate.START_MENU_BYTES,"START_MENU_SHA256"),
                                              (candidate.IO_SPECIAL_MEMBER,"io_special",candidate.IO_SPECIAL_BYTES,"IO_SPECIAL_SHA256")):
                entries={name:{"raw":name.replace("/","\\"),"directory":False,"verify_"+key:True}}
                def overflow(command,cwd,expected_size,digest,capture_limit,timeout):
                    self.assertEqual(command,[seven,"x","-so","-spd","-sccUTF-8","--",package,entries[name]["raw"]])
                    self.assertEqual(expected_size,size);self.assertEqual(capture_limit,size);self.assertLessEqual(size,32768)
                    return actual([sys.executable,"-B","-c","import sys;sys.stdout.buffer.write(b'x'*"+str(size+1)+")"],cwd,expected_size,digest,capture_limit,timeout)
                with patch.object(candidate,"bounded_member_stream",overflow):
                    with self.assertRaisesRegex(pilot.Refusal,"member_stream_size_exceeded"):
                        candidate.verify_internal_streams(seven,package,entries,root,observed)
                body=b"x"*size
                def wrong_kind(command,cwd,expected_size,digest,capture_limit,timeout):
                    return actual([sys.executable,"-B","-c","import sys;sys.stdout.buffer.write(b'x'*"+str(size)+")"],cwd,expected_size,digest,capture_limit,timeout)
                with patch.object(candidate,digest_name,hashlib.sha256(body).hexdigest()),patch.object(candidate,"bounded_member_stream",wrong_kind):
                    with self.assertRaisesRegex(pilot.Refusal,"official_"+key+"_bytes_mismatch" if name.endswith(".dll") else "pinned_"+key+"_type_mismatch"):
                        candidate.verify_internal_streams(seven,package,entries,root,observed)
                entries[name]["verify_"+key]=False
                with self.assertRaisesRegex(pilot.Refusal,"unverified_internal_stream_member"):
                    candidate.verify_internal_streams(seven,package,entries,root,observed)
            self.assertEqual(set(p.name for p in root.iterdir()),{"candidate.exe"})

    def test_candidate_context_bounded_unique_regular_exact_fields_and_identity(self):
        from types import SimpleNamespace
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory).resolve();p=root/"candidate-artifact.json"
            args=SimpleNamespace(candidate="1"*64,run_id="123",run_attempt="1",package_sha256="a"*64,manifest_sha256="b"*64)
            context={"schema":candidate.CONTEXT_SCHEMA,"candidate":args.candidate,"run_id":args.run_id,"run_attempt":args.run_attempt,
                     "native_arch":"x64","manifest_source":"actual_cpack_nsis_preinstaller_stage","package_name":"GitDock-0.1.0-candidate-unsigned-Windows-AMD64.exe",
                     "package_sha256":args.package_sha256,"manifest_sha256":args.manifest_sha256,"independent_archive_inspection_verified":False,**candidate.flags()}
            def write(obj):p.write_text(json.dumps(obj),encoding="utf-8")
            write(context);actual,digest,identity=candidate.load_candidate_context(p,args)
            self.assertEqual(actual,context);self.assertEqual(digest,pilot.hash_file(p));self.assertEqual(candidate.verified_input(p,digest),identity)
            for wrong in ({**context,"extra":"untrusted"},{**context,"run_id":"124"},{**context,"package_sha256":"c"*64},{**context,"release_eligible":True},{**context,"package_name":"../escape.exe"},
                          {k:v for k,v in context.items() if k!="manifest_source"}):
                write(wrong)
                with self.assertRaisesRegex(pilot.Refusal,"download_artifact_context_mismatch"):candidate.load_candidate_context(p,args)
            p.write_text('{"schema":1,"schema":2}',encoding="utf-8")
            with self.assertRaisesRegex(pilot.Refusal,"duplicate_json_key"):candidate.load_candidate_context(p,args)
            p.write_bytes(b"x"*32769)
            with self.assertRaisesRegex(pilot.Refusal,"candidate_context_read_refused"):candidate.load_candidate_context(p,args)
            write(context);alias=root/"alias";os.link(p,alias)
            with self.assertRaises(pilot.Refusal):candidate.load_candidate_context(p,args)
            alias.unlink();actual,digest,identity=candidate.load_candidate_context(p,args)
            new=root/"replacement";new.write_bytes(p.read_bytes());os.replace(new,p)
            self.assertNotEqual(candidate.verified_input(p,digest),identity)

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
