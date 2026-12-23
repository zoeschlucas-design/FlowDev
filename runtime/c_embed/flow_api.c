/* Flow Standalone C99 Runtime — Public C-ABI, Lifecycle, Config & FFI */
#include "flow_internal.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const char FLOW_VERSION_STR[] = "2.0.0";
static const char FLOW_NULL_HANDLE_ERR[] = "Flow runtime handle is null";
static const char FLOW_EMPTY_STR[] = "";

char* flow_strdup_n(const char* s, size_t n) {
    char* out = (char*)malloc(n + 1u);
    if (!out) {
        return NULL;
    }
    if (n > 0u) {
        memcpy(out, s, n);
    }
    out[n] = '\0';
    return out;
}

bool flow_validate_utf8(const uint8_t* s, size_t len) {
    size_t i = 0u;
    while (i < len) {
        uint8_t c = s[i];
        if (c < 0x80u) {
            i += 1u;
        } else if ((c & 0xE0u) == 0xC0u) {
            if (i + 1u >= len) return false;
            uint8_t c1 = s[i + 1u];
            if ((c1 & 0xC0u) != 0x80u) return false;
            uint32_t cp = ((uint32_t)(c & 0x1Fu) << 6) | (uint32_t)(c1 & 0x3Fu);
            if (cp < 0x80u) return false;
            i += 2u;
        } else if ((c & 0xF0u) == 0xE0u) {
            if (i + 2u >= len) return false;
            uint8_t c1 = s[i + 1u], c2 = s[i + 2u];
            if ((c1 & 0xC0u) != 0x80u || (c2 & 0xC0u) != 0x80u) return false;
            uint32_t cp = ((uint32_t)(c & 0x0Fu) << 12) |
                          ((uint32_t)(c1 & 0x3Fu) << 6) |
                          (uint32_t)(c2 & 0x3Fu);
            if (cp < 0x800u || (cp >= 0xD800u && cp <= 0xDFFFu)) return false;
            i += 3u;
        } else if ((c & 0xF8u) == 0xF0u) {
            if (i + 3u >= len) return false;
            uint8_t c1 = s[i + 1u], c2 = s[i + 2u], c3 = s[i + 3u];
            if ((c1 & 0xC0u) != 0x80u || (c2 & 0xC0u) != 0x80u || (c3 & 0xC0u) != 0x80u) {
                return false;
            }
            uint32_t cp = ((uint32_t)(c & 0x07u) << 18) |
                          ((uint32_t)(c1 & 0x3Fu) << 12) |
                          ((uint32_t)(c2 & 0x3Fu) << 6) |
                          (uint32_t)(c3 & 0x3Fu);
            if (cp < 0x10000u || cp > 0x10FFFFu) return false;
            i += 4u;
        } else {
            return false;
        }
    }
    return true;
}

void flow_buf_init(FlowBuf* b, size_t limit) {
    b->data = NULL;
    b->len = 0u;
    b->cap = 0u;
    b->limit = limit;
    b->oom = false;
}

void flow_buf_free(FlowBuf* b) {
    free(b->data);
    b->data = NULL;
    b->len = 0u;
    b->cap = 0u;
}

bool flow_buf_reserve(FlowBuf* b, size_t extra) {
    if (b->oom) return false;
    if (extra > SIZE_MAX - b->len - 1u) {
        b->oom = true;
        return false;
    }
    size_t needed = b->len + extra + 1u;
    if (b->limit > 0u && needed > b->limit + 1u) {
        b->oom = true;
        return false;
    }
    if (needed <= b->cap) {
        return true;
    }
    size_t new_cap = b->cap ? b->cap : 64u;
    while (new_cap < needed) {
        if (new_cap > SIZE_MAX / 2u) {
            new_cap = needed;
            break;
        }
        new_cap *= 2u;
    }
    uint8_t* next = (uint8_t*)realloc(b->data, new_cap);
    if (!next) {
        b->oom = true;
        return false;
    }
    b->data = next;
    b->cap = new_cap;
    return true;
}

bool flow_buf_append(FlowBuf* b, const void* src, size_t n) {
    if (n == 0u) return !b->oom;
    if (!flow_buf_reserve(b, n)) return false;
    memcpy(b->data + b->len, src, n);
    b->len += n;
    b->data[b->len] = '\0';
    return true;
}

bool flow_buf_append_byte(FlowBuf* b, uint8_t c) {
    if (!flow_buf_reserve(b, 1u)) return false;
    b->data[b->len++] = c;
    b->data[b->len] = '\0';
    return true;
}

