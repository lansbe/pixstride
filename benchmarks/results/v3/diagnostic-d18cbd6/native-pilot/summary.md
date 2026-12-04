# Pixstride benchmark V3 — Unreleased candidate — Pilot

**Pilot only.** 6/8 pilot cases passed the measured checks in both modes on both architectures for one repetition. Qualification requires the full campaign.

Unreleased Pixstride candidate `d18cbd6af138d46a019c2b439d19af6020e0a986` (package 0.8.0) and imgproxy 4.0.25. 2 raw shards, 1,152 retained timed requests.

[Collection run](https://github.com/lansbe/pixstride/actions/runs/47305541923), attempts 1, at harness revision `d18cbd6af138d46a019c2b439d19af6020e0a986`.

Protocol 3.2 requires at least 25% lower CPU, RAM, peak swap, disk reads and disk writes, and strictly lower HTTP p50 and p95 in every trial with valid pixels. A measured zero for both engines also passes for peak swap, disk reads and disk writes.

## Per-metric case results

All cases stay in the denominator. “Accepted 0/0” counts cases that needed at least one measured zero pair and met the metric in every trial. Strict wins and ≥25% lower each require a reduction in every trial. Unknown counters and invalid outputs earn no pass.

| Metric | Passing (%) | Accepted 0/0 | Strict wins (%) | ≥25% lower (%) | Other ties | Regressed | Unavailable | Invalid |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| CPU/request | 6 (75.00%) | — | 8 (100.00%) | 6 (75.00%) | 0 | 0 | 0 | 0 |
| HTTP p50 | 8 (100.00%) | — | 8 (100.00%) | 5 (62.50%) | 0 | 0 | 0 | 0 |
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
| amd64 | pixstride_default | CPU (ms/request) | 1.492 / 724.2 | 4.428 / 835.4 | 0.383 / 0.8668 |
| amd64 | pixstride_default | Request p50 (ms) | 1.766 / 685.1 | 4.186 / 819.9 | 0.5176 / 0.8355 |
| amd64 | pixstride_default | Request p95 (ms) | 2.398 / 697.1 | 5.029 / 835.6 | 0.6096 / 0.8342 |
| amd64 | pixstride_default | Peak cgroup memory (MiB) | 8.703 / 119 | 20.37 / 187.6 | 0.428 / 0.8267 |
| amd64 | pixstride_native | CPU (ms/request) | 1.497 / 728.2 | 4.428 / 835.4 | 0.3837 / 0.8717 |
| amd64 | pixstride_native | Request p50 (ms) | 1.747 / 689.2 | 4.186 / 819.9 | 0.5179 / 0.8406 |
| amd64 | pixstride_native | Request p95 (ms) | 2.42 / 699.8 | 5.029 / 835.6 | 0.6123 / 0.8375 |
| amd64 | pixstride_native | Peak cgroup memory (MiB) | 8.879 / 121.2 | 20.37 / 187.6 | 0.4247 / 0.8577 |
| arm64 | pixstride_default | CPU (ms/request) | 1.569 / 841.8 | 5.173 / 937.6 | 0.4097 / 0.8978 |
| arm64 | pixstride_default | Request p50 (ms) | 1.997 / 784.2 | 5.189 / 924.6 | 0.5461 / 0.8482 |
| arm64 | pixstride_default | Request p95 (ms) | 2.512 / 794 | 5.889 / 939.9 | 0.6259 / 0.8447 |
| arm64 | pixstride_default | Peak cgroup memory (MiB) | 8.336 / 116.9 | 22.66 / 161.7 | 0.3678 / 0.7229 |
| arm64 | pixstride_native | CPU (ms/request) | 1.571 / 840.6 | 5.173 / 937.6 | 0.407 / 0.8965 |
| arm64 | pixstride_native | Request p50 (ms) | 1.981 / 784.1 | 5.189 / 924.6 | 0.5456 / 0.848 |
| arm64 | pixstride_native | Request p95 (ms) | 2.608 / 787.4 | 5.889 / 939.9 | 0.6159 / 0.8378 |
| arm64 | pixstride_native | Peak cgroup memory (MiB) | 8.586 / 118.1 | 22.66 / 161.7 | 0.3788 / 0.7656 |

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
| long-chain | 0/1 | 1 | cpu_per_request (1), peak_memory (1) |
| minimum-avif | 1/1 | 0 | — |
| one-pixel | 1/1 | 0 | — |
| sharpen | 0/1 | 1 | cpu_per_request (1) |

### Closest cases that failed only on performance

Cases are ranked by their worst ratio relative to the passing boundary. The CPU and latency boundaries require strict improvement.

| Case | Architecture / mode / repeat | Limiting metric | Pixstride / imgproxy |
|---|---|---|---:|
| v3-s5-gradient-alpha-long-chain-3 | amd64 / pixstride_native / 1 | peak_memory | 0.85769 |
| v3-s6-oriented-jpeg-sharpen-4 | arm64 / pixstride_default / 1 | cpu_per_request | 0.89779 |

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
| v3-one-pixel | 1.99 | 2.06 |
| v3-minimum-avif | 1.94 | 2.12 |
| v3-s2-animated-gif-literal-crop-2 | 1.89 | 2.07 |
| v3-s3-gray16-png-gravity-fill-1 | 1.99 | 2.18 |
| v3-s6-oriented-jpeg-sharpen-4 | 62.43 | 70.41 |
| v3-s4-vector-curves-blur-1 | 2.60 | 2.85 |
| v3-s5-gradient-alpha-long-chain-3 | 14.75 | 18.98 |
| v3-exact-pixel-limit | 5.97 | 6.18 |

amd64 shard wall time was 100.0 seconds.

arm64 shard wall time was 113.4 seconds.
