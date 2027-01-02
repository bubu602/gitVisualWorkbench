cmake_minimum_required(VERSION 3.21)
project(GitDock VERSION 0.1.0 LANGUAGES CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
if(MSVC)
    # The Qt UI and test sources contain UTF-8 Chinese text.
    add_compile_options(/utf-8)
endif()
set(CMAKE_AUTOMOC ON)
option(GITDOCK_ENABLE_ACCEPTANCE_SMOKE "Enable explicit CI preview acceptance entrypoint" OFF)
option(GITDOCK_ENABLE_PREVIEW_PACKAGING "Enable unsigned P0 preview installers" OFF)
# Prepare the intended production installation identity, but never mark the
# result signed or released. This mode is separate from preview packaging.
option(GITDOCK_ENABLE_FORMAL_CANDIDATE_PACKAGING "Enable unsigned formal-candidate installers (external signing and approval still required)" OFF)
set(GITDOCK_CANDIDATE_COMMIT "" CACHE STRING "Exact clean candidate commit (40 or 64 lowercase hex)")
set(GITDOCK_TRUSTED_GIT_EXECUTABLE "" CACHE FILEPATH "Approved native Linux Git executable for the compiled trust profile")
set(GITDOCK_TRUSTED_GIT_SHA256 "" CACHE STRING "Independently approved SHA256 of that exact Git executable")
if(GITDOCK_ENABLE_PREVIEW_PACKAGING AND GITDOCK_ENABLE_FORMAL_CANDIDATE_PACKAGING)
    message(FATAL_ERROR "Preview and formal candidate packaging are mutually exclusive")
endif()
if(GITDOCK_ENABLE_FORMAL_CANDIDATE_PACKAGING AND GITDOCK_ENABLE_ACCEPTANCE_SMOKE)
    message(FATAL_ERROR "Formal candidate must not contain preview-only acceptance entrypoints")
endif()
set(GITDOCK_PACKAGE_RUNTIME OFF)
if(GITDOCK_ENABLE_PREVIEW_PACKAGING OR GITDOCK_ENABLE_FORMAL_CANDIDATE_PACKAGING)
    set(GITDOCK_PACKAGE_RUNTIME ON)
endif()
set(GITDOCK_CORE_BUILD_ENV "")
if(GITDOCK_ENABLE_PREVIEW_PACKAGING)
    # A packaged preview is never silently granted the build's ambient pin.
    list(APPEND GITDOCK_CORE_BUILD_ENV "GITDOCK_OWNED_GIT_SHA256=")
endif()
if(GITDOCK_ENABLE_FORMAL_CANDIDATE_PACKAGING)
    include(cmake/FormalCandidate.cmake)
endif()
find_package(Qt6 6.5 REQUIRED COMPONENTS Widgets)
set(protobuf_MODULE_COMPATIBLE TRUE)
find_package(Protobuf REQUIRED)
find_program(CARGO_EXECUTABLE cargo REQUIRED)
protobuf_generate_cpp(PROTO_SRCS PROTO_HDRS protocol/gitdock.proto)
add_library(gitdock_protocol STATIC ${PROTO_SRCS} ${PROTO_HDRS})
if(MSVC)
    # The complete V3 typed protocol exceeds COFF's default section count:
    # CI56/57 both fail with C1128 compiling gitdock.pb.cc.
    target_compile_options(gitdock_protocol PRIVATE /bigobj)
endif()
target_link_libraries(gitdock_protocol PUBLIC protobuf::libprotobuf)
target_include_directories(gitdock_protocol PUBLIC "${CMAKE_CURRENT_BINARY_DIR}")
add_library(gitdock_ui STATIC
    desktop/src/CoreClient.cpp desktop/src/CoreClient.h
    desktop/src/OwnedFirstDialog.cpp desktop/src/OwnedFirstDialog.h
    desktop/src/OwnedRemoteDialog.cpp desktop/src/OwnedRemoteDialog.h
    desktop/src/OwnedUpstreamDialog.cpp desktop/src/OwnedUpstreamDialog.h
    desktop/src/OwnedPolicyDialog.cpp desktop/src/OwnedPolicyDialog.h
    desktop/src/TaskAudit.cpp desktop/src/TaskAudit.h
    desktop/src/HistoryModel.cpp desktop/src/HistoryModel.h
    desktop/src/FilePreviewModel.cpp desktop/src/FilePreviewModel.h
    desktop/src/WorktreePreviewModel.cpp desktop/src/WorktreePreviewModel.h
    desktop/src/TrackedFilesModel.cpp desktop/src/TrackedFilesModel.h
    desktop/src/WorktreePreviewPane.cpp desktop/src/WorktreePreviewPane.h
    desktop/src/WorkspaceInventory.cpp desktop/src/WorkspaceInventory.h
    desktop/src/Workspace.cpp
    desktop/src/RemoteReview.cpp
    desktop/src/ConnectionSecurity.cpp
    desktop/src/StartupDiagnostics.cpp
    desktop/src/CommandCenter.cpp
    desktop/src/GitHelpWorkbench.cpp desktop/src/GitHelpWorkbench.h
    desktop/src/MainWindow.cpp desktop/src/MainWindow.h)
# This translation unit is the native application orchestration/UI shell,
# not the history/diff models or Rust performance-critical core. Its large
# typed dialog/IPC include graph makes aggressive inlining OOM on modest
# native build runners. Use a deterministic moderate Release optimization
# for this one source; don't change model/core optimization or skip tests.
if(MSVC)
    # CI60 Windows C1128: MainWindow.cpp exceeded the default COFF section
    # limit. Keep extended object sections for both large typed UI TUs,
    # including the flow fixture, in every configuration. This changes
    # only the object format, not optimization, behavior or assertions.
    set_property(SOURCE desktop/src/MainWindow.cpp APPEND PROPERTY COMPILE_OPTIONS /bigobj "$<$<CONFIG:Release>:/O1>")
    set_property(SOURCE desktop/tests/WorkspaceFlowTest.cpp APPEND PROPERTY COMPILE_OPTIONS /bigobj "$<$<CONFIG:Release>:/Od>")
elseif(CMAKE_CXX_COMPILER_ID MATCHES "GNU|Clang")
    set_property(SOURCE desktop/src/MainWindow.cpp APPEND PROPERTY COMPILE_OPTIONS "$<$<CONFIG:Release>:-O1>")
    set_property(SOURCE desktop/tests/WorkspaceFlowTest.cpp APPEND PROPERTY COMPILE_OPTIONS "$<$<CONFIG:Release>:-O0>")
endif()
target_compile_definitions(gitdock_ui PRIVATE GITDOCK_APP_VERSION="${PROJECT_VERSION}")
target_link_libraries(gitdock_ui PUBLIC Qt6::Widgets gitdock_protocol)
target_include_directories(gitdock_ui PUBLIC desktop/src)
qt_add_executable(gitdock WIN32 MACOSX_BUNDLE desktop/src/main.cpp)
target_link_libraries(gitdock PRIVATE gitdock_ui)
if(GITDOCK_ENABLE_ACCEPTANCE_SMOKE)
    target_sources(gitdock PRIVATE desktop/src/AcceptanceSmoke.cpp desktop/src/AcceptanceSmoke.h desktop/src/V3EvidenceProbe.cpp desktop/src/V3RepositoryEvidenceProbe.cpp desktop/src/V3PrivateStageEvidenceProbe.cpp)
    # MainWindow's acceptance-only friend declaration must be identical
    # across the UI library, MOC output and all linked consumers.
    target_compile_definitions(gitdock_ui PUBLIC GITDOCK_ACCEPTANCE_SMOKE)
endif()
set_target_properties(gitdock PROPERTIES OUTPUT_NAME GitDock
    MACOSX_BUNDLE_BUNDLE_NAME GitDock MACOSX_BUNDLE_GUI_IDENTIFIER com.gitdock.workbench)
set(CORE_TARGET "${CMAKE_CURRENT_BINARY_DIR}/cargo")
if(WIN32)
    set(CORE_BIN "${CORE_TARGET}/release/gitdock-core.exe")
else()
    set(CORE_BIN "${CORE_TARGET}/release/gitdock-core")
endif()
add_custom_target(gitdock_core ALL
    COMMAND "${CMAKE_COMMAND}" -E env "CARGO_TARGET_DIR=${CORE_TARGET}" ${GITDOCK_CORE_BUILD_ENV}
        "${CARGO_EXECUTABLE}" build --locked --release --manifest-path "${CMAKE_CURRENT_SOURCE_DIR}/core/Cargo.toml"
    # Also refresh the sibling process on a Rust-only incremental build.
    COMMAND "${CMAKE_COMMAND}" -E make_directory "$<TARGET_FILE_DIR:gitdock>"
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${CORE_BIN}" "$<TARGET_FILE_DIR:gitdock>"
    BYPRODUCTS "${CORE_BIN}" USES_TERMINAL VERBATIM)
add_dependencies(gitdock gitdock_core)
if(GITDOCK_ENABLE_FORMAL_CANDIDATE_PACKAGING)
    add_dependencies(gitdock_core gitdock_candidate_source_guard)
    add_dependencies(gitdock_ui gitdock_candidate_source_guard)
    install(SCRIPT "${CMAKE_CURRENT_BINARY_DIR}/verify-candidate-install.cmake")
endif()
include(GNUInstallDirs)
if(UNIX AND NOT APPLE)
    set_target_properties(gitdock PROPERTIES INSTALL_RPATH "$ORIGIN/../${CMAKE_INSTALL_LIBDIR}")
endif()
install(TARGETS gitdock BUNDLE DESTINATION . RUNTIME DESTINATION "${CMAKE_INSTALL_BINDIR}")
if(APPLE)
    install(PROGRAMS "${CORE_BIN}" DESTINATION GitDock.app/Contents/MacOS)
else()
    install(PROGRAMS "${CORE_BIN}" DESTINATION "${CMAKE_INSTALL_BINDIR}")
endif()
# Qt deployment does not guarantee every non-Qt runtime dependency is deployed.
if(WIN32)
    if(DEFINED VCPKG_INSTALLED_DIR AND DEFINED VCPKG_TARGET_TRIPLET)
        # The isolated CI triplet contains only Protobuf and its dependencies.
        install(DIRECTORY "${VCPKG_INSTALLED_DIR}/${VCPKG_TARGET_TRIPLET}/bin/"
                DESTINATION "${CMAKE_INSTALL_BINDIR}" FILES_MATCHING PATTERN "*.dll")
    endif()
    # Runtime DLL closure from the known Qt/vcpkg imported targets.
    install(FILES $<TARGET_RUNTIME_DLLS:gitdock> DESTINATION "${CMAKE_INSTALL_BINDIR}")
elseif(UNIX AND NOT APPLE)
    # Ubuntu's Protobuf library is in a system directory that Qt excludes by default.
    # Import just Protobuf; do not copy glibc or other host platform libraries.
    # CPack needs both the SONAME link and its actual versioned file. Register
    # them as ordinary install items (not an untracked file(COPY) in DESTDIR).
    get_target_property(_protobuf_lib protobuf::libprotobuf IMPORTED_LOCATION_RELEASE)
    if(NOT _protobuf_lib)
        get_target_property(_protobuf_lib protobuf::libprotobuf IMPORTED_LOCATION)
    endif()
    if(_protobuf_lib)
        get_filename_component(_protobuf_dir "${_protobuf_lib}" DIRECTORY)
        file(GLOB _protobuf_runtime LIST_DIRECTORIES FALSE "${_protobuf_dir}/libprotobuf.so.*")
        if(_protobuf_runtime)
            install(FILES ${_protobuf_runtime} DESTINATION "${CMAKE_INSTALL_LIBDIR}")
        elseif(GITDOCK_PACKAGE_RUNTIME AND _protobuf_lib MATCHES "[.]so")
            message(FATAL_ERROR "Could not identify the Protobuf SONAME runtime files")
        endif()
    elseif(GITDOCK_PACKAGE_RUNTIME)
        message(FATAL_ERROR "Could not locate Protobuf runtime for the package")
    endif()
endif()
# Some relocatable shared Qt SDKs do not auto-register the XCB plugin for
# deployment. Explicitly package the imported module and its same-SDK Qt
# runtime dependencies; keep the original package gate and never copy glibc.
if(GITDOCK_PACKAGE_RUNTIME AND CMAKE_SYSTEM_NAME STREQUAL "Linux")
    if(NOT TARGET Qt6::QXcbIntegrationPlugin)
        find_package(Qt6QXcbIntegrationPlugin CONFIG REQUIRED PATHS "${Qt6Gui_DIR}" NO_DEFAULT_PATH)
    endif()
    if(NOT TARGET Qt6::QOffscreenIntegrationPlugin)
        find_package(Qt6QOffscreenIntegrationPlugin CONFIG REQUIRED PATHS "${Qt6Gui_DIR}" NO_DEFAULT_PATH)
    endif()
    find_program(GITDOCK_PATCHELF_EXECUTABLE patchelf REQUIRED)
    get_target_property(_qt_core_location Qt6::Core IMPORTED_LOCATION_RELEASE)
    if(NOT _qt_core_location)
        get_target_property(_qt_core_location Qt6::Core IMPORTED_LOCATION)
    endif()
    if(NOT _qt_core_location)
        message(FATAL_ERROR "Could not locate Qt Core in the selected SDK")
    endif()
    get_filename_component(_qt_runtime_dir "${_qt_core_location}" DIRECTORY)
    file(GLOB _qt_xcb_runtime LIST_DIRECTORIES FALSE "${_qt_runtime_dir}/libQt6XcbQpa.so.*")
    file(GLOB _qt_dbus_runtime LIST_DIRECTORIES FALSE "${_qt_runtime_dir}/libQt6DBus.so.*")
    file(GLOB _qt_main_runtime LIST_DIRECTORIES FALSE
        "${_qt_runtime_dir}/libQt6Core.so.*" "${_qt_runtime_dir}/libQt6Gui.so.*" "${_qt_runtime_dir}/libQt6Widgets.so.*")
    if(NOT _qt_xcb_runtime)
        message(FATAL_ERROR "Could not locate the selected Qt SDK's XCB runtime")
    endif()
    install(FILES "$<TARGET_FILE:Qt6::QXcbIntegrationPlugin>" "$<TARGET_FILE:Qt6::QOffscreenIntegrationPlugin>" DESTINATION plugins/platforms)
    set(_qt_private_runtime ${_qt_main_runtime} ${_qt_xcb_runtime} ${_qt_dbus_runtime})
    install(FILES ${_qt_private_runtime} DESTINATION "${CMAKE_INSTALL_LIBDIR}")
    set(_qt_patch_names "")
    foreach(source_lib IN LISTS _qt_private_runtime)
        if(NOT IS_SYMLINK "${source_lib}")
            get_filename_component(lib_name "${source_lib}" NAME)
            list(APPEND _qt_patch_names "${lib_name}")
        endif()
    endforeach()
    qt_generate_deploy_script(TARGET gitdock OUTPUT_SCRIPT deploy_script CONTENT "
        qt_deploy_runtime_dependencies(EXECUTABLE \"$<TARGET_FILE:gitdock>\"
            ADDITIONAL_MODULES \"$<TARGET_FILE:Qt6::QXcbIntegrationPlugin>\" \"$<TARGET_FILE:Qt6::QOffscreenIntegrationPlugin>\" GENERATE_QT_CONF)")
    install(SCRIPT "${deploy_script}")
    # Debian-style SDK libraries may have no relative RUNPATH. Patch only
    # Qt objects in our staged package, never the selected SDK or host libs.
    install(CODE "
        set(root \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}\")
        foreach(name IN ITEMS libqxcb.so libqoffscreen.so)
            set(plugin \"\${root}/plugins/platforms/\${name}\")
            if(NOT EXISTS \"\${plugin}\" OR IS_SYMLINK \"\${plugin}\" OR IS_DIRECTORY \"\${plugin}\")
                message(FATAL_ERROR \"Expected a regular bundled platform plugin\")
            endif()
            execute_process(COMMAND \"${GITDOCK_PATCHELF_EXECUTABLE}\" --set-rpath \"$ORIGIN/../../${CMAKE_INSTALL_LIBDIR}\" \"\${plugin}\" RESULT_VARIABLE result)
            if(NOT result EQUAL 0)
                message(FATAL_ERROR \"Could not set bundled platform plugin private runtime path\")
            endif()
        endforeach()
        foreach(lib_name IN ITEMS ${_qt_patch_names})
            set(lib \"\${root}/${CMAKE_INSTALL_LIBDIR}/\${lib_name}\")
            if(NOT EXISTS \"\${lib}\" OR IS_SYMLINK \"\${lib}\" OR IS_DIRECTORY \"\${lib}\")
                message(FATAL_ERROR \"Expected a regular bundled Qt runtime object\")
            endif()
            execute_process(COMMAND \"${GITDOCK_PATCHELF_EXECUTABLE}\" --set-rpath \"$ORIGIN\" \"\${lib}\" RESULT_VARIABLE result)
            if(NOT result EQUAL 0)
                message(FATAL_ERROR \"Could not set bundled Qt private runtime path\")
            endif()
        endforeach()")
else()
    qt_generate_deploy_app_script(TARGET gitdock OUTPUT_SCRIPT deploy_script NO_UNSUPPORTED_PLATFORM_ERROR)
    install(SCRIPT "${deploy_script}")
endif()
if(GITDOCK_PACKAGE_RUNTIME)
    if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
        install(CODE [[
            set(plugin "$ENV{DESTDIR}${CMAKE_INSTALL_PREFIX}/plugins/platforms/libqxcb.so")
            if(NOT EXISTS "${plugin}" OR IS_DIRECTORY "${plugin}")
                message(FATAL_ERROR "The GitDock Linux package is missing its bundled Qt xcb platform plugin: ${plugin}")
            endif()
        ]])
    endif()
    # Include exact build provenance before the final macOS bundle resource
    # seal. Appending it after the loader-consistency ad-hoc signature would
    # leave the candidate's resource envelope different from what was checked.
    if(APPLE AND GITDOCK_ENABLE_FORMAL_CANDIDATE_PACKAGING)
        install(FILES "${CMAKE_CURRENT_BINARY_DIR}/candidate-provenance.json" DESTINATION GitDock.app/Contents/Resources)
    endif()
    if(APPLE)
        find_package(Python3 REQUIRED COMPONENTS Interpreter)
        install(CODE "
            execute_process(COMMAND \"${Python3_EXECUTABLE}\" \"${CMAKE_CURRENT_SOURCE_DIR}/tools/macos_bundle.py\"
                \"\$ENV{DESTDIR}\${CMAKE_INSTALL_PREFIX}/GitDock.app\" RESULT_VARIABLE result)
            if(NOT result EQUAL 0)
                message(FATAL_ERROR \"macOS runtime bundling/audit failed: \${result}\")
            endif()
        ")
    endif()
    if(GITDOCK_ENABLE_FORMAL_CANDIDATE_PACKAGING AND NOT APPLE)
        install(FILES "${CMAKE_CURRENT_BINARY_DIR}/candidate-provenance.json" DESTINATION "${CMAKE_INSTALL_DATADIR}/gitdock")
    endif()
    include(cmake/Packaging.cmake)
endif()
include(CTest)
if(BUILD_TESTING)
    find_package(Qt6 REQUIRED COMPONENTS Test)
    add_executable(task_audit_test desktop/tests/TaskAuditTest.cpp)
    target_link_libraries(task_audit_test PRIVATE gitdock_ui Qt6::Test)
    add_test(NAME task_audit COMMAND task_audit_test)
    add_executable(history_model_test desktop/tests/HistoryModelTest.cpp)
    target_link_libraries(history_model_test PRIVATE gitdock_ui Qt6::Test)
    add_test(NAME history_model COMMAND history_model_test)
    add_executable(worktree_preview_model_test desktop/tests/WorktreePreviewModelTest.cpp)
    target_link_libraries(worktree_preview_model_test PRIVATE gitdock_ui)
    add_test(NAME worktree_preview_model COMMAND worktree_preview_model_test)
    add_executable(workspace_test desktop/tests/WorkspaceTest.cpp)
    target_link_libraries(workspace_test PRIVATE gitdock_ui Qt6::Test)
    # Like the real multi-case flow fixture, force an explicit QtTest file
    # sink: a Windows offscreen GUI child can otherwise exit with no CTest
    # stdout, hiding whether startup or a model/glyph assertion failed.
    add_test(NAME workspace COMMAND "${CMAKE_COMMAND}"
        "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_test>"
        "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace.txt"
        "-DREQUIRE_TEST_LOG=ON"
        -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlow.cmake")
    add_executable(workspace_flow_test desktop/tests/WorkspaceFlowTest.cpp)
    target_link_libraries(workspace_flow_test PRIVATE gitdock_ui Qt6::Test)
    add_dependencies(workspace_flow_test gitdock_core)
    if(APPLE)
        # The application has its own .app directory, the test is a plain executable.
        add_custom_target(workspace_test_core
            COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${CORE_BIN}" "$<TARGET_FILE_DIR:workspace_flow_test>"
            VERBATIM)
        add_dependencies(workspace_test_core gitdock_core)
        add_dependencies(workspace_flow_test workspace_test_core)
    endif()
    # Every discovered Qt test appears in exactly one shard. Preserve each
    # test's own assertions/watchdogs while avoiding monolithic suite timeout.
    # Windows and macOS native process startup and per-fixture filesystem
    # work are slower: keep the same per-shard 160s watchdog and 180s CTest
    # bound, but distribute every discovered test once over smaller serial
    # groups on those platforms. Linux retains its existing partition.
    set(workspace_flow_shard_count 12)
    if(WIN32 OR APPLE)
        set(workspace_flow_shard_count 24)
    endif()
    math(EXPR workspace_flow_last_shard "${workspace_flow_shard_count} - 1")
    # GD041 is registered only on Linux and requires the build-pinned
    # native Git/core boundary. Its actual dual-format rows run in the
    # separate pinned source lane, never in unpinned ordinary shards.
    set(workspace_flow_gd041_exclusion)
    # GD223 is likewise Linux-only, but has six independently pinned
    # first-commit handoff scenario rows, never an unpinned CTest.
    set(workspace_flow_gd223_exclusion)
    # GD226 Linux-only selected-target dual-format fixture is separately pinned.
    set(workspace_flow_gd226_exclusion)
    # GD164-B is likewise Linux-only, with actual build-pinned native
    # inventory and explicit nonplaintext alternative rows.
    set(workspace_flow_gd164_exclusion)
    # GD182-B is Linux-only and requires the separate build-pinned native direction fixture.
    set(workspace_flow_gd182_exclusion)
    set(workspace_flow_gd173_exclusion)
    set(workspace_flow_gd004_exclusion)
    # GD011 selected branch read-only preflight is Linux-only and separately pinned.
    set(workspace_flow_gd011_exclusion)
    set(workspace_flow_gd037_exclusion)
    # GD192-B bounded selected raw comparison is Linux-only and build-pinned.
    set(workspace_flow_gd192_exclusion)
    # GD080-A selected public-key crypto is Linux-only and build-pinned.
    set(workspace_flow_gd080_exclusion)
    # GD214-C actual archive export/selection fixture is Linux-only and build-pinned.
    set(workspace_flow_gd214_exclusion)
    # GD203-C selected recovery conflict lifecycle is Linux-only and build-pinned.
    set(workspace_flow_gd203_exclusion)
    if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
        set(workspace_flow_gd041_exclusion "-DEXCLUDE_GD041=ON")
        set(workspace_flow_gd223_exclusion "-DEXCLUDE_GD223=ON")
        set(workspace_flow_gd226_exclusion "-DEXCLUDE_GD226=ON")
        set(workspace_flow_gd164_exclusion "-DEXCLUDE_GD164=ON")
        set(workspace_flow_gd182_exclusion "-DEXCLUDE_GD182=ON")
        set(workspace_flow_gd173_exclusion "-DEXCLUDE_GD173=ON")
        set(workspace_flow_gd004_exclusion "-DEXCLUDE_GD004=ON")
        set(workspace_flow_gd011_exclusion "-DEXCLUDE_GD011=ON")
        set(workspace_flow_gd037_exclusion "-DEXCLUDE_GD037=ON")
        set(workspace_flow_gd192_exclusion "-DEXCLUDE_GD192=ON")
        set(workspace_flow_gd080_exclusion "-DEXCLUDE_GD080=ON")
        set(workspace_flow_gd214_exclusion "-DEXCLUDE_GD214=ON")
        set(workspace_flow_gd203_exclusion "-DEXCLUDE_GD203=ON")
    endif()
    foreach(shard RANGE 0 ${workspace_flow_last_shard})
        add_test(NAME workspace_flow_${shard} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_${shard}.txt"
            "-DSHARD_INDEX=${shard}" "-DSHARD_COUNT=${workspace_flow_shard_count}" "-DREQUIRE_PREFIX_DISCOVERY=ON" "-DEXCLUDE_GD009=ON" "-DEXCLUDE_GD017=ON" "-DREQUIRE_RETAINED_DISCOVERY=ON" "-DEXCLUDE_GD153=ON" "-DEXCLUDE_GD058=ON" "-DEXCLUDE_GD155=ON" "-DEXCLUDE_GD168=ON" "-DEXCLUDE_GD055=ON" "-DEXCLUDE_GD081=ON" "-DEXCLUDE_GD124=ON" "-DEXCLUDE_GD179=ON" "-DEXCLUDE_GD078=ON" "-DEXCLUDE_GD202=ON" "-DEXCLUDE_GD016=ON" "-DEXCLUDE_GD191=ON" "-DEXCLUDE_GD201=ON" "-DEXCLUDE_GD128=ON" "-DEXCLUDE_GD183=ON" "-DEXCLUDE_GD235=ON" "-DEXCLUDE_GD122=ON"
            ${workspace_flow_gd041_exclusion}
            ${workspace_flow_gd223_exclusion}
            ${workspace_flow_gd226_exclusion}
            ${workspace_flow_gd164_exclusion}
            ${workspace_flow_gd182_exclusion}
            ${workspace_flow_gd173_exclusion}
            ${workspace_flow_gd004_exclusion}
            ${workspace_flow_gd011_exclusion}
            ${workspace_flow_gd037_exclusion}
            ${workspace_flow_gd192_exclusion}
            ${workspace_flow_gd080_exclusion}
            ${workspace_flow_gd214_exclusion}
            ${workspace_flow_gd203_exclusion}
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlow.cmake")
        set_tests_properties(workspace_flow_${shard} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # The one new >200 real-registration catalog fixture is deliberately
    # removed from modulo accounting, not from execution. Each data row gets
    # its own existing 160s child/180s CTest budget, keeping all prior shard
    # membership and order exactly stable on each platform.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_catalog_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_catalog_${format}.txt"
            "-DDEDICATED_FORMAT=${format}" "-DREQUIRE_TEST_LOG=ON"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlow.cmake")
        set_tests_properties(workspace_flow_catalog_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # GD095's genuine 65-object collision/selection/cancel fixture is a
    # distinct dedicated Qt row per object format. Excluding only this new
    # slot from modulo accounting preserves the exact CI102 ordinary groups
    # and the separate existing GD013 catalog rows; no fixture is omitted.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_prefix_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_prefix_${format}.txt"
            "-DDEDICATED_PREFIX_FORMAT=${format}" "-DREQUIRE_TEST_LOG=ON"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlow.cmake")
        set_tests_properties(workspace_flow_prefix_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # The new actual fixed-commit selection row runs separately; no historical
    # ordinary shard membership/order changes and no duplicate ordinary credit.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd009_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd009_${format}.txt"
            "-DGD009_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd009.cmake")
        set_tests_properties(workspace_flow_gd009_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # Exact new GD017 rows are separate, never alter historical modulo cohorts.
    foreach(lane IN ITEMS workbench viewer)
        foreach(format IN ITEMS sha1 sha256)
            add_test(NAME workspace_flow_gd017_${lane}_${format} COMMAND "${CMAKE_COMMAND}"
                "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
                "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd017_${lane}_${format}.txt"
                "-DGD017_LANE=${lane}" "-DGD017_FORMAT=${format}"
                -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd017.cmake")
            set_tests_properties(workspace_flow_gd017_${lane}_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
        endforeach()
    endforeach()
    # The two new credential behavior slots are excluded from old modulo only,
    # and receive four real isolated data rows at the same 160s/180s ceilings.
    foreach(case IN ITEMS credentialSelectedDraftCancelAndAlternateHelperActual componentCacheReturnActualSelectedSettingsAndAudit)
        foreach(format IN ITEMS sha1 sha256)
            add_test(NAME workspace_flow_credential_${case}_${format} COMMAND "${CMAKE_COMMAND}"
                "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
                "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_credential_${case}_${format}.txt"
                "-DCREDENTIAL_CASE=${case}" "-DCREDENTIAL_FORMAT=${format}"
                -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunCredentialSettings.cmake")
            set_tests_properties(workspace_flow_credential_${case}_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
        endforeach()
    endforeach()
    # GD189's genuine two historical reports/selection/audit fixture is a
    # distinct dedicated Qt row per object format. Excluding only this new
    # slot from modulo accounting preserves the exact current ordinary groups
    # and the separate existing GD013 catalog rows; no fixture is omitted.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_retained_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_retained_${format}.txt"
            "-DDEDICATED_RETAINED_FORMAT=${format}" "-DREQUIRE_TEST_LOG=ON"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlow.cmake")
        set_tests_properties(workspace_flow_retained_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # GD168 is a new actual dual-format browser diagnostic passive lifecycle fixture. Its
    # isolated 160s child and 180s CTest preserve all prior modulo ordinals.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd168_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd168_${format}.txt"
            "-DGD168_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd168.cmake")
        set_tests_properties(workspace_flow_gd168_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # GD153 is a new actual dual-format Quilt lifecycle fixture. Its
    # isolated 160s child and 180s CTest preserve all prior modulo ordinals.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd153_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd153_${format}.txt"
            "-DGD153_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd153.cmake")
        set_tests_properties(workspace_flow_gd153_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # New exact actual bundle collision/cancel/private alternate fixture.
    # Its isolated pair preserves all previous ordinary modulo ordinals.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd058_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd058_${format}.txt"
            "-DGD058_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd058.cmake")
        set_tests_properties(workspace_flow_gd058_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # GD155 is a new actual dual-format CVS import preflight lifecycle fixture. Its
    # isolated 160s child and 180s CTest preserve all prior modulo ordinals.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd155_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd155_${format}.txt"
            "-DGD155_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd155.cmake")
        set_tests_properties(workspace_flow_gd155_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # GD055's actual dual-format staged sparse-rule observation has a
    # separate 160s child/180s CTest budget; all prior shard ordinals stay.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd055_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd055_${format}.txt"
            "-DGD055_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd055.cmake")
        set_tests_properties(workspace_flow_gd055_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # GD081-C is one new selected-tag signature metadata lifecycle slot.
    # Separate both formats; preserve every previous ordinary ordinal.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd081_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd081_${format}.txt"
            "-DGD081_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd081.cmake")
        set_tests_properties(workspace_flow_gd081_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # GD124-C is one new selected integrity-object metadata lifecycle slot.
    # Separate both formats; preserve every previous ordinary ordinal.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd124_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd124_${format}.txt"
            "-DGD124_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd124.cmake")
        set_tests_properties(workspace_flow_gd124_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # Actual incoming-intent strategy reselect/cancel/explicit preview row.
    # Dedicated on all platforms; preserve prior ordinary modulo ordinals.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd179_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd179_${format}.txt"
            "-DGD179_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd179.cmake")
        set_tests_properties(workspace_flow_gd179_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # GD078-C is one new conflict reuse candidate lifecycle slot.
    # Separate both formats; preserve every previous ordinary ordinal.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd078_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd078_${format}.txt"
            "-DGD078_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd078.cmake")
        set_tests_properties(workspace_flow_gd078_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # GD202-C is one new selected recovery repository lifecycle slot.
    # Separate both formats; preserve every previous ordinary ordinal.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd202_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd202_${format}.txt"
            "-DGD202_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd202.cmake")
        set_tests_properties(workspace_flow_gd202_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # GD016-A bounded read-only subset is one new saved direct alias preview slot.
    # Separate both formats; preserve every previous ordinary ordinal.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd016_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd016_${format}.txt"
            "-DGD016_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd016.cmake")
        set_tests_properties(workspace_flow_gd016_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # Actual changed staged-file / exact refresh diagnostic fixture.
    # Dedicated on all platforms; preserve every prior ordinary ordinal.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd191_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd191_${format}.txt"
            "-DGD191_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd191.cmake")
        set_tests_properties(workspace_flow_gd191_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # GD201-C is one new selected script-environment diagnostic lifecycle slot.
    # Separate both formats; preserve every previous ordinary ordinal.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd201_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd201_${format}.txt"
            "-DGD201_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd201.cmake")
        set_tests_properties(workspace_flow_gd201_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # GD128-C actual incomplete private pack-refs output refusal slot.
    # Separate both formats; preserve every previous ordinary ordinal.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd128_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd128_${format}.txt"
            "-DGD128_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd128.cmake")
        set_tests_properties(workspace_flow_gd128_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # GD183-B actual current selected merge direction retirement fixture.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd183_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd183_${format}.txt"
            "-DGD183_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd183.cmake")
        set_tests_properties(workspace_flow_gd183_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # GD235-B bounded external actor drift and selected read-only terminal refresh.
    # Actual terminal writes remain unsupported; preserve prior ordinary groups.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd235_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd235_${format}.txt"
            "-DGD235_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd235.cmake")
        set_tests_properties(workspace_flow_gd235_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    # GD122-C actual selected MIDX native verifier rejection and retired receipt.
    foreach(format IN ITEMS sha1 sha256)
        add_test(NAME workspace_flow_gd122_${format} COMMAND "${CMAKE_COMMAND}"
            "-DTEST_EXECUTABLE=$<TARGET_FILE:workspace_flow_test>"
            "-DTEST_LOG=${CMAKE_CURRENT_BINARY_DIR}/workspace_flow_gd122_${format}.txt"
            "-DGD122_FORMAT=${format}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/cmake/RunWorkspaceFlowGd122.cmake")
        set_tests_properties(workspace_flow_gd122_${format} PROPERTIES TIMEOUT 180 ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    endforeach()
    set_tests_properties(history_model workspace task_audit PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")

endif()
