cmake_minimum_required(VERSION 3.21)
project(AnovaHear LANGUAGES CXX OBJCXX)

if(NOT CMAKE_SYSTEM_NAME STREQUAL "iOS" OR NOT EXISTS "${ANOVA_FFI}")
    message(FATAL_ERROR "Use bash mobile/ios/build.sh with Xcode and rustup")
endif()
set(root "${CMAKE_CURRENT_SOURCE_DIR}/../..")
add_executable(AnovaHear MACOSX_BUNDLE App.mm
    "${root}/src/m2/bridge.cpp" "${root}/src/m7/mobile.cpp")
set_target_properties(AnovaHear PROPERTIES
    MACOSX_BUNDLE_INFO_PLIST "${CMAKE_CURRENT_SOURCE_DIR}/Info.plist"
    CXX_STANDARD 17 OBJCXX_STANDARD 17
    XCODE_ATTRIBUTE_CLANG_ENABLE_OBJC_ARC YES
    XCODE_ATTRIBUTE_PRODUCT_BUNDLE_IDENTIFIER org.anovahear.bench
    XCODE_ATTRIBUTE_TARGETED_DEVICE_FAMILY "1,2")
target_compile_options(AnovaHear PRIVATE -Wall -Wextra)
target_include_directories(AnovaHear PRIVATE "${root}/include" "${root}/src/m2" "${root}/src/m7")
target_link_libraries(AnovaHear PRIVATE "${ANOVA_FFI}"
    "-framework UIKit" "-framework Foundation" "-framework AVFAudio"
    "-framework AudioToolbox" "-framework Security" "-framework CoreFoundation"
    iconv resolv)
