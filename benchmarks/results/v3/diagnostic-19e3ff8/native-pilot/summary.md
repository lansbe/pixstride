# Pixstride benchmark V3 — Unreleased candidate — Pilot

**Pilot only.** 6/8 pilot cases passed the measured checks in both modes on both architectures for one repetition. Qualification requires the full campaign.

Unreleased Pixstride candidate `19e3ff81c9e700604fef5847e33822de0aa48eaa` (package 0.8.0) and imgproxy 4.0.25. 2 raw shards, 1,152 retained timed requests.

[Collection run](https://github.com/lansbe/pixstride/actions/runs/47297474813), attempts 1, at harness revision `19e3ff81c9e700604fef5847e33822de0aa48eaa`.

Protocol 3.2 requires at least 25% lower CPU, RAM, peak swap, disk reads and disk writes, and strictly lower HTTP p50 and p95 in every trial with valid pixels. A measured zero for both engines also passes for peak swap, disk reads and disk writes.

## Per-metric case results

All cases stay in the denominator. “Accepted 0/0” counts cases that needed at least one measured zero pair and met the metric in every trial. Strict wins and ≥25% lower each require a reduction in every trial. Unknown counters and invalid outputs earn no pass.

| Metric | Passing (%) | Accepted 0/0 | Strict wins (%) | ≥25% lower (%) | Other ties | Regressed | Unavailable | Invalid |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| CPU/request | 6 (75.00%) | — | 8 (100.00%) | 6 (75.00%) | 0 | 0 | 0 | 0 |
| HTTP p50 | 8 (100.00%) | — | 8 (100.00%) | 5 (62.50%) | 0 | 0 | 0 | 0 |
| HTTP p95 | 8 (100.00%) | — | 8 (100.00%) | 4 (50.00%) | 0 | 0 | 0 | 0 |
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
| amd64 | pixstride_default | CPU (ms/request) | 1.505 / 727.9 | 4.451 / 820.6 | 0.3898 / 0.887 |
| amd64 | pixstride_default | Request p50 (ms) | 1.793 / 691.6 | 4.177 / 804.5 | 0.5229 / 0.8596 |
| amd64 | pixstride_default | Request p95 (ms) | 2.487 / 698.7 | 5.168 / 816.5 | 0.5931 / 0.8557 |
| amd64 | pixstride_default | Peak cgroup memory (MiB) | 8.617 / 120.1 | 20.64 / 168.3 | 0.4275 / 0.8505 |
| amd64 | pixstride_native | CPU (ms/request) | 1.488 / 732.8 | 4.451 / 820.6 | 0.3915 / 0.8929 |
| amd64 | pixstride_native | Request p50 (ms) | 1.84 / 691.3 | 4.177 / 804.5 | 0.5262 / 0.8593 |
| amd64 | pixstride_native | Request p95 (ms) | 2.494 / 703 | 5.168 / 816.5 | 0.6548 / 0.861 |
| amd64 | pixstride_native | Peak cgroup memory (MiB) | 8.855 / 120.7 | 20.64 / 168.3 | 0.4261 / 0.8545 |
| arm64 | pixstride_default | CPU (ms/request) | 1.154 / 751.6 | 3.974 / 797.5 | 0.3331 / 0.9425 |
| arm64 | pixstride_default | Request p50 (ms) | 1.262 / 696.7 | 3.813 / 788.8 | 0.4314 / 0.8832 |
| arm64 | pixstride_default | Request p95 (ms) | 1.831 / 714.3 | 4.456 / 800.4 | 0.5609 / 0.8924 |
| arm64 | pixstride_default | Peak cgroup memory (MiB) | 8.273 / 115.8 | 21.4 / 172.1 | 0.3841 / 0.8157 |
| arm64 | pixstride_native | CPU (ms/request) | 1.161 / 752 | 3.974 / 797.5 | 0.3292 / 0.943 |
| arm64 | pixstride_native | Request p50 (ms) | 1.299 / 697.7 | 3.813 / 788.8 | 0.4071 / 0.8845 |
| arm64 | pixstride_native | Request p95 (ms) | 2.435 / 713.7 | 4.456 / 800.4 | 0.5662 / 0.8957 |
| arm64 | pixstride_native | Peak cgroup memory (MiB) | 8.336 / 118.1 | 21.4 / 172.1 | 0.388 / 0.8064 |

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
| v3-s5-gradient-alpha-long-chain-3 | amd64 / pixstride_native / 1 | peak_memory | 0.85449 |
| v3-s6-oriented-jpeg-sharpen-4 | arm64 / pixstride_native / 1 | cpu_per_request | 0.94300 |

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
| v3-one-pixel | 2.06 | 1.78 |
| v3-minimum-avif | 1.95 | 1.82 |
| v3-s2-animated-gif-literal-crop-2 | 1.88 | 1.85 |
| v3-s3-gray16-png-gravity-fill-1 | 1.97 | 1.90 |
| v3-s6-oriented-jpeg-sharpen-4 | 62.34 | 61.92 |
| v3-s4-vector-curves-blur-1 | 2.59 | 2.44 |
| v3-s5-gradient-alpha-long-chain-3 | 14.54 | 17.01 |
| v3-exact-pixel-limit | 5.90 | 5.70 |

amd64 shard wall time was 99.9 seconds.

arm64 shard wall time was 102.4 seconds.
