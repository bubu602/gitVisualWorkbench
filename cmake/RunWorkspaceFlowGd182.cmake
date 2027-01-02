cmake_minimum_required(VERSION 3.21)
if(DEFINED EXCLUDE_GD037 OR DEFINED GD037_FORMAT)
    message(FATAL_ERROR "Conflicting GD037 selector")
endif()
if(DEFINED EXCLUDE_GD004 OR DEFINED GD004_FORMAT)
    message(FATAL_ERROR "Conflicting GD004 selector")
endif()
if(DEFINED EXCLUDE_GD235 OR DEFINED GD235_FORMAT)
    message(FATAL_ERROR "Conflicting GD235 selector")
endif()
if(DEFINED EXCLUDE_GD011 OR DEFINED GD011_FORMAT)
    message(FATAL_ERROR "Conflicting GD011 selector")
endif()
if(DEFINED GD122_FORMAT OR DEFINED EXCLUDE_GD122)
    message(FATAL_ERROR "Invalid mixed GD122 selector")
endif()
if(DEFINED EXCLUDE_GD203 OR DEFINED GD203_FORMAT)
    message(FATAL_ERROR "Invalid mixed GD203 selector")
endif()
if(DEFINED EXCLUDE_GD173 OR DEFINED GD173_FORMAT)
    message(FATAL_ERROR "Conflicting GD173 selector")
endif()
if(DEFINED GD080_FORMAT OR DEFINED EXCLUDE_GD080)
    message(FATAL_ERROR "Conflicting GD080 selector")
endif()
if(DEFINED EXCLUDE_GD183 OR DEFINED GD183_FORMAT)
    message(FATAL_ERROR "Invalid mixed GD183 selector")
endif()
if(DEFINED EXCLUDE_GD192 OR DEFINED GD192_FORMAT)
    message(FATAL_ERROR "Conflicting GD192 selector")
endif()
if(DEFINED EXCLUDE_GD128 OR DEFINED GD128_FORMAT)
    message(FATAL_ERROR "Conflicting GD128 selector")
endif()
if(DEFINED EXCLUDE_GD214 OR DEFINED GD214_FORMAT)
    message(FATAL_ERROR "Invalid mixed GD214 selector")
endif()
if(DEFINED GD017_LANE)
    message(FATAL_ERROR "Conflicting GD017 selector")
endif()
# Fixed dedicated Linux-only exact selected rebase conflict direction data row.
# Old ordinary cohorts are preserved by separately excluding only this new slot.
if(NOT CMAKE_HOST_SYSTEM_NAME STREQUAL "Linux" OR
   NOT DEFINED TEST_EXECUTABLE OR NOT DEFINED TEST_LOG OR
   NOT DEFINED GD182_FORMAT OR NOT GD182_FORMAT MATCHES "^(sha1|sha256)$" OR
   DEFINED SHARD_INDEX OR DEFINED SHARD_COUNT OR DEFINED DEDICATED_FORMAT OR
   DEFINED DEDICATED_PREFIX_FORMAT OR DEFINED DEDICATED_RETAINED_FORMAT OR
   DEFINED EXCLUDE_GD182 OR DEFINED EXCLUDE_GD041 OR DEFINED EXCLUDE_GD009 OR
   DEFINED EXCLUDE_GD017 OR DEFINED EXCLUDE_GD153 OR
   DEFINED REQUIRE_PREFIX_DISCOVERY OR DEFINED REQUIRE_RETAINED_DISCOVERY OR
   DEFINED EXCLUDE_GD058 OR DEFINED EXCLUDE_GD155 OR DEFINED EXCLUDE_GD168 OR
   DEFINED EXCLUDE_GD055 OR DEFINED EXCLUDE_GD081 OR DEFINED EXCLUDE_GD223 OR DEFINED EXCLUDE_GD179 OR DEFINED EXCLUDE_GD124 OR DEFINED EXCLUDE_GD226 OR DEFINED EXCLUDE_GD164 OR
   DEFINED EXCLUDE_GD078 OR DEFINED EXCLUDE_GD202 OR DEFINED EXCLUDE_GD016 OR DEFINED EXCLUDE_GD191 OR DEFINED EXCLUDE_GD201 OR
   DEFINED GD009_FORMAT OR
   DEFINED GD016_FORMAT OR
   DEFINED GD017_FORMAT OR
   DEFINED GD038_FORMAT OR
   DEFINED GD041_FORMAT OR
   DEFINED GD055_FORMAT OR
   DEFINED GD058_FORMAT OR
   DEFINED GD060_FORMAT OR
   DEFINED GD078_FORMAT OR
   DEFINED GD081_FORMAT OR
   DEFINED GD120_FORMAT OR
   DEFINED GD124_FORMAT OR
   DEFINED GD153_FORMAT OR
   DEFINED GD155_FORMAT OR
   DEFINED GD164_FORMAT OR
   DEFINED GD168_FORMAT OR
   DEFINED GD179_FORMAT OR
   DEFINED GD191_FORMAT OR
   DEFINED GD201_FORMAT OR
   DEFINED GD202_FORMAT OR
   DEFINED GD223_ROW OR
   DEFINED GD226_FORMAT OR
   DEFINED GD234_FORMAT)
    message(FATAL_ERROR "Invalid GD182 dedicated invocation")
