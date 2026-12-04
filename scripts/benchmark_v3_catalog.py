#!/usr/bin/env python3
"""Expand or verify the compact, timing-independent V3 benchmark catalog."""
import argparse
from collections import Counter
import json
from pathlib import Path

from benchmark_fixtures import ROOT, sha256
from benchmark_v2_catalog import ENCODER_WORK

SUITE = 'pixstride-v3-10000'
CASE_COUNT = 10_000
SHARDS = 100
CATALOG = ROOT / 'benchmarks/cases-v3.json'
# Units preserve exact source aspect ratios, including integral fit dimensions.
UNITS = (39, 63, 97, 151, 601, 1001)
# name, container, width units, height units
KINDS = (
    ('photo-jpeg', 'jpg', 4, 3), ('earth-progressive', 'jpg', 1, 1),
    ('diagram-rgb', 'png', 4, 3), ('gradient-alpha', 'png', 3, 4),
    ('indexed-palette', 'png', 3, 2), ('gray-ramp', 'png', 2, 3),
    ('texture-lossless', 'webp', 2, 1), ('panorama-lossy', 'webp', 5, 1),
    ('photo-tiff', 'tiff', 4, 3), ('vector-curves', 'svg', 4, 3),
    ('poster-bmp', 'bmp', 1, 4), ('animated-gif', 'gif', 4, 3),
    ('gray16-png', 'png', 3, 2), ('photo-avif', 'avif', 4, 3),
    ('alpha-webp', 'webp', 3, 4), ('oriented-jpeg', 'jpg', 4, 3),
)
FAMILIES = (
    'fit', 'force', 'gravity-fill', 'focus-fill', 'smart-fill', 'offset-fill',
    'literal-crop', 'fractional-crop', 'rotated-crop', 'mirror-resize',
    'rotated-resize', 'dpr', 'anisotropic-zoom', 'canvas', 'offset-canvas',
    'asymmetric-padding', 'framed-crop', 'blur', 'sharpen', 'blur-sharpen',
    'pixelate', 'filtered-canvas', 'jpeg-quality', 'webp-quality', 'avif-quality',
    'long-chain',
)
OUTPUTS = ('jpg', 'png', 'webp', 'bmp', 'avif')
GRAVITIES = ('noea', 'sowe', 'nowe', 'soea')
COLORS = ('1d3557', 'f4a261', 'd9ed92', '53265e')
# Forty timed large outputs across two resolutions. Limit large-area filters
# and restrict these specific encodes to JPEG, PNG and BMP.
LARGE_OUTPUTS = {
    'force': {'photo-jpeg': 'jpg', 'earth-progressive': 'png', 'indexed-palette': 'bmp', 'photo-tiff': 'jpg'},
    'mirror-resize': {'diagram-rgb': 'png', 'gray16-png': 'png', 'photo-tiff': 'bmp', 'oriented-jpeg': 'jpg'},
    'rotated-resize': {'diagram-rgb': 'bmp', 'gradient-alpha': 'png', 'photo-avif': 'jpg', 'alpha-webp': 'png'},
    'blur': {'photo-jpeg': 'jpg', 'photo-tiff': 'png', 'earth-progressive': 'bmp', 'gray-ramp': 'png'},
    'sharpen': {'oriented-jpeg': 'jpg', 'diagram-rgb': 'png', 'photo-avif': 'jpg', 'poster-bmp': 'bmp'},
}
# name, input container, input size, literal options, output container/size, nominal passes.
# Huge-area inputs use shrink-friendly JPEGs and small outputs. The two 100k-edge
# images contain just 100k pixels. One additional 4K encode starts from 1080p.
BOUNDARIES = (
    ('one-pixel', 'png', (1, 1), '', 'bmp', (1, 1), 1),
    ('single-pixel-output', 'png', (253, 191), 'rs:force:1:1/q:82', 'jpg', (1, 1), 2),
    ('single-column', 'png', (1, 4093), 'rs:force:1:257', 'png', (1, 257), 2),
    ('single-row', 'png', (4093, 1), 'rs:force:257:1', 'bmp', (257, 1), 2),
    ('thin-portrait', 'png', (2, 2047), 'rot:90/rs:force:511:2', 'png', (511, 2), 3),
    ('thin-panorama', 'png', (2039, 3), 'rs:force:383:3/q:100', 'webp', (383, 3), 2),
    ('maximum-width', 'png', (100_000, 1), 'fl:1:0', 'png', (100_000, 1), 2),
    ('maximum-height', 'png', (1, 100_000), 'fl:0:1', 'png', (1, 100_000), 2),
    ('minimum-avif', 'png', (31, 29), 'rs:force:16:16/q:75', 'avif', (16, 16), 2),
    ('odd-avif', 'png', (127, 113), 'rs:force:17:19/q:95', 'avif', (17, 19), 2),
    ('odd-center-crop', 'png', (997, 991), 'c:257:253:ce', 'bmp', (257, 253), 2),
    ('deep-shrink', 'jpg', (4093, 3079), 'rs:force:3:5', 'png', (3, 5), 2),
    ('odd-tile-enlargement', 'png', (7, 9), 'rs:force:513:509:1', 'png', (513, 509), 2),
    ('4k-output', 'jpg', (1920, 1080), 'rs:fit:3840:2160:1/q:88', 'jpg', (3840, 2160), 2),
    ('near-pixel-limit', 'jpg', (9999, 5000), 'rs:force:193:97/q:85', 'jpg', (193, 97), 2),
    ('exact-pixel-limit', 'jpg', (10_000, 5000), 'rs:force:300:150', 'png', (300, 150), 2),
)


