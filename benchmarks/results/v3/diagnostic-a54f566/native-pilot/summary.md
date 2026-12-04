# Pixstride benchmark V3 — Unreleased candidate — Pilot

**Pilot only.** 8/8 pilot cases passed the measured checks in both modes on both architectures for one repetition. Qualification requires the full campaign.

Unreleased Pixstride candidate `a54f56615cf79f6637225b608fdde6619bcc5e00` (package 0.8.0) and imgproxy 4.0.25. 2 raw shards, 1,152 retained timed requests.

[Collection run](https://github.com/lansbe/pixstride/actions/runs/47367570596), attempts 1, at harness revision `a54f56615cf79f6637225b608fdde6619bcc5e00`.

Protocol 3.2 requires at least 25% lower CPU, RAM, peak swap, disk reads and disk writes, and strictly lower HTTP p50 and p95 in every trial with valid pixels. A measured zero for both engines also passes for peak swap, disk reads and disk writes.

## Per-metric case results

All cases stay in the denominator. “Accepted 0/0” counts cases that needed at least one measured zero pair and met the metric in every trial. Strict wins and ≥25% lower each require a reduction in every trial. Unknown counters and invalid outputs earn no pass.

| Metric | Passing (%) | Accepted 0/0 | Strict wins (%) | ≥25% lower (%) | Other ties | Regressed | Unavailable | Invalid |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| CPU/request | 8 (100.00%) | — | 8 (100.00%) | 8 (100.00%) | 0 | 0 | 0 | 0 |
| HTTP p50 | 8 (100.00%) | — | 8 (100.00%) | 8 (100.00%) | 0 | 0 | 0 | 0 |
| HTTP p95 | 8 (100.00%) | — | 8 (100.00%) | 8 (100.00%) | 0 | 0 | 0 | 0 |
| Peak RAM | 8 (100.00%) | — | 8 (100.00%) | 8 (100.00%) | 0 | 0 | 0 | 0 |
| Peak swap | 8 (100.00%) | 8 | 0 (0.00%) | 0 (0.00%) | 0 | 0 | 0 | 0 |
| Disk reads | 8 (100.00%) | 8 | 0 (0.00%) | 0 (0.00%) | 0 | 0 | 0 | 0 |
| Disk writes | 8 (100.00%) | 8 | 0 (0.00%) | 0 (0.00%) | 0 | 0 | 0 | 0 |
| Encoded response (descriptive) | — | — | 4 (50.00%) | 3 (37.50%) | 0 | 4 | 0 | 0 |

All seven strictly lower: 0/8. The reference used zero swap, disk reads or disk writes in at least one trial for 8 distinct cases. Even if Pixstride used zero of each resource, at most 0/8 could strictly improve all seven on these reference observations.

All seven metrics at least 25% lower: 0/8.

## Passing cases

| Architecture | Pixstride mode | Cases |
|---|---|---:|
| amd64 | pixstride_default | 8/8 |
| amd64 | pixstride_native | 8/8 |
| amd64 | both | 8/8 |
| arm64 | pixstride_default | 8/8 |
| arm64 | pixstride_native | 8/8 |
| arm64 | both | 8/8 |
| both | pixstride_default | 8/8 |
| both | pixstride_native | 8/8 |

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
| amd64 | pixstride_default | CPU (ms/request) | 1.859 / 739.9 | 6.73 / 1108 | 0.3166 / 0.6676 |
| amd64 | pixstride_default | Request p50 (ms) | 2.161 / 666.9 | 6.012 / 1082 | 0.3921 / 0.704 |
| amd64 | pixstride_default | Request p95 (ms) | 2.709 / 673.4 | 7.538 / 1113 | 0.4822 / 0.6932 |
| amd64 | pixstride_default | Peak cgroup memory (MiB) | 8.836 / 109.9 | 20.42 / 197 | 0.4327 / 0.6124 |
| amd64 | pixstride_native | CPU (ms/request) | 1.866 / 745.8 | 6.73 / 1108 | 0.3126 / 0.673 |
| amd64 | pixstride_native | Request p50 (ms) | 2.176 / 670 | 6.012 / 1082 | 0.3885 / 0.6457 |
| amd64 | pixstride_native | Request p95 (ms) | 2.733 / 680 | 7.538 / 1113 | 0.4807 / 0.6352 |
| amd64 | pixstride_native | Peak cgroup memory (MiB) | 8.691 / 110.2 | 20.42 / 197 | 0.4213 / 0.6856 |
| arm64 | pixstride_default | CPU (ms/request) | 1.759 / 609.9 | 5.747 / 949.7 | 0.4183 / 0.66 |
| arm64 | pixstride_default | Request p50 (ms) | 2.408 / 552.7 | 6.009 / 934.9 | 0.5319 / 0.6819 |
| arm64 | pixstride_default | Request p95 (ms) | 2.899 / 563.4 | 8.466 / 954.2 | 0.5904 / 0.696 |
| arm64 | pixstride_default | Peak cgroup memory (MiB) | 8.383 / 106.2 | 21.62 / 184 | 0.3804 / 0.656 |
| arm64 | pixstride_native | CPU (ms/request) | 1.708 / 604.9 | 5.747 / 949.7 | 0.4149 / 0.637 |
| arm64 | pixstride_native | Request p50 (ms) | 2.313 / 548.1 | 6.009 / 934.9 | 0.5516 / 0.6245 |
| arm64 | pixstride_native | Request p95 (ms) | 4.361 / 557.9 | 8.466 / 954.2 | 0.5848 / 0.6632 |
| arm64 | pixstride_native | Peak cgroup memory (MiB) | 8.578 / 108.6 | 21.62 / 184 | 0.3943 / 0.6548 |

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
| peak_memory | 0 |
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
| long-chain | 1/1 | 0 | — |
| minimum-avif | 1/1 | 0 | — |
| one-pixel | 1/1 | 0 | — |
| sharpen | 1/1 | 0 | — |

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
| v3-one-pixel | 2.12 | 2.08 |
| v3-minimum-avif | 2.21 | 2.25 |
| v3-s2-animated-gif-literal-crop-2 | 2.14 | 2.15 |
| v3-s3-gray16-png-gravity-fill-1 | 2.31 | 2.35 |
| v3-s6-oriented-jpeg-sharpen-4 | 69.10 | 58.10 |
| v3-s4-vector-curves-blur-1 | 3.13 | 2.98 |
| v3-s5-gradient-alpha-long-chain-3 | 15.32 | 14.94 |
| v3-exact-pixel-limit | 7.34 | 6.39 |

amd64 shard wall time was 112.5 seconds.

arm64 shard wall time was 99.2 seconds.
