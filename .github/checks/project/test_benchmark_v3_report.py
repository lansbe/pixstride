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
from benchmark_v3_candidate import assemble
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
    versions.update(catalog_sha256=catalog_sha256(), corpus_sha256=fixtures['corpus_sha256'])
    return dict(schema_version=3, suite_id=report.SUITE, protocol_version='3.0', mode='pilot', profile='pilot',
                status='complete', campaign_id='1234', workflow_run_id='1234', workflow_run_attempt=1,
                workflow_url='https://github.com/example/pixstride/actions/runs/1234', harness_revision='f'*40,
                harness_dirty=False, versions=versions, catalog_sha256=catalog_sha256(),
                fixtures=fixtures, images=dict(pixstride=own, imgproxy=ref),
                protocol=protocol('pilot', '3.0'), host=dict(architecture=arch, selected_cpus=[0, 1],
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

    def setUp(self):
        directory = self.enterContext(tempfile.TemporaryDirectory())
        canonical = Path(directory) / 'versions-v3.json'
        canonical.write_text(json.dumps(self.shards[0]['versions']))
        self.enterContext(patch.object(report, 'PINS', canonical))

    def run_pilot(self, shards, pins=None, **kwargs):
        with patch.object(report, 'verify_catalog', return_value=self.catalog):
            return report.aggregate(((s, hash_text(str(i))) for i, s in enumerate(shards)),
                                    'pilot', pins or self.shards[0]['versions'], **kwargs)

    def candidate_cohort(self):
        data = copy.deepcopy(self.shards)
        committed = data[0]['versions']
        revision = data[0]['harness_revision']
        source = dict(revision=revision, tree='9'*40, dockerfile_sha256='a'*64, cargo_lock_sha256='b'*64)
        manifests = []
        for r in data:
            arch = r['host']['architecture']
            image_id = 'sha256:' + hash_text('private-' + arch)
            inspected = dict(reference=image_id, image_id=image_id, architecture=arch, os='linux', repo_digests=[],
                             labels={'org.opencontainers.image.revision': revision}, candidate=dict(source))
            manifests.append(dict(schema_version=1, published=False, architecture=arch, version='0.8.0',
                                  candidate=dict(source), image=inspected))
            r['images']['pixstride'] = {**inspected, 'capabilities': {'version': '0.8.0'}}
        pins = assemble(manifests, committed, source)
        for r in data:
            r['versions'] = copy.deepcopy(pins)
        return data, pins, revision

    def test_published_pins_must_match_the_harness_even_if_shards_agree(self):
        original = self.shards[0]['versions']
        for change in ('product', 'comparator', 'catalog', 'corpus', 'missing_pin', 'schema'):
            with self.subTest(change=change):
                pins = copy.deepcopy(original)
                if change == 'product': pins['pixstride']['image'] = 'example.org/other@sha256:' + 'f'*64
                elif change == 'comparator': pins['imgproxy']['image'] = 'example.org/other@sha256:' + 'f'*64
                elif change == 'catalog': pins['catalog_sha256'] = 'b'*64
                elif change == 'corpus': pins['corpus_sha256'] = 'b'*64
                elif change == 'missing_pin': del pins['catalog_sha256']
                elif change == 'schema': pins['schema_version'] = True
                rows = [{**r, 'versions': pins} for r in self.shards]
                with self.assertRaisesRegex(ValueError, 'committed release pins'):
                    self.run_pilot(rows, pins)
        bad_catalog = {**original, 'catalog_sha256': 'b'*64}
        report.PINS.write_text(json.dumps(bad_catalog))
        with self.assertRaisesRegex(ValueError, 'catalog lock'):
            self.run_pilot([{**r, 'versions': bad_catalog} for r in self.shards], bad_catalog)

    def resource_cohort(self, version):
        data = copy.deepcopy(self.shards)
        for shard in data:
            shard.update(protocol_version=version, protocol=protocol('pilot', version))
            shard['host']['swap_total_bytes'] = 2**30
            for case in shard['cases']:
                for engine, entry in case['engines'].items():
                    value = 4 if engine == 'imgproxy' else 3
                    entry['resources'] = dict(io_before={}, swap_peak_bytes=value,
                        io_after={'8:0': dict(disk='8:0', read=value, write=value)})
        return data

    def test_resource_qualification_requires_each_metric_in_every_trial(self):
        data = self.resource_cohort('3.1')
        engine = data[1]['cases'][0]['engines']
        for entry in engine.values():
            entry['resources']['swap_peak_bytes'] = 0
        data[0]['cases'][1]['engines']['imgproxy']['resources']['io_before'] = None
        entry = data[1]['cases'][2]['engines']['pixstride_native']
        for batch in entry['batches']:
            batch['cpu_usec'] = 3001
        entry['summary'].update(summarize_batches(entry['batches']))
        result = self.run_pilot(data)
        self.assertEqual(result['passing_cases'], len(self.pilot) - 3)
        card = result['resource_scorecard']
        self.assertEqual(card['metrics']['swap_peak_bytes']['ties'], 1)
        self.assertEqual(card['metrics']['disk_write_bytes']['unavailable'], 1)
        self.assertEqual(card['metrics']['cpu_per_request']['quarter_wins'], len(self.pilot) - 1)
        self.assertEqual(card['all_strict_wins'], len(self.pilot) - 2)
        self.assertEqual(card['joint_win_ceiling'], len(self.pilot) - 1)
        self.assertEqual(card['reference_zero_cases']['swap_peak_bytes'], 1)
        self.assertIn('Peak swap', report.markdown(result))
        with self.assertRaisesRegex(ValueError, 'Mixed V3 protocol'):
            self.run_pilot([data[0], self.shards[1]])
        data[1]['host']['swap_total_bytes'] = 0
        with self.assertRaisesRegex(ValueError, 'host swap'):
            self.run_pilot(data)

    def test_zero_pairs_pass_only_when_all_other_pairs_meet_the_margin(self):
        data = self.resource_cohort('3.1')
        def swap(arch, case, reference, own):
            for engine, entry in data[arch]['cases'][case]['engines'].items():
                entry['resources']['swap_peak_bytes'] = reference if engine == 'imgproxy' else own

        # Case 0 mixes zero pairs with 3/4 reductions. Case 1 has only zero pairs.
        for arch, index in [(1, 0), (0, 1), (1, 1)]:
            for entry in data[arch]['cases'][index]['engines'].values():
                entry['resources'].update(swap_peak_bytes=0, io_after={})
        swap(1, 2, 4, 4)
        swap(1, 3, 0, 1)
        data[0]['cases'][4]['engines']['imgproxy']['resources']['io_before'] = None
        swap(0, 5, 0, 0)
        swap(1, 5, 8, 7)
        # A zero pair cannot rescue an expired case.
        swap(0, 6, 0, 0)
        data[0]['cases'][6]['deadline_exceeded'] = True
        original = self.run_pilot(data)
        self.assertEqual(original['passing_cases'], 1)
        rescored = self.run_pilot(data, rescore_as='3.2')
        self.assertEqual((rescored['protocol_version'], rescored['scoring_protocol_version']), ('3.1', '3.2'))
        for field in ('raw_reports', 'workflow_run_id', 'harness_revision', 'paired_performance'):
            self.assertEqual(rescored[field], original[field])
        self.assertIn('Rescored V3.1 pilot (V3.2 rules)', report.markdown(rescored))
        self.assertEqual(rescored['passing_cases'], 3)
        self.assertEqual(rescored['quarter_lower_all_metrics_cases'], original['quarter_lower_all_metrics_cases'])
        self.assertEqual(rescored['loss_reasons'], dict(swap_peak_bytes=3, disk_read_bytes=1,
                         disk_write_bytes=1, resource_unavailable=1, deadline=1))
        card = rescored['resource_scorecard']
        self.assertEqual(card['strict_win_ceiling'], 3)
        self.assertEqual(card['all_strict_wins'], 1)
        metrics = card['metrics']
        for name in ('swap_peak_bytes', 'disk_read_bytes', 'disk_write_bytes'):
            self.assertEqual(metrics[name]['zero_zero_accepted'], 2)
            self.assertEqual(metrics[name]['required_passes'], 2 + metrics[name]['quarter_wins'])
            self.assertEqual(metrics[name]['invalid'], 1)
        self.assertEqual(metrics['swap_peak_bytes']['ties'], 2)
        self.assertEqual(metrics['swap_peak_bytes']['regressions'], 1)
        self.assertEqual(metrics['disk_read_bytes']['unavailable'], 1)
        for name in ('cpu_per_request', 'peak_memory', 'latency_p50', 'latency_p95', 'encoded_bytes'):
            self.assertNotIn('zero_zero_accepted', metrics[name])
        native = self.run_pilot([{**s, 'protocol_version': '3.2'} for s in data])
        self.assertEqual(native['resource_scorecard'], card)
        self.assertEqual(native['passing_cases'], rescored['passing_cases'])
        self.assertNotIn('Rescored', report.markdown(native))

    def test_only_timed_v31_evidence_can_be_rescored_as_v32(self):
        for version, mode, scoring in [('3.0', 'pilot', '3.2'), ('3.1', 'preflight', '3.2'),
                                       ('3.2', 'pilot', '3.2'), ('3.1', 'pilot', '3.0')]:
            with self.subTest(version=version, mode=mode, scoring=scoring), \
                    self.assertRaisesRegex(ValueError, 'Rescoring requires timed V3.1'):
                data = ({**self.shards[0], 'protocol_version': version}, 'a'*64)
                report.aggregate([data], mode, rescore_as=scoring)

    def test_historical_published_pins_replay_from_their_original_baseline(self):
        old = {k: v for k, v in self.shards[0]['versions'].items() if k not in ('catalog_sha256', 'corpus_sha256')}
        report.PINS.write_text(json.dumps(old))
        replay = self.run_pilot([{**r, 'versions': old} for r in self.shards], old)
        self.assertEqual(replay['passing_cases'], len(self.pilot))
        self.assertEqual(replay['versions'], old)

    def test_only_explicit_candidate_profile_accepts_independent_native_pins(self):
        data, pins, revision = self.candidate_cohort()
        result = self.run_pilot(data, pins, candidate_revision=revision, fixtures_manifest=data[0]['fixtures'])
        self.assertEqual(result['target_kind'], 'unreleased-candidate')
        self.assertEqual(result['passing_cases'], len(self.pilot))
        self.assertIsNone(result['candidate_qualified'])
        self.assertIsNone(result['qualified'])
        self.assertIn('Unreleased candidate', report.markdown(result))
        self.assertIn(revision, report.markdown(result))
        for rows, selected, supplied_sha in [(data, pins, None), (data, pins, '7'*40),
                                              (data, self.shards[0]['versions'], revision),
                                              (self.shards, pins, revision)]:
            with self.subTest(sha=supplied_sha), self.assertRaises(ValueError):
                self.run_pilot(rows, selected, candidate_revision=supplied_sha)
        release = self.run_pilot(self.shards)
        self.assertNotIn('candidate_qualified', release)
        self.assertNotIn('Unreleased candidate', report.markdown(release))

    def test_candidate_source_platform_and_committed_policy_substitutions_fail(self):
        templates, pins, revision = self.candidate_cohort()
        for change in ('known-corpus', 'catalog', 'reference', 'source', 'label', 'image', 'version',
                       'published', 'harness', 'architecture', 'generated-pins'):
            with self.subTest(change=change):
                data = copy.deepcopy(templates)
                selected = copy.deepcopy(pins)
                r = data[1]
                own = r['images']['pixstride']
                if change == 'known-corpus': selected['corpus_sha256'] = 'a'*64
                elif change == 'catalog': selected['catalog_sha256'] = 'b'*64
                elif change == 'reference': selected['imgproxy']['version'] = '4.0.250'
                elif change == 'source': own['candidate']['tree'] = 'b'*40
                elif change == 'label': own['labels']['org.opencontainers.image.revision'] = 'b'*40
                elif change == 'image': own['image_id'] = 'sha256:' + '8'*64
                elif change == 'version': own['capabilities']['version'] = '9.0.0'
                elif change == 'published': own['release'] = {'version': '0.8.0'}
                elif change == 'harness': r['harness_revision'] = 'c'*40
                elif change == 'architecture': own['architecture'] = 'amd64'
                elif change == 'generated-pins':
                    # A shard cannot supply its own source identity in place of both build manifests.
                    r['versions']['pixstride']['candidate']['tree'] = own['candidate']['tree'] = 'b'*40
                if change in ('known-corpus', 'catalog', 'reference'):
                    for item in data:
                        item['versions'] = selected
                with self.assertRaises(ValueError):
                    self.run_pilot(data, selected, candidate_revision=revision)

    def test_passing_measured_candidate_has_a_separate_qualification(self):
        # Exercise the normal reducer with a small catalog and every architecture, mode and repetition.
        data, pins, revision = self.candidate_cohort()
        def reports():
            for template in data:
                arch = template['host']['architecture']
                for rep in range(1, 4):
                    cases = [{**c, 'engines': {e: entry(c, e, arch, rep) for e in ENGINES}} for c in self.pilot]
                    for raw in cases:
                        raw.update(status='complete', elapsed_seconds=3.75, preflight_order=list(preflight_order(raw)))
                    yield {**template, 'shard_count': 1, 'repetition': rep, 'cases': cases, 'mode': 'measure',
                           'protocol': protocol('measure', '3.0'), 'profile': 'complete-shard'}, hash_text(f'{arch}:{rep}')
        with patch.object(report, 'CASE_COUNT', len(self.pilot)), patch.object(report, 'SHARDS', 1), \
                patch.object(report, 'verify_catalog', return_value=self.pilot), \
                patch.object(report, 'select_shard', return_value=self.pilot):
            result = report.aggregate(reports(), 'measure', pins, candidate_revision=revision)
        self.assertTrue(result['candidate_qualified'])
        self.assertIsNone(result['qualified'])
        native = result['paired_performance']['by_architecture_mode']['arm64']['pixstride_native']
        self.assertEqual(native['used_trial_pairs'], 3 * len(self.pilot))
        self.assertIn('The unreleased candidate met the threshold', report.markdown(result))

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

    def test_inclusive_95_percent_needs_the_same_cases_on_every_metric(self):
        self.assertFalse(report.qualified(9499, 95))
        self.assertTrue(report.qualified(9500, 95))
        scores = {str(i): report.CaseScore(trials={('amd64', 'pixstride_native', 1): 0},
                  resource_flags=dict.fromkeys(report.resources.METRICS, 0)) for i in range(20)}
        scores['0'].resource_flags['cpu_per_request'] = report.resources.BELOW_MARGIN
        scores['1'].resource_flags['peak_memory'] = report.resources.BELOW_MARGIN
        card = report.resources.scorecard(scores, report.PIXELS, '3.2', 'measure', 95)
        self.assertTrue(card['metrics']['cpu_per_request']['qualified'])
        self.assertTrue(card['metrics']['peak_memory']['qualified'])
        scores['1'].resource_flags['cpu_per_request'] = report.resources.BELOW_MARGIN
        card = report.resources.scorecard(scores, report.PIXELS, '3.2', 'measure', 95)
        self.assertFalse(card['metrics']['cpu_per_request']['qualified'])
        self.assertEqual(report.resources.minimum_cases(21, 95), 20)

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
        self.assertIn('Paired CPU, latency and peak memory', report.markdown(result))
        sample = result['paired_performance']['by_architecture_mode']['amd64']['pixstride_default']
        self.assertEqual((sample['included_cases'], sample['used_trial_pairs']), (len(self.pilot), len(self.pilot)))
        self.assertEqual(sample['metrics']['cpu_ms_per_request']['pixstride']['p50'], .5)
        self.assertEqual(sample['metrics']['cgroup_peak_mib']['pixstride']['p50'], 3000 / 2**20)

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
        sample = result['paired_performance']['by_architecture_mode']
        # Reference, deadline and pixel failures exclude three amd64 native cases. Memory losses remain measurable.
        self.assertEqual(sample['amd64']['pixstride_native']['excluded_cases'], 3)
        self.assertEqual(sample['arm64']['pixstride_native']['excluded_cases'], 0)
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
                            'protocol': protocol('measure', '3.0')}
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
        sample = result['paired_performance']['by_architecture_mode']['arm64']['pixstride_native']
        self.assertEqual((sample['included_cases'], sample['total_trial_pairs']), (0, 30000))
        self.assertIsNone(sample['metrics']['latency_p95_ms']['pixstride_to_imgproxy']['p90'])

    def test_performance_units_case_weighting_and_within_repetition_ratios(self):
        case = self.shards[0]['cases'][0]
        settings = protocol('measure', '3.0')
        def measured(template, value):
            e = copy.deepcopy(template)
            for b in e['batches']:
                b['cpu_usec'] = value * 4000
                b['latencies_ns'] = [value * 1_000_000] * 3 + [value * 2_000_000]
            e['final_counters']['memory_peak_bytes'] = value * 2**20
            return e
        scores = {}
        for i, samples in enumerate([[(2, 2), (4, 100), (100, 10)],
                                     [(12, 6), (12, 6), (12, 6)],
                                     [(500, 1), (500, 1), (None, 1)]]):
            scores[i] = report.CaseScore()
            for rep, (a, b) in enumerate(samples, 1):
                own = measured(case['engines']['pixstride_default'], a) if a else failure()
                ref = measured(case['engines']['imgproxy'], b)
                report.score_observation(scores[i], ('amd64', 'pixstride_default', rep), case, own, ref, settings,
                                         Counter(), report.raw_metrics(ref))
        row = report.paired_performance(scores, settings)['by_architecture_mode']['amd64']['pixstride_default']
        self.assertEqual((row['used_trial_pairs'], row['usable_trial_pairs'], row['total_trial_pairs']), (6, 8, 9))
        self.assertEqual((row['included_cases'], row['excluded_cases']), (2, 1))
        for metric, values in row['metrics'].items():
            scale = 2 if metric == 'latency_p95_ms' else 1
            self.assertEqual(values['pixstride'], {'p50': 4 * scale, 'p90': 12 * scale})
            self.assertEqual(values['imgproxy'], {'p50': 6 * scale, 'p90': 10 * scale})
            # The median of the first case's individual ratios is 1, while its ratio of medians would be 0.4.
            self.assertEqual(values['pixstride_to_imgproxy'], {'p50': 1, 'p90': 2})

    def test_raw_sample_thresholds_for_cpu_p50_p95_and_peak(self):
        c = self.shards[0]['cases'][0]
        own = copy.deepcopy(c['engines']['pixstride_default'])
        ref = c['engines']['imgproxy']
        def score():
            s = report.CaseScore()
            report.score_observation(s, ('amd64', 'pixstride_default', 1), c, own, ref, protocol('measure', '3.0'), Counter(),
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
