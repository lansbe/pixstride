"""Bind the shared V3 collector and scoring code to the V4 catalog, corpus and pins.

The V3 and V2 modules read their catalog, MIME tables and pins from module
globals. V4 executes private copies of those modules and replaces the globals
there, so the modules that V3 and V2 import stay exactly as they are.
"""
import importlib.util
import json
from pathlib import Path
import re
import sys

from benchmark_fixtures import ROOT
import benchmark_v4_catalog as catalog
from benchmark_v4_fixtures import verify

VERSIONS = ROOT / 'benchmarks/versions-v4.json'
CATALOG = dict(SHARDS=catalog.SHARDS, SUITE=catalog.SUITE, catalog_sha256=catalog.catalog_sha256,
               select_shard=catalog.select_shard, smoke_cases=catalog.smoke_cases,
               verify_catalog=catalog.verify_catalog)
DIGEST = re.compile(r'[0-9a-f]{64}')


def private_copy(name, **overrides):
    """Execute a second copy of a module and rebind the named globals in that copy only."""
    source = importlib.util.find_spec(name)
    spec = importlib.util.spec_from_file_location('benchmark_v4__' + name, source.origin)
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    unknown = sorted(set(overrides) - set(vars(module)))
    if unknown:
        raise ImportError(f'{name} no longer defines {unknown}; the V4 binding must be updated')
    vars(module).update(overrides)
    return module


# Response contract with the two containers V3 never requests.
collect = private_copy('benchmark_v2_collect', MIMES=catalog.MIMES, FORMATS=catalog.PIL_FORMATS)
candidate = private_copy('benchmark_v3_candidate', VERSIONS=VERSIONS, catalog_sha256=catalog.catalog_sha256)
runner = private_copy('benchmark_v3', **CATALOG, VERSIONS=VERSIONS, collect=collect.collect,
                      validate_candidate_pins=candidate.validate_pins, verify=verify)
PROTOCOL_VERSION = runner.PROTOCOL_VERSION
_published_or_candidate = runner.load_versions


def corpus_pin(pins):
    """The pinned corpus checksum, or None while no Linux preflight has produced one."""
    if 'corpus_sha256' not in pins:
        return None
    value = pins['corpus_sha256']
    if not isinstance(value, str) or not DIGEST.fullmatch(value):
        raise ValueError('corpus_sha256 in benchmarks/versions-v4.json must be 64 lowercase hex digits, '
                         'or absent until a preflight has produced it')
    return value


def canonical_pins():
    pins = json.loads(VERSIONS.read_text())
    if pins.get('catalog_sha256') != catalog.catalog_sha256():
        raise ValueError('benchmarks/versions-v4.json does not pin the committed V4 catalog')
    corpus_pin(pins)
    return pins


def pin_required(mode, candidate_run):
    """Timed qualification and every unreleased build need the corpus the reference was checked on."""
    if mode not in ('preflight', 'pilot', 'measure'):
        raise ValueError('Unknown V4 mode')
    return mode == 'measure' or (candidate_run and mode != 'preflight')


def load_versions(path=None, mode='measure'):
    """Committed release pins, or generated candidate pins checked against them."""
    committed = canonical_pins()
    unreleased = path is not None and json.loads(Path(path).read_text())['pixstride'].get('published') is False
    if pin_required(mode, unreleased) and corpus_pin(committed) is None:
        raise ValueError('V4 ' + mode + (' of an unreleased build' if unreleased else '') + ' refuses to run until '
                         'benchmarks/versions-v4.json pins the corpus_sha256 printed by a preflight run')
    return _published_or_candidate(path)
