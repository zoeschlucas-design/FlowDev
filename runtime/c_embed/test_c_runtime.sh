#!/usr/bin/env bash
# Zero-Rust verification suite for Flow standalone C99 embeddable runtime.
# Runs with NO Rust and NO Cargo on PATH.

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/flow-c99-test.XXXXXX")"
trap 'rm -rf "$TMP_DIR"' EXIT

# Build a strictly Rust-free / Cargo-free PATH containing only POSIX + C toolchain binaries.
CLEAN_BIN="$TMP_DIR/clean-bin"
mkdir -p "$CLEAN_BIN"
for tool in cc gcc clang ar ld as nm strip mktemp wc tr rm uname cat dirname basename mkdir; do
  if p="$(command -v "$tool" 2>/dev/null)"; then
    ln -sf "$p" "$CLEAN_BIN/$tool"
  fi
done
export PATH="$CLEAN_BIN"

if command -v cargo >/dev/null 2>&1 || command -v rustc >/dev/null 2>&1; then
  echo "error: rustc/cargo unexpectedly found on PATH ($PATH)" >&2
  exit 1
fi

CC="${CC:-cc}"
AR="${AR:-ar}"
CFLAGS="-std=c99 -D_POSIX_C_SOURCE=200809L -Wall -Wextra -Werror -O2 -fPIC"

UNAME_S="$(uname -s)"
if [[ "$UNAME_S" == "Darwin" ]]; then
  SHARED_EXT="dylib"
  SHARED_FLAGS="-dynamiclib"
else
  SHARED_EXT="so"
  SHARED_FLAGS="-shared"
fi

echo "==> [1/4] Compiling modular C99 runtime (strict -std=c99 -Wall -Wextra -Werror)..."
SRCS=(flow_api.c flow_vm.c flow_json.c flow_net.c flow_threads.c)
OBJS=()
for src in "${SRCS[@]}"; do
  obj="$TMP_DIR/${src%.c}.o"
  "$CC" $CFLAGS -I"$REPO_ROOT/include" -I"$SCRIPT_DIR" -c "$SCRIPT_DIR/$src" -o "$obj"
  OBJS+=("$obj")
done

"$AR" rcs "$TMP_DIR/libflow.a" "${OBJS[@]}"
"$CC" $SHARED_FLAGS -o "$TMP_DIR/libflow.$SHARED_EXT" "${OBJS[@]}" -lpthread

STATIC_SIZE="$(wc -c < "$TMP_DIR/libflow.a" | tr -d ' ')"
SHARED_SIZE="$(wc -c < "$TMP_DIR/libflow.$SHARED_EXT" | tr -d ' ')"
echo "    Built libflow.a ($STATIC_SIZE bytes) and libflow.$SHARED_EXT ($SHARED_SIZE bytes)"

echo "==> [2/4] Compiling desktop framebuffer C-ABI host library (bindings/desktop/flow_gfx.c)..."
"$CC" $CFLAGS -c "$REPO_ROOT/bindings/desktop/flow_gfx.c" -o "$TMP_DIR/flow_gfx.o"

echo "==> [3/4] Writing & compiling C99 host test suite..."
cat > "$TMP_DIR/test_host.c" <<'EOF'
#include "flow_runtime.h"
#include "flow_runtime_ext.h"
#include "flow_gfx.h"

#include <assert.h>
#include <ctype.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint8_t* load_hex_file(const char* path, size_t* out_len) {
    FILE* f = fopen(path, "rb");
    assert(f != NULL);
    fseek(f, 0, SEEK_END);
    long sz = ftell(f);
    assert(sz > 0);
    fseek(f, 0, SEEK_SET);
    char* raw = (char*)malloc((size_t)sz + 1u);
    assert(raw != NULL);
    size_t nread = fread(raw, 1u, (size_t)sz, f);
    fclose(f);
    raw[nread] = '\0';

    uint8_t* out = (uint8_t*)malloc(nread / 2u + 1u);
    assert(out != NULL);
    size_t olen = 0u;
    int hi = -1;
    for (size_t i = 0u; i < nread; ++i) {
        unsigned char c = (unsigned char)raw[i];
        int v = -1;
        if (c >= '0' && c <= '9') v = c - '0';
        else if (c >= 'a' && c <= 'f') v = c - 'a' + 10;
        else if (c >= 'A' && c <= 'F') v = c - 'A' + 10;
        if (v >= 0) {
            if (hi < 0) {
                hi = v;
            } else {
                out[olen++] = (uint8_t)((hi << 4) | v);
                hi = -1;
            }
        }
    }
    free(raw);
    assert(hi < 0 && olen > 0u);
    *out_len = olen;
    return out;
}

