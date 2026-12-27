#!/usr/bin/env python3
"""Генератор векторных (SVG) и растровых (PNG) знаков «osu! + кисть».

Пропорции синхронизированы с `src/ui/intro.rs`, чтобы заставка, горизонтальный
знак и квадратная иконка окна совпадали по геометрии.
"""

from __future__ import annotations

import math
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

OUT = Path(__file__).resolve().parent
FONT_SEMIBOLD = OUT.parent / "fonts" / "Manrope-SemiBold.ttf"

# Геометрия из `src/ui/intro.rs`
TRAIL_START_DEG = -34.0
TRAIL_SWEEP_DEG = 338.0
TRAIL_END_DEG = TRAIL_START_DEG + TRAIL_SWEEP_DEG
STROKE_RATIO = 0.204
GLYPH_SIZE_RATIO = 0.62

BG = (16, 16, 20, 255)
BG_HEX = "#101014"
ACCENT = (255, 102, 171, 255)
ACCENT_HEX = "#FF66AB"
FERRULE = (201, 205, 214, 255)
FERRULE_HEX = "#C9CDD6"
TEXT = (247, 246, 248, 255)
TEXT_HEX = "#F7F6F8"


def _arc_points(cx: float, cy: float, r: float, start_deg: float, sweep_deg: float, steps: int = 180):
    pts = []
    for i in range(steps + 1):
        ang = math.radians(start_deg + sweep_deg * i / steps)
        pts.append((cx + math.cos(ang) * r, cy + math.sin(ang) * r))
    return pts


def _brush_frame(cx: float, cy: float, r: float, tip_angle_deg: float, leave: float = 0.0):
    end = math.radians(tip_angle_deg)
    tx, ty = -math.sin(end), math.cos(end)
    nx, ny = -ty, tx
    tip_x = cx + math.cos(end) * r + tx * leave * r
    tip_y = cy + math.sin(end) * r + ty * leave * r

    def at(x: float, y: float):
        return (tip_x + tx * (x * r) + nx * (y * r), tip_y + ty * (x * r) + ny * (y * r))

    return at


def _brush_polygons(cx: float, cy: float, r: float, tip_angle_deg: float, leave: float = 0.08):
    at = _brush_frame(cx, cy, r, tip_angle_deg, leave)
    backing = [at(0.110, -0.066), at(0.238, -0.066), at(0.238, 0.066), at(0.110, 0.066)]
    bristles = [
        at(-0.006, 0.0),
        at(0.024, -0.045),
        at(0.128, -0.058),
        at(0.128, 0.058),
        at(0.024, 0.045),
    ]
    ferrule = [at(0.122, -0.056), at(0.232, -0.056), at(0.232, 0.056), at(0.122, 0.056)]
    handle = [at(0.232, -0.050), at(0.598, -0.050)]
    for step in range(1, 9):
        ang = math.radians(-90.0 + step * 22.5)
        handle.append(at(0.598 + 0.050 * math.cos(ang), 0.050 * math.sin(ang)))
    handle.append(at(0.232, 0.050))
    return backing, bristles, ferrule, handle


def _svg_pts(pts):
    return " ".join(f"{x:.2f},{y:.2f}" for x, y in pts)


def write_icon_svg(path: Path) -> None:
    size = 512.0
    cx, cy, r = 248.0, 264.0, 152.0
    sw = r * STROKE_RATIO
    start = math.radians(TRAIL_START_DEG)
    end = math.radians(TRAIL_END_DEG)
    x1, y1 = cx + math.cos(start) * r, cy + math.sin(start) * r
    x2, y2 = cx + math.cos(end) * r, cy + math.sin(end) * r
    backing, bristles, ferrule, handle = _brush_polygons(cx, cy, r, TRAIL_END_DEG, leave=0.10)
    font_size = r * GLYPH_SIZE_RATIO
    svg = f"""<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size:.0f} {size:.0f}" width="{size:.0f}" height="{size:.0f}">
  <title>osu! Skin Builder — icon</title>
  <rect x="0" y="0" width="{size:.0f}" height="{size:.0f}" rx="112" fill="{BG_HEX}"/>
  <path d="M {x1:.2f} {y1:.2f} A {r:.2f} {r:.2f} 0 1 1 {x2:.2f} {y2:.2f}"
        fill="none" stroke="{ACCENT_HEX}" stroke-width="{sw:.2f}" stroke-linecap="round"/>
  <text x="{cx:.2f}" y="{cy:.2f}" text-anchor="middle" dominant-baseline="central"
        font-family="Manrope, 'Segoe UI', sans-serif" font-weight="600"
        font-size="{font_size:.2f}" fill="{TEXT_HEX}">osu!</text>
  <polygon points="{_svg_pts(backing)}" fill="{BG_HEX}" opacity="0.92"/>
  <polygon points="{_svg_pts(bristles)}" fill="{ACCENT_HEX}"/>
  <polygon points="{_svg_pts(ferrule)}" fill="{FERRULE_HEX}"/>
  <polygon points="{_svg_pts(handle)}" fill="{TEXT_HEX}"/>
</svg>
"""
    path.write_text(svg, encoding="utf-8")


