/* Flow Desktop GUI & 2D Game C-ABI Host Library (libflow_gfx) */
#include "flow_gfx.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef FLOW_GFX_SDL2
#include <SDL2/SDL.h>
#endif

#define FLOW_GFX_MAX_CONTEXTS 64
#define FLOW_GFX_MAX_DIM 4096
#define FLOW_GFX_KEY_QUEUE_CAP 256
#define FLOW_GFX_MAX_PATH 4096

typedef struct {
    int in_use;
    int64_t width;
    int64_t height;
    uint8_t *rgba;
    int64_t key_queue[FLOW_GFX_KEY_QUEUE_CAP];
    size_t key_head;
    size_t key_tail;
    size_t key_count;
    int64_t frame_count;
    int64_t elapsed_ms;
#ifdef FLOW_GFX_SDL2
    SDL_Window *window;
    SDL_Renderer *renderer;
    SDL_Texture *texture;
#endif
} FlowGfxContext;

static FlowGfxContext g_contexts[FLOW_GFX_MAX_CONTEXTS];

static FlowGfxContext *get_ctx(int64_t handle) {
    if (handle < 1 || handle > FLOW_GFX_MAX_CONTEXTS) {
        return NULL;
    }
    FlowGfxContext *c = &g_contexts[handle - 1];
    if (!c->in_use || c->rgba == NULL) {
        return NULL;
    }
    return c;
}

static void unpack_rgba(int64_t rgba, uint8_t *r, uint8_t *g, uint8_t *b, uint8_t *a) {
    uint32_t v = (uint32_t)((uint64_t)rgba & 0xFFFFFFFFULL);
    *r = (uint8_t)((v >> 24) & 0xFFU);
    *g = (uint8_t)((v >> 16) & 0xFFU);
    *b = (uint8_t)((v >> 8) & 0xFFU);
    *a = (uint8_t)(v & 0xFFU);
}

static int put_pixel_unchecked(FlowGfxContext *c, int64_t x, int64_t y,
                               uint8_t r, uint8_t g, uint8_t b, uint8_t a) {
    if (x < 0 || y < 0 || x >= c->width || y >= c->height) {
        return 0;
    }
    size_t idx = ((size_t)y * (size_t)c->width + (size_t)x) * 4U;
    c->rgba[idx + 0] = r;
    c->rgba[idx + 1] = g;
    c->rgba[idx + 2] = b;
    c->rgba[idx + 3] = a;
    return 1;
}

static int copy_cpath(const uint8_t *path, size_t path_len, char *out, size_t out_cap) {
    if (path == NULL || path_len == 0 || path_len >= out_cap) {
        return 0;
    }
    for (size_t i = 0; i < path_len; i++) {
        if (path[i] == 0) {
            return 0;
        }
        out[i] = (char)path[i];
    }
    out[path_len] = '\0';
    return 1;
}

int64_t flow_gfx_create(int64_t width, int64_t height) {
    if (width <= 0 || height <= 0 || width > FLOW_GFX_MAX_DIM || height > FLOW_GFX_MAX_DIM) {
        return 0;
    }
    for (int i = 0; i < FLOW_GFX_MAX_CONTEXTS; i++) {
        if (!g_contexts[i].in_use) {
            size_t bytes = (size_t)width * (size_t)height * 4U;
            uint8_t *buf = (uint8_t *)calloc(bytes, 1U);
            if (buf == NULL) {
                return 0;
            }
            FlowGfxContext *c = &g_contexts[i];
            memset(c, 0, sizeof(*c));
            c->in_use = 1;
            c->width = width;
            c->height = height;
            c->rgba = buf;
#ifdef FLOW_GFX_SDL2
            if (SDL_WasInit(SDL_INIT_VIDEO) == 0) {
                SDL_Init(SDL_INIT_VIDEO);
            }
            c->window = SDL_CreateWindow(
                "Flow Graphics",
                SDL_WINDOWPOS_CENTERED,
                SDL_WINDOWPOS_CENTERED,
                (int)width,
                (int)height,
                SDL_WINDOW_SHOWN
            );
            if (c->window != NULL) {
                c->renderer = SDL_CreateRenderer(c->window, -1, SDL_RENDERER_ACCELERATED);
                if (c->renderer != NULL) {
                    c->texture = SDL_CreateTexture(
                        c->renderer,
                        SDL_PIXELFORMAT_RGBA32,
                        SDL_TEXTUREACCESS_STREAMING,
                        (int)width,
                        (int)height
                    );
                }
            }
#endif
            return (int64_t)(i + 1);
        }
    }
    return 0;
}

