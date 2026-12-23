/* Flow Standalone C99 Runtime — FlowB v1/v2 Bytecode Loader, Verifier, VM & Source Compiler */
#include "flow_internal.h"

#include <ctype.h>
#include <inttypes.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define FLOWB_MAX_IMAGE      ((size_t)(32u * 1024u * 1024u))
#define FLOWB_MAX_EXPR_DEPTH 256u
#define FLOWB_MAX_BLK_DEPTH  64u
#define FLOWB_MAX_ARGS       256u
#define FLOWB_MAX_TEXT       ((size_t)(1024u * 1024u))
#define FLOWB_MAX_CALL_DEPTH 256u
#define FLOW_DEC_SCALE       ((int64_t)1000000)

/* FlowB type tags (v1: 0..5, v2: 6..10) */
enum {
    FTY_NONE        = 0,
    FTY_WHOLE       = 1,
    FTY_DECIMAL     = 2,
    FTY_TEXT        = 3,
    FTY_BOOLEAN     = 4,
    FTY_NOTHING     = 5,
    FTY_LIST_WHOLE  = 6,
    FTY_LIST_DEC    = 7,
    FTY_LIST_TEXT   = 8,
    FTY_LIST_BOOL   = 9,
    FTY_LIST_NONE   = 10
};

/* FlowB expression opcodes */
enum {
    EX_WHOLE   = 1,
    EX_DECIMAL = 2,
    EX_TEXT    = 3,
    EX_TRUE    = 4,
    EX_FALSE   = 5,
    EX_NOTHING = 6,
    EX_READ    = 7,
    EX_CALL    = 8,
    EX_LIST    = 9,
    EX_ITEM    = 10,
    EX_LENGTH  = 11,
    EX_BYTE    = 12,
    EX_OR      = 16,
    EX_AND     = 17,
    EX_NOT     = 18,
    EX_EQ      = 19,
    EX_NE      = 20,
    EX_GT      = 21,
    EX_LT      = 22,
    EX_GE      = 23,
    EX_LE      = 24,
    EX_CONCAT  = 25,
    EX_PLUS    = 26,
    EX_MINUS   = 27,
    EX_TIMES   = 28,
    EX_DIVIDE  = 29
};

/* FlowB statement opcodes */
enum {
    ST_SAY          = 32,
    ST_STORE        = 33,
    ST_ASK          = 34,
    ST_IF           = 35,
    ST_REPEAT       = 36,
    ST_WHILE        = 37,
    ST_RUN          = 38,
    ST_RETURN_VALUE = 39,
    ST_RETURN       = 40,
    ST_BREAK        = 41,
    ST_CONTINUE     = 42,
    ST_HALT         = 43,
    ST_APPEND       = 44
};

typedef struct FlowBExpr FlowBExpr;
typedef struct FlowBStmt FlowBStmt;

typedef struct {
    FlowBStmt* stmts;
    size_t count;
} FlowBBlock;

struct FlowBExpr {
    uint32_t line, col;
    uint8_t op;
    int64_t num;
    char* text;
    size_t text_len;
    uint8_t list_ty;
    FlowBExpr** args;
    size_t arg_count;
};

typedef struct {
    bool has_cond;
    FlowBExpr* cond;
    FlowBBlock body;
} FlowBIfArm;

struct FlowBStmt {
    uint32_t line, col;
    uint8_t op;
    char* name;
    char* prompt;
    uint8_t ty;
    FlowBExpr* expr;
    FlowBExpr** args;
    size_t arg_count;
    FlowBBlock body;
    FlowBIfArm* arms;
    size_t arm_count;
};

typedef struct {
    char* name;
    uint8_t ty;
} FlowBParam;

typedef struct {
    uint32_t line, col;
    char* name;
    uint8_t result_ty;
    FlowBParam* params;
    size_t param_count;
    FlowBBlock body;
} FlowBDef;

typedef struct {
    uint8_t version;
    FlowBDef* defs;
    size_t def_count;
    FlowBBlock main_body;
} FlowBProg;

/* ---- AST Teardown ---- */

static void free_expr(FlowBExpr* e) {
    if (!e) return;
    free(e->text);
    for (size_t i = 0u; i < e->arg_count; ++i) {
        free_expr(e->args[i]);
    }
    free(e->args);
    free(e);
}

static void free_block(FlowBBlock* b);

static void free_stmt(FlowBStmt* s) {
    free(s->name);
    free(s->prompt);
    free_expr(s->expr);
    for (size_t i = 0u; i < s->arg_count; ++i) {
        free_expr(s->args[i]);
    }
    free(s->args);
    free_block(&s->body);
    for (size_t i = 0u; i < s->arm_count; ++i) {
        free_expr(s->arms[i].cond);
        free_block(&s->arms[i].body);
    }
    free(s->arms);
}

static void free_block(FlowBBlock* b) {
    for (size_t i = 0u; i < b->count; ++i) {
        free_stmt(&b->stmts[i]);
    }
    free(b->stmts);
    b->stmts = NULL;
    b->count = 0u;
}

static void free_prog(FlowBProg* p) {
    for (size_t i = 0u; i < p->def_count; ++i) {
        free(p->defs[i].name);
        for (size_t j = 0u; j < p->defs[i].param_count; ++j) {
            free(p->defs[i].params[j].name);
        }
        free(p->defs[i].params);
        free_block(&p->defs[i].body);
    }
    free(p->defs);
    free_block(&p->main_body);
}

/* ---- FlowB Binary Decoder & Verifier ---- */

typedef struct {
    const uint8_t* data;
    size_t len;
    size_t pos;
    uint8_t version;
    char err[256];
} Reader;

static void rd_err(Reader* r, const char* msg) {
    if (r->err[0] == '\0') {
        snprintf(r->err, sizeof(r->err), "F4001: %s (offset %zu)", msg, r->pos);
    }
}

static bool rd_u8(Reader* r, uint8_t* out) {
    if (r->pos >= r->len) { rd_err(r, "Truncated bytecode"); return false; }
    *out = r->data[r->pos++];
    return true;
}

