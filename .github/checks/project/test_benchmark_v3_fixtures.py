"""Exercise V3's encoded input contracts and offline metadata independently."""
from copy import deepcopy
import importlib.util
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'scripts'))
from benchmark_fixtures import PILLOW_VERSION, SOURCES, corpus_hash
from benchmark_v3_catalog import SUITE, catalog_sha256, fixture_specs
from benchmark_v3_fixtures import inspect_fixture, verify_manifest, write_fixture


class ManifestV3Tests(unittest.TestCase):
    def test_metadata_requires_exact_codec_dimensions_and_corpus_binding(self):
        files = {s['name']: {**{k: v for k, v in s.items() if k != 'name'}, 'bytes': 20,
                             'sha256': 'c'*64} for s in fixture_specs()}
        manifest = dict(schema_version=1, suite_id=SUITE, sources=SOURCES, catalog_sha256=catalog_sha256(),
                        generator={'pillow': PILLOW_VERSION}, files=files)
        manifest['corpus_sha256'] = corpus_hash(manifest)
        self.assertIs(verify_manifest(manifest), manifest)
        for field, value in (('frames', 8), ('dimensions', [2, 2]), ('sha256', 'x'), ('bytes', 0)):
            wrong = deepcopy(manifest)
            next(iter(wrong['files'].values()))[field] = value
            wrong['corpus_sha256'] = corpus_hash(wrong)
            with self.assertRaises(ValueError):
                verify_manifest(wrong)
        wrong = deepcopy(manifest)
        next(iter(wrong['files'].values()))['sha256'] = 'd'*64
        with self.assertRaisesRegex(ValueError, 'checksum'):
            verify_manifest(wrong)


@unittest.skipUnless(importlib.util.find_spec('PIL'), 'Pillow is installed by the corpus preparation job')
class FixturesV3Tests(unittest.TestCase):
    def test_all_representations_repeat_and_decode(self):
        from PIL import Image
        with tempfile.TemporaryDirectory() as temp, Image.new('RGB', (64, 48), '#927943') as original:
            original.paste((14, 192, 154), (0, 0, 29, 18))
            root = Path(temp)
            photos = dict.fromkeys(('earth.jpg', 'landscape.jpg'), original)
            for spec in [s for s in fixture_specs() if s['scale'] == 1]:
                with self.subTest(kind=spec['kind']):
                    info = write_fixture(spec, root, photos)
                    self.assertEqual(write_fixture(spec, root, photos), info)
                    path = root / spec['name']
                    if spec['format'] == 'svg':
                        self.assertIn('<path', path.read_text())
                        continue
                    with Image.open(path) as im:
                        im.load()
                        if spec['kind'] == 'gray16-png':
                            values = set(im.get_flattened_data())
                            self.assertGreater(len(values), 256)
                            self.assertTrue(any(value % 257 != 0 for value in values))
                        if spec['kind'] in ('gradient-alpha', 'alpha-webp'):
                            self.assertLess(im.getchannel('A').getextrema()[0], 255)
                        if spec['kind'] == 'oriented-jpeg':
                            self.assertEqual(im.getexif()[274], 3)
                        if spec['kind'] == 'animated-gif':
                            first = im.convert('RGB').tobytes()
                            im.seek(1)
                            self.assertNotEqual(im.convert('RGB').tobytes(), first)

    def test_thin_and_extreme_areas_have_meaningful_pixels_and_bounded_bytes(self):
        from PIL import Image
        with tempfile.TemporaryDirectory() as temp, Image.new('RGB', (60, 57), '#828442') as photo:
            root = Path(temp)
            photo.paste((225, 41, 110), (0, 0, 27, 28))
            for spec in fixture_specs():
                if spec['kind'] not in ('maximum-width', 'maximum-height', 'exact-pixel-limit'):
                    continue
                info = write_fixture(spec, root, {'landscape.jpg': photo})
                self.assertLess(info['bytes'], 8*1024*1024)
                path = root / spec['name']
                self.assertEqual(inspect_fixture(path, spec), info)
                with Image.open(path) as im:
                    if spec['kind'].startswith('maximum-'):
                        self.assertGreater(len(set(im.get_flattened_data())), 1)
                    else:
                        im.draft('L', (300, 150))
                        self.assertLess(im.getextrema()[0], im.getextrema()[1])
