# Pixstride benchmark V3 — Unreleased candidate — Pilot

**Pilot only.** 6/8 pilot cases passed the measured checks in both modes on both architectures for one repetition. Qualification requires the full campaign.

Unreleased Pixstride candidate `13fd1ce0049b434b9b8623b3f8b9d15eaaeb9621` (package 0.8.0) and imgproxy 4.0.25. 2 raw shards, 1,152 retained timed requests.

[Collection run](https://github.com/lansbe/pixstride/actions/runs/47319222289), attempts 1, at harness revision `13fd1ce0049b434b9b8623b3f8b9d15eaaeb9621`.

Protocol 3.2 requires at least 25% lower CPU, RAM, peak swap, disk reads and disk writes, and strictly lower HTTP p50 and p95 in every trial with valid pixels. A measured zero for both engines also passes for peak swap, disk reads and disk writes.

## Per-metric case results

All cases stay in the denominator. “Accepted 0/0” counts cases that needed at least one measured zero pair and met the metric in every trial. Strict wins and ≥25% lower each require a reduction in every trial. Unknown counters and invalid outputs earn no pass.

| Metric | Passing (%) | Accepted 0/0 | Strict wins (%) | ≥25% lower (%) | Other ties | Regressed | Unavailable | Invalid |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| CPU/request | 7 (87.50%) | — | 8 (100.00%) | 7 (87.50%) | 0 | 0 | 0 | 0 |
| HTTP p50 | 8 (100.00%) | — | 8 (100.00%) | 6 (75.00%) | 0 | 0 | 0 | 0 |
| HTTP p95 | 8 (100.00%) | — | 8 (100.00%) | 6 (75.00%) | 0 | 0 | 0 | 0 |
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
| amd64 | pixstride_default | CPU (ms/request) | 1.524 / 678.7 | 4.459 / 828.4 | 0.3981 / 0.8192 |
| amd64 | pixstride_default | Request p50 (ms) | 1.826 / 637 | 4.259 / 817.1 | 0.5132 / 0.7797 |
| amd64 | pixstride_default | Request p95 (ms) | 2.711 / 647.7 | 5.077 / 829 | 0.5771 / 0.7813 |
| amd64 | pixstride_default | Peak cgroup memory (MiB) | 8.645 / 119 | 20.34 / 159.2 | 0.4284 / 0.7746 |
| amd64 | pixstride_native | CPU (ms/request) | 1.504 / 684.8 | 4.459 / 828.4 | 0.3946 / 0.8266 |
| amd64 | pixstride_native | Request p50 (ms) | 1.791 / 644.2 | 4.259 / 817.1 | 0.4983 / 0.7885 |
| amd64 | pixstride_native | Request p95 (ms) | 2.582 / 653.3 | 5.077 / 829 | 0.604 / 0.788 |
| amd64 | pixstride_native | Peak cgroup memory (MiB) | 8.625 / 120.5 | 20.34 / 159.2 | 0.425 / 0.757 |
| arm64 | pixstride_default | CPU (ms/request) | 1.128 / 652.1 | 4.096 / 796.8 | 0.3451 / 0.8184 |
| arm64 | pixstride_default | Request p50 (ms) | 1.234 / 599.4 | 3.908 / 787.2 | 0.4196 / 0.7613 |
| arm64 | pixstride_default | Request p95 (ms) | 1.821 / 604 | 4.479 / 795.1 | 0.5375 / 0.7597 |
| arm64 | pixstride_default | Peak cgroup memory (MiB) | 8.289 / 116.5 | 21.71 / 167.2 | 0.3974 / 0.7844 |
| arm64 | pixstride_native | CPU (ms/request) | 1.147 / 647.3 | 4.096 / 796.8 | 0.3627 / 0.8124 |
| arm64 | pixstride_native | Request p50 (ms) | 1.262 / 594.2 | 3.908 / 787.2 | 0.4354 / 0.7548 |
| arm64 | pixstride_native | Request p95 (ms) | 1.812 / 598.3 | 4.479 / 795.1 | 0.5421 / 0.7525 |
| arm64 | pixstride_native | Peak cgroup memory (MiB) | 8.324 / 112.4 | 21.71 / 167.2 | 0.3975 / 0.8451 |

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
| long-chain | 0/1 | 1 | peak_memory (1) |
| minimum-avif | 1/1 | 0 | — |
| one-pixel | 1/1 | 0 | — |
| sharpen | 0/1 | 1 | cpu_per_request (1), peak_memory (1) |

### Closest cases that failed only on performance

Cases are ranked by their worst ratio relative to the passing boundary. The CPU and latency boundaries require strict improvement.

| Case | Architecture / mode / repeat | Limiting metric | Pixstride / imgproxy |
|---|---|---|---:|
| v3-s6-oriented-jpeg-sharpen-4 | amd64 / pixstride_native / 1 | cpu_per_request | 0.82658 |
| v3-s5-gradient-alpha-long-chain-3 | arm64 / pixstride_native / 1 | peak_memory | 0.84510 |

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
| v3-one-pixel | 1.93 | 1.75 |
| v3-minimum-avif | 1.92 | 1.80 |
| v3-s2-animated-gif-literal-crop-2 | 1.86 | 1.77 |
| v3-s3-gray16-png-gravity-fill-1 | 2.00 | 1.87 |
| v3-s6-oriented-jpeg-sharpen-4 | 59.90 | 56.45 |
| v3-s4-vector-curves-blur-1 | 2.61 | 2.42 |
| v3-s5-gradient-alpha-long-chain-3 | 12.47 | 14.00 |
| v3-exact-pixel-limit | 5.97 | 5.74 |

amd64 shard wall time was 96.0 seconds.

arm64 shard wall time was 93.4 seconds.
