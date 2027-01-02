"""Bind actual source-build Qt fixture captures; is not installed or formal acceptance."""
import argparse
import json
import re
import struct
import stat
import hashlib
from pathlib import Path

import v3_release_gate as gate


# Scope is explicit at the native Qt test call site, not guessed from the
# canonical GD label or a screenshot's dimensions. Only known audited source
# fixtures can supply this schema. New call sites require a deliberate entry.
SCOPED_FIXTURES = {
    "GD-017-selected-native-full-workbench--gitHelpWorkbenchActualSelectedNativeAndLateScope--sha1.png":
        ("workbench_wide", "git_help_selected_native_page", (1600,900)),
    "GD-017-selected-native-narrow-workbench--gitHelpWorkbenchActualSelectedNativeAndLateScope--sha1.png":
        ("workbench_narrow", "git_help_selected_native_page", (1100,650)),
    "GD-013-selected-linked-full-workbench--repositoryStructureWorkbenchActualSelectedAndLateScope--sha1.png":
        ("workbench_wide", "repository_structure_selected_linked_page", (1600,900)),
    "GD-013-selected-linked-narrow-workbench--repositoryStructureWorkbenchActualSelectedAndLateScope--sha1.png":
        ("workbench_narrow", "repository_structure_selected_linked_page", (1100,650)),
    "GD-039-selected-b-full-workbench--tagManagementActualLateSelectedTag--sha1.png":
        ("workbench_wide", "tag_management_selected_fresh_page", (1600,900)),
    "GD-039-selected-b-narrow-workbench--tagManagementActualLateSelectedTag--sha1.png":
        ("workbench_narrow", "tag_management_selected_fresh_page", (1100,650)),
    "GD-051-controlled-cancel-fresh-b-full-workbench--liveRefsWorkbenchActualCanceledReadAndFreshReceiver--sha1.png":
        ("workbench_wide", "live_refs_controlled_cancel_fresh_page", (1600,900)),
    "GD-051-controlled-cancel-fresh-b-narrow-workbench--liveRefsWorkbenchActualCanceledReadAndFreshReceiver--sha1.png":
        ("workbench_narrow", "live_refs_controlled_cancel_fresh_page", (1100,650)),
    "GD-033-selected-b-full-workbench--liveIgnoreWorkbenchActualLatePathSelection--sha1.png":
        ("workbench_wide", "live_ignore_selected_current_page", (1600,900)),
    "GD-033-selected-b-narrow-workbench--liveIgnoreWorkbenchActualLatePathSelection--sha1.png":
        ("workbench_narrow", "live_ignore_selected_current_page", (1100,650)),
    "GD-057-selected-b-full-workbench--lfsPointerActualLateSelectedObject--sha1.png":
        ("workbench_wide", "lfs_pointer_selected_fresh_page", (1600,900)),
    "GD-057-selected-b-narrow-workbench--lfsPointerActualLateSelectedObject--sha1.png":
        ("workbench_narrow", "lfs_pointer_selected_fresh_page", (1100,650)),
    "GD-056-remaining-local-full-workbench--missingObjectsActualLocalRescanAndLateSelection--sha1.png":
        ("workbench_wide", "missing_objects_local_rescan_page", (1600,900)),
    "GD-056-remaining-local-narrow-workbench--missingObjectsActualLocalRescanAndLateSelection--sha1.png":
        ("workbench_narrow", "missing_objects_local_rescan_page", (1100,650)),
    "GD-197-passive-credential-diagnostic--internalAskpassDiagnosticActualCredentialConfigAndAudit--sha1.png":
        ("modal_dialog", "component_askpass_diagnostic_modal", None),
    "GD-059-selected-existing-zip-collision--snapshotZipSelectedCollisionAndCancel--sha1.png":
        ("modal_dialog", "snapshot_zip_selected_collision_modal", None),
    "GD-059-selected-alternate-zip-no-publication--snapshotZipSelectedCollisionAndCancel--sha1.png":
        ("modal_dialog", "snapshot_zip_alternate_no_publication_modal", None),
    "GD-205-private-stage-2-export--binaryStagePrivateExportActualBothSidesAndStale--sha1.png":
        ("modal_dialog", "binary_stage2_private_export_modal", None),
    "GD-205-private-stage-3-export--binaryStagePrivateExportActualBothSidesAndStale--sha1.png":
        ("modal_dialog", "binary_stage3_private_export_modal", None),
    "GD-095--objectQueryPageActualShellAndSelection--sha1.png":
        ("workbench_wide", "object_query_page", (1600, 900)),
    "GD-095-narrow-full-page--objectQueryPageActualShellAndSelection--sha1.png":
        ("workbench_narrow", "object_query_page", (1100, 650)),
    "GD-095-quick-dialog--objectInspectorNavigatesTreeAndReturns.png":
        ("modal_dialog", "object_inspector_quick_dialog", None),
    "GD-035--branchSelectionActualOccupiedDetailNoSwitch--sha1.png":
        ("workbench_wide", "branch_management_page", (1600,900)),
    "GD-035-branch-management-compact--branchSelectionActualOccupiedDetailNoSwitch--sha1.png":
        ("workbench_narrow", "branch_management_page", (1100,650)),
    "GD-060--detailMergeParentControlsRefreshExactStatuses--sha1.png":
        ("workbench_wide", "commit_files_page", (1600,900)),
    "GD-060-focused-compact--detailMergeParentControlsRefreshExactStatuses--sha1.png":
        ("workbench_narrow", "commit_files_page", (1100,650)),
    "GD-020-batch-workbench-wide--batchRepositoryFullWorkbenchActualSelectedRows--sha1.png":
        ("workbench_wide", "batch_repository_page", (1600, 900)),
    "GD-020-batch-workbench-compact--batchRepositoryFullWorkbenchActualSelectedRows--sha1.png":
        ("workbench_narrow", "batch_repository_page", (1100, 650)),
    "GD-020-batch-workbench-wide-sha256--batchRepositoryFullWorkbenchActualSelectedRows--sha256.png":
        ("workbench_wide", "batch_repository_page", (1600, 900)),
    "GD-020-batch-workbench-compact-sha256--batchRepositoryFullWorkbenchActualSelectedRows--sha256.png":
        ("workbench_narrow", "batch_repository_page", (1100, 650)),
}
# Both real native data rows use the explicit active-page capture contract.
for _format in ("sha1","sha256"):
    for _gd,_surface in (("142","fetch_receive_page"),("144","fetch_server_page")):
        for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
            SCOPED_FIXTURES[f"GD-{_gd}-{_variant}--selectedLiveRemoteFetchPreviewRequiresSeparateConsentAndRealPack--{_format}.png"]=(_scope,_surface,_size)
