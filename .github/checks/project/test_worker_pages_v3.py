"""Focused checks for the frozen normal requests and page-counter accounting."""
import base64
import io
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'scripts'))
import worker_pages_v3 as pages
from benchmark_runtime import signed_path
from benchmark_v3_catalog import select_shard, verify_catalog


class WorkerPageTests(unittest.TestCase):
    def test_frozen_requests_bind_to_the_original_signed_http_workload(self):
        catalog = {row['id']: row for row in select_shard(verify_catalog(), 0)}
        recipes = json.loads(pages.SETTINGS.read_text())
        self.assertEqual(set(recipes), set(pages.CASES))
        for recipe in recipes.values():
            row = catalog[recipe['id']]
            self.assertEqual(recipe['signed_path'], signed_path(row))
            request = json.loads(recipe['settings'])
            self.assertEqual(request['source'], '')
            self.assertTrue(request['extra']['native'])
            self.assertFalse(request['extra']['accelerated'])
            self.assertIsNone(request['watermark'])
            self.assertEqual(request['format'], {'jpg': 'Jpeg', 'webp': 'Webp'}[row['format']])
            self.assertRegex(recipe['output_sha256'], r'^[0-9a-f]{64}$')

    def test_only_mmap_and_trim_change(self):
        env = ['PATH=/usr/local/bin:/usr/bin', 'VIPS_PLUGIN_PATH=/plugins', 'PIXSTRIDE_BIND=0.0.0.0']
        baseline = pages.worker_environment(env, 4)
        self.assertEqual(baseline['MALLOC_ARENA_MAX'], '1')
        self.assertEqual(baseline['GLIBC_TUNABLES'], 'glibc.malloc.hugetlb=0')
        self.assertNotIn('PIXSTRIDE_BIND', baseline)
        for mib in (16, 32):
            actual = pages.worker_environment(env, mib)
            self.assertEqual(set(actual), set(baseline))
            self.assertEqual({k for k, v in actual.items() if baseline[k] != v},
                             {'MALLOC_TRIM_THRESHOLD_', 'MALLOC_MMAP_THRESHOLD_'})
            self.assertEqual(actual['MALLOC_MMAP_THRESHOLD_'], str(mib * 1024 ** 2))
            self.assertEqual(actual['MALLOC_TRIM_THRESHOLD_'], str(mib * 1024 ** 2))

    def test_persistent_reply_checks_encoded_bytes_for_each_request(self):
        # A 1×1 RGB PNG exercises the binary framing on a host without Pillow.
        body = base64.b64decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4'
                                'nGMQLc4HAAGYAPg2adh+AAAAAElFTkSuQmCC')
        case = dict(id='sample', format='png', source_dimensions=[1, 1],
                    output=dict(bytes=len(body), dimensions=[1, 1], sha256=pages.sha256(body)))
        message = pages.HEADER.pack(b'PXN2', 1, 1, 1, 1, 0) + body
        out = io.BytesIO((pages.SIZE.pack(len(message)) + message) * 2)
        settings = json.loads(pages.SETTINGS.read_text())['small']['settings'].encode()
        frame = pages.SIZE.pack(len(settings)) + settings + pages.SIZE.pack(len(body)) + body + pages.SIZE.pack(0)
        stdin = io.BytesIO()
        self.assertEqual(pages.reply(stdin, out, frame, case), pages.sha256(body))
        case['output']['sha256'] = '0' * 64
        with self.assertRaisesRegex(ValueError, 'expected HTTP output'):
            pages.reply(stdin, out, frame, case)
        self.assertEqual(stdin.getvalue(), frame * 2)

    def test_stratified_comparison_keeps_cold_warm_and_retained_separate(self):
        sessions = []
        for rep in (1, 2, 12):
            for mib in pages.THRESHOLDS:
                for profile in (*pages.CASES, 'mixed'):
                    requests = [dict(phase=p, case=k, delta=dict.fromkeys(pages.COUNTERS, rep * (i + 1)))
                                for i, (p, k) in enumerate(pages.sequence(profile))]
                    self.assertEqual(requests[-1]['case'], 'small')
                    sessions.append(dict(profile=profile, threshold_mib=mib, requests=requests,
                                         retained_after_small=dict(memory_peak_bytes=100 * rep,
                                                                   memory_current_bytes=55 * rep,
                                                                   anon_bytes=45 * rep,
                                                                   process_rss_anon_bytes=40 * rep)))
        summary = pages.summarize(sessions)
        self.assertEqual(len(summary), 18)
        self.assertEqual(summary[0]['fresh']['minor_faults'], 2)
        self.assertEqual(summary[0]['warm']['system_usec'], 8)
        self.assertEqual(summary[-1]['mixed']['cpu_usec'], 17)
        self.assertEqual(summary[-1]['retained_after_small']['anon_bytes'], 90)
