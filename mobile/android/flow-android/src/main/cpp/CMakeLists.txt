cmake_minimum_required(VERSION 3.22.1)
project(flow_jni C)

set(FLOW_REPO_ROOT "${CMAKE_CURRENT_LIST_DIR}/../../../../..")
set(FLOW_PREBUILT_LIB "${CMAKE_CURRENT_LIST_DIR}/../jniLibs/${ANDROID_ABI}/libflow.so")

add_library(flow SHARED IMPORTED)
set_target_properties(flow PROPERTIES IMPORTED_LOCATION "${FLOW_PREBUILT_LIB}")

add_library(flow_jni SHARED flow_jni.c)
target_include_directories(flow_jni PRIVATE "${FLOW_REPO_ROOT}/include")
target_link_libraries(flow_jni PRIVATE flow)
