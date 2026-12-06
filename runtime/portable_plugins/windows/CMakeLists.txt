cmake_minimum_required(VERSION 3.16)
project(keytune_portable_windows_fixture LANGUAGES C)

if(NOT WIN32)
    message(FATAL_ERROR "This launcher requires Win32")
endif()

add_executable(keytune-portable-fixture-launcher launcher.c)
set_target_properties(keytune-portable-fixture-launcher PROPERTIES C_STANDARD 11 C_STANDARD_REQUIRED ON)
target_link_libraries(keytune-portable-fixture-launcher PRIVATE userenv advapi32 ole32)
