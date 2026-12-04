# Pixstride benchmark V3 — Unreleased candidate — Pilot

**Pilot only.** 7/8 pilot cases passed the measured checks in both modes on both architectures for one repetition. Qualification requires the full campaign.

Unreleased Pixstride candidate `e12f3ce16c12a1c579fac6bfdcc96d76f1dc7a98` (package 0.8.0) and imgproxy 4.0.25. 2 raw shards, 1,152 retained timed requests.

[Collection run](https://github.com/lansbe/pixstride/actions/runs/47356831733), attempts 1, at harness revision `e12f3ce16c12a1c579fac6bfdcc96d76f1dc7a98`.

Protocol 3.2 requires at least 25% lower CPU, RAM, peak swap, disk reads and disk writes, and strictly lower HTTP p50 and p95 in every trial with valid pixels. A measured zero for both engines also passes for peak swap, disk reads and disk writes.

## Per-metric case results

All cases stay in the denominator. “Accepted 0/0” counts cases that needed at least one measured zero pair and met the metric in every trial. Strict wins and ≥25% lower each require a reduction in every trial. Unknown counters and invalid outputs earn no pass.

| Metric | Passing (%) | Accepted 0/0 | Strict wins (%) | ≥25% lower (%) | Other ties | Regressed | Unavailable | Invalid |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| CPU/request | 8 (100.00%) | — | 8 (100.00%) | 8 (100.00%) | 0 | 0 | 0 | 0 |
| HTTP p50 | 8 (100.00%) | — | 8 (100.00%) | 8 (100.00%) | 0 | 0 | 0 | 0 |
| HTTP p95 | 8 (100.00%) | — | 8 (100.00%) | 8 (100.00%) | 0 | 0 | 0 | 0 |
| Peak RAM | 7 (87.50%) | — | 8 (100.00%) | 7 (87.50%) | 0 | 0 | 0 | 0 |
| Peak swap | 8 (100.00%) | 8 | 0 (0.00%) | 0 (0.00%) | 0 | 0 | 0 | 0 |
| Disk reads | 8 (100.00%) | 8 | 0 (0.00%) | 0 (0.00%) | 0 | 0 | 0 | 0 |
| Disk writes | 8 (100.00%) | 8 | 0 (0.00%) | 0 (0.00%) | 0 | 0 | 0 | 0 |
| Encoded response (descriptive) | — | — | 4 (50.00%) | 3 (37.50%) | 0 | 4 | 0 | 0 |

All seven strictly lower: 0/8. The reference used zero swap, disk reads or disk writes in at least one trial for 8 distinct cases. Even if Pixstride used zero of each resource, at most 0/8 could strictly improve all seven on these reference observations.

All seven metrics at least 25% lower: 0/8.

## Passing cases

| Architecture | Pixstride mode | Cases |
|---|---|---:|
| amd64 | pixstride_default | 7/8 |
| amd64 | pixstride_native | 7/8 |
| amd64 | both | 7/8 |
| arm64 | pixstride_default | 8/8 |
| arm64 | pixstride_native | 8/8 |
| arm64 | both | 8/8 |
| both | pixstride_default | 7/8 |
| both | pixstride_native | 7/8 |

## Paired CPU, latency and peak memory

A usable trial pair requires both engines to succeed, the case to meet its deadline and the decoded output to meet its pixel budgets. For each architecture and mode, the summary uses pairs from cases with a usable pair in every repetition, including performance losses. Each case contributes the median across repetitions for each engine and the median of its within-repetition Pixstride/imgproxy ratios. Across cases, p50 and p90 use nearest rank with equal weight per case. Ratios below 1 favor Pixstride.

| Architecture | Mode | Cases included / total | Trial pairs used / usable / total |
|---|---|---:|---:|
| amd64 | pixstride_default | 8 / 8 | 8 / 8 / 8 |
| amd64 | pixstride_native | 8 / 8 | 8 / 8 / 8 |
| arm64 | pixstride_default | 8 / 8 | 8 / 8 / 8 |
| arm64 | pixstride_native | 8 / 8 | 8 / 8 / 8 |

| Architecture | Mode | Metric | Pixstride p50 / p90 | imgproxy p50 / p90 | Paired ratio p50 / p90 |
|---|---|---|---:|---:|---:|
| amd64 | pixstride_default | CPU (ms/request) | 1.804 / 726.7 | 5.855 / 1100 | 0.3132 / 0.6605 |
| amd64 | pixstride_default | Request p50 (ms) | 2.119 / 653.6 | 5.951 / 1078 | 0.4225 / 0.6953 |
| amd64 | pixstride_default | Request p95 (ms) | 2.552 / 661.7 | 6.556 / 1108 | 0.4592 / 0.6921 |
| amd64 | pixstride_default | Peak cgroup memory (MiB) | 8.656 / 109.5 | 20.47 / 170.7 | 0.4323 / 0.8488 |
| amd64 | pixstride_native | CPU (ms/request) | 1.794 / 726.9 | 5.855 / 1100 | 0.3102 / 0.6607 |
| amd64 | pixstride_native | Request p50 (ms) | 2.11 / 653.7 | 5.951 / 1078 | 0.431 / 0.6386 |
| amd64 | pixstride_native | Request p95 (ms) | 2.52 / 658.1 | 6.556 / 1108 | 0.4645 / 0.6361 |
| amd64 | pixstride_native | Peak cgroup memory (MiB) | 8.633 / 110.6 | 20.47 / 170.7 | 0.4283 / 0.8137 |
| arm64 | pixstride_default | CPU (ms/request) | 1.54 / 597 | 5.024 / 938.2 | 0.4158 / 0.6393 |
| arm64 | pixstride_default | Request p50 (ms) | 1.966 / 540.8 | 5.089 / 924.4 | 0.5402 / 0.6655 |
| arm64 | pixstride_default | Request p95 (ms) | 2.528 / 544.7 | 5.684 / 939.9 | 0.5795 / 0.6728 |
| arm64 | pixstride_default | Peak cgroup memory (MiB) | 8.281 / 106.2 | 22.2 / 165.3 | 0.3891 / 0.6948 |
| arm64 | pixstride_native | CPU (ms/request) | 1.559 / 595.5 | 5.024 / 938.2 | 0.4135 / 0.6348 |
| arm64 | pixstride_native | Request p50 (ms) | 1.95 / 539 | 5.089 / 924.4 | 0.5347 / 0.6145 |
| arm64 | pixstride_native | Request p95 (ms) | 2.553 / 543.1 | 5.684 / 939.9 | 0.5778 / 0.6218 |
| arm64 | pixstride_native | Peak cgroup memory (MiB) | 8.348 / 108.4 | 22.2 / 165.3 | 0.3883 / 0.681 |

## Failures

Counts refer to distinct cases. A case can have several reasons.

| Reason | Cases |
|---|---:|
| reference_error | 0 |
| engine_error | 0 |
| deadline | 0 |
| pixels | 0 |
| cpu_per_request | 0 |
| latency_p50 | 0 |
| latency_p95 | 0 |
| peak_memory | 1 |
| swap_peak_bytes | 0 |
| disk_read_bytes | 0 |
| disk_write_bytes | 0 |
| resource_unavailable | 0 |

| Family | Passing | Failed | Most frequent loss reasons |
|---|---:|---:|---|
| blur | 1/1 | 0 | — |
| exact-pixel-limit | 1/1 | 0 | — |
| gravity-fill | 1/1 | 0 | — |
| literal-crop | 1/1 | 0 | — |
| long-chain | 0/1 | 1 | peak_memory (1) |
| minimum-avif | 1/1 | 0 | — |
| one-pixel | 1/1 | 0 | — |
| sharpen | 1/1 | 0 | — |

### Closest cases that failed only on performance

Cases are ranked by their worst ratio relative to the passing boundary. The CPU and latency boundaries require strict improvement.

| Case | Architecture / mode / repeat | Limiting metric | Pixstride / imgproxy |
|---|---|---|---:|
| v3-s5-gradient-alpha-long-chain-3 | amd64 / pixstride_default / 1 | peak_memory | 0.84883 |

## Encoded output size

Paired successful responses, one per case and repetition. Encoded size is descriptive and carries no qualification threshold.

| Architecture | Mode | Pairs | Pixstride bytes | imgproxy bytes | Smaller / equal / larger |
|---|---|---:|---:|---:|---:|
| amd64 | pixstride_default | 8 | 4,189,143 | 4,092,440 | 4 / 0 / 4 |
| amd64 | pixstride_native | 8 | 4,189,143 | 4,092,440 | 4 / 0 / 4 |
| arm64 | pixstride_default | 8 | 4,189,042 | 4,092,412 | 4 / 0 / 4 |
| arm64 | pixstride_native | 8 | 4,189,042 | 4,092,412 | 4 / 0 / 4 |

## Pilot elapsed time

| Case | amd64 (s) | arm64 (s) |
|---|---:|---:|
| v3-one-pixel | 2.09 | 2.02 |
| v3-minimum-avif | 2.17 | 2.07 |
| v3-s2-animated-gif-literal-crop-2 | 2.10 | 2.04 |
| v3-s3-gray16-png-gravity-fill-1 | 2.25 | 2.17 |
| v3-s6-oriented-jpeg-sharpen-4 | 68.09 | 57.23 |
| v3-s4-vector-curves-blur-1 | 3.03 | 2.80 |
| v3-s5-gradient-alpha-long-chain-3 | 16.33 | 15.50 |
| v3-exact-pixel-limit | 7.19 | 6.03 |

amd64 shard wall time was 111.1 seconds.

arm64 shard wall time was 98.6 seconds.
