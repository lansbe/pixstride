#!/usr/bin/env python3
"""Expand or verify the timing-independent V4 benchmark catalog: 25,000 workloads disjoint from V3."""
import argparse
from collections import Counter
import json
from math import isqrt
from pathlib import Path

from benchmark_fixtures import ROOT, sha256
from benchmark_v2_catalog import ENCODER_WORK as V2_ENCODER_WORK
from benchmark_v3_catalog import workload as v3_workload

SUITE = 'pixstride-v4-25000'
CASE_COUNT = 25_000
SHARDS = 250
CATALOG = ROOT / 'benchmarks/cases-v4.json'
# V3 weights, plus nominal weights for the two output containers V3 does not request.
ENCODER_WORK = {**V2_ENCODER_WORK, 'gif': 6, 'tiff': 1}
MIMES = {'jpg': 'image/jpeg', 'png': 'image/png', 'webp': 'image/webp', 'avif': 'image/avif',
         'bmp': 'image/bmp', 'gif': 'image/gif', 'tiff': 'image/tiff'}
PIL_FORMATS = {'jpg': 'JPEG', 'png': 'PNG', 'webp': 'WEBP', 'avif': 'AVIF', 'bmp': 'BMP',
               'gif': 'GIF', 'tiff': 'TIFF'}
# V3 derives its pixel budgets from the output class. GIF is palette-quantized,
# so it takes the lossy class; TIFF takes the lossless class of PNG and BMP.
BUDGET_CLASS = {'gif': 'jpg', 'tiff': 'png'}
OUTPUTS = ('jpg', 'png', 'webp', 'avif', 'bmp', 'gif', 'tiff')
LOSSY = ('jpg', 'webp', 'avif')
LOSSLESS = ('png', 'bmp', 'tiff')
ALPHA = ('png', 'webp', 'avif')
BIG = ('jpg', 'png', 'bmp', 'tiff')
# Timed output ceilings: slow encoders stay small, as in V3. Raw 32-bit BMP and
# TIFF stay under the 64 MiB response ceiling.
PIXEL_BUDGET = {'avif': 400_000, 'gif': 400_000, 'webp': 1_600_000, 'bmp': 16_000_000,
                'tiff': 16_000_000, 'png': 16_000_000, 'jpg': 21_000_000}
DIMENSION_LIMIT = {'jpg': 65_500, 'webp': 16_383, 'avif': 8_192, 'gif': 65_535,
                   'png': 100_000, 'bmp': 100_000, 'tiff': 100_000}
# imgproxy 4.0.26 answers HTTP 500 to a gray PNG with alpha asked as BMP, unless the request
# also sets a background or a filter (reference preflight 47610553352). Pixstride serves all
# of them. Without such an option the kind takes TIFF, of the same class and budget.
UNSERVED = {('png-gray-alpha8', 'bmp'): 'tiff'}
SERVED_WITH = {'bg', 'background', 'bl', 'blur', 'sh', 'sharpen', 'pix', 'pixelate'}
# Prime units: every matrix source has the exact aspect ratio of its kind.
UNITS = (23, 59, 137, 347, 757)
# name, container, width units, height units, then frames / bit depth / EXIF orientation.
KINDS = (
    ('jpeg-444', 'jpg', 5, 4), ('jpeg-422', 'jpg', 3, 2), ('jpeg-420', 'jpg', 4, 3),
    ('jpeg-progressive', 'jpg', 2, 3), ('jpeg-gray', 'jpg', 3, 4), ('jpeg-cmyk', 'jpg', 5, 3),
    ('jpeg-icc', 'jpg', 1, 1), ('jpeg-restart', 'jpg', 2, 1),
    ('jpeg-exif-2', 'jpg', 4, 3, 1, 8, 2), ('jpeg-exif-3', 'jpg', 3, 2, 1, 8, 3),
    ('jpeg-exif-4', 'jpg', 5, 4, 1, 8, 4), ('jpeg-exif-5', 'jpg', 4, 3, 1, 8, 5),
    ('jpeg-exif-6', 'jpg', 3, 4, 1, 8, 6), ('jpeg-exif-7', 'jpg', 5, 2, 1, 8, 7),
    ('jpeg-exif-8', 'jpg', 2, 3, 1, 8, 8),
    ('png-rgb8', 'png', 5, 4), ('png-rgba8', 'png', 4, 5), ('png-rgb16', 'png', 3, 2, 1, 16),
    ('png-gray8', 'png', 2, 3), ('png-gray-alpha8', 'png', 5, 3), ('png-gray16', 'png', 4, 3, 1, 16),
    ('png-indexed', 'png', 1, 1), ('png-indexed-trns', 'png', 3, 4), ('png-interlaced', 'png', 3, 5),
    ('webp-lossy', 'webp', 3, 2), ('webp-lossy-alpha', 'webp', 4, 5), ('webp-lossless', 'webp', 5, 2),
    ('webp-lossless-alpha', 'webp', 1, 1), ('webp-animated', 'webp', 4, 3, 3),
    ('avif-420', 'avif', 5, 4), ('avif-444', 'avif', 3, 2), ('avif-alpha', 'avif', 3, 4),
    ('avif-gray-400', 'avif', 2, 3),
    ('gif-static', 'gif', 5, 4), ('gif-animated', 'gif', 3, 2, 3), ('gif-transparent', 'gif', 1, 2),
    ('tiff-uncompressed', 'tiff', 4, 3), ('tiff-deflate', 'tiff', 3, 2), ('tiff-lzw', 'tiff', 5, 3),
    ('tiff-tiled', 'tiff', 2, 1),
    ('bmp-rgb24', 'bmp', 3, 5), ('bmp-rgba32', 'bmp', 2, 1),
    ('svg-geometry', 'svg', 5, 4), ('svg-strokes', 'svg', 3, 2), ('svg-gradients', 'svg', 2, 1),
    ('svg-text', 'svg', 4, 3), ('svg-transforms', 'svg', 1, 1), ('svg-opacity-groups', 'svg', 3, 4),
)
FAMILIES = (
    'identity', 'fit-down', 'fit-enlarge', 'single-dimension', 'force-down', 'force-up',
    'fill-cardinal', 'fill-offset', 'fill-focus', 'fill-smart', 'fill-down', 'auto',
    'min-width', 'min-height', 'dpr-force', 'dpr-fill', 'zoom-uniform', 'zoom-anisotropic',
    'crop-cardinal', 'crop-offset', 'crop-focus', 'crop-smart', 'crop-fractional', 'crop-fill',
    'extend-cardinal', 'extend-offset', 'extend-aspect', 'extend-transparent',
    'padding-uniform', 'padding-asymmetric', 'background', 'rotate-only', 'flip-only',
    'rotate-flip-resize', 'rotate-crop', 'no-autorotate', 'blur-light', 'blur-heavy', 'sharpen',
    'pixelate', 'effects-stack', 'trim', 'jpeg-quality', 'webp-quality', 'avif-quality',
    'format-quality', 'metadata', 'long-chain-crop', 'long-chain-canvas', 'long-chain-dpr',
)
VARIANTS = 2
# Opaque eight-bit samples in a lossless container: a crop, turn, flip or
# re-encode to a lossless output must reproduce them exactly, as in V3.
EXACT_KINDS = {'png-rgb8', 'png-gray8', 'png-interlaced', 'tiff-uncompressed', 'tiff-deflate',
               'tiff-lzw', 'tiff-tiled', 'bmp-rgb24', 'tiny-png', 'tiny-bmp', 'tiny-tiff',
               'block-png', 'strip-png', 'strip-bmp', 'strip-tiff', 'huge-png-gray8',
               'huge-tiff-deflate'}
