/* Flow Standalone C99 Runtime — RFC 8259 JSON Parser & Canonical Serializer */
#include "flow_internal.h"

#include <ctype.h>
#include <errno.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define FLOW_JSON_MAX_DEPTH 128

typedef enum {
    JSON_NULL = 0,
    JSON_BOOL,
    JSON_NUMBER,
    JSON_STRING,
    JSON_ARRAY,
    JSON_OBJECT
} FlowJsonKind;

typedef struct {
    char* key;
    size_t key_len;
    FlowJsonValue* val;
} FlowJsonPair;

struct FlowJsonValue {
    FlowJsonKind kind;
    bool bval;
    char* num_raw; /* exact canonical numeric token */
    char* str;
    size_t str_len;
    FlowJsonValue** items;
    size_t count;
    FlowJsonPair* pairs;
};

typedef struct {
    const char* src;
    size_t len;
    size_t pos;
    int depth;
    char err[256];
} JsonParser;

static void jp_err(JsonParser* p, const char* msg) {
    if (p->err[0] == '\0') {
        snprintf(p->err, sizeof(p->err), "JSON parse error at offset %zu: %s", p->pos, msg);
    }
}

static void jp_skip_ws(JsonParser* p) {
    while (p->pos < p->len) {
        char c = p->src[p->pos];
        if (c == ' ' || c == '\t' || c == '\n' || c == '\r') {
            p->pos++;
        } else {
            break;
        }
    }
}

void flow_json_free(FlowJsonValue* val) {
    if (!val) return;
    switch (val->kind) {
        case JSON_NUMBER:
            free(val->num_raw);
            break;
        case JSON_STRING:
            free(val->str);
            break;
        case JSON_ARRAY:
            for (size_t i = 0u; i < val->count; ++i) {
                flow_json_free(val->items[i]);
            }
            free(val->items);
            break;
        case JSON_OBJECT:
            for (size_t i = 0u; i < val->count; ++i) {
                free(val->pairs[i].key);
                flow_json_free(val->pairs[i].val);
            }
            free(val->pairs);
            break;
        default:
            break;
    }
    free(val);
}

static bool jp_parse_hex4(JsonParser* p, uint32_t* out) {
    if (p->pos + 4u > p->len) {
        jp_err(p, "truncated \\uXXXX escape");
        return false;
    }
    uint32_t v = 0u;
    for (int i = 0; i < 4; ++i) {
        char c = p->src[p->pos++];
        v <<= 4;
        if (c >= '0' && c <= '9') v |= (uint32_t)(c - '0');
        else if (c >= 'a' && c <= 'f') v |= (uint32_t)(c - 'a' + 10);
        else if (c >= 'A' && c <= 'F') v |= (uint32_t)(c - 'A' + 10);
        else {
            jp_err(p, "invalid hex digit in \\uXXXX escape");
            return false;
        }
    }
    *out = v;
    return true;
}

static bool jp_append_utf8(FlowBuf* b, uint32_t cp) {
    if (cp <= 0x7Fu) {
        return flow_buf_append_byte(b, (uint8_t)cp);
    } else if (cp <= 0x7FFu) {
        uint8_t out[2];
        out[0] = (uint8_t)(0xC0u | (cp >> 6));
        out[1] = (uint8_t)(0x80u | (cp & 0x3Fu));
        return flow_buf_append(b, out, 2u);
    } else if (cp <= 0xFFFFu) {
        uint8_t out[3];
        out[0] = (uint8_t)(0xE0u | (cp >> 12));
        out[1] = (uint8_t)(0x80u | ((cp >> 6) & 0x3Fu));
        out[2] = (uint8_t)(0x80u | (cp & 0x3Fu));
        return flow_buf_append(b, out, 3u);
    } else if (cp <= 0x10FFFFu) {
        uint8_t out[4];
        out[0] = (uint8_t)(0xF0u | (cp >> 18));
        out[1] = (uint8_t)(0x80u | ((cp >> 12) & 0x3Fu));
        out[2] = (uint8_t)(0x80u | ((cp >> 6) & 0x3Fu));
        out[3] = (uint8_t)(0x80u | (cp & 0x3Fu));
        return flow_buf_append(b, out, 4u);
    }
    return false;
}

