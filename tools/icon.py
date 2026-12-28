#!/usr/bin/env python3
"""Draws assets/icon.ico and assets/icon.png: a tuning fork with the flying ball. Needs Pillow."""

from pathlib import Path

from PIL import Image, ImageDraw

OUT = Path(__file__).resolve().parent.parent / "assets"
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]


def draw(size: int) -> Image.Image:
    s = size * 8
    im = Image.new("RGBA", (s, s))
    d = ImageDraw.Draw(im)
    u = s / 32
    # Fewer, thicker shapes when small.
    w = 3.4 if size <= 24 else 2.8

    def box(x0, y0, x1, y1):
        return [x0 * u, y0 * u, x1 * u, y1 * u]

    d.rounded_rectangle(box(0.5, 0.5, 31.5, 31.5), 7 * u, fill=(17, 21, 31), outline=(60, 70, 95), width=round(0.6 * u))
    fork = (232, 236, 245)
    d.arc(box(8, 9, 24, 23), 0, 180, fill=fork, width=round(w * u))
    d.rounded_rectangle(box(8, 4.5, 8 + w, 14), w / 2 * u, fill=fork)
    d.rounded_rectangle(box(24 - w, 4.5, 24, 14), w / 2 * u, fill=fork)
    # Square ends, so that the prongs run into the arc without a notch.
    d.rectangle(box(8, 10, 8 + w, 16), fill=fork)
    d.rectangle(box(24 - w, 10, 24, 16), fill=fork)
    d.rounded_rectangle(box(16 - w / 2, 21, 16 + w / 2, 28.5), w / 2 * u, fill=fork)
    r = 3.0
    d.ellipse(box(16 - r, 10 - r, 16 + r, 10 + r), fill=(196, 148, 255))
    return im.resize((size, size), Image.LANCZOS)


OUT.mkdir(exist_ok=True)
images = [draw(n) for n in SIZES]
images[-1].save(OUT / "icon.png")
images[-1].save(OUT / "icon.ico", sizes=[(n, n) for n in SIZES], append_images=images[:-1])