int64_t flow_gfx_destroy(int64_t ctx) {
    FlowGfxContext *c = get_ctx(ctx);
    if (c == NULL) {
        return 0;
    }
#ifdef FLOW_GFX_SDL2
    if (c->texture != NULL) {
        SDL_DestroyTexture(c->texture);
    }
    if (c->renderer != NULL) {
        SDL_DestroyRenderer(c->renderer);
    }
    if (c->window != NULL) {
        SDL_DestroyWindow(c->window);
    }
#endif
    free(c->rgba);
    memset(c, 0, sizeof(*c));
    return 1;
}

int64_t flow_gfx_clear(int64_t ctx, int64_t rgba) {
    FlowGfxContext *c = get_ctx(ctx);
    if (c == NULL) {
        return 0;
    }
    uint8_t r, g, b, a;
    unpack_rgba(rgba, &r, &g, &b, &a);
    size_t pixels = (size_t)c->width * (size_t)c->height;
    for (size_t i = 0; i < pixels; i++) {
        size_t idx = i * 4U;
        c->rgba[idx + 0] = r;
        c->rgba[idx + 1] = g;
        c->rgba[idx + 2] = b;
        c->rgba[idx + 3] = a;
    }
    return 1;
}

int64_t flow_gfx_set_pixel(int64_t ctx, int64_t x, int64_t y, int64_t rgba) {
    FlowGfxContext *c = get_ctx(ctx);
    if (c == NULL) {
        return 0;
    }
    uint8_t r, g, b, a;
    unpack_rgba(rgba, &r, &g, &b, &a);
    return (int64_t)put_pixel_unchecked(c, x, y, r, g, b, a);
}

int64_t flow_gfx_get_pixel(int64_t ctx, int64_t x, int64_t y) {
    FlowGfxContext *c = get_ctx(ctx);
    if (c == NULL || x < 0 || y < 0 || x >= c->width || y >= c->height) {
        return -1;
    }
    size_t idx = ((size_t)y * (size_t)c->width + (size_t)x) * 4U;
    uint32_t packed = ((uint32_t)c->rgba[idx + 0] << 24)
                    | ((uint32_t)c->rgba[idx + 1] << 16)
                    | ((uint32_t)c->rgba[idx + 2] << 8)
                    | ((uint32_t)c->rgba[idx + 3]);
    return (int64_t)packed;
}

int64_t flow_gfx_fill_rect(int64_t ctx, int64_t x, int64_t y, int64_t w, int64_t h, int64_t rgba) {
    FlowGfxContext *c = get_ctx(ctx);
    if (c == NULL || w <= 0 || h <= 0) {
        return 0;
    }
    uint8_t r, g, b, a;
    unpack_rgba(rgba, &r, &g, &b, &a);
    int64_t x0 = x < 0 ? 0 : x;
    int64_t y0 = y < 0 ? 0 : y;
    int64_t x1 = (x + w) > c->width ? c->width : (x + w);
    int64_t y1 = (y + h) > c->height ? c->height : (y + h);
    int64_t drawn = 0;
    for (int64_t py = y0; py < y1; py++) {
        for (int64_t px = x0; px < x1; px++) {
            drawn += put_pixel_unchecked(c, px, py, r, g, b, a);
        }
    }
    return drawn;
}

