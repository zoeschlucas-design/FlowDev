/* Flow Standalone C99 Runtime — Capability-Gated POSIX Pthreads & Bounded Channels */
#include "flow_internal.h"

#include <pthread.h>
#include <stdlib.h>
#include <string.h>

struct FlowChannel {
    pthread_mutex_t mu;
    pthread_cond_t not_empty;
    pthread_cond_t not_full;
    char** ring;
    size_t cap;
    size_t head;
    size_t count;
    bool closed;
};

struct FlowTask {
    pthread_t thread;
    FlowTaskFn fn;
    void* arg;
    void* result;
};

static bool require_concurrency_cap(FlowRuntime* rt) {
    if (!rt) return false;
    if ((flow_runtime_get_capability(rt) & FLOW_CAP_CONCURRENCY) == 0u) {
        flow_set_error(rt, "F6002: concurrency capability (FLOW_CAP_CONCURRENCY) is disabled");
        return false;
    }
    return true;
}

FlowChannel* flow_channel_create(FlowRuntime* rt, size_t capacity) {
    if (!rt) return NULL;
    if (!require_concurrency_cap(rt)) return NULL;
    if (capacity == 0u) capacity = 1u;

    FlowChannel* ch = (FlowChannel*)calloc(1u, sizeof(FlowChannel));
    if (!ch) {
        flow_set_error(rt, "Out of memory allocating FlowChannel");
        return NULL;
    }
    ch->ring = (char**)calloc(capacity, sizeof(char*));
    if (!ch->ring) {
        free(ch);
        flow_set_error(rt, "Out of memory allocating channel buffer");
        return NULL;
    }
    if (pthread_mutex_init(&ch->mu, NULL) != 0) {
        free(ch->ring);
        free(ch);
        flow_set_error(rt, "Failed to initialize channel mutex");
        return NULL;
    }
    if (pthread_cond_init(&ch->not_empty, NULL) != 0) {
        pthread_mutex_destroy(&ch->mu);
        free(ch->ring);
        free(ch);
        flow_set_error(rt, "Failed to initialize channel condvar");
        return NULL;
    }
    if (pthread_cond_init(&ch->not_full, NULL) != 0) {
        pthread_cond_destroy(&ch->not_empty);
        pthread_mutex_destroy(&ch->mu);
        free(ch->ring);
        free(ch);
        flow_set_error(rt, "Failed to initialize channel condvar");
        return NULL;
    }
    ch->cap = capacity;
    flow_clear_error(rt);
    return ch;
}

int32_t flow_channel_send(FlowRuntime* rt, FlowChannel* ch, const char* message) {
    if (!rt || !ch || !message) {
        if (rt) flow_set_error(rt, "Null pointer argument to flow_channel_send");
        return FLOW_ERR_NULL_POINTER;
    }
    if (!require_concurrency_cap(rt)) return FLOW_ERR_RUNTIME;

    char* copy = flow_strdup_n(message, strlen(message));
    if (!copy) {
        flow_set_error(rt, "Out of memory duplicating channel message");
        return FLOW_ERR_INTERNAL;
    }

    pthread_mutex_lock(&ch->mu);
    while (ch->count == ch->cap && !ch->closed) {
        pthread_cond_wait(&ch->not_full, &ch->mu);
    }
    if (ch->closed) {
        pthread_mutex_unlock(&ch->mu);
        free(copy);
        flow_set_error(rt, "Cannot send on a closed channel");
        return FLOW_ERR_RUNTIME;
    }
    size_t tail = (ch->head + ch->count) % ch->cap;
    ch->ring[tail] = copy;
    ch->count++;
    pthread_cond_signal(&ch->not_empty);
    pthread_mutex_unlock(&ch->mu);
    flow_clear_error(rt);
    return FLOW_OK;
}

int32_t flow_channel_recv(FlowRuntime* rt, FlowChannel* ch, char** out_message) {
    if (out_message) *out_message = NULL;
    if (!rt || !ch || !out_message) {
        if (rt) flow_set_error(rt, "Null pointer argument to flow_channel_recv");
        return FLOW_ERR_NULL_POINTER;
    }
    if (!require_concurrency_cap(rt)) return FLOW_ERR_RUNTIME;

    pthread_mutex_lock(&ch->mu);
    while (ch->count == 0u && !ch->closed) {
        pthread_cond_wait(&ch->not_empty, &ch->mu);
    }
    if (ch->count == 0u && ch->closed) {
        pthread_mutex_unlock(&ch->mu);
        flow_set_error(rt, "Channel is closed and empty");
        return FLOW_ERR_RUNTIME;
    }
    char* msg = ch->ring[ch->head];
    ch->ring[ch->head] = NULL;
    ch->head = (ch->head + 1u) % ch->cap;
    ch->count--;
    pthread_cond_signal(&ch->not_full);
    pthread_mutex_unlock(&ch->mu);

    *out_message = msg;
    flow_clear_error(rt);
    return FLOW_OK;
}

void flow_channel_close(FlowChannel* ch) {
    if (!ch) return;
    pthread_mutex_lock(&ch->mu);
    ch->closed = true;
    pthread_cond_broadcast(&ch->not_empty);
    pthread_cond_broadcast(&ch->not_full);
    pthread_mutex_unlock(&ch->mu);
}

void flow_channel_destroy(FlowChannel* ch) {
    if (!ch) return;
    pthread_mutex_lock(&ch->mu);
    for (size_t i = 0u; i < ch->count; ++i) {
        size_t idx = (ch->head + i) % ch->cap;
        free(ch->ring[idx]);
    }
    pthread_mutex_unlock(&ch->mu);
    pthread_cond_destroy(&ch->not_full);
    pthread_cond_destroy(&ch->not_empty);
    pthread_mutex_destroy(&ch->mu);
    free(ch->ring);
    free(ch);
}

static void* flow_task_trampoline(void* raw) {
    FlowTask* t = (FlowTask*)raw;
    t->result = t->fn(t->arg);
    return t->result;
}

FlowTask* flow_task_spawn(FlowRuntime* rt, FlowTaskFn fn, void* arg) {
    if (!rt || !fn) {
        if (rt) flow_set_error(rt, "Null pointer argument to flow_task_spawn");
        return NULL;
    }
    if (!require_concurrency_cap(rt)) return NULL;

    FlowTask* t = (FlowTask*)calloc(1u, sizeof(FlowTask));
    if (!t) {
        flow_set_error(rt, "Out of memory allocating FlowTask");
        return NULL;
    }
    t->fn = fn;
    t->arg = arg;
    if (pthread_create(&t->thread, NULL, flow_task_trampoline, t) != 0) {
        free(t);
        flow_set_error(rt, "pthread_create failed");
        return NULL;
    }
    flow_clear_error(rt);
    return t;
}

int32_t flow_task_join(FlowRuntime* rt, FlowTask* task, void** out_result) {
    if (!rt || !task) {
        if (rt) flow_set_error(rt, "Null pointer argument to flow_task_join");
        return FLOW_ERR_NULL_POINTER;
    }
    if (!require_concurrency_cap(rt)) return FLOW_ERR_RUNTIME;

    void* res = NULL;
    if (pthread_join(task->thread, &res) != 0) {
        flow_set_error(rt, "pthread_join failed");
        return FLOW_ERR_RUNTIME;
    }
    if (out_result) *out_result = res;
    free(task);
    flow_clear_error(rt);
    return FLOW_OK;
}
