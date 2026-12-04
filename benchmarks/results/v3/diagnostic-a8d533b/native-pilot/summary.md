# Pixstride benchmark V3 — Unreleased candidate — Pilot

**Pilot only.** 6/8 pilot cases passed the measured checks in both modes on both architectures for one repetition. Qualification requires the full campaign.

Unreleased Pixstride candidate `a8d533b99090dbb59e2e9b18097aa9d4c508fc26` (package 0.8.0) and imgproxy 4.0.25. 2 raw shards, 1,152 retained timed requests.

[Collection run](https://github.com/lansbe/pixstride/actions/runs/47290459351), attempts 1, at harness revision `a8d533b99090dbb59e2e9b18097aa9d4c508fc26`.

Protocol 3.2 requires at least 25% lower CPU, RAM, peak swap, disk reads and disk writes, and strictly lower HTTP p50 and p95 in every trial with valid pixels. A measured zero for both engines also passes for peak swap, disk reads and disk writes.

## Per-metric case results

All cases stay in the denominator. “Accepted 0/0” counts cases that needed at least one measured zero pair and met the metric in every trial. Strict wins and ≥25% lower each require a reduction in every trial. Unknown counters and invalid outputs earn no pass.

| Metric | Passing (%) | Accepted 0/0 | Strict wins (%) | ≥25% lower (%) | Other ties | Regressed | Unavailable | Invalid |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| CPU/request | 6 (75.00%) | — | 8 (100.00%) | 6 (75.00%) | 0 | 0 | 0 | 0 |
| HTTP p50 | 8 (100.00%) | — | 8 (100.00%) | 5 (62.50%) | 0 | 0 | 0 | 0 |
| HTTP p95 | 8 (100.00%) | — | 8 (100.00%) | 5 (62.50%) | 0 | 0 | 0 | 0 |
| Peak RAM | 6 (75.00%) | — | 8 (100.00%) | 6 (75.00%) | 0 | 0 | 0 | 0 |
| Peak swap | 8 (100.00%) | 8 | 0 (0.00%) | 0 (0.00%) | 0 | 0 | 0 | 0 |
| Disk reads | 8 (100.00%) | 8 | 0 (0.00%) | 0 (0.00%) | 0 | 0 | 0 | 0 |
| Disk writes | 8 (100.00%) | 8 | 0 (0.00%) | 0 (0.00%) | 0 | 0 | 0 | 0 |
| Encoded response (descriptive) | — | — | 4 (50.00%) | 3 (37.50%) | 0 | 4 | 0 | 0 |

All seven strictly lower: 0/8. The reference used zero swap, disk reads or disk writes in at least one trial for 8 distinct cases. Even if Pixstride used zero of each resource, at most 0/8 could strictly improve all seven on these reference observations.

All seven metrics at least 25% lower: 0/8.

## Passing cases

| Architecture | Pixstride mode | Cases |
|---|---|---:|
| amd64 | pixstride_default | 6/8 |
| amd64 | pixstride_native | 6/8 |
| amd64 | both | 6/8 |
| arm64 | pixstride_default | 6/8 |
| arm64 | pixstride_native | 6/8 |
| arm64 | both | 6/8 |
| both | pixstride_default | 6/8 |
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
| amd64 | pixstride_default | CPU (ms/request) | 1.432 / 720.6 | 4.114 / 807.7 | 0.3909 / 0.8921 |
| amd64 | pixstride_default | Request p50 (ms) | 1.7 / 683.1 | 3.974 / 796.1 | 0.5199 / 0.8581 |
| amd64 | pixstride_default | Request p95 (ms) | 2.092 / 687.2 | 4.285 / 812.4 | 0.593 / 0.8459 |
| amd64 | pixstride_default | Peak cgroup memory (MiB) | 11.53 / 122.7 | 20.43 / 163.2 | 0.573 / 0.7525 |
| amd64 | pixstride_native | CPU (ms/request) | 1.391 / 719.9 | 4.114 / 807.7 | 0.3873 / 0.8913 |
| amd64 | pixstride_native | Request p50 (ms) | 1.693 / 681.1 | 3.974 / 796.1 | 0.5035 / 0.8555 |
| amd64 | pixstride_native | Request p95 (ms) | 2.002 / 687.4 | 4.285 / 812.4 | 0.5625 / 0.8461 |
| amd64 | pixstride_native | Peak cgroup memory (MiB) | 11.84 / 123.5 | 20.43 / 163.2 | 0.5875 / 0.763 |
| arm64 | pixstride_default | CPU (ms/request) | 1.61 / 868.8 | 5.151 / 940.9 | 0.4107 / 0.9234 |
| arm64 | pixstride_default | Request p50 (ms) | 2.008 / 812.5 | 5.212 / 929.2 | 0.55 / 0.8744 |
| arm64 | pixstride_default | Request p95 (ms) | 2.581 / 816.7 | 5.834 / 938.3 | 0.6131 / 0.8704 |
| arm64 | pixstride_default | Peak cgroup memory (MiB) | 11.48 / 119 | 21.59 / 177.6 | 0.5155 / 0.7338 |
| arm64 | pixstride_native | CPU (ms/request) | 1.599 / 859.2 | 5.151 / 940.9 | 0.4033 / 0.9131 |
| arm64 | pixstride_native | Request p50 (ms) | 2.008 / 804.4 | 5.212 / 929.2 | 0.5523 / 0.8657 |
| arm64 | pixstride_native | Request p95 (ms) | 2.564 / 810.8 | 5.834 / 938.3 | 0.6021 / 0.8642 |
| arm64 | pixstride_native | Peak cgroup memory (MiB) | 11.21 / 121.4 | 21.59 / 177.6 | 0.4933 / 0.7844 |

## Failures

Counts refer to distinct cases. A case can have several reasons.

| Reason | Cases |
|---|---:|
| reference_error | 0 |
| engine_error | 0 |
| deadline | 0 |
| pixels | 0 |
| cpu_per_request | 2 |
| latency_p50 | 0 |
| latency_p95 | 0 |
| peak_memory | 2 |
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
| long-chain | 0/1 | 1 | cpu_per_request (1), peak_memory (1) |
| minimum-avif | 1/1 | 0 | — |
| one-pixel | 1/1 | 0 | — |
| sharpen | 0/1 | 1 | cpu_per_request (1), peak_memory (1) |

### Closest cases that failed only on performance

Cases are ranked by their worst ratio relative to the passing boundary. The CPU and latency boundaries require strict improvement.

| Case | Architecture / mode / repeat | Limiting metric | Pixstride / imgproxy |
|---|---|---|---:|
| v3-s5-gradient-alpha-long-chain-3 | arm64 / pixstride_default / 1 | cpu_per_request | 0.83315 |
| v3-s6-oriented-jpeg-sharpen-4 | arm64 / pixstride_default / 1 | cpu_per_request | 0.92343 |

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
| v3-one-pixel | 2.07 | 2.08 |
| v3-minimum-avif | 1.88 | 2.15 |
| v3-s2-animated-gif-literal-crop-2 | 1.82 | 2.10 |
| v3-s3-gray16-png-gravity-fill-1 | 1.93 | 2.24 |
| v3-s6-oriented-jpeg-sharpen-4 | 61.40 | 71.81 |
| v3-s4-vector-curves-blur-1 | 2.50 | 2.91 |
| v3-s5-gradient-alpha-long-chain-3 | 14.09 | 19.18 |
| v3-exact-pixel-limit | 5.74 | 6.27 |

amd64 shard wall time was 98.8 seconds.

arm64 shard wall time was 117.6 seconds.
