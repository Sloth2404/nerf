"""Generate the Nerf app mark — the Translucent Glass Portal — and icon sources.

Run from the repository root:
    python scripts/generate-icons.py

Writes:
    desktop/src-tauri/icons/app-icon.png   (1024 master, used by `tauri icon`)
    desktop/src-tauri/icons/app-icon.svg   (vector mirror for docs and the app)
    android/app/src/main/res/mipmap-*/ic_launcher.png
    android/app/src/main/res/drawable-nodpi/ic_nerf_mark.png
    docs/logo.png
    docs/logo-256.png

The mark: a clear glass rounded frame with an amber glass file tile sliding
out of the opening. The backdrop (cyan / blue / violet light) stays visible
through both pieces of glass; bright specular rims, refracted light bands and
soft shadows make the glass read without turning it milky or frosted. It is an
original symbol, not a letterform: a file leaving one place and arriving
somewhere else, with nothing in between.
"""
from __future__ import annotations

import math
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
SIZE = 1024
SS = 2  # supersampling factor
N = SIZE * SS
MARGIN = 34  # transparent margin around the squircle, in 1024-space pixels

# Geometry in 1024-space coordinates.
RING_CENTER = (448.0, 582.0)
RING_HALF = 250.0
RING_THICKNESS = 88.0
TILE_CENTER = (654.0, 380.0)
TILE_HALF = 128.0
CUT_GAP = 24.0
EXPONENT = 4.6


def srgb(hex_color: str) -> np.ndarray:
    value = hex_color.lstrip("#")
    return np.array([int(value[i : i + 2], 16) / 255.0 for i in (0, 2, 4)], dtype=np.float32)


def blur_rgb(img: np.ndarray, radius: float) -> np.ndarray:
    arr = np.clip(img * 255 + 0.5, 0, 255).astype(np.uint8)
    pil = Image.fromarray(arr, "RGB").filter(ImageFilter.GaussianBlur(radius))
    return np.array(pil).astype(np.float32) / 255.0


def blur_alpha(mask: np.ndarray, radius: float) -> np.ndarray:
    pil = Image.fromarray(np.clip(mask * 255 + 0.5, 0, 255).astype(np.uint8), "L").filter(ImageFilter.GaussianBlur(radius))
    return np.array(pil).astype(np.float32) / 255.0


def superellipse_mask(cx: float, cy: float, half: float, n: float = EXPONENT) -> np.ndarray:
    yy, xx = np.mgrid[0:N, 0:N].astype(np.float32)
    ux = (xx + 0.5 - cx * SS) / (half * SS)
    uy = (yy + 0.5 - cy * SS) / (half * SS)
    return (np.abs(ux) ** n + np.abs(uy) ** n) <= 1.0


def erode(mask: np.ndarray, px: float) -> np.ndarray:
    """Binary erosion by a disk of radius px (1024-space) using PIL minimum filters."""
    img = Image.fromarray((mask * 255).astype(np.uint8), "L")
    remaining = int(round(px * SS))
    while remaining > 0:
        step = min(remaining, 4)
        img = img.filter(ImageFilter.MinFilter(step * 2 + 1))
        remaining -= step
    return np.array(img) > 127


def composite_over(base_rgb: np.ndarray, base_a: np.ndarray, layer_rgb: np.ndarray, layer_a: np.ndarray):
    out_a = layer_a + base_a * (1 - layer_a)
    safe = np.where(out_a > 1e-6, out_a, 1.0)
    out_rgb = (layer_rgb * layer_a[..., None] + base_rgb * base_a[..., None] * (1 - layer_a[..., None])) / safe[..., None]
    return out_rgb, out_a


def fill_color(base_rgb: np.ndarray, base_a: np.ndarray, color, alpha_mask: np.ndarray):
    col = np.broadcast_to(np.array(color, dtype=np.float32), base_rgb.shape)
    return composite_over(base_rgb, base_a, col, alpha_mask)


