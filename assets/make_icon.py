"""Draws the Code Pad icon in the style of the other h3nrx app icons:
a near-black rounded square with faint wave lines and a silver glyph.

    python assets/make_icon.py
        -> assets/icon.png (1024 px), icon.ico (exe), icon-256.png (window)
"""
import math
import os
from PIL import Image, ImageDraw, ImageFilter, ImageChops

S = 4                      # supersampling
N = 1024                   # final size
W = N * S
HERE = os.path.dirname(os.path.abspath(__file__))
BASE = (11, 11, 14)


def rounded_mask(size, radius):
    m = Image.new("L", (size, size), 0)
    ImageDraw.Draw(m).rounded_rectangle((0, 0, size - 1, size - 1), radius, fill=255)
    return m


def background():
    bg = Image.new("RGB", (W, W), BASE)
    d = ImageDraw.Draw(bg)
    # Faint wave lines, like the other icons.
    for i in range(-2, 24):
        y0 = i * 46 * S
        pts = []
        for x in range(0, W + 8 * S, 8 * S):
            t = x / W
            y = y0 + 14 * S * math.sin(t * 4.3 + i * 0.9) + 7 * S * math.sin(t * 9.7 + i * 1.7) - t * 60 * S
            pts.append((x, y))
        d.line(pts, fill=(30, 30, 36), width=int(1.8 * S))
    return bg


def glyph_mask():
    """The glyph as a white-on-black mask: a pad with rings and </> on it."""
    m = Image.new("L", (W, W), 0)
    d = ImageDraw.Draw(m)
    k = S
    stroke = 44 * k
    # The pad.
    left, top, right, bottom = 262 * k, 270 * k, 762 * k, 800 * k
    d.rounded_rectangle((left, top, right, bottom), 56 * k, fill=255)
    d.rounded_rectangle((left + stroke, top + stroke, right - stroke, bottom - stroke), 20 * k, fill=0)
    # Rings over the top edge.
    for cx in (392, 512, 632):
        cx *= k
        d.rounded_rectangle((cx - 21 * k, top - 64 * k, cx + 21 * k, top + 62 * k), 21 * k, fill=255)
    # </> in the middle of the pad.
    cy = 560 * k
    w = 36 * k

    def line(a, b):
        d.line([a, b], fill=255, width=w)
        for p in (a, b):
            d.ellipse((p[0] - w / 2, p[1] - w / 2, p[0] + w / 2, p[1] + w / 2), fill=255)

    line((420 * k, cy - 78 * k), (348 * k, cy))
    line((348 * k, cy), (420 * k, cy + 78 * k))
    line((604 * k, cy - 78 * k), (676 * k, cy))
    line((676 * k, cy), (604 * k, cy + 78 * k))
    line((544 * k, cy - 96 * k), (480 * k, cy + 96 * k))
    return m


def chrome(size, top, bottom):
    """Silver vertical gradient with a darker band a little below the middle."""
    g = Image.new("RGB", (1, size))
    stops = [(0.0, (240, 240, 247)), (0.42, (226, 226, 234)), (0.52, (150, 150, 160)),
             (0.56, (196, 196, 205)), (1.0, (214, 214, 222))]
    for y in range(size):
        t = min(max((y - top) / (bottom - top), 0.0), 1.0)
        for (t0, c0), (t1, c1) in zip(stops, stops[1:]):
            if t <= t1:
                f = (t - t0) / (t1 - t0) if t1 > t0 else 0
                g.putpixel((0, y), tuple(int(a + (b - a) * f) for a, b in zip(c0, c1)))
                break
    return g.resize((size, size))


def small_icon(n):
    """Taskbar-sized icon (16-48 px): only a clean </> on the dark square.
    The pad and its rings would blur into each other at this size."""
    ss = 8
    w_ = n * ss
    im = Image.new("RGBA", (w_, w_), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, w_ - 1, w_ - 1), int(w_ * 0.22), fill=BASE + (255,))
    silver = (226, 226, 233, 255)
    w = max(1.6, n * 0.085) * ss
    cy, h = w_ / 2, n * 0.19 * ss

    def line(a, b):
        d.line([a, b], fill=silver, width=int(w))
        for p in (a, b):
            d.ellipse((p[0] - w / 2, p[1] - w / 2, p[0] + w / 2, p[1] + w / 2), fill=silver)

    x = lambda f: n * f * ss
    line((x(0.34), cy - h), (x(0.17), cy))
    line((x(0.17), cy), (x(0.34), cy + h))
    line((x(0.66), cy - h), (x(0.83), cy))
    line((x(0.83), cy), (x(0.66), cy + h))
    line((x(0.555), cy - h * 1.1), (x(0.445), cy + h * 1.1))
    return im.resize((n, n), Image.LANCZOS)


def main():
    bg = background()
    mask = glyph_mask()
    # Soft shadow under the glyph.
    shadow = mask.filter(ImageFilter.GaussianBlur(18 * S)).point(lambda v: int(v * 0.55))
    shadow = ImageChops.offset(shadow, 0, 10 * S)
    bg = Image.composite(Image.new("RGB", (W, W), (0, 0, 0)), bg, shadow)
    bg = Image.composite(chrome(W, 210 * S, 830 * S), bg, mask)
    # Small sizes (taskbar, title bars, Explorer lists): the glyph fills more
    # of the square so its lines stay at least a pixel wide.
    c0, c1 = int(W * 0.14), int(W * 0.86)
    zoomed = bg.crop((c0, c0, c1, c1)).convert("RGBA")
    zoomed.putalpha(rounded_mask(c1 - c0, int((c1 - c0) * 0.23)))
    out = bg.convert("RGBA")
    out.putalpha(rounded_mask(W, 230 * S))
    out = out.resize((N, N), Image.LANCZOS)
    out.save(os.path.join(HERE, "icon.png"))
    frames = []
    for size in (16, 20, 24, 32, 40, 48, 64, 96, 128, 256):
        if size <= 48:
            frames.append(small_icon(size))
        else:
            source = zoomed if size <= 48 else out
            frames.append(source.resize((size, size), Image.LANCZOS))
    frames[-1].save(os.path.join(HERE, "icon.ico"), sizes=[f.size for f in frames], append_images=frames[:-1])
    frames[-1].save(os.path.join(HERE, "icon-256.png"))
    preview = Image.new("RGBA", (sum(f.width for f in frames[:7]) + 80, 64), (32, 32, 32, 255))
    x = 10
    for f in frames[:7]:
        preview.alpha_composite(f, (x, 0))
        x += f.width + 10
    preview.save(os.path.join(HERE, "..", "target", "icon-preview.png"))

if __name__ == "__main__":
    main()
