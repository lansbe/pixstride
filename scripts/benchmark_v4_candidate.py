#!/usr/bin/env python3
"""Bind two unreleased native builds to the committed V4 comparison, catalog and corpus."""
import argparse
import json
from pathlib import Path

from benchmark_runtime import candidate_source
import benchmark_v4_binding as binding

VERSIONS = binding.VERSIONS
validate_pins = binding.candidate.validate_pins
assemble = binding.candidate.assemble


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--manifests', type=Path, nargs=2, required=True,
                        help='The two files written by scripts/benchmark_v2_candidate.py manifest')
    parser.add_argument('--revision', required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    try:
        canonical = binding.canonical_pins()
        if binding.corpus_pin(canonical) is None:
            raise ValueError('benchmarks/versions-v4.json must pin corpus_sha256 before an unreleased build is measured')
        pins = assemble([json.loads(path.read_text()) for path in args.manifests], canonical,
                        candidate_source(args.revision))
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(pins, indent=2) + '\n')
    except (KeyError, ValueError, TypeError, OSError) as error:
        parser.exit(1, 'V4 candidate pins failed: ' + str(error) + '\n')


if __name__ == '__main__':
    main()
