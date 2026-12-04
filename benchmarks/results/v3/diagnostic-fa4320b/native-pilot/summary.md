# Pixstride benchmark V3 — Unreleased candidate — Pilot

**Pilot only.** 6/8 pilot cases passed the measured checks in both modes on both architectures for one repetition. Qualification requires the full campaign.

Unreleased Pixstride candidate `fa4320b28f66ac355f84966f83d99b5ce44880d1` (package 0.8.0) and imgproxy 4.0.25. 2 raw shards, 1,152 retained timed requests.

[Collection run](https://github.com/lansbe/pixstride/actions/runs/47312912431), attempts 1, at harness revision `fa4320b28f66ac355f84966f83d99b5ce44880d1`.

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
| amd64 | pixstride_default | CPU (ms/request) | 1.527 / 722.8 | 4.464 / 824.5 | 0.4043 / 0.8767 |
| amd64 | pixstride_default | Request p50 (ms) | 1.848 / 683.3 | 4.284 / 808.9 | 0.5369 / 0.8447 |
| amd64 | pixstride_default | Request p95 (ms) | 2.511 / 694.6 | 5.141 / 824.4 | 0.6308 / 0.8426 |
| amd64 | pixstride_default | Peak cgroup memory (MiB) | 8.621 / 119.4 | 20.32 / 162.8 | 0.4243 / 0.735 |
| amd64 | pixstride_native | CPU (ms/request) | 1.543 / 719.1 | 4.464 / 824.5 | 0.3994 / 0.8722 |
| amd64 | pixstride_native | Request p50 (ms) | 1.836 / 680.8 | 4.284 / 808.9 | 0.5172 / 0.8417 |
| amd64 | pixstride_native | Request p95 (ms) | 2.623 / 694.1 | 5.141 / 824.4 | 0.6069 / 0.8419 |
| amd64 | pixstride_native | Peak cgroup memory (MiB) | 8.605 / 120 | 20.32 / 162.8 | 0.4235 / 0.7884 |
| arm64 | pixstride_default | CPU (ms/request) | 1.548 / 837.3 | 5.036 / 936.9 | 0.4025 / 0.8937 |
| arm64 | pixstride_default | Request p50 (ms) | 1.944 / 779.7 | 5.085 / 923.7 | 0.5516 / 0.8442 |
| arm64 | pixstride_default | Request p95 (ms) | 2.491 / 786.8 | 5.771 / 939.6 | 0.6153 / 0.8382 |
| arm64 | pixstride_default | Peak cgroup memory (MiB) | 8.586 / 116.4 | 21.8 / 135.4 | 0.4003 / 0.8596 |
| arm64 | pixstride_native | CPU (ms/request) | 1.542 / 836.1 | 5.036 / 936.9 | 0.4061 / 0.8924 |
| arm64 | pixstride_native | Request p50 (ms) | 1.943 / 779.1 | 5.085 / 923.7 | 0.5466 / 0.8435 |
| arm64 | pixstride_native | Request p95 (ms) | 2.546 / 784.6 | 5.771 / 939.6 | 0.6046 / 0.8351 |
| arm64 | pixstride_native | Peak cgroup memory (MiB) | 8.582 / 117.9 | 21.8 / 135.4 | 0.4001 / 0.8708 |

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
| v3-s5-gradient-alpha-long-chain-3 | arm64 / pixstride_native / 1 | cpu_per_request | 0.82946 |
| v3-s6-oriented-jpeg-sharpen-4 | arm64 / pixstride_default / 1 | cpu_per_request | 0.89366 |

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
| v3-one-pixel | 2.02 | 2.05 |
| v3-minimum-avif | 1.95 | 2.10 |
| v3-s2-animated-gif-literal-crop-2 | 1.91 | 2.08 |
| v3-s3-gray16-png-gravity-fill-1 | 1.99 | 2.16 |
| v3-s6-oriented-jpeg-sharpen-4 | 61.96 | 70.14 |
| v3-s4-vector-curves-blur-1 | 2.58 | 2.87 |
| v3-s5-gradient-alpha-long-chain-3 | 14.71 | 18.95 |
| v3-exact-pixel-limit | 5.95 | 6.21 |

amd64 shard wall time was 98.9 seconds.

arm64 shard wall time was 114.3 seconds.
