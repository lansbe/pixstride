"""V3 uses all trials of each distinct case and recomputes the gates from raw evidence."""
import copy
from collections import Counter
import gzip
import hashlib
import itertools
import math
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'scripts'))
import benchmark_v3_report as report
from benchmark_fixtures import PILLOW_VERSION, SOURCES, corpus_hash
from benchmark_metrics import balanced_orders, summarize_batches
from benchmark_runtime import ENGINES
from benchmark_v2_collect import MIMES, preflight_order
from benchmark_v3 import protocol
from benchmark_v3_catalog import catalog_sha256, fixture_specs, smoke_cases, verify_catalog
from test_benchmark_release import release_fixture


def hash_text(value):
    return hashlib.sha256(value.encode()).hexdigest()


def reference(arch):
    children = {a: json.dumps({'schemaVersion': 2, 'config': {'digest': 'sha256:' + digit * 64}})
                for a, digit in zip(report.ARCHES, ('7', '8'))}
    index = json.dumps({'schemaVersion': 2, 'manifests': [
        {'digest': 'sha256:' + hash_text(c), 'platform': {'os': 'linux', 'architecture': a}}
        for a, c in children.items()]})
    ref = 'example.org/imgproxy:v4.0.25@sha256:' + hash_text(index)
    pins = {'image': ref, 'version': '4.0.25'}
    image = dict(reference=ref, version='imgproxy 4.0.25', architecture=arch, os='linux', repo_digests=[ref],
                 image_id=json.loads(children[arch])['config']['digest'],
                 release=dict(index_manifest=index, platform_manifest=children[arch]))
    return pins, image


def entry(case, engine, arch, rep):
    is_ref = engine == 'imgproxy'
    cpu, ns, peak = (4000, 100000, 4000) if is_ref else (2000, 50000, 3000)
    nonce = case['rank'] * 130 + ENGINES.index(engine) * 20 + report.ARCHES.index(arch) * 8 + rep
    batches = []
    for i, order in enumerate(balanced_orders(ENGINES, 6)):
        samples = [ns + nonce + j for j in range(4)]
        batches.append(dict(index=i, position=order.index(engine), cpu_usec=cpu, user_usec=cpu // 2,
                            system_usec=cpu // 2, nr_throttled=0, throttled_usec=0, latencies_ns=samples,
                            wall_elapsed_ns=sum(samples) + 50000000))
    output = dict(bytes=900 if is_ref else 1100, sha256=hash_text(engine), mime=MIMES[case['format']],
                  dimensions=case['dimensions'])
    counters = dict(cpu_usec=30000, user_usec=15000, system_usec=15000, nr_throttled=0, throttled_usec=0,
                    memory_peak_bytes=peak, oom_kill=0)
    e = dict(status='success', attempted=True, batches=batches, final_counters=counters, output=output,
             summary={**summarize_batches(batches), 'cgroup_peak_memory_bytes': peak})
    if not is_ref:
        e['pixels_vs_imgproxy'] = {k: dict(mae=0, rmse=0, max_error=0, exact=True, psnr_db=None)
                                   for k in ('black', 'white', 'alpha')}
        e['pixels_vs_imgproxy']['exact_visible_pixels'] = True
    return e


