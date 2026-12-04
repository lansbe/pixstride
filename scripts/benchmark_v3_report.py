#!/usr/bin/env python3
"""Score the intersection of the native V3 trials from one complete campaign."""
import argparse
from collections import Counter, defaultdict
from dataclasses import dataclass, field
from datetime import datetime
from functools import lru_cache
import gzip
import hashlib
import json
import math
import os
from pathlib import Path
import re
from statistics import median

from benchmark_fixtures import ROOT
from benchmark_metrics import percentile
from benchmark_release import validate_release_image
from benchmark_report import validate_client_affinity
from benchmark_runtime import ENGINES, require_native_image
from benchmark_v2_candidate import validate_image as validate_candidate_image
from benchmark_v2_collect import preflight_order
from benchmark_v2_report import MAX_RAW, number, quality_failures, target, validate_entry
from benchmark_v3 import SUPPORTED_PROTOCOLS, protocol, validate_imgproxy_image
from benchmark_v3_candidate import validate_pins as validate_candidate_pins
from benchmark_v3_catalog import CASE_COUNT, SHARDS, SUITE, catalog_sha256, select_shard, smoke_cases, verify_catalog
from benchmark_v3_fixtures import verify_manifest
import benchmark_v3_resources as resources

ARCHES = ('amd64', 'arm64')
MODES = ENGINES[:-1]
REASONS = ('reference_error', 'engine_error', 'deadline', 'pixels',
           *resources.METRICS, 'resource_unavailable')
REFERENCE, ENGINE, DEADLINE, PIXELS, CPU, P50, P95, MEMORY, SWAP, READ, WRITE, UNAVAILABLE = (
    1 << i for i in range(len(REASONS)))
PERFORMANCE = CPU | P50 | P95 | MEMORY
PINS = ROOT / 'benchmarks/versions-v3.json'
METRIC_LABELS = {'cpu_ms_per_request': 'CPU (ms/request)', 'latency_p50_ms': 'Request p50 (ms)',
                 'latency_p95_ms': 'Request p95 (ms)', 'cgroup_peak_mib': 'Peak cgroup memory (MiB)'}
PAIR_POLICY = ('A usable trial pair requires both engines to succeed, the case to meet its deadline and '
               'the decoded output to meet its pixel budgets. For each architecture and mode, the summary '
               'uses pairs from cases with a usable pair in every repetition, including performance losses. '
               'Each case contributes the median across repetitions for each engine '
               'and the median of its within-repetition Pixstride/imgproxy ratios. Across cases, p50 and p90 '
               'use nearest rank with equal weight per case. Ratios below 1 favor Pixstride.')


def qualified(passing_cases, minimum_percent=None):
    return passing_cases >= resources.minimum_cases(CASE_COUNT, minimum_percent)


@lru_cache(maxsize=256)
def reason_names(mask):
    return tuple(reason for i, reason in enumerate(REASONS) if mask & (1 << i))


def unique_keys(pairs):
    result = {}
    for k, v in pairs:
        if k in result:
            raise ValueError(f'Duplicate JSON key {k}')
        result[k] = v
    return result


def report_files(paths):
    for path in paths:
        opener = gzip.open if path.suffix == '.gz' else open
        with opener(path, 'rb') as stream:
            raw = stream.read(MAX_RAW + 1)
        if len(raw) > MAX_RAW:
            raise ValueError(f'Oversized V3 shard: {path}')
        digest = hashlib.sha256(raw).hexdigest()
        report = json.loads(raw, object_pairs_hook=unique_keys)
        del raw
        yield report, digest
        del report


def workflow_identity(r, mode):
    campaign, run, attempt, url = (r[k] for k in
                                   ('campaign_id', 'workflow_run_id', 'workflow_run_attempt', 'workflow_url'))
    if run is None and attempt is None and url is None and mode != 'measure' and isinstance(campaign, str) and campaign:
        return campaign, run, url
    if (not isinstance(run, str) or not re.fullmatch(r'[1-9][0-9]*', run) or campaign != run
            or type(attempt) is not int or attempt < 1 or not isinstance(url, str)
            or not re.fullmatch(r'https://[^/\s]+/[^/\s]+/[^/\s]+/actions/runs/' + run, url)):
        raise ValueError('Measured V3 evidence requires one Actions run, attempt and campaign ID')
    return campaign, run, url


def require_cohort_keys(actual, mode):
    repetitions = range(1, 4 if mode == 'measure' else 2)
    shards = range(1 if mode == 'pilot' else SHARDS)
    expected = {(arch, rep, shard) for arch in ARCHES for rep in repetitions for shard in shards}
    if actual != expected:
        missing = sorted(expected - actual)
        raise ValueError(f'Incomplete {mode} cohort: {len(actual)}/{len(expected)} shards; missing {missing[:8]}')