# Scalar option values. None is used by V3, except the two ends of the quality range.
QUALITIES = (58, 67, 72, 79, 83, 91)
QUALITY_LADDER = (1, 5, 12, 20, 30, 42, 55, 68, 78, 90, 99, 100)
FORMAT_QUALITIES = ((64, 52, 44), (89, 81, 66), (38, 73, 57), (92, 47, 71))
BLUR_LIGHT = ('0.3', '0.5', '0.7', '1.1')
BLUR_HEAVY = ('4', '6.5', '9', '14')
SHARPEN = ('0.4', '0.6', '1', '1.6', '2.4')
PIXELATE = (4, 6, 7, 11, 16, 24)
TRIM = (8, 12, 20, 35)
COLORS = ('0b3d2e', 'e63946', 'ffd166', '8338ec', '2a9d8f', 'fb8500', '14213d', 'fefae0')
CARDINAL = ('no', 'so', 'ea', 'we', 'ce')
DIAGONAL = ('noea', 'nowe', 'soea', 'sowe')
OFFSETS = ((3, 7), (12, 5), (0.05, 0.2), (0.25, 0.15), (1, 0), (0, 9))
EXTEND_OFFSETS = ((4, 11), (15, 6), (1, 23), (30, 2))
FOCUS = ((0.1, 0.2), (0.85, 0.4), (0.5, 0.9), (0.3, 0.65), (0.7, 0.05), (0.95, 0.95))
FRACTIONS = ((0.4, 0.6), (0.9, 0.35), (0.55, 0.8), (0.3, 0.45), (0.7, 0.95))
DPRS = (0.75, 1.25, 2.5, 4)
ZOOMS = (0.25, 0.75, 1.75, 2.25)
ZOOM_PAIRS = ((0.5, 2), (2.5, 1), (0.75, 1.25), (4, 0.5), (1.25, 0.25), (0.25, 3))
PADS = ((1, 4, 9, 2), (7, 3, 5, 11), (13, 0, 6, 21), (4, 17, 2, 8))
UNIFORM_PADS = (6, 14, 25, 40)
# With every pixel ratio below these give an even integer, whichever way a server rounds.
DPR_PADS = (8, 16, 24, 40)
ANGLES = (90, 180, 270)
FLIPS = ('1:1', '1:0', '0:1')
# Sources of 1 to 16 pixels. V3 already owns the 1x1 PNG.
TINY_SHAPES = ((1, 1), (2, 1), (1, 3), (3, 2), (4, 4), (5, 7), (8, 8), (9, 8), (13, 11), (16, 16))
TINY_FORMATS = ('png', 'jpg', 'webp', 'gif', 'bmp', 'tiff')
# One pixel either side of the 8, 16 and 64 pixel coding blocks.
BLOCK_EDGES = (8, 16, 24, 48, 64, 128, 192, 512, 1024)
BLOCK_FORMATS = ('jpg', 'webp', 'avif', 'png')
STRIPS = (
    ('png', (1, 509), (509, 1), (3, 8191), (8191, 3), (1, 99991), (99991, 1), (2, 65521), (65521, 2)),
    ('jpg', (1, 509), (509, 1), (2, 4099), (4099, 2), (4, 65497), (65497, 4)),
    ('webp', (1, 509), (509, 1), (2, 16381), (16381, 2), (3, 4099), (4099, 3)),
    ('gif', (1, 4099), (4099, 1), (3, 32003), (32003, 3)),
    ('tiff', (1, 8191), (8191, 1), (2, 32003), (32003, 2)),
    ('bmp', (1, 4099), (4099, 1), (3, 16381), (16381, 3)),
    ('avif', (16, 4099), (4099, 16), (17, 8191), (8191, 17)),
    ('svg', (4, 8191), (8191, 4), (2, 16381), (16381, 2)),
)
# At most 50,000,000 source pixels, the V3 admission limit.
HUGE = (('huge-jpeg-420', 'jpg', (7071, 7069)), ('huge-jpeg-444', 'jpg', (12497, 4000)),
        ('huge-jpeg-gray', 'jpg', (4999, 9998)), ('huge-png-gray8', 'png', (6007, 5003)),
        ('huge-webp-lossy', 'webp', (5407, 3701)), ('huge-tiff-deflate', 'tiff', (4507, 3511)))
