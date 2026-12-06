#!/usr/bin/env python3
"""Score one complete V4 campaign under the V4 rules: protocol 3.2 margins, strict wins, repeated wins.

Raw shards are validated and scored by the V3 report code, bound to the V4 catalog, corpus
and pins. This module adds the strict-win and repeated-win rules and the per-family,
source-kind, output-format and scale breakdowns, from the same per-comparison evidence.
"""
import argparse
from collections import Counter
import itertools
import json
import os
from pathlib import Path

import benchmark_v3_resources as resources
import benchmark_v4_binding as binding
import benchmark_v4_catalog as catalog
from benchmark_v4_fixtures import verify_manifest

v2_report = binding.private_copy('benchmark_v2_report', MIMES=catalog.MIMES)
v3 = binding.private_copy('benchmark_v3_report', **binding.CATALOG, CASE_COUNT=catalog.CASE_COUNT,
                          PINS=binding.VERSIONS, SUPPORTED_PROTOCOLS=(binding.PROTOCOL_VERSION,),
                          validate_entry=v2_report.validate_entry,
                          validate_candidate_pins=binding.candidate.validate_pins, verify_manifest=verify_manifest)
_protocol_summary = v3.summarize_cases
report_files = v3.report_files

STRICT_METRICS = resources.METRICS[:4]  # CPU per request, HTTP p50, HTTP p95, peak RAM
INVALID = v3.REFERENCE | v3.ENGINE | v3.DEADLINE | v3.PIXELS
STRICT_REASONS = (*v3.reason_names(INVALID), *STRICT_METRICS, 'resource_unavailable')
BREAKDOWNS = (('format', 'Output format'), ('scale', 'Scale (0 = boundary fixtures)'), ('category', 'Category'),
              ('source_format', 'Source container'), ('family', 'Family'), ('input_kind', 'Source kind'))
RULES = dict(
    protocol_3_2='CPU time per request and peak RAM each at least 25% lower than imgproxy, HTTP p50 and p95 '
                 'strictly faster, peak swap, disk reads and disk writes each at least 25% lower or zero on both, '
                 'in every paired comparison, with pixels inside the budget.',
    strict='CPU time per request, peak RAM, HTTP p50 and HTTP p95 each strictly lower than imgproxy in every '
           'paired comparison, with pixels inside the budget. A tie or a loss in one comparison loses the workload.',
    repeated='Pixels inside the budget in every paired comparison and, on each architecture in each Pixstride '
             'mode, CPU time per request, peak RAM, HTTP p50 and HTTP p95 all strictly lower than imgproxy in '
             'more than half of the repetitions. A loss that the other repetitions do not repeat is set aside.')


def strict_verdict(score, mask):
    """Reasons a workload loses the strict rule (none for a win), and whether ties alone cost it."""
    reasons = list(v3.reason_names(mask & INVALID))
    lost = bool(reasons)
    for name in STRICT_METRICS:
        # Flags accumulate over every comparison in which both engines answered.
        flags = score.resource_flags.get(name)
        if flags is not None and flags & (resources.WORSE | resources.EQUAL | resources.UNKNOWN):
            reasons.append(name)
            lost = lost or bool(flags & (resources.WORSE | resources.UNKNOWN))
    if not reasons and any(name not in score.resource_flags for name in STRICT_METRICS):
        reasons.append('resource_unavailable')
        lost = True
    return reasons, bool(reasons) and not lost


def repeated_verdict(score, mask, repetitions):
    """Reasons a workload loses the repeated rule (none for a win)."""
    reasons = list(v3.reason_names(mask & INVALID))
    if reasons:
        return reasons
    lost = set()
    for group in itertools.product(v3.ARCHES, v3.MODES):
        # One (Pixstride, imgproxy) pair of raw metrics per repetition whose outputs were valid.
        losses = [{name for name, own, ref in zip(STRICT_METRICS, *pair) if own is None or ref is None or own >= ref}
                  for pair in score.metric_pairs.get(group, ())]
        if 2 * sum(not names for names in losses) <= repetitions:
            lost.update(*losses)
            if len(losses) < repetitions:
                lost.add('resource_unavailable')
    return [name for name in STRICT_REASONS if name in lost]


def breakdown_value(case, field):
    return case['source'].rsplit('.', 1)[1] if field == 'source_format' else case[field]


