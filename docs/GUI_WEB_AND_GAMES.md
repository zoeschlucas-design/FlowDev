# Flow GUI, Web Apps & 2D/3D Game Bindings

Flow keeps its core compiler and VM dependency-free while shipping clean, first-party bindings for **desktop GUI/2D games** (via capability-gated C-ABI FFI) and **web apps/browser games** (via WebAssembly + a zero-dependency DOM/Canvas2D/WebGL bridge).

---

## 1. Desktop GUI & 2D Game Native C-ABI Library (`bindings/desktop/`)

`bindings/desktop/flow_gfx.h` and `bindings/desktop/flow_gfx.c` implement `libflow_gfx`, a zero-dependency C library that exposes a deterministic RGBA software framebuffer, 2D drawing primitives, an input event queue, and PPM/BMP frame export.

### Build the Shared Library

Headless software framebuffer (zero external dependencies):
```sh
cc -shared -fPIC -O2 bindings/desktop/flow_gfx.c -o libflow_gfx.so
```

Optional real OS window backend with SDL2:
```sh
cc -shared -fPIC -O2 -DFLOW_GFX_SDL2 bindings/desktop/flow_gfx.c -lSDL2 -o libflow_gfx.so
```

### C-ABI Surface

All colors use packed 32-bit `0xRRGGBBAA` values passed as `whole` (`int64_t`).

| Function | Signature | Description |
|---|---|---|
| `flow_gfx_create` | `(width, height) -> ctx` | Allocates a 1-based surface handle (`0` on error) |
| `flow_gfx_destroy` | `(ctx) -> ok` | Frees framebuffer (and SDL2 window if enabled) |
| `flow_gfx_clear` | `(ctx, rgba) -> ok` | Fills entire surface with `rgba` |
| `flow_gfx_set_pixel` | `(ctx, x, y, rgba) -> ok` | Sets one pixel (bounds-checked) |
| `flow_gfx_get_pixel` | `(ctx, x, y) -> rgba` | Reads packed `0xRRGGBBAA` (`-1` if out of bounds) |
| `flow_gfx_fill_rect` | `(ctx, x, y, w, h, rgba) -> count` | Draws clipped filled rectangle |
| `flow_gfx_draw_line` | `(ctx, x0, y0, x1, y1, rgba) -> count` | Draws clipped Bresenham line |
| `flow_gfx_fill_circle` | `(ctx, cx, cy, r, rgba) -> count` | Draws clipped filled circle |
| `flow_gfx_push_key` | `(ctx, keycode) -> ok` | Enqueues deterministic keyboard event |
| `flow_gfx_poll_key` | `(ctx) -> keycode` | Dequeues next keycode (`0` if empty) |
| `flow_gfx_tick` | `(ctx, dt_ms) -> frame` | Advances frame counter (and pumps SDL2 events) |
| `flow_gfx_save_ppm` | `(ctx, path_buf) -> bytes` | Writes deterministic binary PPM (`P6`) image |
| `flow_gfx_save_bmp` | `(ctx, path_buf) -> bytes` | Writes deterministic 24-bit uncompressed BMP image |
| `flow_gfx_present` | `(ctx) -> ok` | Presents to SDL2 window (no-op when headless) |

### Running Flow Desktop Examples

Capability gating is always enforced — libraries must be explicitly granted via `--allow-ffi`:

```sh
flow ffi examples/gui_dashboard_frame.flow --allow-ffi gfx=./libflow_gfx.so
flow ffi examples/game_pong_sim.flow --allow-ffi gfx=./libflow_gfx.so
```

---

## 2. Web App & Browser Game Runtime (`web/`)

`web/flow-web-runtime.js` and `web/index.html` provide a zero-dependency browser host that runs Flow programs compiled to WebAssembly (`flow wasm`) or Flow stdout streams and bridges their JSON-lines command protocol to real DOM elements, click/keyboard event listeners, HTML5 `<canvas>` 2D, WebGL, and `requestAnimationFrame`.

### Compile Flow to WebAssembly

```sh
flow wasm examples/web_counter.flow -o web_counter.wasm
flow wasm examples/web_pong.flow -o web_pong.wasm
```

Open `web/index.html` via any local static server and either click **Run Web Counter** / **Run Browser Pong** or load your compiled `.wasm` file directly.

### Command Protocol Reference

Each `Say` line starting with `{` is parsed as a JSON command:

- **DOM:** `dom.create` (`id`, `tag`, `parent`, `attrs`, `style`, `text`), `dom.text` (`id`, `text`), `dom.attr` (`id`, `name`, `value`), `dom.on` (`id`, `event`, `action`)
- **Canvas 2D:** `canvas.clear` (`id`, `color`), `canvas.rect` (`id`, `x`, `y`, `w`, `h`, `color`), `canvas.circle` (`id`, `x`, `y`, `r`, `color`), `canvas.line` (`id`, `x1`, `y1`, `x2`, `y2`, `color`, `width`), `canvas.text` (`id`, `x`, `y`, `text`, `color`, `font`)
- **WebGL:** `webgl.clear` (`id`, `r`, `g`, `b`, `a`)
- **Animation Loop:** `loop.raf` (`fps`, `frames`, `action`)

### Running the Web Runtime Unit Tests

```sh
node web/test-web-runtime.mjs
```
