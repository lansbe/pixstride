# Pixstride benchmark V3 — Unreleased candidate — Pilot

**Pilot only.** 6/8 pilot cases passed the measured checks in both modes on both architectures for one repetition. Qualification requires the full campaign.

Unreleased Pixstride candidate `6e825652e108a3f8bb4e4654c59a95e9ebeaddf2` (package 0.8.0) and imgproxy 4.0.25. 2 raw shards, 1,152 retained timed requests.

[Collection run](https://github.com/lansbe/pixstride/actions/runs/47338168108), attempts 1, at harness revision `6e825652e108a3f8bb4e4654c59a95e9ebeaddf2`.

Protocol 3.2 requires at least 25% lower CPU, RAM, peak swap, disk reads and disk writes, and strictly lower HTTP p50 and p95 in every trial with valid pixels. A measured zero for both engines also passes for peak swap, disk reads and disk writes.

## Per-metric case results

All cases stay in the denominator. “Accepted 0/0” counts cases that needed at least one measured zero pair and met the metric in every trial. Strict wins and ≥25% lower each require a reduction in every trial. Unknown counters and invalid outputs earn no pass.

| Metric | Passing (%) | Accepted 0/0 | Strict wins (%) | ≥25% lower (%) | Other ties | Regressed | Unavailable | Invalid |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| CPU/request | 7 (87.50%) | — | 8 (100.00%) | 7 (87.50%) | 0 | 0 | 0 | 0 |
| HTTP p50 | 8 (100.00%) | — | 8 (100.00%) | 7 (87.50%) | 0 | 0 | 0 | 0 |
| HTTP p95 | 8 (100.00%) | — | 8 (100.00%) | 7 (87.50%) | 0 | 0 | 0 | 0 |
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
| amd64 | pixstride_native | 6/8 |
| amd64 | both | 6/8 |
| arm64 | pixstride_default | 7/8 |
| arm64 | pixstride_native | 7/8 |
| arm64 | both | 7/8 |
| both | pixstride_default | 7/8 |
| both | pixstride_native | 6/8 |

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
| amd64 | pixstride_default | CPU (ms/request) | 1.433 / 754.3 | 4.945 / 874.3 | 0.3393 / 0.8628 |
| amd64 | pixstride_default | Request p50 (ms) | 1.654 / 694.2 | 4.517 / 845.1 | 0.4516 / 0.8214 |
| amd64 | pixstride_default | Request p95 (ms) | 2.296 / 702.8 | 5.454 / 865.3 | 0.5302 / 0.8123 |
| amd64 | pixstride_default | Peak cgroup memory (MiB) | 8.73 / 119.6 | 20.41 / 164.4 | 0.4323 / 0.7467 |
| amd64 | pixstride_native | CPU (ms/request) | 1.433 / 754.1 | 4.945 / 874.3 | 0.3357 / 0.8625 |
| amd64 | pixstride_native | Request p50 (ms) | 1.649 / 695.4 | 4.517 / 845.1 | 0.4671 / 0.8229 |
| amd64 | pixstride_native | Request p95 (ms) | 2.297 / 703 | 5.454 / 865.3 | 0.5103 / 0.8125 |
| amd64 | pixstride_native | Peak cgroup memory (MiB) | 8.883 / 121.3 | 20.41 / 164.4 | 0.4353 / 0.8658 |
| arm64 | pixstride_default | CPU (ms/request) | 1.676 / 760.2 | 5.457 / 945.1 | 0.4123 / 0.8043 |
| arm64 | pixstride_default | Request p50 (ms) | 2.14 / 700.9 | 5.489 / 930.6 | 0.5534 / 0.7532 |
| arm64 | pixstride_default | Request p95 (ms) | 2.657 / 710.1 | 5.931 / 959.8 | 0.599 / 0.7398 |
| arm64 | pixstride_default | Peak cgroup memory (MiB) | 8.301 / 116.7 | 20.73 / 185.1 | 0.4003 / 0.6448 |
| arm64 | pixstride_native | CPU (ms/request) | 1.607 / 756 | 5.457 / 945.1 | 0.4078 / 0.7999 |
| arm64 | pixstride_native | Request p50 (ms) | 2.111 / 698 | 5.489 / 930.6 | 0.5438 / 0.7501 |
| arm64 | pixstride_native | Request p95 (ms) | 2.629 / 710.2 | 5.931 / 959.8 | 0.5969 / 0.7399 |
| arm64 | pixstride_native | Peak cgroup memory (MiB) | 8.34 / 117.9 | 20.73 / 185.1 | 0.3978 / 0.6942 |

## Failures

Counts refer to distinct cases. A case can have several reasons.

| Reason | Cases |
|---|---:|
| reference_error | 0 |
| engine_error | 0 |
| deadline | 0 |
| pixels | 0 |
| cpu_per_request | 1 |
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
| sharpen | 0/1 | 1 | cpu_per_request (1) |

### Closest cases that failed only on performance

Cases are ranked by their worst ratio relative to the passing boundary. The CPU and latency boundaries require strict improvement.

| Case | Architecture / mode / repeat | Limiting metric | Pixstride / imgproxy |
|---|---|---|---:|
| v3-s6-oriented-jpeg-sharpen-4 | amd64 / pixstride_default / 1 | cpu_per_request | 0.86275 |
| v3-s5-gradient-alpha-long-chain-3 | amd64 / pixstride_native / 1 | peak_memory | 0.86581 |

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
| v3-one-pixel | 2.19 | 2.11 |
| v3-minimum-avif | 2.42 | 2.20 |
| v3-s2-animated-gif-literal-crop-2 | 2.32 | 2.17 |
| v3-s3-gray16-png-gravity-fill-1 | 2.35 | 2.25 |
| v3-s6-oriented-jpeg-sharpen-4 | 65.31 | 66.11 |
| v3-s4-vector-curves-blur-1 | 3.51 | 2.94 |
| v3-s5-gradient-alpha-long-chain-3 | 13.91 | 16.28 |
| v3-exact-pixel-limit | 6.94 | 6.24 |

amd64 shard wall time was 107.2 seconds.

arm64 shard wall time was 108.7 seconds.