typedef struct {
    FlowRuntime* rt;
    FlowHttpServer* srv;
    int32_t rc;
    char* method;
    char* path;
    char* body;
} HttpSrvArgs;

static void* http_server_worker(void* raw) {
    HttpSrvArgs* a = (HttpSrvArgs*)raw;
    a->rc = flow_http_server_serve_once(
        a->rt, a->srv, 200, "application/json",
        "{\"ok\":true,\"engine\":\"flow-c99\"}",
        &a->method, &a->path, &a->body
    );
    return NULL;
}

typedef struct {
    FlowRuntime* rt;
    FlowChannel* ch;
    int count;
} ProducerArgs;

static void* channel_producer(void* raw) {
    ProducerArgs* a = (ProducerArgs*)raw;
    for (int i = 0; i < a->count; ++i) {
        char msg[32];
        snprintf(msg, sizeof(msg), "msg-%d", i);
        assert(flow_channel_send(a->rt, a->ch, msg) == FLOW_OK);
    }
    flow_channel_close(a->ch);
    return (void*)(intptr_t)a->count;
}

static int64_t sample_ffi_add(
    int64_t a0, int64_t a1, int64_t a2,
    int64_t a3, int64_t a4, int64_t a5
) {
    (void)a2; (void)a3; (void)a4; (void)a5;
    return a0 + a1;
}