def shard(arch, cases):
    pins, own = release_fixture(arch)
    ref_pins, ref = reference(arch)
    versions = dict(schema_version=1, pixstride=pins, imgproxy=ref_pins, pillow='13.0.0')
    rows = []
    for definition in cases:
        c = copy.deepcopy(definition)
        c.update(engines={engine: entry(c, engine, arch, 1) for engine in ENGINES},
                 status='complete', elapsed_seconds=3.75, preflight_order=list(preflight_order(c)))
        rows.append(c)
    files = {spec['name']: {**{k: v for k, v in spec.items() if k != 'name'},
                            'bytes': 123, 'sha256': hash_text(spec['name'])} for spec in fixture_specs()}
    fixtures = dict(schema_version=1, suite_id=report.SUITE, catalog_sha256=catalog_sha256(), sources=SOURCES,
                    generator=dict(pillow=PILLOW_VERSION), files=files)
    fixtures['corpus_sha256'] = corpus_hash(fixtures)
    return dict(schema_version=3, suite_id=report.SUITE, protocol_version='3.0', mode='pilot', profile='pilot',
                status='complete', campaign_id='1234', workflow_run_id='1234', workflow_run_attempt=1,
                workflow_url='https://github.com/example/pixstride/actions/runs/1234', harness_revision='f'*40,
                harness_dirty=False, versions=versions, catalog_sha256=catalog_sha256(),
                fixtures=fixtures, images=dict(pixstride=own, imgproxy=ref),
                protocol=protocol('pilot'), host=dict(architecture=arch, selected_cpus=[0, 1],
                                                      client_cpus=[2], available_cpus=3),
                repetition=1, shard_index=0, shard_count=100, started_at='2026-11-29T10:00:00+00:00',
                finished_at='2026-11-29T10:01:00+00:00', case_order=[c['id'] for c in rows], cases=rows)


def failure():
    return dict(status='error', attempted=True, batches=[],
                error=dict(type='ValueError', message='HTTP 422', phase='preflight', batch=None))