def specular_blob(cx: float, cy: float, rx: float, ry: float, angle_deg: float, blur_px: float) -> np.ndarray:
    """Soft elliptical highlight, returned as an alpha mask in supersampled space."""
    layer = Image.new("L", (N, N), 0)
    draw = ImageDraw.Draw(layer)
    theta = math.radians(angle_deg)
    pts = []
    for i in range(64):
        ang = 2 * math.pi * i / 64
        ex, ey = rx * SS * math.cos(ang), ry * SS * math.sin(ang)
        pts.append((cx * SS + ex * math.cos(theta) - ey * math.sin(theta), cy * SS + ex * math.sin(theta) + ey * math.cos(theta)))
    draw.polygon(pts, fill=255)
    return np.array(layer.filter(ImageFilter.GaussianBlur(blur_px * SS))).astype(np.float32) / 255.0


def saturate_boost(rgb: np.ndarray, saturation: float = 1.15, gain: float = 1.04) -> np.ndarray:
    lum = rgb[..., 0:1] * 0.299 + rgb[..., 1:2] * 0.587 + rgb[..., 2:3] * 0.114
    return np.clip((lum + (rgb - lum) * saturation) * gain, 0, 1)


def build_background():
    yy, xx = np.mgrid[0:N, 0:N].astype(np.float32)
    X, Y = xx / N, yy / N
    c_tl, c_mid, c_br = srgb("#33B4FF"), srgb("#0A5CFF"), srgb("#3B22DA")
    t = np.clip(X * 0.42 + Y * 0.58, 0, 1)
    w1 = np.clip(t / 0.5, 0, 1)[..., None]
    w2 = np.clip((t - 0.5) / 0.5, 0, 1)[..., None]
    rgb = np.where(t[..., None] < 0.5, c_tl * (1 - w1) + c_mid * w1, c_mid * (1 - w2) + c_br * w2)

    def glow(cx: float, cy: float, radius: float, color: str, strength: float, power: float = 1.8):
        d = ((xx / SS - cx) ** 2 + (yy / SS - cy) ** 2) / (radius**2)
        return (np.exp(-d * power) * strength)[..., None] * srgb(color)

    # Coloured light behind the glass: cyan upper-left, violet lower-right, warm near the amber tile.
    rgb = rgb + glow(215, 230, 300, "#9FEBFF", 0.62)
    rgb = rgb + glow(840, 830, 330, "#C05CFF", 0.55)
    rgb = rgb + glow(700, 370, 260, "#FFB65C", 0.36)
    rgb = rgb + glow(470, 690, 300, "#2F86FF", 0.20)
    rgb = rgb + glow(150, 820, 220, "#5B3BFF", 0.25)
    bloom = np.exp(-(((X + 0.42) ** 2 + (Y + 0.58) ** 2) / 0.42)).astype(np.float32)
    rgb = rgb + (1 - rgb) * (0.10 * bloom[..., None])
    vignette = np.clip((Y - 0.30) / 0.95, 0, 1) ** 1.6
    rgb = np.clip(rgb * (1 - 0.24 * vignette[..., None]), 0, 1)

    # Squircle background with a subtle inner rim.
    half = N / 2 - MARGIN * SS
    ux = (xx + 0.5 - N / 2) / half
    uy = (yy + 0.5 - N / 2) / half
    r = np.abs(ux) ** EXPONENT + np.abs(uy) ** EXPONENT
    alpha = np.clip((1.0 - r) * 190.0 + 0.5, 0.0, 1.0)
    edge = np.clip((1.0 - r) * 6.0, 0.0, 1.0)
    rim = np.clip(1.0 - edge / 0.030, 0.0, 1.0)
    rim_strength = np.clip(0.34 - 0.42 * np.clip(uy + 0.1, -1.0, 1.0), 0.0, 0.34)
    rgb = np.clip(rgb + rim[..., None] * rim_strength[..., None], 0.0, 1.0)
    return rgb, alpha


