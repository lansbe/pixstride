#!/usr/bin/env python3
"""Plan a V4 workflow run: mode, job matrices and the corpus checksum gate."""
import argparse
import json
from pathlib import Path
import re
import sys

from benchmark_v4_binding import VERSIONS, corpus_pin, pin_required
from benchmark_v4_catalog import SHARDS

MODES = ('preflight', 'pilot', 'measure')
ARCHES = (('amd64', 'ubuntu-24.04'), ('arm64', 'ubuntu-24.04-arm'))
REPETITIONS = (1, 2, 3)
# GitHub Actions expands one job matrix to at most 256 jobs, so each
# architecture and repetition is a job of its own with one entry per shard.
MATRIX_LIMIT = 256
# The reference preflight keeps warm servers and needs no fresh VM per shard.
REFERENCE_CHUNKS = 10
TAG = re.compile(r'benchmark-v4-(candidate-)?(preflight|pilot|measure)-.+')
DIGEST = re.compile(r'[0-9a-f]{64}')


def resolve(event, ref_name, mode, candidate):
    """Mode and target from the dispatch inputs, or from a benchmark-v4-* tag."""
    if event == 'workflow_dispatch':
        if mode not in MODES or candidate not in ('true', 'false'):
            raise ValueError('Dispatch needs mode preflight, pilot or measure and a boolean candidate')
        return mode, candidate == 'true'
    match = TAG.fullmatch(ref_name or '')
    if event != 'push' or not match:
        raise ValueError('Use workflow_dispatch or a tag benchmark-v4-[candidate-]{preflight,pilot,measure}-*')
    return match[2], bool(match[1])


def repetitions(mode):
    return list(REPETITIONS) if mode == 'measure' else [1]


def collect_matrix(mode):
    """Shards of one architecture and repetition. The pilot is the fixed workload list, as shard 0."""
    shards = list(range(1 if mode == 'pilot' else SHARDS))
    if len(shards) > MATRIX_LIMIT:
        raise ValueError('One job matrix cannot hold every V4 shard')
    return dict(shard=shards)


def reference_matrix():
    size = -(-SHARDS // REFERENCE_CHUNKS)
    return dict(include=[dict(arch=arch, runner=runner, chunk=chunk,
                              shards=f'{first}-{min(first + size, SHARDS) - 1}')
                         for arch, runner in ARCHES
                         for chunk, first in enumerate(range(0, SHARDS, size))])


def pinned_corpus(versions=VERSIONS):
    return corpus_pin(json.loads(Path(versions).read_text()))


def plan(event, ref_name, mode, candidate, versions=VERSIONS):
    mode, candidate = resolve(event, ref_name, mode, candidate)
    if pin_required(mode, candidate) and pinned_corpus(versions) is None:
        raise ValueError(f'{mode}{" of an unreleased build" if candidate else ""} refuses to start: '
                         'benchmarks/versions-v4.json has no corpus_sha256. Run the preflight mode, '
                         'commit the checksum it prints, then start again.')
    compact = lambda value: json.dumps(value, separators=(',', ':'))
    return dict(mode=mode, candidate='true' if candidate else 'false',
                repetitions=compact(repetitions(mode)), shards=compact(collect_matrix(mode)),
                reference=compact(reference_matrix()))


def corpus_gate(mode, candidate, manifest, versions=VERSIONS):
    """Markdown for the run summary, and whether this run may use the generated corpus."""
    actual, pinned = manifest['corpus_sha256'], pinned_corpus(versions)
    if not isinstance(actual, str) or not DIGEST.fullmatch(actual):
        raise ValueError('The generated manifest has no corpus checksum')
    lines = ['## V4 corpus', '', f'Generated corpus SHA-256: `{actual}` ({len(manifest["files"])} files).', '']
    if pinned is None:
        lines.append('`benchmarks/versions-v4.json` does not pin a corpus yet. To allow measure mode, add '
                     f'`"corpus_sha256": "{actual}"` there (or run `python3 scripts/benchmark_v4_plan.py pin '
                     '--manifest manifest.json` on the `v4-corpus-manifest` artifact) and commit it.')
    elif pinned == actual:
        lines.append('It equals the checksum pinned in `benchmarks/versions-v4.json`.')
    else:
        lines.append(f'It differs from the pinned `{pinned}`.')
    allowed = pinned == actual or (pinned is None and not pin_required(mode, candidate)) or mode == 'preflight'
    if not allowed:
        lines.append(f'\n**{mode} refused:** the pinned corpus checksum is absent or different.')
    return '\n'.join(lines) + '\n', allowed


def pin(manifest, versions=VERSIONS):
    from benchmark_v4_fixtures import verify_manifest
    verify_manifest(manifest)
    pins = json.loads(Path(versions).read_text())
    pins.pop('catalog_sha256', None)
    pins.update(corpus_sha256=manifest['corpus_sha256'], catalog_sha256=manifest['catalog_sha256'])
    Path(versions).write_text(json.dumps(pins, indent=2) + '\n')
    return manifest['corpus_sha256']


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='command', required=True)
    job = commands.add_parser('jobs', help='print key=value lines for $GITHUB_OUTPUT')
    job.add_argument('--event', required=True)
    job.add_argument('--ref-name', default='')
    job.add_argument('--mode', default='')
    job.add_argument('--candidate', default='false')
    gate = commands.add_parser('corpus', help='print the corpus checksum and refuse a mode that needs another pin')
    gate.add_argument('--mode', choices=MODES, required=True)
    gate.add_argument('--candidate', choices=['true', 'false'], default='false')
    gate.add_argument('--manifest', type=Path, required=True)
    write = commands.add_parser('pin', help='write the checksum of a generated manifest into versions-v4.json')
    write.add_argument('--manifest', type=Path, required=True)
    args = parser.parse_args()
    try:
        if args.command == 'jobs':
            for key, value in plan(args.event, args.ref_name, args.mode, args.candidate).items():
                print(f'{key}={value}')
        elif args.command == 'corpus':
            text, allowed = corpus_gate(args.mode, args.candidate == 'true', json.loads(args.manifest.read_text()))
            print(text, end='')
            if not allowed:
                sys.exit(1)
        else:
            print('Pinned V4 corpus SHA-256 ' + pin(json.loads(args.manifest.read_text())))
    except (KeyError, ValueError, TypeError, OSError) as error:
        parser.exit(1, 'V4 plan failed: ' + str(error) + '\n')


if __name__ == '__main__':
    main()
