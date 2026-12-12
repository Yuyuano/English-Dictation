# -*- coding: utf-8 -*-
"""Generate the English Dictation app icon set (source: 1024px master + .ico).

Run with the bundled Python (has Pillow):
    python scripts/gen_icon.py
"""
from __future__ import annotations

from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[1]
ICONS = ROOT / "src-tauri" / "icons"
SIZE = 1024


def rounded_rect(size: int, radius_ratio: float = 0.225) -> Image.Image:
    """Graphite tile with a subtle top-light vertical gradient and 1px inner stroke."""
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    radius = int(size * radius_ratio)
    base = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(base)
    for y in range(size):
        t = y / (size - 1)
        r = int(31 - 14 * t)
        g = int(33 - 16 * t)
        b = int(42 - 19 * t)
        draw.line([(0, y), (size, y)], fill=(r, g, b, 255))
    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, size - 1, size - 1], radius=radius, fill=255)
    img.paste(base, (0, 0), mask)

    # Inner hairline border.
    border = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    ImageDraw.Draw(border).rounded_rectangle(
        [2, 2, size - 3, size - 3], radius=radius - 2, outline=(255, 255, 255, 38), width=3
    )
    img = Image.alpha_composite(img, border)

    # Soft accent glow behind the waveform.
    glow = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    gd = ImageDraw.Draw(glow)
    gd.ellipse(
        [size * 0.10, size * 0.30, size * 0.90, size * 0.92],
        fill=(91, 140, 255, 46),
    )
    glow = glow.filter(ImageFilter.GaussianBlur(size * 0.09))
    img = Image.alpha_composite(img, glow)

    # Waveform bars (5 rounded bars) — "dictation" listening motif.
    d = ImageDraw.Draw(img)
    heights = [0.30, 0.48, 0.67, 0.42, 0.26]
    bar_w = int(size * 0.084)
    gap = int(size * 0.052)
    total_w = bar_w * 5 + gap * 4
    start_x = (size - total_w) / 2
    cy = size * 0.55
    for i, h in enumerate(heights):
        x = start_x + i * (bar_w + gap)
        bh = size * h
        color = (127, 180, 255, 255) if i in (1, 2, 3) else (91, 140, 255, 255)
        d.rounded_rectangle([x, cy - bh / 2, x + bar_w, cy + bh / 2], radius=bar_w / 2, fill=color)

    # Typing caret to the right-bottom corner of the tile (subtle white).
    cw = int(size * 0.05)
    ch = int(size * 0.16)
    cx = start_x + total_w + int(size * 0.07)
    d.rounded_rectangle([cx, cy - ch / 2, cx + cw, cy + ch / 2], radius=cw / 2, fill=(255, 255, 255, 225))
    return img


def main() -> None:
    ICONS.mkdir(parents=True, exist_ok=True)
    master = rounded_rect(SIZE)
    master.save(ICONS / "icon.png")

    for logical, scale in (("32x32.png", 32), ("128x128.png", 128), ("128x128@2x.png", 256), ("icon-256.png", 256), ("icon-512.png", 512)):
        master.resize((scale, scale), Image.LANCZOS).save(ICONS / logical)

    ico_sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    master.resize((256, 256), Image.LANCZOS).save(ICONS / "icon.ico", sizes=ico_sizes)
    print(f"icons written to {ICONS}")


if __name__ == "__main__":
    main()
