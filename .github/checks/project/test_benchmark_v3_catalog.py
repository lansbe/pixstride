"""Coverage, geometry bounds and reproducibility of the V3 workload definitions."""
from collections import Counter
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'scripts'))
from benchmark_v2_catalog import catalog as v2_catalog
from benchmark_v3_catalog import (CASE_COUNT, CATALOG, FAMILIES, KINDS, SHARDS, UNITS,
                                  catalog_sha256, fixture_specs, select_shard, smoke_cases, verify_catalog)


class CatalogV3Tests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.cases = verify_catalog()

    def test_full_factorial_coverage_and_ranked_shards(self):
        cases = self.cases
        self.assertEqual(CASE_COUNT, len(cases))
        self.assertEqual(len({c['id'] for c in cases}), CASE_COUNT)
        self.assertEqual([c['rank'] for c in cases], list(range(1, CASE_COUNT+1)))
        self.assertEqual([c['work_units'] for c in cases], sorted(c['work_units'] for c in cases))
        matrix = [c for c in cases if c['category'] == 'matrix']
        self.assertEqual(len(matrix), 9984)
        cells = Counter((c['family'], c['input_kind'], c['scale']) for c in matrix)
        self.assertEqual(len(cells), len(FAMILIES)*len(KINDS)*len(UNITS))
        self.assertEqual(set(cells.values()), {4})
        self.assertEqual({c['source'] for c in cases}, {s['name'] for s in fixture_specs()})
        seen = []
        for shard in range(SHARDS):
            chosen = select_shard(cases, shard)
            self.assertEqual([(c['rank']-1)//100 for c in chosen], list(range(100)))
            seen.extend(c['id'] for c in chosen)
        self.assertEqual(len(set(seen)), CASE_COUNT)
        for index in (True, -1, 100):
            with self.assertRaises(ValueError):
                select_shard(cases, index)

    def test_requests_are_distinct_including_equivalent_resize_spellings(self):
        def signature(case):
            return (case['input_kind'], tuple(case['source_dimensions']), case['format'],
                    tuple(sorted(case['options'].split('/'))))
        requests = {signature(c) for c in self.cases}
        self.assertEqual(len(requests), CASE_COUNT)
        self.assertFalse(requests.intersection(signature(c) for c in v2_catalog()['cases']))
        simple = {'fit', 'force', 'dpr', 'anisotropic-zoom', 'jpeg-quality', 'webp-quality', 'avif-quality'}
        effective = set()
        for case in self.cases:
            ops = case['options'].split('/')
            self.assertEqual(len(ops), len({op.split(':')[0] for op in ops}), case['id'])
            if case['family'] in simple:
                key = (case['source'], tuple(case['dimensions']), case['format'],
                       tuple(op for op in ops if op.startswith('q:')))
                self.assertNotIn(key, effective, case['id'])
                effective.add(key)
            if case['family'] in ('gravity-fill', 'focus-fill', 'smart-fill', 'offset-fill', 'canvas',
                                  'offset-canvas', 'filtered-canvas'):
                sw, sh = case['source_dimensions']
                w, h = case['dimensions']
                self.assertNotEqual(sw*h, sh*w, case['id'])

    def test_extremes_are_valid_and_bounded(self):
        cases = self.cases
        self.assertTrue(all(0 < w <= 100000 and 0 < h <= 100000 and w*h <= 50000000
                            for case in cases for w, h in (case['source_dimensions'], case['dimensions'])))
        huge = [c for c in cases if c['source_dimensions'][0]*c['source_dimensions'][1] > 40_000_000]
        self.assertEqual({w*h for w, h in (c['source_dimensions'] for c in huge)}, {49_995_000, 50_000_000})
        self.assertTrue(all(max(c['dimensions']) <= 300 for c in huge))
        for shape in ([1, 1], [100000, 1], [1, 100000], [3840, 2160]):
            self.assertTrue(any(c['dimensions'] == shape for c in cases), shape)
        for fmt in ('jpg', 'avif', 'webp'):
            family = ('jpeg' if fmt == 'jpg' else fmt) + '-quality'
            self.assertEqual({c['options'].split('/')[-1] for c in cases if c['family'] == family},
                             {'q:1', 'q:35', 'q:80', 'q:100'})
        self.assertTrue(all(min(c['dimensions']) >= 16 for c in cases if c['format'] == 'avif'))
        self.assertTrue(all(c['quality']['mae'] <= 6 and c['quality']['alpha_mae'] <= 1 for c in cases))
        pilot = smoke_cases(cases)
        self.assertEqual(len(pilot), 8)
        self.assertIn('v3-one-pixel', {c['id'] for c in pilot})
        self.assertIn('v3-exact-pixel-limit', {c['id'] for c in pilot})
        self.assertIn([3840, 2160], [c['dimensions'] for c in pilot])
        self.assertEqual({c['format'] for c in pilot}, {'jpg', 'png', 'webp', 'bmp', 'avif'})

    def test_large_products_across_codecs_and_transforms(self):
        matrix = [c for c in self.cases if c['category'] == 'matrix']
        self.assertGreaterEqual(sum(w*h >= 10_000_000 for w, h in
                                    (c['source_dimensions'] for c in matrix)), 900)
        self.assertGreaterEqual(sum(w*h >= 1_000_000 for w, h in
                                    (c['dimensions'] for c in matrix)), 400)
        for size in ([2560, 1440], [3840, 2160]):
            heavy = [c for c in matrix if c['dimensions'] == size]
            self.assertEqual(len(heavy), 20)
            self.assertEqual({c['family'] for c in heavy},
                             {'force', 'mirror-resize', 'rotated-resize', 'blur', 'sharpen'})
            self.assertEqual({c['format'] for c in heavy}, {'bmp', 'jpg', 'png'})
            self.assertGreaterEqual(len({c['input_kind'] for c in heavy}), 12)
        self.assertTrue(all(w*h <= 400_000 for w, h in
                            (c['dimensions'] for c in matrix if c['format'] == 'avif')))

    def test_compact_lock_and_fixture_contract_reject_drift(self):
        lock = json.loads(CATALOG.read_text())
        self.assertEqual(lock['catalog_sha256'], catalog_sha256())
        with tempfile.TemporaryDirectory() as temp:
            edited = Path(temp)/'lock.json'
            edited.write_text(json.dumps({**lock, 'cases_sha256': '0'*64}))
            with self.assertRaisesRegex(ValueError, 'catalog'):
                verify_catalog(edited)
        with self.assertRaisesRegex(ValueError, 'fixture'):
            verify_catalog(manifest={'files': {}})