def clear_glass_ring(bg_light: np.ndarray, mask: np.ndarray, tile_glow: np.ndarray) -> np.ndarray:
    """Translucent frame: the backdrop shows through, with bright glass rims and light bands."""
    yy, xx = np.mgrid[0:N, 0:N].astype(np.float32)
    X, Y = xx / N, yy / N
    mf = mask.astype(np.float32)

    # Refracted backdrop: slightly softened, brighter and more saturated so it reads through the glass.
    back = saturate_boost(bg_light, saturation=1.18, gain=1.06)
    tone = np.clip(X * 0.42 + Y * 0.58, 0, 1)
    tint = 0.16 - (0.16 - 0.035) * (tone**0.85)  # icy white at top-left -> nearly clear bottom-right
    rgb = back * (1 - tint[..., None]) + 1.0 * tint[..., None]

    # Cool diagonal glass sheen and a faint secondary reflection band.
    sheen1 = np.exp(-(((X * 0.60 + Y * 0.40) - 0.30) / 0.06) ** 2) * 0.24
    sheen2 = np.exp(-(((X * 0.60 + Y * 0.40) - 0.43) / 0.022) ** 2) * 0.12
    sheen = np.clip((sheen1 + sheen2) * mf, 0, 1).astype(np.float32)
    rgb = rgb + (1.0 - rgb) * sheen[..., None]

    # Warm light transmitted through the glass near the amber tile.
    warm = np.clip(tile_glow * 0.55, 0, 1) * mf
    rgb = rgb * (1 - warm[..., None]) + srgb("#FFC56E") * warm[..., None]

    rng = np.random.default_rng(3)
    rgb = np.clip(rgb + rng.normal(0, 1, (N, N, 1)).astype(np.float32) * 0.008, 0, 1)

    cx, cy = RING_CENTER
    lx = -(X - cx / SIZE) - (Y - cy / SIZE) * 1.45
    light = np.clip(lx * 2.6 + 0.52, 0, 1)

    # Bright outer/edge rim facing the top-left light, softer bounce light on the far side.
    edge = (mask & ~erode(mask, 11.0)).astype(np.float32)
    edge_soft = blur_alpha(edge, 1.1)
    rim_a = edge_soft * (light**1.5)
    rgb = rgb * (1 - rim_a[..., None]) + 1.0 * rim_a[..., None]
    bounce_a = edge_soft * (0.50 * ((1 - light) ** 1.7))
    rgb = rgb * (1 - bounce_a[..., None]) + srgb("#DCEBFF") * bounce_a[..., None]

    # Refraction halo just inside the rim, plus a darker depth band toward the far side.
    inner = erode(mask, 11.0)
    halo_band = (inner & ~erode(mask, 26.0)).astype(np.float32)
    halo_soft = blur_alpha(halo_band, 3.0)
    halo_a = halo_soft * (0.15 + 0.15 * (1 - light))
    rgb = rgb + (1.0 - rgb) * np.clip(halo_a, 0, 1)[..., None]

    depth_band = (erode(mask, 20.0) & ~erode(mask, 48.0)).astype(np.float32)
    depth_soft = blur_alpha(depth_band, 4.5)
    depth_a = depth_soft * (0.14 * ((1 - light) ** 1.5))
    rgb = rgb * (1 - depth_a[..., None]) + srgb("#0B1E8E") * depth_a[..., None]

    # Crisp specular streaks on the left curve and a soft one along the lower edge.
    for sx, sy, rx, ry, angle, sblur, opacity in (
        (332, 452, 52, 8, -58, 4, 0.80),
        (300, 500, 22, 5, -58, 4, 0.55),
        (700, 868, 62, 7, -14, 6, 0.34),
    ):
        blob = specular_blob(sx, sy, rx, ry, angle, sblur) * mf * opacity
        rgb = rgb * (1 - blob[..., None]) + 1.0 * blob[..., None]
    return np.clip(rgb, 0, 1)


