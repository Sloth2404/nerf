"""Generate the Nerf app mark and platform icon sources.

Run from the repository root:
    python scripts/generate-icons.py

Writes:
    desktop/src-tauri/icons/app-icon.png   (1024 master, used by `tauri icon`)
    desktop/src-tauri/icons/app-icon.svg   (vector source for the mark)
    android/app/src/main/res/mipmap-*/ic_launcher.png
    docs/logo.png                          (README mark)
    docs/logo-256.png

The mark follows Apple's icon language: a continuous superellipse ("squircle"),
a soft blue-to-indigo gradient with a top sheen, and a single white continuous
"N" ribbon with a gentle lift shadow. No text, no gloss overload.
"""
from __future__ import annotations

import math
import os
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
SIZE = 1024
SS = 3  # supersampling factor
N = SIZE * SS
MARGIN = 34  # transparent margin around the squircle, in 1024-space pixels

# Mark geometry in 1024-space coordinates.
STROKE = 132.0
POINTS = [(336.0, 690.0), (336.0, 336.0), (688.0, 688.0), (688.0, 334.0)]


def srgb(hex_color: str) -> np.ndarray:
    value = hex_color.lstrip("#")
    return np.array([int(value[i : i + 2], 16) / 255.0 for i in (0, 2, 4)], dtype=np.float32)


def build_background() -> Image.Image:
    half = N / 2.0 - MARGIN * SS
    yy, xx = np.mgrid[0:N, 0:N].astype(np.float32)
    ux = (xx + 0.5 - N / 2.0) / half
    uy = (yy + 0.5 - N / 2.0) / half

    # Squircle: |x|^n + |y|^n <= 1. n = 4.6 reads as a continuous corner.
    r = np.abs(ux) ** 4.6 + np.abs(uy) ** 4.6
    alpha = np.clip((1.0 - r) * 180.0 + 0.5, 0.0, 1.0)

    # Diagonal gradient: sky blue -> Apple blue -> indigo.
    t = np.clip((ux * 0.42 + uy * 0.58 + 1.0) / 2.0, 0.0, 1.0)
    stops = [(0.0, "#59CDFF"), (0.40, "#0A84FF"), (1.0, "#4F46E5")]
    rgb = np.zeros((N, N, 3), dtype=np.float32)
    for (p0, c0), (p1, c1) in zip(stops, stops[1:]):
        w = np.clip((t - p0) / (p1 - p0), 0.0, 1.0)
        band = w <= 1.0
        col = srgb(c0)[None, None, :] * (1.0 - w[..., None]) + srgb(c1)[None, None, :] * w[..., None]
        mask = band if p0 == 0.0 else band & (t >= p0)
        rgb[mask] = col[mask]

    # Soft top-left bloom and a quiet bottom vignette for depth.
    bloom = np.exp(-(((ux + 0.42) ** 2 + (uy + 0.58) ** 2) / 0.42)).astype(np.float32)
    rgb = rgb + (1.0 - rgb) * (0.20 * bloom[..., None])
    vignette = np.clip((uy + 0.1) / 1.1, 0.0, 1.0) ** 2
    rgb = rgb * (1.0 - 0.10 * vignette[..., None])

    # Thin inner rim: lighter at the top, darker at the bottom.
    edge = np.clip((1.0 - r) * 6.0, 0.0, 1.0)  # 0 at the edge, 1 inside
    rim_width = 0.030
    rim = np.clip(1.0 - edge / rim_width, 0.0, 1.0)
    rim_strength = np.clip(0.34 - 0.42 * np.clip(uy + 0.1, -1.0, 1.0), 0.0, 0.34)
    rgb = np.clip(rgb + rim[..., None] * rim_strength[..., None], 0.0, 1.0)

    rgba = np.empty((N, N, 4), dtype=np.uint8)
    rgba[..., :3] = (rgb * 255.0 + 0.5).astype(np.uint8)
    rgba[..., 3] = (alpha * 255.0 + 0.5).astype(np.uint8)
    return Image.fromarray(rgba, "RGBA")


def glyph_mask(color: tuple[int, int, int, int], offset_y: float = 0.0) -> Image.Image:
    layer = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    draw = ImageDraw.Draw(layer)
    width = int(round(STROKE * SS))
    pts = [(x * SS, (y + offset_y) * SS) for x, y in POINTS]
    draw.line(pts, fill=color, width=width, joint="curve")
    radius = width / 2.0
    for x, y in pts:
        draw.ellipse((x - radius, y - radius, x + radius, y + radius), fill=color)
    return layer


