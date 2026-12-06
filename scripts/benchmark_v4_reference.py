#!/usr/bin/env python3
"""Check V4 requests on warm servers before any campaign, and list the ones to correct.

`run` sends the selected workloads to imgproxy (and to Pixstride when asked) and records, for
every response, the HTTP status, the content type and the decoded size next to the size the
catalog declares. `merge` joins such files into one list of refused or mismatching workloads.
Nothing is timed: the servers stay warm and their resource counters are not read.
"""
import argparse
from collections import Counter
import contextlib
import gzip
import http.client
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
import uuid

from benchmark import isolate_client
import benchmark_runtime as runtime
import benchmark_v4_binding as binding
from benchmark_v4_catalog import MIMES, PIL_FORMATS, SHARDS, SUITE, catalog_sha256, verify_catalog
from benchmark_v4_fixtures import verify

KIND = 'reference-preflight'
FAILURES = ('transport', 'oversized', 'refused', 'content-type', 'undecodable', 'dimensions', 'format',
            'frames', 'contract')
CASE_FIELDS = ('rank', 'family', 'input_kind', 'source', 'options', 'format')


def parse_shards(text):
    """'all', '7', '0-24' or '0-4,9,20-22'."""
    if text == 'all':
        return list(range(SHARDS))
    chosen = set()
    for part in text.split(','):
        match = re.fullmatch(r'(\d+)(?:-(\d+))?', part)
        if not match:
            raise ValueError('Shards are written as all, 7, 0-24 or 0-4,9,20-22')
        first, last = int(match[1]), int(match[2] or match[1])
        if not first <= last < SHARDS:
            raise ValueError(f'Shards run from 0 through {SHARDS - 1}')
        chosen.update(range(first, last + 1))
    return sorted(chosen)


def shard_of(case):
    return (case['rank'] - 1) % SHARDS


def select(cases, shards, case_ids=()):
    wanted = set(shards)
    selected = [case for case in cases if shard_of(case) in wanted]
    if case_ids:
        missing = sorted(set(case_ids) - {case['id'] for case in selected})
        if missing:
            raise ValueError(f'Not in the selected V4 shards: {missing[:5]}')
        selected = [case for case in selected if case['id'] in set(case_ids)]
    return selected


def describe(status, headers, body):
    row = dict(http_status=status, content_type=headers.get('content-type', '').split(';')[0].strip().lower(),
               bytes=len(body), dimensions=None, decoded_format=None, frames=None)
    if status != 200:
        row['body'] = body[:240].decode(errors='replace')
        return row
    from PIL import Image
    try:
        with Image.open(io.BytesIO(body)) as image:
            image.load()
            row.update(dimensions=list(image.size), decoded_format=image.format,
                       frames=getattr(image, 'n_frames', 1))
    except Exception as error:  # Pillow reports damaged data with several unrelated exception types.
        row['decode_error'] = f'{type(error).__name__}: {error}'[:240]
    return row


def classify(case, row):
    if row['http_status'] != 200:
        return 'refused'
    if row['content_type'] != MIMES[case['format']]:
        return 'content-type'
    if row['dimensions'] is None:
        return 'undecodable'
    if row['dimensions'] != case['dimensions']:
        return 'dimensions'
    if row['decoded_format'] != PIL_FORMATS[case['format']]:
        return 'format'
    return 'frames' if row['frames'] != 1 else None


def judge(case, status, headers, body):
    """Describe a response. The verdict is the collector's own response check."""
    row = describe(status, headers, body)
    try:
        binding.collect.validate_response(case, status, headers, body)
        row.update(ok=True, failure=None, reason=None)
    except Exception as error:
        row.update(ok=False, failure=classify(case, row) or 'contract', reason=str(error)[:400])
    return row


class WarmServer:
    """One long-lived service container, replaced when it stops answering."""

    def __init__(self, factory, docker, engine):
        self.factory, self.docker, self.engine = factory, docker, engine
        self.server, self.starts = None, 0

    def start(self):
        server = self.factory(self.engine, self.starts)
        self.starts += 1
        server.__enter__()
        self.server = server

    def healthy(self):
        try:
            return runtime.request(self.server.port, '/health')[0] == 200
        except (OSError, http.client.HTTPException):
            return False

    def replace(self, error):
        try:
            state = self.docker.inspect(self.server.name)['State']
            state = dict(running=state.get('Running'), oom_killed=state.get('OOMKilled'),
                         exit_code=state.get('ExitCode'))
        except (RuntimeError, KeyError, IndexError):
            state = None
        server, self.server = self.server, None
        server.__exit__(type(error), error, None)
        self.start()
        return state

    def stop(self):
        if self.server is not None:
            server, self.server = self.server, None
            server.__exit__(None, None, None)