int64_t flow_gfx_draw_line(int64_t ctx, int64_t x0, int64_t y0, int64_t x1, int64_t y1, int64_t rgba) {
    FlowGfxContext *c = get_ctx(ctx);
    if (c == NULL) {
        return 0;
    }
    uint8_t r, g, b, a;
    unpack_rgba(rgba, &r, &g, &b, &a);
    int64_t dx = x1 >= x0 ? (x1 - x0) : (x0 - x1);
    int64_t sx = x0 < x1 ? 1 : -1;
    int64_t dy = y1 >= y0 ? -(y1 - y0) : -(y0 - y1);
    int64_t sy = y0 < y1 ? 1 : -1;
    int64_t err = dx + dy;
    int64_t drawn = 0;
    int64_t cx = x0;
    int64_t cy = y0;
    for (;;) {
        drawn += put_pixel_unchecked(c, cx, cy, r, g, b, a);
        if (cx == x1 && cy == y1) {
            break;
        }
        int64_t e2 = 2 * err;
        if (e2 >= dy) {
            err += dy;
            cx += sx;
        }
        if (e2 <= dx) {
            err += dx;
            cy += sy;
        }
    }
    return drawn;
}

int64_t flow_gfx_fill_circle(int64_t ctx, int64_t cx, int64_t cy, int64_t radius, int64_t rgba) {
    FlowGfxContext *c = get_ctx(ctx);
    if (c == NULL || radius < 0) {
        return 0;
    }
    uint8_t r, g, b, a;
    unpack_rgba(rgba, &r, &g, &b, &a);
    int64_t r2 = radius * radius;
    int64_t y0 = (cy - radius) < 0 ? 0 : (cy - radius);
    int64_t y1 = (cy + radius) >= c->height ? (c->height - 1) : (cy + radius);
    int64_t x0 = (cx - radius) < 0 ? 0 : (cx - radius);
    int64_t x1 = (cx + radius) >= c->width ? (c->width - 1) : (cx + radius);
    int64_t drawn = 0;
    for (int64_t py = y0; py <= y1; py++) {
        int64_t dy = py - cy;
        for (int64_t px = x0; px <= x1; px++) {
            int64_t dx = px - cx;
            if (dx * dx + dy * dy <= r2) {
                drawn += put_pixel_unchecked(c, px, py, r, g, b, a);
            }
        }
    }
    return drawn;
}

int64_t flow_gfx_push_key(int64_t ctx, int64_t keycode) {
    FlowGfxContext *c = get_ctx(ctx);
    if (c == NULL || c->key_count >= FLOW_GFX_KEY_QUEUE_CAP) {
        return 0;
    }
    c->key_queue[c->key_tail] = keycode;
    c->key_tail = (c->key_tail + 1U) % FLOW_GFX_KEY_QUEUE_CAP;
    c->key_count++;
    return 1;
}

int64_t flow_gfx_poll_key(int64_t ctx) {
    FlowGfxContext *c = get_ctx(ctx);
    if (c == NULL || c->key_count == 0) {
        return 0;
    }
    int64_t key = c->key_queue[c->key_head];
    c->key_head = (c->key_head + 1U) % FLOW_GFX_KEY_QUEUE_CAP;
    c->key_count--;
    return key;
}

int64_t flow_gfx_tick(int64_t ctx, int64_t dt_ms) {
    FlowGfxContext *c = get_ctx(ctx);
    if (c == NULL) {
        return 0;
    }
    if (dt_ms > 0) {
        c->elapsed_ms += dt_ms;
    }
    c->frame_count++;
#ifdef FLOW_GFX_SDL2
    SDL_Event ev;
    while (SDL_PollEvent(&ev)) {
        if (ev.type == SDL_KEYDOWN) {
            flow_gfx_push_key(ctx, (int64_t)ev.key.keysym.sym);
        }
    }
#endif
    return c->frame_count;
}

int64_t flow_gfx_present(int64_t ctx) {
    FlowGfxContext *c = get_ctx(ctx);
    if (c == NULL) {
        return 0;
    }
#ifdef FLOW_GFX_SDL2
    if (c->renderer != NULL && c->texture != NULL) {
        SDL_UpdateTexture(c->texture, NULL, c->rgba, (int)(c->width * 4));
        SDL_RenderClear(c->renderer);
        SDL_RenderCopy(c->renderer, c->texture, NULL, NULL);
        SDL_RenderPresent(c->renderer);
    }
#endif
    return 1;
}

