"""Draw Moonshine's M mark as the app and game icon.

Writes launcher/src-tauri/icons/icon.ico (16-256 px) and icon.png (256 px).
The mark matches the SVG in launcher/src/shell.ts: two ridgelines forming an
M, the left in moonlight, the right in bottle green, and a crescent moon
rising between the peaks. Everything is drawn at 8x and scaled down so small
sizes stay smooth.

    python scripts/make-icon.py
"""

from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "launcher" / "src-tauri" / "icons"

MOONLIGHT = (238, 242, 232, 255)
GREEN = (47, 167, 101, 255)
YELLOW = (246, 196, 69, 255)
TILE_TOP = (13, 30, 21, 255)
TILE_BOTTOM = (3, 6, 4, 255)
RIM = (36, 82, 54, 255)

# The mark on a 32-unit grid, as in the SVG.
LEFT = [(5.5, 25.0), (9.6, 8.6), (16.0, 18.6)]
RIGHT = [(16.0, 18.6), (22.4, 8.6), (26.5, 25.0)]
STROKE = 3.7
MOON = (16.0, 8.7, 2.9)
BITE = (14.6, 7.2, 2.45)


def polyline(draw, points, scale, width, fill):
    pts = [(x * scale, y * scale) for x, y in points]
    draw.line(pts, fill=fill, width=round(width * scale), joint="curve")
    r = width * scale / 2
    for x, y in (pts[0], pts[-1]):
        draw.ellipse((x - r, y - r, x + r, y + r), fill=fill)


def circle_mask(size, cx, cy, r, scale):
    m = Image.new("L", (size, size), 0)
    ImageDraw.Draw(m).ellipse(((cx - r) * scale, (cy - r) * scale, (cx + r) * scale, (cy + r) * scale), fill=255)
    return m


def tile(size):
    """A rounded black-green tile with a faint rim, `size` pixels square."""
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    grad = Image.new("RGBA", (size, size))
    for y in range(size):
        t = y / (size - 1)
        grad.putpixel((0, y), tuple(round(a + (b - a) * t) for a, b in zip(TILE_TOP, TILE_BOTTOM)))
    grad = grad.crop((0, 0, 1, size)).resize((size, size))
    radius = round(size * 0.22)
    mask = Image.new("L", (size, size), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, size - 1, size - 1), radius, fill=255)
    img.paste(grad, (0, 0), mask)
    rim = Image.new("L", (size, size), 0)
    w = max(2, round(size * 0.012))
    ImageDraw.Draw(rim).rounded_rectangle((0, 0, size - 1, size - 1), radius, outline=255, width=w)
    img.paste(Image.new("RGBA", (size, size), RIM), (0, 0), rim)
    return img


def mark(size):
    """The M and the moon on a transparent square, `size` pixels."""
    scale = size / 32
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    polyline(draw, RIGHT, scale, STROKE, GREEN)
    polyline(draw, LEFT, scale, STROKE, MOONLIGHT)
    moon = ImageChops.subtract(circle_mask(size, *MOON, scale), circle_mask(size, *BITE, scale))
    img.paste(Image.new("RGBA", (size, size), YELLOW), (0, 0), moon)
    return img


def icon(size, hi=8):
    big = size * hi
    base = tile(big)
    glyph = mark(round(big * 0.84))
    glow = glyph.split()[3].filter(ImageFilter.GaussianBlur(big * 0.03))
    halo = Image.new("RGBA", glyph.size, (47, 167, 101, 0))
    halo.putalpha(glow.point(lambda a: a * 0.35))
    off = (big - glyph.size[0]) // 2
    base.alpha_composite(halo, (off, off + round(big * 0.02)))
    base.alpha_composite(glyph, (off, off + round(big * 0.02)))
    return base.resize((size, size), Image.LANCZOS)


def main():
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    images = [icon(s) for s in sizes]
    images[-1].save(OUT / "icon.png")
    images[-1].save(OUT / "icon.ico", sizes=[(s, s) for s in sizes], append_images=images[:-1])
    print("wrote", OUT / "icon.ico", OUT / "icon.png")


if __name__ == "__main__":
    main()