# Exact SHA-1 full-window call sites; SHA-256 exercises the same real
# mode and viewport assertions but does not emit these variant captures.
for _gd,_surface in (("067","history_branch_comparison_page"),("068","history_cherry_review_page"),("069","history_patch_range_page")):
    for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
        SCOPED_FIXTURES[f"GD-{_gd}-{_variant}--historyComparisonWorkbenchActualScopes--sha1.png"]=(_scope,_surface,_size)
for _gd,_surface in (("143","push_send_page"),("145","push_receive_page")):
    for _variant,_scope,_size in (("actual-workbench-wide","workbench_wide",(1600,900)),("actual-workbench-narrow","workbench_narrow",(1100,650))):
        SCOPED_FIXTURES[f"GD-{_gd}-{_variant}--pinnedFlow03ActualGeneratedPolicyPreview--sha1.png"]=(_scope,_surface,_size)
for _gd,_surface in (("061","line_attribution_page"),("062","line_annotation_page")):
    for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
        SCOPED_FIXTURES[f"GD-{_gd}-{_variant}--fixedLineAttributionWorkbenchActualScopes--sha1.png"]=(_scope,_surface,_size)
# Only the genuine positive private candidate workbench, not legacy output
# forms or source maintenance. SHA-256 executes identical assertions without captures.
for _gd,_surface in (("137","storage_pack_private_candidate_page"),("138","storage_index_private_candidate_page")):
    for _variant,_scope,_size in (("private-preview-workbench-wide","workbench_wide",(1600,900)),("private-preview-workbench-narrow","workbench_narrow",(1100,650))):
        SCOPED_FIXTURES[f"GD-{_gd}-{_variant}--storagePackWorkbenchActualPrivateFormAndReceipt--sha1.png"]=(_scope,_surface,_size)