bool flow_buf_append_cstr(FlowBuf* b, const char* s) {
    return flow_buf_append(b, s, strlen(s));
}

char* flow_buf_take_cstr(FlowBuf* b) {
    if (!b->data) {
        char* empty = (char*)malloc(1u);
        if (empty) empty[0] = '\0';
        return empty;
    }
    b->data[b->len] = '\0';
    char* out = (char*)b->data;
    b->data = NULL;
    b->len = 0u;
    b->cap = 0u;
    return out;
}

void flow_clear_error(FlowRuntime* rt) {
    if (!rt) return;
    pthread_mutex_lock(&rt->lock);
    free(rt->last_error);
    rt->last_error = NULL;
    pthread_mutex_unlock(&rt->lock);
}

void flow_set_error(FlowRuntime* rt, const char* fmt, ...) {
    if (!rt || !fmt) return;
    char buf[1024];
    va_list ap;
    va_start(ap, fmt);
    int n = vsnprintf(buf, sizeof(buf), fmt, ap);
    va_end(ap);
    if (n < 0) {
        buf[0] = '\0';
    } else if ((size_t)n >= sizeof(buf)) {
        buf[sizeof(buf) - 1u] = '\0';
    }
    char* copy = flow_strdup_n(buf, strlen(buf));
    pthread_mutex_lock(&rt->lock);
    free(rt->last_error);
    rt->last_error = copy;
    pthread_mutex_unlock(&rt->lock);
}

FlowRuntime* flow_runtime_create(void) {
    FlowRuntime* rt = (FlowRuntime*)calloc(1u, sizeof(FlowRuntime));
    if (!rt) return NULL;
    if (pthread_mutex_init(&rt->lock, NULL) != 0) {
        free(rt);
        return NULL;
    }
    rt->step_limit = FLOW_DEFAULT_STEP_LIMIT;
    rt->memory_limit = FLOW_DEFAULT_MEMORY_LIMIT;
    rt->capabilities = FLOW_CAP_NONE;
    rt->last_error = NULL;
    rt->ffi_count = 0u;
    return rt;
}

void flow_runtime_destroy(FlowRuntime* rt) {
    if (!rt) return;
    for (size_t i = 0u; i < rt->ffi_count; ++i) {
        free(rt->ffi_table[i].name);
    }
    free(rt->last_error);
    pthread_mutex_destroy(&rt->lock);
    free(rt);
}

const char* flow_runtime_version(void) {
    return FLOW_VERSION_STR;
}

const char* flow_runtime_last_error(const FlowRuntime* rt) {
    if (!rt) return FLOW_NULL_HANDLE_ERR;
    return rt->last_error ? rt->last_error : FLOW_EMPTY_STR;
}

void flow_runtime_free_string(char* ptr) {
    free(ptr);
}

void flow_runtime_free_bytes(uint8_t* ptr, size_t len) {
    (void)len;
    free(ptr);
}

int32_t flow_runtime_set_step_limit(FlowRuntime* rt, uint64_t step_limit) {
    if (!rt) return FLOW_ERR_NULL_POINTER;
    pthread_mutex_lock(&rt->lock);
    rt->step_limit = step_limit == 0u ? FLOW_DEFAULT_STEP_LIMIT : step_limit;
    pthread_mutex_unlock(&rt->lock);
    return FLOW_OK;
}

int32_t flow_runtime_set_memory_limit(FlowRuntime* rt, size_t memory_limit_bytes) {
    if (!rt) return FLOW_ERR_NULL_POINTER;
    pthread_mutex_lock(&rt->lock);
    rt->memory_limit = memory_limit_bytes == 0u ? FLOW_DEFAULT_MEMORY_LIMIT : memory_limit_bytes;
    pthread_mutex_unlock(&rt->lock);
    return FLOW_OK;
}

int32_t flow_runtime_set_capability(FlowRuntime* rt, uint32_t capability_mask) {
    if (!rt) return FLOW_ERR_NULL_POINTER;
    pthread_mutex_lock(&rt->lock);
    rt->capabilities = capability_mask;
    pthread_mutex_unlock(&rt->lock);
    return FLOW_OK;
}

uint32_t flow_runtime_get_capability(const FlowRuntime* rt) {
    if (!rt) return FLOW_CAP_NONE;
    return rt->capabilities;
}

