# Pixstride benchmark V3 — Unreleased candidate — Pilot

**Pilot only.** 6/8 pilot cases passed the measured checks in both modes on both architectures for one repetition. Qualification requires the full campaign.

Unreleased Pixstride candidate `85ac6f04084e28a9a843e03787f56d018292d90f` (package 0.8.0) and imgproxy 4.0.25. 2 raw shards, 1,152 retained timed requests.

[Collection run](https://github.com/lansbe/pixstride/actions/runs/47335085371), attempts 1, at harness revision `85ac6f04084e28a9a843e03787f56d018292d90f`.

Protocol 3.2 requires at least 25% lower CPU, RAM, peak swap, disk reads and disk writes, and strictly lower HTTP p50 and p95 in every trial with valid pixels. A measured zero for both engines also passes for peak swap, disk reads and disk writes.

## Per-metric case results

All cases stay in the denominator. “Accepted 0/0” counts cases that needed at least one measured zero pair and met the metric in every trial. Strict wins and ≥25% lower each require a reduction in every trial. Unknown counters and invalid outputs earn no pass.

| Metric | Passing (%) | Accepted 0/0 | Strict wins (%) | ≥25% lower (%) | Other ties | Regressed | Unavailable | Invalid |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| CPU/request | 7 (87.50%) | — | 8 (100.00%) | 7 (87.50%) | 0 | 0 | 0 | 0 |
| HTTP p50 | 8 (100.00%) | — | 8 (100.00%) | 6 (75.00%) | 0 | 0 | 0 | 0 |
| HTTP p95 | 8 (100.00%) | — | 8 (100.00%) | 6 (75.00%) | 0 | 0 | 0 | 0 |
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
| amd64 | pixstride_default | 6/8 |
| amd64 | pixstride_native | 6/8 |
| amd64 | both | 6/8 |
| arm64 | pixstride_default | 7/8 |
| arm64 | pixstride_native | 7/8 |
| arm64 | both | 7/8 |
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
| amd64 | pixstride_default | CPU (ms/request) | 1.532 / 674.8 | 4.458 / 828 | 0.395 / 0.815 |
| amd64 | pixstride_default | Request p50 (ms) | 1.806 / 636.6 | 4.202 / 814.5 | 0.5318 / 0.7816 |
| amd64 | pixstride_default | Request p95 (ms) | 2.53 / 652.1 | 5.261 / 828 | 0.5699 / 0.7876 |
| amd64 | pixstride_default | Peak cgroup memory (MiB) | 8.535 / 118.9 | 20.4 / 186.9 | 0.4405 / 0.8523 |
| amd64 | pixstride_native | CPU (ms/request) | 1.508 / 672.5 | 4.458 / 828 | 0.3792 / 0.8122 |
| amd64 | pixstride_native | Request p50 (ms) | 1.786 / 636.5 | 4.202 / 814.5 | 0.5197 / 0.7815 |
| amd64 | pixstride_native | Request p95 (ms) | 2.518 / 646.5 | 5.261 / 828 | 0.5795 / 0.7808 |
| amd64 | pixstride_native | Peak cgroup memory (MiB) | 8.605 / 120.3 | 20.4 / 186.9 | 0.4254 / 0.8597 |
| arm64 | pixstride_default | CPU (ms/request) | 1.542 / 741.5 | 4.962 / 933.5 | 0.4138 / 0.7943 |
| arm64 | pixstride_default | Request p50 (ms) | 1.955 / 684.9 | 5.062 / 922.3 | 0.5394 / 0.7425 |
| arm64 | pixstride_default | Request p95 (ms) | 2.52 / 688.8 | 5.731 / 929.9 | 0.5778 / 0.7408 |
| arm64 | pixstride_default | Peak cgroup memory (MiB) | 8.031 / 116.6 | 21.26 / 156.2 | 0.3865 / 0.7464 |
| arm64 | pixstride_native | CPU (ms/request) | 1.53 / 740.8 | 4.962 / 933.5 | 0.4157 / 0.7936 |
| arm64 | pixstride_native | Request p50 (ms) | 1.937 / 683.2 | 5.062 / 922.3 | 0.5509 / 0.7408 |
| arm64 | pixstride_native | Request p95 (ms) | 2.518 / 688.4 | 5.731 / 929.9 | 0.5987 / 0.7404 |
| arm64 | pixstride_native | Peak cgroup memory (MiB) | 8.57 / 117 | 21.26 / 156.2 | 0.395 / 0.7491 |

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
| v3-s6-oriented-jpeg-sharpen-4 | amd64 / pixstride_default / 1 | cpu_per_request | 0.81495 |
| v3-s5-gradient-alpha-long-chain-3 | amd64 / pixstride_native / 1 | peak_memory | 0.85970 |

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
| v3-one-pixel | 2.09 | 2.07 |
| v3-minimum-avif | 1.97 | 2.10 |
| v3-s2-animated-gif-literal-crop-2 | 1.93 | 2.08 |
| v3-s3-gray16-png-gravity-fill-1 | 1.99 | 2.20 |
| v3-s6-oriented-jpeg-sharpen-4 | 59.67 | 64.93 |
| v3-s4-vector-curves-blur-1 | 2.59 | 2.90 |
| v3-s5-gradient-alpha-long-chain-3 | 12.46 | 16.24 |
| v3-exact-pixel-limit | 5.99 | 6.60 |

amd64 shard wall time was 97.0 seconds.

arm64 shard wall time was 108.9 seconds.
