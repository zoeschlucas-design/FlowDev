"""Deterministically generate Flow multi-resolution Windows .ico assets (pure Python)."""
from pathlib import Path
import math
import struct
import zlib

SIZES = (16, 32, 48, 256)


def png_chunk(chunk_type: bytes, data: bytes) -> bytes:
    crc = zlib.crc32(chunk_type + data) & 0xFFFFFFFF
    return struct.pack(">I", len(data)) + chunk_type + data + struct.pack(">I", crc)


def encode_png(width: int, height: int, rgba: bytearray) -> bytes:
    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)  # filter type 0 (None)
        start = y * stride
        raw.extend(rgba[start : start + stride])
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    compressed = zlib.compress(bytes(raw), level=9)
    return (
        b"\x89PNG\r\n\x1a\n"
        + png_chunk(b"IHDR", ihdr)
        + png_chunk(b"IDAT", compressed)
        + png_chunk(b"IEND", b"")
    )


def encode_ico(png_frames: list[tuple[int, bytes]]) -> bytes:
    header = struct.pack("<HHH", 0, 1, len(png_frames))
    directory = bytearray()
    offset = 6 + 16 * len(png_frames)
    for size, payload in png_frames:
        dim = 0 if size >= 256 else size
        directory.extend(
            struct.pack(
                "<BBBBHHII",
                dim,
                dim,
                0,
                0,
                1,
                32,
                len(payload),
                offset,
            )
        )
        offset += len(payload)
    body = b"".join(payload for _, payload in png_frames)
    return header + bytes(directory) + body


def clamp(v: float, lo: float = 0.0, hi: float = 1.0) -> float:
    return lo if v < lo else (hi if v > hi else v)


def lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def blend(dst: tuple[float, float, float, float], src: tuple[float, float, float, float]) -> tuple[float, float, float, float]:
    sa = src[3]
    if sa <= 0.0:
        return dst
    da = dst[3]
    out_a = sa + da * (1.0 - sa)
    if out_a <= 0.0:
        return (0.0, 0.0, 0.0, 0.0)
    r = (src[0] * sa + dst[0] * da * (1.0 - sa)) / out_a
    g = (src[1] * sa + dst[1] * da * (1.0 - sa)) / out_a
    b = (src[2] * sa + dst[2] * da * (1.0 - sa)) / out_a
    return (r, g, b, out_a)


def sd_rounded_box(px: float, py: float, cx: float, cy: float, hx: float, hy: float, r: float) -> float:
    qx = abs(px - cx) - hx + r
    qy = abs(py - cy) - hy + r
    out = math.hypot(max(qx, 0.0), max(qy, 0.0))
    inside = min(max(qx, qy), 0.0)
    return out + inside - r


def coverage(dist: float, aa: float) -> float:
    return clamp(0.5 - dist / aa)


def render_image(size: int, sample_fn) -> bytes:
    rgba = bytearray(size * size * 4)
    aa = 1.25 / size
    idx = 0
    for y in range(size):
        ny = (y + 0.5) / size
        for x in range(size):
            nx = (x + 0.5) / size
            r, g, b, a = sample_fn(nx, ny, aa)
            rgba[idx] = int(round(clamp(r) * 255))
            rgba[idx + 1] = int(round(clamp(g) * 255))
            rgba[idx + 2] = int(round(clamp(b) * 255))
            rgba[idx + 3] = int(round(clamp(a) * 255))
            idx += 4
    return encode_png(size, size, rgba)


