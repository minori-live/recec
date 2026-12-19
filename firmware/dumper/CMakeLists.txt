cmake_minimum_required(VERSION 3.25)
project(recec_cc65 LANGUAGES C)

# Build the host tools from mise's pinned source without changing its cache.
set(src "${CC65_SOURCE}/src")
set(CMAKE_RUNTIME_OUTPUT_DIRECTORY_RELEASE "${CMAKE_BINARY_DIR}/bin")
set(CMAKE_C_STANDARD 99)
if(MSVC)
  add_compile_options(/MP4)
endif()

file(GLOB common "${src}/common/*.c")
add_library(cc65_common STATIC ${common})
target_include_directories(cc65_common PUBLIC "${src}/common")
target_compile_definitions(cc65_common PRIVATE BUILD_ID=V2.19)

foreach(tool ca65 ld65)
  file(GLOB sources "${src}/${tool}/*.c")
  add_executable(${tool} ${sources})
  target_link_libraries(${tool} PRIVATE cc65_common)
  if(UNIX)
    target_link_libraries(${tool} PRIVATE m)
  endif()
endforeach()
