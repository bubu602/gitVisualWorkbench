# CI57 missing-screen capture source follow-up

The exact CI57 source artifact contained 52 distinct GD IDs and 3 flow IDs, with source suite failure and all visual reviews pending. These 19 additional distinct GD IDs were absent in that artifact and in the existing capture call sites. This adds only real Qt fixture capture calls; all native assertions and product logic are retained. No PNG is created here, no reference artwork copied, and no formal/installed coverage is promoted.

| Canonical GD ID | Existing real fixture and observed state before capture |
| --- | --- |
| GD-019 | maintenanceRegistrationActualReadOnlyPlanAndCancel: actual selected direct registration preview, precise 0→1 and other record redacted |
| GD-122 | maintenancePrivateTaskReadbackDoesNotScheduleOrWrite: verified generated private maintenance simulation, actual output rows |
| GD-123 | maintenanceLegacyRoutesToGcPrecheckWithoutExecution: actual active source fixture lock blocks GC, retained lock asserted afterward |
| GD-126 | maintenanceExpiryInvalidatesOldRowsAndOpensCandidate: actual unreachable loose object exact OID and frozen cutoff, before changing condition |
| GD-134 | maintenanceLegacyRoutesToGcPrecheckWithoutExecution: actual legacy capability and explicitly absent history, no tool execution |
| GD-135 | maintenanceDiagnosticAndIssuePublishNewOnly: independent local ZIP readback magic and SHA-256, existing file collision retained |
| GD-136 | maintenanceDiagnosticAndIssuePublishNewOnly: actual local editable draft published to new file and independently read back before no-overwrite test |
| GD-157 | migrationSelectedDiagnosticRoutesActualLocal: actual selected repository CVS config and local branch→module/ref/OID map, no service status claim |
| GD-158 | migrationSelectedDiagnosticRoutesActualLocal: distinct known actual branch OID range, equal-tip refusal, before fresh actual rebase plan |
| GD-162 | migrationSelectedDiagnosticRoutesActualLocal: actual same-project loopback-only check and no service launch; capture mode uses 720×420 minimum real dialog viewport |
| GD-163 | migrationSelectedDiagnosticRoutesActualLocal: actual bound project capability and absent verified browser address, before explicit GD162 route |
| GD-164 | connectionSecurityShowsActualMaskedHelpersAndExplicitHook: actual ordered helper metadata, configured timeout, secret canary absent from every row and label |
| GD-167 | connectionSecurityShowsActualMaskedHelpersAndExplicitHook: explicitly authorized real fixture hook text, read-only, execution forbidden |
| GD-168 | browserDiagnosticReturnsExactHelpTopicWithoutLaunch: actual unknown program diagnostic, no raw configuration or canary disclosed |
| GD-169 | transportDiagnosticRoutesStaySelectedAndOffline: actual selected HTTP fetch endpoint and blocking policy |
| GD-170 | transportDiagnosticRoutesStaySelectedAndOffline: actual selected HTTP push diagnostic and config route |
| GD-172 | transportDiagnosticRoutesStaySelectedAndOffline: actual selected HTTPS host/policy, no certificate/remote session claim |
| GD-173 | transportDiagnosticRoutesStaySelectedAndOffline: actual selected FTP mirror metadata |
| GD-174 | transportDiagnosticRoutesStaySelectedAndOffline: actual selected FTPS metadata and offline configuration route |

For transport data-driven fixtures, only the primary diagnostic action row is captured once per canonical ID; no reused sibling tab is mislabeled. Failure to capture does not promote a result; the existing test fails/guard unwinds. CI capture names preserve the existing test/data provenance suffix. The screenshots remain source-only observations pending actual exact-candidate native Qt execution, manifest validation, reference review and independent installed acceptance.
