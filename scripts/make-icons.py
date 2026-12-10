#!/usr/bin/env python3
"""Generates the placeholder icons (pure Python, no dependencies).

  python3 scripts/make-icons.py

Writes:
  assets/icon-source.png            1024x1024 app icon (then run: npx tauri icon assets/icon-source.png)
  src-tauri/icons/tray/*.png        tray icons (black = macOS template, white = Windows/Linux, *-alert-* = with badge)
"""
import math, os, struct, zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def write_png(path, w, h, rgba):
    raw = bytearray()
    for y in range(h):
        raw.append(0)
        raw += rgba[y * w * 4:(y + 1) * w * 4]

    def chunk(t, d):
        c = struct.pack(">I", len(d)) + t + d
        return c + struct.pack(">I", zlib.crc32(t + d) & 0xFFFFFFFF)

    data = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
    data += chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(data)


def sd_rrect(px, py, cx, cy, hw, hh, r):
    qx, qy = abs(px - cx) - (hw - r), abs(py - cy) - (hh - r)
    return math.hypot(max(qx, 0), max(qy, 0)) + min(max(qx, qy), 0) - r


def sd_circle(px, py, cx, cy, r):
    return math.hypot(px - cx, py - cy) - r


def cov(d, aa):
    return min(1.0, max(0.0, 0.5 - d / aa))


def render(size, shapes_fn, bg=None):
    """shapes_fn(x, y) -> (r, g, b, a) premultiplied-free colour, coordinates in 0..1."""
    out = bytearray(size * size * 4)
    aa = 1.5 / size
    for j in range(size):
        for i in range(size):
            r, g, b, a = shapes_fn((i + 0.5) / size, (j + 0.5) / size, aa)
            k = (j * size + i) * 4
            out[k:k + 4] = bytes((int(r), int(g), int(b), int(a * 255 + 0.5)))
    return out


def over(dst, src):
    """Composite src over dst; both (r,g,b,a) with a in 0..1."""
    sa, da = src[3], dst[3]
    oa = sa + da * (1 - sa)
    if oa <= 0:
        return (0, 0, 0, 0)
    return tuple((src[c] * sa + dst[c] * da * (1 - sa)) / oa for c in range(3)) + (oa,)


# ---- tray glyphs (monochrome, alpha only matters) -------------------------------------------
def glyph_rack(x, y, aa, col):
    a = 0.0
    for cy in (0.27, 0.5, 0.73):
        body = cov(sd_rrect(x, y, 0.5, cy, 0.38, 0.1, 0.05), aa)
        hole = cov(sd_circle(x, y, 0.72, cy, 0.035), aa)
        led = cov(sd_rrect(x, y, 0.3, cy, 0.09, 0.018, 0.018), aa)
        a = max(a, body * (1 - hole) * (1 - led))
    return col + (a,)


def glyph_stack(x, y, aa, col):
    a = 0.0
    for cy, hw in ((0.28, 0.2), (0.5, 0.3), (0.72, 0.4)):
        a = max(a, cov(sd_rrect(x, y, 0.5, cy, hw, 0.085, 0.04), aa))
    return col + (a,)


def glyph_drive(x, y, aa, col):
    body = cov(sd_rrect(x, y, 0.5, 0.5, 0.4, 0.26, 0.07), aa)
    line = cov(sd_rrect(x, y, 0.5, 0.42, 0.33, 0.012, 0.01), aa)
    dot = cov(sd_circle(x, y, 0.74, 0.62, 0.04), aa)
    led = cov(sd_rrect(x, y, 0.3, 0.62, 0.08, 0.018, 0.018), aa)
    return col + (body * (1 - line) * (1 - dot) * (1 - led),)


def make_tray():
    for name, fn in (("rack", glyph_rack), ("stack", glyph_stack), ("drive", glyph_drive)):
        for variant, col in (("dark", (0, 0, 0)), ("light", (255, 255, 255))):
            png = render(64, lambda x, y, aa, fn=fn, col=col: fn(x, y, aa, col))
            write_png(os.path.join(ROOT, "src-tauri/icons/tray", f"{name}-{variant}.png"), 64, 64, png)


def make_tray_alert():
    """Same glyphs with a badge (top right, cut out of the glyph with a ring).
    -dark  = black glyph + black badge (macOS template image: only the shape counts)
    -light = white glyph + red badge (Windows / Linux, no template tinting)"""
    for name, fn in (("rack", glyph_rack), ("stack", glyph_stack), ("drive", glyph_drive)):
        for variant, col, badge in (("dark", (0, 0, 0), (0, 0, 0)), ("light", (255, 255, 255), (255, 59, 48))):
            def px(x, y, aa, fn=fn, col=col, badge=badge):
                r, g, b, a = fn(x, y, aa, col)
                ring = cov(sd_circle(x, y, 0.76, 0.24, 0.235), aa)
                a *= 1 - ring
                dot = cov(sd_circle(x, y, 0.76, 0.24, 0.175), aa)
                return over((r, g, b, a), badge + (dot,))
            png = render(64, px)
            write_png(os.path.join(ROOT, "src-tauri/icons/tray", f"{name}-alert-{variant}.png"), 64, 64, png)


# ---- app icon -------------------------------------------------------------------------------
def app_icon(x, y, aa):
    bg = cov(sd_rrect(x, y, 0.5, 0.5, 0.46, 0.46, 0.2), aa)
    t = y
    base = (36 + 22 * t, 48 + 26 * t, 74 + 34 * t, bg)  # slate gradient
    px = base
    for cy in (0.3, 0.5, 0.7):
        unit = cov(sd_rrect(x, y, 0.5, cy, 0.31, 0.075, 0.03), aa)
        px = over(px, (236, 241, 250, unit * bg))
        led = cov(sd_circle(x, y, 0.69, cy, 0.022), aa)
        px = over(px, (52, 199, 89, led * bg))
        slot = cov(sd_rrect(x, y, 0.38, cy, 0.1, 0.014, 0.012), aa)
        px = over(px, (36, 48, 74, slot * bg))
    return px


if __name__ == "__main__":
    make_tray()
    make_tray_alert()
    write_png(os.path.join(ROOT, "assets/icon-source.png"), 1024, 1024, render(1024, app_icon))
    print("done")