def validate_header(r, mode, pins, catalog_digest, settings, candidate_revision):
    arch, rep, shard = r['host']['architecture'], r['repetition'], r['shard_index']
    if (type(r['schema_version']) is not int or r['schema_version'] != 3 or r['protocol_version'] not in SUPPORTED_PROTOCOLS
            or r['suite_id'] != SUITE or r['mode'] != mode or r['status'] != 'complete'
            or r['profile'] != ('pilot' if mode == 'pilot' else 'complete-shard')
            or r['harness_dirty'] is not False or not re.fullmatch(r'[0-9a-f]{40}', r['harness_revision'])):
        raise ValueError('Wrong V3 suite, protocol, mode, harness or incomplete report')
    if (r['shard_count'] != SHARDS or type(shard) is not int or not 0 <= shard < SHARDS
            or type(rep) is not int or not 1 <= rep <= (3 if mode == 'measure' else 1)
            or (mode == 'pilot' and shard != 0) or arch not in ARCHES):
        raise ValueError('Invalid V3 architecture, repetition or shard')
    if r['versions'] != pins or r['protocol'] != settings or r['catalog_sha256'] != catalog_digest:
        raise ValueError('Wrong V3 product pins, fixed protocol or catalog')
    if 'swap_bytes' in settings:
        capacity = r['host'].get('swap_total_bytes')
        if type(capacity) is not int or capacity < settings['swap_bytes']:
            raise ValueError('Insufficient host swap for timed V3 resource measurement')
    validate_client_affinity(r)
    images = r['images']
    for product in ('pixstride', 'imgproxy'):
        require_native_image(images[product]['architecture'], images[product]['os'], arch)
    if candidate_revision is None:
        validate_release_image(images['pixstride'], pins['pixstride'])
    else:
        if r['harness_revision'] != candidate_revision:
            raise ValueError('V3 candidate must use its declared source checkout as the harness')
        validate_candidate_image(images['pixstride'], pins['pixstride'], candidate_revision, arch)
    validate_imgproxy_image(images['imgproxy'], pins['imgproxy'], arch)
    started, finished = (datetime.fromisoformat(r[k]) for k in ('started_at', 'finished_at'))
    if not started.tzinfo or not finished.tzinfo or finished <= started:
        raise ValueError('Invalid V3 collection timestamps')
    return (arch, rep, shard), (finished - started).total_seconds()


def register_samples(entry, fingerprints, arch, case_id, engine):
    batches = entry['batches']
    partial = entry.get('incomplete_batch', {}).get('latencies_ns', [])
    retained = sum(len(b['latencies_ns']) for b in batches) + len(partial)
    if batches:
        # Check request samples independently of labels, supplied summaries, and CPU counters.
        samples = [b['latencies_ns'] for b in batches] + [partial]
    elif partial:
        # For a short failed prefix, compare only repetitions of the same native engine/case.
        samples = [arch, case_id, engine, entry['incomplete_batch']]
    else:
        return 0
    fingerprint = hashlib.sha256(json.dumps(samples, sort_keys=True, separators=(',', ':')).encode()).digest()
    if fingerprint in fingerprints:
        raise ValueError('Replayed raw latency samples in V3 engine trials')
    fingerprints.add(fingerprint)
    return retained


