"""Generate the Nerf app mark — "The Direct Dart" — and platform icon sources.

Run from the repository root:
    python scripts/generate-icons.py

Writes:
    desktop/src-tauri/icons/app-icon.png   (1024 master, used by `tauri icon`)
    desktop/src-tauri/icons/app-icon.svg   (vector source for the mark)
    android/app/src/main/res/mipmap-*/ic_launcher.png
    docs/logo.png                          (README mark)
    docs/logo-256.png

The mark: a soft orange-tipped dart with two quiet air puffs, flying up and to
the right across a deep azure-to-indigo squircle. It is not a letterform: it
borrows Nerf's playful foam-dart idea and turns it into a direct-flight symbol
for files that travel straight from one device to another. The squircle uses a
superellipse ("continuous corner"), the shading is soft and restrained, and the
palette stays to blue, white and a single orange accent.
"""
from __future__ import annotations

import math
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
SIZE = 1024
SS = 3  # supersampling factor
N = SIZE * SS
MARGIN = 34  # transparent margin around the squircle, in 1024-space pixels

# Dart geometry in 1024-space coordinates.
ANGLE_DEG = -36.0
TAIL = (352.0, 646.0)
BODY_W = 138.0
BODY_FRONT_CENTER = 250.0
NOSE_W = 184.0
NOSE_LEN = 20.0
NOSE_OVERLAP = 56.0
FIN_FRONT = 92.0
FIN_BACK = -46.0
FIN_TIP_S = -132.0
FIN_TIP_T = 150.0
FIN_ROUND = 24.0
PUFFS = ((-128.0, 56.0, 0.60), (-200.0, 38.0, 0.35))


def srgb(hex_color: str) -> np.ndarray:
    value = hex_color.lstrip("#")
    return np.array([int(value[i : i + 2], 16) / 255.0 for i in (0, 2, 4)], dtype=np.float32)


def squircle_mask(half_extent: float, exponent: float = 4.6) -> np.ndarray:
    """Normalised superellipse mask |x|^n + |y|^n <= 1 on the supersampled grid."""
    yy, xx = np.mgrid[0:N, 0:N].astype(np.float32)
    half = half_extent * SS
    ux = (xx + 0.5 - N / 2.0) / half
    uy = (yy + 0.5 - N / 2.0) / half
    r = np.abs(ux) ** exponent + np.abs(uy) ** exponent
    return np.clip((1.0 - r) * 190.0 + 0.5, 0.0, 1.0)


def build_background() -> Image.Image:
    half = N / 2.0 - MARGIN * SS
    yy, xx = np.mgrid[0:N, 0:N].astype(np.float32)
    ux = (xx + 0.5 - N / 2.0) / half
    uy = (yy + 0.5 - N / 2.0) / half

    alpha = squircle_mask(SIZE / 2.0 - MARGIN)

    # Diagonal gradient: azure -> deep blue -> indigo.
    stops = ((0.0, "#46B4FF"), (0.42, "#0A6CFF"), (1.0, "#3A2FD6"))
    t = np.clip((ux * 0.42 + uy * 0.58 + 1.0) / 2.0, 0.0, 1.0)
    rgb = np.zeros((N, N, 3), dtype=np.float32)
    for (p0, c0), (p1, c1) in zip(stops, stops[1:]):
        w = np.clip((t - p0) / (p1 - p0), 0.0, 1.0)
        col = srgb(c0)[None, None, :] * (1.0 - w[..., None]) + srgb(c1)[None, None, :] * w[..., None]
        band = (w <= 1.0) if p0 == 0.0 else (t >= p0)
        rgb[band] = col[band]

    # Soft top-left bloom and a quiet bottom vignette for depth.
    bloom = np.exp(-(((ux + 0.42) ** 2 + (uy + 0.58) ** 2) / 0.42)).astype(np.float32)
    rgb = rgb + (1.0 - rgb) * (0.20 * bloom[..., None])
    vignette = np.clip((uy + 0.1) / 1.1, 0.0, 1.0) ** 2
    rgb = rgb * (1.0 - 0.11 * vignette[..., None])

    # Thin inner rim: lighter at the top, darker at the bottom.
    edge = np.clip((1.0 - (np.abs(ux) ** 4.6 + np.abs(uy) ** 4.6)) * 6.0, 0.0, 1.0)
    rim = np.clip(1.0 - edge / 0.030, 0.0, 1.0)
    rim_strength = np.clip(0.34 - 0.42 * np.clip(uy + 0.1, -1.0, 1.0), 0.0, 0.34)
    rgb = np.clip(rgb + rim[..., None] * rim_strength[..., None], 0.0, 1.0)

    rgba = np.empty((N, N, 4), dtype=np.uint8)
    rgba[..., :3] = (rgb * 255.0 + 0.5).astype(np.uint8)
    rgba[..., 3] = (alpha * 255.0 + 0.5).astype(np.uint8)
    return Image.fromarray(rgba, "RGBA")


