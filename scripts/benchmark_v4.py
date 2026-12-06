#!/usr/bin/env python3
"""Run a published or unreleased Pixstride image against the V4 corpus on native Linux.

The collector is the V3 one (protocol 3.2: seven metrics, two warmups, six batches of four
requests, three engines in all six orders), bound to the V4 catalog, pins and MIME tables.
"""
import argparse
import os
from pathlib import Path
import subprocess

import benchmark_v4_binding as binding
import benchmark_v4_host as host

runner = binding.runner
PROTOCOL_VERSION = binding.PROTOCOL_VERSION
protocol = runner.protocol
_selected_cases = runner.selected_cases
_shard_writer = runner.ShardWriter
_write_report = runner.write_report


def select_only(case_ids):
    """Keep the named cases of the selected shard. Such a report can never enter a campaign."""
    def selected(cases, mode, shard_index, repetition):
        chosen = _selected_cases(cases, mode, shard_index, repetition)
        if not set(case_ids) <= {case['id'] for case in chosen}:
            raise ValueError('A requested V4 case is outside the selected shard or pilot list')
        return [case for case in chosen if case['id'] in case_ids]

    class PartialShardWriter(_shard_writer):
        def __init__(self, stream, metadata):
            super().__init__(stream, {**metadata, 'profile': 'partial-shard'})

    runner.selected_cases = selected
    runner.ShardWriter = PartialShardWriter
    runner.write_report = lambda path, report: _write_report(path, {**report, 'profile': 'partial-shard'})


def run(args):
    runner.load_versions = lambda path=None: binding.load_versions(path, args.mode)
    runner.selected_cases, runner.ShardWriter, runner.write_report = _selected_cases, _shard_writer, _write_report
    if args.case:
        select_only(frozenset(args.case))
    # The host preparation bound this process with the rest of the host. The collector
    # splits the processors it is allowed: it needs all of them back first.
    host.claim()
    runner.run(args)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fixtures', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--mode', choices=['pilot', 'measure', 'preflight'], required=True,
                        help='pilot: the twelve fixed workloads of the catalog lock, as shard 0')
    parser.add_argument('--architecture', choices=['amd64', 'arm64'])
    parser.add_argument('--shard-index', type=int, required=True, help='0 through 249; 0 for the pilot')
    parser.add_argument('--repetition', type=int, default=1)
    parser.add_argument('--campaign-id', default=os.environ.get('BENCHMARK_CAMPAIGN_ID'))
    parser.add_argument('--versions', type=Path, help='Generated candidate pins, or the committed release pins')
    parser.add_argument('--candidate-revision', help='Full candidate commit SHA from both native builds')
    parser.add_argument('--pixstride-image', help='Local native candidate image config ID')
    parser.add_argument('--case', action='append',
                        help='Diagnostic: run only this workload of the shard (repeatable). The report is '
                             'marked partial-shard and the V4 report refuses it')
    parser.add_argument('--docker', default='docker')
    args = parser.parse_args()
    try:
        run(args)
    except (KeyError, ValueError, OSError, RuntimeError, subprocess.SubprocessError) as error:
        parser.exit(1, 'V4 benchmark failed (shared V3 collector): ' + str(error) + '\n')


if __name__ == '__main__':
    main()
