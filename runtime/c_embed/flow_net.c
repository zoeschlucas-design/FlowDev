/* Flow Standalone C99 Runtime — Capability-Gated POSIX TCP & HTTP/1.1 */
#include "flow_internal.h"

#include <arpa/inet.h>
#include <errno.h>
#include <netdb.h>
#include <netinet/in.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/socket.h>
#include <sys/types.h>
#include <unistd.h>

struct FlowHttpServer {
    int listen_fd;
    uint16_t bound_port;
};

static bool require_net_cap(FlowRuntime* rt) {
    if (!rt) return false;
    if ((flow_runtime_get_capability(rt) & FLOW_CAP_NET) == 0u) {
        flow_set_error(rt, "F6001: networking capability (FLOW_CAP_NET) is disabled");
        return false;
    }
    return true;
}

static bool send_all(int fd, const uint8_t* data, size_t len) {
    size_t sent = 0u;
    while (sent < len) {
        ssize_t n = send(fd, data + sent, len - sent, 0);
        if (n < 0) {
            if (errno == EINTR) continue;
            return false;
        }
        if (n == 0) return false;
        sent += (size_t)n;
    }
    return true;
}

static int connect_tcp(FlowRuntime* rt, const char* host, uint16_t port) {
    char port_str[16];
    snprintf(port_str, sizeof(port_str), "%u", (unsigned)port);

    struct addrinfo hints;
    memset(&hints, 0, sizeof(hints));
    hints.ai_family = AF_UNSPEC;
    hints.ai_socktype = SOCK_STREAM;

    struct addrinfo* res = NULL;
    int rc = getaddrinfo(host, port_str, &hints, &res);
    if (rc != 0 || !res) {
        flow_set_error(rt, "TCP resolve failed for %s:%u", host, (unsigned)port);
        return -1;
    }

    int fd = -1;
    for (struct addrinfo* it = res; it != NULL; it = it->ai_next) {
        fd = socket(it->ai_family, it->ai_socktype, it->ai_protocol);
        if (fd < 0) continue;
        if (connect(fd, it->ai_addr, it->ai_addrlen) == 0) {
            break;
        }
        close(fd);
        fd = -1;
    }
    freeaddrinfo(res);
    if (fd < 0) {
        flow_set_error(rt, "TCP connect failed for %s:%u", host, (unsigned)port);
    }
    return fd;
}

static int32_t http_request_common(
    FlowRuntime* rt,
    const char* method,
    const char* host,
    uint16_t port,
    const char* path,
    const char* content_type,
    const char* body,
    int32_t* out_status,
    char** out_body
) {
    if (out_status) *out_status = 0;
    if (out_body) *out_body = NULL;
    if (!rt || !host || !path || !out_status || !out_body) {
        if (rt) flow_set_error(rt, "Null pointer argument to HTTP client");
        return FLOW_ERR_NULL_POINTER;
    }
    if (!require_net_cap(rt)) return FLOW_ERR_RUNTIME;

    int fd = connect_tcp(rt, host, port);
    if (fd < 0) return FLOW_ERR_RUNTIME;

    size_t body_len = body ? strlen(body) : 0u;
    FlowBuf req;
    flow_buf_init(&req, 0u);
    char hdr[1024];
    if (body && content_type) {
        snprintf(
            hdr, sizeof(hdr),
            "%s %s HTTP/1.1\r\nHost: %s:%u\r\nContent-Type: %s\r\nContent-Length: %zu\r\nConnection: close\r\n\r\n",
            method, path, host, (unsigned)port, content_type, body_len
        );
    } else {
        snprintf(
            hdr, sizeof(hdr),
            "%s %s HTTP/1.1\r\nHost: %s:%u\r\nConnection: close\r\n\r\n",
            method, path, host, (unsigned)port
        );
    }
    flow_buf_append_cstr(&req, hdr);
    if (body_len > 0u) {
        flow_buf_append(&req, body, body_len);
    }
    if (req.oom || !send_all(fd, req.data, req.len)) {
        flow_buf_free(&req);
        close(fd);
        flow_set_error(rt, "HTTP send failed");
        return FLOW_ERR_RUNTIME;
    }
    flow_buf_free(&req);

    FlowBuf resp;
    flow_buf_init(&resp, 4u * 1024u * 1024u);
    uint8_t chunk[4096];
    for (;;) {
        ssize_t n = recv(fd, chunk, sizeof(chunk), 0);
        if (n < 0) {
            if (errno == EINTR) continue;
            flow_buf_free(&resp);
            close(fd);
            flow_set_error(rt, "HTTP recv failed");
            return FLOW_ERR_RUNTIME;
        }
        if (n == 0) break;
        if (!flow_buf_append(&resp, chunk, (size_t)n)) {
            flow_buf_free(&resp);
            close(fd);
            flow_set_error(rt, "HTTP response exceeded buffer limit");
            return FLOW_ERR_RUNTIME;
        }
    }
    close(fd);

    const char* raw = resp.data ? (const char*)resp.data : "";
    const char* sep = strstr(raw, "\r\n\r\n");
    if (!sep) {
        flow_buf_free(&resp);
        flow_set_error(rt, "Malformed HTTP response: missing header terminator");
        return FLOW_ERR_RUNTIME;
    }
    int status = 0;
    if (sscanf(raw, "HTTP/%*d.%*d %d", &status) != 1) {
        flow_buf_free(&resp);
        flow_set_error(rt, "Malformed HTTP status line");
        return FLOW_ERR_RUNTIME;
    }
    const char* body_start = sep + 4u;
    size_t resp_body_len = resp.len - (size_t)(body_start - raw);
    char* out = flow_strdup_n(body_start, resp_body_len);
    flow_buf_free(&resp);
    if (!out) {
        flow_set_error(rt, "Out of memory copying HTTP response body");
        return FLOW_ERR_INTERNAL;
    }
    *out_status = (int32_t)status;
    *out_body = out;
    flow_clear_error(rt);
    return FLOW_OK;
}

