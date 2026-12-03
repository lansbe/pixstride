"""V3 protocol, native release identity, durable case progress and real pilot HTTP samples."""
import contextlib
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'scripts'))
import benchmark_v2_collect
import benchmark_v3 as runner
from benchmark_runtime import ENGINES
import test_benchmark_v2_runner as v2_http


class RunnerV3Tests(unittest.TestCase):
    def run_pilot(self, cases, root, fixture_hash=None):
        args = SimpleNamespace(output=root / 'report.json', mode='pilot', shard_index=0, repetition=1,
                               fixtures=root, campaign_id=None, architecture=None, docker='docker',
                               versions=None, candidate_revision=None, pixstride_image=None)
        images = {product: {'reference': 'test'} for product in ('pixstride', 'imgproxy')}
        with contextlib.ExitStack() as mocks:
            # Replace only native host/registry discovery and select the test's fixture(s).
            mocks.enter_context(patch.dict(runner.os.environ, {'GITHUB_ACTIONS': 'false'}))
            mocks.enter_context(patch.object(runner.sys, 'platform', 'linux'))
            fixture_hash = fixture_hash or runner.load_versions().get('corpus_sha256', 'a' * 64)
            mocks.enter_context(patch.object(runner, 'verify', return_value={'corpus_sha256': fixture_hash}))
            mocks.enter_context(patch.object(runner, 'verify_catalog', return_value=cases))
            mocks.enter_context(patch.object(runner, 'smoke_cases', side_effect=lambda catalog: catalog))
            affinities = [{0, 1, 2}] + [{2}] * len(cases)
            mocks.enter_context(patch.object(runner.os, 'sched_getaffinity', side_effect=affinities, create=True))
            mocks.enter_context(patch.object(runner, 'isolate_client', return_value=contextlib.nullcontext([2])))
            mocks.enter_context(patch.object(runner, 'host_metadata', return_value={}))
            mocks.enter_context(patch.object(runner, 'host_swap_bytes', return_value=2**30))
            docker = mocks.enter_context(patch.object(runner, 'Docker'))
            docker.return_value.run.return_value = '{"Version":"test"}'
            mocks.enter_context(patch.object(runner, 'inspect_images', return_value=images))
            runner.run(args)

    def test_measurement_and_pilot_produce_identical_per_case_sampling(self):
        measure, pilot = (runner.protocol(mode) for mode in ('measure', 'pilot'))
        self.assertEqual((measure['batches'], measure['requests_per_batch'], measure['warmups']), (6, 4, 2))
        self.assertEqual((measure['repetitions'], pilot['repetitions']), (3, 1))
        self.assertEqual({**measure, 'repetitions': 1}, pilot)
        self.assertEqual(measure['case_deadline_seconds'], 600)
        for mode in ('pilot', 'measure', 'preflight'):
            self.assertEqual(runner.protocol(mode, '3.1'), runner.protocol(mode, '3.2'))
        self.assertEqual(runner.protocol('preflight')['requests_per_batch'], 0)
        for mode, shard, rep in [('pilot', 1, 1), ('pilot', 0, 2), ('preflight', 0, 2), ('measure', 0, 4)]:
            with self.subTest(mode=mode, shard=shard, rep=rep), self.assertRaises(ValueError):
                runner.selected_cases([], mode, shard, rep)

    def test_collection_identifies_executing_workflow_commit_and_real_run(self):
        revision = 'a' * 40
        env = {'GITHUB_ACTIONS': 'true', 'GITHUB_SHA': revision, 'GITHUB_RUN_ID': '21108',
               'GITHUB_RUN_ATTEMPT': '2', 'GITHUB_SERVER_URL': 'https://github.com',
               'GITHUB_REPOSITORY': 'example/repository'}
        result = runner.collection_metadata(revision, '21108', env)
        self.assertEqual((result['campaign_id'], result['workflow_run_id'], result['workflow_run_attempt']),
                         ('21108', '21108', 2))
        self.assertEqual(result['workflow_url'], 'https://github.com/example/repository/actions/runs/21108')
        for sha, campaign, override in [('b'*40, None, {}), (revision, '21109', {}),
                                        (revision, None, {'GITHUB_RUN_ATTEMPT': '0'})]:
            with self.assertRaises(ValueError):
                runner.collection_metadata(sha, campaign, {**env, **override})
        local = runner.collection_metadata(revision, None, {})
        self.assertIsNone(local['workflow_run_id'])
        self.assertRegex(local['campaign_id'], r'^local-[0-9a-f]{32}$')

    def test_pinned_corpus_mismatch_is_preserved_before_service_start(self):
        pins = {**runner.load_versions(), 'corpus_sha256': 'a' * 64}
        with tempfile.TemporaryDirectory() as temp, patch.object(runner, 'load_versions', return_value=pins):
            root = Path(temp)
            with self.assertRaisesRegex(ValueError, 'pinned reference corpus'):
                self.run_pilot([], root, fixture_hash='b' * 64)
            report = json.loads((root / 'report.json').read_text())
            self.assertEqual((report['status'], report['cases']), ('interrupted', []))

    def test_imgproxy_pinned_index_platform_config_arch_and_version(self):
        digest = lambda text: 'sha256:' + hashlib.sha256(text.encode()).hexdigest()
        config = 'sha256:' + '9'*64
        child = json.dumps({'schemaVersion': 2, 'config': {'digest': config}})
        index = json.dumps({'schemaVersion': 2, 'manifests': [
            {'digest': digest(child), 'platform': {'os': 'linux', 'architecture': 'arm64'}}]})
        ref = 'example.org/imgproxy:v4.0.25@' + digest(index)
        pins = {'image': ref, 'version': '4.0.25'}
        image = {'reference': ref, 'version': 'imgproxy 4.0.25', 'architecture': 'arm64', 'os': 'linux',
                 'repo_digests': [ref], 'image_id': config, 'release': {'platform_manifest': child, 'index_manifest': index}}
        runner.validate_imgproxy_image(image, pins, 'arm64')
        for change in [{'architecture': 'amd64'}, {'image_id': 'sha256:'+'1'*64}, {'version': '4.0.251'},
                       {'repo_digests': []}, {'release': {**image['release'], 'index_manifest': index + ' '}},
                       {'release': {**image['release'], 'platform_manifest': child + ' '}}]:
            with self.subTest(change=change), self.assertRaises(ValueError):
                runner.validate_imgproxy_image({**image, **change}, pins, 'arm64')

    def test_checkpoints_are_readable_without_rewriting_committed_case_bytes(self):
        stream = io.BytesIO()
        writer = runner.ShardWriter(stream, {'suite_id': 'v3'})
        first = {'id': 'first', 'samples': [1, 2, 3]}
        writer.checkpoint(first, commit=True)
        prefix = stream.getvalue()[:writer.offset]
        for row in [{'id': 'next', 'active': 'a'*5000}, {'id': 'next'}]:
            writer.checkpoint(row)
            self.assertEqual(stream.getvalue()[:len(prefix)], prefix)
            self.assertEqual(json.loads(stream.getvalue()), {'suite_id': 'v3', 'cases': [first, row], 'status': 'running'})
        writer.checkpoint(row, commit=True)
        writer.finish(status='interrupted', failure={'message':'interrupted'})
        self.assertEqual(json.loads(stream.getvalue())['cases'], [first, row])
        self.assertEqual(json.loads(stream.getvalue())['status'], 'interrupted')

    def test_interrupted_collection_persists_partial_case_and_all_previous_cases(self):
        def interrupted(case, *args):
            progress, flush = args[-2:]
            progress.update(case, status='complete' if case['rank'] == 1 else 'interrupted', samples=[1, 2])
            flush()
            if case['rank'] == 2:
                raise KeyboardInterrupt('preserve evidence')
        cases = [dict(rank=i, id=f'case-{i}') for i in range(1, 4)]
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            with patch.object(runner, 'collect', side_effect=interrupted), \
                    patch.object(runner.time, 'monotonic', side_effect=[0, 600, 700, 701]), \
                    self.assertRaises(KeyboardInterrupt):
                self.run_pilot(cases, root)
            report = json.loads((root / 'report.json').read_text())
        self.assertEqual(report['status'], 'interrupted')
        self.assertEqual([(row['id'], row['status']) for row in report['cases']],
                         [('case-1','complete'), ('case-2','interrupted')])
        self.assertIs(report['cases'][0]['deadline_exceeded'], True)
        self.assertEqual(report['cases'][1]['samples'], [1, 2])
        self.assertEqual(report['failure']['type'], 'KeyboardInterrupt')
        with tempfile.TemporaryDirectory() as temp, patch.object(runner.sys, 'platform', 'darwin'):
            output = Path(temp) / 'report.json'
            args = SimpleNamespace(output=output, mode='measure', shard_index=0, repetition=1)
            with self.assertRaisesRegex(ValueError, 'native Linux'):
                runner.run(args)
            self.assertEqual(json.loads(output.read_text())['status'], 'interrupted')

    @unittest.skipUnless(importlib.util.find_spec('PIL'), 'Pillow installed by benchmark CI')
    def test_pilot_runs_24_http_samples_and_retains_refusals_and_cleanup(self):
        case = dict(rank=1, id='pilot', source='input.png', options='', format='png', dimensions=[16,16])
        with v2_http.RunnerV2Tests().boundaries({'pixstride_native': 6}) as (factory, root, closed), \
                patch.object(benchmark_v2_collect, 'Server', side_effect=factory):
            self.run_pilot([case], root)
            report = json.loads((root / 'report.json').read_text())
        self.assertEqual((report['protocol_version'], report['mode'], report['status']), ('3.2', 'pilot', 'complete'))
        entry = report['cases'][0]
        self.assertGreater(entry['elapsed_seconds'], 0)
        self.assertEqual(set(closed), set(ENGINES))
        self.assertTrue(entry['engines']['pixstride_default']['pixels_vs_imgproxy']['exact_visible_pixels'])
        for name in ('pixstride_default', 'imgproxy'):
            engine = entry['engines'][name]
            self.assertEqual([len(b['latencies_ns']) for b in engine['batches']], [4]*6)
            self.assertEqual(engine['summary']['requests'], 24)
            self.assertEqual(engine['final_counters']['cpu_usec'], 28000)  # 1 preflight + 2 warmups + 24 timed.
        failed = entry['engines']['pixstride_native']
        self.assertEqual((failed['status'], failed['error']['phase']), ('error', 'measure'))
        self.assertEqual(len(failed['incomplete_batch']['latencies_ns']), 2)
        self.assertNotIn('summary', failed)