def clear_glass_tile(bg_light: np.ndarray, mask: np.ndarray) -> np.ndarray:
    """Translucent amber tile: warm glass with the backdrop bleeding through, rims and reflections."""
    yy, xx = np.mgrid[0:N, 0:N].astype(np.float32)
    X, Y = xx / N, yy / N
    cx, cy = TILE_CENTER
    mf = mask.astype(np.float32)

    tx = (xx / SS - cx) / TILE_HALF
    ty = (yy / SS - cy) / TILE_HALF
    t = np.clip((tx * 0.45 + ty * 0.55 + 1.0) / 2.0, 0, 1)
    c_tl, c_mid, c_br = srgb("#FFD27A"), srgb("#FF9A1A"), srgb("#F05E00")
    w1 = np.clip(t / 0.5, 0, 1)[..., None]
    w2 = np.clip((t - 0.5) / 0.5, 0, 1)[..., None]
    grad = np.where(t[..., None] < 0.5, c_tl * (1 - w1) + c_mid * w1, c_mid * (1 - w2) + c_br * w2)

    # Translucent amber glass: the backdrop shows through, more toward the lower part of the tile.
    back = saturate_boost(bg_light, saturation=1.15, gain=1.06)
    bleed = 0.20 + 0.14 * np.clip((ty + 1) / 2, 0, 1)
    rgb = grad * (1 - bleed[..., None]) + back * bleed[..., None]
    rgb = saturate_boost(rgb, saturation=1.22, gain=1.06)

    # Light scattering mist at the top-left of the glass.
    haze = (np.clip(1 - t * 2.2, 0, 1) ** 1.3)[..., None] * 0.20
    rgb = rgb + (np.array([1.0, 0.96, 0.88], dtype=np.float32) - rgb) * haze
    rng = np.random.default_rng(7)
    rgb = np.clip(rgb + rng.normal(0, 1, (N, N, 1)).astype(np.float32) * 0.008, 0, 1)

    lx = -(X - cx / SIZE) * 1.15 - (Y - cy / SIZE) * 1.5
    light = np.clip(lx * 2.6 + 0.52, 0, 1)
    edge = (mask & ~erode(mask, 10.0)).astype(np.float32)
    edge_soft = blur_alpha(edge, 1.1)
    rim_a = edge_soft * (light**1.5)
    rgb = rgb * (1 - rim_a[..., None]) + np.array([1.0, 0.98, 0.92], dtype=np.float32) * rim_a[..., None]
    bounce_a = edge_soft * (0.62 * ((1 - light) ** 1.6))
    rgb = rgb * (1 - bounce_a[..., None]) + srgb("#FFE6B8") * bounce_a[..., None]

    inner = erode(mask, 10.0)
    halo_band = (inner & ~erode(mask, 24.0)).astype(np.float32)
    halo_soft = blur_alpha(halo_band, 2.6)
    halo_a = halo_soft * (0.14 + 0.16 * (1 - light))
    rgb = rgb + (1.0 - rgb) * np.clip(halo_a, 0, 1)[..., None]
    depth_band = (erode(mask, 16.0) & ~erode(mask, 40.0)).astype(np.float32)
    depth_soft = blur_alpha(depth_band, 4.2)
    depth_a = depth_soft * (0.17 * ((1 - light) ** 1.4))
    rgb = rgb * (1 - depth_a[..., None]) + srgb("#B43A00") * depth_a[..., None]

    for sx, sy, rx, ry, angle, sblur, opacity in (
        (622, 334, 58, 11, -32, 7, 0.62),
        (696, 318, 14, 7, -32, 4, 0.50),
    ):
        blob = specular_blob(sx, sy, rx, ry, angle, sblur) * mf * opacity
        rgb = rgb * (1 - blob[..., None]) + 1.0 * blob[..., None]
    return np.clip(rgb, 0, 1)