int32_t flow_runtime_eval_source(FlowRuntime* rt, const char* source, char** out_stdout) {
    if (out_stdout) *out_stdout = NULL;
    if (!rt || !source || !out_stdout) {
        if (rt) flow_set_error(rt, "Null pointer argument to flow_runtime_eval_source");
        return FLOW_ERR_NULL_POINTER;
    }
    size_t slen = strlen(source);
    if (!flow_validate_utf8((const uint8_t*)source, slen)) {
        flow_set_error(rt, "Invalid UTF-8 in Flow source");
        return FLOW_ERR_INVALID_UTF8;
    }
    flow_clear_error(rt);
    return flow_vm_eval_source(rt, source, out_stdout);
}

int32_t flow_runtime_compile_bytecode(
    FlowRuntime* rt,
    const char* source,
    uint8_t** out_bytes,
    size_t* out_len
) {
    if (out_bytes) *out_bytes = NULL;
    if (out_len) *out_len = 0u;
    if (!rt || !source || !out_bytes || !out_len) {
        if (rt) flow_set_error(rt, "Null pointer argument to flow_runtime_compile_bytecode");
        return FLOW_ERR_NULL_POINTER;
    }
    size_t slen = strlen(source);
    if (!flow_validate_utf8((const uint8_t*)source, slen)) {
        flow_set_error(rt, "Invalid UTF-8 in Flow source");
        return FLOW_ERR_INVALID_UTF8;
    }
    flow_clear_error(rt);
    return flow_vm_compile_source(rt, source, out_bytes, out_len);
}

int32_t flow_runtime_run_bytecode(
    FlowRuntime* rt,
    const uint8_t* bytes,
    size_t len,
    char** out_stdout
) {
    if (out_stdout) *out_stdout = NULL;
    if (!rt || !bytes || !out_stdout) {
        if (rt) flow_set_error(rt, "Null pointer argument to flow_runtime_run_bytecode");
        return FLOW_ERR_NULL_POINTER;
    }
    flow_clear_error(rt);
    return flow_vm_run_bytecode(rt, bytes, len, out_stdout);
}

int32_t flow_ffi_register(FlowRuntime* rt, const char* name, FlowFfiFn fn) {
    if (!rt || !name || !fn) {
        if (rt) flow_set_error(rt, "Null pointer argument to flow_ffi_register");
        return FLOW_ERR_NULL_POINTER;
    }
    pthread_mutex_lock(&rt->lock);
    for (size_t i = 0u; i < rt->ffi_count; ++i) {
        if (strcmp(rt->ffi_table[i].name, name) == 0) {
            rt->ffi_table[i].fn = fn;
            pthread_mutex_unlock(&rt->lock);
            return FLOW_OK;
        }
    }
    if (rt->ffi_count >= FLOW_MAX_FFI_ENTRIES) {
        pthread_mutex_unlock(&rt->lock);
        flow_set_error(rt, "FFI registry is full");
        return FLOW_ERR_RUNTIME;
    }
    char* copy = flow_strdup_n(name, strlen(name));
    if (!copy) {
        pthread_mutex_unlock(&rt->lock);
        flow_set_error(rt, "Out of memory registering FFI symbol");
        return FLOW_ERR_INTERNAL;
    }
    rt->ffi_table[rt->ffi_count].name = copy;
    rt->ffi_table[rt->ffi_count].fn = fn;
    rt->ffi_count += 1u;
    pthread_mutex_unlock(&rt->lock);
    return FLOW_OK;
}

int32_t flow_ffi_call(
    FlowRuntime* rt,
    const char* name,
    const int64_t args[6],
    int64_t* out_result
) {
    if (!rt || !name || !args || !out_result) {
        if (rt) flow_set_error(rt, "Null pointer argument to flow_ffi_call");
        return FLOW_ERR_NULL_POINTER;
    }
    pthread_mutex_lock(&rt->lock);
    uint32_t caps = rt->capabilities;
    FlowFfiFn fn = NULL;
    if ((caps & FLOW_CAP_FFI) != 0u) {
        for (size_t i = 0u; i < rt->ffi_count; ++i) {
            if (strcmp(rt->ffi_table[i].name, name) == 0) {
                fn = rt->ffi_table[i].fn;
                break;
            }
        }
    }
    pthread_mutex_unlock(&rt->lock);

    if ((caps & FLOW_CAP_FFI) == 0u) {
        flow_set_error(rt, "F6001: FFI capability (FLOW_CAP_FFI) is disabled");
        return FLOW_ERR_RUNTIME;
    }
    if (!fn) {
        flow_set_error(rt, "F6002: unknown FFI symbol '%s'", name);
        return FLOW_ERR_RUNTIME;
    }
    flow_clear_error(rt);
    *out_result = fn(args[0], args[1], args[2], args[3], args[4], args[5]);
    return FLOW_OK;
}
