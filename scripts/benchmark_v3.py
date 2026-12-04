#!/usr/bin/env python3
"""Run a published or unreleased Pixstride image against the frozen V3 corpus on native Linux."""
import argparse
import contextlib
import datetime as dt
import json
import os
from pathlib import Path
import re
import signal
import subprocess
import sys
import time
import uuid

from benchmark import host_metadata, isolate_client, write_report
from benchmark_fixtures import PILLOW_VERSION, ROOT
from benchmark_release import capture_release, identity, manifest, platform
from benchmark_runtime import Docker, architecture, require_native_image
from benchmark_v2 import protocol as v2_protocol
from benchmark_v2_candidate import validate_image as validate_candidate_image
from benchmark_v2_collect import collect
from benchmark_v3_candidate import VERSIONS, validate_pins as validate_candidate_pins
from benchmark_v3_catalog import SHARDS, SUITE, catalog_sha256, select_shard, smoke_cases, verify_catalog
from benchmark_v3_fixtures import verify
from benchmark_v3_resources import SWAP_BYTES, host_swap_bytes
from release_policy import version_key

CASE_DEADLINE_SECONDS = 600
PROTOCOL_VERSION = '3.2'
SUPPORTED_PROTOCOLS = ('3.0', '3.1', PROTOCOL_VERSION)


def protocol(mode, version=PROTOCOL_VERSION):
    if version not in SUPPORTED_PROTOCOLS:
        raise ValueError('Unknown V3 protocol version')
    if mode not in ('pilot', 'measure', 'preflight'):
        raise ValueError('Unknown V3 mode')
    timed = mode != 'preflight'
    resources = (dict(swap_bytes=SWAP_BYTES, disk_scope='cgroup io.stat bytes after warmup through final batch',
                      swap_scope='fresh container lifetime memory.swap.peak') if timed and version != '3.0' else {})
    return {**resources, **v2_protocol('measure' if timed else 'preflight', '2.3'),
            'warmups': 2 if timed else 0, 'requests_per_batch': 4 if timed else 0,
            'engine_schedule': 'all six permutations once', 'case_deadline_seconds': CASE_DEADLINE_SECONDS,
            'case_order': 'ascending frozen nominal work rank',
            'repetitions': 3 if mode == 'measure' else 1}


def selected_cases(cases, mode, shard_index, repetition):
    if type(repetition) is not int or not 1 <= repetition <= protocol(mode)['repetitions']:
        raise ValueError('Invalid repetition for the selected V3 mode')
    if mode == 'pilot':
        if type(shard_index) is not int or shard_index != 0:
            raise ValueError('The fixed V3 pilot runs as shard 0')
        return smoke_cases(cases)
    return select_shard(cases, shard_index)


def collection_metadata(revision, campaign_id, environment):
    if environment.get('GITHUB_ACTIONS') != 'true':
        return dict(campaign_id=campaign_id or 'local-' + uuid.uuid4().hex, workflow_run_id=None,
                    workflow_run_attempt=None, workflow_url=None)
    run_id = environment.get('GITHUB_RUN_ID', '')
    attempt = environment.get('GITHUB_RUN_ATTEMPT', '')
    url = (environment.get('GITHUB_SERVER_URL', '') + '/' + environment.get('GITHUB_REPOSITORY', '')
           + '/actions/runs/' + run_id)
    if (revision != environment.get('GITHUB_SHA') or not re.fullmatch(r'[1-9][0-9]*', run_id)
            or not re.fullmatch(r'[1-9][0-9]*', attempt) or campaign_id not in (None, run_id)
            or not re.fullmatch(r'https://[^/\s]+/[^/\s]+/[^/\s]+/actions/runs/[0-9]+', url)):
        raise ValueError('V3 campaign must identify the executing Actions run and checked-out commit')
    return dict(campaign_id=run_id, workflow_run_id=run_id, workflow_run_attempt=int(attempt), workflow_url=url)


def load_versions(path=None):
    pins = json.loads(VERSIONS.read_text())
    if (pins['schema_version'] != 1 or pins['pillow'] != PILLOW_VERSION
            or pins['pixstride'].get('published') is not True
            or not re.fullmatch(r'[^\s@]+@sha256:[0-9a-f]{64}', pins['imgproxy']['image'])):
        raise ValueError('V3 requires the published image pins and fixed decoder')
    if 'catalog_sha256' in pins and pins['catalog_sha256'] != catalog_sha256():
        raise ValueError('V3 published baseline differs from the catalog lock')
    identity(pins['pixstride'])
    version_key(pins['imgproxy']['version'])
    if path is not None:
        selected = json.loads(Path(path).read_text())
        if selected['pixstride'].get('published') is False:
            return validate_candidate_pins(selected, pins)
        if type(selected['schema_version']) is not int or selected != pins:
            raise ValueError('Published V3 collection requires the committed release pins')
    return pins