def sample_app(x: float, y: float, aa: float) -> tuple[float, float, float, float]:
    col = (0.0, 0.0, 0.0, 0.0)
    # Rounded dark navy tile
    d_tile = sd_rounded_box(x, y, 0.5, 0.5, 0.44, 0.44, 0.16)
    a_tile = coverage(d_tile, aa)
    if a_tile > 0.0:
        t = clamp((x * 0.45 + y * 0.55))
        bg = (lerp(0.05, 0.09, t), lerp(0.11, 0.21, t), lerp(0.24, 0.42, t), a_tile)
        col = blend(col, bg)
        # Subtle cyan rim
        d_rim = abs(d_tile + 0.025) - 0.015
        a_rim = coverage(d_rim, aa) * 0.45
        col = blend(col, (0.22, 0.78, 0.98, a_rim))

    # Geometric wave ribbon behind F
    wave_y = 0.67 + 0.055 * math.sin((x - 0.18) * 9.0)
    d_wave = max(abs(y - wave_y) - 0.045, abs(x - 0.5) - 0.31)
    a_wave = coverage(d_wave, aa) * a_tile
    if a_wave > 0.0:
        wt = clamp((x - 0.19) / 0.62)
        col = blend(col, (lerp(0.06, 0.22, wt), lerp(0.56, 0.90, wt), lerp(0.95, 0.99, wt), a_wave * 0.9))

    # Crisp stylized 'F' monogram
    d_stem = sd_rounded_box(x, y, 0.36, 0.48, 0.065, 0.25, 0.03)
    d_top = sd_rounded_box(x, y, 0.53, 0.28, 0.20, 0.058, 0.03)
    d_mid = sd_rounded_box(x, y, 0.49, 0.47, 0.155, 0.052, 0.028)
    d_f = min(d_stem, d_top, d_mid)
    a_f = coverage(d_f, aa)
    if a_f > 0.0:
        col = blend(col, (0.95, 0.99, 1.0, a_f))

    return col


def sample_doc_base(
    x: float,
    y: float,
    aa: float,
    paper_top: tuple[float, float, float],
    paper_bot: tuple[float, float, float],
    border_col: tuple[float, float, float],
    fold_col: tuple[float, float, float],
) -> tuple[tuple[float, float, float, float], float]:
    col = (0.0, 0.0, 0.0, 0.0)
    # Document silhouette with top-right corner cut (fold)
    d_box = sd_rounded_box(x, y, 0.5, 0.5, 0.34, 0.43, 0.06)
    # Diagonal cut plane: x + y <= 1.08
    d_cut = (x + y - 1.08) / math.sqrt(2.0)
    d_doc = max(d_box, d_cut)
    a_doc = coverage(d_doc, aa)
    if a_doc > 0.0:
        t = clamp((y - 0.07) / 0.86)
        col = blend(
            col,
            (
                lerp(paper_top[0], paper_bot[0], t),
                lerp(paper_top[1], paper_bot[1], t),
                lerp(paper_top[2], paper_bot[2], t),
                a_doc,
            ),
        )
        # Subtle border
        d_border = abs(d_doc + 0.015) - 0.015
        a_border = coverage(d_border, aa) * a_doc
        col = blend(col, (border_col[0], border_col[1], border_col[2], a_border * 0.7))

    # Folded corner triangle inside top-right
    d_fold = max(max(0.62 - x, y - 0.29), (x + y - 1.08) / math.sqrt(2.0))
    d_fold_tri = max(d_fold, -(x + y - 0.91) / math.sqrt(2.0))
    # Simpler clean corner flap: x >= 0.62, y <= 0.29, x+y <= 1.08
    d_flap = max(max(0.62 - x, y - 0.29), d_cut)
    a_flap = coverage(d_flap, aa) * a_doc
    if a_flap > 0.0:
        col = blend(col, (fold_col[0], fold_col[1], fold_col[2], a_flap * 0.95))

    return col, a_doc