def probe(case, warm, path):
    started = time.monotonic()
    try:
        status, headers, body, _ = runtime.request(warm.server.port, path)
        row = judge(case, status, headers, body)
    except (OSError, http.client.HTTPException, ValueError) as error:
        row = dict(http_status=None, content_type=None, bytes=None, dimensions=None, decoded_format=None,
                   frames=None, ok=False, failure='oversized' if isinstance(error, ValueError) else 'transport',
                   reason=f'{type(error).__name__}: {error}'[:400])
        if not warm.healthy():
            row['server_replaced'] = warm.replace(error)
    row['elapsed_ms'] = round((time.monotonic() - started) * 1000, 1)
    return row


def server_factory(docker, images, fixtures, cpus, owner):
    # Reading a container's cgroup needs a Linux host. Elsewhere (Docker Desktop) only the
    # response contract is checked, which needs no accounting.
    server = runtime.Server if sys.platform == 'linux' else binding.private_copy(
        'benchmark_runtime', cgroup_location=lambda *_, **__: None).Server
    return lambda engine, index: server(docker, engine, images['imgproxy' if engine == 'imgproxy' else 'pixstride']
                                        ['reference'], fixtures, cpus, owner, index)


def inspect_images(docker, pins, engines, owner, pixstride_image=None, candidate_revision=None):
    images = {'imgproxy': docker.image(pins['imgproxy']['image'])}
    images['imgproxy']['version'] = docker.probe(images['imgproxy']['reference'], ['imgproxy', 'version'],
                                                 owner, 'imgproxy')
    if not re.search(r'(?<![0-9.])' + re.escape(pins['imgproxy']['version']) + r'(?![0-9.])',
                     images['imgproxy']['version']):
        raise ValueError('The imgproxy image does not report the pinned version')
    if engines != ['imgproxy']:
        if bool(pixstride_image) != bool(candidate_revision):
            raise ValueError('An unreleased build needs both --pixstride-image and --candidate-revision')
        own = (docker.image(pixstride_image, candidate_revision) if pixstride_image
               else docker.image(pins['pixstride']['image']))
        own['version'] = json.loads(docker.probe(own['reference'], ['capabilities'], owner, 'pixstride'))['version']
        if not pixstride_image and own['version'] != pins['pixstride']['version']:
            raise ValueError('The Pixstride image does not report the pinned version')
        images['pixstride'] = own
    return images


def failure_rows(observations, extra=None):
    rows = []
    for entry in observations:
        for engine, row in entry['engines'].items():
            if not row['ok']:
                rows.append({**(extra or {}), 'id': entry['id'], 'engine': engine, 'failure': row['failure'],
                             'http_status': row['http_status'], 'content_type': row['content_type'],
                             'dimensions': row['dimensions'], 'declared': entry['declared'],
                             'reason': row['reason'], 'shard': entry['shard'],
                             **{field: entry[field] for field in CASE_FIELDS}})
    return rows


def tally(observations, engines):
    counts = {engine: Counter() for engine in engines}
    for entry in observations:
        for engine, row in entry['engines'].items():
            counts[engine]['ok' if row['ok'] else row['failure']] += 1
    return {engine: dict(sorted(count.items())) for engine, count in counts.items()}


def run(args):
    engines = [engine for engine in runtime.ENGINES if engine in (args.engine or ['imgproxy'])]
    pins = binding.load_versions(None, 'preflight')
    cases = select(verify_catalog(), parse_shards(args.shards), args.case or ())
    fixtures = args.fixtures.resolve()
    if args.skip_corpus_verification:
        absent = sorted({case['source'] for case in cases if not (fixtures / case['source']).is_file()})
        if absent:
            raise ValueError(f'Missing fixture files: {absent[:5]}')
        corpus = None
    else:
        corpus = verify(fixtures)['corpus_sha256']
    document = dict(schema_version=1, suite_id=SUITE, kind=KIND, status='running',
                    architecture=runtime.architecture(), host_platform=sys.platform,
                    catalog_sha256=catalog_sha256(), corpus_sha256=corpus, corpus_verified=corpus is not None,
                    corpus_pinned=binding.corpus_pin(pins), versions=pins, engines=engines,
                    shards=parse_shards(args.shards), case_filter=sorted(args.case) if args.case else None,
                    cases=len(cases), observations=[])
    observations = document['observations']
    try:
        docker = runtime.Docker(args.docker)
        owner = uuid.uuid4().hex[:12]
        native = sys.platform == 'linux'
        cpus = sorted(os.sched_getaffinity(0))[:2] if native else [0, 1]
        with isolate_client(cpus) if native else contextlib.nullcontext(), contextlib.ExitStack() as stack:
            document['images'] = inspect_images(docker, pins, engines, owner, args.pixstride_image,
                                                args.candidate_revision)
            factory = server_factory(docker, document['images'], fixtures, cpus, owner)
            servers = {}
            for engine in engines:
                servers[engine] = WarmServer(factory, docker, engine)
                stack.callback(servers[engine].stop)
                servers[engine].start()
            for position, case in enumerate(cases, 1):
                path = runtime.signed_path(case)
                observations.append(dict(id=case['id'], shard=shard_of(case), declared=case['dimensions'],
                                         **{field: case[field] for field in CASE_FIELDS},
                                         engines={engine: probe(case, servers[engine], path) for engine in engines}))
                if position % 100 == 0 or position == len(cases):
                    print(f'{position}/{len(cases)} requests checked', flush=True)
        document['status'] = 'complete'
    except BaseException as error:
        document.update(status='interrupted', failure=dict(type=type(error).__name__, message=str(error)[:2000]))
        raise
    finally:
        document.update(summary=tally(observations, engines), failures=failure_rows(observations))
        write(args.output, document)
    for engine, counts in document['summary'].items():
        print(f'{engine}: {counts.get("ok", 0)}/{len(cases)} responses match the catalog; '
              + (', '.join(f'{name} {count}' for name, count in counts.items() if name != 'ok') or 'no failure'))