def validate_imgproxy_image(image, pins, arch):
    require_native_image(image['architecture'], image['os'], arch)
    digest = pins['image'].rsplit('@', 1)[-1]
    if (image['reference'] != pins['image'] or image.get('candidate') is not None
            or not any(ref.rsplit('@', 1)[-1] == digest for ref in image['repo_digests'])
            or not re.search(r'(?<![0-9.])' + re.escape(pins['version']) + r'(?![0-9.])', image['version'])):
        raise ValueError('Inspected imgproxy image/version differs from the published pins')
    proof = image['release']
    _, index = manifest(proof['index_manifest'], digest)
    _, child = manifest(proof['platform_manifest'], platform(index, image))
    if not re.fullmatch(r'sha256:[0-9a-f]{64}', image['image_id']) or child['config']['digest'] != image['image_id']:
        raise ValueError('Inspected imgproxy config differs from the native platform manifest')


def inspect_images(docker, owner, pins, arch, harness_revision=None, candidate_revision=None, pixstride_image=None):
    product = pins['pixstride']
    if product['published']:
        if candidate_revision is not None or pixstride_image is not None:
            raise ValueError('Published V3 collection cannot accept candidate image arguments')
        own = docker.image(product['image'])
    else:
        if (candidate_revision != harness_revision or candidate_revision != product['candidate']['revision']
                or pixstride_image != product['images'][arch]):
            raise ValueError('V3 candidate arguments must match the checkout, source revision and native image pin')
        own = docker.image(pixstride_image, candidate_revision)
    own['capabilities'] = json.loads(docker.probe(own['reference'], ['capabilities'], owner, 'pixstride'))
    if product['published']:
        capture_release(docker, own, product)
    else:
        validate_candidate_image(own, product, harness_revision, arch)
    ref = docker.image(pins['imgproxy']['image'])
    ref['version'] = docker.probe(ref['reference'], ['imgproxy', 'version'], owner, 'imgproxy')
    index_text, index = manifest(docker.manifest(ref['reference']), ref['reference'].rsplit('@', 1)[1])
    digest = platform(index, ref)
    child_ref = ref['reference'].split('@')[0] + '@' + digest
    child_text, _ = manifest(docker.manifest(child_ref), digest)
    ref['release'] = dict(index_manifest=index_text, platform_manifest=child_text)
    validate_imgproxy_image(ref, pins['imgproxy'], arch)
    return {'pixstride': own, 'imgproxy': ref}


def encoded(value):
    return json.dumps(value, separators=(',', ':'), allow_nan=False).encode()


class ShardWriter:
    """Keep a readable JSON document at each checkpoint. Completed case bytes are immutable."""

    def __init__(self, stream, metadata):
        self.stream = stream
        self.stream.write(encoded(metadata)[:-1] + b',"cases":[')
        self.offset = self.stream.tell()
        self.length = self.offset
        self.has_cases = False
        self.finish(status='running')

    def _replace_tail(self, tail):
        # Use one write, even when the active case shrinks (e.g. removing its phase on cleanup).
        # JSON permits trailing whitespace. The next case reuses those bytes.
        self.stream.seek(self.offset)
        size = max(self.length - self.offset, len(tail))
        self.stream.write(tail.ljust(size))
        self.stream.flush()
        self.length = self.offset + size

    def checkpoint(self, case, *, commit=False):
        entry = (b',' if self.has_cases else b'') + encoded(case)
        self._replace_tail(entry + b'],"status":"running"}\n')
        if commit:
            self.offset += len(entry)
            self.has_cases = True

    def finish(self, **outcome):
        self._replace_tail(b'],' + encoded(outcome)[1:] + b'\n')


def now():
    return dt.datetime.now(dt.timezone.utc).isoformat()


def interrupted(error):
    return dict(status='interrupted', finished_at=now(),
                failure=dict(type=type(error).__name__, message=str(error)[:2000]))


@contextlib.contextmanager
def handle_termination():
    def terminate(*_):
        raise KeyboardInterrupt('Received SIGTERM')
    previous = signal.signal(signal.SIGTERM, terminate)
    try:
        yield
    finally:
        signal.signal(signal.SIGTERM, previous)