# Both hash formats, explicit real native-result workbench captures only.
for _format in ("sha1","sha256"):
    for _gd,_surface in (("132","maintenance_pack_verify_page"),("147","storage_static_info_page")):
        for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
            SCOPED_FIXTURES[f"GD-{_gd}-{_variant}-{_format}--maintenanceWorkbenchActualNativeReadOnly--{_format}.png"]=(_scope,_surface,_size)
for _format in ("sha1","sha256"):
    for _variant,_scope,_surface,_size in (
        ("full-workbench","workbench_wide","attributes_query_page",(1600,900)),
        ("narrow-workbench","workbench_narrow","attributes_query_page",(1100,650)),
        ("rule-narrow-workbench","workbench_narrow","attributes_rule_page",(1100,650)),
    ):
        SCOPED_FIXTURES[f"GD-034-{_variant}--attributesPageActualShellAndSelection--{_format}.png"]=(_scope,_surface,_size)
# Only the exact active-shell selected client evidence, not a claimed
# external HTTP service or restricted-login session and not legacy dialogs.
for _gd,_surface in (("149","auth_http_client_page"),("150","auth_restricted_login_client_page")):
    for _variant,_scope,_size in (("client-workbench-wide","workbench_wide",(1600,900)),("client-workbench-narrow","workbench_narrow",(1100,650))):
        SCOPED_FIXTURES[f"GD-{_gd}-{_variant}--selectedRemoteAuthActualLoopbackRedactedOneShot--sha1.png"]=(_scope,_surface,_size)
# GD163 source-only direct-config observations for both actual hash formats.
for _format in ("sha1","sha256"):
    for _state in ("missing","configured"):
        for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
            SCOPED_FIXTURES[f"GD-163-{_state}-{_variant}-{_format}--webWorkbenchActualDirectConfigAndScopedRoute--{_format}.png"]=(_scope,"repository_web_view_page",_size)
for _format in ("sha1","sha256"):
    for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650)),("missing-narrow-workbench","workbench_narrow",(1100,650))):
        SCOPED_FIXTURES[f"GD-118-{_variant}--identityVariablePageActualShellAndRoles--{_format}.png"]=(_scope,"identity_variable_page",_size)
for _gd,_surface in (("111","reference_enumeration_page"),("112","reference_lookup_page")):
    for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
        SCOPED_FIXTURES[f"GD-{_gd}-{_variant}--referenceWorkbenchActualMergedAndExactScopes--sha1.png"]=(_scope,_surface,_size)
# Separate read-only native metric and private no-output archive previews.
for _gd,_mode,_surface in (("125","space","maintenance_space_statistics_page"),("135","privacy","maintenance_privacy_candidate_page")):
    for _variant,_scope,_size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
        SCOPED_FIXTURES[f"GD-{_gd}-actual-{_mode}-workbench-{_variant}--reportWorkbenchActualMetricsAndPrivacy--sha1.png"]=(_scope,_surface,_size)
for _state,_surface,_fixture in (("head","symbolic_head_page","symbolicWorkbenchActualChainAndLateScope"),("detached","symbolic_detached_page","symbolicWorkbenchActualDetachedHead")):
    for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
        SCOPED_FIXTURES[f"GD-114-{_state}-{_variant}--{_fixture}--sha1.png"]=(_scope,_surface,_size)
