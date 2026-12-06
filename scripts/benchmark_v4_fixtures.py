#!/usr/bin/env python3
"""Generate the V4 shared inputs once and verify their exact bytes and representations."""
import argparse
import io
import json
from pathlib import Path
import random
import re
import struct
import zlib

from benchmark_fixtures import PILLOW_VERSION, SOURCES, corpus_hash, download, normalized_photo, sha256
from benchmark_v2_fixtures import require_decoders
from benchmark_v3_fixtures import FILE_LIMIT
from benchmark_v4_catalog import KINDS, PIL_FORMATS, SUITE, catalog_sha256, fixture_specs, verify_catalog

KIND_INDEX = {kind[0]: index for index, kind in enumerate(KINDS)}
# Photo-derived kinds: upstream photo, crop centre and mirroring. Each differs from every V3 crop.
PHOTOS = {
    'jpeg-444': ('landscape.jpg', (0.15, 0.6), False), 'jpeg-422': ('landscape.jpg', (0.8, 0.4), True),
    'jpeg-420': ('earth.jpg', (0.5, 0.35), False), 'jpeg-progressive': ('landscape.jpg', (0.35, 0.5), False),
    'jpeg-gray': ('earth.jpg', (0.4, 0.6), True), 'jpeg-cmyk': ('landscape.jpg', (0.65, 0.3), False),
    'jpeg-icc': ('landscape.jpg', (0.6, 0.5), True), 'jpeg-restart': ('landscape.jpg', (0.5, 0.75), False),
    'jpeg-exif': ('landscape.jpg', (0.45, 0.55), False), 'png-gray-alpha8': ('landscape.jpg', (0.25, 0.25), True),
    'webp-lossy': ('earth.jpg', (0.55, 0.45), True), 'webp-lossy-alpha': ('landscape.jpg', (0.9, 0.5), False),
    'webp-animated': ('earth.jpg', (0.3, 0.7), False), 'avif-420': ('landscape.jpg', (0.05, 0.45), True),
    'avif-444': ('earth.jpg', (0.7, 0.3), False), 'avif-alpha': ('earth.jpg', (0.2, 0.5), True),
    'avif-gray-400': ('landscape.jpg', (0.75, 0.65), False), 'tiff-uncompressed': ('landscape.jpg', (0.3, 0.2), True),
    'tiff-tiled': ('earth.jpg', (0.5, 0.8), False), 'block-jpg': ('landscape.jpg', (0.2, 0.8), False),
    'block-webp': ('earth.jpg', (0.6, 0.6), False), 'block-avif': ('landscape.jpg', (0.55, 0.15), True),
    'huge-jpeg-420': ('landscape.jpg', (0.4, 0.4), True), 'huge-jpeg-444': ('landscape.jpg', (0.5, 0.6), False),
    'huge-jpeg-gray': ('earth.jpg', (0.5, 0.5), True), 'huge-webp-lossy': ('landscape.jpg', (0.7, 0.7), False),
}
SETTINGS = {
    'jpeg-444': dict(quality=91, subsampling=0), 'jpeg-422': dict(quality=86, subsampling=1),
    'jpeg-420': dict(quality=83, subsampling=2),
    'jpeg-progressive': dict(quality=88, subsampling=2, progressive=True),
    'jpeg-gray': dict(quality=90), 'jpeg-cmyk': dict(quality=92), 'jpeg-icc': dict(quality=93, subsampling=0),
    'jpeg-restart': dict(quality=85, subsampling=2, restart_marker_rows=1),
    'jpeg-exif': dict(quality=87, subsampling=2),
    'webp-lossy': dict(quality=80, method=4), 'webp-lossy-alpha': dict(quality=82, method=4),
    'webp-lossless': dict(lossless=True, quality=60, method=3),
    'webp-lossless-alpha': dict(lossless=True, quality=60, method=3),
    'webp-animated': dict(quality=78, method=2, duration=[60, 90, 130], loop=0),
    'avif-420': dict(quality=74, subsampling='4:2:0'), 'avif-444': dict(quality=80, subsampling='4:4:4'),
    'avif-alpha': dict(quality=76, subsampling='4:2:0'), 'avif-gray-400': dict(quality=77, subsampling='4:0:0'),
    'gif-static': dict(optimize=False), 'gif-animated': dict(duration=[70, 110, 150], loop=0, disposal=2, optimize=False),
    'gif-transparent': dict(transparency=7, optimize=False),
    'tiff-uncompressed': dict(compression='raw'), 'tiff-deflate': dict(compression='tiff_adobe_deflate'),
    'tiff-lzw': dict(compression='tiff_lzw'),
    'huge-jpeg-420': dict(quality=80, subsampling=2), 'huge-jpeg-444': dict(quality=78, subsampling=0),
    'huge-jpeg-gray': dict(quality=82), 'huge-webp-lossy': dict(quality=75, method=2),
    'huge-tiff-deflate': dict(compression='tiff_adobe_deflate'),
}
EDGE_SETTINGS = {'jpg': dict(quality=84, subsampling=2), 'webp': dict(quality=80, method=4),
                 'avif': dict(quality=72, subsampling='4:2:0'), 'png': dict(compress_level=6),
                 'gif': dict(optimize=False), 'bmp': {}, 'tiff': dict(compression='raw')}