int32_t flow_http_get(
    FlowRuntime* rt,
    const char* host,
    uint16_t port,
    const char* path,
    int32_t* out_status,
    char** out_body
) {
    return http_request_common(rt, "GET", host, port, path, NULL, NULL, out_status, out_body);
}

int32_t flow_http_post(
    FlowRuntime* rt,
    const char* host,
    uint16_t port,
    const char* path,
    const char* content_type,
    const char* body,
    int32_t* out_status,
    char** out_body
) {
    const char* ct = content_type ? content_type : "application/octet-stream";
    const char* bd = body ? body : "";
    return http_request_common(rt, "POST", host, port, path, ct, bd, out_status, out_body);
}

FlowHttpServer* flow_http_server_bind(
    FlowRuntime* rt,
    const char* bind_ip,
    uint16_t port,
    uint16_t* out_bound_port
) {
    if (out_bound_port) *out_bound_port = 0u;
    if (!rt || !bind_ip) {
        if (rt) flow_set_error(rt, "Null pointer argument to flow_http_server_bind");
        return NULL;
    }
    if (!require_net_cap(rt)) return NULL;

    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) {
        flow_set_error(rt, "Failed to create TCP server socket");
        return NULL;
    }
    int opt = 1;
    (void)setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &opt, sizeof(opt));

    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_port = htons(port);
    if (inet_pton(AF_INET, bind_ip, &addr.sin_addr) != 1) {
        close(fd);
        flow_set_error(rt, "Invalid IPv4 bind address: %s", bind_ip);
        return NULL;
    }
    if (bind(fd, (struct sockaddr*)&addr, sizeof(addr)) != 0) {
        close(fd);
        flow_set_error(rt, "Failed to bind TCP server on %s:%u", bind_ip, (unsigned)port);
        return NULL;
    }
    if (listen(fd, 16) != 0) {
        close(fd);
        flow_set_error(rt, "Failed to listen on TCP server socket");
        return NULL;
    }

    struct sockaddr_in actual;
    socklen_t alen = sizeof(actual);
    uint16_t bound = port;
    if (getsockname(fd, (struct sockaddr*)&actual, &alen) == 0) {
        bound = ntohs(actual.sin_port);
    }

    FlowHttpServer* srv = (FlowHttpServer*)calloc(1u, sizeof(FlowHttpServer));
    if (!srv) {
        close(fd);
        flow_set_error(rt, "Out of memory allocating FlowHttpServer");
        return NULL;
    }
    srv->listen_fd = fd;
    srv->bound_port = bound;
    if (out_bound_port) *out_bound_port = bound;
    flow_clear_error(rt);
    return srv;
}

static size_t parse_content_length(const char* headers, size_t header_len) {
    const char* cur = headers;
    const char* end = headers + header_len;
    while (cur < end) {
        const char* nl = strstr(cur, "\r\n");
        if (!nl || nl > end) nl = end;
        if ((size_t)(nl - cur) >= 15u && strncasecmp(cur, "Content-Length:", 15u) == 0) {
            const char* p = cur + 15u;
            while (p < nl && (*p == ' ' || *p == '\t')) p++;
            return (size_t)strtoull(p, NULL, 10);
        }
        if (nl >= end) break;
        cur = nl + 2u;
    }
    return 0u;
}