def build_icon() -> Image.Image:
    bg_rgb, bg_a = build_background()
    bg_light = blur_rgb(bg_rgb, 9 * SS)

    outer = superellipse_mask(*RING_CENTER, RING_HALF)
    inner = superellipse_mask(*RING_CENTER, RING_HALF - RING_THICKNESS)
    cut = superellipse_mask(*TILE_CENTER, TILE_HALF + CUT_GAP)
    ring_mask = outer & ~inner & ~cut
    tile_mask = superellipse_mask(*TILE_CENTER, TILE_HALF)
    tile_glow = blur_alpha(tile_mask.astype(np.float32), 56 * SS)
    tile_glow = tile_glow / max(float(tile_glow.max()), 1e-6)

    base_rgb, base_a = bg_rgb, bg_a

    # Ring drop shadow on the background.
    ring_shadow = blur_alpha(ring_mask.astype(np.float32), 24 * SS)
    ring_shadow = np.roll(ring_shadow, int(22 * SS), axis=0)
    ring_shadow = np.roll(ring_shadow, int(4 * SS), axis=1)
    base_rgb, base_a = fill_color(base_rgb, base_a, srgb("#030D3E"), np.clip(ring_shadow * 1.35, 0, 1) * 0.48 * bg_a)

    # Clear glass ring.
    ring_rgb = clear_glass_ring(bg_light, ring_mask, tile_glow)
    base_rgb, base_a = composite_over(base_rgb, base_a, ring_rgb, ring_mask.astype(np.float32) * bg_a)

    # Warm ambient glow around the amber tile.
    glow_a = np.clip(tile_glow * 0.40, 0, 1) * (1 - tile_mask.astype(np.float32))
    base_rgb, base_a = fill_color(base_rgb, base_a, srgb("#FFAE38"), glow_a * bg_a)

    # Tile drop shadow (cast onto the ring and background).
    tile_shadow = blur_alpha(tile_mask.astype(np.float32), 16 * SS)
    tile_shadow = np.roll(tile_shadow, int(20 * SS), axis=0)
    tile_shadow = np.roll(tile_shadow, int(11 * SS), axis=1)
    base_rgb, base_a = fill_color(base_rgb, base_a, srgb("#051452"), np.clip(tile_shadow * 1.32, 0, 1) * 0.50 * bg_a)

    # Warm caustic light passing under the tile.
    caustic = blur_alpha(tile_mask.astype(np.float32), 22 * SS)
    caustic = np.roll(caustic, int(30 * SS), axis=0)
    caustic = np.roll(caustic, int(10 * SS), axis=1)
    caustic = np.clip(caustic * 0.55, 0, 1) * (1 - tile_mask.astype(np.float32))
    base_rgb, base_a = fill_color(base_rgb, base_a, srgb("#FFC566"), caustic * 0.35 * bg_a)

    # Clear amber glass tile.
    tile_rgb = clear_glass_tile(bg_light, tile_mask)
    base_rgb, base_a = composite_over(base_rgb, base_a, tile_rgb, tile_mask.astype(np.float32) * bg_a)

    comp = np.empty((N, N, 4), dtype=np.uint8)
    comp[..., :3] = (np.clip(base_rgb, 0, 1) * 255 + 0.5).astype(np.uint8)
    comp[..., 3] = (np.clip(base_a, 0, 1) * 255 + 0.5).astype(np.uint8)
    return Image.fromarray(comp, "RGBA").resize((SIZE, SIZE), Image.Resampling.LANCZOS)


def superellipse_path(cx: float, cy: float, half: float, n: float = EXPONENT, samples: int = 180) -> str:
    """SVG path data for a superellipse (the same continuous-corner family as the raster mark)."""
    pts = []
    for i in range(samples):
        angle = 2.0 * math.pi * i / samples
        c, s = math.cos(angle), math.sin(angle)
        x = cx + half * math.copysign(abs(c) ** (2.0 / n), c)
        y = cy + half * math.copysign(abs(s) ** (2.0 / n), s)
        pts.append(f"{x:.1f} {y:.1f}")
    return "M" + " L".join(pts) + " Z"