# GD046 private-only plan and the actual ephemeral private receipt are
# distinct source surfaces, neither establishes source-write authorization.
for _mode,_surface in (("plan","replacement_private_plan_page"),("receipt","replacement_private_receipt_page")):
    for _variant,_scope,_size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
        SCOPED_FIXTURES[f"GD-046-private-{_mode}-workbench-{_variant}--replacementWorkbenchActualOneShot--sha1.png"]=(_scope,_surface,_size)
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-113-review-{_variant}--refUpdateWorkbenchActualConditionsAndLateScope--sha1.png"]=(_scope,"ref_update_readonly_review_page",_size)
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-115-merges-{_variant}--revisionRangeWorkbenchActualMergePagingAndLateScope--sha1.png"]=(_scope,"revision_range_merge_page",_size)
# GD047 actual private direct-config candidate only, not a saved endpoint.
for _mode,_surface in (("push","remote_config_private_push_page"),("remove","remote_config_private_removal_page")):
    for _variant,_scope,_size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
        SCOPED_FIXTURES[f"GD-047-private-{_mode}-workbench-{_variant}--remoteConfigWorkbenchActualPrivateCandidate--sha1.png"]=(_scope,_surface,_size)
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-116-parent-{_variant}--revisionResolveWorkbenchActualParentAmbiguityAndLateScope--sha1.png"]=(_scope,"revision_resolve_parent_page",_size)
# GD048 actual local tracking only, not fetch or server receipt.
for _mode,_surface in (("initial","fetch_local_tracking_initial_page"),("changed","fetch_local_tracking_changed_page")):
    for _variant,_scope,_size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
        SCOPED_FIXTURES[f"GD-048-local-{_mode}-workbench-{_variant}--fetchReviewWorkbenchActualLocalRecheck--sha1.png"]=(_scope,_surface,_size)
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-117-records-{_variant}--revisionFormatWorkbenchActualRecordsAndLateScope--sha1.png"]=(_scope,"revision_format_records_page",_size)
# GD049 actual fixed local divergence, strategy input review, never replay.
for _variant,_scope,_size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-049-local-divergence-workbench-{_variant}--pullReviewWorkbenchActualDivergence--sha1.png"]=(_scope,"pull_local_divergence_page",_size)
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-119-remote-{_variant}--urlWorkbenchActualMaskedHostAndLateScope--sha1.png"]=(_scope,"url_local_parse_page",_size)
# GD051 actual generated local receiver readback only, not external ls-remote.
for _state,_surface in (("empty","live_refs_controlled_empty_page"),("observed","live_refs_controlled_observed_page")):
    for _variant,_scope,_size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
        SCOPED_FIXTURES[f"GD-051-controlled-{_state}-workbench-{_variant}--liveRefsWorkbenchActualReceiverConsent--sha1.png"]=(_scope,_surface,_size)
# GD217-C actual new user-interface/core session after abandoning a populated draft.
for _variant,_scope,_size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-217-abandoned-reopened-workbench-{_variant}--unbornGuideAbandonDraftAndNewSession--sha1.png"]=(_scope,"unborn_abandoned_reopened_page",_size)
for _mode,_surface in (("unconfigured","daemon_unconfigured_page"),("listener","daemon_local_listener_page")):
    for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
        SCOPED_FIXTURES[f"GD-148-{_mode}-{_variant}--daemonWorkbenchActualLocalListenerUnknownAndLateScope--sha1.png"]=(_scope,_surface,_size)