static bool jp_parse_string_raw(JsonParser* p, char** out_str, size_t* out_len) {
    if (p->pos >= p->len || p->src[p->pos] != '"') {
        jp_err(p, "expected string opening quote");
        return false;
    }
    p->pos++;
    FlowBuf buf;
    flow_buf_init(&buf, 0u);
    while (p->pos < p->len) {
        unsigned char c = (unsigned char)p->src[p->pos++];
        if (c == '"') {
            *out_len = buf.len;
            *out_str = flow_buf_take_cstr(&buf);
            if (!*out_str) {
                jp_err(p, "out of memory");
                return false;
            }
            return true;
        }
        if (c < 0x20u) {
            flow_buf_free(&buf);
            jp_err(p, "unescaped control character in string");
            return false;
        }
        if (c == '\\') {
            if (p->pos >= p->len) {
                flow_buf_free(&buf);
                jp_err(p, "unterminated escape sequence");
                return false;
            }
            char esc = p->src[p->pos++];
            switch (esc) {
                case '"':  flow_buf_append_byte(&buf, '"'); break;
                case '\\': flow_buf_append_byte(&buf, '\\'); break;
                case '/':  flow_buf_append_byte(&buf, '/'); break;
                case 'b':  flow_buf_append_byte(&buf, '\b'); break;
                case 'f':  flow_buf_append_byte(&buf, '\f'); break;
                case 'n':  flow_buf_append_byte(&buf, '\n'); break;
                case 'r':  flow_buf_append_byte(&buf, '\r'); break;
                case 't':  flow_buf_append_byte(&buf, '\t'); break;
                case 'u': {
                    uint32_t cp = 0u;
                    if (!jp_parse_hex4(p, &cp)) {
                        flow_buf_free(&buf);
                        return false;
                    }
                    if (cp >= 0xD800u && cp <= 0xDBFFu) {
                        if (p->pos + 2u > p->len || p->src[p->pos] != '\\' || p->src[p->pos + 1u] != 'u') {
                            flow_buf_free(&buf);
                            jp_err(p, "missing low surrogate in \\u escape");
                            return false;
                        }
                        p->pos += 2u;
                        uint32_t lo = 0u;
                        if (!jp_parse_hex4(p, &lo) || lo < 0xDC00u || lo > 0xDFFFu) {
                            flow_buf_free(&buf);
                            jp_err(p, "invalid low surrogate");
                            return false;
                        }
                        cp = 0x10000u + (((cp - 0xD800u) << 10) | (lo - 0xDC00u));
                    } else if (cp >= 0xDC00u && cp <= 0xDFFFu) {
                        flow_buf_free(&buf);
                        jp_err(p, "unpaired low surrogate");
                        return false;
                    }
                    jp_append_utf8(&buf, cp);
                    break;
                }
                default:
                    flow_buf_free(&buf);
                    jp_err(p, "invalid escape character");
                    return false;
            }
        } else {
            flow_buf_append_byte(&buf, c);
        }
        if (buf.oom) {
            flow_buf_free(&buf);
            jp_err(p, "out of memory");
            return false;
        }
    }
    flow_buf_free(&buf);
    jp_err(p, "unterminated string");
    return false;
}

static FlowJsonValue* jp_parse_value(JsonParser* p);

