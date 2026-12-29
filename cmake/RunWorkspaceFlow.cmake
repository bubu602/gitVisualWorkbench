# Windows GUI-subsystem QtTest can leave CTest stdout empty even when a
# real assertion fails. Use an explicit QtTest text sink, then publish it.
if(NOT DEFINED TEST_EXECUTABLE OR NOT DEFINED TEST_LOG)
    message(FATAL_ERROR "Missing workspace flow test invocation")
endif()
file(REMOVE "${TEST_LOG}")
execute_process(COMMAND "${TEST_EXECUTABLE}" -o "${TEST_LOG},txt" -v1
    RESULT_VARIABLE test_result TIMEOUT 175)
if(EXISTS "${TEST_LOG}")
    file(READ "${TEST_LOG}" test_output)
    message("${test_output}")
else()
    message("QtTest did not produce its diagnostic file.")
endif()
if(NOT "${test_result}" STREQUAL "0")
    message(FATAL_ERROR "workspace_flow failed: ${test_result}")
endif()