class DartFrame:
    """Local dart coordinates: s runs tail -> nose, t runs perpendicular (down-right)."""

    def __init__(self, angle_deg: float, tail: tuple[float, float]):
        theta = math.radians(angle_deg)
        self.u = np.array([math.cos(theta), math.sin(theta)])
        self.v = np.array([-math.sin(theta), math.cos(theta)])
        self.tail = np.array(tail)

    def screen(self, s: float, t: float = 0.0) -> tuple[float, float]:
        point = self.tail + self.u * s + self.v * t
        return float(point[0]), float(point[1])

    def supersampled(self, s: float, t: float = 0.0) -> tuple[float, float]:
        x, y = self.screen(s, t)
        return x * SS, y * SS


def pill(draw: ImageDraw.ImageDraw, frame: DartFrame, s0: float, t0: float, s1: float, t1: float, width: float, fill) -> None:
    w = int(round(width * SS))
    a = frame.supersampled(s0, t0)
    b = frame.supersampled(s1, t1)
    draw.line([a, b], fill=fill, width=w)
    radius = w / 2.0
    for x, y in (a, b):
        draw.ellipse((x - radius, y - radius, x + radius, y + radius), fill=fill)


def rounded_triangle(layer: Image.Image, frame: DartFrame, points, radius: float, fill) -> None:
    draw = ImageDraw.Draw(layer)
    poly = [frame.supersampled(s, t) for s, t in points]
    draw.polygon(poly, fill=fill)
    draw.line(poly + [poly[0]], fill=fill, width=int(round(radius * 2 * SS)), joint="curve")
    r = radius * SS
    for x, y in poly:
        draw.ellipse((x - r, y - r, x + r, y + r), fill=fill)


def soft_alpha(layer: Image.Image) -> Image.Image:
    """Collapse any accidental partial-alpha seams from overlapping opaque shapes."""
    alpha = np.array(layer.getchannel("A"))
    alpha = np.where(alpha >= 128, 255, 0).astype(np.uint8)
    out = layer.copy()
    out.putalpha(Image.fromarray(alpha))
    return out


def recolor(layer: Image.Image, top: str, bottom: str) -> Image.Image:
    """Apply a diagonal top-left -> bottom-right gradient while keeping the mask."""
    alpha = np.array(layer.getchannel("A")).astype(np.float32)
    yy, xx = np.mgrid[0:N, 0:N].astype(np.float32)
    w = np.clip((xx / N) * 0.42 + (yy / N) * 0.58, 0.0, 1.0)
    c0, c1 = srgb(top), srgb(bottom)
    rgb = c0[None, None, :] * (1.0 - w[..., None]) + c1[None, None, :] * w[..., None]
    out = np.empty((N, N, 4), dtype=np.float32)
    out[..., :3] = np.clip(rgb * 255.0, 0.0, 255.0)
    out[..., 3] = alpha
    return Image.fromarray(out.astype(np.uint8), "RGBA")