static FlowJsonValue* jp_parse_number(JsonParser* p) {
    size_t start = p->pos;
    if (p->pos < p->len && p->src[p->pos] == '-') p->pos++;
    if (p->pos >= p->len) {
        jp_err(p, "expected digit in number");
        return NULL;
    }
    if (p->src[p->pos] == '0') {
        p->pos++;
        if (p->pos < p->len && isdigit((unsigned char)p->src[p->pos])) {
            jp_err(p, "leading zero in number");
            return NULL;
        }
    } else if (p->src[p->pos] >= '1' && p->src[p->pos] <= '9') {
        while (p->pos < p->len && isdigit((unsigned char)p->src[p->pos])) p->pos++;
    } else {
        jp_err(p, "invalid number");
        return NULL;
    }
    if (p->pos < p->len && p->src[p->pos] == '.') {
        p->pos++;
        if (p->pos >= p->len || !isdigit((unsigned char)p->src[p->pos])) {
            jp_err(p, "expected digit after decimal point");
            return NULL;
        }
        while (p->pos < p->len && isdigit((unsigned char)p->src[p->pos])) p->pos++;
    }
    if (p->pos < p->len && (p->src[p->pos] == 'e' || p->src[p->pos] == 'E')) {
        p->pos++;
        if (p->pos < p->len && (p->src[p->pos] == '+' || p->src[p->pos] == '-')) p->pos++;
        if (p->pos >= p->len || !isdigit((unsigned char)p->src[p->pos])) {
            jp_err(p, "expected digit in exponent");
            return NULL;
        }
        while (p->pos < p->len && isdigit((unsigned char)p->src[p->pos])) p->pos++;
    }
    FlowJsonValue* v = (FlowJsonValue*)calloc(1u, sizeof(FlowJsonValue));
    if (!v) {
        jp_err(p, "out of memory");
        return NULL;
    }
    v->kind = JSON_NUMBER;
    v->num_raw = flow_strdup_n(p->src + start, p->pos - start);
    if (!v->num_raw) {
        free(v);
        jp_err(p, "out of memory");
        return NULL;
    }
    return v;
}

static FlowJsonValue* jp_parse_array(JsonParser* p) {
    p->pos++; /* '[' */
    FlowJsonValue* arr = (FlowJsonValue*)calloc(1u, sizeof(FlowJsonValue));
    if (!arr) {
        jp_err(p, "out of memory");
        return NULL;
    }
    arr->kind = JSON_ARRAY;
    jp_skip_ws(p);
    if (p->pos < p->len && p->src[p->pos] == ']') {
        p->pos++;
        return arr;
    }
    size_t cap = 0u;
    for (;;) {
        jp_skip_ws(p);
        FlowJsonValue* item = jp_parse_value(p);
        if (!item) {
            flow_json_free(arr);
            return NULL;
        }
        if (arr->count == cap) {
            size_t ncap = cap ? cap * 2u : 4u;
            FlowJsonValue** next = (FlowJsonValue**)realloc(arr->items, ncap * sizeof(FlowJsonValue*));
            if (!next) {
                flow_json_free(item);
                flow_json_free(arr);
                jp_err(p, "out of memory");
                return NULL;
            }
            arr->items = next;
            cap = ncap;
        }
        arr->items[arr->count++] = item;
        jp_skip_ws(p);
        if (p->pos < p->len && p->src[p->pos] == ',') {
            p->pos++;
            continue;
        }
        if (p->pos < p->len && p->src[p->pos] == ']') {
            p->pos++;
            return arr;
        }
        flow_json_free(arr);
        jp_err(p, "expected ',' or ']' in array");
        return NULL;
    }
}

static FlowJsonValue* jp_parse_object(JsonParser* p) {
    p->pos++; /* '{' */
    FlowJsonValue* obj = (FlowJsonValue*)calloc(1u, sizeof(FlowJsonValue));
    if (!obj) {
        jp_err(p, "out of memory");
        return NULL;
    }
    obj->kind = JSON_OBJECT;
    jp_skip_ws(p);
    if (p->pos < p->len && p->src[p->pos] == '}') {
        p->pos++;
        return obj;
    }
    size_t cap = 0u;
    for (;;) {
        jp_skip_ws(p);
        char* key = NULL;
        size_t key_len = 0u;
        if (!jp_parse_string_raw(p, &key, &key_len)) {
            flow_json_free(obj);
            return NULL;
        }
        jp_skip_ws(p);
        if (p->pos >= p->len || p->src[p->pos] != ':') {
            free(key);
            flow_json_free(obj);
            jp_err(p, "expected ':' after object key");
            return NULL;
        }
        p->pos++;
        jp_skip_ws(p);
        FlowJsonValue* val = jp_parse_value(p);
        if (!val) {
            free(key);
            flow_json_free(obj);
            return NULL;
        }
        if (obj->count == cap) {
            size_t ncap = cap ? cap * 2u : 4u;
            FlowJsonPair* next = (FlowJsonPair*)realloc(obj->pairs, ncap * sizeof(FlowJsonPair));
            if (!next) {
                free(key);
                flow_json_free(val);
                flow_json_free(obj);
                jp_err(p, "out of memory");
                return NULL;
            }
            obj->pairs = next;
            cap = ncap;
        }
        obj->pairs[obj->count].key = key;
        obj->pairs[obj->count].key_len = key_len;
        obj->pairs[obj->count].val = val;
        obj->count++;

        jp_skip_ws(p);
        if (p->pos < p->len && p->src[p->pos] == ',') {
            p->pos++;
            continue;
        }
        if (p->pos < p->len && p->src[p->pos] == '}') {
            p->pos++;
            return obj;
        }
        flow_json_free(obj);
        jp_err(p, "expected ',' or '}' in object");
        return NULL;
    }
}