class V3EvidenceTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.catalog = verify_catalog()
        cls.pilot = smoke_cases(cls.catalog)
        cls.shards = [shard(a, cls.pilot) for a in report.ARCHES]

    def run_pilot(self, shards, **kwargs):
        with patch.object(report, 'verify_catalog', return_value=self.catalog):
            return report.aggregate(((s, hash_text(str(i))) for i, s in enumerate(shards)),
                                    'pilot', self.shards[0]['versions'], **kwargs)

    def test_strict_threshold_and_intersection_across_all_twelve_observations(self):
        self.assertFalse(report.qualified(9000))
        self.assertTrue(report.qualified(9001))
        # Independent loss sets in two modes, two architectures and separate repetitions.
        keys = list(itertools.product(report.ARCHES, report.MODES, (1, 2, 3)))
        definitions = [dict(id=f'c{i}', family='resize') for i in range(10000)]
        scores = {c['id']: report.CaseScore(trials=dict.fromkeys(keys, 0)) for c in definitions}
        for i in range(1000):
            key = keys[0] if i < 500 else keys[-1]
            scores[f'c{i}'].trials[key] = report.PIXELS
        result = report.summarize_cases(definitions, scores, 'measure')
        self.assertEqual(result['passing_percent'], 90.0)
        self.assertFalse(result['qualified'])
        self.assertEqual(result['quarter_lower_all_metrics_cases'], 9000)
        self.assertEqual(result['by_architecture']['arm64']['passing_cases'], 9500)
        self.assertEqual(result['by_mode']['pixstride_default']['passing_cases'], 9500)
        self.assertEqual(result['loss_reasons'], {'pixels': 1000})
        self.assertEqual(len(result['failed_cases_detail']), 1000)
        scores['c999'].trials[keys[-1]] = 0
        result = report.summarize_cases(definitions, scores, 'measure')
        self.assertEqual(result['passing_percent'], 90.01)
        self.assertTrue(result['qualified'])

    def test_full_campaign_and_pilot_coverage_require_exact_cohorts(self):
        complete = set(itertools.product(report.ARCHES, (1, 2, 3), range(100)))
        report.require_cohort_keys(complete, 'measure')
        with self.assertRaisesRegex(ValueError, '599/600'):
            report.require_cohort_keys(complete - {('arm64', 3, 99)}, 'measure')
        for shards in ((self.shards[0],), (self.shards[0], self.shards[0])):
            with self.assertRaisesRegex(ValueError, 'Incomplete|Duplicate'):
                self.run_pilot(shards)

    def test_raw_pilot_recomputes_all_entries_but_never_qualifies(self):
        result = self.run_pilot(self.shards)
        self.assertIsNone(result['qualified'])
        self.assertEqual(result['report_count'], 2)
        self.assertEqual(result['passing_cases'], len(self.pilot))
        self.assertEqual(result['retained_timed_requests'], len(self.pilot)*2*3*24)
        # Every comparable Pixstride object is larger, independent of qualification.
        self.assertEqual(result['encoded_bytes']['arm64']['pixstride_native']['larger'], len(self.pilot))
        self.assertIn('Pilot only', report.markdown(result))

    def test_errors_pixel_budgets_deadlines_and_single_mode_losses_remain_in_denominator(self):
        data = copy.deepcopy(self.shards)
        cases = data[0]['cases']
        cases[0]['engines']['imgproxy'] = failure()
        cases[1]['engines']['pixstride_default'] = failure()
        c = cases[2]['engines']['pixstride_native']
        c['pixels_vs_imgproxy']['alpha'].update(rmse=15, mae=15, exact=False, max_error=15, psnr_db=20*math.log10(17))
        c['pixels_vs_imgproxy']['exact_visible_pixels'] = False
        cases[3]['deadline_exceeded'] = True
        c = data[1]['cases'][4]['engines']['pixstride_native']
        c['summary']['cgroup_peak_memory_bytes'] = c['final_counters']['memory_peak_bytes'] = 3001
        result = self.run_pilot(data)
        self.assertEqual(result['passing_cases'], len(self.pilot) - 5)
        self.assertEqual(result['loss_reasons'], dict(reference_error=1, engine_error=1, pixels=1, deadline=1,
                                                      peak_memory=1))
        self.assertEqual(result['closest_performance_losses'][0]['id'], self.pilot[4]['id'])
        self.assertEqual(result['by_architecture_mode']['arm64']['pixstride_default']['failed_cases'], 0)

    def test_recover_failed_jobs_across_attempts_within_one_run(self):
        first, retry = copy.deepcopy(self.shards)
        retry['workflow_run_attempt'] = 2
        actions = ('1234', 2, first['workflow_url'], first['harness_revision'])
        result = self.run_pilot((first, retry), actions=actions, fixtures_manifest=first['fixtures'])
        self.assertEqual(result['workflow_run_attempts'], [1, 2])
        self.assertEqual([raw['workflow_run_attempt'] for raw in result['raw_reports']], [1, 2])
        with self.assertRaisesRegex(ValueError, 'shared corpus artifact'):
            self.run_pilot((first, retry), actions=actions, fixtures_manifest={'corpus_sha256': 'a'*64})
        for mismatch in (('999', 2, actions[2], actions[3]), ('1234', 1, actions[2], actions[3]),
                         ('1234', 2, actions[2], '0'*40)):
            with self.subTest(mismatch=mismatch), self.assertRaisesRegex(ValueError, 'collecting Actions'):
                self.run_pilot((first, retry), actions=mismatch)
        original = {**retry, 'workflow_run_attempt': 1}
        with self.assertRaisesRegex(ValueError, 'Duplicate'):
            self.run_pilot((first, original, retry), actions=actions)

    def test_full_measured_stream_counts_all_failures_and_keeps_twelve_observations(self):
        # Synthetic outages are cheap to generate for 600 shards and exercise the actual streaming path.
        def reports():
            for arch_idx, arch in enumerate(report.ARCHES):
                template = {**self.shards[arch_idx], 'mode': 'measure', 'profile': 'complete-shard',
                            'protocol': protocol('measure')}
                for rep in (1, 2, 3):
                    for shard_idx in range(100):
                        definitions = self.catalog[shard_idx::100]
                        cases = [{**c, 'engines': {e: failure() for e in ENGINES}, 'status': 'complete',
                                  'elapsed_seconds': .01, 'preflight_order': list(preflight_order(c))}
                                 for c in definitions]
                        raw = {**template, 'repetition': rep, 'shard_index': shard_idx,
                               'cases': cases, 'case_order': [c['id'] for c in cases]}
                        yield raw, hash_text(f'{arch}-{rep}-{shard_idx}')
        with patch.object(report, 'verify_catalog', return_value=self.catalog):
            result = report.aggregate(reports(), 'measure', self.shards[0]['versions'])
        self.assertEqual((result['total_cases'], result['passing_cases'], result['report_count']), (10000, 0, 600))
        self.assertEqual(result['loss_reasons'], {'reference_error': 10000, 'engine_error': 10000})
        self.assertEqual(len(result['failed_cases_detail'][9999]['failed_trials']), 12)
        self.assertFalse(result['qualified'])

    def test_raw_sample_thresholds_for_cpu_p50_p95_and_peak(self):
        c = self.shards[0]['cases'][0]
        own = copy.deepcopy(c['engines']['pixstride_default'])
        ref = c['engines']['imgproxy']
        def score():
            s = report.CaseScore()
            report.score_observation(s, ('amd64', 'pixstride_default', 1), c, own, ref, protocol('measure'), Counter(),
                                     report.raw_metrics(ref))
            return next(iter(s.trials.values())), s.stronger
        self.assertEqual(score()[0], 0)  # Memory equality at 75% is enough.
        for a, b in zip(own['batches'], ref['batches']):
            a['cpu_usec'] = b['cpu_usec']
            a['latencies_ns'] = b['latencies_ns'].copy()
        self.assertEqual(score(), (report.CPU | report.P50 | report.P95, False))
        for a in own['batches']:
            a['latencies_ns'] = [1, 1, 1, 100000000]
            a['cpu_usec'] = ref['batches'][0]['cpu_usec'] * 3 // 4
        self.assertEqual(score(), (report.P95, False))
        for a in own['batches']:
            a['latencies_ns'] = [1]*4
        self.assertEqual(score(), (0, True))
        own['final_counters']['memory_peak_bytes'] += 1
        self.assertEqual(score(), (report.MEMORY, False))

    def test_rejects_mixed_campaign_harness_definition_images_protocol_partial_and_summary(self):
        for change in ('campaign', 'source', 'images', 'corpus', 'catalog', 'case_definition',
                       'order', 'partial', 'protocol', 'summary', 'lifetime_counters', 'pixels', 'copied_samples'):
            with self.subTest(change=change):
                data = copy.deepcopy(self.shards)
                r = data[1]
                c = r['cases'][0]['engines']['pixstride_default']
                if change == 'campaign': r['campaign_id'] = '3456'
                elif change == 'source': r['harness_revision'] = '0'*40
                elif change == 'images': r['images']['pixstride']['image_id'] = 'sha256:'+'e'*64
                elif change == 'corpus': r['fixtures']['corpus_sha256'] = 'a'*64
                elif change == 'catalog': r['catalog_sha256'] = 'a'*64
                elif change == 'case_definition': r['cases'][0]['options'] += '/q:50'
                elif change == 'order': r['case_order'].reverse()
                elif change == 'partial': r['profile'] = 'partial'
                elif change == 'protocol': r['protocol']['warmups'] = 0
                elif change == 'summary': c['summary']['latency_p95_ms'] *= .9
                elif change == 'pixels': c['pixels_vs_imgproxy']['black']['max_error'] = 50
                elif change == 'lifetime_counters': c['final_counters']['cpu_usec'] = 0
                elif change == 'copied_samples':
                    # Counters and labels can be rewritten while the 24 latency samples are replayed.
                    old = data[0]['cases'][0]['engines']['pixstride_default']
                    for left, right in zip(c['batches'], old['batches']):
                        left['latencies_ns'] = right['latencies_ns']
                        left['cpu_usec'] += 1
                    c['summary'].update(summarize_batches(c['batches']))
                with self.assertRaises(ValueError):
                    self.run_pilot(data)

    def test_streamed_json_and_gzip_hash_exact_raw_bytes_and_reject_duplicate_keys(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            payload = b'{"x": 10}\n'
            a, b = root/'report.json', root/'report.json.gz'
            a.write_bytes(payload)
            b.write_bytes(gzip.compress(payload))
            expected = ({'x': 10}, hashlib.sha256(payload).hexdigest())
            self.assertEqual(list(report.report_files((a, b))), [expected]*2)
            a.write_bytes(b'{"x":1,"x":2}')
            with self.assertRaisesRegex(ValueError, 'Duplicate JSON key'):
                list(report.report_files((a,)))


if __name__ == '__main__':
    unittest.main()
