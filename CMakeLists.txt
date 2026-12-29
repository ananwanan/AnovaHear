cmake_minimum_required(VERSION 3.21)
project(AnovaHear LANGUAGES CXX)

find_program(CARGO cargo REQUIRED)

# Give this build its own Cargo artifacts. Ask Cargo to check its dependency
# graph on every build. The byproduct is also a file dependency of the link.
set(cargo_dir "${CMAKE_CURRENT_BINARY_DIR}/cargo")
set(profile "$<IF:$<CONFIG:Debug>,dev,release>")
set(artifact_dir "${cargo_dir}/$<IF:$<CONFIG:Debug>,debug,release>")
set(ffi "${artifact_dir}/${CMAKE_STATIC_LIBRARY_PREFIX}anovahear_ffi${CMAKE_STATIC_LIBRARY_SUFFIX}")
add_custom_target(cargo_ffi
    COMMAND "${CARGO}" build --locked -p anovahear-ffi
            --profile "${profile}" --target-dir "${cargo_dir}"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    BYPRODUCTS "${ffi}"
    VERBATIM)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
add_library(anovahear_abi INTERFACE)
add_dependencies(anovahear_abi cargo_ffi)
target_include_directories(anovahear_abi INTERFACE include)
target_link_libraries(anovahear_abi INTERFACE "${ffi}")

# Native dependencies reported by cargo rustc -- --print=native-static-libs.
if(MSVC)
    # Cargo links the non-debug dynamic CRT in both profiles.
    set(CMAKE_MSVC_RUNTIME_LIBRARY MultiThreadedDLL)
    target_link_libraries(anovahear_abi INTERFACE kernel32 ntdll userenv ws2_32 dbghelp synchronization)
elseif(CMAKE_SYSTEM_NAME STREQUAL "Linux")
    target_link_libraries(anovahear_abi INTERFACE gcc_s util rt pthread m dl c)
else()
    message(FATAL_ERROR "M0 host integration requires MSVC or Linux with GNU libraries")
endif()

enable_testing()
add_executable(m0_consumer tests/cpp/m0.cpp)
target_link_libraries(m0_consumer PRIVATE anovahear_abi)
add_test(NAME m0_cpp_abi COMMAND m0_consumer)

add_library(m2_stream STATIC src/m2/bridge.cpp src/m2/session.cpp src/m2/trace.cpp)
target_include_directories(m2_stream PUBLIC src/m2)
target_link_libraries(m2_stream PUBLIC anovahear_abi)
if(MSVC)
    target_compile_options(m2_stream PUBLIC /W4 /permissive-)
else()
    target_compile_options(m2_stream PUBLIC -Wall -Wextra -Wpedantic)
endif()

foreach(test IN ITEMS bridge session trace)
    add_executable(m2_${test}_test tests/cpp/m2_${test}.cpp)
    target_link_libraries(m2_${test}_test PRIVATE m2_stream)
    add_test(NAME m2_${test} COMMAND m2_${test}_test)
endforeach()

add_executable(m6_abi_test tests/cpp/m6_abi.cpp)
target_link_libraries(m6_abi_test PRIVATE anovahear_abi)
add_test(NAME m6_abi COMMAND m6_abi_test)

add_executable(m6_route_test tests/cpp/m6_route.cpp)
target_link_libraries(m6_route_test PRIVATE m2_stream)
add_test(NAME m6_route COMMAND m6_route_test)

add_library(m7_mobile STATIC src/m7/mobile.cpp)
target_include_directories(m7_mobile PUBLIC src/m7)
target_link_libraries(m7_mobile PUBLIC m2_stream)
add_executable(m7_test tests/cpp/m7.cpp)
target_link_libraries(m7_test PRIVATE m7_mobile)
add_test(NAME m7_mobile COMMAND m7_test)

add_executable(m76_input_test tests/cpp/m76_input.cpp)
target_include_directories(m76_input_test PRIVATE mobile/android-app/src/main/cpp)
add_test(NAME m76_input COMMAND m76_input_test)

add_library(m75_duplex STATIC src/m75/duplex.cpp)
target_include_directories(m75_duplex PUBLIC src/m75)
target_link_libraries(m75_duplex PUBLIC m2_stream)
foreach(test IN ITEMS dsp duplex)
    add_executable(m75_${test}_test tests/cpp/m75_${test}.cpp)
    target_link_libraries(m75_${test}_test PRIVATE m75_duplex)
    add_test(NAME m75_${test} COMMAND m75_${test}_test)
endforeach()

option(ANOVAHEAR_ALSA "Build the isolated USB bench adapter for Linux" OFF)
if(ANOVAHEAR_ALSA)
    if(NOT CMAKE_SYSTEM_NAME STREQUAL "Linux")
        message(FATAL_ERROR "The ALSA adapter requires Linux")
    endif()
    find_package(ALSA REQUIRED)
    add_executable(anovahear-pi src/m75/main.cpp src/m75/alsa.cpp)
    target_link_libraries(anovahear-pi PRIVATE m75_duplex ALSA::ALSA)
    add_test(NAME m75_requires_opt_in
        COMMAND "${CMAKE_COMMAND}" "-DPI=$<TARGET_FILE:anovahear-pi>"
                -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/cpp/m75_cli.cmake")

    # The private null PCM fixture is absent from the bench executable.
    add_executable(m75_alsa_test tests/cpp/m75_alsa.cpp src/m75/alsa.cpp)
    target_compile_definitions(m75_alsa_test PRIVATE ANOVAHEAR_ALSA_TEST)
    target_link_libraries(m75_alsa_test PRIVATE m75_duplex ALSA::ALSA)
    add_test(NAME m75_alsa COMMAND m75_alsa_test)
endif()

# Optional wall-clock measurements are separate from deterministic CI checks.
add_executable(m2_simulate tests/cpp/m2_simulate.cpp)
target_link_libraries(m2_simulate PRIVATE m2_stream)

if(WIN32)
    add_executable(anovahear-stream src/m2/wasapi.cpp)
    target_link_libraries(anovahear-stream PRIVATE m2_stream ole32 uuid avrt)
    add_executable(m2_format_test tests/cpp/m2_format.cpp)
    target_include_directories(m2_format_test PRIVATE src/m2)
    target_link_libraries(m2_format_test PRIVATE uuid)
    add_test(NAME m2_format COMMAND m2_format_test)
    add_test(NAME m2_requires_opt_in
        COMMAND "${CMAKE_COMMAND}" "-DSTREAM=$<TARGET_FILE:anovahear-stream>"
                -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/cpp/m2_cli.cmake")
endif()
