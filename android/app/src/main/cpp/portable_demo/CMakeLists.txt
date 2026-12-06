cmake_minimum_required(VERSION 3.22.1)
project(keytune_portable_demo LANGUAGES C)

# The exact release already used by the CI runner proof. No updater or native
# package loader is present in the app; this happens only at APK build time.
include(FetchContent)
set(QUICKJS_COMMIT "d7215b0ad3fc2c562e8317fd9bca058fd4863804")
FetchContent_Declare(quickjs_demo_src
    URL "https://codeload.github.com/quickjs-ng/quickjs/tar.gz/${QUICKJS_COMMIT}"
    URL_HASH SHA256=a49defe70cbcae9226d9fac025af116e87ebae2440dcff1ca3c80b79e1cdef0b
    TLS_VERIFY TRUE)
FetchContent_GetProperties(quickjs_demo_src)
if(NOT quickjs_demo_src_POPULATED)
    FetchContent_Populate(quickjs_demo_src)
endif()

add_library(keytune_portable_demo SHARED
    demo_jni.c
    "${quickjs_demo_src_SOURCE_DIR}/quickjs.c"
    "${quickjs_demo_src_SOURCE_DIR}/dtoa.c"
    "${quickjs_demo_src_SOURCE_DIR}/libregexp.c"
    "${quickjs_demo_src_SOURCE_DIR}/libunicode.c")
target_include_directories(keytune_portable_demo SYSTEM PRIVATE "${quickjs_demo_src_SOURCE_DIR}")
target_compile_definitions(keytune_portable_demo PRIVATE _GNU_SOURCE)
set_target_properties(keytune_portable_demo PROPERTIES
    C_STANDARD 11 C_STANDARD_REQUIRED ON C_VISIBILITY_PRESET hidden)
target_link_options(keytune_portable_demo PRIVATE "-Wl,-z,max-page-size=16384")
target_link_libraries(keytune_portable_demo PRIVATE m)
