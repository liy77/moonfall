cmake_minimum_required(VERSION 3.24)
set(CMAKE_OSX_DEPLOYMENT_TARGET "16.0" CACHE STRING "Minimum iOS version")
set(CMAKE_OSX_ARCHITECTURES "arm64" CACHE STRING "Mikasa object architecture")
project(MoonFallPhone LANGUAGES C OBJC OBJCXX)
if(NOT CMAKE_SYSTEM_NAME STREQUAL "iOS" OR NOT CMAKE_OSX_ARCHITECTURES STREQUAL "arm64")
    message(FATAL_ERROR "Use an iOS arm64 toolchain, one build directory per Apple SDK")
endif()
set(PROJECTS "${CMAKE_CURRENT_SOURCE_DIR}/../../../Projects" CACHE PATH "Primary checkouts")
set(MOCIDA "${PROJECTS}/mocida" CACHE PATH "Mocida root")
set(MIKASA "${PROJECTS}/mikasa" CACHE PATH "Mikasa root")
find_program(MIKASA_CLI mikasa HINTS "${MIKASA}/target/release" "${MIKASA}/target/debug" REQUIRED)
if(CMAKE_OSX_SYSROOT MATCHES "[Ss]imulator")
    set(triple ios-simulator-arm64)
else()
    set(triple ios-arm64)
endif()
set(obj "${CMAKE_CURRENT_BINARY_DIR}/${triple}.o")
add_custom_command(OUTPUT "${obj}"
    # The direct compiler refuses to overwrite an existing object.
    COMMAND "${CMAKE_COMMAND}" -E rm -f "${obj}.next"
    COMMAND "${MIKASA_CLI}" build --backend native --target "${triple}" "${CMAKE_CURRENT_SOURCE_DIR}/voice.mika" -o "${obj}.next"
    COMMAND "${CMAKE_COMMAND}" -E rename "${obj}.next" "${obj}"
    DEPENDS voice.mika "${MIKASA_CLI}" VERBATIM)
set_source_files_properties("${obj}" PROPERTIES EXTERNAL_OBJECT TRUE GENERATED TRUE)
add_subdirectory("${MOCIDA}/mocida/src/native" mocida-native EXCLUDE_FROM_ALL)
set(luna "${CMAKE_CURRENT_SOURCE_DIR}/../../ui/assets/luna")
set(images "${luna}/0.png" "${luna}/talk-0.png")
set_source_files_properties(${images} PROPERTIES MACOSX_PACKAGE_LOCATION Resources)
add_executable(MoonFall MACOSX_BUNDLE entry.m speech.m "${obj}" ${images}
    "${MIKASA}/crates/astra-vm/runtime/mikasa_aot_rt.c")
set_source_files_properties(entry.m speech.m PROPERTIES COMPILE_OPTIONS "-fobjc-arc")
target_link_libraries(MoonFall PRIVATE mocida_native "-framework AVFoundation" "-framework UIKit")
set_target_properties(MoonFall PROPERTIES
    LINKER_LANGUAGE OBJCXX
    MACOSX_BUNDLE_INFO_PLIST "${CMAKE_CURRENT_SOURCE_DIR}/Info.plist.in"
    XCODE_ATTRIBUTE_PRODUCT_BUNDLE_IDENTIFIER "org.moonfall.voice"
    XCODE_ATTRIBUTE_TARGETED_DEVICE_FAMILY "1,2"
    XCODE_ATTRIBUTE_SUPPORTS_MACCATALYST NO)