endif()
set(selected rebaseConflictNamedDirectionActualSecondPick)
# CMake's non-HEX file(READ) uses text-mode input on Windows and may
# normalize line endings. Compare its normalized result to bounded binary
# chunks, allowing only complete CRLF conversion, never truncation, NUL,
# bare CR or another byte change. The separate raw parser hashes original bytes.
function(read_gd182_qt_text path limit result)
    file(SIZE "${path}" raw_size)
    if(raw_size LESS 1 OR raw_size GREATER limit)
        message(FATAL_ERROR "GD182 diagnostic length differs")
    endif()
    file(SHA256 "${path}" before)
    file(READ "${path}" raw_text)
    string(REPLACE "\r\n" "\n" normalized "${raw_text}")
    if(normalized MATCHES "\r" OR NOT normalized MATCHES "\n$")
        message(FATAL_ERROR "Malformed GD182 diagnostic line termination")
    endif()
    string(HEX "${normalized}" expected_hex)
    string(LENGTH "${expected_hex}" expected_size)
    set(offset 0)
    set(text_offset 0)
    set(carry "")
    while(offset LESS raw_size)
        file(READ "${path}" chunk OFFSET ${offset} LIMIT 8192 HEX)
        string(LENGTH "${chunk}" hex_size)
        math(EXPR chunk_size "${hex_size}/2")
        math(EXPR offset "${offset}+${chunk_size}")
        math(EXPR odd "${hex_size}%2")
        if(odd OR chunk_size LESS 1 OR offset GREATER raw_size)
            message(FATAL_ERROR "Malformed GD182 binary diagnostic chunk")
        endif()
        set(chunk "${carry}${chunk}")
        set(carry "")
        # Every chunk is byte-aligned; carry only a final CR so a CRLF split
        # across the chunk boundary is checked as one complete terminator.
        if(chunk MATCHES "0d$")
            string(LENGTH "${chunk}" chunk_hex_size)
            math(EXPR keep "${chunk_hex_size}-2")
            string(SUBSTRING "${chunk}" 0 ${keep} chunk)
            set(carry "0d")
        endif()
        if(NOT chunk STREQUAL "")
            string(REGEX REPLACE "([0-9a-f][0-9a-f])" "\\1;" pairs "${chunk}")
            if(pairs MATCHES "00;")
                message(FATAL_ERROR "Embedded NUL in GD182 diagnostic")
            endif()
            string(REPLACE "0d;0a;" "0a;" pairs "${pairs}")
            if(pairs MATCHES "0d;")
                message(FATAL_ERROR "Bare CR in GD182 diagnostic")
            endif()
            string(REPLACE ";" "" normalized_chunk "${pairs}")
            string(LENGTH "${normalized_chunk}" chunk_chars)
            math(EXPR next "${text_offset}+${chunk_chars}")
            if(next GREATER expected_size)
                message(FATAL_ERROR "GD182 text lost raw diagnostic bytes")
            endif()
            string(SUBSTRING "${expected_hex}" ${text_offset} ${chunk_chars} expected_chunk)
            if(NOT normalized_chunk STREQUAL expected_chunk)
                message(FATAL_ERROR "GD182 diagnostic text differs from exact binary bytes")
            endif()
            set(text_offset ${next})
        endif()
    endwhile()
    file(SHA256 "${path}" after)
    if(NOT carry STREQUAL "" OR NOT text_offset EQUAL expected_size OR NOT before STREQUAL after)
        message(FATAL_ERROR "GD182 raw diagnostic changed or incomplete")
    endif()
    set(${result} "${normalized}" PARENT_SCOPE)
endfunction()
set(listing "${TEST_LOG}.functions")
file(REMOVE "${listing}" "${TEST_LOG}")
execute_process(COMMAND "${TEST_EXECUTABLE}" --gitdock-list-tests "${listing}" RESULT_VARIABLE discover TIMEOUT 15)
if(NOT "${discover}" STREQUAL "0" OR NOT EXISTS "${listing}")
    message(FATAL_ERROR "Qt test discovery failed: ${discover}")
endif()
read_gd182_qt_text("${listing}" 65536 listing_text)
if(listing_text MATCHES "\n\n|^\n|;")
    message(FATAL_ERROR "Malformed GD182 discovery bytes")