def merge(documents, allow_partial=False):
    """Join run files into one verdict per architecture, engine and workload."""
    if not documents:
        raise ValueError('No reference preflight file to merge')
    definitions = {case['id']: case for case in verify_catalog()}
    first, seen, images = documents[0], {}, {}
    for document in documents:
        if (document.get('schema_version') != 1 or document.get('kind') != KIND or document.get('suite_id') != SUITE
                or document.get('catalog_sha256') != catalog_sha256()):
            raise ValueError('Not a reference preflight of the committed V4 catalog')
        if any(document[key] != first[key] for key in ('corpus_sha256', 'versions', 'engines')):
            raise ValueError('The files mix corpora, pins or engine selections')
        if not allow_partial and (document['status'] != 'complete' or not document['corpus_verified']):
            raise ValueError('A file is interrupted or was run without corpus verification')
        arch = document['architecture']
        identity = {product: image['image_id'] for product, image in document.get('images', {}).items()}
        if images.setdefault(arch, identity) != identity:
            raise ValueError('The files mix image identities within one architecture')
        for entry in document['observations']:
            definition = definitions.get(entry['id'])
            if (definition is None or (arch, entry['id']) in seen or entry['declared'] != definition['dimensions']
                    or any(entry[field] != definition[field] for field in CASE_FIELDS)
                    or list(entry['engines']) != first['engines']
                    or any(row['ok'] is not (row['failure'] is None) or row['failure'] not in (None, *FAILURES)
                           for row in entry['engines'].values())):
                raise ValueError('Unknown, repeated or altered workload ' + str(entry.get('id')))
            seen[arch, entry['id']] = entry
    arches = sorted(images)
    missing = {arch: len(definitions) - sum(1 for key in seen if key[0] == arch) for arch in arches}
    complete = not any(missing.values())
    if not complete and not allow_partial:
        raise ValueError(f'Incomplete reference preflight, workloads missing per architecture: {missing}')
    failures = [row for arch in arches for row in failure_rows(
        (entry for (a, _), entry in seen.items() if a == arch), dict(architecture=arch))]
    failures.sort(key=lambda row: (row['rank'], row['architecture'], row['engine']))
    failing = sorted({row['id'] for row in failures}, key=lambda key: definitions[key]['rank'])
    reference = sorted({row['id'] for row in failures if row['engine'] == 'imgproxy'},
                       key=lambda key: definitions[key]['rank'])
    return dict(schema_version=1, suite_id=SUITE, kind=KIND + '-summary', coverage_complete=complete,
                catalog_sha256=catalog_sha256(), corpus_sha256=first['corpus_sha256'],
                corpus_verified=all(document['corpus_verified'] for document in documents),
                corpus_pinned=binding.corpus_pin(first['versions']), versions=first['versions'],
                images=images, architectures=arches, engines=first['engines'], files=len(documents),
                catalog_cases=len(definitions), missing_cases=missing,
                summary={arch: tally((entry for (a, _), entry in seen.items() if a == arch), first['engines'])
                         for arch in arches},
                failing_cases=len(failing), reference_failing_cases=len(reference),
                by_failure=dict(sorted(Counter(row['failure'] for row in failures).items())),
                by_family=dict(sorted(Counter(definitions[key]['family'] for key in failing).items())),
                failing_case_ids=failing, reference_failing_case_ids=reference, failures=failures)