PNG_COLOR = {'png-rgb8': 2, 'png-rgba8': 6, 'png-rgb16': 2, 'png-gray8': 0, 'png-gray-alpha8': 4,
             'png-gray16': 0, 'png-indexed': 3, 'png-indexed-trns': 3, 'png-interlaced': 2,
             'huge-png-gray8': 0}
JPEG_SAMPLING = {'jpeg-444': (1, 1), 'jpeg-422': (2, 1), 'jpeg-420': (2, 2), 'jpeg-progressive': (2, 2),
                 'jpeg-icc': (1, 1), 'jpeg-restart': (2, 2), 'jpeg-exif': (2, 2), 'block-jpg': (2, 2),
                 'huge-jpeg-420': (2, 2), 'huge-jpeg-444': (1, 1)}
WEBP_CHUNK = {'webp-lossy': b'VP8 ', 'webp-lossy-alpha': b'VP8X', 'webp-lossless': b'VP8L',
              'webp-lossless-alpha': b'VP8L', 'webp-animated': b'VP8X'}
TIFF_COMPRESSION = {'tiff-uncompressed': 1, 'tiff-deflate': 8, 'tiff-lzw': 5, 'tiff-tiled': 1,
                    'huge-tiff-deflate': 8}
ADAM7 = ((0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2))
PALETTE = [value for i in range(256) for value in ((i*37 + 11) % 256, (i*101 + 3) % 256, (i*59 + 97) % 256)]


def family_of(kind):
    return 'jpeg-exif' if kind.startswith('jpeg-exif-') else kind


def seed_of(spec):
    width, height = spec['dimensions']
    return (KIND_INDEX[spec['kind']]*8 + spec['scale'] if spec['scale'] else (width*31 + height*17) % 997)


def photo(photos, kind, size):
    from PIL import Image, ImageOps
    key, centre, mirror = PHOTOS[kind]
    image = ImageOps.fit(photos[key], size, Image.Resampling.LANCZOS, centering=centre)
    if mirror:
        image = ImageOps.mirror(image)
    image.info.clear()
    return image


