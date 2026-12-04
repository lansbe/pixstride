# Pixstride benchmark V3 — Unreleased candidate — Pilot

**Pilot only.** 7/8 pilot cases passed the measured checks in both modes on both architectures for one repetition. Qualification requires the full campaign.

Unreleased Pixstride candidate `8c46b04a0113cd4e3f9bd89b18d602addcc03042` (package 0.8.0) and imgproxy 4.0.25. 2 raw shards, 1,152 retained timed requests.

[Collection run](https://github.com/lansbe/pixstride/actions/runs/47361655512), attempts 1, at harness revision `8c46b04a0113cd4e3f9bd89b18d602addcc03042`.

Protocol 3.2 requires at least 25% lower CPU, RAM, peak swap, disk reads and disk writes, and strictly lower HTTP p50 and p95 in every trial with valid pixels. A measured zero for both engines also passes for peak swap, disk reads and disk writes.

## Per-metric case results

All cases stay in the denominator. “Accepted 0/0” counts cases that needed at least one measured zero pair and met the metric in every trial. Strict wins and ≥25% lower each require a reduction in every trial. Unknown counters and invalid outputs earn no pass.

| Metric | Passing (%) | Accepted 0/0 | Strict wins (%) | ≥25% lower (%) | Other ties | Regressed | Unavailable | Invalid |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| CPU/request | 7 (87.50%) | — | 8 (100.00%) | 7 (87.50%) | 0 | 0 | 0 | 0 |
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
| amd64 | pixstride_default | 7/8 |
| amd64 | pixstride_native | 8/8 |
| amd64 | both | 7/8 |
| arm64 | pixstride_default | 8/8 |
| arm64 | pixstride_native | 8/8 |
| arm64 | both | 8/8 |
| both | pixstride_default | 7/8 |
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
| amd64 | pixstride_default | CPU (ms/request) | 1.698 / 766.7 | 5.992 / 1021 | 0.2951 / 0.751 |
| amd64 | pixstride_default | Request p50 (ms) | 2.016 / 693.2 | 5.767 / 982 | 0.4031 / 0.7454 |
| amd64 | pixstride_default | Request p95 (ms) | 2.554 / 700.8 | 6.835 / 1021 | 0.4461 / 0.7375 |
| amd64 | pixstride_default | Peak cgroup memory (MiB) | 8.582 / 109.3 | 20.51 / 196.3 | 0.4207 / 0.6528 |
| amd64 | pixstride_native | CPU (ms/request) | 1.665 / 760.3 | 5.992 / 1021 | 0.2915 / 0.7447 |
| amd64 | pixstride_native | Request p50 (ms) | 2.004 / 690.3 | 5.767 / 982 | 0.395 / 0.7029 |
| amd64 | pixstride_native | Request p95 (ms) | 2.584 / 697.9 | 6.835 / 1021 | 0.4504 / 0.6833 |
| amd64 | pixstride_native | Peak cgroup memory (MiB) | 8.852 / 111 | 20.51 / 196.3 | 0.4309 / 0.5891 |
| arm64 | pixstride_default | CPU (ms/request) | 1.161 / 521.5 | 3.978 / 796.8 | 0.3451 / 0.6545 |
| arm64 | pixstride_default | Request p50 (ms) | 1.271 / 470.1 | 3.791 / 788.3 | 0.4509 / 0.6347 |
| arm64 | pixstride_default | Request p95 (ms) | 1.866 / 477.6 | 4.476 / 797 | 0.5256 / 0.6366 |
| arm64 | pixstride_default | Peak cgroup memory (MiB) | 8.34 / 106.1 | 21.04 / 182.5 | 0.3982 / 0.5838 |
| arm64 | pixstride_native | CPU (ms/request) | 1.127 / 518.9 | 3.978 / 796.8 | 0.3466 / 0.6512 |
| arm64 | pixstride_native | Request p50 (ms) | 1.259 / 467.3 | 3.791 / 788.3 | 0.439 / 0.5927 |
| arm64 | pixstride_native | Request p95 (ms) | 1.756 / 471.7 | 4.476 / 797 | 0.4885 / 0.5918 |
| arm64 | pixstride_native | Peak cgroup memory (MiB) | 8.57 / 108.9 | 21.04 / 182.5 | 0.4041 / 0.5969 |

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
| sharpen | 0/1 | 1 | cpu_per_request (1) |

### Closest cases that failed only on performance

Cases are ranked by their worst ratio relative to the passing boundary. The CPU and latency boundaries require strict improvement.

| Case | Architecture / mode / repeat | Limiting metric | Pixstride / imgproxy |
|---|---|---|---:|
| v3-s6-oriented-jpeg-sharpen-4 | amd64 / pixstride_default / 1 | cpu_per_request | 0.75100 |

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
| v3-one-pixel | 2.21 | 1.79 |
| v3-minimum-avif | 2.26 | 1.81 |
| v3-s2-animated-gif-literal-crop-2 | 2.20 | 1.66 |
| v3-s3-gray16-png-gravity-fill-1 | 2.32 | 1.91 |
| v3-s6-oriented-jpeg-sharpen-4 | 67.79 | 49.31 |
| v3-s4-vector-curves-blur-1 | 3.09 | 2.37 |
| v3-s5-gradient-alpha-long-chain-3 | 14.44 | 12.70 |
| v3-exact-pixel-limit | 7.35 | 5.62 |

amd64 shard wall time was 109.5 seconds.

arm64 shard wall time was 85.4 seconds.