# Matrix sources whose first frame is enlarged beyond 4K (8,294,400 pixels). Each stays inside
# Pixstride's resize admission (source rows x target width <= 16,000,000) for all ten requests.
LARGE_SOURCES = (('jpeg-420', 5), ('png-rgb8', 4), ('webp-lossy', 5), ('tiff-lzw', 5),
                 ('avif-420', 4), ('svg-geometry', 3), ('gif-static', 4), ('bmp-rgb24', 4))
# A vector is rendered at one uniform scale before the other axis is resampled:
# keep that render inside the 32,767 pixel surface of the usual SVG renderers.
SVG_SURFACE = 32_767


def fixture(kind, fmt, dimensions, scale, frames=1, depth=8, orientation=1):
    width, height = dimensions
    return dict(name=f'v4-{kind}-{width}x{height}.{fmt}', kind=kind, format=fmt,
                dimensions=[width, height], scale=scale, frames=frames,
                bit_depth=depth, orientation=orientation)


def fixture_specs():
    specs = [fixture(kind, fmt, (a * unit, b * unit), scale, *extra)
             for scale, unit in enumerate(UNITS, 1) for kind, fmt, a, b, *extra in KINDS]
    specs += [fixture('tiny-' + fmt, fmt, (1, 2) if (fmt, shape) == ('png', (1, 1)) else shape, 0)
              for fmt in TINY_FORMATS for shape in TINY_SHAPES]
    specs += [fixture('block-' + fmt, fmt, shape, 0) for fmt in BLOCK_FORMATS
              for edge in BLOCK_EDGES for shape in ((edge + 1, edge - 1), (edge - 1, edge))]
    specs += [fixture('strip-' + fmt, fmt, shape, 0) for fmt, *shapes in STRIPS for shape in shapes]
    return specs + [fixture(kind, fmt, shape, 0) for kind, fmt, shape in HUGE]


def oriented(spec):
    """Dimensions after the default EXIF rotation."""
    width, height = spec['dimensions']
    return (height, width) if spec['orientation'] >= 5 else (width, height)


def fits(fmt, width, height):
    return (max(width, height) <= DIMENSION_LIMIT[fmt] and width * height <= PIXEL_BUDGET[fmt]
            and (fmt != 'avif' or min(width, height) >= 16))


def workload(spec, key, category, family, variant, ops, fmt, size, passes, *, exact=False, filtered=False):
    w, h = size
    sw, sh = spec['dimensions']
    # V3 computes the budget; only containers it never requested are mapped to a V3 class.
    quality = v3_workload(spec, key, family, variant, ops, BUDGET_CLASS.get(fmt, fmt), size, passes,
                          exact=exact, filtered=filtered)['quality']
    return dict(id=key, label=f'{family}, {spec["kind"]} {sw}×{sh} → {w}×{h} {fmt}, variant {variant}',
                category=category, family=family, variant=variant, input_kind=spec['kind'],
                scale=spec['scale'], source=spec['name'], source_dimensions=[sw, sh],
                options='/'.join(ops), format=fmt, dimensions=[w, h], pipeline_passes=passes,
                work_units=sw*sh + w*h*(passes + ENCODER_WORK[fmt]), quality=quality)