def texture(size, seed, mode='RGB', smooth=True):
    """A seeded tile enlarged to the frame: smooth plasma or hard-edged blocks."""
    from PIL import Image
    width, height = size
    tile = (min(96, width // 12 + 2), min(96, height // 12 + 2))
    data = random.Random(0x7E4000 + seed).randbytes(tile[0] * tile[1] * len(mode))
    resample = Image.Resampling.BICUBIC if smooth else Image.Resampling.NEAREST
    return Image.frombytes(mode, tile, data).resize(size, resample)


def chart(size, seed, margin=True):
    """Flat artwork inside a uniform frame that trimming can detect."""
    from PIL import Image, ImageDraw
    width, height = size
    image = Image.new('RGB', size, (236, 228, 214))
    draw = ImageDraw.Draw(image)
    left, top = (width // 12, height // 12) if margin else (0, 0)
    inner_w, inner_h = max(1, width - 2*left), max(1, height - 2*top)
    for i in range(48 + seed % 40 * 3):
        x, y = left + (i*131 + seed*17) % inner_w, top + (i*89 + seed*29) % inner_h
        color = ((i*47 + seed*5) % 256, (i*71 + 90) % 256, (i*109 + seed*13) % 256)
        box = (x, y, min(left + inner_w - 1, x + max(1, inner_w // 14)),
               min(top + inner_h - 1, y + max(1, inner_h // 9)))
        if i % 3 == 0:
            draw.ellipse(box, fill=color)
        elif i % 3 == 1:
            draw.polygon([(box[0], box[3]), (box[2], box[3]), ((box[0] + box[2]) // 2, box[1])], fill=color)
        else:
            draw.rectangle(box, outline=color, width=1 + i % 4)
    return image


def glass(size, seed):
    """Translucent polygons over a radial alpha ramp."""
    from PIL import Image, ImageDraw
    width, height = size
    image = Image.new('RGBA', size, (38, 121, 203, 0))
    image.putalpha(Image.radial_gradient('L').resize(size))
    draw = ImageDraw.Draw(image)
    for i in range(28 + seed % 40 * 2):
        x, y = (i*173 + seed*7) % width, (i*113 + seed*19) % height
        reach = max(2, min(width, height) // (9 + i % 5))
        fill = ((i*61 + seed) % 256, (i*83 + 140) % 256, (i*29 + 60) % 256, 24 + i*11 % 232)
        draw.polygon([(x, y), (x + reach, y + reach // 3), (x + reach // 2, y + reach), (x - reach // 3, y + reach // 2)],
                     fill=fill)
    return image


def contours(size, seed):
    """Wrapped gray levels: smooth areas separated by sharp level lines."""
    from PIL import Image, ImageChops
    return ImageChops.add_modulo(Image.radial_gradient('L').resize(size), texture(size, seed, 'L'))


def paletted(size, seed, frame=True):
    """Hard-edged palette indices inside a frame of index 7."""
    from PIL import Image, ImageDraw
    with texture(size, seed, 'L', smooth=False) as indices:
        image = Image.frombytes('P', size, indices.tobytes())
    image.putpalette(PALETTE)
    if frame:
        ImageDraw.Draw(image).rectangle((0, 0, size[0] - 1, size[1] - 1), outline=7,
                                        width=max(1, min(size) // 12))
    return image


def banded(size, seed):
    """Three crossed ramps with marks; both ends stay distinct in a one-pixel strip."""
    from PIL import Image, ImageDraw
    width, height = size
    ramp = Image.linear_gradient('L')
    image = Image.merge('RGB', (ramp.resize(size), ramp.rotate(90).resize(size),
                                ramp.transpose(Image.Transpose.FLIP_TOP_BOTTOM).resize(size)))
    draw = ImageDraw.Draw(image)
    for i in range(53):
        x, y = (i*61 + seed) % width, (i*113 + seed*3) % height
        color = ((90 + i*23) % 256, (i*37 + seed) % 256, (200 + i*29) % 256)
        draw.rectangle((x, y, x + max(1, width // 41), y + max(1, height // 31)), fill=color)
    draw.point((width - 1, height - 1), fill=(250, 60, 20))
    return image


def deep_planes(photos, size, seed, bands):
    """Sixteen-bit samples: photo detail in the high byte, plasma in the low byte."""
    from PIL import Image, ImageOps
    with ImageOps.fit(photos['earth.jpg'], size, Image.Resampling.LANCZOS, centering=(0.35, 0.65)) as high, \
            texture(size, seed, 'L') as low:
        high.info.clear()
        fine = low.tobytes()
        return [channel.tobytes() for channel in (high.split() if bands == 3 else [high.convert('L')])], fine


def icc_profile():
    """A fixed matrix/TRC display profile with the Adobe RGB (1998) primaries and gamma."""
    fixed = lambda value: struct.pack('>i', round(value * 65536))
    xyz = lambda *values: b'XYZ \0\0\0\0' + b''.join(map(fixed, values))
    name = b'Pixstride V4 wide gamut'
    curve = b'curv\0\0\0\0' + struct.pack('>IH', 1, 563) + b'\0\0'
    tags = [(b'desc', b'desc\0\0\0\0' + struct.pack('>I', len(name) + 1) + name + b'\0' * 79),
            (b'cprt', b'text\0\0\0\0Public domain\0'), (b'wtpt', xyz(0.9642, 1, 0.8249)),
            (b'rXYZ', xyz(0.60974, 0.31111, 0.01947)), (b'gXYZ', xyz(0.20528, 0.62567, 0.06087)),
            (b'bXYZ', xyz(0.14919, 0.06322, 0.74457)), (b'rTRC', curve), (b'gTRC', curve), (b'bTRC', curve)]
    table, body, offsets = b'', b'', {}
    start = 128 + 4 + 12 * len(tags)
    for tag, data in tags:
        if data not in offsets:
            offsets[data] = start + len(body)
            body += data + b'\0' * (-len(data) % 4)
        table += tag + struct.pack('>II', offsets[data], len(data))
    header = (struct.pack('>I4sI4s4s4s6H4s', start + len(body), b'\0' * 4, 0x02100000, b'mntr', b'RGB ', b'XYZ ',
                          2000, 1, 1, 0, 0, 0, b'acsp') + b'\0' * 28 + fixed(0.9642) + fixed(1) + fixed(0.8249)
              + b'\0' * 48)
    return header + struct.pack('>I', len(tags)) + table + body


def png_chunk(tag, data):
    return struct.pack('>I', len(data)) + tag + data + struct.pack('>I', zlib.crc32(tag + data))


def deflate(stream):
    """Compress with Pillow's pinned zlib: an indexed row is stored unfiltered after one zero byte."""
    from PIL import Image
    if stream[:1] != b'\0':
        raise ValueError('A PNG scanline stream starts with filter type zero')
    buffer = io.BytesIO()
    with Image.frombytes('P', (len(stream) - 1, 1), stream[1:]) as row:
        # A complete palette keeps eight-bit indices; Pillow packs smaller palettes.
        row.putpalette(PALETTE)
        row.save(buffer, 'PNG', compress_level=6)
    raw, position, data = buffer.getvalue(), 8, b''
    while position < len(raw):
        length, tag = struct.unpack('>I4s', raw[position:position + 8])
        if tag == b'IDAT':
            data += raw[position + 8:position + 8 + length]
        position += length + 12
    if raw[24:26] != b'\x08\x03' or zlib.decompress(data) != stream:
        raise ValueError('Pillow did not store the scanline stream verbatim')
    return data


def assemble_png(size, depth, color, interlace, stream):
    header = struct.pack('>IIBBBBB', *size, depth, color, 0, 0, interlace)
    return (b'\x89PNG\r\n\x1a\n' + png_chunk(b'IHDR', header) + png_chunk(b'IDAT', deflate(stream))
            + png_chunk(b'IEND', b''))


def deep_png(photos, size, seed):
    """Sixteen-bit RGB, which Pillow cannot write: big-endian samples in unfiltered rows."""
    width, height = size
    planes, fine = deep_planes(photos, size, seed, 3)
    samples = bytearray(width * height * 6)
    for channel, plane in enumerate(planes):
        samples[2*channel::6] = plane
        samples[2*channel + 1::6] = fine
    row = width * 6
    stream = b''.join(b'\0' + samples[y*row:(y + 1)*row] for y in range(height))
    return assemble_png(size, 16, 2, 0, stream)


def interlaced_png(image):
    """Adam7 RGB, which Pillow reads but does not write: seven unfiltered passes."""
    width, height = image.size
    raw, stream = image.tobytes(), bytearray()
    for x0, y0, dx, dy in ADAM7:
        if x0 >= width or y0 >= height:
            continue
        count = (width - x0 + dx - 1) // dx
        for y in range(y0, height, dy):
            row, line = raw[y*width*3:(y + 1)*width*3], bytearray(count * 3)
            for channel in range(3):
                line[channel::3] = row[x0*3 + channel::dx*3]
            stream += b'\0' + line
    return assemble_png(image.size, 8, 2, 1, bytes(stream))


def tiled_tiff(image):
    """Uncompressed RGB tiles, which Pillow reads but does not write. Edge tiles are zero-padded."""
    width, height = image.size
    tile = 256 if max(width, height) > 512 else 64
    raw, tiles = image.tobytes(), []
    for top in range(0, height, tile):
        for left in range(0, width, tile):
            block, columns = bytearray(tile * tile * 3), min(tile, width - left)
            for y in range(top, min(height, top + tile)):
                start = (y*width + left) * 3
                block[(y - top)*tile*3:(y - top)*tile*3 + columns*3] = raw[start:start + columns*3]
            tiles.append(bytes(block))
    count = len(tiles)
    fields = [(256, 4, [width]), (257, 4, [height]), (258, 3, [8, 8, 8]), (259, 3, [1]), (262, 3, [2]),
              (277, 3, [3]), (284, 3, [1]), (322, 4, [tile]), (323, 4, [tile]), (324, 4, None), (325, 4, [len(tiles[0])] * count)]
    extra_at = 8 + 2 + 12 * len(fields) + 4
    data_at = extra_at + 6 + (8 * count if count > 1 else 0)
    fields[9] = (324, 4, [data_at + i * len(tiles[0]) for i in range(count)])
    entries, extra = b'', b''
    for tag, kind, values in fields:
        packed = struct.pack('<%d%s' % (len(values), 'H' if kind == 3 else 'I'), *values)
        if len(packed) > 4:
            entries += struct.pack('<HHII', tag, kind, len(values), extra_at + len(extra))
            extra += packed
        else:
            entries += struct.pack('<HHI', tag, kind, len(values)) + packed.ljust(4, b'\0')
    if extra_at + len(extra) != data_at:
        raise ValueError('Unexpected TIFF directory layout')
    return (b'II*\0' + struct.pack('<IH', 8, len(fields)) + entries + b'\0\0\0\0' + extra + b''.join(tiles))


def svg(spec):
    """Six static vector recipes without scripts, styles sheets or external references."""
    w, h = spec['dimensions']
    kind, n = spec['kind'], 60 + 40 * spec['scale']
    side = min(w, h)
    color = lambda i, salt=0: f'#{(i*40503 + 0x1f3a5c + salt*7919) % 16777216:06x}'
    head = f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">'
    paper = '<rect width="100%" height="100%" fill="#f3efe6"/>'
    items = []
    if kind == 'svg-strokes':
        for i in range(n):
            x, y, r = (i*97) % w, (i*61) % h, max(2, side // (6 + i % 9))
            style = (f'fill="none" stroke="{color(i)}" stroke-width="{1 + i % 6}" stroke-linecap="{("butt", "round", "square")[i % 3]}" '
                     f'stroke-linejoin="{("miter", "round", "bevel")[i % 3]}"' + (f' stroke-dasharray="{2 + i % 5} {1 + i % 3}"' if i % 2 else ''))
            items.append(f'<polyline points="{x},{y} {(x + r) % w},{(y + r // 2) % h} {(x + r // 3) % w},{(y + r) % h}" {style}/>'
                         if i % 3 else f'<path d="M{x} {y} C{(x + r) % w} {y} {x} {(y + r) % h} {(x + r) % w} {(y + r) % h}" {style}/>')
    elif kind == 'svg-gradients':
        stops = lambda i: ''.join(f'<stop offset="{j / 3:g}" stop-color="{color(i, j)}"/>' for j in range(4))
        spread = ('pad', 'reflect', 'repeat')
        defs = ''.join(
            f'<linearGradient id="l{i}" x1="0" y1="0" x2="{0.3 + i * 0.2:g}" y2="1" spreadMethod="{spread[i % 3]}" '
            f'gradientTransform="rotate({i * 23})">{stops(i)}</linearGradient>'
            f'<radialGradient id="r{i}" cx="{0.3 + i * 0.1:g}" cy="0.5" r="{0.35 + i * 0.1:g}" spreadMethod="{spread[(i + 1) % 3]}">'
            f'{stops(i + 4)}</radialGradient>' for i in range(4))
        paper = f'<defs>{defs}</defs><rect width="100%" height="100%" fill="url(#l0)"/>'
        for i in range(n // 2):
            x, y, r = (i*89) % w, (i*53) % h, max(2, side // (4 + i % 6))
            fill = f'url(#{"lr"[i % 2]}{i % 4})'
            items.append(f'<circle cx="{x}" cy="{y}" r="{r // 2}" fill="{fill}"/>' if i % 2
                         else f'<rect x="{x}" y="{y}" width="{r}" height="{r * 2 // 3 + 1}" rx="{r // 8}" fill="{fill}"/>')
    elif kind == 'svg-text':
        for i in range(n // 2):
            x, y, size = (i*83) % w, (i*47) % h + side // 16, max(4, side // (8 + i % 10))
            items.append(f'<text x="{x}" y="{y}" font-family="sans-serif" font-size="{size}" '
                         f'font-weight="{("normal", "bold")[i % 2]}" text-anchor="{("start", "middle", "end")[i % 3]}" '
                         f'fill="{color(i)}"' + (f' transform="rotate({i * 7 % 60 - 30} {x} {y})"' if i % 4 == 0 else '')
                         + f'>Pixstride {i} <tspan font-style="italic" fill="{color(i, 3)}">V4</tspan></text>')
    elif kind == 'svg-transforms':
        for i in range(n // 2):
            x, y, r = (i*71) % w, (i*59) % h, max(2, side // (7 + i % 8))
            items.append(f'<g transform="translate({x} {y}) rotate({i * 17 % 360}) scale({0.5 + i % 5 * 0.3:g} {1 + i % 3 * 0.25:g})">'
                         f'<g transform="skewX({i * 5 % 40 - 20})"><rect x="{-r // 2}" y="{-r // 3}" width="{r}" height="{r * 2 // 3 + 1}" fill="{color(i)}"/>'
                         f'<g transform="matrix(0.8 0.2 -0.3 0.9 {r // 4} {r // 5})"><path d="M0 0 L{r} 0 L{r // 2} {r} Z" fill="{color(i, 5)}"/></g></g></g>')
    elif kind == 'svg-opacity-groups':
        paper = ''
        for i in range(n // 3):
            x, y, r = (i*101) % w, (i*67) % h, max(2, side // (5 + i % 7))
            items.append(f'<g opacity="{0.25 + i % 4 * 0.2:g}"><circle cx="{x}" cy="{y}" r="{r}" fill="{color(i)}"/>'
                         f'<g opacity="{0.4 + i % 3 * 0.25:g}"><rect x="{x - r // 2}" y="{y - r // 2}" width="{r}" height="{r}" '
                         f'fill="{color(i, 2)}" fill-opacity="{0.3 + i % 5 * 0.15:g}"/></g></g>')
    else:
        # Fills only, inside a flat margin.
        left, top = w // 12, h // 12
        for i in range(n):
            x, y, r = left + (i*97) % max(1, w*5 // 6), top + (i*61) % max(1, h*5 // 6), max(1, side // (18 + i % 7))
            items.append((f'<circle cx="{x}" cy="{y}" r="{r}" fill="{color(i)}"/>',
                          f'<rect x="{x}" y="{y}" width="{r * 2}" height="{r}" fill="{color(i)}"/>',
                          f'<ellipse cx="{x}" cy="{y}" rx="{r}" ry="{r // 2 + 1}" fill="{color(i)}"/>',
                          f'<polygon points="{x},{y} {x + r},{y + 2*r} {x - r},{y + 2*r}" fill="{color(i)}"/>')[i % 4])
    return head + paper + ''.join(items) + '</svg>'


def build(spec, photos):
    """Return encoded bytes, or the image (or frames) for Pillow to encode."""
    from PIL import Image, ImageOps
    kind, size, seed = spec['kind'], tuple(spec['dimensions']), seed_of(spec)
    if spec['format'] == 'svg':
        return svg(spec)
    if kind.split('-')[0] in ('tiny', 'strip'):
        image = banded(size, seed)
        return image.convert('P', palette=Image.Palette.ADAPTIVE, colors=64) if spec['format'] == 'gif' else image
    if kind in ('png-rgb8', 'bmp-rgb24', 'tiff-deflate', 'block-png', 'huge-tiff-deflate'):
        return chart(size, seed, margin=kind != 'block-png')
    if kind in ('png-rgba8', 'webp-lossless-alpha', 'bmp-rgba32'):
        return glass(size, seed)
    if kind == 'png-rgb16':
        return deep_png(photos, size, seed)
    if kind == 'png-gray16':
        (high,), fine = deep_planes(photos, size, seed, 1)
        samples = bytearray(len(high) * 2)
        samples[0::2], samples[1::2] = fine, high
        return Image.frombytes('I;16', size, bytes(samples))
    if kind in ('png-gray8', 'huge-png-gray8'):
        return contours(size, seed)
    if kind == 'png-interlaced':
        with chart(size, seed + 3) as image:
            return interlaced_png(image)
    if kind in ('png-indexed', 'png-indexed-trns', 'gif-static', 'gif-transparent'):
        return paletted(size, seed)
    if kind == 'gif-animated':
        first = paletted(size, seed)
        return [first, ImageOps.mirror(first), first.transpose(Image.Transpose.ROTATE_180)]
    if kind in ('webp-lossless', 'tiff-lzw'):
        image = texture(size, seed, smooth=kind == 'tiff-lzw')
        image.paste((24, 30, 46), (0, 0, size[0], max(1, size[1] // 12)))
        return image
    if kind == 'tiff-tiled':
        with photo(photos, kind, size) as image:
            return tiled_tiff(image)
    image = photo(photos, family_of(kind), size)
    if kind in ('jpeg-gray', 'huge-jpeg-gray', 'avif-gray-400'):
        return image.convert('L')
    if kind == 'jpeg-cmyk':
        return image.convert('CMYK')
    if kind == 'png-gray-alpha8':
        return Image.merge('LA', (image.convert('L'), Image.radial_gradient('L').resize(size)))
    if kind in ('webp-lossy-alpha', 'avif-alpha'):
        image.putalpha(Image.linear_gradient('L').rotate(90 if kind == 'avif-alpha' else 0).resize(size))
    if kind == 'webp-animated':
        return [image, ImageOps.flip(image), ImageOps.mirror(image)]
    return image


def write_fixture(spec, root, photos):
    from PIL import Image
    path = Path(root) / spec['name']
    kind, fmt = spec['kind'], spec['format']
    built = build(spec, photos)
    if isinstance(built, (bytes, str)):
        path.write_bytes(built.encode() if isinstance(built, str) else built)
    else:
        frames = built if isinstance(built, list) else [built]
        settings = dict(SETTINGS.get(family_of(kind), {}) if spec['scale'] or kind.startswith('huge')
                        else EDGE_SETTINGS[fmt])
        if fmt == 'png':
            settings.setdefault('compress_level', 6)
        elif fmt == 'avif':
            settings.update(speed=8, max_threads=1)
        if kind == 'jpeg-icc':
            settings['icc_profile'] = icc_profile()
        elif kind == 'png-indexed-trns':
            settings['transparency'] = bytes((i*5 + 20) % 256 for i in range(256))
        elif kind.startswith('jpeg-exif-'):
            exif = Image.Exif()
            exif[274] = spec['orientation']
            exif[33432] = 'Pixstride V4 synthetic fixture, MIT'
            settings['exif'] = exif
        if len(frames) > 1:
            settings.update(save_all=True, append_images=frames[1:])
        frames[0].save(path, PIL_FORMATS[fmt], **settings)
        for frame in frames:
            frame.close()
    path.chmod(0o644)
    return inspect_fixture(path, spec)


def jpeg_markers(raw):
    """Segment markers before the first scan."""
    markers, position = set(), 2
    while position + 4 <= len(raw) and raw[position] == 0xFF and raw[position + 1] != 0xDA:
        markers.add(raw[position + 1])
        position += 2 + int.from_bytes(raw[position + 2:position + 4], 'big')
    return markers


def inspect_fixture(path, spec):
    from PIL import Image
    path = Path(path)
    if path.is_symlink() or not path.is_file() or not 0 < path.stat().st_size <= FILE_LIMIT:
        raise ValueError('Expected bounded regular fixture ' + spec['name'])
    raw = path.read_bytes()
    kind, fmt = family_of(spec['kind']), spec['format']
    if fmt == 'svg':
        if raw != svg(spec).encode():
            raise ValueError('Vector input differs from frozen SVG recipe')
    else:
        with Image.open(path) as im:
            checks = [im.format == PIL_FORMATS[fmt], list(im.size) == spec['dimensions'],
                      getattr(im, 'n_frames', 1) == spec['frames'],
                      im.getexif().get(274, 1) == spec['orientation']]
            if fmt == 'png':
                checks += [raw[24] == spec['bit_depth'], raw[28] == (kind == 'png-interlaced'),
                           raw[25] == PNG_COLOR.get(kind, 2),
                           (b'tRNS' in raw[:raw.index(b'IDAT')]) == (kind == 'png-indexed-trns')]
            elif fmt == 'jpg':
                checks += [bool(im.info.get('progressive')) == (kind == 'jpeg-progressive'),
                           im.mode == {'jpeg-gray': 'L', 'huge-jpeg-gray': 'L', 'jpeg-cmyk': 'CMYK'}.get(kind, 'RGB'),
                           ('icc_profile' in im.info) == (kind == 'jpeg-icc'),
                           (0xDD in jpeg_markers(raw)) == (kind == 'jpeg-restart'),
                           im.mode != 'RGB' or kind not in JPEG_SAMPLING or im.layer[0][1:3] == JPEG_SAMPLING[kind]]
            elif fmt == 'webp':
                checks += [kind not in WEBP_CHUNK or raw[12:16] == WEBP_CHUNK[kind],
                           # The animation encoder may blend later frames over the first one,
                           # which marks the file as carrying alpha on some builds of libwebp.
                           kind == 'webp-animated' or ('A' in im.getbands()) == kind.endswith('-alpha')]
            elif fmt == 'avif':
                checks.append(('A' in im.getbands()) == (kind == 'avif-alpha'))
            elif fmt == 'gif':
                checks.append(('transparency' in im.info) == (kind == 'gif-transparent'))
            elif fmt == 'tiff':
                checks += [im.tag_v2.get(259) == TIFF_COMPRESSION.get(kind, 1), (322 in im.tag_v2) == (kind == 'tiff-tiled')]
            elif fmt == 'bmp':
                checks.append(raw[28] == (32 if kind == 'bmp-rgba32' else 24))
            if not all(checks):
                raise ValueError(f'Wrong image representation {checks}: ' + spec['name'])
    return {**{k: v for k, v in spec.items() if k != 'name'}, 'bytes': len(raw), 'sha256': sha256(raw)}


def verify_manifest(manifest):
    """Validate offline metadata without opening local image files."""
    if (not isinstance(manifest, dict) or manifest.get('schema_version') != 1 or manifest.get('suite_id') != SUITE
            or manifest.get('catalog_sha256') != catalog_sha256()
            or manifest.get('sources') != SOURCES
            or not isinstance(manifest.get('generator'), dict)
            or manifest['generator'].get('pillow') != PILLOW_VERSION):
        raise ValueError('V4 corpus source/generator/catalog binding differs')
    files = manifest.get('files', {})
    specs = fixture_specs()
    if not isinstance(files, dict) or set(files) != {s['name'] for s in specs}:
        raise ValueError('Wrong V4 corpus file set')
    for spec in specs:
        metadata = files[spec['name']]
        expected = {key: value for key, value in spec.items() if key != 'name'}
        if (not isinstance(metadata, dict) or set(metadata) != set(expected) | {'bytes', 'sha256'}
                or any(metadata[key] != value for key, value in expected.items())
                or type(metadata['bytes']) is not int or not 0 < metadata['bytes'] <= FILE_LIMIT
                or not isinstance(metadata['sha256'], str) or not re.fullmatch(r'[a-f0-9]{64}', metadata['sha256'])):
            raise ValueError('Unexpected V4 fixture metadata: ' + spec['name'])
    if manifest.get('corpus_sha256') != corpus_hash(manifest):
        raise ValueError('V4 corpus checksum differs')
    return manifest


def verify(root):
    require_decoders()
    root = Path(root)
    manifest = verify_manifest(json.loads((root / 'manifest.json').read_text()))
    for spec in fixture_specs():
        if inspect_fixture(root / spec['name'], spec) != manifest['files'][spec['name']]:
            raise ValueError('V4 fixture differs from shared corpus: ' + spec['name'])
    return manifest


def prepare(root, cache):
    from PIL import features
    require_decoders()
    verify_catalog()
    root, cache = Path(root), Path(cache)
    root.mkdir(parents=True, exist_ok=True)
    cache.mkdir(parents=True, exist_ok=True)
    specs = fixture_specs()
    manifest = dict(schema_version=1, suite_id=SUITE, catalog_sha256=catalog_sha256(),
                    sources=SOURCES, files={}, generator=dict(pillow=PILLOW_VERSION,
                    jpeg=features.version_codec('jpg'), zlib=features.version_codec('zlib'),
                    webp=features.version('webp'), avif=features.version('avif'),
                    tiff=features.version_codec('libtiff')))
    photos = {}
    try:
        for source in SOURCES:
            photos[source['name']] = normalized_photo(download(source, cache))
        for index, spec in enumerate(specs, 1):
            print(f'{index}/{len(specs)} {spec["name"]}', flush=True)
            manifest['files'][spec['name']] = write_fixture(spec, root, photos)
    finally:
        for image in photos.values():
            image.close()
    manifest['corpus_sha256'] = corpus_hash(manifest)
    (root / 'manifest.json').write_text(json.dumps(manifest, sort_keys=True, indent=2) + '\n')
    attribution = ['# Benchmark V4 input attribution', '',
                   'Photos were normalized to sRGB, cropped or resized and re-encoded. '
                   'Fronalpstock derivatives remain CC BY-SA 3.0. Synthetic artwork is MIT.', '']
    for source in SOURCES:
        attribution.append(f'- {source["credit"]}. [{source["license"]}]({source["license_url"]}). '
                           f'[Original]({source["page"]}).')
    (root / 'ATTRIBUTION.md').write_text('\n'.join(attribution) + '\n')
    root.chmod(0o755)
    verify(root)
    print(f'Verified {len(specs)} inputs, corpus SHA-256 {manifest["corpus_sha256"]}')
    return manifest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--cache', type=Path)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    if args.check:
        verify(args.output)
    elif args.cache:
        prepare(args.output, args.cache)
    else:
        parser.error('--cache is required to prepare the corpus')


if __name__ == '__main__':
    main()
