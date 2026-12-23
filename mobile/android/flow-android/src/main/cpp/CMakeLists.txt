cmake_minimum_required(VERSION 3.22.1)
project(flow_jni C)

set(FLOW_REPO_ROOT "${CMAKE_CURRENT_LIST_DIR}/../../../../..")
set(FLOW_C_EMBED_DIR "${FLOW_REPO_ROOT}/runtime/c_embed")

# Build libflow.so directly from the zero-Rust C99 embeddable runtime.
add_library(flow SHARED
    "${FLOW_C_EMBED_DIR}/flow_api.c"
    "${FLOW_C_EMBED_DIR}/flow_vm.c"
    "${FLOW_C_EMBED_DIR}/flow_json.c"
    "${FLOW_C_EMBED_DIR}/flow_net.c"
    "${FLOW_C_EMBED_DIR}/flow_threads.c"
)
target_include_directories(flow PUBLIC
    "${FLOW_REPO_ROOT}/include"
    "${FLOW_C_EMBED_DIR}"
)
target_compile_options(flow PRIVATE
    -std=c99
    -D_POSIX_C_SOURCE=200809L
    -Wall
    -Wextra
    -Werror
    -O2
    -fPIC
)
if(NOT ANDROID)
    target_link_libraries(flow PRIVATE pthread)
endif()

add_library(flow_jni SHARED flow_jni.c)
target_include_directories(flow_jni PRIVATE "${FLOW_REPO_ROOT}/include")
target_link_libraries(flow_jni PRIVATE flow)