static bool rd_u32(Reader* r, uint32_t* out) {
    if (r->len - r->pos < 4u) { rd_err(r, "Truncated u32"); return false; }
    const uint8_t* p = r->data + r->pos;
    *out = (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
    r->pos += 4u;
    return true;
}

static bool rd_i64(Reader* r, int64_t* out) {
    if (r->len - r->pos < 8u) { rd_err(r, "Truncated i64"); return false; }
    uint64_t v = 0u;
    for (int i = 0; i < 8; ++i) {
        v |= ((uint64_t)r->data[r->pos + (size_t)i]) << (8 * i);
    }
    r->pos += 8u;
    *out = (int64_t)v;
    return true;
}

static bool rd_pos(Reader* r, uint32_t* line, uint32_t* col) {
    return rd_u32(r, line) && rd_u32(r, col);
}

static bool rd_str(Reader* r, size_t max_len, char** out_str, size_t* out_len) {
    uint32_t n = 0u;
    if (!rd_u32(r, &n)) return false;
    if (n > max_len || n > r->len - r->pos) {
        rd_err(r, "String length out of bounds");
        return false;
    }
    if (!flow_validate_utf8(r->data + r->pos, n)) {
        rd_err(r, "Invalid UTF-8 string in bytecode");
        return false;
    }
    char* s = flow_strdup_n((const char*)(r->data + r->pos), n);
    if (!s) { rd_err(r, "Out of memory"); return false; }
    r->pos += n;
    *out_str = s;
    if (out_len) *out_len = n;
    return true;
}

static bool rd_ty(Reader* r, bool allow_none, uint8_t* out) {
    uint8_t t = 0u;
    if (!rd_u8(r, &t)) return false;
    if (t == FTY_NONE) {
        if (!allow_none) { rd_err(r, "Unexpected empty type tag"); return false; }
        *out = t;
        return true;
    }
    if (t >= FTY_WHOLE && t <= FTY_NOTHING) {
        *out = t;
        return true;
    }
    if (r->version >= 2u && t >= FTY_LIST_WHOLE && t <= FTY_LIST_NONE) {
        *out = t;
        return true;
    }
    rd_err(r, "Unknown or unsupported type tag");
    return false;
}

static FlowBExpr* rd_expr(Reader* r, uint32_t depth) {
    if (depth > FLOWB_MAX_EXPR_DEPTH) {
        rd_err(r, "Expression nesting depth exceeded");
        return NULL;
    }
    FlowBExpr* e = (FlowBExpr*)calloc(1u, sizeof(FlowBExpr));
    if (!e) { rd_err(r, "Out of memory"); return NULL; }
    if (!rd_pos(r, &e->line, &e->col) || !rd_u8(r, &e->op)) {
        free_expr(e);
        return NULL;
    }
    switch (e->op) {
        case EX_WHOLE:
        case EX_DECIMAL:
            if (!rd_i64(r, &e->num)) { free_expr(e); return NULL; }
            return e;
        case EX_TEXT:
            if (!rd_str(r, FLOWB_MAX_TEXT, &e->text, &e->text_len)) { free_expr(e); return NULL; }
            return e;
        case EX_TRUE:
        case EX_FALSE:
        case EX_NOTHING:
            return e;
        case EX_READ:
            if (!rd_str(r, 1024u, &e->text, &e->text_len)) { free_expr(e); return NULL; }
            return e;
        case EX_CALL: {
            if (!rd_str(r, 1024u, &e->text, &e->text_len)) { free_expr(e); return NULL; }
            uint32_t n = 0u;
            if (!rd_u32(r, &n) || n > FLOWB_MAX_ARGS) {
                rd_err(r, "Invalid call argument count");
                free_expr(e);
                return NULL;
            }
            if (n > 0u) {
                e->args = (FlowBExpr**)calloc(n, sizeof(FlowBExpr*));
                if (!e->args) { rd_err(r, "Out of memory"); free_expr(e); return NULL; }
                e->arg_count = n;
                for (uint32_t i = 0u; i < n; ++i) {
                    e->args[i] = rd_expr(r, depth + 1u);
                    if (!e->args[i]) { free_expr(e); return NULL; }
                }
            }
            return e;
        }
        case EX_LIST: {
            if (r->version < 2u) { rd_err(r, "List opcode requires FlowB v2"); free_expr(e); return NULL; }
            if (!rd_ty(r, false, &e->list_ty)) { free_expr(e); return NULL; }
            uint32_t n = 0u;
            if (!rd_u32(r, &n) || n > FLOWB_MAX_ARGS) {
                rd_err(r, "Invalid list literal count");
                free_expr(e);
                return NULL;
            }
            if (n > 0u) {
                e->args = (FlowBExpr**)calloc(n, sizeof(FlowBExpr*));
                if (!e->args) { rd_err(r, "Out of memory"); free_expr(e); return NULL; }
                e->arg_count = n;
                for (uint32_t i = 0u; i < n; ++i) {
                    e->args[i] = rd_expr(r, depth + 1u);
                    if (!e->args[i]) { free_expr(e); return NULL; }
                }
            }
            return e;
        }
        case EX_ITEM:
        case EX_BYTE: {
            if (r->version < 2u) { rd_err(r, "Collection opcode requires FlowB v2"); free_expr(e); return NULL; }
            e->args = (FlowBExpr**)calloc(2u, sizeof(FlowBExpr*));
            if (!e->args) { rd_err(r, "Out of memory"); free_expr(e); return NULL; }
            e->arg_count = 2u;
            e->args[0] = rd_expr(r, depth + 1u);
            e->args[1] = rd_expr(r, depth + 1u);
            if (!e->args[0] || !e->args[1]) { free_expr(e); return NULL; }
            return e;
        }
        case EX_LENGTH: {
            if (r->version < 2u) { rd_err(r, "Length opcode requires FlowB v2"); free_expr(e); return NULL; }
            e->args = (FlowBExpr**)calloc(1u, sizeof(FlowBExpr*));
            if (!e->args) { rd_err(r, "Out of memory"); free_expr(e); return NULL; }
            e->arg_count = 1u;
            e->args[0] = rd_expr(r, depth + 1u);
            if (!e->args[0]) { free_expr(e); return NULL; }
            return e;
        }
        default:
            if (e->op >= EX_OR && e->op <= EX_DIVIDE) {
                size_t arity = (e->op == EX_NOT) ? 1u : 2u;
                e->args = (FlowBExpr**)calloc(arity, sizeof(FlowBExpr*));
                if (!e->args) { rd_err(r, "Out of memory"); free_expr(e); return NULL; }
                e->arg_count = arity;
                for (size_t i = 0u; i < arity; ++i) {
                    e->args[i] = rd_expr(r, depth + 1u);
                    if (!e->args[i]) { free_expr(e); return NULL; }
                }
                return e;
            }
            rd_err(r, "Unknown expression opcode");
            free_expr(e);
            return NULL;
    }
}

static bool rd_block(Reader* r, uint32_t depth, FlowBBlock* out) {
    if (depth > FLOWB_MAX_BLK_DEPTH) {
        rd_err(r, "Block nesting depth exceeded");
        return false;
    }
    uint32_t n = 0u;
    if (!rd_u32(r, &n)) return false;
    if (n > 100000u) { rd_err(r, "Too many statements in block"); return false; }
    out->stmts = n ? (FlowBStmt*)calloc(n, sizeof(FlowBStmt)) : NULL;
    if (n && !out->stmts) { rd_err(r, "Out of memory"); return false; }
    out->count = n;

    for (uint32_t i = 0u; i < n; ++i) {
        FlowBStmt* s = &out->stmts[i];
        if (!rd_pos(r, &s->line, &s->col) || !rd_u8(r, &s->op)) return false;
        switch (s->op) {
            case ST_SAY:
            case ST_RETURN_VALUE:
                s->expr = rd_expr(r, 0u);
                if (!s->expr) return false;
                break;
            case ST_STORE:
                if (!rd_str(r, 1024u, &s->name, NULL)) return false;
                if (!rd_ty(r, true, &s->ty)) return false;
                s->expr = rd_expr(r, 0u);
                if (!s->expr) return false;
                break;
            case ST_ASK:
                if (!rd_str(r, FLOWB_MAX_TEXT, &s->prompt, NULL)) return false;
                if (!rd_str(r, 1024u, &s->name, NULL)) return false;
                if (!rd_ty(r, false, &s->ty)) return false;
                break;
            case ST_IF: {
                uint32_t ac = 0u;
                if (!rd_u32(r, &ac) || ac == 0u || ac > 1024u) {
                    rd_err(r, "Invalid if arm count");
                    return false;
                }
                s->arms = (FlowBIfArm*)calloc(ac, sizeof(FlowBIfArm));
                if (!s->arms) { rd_err(r, "Out of memory"); return false; }
                s->arm_count = ac;
                for (uint32_t a = 0u; a < ac; ++a) {
                    uint8_t flag = 0u;
                    if (!rd_u8(r, &flag) || flag > 1u) {
                        rd_err(r, "Invalid if arm flag");
                        return false;
                    }
                    s->arms[a].has_cond = (flag == 1u);
                    if (flag == 0u && a + 1u != ac) {
                        rd_err(r, "Else arm must be last");
                        return false;
                    }
                    if (flag == 1u) {
                        s->arms[a].cond = rd_expr(r, 0u);
                        if (!s->arms[a].cond) return false;
                    }
                    if (!rd_block(r, depth + 1u, &s->arms[a].body)) return false;
                }
                break;
            }
            case ST_REPEAT:
            case ST_WHILE:
                s->expr = rd_expr(r, 0u);
                if (!s->expr) return false;
                if (!rd_block(r, depth + 1u, &s->body)) return false;
                break;
            case ST_RUN: {
                if (!rd_str(r, 1024u, &s->name, NULL)) return false;
                uint32_t ac = 0u;
                if (!rd_u32(r, &ac) || ac > FLOWB_MAX_ARGS) {
                    rd_err(r, "Invalid run argument count");
                    return false;
                }
                if (ac > 0u) {
                    s->args = (FlowBExpr**)calloc(ac, sizeof(FlowBExpr*));
                    if (!s->args) { rd_err(r, "Out of memory"); return false; }
                    s->arg_count = ac;
                    for (uint32_t a = 0u; a < ac; ++a) {
                        s->args[a] = rd_expr(r, 0u);
                        if (!s->args[a]) return false;
                    }
                }
                break;
            }
            case ST_RETURN:
            case ST_BREAK:
            case ST_CONTINUE:
            case ST_HALT:
                break;
            case ST_APPEND:
                if (r->version < 2u) { rd_err(r, "Append requires FlowB v2"); return false; }
                if (!rd_str(r, 1024u, &s->name, NULL)) return false;
                s->expr = rd_expr(r, 0u);
                if (!s->expr) return false;
                break;
            default:
                rd_err(r, "Unknown statement opcode");
                return false;
        }
    }
    return true;
}

static bool decode_flowb(const uint8_t* data, size_t len, FlowBProg* out, char* err_out, size_t err_cap) {
    memset(out, 0, sizeof(*out));
    if (len < 8u || len > FLOWB_MAX_IMAGE) {
        snprintf(err_out, err_cap, "F4001: Invalid FlowB image size (%zu bytes)", len);
        return false;
    }
    if (memcmp(data, "FLOWB", 5u) != 0 || data[6] != 0u || data[7] != 1u ||
        (data[5] != 1u && data[5] != 2u)) {
        snprintf(err_out, err_cap, "F4001: Unsupported or invalid FlowB header");
        return false;
    }
    Reader r;
    memset(&r, 0, sizeof(r));
    r.data = data;
    r.len = len;
    r.pos = 8u;
    r.version = data[5];
    out->version = r.version;

    uint32_t dc = 0u;
    if (!rd_u32(&r, &dc) || dc > 10000u) {
        rd_err(&r, "Invalid definition count");
        goto fail;
    }
    out->defs = dc ? (FlowBDef*)calloc(dc, sizeof(FlowBDef)) : NULL;
    if (dc && !out->defs) { rd_err(&r, "Out of memory"); goto fail; }
    out->def_count = dc;

    for (uint32_t i = 0u; i < dc; ++i) {
        FlowBDef* d = &out->defs[i];
        if (!rd_pos(&r, &d->line, &d->col)) goto fail;
        if (!rd_str(&r, 1024u, &d->name, NULL)) goto fail;
        for (uint32_t prev = 0u; prev < i; ++prev) {
            if (strcmp(out->defs[prev].name, d->name) == 0) {
                rd_err(&r, "Duplicate definition name");
                goto fail;
            }
        }
        if (!rd_ty(&r, true, &d->result_ty)) goto fail;
        uint32_t pc = 0u;
        if (!rd_u32(&r, &pc) || pc > FLOWB_MAX_ARGS) {
            rd_err(&r, "Invalid parameter count");
            goto fail;
        }
        d->params = pc ? (FlowBParam*)calloc(pc, sizeof(FlowBParam)) : NULL;
        if (pc && !d->params) { rd_err(&r, "Out of memory"); goto fail; }
        d->param_count = pc;
        for (uint32_t j = 0u; j < pc; ++j) {
            if (!rd_str(&r, 1024u, &d->params[j].name, NULL)) goto fail;
            for (uint32_t pj = 0u; pj < j; ++pj) {
                if (strcmp(d->params[pj].name, d->params[j].name) == 0) {
                    rd_err(&r, "Duplicate parameter name");
                    goto fail;
                }
            }
            if (!rd_ty(&r, false, &d->params[j].ty)) goto fail;
        }
        if (!rd_block(&r, 0u, &d->body)) goto fail;
    }

    if (!rd_block(&r, 0u, &out->main_body)) goto fail;
    if (r.pos != r.len) {
        rd_err(&r, "Trailing bytes at end of FlowB image");
        goto fail;
    }
    return true;

fail:
    snprintf(err_out, err_cap, "%s", r.err[0] ? r.err : "F4001: Bytecode decode failed");
    free_prog(out);
    return false;
}

/* ---- FlowB VM Values & Execution ---- */

typedef enum {
    VAL_WHOLE = 1,
    VAL_DECIMAL = 2,
    VAL_TEXT = 3,
    VAL_BOOL = 4,
    VAL_NOTHING = 5,
    VAL_LIST = 6
} ValKind;

typedef struct FlowVal FlowVal;

typedef struct {
    FlowVal* items;
    size_t len;
    size_t cap;
    uint8_t elem_ty;
} FlowList;

struct FlowVal {
    ValKind kind;
    int64_t num;
    bool bval;
    char* str;
    size_t str_len;
    FlowList* list;
};

typedef struct {
    char* name;
    FlowVal val;
} VarSlot;

typedef struct {
    VarSlot* slots;
    size_t count;
    size_t cap;
} Frame;

typedef enum {
    CTRL_NONE = 0,
    CTRL_RETURN,
    CTRL_BREAK,
    CTRL_CONTINUE,
    CTRL_HALT,
    CTRL_ERROR
} CtrlKind;

typedef struct {
    const FlowBProg* prog;
    uint64_t steps;
    uint64_t step_limit;
    size_t mem_used;
    size_t mem_limit;
    uint32_t call_depth;
    FlowBuf out;
    CtrlKind ctrl;
    FlowVal ret_val;
    char err[256];
} VM;

static void vm_err(VM* vm, const char* fmt, ...) {
    if (vm->ctrl == CTRL_ERROR) return;
    vm->ctrl = CTRL_ERROR;
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(vm->err, sizeof(vm->err), fmt, ap);
    va_end(ap);
}

static bool vm_step(VM* vm) {
    vm->steps++;
    if (vm->steps > vm->step_limit) {
        vm_err(vm, "F3005: step limit exceeded (%" PRIu64 ")", vm->step_limit);
        return false;
    }
    return true;
}

static bool vm_charge_mem(VM* vm, size_t bytes) {
    if (bytes > vm->mem_limit || vm->mem_used > vm->mem_limit - bytes) {
        vm_err(vm, "F3006: memory limit exceeded (%zu bytes)", vm->mem_limit);
        return false;
    }
    vm->mem_used += bytes;
    return true;
}

static void val_free(FlowVal* v) {
    if (!v) return;
    if (v->kind == VAL_TEXT) {
        free(v->str);
        v->str = NULL;
    } else if (v->kind == VAL_LIST && v->list) {
        for (size_t i = 0u; i < v->list->len; ++i) {
            val_free(&v->list->items[i]);
        }
        free(v->list->items);
        free(v->list);
        v->list = NULL;
    }
    v->kind = VAL_NOTHING;
}

static bool val_clone(VM* vm, const FlowVal* src, FlowVal* dst) {
    memset(dst, 0, sizeof(*dst));
    dst->kind = src->kind;
    dst->num = src->num;
    dst->bval = src->bval;
    if (src->kind == VAL_TEXT) {
        if (!vm_charge_mem(vm, src->str_len + 1u)) return false;
        dst->str = flow_strdup_n(src->str ? src->str : "", src->str_len);
        if (!dst->str) { vm_err(vm, "Out of memory"); return false; }
        dst->str_len = src->str_len;
    } else if (src->kind == VAL_LIST && src->list) {
        if (!vm_charge_mem(vm, sizeof(FlowList) + src->list->len * sizeof(FlowVal))) return false;
        FlowList* nl = (FlowList*)calloc(1u, sizeof(FlowList));
        if (!nl) { vm_err(vm, "Out of memory"); return false; }
        nl->elem_ty = src->list->elem_ty;
        nl->len = src->list->len;
        nl->cap = src->list->len;
        if (nl->len > 0u) {
            nl->items = (FlowVal*)calloc(nl->len, sizeof(FlowVal));
            if (!nl->items) { free(nl); vm_err(vm, "Out of memory"); return false; }
            for (size_t i = 0u; i < nl->len; ++i) {
                if (!val_clone(vm, &src->list->items[i], &nl->items[i])) {
                    for (size_t j = 0u; j < i; ++j) val_free(&nl->items[j]);
                    free(nl->items);
                    free(nl);
                    return false;
                }
            }
        }
        dst->list = nl;
    }
    return true;
}

static void frame_free(Frame* f) {
    for (size_t i = 0u; i < f->count; ++i) {
        free(f->slots[i].name);
        val_free(&f->slots[i].val);
    }
    free(f->slots);
    f->slots = NULL;
    f->count = 0u;
    f->cap = 0u;
}

static FlowVal* frame_get(Frame* f, const char* name) {
    for (size_t i = 0u; i < f->count; ++i) {
        if (strcmp(f->slots[i].name, name) == 0) return &f->slots[i].val;
    }
    return NULL;
}

static bool frame_set(VM* vm, Frame* f, const char* name, FlowVal v) {
    for (size_t i = 0u; i < f->count; ++i) {
        if (strcmp(f->slots[i].name, name) == 0) {
            val_free(&f->slots[i].val);
            f->slots[i].val = v;
            return true;
        }
    }
    if (f->count == f->cap) {
        size_t ncap = f->cap ? f->cap * 2u : 8u;
        VarSlot* next = (VarSlot*)realloc(f->slots, ncap * sizeof(VarSlot));
        if (!next) { val_free(&v); vm_err(vm, "Out of memory"); return false; }
        f->slots = next;
        f->cap = ncap;
    }
    f->slots[f->count].name = flow_strdup_n(name, strlen(name));
    if (!f->slots[f->count].name) { val_free(&v); vm_err(vm, "Out of memory"); return false; }
    f->slots[f->count].val = v;
    f->count++;
    return true;
}

static void format_decimal(int64_t scaled, char* buf, size_t cap) {
    bool neg = scaled < 0;
    uint64_t mag = neg ? ((uint64_t)(-(scaled + 1)) + 1u) : (uint64_t)scaled;
    uint64_t whole = mag / (uint64_t)FLOW_DEC_SCALE;
    uint64_t frac = mag % (uint64_t)FLOW_DEC_SCALE;
    char frac_s[8];
    snprintf(frac_s, sizeof(frac_s), "%06" PRIu64, frac);
    size_t flen = 6u;
    while (flen > 1u && frac_s[flen - 1u] == '0') flen--;
    frac_s[flen] = '\0';
    snprintf(buf, cap, "%s%" PRIu64 ".%s", neg ? "-" : "", whole, frac_s);
}

static bool val_append_text(FlowBuf* b, const FlowVal* v) {
    char tmp[64];
    switch (v->kind) {
        case VAL_WHOLE:
            snprintf(tmp, sizeof(tmp), "%" PRId64, v->num);
            return flow_buf_append_cstr(b, tmp);
        case VAL_DECIMAL:
            format_decimal(v->num, tmp, sizeof(tmp));
            return flow_buf_append_cstr(b, tmp);
        case VAL_TEXT:
            return flow_buf_append(b, v->str ? v->str : "", v->str_len);
        case VAL_BOOL:
            return flow_buf_append_cstr(b, v->bval ? "true" : "false");
        case VAL_NOTHING:
            return flow_buf_append_cstr(b, "nothing");
        case VAL_LIST:
            return flow_buf_append_cstr(b, "[list]");
    }
    return false;
}

static const FlowBDef* find_def(const FlowBProg* prog, const char* name) {
    for (size_t i = 0u; i < prog->def_count; ++i) {
        if (strcmp(prog->defs[i].name, name) == 0) return &prog->defs[i];
    }
    return NULL;
}

static bool eval_expr(VM* vm, Frame* f, const FlowBExpr* e, FlowVal* out);
static void exec_block(VM* vm, Frame* f, const FlowBBlock* b);

static bool to_decimal_scaled(VM* vm, const FlowVal* v, int64_t* out) {
    if (v->kind == VAL_DECIMAL) { *out = v->num; return true; }
    if (v->kind == VAL_WHOLE) {
        if (v->num > INT64_MAX / FLOW_DEC_SCALE || v->num < INT64_MIN / FLOW_DEC_SCALE) {
            vm_err(vm, "F3002: numeric overflow converting whole to decimal");
            return false;
        }
        *out = v->num * FLOW_DEC_SCALE;
        return true;
    }
    vm_err(vm, "F3001: expected numeric value");
    return false;
}

static bool eval_expr(VM* vm, Frame* f, const FlowBExpr* e, FlowVal* out) {
    memset(out, 0, sizeof(*out));
    out->kind = VAL_NOTHING;
    if (!vm_step(vm)) return false;

    switch (e->op) {
        case EX_WHOLE:
            out->kind = VAL_WHOLE;
            out->num = e->num;
            return true;
        case EX_DECIMAL:
            out->kind = VAL_DECIMAL;
            out->num = e->num;
            return true;
        case EX_TEXT:
            if (!vm_charge_mem(vm, e->text_len + 1u)) return false;
            out->kind = VAL_TEXT;
            out->str = flow_strdup_n(e->text ? e->text : "", e->text_len);
            if (!out->str) { vm_err(vm, "Out of memory"); return false; }
            out->str_len = e->text_len;
            return true;
        case EX_TRUE:
            out->kind = VAL_BOOL;
            out->bval = true;
            return true;
        case EX_FALSE:
            out->kind = VAL_BOOL;
            out->bval = false;
            return true;
        case EX_NOTHING:
            out->kind = VAL_NOTHING;
            return true;
        case EX_READ: {
            FlowVal* slot = frame_get(f, e->text);
            if (!slot) { vm_err(vm, "F3001: undefined variable '%s'", e->text); return false; }
            return val_clone(vm, slot, out);
        }
        case EX_CALL: {
            const FlowBDef* def = find_def(vm->prog, e->text);
            if (!def || def->param_count != e->arg_count) {
                vm_err(vm, "F3001: unknown function or arity mismatch '%s'", e->text);
                return false;
            }
            if (vm->call_depth >= FLOWB_MAX_CALL_DEPTH) {
                vm_err(vm, "F3004: call stack overflow");
                return false;
            }
            Frame callee;
            memset(&callee, 0, sizeof(callee));
            for (size_t i = 0u; i < e->arg_count; ++i) {
                FlowVal av;
                if (!eval_expr(vm, f, e->args[i], &av)) { frame_free(&callee); return false; }
                if (!frame_set(vm, &callee, def->params[i].name, av)) { frame_free(&callee); return false; }
            }
            vm->call_depth++;
            exec_block(vm, &callee, &def->body);
            vm->call_depth--;
            frame_free(&callee);
            if (vm->ctrl == CTRL_ERROR || vm->ctrl == CTRL_HALT) return false;
            if (vm->ctrl == CTRL_RETURN) {
                *out = vm->ret_val;
                memset(&vm->ret_val, 0, sizeof(vm->ret_val));
                vm->ret_val.kind = VAL_NOTHING;
                vm->ctrl = CTRL_NONE;
            }
            return true;
        }
        case EX_LIST: {
            if (!vm_charge_mem(vm, sizeof(FlowList) + e->arg_count * sizeof(FlowVal))) return false;
            FlowList* l = (FlowList*)calloc(1u, sizeof(FlowList));
            if (!l) { vm_err(vm, "Out of memory"); return false; }
            l->elem_ty = e->list_ty;
            l->len = e->arg_count;
            l->cap = e->arg_count;
            if (l->len > 0u) {
                l->items = (FlowVal*)calloc(l->len, sizeof(FlowVal));
                if (!l->items) { free(l); vm_err(vm, "Out of memory"); return false; }
                for (size_t i = 0u; i < l->len; ++i) {
                    if (!eval_expr(vm, f, e->args[i], &l->items[i])) {
                        for (size_t j = 0u; j < i; ++j) val_free(&l->items[j]);
                        free(l->items);
                        free(l);
                        return false;
                    }
                }
            }
            out->kind = VAL_LIST;
            out->list = l;
            return true;
        }
        case EX_ITEM: {
            FlowVal idx, lst;
            if (!eval_expr(vm, f, e->args[0], &idx)) return false;
            if (!eval_expr(vm, f, e->args[1], &lst)) { val_free(&idx); return false; }
            if (idx.kind != VAL_WHOLE || lst.kind != VAL_LIST || !lst.list) {
                val_free(&idx); val_free(&lst);
                vm_err(vm, "F3001: invalid list index operation");
                return false;
            }
            if (idx.num < 1 || (uint64_t)idx.num > (uint64_t)lst.list->len) {
                val_free(&idx); val_free(&lst);
                vm_err(vm, "F3003: list index out of bounds");
                return false;
            }
            bool ok = val_clone(vm, &lst.list->items[(size_t)(idx.num - 1)], out);
            val_free(&idx);
            val_free(&lst);
            return ok;
        }
        case EX_LENGTH: {
            FlowVal target;
            if (!eval_expr(vm, f, e->args[0], &target)) return false;
            out->kind = VAL_WHOLE;
            if (target.kind == VAL_LIST && target.list) {
                out->num = (int64_t)target.list->len;
            } else if (target.kind == VAL_TEXT) {
                out->num = (int64_t)target.str_len;
            } else {
                val_free(&target);
                vm_err(vm, "F3001: length requires list or text");
                return false;
            }
            val_free(&target);
            return true;
        }
        case EX_BYTE: {
            FlowVal idx, txt;
            if (!eval_expr(vm, f, e->args[0], &idx)) return false;
            if (!eval_expr(vm, f, e->args[1], &txt)) { val_free(&idx); return false; }
            if (idx.kind != VAL_WHOLE || txt.kind != VAL_TEXT) {
                val_free(&idx); val_free(&txt);
                vm_err(vm, "F3001: byte requires whole index and text");
                return false;
            }
            if (idx.num < 1 || (uint64_t)idx.num > (uint64_t)txt.str_len) {
                val_free(&idx); val_free(&txt);
                vm_err(vm, "F3003: text byte index out of bounds");
                return false;
            }
            out->kind = VAL_WHOLE;
            out->num = (int64_t)(uint8_t)txt.str[(size_t)(idx.num - 1)];
            val_free(&idx);
            val_free(&txt);
            return true;
        }
        case EX_NOT: {
            FlowVal a;
            if (!eval_expr(vm, f, e->args[0], &a)) return false;
            out->kind = VAL_BOOL;
            out->bval = !a.bval;
            val_free(&a);
            return true;
        }
        case EX_OR:
        case EX_AND: {
            FlowVal a;
            if (!eval_expr(vm, f, e->args[0], &a)) return false;
            bool short_circuit = (e->op == EX_OR) ? a.bval : !a.bval;
            val_free(&a);
            if (short_circuit) {
                out->kind = VAL_BOOL;
                out->bval = (e->op == EX_OR);
                return true;
            }
            FlowVal b;
            if (!eval_expr(vm, f, e->args[1], &b)) return false;
            out->kind = VAL_BOOL;
            out->bval = b.bval;
            val_free(&b);
            return true;
        }
        case EX_CONCAT: {
            FlowVal a, b;
            if (!eval_expr(vm, f, e->args[0], &a)) return false;
            if (!eval_expr(vm, f, e->args[1], &b)) { val_free(&a); return false; }
            FlowBuf buf;
            flow_buf_init(&buf, FLOWB_MAX_TEXT);
            val_append_text(&buf, &a);
            val_append_text(&buf, &b);
            val_free(&a);
            val_free(&b);
            if (buf.oom || !vm_charge_mem(vm, buf.len + 1u)) {
                flow_buf_free(&buf);
                if (vm->ctrl != CTRL_ERROR) vm_err(vm, "F3006: text concat exceeded memory limit");
                return false;
            }
            out->kind = VAL_TEXT;
            out->str_len = buf.len;
            out->str = flow_buf_take_cstr(&buf);
            return out->str != NULL;
        }
        default: {
            FlowVal a, b;
            if (!eval_expr(vm, f, e->args[0], &a)) return false;
            if (!eval_expr(vm, f, e->args[1], &b)) { val_free(&a); return false; }
            bool ok = true;
            if (e->op == EX_EQ || e->op == EX_NE) {
                bool eq = false;
                if (a.kind == b.kind) {
                    if (a.kind == VAL_WHOLE || a.kind == VAL_DECIMAL) eq = (a.num == b.num);
                    else if (a.kind == VAL_BOOL) eq = (a.bval == b.bval);
                    else if (a.kind == VAL_NOTHING) eq = true;
                    else if (a.kind == VAL_TEXT) {
                        eq = (a.str_len == b.str_len &&
                              (a.str_len == 0u || memcmp(a.str, b.str, a.str_len) == 0));
                    }
                } else if ((a.kind == VAL_WHOLE && b.kind == VAL_DECIMAL) ||
                           (a.kind == VAL_DECIMAL && b.kind == VAL_WHOLE)) {
                    int64_t da = 0, db = 0;
                    ok = to_decimal_scaled(vm, &a, &da) && to_decimal_scaled(vm, &b, &db);
                    eq = (da == db);
                }
                out->kind = VAL_BOOL;
                out->bval = (e->op == EX_EQ) ? eq : !eq;
            } else if (e->op == EX_GT || e->op == EX_LT || e->op == EX_GE || e->op == EX_LE) {
                int64_t va = 0, vb = 0;
                if (a.kind == VAL_WHOLE && b.kind == VAL_WHOLE) {
                    va = a.num; vb = b.num;
                } else {
                    ok = to_decimal_scaled(vm, &a, &va) && to_decimal_scaled(vm, &b, &vb);
                }
                out->kind = VAL_BOOL;
                if (e->op == EX_GT) out->bval = va > vb;
                else if (e->op == EX_LT) out->bval = va < vb;
                else if (e->op == EX_GE) out->bval = va >= vb;
                else out->bval = va <= vb;
            } else if (e->op == EX_PLUS || e->op == EX_MINUS || e->op == EX_TIMES || e->op == EX_DIVIDE) {
                bool dec = (a.kind == VAL_DECIMAL || b.kind == VAL_DECIMAL || e->op == EX_DIVIDE);
                if (!dec) {
                    out->kind = VAL_WHOLE;
                    if (e->op == EX_PLUS) out->num = a.num + b.num;
                    else if (e->op == EX_MINUS) out->num = a.num - b.num;
                    else out->num = a.num * b.num;
                } else {
                    int64_t da = 0, db = 0;
                    ok = to_decimal_scaled(vm, &a, &da) && to_decimal_scaled(vm, &b, &db);
                    if (ok) {
                        out->kind = VAL_DECIMAL;
                        if (e->op == EX_PLUS) out->num = da + db;
                        else if (e->op == EX_MINUS) out->num = da - db;
                        else if (e->op == EX_TIMES) {
                            double prod = ((double)da * (double)db) / (double)FLOW_DEC_SCALE;
                            out->num = (int64_t)(prod >= 0.0 ? prod + 0.5 : prod - 0.5);
                        } else {
                            if (db == 0) {
                                vm_err(vm, "F3002: division by zero");
                                ok = false;
                            } else {
                                double q = ((double)da * (double)FLOW_DEC_SCALE) / (double)db;
                                out->num = (int64_t)(q >= 0.0 ? q + 0.5 : q - 0.5);
                            }
                        }
                    }
                }
            } else {
                vm_err(vm, "Unknown binary opcode");
                ok = false;
            }
            val_free(&a);
            val_free(&b);
            return ok;
        }
    }
}

static void exec_block(VM* vm, Frame* f, const FlowBBlock* b) {
    for (size_t i = 0u; i < b->count && vm->ctrl == CTRL_NONE; ++i) {
        if (!vm_step(vm)) return;
        const FlowBStmt* s = &b->stmts[i];
        switch (s->op) {
            case ST_SAY: {
                FlowVal v;
                if (!eval_expr(vm, f, s->expr, &v)) return;
                val_append_text(&vm->out, &v);
                flow_buf_append_byte(&vm->out, '\n');
                val_free(&v);
                if (vm->out.oom) {
                    vm_err(vm, "F3006: stdout buffer exceeded memory limit");
                    return;
                }
                break;
            }
            case ST_STORE: {
                FlowVal v;
                if (!eval_expr(vm, f, s->expr, &v)) return;
                if (!frame_set(vm, f, s->name, v)) return;
                break;
            }
            case ST_ASK:
                vm_err(vm, "F3007: interactive Ask is unavailable in headless embedded runtime");
                return;
            case ST_IF: {
                for (size_t a = 0u; a < s->arm_count; ++a) {
                    if (!s->arms[a].has_cond) {
                        exec_block(vm, f, &s->arms[a].body);
                        break;
                    }
                    FlowVal cond;
                    if (!eval_expr(vm, f, s->arms[a].cond, &cond)) return;
                    bool take = cond.bval;
                    val_free(&cond);
                    if (take) {
                        exec_block(vm, f, &s->arms[a].body);
                        break;
                    }
                }
                break;
            }
            case ST_REPEAT: {
                FlowVal cnt;
                if (!eval_expr(vm, f, s->expr, &cnt)) return;
                int64_t times = (cnt.kind == VAL_WHOLE && cnt.num > 0) ? cnt.num : 0;
                val_free(&cnt);
                for (int64_t k = 0; k < times && vm->ctrl == CTRL_NONE; ++k) {
                    exec_block(vm, f, &s->body);
                    if (vm->ctrl == CTRL_CONTINUE) vm->ctrl = CTRL_NONE;
                    else if (vm->ctrl == CTRL_BREAK) { vm->ctrl = CTRL_NONE; break; }
                }
                break;
            }
            case ST_WHILE: {
                while (vm->ctrl == CTRL_NONE) {
                    FlowVal cond;
                    if (!eval_expr(vm, f, s->expr, &cond)) return;
                    bool go = cond.bval;
                    val_free(&cond);
                    if (!go) break;
                    exec_block(vm, f, &s->body);
                    if (vm->ctrl == CTRL_CONTINUE) vm->ctrl = CTRL_NONE;
                    else if (vm->ctrl == CTRL_BREAK) { vm->ctrl = CTRL_NONE; break; }
                }
                break;
            }
            case ST_RUN: {
                const FlowBDef* def = find_def(vm->prog, s->name);
                if (!def || def->param_count != s->arg_count) {
                    vm_err(vm, "F3001: unknown procedure '%s'", s->name);
                    return;
                }
                if (vm->call_depth >= FLOWB_MAX_CALL_DEPTH) {
                    vm_err(vm, "F3004: call stack overflow");
                    return;
                }
                Frame callee;
                memset(&callee, 0, sizeof(callee));
                for (size_t a = 0u; a < s->arg_count; ++a) {
                    FlowVal av;
                    if (!eval_expr(vm, f, s->args[a], &av)) { frame_free(&callee); return; }
                    if (!frame_set(vm, &callee, def->params[a].name, av)) { frame_free(&callee); return; }
                }
                vm->call_depth++;
                exec_block(vm, &callee, &def->body);
                vm->call_depth--;
                frame_free(&callee);
                if (vm->ctrl == CTRL_RETURN) {
                    val_free(&vm->ret_val);
                    vm->ctrl = CTRL_NONE;
                }
                break;
            }
            case ST_RETURN_VALUE: {
                FlowVal v;
                if (!eval_expr(vm, f, s->expr, &v)) return;
                val_free(&vm->ret_val);
                vm->ret_val = v;
                vm->ctrl = CTRL_RETURN;
                return;
            }
            case ST_RETURN:
                vm->ctrl = CTRL_RETURN;
                return;
            case ST_BREAK:
                vm->ctrl = CTRL_BREAK;
                return;
            case ST_CONTINUE:
                vm->ctrl = CTRL_CONTINUE;
                return;
            case ST_HALT:
                vm->ctrl = CTRL_HALT;
                return;
            case ST_APPEND: {
                FlowVal* target = frame_get(f, s->name);
                if (!target || target->kind != VAL_LIST || !target->list) {
                    vm_err(vm, "F3001: append target '%s' is not a list", s->name);
                    return;
                }
                FlowVal v;
                if (!eval_expr(vm, f, s->expr, &v)) return;
                FlowList* l = target->list;
                if (l->len == l->cap) {
                    size_t ncap = l->cap ? l->cap * 2u : 4u;
                    if (!vm_charge_mem(vm, (ncap - l->cap) * sizeof(FlowVal))) { val_free(&v); return; }
                    FlowVal* next = (FlowVal*)realloc(l->items, ncap * sizeof(FlowVal));
                    if (!next) { val_free(&v); vm_err(vm, "Out of memory"); return; }
                    l->items = next;
                    l->cap = ncap;
                }
                l->items[l->len++] = v;
                break;
            }
            default:
                vm_err(vm, "Unknown statement opcode");
                return;
        }
    }
}

int32_t flow_vm_run_bytecode(
    FlowRuntime* rt,
    const uint8_t* bytes,
    size_t len,
    char** out_stdout
) {
    FlowBProg prog;
    char derr[256] = {0};
    if (!decode_flowb(bytes, len, &prog, derr, sizeof(derr))) {
        flow_set_error(rt, "%s", derr);
        return FLOW_ERR_BYTECODE;
    }

    pthread_mutex_lock(&rt->lock);
    uint64_t step_limit = rt->step_limit;
    size_t mem_limit = rt->memory_limit;
    pthread_mutex_unlock(&rt->lock);

    VM vm;
    memset(&vm, 0, sizeof(vm));
    vm.prog = &prog;
    vm.step_limit = step_limit;
    vm.mem_limit = mem_limit;
    flow_buf_init(&vm.out, mem_limit);

    Frame root;
    memset(&root, 0, sizeof(root));
    exec_block(&vm, &root, &prog.main_body);
    frame_free(&root);
    val_free(&vm.ret_val);
    free_prog(&prog);

    if (vm.ctrl == CTRL_ERROR) {
        flow_buf_free(&vm.out);
        flow_set_error(rt, "%s", vm.err);
        return FLOW_ERR_RUNTIME;
    }

    *out_stdout = flow_buf_take_cstr(&vm.out);
    if (!*out_stdout) {
        flow_set_error(rt, "Out of memory capturing stdout");
        return FLOW_ERR_INTERNAL;
    }
    return FLOW_OK;
}

/* ---- Lightweight Embedded Flow Source -> FlowB v1 Compiler ---- */

static void wr_u32(FlowBuf* b, uint32_t v) {
    uint8_t tmp[4] = {
        (uint8_t)(v & 0xFFu), (uint8_t)((v >> 8) & 0xFFu),
        (uint8_t)((v >> 16) & 0xFFu), (uint8_t)((v >> 24) & 0xFFu)
    };
    flow_buf_append(b, tmp, 4u);
}

static void wr_i64(FlowBuf* b, int64_t v) {
    uint64_t u = (uint64_t)v;
    uint8_t tmp[8];
    for (int i = 0; i < 8; ++i) tmp[i] = (uint8_t)((u >> (8 * i)) & 0xFFu);
    flow_buf_append(b, tmp, 8u);
}

static void wr_str(FlowBuf* b, const char* s, size_t n) {
    wr_u32(b, (uint32_t)n);
    if (n > 0u) flow_buf_append(b, s, n);
}

static void wr_pos(FlowBuf* b, uint32_t line) {
    wr_u32(b, line);
    wr_u32(b, 1u);
}

static const char* trim_left(const char* s) {
    while (*s == ' ' || *s == '\t' || *s == '\r') s++;
    return s;
}

static bool emit_simple_expr(FlowBuf* b, uint32_t line, const char* raw, char* err, size_t err_cap) {
    const char* s = trim_left(raw);
    size_t len = strlen(s);
    while (len > 0u && (s[len - 1u] == ' ' || s[len - 1u] == '\t' || s[len - 1u] == '\r')) len--;
    if (len == 0u) {
        snprintf(err, err_cap, "Line %u: empty expression", line);
        return false;
    }

    /* Check " followed by " outside quotes */
    bool in_q = false;
    for (size_t i = 0u; i + 13u <= len; ++i) {
        if (s[i] == '"') in_q = !in_q;
        if (!in_q && memcmp(s + i, " followed by ", 13u) == 0) {
            char* lhs = flow_strdup_n(s, i);
            char* rhs = flow_strdup_n(s + i + 13u, len - (i + 13u));
            wr_pos(b, line);
            flow_buf_append_byte(b, EX_CONCAT);
            bool ok = lhs && rhs &&
                      emit_simple_expr(b, line, lhs, err, err_cap) &&
                      emit_simple_expr(b, line, rhs, err, err_cap);
            free(lhs);
            free(rhs);
            return ok;
        }
    }

    /* Binary arithmetic: plus / minus / times / divided by */
    static const struct { const char* tok; size_t tlen; uint8_t op; } binops[] = {
        {" plus ", 6u, EX_PLUS},
        {" minus ", 7u, EX_MINUS},
        {" times ", 7u, EX_TIMES},
        {" divided by ", 12u, EX_DIVIDE},
    };
    for (size_t oi = 0u; oi < sizeof(binops) / sizeof(binops[0]); ++oi) {
        in_q = false;
        for (size_t i = 0u; i + binops[oi].tlen <= len; ++i) {
            if (s[i] == '"') in_q = !in_q;
            if (!in_q && memcmp(s + i, binops[oi].tok, binops[oi].tlen) == 0) {
                char* lhs = flow_strdup_n(s, i);
                char* rhs = flow_strdup_n(s + i + binops[oi].tlen, len - (i + binops[oi].tlen));
                wr_pos(b, line);
                flow_buf_append_byte(b, binops[oi].op);
                bool ok = lhs && rhs &&
                          emit_simple_expr(b, line, lhs, err, err_cap) &&
                          emit_simple_expr(b, line, rhs, err, err_cap);
                free(lhs);
                free(rhs);
                return ok;
            }
        }
    }

    if (len >= 2u && s[0] == '"' && s[len - 1u] == '"') {
        wr_pos(b, line);
        flow_buf_append_byte(b, EX_TEXT);
        wr_str(b, s + 1u, len - 2u);
        return true;
    }
    if (len == 4u && memcmp(s, "true", 4u) == 0) {
        wr_pos(b, line); flow_buf_append_byte(b, EX_TRUE); return true;
    }
    if (len == 5u && memcmp(s, "false", 5u) == 0) {
        wr_pos(b, line); flow_buf_append_byte(b, EX_FALSE); return true;
    }
    if (len == 7u && memcmp(s, "nothing", 7u) == 0) {
        wr_pos(b, line); flow_buf_append_byte(b, EX_NOTHING); return true;
    }

    /* Integer literal */
    char* copy = flow_strdup_n(s, len);
    if (!copy) return false;
    char* endp = NULL;
    long long iv = strtoll(copy, &endp, 10);
    if (endp && *endp == '\0') {
        wr_pos(b, line);
        flow_buf_append_byte(b, EX_WHOLE);
        wr_i64(b, (int64_t)iv);
        free(copy);
        return true;
    }

    /* Variable read (normalized lowercase) */
    for (size_t i = 0u; i < len; ++i) {
        copy[i] = (char)tolower((unsigned char)copy[i]);
    }
    wr_pos(b, line);
    flow_buf_append_byte(b, EX_READ);
    wr_str(b, copy, len);
    free(copy);
    return true;
}

int32_t flow_vm_compile_source(
    FlowRuntime* rt,
    const char* source,
    uint8_t** out_bytes,
    size_t* out_len
) {
    FlowBuf stmts;
    flow_buf_init(&stmts, FLOWB_MAX_IMAGE);
    uint32_t stmt_count = 0u;
    uint32_t line_no = 0u;
    char cerr[256] = {0};

    const char* p = source;
    while (*p) {
        const char* nl = strchr(p, '\n');
        size_t llen = nl ? (size_t)(nl - p) : strlen(p);
        line_no++;
        char* line = flow_strdup_n(p, llen);
        if (!line) { flow_buf_free(&stmts); flow_set_error(rt, "Out of memory"); return FLOW_ERR_INTERNAL; }
        p = nl ? (nl + 1u) : (p + llen);

        const char* t = trim_left(line);
        if (*t == '\0' || *t == '#') {
            free(line);
            continue;
        }
        if (strncmp(t, "Say ", 4u) == 0) {
            wr_pos(&stmts, line_no);
            flow_buf_append_byte(&stmts, ST_SAY);
            if (!emit_simple_expr(&stmts, line_no, t + 4u, cerr, sizeof(cerr))) {
                free(line);
                flow_buf_free(&stmts);
                flow_set_error(rt, "F2001: %s", cerr);
                return FLOW_ERR_COMPILE;
            }
            stmt_count++;
        } else if (strncmp(t, "Set ", 4u) == 0) {
            const char* to_pos = strstr(t + 4u, " to ");
            if (!to_pos) {
                free(line);
                flow_buf_free(&stmts);
                flow_set_error(rt, "F2001: Line %u: expected 'to' in Set statement", line_no);
                return FLOW_ERR_COMPILE;
            }
            size_t nlen = (size_t)(to_pos - (t + 4u));
            char* vname = flow_strdup_n(t + 4u, nlen);
            if (!vname) { free(line); flow_buf_free(&stmts); return FLOW_ERR_INTERNAL; }
            for (size_t i = 0u; i < nlen; ++i) vname[i] = (char)tolower((unsigned char)vname[i]);
            wr_pos(&stmts, line_no);
            flow_buf_append_byte(&stmts, ST_STORE);
            wr_str(&stmts, vname, nlen);
            flow_buf_append_byte(&stmts, FTY_NONE);
            free(vname);
            if (!emit_simple_expr(&stmts, line_no, to_pos + 4u, cerr, sizeof(cerr))) {
                free(line);
                flow_buf_free(&stmts);
                flow_set_error(rt, "F2001: %s", cerr);
                return FLOW_ERR_COMPILE;
            }
            stmt_count++;
        } else if (strcmp(t, "Halt") == 0) {
            wr_pos(&stmts, line_no);
            flow_buf_append_byte(&stmts, ST_HALT);
            stmt_count++;
        } else {
            free(line);
            flow_buf_free(&stmts);
            flow_set_error(rt, "F2001: Line %u: unsupported statement in embedded compiler", line_no);
            return FLOW_ERR_COMPILE;
        }
        free(line);
    }

    FlowBuf img;
    flow_buf_init(&img, FLOWB_MAX_IMAGE);
    static const uint8_t hdr[8] = {'F', 'L', 'O', 'W', 'B', 1u, 0u, 1u};
    flow_buf_append(&img, hdr, 8u);
    wr_u32(&img, 0u); /* 0 definitions */
    wr_u32(&img, stmt_count);
    if (stmts.len > 0u) flow_buf_append(&img, stmts.data, stmts.len);
    flow_buf_free(&stmts);

    if (img.oom) {
        flow_buf_free(&img);
        flow_set_error(rt, "Out of memory encoding FlowB bytecode");
        return FLOW_ERR_INTERNAL;
    }
    *out_bytes = img.data;
    *out_len = img.len;
    return FLOW_OK;
}

int32_t flow_vm_eval_source(
    FlowRuntime* rt,
    const char* source,
    char** out_stdout
) {
    uint8_t* bytes = NULL;
    size_t len = 0u;
    int32_t rc = flow_vm_compile_source(rt, source, &bytes, &len);
    if (rc != FLOW_OK) return rc;
    rc = flow_vm_run_bytecode(rt, bytes, len, out_stdout);
    flow_runtime_free_bytes(bytes, len);
    return rc;
}