int main(int argc, char** argv) {
    assert(argc == 3);
    const char* repo_root = argv[1];
    const char* tmp_dir = argv[2];

    /* 1. Version, null handling, lifecycle */
    assert(strcmp(flow_runtime_version(), "2.0.0") == 0);
    assert(strlen(flow_runtime_last_error(NULL)) > 0u);
    flow_runtime_destroy(NULL);
    flow_runtime_free_string(NULL);
    flow_runtime_free_bytes(NULL, 0u);

    FlowRuntime* rt = flow_runtime_create();
    assert(rt != NULL);
    assert(flow_runtime_get_capability(rt) == FLOW_CAP_NONE);

    /* 2. Source compile + bytecode run + eval_source */
    const char* src =
        "Set x to 20 plus 22\n"
        "Say \"Answer: \" followed by x\n";
    uint8_t* bc = NULL;
    size_t bc_len = 0u;
    assert(flow_runtime_compile_bytecode(rt, src, &bc, &bc_len) == FLOW_OK);
    assert(bc != NULL && bc_len > 8u && memcmp(bc, "FLOWB", 5u) == 0);

    char* out = NULL;
    assert(flow_runtime_run_bytecode(rt, bc, bc_len, &out) == FLOW_OK);
    assert(strcmp(out, "Answer: 42\n") == 0);
    flow_runtime_free_string(out);
    flow_runtime_free_bytes(bc, bc_len);

    assert(flow_runtime_eval_source(rt, "Say \"Hello from C99\"\n", &out) == FLOW_OK);
    assert(strcmp(out, "Hello from C99\n") == 0);
    flow_runtime_free_string(out);

    /* 3. Real FlowB v1/v2 fixtures from tests/images/ */
    char path[1024];
    snprintf(path, sizeof(path), "%s/tests/images/scalars.hex", repo_root);
    size_t sc_len = 0u;
    uint8_t* sc_bytes = load_hex_file(path, &sc_len);
    assert(flow_runtime_run_bytecode(rt, sc_bytes, sc_len, &out) == FLOW_OK);
    assert(strstr(out, "2.5\n") != NULL);
    assert(strstr(out, "-9223372036854775808\n") != NULL);
    assert(strstr(out, "-0.000001\n") != NULL);
    flow_runtime_free_string(out);
    free(sc_bytes);

    snprintf(path, sizeof(path), "%s/tests/images/lists.hex", repo_root);
    size_t ls_len = 0u;
    uint8_t* ls_bytes = load_hex_file(path, &ls_len);
    assert(flow_runtime_run_bytecode(rt, ls_bytes, ls_len, &out) == FLOW_OK);
    assert(strcmp(out, "7\n1\nFlow\nfalse\nnothing\n") == 0);
    flow_runtime_free_string(out);
    free(ls_bytes);

    /* 4. Corrupted bytecode rejection */
    const uint8_t bad_bc[6] = {'F', 'L', 'O', 'W', 'B', 99u};
    assert(flow_runtime_run_bytecode(rt, bad_bc, sizeof(bad_bc), &out) == FLOW_ERR_BYTECODE);
    assert(out == NULL);
    assert(strstr(flow_runtime_last_error(rt), "F4001") != NULL);

    /* 5. Step limit enforcement */
    assert(flow_runtime_set_step_limit(rt, 3u) == FLOW_OK);
    assert(flow_runtime_eval_source(rt, "Set a to 1\nSet b to 2\nSay a plus b\n", &out) == FLOW_ERR_RUNTIME);
    assert(strstr(flow_runtime_last_error(rt), "F3005") != NULL);
    assert(flow_runtime_set_step_limit(rt, 1000000u) == FLOW_OK);

    /* 6. Memory limit enforcement */
    assert(flow_runtime_set_memory_limit(rt, 8u) == FLOW_OK);
    assert(flow_runtime_eval_source(rt, "Say \"this string definitely exceeds eight bytes\"\n", &out) == FLOW_ERR_RUNTIME);
    assert(strstr(flow_runtime_last_error(rt), "F3006") != NULL);
    assert(flow_runtime_set_memory_limit(rt, 32u * 1024u * 1024u) == FLOW_OK);

    /* 7. RFC 8259 JSON parse, stringify, validation */
    const char* raw_json = " { \"lang\" : \"Flow\" , \"v\" : 2 , \"items\" : [ true , false , null , \"a\\nb\" ] } ";
    FlowJsonValue* jv = flow_json_parse(rt, raw_json);
    assert(jv != NULL);
    char* canon = NULL;
    assert(flow_json_stringify(rt, jv, &canon) == FLOW_OK);
    assert(strcmp(canon, "{\"lang\":\"Flow\",\"v\":2,\"items\":[true,false,null,\"a\\nb\"]}") == 0);
    flow_runtime_free_string(canon);
    flow_json_free(jv);

    assert(flow_json_validate(rt, "{\"ok\":123}") == FLOW_OK);
    assert(flow_json_validate(rt, "{bad}") != FLOW_OK);
    assert(flow_json_validate(rt, "01") != FLOW_OK);
    assert(flow_json_validate(rt, "[1,2,]") != FLOW_OK);

    /* 8. Capability gating: net, concurrency, ffi must fail when disabled */
    int32_t st = 0;
    assert(flow_http_get(rt, "127.0.0.1", 80, "/", &st, &out) == FLOW_ERR_RUNTIME);
    assert(strstr(flow_runtime_last_error(rt), "F6001") != NULL);
    assert(flow_channel_create(rt, 4u) == NULL);
    assert(strstr(flow_runtime_last_error(rt), "F6002") != NULL);
    assert(flow_ffi_register(rt, "add", sample_ffi_add) == FLOW_OK);
    int64_t fargs[6] = {19, 23, 0, 0, 0, 0};
    int64_t fres = 0;
    assert(flow_ffi_call(rt, "add", fargs, &fres) == FLOW_ERR_RUNTIME);

    /* 9. Enable capabilities & run live loopback HTTP/1.1 + pthread channel + FFI */
    assert(flow_runtime_set_capability(rt, FLOW_CAP_NET | FLOW_CAP_CONCURRENCY | FLOW_CAP_FFI) == FLOW_OK);
    assert(flow_ffi_call(rt, "add", fargs, &fres) == FLOW_OK && fres == 42);

    uint16_t port = 0u;
    FlowHttpServer* srv = flow_http_server_bind(rt, "127.0.0.1", 0u, &port);
    assert(srv != NULL && port > 0u);

    HttpSrvArgs sargs;
    memset(&sargs, 0, sizeof(sargs));
    sargs.rt = rt;
    sargs.srv = srv;
    FlowTask* srv_task = flow_task_spawn(rt, http_server_worker, &sargs);
    assert(srv_task != NULL);

    char* resp_body = NULL;
    assert(flow_http_post(rt, "127.0.0.1", port, "/api/echo", "application/json", "{\"ping\":1}", &st, &resp_body) == FLOW_OK);
    assert(st == 200);
    assert(strcmp(resp_body, "{\"ok\":true,\"engine\":\"flow-c99\"}") == 0);
    flow_runtime_free_string(resp_body);

    assert(flow_task_join(rt, srv_task, NULL) == FLOW_OK);
    assert(sargs.rc == FLOW_OK);
    assert(strcmp(sargs.method, "POST") == 0);
    assert(strcmp(sargs.path, "/api/echo") == 0);
    assert(strcmp(sargs.body, "{\"ping\":1}") == 0);
    flow_runtime_free_string(sargs.method);
    flow_runtime_free_string(sargs.path);
    flow_runtime_free_string(sargs.body);
    flow_http_server_close(srv);

    FlowChannel* ch = flow_channel_create(rt, 2u);
    assert(ch != NULL);
    ProducerArgs pargs = { rt, ch, 8 };
    FlowTask* prod = flow_task_spawn(rt, channel_producer, &pargs);
    assert(prod != NULL);
    for (int i = 0; i < 8; ++i) {
        char* msg = NULL;
        assert(flow_channel_recv(rt, ch, &msg) == FLOW_OK);
        char expected[32];
        snprintf(expected, sizeof(expected), "msg-%d", i);
        assert(strcmp(msg, expected) == 0);
        flow_runtime_free_string(msg);
    }
    char* after_close = NULL;
    assert(flow_channel_recv(rt, ch, &after_close) == FLOW_ERR_RUNTIME);
    void* prod_res = NULL;
    assert(flow_task_join(rt, prod, &prod_res) == FLOW_OK);
    assert((intptr_t)prod_res == 8);
    flow_channel_destroy(ch);

    /* 10. Desktop framebuffer C-ABI (bindings/desktop/flow_gfx.c) PPM rendering */
    int64_t gfx = flow_gfx_create(64, 32);
    assert(gfx != 0);
    assert(flow_gfx_clear(gfx, 0x0F172AFF) == 1);
    assert(flow_gfx_fill_rect(gfx, 8, 8, 16, 12, 0x0EA5E9FF) == 192);
    assert(flow_gfx_get_pixel(gfx, 10, 10) == (int64_t)0x0EA5E9FFu);
    char ppm_path[1024];
    snprintf(ppm_path, sizeof(ppm_path), "%s/c99_frame.ppm", tmp_dir);
    assert(flow_gfx_save_ppm(gfx, (const uint8_t*)ppm_path, strlen(ppm_path)) > 0);
    assert(flow_gfx_destroy(gfx) == 1);

    FILE* pf = fopen(ppm_path, "rb");
    assert(pf != NULL);
    char hdr[32] = {0};
    assert(fread(hdr, 1u, 13u, pf) == 13u);
    assert(memcmp(hdr, "P6\n64 32\n255\n", 13u) == 0);
    fclose(pf);

    flow_runtime_destroy(rt);
    printf("ALL 10 C99 RUNTIME CHECKS PASSED (ZERO RUST / ZERO CARGO)\n");
    return 0;
}
EOF

"$CC" $CFLAGS -I"$REPO_ROOT/include" -I"$SCRIPT_DIR" -I"$REPO_ROOT/bindings/desktop" \
  "$TMP_DIR/test_host.c" "$TMP_DIR/flow_gfx.o" \
  -L"$TMP_DIR" -lflow -Wl,-rpath,"$TMP_DIR" -lpthread \
  -o "$TMP_DIR/test_host_shared"

"$CC" $CFLAGS -I"$REPO_ROOT/include" -I"$SCRIPT_DIR" -I"$REPO_ROOT/bindings/desktop" \
  "$TMP_DIR/test_host.c" "$TMP_DIR/flow_gfx.o" "$TMP_DIR/libflow.a" -lpthread \
  -o "$TMP_DIR/test_host_static"

echo "==> [4/4] Running shared-linked and static-linked C99 host test suites..."
"$TMP_DIR/test_host_shared" "$REPO_ROOT" "$TMP_DIR"
"$TMP_DIR/test_host_static" "$REPO_ROOT" "$TMP_DIR"
echo "PASS: runtime/c_embed zero-Rust C99 suite succeeded."