def raw_metrics(entry):
    # Batch sizes are fixed and identical. Twice the median of batch CPU totals
    # is proportional to CPU/request without rounding near the strict threshold.
    cpu = sorted(b['cpu_usec'] for b in entry['batches'])
    latencies = sorted(ns for b in entry['batches'] for ns in b['latencies_ns'])
    return (cpu[(len(cpu) - 1) // 2] + cpu[len(cpu) // 2],
            latencies[(len(latencies) - 1) // 2], latencies[(95 * len(latencies) + 99) // 100 - 1],
            entry['final_counters']['memory_peak_bytes'])


def validate_pixels(entry, reference):
    values = entry['pixels_vs_imgproxy']
    for bg in ('black', 'white', 'alpha'):
        pixel = values[bg]
        mae, rmse, maximum = (pixel[key] for key in ('mae', 'rmse', 'max_error'))
        if (type(maximum) is not int or not 0 <= maximum <= 255
                or pixel['exact'] is not (maximum == 0) or (mae == 0) != (maximum == 0)
                or mae > rmse + 1e-12 or rmse > maximum + 1e-12
                or (rmse == 0 and pixel['psnr_db'] is not None)
                or (rmse and (not number(pixel['psnr_db'])
                              or not math.isclose(pixel['psnr_db'], 20 * math.log10(255 / rmse), abs_tol=1e-9)))):
            raise ValueError('Inconsistent V3 pixel comparison')
    if (entry['output']['sha256'] == reference['output']['sha256']
            and (entry['output']['bytes'] != reference['output']['bytes'] or not values['exact_visible_pixels'])):
        raise ValueError('Same output digest has inconsistent size or decoded pixels')


def validate_case(case, definition, settings, mode, fingerprints, arch):
    if (any(case[k] != v for k, v in definition.items()) or case['status'] != 'complete'
            or set(case['engines']) != set(ENGINES) or case['preflight_order'] != list(preflight_order(case))
            or type(case.get('deadline_exceeded', False)) is not bool or not number(case['elapsed_seconds'], True)):
        raise ValueError('Changed V3 case definition, engine order, duration or completion')
    v2_mode = 'preflight' if mode == 'preflight' else 'measure'
    reference_ok = case['engines']['imgproxy']['status'] == 'success'
    retained = 0
    for engine, entry in case['engines'].items():
        validate_entry(case, engine, entry, settings, v2_mode, reference_ok)
        if not entry['attempted'] and ('output' in entry or entry['batches'] or 'summary' in entry):
            raise ValueError('Unattempted engine has raw requests or output')
        if entry['status'] == 'success':
            if 'error' in entry:
                raise ValueError('Successful V3 trial has an engine error')
            if v2_mode == 'measure' and min(raw_metrics(entry)) <= 0:
                raise ValueError('Invalid V3 CPU, latency or peak memory measurement')
            if 'swap_bytes' in settings:
                resources.extra_values(entry)
            if engine in MODES and reference_ok:
                validate_pixels(entry, case['engines']['imgproxy'])
            for key in ('cpu_usec', 'user_usec', 'system_usec', 'nr_throttled', 'throttled_usec'):
                if sum(b[key] for b in entry['batches']) > entry['final_counters'][key]:
                    raise ValueError('V3 batch counters exceed lifetime service counters')
        retained += register_samples(entry, fingerprints, arch, case['id'], engine)
    return retained


@dataclass
class CaseScore:
    # One reason mask for each architecture, Pixstride mode and repetition.
    trials: dict = field(default_factory=dict)
    # Only eight raw integer metrics per eligible pair, independent of HTTP sample count.
    metric_pairs: dict = field(default_factory=dict)
    resource_flags: dict = field(default_factory=dict)
    reference_zero: set = field(default_factory=set)
    stronger: bool = True
    worst_ratio: float = 0
    bottleneck: tuple = ()


def score_observation(score, trial, case, own, ref, settings, bytes_count, ref_metrics, *, allow_zero=False):
    expired = case.get('deadline_exceeded') or case['elapsed_seconds'] >= settings['case_deadline_seconds']
    mask = DEADLINE if expired else 0
    if ref['status'] != 'success':
        mask |= REFERENCE
    if own['status'] != 'success':
        mask |= ENGINE
    if not mask & (REFERENCE | ENGINE):
        if quality_failures(case, own):
            mask |= PIXELS
        size, base = own['output']['bytes'], ref['output']['bytes']
        bytes_count['paired_responses'] += 1
        bytes_count['pixstride_bytes'] += size
        bytes_count['imgproxy_bytes'] += base
        bytes_count['smaller' if size < base else 'larger' if size > base else 'same'] += 1
        if settings['batches']:
            own_metrics = raw_metrics(own)
            if not mask:
                score.metric_pairs.setdefault(trial[:2], []).append((own_metrics, ref_metrics))
            extended = 'swap_bytes' in settings
            actuals, references = own_metrics, ref_metrics
            names = resources.METRICS[:4]
            if extended:
                names = resources.METRICS
                actuals += resources.extra_values(own)
                references += resources.extra_values(ref)
            resources.record_comparison(score.resource_flags, resources.SIZE, size, base)
            for name, actual, target_value, reason in zip(names, actuals, references,
                                                        (CPU, P50, P95, MEMORY, SWAP, READ, WRITE)):
                flag = resources.record_comparison(score.resource_flags, name, actual, target_value,
                                                   allow_zero and name in resources.EXTRA)
                if flag:
                    score.stronger = False
                needs_margin = reason == MEMORY or (extended and name in resources.RESOURCE_METRICS)
                if flag == resources.ZERO_PAIR or (flag == resources.BELOW_MARGIN and not needs_margin):
                    continue
                if flag:
                    mask |= reason
                    if flag == resources.UNKNOWN:
                        mask |= UNAVAILABLE
                    elif target_value:
                        ratio = actual / target_value
                        distance = ratio / .75 if needs_margin else ratio
                        if distance > score.worst_ratio:
                            score.worst_ratio = distance
                            score.bottleneck = (*trial, name, ratio)
    score.trials[trial] = mask


def increment(counts, mask):
    counts['total_cases'] += 1
    if mask:
        counts['failed_cases'] += 1
        for reason in reason_names(mask):
            counts['loss_reasons'][reason] += 1
    else:
        counts['passing_cases'] += 1


def new_counts():
    return dict(total_cases=0, passing_cases=0, failed_cases=0, loss_reasons=Counter())


def summarize_cases(definitions, scores, mode, minimum_percent=None):
    result = new_counts()
    by_arch = {a: new_counts() for a in ARCHES}
    by_mode = {m: new_counts() for m in MODES}
    by_pair = {a: {m: new_counts() for m in MODES} for a in ARCHES}
    by_family = defaultdict(new_counts)
    stronger = 0
    closest, losses = [], []
    expected_trials = len(ARCHES) * len(MODES) * (3 if mode == 'measure' else 1)
    for case in definitions:
        identifier = case['id']
        score = scores[identifier]
        if len(score.trials) != expected_trials:
            raise ValueError(f'Incomplete V3 trial coverage for {identifier}')
        combined = 0
        arch_masks, mode_masks, pair_masks = Counter(), Counter(), Counter()
        for (arch, engine, _rep), mask in score.trials.items():
            combined |= mask
            arch_masks[arch] |= mask
            mode_masks[engine] |= mask
            pair_masks[arch, engine] |= mask
        for arch in ARCHES:
            increment(by_arch[arch], arch_masks[arch])
            for engine in MODES:
                increment(by_pair[arch][engine], pair_masks[arch, engine])
        for engine in MODES:
            increment(by_mode[engine], mode_masks[engine])
        increment(by_family[case['family']], combined)
        increment(result, combined)
        if not combined and score.stronger:
            stronger += 1
        if combined:
            losses.append(dict(id=identifier, family=case['family'], failed_trials=[
                dict(architecture=a, engine=e, repetition=r, reasons=reason_names(mask))
                for (a, e, r), mask in sorted(score.trials.items()) if mask]))
            if not (combined & ~PERFORMANCE) and score.bottleneck:
                arch, engine, rep, metric, ratio = score.bottleneck
                closest.append(dict(id=identifier, family=case['family'], architecture=arch, engine=engine,
                                    repetition=rep, metric=metric, pixstride_to_imgproxy=ratio,
                                    ratio_to_passing_boundary=score.worst_ratio))
    result.update(by_architecture=by_arch, by_mode=by_mode, by_architecture_mode=by_pair,
                  by_family=dict(sorted(by_family.items())), failed_cases_detail=losses,
                  closest_performance_losses=sorted(closest, key=lambda x: (x['ratio_to_passing_boundary'], x['id']))[:25],
                  passing_percent=100 * result['passing_cases'] / len(definitions),
                  quarter_lower_all_metrics_cases=stronger if mode != 'preflight' else None,
                  qualified=qualified(result['passing_cases'], minimum_percent) if mode == 'measure' else None)
    return result


def paired_performance(scores, settings):
    repetitions = settings['repetitions']
    # raw_metrics returns twice the median batch CPU in microseconds, latency nanoseconds and cgroup bytes.
    divisors = (2 * settings['requests_per_batch'] * 1000, 1_000_000, 1_000_000, 1024**2)
    groups = {arch: {} for arch in ARCHES}
    for arch in ARCHES:
        for engine in MODES:
            pairs = [score.metric_pairs.get((arch, engine), ()) for score in scores.values()]
            complete = [case_pairs for case_pairs in pairs if len(case_pairs) == repetitions]
            metrics = {}
            for i, (name, divisor) in enumerate(zip(METRIC_LABELS, divisors)):
                values = {'pixstride': [], 'imgproxy': [], 'pixstride_to_imgproxy': []}
                for case_pairs in complete:
                    values['pixstride'].append(median(own[i] for own, _ in case_pairs) / divisor)
                    values['imgproxy'].append(median(ref[i] for _, ref in case_pairs) / divisor)
                    values['pixstride_to_imgproxy'].append(median(own[i] / ref[i] for own, ref in case_pairs))
                metrics[name] = {side: {'p50': percentile(v, .5), 'p90': percentile(v, .9)} if v else
                                       {'p50': None, 'p90': None} for side, v in values.items()}
            groups[arch][engine] = dict(included_cases=len(complete), excluded_cases=len(scores) - len(complete),
                                        usable_trial_pairs=sum(map(len, pairs)), used_trial_pairs=len(complete) * repetitions,
                                        total_trial_pairs=len(scores) * repetitions, metrics=metrics)
    return dict(policy=PAIR_POLICY, by_architecture_mode=groups)


def aggregate(reports, mode='measure', pins=None, actions=None, fixtures_manifest=None, *,
              candidate_revision=None, rescore_as=None, minimum_percent=None):
    """Consume (raw report dict, SHA-256 of uncompressed JSON) pairs one shard at a time."""
    canonical = json.loads(PINS.read_text())
    if pins is None:
        pins = canonical
    target(pins)
    digest = catalog_sha256()
    if canonical.get('catalog_sha256', digest) != digest:
        raise ValueError('V3 published baseline differs from the catalog lock')
    if candidate_revision is None:
        if pins['pixstride']['published'] is not True or type(pins['schema_version']) is not int or pins != canonical:
            raise ValueError('Published V3 reports require the committed release pins')
    else:
        validate_candidate_pins(pins, canonical)
        if pins['pixstride']['candidate']['revision'] != candidate_revision:
            raise ValueError('Independent candidate build pins differ from the selected revision')
    version = scoring_version = settings = None
    catalog = verify_catalog()
    selected = smoke_cases(catalog) if mode == 'pilot' else catalog
    partitions = [selected] if mode == 'pilot' else [select_shard(catalog, i) for i in range(SHARDS)]
    scores = {c['id']: CaseScore() for c in selected}
    reports_index, fingerprints, images = {}, set(), {}
    campaign, manifest, revision = None, None, None
    encoded_bytes = {a: {m: Counter(paired_responses=0, pixstride_bytes=0, imgproxy_bytes=0,
                                    smaller=0, same=0, larger=0) for m in MODES} for a in ARCHES}
    pilot_seconds = {}
    retained = 0
    for report, raw_sha256 in reports:
        try:
            if version is None:
                version = report['protocol_version']
                settings = protocol(mode, version)
                if rescore_as is not None and (mode == 'preflight' or (version, rescore_as) != ('3.1', '3.2')):
                    raise ValueError('Rescoring requires timed V3.1 raw evidence and V3.2 scoring')
                scoring_version = rescore_as or version
            elif version != report['protocol_version']:
                raise ValueError('Mixed V3 protocol versions')
            key, seconds = validate_header(report, mode, pins, digest, settings, candidate_revision)
            arch, rep, shard = key
            if key in reports_index:
                raise ValueError(f'Duplicate V3 architecture/repetition/shard {key}')
            current = workflow_identity(report, mode)
            attempt = report['workflow_run_attempt']
            if actions and (current[1:] != (actions[0], actions[2]) or attempt is None
                            or attempt > actions[1] or report['harness_revision'] != actions[3]):
                raise ValueError('V3 evidence differs from the collecting Actions run, attempt or checkout')
            if campaign is None:
                campaign, revision, manifest = current, report['harness_revision'], report['fixtures']
                verify_manifest(manifest)
                if fixtures_manifest is not None and manifest != fixtures_manifest:
                    raise ValueError('V3 evidence differs from the shared corpus artifact')
                if pins.get('corpus_sha256', manifest['corpus_sha256']) != manifest['corpus_sha256']:
                    raise ValueError('Wrong pinned V3 fixture corpus hash')
            elif campaign != current or revision != report['harness_revision'] or manifest != report['fixtures']:
                raise ValueError('Mixed V3 campaign, harness revision or fixture corpus')
            image_ids = {p: report['images'][p]['image_id'] for p in ('pixstride', 'imgproxy')}
            if images.setdefault(arch, image_ids) != image_ids:
                raise ValueError('Mixed native image identities within V3 campaign')
            definitions = partitions[shard]
            if report['case_order'] != [c['id'] for c in definitions] or len(report['cases']) != len(definitions):
                raise ValueError('Wrong V3 case order or shard coverage')
            for case, definition in zip(report['cases'], definitions):
                retained += validate_case(case, definition, settings, mode, fingerprints, arch)
                ref = case['engines']['imgproxy']
                measured = mode != 'preflight'
                ref_metrics = raw_metrics(ref) if measured and ref['status'] == 'success' else None
                score = scores[case['id']]
                if ref_metrics is not None and 'swap_bytes' in settings:
                    score.reference_zero.update(name for name, value in zip(resources.EXTRA, resources.extra_values(ref))
                                                if value == 0)
                for engine in MODES:
                    score_observation(score, (arch, engine, rep), case, case['engines'][engine],
                                      ref, settings, encoded_bytes[arch][engine], ref_metrics,
                                      allow_zero=scoring_version == '3.2')
            if mode == 'pilot':
                pilot_seconds[arch] = {c['id']: c['elapsed_seconds'] for c in report['cases']}
            reports_index[key] = dict(architecture=arch, repetition=rep, shard=shard,
                                      elapsed_seconds=seconds, workflow_run_attempt=attempt, raw_sha256=raw_sha256)
        except (KeyError, IndexError, TypeError, AttributeError, OverflowError) as error:
            raise ValueError('Malformed V3 raw evidence: ' + str(error)) from error
    require_cohort_keys(set(reports_index), mode)
    outcome = summarize_cases(selected, scores, mode, minimum_percent)
    if candidate_revision is not None:
        outcome.update(target_kind='unreleased-candidate', candidate_qualified=outcome['qualified'], qualified=None)
    attempts = sorted({r['workflow_run_attempt'] for r in reports_index.values() if r['workflow_run_attempt'] is not None})
    result = dict(schema_version=1, suite_id=SUITE, protocol_version=version, mode=mode,
                  coverage_complete=True, required_passing_cases=resources.minimum_cases(CASE_COUNT, minimum_percent),
                  report_count=len(reports_index), retained_timed_requests=retained,
                  campaign_id=campaign[0], workflow_run_id=campaign[1], workflow_run_attempts=attempts,
                  workflow_url=campaign[2], harness_revision=revision, versions=pins, images=images,
                  catalog_sha256=digest, corpus_sha256=manifest['corpus_sha256'], protocol=settings,
                  encoded_bytes=encoded_bytes, raw_reports=[reports_index[k] for k in sorted(reports_index)], **outcome)
    if scoring_version == '3.2':
        result['scoring_protocol_version'] = scoring_version
    if mode != 'preflight':
        result['paired_performance'] = paired_performance(scores, settings)
        result['resource_scorecard'] = resources.scorecard(scores, REFERENCE | ENGINE | DEADLINE | PIXELS,
                                                          scoring_version, mode, minimum_percent)
    if mode == 'pilot':
        result['pilot_case_seconds'] = pilot_seconds
    return result


def performance_table(diagnostics):
    lines = ['', '## Paired CPU, latency and peak memory', '', diagnostics['policy'], '',
             '| Architecture | Mode | Cases included / total | Trial pairs used / usable / total |',
             '|---|---|---:|---:|']
    values = ['', '| Architecture | Mode | Metric | Pixstride p50 / p90 | imgproxy p50 / p90 | Paired ratio p50 / p90 |',
              '|---|---|---|---:|---:|---:|']
    for a in ARCHES:
        for m in MODES:
            row = diagnostics['by_architecture_mode'][a][m]
            cases = row['included_cases']
            lines.append(f'| {a} | {m} | {cases:,} / {cases + row["excluded_cases"]:,} | '
                         f'{row["used_trial_pairs"]:,} / {row["usable_trial_pairs"]:,} / {row["total_trial_pairs"]:,} |')
            for metric, label in METRIC_LABELS.items():
                columns = []
                for side in ('pixstride', 'imgproxy', 'pixstride_to_imgproxy'):
                    v = row['metrics'][metric][side]
                    columns.append(f'{v["p50"]:.4g} / {v["p90"]:.4g}' if cases else '—')
                values.append(f'| {a} | {m} | {label} | ' + ' | '.join(columns) + ' |')
    return lines + values


def markdown(r):
    mode = r['mode']
    label = {'pilot': 'Pilot', 'preflight': 'Preflight', 'measure': 'Measured campaign'}[mode]
    version = r.get('scoring_protocol_version', r['protocol_version'])
    rescored = version != r['protocol_version']
    if rescored:
        label = f'Rescored V{r["protocol_version"]} {label.lower()} (V{version} rules)'
    count, total = r['passing_cases'], r['total_cases']
    product = r['versions']['pixstride']
    product_label = f'Pixstride {product["version"]}'
    subject = 'The campaign'
    qualifies = r['qualified']
    if product['published'] is False:
        label = f'Unreleased candidate — {label}'
        product_label = f'Unreleased Pixstride candidate `{product["candidate"]["revision"]}` (package {product["version"]})'
        subject = 'The unreleased candidate'
        qualifies = r['candidate_qualified']
    if mode == 'measure':
        threshold = 'met' if qualifies else 'missed'
        headline = (f'**{count:,}/{total:,} distinct cases ({r["passing_percent"]:.2f}%) passed.** '
                    f'{subject} {threshold} the threshold of {r["required_passing_cases"]:,} cases.')
    elif mode == 'pilot':
        headline = (f'**Pilot only.** {count}/{total} pilot cases passed the measured checks in both '
                    'modes on both architectures for one repetition. Qualification requires the full campaign.')
    else:
        headline = (f'**Preflight only.** {count:,}/{total:,} cases passed the output and lifecycle '
                    'checks in both modes on both architectures. Performance was unmeasured.')
    lines = [f'# Pixstride benchmark V3 — {label}', '', headline, '',
             f'{product_label} and imgproxy {r["versions"]["imgproxy"]["version"]}. '
             f'{r["report_count"]} raw shards, {r["retained_timed_requests"]:,} retained timed requests.']
    if rescored:
        lines.extend(['', f'The original V{r["protocol_version"]} collection supplies every measurement. '
                      f'This replay applies V{version} scoring to the same raw shards.'])
    if r['workflow_url']:
        lines.extend(['', f'[Collection run]({r["workflow_url"]}), attempts {", ".join(map(str, r["workflow_run_attempts"]))}, '
                      f'at harness revision `{r["harness_revision"]}`.'])
    if mode != 'preflight':
        expanded = version != '3.0'
        rule = ('at least 25% lower CPU, RAM, peak swap, disk reads and disk writes, and strictly lower HTTP p50 and p95'
                if expanded else 'at least 25% lower peak RAM and strictly lower CPU, HTTP p50 and p95')
        rule = f'Protocol {version} requires {rule} in every trial with valid pixels.'
        if version == '3.2':
            rule += ' A measured zero for both engines also passes for peak swap, disk reads and disk writes.'
        lines.extend(['', rule,
                      '', '## Per-metric case results', ''])
        if version == '3.2':
            lines.extend(['All cases stay in the denominator. “Accepted 0/0” counts cases that needed at least one '
                          'measured zero pair and met the metric in every trial. Strict wins and ≥25% lower each '
                          'require a reduction in every trial. Unknown counters and invalid outputs earn no pass.',
                          '', '| Metric | Passing (%) | Accepted 0/0 | Strict wins (%) | ≥25% lower (%) | Other ties | '
                          'Regressed | Unavailable | Invalid |', '|---|---:|---:|---:|---:|---:|---:|---:|---:|'])
        else:
            lines.extend(['All cases stay in the denominator. A tie includes a mix of improvements and equality '
                          'with no regression. Both zero is a tie. Unknown counters and invalid outputs earn no win.',
                          '', '| Metric | Strict wins (%) | ≥25% lower (%) | Ties | Regressed | Unavailable | Invalid |',
                          '|---|---:|---:|---:|---:|---:|---:|'])
        card = r['resource_scorecard']
        for name, title in zip((*resources.METRICS, resources.SIZE), resources.LABELS):
            row = card['metrics'][name]
            strict, quarter = '—', '—'
            if row['strict_percent'] is not None:
                strict = f'{row["strict_wins"]:,} ({row["strict_percent"]:.2f}%)'
                quarter = f'{row["quarter_wins"]:,} ({row["quarter_percent"]:.2f}%)'
            prefix = ''
            if version == '3.2':
                passing = (f'{row["required_passes"]:,} ({row["required_percent"]:.2f}%)'
                           if name != resources.SIZE else '—')
                accepted = f'{row["zero_zero_accepted"]:,}' if name in resources.EXTRA else '—'
                prefix = f'{passing} | {accepted} | '
            lines.append(f'| {title} | {prefix}{strict} | {quarter} | {row["ties"]:,} | {row["regressions"]:,} | '
                         f'{row["unavailable"]:,} | {row["invalid"]:,} |')
        if expanded:
            ceiling = card['strict_win_ceiling' if version == '3.2' else 'joint_win_ceiling']
            lines.append(f'\nAll seven strictly lower: {card["all_strict_wins"]:,}/{total:,}. '
                         f'The reference used zero swap, disk reads or disk writes in at least one trial '
                         f'for {card["cases_with_reference_zero"]:,} distinct cases. Even if Pixstride '
                         f'used zero of each resource, at most {ceiling:,}/{total:,} '
                         'could strictly improve all seven on these reference observations.')
        lines.append(f'\nAll {"seven" if expanded else "four historical"} metrics at least 25% lower: '
                     f'{r["quarter_lower_all_metrics_cases"]:,}/{total:,}.')
    lines.extend(['', '## Passing cases', '', '| Architecture | Pixstride mode | Cases |',
                  '|---|---|---:|'])
    for a in ARCHES:
        for m in MODES:
            row = r['by_architecture_mode'][a][m]
            lines.append(f'| {a} | {m} | {row["passing_cases"]:,}/{total:,} |')
        lines.append(f'| {a} | both | {r["by_architecture"][a]["passing_cases"]:,}/{total:,} |')
    for m in MODES:
        lines.append(f'| both | {m} | {r["by_mode"][m]["passing_cases"]:,}/{total:,} |')
    if 'paired_performance' in r:
        lines.extend(performance_table(r['paired_performance']))
    lines.extend(['', '## Failures', '', 'Counts refer to distinct cases. A case can have several reasons.',
                  '', '| Reason | Cases |', '|---|---:|'])
    for reason in REASONS:
        lines.append(f'| {reason} | {r["loss_reasons"].get(reason, 0):,} |')
    lines.extend(['', '| Family | Passing | Failed | Most frequent loss reasons |', '|---|---:|---:|---|'])
    for family, row in sorted(r['by_family'].items()):
        reasons = ', '.join(f'{k} ({v})' for k, v in sorted(row['loss_reasons'].items(), key=lambda x: (-x[1], x[0])))
        lines.append(f'| {family} | {row["passing_cases"]}/{row["total_cases"]} | {row["failed_cases"]} | {reasons or "—"} |')
    if r['closest_performance_losses']:
        lines.extend(['', '### Closest cases that failed only on performance', '',
                      'Cases are ranked by their worst ratio relative to the passing boundary. '
                      'The CPU and latency boundaries require strict improvement.',
                      '', '| Case | Architecture / mode / repeat | Limiting metric | Pixstride / imgproxy |',
                      '|---|---|---|---:|'])
        for row in r['closest_performance_losses']:
            lines.append(f'| {row["id"]} | {row["architecture"]} / {row["engine"]} / {row["repetition"]} | '
                         f'{row["metric"]} | {row["pixstride_to_imgproxy"]:.5f} |')
    lines.extend(['', '## Encoded output size', '', 'Paired successful responses, one per case and repetition. '
                  'Encoded size is descriptive and carries no qualification threshold.', '',
                  '| Architecture | Mode | Pairs | Pixstride bytes | imgproxy bytes | Smaller / equal / larger |',
                  '|---|---|---:|---:|---:|---:|'])
    for a in ARCHES:
        for m in MODES:
            b = r['encoded_bytes'][a][m]
            lines.append(f'| {a} | {m} | {b["paired_responses"]:,} | {b["pixstride_bytes"]:,} | '
                         f'{b["imgproxy_bytes"]:,} | {b["smaller"]:,} / {b["same"]:,} / {b["larger"]:,} |')
    if mode == 'pilot':
        lines.extend(['', '## Pilot elapsed time', '', '| Case | amd64 (s) | arm64 (s) |', '|---|---:|---:|'])
        durations = r['pilot_case_seconds']
        for key in durations['amd64']:
            lines.append(f'| {key} | {durations["amd64"][key]:.2f} | {durations["arm64"][key]:.2f} |')
        for raw in r['raw_reports']:
            lines.append(f'\n{raw["architecture"]} shard wall time was {raw["elapsed_seconds"]:.1f} seconds.')
    return '\n'.join(lines) + '\n'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--reports', type=Path, nargs='+', required=True)
    parser.add_argument('--versions', type=Path, default=PINS)
    parser.add_argument('--candidate-revision', help='Score an unreleased checkout using independently generated native pins')
    parser.add_argument('--fixtures-manifest', type=Path, help='Independent shared corpus artifact manifest')
    parser.add_argument('--rescore-as', choices=['3.2'],
                        help='Apply V3.2 scoring to the original timed V3.1 raw evidence')
    parser.add_argument('--minimum-pass-percent', type=int, metavar='PERCENT',
                        help='Inclusive share required jointly and per metric. Omit to replay the historical >90%% target.')
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--markdown', type=Path, required=True)
    kinds = parser.add_mutually_exclusive_group()
    kinds.add_argument('--pilot', action='store_true', help='Summarize the fixed two-architecture pilot')
    kinds.add_argument('--preflight', action='store_true', help='Check full output coverage without timing')
    args = parser.parse_args()
    mode = 'pilot' if args.pilot else 'preflight' if args.preflight else 'measure'
    try:
        env = os.environ
        actions = None
        if env.get('GITHUB_ACTIONS') == 'true' and not args.rescore_as:
            run = env['GITHUB_RUN_ID']
            url = f'{env["GITHUB_SERVER_URL"]}/{env["GITHUB_REPOSITORY"]}/actions/runs/{run}'
            actions = (run, int(env['GITHUB_RUN_ATTEMPT']), url, env['GITHUB_SHA'])
        fixture_manifest = json.loads(args.fixtures_manifest.read_text()) if args.fixtures_manifest else None
        result = aggregate(report_files(args.reports), mode, json.loads(args.versions.read_text()), actions,
                           fixture_manifest, candidate_revision=args.candidate_revision, rescore_as=args.rescore_as,
                           minimum_percent=args.minimum_pass_percent)
        for path in (args.output, args.markdown):
            path.parent.mkdir(parents=True, exist_ok=True)
        with args.output.open('w') as stream:
            json.dump(result, stream, separators=(',', ':'), allow_nan=False, sort_keys=True)
            stream.write('\n')
        args.markdown.write_text(markdown(result))
        qualification = (f'Unreleased candidate qualification: {result["candidate_qualified"]}'
                         if args.candidate_revision else f'Qualification: {result["qualified"]}')
        label = (f'V{result["protocol_version"]} {mode} rescored as V{args.rescore_as}'
                 if args.rescore_as else f'V3 {mode}')
        print(f'{label}: {result["passing_cases"]}/{result["total_cases"]} cases passed, '
              f'{result["report_count"]} validated shards. {qualification}')
    except (ValueError, OSError, KeyError, EOFError) as error:
        parser.exit(1, f'V3 report validation failed: {error}\n')


if __name__ == '__main__':
    main()