# GD154 actual local architectural dependency observation only.
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-154-dependencies-{_variant}--archWorkbenchActualMaskedSourceAndLateScope--sha1.png"]=(_scope,"arch_dependencies_page",_size)
# GD065 genuine fixed-range author sample after independent selected group requery.
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-065-verified-contributor-{_variant}--contributorWorkbenchActualFixedRangeAndStaleScope--sha1.png"]=(_scope,"contributor_verified_group_page",_size)
# GD124 real selected dangling commit from bounded integrity read, not full health.
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-124-dangling-{_variant}--integrityWorkbenchActualDanglingAndLateScope--sha1.png"]=(_scope,"integrity_dangling_local_page",_size)
# GD108 actual immutable tree comparison: retained native unified captures
# and one independently parsed selected-path split view at nominal wide.
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-108-unified-selected-patch-{_variant}--treeCompareWorkbenchActualImmutableDirectionsAndLateScope--sha1.png"]=(_scope,"tree_compare_unified_selected_patch_page",_size)
# GD108 parsed native split is distinct from both mandatory unified viewports.
SCOPED_FIXTURES["GD-108-split-selected-patch-full-workbench--treeCompareWorkbenchActualImmutableDirectionsAndLateScope--sha1.png"]=("workbench_wide","tree_compare_split_selected_patch_page",(1600,900))
# GD133 exact independently verified selected private pack-index observation.
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-133-verified-index-{_variant}--packIndexWorkbenchActualPairsAndLateScope--sha1.png"]=(_scope,"verified_pack_index_page",_size)
# GD141 selected actual nonempty target refusal; no import or write.
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-141-nonempty-target-{_variant}--streamTargetWorkbenchActualRefusalAndStaleChoice--sha1.png"]=(_scope,"stream_target_nonempty_refusal_page",_size)
# GD170 actual selected masked HTTP push policy, no connection or write.
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-170-masked-policy-{_variant}--legacyHttpPushWorkbenchActualSelectedPolicyAndPassiveAudit--sha1.png"]=(_scope,"legacy_http_push_masked_policy_page",_size)
    SCOPED_FIXTURES[f"GD-169-masked-policy-{_variant}--legacyHttpFetchWorkbenchActualSelectedPolicyAndFetchRoute--sha1.png"]=(_scope,"legacy_http_fetch_masked_policy_page",_size)
    SCOPED_FIXTURES[f"GD-172-masked-policy-{_variant}--httpsRemoteWorkbenchActualSelectedPolicyAndRefsRoute--sha1.png"]=(_scope,"https_remote_masked_policy_page",_size)
    SCOPED_FIXTURES[f"GD-174-masked-policy-{_variant}--ftpsRemoteWorkbenchActualSelectedPolicyAndConfigRoute--sha1.png"]=(_scope,"ftps_remote_masked_policy_page",_size)
    SCOPED_FIXTURES[f"GD-167-selected-hook-fresh-{_variant}--hookReviewWorkbenchActualSelectedConsentAndLateScope--sha1.png"]=(_scope,"hook_review_selected_fresh_page",_size)
    SCOPED_FIXTURES[f"GD-087-selected-file-equivalent-{_variant}--patchFileCompareWorkbenchActualEquivalentPair--sha1.png"]=(_scope,"stable_selected_patch_pair_page",_size)
    SCOPED_FIXTURES[f"GD-087-stable-equivalent-{_variant}--patchStableWorkbenchActualEquivalentAndLateScope--sha1.png"]=(_scope,"stable_patch_equivalence_page",_size)
    SCOPED_FIXTURES[f"GD-083-fixed-mapped-{_variant}--mailmapWorkbenchActualFixedIdentityAndLateScope--sha1.png"]=(_scope,"mailmap_fixed_mapped_page",_size)
    SCOPED_FIXTURES[f"GD-052-registered-selected-{_variant}--registeredWorktreeWorkbenchActualSelectedAndLateScope--sha1.png"]=(_scope,"registered_worktree_selected_page",_size)
    SCOPED_FIXTURES[f"GD-129-top-verified-{_variant}--graphVerifyWorkbenchActualMissingTopAndLateScope--sha1.png"]=(_scope,"graph_top_verified_page",_size)
    SCOPED_FIXTURES[f"GD-130-selected-library-{_variant}--midxVerifyWorkbenchActualLibrarySwitchAndLateScope--sha1.png"]=(_scope,"midx_selected_library_page",_size)
    SCOPED_FIXTURES[f"GD-233-fresh-absent-{_variant}--writeOccupancyWorkbenchActualRepositorySwitchAndLateScope--sha1.png"]=(_scope,"write_occupancy_current_absent_page",_size)
    SCOPED_FIXTURES[f"GD-121-stored-local-source-{_variant}--archiveSourceWorkbenchActualStoredAndLateScope--sha1.png"]=(_scope,"archive_stored_local_source_page",_size)
    SCOPED_FIXTURES[f"GD-194-passive-catalog-{_variant}--archiveWriterWorkbenchActualPassiveAudit--sha1.png"]=(_scope,"archive_writer_passive_catalog_page",_size)
    SCOPED_FIXTURES[f"GD-198-passive-catalog-{_variant}--graphicalPromptWorkbenchActualPassiveAudit--sha1.png"]=(_scope,"graphical_prompt_passive_catalog_page",_size)
    SCOPED_FIXTURES[f"GD-195-selected-pointer-{_variant}--submoduleComponentWorkbenchActualSelectedAndPassiveAudit--sha1.png"]=(_scope,"submodule_component_selected_pointer_page",_size)
    SCOPED_FIXTURES[f"GD-094-normalized-retained-comments-{_variant}--stripspaceWorkbenchActualRuleInputCancellation--sha1.png"]=(_scope,"stripspace_normalized_retained_comments_page",_size)
    SCOPED_FIXTURES[f"GD-091-selected-collision-{_variant}--mailParseWorkbenchActualCollisionPreflight--sha1.png"]=(_scope,"mail_parse_collision_preflight_page",_size)
    SCOPED_FIXTURES[f"GD-093-selected-trailers-{_variant}--trailerWorkbenchActualLateFileSelection--sha1.png"]=(_scope,"trailer_selected_ordered_page",_size)
    SCOPED_FIXTURES[f"GD-099-private-index-collision-{_variant}--indexExportWorkbenchActualPinnedCollision--sha1.png"]=(_scope,"index_export_pinned_collision_page",_size)
    SCOPED_FIXTURES[f"GD-105-private-collision-{_variant}--extractWorkbenchActualCollisionAlternate--sha1.png"]=(_scope,"extract_private_collision_preserved_page",_size)
