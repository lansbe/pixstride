"""Candidate images retain the published V3 workload, corpus, decoder and imgproxy proof."""
import copy
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import Mock, call, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'scripts'))
import benchmark_v3 as runner
from benchmark_v3_candidate import assemble, validate_pins


def native_manifests():
    source = dict(revision='b' * 40, tree='c' * 40, dockerfile_sha256='d' * 64, cargo_lock_sha256='e' * 64)
    manifests = []
    for arch, digit in [('amd64', '1'), ('arm64', '2')]:
        image_id = 'sha256:' + digit * 64
        image = dict(reference=image_id, image_id=image_id, architecture=arch, os='linux', candidate=dict(source),
                     repo_digests=[], labels={'org.opencontainers.image.revision': source['revision']})
        manifests.append(dict(schema_version=1, published=False, version='0.8.0', architecture=arch,
                              candidate=dict(source), image=image))
    return manifests, source


def digest(text):
    return 'sha256:' + hashlib.sha256(text.encode()).hexdigest()


class CandidateV3Tests(unittest.TestCase):
    def setUp(self):
        self.canonical = {**runner.load_versions(), 'corpus_sha256': 'c' * 64}
        self.manifests, self.source = native_manifests()

    def test_assembly_preserves_every_canonical_field_and_requires_both_native_builds(self):
        pins = assemble(self.manifests, self.canonical, self.source)
        self.assertEqual(pins['catalog_sha256'], runner.catalog_sha256())
        self.assertEqual({k: pins[k] for k in self.canonical if k != 'pixstride'},
                         {k: v for k, v in self.canonical.items() if k != 'pixstride'})
        self.assertIs(pins['pixstride']['published'], False)
        self.assertEqual(pins['pixstride']['candidate'], self.source)
        self.assertEqual(pins['pixstride']['images'], {m['architecture']: m['image']['image_id'] for m in self.manifests})
        bad_source = {**self.source, 'tree': '0' * 40}
        for manifests, source in [([self.manifests[0]], self.source), (self.manifests * 2, self.source),
                                  ([self.manifests[0]] * 2, self.source), (self.manifests, bad_source),
                                  (self.manifests, None)]:
            with self.subTest(source=source, count=len(manifests)), self.assertRaises(ValueError):
                assemble(manifests, self.canonical, source)
        with self.assertRaisesRegex(ValueError, 'canonical corpus hash'):
            assemble(self.manifests, {k: v for k, v in self.canonical.items() if k != 'corpus_sha256'}, self.source)

    def test_explicit_versions_reject_comparator_catalog_corpus_decoder_and_release_substitutions(self):
        pins = assemble(self.manifests, self.canonical, self.source)
        with tempfile.TemporaryDirectory() as temp:
            default, chosen = (Path(temp) / name for name in ('release.json', 'chosen.json'))
            default.write_text(json.dumps(self.canonical))
            with patch.object(runner, 'VERSIONS', default):
                chosen.write_text(json.dumps(pins))
                self.assertEqual(runner.load_versions(chosen), pins)
                for change in [{'pillow': '12.0.0'}, {'corpus_sha256': 'd' * 64}, {'catalog_sha256': 'a' * 64},
                               {'imgproxy': {**pins['imgproxy'], 'image': 'mutable:latest'}},
                               {'pixstride': {**pins['pixstride'], 'release': {}}}, {'schema_version': True}]:
                    chosen.write_text(json.dumps({**pins, **change}))
                    with self.subTest(changes=list(change)), self.assertRaises(ValueError):
                        runner.load_versions(chosen)
                chosen.write_text(json.dumps({**self.canonical, 'pixstride': {**self.canonical['pixstride'],
                                                                            'revision': self.source['revision']}}))
                with self.assertRaisesRegex(ValueError, 'committed release pins'):
                    runner.load_versions(chosen)
                default.write_text(json.dumps({**self.canonical, 'catalog_sha256': 'd' * 64}))
                with self.assertRaisesRegex(ValueError, 'catalog lock'):
                    runner.load_versions()
        aliased = copy.deepcopy(pins)
        aliased['pixstride']['images']['arm64'] = aliased['pixstride']['images']['amd64']
        with self.assertRaises(ValueError):
            validate_pins(aliased, self.canonical)

    def test_candidate_requires_matching_image_source_and_harness_before_inspection(self):
        pins = assemble(self.manifests, self.canonical, self.source)
        revision = self.source['revision']
        native = pins['pixstride']['images']['arm64']
        for selected, head, given, image in [(pins, revision, revision, None), (pins, revision, None, native),
                (pins, 'c' * 40, revision, native), (pins, revision, 'a' * 40, native),
                (pins, revision, revision, pins['pixstride']['images']['amd64']),
                (self.canonical, revision, revision, None), (self.canonical, revision, None, native)]:
            docker = Mock()
            with self.subTest(given=given, head=head, image=image), self.assertRaises(ValueError):
                runner.inspect_images(docker, 'owner', selected, 'arm64', head, given, image)
            docker.image.assert_not_called()

    def test_candidate_uses_local_id_and_independently_authenticates_imgproxy_oci_bytes(self):
        candidate = self.manifests[1]['image']
        child = json.dumps({'schemaVersion': 2, 'config': {'digest': 'sha256:' + '3' * 64}})
        index = json.dumps({'schemaVersion': 2, 'manifests': [{'digest': digest(child),
                            'platform': {'architecture': 'arm64', 'os': 'linux'}}]})
        ref = 'example.org/imgproxy:v4.0.25@' + digest(index)
        baseline = {**self.canonical, 'imgproxy': dict(version='4.0.25', image=ref)}
        pins = assemble(self.manifests, baseline, self.source)
        competitor = dict(architecture='arm64', os='linux', reference=ref, repo_digests=[ref],
                          image_id='sha256:' + '3' * 64)
        rev = self.source['revision']
        for version, label in [('0.8.0', rev), ('0.7.0', rev), ('0.8.0', 'd' * 40)]:
            docker = Mock()
            native = {**candidate, 'labels': {'org.opencontainers.image.revision': label}}
            docker.image.side_effect = [native, dict(competitor)]
            docker.probe.side_effect = [json.dumps({'version': version}), 'imgproxy v4.0.25']
            docker.manifest.side_effect = [index.encode(), child.encode()]
            with self.subTest(version=version, label=label):
                if version != '0.8.0' or label != rev:
                    with self.assertRaises(ValueError):
                        runner.inspect_images(docker, 'owner', pins, 'arm64', rev, rev, candidate['image_id'])
                    continue
                result = runner.inspect_images(docker, 'owner', pins, 'arm64', rev, rev, candidate['image_id'])
                self.assertEqual(docker.image.call_args_list, [call(candidate['image_id'], rev), call(ref)])
                self.assertEqual(result['pixstride']['candidate'], self.source)
                self.assertNotIn('release', result['pixstride'])
                self.assertEqual(result['imgproxy']['release'], dict(index_manifest=index, platform_manifest=child))