def fixture(kind, fmt, dimensions, scale, frames=1, depth=8, orientation=1):
    width, height = dimensions
    return dict(name=f'v3-{kind}-{width}x{height}.{fmt}', kind=kind, format=fmt,
                dimensions=[width, height], scale=scale, frames=frames,
                bit_depth=depth, orientation=orientation)


def fixture_specs():
    specs = [fixture(kind, fmt, (a * unit, b * unit), scale,
                     frames=2 if kind == 'animated-gif' else 1,
                     depth=16 if kind == 'gray16-png' else 8,
                     orientation=3 if kind == 'oriented-jpeg' else 1)
             for scale, unit in enumerate(UNITS, 1) for kind, fmt, a, b in KINDS]
    return specs + [fixture(name, fmt, dims, 0) for name, fmt, dims, *_ in BOUNDARIES]


def workload(spec, key, family, variant, ops, fmt, size, passes, *, exact=False, filtered=False):
    w, h = size
    lossy = fmt in ('jpg', 'webp', 'avif')
    mae, rmse = (6, 12) if lossy else ((4, 10) if filtered or spec['format'] == 'svg' else (2, 5))
    quality = dict(exact=exact, mae=0 if exact else mae, rmse=0 if exact else rmse,
                   alpha_mae=0 if exact else 1, alpha_rmse=0 if exact else 3)
    sw, sh = spec['dimensions']
    return dict(id=key, label=f'{family}, {spec["kind"]} {sw}×{sh} → {w}×{h} {fmt}, variant {variant}',
                category='matrix' if spec['scale'] else 'boundary', family=family, variant=variant,
                input_kind=spec['kind'], scale=spec['scale'], source=spec['name'],
                source_dimensions=[sw, sh], options='/'.join(ops), format=fmt, dimensions=[w, h],
                pipeline_passes=passes, work_units=sw*sh + w*h*(passes + ENCODER_WORK[fmt]),
                quality=quality)


