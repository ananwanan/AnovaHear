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

add_executable(m0_consumer tests/cpp/m0.cpp)
add_dependencies(m0_consumer cargo_ffi)
set_target_properties(m0_consumer PROPERTIES
    CXX_STANDARD 17 CXX_STANDARD_REQUIRED ON CXX_EXTENSIONS OFF)
target_include_directories(m0_consumer PRIVATE include)
target_link_libraries(m0_consumer PRIVATE "${ffi}")

# Native dependencies reported by cargo rustc -- --print=native-static-libs.
if(MSVC)
    # Cargo links the non-debug dynamic CRT in both profiles.
    set_property(TARGET m0_consumer PROPERTY MSVC_RUNTIME_LIBRARY MultiThreadedDLL)
    target_link_libraries(m0_consumer PRIVATE kernel32 ntdll userenv ws2_32 dbghelp synchronization)
elseif(CMAKE_SYSTEM_NAME STREQUAL "Linux")
    target_link_libraries(m0_consumer PRIVATE gcc_s util rt pthread m dl c)
else()
    message(FATAL_ERROR "M0 host integration requires MSVC or Linux with GNU libraries")
endif()

enable_testing()
add_test(NAME m0_cpp_abi COMMAND m0_consumer)