def svg_source() -> str:
    """Vector mirror of the translucent glass portal (used by the in-app LogoMark and docs)."""
    squircle = superellipse_path(512, 512, 512 - MARGIN)
    ring = superellipse_path(*RING_CENTER, RING_HALF) + " " + superellipse_path(*RING_CENTER, RING_HALF - RING_THICKNESS)
    cut = superellipse_path(*TILE_CENTER, TILE_HALF + CUT_GAP)
    tile = superellipse_path(*TILE_CENTER, TILE_HALF)
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <title>Nerf — Translucent Glass Portal</title>
  <defs>
    <linearGradient id="nerf-bg" x1="0.08" y1="0.04" x2="0.92" y2="0.96">
      <stop offset="0" stop-color="#33B4FF"/>
      <stop offset="0.5" stop-color="#0A5CFF"/>
      <stop offset="1" stop-color="#3B22DA"/>
    </linearGradient>
    <radialGradient id="orb-cyan" cx="0.5" cy="0.5" r="0.5">
      <stop offset="0" stop-color="#9FEBFF" stop-opacity="0.62"/>
      <stop offset="1" stop-color="#9FEBFF" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="orb-violet" cx="0.5" cy="0.5" r="0.5">
      <stop offset="0" stop-color="#C05CFF" stop-opacity="0.55"/>
      <stop offset="1" stop-color="#C05CFF" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="orb-warm" cx="0.5" cy="0.5" r="0.5">
      <stop offset="0" stop-color="#FFB65C" stop-opacity="0.40"/>
      <stop offset="1" stop-color="#FFB65C" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="glass-ring" x1="0.15" y1="0.1" x2="0.85" y2="0.95">
      <stop offset="0" stop-color="#FFFFFF" stop-opacity="0.40"/>
      <stop offset="0.45" stop-color="#FFFFFF" stop-opacity="0.20"/>
      <stop offset="1" stop-color="#FFFFFF" stop-opacity="0.07"/>
    </linearGradient>
    <linearGradient id="glass-rim" x1="0.1" y1="0.05" x2="0.9" y2="0.95">
      <stop offset="0" stop-color="#FFFFFF" stop-opacity="0.98"/>
      <stop offset="0.55" stop-color="#EAF4FF" stop-opacity="0.78"/>
      <stop offset="1" stop-color="#DCEBFF" stop-opacity="0.58"/>
    </linearGradient>
    <linearGradient id="glass-tile" x1="0.15" y1="0.1" x2="0.85" y2="0.95">
      <stop offset="0" stop-color="#FFD27A" stop-opacity="0.92"/>
      <stop offset="0.5" stop-color="#FF9A1A" stop-opacity="0.88"/>
      <stop offset="1" stop-color="#F05E00" stop-opacity="0.86"/>
    </linearGradient>
    <linearGradient id="glass-tile-rim" x1="0.1" y1="0.05" x2="0.9" y2="0.95">
      <stop offset="0" stop-color="#FFF9EF" stop-opacity="1"/>
      <stop offset="0.55" stop-color="#FFF0D2" stop-opacity="0.86"/>
      <stop offset="1" stop-color="#FFE6B8" stop-opacity="0.70"/>
    </linearGradient>
    <clipPath id="nerf-clip"><path d="{squircle}"/></clipPath>
    <mask id="nerf-ring-cut">
      <rect width="1024" height="1024" fill="white"/>
      <path d="{cut}" fill="black"/>
    </mask>
    <filter id="nerf-ring-shadow" x="-25%" y="-25%" width="150%" height="160%">
      <feDropShadow dx="4" dy="22" stdDeviation="22" flood-color="#030D3E" flood-opacity="0.48"/>
    </filter>
    <filter id="nerf-tile-shadow" x="-35%" y="-35%" width="170%" height="180%">
      <feDropShadow dx="11" dy="20" stdDeviation="16" flood-color="#051452" flood-opacity="0.46"/>
    </filter>
    <filter id="nerf-blur-soft" x="-30%" y="-30%" width="160%" height="160%">
      <feGaussianBlur stdDeviation="7"/>
    </filter>
    <filter id="nerf-blur-glow" x="-50%" y="-50%" width="200%" height="200%">
      <feGaussianBlur stdDeviation="46"/>
    </filter>
    <filter id="nerf-blur-glow-soft" x="-50%" y="-50%" width="200%" height="200%">
      <feGaussianBlur stdDeviation="28"/>
    </filter>
  </defs>

  <g clip-path="url(#nerf-clip)">
    <rect width="1024" height="1024" fill="url(#nerf-bg)"/>
    <circle cx="215" cy="230" r="430" fill="url(#orb-cyan)"/>
    <circle cx="840" cy="830" r="470" fill="url(#orb-violet)"/>
    <circle cx="700" cy="370" r="340" fill="url(#orb-warm)"/>
    <circle cx="150" cy="820" r="300" fill="#5B3BFF" fill-opacity="0.24"/>

    <!-- clear glass portal frame -->
    <g mask="url(#nerf-ring-cut)">
      <g filter="url(#nerf-ring-shadow)">
        <path d="{ring}" fill="url(#glass-ring)" fill-rule="evenodd"/>
        <path d="{ring}" fill="none" stroke="url(#glass-rim)" stroke-width="20" stroke-linejoin="round"/>
        <path d="{ring}" fill="none" stroke="#0B1E8E" stroke-opacity="0.16" stroke-width="18" transform="translate(6 8)"/>
      </g>
      <ellipse cx="336" cy="452" rx="52" ry="8" fill="#FFFFFF" fill-opacity="0.80" transform="rotate(-58 336 452)" filter="url(#nerf-blur-soft)"/>
      <ellipse cx="303" cy="500" rx="22" ry="5" fill="#FFFFFF" fill-opacity="0.55" transform="rotate(-58 303 500)" filter="url(#nerf-blur-soft)"/>
      <ellipse cx="700" cy="868" rx="62" ry="7" fill="#FFFFFF" fill-opacity="0.32" transform="rotate(-14 700 868)" filter="url(#nerf-blur-soft)"/>
    </g>

    <!-- warm light passing through the amber tile -->
    <path d="{superellipse_path(*TILE_CENTER, TILE_HALF + 6)}" fill="#FFAE38" fill-opacity="0.42" filter="url(#nerf-blur-glow)"/>
    <path d="{superellipse_path(TILE_CENTER[0] + 8, TILE_CENTER[1] + 26, TILE_HALF)}" fill="#FFC566" fill-opacity="0.26" filter="url(#nerf-blur-glow-soft)"/>

    <!-- translucent amber glass tile sliding out -->
    <g filter="url(#nerf-tile-shadow)">
      <path d="{tile}" fill="url(#glass-tile)"/>
      <path d="{tile}" fill="none" stroke="url(#glass-tile-rim)" stroke-width="18"/>
      <ellipse cx="622" cy="334" rx="58" ry="11" fill="#FFFFFF" fill-opacity="0.62" transform="rotate(-32 622 334)" filter="url(#nerf-blur-soft)"/>
      <ellipse cx="696" cy="318" rx="14" ry="7" fill="#FFFFFF" fill-opacity="0.50" transform="rotate(-32 696 318)" filter="url(#nerf-blur-soft)"/>
    </g>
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

    android_mark = ROOT / "android" / "app" / "src" / "main" / "res" / "drawable-nodpi"
    android_mark.mkdir(parents=True, exist_ok=True)
    icon.resize((256, 256), Image.Resampling.LANCZOS).save(android_mark / "ic_nerf_mark.png", "PNG", optimize=True)

    # Android legacy launcher icons at every density (the manifest points at @mipmap/ic_launcher).
    res = ROOT / "android" / "app" / "src" / "main" / "res"
    for density, px in {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}.items():
        folder = res / f"mipmap-{density}"
        folder.mkdir(parents=True, exist_ok=True)
        icon.resize((px, px), Image.Resampling.LANCZOS).save(folder / "ic_launcher.png", "PNG", optimize=True)

    print(f"wrote {master} ({master.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