endif()
string(REGEX REPLACE "\n$" "" listing_body "${listing_text}")
string(REPLACE "\n" ";" all_cases "${listing_body}")
set(seen)
foreach(case IN LISTS all_cases)
    if(NOT case MATCHES "^[A-Za-z][A-Za-z0-9_]*$" OR case IN_LIST seen)
        message(FATAL_ERROR "Malformed or duplicate discovered test")
    endif()
    list(APPEND seen "${case}")
endforeach()
if(NOT selected IN_LIST seen)
    message(FATAL_ERROR "Required dedicated GD182 test was not discovered")
endif()
message("Workspace exact dedicated GD182 Qt row: ${selected}:${GD182_FORMAT}")
execute_process(COMMAND "${TEST_EXECUTABLE}" -o "${TEST_LOG},txt" -v1 "${selected}:${GD182_FORMAT}"
    RESULT_VARIABLE test_result TIMEOUT 160)
if(NOT EXISTS "${TEST_LOG}")
    message(FATAL_ERROR "GD182 required Qt diagnostic missing: ${test_result}")
endif()
read_gd182_qt_text("${TEST_LOG}" 33554432 row_output)
message("${row_output}")
if(NOT "${test_result}" STREQUAL "0")
    message(FATAL_ERROR "GD182 workspace_flow failed: ${test_result}")
endif()
set(start_marker "********* Start testing of WorkspaceFlowTest *********\n")
set(finish_marker "********* Finished testing of WorkspaceFlowTest *********\n")
string(FIND "${row_output}" "${start_marker}" first_start)
string(FIND "${row_output}" "${start_marker}" last_start REVERSE)
string(FIND "${row_output}" "${finish_marker}" first_finish)
string(FIND "${row_output}" "${finish_marker}" last_finish REVERSE)
string(LENGTH "${row_output}" frame_length)
string(LENGTH "${finish_marker}" finish_length)
math(EXPR expected_finish "${frame_length}-${finish_length}")
if(NOT first_start EQUAL 0 OR NOT last_start EQUAL 0 OR NOT first_finish EQUAL expected_finish OR NOT last_finish EQUAL expected_finish OR expected_finish LESS 1)
    message(FATAL_ERROR "GD182 exact Qt frame missing, repeated or not outermost")
endif()
string(REGEX MATCHALL "(^|\n)[ \t]*((PASS!?|FAIL!?|SKIP!?|QFATAL!?|XFAIL!?|XPASS!?|BPASS!?|BFAIL!?|BXFAIL!?|BXPASS!?|BSKIP!?)[ \t]*:[^\n]*|Totals:[^\n]*)" terminals "${row_output}")
list(LENGTH terminals terminal_count)
if(NOT terminal_count EQUAL 4)
    message(FATAL_ERROR "GD182 exact lifecycle count differs")
endif()
list(GET terminals 0 init)
list(GET terminals 1 row)
list(GET terminals 2 cleanup)
list(GET terminals 3 total)
foreach(field IN ITEMS init row cleanup total)
    string(REGEX REPLACE "^\n" "" ${field} "${${field}}")
endforeach()
if(NOT init MATCHES "^PASS[ \t]*:[ \t]*WorkspaceFlowTest::initTestCase\\(\\)$" OR
   NOT row MATCHES "^PASS[ \t]*:[ \t]*WorkspaceFlowTest::${selected}\\(${GD182_FORMAT}\\)$" OR
   NOT cleanup MATCHES "^PASS[ \t]*:[ \t]*WorkspaceFlowTest::cleanupTestCase\\(\\)$" OR
   NOT total MATCHES "^Totals: 3 passed, 0 failed, 0 skipped, 0 blacklisted, [0-9]+ms$")
    message(FATAL_ERROR "GD182 exact lifecycle or selected format differs")
endif()
set(expected_tail "${total}\n${finish_marker}")
string(LENGTH "${expected_tail}" tail_length)
math(EXPR tail_offset "${frame_length}-${tail_length}")
if(tail_offset LESS 0)
    message(FATAL_ERROR "GD182 exact Totals/final frame missing")
endif()
string(SUBSTRING "${row_output}" ${tail_offset} ${tail_length} actual_tail)
if(NOT actual_tail STREQUAL expected_tail)
    message(FATAL_ERROR "GD182 exact Totals must immediately precede final frame")
endif()
string(REGEX MATCH "[0-9]+ms$" elapsed "${total}")
string(REGEX REPLACE "ms$" "" elapsed "${elapsed}")
string(LENGTH "${elapsed}" elapsed_digits)
if(elapsed_digits GREATER 6 OR elapsed GREATER 160000)
    message(FATAL_ERROR "GD182 exact reported time exceeds child budget")
endif()