# GD080 actual immutable commit envelope metadata; no cryptographic verification.
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-080-unverified-metadata-{_variant}--commitSignatureWorkbenchActualMetadataAndLateScope--sha1.png"]=(_scope,"commit_signature_unverified_page",_size)
# GD156 source single-commit statistics and local marker only, never export.
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-156-local-preflight-{_variant}--cvsExportWorkbenchActualDiffAndLateTarget--sha1.png"]=(_scope,"cvs_export_local_preflight_page",_size)
# GD064 actual in-memory private draft ambiguity, not live Git bisect.
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-064-private-ambiguous-{_variant}--bisectWorkbenchActualPrivateJudgmentsAndResume--sha1.png"]=(_scope,"bisect_private_ambiguous_page",_size)
# GD188 actual opened context and native catalog, path-only standard entry.
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-188-path-handoff-{_variant}--initCompatWorkbenchActualCatalogAndPassiveHandoff--sha1.png"]=(_scope,"init_compat_path_handoff_page",_size)
# GD199 actual bounded Qt locale and fixed source fallback, not script execution.
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-199-source-fallback-{_variant}--scriptLocaleWorkbenchActualFallbackAndPassiveAudit--sha1.png"]=(_scope,"script_locale_source_fallback_page",_size)
# GD193 strict current-state readback, never historical worker or checkout receipt.
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-193-current-state-{_variant}--checkoutStateWorkbenchActualCurrentOnly--sha1.png"]=(_scope,"checkout_current_state_page",_size)
# GD157 actual direct local modules or existing config.lock unknown.
for _state,_surface in (("mapping","cvs_local_mapping_page"),("locked","cvs_local_config_unknown_page")):
    for _variant,_scope,_size in (("wide","workbench_wide",(1600,900)),("narrow","workbench_narrow",(1100,650))):
        SCOPED_FIXTURES[f"GD-157-local-{_state}-workbench-{_variant}--cvsWorkbenchActualMappingLockedAndAudit--sha1.png"]=(_scope,_surface,_size)
for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
    SCOPED_FIXTURES[f"GD-160-file-history-{_variant}--gitkWorkbenchActualFixedFallbackAndCancel--sha1.png"]=(_scope,"gitk_fixed_file_history_page",_size)
SCOPE_KINDS=("workbench_wide","workbench_narrow","modal_dialog","other","unknown")
SCOPE_KEYS={"schema","file","candidate","runner","run_id","scope","surface",
            "logical_width","logical_height","pixel_width","pixel_height","sha256"}


# GD162 live selected local-port observation (independent SHA1/SHA256 fixtures).
for _format in ("sha1","sha256"):
    for _state in ("occupied","available"):
        for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
            SCOPED_FIXTURES[f"GD-162-{_state}-{_variant}-{_format}--localPreviewWorkbenchActualPortScopes--{_format}.png"]=(_scope,"local_preview_preflight_page",_size)


# GD158 actual legacy tool review and selected fixed-OID handoff, both formats.
for _format in ("sha1","sha256"):
    for _state in ("no-range","selected"):
        for _variant,_scope,_size in (("full-workbench","workbench_wide",(1600,900)),("narrow-workbench","workbench_narrow",(1100,650))):
            SCOPED_FIXTURES[f"GD-158-{_state}-{_variant}-{_format}--rewriteWorkbenchActualSelectedScope--{_format}.png"]=(_scope,"legacy_rewrite_diagnostic_page",_size)


