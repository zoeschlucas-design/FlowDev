/* Flow Standalone C99 Runtime — Extended Configuration, JSON, Net, Concurrency & FFI API
 *
 * Complements include/flow_runtime.h (which stays 100% ABI-compatible with iOS/Android
 * bridges). Zero external dependencies — standard C99 + POSIX sockets/pthreads.
 */

#ifndef FLOW_RUNTIME_EXT_H
#define FLOW_RUNTIME_EXT_H

#include "flow_runtime.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Capability flags for sandboxed v2 features (all disabled by default). */
enum {
    FLOW_CAP_NONE        = 0u,
    FLOW_CAP_NET         = 1u << 0,
    FLOW_CAP_CONCURRENCY = 1u << 1,
    FLOW_CAP_FFI         = 1u << 2
};

/* Resource limits & capability configuration */
int32_t flow_runtime_set_step_limit(FlowRuntime* rt, uint64_t step_limit);
int32_t flow_runtime_set_memory_limit(FlowRuntime* rt, size_t memory_limit_bytes);
int32_t flow_runtime_set_capability(FlowRuntime* rt, uint32_t capability_mask);
uint32_t flow_runtime_get_capability(const FlowRuntime* rt);

/* RFC 8259 JSON parser / validator / serializer */
typedef struct FlowJsonValue FlowJsonValue;

FlowJsonValue* flow_json_parse(FlowRuntime* rt, const char* input);
int32_t flow_json_stringify(FlowRuntime* rt, const FlowJsonValue* val, char** out_json);
int32_t flow_json_validate(FlowRuntime* rt, const char* input);
void flow_json_free(FlowJsonValue* val);

/* Capability-gated POSIX TCP / HTTP/1.1 client & server (requires FLOW_CAP_NET) */
int32_t flow_http_get(
    FlowRuntime* rt,
    const char* host,
    uint16_t port,
    const char* path,
    int32_t* out_status,
    char** out_body
);

int32_t flow_http_post(
    FlowRuntime* rt,
    const char* host,
    uint16_t port,
    const char* path,
    const char* content_type,
    const char* body,
    int32_t* out_status,
    char** out_body
);

typedef struct FlowHttpServer FlowHttpServer;

FlowHttpServer* flow_http_server_bind(
    FlowRuntime* rt,
    const char* bind_ip,
    uint16_t port,
    uint16_t* out_bound_port
);

int32_t flow_http_server_serve_once(
    FlowRuntime* rt,
    FlowHttpServer* srv,
    int32_t status_code,
    const char* content_type,
    const char* response_body,
    char** out_request_method,
    char** out_request_path,
    char** out_request_body
);

void flow_http_server_close(FlowHttpServer* srv);

/* Capability-gated POSIX pthread tasks & bounded channels (requires FLOW_CAP_CONCURRENCY) */
typedef struct FlowChannel FlowChannel;
typedef struct FlowTask FlowTask;
typedef void* (*FlowTaskFn)(void* arg);

FlowChannel* flow_channel_create(FlowRuntime* rt, size_t capacity);
int32_t flow_channel_send(FlowRuntime* rt, FlowChannel* ch, const char* message);
int32_t flow_channel_recv(FlowRuntime* rt, FlowChannel* ch, char** out_message);
void flow_channel_close(FlowChannel* ch);
void flow_channel_destroy(FlowChannel* ch);

FlowTask* flow_task_spawn(FlowRuntime* rt, FlowTaskFn fn, void* arg);
int32_t flow_task_join(FlowRuntime* rt, FlowTask* task, void** out_result);

/* Capability-gated C-ABI FFI hook (requires FLOW_CAP_FFI) */
typedef int64_t (*FlowFfiFn)(
    int64_t a0, int64_t a1, int64_t a2,
    int64_t a3, int64_t a4, int64_t a5
);

int32_t flow_ffi_register(FlowRuntime* rt, const char* name, FlowFfiFn fn);
int32_t flow_ffi_call(
    FlowRuntime* rt,
    const char* name,
    const int64_t args[6],
    int64_t* out_result
);

#ifdef __cplusplus
}
#endif

#endif /* FLOW_RUNTIME_EXT_H */
