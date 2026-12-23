/* Flow Desktop GUI & 2D Game C-ABI Host Library (libflow_gfx)
 *
 * Zero external dependencies by default: renders into a deterministic
 * headless software RGBA framebuffer and exports binary PPM (P6) and
 * 24-bit BMP images for automated testing and headless rendering.
 *
 * Optional SDL2 window backend:
 *   cc -shared -fPIC -O2 -DFLOW_GFX_SDL2 flow_gfx.c -lSDL2 -o libflow_gfx.so
 *
 * Color convention: packed 32-bit 0xRRGGBBAA passed in int64_t.
 */
#ifndef FLOW_GFX_H
#define FLOW_GFX_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Surface / window lifecycle */
int64_t flow_gfx_create(int64_t width, int64_t height);
int64_t flow_gfx_destroy(int64_t ctx);

/* 2D drawing primitives */
int64_t flow_gfx_clear(int64_t ctx, int64_t rgba);
int64_t flow_gfx_set_pixel(int64_t ctx, int64_t x, int64_t y, int64_t rgba);
int64_t flow_gfx_get_pixel(int64_t ctx, int64_t x, int64_t y);
int64_t flow_gfx_fill_rect(int64_t ctx, int64_t x, int64_t y, int64_t w, int64_t h, int64_t rgba);
int64_t flow_gfx_draw_line(int64_t ctx, int64_t x0, int64_t y0, int64_t x1, int64_t y1, int64_t rgba);
int64_t flow_gfx_fill_circle(int64_t ctx, int64_t cx, int64_t cy, int64_t r, int64_t rgba);

/* Deterministic input queue & game loop tick */
int64_t flow_gfx_push_key(int64_t ctx, int64_t keycode);
int64_t flow_gfx_poll_key(int64_t ctx);
int64_t flow_gfx_tick(int64_t ctx, int64_t dt_ms);

/* Frame export & optional SDL2 presentation */
int64_t flow_gfx_save_ppm(int64_t ctx, const uint8_t *path, size_t path_len);
int64_t flow_gfx_save_bmp(int64_t ctx, const uint8_t *path, size_t path_len);
int64_t flow_gfx_present(int64_t ctx);

#ifdef __cplusplus
}
#endif

#endif /* FLOW_GFX_H */