def build_icon() -> Image.Image:
    bg = build_background()
    frame = DartFrame(ANGLE_DEG, TAIL)

    # White dart silhouette: swept triangular flights + plump body.
    white_mask = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    for sign in (-1.0, 1.0):
        rounded_triangle(
            white_mask,
            frame,
            [(FIN_FRONT, 0.0), (FIN_BACK, 0.0), (FIN_TIP_S, sign * FIN_TIP_T)],
            FIN_ROUND,
            (255, 255, 255, 255),
        )
    body = ImageDraw.Draw(white_mask)
    pill(body, frame, 0.0, 0.0, BODY_FRONT_CENTER, 0.0, BODY_W, (255, 255, 255, 255))
    white_mask = soft_alpha(white_mask)
    white_alpha = white_mask.getchannel("A")

    # Orange rubber tip: blunt stadium overlapping the foam body.
    nose_solid = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    nose_draw = ImageDraw.Draw(nose_solid)
    nose_r = NOSE_W / 2.0
    c0 = BODY_FRONT_CENTER + BODY_W / 2.0 + nose_r - NOSE_OVERLAP
    c1 = c0 + NOSE_LEN
    pill(nose_draw, frame, c0, 0.0, c1, 0.0, NOSE_W, (255, 255, 255, 255))
    nose_solid = soft_alpha(nose_solid)

    # Soft seam shadow the tip casts onto the foam body.
    seam = Image.new("RGBA", (N, N), (8, 24, 110, 255))
    seam.putalpha(nose_solid.getchannel("A").point(lambda v: int(v * 0.44)))
    seam = seam.filter(ImageFilter.GaussianBlur(8 * SS))
    seam_shifted = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    back = frame.u * (-9.0 * SS)
    seam_shifted.paste(seam, (int(back[0]), int(back[1])))
    seam_alpha = np.minimum(np.array(seam_shifted.getchannel("A")), np.array(white_alpha))
    seam_shifted.putalpha(Image.fromarray(seam_alpha))

    # Lit foam gradient and warm orange cap.
    white_body = recolor(white_mask, "#FFFFFF", "#E5EEFF")
    white_body.putalpha(white_alpha)
    nose_grad = recolor(nose_solid, "#FFBB4A", "#F58A00")
    arr = np.array(nose_grad).astype(np.float32)
    yy, xx = np.mgrid[0:N, 0:N].astype(np.float32)
    depth = 1.03 - 0.12 * ((xx / N) * 0.5 + (yy / N) * 0.5)
    arr[..., :3] = np.clip(arr[..., :3] * depth[..., None], 0.0, 255.0)
    nose_grad = Image.fromarray(arr.astype(np.uint8), "RGBA")

    glyph = Image.alpha_composite(Image.alpha_composite(white_body, seam_shifted), nose_grad)

    # Two quiet air puffs trailing the tail.
    trail = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    trail_draw = ImageDraw.Draw(trail)
    for s, diameter, opacity in PUFFS:
        x, y = frame.supersampled(s, 0.0)
        radius = diameter * SS / 2.0
        trail_draw.ellipse((x - radius, y - radius, x + radius, y + radius), fill=(255, 255, 255, int(255 * opacity)))
    glyph = Image.alpha_composite(glyph, trail)

    # Whole-mark lift shadow and squircle clipping.
    alpha = glyph.getchannel("A")
    shadow_src = Image.new("RGBA", (N, N), (6, 18, 88, 255))
    shadow_src.putalpha(Image.fromarray((np.array(alpha).astype(np.float32) * 0.44).astype(np.uint8)))
    shadow = shadow_src.filter(ImageFilter.GaussianBlur(20 * SS))
    shadow_shifted = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    shadow_shifted.paste(shadow, (int(5 * SS), int(19 * SS)))
    bg_alpha = np.array(bg.getchannel("A"))
    for layer in (shadow_shifted, glyph):
        layer.putalpha(Image.fromarray(np.minimum(np.array(layer.getchannel("A")), bg_alpha)))

    composed = Image.alpha_composite(Image.alpha_composite(bg, shadow_shifted), glyph)
    return composed.resize((SIZE, SIZE), Image.Resampling.LANCZOS)