def write_horizontal_svg(path: Path) -> None:
    w, h = 560.0, 160.0
    cx, cy, r = 78.0, 82.0, 50.0
    sw = r * STROKE_RATIO
    start = math.radians(TRAIL_START_DEG)
    end = math.radians(TRAIL_END_DEG)
    x1, y1 = cx + math.cos(start) * r, cy + math.sin(start) * r
    x2, y2 = cx + math.cos(end) * r, cy + math.sin(end) * r
    backing, bristles, ferrule, handle = _brush_polygons(cx, cy, r, TRAIL_END_DEG, leave=0.10)
    font_size = r * GLYPH_SIZE_RATIO
    svg = f"""<?xml version="1.0" encoding="UTF-8"?>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w:.0f} {h:.0f}" width="{w:.0f}" height="{h:.0f}">
  <title>osu! Skin Builder — horizontal mark</title>
  <rect x="0" y="0" width="{w:.0f}" height="{h:.0f}" rx="28" fill="{BG_HEX}"/>
  <path d="M {x1:.2f} {y1:.2f} A {r:.2f} {r:.2f} 0 1 1 {x2:.2f} {y2:.2f}"
        fill="none" stroke="{ACCENT_HEX}" stroke-width="{sw:.2f}" stroke-linecap="round"/>
  <text x="{cx:.2f}" y="{cy:.2f}" text-anchor="middle" dominant-baseline="central"
        font-family="Manrope, 'Segoe UI', sans-serif" font-weight="600"
        font-size="{font_size:.2f}" fill="{TEXT_HEX}">osu!</text>
  <polygon points="{_svg_pts(backing)}" fill="{BG_HEX}" opacity="0.92"/>
  <polygon points="{_svg_pts(bristles)}" fill="{ACCENT_HEX}"/>
  <polygon points="{_svg_pts(ferrule)}" fill="{FERRULE_HEX}"/>
  <polygon points="{_svg_pts(handle)}" fill="{TEXT_HEX}"/>
  <text x="164" y="72" text-anchor="start" dominant-baseline="central"
        font-family="Manrope, 'Segoe UI', sans-serif" font-weight="600"
        font-size="44" fill="{TEXT_HEX}">Skin Builder</text>
  <text x="166" y="114" text-anchor="start" dominant-baseline="central"
        font-family="Manrope, 'Segoe UI', sans-serif" font-weight="400"
        font-size="22" fill="#B9B7C0">for osu!stable</text>
</svg>
"""
    path.write_text(svg, encoding="utf-8")


def _draw_mark_pil(draw: ImageDraw.ImageDraw, cx: float, cy: float, r: float, font: ImageFont.FreeTypeFont, brush_leave: float = 0.10):
    sw = max(2, round(r * STROKE_RATIO))
    pts = _arc_points(cx, cy, r, TRAIL_START_DEG, TRAIL_SWEEP_DEG, steps=240)
    draw.line(pts, fill=ACCENT, width=sw, joint="curve")
    cap = sw / 2.0
    for px, py in (pts[0], pts[-1]):
        draw.ellipse((px - cap, py - cap, px + cap, py + cap), fill=ACCENT)

    # «osu!» внутри кольца
    draw.text((cx, cy), "osu!", font=font, fill=TEXT, anchor="mm")

    backing, bristles, ferrule, handle = _brush_polygons(cx, cy, r, TRAIL_END_DEG, leave=brush_leave)
    draw.polygon(backing, fill=(BG[0], BG[1], BG[2], 235))
    draw.polygon(bristles, fill=ACCENT)
    draw.polygon(ferrule, fill=FERRULE)
    draw.polygon(handle, fill=TEXT)


def render_icon_png(path: Path, size: int) -> None:
    ss = 4 if size <= 128 else 2
    s = size * ss
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    radius = round(s * 112.0 / 512.0)
    draw.rounded_rectangle((0, 0, s - 1, s - 1), radius=radius, fill=BG)
    cx = s * (248.0 / 512.0)
    cy = s * (264.0 / 512.0)
    r = s * (152.0 / 512.0)
    font = ImageFont.truetype(str(FONT_SEMIBOLD), size=max(8, round(r * GLYPH_SIZE_RATIO)))
    _draw_mark_pil(draw, cx, cy, r, font, brush_leave=0.10)
    out = img.resize((size, size), Image.Resampling.LANCZOS)
    out.save(path, format="PNG")


def render_horizontal_png(path: Path, width: int = 560, height: int = 160) -> None:
    ss = 2
    w, h = width * ss, height * ss
    img = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    draw.rounded_rectangle((0, 0, w - 1, h - 1), radius=28 * ss, fill=BG)
    cx, cy, r = 78.0 * ss, 82.0 * ss, 50.0 * ss
    glyph_font = ImageFont.truetype(str(FONT_SEMIBOLD), size=round(r * GLYPH_SIZE_RATIO))
    _draw_mark_pil(draw, cx, cy, r, glyph_font, brush_leave=0.10)
    title_font = ImageFont.truetype(str(FONT_SEMIBOLD), size=44 * ss)
    sub_font = ImageFont.truetype(str(OUT.parent / "fonts" / "Manrope-Regular.ttf"), size=22 * ss)
    draw.text((164 * ss, 72 * ss), "Skin Builder", font=title_font, fill=TEXT, anchor="lm")
    draw.text((166 * ss, 114 * ss), "for osu!stable", font=sub_font, fill=(185, 183, 192, 255), anchor="lm")
    out = img.resize((width, height), Image.Resampling.LANCZOS)
    out.save(path, format="PNG")


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    write_icon_svg(OUT / "icon.svg")
    write_horizontal_svg(OUT / "mark-horizontal.svg")
    for size in (32, 64, 512):
        render_icon_png(OUT / f"icon-{size}.png", size)
    render_horizontal_png(OUT / "mark-horizontal.png", 560, 160)
    print("Generated brand assets in", OUT)


if __name__ == "__main__":
    main()
