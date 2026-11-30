#!/usr/bin/env python3
"""Generate the V3 shared inputs once and verify their exact bytes and representations."""
import argparse
from array import array
import json
from pathlib import Path
import re
import sys

from benchmark_fixtures import PILLOW_VERSION, SOURCES, corpus_hash, download, normalized_photo, sha256
from benchmark_v2_fixtures import build_image, require_decoders, svg
from benchmark_v3_catalog import BOUNDARIES, SUITE, catalog_sha256, fixture_specs, verify_catalog

FORMATS = {'png': 'PNG', 'jpg': 'JPEG', 'webp': 'WEBP', 'tiff': 'TIFF',
           'bmp': 'BMP', 'gif': 'GIF', 'avif': 'AVIF'}
FILE_LIMIT = 64 * 1024 * 1024
EDGE_NAMES = {item[0] for item in BOUNDARIES}


def patterned_edge(spec, photos):
    from PIL import Image, ImageDraw, ImageOps
    w, h = spec['dimensions']
    if spec['format'] == 'jpg':
        with photos['landscape.jpg'].convert('L') as gray:
            return ImageOps.fit(gray, (w, h), Image.Resampling.BILINEAR)
    # Make both ends distinct even in a single row/column or a tiny tile.
    image = Image.new('RGB', (w, h), (39, 82, 117))
    draw = ImageDraw.Draw(image)
    for i in range(47):
        x, y = i*73 % w, i*101 % h
        color = ((72 + i*19) % 256, i*17 % 256, i*31 % 256)
        draw.rectangle((x, y, x + max(1, w//37), y + max(1, h//29)), fill=color)
    draw.point((w-1, h-1), fill=(63, 190, 97))
    return image


def image_for(spec, photos):
    from PIL import Image, ImageDraw, ImageOps
    kind = spec['kind']
    w, h = spec['dimensions']
    if kind in EDGE_NAMES:
        return patterned_edge(spec, photos)
    if kind in ('photo-avif', 'oriented-jpeg'):
        return ImageOps.fit(photos['landscape.jpg'], (w, h), Image.Resampling.LANCZOS)
    if kind in ('alpha-webp', 'animated-gif'):
        return build_image({**spec, 'kind': 'gradient-alpha' if kind == 'alpha-webp' else 'diagram-rgb'}, photos)
    if kind == 'gray16-png':
        samples = array('H', ((x*227 + y*71 + x*y % 251) & 65535 for y in range(h) for x in range(w)))
        if sys.byteorder != 'little':
            samples.byteswap()
        return Image.frombytes('I;16', (w, h), samples.tobytes())
    image = build_image(spec, photos)
    if kind == 'gray-ramp':
        # An asymmetric shape keeps horizontal flips and crop alignment observable.
        ImageDraw.Draw(image).ellipse((w//7, h//5, w//2, h//2), fill=175)
    return image


def write_fixture(spec, root, photos):
    from PIL import Image
    path = Path(root) / spec['name']
    kind, fmt = spec['kind'], spec['format']
    if fmt == 'svg':
        path.write_bytes(svg(spec).encode())
    else:
        with image_for(spec, photos) as image:
            if fmt == 'gif':
                with image.transpose(Image.Transpose.ROTATE_180) as second:
                    image.save(path, 'GIF', save_all=True, append_images=[second], duration=[80, 120],
                               loop=0, disposal=2, optimize=False)
            else:
                settings = {}
                if fmt == 'jpg':
                    settings = dict(quality=89, subsampling=0, progressive=(kind == 'earth-progressive'))
                    if kind == 'oriented-jpeg':
                        exif = Image.Exif()
                        exif[274] = spec['orientation']
                        settings['exif'] = exif
                elif fmt == 'png':
                    settings = dict(compress_level=6)
                elif fmt == 'webp':
                    settings = dict(quality=83, lossless=(kind == 'texture-lossless'), method=2)
                elif fmt == 'tiff':
                    settings = dict(compression='tiff_deflate')
                elif fmt == 'avif':
                    settings = dict(quality=78, speed=8, max_threads=1)
                image.save(path, FORMATS[fmt], **settings)
    path.chmod(0o644)
    return inspect_fixture(path, spec)


def inspect_fixture(path, spec):
    from PIL import Image
    path = Path(path)
    if path.is_symlink() or not path.is_file() or not 0 < path.stat().st_size <= FILE_LIMIT:
        raise ValueError('Expected bounded regular fixture ' + spec['name'])
    raw = path.read_bytes()
    kind, fmt = spec['kind'], spec['format']
    if fmt == 'svg':
        if raw != svg(spec).encode():
            raise ValueError('Vector input differs from frozen SVG recipe')
    else:
        with Image.open(path) as im:
            if (im.format != FORMATS[fmt] or list(im.size) != spec['dimensions']
                    or getattr(im, 'n_frames', 1) != spec['frames']
                    or im.getexif().get(274, 1) != spec['orientation']):
                raise ValueError('Wrong image representation, orientation or frame count: ' + spec['name'])
            if fmt == 'png' and raw[24] != spec['bit_depth']:
                raise ValueError('Wrong PNG sample depth: ' + spec['name'])
            if kind == 'earth-progressive' and not im.info.get('progressive'):
                raise ValueError('Expected progressive JPEG')
            if kind == 'indexed-palette' and im.mode != 'P':
                raise ValueError('Expected indexed PNG')
            if kind in ('gradient-alpha', 'alpha-webp') and 'A' not in im.getbands():
                raise ValueError('Expected alpha channel')
    return {**{k: v for k, v in spec.items() if k != 'name'}, 'bytes': len(raw), 'sha256': sha256(raw)}


def verify_manifest(manifest):
    """Validate offline metadata without opening local image files."""
    if (not isinstance(manifest, dict) or manifest.get('schema_version') != 1 or manifest.get('suite_id') != SUITE
            or manifest.get('catalog_sha256') != catalog_sha256()
            or manifest.get('sources') != SOURCES
            or not isinstance(manifest.get('generator'), dict)
            or manifest['generator'].get('pillow') != PILLOW_VERSION):
        raise ValueError('V3 corpus source/generator/catalog binding differs')
    files = manifest.get('files', {})
    specs = fixture_specs()
    if not isinstance(files, dict) or set(files) != {s['name'] for s in specs}:
        raise ValueError('Wrong V3 corpus file set')
    for spec in specs:
        metadata = files[spec['name']]
        expected = {key: value for key, value in spec.items() if key != 'name'}
        if (not isinstance(metadata, dict) or set(metadata) != set(expected) | {'bytes', 'sha256'}
                or any(metadata[key] != value for key, value in expected.items())
                or type(metadata['bytes']) is not int or not 0 < metadata['bytes'] <= FILE_LIMIT
                or not isinstance(metadata['sha256'], str) or not re.fullmatch(r'[a-f0-9]{64}', metadata['sha256'])):
            raise ValueError('Unexpected V3 fixture metadata: ' + spec['name'])
    if manifest.get('corpus_sha256') != corpus_hash(manifest):
        raise ValueError('V3 corpus checksum differs')
    return manifest


def verify(root):
    require_decoders()
    root = Path(root)
    manifest = verify_manifest(json.loads((root / 'manifest.json').read_text()))
    for spec in fixture_specs():
        if inspect_fixture(root / spec['name'], spec) != manifest['files'][spec['name']]:
            raise ValueError('V3 fixture differs from shared corpus: ' + spec['name'])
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
                    webp=features.version('webp'), avif=features.version('avif')))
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
    attribution = ['# Benchmark V3 input attribution', '',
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
