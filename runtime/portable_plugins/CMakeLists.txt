cmake_minimum_required(VERSION 3.16)
# Keep the restricted worker independent of redistributable CRT DLLs and
# avoid requiring a Windows console or interactive window station.
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded$<$<CONFIG:Debug>:Debug>")
project(keytune_portable_plugin_proof LANGUAGES C)

set(QUICKJS_SOURCE_DIR "" CACHE PATH "Verified source checkout of QuickJS-ng v0.18.0")
if(NOT EXISTS "${QUICKJS_SOURCE_DIR}/quickjs.c")
    message(FATAL_ERROR "Pass -DQUICKJS_SOURCE_DIR to an explicitly verified QuickJS-ng checkout")
endif()

# Use an explicit source list rather than inheriting upstream CLI/libc options.
add_library(keytune-proof-engine STATIC
    "${QUICKJS_SOURCE_DIR}/quickjs.c"
    "${QUICKJS_SOURCE_DIR}/dtoa.c"
    "${QUICKJS_SOURCE_DIR}/libregexp.c"
    "${QUICKJS_SOURCE_DIR}/libunicode.c")
target_include_directories(keytune-proof-engine SYSTEM PUBLIC "${QUICKJS_SOURCE_DIR}")
target_compile_definitions(keytune-proof-engine PRIVATE _GNU_SOURCE)
set_target_properties(keytune-proof-engine PROPERTIES C_STANDARD 11 C_STANDARD_REQUIRED ON)
find_package(Threads REQUIRED)
target_link_libraries(keytune-proof-engine PRIVATE Threads::Threads)
if(WIN32)
    target_compile_definitions(keytune-proof-engine PRIVATE WIN32_LEAN_AND_MEAN _WIN32_WINNT=0x0601)
else()
    target_link_libraries(keytune-proof-engine PRIVATE m)
endif()

add_executable(keytune-portable-proof runner.c)
set_target_properties(keytune-portable-proof PROPERTIES C_STANDARD 11 C_STANDARD_REQUIRED ON)
if(WIN32)
    set_target_properties(keytune-portable-proof PROPERTIES WIN32_EXECUTABLE TRUE)
    target_compile_definitions(keytune-portable-proof PRIVATE WIN32_LEAN_AND_MEAN _WIN32_WINNT=0x0601)
else()
    target_compile_definitions(keytune-portable-proof PRIVATE _POSIX_C_SOURCE=200809L)
endif()
target_link_libraries(keytune-portable-proof PRIVATE keytune-proof-engine)

if(WIN32)
    add_executable(keytune-portable-view-launcher windows/launcher.c)
    set_target_properties(keytune-portable-view-launcher PROPERTIES C_STANDARD 11 C_STANDARD_REQUIRED ON)
    target_compile_definitions(keytune-portable-view-launcher PRIVATE KEYTUNE_PRODUCTION_VIEW)
    target_link_libraries(keytune-portable-view-launcher PRIVATE userenv advapi32 ole32)

    add_executable(keytune-portable-view-worker WIN32 runner.c)
    set_target_properties(keytune-portable-view-worker PROPERTIES C_STANDARD 11 C_STANDARD_REQUIRED ON)
    target_compile_definitions(keytune-portable-view-worker PRIVATE
        KEYTUNE_VIEW_ONLY WIN32_LEAN_AND_MEAN _WIN32_WINNT=0x0A00)
    target_link_libraries(keytune-portable-view-worker PRIVATE keytune-proof-engine)
endif()