static FlowJsonValue* jp_parse_value(JsonParser* p) {
    jp_skip_ws(p);
    if (p->pos >= p->len) {
        jp_err(p, "unexpected end of input");
        return NULL;
    }
    if (p->depth >= FLOW_JSON_MAX_DEPTH) {
        jp_err(p, "maximum JSON nesting depth exceeded");
        return NULL;
    }
    char c = p->src[p->pos];
    if (c == '{') {
        p->depth++;
        FlowJsonValue* v = jp_parse_object(p);
        p->depth--;
        return v;
    }
    if (c == '[') {
        p->depth++;
        FlowJsonValue* v = jp_parse_array(p);
        p->depth--;
        return v;
    }
    if (c == '"') {
        char* s = NULL;
        size_t slen = 0u;
        if (!jp_parse_string_raw(p, &s, &slen)) return NULL;
        FlowJsonValue* v = (FlowJsonValue*)calloc(1u, sizeof(FlowJsonValue));
        if (!v) {
            free(s);
            jp_err(p, "out of memory");
            return NULL;
        }
        v->kind = JSON_STRING;
        v->str = s;
        v->str_len = slen;
        return v;
    }
    if (c == 't' && p->pos + 4u <= p->len && memcmp(p->src + p->pos, "true", 4u) == 0) {
        p->pos += 4u;
        FlowJsonValue* v = (FlowJsonValue*)calloc(1u, sizeof(FlowJsonValue));
        if (!v) { jp_err(p, "out of memory"); return NULL; }
        v->kind = JSON_BOOL;
        v->bval = true;
        return v;
    }
    if (c == 'f' && p->pos + 5u <= p->len && memcmp(p->src + p->pos, "false", 5u) == 0) {
        p->pos += 5u;
        FlowJsonValue* v = (FlowJsonValue*)calloc(1u, sizeof(FlowJsonValue));
        if (!v) { jp_err(p, "out of memory"); return NULL; }
        v->kind = JSON_BOOL;
        v->bval = false;
        return v;
    }
    if (c == 'n' && p->pos + 4u <= p->len && memcmp(p->src + p->pos, "null", 4u) == 0) {
        p->pos += 4u;
        FlowJsonValue* v = (FlowJsonValue*)calloc(1u, sizeof(FlowJsonValue));
        if (!v) { jp_err(p, "out of memory"); return NULL; }
        v->kind = JSON_NULL;
        return v;
    }
    if (c == '-' || (c >= '0' && c <= '9')) {
        return jp_parse_number(p);
    }
    jp_err(p, "unexpected token");
    return NULL;
}

static bool json_emit_escaped_string(FlowBuf* b, const char* s, size_t len) {
    if (!flow_buf_append_byte(b, '"')) return false;
    for (size_t i = 0u; i < len; ++i) {
        unsigned char c = (unsigned char)s[i];
        switch (c) {
            case '"':  if (!flow_buf_append_cstr(b, "\\\"")) return false; break;
            case '\\': if (!flow_buf_append_cstr(b, "\\\\")) return false; break;
            case '\b': if (!flow_buf_append_cstr(b, "\\b")) return false; break;
            case '\f': if (!flow_buf_append_cstr(b, "\\f")) return false; break;
            case '\n': if (!flow_buf_append_cstr(b, "\\n")) return false; break;
            case '\r': if (!flow_buf_append_cstr(b, "\\r")) return false; break;
            case '\t': if (!flow_buf_append_cstr(b, "\\t")) return false; break;
            default:
                if (c < 0x20u) {
                    char esc[7];
                    snprintf(esc, sizeof(esc), "\\u%04x", (unsigned)c);
                    if (!flow_buf_append_cstr(b, esc)) return false;
                } else {
                    if (!flow_buf_append_byte(b, c)) return false;
                }
                break;
        }
    }
    return flow_buf_append_byte(b, '"');
}