def unique_object(pairs):
    result={}
    for key,value in pairs:
        gate.require(key not in result,"duplicate capture scope key")
        result[key]=value
    return result


def capture_scope(sidecar, file, width, height, digest, candidate, platform, run_id):
    if sidecar is None:
        return {"kind":"unknown","sidecar_verified":False}
    before=sidecar.lstat()
    gate.require(stat.S_ISREG(before.st_mode) and not sidecar.is_symlink() and before.st_nlink==1 and
                 0<before.st_size<=4096,"invalid capture scope sidecar")
    with sidecar.open("rb") as stream:
        raw=stream.read(4097)
    after=sidecar.lstat()
    gate.require(len(raw)==before.st_size<=4096 and (before.st_dev,before.st_ino,before.st_mtime_ns,before.st_size,before.st_mode,before.st_nlink)==
                 (after.st_dev,after.st_ino,after.st_mtime_ns,after.st_size,after.st_mode,after.st_nlink),"capture scope changed during read")
    data=json.loads(raw,object_pairs_hook=unique_object)
    gate.require(isinstance(data,dict) and set(data)==SCOPE_KEYS and data["schema"]=="gitdock-source-capture-scope-v1",
                 "invalid capture scope schema")
    gate.require(data["file"]==file.name and data["candidate"]==candidate and data["runner"]==platform and data["run_id"]==run_id and
                 re.fullmatch(r"[A-Za-z0-9._-]{1,80}",platform) and re.fullmatch(r"[A-Za-z0-9._-]{1,80}",run_id),
                 "capture scope source identity mismatch")
    gate.require(file.name in SCOPED_FIXTURES,"unrecognized capture scope fixture")
    scope,surface,logical=SCOPED_FIXTURES[file.name]
    gate.require(data["scope"]==scope and data["surface"]==surface,"capture scope/surface mismatch")
    fields=("logical_width","logical_height","pixel_width","pixel_height")
    gate.require(all(type(data[k]) is int and 1<=data[k]<=8192 for k in fields),"invalid capture viewport")
    actual_logical=(data["logical_width"],data["logical_height"])
    gate.require(logical is None or actual_logical==logical,"capture logical viewport mismatch")
    gate.require((data["pixel_width"],data["pixel_height"])==(width,height) and data["sha256"]==digest,
                 "capture scope PNG binding mismatch")
    return {"kind":scope,"surface":surface,"sidecar_verified":True,"sidecar_path":sidecar.name,
            "sidecar_sha256":hashlib.sha256(raw).hexdigest(),"logical_width":actual_logical[0],
            "logical_height":actual_logical[1],"pixel_width":width,"pixel_height":height}


