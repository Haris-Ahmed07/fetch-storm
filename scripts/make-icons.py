#!/usr/bin/env python3
"""Draw the FetchStorm icons from the same geometry as crates/app/icons/fetchstorm.svg.

No SVG renderer is needed: only Pillow. Run it again after you change the design.
"""
from pathlib import Path

from PIL import Image, ImageDraw

ICON_DIR = Path(__file__).resolve().parent.parent / "crates" / "app" / "icons"
PNG_SIZES = (32, 128, 256, 512)
ICO_SIZES = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
BLUE = (0x2F, 0x6F, 0xEB, 255)
WHITE = (255, 255, 255, 255)
GRID = 24
CORNER = 5.5
ARROW_SCALE = 0.8
ARROW_OFFSET = 2.4
STROKE = 2.0
# Supersampling gives smooth edges without an SVG renderer.
SUPERSAMPLE = 8
# Same strokes as the SVG path "M12 4v11M7 11l5 5 5-5M5 20h14".
STROKES = [
    [(12, 4), (12, 15)],
    [(7, 11), (12, 16), (17, 11)],
    [(5, 20), (19, 20)],
]


def render(size: int) -> Image.Image:
    big = size * SUPERSAMPLE
    unit = big / GRID
    image = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((0, 0, big - 1, big - 1), radius=CORNER * unit, fill=BLUE)

    def point(x: float, y: float) -> tuple[float, float]:
        return ((x * ARROW_SCALE + ARROW_OFFSET) * unit, (y * ARROW_SCALE + ARROW_OFFSET) * unit)

    width = STROKE * ARROW_SCALE * unit
    radius = width / 2
    for stroke in STROKES:
        points = [point(x, y) for x, y in stroke]
        draw.line(points, fill=WHITE, width=round(width), joint="curve")
        for px, py in points:  # round caps
            draw.ellipse((px - radius, py - radius, px + radius, py + radius), fill=WHITE)
    return image.resize((size, size), Image.LANCZOS)


def main() -> None:
    for size in PNG_SIZES:
        render(size).save(ICON_DIR / f"{size}x{size}.png")
    render(256).save(ICON_DIR / "icon.ico", sizes=ICO_SIZES)


if __name__ == "__main__":
    main()
