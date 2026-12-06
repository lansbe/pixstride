"""V4 scores three rules from the same comparisons: protocol 3.2, strict wins and repeated wins."""
import itertools
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / 'scripts'))
import benchmark_v3_resources as resources
import benchmark_v4_report as report

v3 = report.v3
GROUPS = list(itertools.product(v3.ARCHES, v3.MODES))
WIN, REFERENCE = (60, 60, 60, 60), (100, 100, 100, 100)


def definition(name):
    return dict(id=name, family='resize', format='jpeg', scale=1, category='photo', source='photo.png',
                input_kind='photo')


def score(repetitions=3, **changed):
    """Twelve comparisons won by a wide margin, except the ones named as arch_mode_repetition=metrics."""
    result = v3.CaseScore()
    for (arch, mode), repetition in itertools.product(GROUPS, range(1, repetitions + 1)):
        own = changed.get(f'{arch}_{mode.removeprefix("pixstride_")}_{repetition}', WIN)
        mask = 0
        if own == 'pixels':
            mask = v3.PIXELS
        else:
            result.metric_pairs.setdefault((arch, mode), []).append((own, REFERENCE))
            for name, actual, expected, reason in zip(report.STRICT_METRICS, own, REFERENCE,
                                                      (v3.CPU, v3.P50, v3.P95, v3.MEMORY)):
                flag = resources.record_comparison(result.resource_flags, name, actual, expected)
                if flag & (resources.WORSE | resources.EQUAL) or flag and reason in (v3.CPU, v3.MEMORY):
                    mask |= reason
        result.trials[(arch, mode, repetition)] = mask
    return result


def summarize(scores, mode='measure'):
    return report.summarize_cases([definition(name) for name in scores], scores, mode)


class RepeatedRule(unittest.TestCase):
    def test_one_repetition_lost_on_a_latency_is_set_aside_and_two_are_not(self):
        slow = (60, 60, 101, 60)
        result = summarize(dict(
            clean=score(),
            once=score(amd64_default_2=slow),
            spread=score(amd64_default_2=slow, arm64_native_1=slow, arm64_default_3=(60, 100, 60, 60)),
            twice=score(amd64_default_1=slow, amd64_default_3=(101, 60, 60, 60)),
            tied=score(arm64_native_1=(60, 100, 60, 60), arm64_native_2=(60, 100, 60, 60))))
        self.assertEqual(result['comparisons_per_case'], 12)
        self.assertEqual(result['strict_rule']['wins'], 1)
        repeated = result['repeated_rule']
        self.assertEqual((repeated['wins'], repeated['losses'], repeated['win_percent']), (3, 2, 60.0))
        self.assertEqual(repeated['losses_detail'], [
            dict(id='twice', reasons=['cpu_per_request', 'latency_p95']),
            dict(id='tied', reasons=['latency_p50'])])
        self.assertEqual(repeated['loss_reasons']['latency_p95'], 1)
        row = result['breakdowns']['family']['resize']
        self.assertEqual((row['total_cases'], row['strict_wins'], row['repeated_wins']), (5, 1, 3))

    def test_an_output_outside_its_budget_loses_whatever_the_other_repetitions_do(self):
        result = summarize(dict(clean=score(), broken=score(arm64_default_3='pixels')))
        self.assertEqual(result['repeated_rule']['wins'], 1)
        self.assertEqual(result['repeated_rule']['losses_detail'], [dict(id='broken', reasons=['pixels'])])

    def test_a_pilot_has_one_repetition_so_both_rules_agree(self):
        result = summarize(dict(clean=score(1), slow=score(1, amd64_native_1=(60, 60, 100, 60))), 'pilot')
        self.assertEqual(result['comparisons_per_case'], 4)
        self.assertEqual(result['strict_rule']['wins'], 1)
        self.assertEqual(result['repeated_rule']['losses_detail'], [dict(id='slow', reasons=['latency_p95'])])

    def test_a_missing_repetition_is_not_a_win(self):
        partial = score()
        partial.metric_pairs[GROUPS[0]] = partial.metric_pairs[GROUPS[0]][:1]
        self.assertEqual(report.repeated_verdict(partial, 0, 3), ['resource_unavailable'])
        self.assertEqual(report.repeated_verdict(score(), 0, 3), [])

    def test_the_report_names_the_three_rules_and_their_counts(self):
        result = summarize(dict(clean=score(), once=score(amd64_default_2=(60, 60, 101, 60))))
        text = '\n'.join(report.rules_section(result))
        self.assertIn('## Three rules, same measurements', text)
        self.assertIn('| 1/2 (50.00%) |', text)
        self.assertIn('| 2/2 (100.00%) |', text)
        self.assertIn('| latency_p95 | 1 | 0 |', text)
        self.assertIn('| Family | Workloads | Protocol 3.2 passes | Strict wins | Repeated wins |',
                      '\n'.join(report.breakdown_table(result, 'family', 'Family')))


if __name__ == '__main__':
    unittest.main()