static bool json_emit_value(FlowBuf* b, const FlowJsonValue* v) {
    switch (v->kind) {
        case JSON_NULL:
            return flow_buf_append_cstr(b, "null");
        case JSON_BOOL:
            return flow_buf_append_cstr(b, v->bval ? "true" : "false");
        case JSON_NUMBER:
            return flow_buf_append_cstr(b, v->num_raw);
        case JSON_STRING:
            return json_emit_escaped_string(b, v->str, v->str_len);
        case JSON_ARRAY:
            if (!flow_buf_append_byte(b, '[')) return false;
            for (size_t i = 0u; i < v->count; ++i) {
                if (i > 0u && !flow_buf_append_byte(b, ',')) return false;
                if (!json_emit_value(b, v->items[i])) return false;
            }
            return flow_buf_append_byte(b, ']');
        case JSON_OBJECT:
            if (!flow_buf_append_byte(b, '{')) return false;
            for (size_t i = 0u; i < v->count; ++i) {
                if (i > 0u && !flow_buf_append_byte(b, ',')) return false;
                if (!json_emit_escaped_string(b, v->pairs[i].key, v->pairs[i].key_len)) return false;
                if (!flow_buf_append_byte(b, ':')) return false;
                if (!json_emit_value(b, v->pairs[i].val)) return false;
            }
            return flow_buf_append_byte(b, '}');
    }
    return false;
}

FlowJsonValue* flow_json_parse(FlowRuntime* rt, const char* input) {
    if (!rt || !input) {
        if (rt) flow_set_error(rt, "Null pointer argument to flow_json_parse");
        return NULL;
    }
    size_t len = strlen(input);
    if (!flow_validate_utf8((const uint8_t*)input, len)) {
        flow_set_error(rt, "Invalid UTF-8 in JSON input");
        return NULL;
    }
    JsonParser p;
    memset(&p, 0, sizeof(p));
    p.src = input;
    p.len = len;
    FlowJsonValue* val = jp_parse_value(&p);
    if (!val) {
        flow_set_error(rt, "%s", p.err[0] ? p.err : "JSON parse error");
        return NULL;
    }
    jp_skip_ws(&p);
    if (p.pos != p.len) {
        flow_json_free(val);
        flow_set_error(rt, "JSON parse error: trailing characters at offset %zu", p.pos);
        return NULL;
    }
    flow_clear_error(rt);
    return val;
}

int32_t flow_json_stringify(FlowRuntime* rt, const FlowJsonValue* val, char** out_json) {
    if (out_json) *out_json = NULL;
    if (!rt || !val || !out_json) {
        if (rt) flow_set_error(rt, "Null pointer argument to flow_json_stringify");
        return FLOW_ERR_NULL_POINTER;
    }
    FlowBuf b;
    flow_buf_init(&b, 0u);
    if (!json_emit_value(&b, val)) {
        flow_buf_free(&b);
        flow_set_error(rt, "Out of memory serializing JSON");
        return FLOW_ERR_INTERNAL;
    }
    *out_json = flow_buf_take_cstr(&b);
    if (!*out_json) {
        flow_set_error(rt, "Out of memory serializing JSON");
        return FLOW_ERR_INTERNAL;
    }
    flow_clear_error(rt);
    return FLOW_OK;
}

int32_t flow_json_validate(FlowRuntime* rt, const char* input) {
    if (!rt || !input) {
        if (rt) flow_set_error(rt, "Null pointer argument to flow_json_validate");
        return FLOW_ERR_NULL_POINTER;
    }
    FlowJsonValue* v = flow_json_parse(rt, input);
    if (!v) return FLOW_ERR_RUNTIME;
    flow_json_free(v);
    return FLOW_OK;
}
