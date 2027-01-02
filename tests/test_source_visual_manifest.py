"""Structural unit tests only; synthetic PNGs here are not runtime screenshots."""
import struct
import json
import sys
import tempfile
import unittest
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
import source_visual_manifest as v
import v3_release_gate as g
import workspace_signature_audit as signature_audit


def png(width=480, height=260):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0)) + chunk(
        b"IDAT", zlib.compress((b"\0" + bytes(width)) * height)) + chunk(b"IEND", b"")


class SourceVisualManifestTest(unittest.TestCase):
    def test_fixture_and_mainwindow_ordinary_definition_signatures(self):
        # Bounded lexical preflight only; native compilation remains mandatory.
        signature_audit.self_test()
        workspace, mainwindow = signature_audit.audit(g.ROOT)
        self.assertGreaterEqual(len(workspace), 500)
        self.assertGreaterEqual(len(mainwindow), 900)
        for helper in ("gd091Input", "gd091Message", "gd091Patch"):
            self.assertEqual(sum(d.signature[0] == helper for d in workspace), 1)
        self.assertEqual(signature_audit.duplicate_signatures(workspace), [])
        self.assertEqual(signature_audit.duplicate_signatures(mainwindow), [])

    def test_bind_real_id_but_never_promote_structural_unit_fixture(self):
        with tempfile.TemporaryDirectory() as name:
            d = Path(name)
            p = d / "GD-044-native--testPrivateSplit--sha256.png"
            p.write_bytes(png())
            out = v.manifest(d, g.BASE, "fixture", "fixture-run", "success")
            self.assertFalse(out["native_installed"])
            self.assertFalse(out["release_eligible"])
            self.assertEqual(len(out["captures"]), 1)
            self.assertEqual(out["captures"][0]["id"], "GD-044")
            self.assertEqual(out["captures"][0]["visual_review"], "pending")
            self.assertEqual(out["captures"][0]["sha256"], g.file_sha(p))
            self.assertEqual(out["captures"][0]["reference_sha256"], g.design(g.ROOT)["GD-044"]["reference_sha256"])

    def test_bind_flow_capture_as_flow_not_page_or_release_acceptance(self):
        with tempfile.TemporaryDirectory() as name:
            d = Path(name)
            p = d / "FLOW-09-sha1-preview--linkedStageFlow09ActualLockSwitchAndStaleAudit--sha1.png"
            p.write_bytes(png())
            result = v.manifest(d, g.BASE, "fixture", "fixture-run", "failure")
            self.assertEqual(result["source_test_status"], "failure")
            self.assertFalse(result["native_installed"])
            self.assertFalse(result["release_eligible"])
            self.assertEqual(result["captures"][0]["reference_kind"], "flow")
            self.assertEqual(result["captures"][0]["id"], "FLOW-09")
            self.assertEqual(result["captures"][0]["reference_sha256"], g.design(g.ROOT)["FLOW-09"]["reference_sha256"])
            p.unlink()
            (d / "FLOW-99--invalid.png").write_bytes(png())
            with self.assertRaises(g.GateError):
                v.manifest(d, g.BASE, "fixture", "fixture-run", "failure")

    def test_coverage_counts_canonical_ids_not_variants_and_flags_identical_pixels(self):
        with tempfile.TemporaryDirectory() as name:
            d = Path(name)
            for image in ("GD-044-native--one--sha1.png", "GD-044-native--one--sha256.png",
                          "GD-045-native--two.png", "FLOW-09-preview--three.png"):
                (d / image).write_bytes(png())
            result = v.manifest(d, g.BASE, "fixture", "fixture-run", "failure")
            coverage = result["source_capture_coverage"]
            self.assertEqual(coverage["page"]["expected"], 235)
            self.assertEqual(coverage["page"]["distinct_captured"], 2)
            self.assertEqual(coverage["page"]["captured_ids"], ["GD-044", "GD-045"])
            self.assertEqual(len(coverage["page"]["missing_ids"]), 233)
            self.assertEqual(coverage["flow"]["expected"], 15)
            self.assertEqual(coverage["flow"]["distinct_captured"], 1)
            self.assertEqual(coverage["identical_pixels_across_ids"][0]["ids"],
                             ["FLOW-09", "GD-044", "GD-045"])
            self.assertFalse(result["release_eligible"])

    @staticmethod
    def scope_fixture(directory, image, kind, surface, logical=(1600,900), pixel=(1600,900)):
        p=directory/image
        p.write_bytes(png(*pixel))
        data={"schema":"gitdock-source-capture-scope-v1","file":p.name,"candidate":g.BASE,
              "runner":"fixture","run_id":"fixture-run","scope":kind,"surface":surface,
              "logical_width":logical[0],"logical_height":logical[1],"pixel_width":pixel[0],"pixel_height":pixel[1],
              "sha256":g.file_sha(p)}
        sidecar=p.with_name(p.name+".scope.json")
        sidecar.write_text(json.dumps(data),encoding="utf-8")
        return p,sidecar,data

    def test_scoped_capture_metadata_is_separate_from_canonical_coverage(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            wide,sidecar,_=self.scope_fixture(d,"GD-095--objectQueryPageActualShellAndSelection--sha1.png","workbench_wide","object_query_page")
            self.scope_fixture(d,"GD-095-narrow-full-page--objectQueryPageActualShellAndSelection--sha1.png","workbench_narrow","object_query_page",(1100,650),(2200,1300))
            self.scope_fixture(d,"GD-095-quick-dialog--objectInspectorNavigatesTreeAndReturns.png","modal_dialog","object_inspector_quick_dialog",(900,550),(900,550))
            # A wide image without trustworthy call-site metadata stays
            # unknown: neither dimensions nor GD label confer workbench scope.
            (d/"GD-095-older--legacyFixture.png").write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            scope=out["source_capture_scope_coverage"]
            self.assertEqual(out["source_capture_coverage"]["page"]["distinct_captured"],1)
            self.assertEqual([scope[k]["captures"] for k in v.SCOPE_KINDS],[1,1,1,0,1])
            self.assertEqual(scope["workbench_both_viewports"]["captured_page_ids"],["GD-095"])
            item=next(x for x in out["captures"] if x["path"]==wide.name)
            self.assertEqual(item["capture_scope"]["sidecar_sha256"],g.file_sha(sidecar))
            self.assertEqual(item["capture_scope"]["sidecar_path"],sidecar.name)
            self.assertTrue(item["capture_scope"]["sidecar_verified"])
            old=next(x for x in out["captures"] if x["test_fixture"]=="GD-095-older--legacyFixture")
            self.assertEqual(old["capture_scope"],{"kind":"unknown","sidecar_verified":False})
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            self.assertEqual(out["source_test_status"],"failure")
            self.assertTrue(all(x["visual_review"]=="pending" for x in out["captures"]))

    def test_batch_workbench_both_formats_and_viewports_remain_source_only(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            for fmt,suffix in (("sha1",""),("sha256","-sha256")):
                for label,kind,dims in (("wide","workbench_wide",(1600,900)),("compact","workbench_narrow",(1100,650))):
                    self.scope_fixture(d,f"GD-020-batch-workbench-{label}{suffix}--batchRepositoryFullWorkbenchActualSelectedRows--{fmt}.png",kind,"batch_repository_page",dims,dims)
            # The previous actual modal stays unclassified, even at a full
            # viewport size, and cannot promote itself into workbench scope.
            old=d/"GD-020--maintenanceAndBatchReadOnlyChecks--sha1.png";old.write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            scope=out["source_capture_scope_coverage"]
            self.assertEqual(scope["workbench_wide"]["captures"],2)
            self.assertEqual(scope["workbench_narrow"]["captures"],2)
            self.assertEqual(scope["workbench_both_viewports"]["captured_page_ids"],["GD-020"])
            self.assertEqual(out["source_capture_coverage"]["page"]["distinct_captured"],1)
            self.assertEqual(next(x for x in out["captures"] if x["path"]==old.name)["capture_scope"]["kind"],"unknown")
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            self.assertTrue(all(x["visual_review"]=="pending" for x in out["captures"]))
            self.scope_fixture(d,old.name,"workbench_wide","batch_repository_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            old.with_name(old.name+".scope.json").unlink();old.unlink()
            path=d/"GD-020-batch-workbench-wide-sha256--batchRepositoryFullWorkbenchActualSelectedRows--sha256.png.scope.json"
            data=json.loads(path.read_text());data["logical_width"]=1100;path.write_text(json.dumps(data))
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
    def test_fetch_workbench_explicit_distinct_page_scopes(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            for gd,surface in (("142","fetch_receive_page"),("144","fetch_server_page")):
                for fmt in ("sha1","sha256"):
                    for variant,kind,size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                        self.scope_fixture(d,f"GD-{gd}-{variant}--selectedLiveRemoteFetchPreviewRequiresSeparateConsentAndRealPack--{fmt}.png",kind,surface,size,size)
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            scope=out["source_capture_scope_coverage"]
            self.assertEqual(scope["workbench_both_viewports"]["captured_page_ids"],["GD-142","GD-144"])
            self.assertEqual(scope["workbench_wide"]["captures"],4)
            self.assertEqual(scope["workbench_narrow"]["captures"],4)
            self.assertFalse(out["release_eligible"])
            p=next(d.glob("GD-144-full-workbench*sha1.png.scope.json"))
            data=json.loads(p.read_text());data["surface"]="fetch_receive_page";p.write_text(json.dumps(data))
            with self.assertRaises(Exception):
                v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_history_and_push_exact_mode_workbench_scopes(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            fixtures=[]
            for gd,surface in (("067","history_branch_comparison_page"),("068","history_cherry_review_page"),("069","history_patch_range_page"),("143","push_send_page"),("145","push_receive_page")):
                push=gd.startswith("14")
                function="pinnedFlow03ActualGeneratedPolicyPreview" if push else "historyComparisonWorkbenchActualScopes"
                for wide,size,kind in ((True,(1600,900),"workbench_wide"),(False,(1100,650),"workbench_narrow")):
                    variant=("actual-workbench-wide" if wide else "actual-workbench-narrow") if push else ("full-workbench" if wide else "narrow-workbench")
                    fixtures.append(self.scope_fixture(d,f"GD-{gd}-{variant}--{function}--sha1.png",kind,surface,size,size))
            legacy=["GD-067-actual-divergent-membership--divergentHistoryMembershipCherryAndRangeActualViews--sha1.png",
                    "GD-143-actual-confirmed-send-changed-target--pinnedFlow03ActualGeneratedPolicyPreview--sha1.png"]
            for file in legacy:(d/file).write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            cover=out["source_capture_scope_coverage"]
            self.assertEqual(cover["workbench_both_viewports"]["captured_page_ids"],["GD-067","GD-068","GD-069","GD-143","GD-145"])
            self.assertEqual(cover["workbench_wide"]["captures"],5)
            self.assertEqual(cover["workbench_narrow"]["captures"],5)
            self.assertEqual(cover["unknown"]["captures"],2)
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            self.assertTrue(all(x["visual_review"]=="pending" for x in out["captures"]))
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","object_query_page"),("logical_width",900),("candidate","f"*64)):
                    with self.subTest(file=p.name,field=field):
                        altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered))
                        with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                        q.write_text(json.dumps(data))
            for file,surface in zip(legacy,("history_branch_comparison_page","push_send_page")):
                _,q,_=self.scope_fixture(d,file,"workbench_wide",surface)
                with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                q.unlink()
            self.scope_fixture(d,"GD-069-full-workbench--historyComparisonWorkbenchActualScopes--sha256.png",
                               "workbench_wide","history_patch_range_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_line_attribution_annotation_workbench_mode_and_viewport_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            fixtures=[]
            for gd,surface in (("061","line_attribution_page"),("062","line_annotation_page")):
                for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                    fixtures.append(self.scope_fixture(d,f"GD-{gd}-{variant}--fixedLineAttributionWorkbenchActualScopes--sha1.png",kind,surface,dims,dims))
            legacy=[("GD-061--immutableBlameOpensOriginCommit--sha1.png","line_attribution_page"),
                    ("GD-062--immutableBlameOpensOriginCommit--sha1.png","line_annotation_page")]
            for file,_ in legacy:(d/file).write_bytes(png(1600,900))
            result=v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            scope=result["source_capture_scope_coverage"]
            self.assertEqual(scope["workbench_both_viewports"]["captured_page_ids"],["GD-061","GD-062"])
            self.assertEqual(scope["workbench_wide"]["captures"],2)
            self.assertEqual(scope["workbench_narrow"]["captures"],2)
            self.assertEqual(scope["unknown"]["captures"],2)
            self.assertFalse(result["native_installed"]);self.assertFalse(result["release_eligible"])
            self.assertTrue(all(x["visual_review"]=="pending" for x in result["captures"]))
            for p,q,data in fixtures:
                wrong_surface="line_annotation_page" if data["surface"]=="line_attribution_page" else "line_attribution_page"
                wrong_width=1100 if data["logical_width"]==1600 else 1600
                for field,value in (("scope","modal_dialog"),("surface",wrong_surface),("logical_width",wrong_width),("candidate","f"*64)):
                    with self.subTest(file=p.name,field=field):
                        altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered))
                        with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                        q.write_text(json.dumps(data))
            for file,surface in legacy:
                _,q,_=self.scope_fixture(d,file,"workbench_wide",surface)
                with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                q.unlink()
            self.scope_fixture(d,"GD-061-full-workbench--fixedLineAttributionWorkbenchActualScopes--sha256.png","workbench_wide","line_attribution_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_storage_private_candidate_workbench_exact_mode_source_and_viewports(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            fixtures=[]
            for gd,surface in (("137","storage_pack_private_candidate_page"),("138","storage_index_private_candidate_page")):
                for variant,kind,size in (("private-preview-workbench-wide","workbench_wide",(1600,900)),("private-preview-workbench-narrow","workbench_narrow",(1100,650))):
                    fixtures.append(self.scope_fixture(d,f"GD-{gd}-{variant}--storagePackWorkbenchActualPrivateFormAndReceipt--sha1.png",kind,surface,size,size))
            legacy=["GD-137-unknown-input-refusal--storagePackUnknownInputStopsEntireRealSelection--sha1.png",
                    "GD-138-checksum-refusal--storageIndexDamagedInputCannotPublish--sha1.png"]
            for file in legacy:(d/file).write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            scope=out["source_capture_scope_coverage"]
            self.assertEqual(scope["workbench_both_viewports"]["captured_page_ids"],["GD-137","GD-138"])
            self.assertEqual(scope["workbench_wide"]["captures"],2)
            self.assertEqual(scope["workbench_narrow"]["captures"],2)
            self.assertEqual(scope["unknown"]["captures"],2)
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            self.assertTrue(all(x["visual_review"]=="pending" for x in out["captures"]))
            for p,q,data in fixtures:
                wrong_surface="storage_index_private_candidate_page" if data["surface"]=="storage_pack_private_candidate_page" else "storage_pack_private_candidate_page"
                for field,value in (("scope","modal_dialog"),("surface",wrong_surface),("logical_width",900),("pixel_height",300),("candidate","f"*64),("run_id","different-run")):
                    with self.subTest(file=p.name,field=field):
                        altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered))
                        with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                        q.write_text(json.dumps(data))
            for file,surface in zip(legacy,("storage_pack_private_candidate_page","storage_index_private_candidate_page")):
                _,q,_=self.scope_fixture(d,file,"workbench_wide",surface)
                with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                q.unlink()
            self.scope_fixture(d,"GD-138-private-preview-workbench-wide--storagePackWorkbenchActualPrivateFormAndReceipt--sha256.png","workbench_wide","storage_index_private_candidate_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_maintenance_exact_dual_format_workbench_scopes(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            fixtures=[]
            for fmt in ("sha1","sha256"):
                for gd,surface in (("132","maintenance_pack_verify_page"),("147","storage_static_info_page")):
                    for variant,scope,size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                        fixtures.append(self.scope_fixture(d,f"GD-{gd}-{variant}-{fmt}--maintenanceWorkbenchActualNativeReadOnly--{fmt}.png",scope,surface,size,size))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            cover=out["source_capture_scope_coverage"]
            self.assertEqual(cover["workbench_both_viewports"]["captured_page_ids"],["GD-132","GD-147"])
            self.assertEqual(cover["workbench_wide"]["captures"],4)
            self.assertEqual(cover["workbench_narrow"]["captures"],4)
            self.assertFalse(out["release_eligible"])
            _,p,original=fixtures[0]
            p.write_text(json.dumps(dict(original,surface="storage_static_info_page")))
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_auth_client_workbench_exact_mode_source_and_viewports(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            fixtures=[]
            for gd,surface in (("149","auth_http_client_page"),("150","auth_restricted_login_client_page")):
                for variant,kind,size in (("client-workbench-wide","workbench_wide",(1600,900)),("client-workbench-narrow","workbench_narrow",(1100,650))):
                    fixtures.append(self.scope_fixture(d,f"GD-{gd}-{variant}--selectedRemoteAuthActualLoopbackRedactedOneShot--sha1.png",kind,surface,size,size))
            legacy=["GD-149-client-only-observation--selectedRemoteAuthActualLoopbackRedactedOneShot--sha1.png",
                    "GD-150-no-login-session--selectedRemoteAuthActualLoopbackRedactedOneShot--sha1.png"]
            for file in legacy:(d/file).write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            scope=out["source_capture_scope_coverage"]
            self.assertEqual(scope["workbench_both_viewports"]["captured_page_ids"],["GD-149","GD-150"])
            self.assertEqual(scope["workbench_wide"]["captures"],2)
            self.assertEqual(scope["workbench_narrow"]["captures"],2)
            self.assertEqual(scope["unknown"]["captures"],2)
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            self.assertTrue(all(x["visual_review"]=="pending" for x in out["captures"]))
            for p,q,data in fixtures:
                wrong_surface="auth_http_client_page" if data["surface"]=="auth_restricted_login_client_page" else "auth_restricted_login_client_page"
                for field,value in (("scope","modal_dialog"),("surface",wrong_surface),("logical_width",900),("pixel_height",300),("candidate","f"*64),("run_id","different-run"),("runner","other")):
                    with self.subTest(file=p.name,field=field):
                        altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered))
                        with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                        q.write_text(json.dumps(data))
            for file,surface in zip(legacy,("auth_http_client_page","auth_restricted_login_client_page")):
                _,q,_=self.scope_fixture(d,file,"workbench_wide",surface)
                with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                q.unlink()
            self.scope_fixture(d,"GD-150-client-workbench-wide--selectedRemoteAuthActualLoopbackRedactedOneShot--sha256.png","workbench_wide","auth_restricted_login_client_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_web_workbench_exact_dual_format_observation_scopes(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            fixtures=[]
            for fmt in ("sha1","sha256"):
                for state in ("missing","configured"):
                    for variant,scope,size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                        fixtures.append(self.scope_fixture(d,f"GD-163-{state}-{variant}-{fmt}--webWorkbenchActualDirectConfigAndScopedRoute--{fmt}.png",scope,"repository_web_view_page",size,size))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            cover=out["source_capture_scope_coverage"]
            self.assertEqual(cover["workbench_both_viewports"]["captured_page_ids"],["GD-163"])
            self.assertEqual(cover["workbench_wide"]["captures"],4)
            self.assertEqual(cover["workbench_narrow"]["captures"],4)
            self.assertFalse(out["release_eligible"])
            _,q,original=fixtures[0];q.write_text(json.dumps(dict(original,surface="object_query_page")))
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_reference_workbench_exact_mode_viewports_and_legacy_refusal(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for gd,surface in (("111","reference_enumeration_page"),("112","reference_lookup_page")):
                for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                    fixtures.append(self.scope_fixture(d,f"GD-{gd}-{variant}--referenceWorkbenchActualMergedAndExactScopes--sha1.png",kind,surface,dims,dims))
            legacy=[("GD-111-exact-long-reference--referenceLookupExactLongSelectionAndScopeRequery--sha1.png","reference_enumeration_page"),
                    ("GD-112-annotated-tag-target--referenceLookupExactLongSelectionAndScopeRequery--sha1.png","reference_lookup_page")]
            for file,_ in legacy:(d/file).write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");cover=out["source_capture_scope_coverage"]
            self.assertEqual(cover["workbench_both_viewports"]["captured_page_ids"],["GD-111","GD-112"])
            self.assertEqual(cover["workbench_wide"]["captures"],2);self.assertEqual(cover["workbench_narrow"]["captures"],2);self.assertEqual(cover["unknown"]["captures"],2)
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                other="reference_lookup_page" if data["surface"]=="reference_enumeration_page" else "reference_enumeration_page"
                for field,value in (("scope","modal_dialog"),("surface",other),("logical_width",900),("candidate","f"*64),("run_id","other")):
                    with self.subTest(file=p.name,field=field):
                        altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered))
                        with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                        q.write_text(json.dumps(data))
            for file,surface in legacy:
                _,q,_=self.scope_fixture(d,file,"workbench_wide",surface)
                with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                q.unlink()
            self.scope_fixture(d,"GD-111-full-workbench--referenceWorkbenchActualMergedAndExactScopes--sha256.png","workbench_wide","reference_enumeration_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_report_workbench_actual_mode_source_and_viewports(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            fixtures=[]
            for gd,mode,surface in (("125","space","maintenance_space_statistics_page"),("135","privacy","maintenance_privacy_candidate_page")):
                for variant,kind,size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
                    fixtures.append(self.scope_fixture(d,f"GD-{gd}-actual-{mode}-workbench-{variant}--reportWorkbenchActualMetricsAndPrivacy--sha1.png",kind,surface,size,size))
            legacy=["GD-125--maintenanceSpaceUnitsPackAndStaleNavigation--sha1.png","GD-135--maintenanceDiagnosticAndIssuePublishNewOnly.png"]
            for file in legacy:(d/file).write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");scope=out["source_capture_scope_coverage"]
            self.assertEqual(scope["workbench_both_viewports"]["captured_page_ids"],["GD-125","GD-135"])
            self.assertEqual([scope[k]["captures"] for k in ("workbench_wide","workbench_narrow","unknown")],[2,2,2])
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            self.assertTrue(all(x["visual_review"]=="pending" for x in out["captures"]))
            for p,q,data in fixtures:
                wrong="maintenance_privacy_candidate_page" if data["surface"]=="maintenance_space_statistics_page" else "maintenance_space_statistics_page"
                for field,value in (("scope","modal_dialog"),("surface",wrong),("logical_width",900),("pixel_height",300),("candidate","f"*64),("run_id","wrong"),("runner","other")):
                    with self.subTest(file=p.name,field=field):
                        altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered))
                        with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                        q.write_text(json.dumps(data))
            for file,surface in zip(legacy,("maintenance_space_statistics_page","maintenance_privacy_candidate_page")):
                _,q,_=self.scope_fixture(d,file,"workbench_wide",surface)
                with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                q.unlink()
            self.scope_fixture(d,"GD-135-actual-privacy-workbench-wide--reportWorkbenchActualMetricsAndPrivacy--sha256.png","workbench_wide","maintenance_privacy_candidate_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")


    def test_w49_exact_scope_union_and_rewrite_metadata_refusal(self):
        # Synthetic binder contract only. Actual native Qt source rows must
        # be executed independently; legacy images cannot satisfy the lane.
        expected={}
        functions=("revisionRangeWorkbenchActualMergePagingAndLateScope","remoteConfigWorkbenchActualPrivateCandidate","rewriteWorkbenchActualSelectedScope")
        for variant,kind,size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
            expected[f"GD-115-merges-{variant}--{functions[0]}--sha1.png"]=(kind,"revision_range_merge_page",size)
            for mode in ("no-range","selected"):
                for fmt in ("sha1","sha256"):
                    expected[f"GD-158-{mode}-{variant}-{fmt}--{functions[2]}--{fmt}.png"]=(kind,"legacy_rewrite_diagnostic_page",size)
        for variant,kind,size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
            for mode,surface in (("push","remote_config_private_push_page"),("remove","remote_config_private_removal_page")):
                expected[f"GD-047-private-{mode}-workbench-{variant}--{functions[1]}--sha1.png"]=(kind,surface,size)
        self.assertEqual(len(expected),14)
        self.assertEqual({k:v.SCOPED_FIXTURES[k] for k in v.SCOPED_FIXTURES if any(f"--{fn}--" in k for fn in functions)},expected)
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for file,(kind,surface,size) in expected.items():
                fixtures.append(self.scope_fixture(d,file,kind,surface,size,size))
            legacy="GD-158--migrationSelectedDiagnosticRoutesActualLocal--GD158-fresh-rebase.png";(d/legacy).write_bytes(png(1600,900))
            result=v.manifest(d,g.BASE,"fixture","fixture-run","failure");cover=result["source_capture_scope_coverage"]
            self.assertEqual(cover["workbench_both_viewports"]["captured_page_ids"],["GD-047","GD-115","GD-158"])
            self.assertEqual([cover[k]["captures"] for k in ("workbench_wide","workbench_narrow","unknown")],[7,7,1]);self.assertFalse(result["release_eligible"])
            for p,q,data in fixtures:
                if not p.name.startswith("GD-158-"):continue
                args=(q,p,data["pixel_width"],data["pixel_height"],data["sha256"],g.BASE,"fixture","fixture-run")
                for field,value in (("scope","modal_dialog"),("surface","object_query_page"),("logical_width",900),("logical_height",300),("pixel_height",300),("candidate","f"*64),("runner","wrong"),("run_id","wrong"),("mode","selected"),("format","sha1")):
                    with self.subTest(file=p.name,field=field):
                        q.write_text(json.dumps(dict(data,**{field:value})))
                        with self.assertRaises(g.GateError):v.capture_scope(*args)
                        q.write_text(json.dumps(data))
            for file in (legacy,f"GD-158-unknown-full-workbench-sha1--{functions[2]}--sha1.png",f"GD-158-selected-full-workbench-sha1--{functions[2]}--sha256.png"):
                p,q,data=self.scope_fixture(d,file,"workbench_wide","legacy_rewrite_diagnostic_page")
                with self.assertRaises(g.GateError):v.capture_scope(q,p,1600,900,data["sha256"],g.BASE,"fixture","fixture-run")
                q.unlink()

    def test_gitk_fixed_file_workbench_exact_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-160-file-history-{variant}--gitkWorkbenchActualFixedFallbackAndCancel--sha1.png",kind,"gitk_fixed_file_history_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-160"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","daemon_local_listener_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-160--gitkWorkbenchActualFixedFallbackAndCancel--sha1.png","workbench_wide","gitk_fixed_file_history_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_askpass_diagnostic_only_modal_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);p,q,data=self.scope_fixture(d,"GD-197-passive-credential-diagnostic--internalAskpassDiagnosticActualCredentialConfigAndAudit--sha1.png","modal_dialog","component_askpass_diagnostic_modal",(1040,610),(1040,610))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");cover=out["source_capture_scope_coverage"];self.assertEqual(cover["modal_dialog"]["captured_page_ids"],["GD-197"]);self.assertEqual(cover["workbench_both_viewports"]["captured_page_ids"],[]);self.assertFalse(out["release_eligible"])
            for field,value in (("scope","workbench_wide"),("surface","arch_dependencies_page"),("candidate","f"*64)):
                q.write_text(json.dumps(dict(data,**{field:value})))
                with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-197--internalAskpassDiagnosticActualCredentialConfigAndAudit--sha1.png","modal_dialog","component_askpass_diagnostic_modal")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_contributor_verified_group_only_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-065-verified-contributor-{variant}--contributorWorkbenchActualFixedRangeAndStaleScope--sha1.png",kind,"contributor_verified_group_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-065"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","arch_dependencies_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            for wrong in ("GD-065-fixed-range-verified-group--contributorFixedRangeIndependentSelectedCount--sha1.png","GD-065-verified-contributor-full-workbench--contributorWorkbenchActualFixedRangeAndStaleScope--sha256.png"):
                p,q,data=self.scope_fixture(d,wrong,"workbench_wide","contributor_verified_group_page")
                with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                q.unlink();p.unlink()

    def test_integrity_dangling_live_only_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-124-dangling-{variant}--integrityWorkbenchActualDanglingAndLateScope--sha1.png",kind,"integrity_dangling_local_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-124"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","checkout_current_state_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-124--maintenanceIntegrityFiltersActualDanglingAndMissing--default.png","workbench_wide","integrity_dangling_local_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_tree_compare_unified_selected_patch_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-108-unified-selected-patch-{variant}--treeCompareWorkbenchActualImmutableDirectionsAndLateScope--sha1.png",kind,"tree_compare_unified_selected_patch_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-108"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","arch_dependencies_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            for wrong in ("GD-108--privateObjectsAndIndexRealDialogs.png","GD-108-unified-selected-patch-full-workbench--treeCompareWorkbenchActualImmutableDirectionsAndLateScope--sha256.png"):
                p,q,data=self.scope_fixture(d,wrong,"workbench_wide","tree_compare_unified_selected_patch_page")
                with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                q.unlink();p.unlink()

    def test_tree_compare_split_wide_exact_scope_only(self):
        image="GD-108-split-selected-patch-full-workbench--treeCompareWorkbenchActualImmutableDirectionsAndLateScope--sha1.png"
        with tempfile.TemporaryDirectory() as name:
            directory=Path(name);p,q,data=self.scope_fixture(directory,image,"workbench_wide","tree_compare_split_selected_patch_page")
            actual=v.manifest(directory,g.BASE,"fixture","fixture-run","failure");self.assertFalse(actual["release_eligible"])
            self.assertEqual(len(actual["captures"]),1);capture=actual["captures"][0]
            self.assertEqual(capture["path"],image);self.assertEqual(capture["capture_scope"]["kind"],"workbench_wide")
            self.assertEqual(capture["capture_scope"]["surface"],"tree_compare_split_selected_patch_page");self.assertTrue(capture["capture_scope"]["sidecar_verified"])
            self.assertEqual(actual["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],[])
            for field,value in (("scope","workbench_narrow"),("surface","tree_compare_unified_selected_patch_page"),("logical_width",1100),("logical_height",650),("candidate","f"*64)):
                q.write_text(json.dumps(dict(data,**{field:value})))
                with self.assertRaises(g.GateError):v.manifest(directory,g.BASE,"fixture","fixture-run","failure")
                q.write_text(json.dumps(data))
            # Only the exact authenticated filename is eligible; an unknown
            # screenshot without a sidecar cannot be upgraded by dimensions.
            q.unlink()
            actual=v.manifest(directory,g.BASE,"fixture","fixture-run","failure");self.assertEqual(actual["captures"][0]["capture_scope"]["kind"],"unknown")
            p.unlink()
            for wrong in (image.replace("full-workbench","narrow-workbench"),image.replace("--sha1.png","--sha256.png"),image.replace("treeCompareWorkbenchActualImmutableDirectionsAndLateScope","foreignFixture")):
                p,q,_=self.scope_fixture(directory,wrong,"workbench_wide","tree_compare_split_selected_patch_page")
                with self.assertRaises(g.GateError):v.manifest(directory,g.BASE,"fixture","fixture-run","failure")
                q.unlink();p.unlink()

    def test_verified_pack_index_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-133-verified-index-{variant}--packIndexWorkbenchActualPairsAndLateScope--sha1.png",kind,"verified_pack_index_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-133"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","arch_dependencies_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-133--maintenanceIndexReadsVerifiedRowsAndObjectDetail--sha1.png","workbench_wide","verified_pack_index_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_legacy_http_push_masked_policy_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-170-masked-policy-{variant}--legacyHttpPushWorkbenchActualSelectedPolicyAndPassiveAudit--sha1.png",kind,"legacy_http_push_masked_policy_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-170"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-170-masked-policy-full-workbench--legacyHttpPushWorkbenchActualSelectedPolicyAndPassiveAudit--sha256.png","workbench_wide","legacy_http_push_masked_policy_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_legacy_http_fetch_masked_policy_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-169-masked-policy-{variant}--legacyHttpFetchWorkbenchActualSelectedPolicyAndFetchRoute--sha1.png",kind,"legacy_http_fetch_masked_policy_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-169"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-169-masked-policy-full-workbench--legacyHttpFetchWorkbenchActualSelectedPolicyAndFetchRoute--sha256.png","workbench_wide","legacy_http_fetch_masked_policy_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_https_remote_masked_policy_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-172-masked-policy-{variant}--httpsRemoteWorkbenchActualSelectedPolicyAndRefsRoute--sha1.png",kind,"https_remote_masked_policy_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-172"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-172-masked-policy-full-workbench--httpsRemoteWorkbenchActualSelectedPolicyAndRefsRoute--sha256.png","workbench_wide","https_remote_masked_policy_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_ftps_remote_masked_policy_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-174-masked-policy-{variant}--ftpsRemoteWorkbenchActualSelectedPolicyAndConfigRoute--sha1.png",kind,"ftps_remote_masked_policy_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-174"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-174-masked-policy-full-workbench--ftpsRemoteWorkbenchActualSelectedPolicyAndConfigRoute--sha256.png","workbench_wide","ftps_remote_masked_policy_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_mail_parse_collision_preflight_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-091-selected-collision-{variant}--mailParseWorkbenchActualCollisionPreflight--sha1.png",kind,"mail_parse_collision_preflight_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-091"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-091-selected-collision-full-workbench--mailParseWorkbenchActualCollisionPreflight--sha256.png","workbench_wide","mail_parse_collision_preflight_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_index_export_pinned_collision_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-099-private-index-collision-{variant}--indexExportWorkbenchActualPinnedCollision--sha1.png",kind,"index_export_pinned_collision_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-099"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-099-private-index-collision-full-workbench--indexExportWorkbenchActualPinnedCollision--sha256.png","workbench_wide","index_export_pinned_collision_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_extract_private_collision_preserved_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-105-private-collision-{variant}--extractWorkbenchActualCollisionAlternate--sha1.png",kind,"extract_private_collision_preserved_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-105"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-105-private-collision-full-workbench--extractWorkbenchActualCollisionAlternate--sha256.png","workbench_wide","extract_private_collision_preserved_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_trailer_selected_ordered_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-093-selected-trailers-{variant}--trailerWorkbenchActualLateFileSelection--sha1.png",kind,"trailer_selected_ordered_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-093"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-093-selected-trailers-full-workbench--trailerWorkbenchActualLateFileSelection--sha256.png","workbench_wide","trailer_selected_ordered_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_stripspace_normalized_retained_comments_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-094-normalized-retained-comments-{variant}--stripspaceWorkbenchActualRuleInputCancellation--sha1.png",kind,"stripspace_normalized_retained_comments_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-094"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-094-normalized-retained-comments-full-workbench--stripspaceWorkbenchActualRuleInputCancellation--sha256.png","workbench_wide","stripspace_normalized_retained_comments_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_hook_review_selected_fresh_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-167-selected-hook-fresh-{variant}--hookReviewWorkbenchActualSelectedConsentAndLateScope--sha1.png",kind,"hook_review_selected_fresh_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-167"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-167-selected-hook-fresh-full-workbench--hookReviewWorkbenchActualSelectedConsentAndLateScope--sha256.png","workbench_wide","hook_review_selected_fresh_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_stable_selected_patch_pair_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-087-selected-file-equivalent-{variant}--patchFileCompareWorkbenchActualEquivalentPair--sha1.png",kind,"stable_selected_patch_pair_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-087"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-087-selected-file-equivalent-full-workbench--patchFileCompareWorkbenchActualEquivalentPair--sha256.png","workbench_wide","stable_selected_patch_pair_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_patch_stable_equivalence_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-087-stable-equivalent-{variant}--patchStableWorkbenchActualEquivalentAndLateScope--sha1.png",kind,"stable_patch_equivalence_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-087"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-087-stable-equivalent-full-workbench--patchStableWorkbenchActualEquivalentAndLateScope--sha256.png","workbench_wide","stable_patch_equivalence_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_mailmap_fixed_mapped_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-083-fixed-mapped-{variant}--mailmapWorkbenchActualFixedIdentityAndLateScope--sha1.png",kind,"mailmap_fixed_mapped_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-083"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-083-fixed-mapped-full-workbench--mailmapWorkbenchActualFixedIdentityAndLateScope--sha256.png","workbench_wide","mailmap_fixed_mapped_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_repository_structure_selected_linked_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,scope,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-013-selected-linked-{variant}--repositoryStructureWorkbenchActualSelectedAndLateScope--sha1.png",scope,"repository_structure_selected_linked_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-013"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","registered_worktree_selected_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-013-selected-linked-full-workbench--repositoryStructureWorkbenchActualSelectedAndLateScope--sha256.png","workbench_wide","repository_structure_selected_linked_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_registered_worktree_selected_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-052-registered-selected-{variant}--registeredWorktreeWorkbenchActualSelectedAndLateScope--sha1.png",kind,"registered_worktree_selected_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-052"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-052-registered-selected-full-workbench--registeredWorktreeWorkbenchActualSelectedAndLateScope--sha256.png","workbench_wide","registered_worktree_selected_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_passive_component_distinct_catalog_scopes(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for page,test,surface in (("GD-194","archiveWriterWorkbenchActualPassiveAudit","archive_writer_passive_catalog_page"),("GD-198","graphicalPromptWorkbenchActualPassiveAudit","graphical_prompt_passive_catalog_page")):
                for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                    fixtures.append(self.scope_fixture(d,f"{page}-passive-catalog-{variant}--{test}--sha1.png",kind,surface,dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-194","GD-198"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                other="graphical_prompt_passive_catalog_page" if data["surface"]=="archive_writer_passive_catalog_page" else "archive_writer_passive_catalog_page"
                for field,value in (("scope","modal_dialog"),("surface",other),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-198-passive-catalog-full-workbench--graphicalPromptWorkbenchActualPassiveAudit--sha256.png","workbench_wide","graphical_prompt_passive_catalog_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_submodule_component_selected_pointer_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-195-selected-pointer-{variant}--submoduleComponentWorkbenchActualSelectedAndPassiveAudit--sha1.png",kind,"submodule_component_selected_pointer_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-195"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-195-selected-pointer-full-workbench--submoduleComponentWorkbenchActualSelectedAndPassiveAudit--sha256.png","workbench_wide","submodule_component_selected_pointer_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_graph_top_verified_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-129-top-verified-{variant}--graphVerifyWorkbenchActualMissingTopAndLateScope--sha1.png",kind,"graph_top_verified_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-129"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-129-top-verified-full-workbench--graphVerifyWorkbenchActualMissingTopAndLateScope--sha256.png","workbench_wide","graph_top_verified_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_midx_selected_library_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-130-selected-library-{variant}--midxVerifyWorkbenchActualLibrarySwitchAndLateScope--sha1.png",kind,"midx_selected_library_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-130"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-130-selected-library-full-workbench--midxVerifyWorkbenchActualLibrarySwitchAndLateScope--sha256.png","workbench_wide","midx_selected_library_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_write_occupancy_current_absent_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-233-fresh-absent-{variant}--writeOccupancyWorkbenchActualRepositorySwitchAndLateScope--sha1.png",kind,"write_occupancy_current_absent_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-233"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-233-fresh-absent-full-workbench--writeOccupancyWorkbenchActualRepositorySwitchAndLateScope--sha256.png","workbench_wide","write_occupancy_current_absent_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_archive_stored_local_source_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-121-stored-local-source-{variant}--archiveSourceWorkbenchActualStoredAndLateScope--sha1.png",kind,"archive_stored_local_source_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-121"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-121-stored-local-source-full-workbench--archiveSourceWorkbenchActualStoredAndLateScope--sha256.png","workbench_wide","archive_stored_local_source_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_commit_signature_unverified_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-080-unverified-metadata-{variant}--commitSignatureWorkbenchActualMetadataAndLateScope--sha1.png",kind,"commit_signature_unverified_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-080"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","checkout_current_state_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-080-unverified-metadata-full-workbench--commitSignatureWorkbenchActualMetadataAndLateScope--sha256.png","workbench_wide","commit_signature_unverified_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_stream_target_nonempty_refusal_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-141-nonempty-target-{variant}--streamTargetWorkbenchActualRefusalAndStaleChoice--sha1.png",kind,"stream_target_nonempty_refusal_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-141"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","cvs_export_local_preflight_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-141-nonempty-target-full-workbench--streamTargetWorkbenchActualRefusalAndStaleChoice--sha256.png","workbench_wide","stream_target_nonempty_refusal_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_cvs_export_local_preflight_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-156-local-preflight-{variant}--cvsExportWorkbenchActualDiffAndLateTarget--sha1.png",kind,"cvs_export_local_preflight_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-156"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","checkout_current_state_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-156-local-preflight-full-workbench--cvsExportWorkbenchActualDiffAndLateTarget--sha256.png","workbench_wide","cvs_export_local_preflight_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_bisect_private_ambiguous_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-064-private-ambiguous-{variant}--bisectWorkbenchActualPrivateJudgmentsAndResume--sha1.png",kind,"bisect_private_ambiguous_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-064"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","checkout_current_state_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-064-private-ambiguous-full-workbench--bisectWorkbenchActualPrivateJudgmentsAndResume--sha256.png","workbench_wide","bisect_private_ambiguous_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_init_compat_path_handoff_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-188-path-handoff-{variant}--initCompatWorkbenchActualCatalogAndPassiveHandoff--sha1.png",kind,"init_compat_path_handoff_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-188"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","script_locale_source_fallback_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-188-path-handoff-full-workbench--initCompatWorkbenchActualCatalogAndPassiveHandoff--sha256.png","workbench_wide","init_compat_path_handoff_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_script_locale_source_fallback_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-199-source-fallback-{variant}--scriptLocaleWorkbenchActualFallbackAndPassiveAudit--sha1.png",kind,"script_locale_source_fallback_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-199"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","checkout_current_state_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-199-source-fallback-full-workbench--scriptLocaleWorkbenchActualFallbackAndPassiveAudit--sha256.png","workbench_wide","script_locale_source_fallback_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_checkout_current_state_only_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-193-current-state-{variant}--checkoutStateWorkbenchActualCurrentOnly--sha1.png",kind,"checkout_current_state_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-193"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","arch_dependencies_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-193--checkoutStateWorkbenchActualCurrentOnly--sha1.png","workbench_wide","checkout_current_state_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_live_ignore_fresh_selected_path_exact_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,scope,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-033-selected-b-{variant}--liveIgnoreWorkbenchActualLatePathSelection--sha1.png",scope,"live_ignore_selected_current_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");coverage=out["source_capture_scope_coverage"];self.assertEqual(coverage["workbench_both_viewports"]["captured_page_ids"],["GD-033"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","lfs_pointer_selected_fresh_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-033-selected-a-full-workbench--liveIgnoreWorkbenchActualLatePathSelection--sha1.png","workbench_wide","live_ignore_selected_current_page",(1600,900),(1600,900))
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_tag_management_fresh_selected_tag_exact_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,scope,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-039-selected-b-{variant}--tagManagementActualLateSelectedTag--sha1.png",scope,"tag_management_selected_fresh_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");coverage=out["source_capture_scope_coverage"];self.assertEqual(coverage["workbench_both_viewports"]["captured_page_ids"],["GD-039"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","lfs_pointer_selected_fresh_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-039-selected-a-full-workbench--tagManagementActualLateSelectedTag--sha1.png","workbench_wide","tag_management_selected_fresh_page",(1600,900),(1600,900))
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_live_refs_controlled_cancel_fresh_exact_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,scope,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-051-controlled-cancel-fresh-b-{variant}--liveRefsWorkbenchActualCanceledReadAndFreshReceiver--sha1.png",scope,"live_refs_controlled_cancel_fresh_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-051"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","live_refs_controlled_observed_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-051-controlled-cancel-fresh-a-full-workbench--liveRefsWorkbenchActualCanceledReadAndFreshReceiver--sha1.png","workbench_wide","live_refs_controlled_cancel_fresh_page",(1600,900),(1600,900))
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_lfs_pointer_fresh_selected_object_exact_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,scope,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-057-selected-b-{variant}--lfsPointerActualLateSelectedObject--sha1.png",scope,"lfs_pointer_selected_fresh_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");coverage=out["source_capture_scope_coverage"];self.assertEqual(coverage["workbench_both_viewports"]["captured_page_ids"],["GD-057"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","missing_objects_local_rescan_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-057-selected-a-full-workbench--lfsPointerActualLateSelectedObject--sha1.png","workbench_wide","lfs_pointer_selected_fresh_page",(1600,900),(1600,900))
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_missing_objects_local_rescan_exact_workbench_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,scope,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-056-remaining-local-{variant}--missingObjectsActualLocalRescanAndLateSelection--sha1.png",scope,"missing_objects_local_rescan_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");coverage=out["source_capture_scope_coverage"];self.assertEqual(coverage["workbench_both_viewports"]["captured_page_ids"],["GD-056"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","extract_private_collision_preserved_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-056-remaining-local-full-workbench--missingObjectsActualLocalRescanAndLateSelection--sha256.png","workbench_wide","missing_objects_local_rescan_page",(1600,900),(1600,900))
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_snapshot_zip_collision_and_alternate_modal_only(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,surface in (("selected-existing-zip-collision","snapshot_zip_selected_collision_modal"),("selected-alternate-zip-no-publication","snapshot_zip_alternate_no_publication_modal")):
                fixtures.append(self.scope_fixture(d,f"GD-059-{variant}--snapshotZipSelectedCollisionAndCancel--sha1.png","modal_dialog",surface,(850,480),(850,480)))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");coverage=out["source_capture_scope_coverage"];self.assertEqual(coverage["modal_dialog"]["captured_page_ids"],["GD-059"]);self.assertEqual(coverage["workbench_both_viewports"]["captured_page_ids"],[]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                other="snapshot_zip_alternate_no_publication_modal" if data["surface"]=="snapshot_zip_selected_collision_modal" else "snapshot_zip_selected_collision_modal"
                for field,value in (("scope","workbench_wide"),("surface",other),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-059-selected-existing-zip-collision--snapshotZipSelectedCollisionAndCancel--sha256.png","modal_dialog","snapshot_zip_selected_collision_modal")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_binary_conflict_private_stage_export_modal_only(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for stage in (2,3):
                fixtures.append(self.scope_fixture(d,f"GD-205-private-stage-{stage}-export--binaryStagePrivateExportActualBothSidesAndStale--sha1.png","modal_dialog",f"binary_stage{stage}_private_export_modal",(890,520),(890,520)))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");coverage=out["source_capture_scope_coverage"];self.assertEqual(coverage["modal_dialog"]["captured_page_ids"],["GD-205"]);self.assertEqual(coverage["workbench_both_viewports"]["captured_page_ids"],[]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                other="binary_stage3_private_export_modal" if data["surface"]=="binary_stage2_private_export_modal" else "binary_stage2_private_export_modal"
                for field,value in (("scope","workbench_wide"),("surface",other),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-205-private-stage-1-export--binaryStagePrivateExportActualBothSidesAndStale--sha1.png","modal_dialog","binary_stage2_private_export_modal")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_arch_dependencies_workbench_exact_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-154-dependencies-{variant}--archWorkbenchActualMaskedSourceAndLateScope--sha1.png",kind,"arch_dependencies_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-154"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","daemon_unconfigured_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-154--archWorkbenchActualMaskedSourceAndLateScope--sha1.png","workbench_wide","arch_dependencies_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_daemon_workbench_exact_local_modes(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for mode,surface in (("unconfigured","daemon_unconfigured_page"),("listener","daemon_local_listener_page")):
                for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                    fixtures.append(self.scope_fixture(d,f"GD-148-{mode}-{variant}--daemonWorkbenchActualLocalListenerUnknownAndLateScope--sha1.png",kind,surface,dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-148"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                other="daemon_local_listener_page" if data["surface"]=="daemon_unconfigured_page" else "daemon_unconfigured_page"
                for field,value in (("scope","modal_dialog"),("surface",other),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-148--daemonWorkbenchActualLocalListenerUnknownAndLateScope--sha1.png","workbench_wide","daemon_local_listener_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_url_local_parse_workbench_exact_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-119-remote-{variant}--urlWorkbenchActualMaskedHostAndLateScope--sha1.png",kind,"url_local_parse_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-119"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","revision_format_records_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-119--urlWorkbenchActualMaskedHostAndLateScope--sha1.png","workbench_wide","url_local_parse_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_revision_format_records_workbench_exact_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-117-records-{variant}--revisionFormatWorkbenchActualRecordsAndLateScope--sha1.png",kind,"revision_format_records_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-117"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","revision_resolve_parent_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-117--revisionFormatWorkbenchActualRecordsAndLateScope--sha1.png","workbench_wide","revision_format_records_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_revision_resolve_parent_workbench_exact_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-116-parent-{variant}--revisionResolveWorkbenchActualParentAmbiguityAndLateScope--sha1.png",kind,"revision_resolve_parent_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-116"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","revision_range_merge_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-116--revisionResolveWorkbenchActualParentAmbiguityAndLateScope--sha1.png","workbench_wide","revision_resolve_parent_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_revision_range_merge_workbench_exact_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-115-merges-{variant}--revisionRangeWorkbenchActualMergePagingAndLateScope--sha1.png",kind,"revision_range_merge_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-115"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","ref_update_readonly_review_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-115--revisionRangeWorkbenchActualMergePagingAndLateScope--sha1.png","workbench_wide","revision_range_merge_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_ref_update_readonly_workbench_exact_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-113-review-{variant}--refUpdateWorkbenchActualConditionsAndLateScope--sha1.png",kind,"ref_update_readonly_review_page",dims,dims))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");self.assertEqual(out["source_capture_scope_coverage"]["workbench_both_viewports"]["captured_page_ids"],["GD-113"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","symbolic_head_page"),("logical_width",900),("candidate","f"*64)):
                    q.write_text(json.dumps(dict(data,**{field:value})))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,"GD-113--refUpdateWorkbenchActualConditionsAndLateScope--sha1.png","workbench_wide","ref_update_readonly_review_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_symbolic_workbench_exact_head_detached_modes_and_viewports(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for state,surface,fixture in (("head","symbolic_head_page","symbolicWorkbenchActualChainAndLateScope"),("detached","symbolic_detached_page","symbolicWorkbenchActualDetachedHead")):
                for variant,kind,dims in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                    fixtures.append(self.scope_fixture(d,f"GD-114-{state}-{variant}--{fixture}--sha1.png",kind,surface,dims,dims))
            legacy="GD-114--symbolicEditableSelectionRejectsAuthenticOldHead--sha1-resolved.png";(d/legacy).write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");cover=out["source_capture_scope_coverage"]
            self.assertEqual(cover["workbench_both_viewports"]["captured_page_ids"],["GD-114"]);self.assertEqual(cover["workbench_wide"]["captures"],2);self.assertEqual(cover["workbench_narrow"]["captures"],2);self.assertEqual(cover["unknown"]["captures"],1)
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                other="symbolic_detached_page" if data["surface"]=="symbolic_head_page" else "symbolic_head_page"
                for field,value in (("scope","modal_dialog"),("surface",other),("logical_width",900),("candidate","f"*64),("run_id","other")):
                    with self.subTest(file=p.name,field=field):
                        altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered))
                        with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                        q.write_text(json.dumps(data))
            self.scope_fixture(d,legacy,"workbench_wide","symbolic_head_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")


    def test_replacement_private_plan_receipt_exact_source_scopes(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for mode,surface in (("plan","replacement_private_plan_page"),("receipt","replacement_private_receipt_page")):
                for variant,kind,size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
                    fixtures.append(self.scope_fixture(d,f"GD-046-private-{mode}-workbench-{variant}--replacementWorkbenchActualOneShot--sha1.png",kind,surface,size,size))
            legacy=["GD-046-actual-private-one-shot-confirm--replacementPrivateRapidConfirmationActual--sha1.png","GD-046-actual-private-one-shot-receipt--replacementPrivateRapidConfirmationActual--sha1.png"]
            for file in legacy:(d/file).write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");scope=out["source_capture_scope_coverage"]
            self.assertEqual(scope["workbench_both_viewports"]["captured_page_ids"],["GD-046"])
            self.assertEqual([scope[k]["captures"] for k in ("workbench_wide","workbench_narrow","unknown")],[2,2,2])
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            self.assertTrue(all(x["visual_review"]=="pending" for x in out["captures"]))
            for p,q,data in fixtures:
                wrong="replacement_private_receipt_page" if data["surface"]=="replacement_private_plan_page" else "replacement_private_plan_page"
                for field,value in (("scope","modal_dialog"),("surface",wrong),("logical_width",900),("pixel_height",300),("candidate","f"*64),("run_id","wrong"),("runner","other")):
                    with self.subTest(file=p.name,field=field):
                        altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered))
                        with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                        q.write_text(json.dumps(data))
            for file,surface in zip(legacy,("replacement_private_plan_page","replacement_private_receipt_page")):
                _,q,_=self.scope_fixture(d,file,"workbench_wide",surface)
                with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                q.unlink()
            self.scope_fixture(d,"GD-046-private-receipt-workbench-wide--replacementWorkbenchActualOneShot--sha256.png","workbench_wide","replacement_private_receipt_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")


    def test_remote_config_private_candidate_exact_source_scopes(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for mode,surface in (("push","remote_config_private_push_page"),("remove","remote_config_private_removal_page")):
                for variant,kind,size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
                    fixtures.append(self.scope_fixture(d,f"GD-047-private-{mode}-workbench-{variant}--remoteConfigWorkbenchActualPrivateCandidate--sha1.png",kind,surface,size,size))
            legacy=["GD-047-actual-private-push-address-candidate--remoteEndpointDraftUsesSelectedRemoteAndMasksAddress.png","GD-047-actual-private-remove-candidate--remoteEndpointDraftUsesSelectedRemoteAndMasksAddress.png"]
            for file in legacy:(d/file).write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");scope=out["source_capture_scope_coverage"]
            self.assertEqual(scope["workbench_both_viewports"]["captured_page_ids"],["GD-047"])
            self.assertEqual([scope[k]["captures"] for k in ("workbench_wide","workbench_narrow","unknown")],[2,2,2])
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            self.assertTrue(all(x["visual_review"]=="pending" for x in out["captures"]))
            for p,q,data in fixtures:
                wrong="remote_config_private_removal_page" if data["surface"]=="remote_config_private_push_page" else "remote_config_private_push_page"
                for field,value in (("scope","modal_dialog"),("surface",wrong),("logical_width",900),("pixel_height",300),("candidate","f"*64),("run_id","wrong"),("runner","other")):
                    with self.subTest(file=p.name,field=field):
                        altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered))
                        with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                        q.write_text(json.dumps(data))
            for file,surface in zip(legacy,("remote_config_private_push_page","remote_config_private_removal_page")):
                _,q,_=self.scope_fixture(d,file,"workbench_wide",surface)
                with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                q.unlink()
            self.scope_fixture(d,"GD-047-private-remove-workbench-wide--remoteConfigWorkbenchActualPrivateCandidate--sha256.png","workbench_wide","remote_config_private_removal_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")


    def test_pull_local_divergence_exact_source_scopes(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-049-local-divergence-workbench-{variant}--pullReviewWorkbenchActualDivergence--sha1.png",kind,"pull_local_divergence_page",size,size))
            legacy="GD-049-local-tracking--remoteReviewActualLocalTrackingSnapshot.png";(d/legacy).write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");scope=out["source_capture_scope_coverage"]
            self.assertEqual(scope["workbench_both_viewports"]["captured_page_ids"],["GD-049"])
            self.assertEqual([scope[k]["captures"] for k in ("workbench_wide","workbench_narrow","unknown")],[1,1,1])
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","fetch_local_tracking_initial_page"),("logical_width",900),("pixel_height",300),("candidate","f"*64),("run_id","wrong"),("runner","other")):
                    altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,legacy,"workbench_wide","pull_local_divergence_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_unborn_abandoned_reopened_exact_source_scopes(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for variant,kind,size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
                fixtures.append(self.scope_fixture(d,f"GD-217-abandoned-reopened-workbench-{variant}--unbornGuideAbandonDraftAndNewSession--sha1.png",kind,"unborn_abandoned_reopened_page",size,size))
            legacy="GD-217-actual-unborn-guide-sha1--actualUnbornHistoryEntersGuideAndRefreshesExternalFirstCommit--sha1.png";(d/legacy).write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");scope=out["source_capture_scope_coverage"]
            self.assertEqual(scope["workbench_both_viewports"]["captured_page_ids"],["GD-217"])
            self.assertEqual([scope[k]["captures"] for k in ("workbench_wide","workbench_narrow","unknown")],[1,1,1])
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            for p,q,data in fixtures:
                for field,value in (("scope","modal_dialog"),("surface","fetch_local_tracking_initial_page"),("logical_width",900),("pixel_height",300),("candidate","f"*64),("run_id","wrong"),("runner","other")):
                    altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered))
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                    q.write_text(json.dumps(data))
            self.scope_fixture(d,legacy,"workbench_wide","unborn_abandoned_reopened_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_fetch_local_tracking_exact_source_scopes(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for mode,surface in (("initial","fetch_local_tracking_initial_page"),("changed","fetch_local_tracking_changed_page")):
                for variant,kind,size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
                    fixtures.append(self.scope_fixture(d,f"GD-048-local-{mode}-workbench-{variant}--fetchReviewWorkbenchActualLocalRecheck--sha1.png",kind,surface,size,size))
            legacy=["GD-048-actual-local-tracking--remoteReviewActualLocalTrackingSnapshot.png","GD-048-actual-local-recheck--remoteReviewActualLocalTrackingSnapshot.png"]
            for file in legacy:(d/file).write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");scope=out["source_capture_scope_coverage"]
            self.assertEqual(scope["workbench_both_viewports"]["captured_page_ids"],["GD-048"])
            self.assertEqual([scope[k]["captures"] for k in ("workbench_wide","workbench_narrow","unknown")],[2,2,2])
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            self.assertTrue(all(x["visual_review"]=="pending" for x in out["captures"]))
            for p,q,data in fixtures:
                wrong="fetch_local_tracking_changed_page" if data["surface"]=="fetch_local_tracking_initial_page" else "fetch_local_tracking_initial_page"
                for field,value in (("scope","modal_dialog"),("surface",wrong),("logical_width",900),("pixel_height",300),("candidate","f"*64),("run_id","wrong"),("runner","other")):
                    with self.subTest(file=p.name,field=field):
                        altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered))
                        with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                        q.write_text(json.dumps(data))
            for file,surface in zip(legacy,("fetch_local_tracking_initial_page","fetch_local_tracking_changed_page")):
                _,q,_=self.scope_fixture(d,file,"workbench_wide",surface)
                with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                q.unlink()
            self.scope_fixture(d,"GD-048-local-changed-workbench-wide--fetchReviewWorkbenchActualLocalRecheck--sha256.png","workbench_wide","fetch_local_tracking_changed_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")


    def test_cvs_local_mapping_locked_exact_source_scopes(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for mode,surface in (("mapping","cvs_local_mapping_page"),("locked","cvs_local_config_unknown_page")):
                for variant,kind,size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
                    fixtures.append(self.scope_fixture(d,f"GD-157-local-{mode}-workbench-{variant}--cvsWorkbenchActualMappingLockedAndAudit--sha1.png",kind,surface,size,size))
            legacy=["GD-157-actual-local-mapping--migrationCapabilitiesPreserveContext.png","GD-157-actual-local-locked--migrationCapabilitiesPreserveContext.png"]
            for file in legacy:(d/file).write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");scope=out["source_capture_scope_coverage"]
            self.assertEqual(scope["workbench_both_viewports"]["captured_page_ids"],["GD-157"])
            self.assertEqual([scope[k]["captures"] for k in ("workbench_wide","workbench_narrow","unknown")],[2,2,2])
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            self.assertTrue(all(x["visual_review"]=="pending" for x in out["captures"]))
            for p,q,data in fixtures:
                wrong="cvs_local_config_unknown_page" if data["surface"]=="cvs_local_mapping_page" else "cvs_local_mapping_page"
                for field,value in (("scope","modal_dialog"),("surface",wrong),("logical_width",900),("pixel_height",300),("candidate","f"*64),("run_id","wrong"),("runner","other")):
                    with self.subTest(file=p.name,field=field):
                        altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered))
                        with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                        q.write_text(json.dumps(data))
            for file,surface in zip(legacy,("cvs_local_mapping_page","cvs_local_config_unknown_page")):
                _,q,_=self.scope_fixture(d,file,"workbench_wide",surface)
                with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                q.unlink()
            self.scope_fixture(d,"GD-157-local-locked-workbench-wide--cvsWorkbenchActualMappingLockedAndAudit--sha256.png","workbench_wide","cvs_local_config_unknown_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")


    def test_live_refs_controlled_exact_source_scopes(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name);fixtures=[]
            for mode,surface in (("empty","live_refs_controlled_empty_page"),("observed","live_refs_controlled_observed_page")):
                for variant,kind,size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
                    fixtures.append(self.scope_fixture(d,f"GD-051-controlled-{mode}-workbench-{variant}--liveRefsWorkbenchActualReceiverConsent--sha1.png",kind,surface,size,size))
            legacy=["GD-051-actual-local-read--selectedLiveRemoteRequiresExplicitConsentAndReadsGeneratedReceiver.png","GD-051-actual-local-recheck--selectedLiveRemoteRequiresExplicitConsentAndReadsGeneratedReceiver.png"]
            for file in legacy:(d/file).write_bytes(png(1600,900))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure");scope=out["source_capture_scope_coverage"]
            self.assertEqual(scope["workbench_both_viewports"]["captured_page_ids"],["GD-051"])
            self.assertEqual([scope[k]["captures"] for k in ("workbench_wide","workbench_narrow","unknown")],[2,2,2])
            self.assertFalse(out["native_installed"]);self.assertFalse(out["release_eligible"])
            self.assertTrue(all(x["visual_review"]=="pending" for x in out["captures"]))
            for p,q,data in fixtures:
                wrong="live_refs_controlled_observed_page" if data["surface"]=="live_refs_controlled_empty_page" else "live_refs_controlled_empty_page"
                for field,value in (("scope","modal_dialog"),("surface",wrong),("logical_width",900),("pixel_height",300),("candidate","f"*64),("run_id","wrong"),("runner","other")):
                    with self.subTest(file=p.name,field=field):
                        altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered))
                        with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                        q.write_text(json.dumps(data))
            for file,surface in zip(legacy,("live_refs_controlled_empty_page","live_refs_controlled_observed_page")):
                _,q,_=self.scope_fixture(d,file,"workbench_wide",surface)
                with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
                q.unlink()
            self.scope_fixture(d,"GD-051-controlled-observed-workbench-wide--liveRefsWorkbenchActualReceiverConsent--sha256.png","workbench_wide","live_refs_controlled_observed_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")


    def test_local_preview_workbench_exact_dual_format_observation_scopes(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            fixtures=[]
            for fmt in ("sha1","sha256"):
                for state in ("occupied","available"):
                    for variant,scope,size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
                        fixtures.append(self.scope_fixture(d,f"GD-162-{state}-{variant}-{fmt}--localPreviewWorkbenchActualPortScopes--{fmt}.png",scope,"local_preview_preflight_page",size,size))
            out=v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            cover=out["source_capture_scope_coverage"]
            self.assertEqual(cover["workbench_both_viewports"]["captured_page_ids"],["GD-162"])
            self.assertEqual(cover["workbench_wide"]["captures"],4)
            self.assertEqual(cover["workbench_narrow"]["captures"],4)
            self.assertFalse(out["release_eligible"])
            _,q,original=fixtures[0];q.write_text(json.dumps(dict(original,surface="repository_web_view_page")))
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_refuse_scope_mismatch_wrong_context_or_unrecognized_fixture(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            p,q,data=self.scope_fixture(d,"GD-095--objectQueryPageActualShellAndSelection--sha1.png","workbench_wide","object_query_page")
            for field,value in (("candidate","f"*64),("runner","other"),("run_id","other"),("file","different.png"),
                                ("scope","modal_dialog"),("surface","other"),("logical_width",1100),("pixel_width",1100),
                                ("logical_height",True),("sha256","0"*64),("unknown","hidden-data")):
                with self.subTest(field=field):
                    altered=dict(data);altered[field]=value;q.write_text(json.dumps(altered),encoding="utf-8")
                    with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","success")
            q.write_text(json.dumps(data)[:-1]+',"file":"'+p.name+'"}',encoding="utf-8")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","success")
            q.unlink();p.unlink()
            self.scope_fixture(d,"GD-095-older--legacyFixture.png","workbench_wide","object_query_page")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","success")

    def test_refuse_orphan_extra_and_nonregular_scope(self):
        with tempfile.TemporaryDirectory() as name:
            d=Path(name)
            q=d/"orphan.png.scope.json";q.write_text("{}",encoding="utf-8")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            q.unlink()
            q=d/".hidden";q.write_text("hidden-data",encoding="utf-8")
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")
            q.unlink()
            _,sidecar,_=self.scope_fixture(d,"GD-095--objectQueryPageActualShellAndSelection--sha1.png","workbench_wide","object_query_page")
            sidecar.unlink();sidecar.mkdir()
            with self.assertRaises(g.GateError):v.manifest(d,g.BASE,"fixture","fixture-run","failure")

    def test_refuse_unknown_page_wrong_file_and_missing_success_capture(self):
        with tempfile.TemporaryDirectory() as name:
            d = Path(name)
            with self.assertRaises(g.GateError):
                v.manifest(d, g.BASE, "fixture", "fixture-run", "success")
            self.assertEqual(v.manifest(d, g.BASE, "fixture", "fixture-run", "failure")["captures"], [])
            p = d / "GD-999--testUnknown.png"
            p.write_bytes(png())
            with self.assertRaises(g.GateError):
                v.manifest(d, g.BASE, "fixture", "fixture-run", "success")
            p.unlink()
            p = d / "GD-001--testInvalid.png"
            p.write_bytes(png(20, 20))
            with self.assertRaises(g.GateError):
                v.manifest(d, g.BASE, "fixture", "fixture-run", "success")


if __name__ == "__main__":
    unittest.main()