int32_t flow_http_server_serve_once(
    FlowRuntime* rt,
    FlowHttpServer* srv,
    int32_t status_code,
    const char* content_type,
    const char* response_body,
    char** out_request_method,
    char** out_request_path,
    char** out_request_body
) {
    if (out_request_method) *out_request_method = NULL;
    if (out_request_path) *out_request_path = NULL;
    if (out_request_body) *out_request_body = NULL;
    if (!rt || !srv) {
        if (rt) flow_set_error(rt, "Null pointer argument to flow_http_server_serve_once");
        return FLOW_ERR_NULL_POINTER;
    }
    if (!require_net_cap(rt)) return FLOW_ERR_RUNTIME;

    int cfd = accept(srv->listen_fd, NULL, NULL);
    if (cfd < 0) {
        flow_set_error(rt, "HTTP server accept failed");
        return FLOW_ERR_RUNTIME;
    }

    FlowBuf req;
    flow_buf_init(&req, 2u * 1024u * 1024u);
    uint8_t tmp[4096];
    const char* hdr_end = NULL;
    size_t expected_total = 0u;
    for (;;) {
        ssize_t n = recv(cfd, tmp, sizeof(tmp), 0);
        if (n < 0) {
            if (errno == EINTR) continue;
            flow_buf_free(&req);
            close(cfd);
            flow_set_error(rt, "HTTP server recv failed");
            return FLOW_ERR_RUNTIME;
        }
        if (n == 0) break;
        if (!flow_buf_append(&req, tmp, (size_t)n)) {
            flow_buf_free(&req);
            close(cfd);
            flow_set_error(rt, "HTTP request too large");
            return FLOW_ERR_RUNTIME;
        }
        if (!hdr_end && req.data) {
            hdr_end = strstr((const char*)req.data, "\r\n\r\n");
            if (hdr_end) {
                size_t hdr_len = (size_t)(hdr_end - (const char*)req.data);
                size_t clen = parse_content_length((const char*)req.data, hdr_len);
                expected_total = hdr_len + 4u + clen;
            }
        }
        if (hdr_end && req.len >= expected_total) {
            break;
        }
    }

    char method[32] = {0};
    char path[1024] = {0};
    if (!req.data || sscanf((const char*)req.data, "%31s %1023s", method, path) != 2) {
        flow_buf_free(&req);
        close(cfd);
        flow_set_error(rt, "Malformed HTTP request line");
        return FLOW_ERR_RUNTIME;
    }
    const char* sep = strstr((const char*)req.data, "\r\n\r\n");
    const char* rbody = sep ? (sep + 4u) : "";
    size_t rbody_len = sep ? (req.len - (size_t)(rbody - (const char*)req.data)) : 0u;

    if (out_request_method) *out_request_method = flow_strdup_n(method, strlen(method));
    if (out_request_path) *out_request_path = flow_strdup_n(path, strlen(path));
    if (out_request_body) *out_request_body = flow_strdup_n(rbody, rbody_len);
    flow_buf_free(&req);

    const char* ct = content_type ? content_type : "text/plain; charset=utf-8";
    const char* rb = response_body ? response_body : "";
    size_t rb_len = strlen(rb);
    const char* reason = (status_code == 200) ? "OK" : (status_code == 404 ? "Not Found" : "Status");

    FlowBuf resp;
    flow_buf_init(&resp, 0u);
    char hdr[512];
    snprintf(
        hdr, sizeof(hdr),
        "HTTP/1.1 %d %s\r\nContent-Type: %s\r\nContent-Length: %zu\r\nConnection: close\r\n\r\n",
        (int)status_code, reason, ct, rb_len
    );
    flow_buf_append_cstr(&resp, hdr);
    if (rb_len > 0u) flow_buf_append(&resp, rb, rb_len);
    bool ok = !resp.oom && send_all(cfd, resp.data, resp.len);
    flow_buf_free(&resp);
    close(cfd);

    if (!ok) {
        flow_set_error(rt, "HTTP server send failed");
        return FLOW_ERR_RUNTIME;
    }
    flow_clear_error(rt);
    return FLOW_OK;
}

void flow_http_server_close(FlowHttpServer* srv) {
    if (!srv) return;
    if (srv->listen_fd >= 0) {
        close(srv->listen_fd);
    }
    free(srv);
}
