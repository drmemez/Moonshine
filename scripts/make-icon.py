"""Draw Moonshine's block M as the app and game icon.

Writes launcher/src-tauri/icons/icon.ico (16-256 px) and icon.png (256 px).
The shape is the one in launcher/src/appearance.ts. Everything is drawn at 8x and
scaled down so small sizes stay smooth.

    python scripts/make-icon.py
"""

from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "launcher" / "src-tauri" / "icons"

MOONLIGHT = (220, 228, 255, 255)
TILE = (26, 30, 44, 255)

# The mark on a 32-unit grid, as in the SVG.
BLOCK_M = [
    (3, 27), (3, 5), (9.4, 5), (16, 15.6), (22.6, 5), (29, 5), (29, 27),
    (22.8, 27), (22.8, 15.4), (16, 26.2), (9.2, 15.4), (9.2, 27),
]


def icon(size, hi=8):
    big = size * hi
    img = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    draw.rounded_rectangle((0, 0, big - 1, big - 1), round(big * 0.22), fill=TILE)
    # The taskbar sizes need a larger M to stay readable.
    glyph = big * (0.72 if size <= 24 else 0.64 if size <= 48 else 0.56)
    off = (big - glyph) / 2
    draw.polygon([(off + x * glyph / 32, off + y * glyph / 32) for x, y in BLOCK_M], fill=MOONLIGHT)
    return img.resize((size, size), Image.LANCZOS)


def main():
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    images = [icon(s) for s in sizes]
    images[-1].save(OUT / "icon.png")
    images[-1].save(OUT / "icon.ico", sizes=[(s, s) for s in sizes], append_images=images[:-1])
    print("wrote", OUT / "icon.ico", OUT / "icon.png")


if __name__ == "__main__":
    main()