def build_icon() -> Image.Image:
    bg = build_background()

    # Lift shadow under the ribbon.
    shadow = glyph_mask((10, 30, 110, 130))
    shadow = shadow.filter(ImageFilter.GaussianBlur(22 * SS))
    shadow = Image.eval(shadow, lambda v: v)  # keep alpha
    shadow_layer = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    shadow_layer.paste(shadow, (0, int(18 * SS)), shadow)

    # White ribbon with a whisper of vertical shading.
    glyph_shape = glyph_mask((255, 255, 255, 255))
    alpha = glyph_shape.getchannel("A")
    gradient = np.zeros((N, N, 3), dtype=np.float32)
    for i in range(N):
        w = i / (N - 1)
        top = srgb("#FFFFFF")
        bottom = srgb("#E8F1FF")
        gradient[i, :, :] = top * (1.0 - w * 0.55) + bottom * (w * 0.55)
    # Slight diagonal sheen across the ribbon so it feels lit from top-left.
    yy, xx = np.mgrid[0:N, 0:N].astype(np.float32)
    sheen = ((xx / N) * 0.35 + (yy / N) * 0.65)
    gradient = np.clip(gradient + (1.0 - gradient) * (0.16 * (1.0 - sheen))[..., None], 0.0, 1.0)
    glyph_rgb = Image.fromarray((gradient * 255 + 0.5).astype(np.uint8), "RGB").convert("RGBA")
    glyph_rgb.putalpha(alpha)

    # Clip shadow + ribbon inside the squircle alpha.
    bg_alpha = bg.getchannel("A")
    shadow_layer.putalpha(Image.fromarray(np.minimum(np.array(shadow_layer.getchannel("A")), np.array(bg_alpha))))
    glyph_rgb.putalpha(Image.fromarray(np.minimum(np.array(alpha), np.array(bg_alpha))))

    composed = Image.alpha_composite(bg, shadow_layer)
    composed = Image.alpha_composite(composed, glyph_rgb)
    return composed.resize((SIZE, SIZE), Image.Resampling.LANCZOS)


def svg_source() -> str:
    """Small SVG mirror of the mark for docs and the in-app fallback."""
    # True superellipse outline: x = R * sign(cos t)|cos t|^(2/n), same for y.
    half = 512.0 - MARGIN
    n = 4.6
    pts = []
    for i in range(180):
        angle = 2.0 * math.pi * i / 180.0
        c, s = math.cos(angle), math.sin(angle)
        x = 512.0 + half * math.copysign(abs(c) ** (2.0 / n), c)
        y = 512.0 + half * math.copysign(abs(s) ** (2.0 / n), s)
        pts.append(f"{x:.1f} {y:.1f}")
    squircle = "M" + " L".join(pts) + " Z"
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <title>Nerf</title>
  <defs>
    <linearGradient id="nerf-bg" x1="0.12" y1="0.05" x2="0.88" y2="0.95">
      <stop offset="0" stop-color="#59CDFF"/>
      <stop offset="0.40" stop-color="#0A84FF"/>
      <stop offset="1" stop-color="#4F46E5"/>
    </linearGradient>
    <linearGradient id="nerf-ribbon" x1="0.2" y1="0" x2="0.8" y2="1">
      <stop offset="0" stop-color="#FFFFFF"/>
      <stop offset="1" stop-color="#E8F1FF"/>
    </linearGradient>
    <filter id="nerf-lift" x="-20%" y="-20%" width="140%" height="150%">
      <feDropShadow dx="0" dy="18" stdDeviation="22" flood-color="#0A1E6E" flood-opacity="0.42"/>
    </filter>
  </defs>
  <path d="{squircle}" fill="url(#nerf-bg)"/>
  <g fill="none" stroke="url(#nerf-ribbon)" stroke-width="132" stroke-linecap="round" stroke-linejoin="round" filter="url(#nerf-lift)">
    <path d="M336 690V336L688 688V334"/>
  </g>
</svg>
"""


def main() -> None:
    icon = build_icon()
    icons_dir = ROOT / "desktop" / "src-tauri" / "icons"
    icons_dir.mkdir(parents=True, exist_ok=True)
    master = icons_dir / "app-icon.png"
    icon.save(master, "PNG", optimize=True)
    (icons_dir / "app-icon.svg").write_text(svg_source(), encoding="utf-8")

    docs = ROOT / "docs"
    docs.mkdir(exist_ok=True)
    icon.resize((512, 512), Image.Resampling.LANCZOS).save(docs / "logo.png", "PNG", optimize=True)
    icon.resize((256, 256), Image.Resampling.LANCZOS).save(docs / "logo-256.png", "PNG", optimize=True)

    # Android legacy launcher icons at every density (the manifest points at @mipmap/ic_launcher).
    res = ROOT / "android" / "app" / "src" / "main" / "res"
    for density, px in {
        "mdpi": 48,
        "hdpi": 72,
        "xhdpi": 96,
        "xxhdpi": 144,
        "xxxhdpi": 192,
    }.items():
        folder = res / f"mipmap-{density}"
        folder.mkdir(parents=True, exist_ok=True)
        icon.resize((px, px), Image.Resampling.LANCZOS).save(folder / "ic_launcher.png", "PNG", optimize=True)

    print(f"wrote {master} ({master.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