def matrix_workload(spec, family, v, kind_index, family_index):
    sw, sh = spec['dimensions']
    unit = UNITS[spec['scale'] - 1]
    _, _, a, b = KINDS[kind_index]
    # Complementary aspect ratios always engage fill cropping / fit extension,
    # even on square sources. Dimensions and variant choices avoid AVIF fallback.
    n = 16 + (2*unit//7 + 6) * (v+1) // 4
    card = (n, 2*n + 1) if sw >= sh else (2*n + 1, n)
    fmt = OUTPUTS[(kind_index + family_index + v + spec['scale']) % len(OUTPUTS)]
    wide = spec['scale'] >= 5 and fmt != 'avif'
    w = max(20, min(1440 if wide else 640, sw * (v + 2) // 9))
    h = max(19, min(1080 if wide else 480, sh * (v + 2) // 11))
    large_format = LARGE_OUTPUTS.get(family, {}).get(spec['kind'])
    if large_format and spec['scale'] >= 5 and v == 3:
        w, h = (2560, 1440) if spec['scale'] == 5 else (3840, 2160)
        fmt = large_format
    color, gravity = COLORS[v], GRAVITIES[v]
    p = (2, 5, 9, 16)[v]
    sigma = ('0.8', '1.25', '2', '3')[v]
    ops = []
    passes = 2
    filtered = False
    exact = False
    if family == 'fit':
        k = 16 + min(140, unit//2) * (v+1)//5
        w, h = a*k, b*k
        ops = [f'rs:fit:{w}:{h + k}']
    elif family in ('gravity-fill', 'focus-fill', 'offset-fill', 'smart-fill'):
        w, h = card
        alignment = {'gravity-fill': gravity, 'focus-fill': ('fp:0.25:0.75', 'fp:0.62:0.33',
                     'fp:0.33:0.58', 'fp:0.77:0.15')[v], 'smart-fill': 'sm',
                     'offset-fill': gravity + ':0.1:0.1'}[family]
        ops = [f'rs:fill:{w}:{h}:1', 'g:' + alignment]
        passes = 5 if family == 'smart-fill' else 3
    elif family in ('literal-crop', 'rotated-crop'):
        if family == 'rotated-crop':
            ops.append(f'rot:{(90,270,90,270)[v]}')
            w, h = h, w
        ops.append(f'c:{w}:{h}:{gravity}')
        fmt = ('png', 'bmp', 'bmp', 'png')[v]
        exact = spec['kind'] in ('diagram-rgb', 'poster-bmp', 'gray-ramp', 'photo-tiff')
        passes = 2 + (family == 'rotated-crop')
    elif family in ('canvas', 'offset-canvas', 'filtered-canvas'):
        w, h = card
        alignment = 'ce' if family == 'canvas' else gravity
        offset = f':{p}:{p}' if family == 'offset-canvas' else ''
        ops = [f'rs:fit:{w}:{h}:1', f'ex:1:{alignment}{offset}', f'bg:{color}']
        passes = 4
        if family == 'filtered-canvas':
            ops.append('sh:' + sigma)
            filtered, passes = True, 5
    else:
        rw, rh = w, h
        if family == 'fractional-crop':
            fraction = ('0.625:0.5', '0.875:0.625', '0.75:0.875', '0.5:0.75')[v]
            ops.append(f'c:{fraction}:{gravity}')
            passes = 3
        elif family in ('mirror-resize', 'rotated-resize'):
            ops.append(('fl:1:0', 'fl:0:1', 'fl:1:1', 'fl:1:0')[v] if family == 'mirror-resize'
                       else f'rot:{(90,180,270,90)[v]}')
            passes = 3
        elif family == 'dpr':
            # Even CSS dimensions give literal output sizes at fractional DPR.
            rw, rh = (max(32, min(126, d//7)//2*2) for d in (sw, sh))
            rh += 2
            dpr = (0.5, 1.5, 2, 3)[v]
            w, h = int(dpr*rw), int(dpr*rh)
            ops.append(f'dpr:{dpr:g}')
        elif family == 'anisotropic-zoom':
            rw, rh = (max(20, min(144, d//6)//2*2) for d in (sw, sh))
            zx, zy = ((2, 1), (1, 1.5), (1.5, 2), (3, 1))[v]
            w, h = int(zx*rw), int(zy*rh)
            ops.append(f'z:{zx:g}:{zy:g}')
        elif family == 'framed-crop':
            ops.append(f'c:{sw*3//4}:{sh*3//4}:{gravity}')
        elif family in ('jpeg-quality', 'webp-quality', 'avif-quality'):
            # Fix the geometry within each quartet to isolate the quality setting.
            w, h = min(480, max(20, sw//3)), min(320, max(20, sh//3))
            rw, rh = w, h
            fmt = {'jpeg-quality': 'jpg', 'webp-quality': 'webp', 'avif-quality': 'avif'}[family]
        ops.append(f'rs:force:{rw}:{rh}:1')
        if family in ('blur', 'blur-sharpen', 'long-chain'):
            ops.append('bl:' + sigma)
            passes += 2
            filtered = True
        if family in ('sharpen', 'blur-sharpen', 'long-chain'):
            ops.append('sh:' + sigma)
            passes += 2
            filtered = True
        if family == 'pixelate':
            ops.append(f'pix:{(2, 3, 5, 9)[v]}')
            passes, filtered = 4, True
        if family == 'long-chain':
            ops.extend(['rot:90', 'fl:1:0'])
            passes += 2
        if family in ('asymmetric-padding', 'framed-crop', 'long-chain'):
            ops.extend([f'pd:{p}:{p+1}:{p+2}:{p+3}', 'bg:' + color])
            w, h = w + 2*p + 4, h + 2*p + 2
            passes += 3 if family == 'framed-crop' else 2
    if fmt in ('jpg', 'avif', 'webp'):
        q = (1, 35, 80, 100)[v] if family.endswith('-quality') else (61, 76, 87, 94)[v]
        ops.append(f'q:{q}')
    key = f'v3-s{spec["scale"]}-{spec["kind"]}-{family}-{v+1}'
    return workload(spec, key, family, v+1, ops, fmt, (w, h), passes, exact=exact, filtered=filtered)


def catalog():
    specs = fixture_specs()
    cases = [matrix_workload(spec, family, v, i % len(KINDS), j)
             for i, spec in enumerate(specs[:len(UNITS)*len(KINDS)])
             for j, family in enumerate(FAMILIES) for v in range(4)]
    for spec, (name, _, _, options, fmt, size, passes) in zip(specs[-len(BOUNDARIES):], BOUNDARIES):
        exact = name in ('one-pixel', 'maximum-width', 'maximum-height', 'odd-center-crop')
        cases.append(workload(spec, 'v3-' + name, name, 1, options.split('/') if options else [],
                              fmt, size, passes, exact=exact))
    cases.sort(key=lambda case: (case['work_units'], case['id']))
    for rank, case in enumerate(cases, 1):
        case.update(rank=rank, tier=(rank-1)//1000 + 1)
    return cases


SMOKE_IDS = ('v3-one-pixel', 'v3-minimum-avif', 'v3-s2-animated-gif-literal-crop-2',
             'v3-s3-gray16-png-gravity-fill-1', 'v3-s6-oriented-jpeg-sharpen-4',
             'v3-s4-vector-curves-blur-1', 'v3-s5-gradient-alpha-long-chain-3',
             'v3-exact-pixel-limit')


def smoke_cases(cases):
    by_id = {case['id']: case for case in cases}
    return [by_id[key] for key in SMOKE_IDS]


def select_shard(cases, index):
    if type(index) is not int or not 0 <= index < SHARDS or len(cases) != CASE_COUNT:
        raise ValueError('V3 requires the complete catalog and a shard index from 0 through 99')
    return cases[index::SHARDS]


def digest(value):
    return sha256(json.dumps(value, sort_keys=True, separators=(',', ':')).encode())


def catalog_lock(cases):
    specs = fixture_specs()
    counts = Counter(case['family'] for case in cases)
    return dict(schema_version=3, suite_id=SUITE, case_count=len(cases), fixture_count=len(specs),
                difficulty_formula='input_pixels + output_pixels * (pipeline_passes + encoder_weight)',
                encoder_weights=ENCODER_WORK, shards=SHARDS, pilot=list(SMOKE_IDS), family_counts=dict(counts),
                fixtures_sha256=digest(specs), cases_sha256=digest(cases),
                catalog_sha256=digest({'suite_id': SUITE, 'cases': cases, 'fixtures': specs}))


def catalog_sha256():
    return json.loads(CATALOG.read_text())['catalog_sha256']


def verify_catalog(path=CATALOG, manifest=None):
    cases = catalog()
    if json.loads(Path(path).read_text()) != catalog_lock(cases):
        raise ValueError('V3 catalog differs from its committed workload and fixture lock')
    if manifest is not None:
        expected = {s['name']: s['dimensions'] for s in fixture_specs()}
        if expected != {name: meta['dimensions'] for name, meta in manifest['files'].items()}:
            raise ValueError('V3 fixture dimensions or coverage differ from catalog')
    return cases


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_mutually_exclusive_group(required=True)
    modes.add_argument('--check', action='store_true')
    modes.add_argument('--write', action='store_true', help='regenerate the committed lock')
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
