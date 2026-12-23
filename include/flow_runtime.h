/* Flow Embeddable Mobile & Native Runtime — C-ABI Header
 *
 * Thread-safe, memory-safe C-ABI for embedding the Flow compiler and bytecode
 * virtual machine inside iOS (Swift/Objective-C), Android (Kotlin/JNI), macOS,
 * Windows, Linux, and C/C++ applications.
 *
 * Ownership & lifetime rules:
 *  - Every FlowRuntime* returned by flow_runtime_create() must be released with
 *    flow_runtime_destroy(). Passing NULL to flow_runtime_destroy() is a no-op.
 *  - Strings written to *out_stdout must be released with flow_runtime_free_string().
 *  - Byte buffers written to *out_bytes must be released with
 *    flow_runtime_free_bytes(ptr, len).
 *  - Pointers returned by flow_runtime_version() are static and must NOT be freed.
 *  - Pointers returned by flow_runtime_last_error(rt) are borrowed from rt and
 *    remain valid until the next call on rt or flow_runtime_destroy(rt). They
 *    must NOT be freed by the caller.
 */

#ifndef FLOW_RUNTIME_H
#define FLOW_RUNTIME_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/** Opaque handle to a thread-safe Flow runtime instance. */
typedef struct FlowRuntime FlowRuntime;

/** Result status codes returned by Flow C-ABI functions. */
enum {
    FLOW_OK = 0,
    FLOW_ERR_NULL_POINTER = 1,
    FLOW_ERR_INVALID_UTF8 = 2,
    FLOW_ERR_COMPILE = 3,
    FLOW_ERR_RUNTIME = 4,
    FLOW_ERR_BYTECODE = 5,
    FLOW_ERR_INTERNAL = 6
};

/**
 * Create a new embeddable Flow runtime instance.
 * Returns NULL only on allocation failure.
 */
FlowRuntime* flow_runtime_create(void);

/**
 * Destroy a Flow runtime instance and release its resources.
 * Safe to call with NULL.
 */
void flow_runtime_destroy(FlowRuntime* rt);

/**
 * Return the NUL-terminated Flow runtime version string (e.g. "1.0.0").
 * The returned pointer has static storage duration and must not be freed.
 */
const char* flow_runtime_version(void);

/**
 * Compile and execute Flow source code, capturing stdout into *out_stdout.
 *
 * On success, returns FLOW_OK (0) and sets *out_stdout to a newly allocated
 * NUL-terminated UTF-8 string that must be freed with flow_runtime_free_string().
 * On error, sets *out_stdout to NULL (when out_stdout is non-NULL), records the
 * diagnostic message in rt (readable via flow_runtime_last_error(rt)), and
 * returns a non-zero error code.
 */
int32_t flow_runtime_eval_source(FlowRuntime* rt, const char* source, char** out_stdout);

/**
 * Compile Flow source code into a standalone FlowB bytecode image.
 *
 * On success, returns FLOW_OK (0), writes the buffer pointer to *out_bytes,
 * and writes its byte length to *out_len. The caller must release the buffer
 * with flow_runtime_free_bytes(*out_bytes, *out_len).
 * On error, clears *out_bytes / *out_len, records the diagnostic in rt, and
 * returns a non-zero error code.
 */
int32_t flow_runtime_compile_bytecode(
    FlowRuntime* rt,
    const char* source,
    uint8_t** out_bytes,
    size_t* out_len
);

/**
 * Verify and execute a FlowB bytecode image, capturing stdout into *out_stdout.
 *
 * On success, returns FLOW_OK (0) and sets *out_stdout to a newly allocated
 * NUL-terminated UTF-8 string that must be freed with flow_runtime_free_string().
 * On error, sets *out_stdout to NULL (when out_stdout is non-NULL), records the
 * diagnostic in rt, and returns a non-zero error code.
 */
int32_t flow_runtime_run_bytecode(
    FlowRuntime* rt,
    const uint8_t* bytes,
    size_t len,
    char** out_stdout
);

/**
 * Return the last error message recorded on rt as a NUL-terminated UTF-8 string.
 * Returns "" when no error has occurred, or a static message if rt is NULL.
 * Do NOT free the returned pointer.
 */
const char* flow_runtime_last_error(const FlowRuntime* rt);

/**
 * Free a string returned via *out_stdout by flow_runtime_eval_source() or
 * flow_runtime_run_bytecode(). Safe to call with NULL.
 */
void flow_runtime_free_string(char* ptr);

/**
 * Free a bytecode buffer returned via *out_bytes / *out_len by
 * flow_runtime_compile_bytecode(). Safe to call with NULL or len == 0.
 */
void flow_runtime_free_bytes(uint8_t* ptr, size_t len);

#ifdef __cplusplus
}
#endif

#endif /* FLOW_RUNTIME_H */