def manifest(directory, candidate, platform, run_id, test_status, *, recheck_existing_manifest=False):
    gate.require(re.fullmatch(r"[0-9a-f]{40}|[0-9a-f]{64}", candidate), "exact candidate required")
    gate.require(platform and run_id and test_status in ("success", "failure", "cancelled", "skipped"),
                 "native runner/run/test status required")
    refs = gate.design(gate.ROOT)
    captures = []
    gate.require(directory.is_dir() and not directory.is_symlink(), "source visual directory missing")
    members={p.name:p for p in directory.iterdir()}
    if recheck_existing_manifest:
        existing=members.pop("source-visual-manifest.json",None)
        gate.require(existing is not None and existing.is_file() and not existing.is_symlink(),
                     "expected bound visual manifest missing")
    # Artifact membership is now PNG plus its explicitly bound optional
    # sidecar only. Unknown files and orphan sidecars are never smuggled into
    # the visual archive as separate hidden data.
    for name,path in members.items():
        gate.require(name.endswith(".png") or (name.endswith(".png.scope.json") and name.removesuffix(".scope.json") in members),
                     "unexpected or orphan source visual evidence member")
        gate.require(path.is_file() and not path.is_symlink(),"invalid source visual evidence member")
    for file in sorted(directory.glob("*.png")):
        match = re.fullmatch(r"(GD-\d{3}|FLOW-\d{2})(?:-[A-Za-z0-9_-]+)?--([A-Za-z0-9_-]{1,100})(?:--([A-Za-z0-9_-]{1,100}))?\.png",
                             file.name)
        gate.require(match and match.group(1) in refs, "unknown source fixture image identity: " + file.name)
        expected_kind = "flow" if match.group(1).startswith("FLOW-") else "page"
        gate.require(refs[match.group(1)]["kind"] == expected_kind, "source fixture reference kind mismatch")
        gate.require(not file.is_symlink() and file.stat().st_size <= 32 * 1024 * 1024,
                     "invalid source image")
        with file.open("rb") as stream:
            header = stream.read(24)
        gate.require(len(header) == 24 and header[:16] == b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR",
                     "invalid source screenshot header")
        width, height = struct.unpack(">II", header[16:24])
        gate.require(480 <= width <= 8192 and 260 <= height <= 8192, "invalid source screenshot dimensions")
        item = refs[match.group(1)]
        digest=gate.file_sha(file)
        scope=capture_scope(members.get(file.name+".scope.json"),file,width,height,digest,candidate,platform,run_id)
        captures.append({"id": match.group(1), "reference_kind": expected_kind, "reference_sha256": item["reference_sha256"],
                         "test_fixture": file.stem, "path": file.name, "width": width, "height": height,
                         "sha256": digest, "visual_review": "pending","capture_scope":scope})
    gate.require(captures or test_status != "success", "successful native source suite produced no expected capture")
    # Count canonical original identities, not screenshots, fixtures, variants or
    # suffixes. Source snapshots do not certify visual matching. Identical pixels
    # labelled as distinct references are explicitly flagged for independent review.
    coverage = {}
    for kind in ("page", "flow"):
        expected = {identifier for identifier, ref in refs.items() if ref["kind"] == kind}
        captured = {item["id"] for item in captures if item["reference_kind"] == kind}
        coverage[kind] = {"expected": len(expected), "distinct_captured": len(captured),
                          "captured_ids": sorted(captured), "missing_ids": sorted(expected - captured)}
    hashes = {}
    for item in captures:
        hashes.setdefault(item["sha256"], set()).add(item["id"])
    coverage["identical_pixels_across_ids"] = [
        {"sha256": digest, "ids": sorted(ids)} for digest, ids in sorted(hashes.items()) if len(ids) > 1]
    # Keep legacy canonical coverage unchanged. This additive scope breakdown
    # reports captured surfaces, never formal visual fidelity or test success.
    scope_coverage={}
    for kind in SCOPE_KINDS:
        rows=[x for x in captures if x["capture_scope"]["kind"]==kind]
        ids=sorted({x["id"] for x in rows if x["reference_kind"]=="page"})
        scope_coverage[kind]={"captures":len(rows),"distinct_page_ids":len(ids),"captured_page_ids":ids}
    both=sorted(set(scope_coverage["workbench_wide"]["captured_page_ids"])&
                set(scope_coverage["workbench_narrow"]["captured_page_ids"]))
    scope_coverage["workbench_both_viewports"]={"distinct_page_ids":len(both),"captured_page_ids":both}
    return {"schema": "gitdock-source-visual-capture-v1", "candidate": candidate,
            "runner": platform, "run_id": run_id, "source_test_status": test_status,
            "native_installed": False, "release_eligible": False, "captures": captures,
            "source_capture_coverage": coverage,"source_capture_scope_coverage":scope_coverage}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--directory", type=Path, required=True)
    parser.add_argument("--candidate", required=True)
    parser.add_argument("--platform", required=True)
    parser.add_argument("--run-id", required=True)
    parser.add_argument("--test-status", required=True)
    args = parser.parse_args()
    try:
        data = manifest(args.directory, args.candidate, args.platform, args.run_id, args.test_status)
        with (args.directory / "source-visual-manifest.json").open("x", encoding="utf-8") as f:
            json.dump(data, f, indent=2, ensure_ascii=False)
        print(f"Bound {len(data['captures'])} source-only fixture captures; no release approval.")
        return 0
    except (OSError, ValueError, KeyError) as error:
        print(f"Source visual evidence refused: {error}")
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
