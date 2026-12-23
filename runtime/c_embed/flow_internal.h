/* Flow Standalone C99 Runtime — Internal Shared Definitions */
#ifndef FLOW_INTERNAL_H
#define FLOW_INTERNAL_H

#include "flow_runtime.h"
#include "flow_runtime_ext.h"

#include <pthread.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define FLOW_DEFAULT_STEP_LIMIT   ((uint64_t)1000000u)
#define FLOW_DEFAULT_MEMORY_LIMIT ((size_t)(32u * 1024u * 1024u))
#define FLOW_MAX_FFI_ENTRIES      64u

typedef struct {
    char* name;
    FlowFfiFn fn;
} FlowFfiEntry;

struct FlowRuntime {
    pthread_mutex_t lock;
    uint64_t step_limit;
    size_t memory_limit;
    uint32_t capabilities;
    char* last_error;
    FlowFfiEntry ffi_table[FLOW_MAX_FFI_ENTRIES];
    size_t ffi_count;
};

/* Thread-safe error helpers */
void flow_clear_error(FlowRuntime* rt);
void flow_set_error(FlowRuntime* rt, const char* fmt, ...);

/* UTF-8 validator (strict RFC 3629) */
bool flow_validate_utf8(const uint8_t* data, size_t len);

/* Allocation helper */
char* flow_strdup_n(const char* s, size_t n);

/* Growable byte/string buffer */
typedef struct {
    uint8_t* data;
    size_t len;
    size_t cap;
    size_t limit; /* 0 = unlimited */
    bool oom;
} FlowBuf;

void flow_buf_init(FlowBuf* b, size_t limit);
void flow_buf_free(FlowBuf* b);
bool flow_buf_reserve(FlowBuf* b, size_t extra);
bool flow_buf_append(FlowBuf* b, const void* src, size_t n);
bool flow_buf_append_byte(FlowBuf* b, uint8_t c);
bool flow_buf_append_cstr(FlowBuf* b, const char* s);
char* flow_buf_take_cstr(FlowBuf* b);

/* Internal VM & source compiler entrypoints (implemented in flow_vm.c) */
int32_t flow_vm_run_bytecode(
    FlowRuntime* rt,
    const uint8_t* bytes,
    size_t len,
    char** out_stdout
);

int32_t flow_vm_compile_source(
    FlowRuntime* rt,
    const char* source,
    uint8_t** out_bytes,
    size_t* out_len
);

int32_t flow_vm_eval_source(
    FlowRuntime* rt,
    const char* source,
    char** out_stdout
);

#endif /* FLOW_INTERNAL_H */