int64_t flow_gfx_save_ppm(int64_t ctx, const uint8_t *path, size_t path_len) {
    FlowGfxContext *c = get_ctx(ctx);
    if (c == NULL) {
        return 0;
    }
    char cpath[FLOW_GFX_MAX_PATH];
    if (!copy_cpath(path, path_len, cpath, sizeof(cpath))) {
        return 0;
    }
    FILE *fp = fopen(cpath, "wb");
    if (fp == NULL) {
        return 0;
    }
    char header[64];
    int hlen = snprintf(header, sizeof(header), "P6\n%lld %lld\n255\n",
                        (long long)c->width, (long long)c->height);
    if (hlen <= 0 || fwrite(header, 1U, (size_t)hlen, fp) != (size_t)hlen) {
        fclose(fp);
        return 0;
    }
    size_t pixels = (size_t)c->width * (size_t)c->height;
    size_t total = (size_t)hlen;
    for (size_t i = 0; i < pixels; i++) {
        uint8_t rgb[3];
        rgb[0] = c->rgba[i * 4U + 0];
        rgb[1] = c->rgba[i * 4U + 1];
        rgb[2] = c->rgba[i * 4U + 2];
        if (fwrite(rgb, 1U, 3U, fp) != 3U) {
            fclose(fp);
            return 0;
        }
        total += 3U;
    }
    if (fclose(fp) != 0) {
        return 0;
    }
    return (int64_t)total;
}

static void put_u16_le(uint8_t *p, uint16_t v) {
    p[0] = (uint8_t)(v & 0xFFU);
    p[1] = (uint8_t)((v >> 8) & 0xFFU);
}

static void put_u32_le(uint8_t *p, uint32_t v) {
    p[0] = (uint8_t)(v & 0xFFU);
    p[1] = (uint8_t)((v >> 8) & 0xFFU);
    p[2] = (uint8_t)((v >> 16) & 0xFFU);
    p[3] = (uint8_t)((v >> 24) & 0xFFU);
}

int64_t flow_gfx_save_bmp(int64_t ctx, const uint8_t *path, size_t path_len) {
    FlowGfxContext *c = get_ctx(ctx);
    if (c == NULL) {
        return 0;
    }
    char cpath[FLOW_GFX_MAX_PATH];
    if (!copy_cpath(path, path_len, cpath, sizeof(cpath))) {
        return 0;
    }
    FILE *fp = fopen(cpath, "wb");
    if (fp == NULL) {
        return 0;
    }
    uint32_t w = (uint32_t)c->width;
    uint32_t h = (uint32_t)c->height;
    uint32_t row_raw = w * 3U;
    uint32_t row_pad = (4U - (row_raw % 4U)) % 4U;
    uint32_t img_size = (row_raw + row_pad) * h;
    uint32_t file_size = 54U + img_size;

    uint8_t hdr[54];
    memset(hdr, 0, sizeof(hdr));
    hdr[0] = 'B';
    hdr[1] = 'M';
    put_u32_le(hdr + 2, file_size);
    put_u32_le(hdr + 10, 54U);
    put_u32_le(hdr + 14, 40U);
    put_u32_le(hdr + 18, w);
    put_u32_le(hdr + 22, h);
    put_u16_le(hdr + 26, 1U);
    put_u16_le(hdr + 28, 24U);
    put_u32_le(hdr + 34, img_size);

    if (fwrite(hdr, 1U, sizeof(hdr), fp) != sizeof(hdr)) {
        fclose(fp);
        return 0;
    }
    uint8_t pad[3] = {0, 0, 0};
    for (int64_t y = c->height - 1; y >= 0; y--) {
        for (int64_t x = 0; x < c->width; x++) {
            size_t idx = ((size_t)y * (size_t)c->width + (size_t)x) * 4U;
            uint8_t bgr[3];
            bgr[0] = c->rgba[idx + 2];
            bgr[1] = c->rgba[idx + 1];
            bgr[2] = c->rgba[idx + 0];
            if (fwrite(bgr, 1U, 3U, fp) != 3U) {
                fclose(fp);
                return 0;
            }
        }
        if (row_pad > 0 && fwrite(pad, 1U, row_pad, fp) != row_pad) {
            fclose(fp);
            return 0;
        }
    }
    if (fclose(fp) != 0) {
        return 0;
    }
    return (int64_t)file_size;
}