def svg_source() -> str:
    """Vector mirror of the dart mark for the in-app fallback and documentation."""
    half = SIZE / 2.0 - MARGIN
    n = 4.6
    pts = []
    for i in range(180):
        angle = 2.0 * math.pi * i / 180.0
        c, s = math.cos(angle), math.sin(angle)
        x = SIZE / 2.0 + half * math.copysign(abs(c) ** (2.0 / n), c)
        y = SIZE / 2.0 + half * math.copysign(abs(s) ** (2.0 / n), s)
        pts.append(f"{x:.1f} {y:.1f}")
    squircle = "M" + " L".join(pts) + " Z"

    nose_r = NOSE_W / 2.0
    c0 = BODY_FRONT_CENTER + BODY_W / 2.0 + nose_r - NOSE_OVERLAP
    c1 = c0 + NOSE_LEN
    nose_x = c0 - nose_r
    nose_w = (c1 + nose_r) - nose_x
    puffs = "".join(
        f'<circle cx="{s}" cy="0" r="{d / 2.0:.1f}" fill="#FFFFFF" fill-opacity="{opacity}"/>'
        for s, d, opacity in PUFFS
    )
    fins = "".join(
        f'<path d="M{FIN_FRONT} 0 L{FIN_BACK} 0 L{FIN_TIP_S} {sign * FIN_TIP_T:.0f} Z" fill="#FFFFFF" stroke="#FFFFFF" stroke-width="{FIN_ROUND * 2:.0f}" stroke-linejoin="round"/>'
        for sign in (-1.0, 1.0)
    )
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <title>Nerf — The Direct Dart</title>
  <defs>
    <linearGradient id="nerf-bg" x1="0.12" y1="0.05" x2="0.88" y2="0.95">
      <stop offset="0" stop-color="#46B4FF"/>
      <stop offset="0.42" stop-color="#0A6CFF"/>
      <stop offset="1" stop-color="#3A2FD6"/>
    </linearGradient>
    <linearGradient id="nerf-foam" x1="0.1" y1="0.05" x2="0.85" y2="0.95">
      <stop offset="0" stop-color="#FFFFFF"/>
      <stop offset="1" stop-color="#E5EEFF"/>
    </linearGradient>
    <linearGradient id="nerf-tip" x1="0.1" y1="0.05" x2="0.85" y2="0.95">
      <stop offset="0" stop-color="#FFBB4A"/>
      <stop offset="1" stop-color="#F58A00"/>
    </linearGradient>
    <filter id="nerf-lift" x="-25%" y="-25%" width="150%" height="160%">
      <feDropShadow dx="5" dy="19" stdDeviation="20" flood-color="#061252" flood-opacity="0.44"/>
    </filter>
    <filter id="nerf-seam" x="-30%" y="-30%" width="160%" height="160%">
      <feGaussianBlur stdDeviation="8"/>
    </filter>
  </defs>
  <path d="{squircle}" fill="url(#nerf-bg)"/>
  <g transform="translate({TAIL[0]} {TAIL[1]}) rotate({ANGLE_DEG})" filter="url(#nerf-lift)">
    {puffs}
    <g fill="url(#nerf-foam)">
      {fins}
      <rect x="{-BODY_W / 2.0:.1f}" y="{-BODY_W / 2.0:.1f}" width="{BODY_FRONT_CENTER + BODY_W / 2.0 + BODY_W / 2.0:.1f}" height="{BODY_W:.1f}" rx="{BODY_W / 2.0:.1f}"/>
    </g>
    <rect x="{nose_x - 9:.1f}" y="{-nose_r:.1f}" width="{nose_w:.1f}" height="{NOSE_W:.1f}" rx="{nose_r:.1f}" fill="#08186E" fill-opacity="0.44" filter="url(#nerf-seam)"/>
    <rect x="{nose_x:.1f}" y="{-nose_r:.1f}" width="{nose_w:.1f}" height="{NOSE_W:.1f}" rx="{nose_r:.1f}" fill="url(#nerf-tip)"/>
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
    for density, px in {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}.items():
        folder = res / f"mipmap-{density}"
        folder.mkdir(parents=True, exist_ok=True)
        icon.resize((px, px), Image.Resampling.LANCZOS).save(folder / "ic_launcher.png", "PNG", optimize=True)

    print(f"wrote {master} ({master.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