def markdown(result):
    pinned = result['corpus_pinned']
    lines = ['# Benchmark V4 — reference preflight', '',
             f'{result["files"]} files, {result["catalog_cases"]:,} catalog workloads, '
             f'coverage {"complete" if result["coverage_complete"] else "incomplete"}. Nothing was timed.', '',
             f'imgproxy {result["versions"]["imgproxy"]["version"]}. '
             + (f'Corpus SHA-256 `{result["corpus_sha256"]}`, ' if result['corpus_sha256'] else 'Corpus not verified, ')
             + ('equal to the pinned checksum.' if pinned == result['corpus_sha256'] and pinned else
                f'pinned checksum: `{pinned}`.' if pinned else 'not yet pinned in `benchmarks/versions-v4.json`.'),
             '', f'**{result["failing_cases"]:,} workloads have at least one refused or mismatching response** '
             f'({result["reference_failing_cases"]:,} of them on imgproxy).', '',
             '| Architecture | Engine | Matching | ' + ' | '.join(FAILURES) + ' |',
             '|---|---|---:|' + '---:|' * len(FAILURES)]
    for arch, engines in result['summary'].items():
        for engine, counts in engines.items():
            lines.append(f'| {arch} | {engine} | {counts.get("ok", 0):,} | '
                         + ' | '.join(f'{counts.get(name, 0):,}' for name in FAILURES) + ' |')
    if result['by_family']:
        lines.extend(['', '| Family | Failing workloads |', '|---|---:|'])
        lines.extend(f'| {family} | {count:,} |' for family, count in result['by_family'].items())
        lines.extend(['', 'First failures by nominal work rank:', '',
                      '| Workload | Architecture | Engine | Failure | HTTP | Declared | Decoded | Reason |',
                      '|---|---|---|---|---:|---|---|---|'])
        size = lambda value: '×'.join(map(str, value)) if value else '—'
        for row in result['failures'][:60]:
            reason = (row['reason'] or '').replace('|', '/').replace('\n', ' ')[:120]
            lines.append(f'| {row["id"]} | {row["architecture"]} | {row["engine"]} | {row["failure"]} | '
                         f'{row["http_status"] or "—"} | {size(row["declared"])} | {size(row["dimensions"])} | {reason} |')
    return '\n'.join(lines) + '\n'


def load(path):
    opener = gzip.open if path.suffix == '.gz' else open
    with opener(path, 'rb') as stream:
        return json.loads(stream.read())


def write(path, document):
    path.parent.mkdir(parents=True, exist_ok=True)
    raw = (json.dumps(document, separators=(',', ':'), allow_nan=False) + '\n').encode()
    if path.suffix == '.gz':
        with open(path, 'wb') as stream, gzip.GzipFile(fileobj=stream, mode='wb', mtime=0) as packed:
            packed.write(raw)
    else:
        path.write_bytes(raw)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest='command', required=True)
    check = commands.add_parser('run', help='send requests to warm servers')
    check.add_argument('--fixtures', type=Path, required=True)
    check.add_argument('--output', type=Path, required=True, help='JSON, gzip-compressed if it ends in .gz')
    check.add_argument('--shards', default='all', help='all, 7, 0-24 or 0-4,9,20-22 (default: all 250)')
    check.add_argument('--case', action='append', help='only this workload of the selected shards (repeatable)')
    check.add_argument('--engine', action='append', choices=runtime.ENGINES,
                       help='repeatable; default imgproxy alone')
    check.add_argument('--pixstride-image', help='local image ID of an unreleased build')
    check.add_argument('--candidate-revision', help='commit of that build; must be the clean checkout')
    check.add_argument('--skip-corpus-verification', action='store_true',
                       help='accept a partial fixture directory; such a file cannot be merged as evidence')
    check.add_argument('--docker', default='docker')
    join = commands.add_parser('merge', help='join run files and list the workloads to correct')
    join.add_argument('--reports', type=Path, nargs='+', required=True)
    join.add_argument('--output', type=Path, required=True)
    join.add_argument('--markdown', type=Path)
    join.add_argument('--allow-partial', action='store_true', help='accept missing shards and unverified corpora')
    join.add_argument('--fail-on-mismatch', action='store_true', help='exit 2 when a workload fails')
    args = parser.parse_args()
    try:
        if args.command == 'run':
            run(args)
            return
        result = merge([load(path) for path in args.reports], args.allow_partial)
        write(args.output, result)
        if args.markdown:
            args.markdown.write_text(markdown(result))
        print(f'{result["failing_cases"]} of {result["catalog_cases"]} V4 workloads have a refused or mismatching '
              f'response ({result["reference_failing_cases"]} on imgproxy); corpus SHA-256 {result["corpus_sha256"]}')
        if args.fail_on_mismatch and result['failing_cases']:
            sys.exit(2)
    except (KeyError, ValueError, TypeError, OSError, RuntimeError, EOFError, subprocess.SubprocessError) as error:
        parser.exit(1, 'V4 reference preflight failed: ' + str(error) + '\n')


if __name__ == '__main__':
    main()
