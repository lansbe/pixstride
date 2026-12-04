# Pixstride benchmark V3 — Unreleased candidate — Pilot

**Pilot only.** 7/8 pilot cases passed the measured checks in both modes on both architectures for one repetition. Qualification requires the full campaign.

Unreleased Pixstride candidate `46e9d0d606ed433f803eb36b9f4a9307cfe8d628` (package 0.8.0) and imgproxy 4.0.25. 2 raw shards, 1,152 retained timed requests.

[Collection run](https://github.com/lansbe/pixstride/actions/runs/47352231137), attempts 1, at harness revision `46e9d0d606ed433f803eb36b9f4a9307cfe8d628`.

Protocol 3.2 requires at least 25% lower CPU, RAM, peak swap, disk reads and disk writes, and strictly lower HTTP p50 and p95 in every trial with valid pixels. A measured zero for both engines also passes for peak swap, disk reads and disk writes.

## Per-metric case results

All cases stay in the denominator. “Accepted 0/0” counts cases that needed at least one measured zero pair and met the metric in every trial. Strict wins and ≥25% lower each require a reduction in every trial. Unknown counters and invalid outputs earn no pass.

| Metric | Passing (%) | Accepted 0/0 | Strict wins (%) | ≥25% lower (%) | Other ties | Regressed | Unavailable | Invalid |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| CPU/request | 8 (100.00%) | — | 8 (100.00%) | 8 (100.00%) | 0 | 0 | 0 | 0 |
| HTTP p50 | 8 (100.00%) | — | 8 (100.00%) | 8 (100.00%) | 0 | 0 | 0 | 0 |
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
| amd64 | pixstride_native | 7/8 |
| amd64 | both | 7/8 |
| arm64 | pixstride_default | 8/8 |
| arm64 | pixstride_native | 7/8 |
| arm64 | both | 7/8 |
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
| amd64 | pixstride_default | CPU (ms/request) | 1.514 / 545.8 | 4.447 / 824.1 | 0.3964 / 0.7039 |
| amd64 | pixstride_default | Request p50 (ms) | 1.797 / 504.7 | 4.317 / 810.6 | 0.5288 / 0.7442 |
| amd64 | pixstride_default | Request p95 (ms) | 2.555 / 512 | 5.243 / 822.8 | 0.609 / 0.7445 |
| amd64 | pixstride_default | Peak cgroup memory (MiB) | 8.863 / 109.5 | 20.32 / 187.4 | 0.4363 / 0.8102 |
| amd64 | pixstride_native | CPU (ms/request) | 1.518 / 543.5 | 4.447 / 824.1 | 0.3909 / 0.6595 |
| amd64 | pixstride_native | Request p50 (ms) | 1.813 / 501.8 | 4.317 / 810.6 | 0.5093 / 0.671 |
| amd64 | pixstride_native | Request p95 (ms) | 2.642 / 509.9 | 5.243 / 822.8 | 0.5739 / 0.8551 |
| amd64 | pixstride_native | Peak cgroup memory (MiB) | 8.652 / 110.8 | 20.32 / 187.4 | 0.4279 / 0.8558 |
| arm64 | pixstride_default | CPU (ms/request) | 1.543 / 597.9 | 5.035 / 934.2 | 0.4133 / 0.6468 |
| arm64 | pixstride_default | Request p50 (ms) | 1.944 / 541.9 | 5.07 / 921.4 | 0.5478 / 0.6744 |
| arm64 | pixstride_default | Request p95 (ms) | 2.581 / 546.4 | 5.715 / 928.2 | 0.5887 / 0.6774 |
| arm64 | pixstride_default | Peak cgroup memory (MiB) | 8.574 / 105.1 | 21.76 / 173.3 | 0.4079 / 0.7348 |
| arm64 | pixstride_native | CPU (ms/request) | 1.53 / 600.1 | 5.035 / 934.2 | 0.4152 / 0.6424 |
| arm64 | pixstride_native | Request p50 (ms) | 1.923 / 546.6 | 5.07 / 921.4 | 0.5376 / 0.6224 |
| arm64 | pixstride_native | Request p95 (ms) | 2.551 / 551.9 | 5.715 / 928.2 | 0.5717 / 0.6229 |
| arm64 | pixstride_native | Peak cgroup memory (MiB) | 8.348 / 107.3 | 21.76 / 173.3 | 0.3971 / 0.7695 |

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
| v3-s5-gradient-alpha-long-chain-3 | amd64 / pixstride_native / 1 | peak_memory | 0.85584 |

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
| v3-one-pixel | 2.11 | 2.05 |
| v3-minimum-avif | 1.96 | 2.07 |
| v3-s2-animated-gif-literal-crop-2 | 1.89 | 2.05 |
| v3-s3-gray16-png-gravity-fill-1 | 1.99 | 2.18 |
| v3-s6-oriented-jpeg-sharpen-4 | 52.32 | 57.23 |
| v3-s4-vector-curves-blur-1 | 2.61 | 2.83 |
| v3-s5-gradient-alpha-long-chain-3 | 12.36 | 15.71 |
| v3-exact-pixel-limit | 5.94 | 6.10 |

amd64 shard wall time was 86.2 seconds.

arm64 shard wall time was 98.2 seconds.