def summarize_cases(definitions, scores, mode, minimum_percent=None):
    """The V3 protocol summary, plus the strict rule and the V4 breakdowns of both rules."""
    outcome = _protocol_summary(definitions, scores, mode, minimum_percent)
    timed = mode != 'preflight'
    tables = {field: {} for field, _ in BREAKDOWNS}
    wins = tie_only = repeated_wins = 0
    reason_counts, losses = Counter(), []
    repeated_counts, repeated_losses = Counter(), []
    repetitions = 3 if mode == 'measure' else 1
    for case in definitions:
        score = scores[case['id']]
        mask = 0
        for trial in score.trials.values():
            mask |= trial
        reasons = repeated = ()
        if timed:
            repeated = repeated_verdict(score, mask, repetitions)
            reasons, ties = strict_verdict(score, mask)
            if not mask and reasons:
                raise ValueError(f'{case["id"]} passes protocol 3.2 but not the strict rule')
            if reasons:
                losses.append(dict(id=case['id'], reasons=reasons))
                reason_counts.update(reasons)
                tie_only += ties
            else:
                wins += 1
                if repeated:
                    raise ValueError(f'{case["id"]} is a strict win but not a repeated win')
            if repeated:
                repeated_losses.append(dict(id=case['id'], reasons=repeated))
                repeated_counts.update(repeated)
            else:
                repeated_wins += 1
        for field, rows in tables.items():
            row = rows.setdefault(breakdown_value(case, field), dict(
                total_cases=0, protocol_3_2_passes=0, strict_wins=0 if timed else None,
                repeated_wins=0 if timed else None,
                protocol_3_2_loss_reasons=Counter(), strict_loss_reasons=Counter()))
            row['total_cases'] += 1
            if mask:
                row['protocol_3_2_loss_reasons'].update(v3.reason_names(mask))
            else:
                row['protocol_3_2_passes'] += 1
            if reasons:
                row['strict_loss_reasons'].update(reasons)
            elif timed:
                row['strict_wins'] += 1
            if timed and not repeated:
                row['repeated_wins'] += 1
    total = len(definitions)
    comparisons = len(v3.ARCHES) * len(v3.MODES) * repetitions
    outcome.update(rules=RULES, comparisons_per_case=comparisons,
                   breakdowns={field: {str(value): rows[value] for value in sorted(rows)}
                               for field, rows in tables.items()},
                   strict_rule=dict(wins=wins, losses=total - wins, win_percent=100 * wins / total,
                                    loss_reasons={name: reason_counts.get(name, 0) for name in STRICT_REASONS},
                                    tie_only_losses=tie_only, losses_detail=losses) if timed else None,
                   repeated_rule=dict(wins=repeated_wins, losses=total - repeated_wins,
                                      win_percent=100 * repeated_wins / total,
                                      loss_reasons={name: repeated_counts.get(name, 0) for name in STRICT_REASONS},
                                      losses_detail=repeated_losses) if timed else None)
    return outcome


v3.summarize_cases = summarize_cases


def aggregate(reports, mode='measure', pins=None, actions=None, fixtures_manifest=None, *,
              candidate_revision=None, minimum_percent=None):
    """Consume (raw shard dict, SHA-256 of its uncompressed JSON) pairs from one V4 campaign."""
    if binding.pin_required(mode, candidate_revision is not None) and binding.corpus_pin(binding.canonical_pins()) is None:
        raise ValueError('benchmarks/versions-v4.json pins no corpus_sha256; this V4 evidence cannot qualify')
    return v3.aggregate(reports, mode, pins, actions, fixtures_manifest,
                        candidate_revision=candidate_revision, minimum_percent=minimum_percent)


def share(count, total):
    return f'{count:,}/{total:,} ({100 * count / total:.2f}%)'


def reasons_text(counts):
    return ', '.join(f'{name} ({count})' for name, count in sorted(counts.items(), key=lambda x: (-x[1], x[0]))) or '—'


def breakdown_table(result, field, title, with_reasons=False):
    rows = result['breakdowns'][field]
    timed = result['strict_rule'] is not None
    lines = ['', f'### {title}', '',
             '| ' + title.split(' (')[0] + ' | Workloads | Protocol 3.2 passes | Strict wins | Repeated wins |'
             + (' Strict-rule loss reasons |' if with_reasons else ''),
             '|---|---:|---:|---:|---:|' + ('---|' if with_reasons else '')]
    for value, row in rows.items():
        strict = f'{row["strict_wins"]:,} | {row["repeated_wins"]:,}' if timed else '— | —'
        lines.append(f'| {value} | {row["total_cases"]:,} | {row["protocol_3_2_passes"]:,} | {strict} |'
                     + (f' {reasons_text(row["strict_loss_reasons"])} |' if with_reasons else ''))
    return lines


