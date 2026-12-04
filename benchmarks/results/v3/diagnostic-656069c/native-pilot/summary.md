# Pixstride benchmark V3 — Unreleased candidate — Pilot

**Pilot only.** 6/8 pilot cases passed the measured checks in both modes on both architectures for one repetition. Qualification requires the full campaign.

Unreleased Pixstride candidate `656069c36692ff0f795cc32f93ce81f9ac744e30` (package 0.8.0) and imgproxy 4.0.25. 2 raw shards, 1,152 retained timed requests.

[Collection run](https://github.com/lansbe/pixstride/actions/runs/47327767478), attempts 1, at harness revision `656069c36692ff0f795cc32f93ce81f9ac744e30`.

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
| amd64 | pixstride_default | 6/8 |
| amd64 | pixstride_native | 6/8 |
| amd64 | both | 6/8 |
| arm64 | pixstride_default | 7/8 |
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
| amd64 | pixstride_default | CPU (ms/request) | 1.435 / 751.5 | 4.962 / 857.8 | 0.3386 / 0.8762 |
| amd64 | pixstride_default | Request p50 (ms) | 1.643 / 695.6 | 4.521 / 826 | 0.4568 / 0.8422 |
| amd64 | pixstride_default | Request p95 (ms) | 2.301 / 702.4 | 5.476 / 854.2 | 0.5333 / 0.8223 |
| amd64 | pixstride_default | Peak cgroup memory (MiB) | 8.719 / 119.4 | 20.37 / 191.3 | 0.4342 / 0.8329 |
| amd64 | pixstride_native | CPU (ms/request) | 1.43 / 752.1 | 4.962 / 857.8 | 0.3352 / 0.8768 |
| amd64 | pixstride_native | Request p50 (ms) | 1.652 / 692.2 | 4.521 / 826 | 0.4681 / 0.8381 |
| amd64 | pixstride_native | Request p95 (ms) | 2.218 / 707.1 | 5.476 / 854.2 | 0.5358 / 0.8277 |
| amd64 | pixstride_native | Peak cgroup memory (MiB) | 8.633 / 120.2 | 20.37 / 191.3 | 0.4376 / 0.8248 |
| arm64 | pixstride_default | CPU (ms/request) | 1.189 / 630 | 3.915 / 793.2 | 0.353 / 0.7942 |
| arm64 | pixstride_default | Request p50 (ms) | 1.265 / 577.7 | 3.745 / 784.4 | 0.4176 / 0.7365 |
| arm64 | pixstride_default | Request p95 (ms) | 2.004 / 581.6 | 4.381 / 792.8 | 0.5191 / 0.7337 |
| arm64 | pixstride_default | Peak cgroup memory (MiB) | 8.348 / 115.9 | 21.6 / 167.3 | 0.3907 / 0.7034 |
| arm64 | pixstride_native | CPU (ms/request) | 1.133 / 628.9 | 3.915 / 793.2 | 0.3342 / 0.7929 |
| arm64 | pixstride_native | Request p50 (ms) | 1.274 / 575.2 | 3.745 / 784.4 | 0.414 / 0.7333 |
| arm64 | pixstride_native | Request p95 (ms) | 1.731 / 579.2 | 4.381 / 792.8 | 0.5196 / 0.7306 |
| arm64 | pixstride_native | Peak cgroup memory (MiB) | 8.574 / 118.2 | 21.6 / 167.3 | 0.397 / 0.7661 |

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
| v3-s5-gradient-alpha-long-chain-3 | amd64 / pixstride_default / 1 | peak_memory | 0.83288 |
| v3-s6-oriented-jpeg-sharpen-4 | amd64 / pixstride_native / 1 | cpu_per_request | 0.87678 |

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
| v3-one-pixel | 3.05 | 1.72 |
| v3-minimum-avif | 2.13 | 1.76 |
| v3-s2-animated-gif-literal-crop-2 | 2.07 | 1.80 |
| v3-s3-gray16-png-gravity-fill-1 | 2.20 | 1.87 |
| v3-s6-oriented-jpeg-sharpen-4 | 63.66 | 55.09 |
| v3-s4-vector-curves-blur-1 | 3.37 | 2.35 |
| v3-s5-gradient-alpha-long-chain-3 | 14.14 | 13.76 |
| v3-exact-pixel-limit | 6.56 | 5.64 |

amd64 shard wall time was 105.3 seconds.

arm64 shard wall time was 90.7 seconds.
