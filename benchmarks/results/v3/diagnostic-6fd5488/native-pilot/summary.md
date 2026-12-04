# Pixstride benchmark V3 — Unreleased candidate — Pilot

**Pilot only.** 6/8 pilot cases passed the measured checks in both modes on both architectures for one repetition. Qualification requires the full campaign.

Unreleased Pixstride candidate `6fd5488977883fd56709ba1a43733d2c5187829b` (package 0.8.0) and imgproxy 4.0.25. 2 raw shards, 1,152 retained timed requests.

[Collection run](https://github.com/lansbe/pixstride/actions/runs/47344895814), attempts 1, at harness revision `6fd5488977883fd56709ba1a43733d2c5187829b`.

Protocol 3.2 requires at least 25% lower CPU, RAM, peak swap, disk reads and disk writes, and strictly lower HTTP p50 and p95 in every trial with valid pixels. A measured zero for both engines also passes for peak swap, disk reads and disk writes.

## Per-metric case results

All cases stay in the denominator. “Accepted 0/0” counts cases that needed at least one measured zero pair and met the metric in every trial. Strict wins and ≥25% lower each require a reduction in every trial. Unknown counters and invalid outputs earn no pass.

| Metric | Passing (%) | Accepted 0/0 | Strict wins (%) | ≥25% lower (%) | Other ties | Regressed | Unavailable | Invalid |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| CPU/request | 7 (87.50%) | — | 8 (100.00%) | 7 (87.50%) | 0 | 0 | 0 | 0 |
| HTTP p50 | 8 (100.00%) | — | 8 (100.00%) | 6 (75.00%) | 0 | 0 | 0 | 0 |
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
| amd64 | pixstride_default | CPU (ms/request) | 1.456 / 672 | 4.349 / 823.8 | 0.3951 / 0.8158 |
| amd64 | pixstride_default | Request p50 (ms) | 1.713 / 633.4 | 4.126 / 809.9 | 0.5225 / 0.782 |
| amd64 | pixstride_default | Request p95 (ms) | 2.342 / 646.1 | 4.923 / 825.7 | 0.6237 / 0.7825 |
| amd64 | pixstride_default | Peak cgroup memory (MiB) | 8.738 / 119.6 | 20.27 / 188.6 | 0.4267 / 0.9175 |
| amd64 | pixstride_native | CPU (ms/request) | 1.445 / 672.2 | 4.349 / 823.8 | 0.3823 / 0.816 |
| amd64 | pixstride_native | Request p50 (ms) | 1.696 / 634.9 | 4.126 / 809.9 | 0.5164 / 0.7838 |
| amd64 | pixstride_native | Request p95 (ms) | 2.286 / 644.5 | 4.923 / 825.7 | 0.5534 / 0.7805 |
| amd64 | pixstride_native | Peak cgroup memory (MiB) | 8.625 / 120.2 | 20.27 / 188.6 | 0.4241 / 0.8584 |
| arm64 | pixstride_default | CPU (ms/request) | 1.56 / 743 | 5.135 / 936.9 | 0.4026 / 0.793 |
| arm64 | pixstride_default | Request p50 (ms) | 2.022 / 686.9 | 5.242 / 925.7 | 0.5354 / 0.742 |
| arm64 | pixstride_default | Request p95 (ms) | 2.541 / 697.2 | 5.757 / 934.4 | 0.5755 / 0.7461 |
| arm64 | pixstride_default | Peak cgroup memory (MiB) | 8.328 / 116.3 | 22.57 / 164.5 | 0.379 / 0.7072 |
| arm64 | pixstride_native | CPU (ms/request) | 1.552 / 739.5 | 5.135 / 936.9 | 0.4003 / 0.7892 |
| arm64 | pixstride_native | Request p50 (ms) | 1.993 / 682.7 | 5.242 / 925.7 | 0.5374 / 0.7376 |
| arm64 | pixstride_native | Request p95 (ms) | 2.554 / 691.6 | 5.757 / 934.4 | 0.5811 / 0.7402 |
| arm64 | pixstride_native | Peak cgroup memory (MiB) | 8.348 / 118.1 | 22.57 / 164.5 | 0.3738 / 0.718 |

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
| v3-s6-oriented-jpeg-sharpen-4 | amd64 / pixstride_native / 1 | cpu_per_request | 0.81600 |
| v3-s5-gradient-alpha-long-chain-3 | amd64 / pixstride_default / 1 | peak_memory | 0.91748 |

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
| v3-one-pixel | 2.09 | 2.09 |
| v3-minimum-avif | 1.91 | 2.12 |
| v3-s2-animated-gif-literal-crop-2 | 1.84 | 2.07 |
| v3-s3-gray16-png-gravity-fill-1 | 1.98 | 2.20 |
| v3-s6-oriented-jpeg-sharpen-4 | 59.29 | 65.12 |
| v3-s4-vector-curves-blur-1 | 2.58 | 2.92 |
| v3-s5-gradient-alpha-long-chain-3 | 12.52 | 16.10 |
| v3-exact-pixel-limit | 5.89 | 6.20 |

amd64 shard wall time was 96.0 seconds.

arm64 shard wall time was 105.7 seconds.