def matrix_workload(spec, family, v, ki, fi):
    s, kind = spec['scale'], spec['kind']
    unit = UNITS[s - 1]
    sw, sh = oriented(spec)
    a, b = sw // unit, sh // unit
    m = ki + fi + s + v
    fmt = OUTPUTS[m % len(OUTPUTS)]
    if family in ('jpeg-quality', 'webp-quality', 'avif-quality'):
        fmt = {'jpeg-quality': 'jpg', 'webp-quality': 'webp', 'avif-quality': 'avif'}[family]
    elif family == 'format-quality':
        fmt = LOSSY[m % 3]
    elif family == 'extend-transparent':
        fmt = ALPHA[m % 3]
    elif family in ('crop-cardinal', 'rotate-only', 'flip-only', 'rotate-crop'):
        fmt = LOSSLESS[m % 3]
    allowed = {'extend-transparent': ALPHA, 'crop-cardinal': LOSSLESS, 'rotate-only': LOSSLESS,
               'flip-only': LOSSLESS, 'rotate-crop': LOSSLESS}.get(family, OUTPUTS)
    budget = min(PIXEL_BUDGET[fmt], 1_600_000)

    def pick(table, salt=0):
        return table[(ki + 2*s + 3*v + fi + salt) % len(table)]

    def span(low, high, salt=0):
        high = max(low, high)
        return low + (high - low) * ((3*ki + 5*fi + 7*s + 11*v + salt) % 17) // 16

    def bounded(width, height, limit=None, floor=16):
        limit = limit or budget
        if width * height > limit:
            ratio = isqrt(limit * 1_000_000 // (width * height))
            width, height = max(floor, width * ratio // 1000), max(floor, height * ratio // 1000)
        return width, height

    def free(width=sw, height=sh):
        """A literal anisotropic size inside the frame."""
        return bounded(span(max(16, width // 6), max(17, width * 4 // 5), 1),
                       span(max(16, height // 6), max(17, height * 4 // 5), 2))

    def card(salt=0, width=sw, height=sh):
        """The opposite orientation of the frame, so that fill crops and fit leaves a margin."""
        n = min(span(16, max(17, min(width, height) * 9 // 10), salt), isqrt(budget * 2 // 3) - 1)
        return (n, n + n // 2 + 1) if width >= height else (n + n // 2 + 1, n)

    def enlarge(width, height):
        return ':1' if width > sw or height > sh else ''

    def window(width=sw, height=sh, salt=0):
        """A crop rectangle inside the frame."""
        return bounded(span(max(1, width // 3), max(1, width * 7 // 8), 1 + salt),
                       span(max(1, height // 3), max(1, height * 7 // 8), 2 + salt), floor=1)

    k_min = -(-16 // min(a, b))
    k_down = min(isqrt(budget // (a * b)), span(k_min, unit - 1))
    color, cardinal, diagonal = pick(COLORS), pick(CARDINAL, 1), pick(DIAGONAL, 2)
    light, sharp = pick(BLUR_LIGHT, 3), pick(SHARPEN, 4)
    ops, passes, filtered, exact, suffix = [], 2, False, False, True
    # The second variant spells options with their long names; `other` alternates the remaining aliases.
    other = (ki + s) % 2 == 1
    if family == 'identity':
        w, h, passes = sw, sh, 1
        fitting = [f for f in OUTPUTS if fits(f, w, h)]
        fmt = fitting[m % len(fitting)]
        exact = fmt in LOSSLESS and kind in EXACT_KINDS
    elif family in ('fit-down', 'single-dimension', 'sharpen', 'format-quality', 'metadata', 'padding-asymmetric'):
        w, h = a * k_down, b * k_down
        fit = f'rs:fit:{w}:{h + k_down // 2 + 1}' if (v + ki) % 2 == 0 else f'rs:fit:{w + k_down // 3 + 1}:{h}'
        if family == 'fit-down':
            ops = [fit] if v == 0 else ['resize' + fit[2:]]
        elif family == 'single-dimension':
            ops = [f'w:{w}' if (ki + s) % 2 == 0 else f'h:{h}'] if v == 0 else [
                f'width:{w}' if (ki + s) % 2 else f'height:{h}']
        elif family == 'sharpen':
            ops, passes, filtered = [fit, ('sh:' if v == 0 else 'sharpen:') + sharp], 4, True
        elif family == 'format-quality':
            jpeg, webp, avif = pick(FORMAT_QUALITIES)
            ops, suffix = [fit, f'{("fq", "format_quality")[v]}:jpg:{jpeg}:webp:{webp}:avif:{avif}'], v == 1
        elif family == 'metadata':
            if v == 0:
                ops = ['sm:0', 'kcr:1' if other else 'scp:0', fit]
            else:
                ops = ['strip_metadata:0', 'strip_color_profile:0' if other else 'keep_copyright:1', fit]
        else:
            top, right, bottom, left = pick(PADS)
            if v == 0:
                ops, w, h = [fit, f'pd:{top}:{right}:{bottom}:{left}', 'bg:' + color], w + right + left, h + top + bottom
            else:
                ops, w, h = [fit, f'pd:{top + 1}:{left + 2}', 'bg:' + color], w + 2*left + 4, h + 2*top + 2
            passes = 4
    elif family in ('fit-enlarge', 'force-up'):
        most = (2*unit, 3*unit // 2, unit + unit // 8)[max(0, s - 3)]
        if family == 'fit-enlarge':
            if isqrt(PIXEL_BUDGET[fmt] // (a * b)) <= unit:
                fmt = BIG[m % 4]
            k = min(isqrt(PIXEL_BUDGET[fmt] // (a * b)), span(unit + 1, most))
            w, h = a * k, b * k
            ops = [f'rs:fit:{w}:{h + k // 2 + 1}', 'el:1'] if v == 0 else [f'rs:fit:{w + k // 3 + 1}:{h}:1']
        else:
            w, h = span(sw + sw // 16, a * most, 1), span(sh + sh // 16 + 1, b * most, 2)
            if not fits(fmt, w, h):
                fmt = BIG[m % 4]
            ops = [f'rs:force:{w}:{h}:1'] if v == 0 else [f'rs:force:{w}:{h}', 'enlarge:1']
    elif family == 'force-down':
        w, h = free()
        ops = [f'rs:force:{w}:{h}'] if v == 0 else [
            'resizing_type:force' if other else 'rt:force', f'size:{w}:{h}' if other else f's:{w}:{h}']
    elif family in ('fill-cardinal', 'fill-offset', 'fill-focus', 'fill-smart'):
        w, h = card()
        x, y = pick(OFFSETS, 5) if family == 'fill-offset' else pick(FOCUS, 5)
        gravity = {'fill-cardinal': cardinal, 'fill-offset': f'{diagonal}:{x:g}:{y:g}',
                   'fill-focus': f'fp:{x:g}:{y:g}', 'fill-smart': 'sm'}[family]
        ops = [f'rs:fill:{w}:{h}{enlarge(w, h)}', ('g:' if v == 0 else 'gravity:') + gravity]
        passes = 5 if family == 'fill-smart' else 3
    elif family == 'fill-down':
        passes = 3
        short = span(max(1, sh // 4), max(2, sh * 3 // 4), 3)
        if v == 1 and spec['format'] != 'svg' and sw * short <= budget:
            # Twice the source width without enlargement: the result keeps the requested ratio.
            w, h = sw, short
            ops = [f'rs:fill-down:{2*sw}:{2*short}', 'g:' + cardinal]
        else:
            most = min((min(sw, sh) - 1) * 2 // 3, isqrt(budget * 2 // 3) - 1)
            n = span(min(16, most), most, 5 * v)
            w, h = (n, n + n // 2) if sw >= sh else (n + n // 2, n)
            ops = [f'rs:fill-down:{w}:{h}', 'g:' + cardinal]
    elif family == 'auto':
        if v == 0:
            # Same orientation as the source: imgproxy fills.
            n = min(span(16, max(17, min(sw, sh) * 4 // 5)), isqrt(budget // 2) - 1)
            w, h = (2*n + 1, n) if sw >= sh else (n, 2*n + 1)
            ops, passes = [f'rs:auto:{w}:{h}{enlarge(w, h)}', 'g:' + cardinal], 3
        else:
            # Opposite orientation: imgproxy fits.
            w, h = a * k_down, b * k_down
            ops = [f'rs:auto:{w}:{w + k_down + 1}' if sw >= sh else f'rs:auto:{h + k_down + 1}:{h}']
    elif family in ('min-width', 'min-height'):
        k = min(k_down, max(k_min, (unit - 1) * 2 // 3))
        w, h, passes = a * k, b * k, 3
        if family == 'min-width':
            least = min(sw, w + max(1, w // 2))
            if v == 0:
                ops = [f'rs:fit:{w}:{h}', f'mw:{least}']
            else:
                ops, w = [f'h:{h}', f'min-width:{least}'], least
        else:
            least = min(sh, h + max(1, h // 2))
            if v == 0:
                ops = [f'rs:fit:{w}:{h}', f'mh:{least}']
            else:
                ops, h = [f'w:{w}', f'min-height:{least}'], least
    elif family in ('dpr-force', 'zoom-uniform', 'zoom-anisotropic'):
        # Multiples of four give literal output sizes at every fractional factor.
        low, wide, tall = (16, 160, 120) if family == 'dpr-force' else (64, 256, 192)
        rw = span(low, min(wide, max(low, sw // 2)), 1) // 4 * 4
        rh = span(low, min(tall, max(low, sh // 2)), 2) // 4 * 4 + 4*v
        size = f'rs:force:{rw}:{rh}:1'
        if family == 'dpr-force':
            dpr = pick(DPRS)
            ops, w, h = [size, f'dpr:{dpr:g}'], int(rw * dpr), int(rh * dpr)
        elif family == 'zoom-uniform':
            zoom = pick(ZOOMS)
            ops, w, h = [size, f'{("z", "zoom")[v]}:{zoom:g}'], int(rw * zoom), int(rh * zoom)
        else:
            zx, zy = pick(ZOOM_PAIRS)
            ops, w, h = [f'{("z", "zoom")[v]}:{zx:g}:{zy:g}', size], int(rw * zx), int(rh * zy)
    elif family in ('dpr-fill', 'long-chain-dpr'):
        n = span(16, min(120, max(16, min(sw, sh) // 2))) // 8 * 8
        rw, rh = (n, n * 3 // 2) if sw >= sh else (n * 3 // 2, n)
        dpr = pick(DPRS)
        w, h = int(rw * dpr), int(rh * dpr)
        if family == 'dpr-fill':
            ops, passes = [f'rs:fill:{rw}:{rh}:1', f'dpr:{dpr:g}', 'g:' + cardinal], 3
        else:
            x, y = pick(FOCUS, 5)
            pad = pick(DPR_PADS, 6)
            ops = [f'rs:fill:{rw}:{rh}:1', f'g:fp:{x:g}:{y:g}', f'dpr:{dpr:g}', 'fl:1:1', 'bl:' + light,
                   f'pd:{pad}', 'bg:' + color, 'sm:0']
            w, h, passes, filtered = w + 2*int(pad * dpr), h + 2*int(pad * dpr), 8, True
    elif family in ('crop-cardinal', 'crop-offset', 'crop-focus', 'crop-smart'):
        w, h = window()
        x, y = pick(OFFSETS, 5) if family == 'crop-offset' else pick(FOCUS, 5)
        gravity = {'crop-cardinal': cardinal, 'crop-offset': f'{diagonal}:{x:g}:{y:g}',
                   'crop-focus': f'fp:{x:g}:{y:g}', 'crop-smart': 'sm'}[family]
        ops = [('c:' if v == 0 else 'crop:') + f'{w}:{h}:{gravity}']
        exact = family == 'crop-cardinal' and kind in EXACT_KINDS
        passes = 5 if family == 'crop-smart' else 2
    elif family == 'crop-fractional':
        w, h = free()
        x, y = pick(FRACTIONS)
        ops, passes = [f'c:{x:g}:{y:g}:{cardinal}', f'rs:force:{w}:{h}:1'], 3
    elif family == 'crop-fill':
        cw, ch = window(salt=3)
        w, h = card(0, cw, ch)
        ops, passes = [f'c:{cw}:{ch}:{diagonal}', f'rs:fill:{w}:{h}:1', 'g:' + cardinal], 4
    elif family in ('extend-cardinal', 'extend-offset', 'extend-transparent', 'long-chain-canvas'):
        w, h = card(4)
        passes = 4
        if family == 'extend-cardinal':
            ops = [f'rs:fit:{w}:{h}', ('ex:1:', 'extend:1:')[v] + pick(CARDINAL[:4], 1), 'bg:' + color] + ['el:1'] * v
        elif family == 'extend-offset':
            x, y = pick(EXTEND_OFFSETS, 5)
            ops = [f'rs:fit:{w}:{h}', f'ex:1:{diagonal}:{x}:{y}', 'bg:' + color]
        elif family == 'extend-transparent':
            ops = [f'rs:fit:{w}:{h}', 'ex:1'] if v == 0 else [f'rs:fit:{w}:{h}:0:1:{pick(CARDINAL[:4], 1)}']
        else:
            top, right = pick(PADS)[:2]
            ops = [f'rs:fit:{w}:{h}', 'el:1', 'ex:1:' + pick(CARDINAL[:4], 1), 'rot:180', 'sh:' + sharp,
                   f'pix:{pick(PIXELATE, 6)}', f'pd:{top + 2}:{right + 3}', 'bg:' + color]
            w, h, passes, filtered = w + 2*right + 6, h + 2*top + 4, 9, True
    elif family == 'extend-aspect':
        passes = 4
        long = max(sw, sh)
        if v == 1 and spec['format'] != 'svg' and long * long <= budget:
            # A box of twice the source without enlargement: the source is padded to a square.
            w = h = long
            ops = [f'rs:fit:{2*long}:{2*long}', 'extend_aspect_ratio:1', 'bg:' + color]
        else:
            w, h = a * k_down, b * k_down
            if (ki + s) % 2:
                w += span(1, max(2, k_down), 3)
            else:
                h += span(1, max(2, k_down), 3)
            ops = [f'rs:fit:{w}:{h}', ('extend_ar' if other else 'exar') + ':1:' + cardinal, 'bg:' + color]
    elif family in ('padding-uniform', 'background', 'blur-light', 'pixelate', 'effects-stack', 'trim'):
        w, h = free()
        size = f'rs:force:{w}:{h}'
        if family == 'padding-uniform':
            pad = pick(UNIFORM_PADS)
            ops = [size, ('pd:' if v == 0 else 'padding:') + str(pad), 'bg:' + color]
            w, h, passes = w + 2*pad, h + 2*pad, 4
        elif family == 'background':
            red, green, blue = bytes.fromhex(color)
            ops, passes = [size, 'bg:' + color if v == 0 else f'background:{red}:{green}:{blue}'], 3
        elif family == 'blur-light':
            ops, passes, filtered = [size, 'bl:' + light], 4, True
        elif family == 'pixelate':
            ops, passes, filtered = [size, f'{("pix", "pixelate")[v]}:{pick(PIXELATE)}'], 4, True
        elif family == 'effects-stack':
            ops, passes, filtered = [size, 'bl:' + light, 'sh:' + sharp, f'pix:{pick(PIXELATE, 6)}'], 8, True
        else:
            # The forced size keeps the response dimensions independent of the detected box.
            trim = f't:{pick(TRIM)}' if v == 0 else f'trim:{pick(TRIM)}::1:1'
            ops, passes = [trim, size + ':1'], 4
    elif family == 'blur-heavy':
        passes, filtered = 4, True
        if v == 1 and fits(fmt, sw, sh) and sw * sh <= budget:
            w, h, ops = sw, sh, ['blur:' + pick(BLUR_HEAVY)]
        else:
            w, h = free()
            ops = [f'rs:force:{w}:{h}', 'bl:' + pick(BLUR_HEAVY)]
    elif family in ('rotate-only', 'flip-only', 'rotate-flip-resize', 'rotate-crop'):
        angle, flip = ANGLES[(ki + s + v) % 3], FLIPS[(ki + s + v) % 3]
        fw, fh = (sh, sw) if family != 'flip-only' and angle != 180 else (sw, sh)
        exact = family != 'rotate-flip-resize' and kind in EXACT_KINDS
        if family == 'rotate-only':
            w, h, ops = fw, fh, [f'rot:{angle}']
        elif family == 'flip-only':
            w, h, ops = fw, fh, ['fl:' + flip]
        elif family == 'rotate-crop':
            w, h = window(fw, fh)
            ops, passes = [f'rot:{angle}', f'c:{w}:{h}:{cardinal}'], 3
        else:
            w, h = free(fw, fh)
            ops = [f'rot:{angle}', 'fl:' + flip, f'rs:force:{w}:{h}'] if v == 0 else [
                f'rotate:{angle}', 'flip:' + flip, f'resize:force:{w}:{h}']
            passes = 4
    elif family == 'no-autorotate':
        tw, th = spec['dimensions']
        if v == 0:
            w, h = tw // unit * k_down, th // unit * k_down
            ops = ['ar:0', f'rs:fit:{w}:{h + k_down // 2 + 1}']
        else:
            w, h = free(tw, th)
            ops = ['auto_rotate:false', f'rs:force:{w}:{h}']
    elif family.endswith('-quality'):
        # One geometry for each source isolates the quality setting.
        w, h = min(512, max(24, sw * 2 // 5)), min(384, max(24, sh * 2 // 5))
        quality = QUALITY_LADDER[(ki + 2*(s - 1) + v) % len(QUALITY_LADDER)]
        ops, suffix = [f'rs:force:{w}:{h}{enlarge(w, h)}', f'{("q", "quality")[v]}:{quality}'], False
    elif family == 'long-chain-crop':
        w, h = card(7)
        x, y = pick(FRACTIONS)
        top, right, bottom, left = pick(PADS, 1)
        ops = [f'c:{x:g}:{y:g}:{diagonal}', f'rs:fill:{w}:{h}:1', 'g:' + cardinal,
               f'rot:{ANGLES[(ki + s + v) % 3]}', 'fl:' + FLIPS[(ki + v) % 3], 'bl:' + light,
               f'pd:{top + 3}:{right + 1}:{bottom + 2}:{left + 5}', 'bg:' + color]
        w, h, passes, filtered = w + right + left + 6, h + top + bottom + 5, 9, True
    else:
        raise ValueError('Unknown V4 family ' + family)
    if fmt not in allowed or not fits(fmt, w, h):
        fitting = [f for f in allowed if fits(f, w, h)]
        fmt = fitting[m % len(fitting)]
    if not SERVED_WITH.intersection(op.split(':')[0] for op in ops):
        fmt = UNSERVED.get((kind, fmt), fmt)
    if suffix and fmt in LOSSY:
        ops.append(f'q:{QUALITIES[(m + fi) % len(QUALITIES)]}')
    key = f'v4-s{s}-{kind}-{family}-{v + 1}'
    return workload(spec, key, 'matrix', family, v + 1, ops, fmt, (w, h), passes, exact=exact, filtered=filtered)


def edge_workloads(specs):
    """One thousand boundary requests: tiny, block-aligned, strip, pixel-limit and beyond-4K."""
    by_kind = {}
    for spec in specs:
        by_kind.setdefault(spec['kind'], []).append(spec)
    cases = []

    def add(category, spec, family, ops, fmt, size, passes, n, **flags):
        if category != 'large-output' and not fits(fmt, *size):
            fitting = [f for f in (LOSSLESS if 'exact' in flags else OUTPUTS) if fits(f, *size)]
            fmt = fitting[n % len(fitting)]
        if fmt in LOSSY and not any(op.startswith('q:') for op in ops):
            ops = ops + [f'q:{QUALITIES[n % len(QUALITIES)]}']
        if flags.get('exact'):
            flags['exact'] = fmt in LOSSLESS and spec['kind'] in EXACT_KINDS
        w, h = spec['dimensions']
        key = f'v4-{spec["kind"]}-{w}x{h}-{family}' if spec['scale'] == 0 else f'v4-s{spec["scale"]}-{spec["kind"]}-{family}'
        cases.append(workload(spec, key, category, family, 1, ops, fmt, size, passes,
                              exact=bool(flags.get('exact')), filtered=flags.get('filtered', False)))

    n = 0
    for fmt in TINY_FORMATS:
        for spec in by_kind['tiny-' + fmt]:
            w, h = spec['dimensions']
            n += 1
            add('tiny', spec, 'tiny-identity', [], OUTPUTS[n % 7], (w, h), 1, n, exact=True)
            add('tiny', spec, 'tiny-enlarge', [f'rs:force:{24*w}:{24*h + 1}:1'], OUTPUTS[(n + 2) % 7],
                (24*w, 24*h + 1), 2, n)
            add('tiny', spec, 'tiny-turn', [f'rot:{(90, 270)[n % 2]}'], LOSSLESS[n % 3], (h, w), 2, n, exact=True)
            add('tiny', spec, 'tiny-canvas', ['rs:fit:40:36', 'ex:1:' + CARDINAL[n % 4], 'bg:' + COLORS[n % 8]],
                OUTPUTS[(n + 4) % 7], (40, 36), 4, n)
            add('tiny', spec, 'tiny-fill', ['rs:fill:20:28:1', 'g:' + DIAGONAL[n % 4], 'sh:' + SHARPEN[n % 5]],
                OUTPUTS[(n + 5) % 7], (20, 28), 5, n, filtered=True)
    for fmt in BLOCK_FORMATS:
        for spec in by_kind['block-' + fmt]:
            w, h = spec['dimensions']
            n += 1
            modern = next(f for f in ('avif', 'webp', 'png') if f != fmt and fits(f, w, h))
            add('block-boundary', spec, 'block-reencode-jpeg', [f'q:{QUALITY_LADDER[n % 12]}'], 'jpg', (w, h), 1, n)
            add('block-boundary', spec, 'block-reencode-modern', [], modern, (w, h), 1, n)
            add('block-boundary', spec, 'block-grow', [f'rs:force:{w + 1}:{h + 1}:1'], OUTPUTS[n % 7],
                (w + 1, h + 1), 2, n)
            add('block-boundary', spec, 'block-shave', [f'c:{w - 1}:{h - 1}:{DIAGONAL[n % 4]}'], LOSSLESS[n % 3],
                (w - 1, h - 1), 2, n, exact=True)
            add('block-boundary', spec, 'block-turn', [f'rot:{(270, 90)[n % 2]}'], LOSSLESS[(n + 1) % 3],
                (h, w), 2, n, exact=True)
    for fmt, *_ in STRIPS:
        for spec in by_kind['strip-' + fmt]:
            w, h = spec['dimensions']
            n += 1
            wide = w > h
            long, short = max(w, h), min(w, h)
            shape = lambda major, minor: (major, minor) if wide else (minor, major)
            add('extreme-aspect', spec, 'strip-mirror', ['fl:1:1'], LOSSLESS[n % 3], (w, h), 2, n, exact=True)
            add('extreme-aspect', spec, 'strip-turn', [f'rot:{(90, 270)[n % 2]}'], LOSSLESS[(n + 1) % 3],
                (h, w), 2, n, exact=True)
            size = shape(max(1, long // 7), short)
            add('extreme-aspect', spec, 'strip-shorten', ['rs:force:%d:%d' % size], OUTPUTS[n % 7], size, 2, n)
            size = shape(long // 3, short)
            add('extreme-aspect', spec, 'strip-window', ['c:%d:%d:%s' % (*size, CARDINAL[n % 5])],
                LOSSLESS[(n + 2) % 3], size, 2, n, exact=True)
            size = shape(min(long, 2048) // 2, short * (8 if fmt != 'svg' else SVG_SURFACE // long))
            add('extreme-aspect', spec, 'strip-thicken', ['rs:force:%d:%d:1' % size], OUTPUTS[(n + 3) % 7], size, 2, n)
    for kind, *_ in HUGE:
        spec = by_kind[kind][0]
        n += 1
        color = COLORS[n % 8]
        for family, ops, fmt, size, passes, flags in (
                ('huge-thumbnail', ['rs:force:320:319'], 'png', (320, 319), 2, {}),
                ('huge-fill-smart', ['rs:fill:400:300', 'g:sm'], 'jpg', (400, 300), 5, {}),
                ('huge-fill', ['rs:fill:640:360', 'g:' + CARDINAL[n % 4]], 'webp', (640, 360), 3, {}),
                ('huge-window', ['c:512:384:' + CARDINAL[(n + 1) % 4]], 'bmp', (512, 384), 2, {'exact': True}),
                ('huge-turn', ['rot:270', 'rs:force:300:400'], 'jpg', (300, 400), 3, {}),
                ('huge-avif', ['rs:force:384:256'], 'avif', (384, 256), 2, {}),
                ('huge-gif', ['rs:force:256:192'], 'gif', (256, 192), 2, {}),
                ('huge-canvas', ['rs:fit:500:500', 'ex:1:' + CARDINAL[n % 4], 'bg:' + color], 'tiff', (500, 500), 4, {}),
                ('huge-blur', ['rs:force:480:360', 'bl:' + BLUR_LIGHT[n % 4]], 'jpg', (480, 360), 4, {'filtered': True}),
                ('huge-sharpen-pad', ['rs:force:360:480', 'sh:' + SHARPEN[n % 5], 'pd:5', 'bg:' + color], 'png',
                 (370, 490), 6, {'filtered': True})):
            add('pixel-limit', spec, family, ops, fmt, size, passes, n, **flags)
    matrix = {(spec['kind'], spec['scale']): spec for spec in specs if spec['scale']}
    for kind, scale in LARGE_SOURCES:
        spec = matrix[kind, scale]
        n += 1
        color = COLORS[n % 8]
        # A vector is drawn at one scale, then its other axis is resampled. Stretched to 16:9 at
        # these two sizes, that resample leaves Pixstride's resize admission (HTTP 422, reference
        # preflight 47610553352; imgproxy serves it). A vector fills them instead: drawn, then cut.
        wide, cut = ('fill', 3) if spec['format'] == 'svg' else ('force', 2)
        for family, ops, fmt, size, passes, flags in (
                ('large-5k-jpeg', [f'rs:{wide}:5120:2880:1'], 'jpg', (5120, 2880), cut, {}),
                ('large-5k-portrait-png', ['rs:force:2880:5120:1'], 'png', (2880, 5120), 2, {}),
                ('large-fill-bmp', ['rs:fill:4096:3072:1', 'g:' + CARDINAL[n % 5]], 'bmp', (4096, 3072), 3, {}),
                ('large-6k-jpeg', [f'rs:{wide}:6016:3384:1'], 'jpg', (6016, 3384), cut, {}),
                ('large-fill-tiff', ['rs:fill:4500:3000:1', 'g:' + DIAGONAL[n % 4]], 'tiff', (4500, 3000), 3, {}),
                ('large-blur-jpeg', ['rs:force:4096:2304:1', 'bl:' + BLUR_LIGHT[n % 4]], 'jpg', (4096, 2304), 4,
                 {'filtered': True}),
                ('large-sharpen-png', ['rs:force:4096:2304:1', 'sh:' + SHARPEN[n % 5]], 'png', (4096, 2304), 4,
                 {'filtered': True}),
                ('large-canvas-jpeg', ['rs:fit:5000:3000:1', 'ex:1:' + CARDINAL[n % 4], 'bg:' + color], 'jpg',
                 (5000, 3000), 4, {}),
                ('large-turn-bmp', ['rs:force:2700:4800:1', 'rot:90'], 'bmp', (2700, 4800), 3, {}),
                ('large-webp', ['rs:force:1536:1024:1', 'dpr:2.5'], 'webp', (3840, 2560), 2, {})):
            add('large-output', spec, family, ops, fmt, size, passes, n, **flags)
    return cases


def catalog():
    specs = fixture_specs()
    matrix = len(UNITS) * len(KINDS)
    cases = [matrix_workload(spec, family, v, i % len(KINDS), j)
             for i, spec in enumerate(specs[:matrix]) for j, family in enumerate(FAMILIES)
             for v in range(VARIANTS)]
    cases += edge_workloads(specs)
    requests = {(case['source'], case['options'], case['format']) for case in cases}
    if len(cases) != CASE_COUNT or len(requests) != CASE_COUNT or len({case['id'] for case in cases}) != CASE_COUNT:
        raise ValueError('V4 requires exactly 25,000 distinct identifiers and requests')
    cases.sort(key=lambda case: (case['work_units'], case['id']))
    for rank, case in enumerate(cases, 1):
        case.update(rank=rank, tier=(rank-1)//2500 + 1)
    return cases


SMOKE_IDS = ('v4-tiny-jpg-1x1-tiny-identity', 'v4-block-avif-65x63-block-shave',
             'v4-strip-png-99991x1-strip-turn', 'v4-s1-png-rgb16-fit-enlarge-1',
             'v4-s2-jpeg-exif-6-no-autorotate-1', 'v4-s3-gif-animated-fill-down-2',
             'v4-s3-svg-text-extend-aspect-1', 'v4-s4-jpeg-cmyk-avif-quality-2',
             'v4-s4-webp-lossless-alpha-trim-2', 'v4-s5-tiff-tiled-long-chain-crop-1',
             'v4-huge-jpeg-420-7071x7069-huge-fill-smart', 'v4-s4-png-rgb8-large-6k-jpeg')


def smoke_cases(cases):
    by_id = {case['id']: case for case in cases}
    return [by_id[key] for key in SMOKE_IDS]


def select_shard(cases, index):
    if type(index) is not int or not 0 <= index < SHARDS or len(cases) != CASE_COUNT:
        raise ValueError('V4 requires the complete catalog and a shard index from 0 through 249')
    return cases[index::SHARDS]


def digest(value):
    return sha256(json.dumps(value, sort_keys=True, separators=(',', ':')).encode())


def counts(cases, field):
    return dict(sorted(Counter(str(case[field]) for case in cases).items()))


def catalog_lock(cases):
    specs = fixture_specs()
    smoke_cases(cases)
    return dict(schema_version=4, suite_id=SUITE, case_count=len(cases), fixture_count=len(specs),
                difficulty_formula='input_pixels + output_pixels * (pipeline_passes + encoder_weight)',
                encoder_weights=ENCODER_WORK, shards=SHARDS, pilot=list(SMOKE_IDS),
                category_counts=counts(cases, 'category'), family_counts=counts(cases, 'family'),
                input_kind_counts=counts(cases, 'input_kind'), format_counts=counts(cases, 'format'),
                scale_counts=counts(cases, 'scale'),
                fixtures_sha256=digest(specs), cases_sha256=digest(cases),
                catalog_sha256=digest({'suite_id': SUITE, 'cases': cases, 'fixtures': specs}))


def catalog_sha256():
    return json.loads(CATALOG.read_text())['catalog_sha256']


def verify_catalog(path=CATALOG, manifest=None):
    cases = catalog()
    if json.loads(Path(path).read_text()) != catalog_lock(cases):
        raise ValueError('V4 catalog differs from its committed workload and fixture lock')
    if manifest is not None:
        expected = {s['name']: s['dimensions'] for s in fixture_specs()}
        if expected != {name: meta['dimensions'] for name, meta in manifest['files'].items()}:
            raise ValueError('V4 fixture dimensions or coverage differ from catalog')
    return cases


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group(required=True)
    modes.add_argument('--check', action='store_true')
    modes.add_argument('--write', action='store_true', help='regenerate the lock')
    modes.add_argument('--expand', action='store_true', help='print all ranked workloads as JSON')
    args = parser.parse_args()
    if args.write:
        CATALOG.write_text(json.dumps(catalog_lock(catalog()), sort_keys=True, indent=2) + '\n')
    cases = verify_catalog()
    if args.expand:
        print(json.dumps(cases, indent=2))
    else:
        print(f'{SUITE}: {len(cases)} verified workloads, {len(fixture_specs())} fixtures, {SHARDS} shards')


if __name__ == '__main__':
    main()
