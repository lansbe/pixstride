#!/usr/bin/env python3
"""Check the complete V3 request contract on a warm imgproxy reference server."""
import argparse
from collections import Counter
import json
from pathlib import Path
import sys
import uuid

from benchmark import isolate_client
from benchmark_fixtures import ROOT
from benchmark_runtime import Docker, Server, architecture, request, signed_path
from benchmark_v2_collect import EXPECTED_ERRORS, validate_response
from benchmark_v3_catalog import catalog_sha256, verify_catalog
from benchmark_v3_fixtures import verify


def run(fixtures, output):
    import os

    if sys.platform != 'linux':
        raise ValueError('Use a native Linux runner')
    fixture_manifest = verify(fixtures)
    cases = verify_catalog()
    pins = json.loads((ROOT / 'benchmarks/versions-v3.json').read_text())
    owner = uuid.uuid4().hex[:12]
    docker = Docker('docker')
    image = docker.image(pins['imgproxy']['image'])
    failures = []
    cpus = sorted(os.sched_getaffinity(0))[:2]
    with isolate_client(cpus), Server(docker, 'imgproxy', image['reference'], fixtures, cpus, owner, 0) as server:
        for case in cases:
            try:
                status, headers, body, _ = request(server.port, signed_path(case))
                validate_response(case, status, headers, body)
            except EXPECTED_ERRORS as error:
                failures.append(dict(id=case['id'], family=case['family'], reason=str(error)[:400]))
    result = dict(architecture=architecture(), reference=image['reference'],
                  catalog_sha256=catalog_sha256(), corpus_sha256=fixture_manifest['corpus_sha256'],
                  cases=len(cases), passed=len(cases)-len(failures), failures=failures)
    output.write_text(json.dumps(result, indent=2, allow_nan=False) + '\n')
    print(f"{result['passed']}/{len(cases)} reference responses matched the decoded contract.")
    if failures:
        print('Failures by family', dict(Counter(f['family'] for f in failures)))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fixtures', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    run(args.fixtures, args.output)