def rules_section(result):
    total, strict, repeated = result['total_cases'], result['strict_rule'], result['repeated_rule']
    lines = ['## Three rules, same measurements', '',
             f'Each workload has {result["comparisons_per_case"]} paired comparisons: two architectures, two '
             'Pixstride modes and every repetition.', '', '| Rule | Workloads |', '|---|---:|']
    if strict is None:
        lines.append(f'| Output and lifecycle checks (nothing was timed) | {share(result["passing_cases"], total)} |')
    else:
        lines.extend([f'| Protocol 3.2 margins. {RULES["protocol_3_2"]} | {share(result["passing_cases"], total)} |',
                      f'| Strict win. {RULES["strict"]} | {share(strict["wins"], total)} |',
                      f'| Repeated win. {RULES["repeated"]} | {share(repeated["wins"], total)} |',
                      '', f'Workloads that lost the strict rule on ties alone: {strict["tie_only_losses"]:,}. '
                      'Losses by reason, in distinct workloads (a workload can have several):',
                      '', '| Reason | Strict rule | Repeated rule |', '|---|---:|---:|'])
        lines.extend(f'| {name} | {count:,} | {repeated["loss_reasons"][name]:,} |'
                     for name, count in strict['loss_reasons'].items())
    for field, title in BREAKDOWNS[:4]:
        lines.extend(breakdown_table(result, field, title))
    return lines


def markdown(result):
    """The V3 protocol report, with the V4 rules first and the long breakdowns last."""
    text = v3.markdown(result).replace('# Pixstride benchmark V3 — ', '# Pixstride benchmark V4 — ', 1)
    head, separator, rest = text.partition('\n## ')
    lines = [head.rstrip('\n'), '', *rules_section(result), '', '## ' + rest.rstrip('\n') if separator else '']
    lines.extend(['', '## The rules by family and source kind'])
    for field, title in BREAKDOWNS[4:]:
        lines.extend(breakdown_table(result, field, title, with_reasons=result['strict_rule'] is not None))
    return '\n'.join(lines) + '\n'


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--reports', type=Path, nargs='+', required=True)
    parser.add_argument('--versions', type=Path, default=binding.VERSIONS)
    parser.add_argument('--candidate-revision', help='Score an unreleased checkout using independently generated native pins')
    parser.add_argument('--fixtures-manifest', type=Path, help='Independent shared corpus artifact manifest')
    parser.add_argument('--minimum-pass-percent', type=int, metavar='PERCENT',
                        help='Inclusive share required for protocol 3.2, jointly and per metric (V3 campaigns use 95)')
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
        if env.get('GITHUB_ACTIONS') == 'true':
            run = env['GITHUB_RUN_ID']
            url = f'{env["GITHUB_SERVER_URL"]}/{env["GITHUB_REPOSITORY"]}/actions/runs/{run}'
            actions = (run, int(env['GITHUB_RUN_ATTEMPT']), url, env['GITHUB_SHA'])
        fixture_manifest = json.loads(args.fixtures_manifest.read_text()) if args.fixtures_manifest else None
        result = aggregate(report_files(args.reports), mode, json.loads(args.versions.read_text()), actions,
                           fixture_manifest, candidate_revision=args.candidate_revision,
                           minimum_percent=args.minimum_pass_percent)
        for path in (args.output, args.markdown):
            path.parent.mkdir(parents=True, exist_ok=True)
        with args.output.open('w') as stream:
            json.dump(result, stream, separators=(',', ':'), allow_nan=False, sort_keys=True)
            stream.write('\n')
        args.markdown.write_text(markdown(result))
        strict = result['strict_rule']
        qualification = (f'Unreleased candidate qualification: {result["candidate_qualified"]}'
                         if args.candidate_revision else f'Qualification: {result["qualified"]}')
        repeated = result['repeated_rule']
        print(f'V4 {mode}: {result["passing_cases"]}/{result["total_cases"]} workloads pass protocol '
              f'{result["protocol_version"]}, {"unmeasured" if strict is None else strict["wins"]} strict wins, '
              f'{"unmeasured" if repeated is None else repeated["wins"]} repeated wins, '
              f'{result["report_count"]} validated shards. {qualification}')
    except (ValueError, OSError, KeyError, EOFError) as error:
        parser.exit(1, f'V4 report validation failed (shared V3 scoring): {error}\n')


if __name__ == '__main__':
    main()