def collect_shard(writer, cases, docker, images, fixtures, cpus, client, owner, mode, settings):
    collection_mode = 'preflight' if mode == 'preflight' else 'measure'
    for index, case in enumerate(cases):
        if sorted(os.sched_getaffinity(0)) != client:
            raise ValueError('The client CPU affinity changed during collection')
        print(f'{index + 1}/{len(cases)} rank={case["rank"]} {case["id"]}', flush=True)
        progress = {**case, 'status': 'running'}
        started = time.monotonic()
        try:
            collect(case, docker, images, fixtures, cpus, owner, index, settings, collection_mode,
                    progress, lambda: writer.checkpoint(progress))
        finally:
            progress['elapsed_seconds'] = time.monotonic() - started
            if progress['elapsed_seconds'] >= settings['case_deadline_seconds']:
                progress['deadline_exceeded'] = True
            writer.checkpoint(progress, commit=True)


def run(args):
    settings = protocol(args.mode)
    meta = dict(schema_version=3, protocol_version=PROTOCOL_VERSION, suite_id=SUITE, mode=args.mode,
                profile='pilot' if args.mode == 'pilot' else 'complete-shard', repetition=args.repetition,
                shard_index=args.shard_index, shard_count=SHARDS, started_at=now(), protocol=settings)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    writer = None
    with handle_termination(), contextlib.ExitStack() as output:
        try:
            if sys.platform != 'linux':
                raise ValueError('V3 measurement requires native Linux')
            arch = architecture()
            if args.architecture and args.architecture != arch:
                raise ValueError('Requested and actual native architectures differ')
            revision = subprocess.check_output(['git', '-C', str(ROOT), 'rev-parse', 'HEAD'], text=True).strip()
            dirty = bool(subprocess.check_output(['git', '-C', str(ROOT), 'status', '--porcelain']))
            meta.update(harness_revision=revision, harness_dirty=dirty,
                        **collection_metadata(revision, args.campaign_id, os.environ))
            if dirty and os.environ.get('GITHUB_ACTIONS') == 'true':
                raise ValueError('The Actions harness checkout must be clean')
            pins = load_versions(args.versions)
            meta.update(versions=pins, catalog_sha256=catalog_sha256(), fixtures=verify(args.fixtures))
            if 'corpus_sha256' in pins and pins['corpus_sha256'] != meta['fixtures']['corpus_sha256']:
                raise ValueError('V3 fixture bytes differ from the pinned reference corpus')
            cases = selected_cases(verify_catalog(), args.mode, args.shard_index, args.repetition)
            meta['case_order'] = [case['id'] for case in cases]
            available = sorted(os.sched_getaffinity(0))
            cpus = available[:2]
            docker = Docker(args.docker)
            owner = uuid.uuid4().hex[:12]
            with isolate_client(cpus) as client:
                meta['host'] = host_metadata(cpus, available, client)
                if 'swap_bytes' in settings:
                    meta['host']['swap_total_bytes'] = host_swap_bytes()
                    if meta['host']['swap_total_bytes'] < settings['swap_bytes']:
                        raise ValueError('Timed V3 resource measurement requires at least 1 GiB of host swap for both services')
                meta['host']['docker'] = json.loads(docker.run('version', '--format', '{{json .Server}}'))['Version']
                meta['images'] = inspect_images(docker, owner, pins, arch, revision,
                                                args.candidate_revision, args.pixstride_image)
                stream = output.enter_context(args.output.open('wb', buffering=0))
                writer = ShardWriter(stream, meta)
                collect_shard(writer, cases, docker, meta['images'], args.fixtures, cpus, client, owner,
                              args.mode, settings)
            writer.finish(status='complete', finished_at=now())
        except BaseException as error:
            if writer is None:
                write_report(args.output, {**meta, 'cases': [], **interrupted(error)})
            else:
                writer.finish(**interrupted(error))
            raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fixtures', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--mode', choices=['pilot', 'measure', 'preflight'], required=True)
    parser.add_argument('--architecture', choices=['amd64', 'arm64'])
    parser.add_argument('--shard-index', type=int, required=True)
    parser.add_argument('--repetition', type=int, default=1)
    parser.add_argument('--campaign-id', default=os.environ.get('BENCHMARK_CAMPAIGN_ID'))
    parser.add_argument('--versions', type=Path, help='Generated candidate pins, or the committed release pins')
    parser.add_argument('--candidate-revision', help='Full candidate commit SHA from both native builds')
    parser.add_argument('--pixstride-image', help='Local native candidate image config ID')
    parser.add_argument('--docker', default='docker')
    args = parser.parse_args()
    try:
        run(args)
    except (KeyError, ValueError, OSError, RuntimeError, subprocess.SubprocessError) as error:
        parser.exit(1, 'V3 benchmark failed: ' + str(error) + '\n')


if __name__ == '__main__':
    main()
