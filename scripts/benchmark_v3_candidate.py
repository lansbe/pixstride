#!/usr/bin/env python3
"""Bind two unreleased native builds to the committed V3 comparison and corpus."""
import argparse
import json
from pathlib import Path
import re

from benchmark_fixtures import PILLOW_VERSION, ROOT
from benchmark_runtime import candidate_source
from benchmark_v2_candidate import candidate_identity, combine
from benchmark_v3_catalog import catalog_sha256

VERSIONS = ROOT / 'benchmarks/versions-v3.json'


def validate_pins(pins, canonical):
    """Validate generated candidate pins against the independent published comparison."""
    corpus = canonical.get('corpus_sha256')
    if (canonical['pixstride'].get('published') is not True or canonical['pillow'] != PILLOW_VERSION
            or not isinstance(corpus, str) or not re.fullmatch(r'[0-9a-f]{64}', corpus)):
        raise ValueError('V3 candidates require the committed published baseline and canonical corpus hash')
    catalog = catalog_sha256()
    if canonical.get('catalog_sha256', catalog) != catalog:
        raise ValueError('V3 published baseline differs from the catalog lock')
    product = candidate_identity(pins['pixstride'])
    if (type(pins['schema_version']) is not int or pins != {**canonical, 'pixstride': product, 'catalog_sha256': catalog}
            or len(set(product['images'].values())) != 2):
        raise ValueError('V3 candidate pins must retain the canonical comparator, corpus, catalog and decoder')
    return pins


def assemble(manifests, canonical, source):
    if source is None:
        raise ValueError('V3 candidate assembly requires the complete clean checkout identity')
    product = combine(manifests, canonical, source)['pixstride']
    return validate_pins({**canonical, 'pixstride': product, 'catalog_sha256': catalog_sha256()}, canonical)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--manifests', type=Path, nargs=2, required=True)
    parser.add_argument('--revision', required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    try:
        pins = assemble([json.loads(path.read_text()) for path in args.manifests], json.loads(VERSIONS.read_text()),
                        candidate_source(args.revision))
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(json.dumps(pins, indent=2) + '\n')
    except (KeyError, ValueError, TypeError, OSError) as error:
        parser.exit(1, 'V3 candidate pins failed: ' + str(error) + '\n')


if __name__ == '__main__':
    main()