def sample_source(x: float, y: float, aa: float) -> tuple[float, float, float, float]:
    col, a_doc = sample_doc_base(
        x,
        y,
        aa,
        paper_top=(0.98, 0.995, 1.0),
        paper_bot=(0.89, 0.95, 0.99),
        border_col=(0.14, 0.56, 0.88),
        fold_col=(0.74, 0.88, 0.97),
    )

    # Subtle source code lines
    for ly, lx, lw in ((0.24, 0.40, 0.14), (0.35, 0.47, 0.21), (0.46, 0.44, 0.18)):
        d_line = sd_rounded_box(x, y, lx, ly, lw, 0.022, 0.015)
        a_line = coverage(d_line, aa) * a_doc
        if a_line > 0.0:
            col = blend(col, (0.20, 0.54, 0.80, a_line * 0.55))

    # Vibrant blue/cyan badge for .flow
    d_badge = sd_rounded_box(x, y, 0.44, 0.71, 0.34, 0.16, 0.065)
    a_badge = coverage(d_badge, aa)
    if a_badge > 0.0:
        bt = clamp((x - 0.10) / 0.68)
        col = blend(col, (lerp(0.03, 0.08, bt), lerp(0.45, 0.74, bt), lerp(0.88, 0.96, bt), a_badge))

        # Mini F + wave inside badge
        d_stem = sd_rounded_box(x, y, 0.24, 0.71, 0.028, 0.095, 0.012)
        d_top = sd_rounded_box(x, y, 0.31, 0.64, 0.075, 0.024, 0.012)
        d_mid = sd_rounded_box(x, y, 0.295, 0.71, 0.06, 0.022, 0.010)
        wave_y = 0.72 + 0.032 * math.sin((x - 0.44) * 18.0)
        d_wave = max(abs(y - wave_y) - 0.024, abs(x - 0.56) - 0.14)
        a_mark = coverage(min(d_stem, d_top, d_mid, d_wave), aa)
        if a_mark > 0.0:
            col = blend(col, (0.98, 1.0, 1.0, a_mark))

    return col


def sample_bytecode(x: float, y: float, aa: float) -> tuple[float, float, float, float]:
    col, a_doc = sample_doc_base(
        x,
        y,
        aa,
        paper_top=(0.94, 0.93, 0.99),
        paper_bot=(0.84, 0.82, 0.95),
        border_col=(0.36, 0.24, 0.78),
        fold_col=(0.73, 0.69, 0.90),
    )

    # Subtle binary/bytecode block bars
    for ly in (0.24, 0.35, 0.46):
        for lx, lw in ((0.31, 0.055), (0.45, 0.055), (0.58, 0.045)):
            if ly == 0.24 and lx > 0.50:
                continue
            d_bar = sd_rounded_box(x, y, lx, ly, lw, 0.024, 0.01)
            a_bar = coverage(d_bar, aa) * a_doc
            if a_bar > 0.0:
                col = blend(col, (0.35, 0.25, 0.68, a_bar * 0.6))

    # Deep indigo/violet badge for .flowb
    d_badge = sd_rounded_box(x, y, 0.44, 0.71, 0.34, 0.16, 0.065)
    a_badge = coverage(d_badge, aa)
    if a_badge > 0.0:
        bt = clamp((x - 0.10) / 0.68)
        col = blend(col, (lerp(0.24, 0.46, bt), lerp(0.14, 0.24, bt), lerp(0.62, 0.88, bt), a_badge))

        # Mini VM diamond + binary dots inside badge
        d_diamond = (abs(x - 0.28) + abs(y - 0.71)) - 0.088
        d_inner = (abs(x - 0.28) + abs(y - 0.71)) - 0.042
        d_ring = max(d_diamond, -d_inner)
        d_b1 = sd_rounded_box(x, y, 0.49, 0.675, 0.07, 0.022, 0.01)
        d_b2 = sd_rounded_box(x, y, 0.55, 0.745, 0.09, 0.022, 0.01)
        a_mark = coverage(min(d_ring, d_b1, d_b2), aa)
        if a_mark > 0.0:
            col = blend(col, (0.96, 0.95, 1.0, a_mark))

    return col


def main() -> None:
    out_dir = Path(__file__).resolve().parent / "icons"
    out_dir.mkdir(parents=True, exist_ok=True)
    specs = [
        ("flow-app.ico", sample_app),
        ("flow-source.ico", sample_source),
        ("flow-bytecode.ico", sample_bytecode),
    ]
    for filename, fn in specs:
        frames = [(sz, render_image(sz, fn)) for sz in SIZES]
        ico_bytes = encode_ico(frames)
        dest = out_dir / filename
        dest.write_bytes(ico_bytes)
        print(f"Wrote {dest.name} ({len(ico_bytes)} bytes, sizes={SIZES})")


if __name__ == "__main__":
    main()
