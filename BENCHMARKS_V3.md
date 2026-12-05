# Benchmark V3

V3 compares Pixstride with imgproxy on 10,000 signed HTTP image requests. The current pins select Pixstride 0.9.0 and imgproxy 4.0.26. Campaigns archived before this change used imgproxy 4.0.25. Each campaign identifies its Pixstride release or unreleased candidate commit and retains its own image pins. Both services receive the same fixture bytes and transformation options. The catalog and image identities are fixed before collection. [Catalog lock](benchmarks/cases-v3.json) · [OCI image pins](benchmarks/versions-v3.json)

## Resource qualification in protocol 3.2

A case passes when Pixstride satisfies every condition across all twelve paired comparisons (AMD64 and ARM64, default and forced-native routing, three repetitions). New campaigns require at least **9,500 of the 10,000 distinct cases (95%)** to pass jointly and on each of the seven metrics. For independent replay, use `--minimum-pass-percent 95`. Earlier campaigns used a target of 9,001 and can be reproduced by omitting this option. Every response must also meet the frozen output and decoded-pixel checks.

| Metric | Qualification per comparison |
| --- | --- |
| CPU time per request and peak cgroup RAM | Each at least 25% lower than imgproxy, with a strictly positive saving |
| HTTP p50 and p95 | Both strictly faster than imgproxy |
| Peak swap, disk bytes read and disk bytes written | Each at least 25% lower, or both measured values equal to zero |

An unavailable counter or a positive tie fails its resource check. The report counts accepted zero pairs separately from strict savings. Input bytes, workload options, quality budgets, reference image, service limits and sampling are identical to 3.1. Replaying all 600 archived shards from candidate `666f80b` gives **1,899 joint passes (18.99%)** under 3.2. CPU qualified in 2,100 cases and RAM in 8,389. Of the failures, 4,748 missed CPU alone. Use the existing replay command for that campaign with the additional argument `--rescore-as 3.2`. [Original measurements](benchmarks/results/v3/resource-candidate-666f80b) · [Protocol 3.2 replay](benchmarks/results/v3/resource-candidate-666f80b/summary-v3.2.json.gz)

### Published Pixstride 0.9.0 against imgproxy 4.0.26

The published Pixstride 0.9.0 image met every requirement in **9,258 of 10,000 workloads (92.58%)** against imgproxy 4.0.26. The target is 9,500. All 600 native shards passed validation and contain 4,320,000 timed HTTP responses. Independent replay of the raw shards reproduced the hosted report exactly. The reference pilot first validated all 10,000 requests on imgproxy 4.0.26 without a contract failure. [Raw reports, image pins, fixture manifest and summary](benchmarks/results/v3/published-0.9.0-imgproxy-4.0.26) · [Native campaign](https://github.com/lansbe/pixstride/actions/runs/47456197814) · [Reference pilot](https://github.com/lansbe/pixstride/actions/runs/47454882279)

| Required metric | Candidate `c1fcea6`, imgproxy 4.0.25 | Pixstride 0.9.0, imgproxy 4.0.26 | Current share |
| --- | ---: | ---: | ---: |
| CPU per request, ≥25% lower | 9,422 | 9,410 | 94.10% |
| Peak cgroup RAM, ≥25% lower | 9,890 | 9,886 | 98.86% |
| HTTP p50, strictly faster | 9,693 | 9,691 | 96.91% |
| HTTP p95, strictly faster | 9,645 | 9,635 | 96.35% |
| Peak swap | 9,953 | 9,953 | 99.53% |
| Physical disk reads | 9,935 | 9,935 | 99.35% |
| Physical disk writes | 9,935 | 9,935 | 99.35% |
| **All requirements on the same case** | **9,285** | **9,258** | **92.58%** |

AMD64 passed 9,405 workloads and ARM64 passed 9,458. Forty-seven workloads exceeded a frozen pixel tolerance and 18 had an unavailable resource counter in at least one trial. This campaign measured the published multi-architecture image `ghcr.io/lansbe/pixstride:0.9.0` at revision `b628076`, where the earlier campaign built candidate `c1fcea6` from source. Catalog, fixture bytes, thresholds and protocol 3.2 are unchanged. The two campaigns ran on different days on shared runners, so differences of a few dozen workloads are within the variation expected between campaigns.

### Pixstride 0.9.0 release candidate `c1fcea6`

The release candidate passed all seven metrics and the pixel checks in **9,285 of 10,000 workloads (92.85%)**. It fell short of the 95% joint target. Each workload was compared with imgproxy 4.0.25 in both routing modes on native Linux AMD64 and ARM64, with three repetitions. The 600 shards contain 4,320,000 timed HTTP responses.

| Metric | Qualifying workloads | Share |
| --- | ---: | ---: |
| CPU time per request | 9,422 | 94.22% |
| Peak cgroup RAM | 9,890 | 98.90% |
| HTTP p50 latency | 9,693 | 96.93% |
| HTTP p95 latency | 9,645 | 96.45% |
| Peak swap | 9,953 | 99.53% |
| Disk reads | 9,935 | 99.35% |
| Disk writes | 9,935 | 99.35% |

CPU and peak RAM each require a reduction of at least 25%. Both latency percentiles must be faster. Swap and physical disk I/O accept measured zero on both services. Missing counters and out-of-budget pixels count as failures. Of the 2,684 workloads that previously missed CPU alone on `3a2f4cd`, 2,519 now pass all seven metrics and pixel checks. The measured runtime source is commit `c1fcea6b4a8f3fb0b990c0503473ea77f963b290`. The release also updates the optional source-cookie dependency to 0.18.3, updates version metadata and moves two test modules and one unchanged function to separate files. The V3 measurements used local image sources and the candidate’s original dependency lock. [Dependency update](https://github.com/lansbe/pixstride/pull/59). [Raw reports, image pins, fixture manifest and replayed result](benchmarks/results/v3/resource-candidate-c1fcea6) · [Native workflow](https://github.com/lansbe/pixstride/actions/runs/47386313876)

### Native campaign for candidate `e12f3ce`

Across 50 native shards, 742 of 800 workloads passed all twelve comparisons. The shards contain 360,000 timed HTTP responses. The [successor campaign](https://github.com/lansbe/pixstride/actions/runs/47370089175) took priority before collection finished. [Raw evidence](benchmarks/results/v3/interim-e12f3ce) · [Workflow](https://github.com/lansbe/pixstride/actions/runs/47358606784)

### Native campaign for candidate `8c46b04`

Across 68 native shards, 1,006 of 1,100 workloads passed all twelve comparisons. The shards contain 489,600 timed HTTP responses. The [successor campaign](https://github.com/lansbe/pixstride/actions/runs/47381572783) took priority before collection finished. [Raw evidence](benchmarks/results/v3/interim-8c46b04) · [Workflow](https://github.com/lansbe/pixstride/actions/runs/47363477401)

### Native campaign for candidate `6e82565`

Across 290 native shards, 4,283 of 4,800 workloads passed all twelve comparisons. The shards contain 2,088,000 timed HTTP responses. The 528 distinct failed workloads cap the full-catalog score at 9,472/10,000. [Raw evidence](benchmarks/results/v3/interim-6e82565) · [Workflow](https://github.com/lansbe/pixstride/actions/runs/47340227903)

### Native campaign for candidate `a54f566`

Across 70 native shards, 917 of 1,000 workloads passed all twelve comparisons. The shards contain 504,000 timed HTTP responses. The [successor campaign](https://github.com/lansbe/pixstride/actions/runs/47386313876) took priority before collection finished. [Raw evidence](benchmarks/results/v3/interim-a54f566) · [Workflow](https://github.com/lansbe/pixstride/actions/runs/47370089175)

### Native campaign for candidate `6f5a023`

Across 43 native shards, 559 of 600 workloads passed all twelve comparisons. The shards contain 309,600 timed HTTP responses. The [successor campaign](https://github.com/lansbe/pixstride/actions/runs/47386313876) took priority before collection finished. [Raw evidence](benchmarks/results/v3/interim-6f5a023) · [Workflow](https://github.com/lansbe/pixstride/actions/runs/47381572783)

### Complete candidate campaign `3a2f4cd`

Unreleased Pixstride `3a2f4cd` met every requirement in **5,329 of 10,000 workloads (53.29%)** against imgproxy 4.0.25. The target for that campaign was 9,001. All 600 native shards passed validation. They contain 4,320,000 timed HTTP responses. Independent replay of the raw shards reproduced the collection report. [Raw observations, native image pins, fixture manifest and summary](benchmarks/results/v3/resource-candidate-3a2f4cd) · [Collection run](https://github.com/lansbe/pixstride/actions/runs/47002385949)

| Required metric | Earlier candidate `666f80b` | Candidate `3a2f4cd` | Current share |
| --- | ---: | ---: | ---: |
| CPU per request, ≥25% lower | 2,100 | 5,631 | 56.31% |
| Peak cgroup RAM, ≥25% lower | 8,389 | 8,941 | 89.41% |
| HTTP p50, strictly faster | 7,851 | 8,842 | 88.42% |
| HTTP p95, strictly faster | 7,569 | 8,773 | 87.73% |
| Peak swap | 9,912 | 9,921 | 99.21% |
| Physical disk reads | 9,902 | 9,908 | 99.08% |
| Physical disk writes | 9,902 | 9,908 | 99.08% |
| **All requirements on the same case** | **1,899** | **5,329** | **53.29%** |

Compared with the earlier candidate on the same 10,000 workloads, 3,468 newly qualified and 38 previously qualifying workloads fell short. CPU alone accounted for 2,684 failures. All 9,921 cases qualifying for swap recorded zero on both services in at least one paired comparison. The same was true for all 9,908 cases qualifying for disk reads and all 9,908 qualifying for disk writes.

To replay this campaign, use the raw measurements under `benchmarks/results/v3/resource-candidate-3a2f4cd` with the replay command below. Include `--versions "$archive/versions.json" --candidate-revision 3a2f4cd8c2f226412fae428f02b5ea7a06378a81`.

The native crop correction also matched imgproxy's decoded pixels on all 288 explicit JPEG crops in a focused macOS ARM64 check against the pinned Linux ARM64 reference. The full Linux campaign recorded 79 workloads outside at least one frozen pixel tolerance and 13 with an unavailable resource counter in at least one trial. [JPEG crop output checks](benchmarks/results/v3/resource-candidate-3a2f4cd/jpeg-crop-verification.json.gz)

### ARM64 retest of all 2,684 historical CPU-only failures

The R12 production image passed every criterion on 1,659 of these 2,684 workloads in one local ARM64 repetition across both signed routes. By output, it passed 641/926 AVIF, 378/697 WebP, 307/498 JPEG, 186/307 BMP and 147/256 PNG. CPU still missed the threshold in 620 cases and peak memory in 393, with overlap between these groups. The archive contains all 193,248 timed requests against pinned imgproxy. [Case measurements and image identities](benchmarks/results/v3/diagnostic-r12-historical-cpu)

### Intermediate candidate `9e81985`

The first optimized candidate completed all twelve comparisons for 1,500 workloads. It won 590, compared with 296 for `666f80b` on those same workloads under protocol 3.2. Across the 1,700 workloads observed at least once, 1,022 already had a failing comparison. Its maximum possible score was therefore 8,978 of 10,000. Collection stopped after 96 completed shards and 691,200 timed responses so the runners could measure the next candidate. [Loss witnesses and raw shard hashes](benchmarks/results/v3/interim-9e81985/upper-bound.json) · [Collection run](https://github.com/lansbe/pixstride/actions/runs/46990449085)

### Intermediate candidate `5811ccd`

Candidate `5811ccd` reduced repeated loader and encoder work. Across 142 retained protocol 3.2 shards, 1,044 distinct cases already missed at least one required comparison. That caps its full-catalog score at 8,956/10,000. Of the 2,300 cases with all 12 comparisons, 1,303 passed. The campaign ended early once the 9,001-case target was out of reach. The archive records the individual loss witnesses and 1,022,400 timed requests. [Raw measurements and loss witnesses](benchmarks/results/v3/interim-5811ccd/upper-bound.json) · [Native campaign](https://github.com/lansbe/pixstride/actions/runs/47177816958)

### Intermediate candidate `7e19a55`

Candidate `7e19a55` was stopped after 149 native shards. They cover 2,600 distinct cases and 1,072,800 timed responses. Of the 2,400 cases with all twelve comparisons, 1,461 qualified. Among these fully measured cases, 668 had previously missed CPU alone on `3a2f4cd` and 198 now passed every criterion. The 1,012 distinct witnessed failures cap the full-catalog result at 8,988 wins. [Raw observations and per-case witnesses](benchmarks/results/v3/interim-7e19a55) · [Native campaign](https://github.com/lansbe/pixstride/actions/runs/47192106302)


### Intermediate candidate `f6a8e9c`

The 181 completed native shards cover 3,100 distinct cases and 1,303,200 timed responses. Of the 3,000 cases with all twelve comparisons, 2,001 passed. This includes 382 of the 840 fully measured cases that previously missed CPU alone on `3a2f4cd`. The 1,024 distinct witnessed failures cap this candidate at 8,976 wins across the frozen catalog. [Raw observations and per-case witnesses](benchmarks/results/v3/interim-f6a8e9c) · [Native campaign](https://github.com/lansbe/pixstride/actions/runs/47200209728)

### Intermediate candidate `77bb61c`

This revision missed at least one criterion on 1,871 distinct cases, capping its final score at 8,129 out of 10,000. Among the 5,800 cases with all twelve comparisons, 3,985 passed jointly. Of the 1,602 former CPU-only failures in that group, 813 passed jointly. Collection stopped after 354 shards and 2,548,800 timed responses. [Raw observations and loss witnesses](benchmarks/results/v3/interim-77bb61c) · [Native campaign](https://github.com/lansbe/pixstride/actions/runs/47210811704)

### Intermediate candidate `61317ce`

Across the 2,400 workloads with all twelve native comparisons, 1,760 met every criterion. Of the 668 workloads in this group that previously missed CPU alone on `3a2f4cd`, 405 now qualified. The 147 retained shards covered 2,500 distinct workloads and 1,058,400 timed responses. At least 672 workloads missed one or more criteria. The campaign was replaced by `e379409` before full-catalog qualification could be determined. [Raw observations and per-case witnesses](benchmarks/results/v3/interim-61317ce) · [Native campaign](https://github.com/lansbe/pixstride/actions/runs/47227927663)

### Intermediate candidate `c984c8b`

The campaign was replaced by `594fda4` after 30 of 600 native shards. Of the 400 cases with all twelve comparisons, 304 qualified. Across the 600 distinct cases observed, 147 had a confirmed loss on at least one comparison. Full-catalog qualification remains undetermined. The archive contains 216,000 timed responses and the image pins. [Partial measurements](benchmarks/results/v3/interim-c984c8b/upper-bound.json) · [Native campaign](https://github.com/lansbe/pixstride/actions/runs/47234790296)

### Intermediate candidate `594fda4`

Of the 1,200 workloads with all twelve comparisons, 919 passed jointly (76.58%). Among the 338 that previously failed on CPU alone, 233 now passed jointly and 87 still missed CPU. Across 1,300 observed workloads, 309 had a confirmed loss. The archive holds 76 native shards and 547,200 timed responses. Collection moved to candidate `8db3114` for the 95% target. [Raw observations and loss witnesses](benchmarks/results/v3/interim-594fda4) · [Intermediate campaign](https://github.com/lansbe/pixstride/actions/runs/47245035363) · [95% campaign](https://github.com/lansbe/pixstride/actions/runs/47259410554)

### Intermediate candidate `e379409`

Of the 1,100 workloads with all twelve comparisons, 864 passed jointly. Among the 312 former CPU-only failures with full observations, 218 passed jointly. Collection stopped after 70 native shards and 504,000 timed responses. Across 1,200 observed cases, 256 had a confirmed loss. [Raw observations and loss witnesses](benchmarks/results/v3/interim-e379409) · [Native campaign](https://github.com/lansbe/pixstride/actions/runs/47251433564)

### Focused ARM64 measurements before candidate `8db3114`

Compared with the immediately preceding production build, median CPU per request fell 3.10% on 77 WebP workloads, 5.90% on 50 RGB PNG diagram workloads, 4.81% on 45 SVG workloads, and 33.48% on 24 grayscale16 PNG crops. All paired responses matched byte for byte. These selected workloads used forced-native routing on ARM64. The archive identifies both images and retains each CPU batch, latency sample, and memory peak. [Paired observations and methodology](benchmarks/results/v3/diagnostic-8db3114/measurements.json)

### Focused ARM64 measurements through candidate `b3fa591`

Across 32 previously losing progressive JPEG cases, the median CPU saving was 18.34% over the preceding build. The sequential JPEG change saved a median 2.86% across 48 cases and at least 25% in 16 of them. The AVIF change saved a median 2.41% across a separate 48-case comparison. The two JPEG changes preserved all 10,000 encoded responses. The final encoder changed 1,226 AVIF responses and passed the same 9,955 frozen pixel checks as its predecessor. The archive includes the results of 160 additional high-quality AVIF requests. [Paired observations and pixel checks](benchmarks/results/v3/diagnostic-b3fa591/measurements.json)

In a separate direct comparison against pinned imgproxy, 44 of 60 former CPU-only failures passed every metric on both routing modes in one local ARM64 repetition. This comprised 13 of 16 progressive JPEG inputs, 7 of 16 sequential JPEG inputs, 14 of 16 other AVIF outputs and 10 of 12 other WebP outputs. Full qualification uses all twelve comparisons across both architectures. [Selected cases and raw observations](benchmarks/results/v3/diagnostic-b3fa591/measurements.json) · [Native campaign](https://github.com/lansbe/pixstride/actions/runs/47265030777)

### Native measurements for candidate `8db3114`

The 136 retained shards recorded 979,200 timed responses. Among 2,200 workloads with all twelve comparisons, 1,717 passed jointly. Of 604 former CPU-only failures with complete observations, 418 passed jointly. Across all 2,400 workloads observed, at least 524 distinct cases missed a criterion, setting the maximum possible full-catalog score at 9,476/10,000. Collection stopped once this ruled out 95%. [Per-case witnesses and raw observations](benchmarks/results/v3/interim-8db3114) · [Native campaign](https://github.com/lansbe/pixstride/actions/runs/47259410554)

### Native measurements for candidate `b3fa591`

The 152 retained shards contain 1,094,400 timed responses. Among 2,400 workloads with all twelve comparisons, 1,948 passed jointly. Of 668 former CPU-only failures with complete observations, 522 passed jointly. Across 2,700 workloads observed, 505 distinct cases missed a criterion, setting the maximum possible full-catalog score at 9,495/10,000. [Loss witnesses and raw observations](benchmarks/results/v3/interim-b3fa591) · [Native campaign](https://github.com/lansbe/pixstride/actions/runs/47265030777)

### SVG and grayscale PNG measurements for candidate `3238436`

On ARM64, 9,960 of 10,000 outputs met the frozen pixel budgets. The candidate corrected five SVG cases. Fourteen SVG responses changed, and all 624 SVG and 624 grayscale16 PNG requests produced the same bytes on both routing modes. Across the 14 changed SVGs, median CPU and latency fell 71.32% and 69.95% against `b3fa591`, while peak RAM rose 0.80 MiB in the median pair. Across 40 grayscale16 cases, median CPU fell 1.23% and median peak RAM fell 0.08 MiB. [CPU batches, latency samples, peak RAM and pixel comparisons](benchmarks/results/v3/diagnostic-3238436/measurements.json)

### WebP measurements for candidate `ed219a3`

Across 52 previously losing WebP workloads on ARM64, CPU per request fell 10.35% and latency fell 9.34% in the median pair compared with `3238436`. The median difference in peak RAM was zero. Both routing modes agreed on all 1,990 WebP responses. The new encoder changed 1,682 of them and preserved the same 9,960 pixel-budget passes across all 10,000 cases.

An additional 288 signed requests covered 16 input families at two sizes. Of those, 224 used the modified quality range. Relative to the preceding encoder, the 95th-percentile increase in RGB RMSE against a lossless reference was 0.10 on a 0–255 scale. The 95th-percentile increase in encoded size was 2.17%. [Paired timings, pixel comparisons and additional requests](benchmarks/results/v3/diagnostic-ed219a3/measurements.json) · [Native benchmark against imgproxy](https://github.com/lansbe/pixstride/actions/runs/47271990622)

The same 60 former CPU-only failures used for the earlier ARM64 comparison yielded 47 joint wins in one repetition against pinned imgproxy, up from 44. The groups passed 14/16 for progressive JPEG input, 8/16 for sequential JPEG input, 14/16 for the remaining AVIF outputs and 11/12 for the remaining WebP outputs. Both routing modes had to pass all criteria. The archive contains 4,320 timed responses. [Raw comparison with imgproxy](benchmarks/results/v3/diagnostic-ed219a3/arm64-imgproxy-diagnostic.json.gz)

### Native measurements for candidate `ed219a3`

The 169 retained shards contain 1,216,800 timed responses. Among 2,700 workloads with all twelve comparisons, 2,233 passed jointly. Of 752 former CPU-only failures with complete observations, 611 passed jointly. Across 2,900 workloads observed, 503 distinct cases missed a criterion, setting the maximum possible full-catalog score at 9,497/10,000. [Loss witnesses and raw observations](benchmarks/results/v3/interim-ed219a3) · [Native campaign](https://github.com/lansbe/pixstride/actions/runs/47271990622)

### Lossless WebP measurements for candidate `466e3f8`

Across 32 signed lossless WebP workloads on ARM64, median CPU per request fell 7.82%, latency fell 7.44% and peak RAM fell 0.10 MiB against `ed219a3`. All 10,000 signed outputs had the same SHA-256 as the preceding candidate, including the 9,960 that met the frozen pixel budgets. Both routing modes agreed on every one of the 1,990 WebP outputs. [Timing samples and output hashes](benchmarks/results/v3/diagnostic-466e3f8/measurements.json)

### JPEG and lossless WebP measurements for candidate `baebd92`

On ARM64, relative to `466e3f8`, median CPU per request fell 7.76% across 48 sequential JPEG inputs and 7.56% across 32 lossless WebP outputs. Median HTTP latency fell 7.45% and 8.50% respectively. The full signed catalog produced two changed responses, both pixel-exact against imgproxy, bringing the pixel pass count to 9,961. Both routing modes agreed on all 3,490 workloads with JPEG inputs or WebP outputs. A separate direct comparison with pinned imgproxy passed all seven metrics in 51 of the 60 tracked CPU-blocked workloads on one ARM64 repetition (4,320 timed responses). [Raw timings and hashes](benchmarks/results/v3/diagnostic-baebd92/measurements.json) · [Native V3 campaign](https://github.com/lansbe/pixstride/actions/runs/47278961745)

### Native measurements for candidate `baebd92`

The 166 retained shards contain 1,195,200 timed responses. Among 2,700 workloads with all twelve comparisons, 2,219 passed jointly. Of 752 former CPU-only failures with complete observations, 605 passed jointly. Across 2,900 workloads observed, 511 distinct cases missed a criterion, setting the maximum possible full-catalog score at 9,489/10,000. [Loss witnesses and raw observations](benchmarks/results/v3/interim-baebd92) · [Native campaign](https://github.com/lansbe/pixstride/actions/runs/47278961745)

### Grayscale and indexed-color measurements for candidate `d629b8a`

On ARM64, relative to `baebd92`, median CPU per request fell 2.29% on 88 grayscale workloads and 4.03% on 60 palette-quantization workloads. Median HTTP latency fell 2.57% and 3.74% respectively. All 10,000 signed responses matched R25 byte for byte and 9,961 met their pixel budgets. Both routing modes agreed on all 2,120 affected workloads. The separate direct ARM64 comparison passed jointly in 45 of the 60 previously CPU-blocked workloads, versus 51 for R25. Each total covers one repetition of both modes. [Raw measurements](benchmarks/results/v3/diagnostic-d629b8a/measurements.json) · [Native pilot](https://github.com/lansbe/pixstride/actions/runs/47280069955)

The eight-case native pilot passed all seven metrics in six cases on both architectures and both routing modes in one repetition, with 1,152 timed responses. The two remaining cases exceeded the RAM or CPU limit. An independent replay under AMD64 emulation compared all 624 signed SVG inputs for R25 and R26 on both routes. Nineteen encoded responses changed, and all nineteen met the same pixel budgets against the pinned AMD64 imgproxy image with both revisions. [Native pilot and raw reports](benchmarks/results/v3/diagnostic-d629b8a/native-pilot) · [AMD64 image identities and response hashes](benchmarks/results/v3/diagnostic-d629b8a/amd64-svg-verification.json)

### WebP measurements for candidate `fa9fd8b`

Across 112 signed WebP workloads on ARM64, median CPU per request fell 2.27% and HTTP latency fell 2.81% against `d629b8a`. All 10,000 encoded responses were byte-identical to the preceding build. Of these, 9,961 met the frozen pixel budgets against imgproxy. Both routes agreed for all 3,489 cases with WebP input or output. In one ARM64 repetition against pinned imgproxy, 47 of the 60 previously CPU-blocked cases passed all seven checks on both routes. R26 passed 45 and R25 passed 51 on this same sample. [Raw comparisons and image identities](benchmarks/results/v3/diagnostic-fa9fd8b/measurements.json) · [Full native campaign](https://github.com/lansbe/pixstride/actions/runs/47289097108) · [Native pilot](https://github.com/lansbe/pixstride/actions/runs/47286287526)

The R27 native pilot passed jointly in 6 of 8 cases in one repetition on both architectures and routes. CPU qualified in 6, RAM in 7, and both latency percentiles, swap, disk reads and disk writes in all 8. Independent replay reproduced the hosted report for all 1,152 timed responses. [Native pilot archive](benchmarks/results/v3/diagnostic-fa9fd8b/native-pilot)

### Native measurements for candidate `fa9fd8b`

The 173 retained shards contain 1,245,576 timed responses. Among 2,700 workloads with all twelve comparisons, 2,240 passed jointly. Of 752 former CPU-only failures with complete observations, 615 passed jointly. Across 3,000 workloads observed, 508 distinct cases missed a criterion, setting the maximum possible full-catalog score at 9,492/10,000. [Loss witnesses and raw observations](benchmarks/results/v3/interim-fa9fd8b) · [Native campaign](https://github.com/lansbe/pixstride/actions/runs/47289097108)

### Production measurements for candidate `a8d533b`

On ARM64, `a8d533b` reduced median CPU per request by 3.32%, median HTTP latency by 3.42% and median peak memory by 1.29 MiB across 139 selected workloads compared with `fa9fd8b`. The 32 lossless WebP encodes used 34.43% less CPU at the median. Across both routes of the 10,000-case catalog, 42 lossless WebP responses changed their bitstream. All 10,000 retained the preceding revision's decoded pixels, and 9,961 met the fixed imgproxy pixel budgets. In a separate ARM64 repetition against pinned imgproxy, 42/60 previously CPU-blocked workloads passed jointly on both routes, compared with 47/60 on the preceding build. [Measurements, pixel comparisons and image identities](benchmarks/results/v3/diagnostic-a8d533b/measurements.json) · [Native pilot](https://github.com/lansbe/pixstride/actions/runs/47290459351) · [Full native campaign](https://github.com/lansbe/pixstride/actions/runs/47293570253)

The eight-case R28 pilot passed jointly in six cases. All eight used less CPU and memory and had lower p50 and p95 latency on both architectures and routes. Six reached the 25% threshold for CPU and six for RAM. All eight recorded qualifying zero pairs for swap and disk I/O. Independent replay reproduced the hosted report from 1,152 timed responses. [Pilot measurements](benchmarks/results/v3/diagnostic-a8d533b/native-pilot)

### Packaged worker and palette measurements for candidate `19e3ff8`

The packaged HTTP server and codec worker are separate executables. Across 53 ARM64 workloads selected for memory pressure, the median peak fell 2.76 MiB compared with `a8d533b`. Across all 113 paired workloads, the median CPU saving was 0.66% and median latency fell 0.31%. All 10,000 responses matched R28 byte for byte on both routes, including 9,961 within the fixed imgproxy pixel budgets. Palette and index bytes also agreed on 84 additional quantizer inputs.

One ARM64 repetition against pinned imgproxy passed jointly on both routes for 47 of 60 previously CPU-blocked cases, compared with 42 on R28. The comparison contains 4,320 timed responses. [Paired measurements, image identities and output hashes](benchmarks/results/v3/diagnostic-19e3ff8/measurements.json) · [Native pilot](https://github.com/lansbe/pixstride/actions/runs/47297474813) · [Full native campaign](https://github.com/lansbe/pixstride/actions/runs/47302029959)

The R29 native pilot passed every criterion on 6 of 8 cases. Across the eight cases, 6 reached the CPU threshold and 7 reached the RAM threshold. Both latency percentiles, swap, disk reads and disk writes qualified in all eight. Independent replay reproduced the hosted report from 1,152 timed responses. [Native pilot measurements](benchmarks/results/v3/diagnostic-19e3ff8/native-pilot)

### Packed raster and WebP decoder measurements for candidate `d18cbd6`

Across 242 paired ARM64 workloads, the median change from R29 was 2.56% less CPU per request, 3.19% lower latency and 0.94 MiB lower peak memory. The package retains the unread WebP alpha rows and predictor history, transposes packed pixels in blocks and expands BMP channel layouts in batches. Both HTTP routes produced byte-identical R29 output on all 10,000 workloads. Of these, 9,961 met the frozen pixel budgets against imgproxy.

One ARM64 repetition on both routes passed all criteria on 49 of the same 60 former CPU-only failures, compared with 47 on R29. Five missed the RAM margin, three missed the CPU margin and three missed p95. [Case measurements and response hashes](benchmarks/results/v3/diagnostic-d18cbd6/measurements.json) · [Native pilot](https://github.com/lansbe/pixstride/actions/runs/47305541923) · [Full native campaign](https://github.com/lansbe/pixstride/actions/runs/47306653579)

The eight-case R30 native pilot recorded six joint wins. CPU met the 25% threshold in six cases and RAM in seven. All eight passed p50, p95, swap, disk reads and disk writes. Independent replay of 1,152 timed responses reproduced the hosted result. [Native pilot measurements](benchmarks/results/v3/diagnostic-d18cbd6/native-pilot)

### PNG, WebP, AVIF and SVG measurements for candidate `fa4320b`

The package handles large PNG crops and repeated scanlines, wider horizontal WebP sampling, AV1 coefficient signs and SVG blending. Across 417 paired ARM64 cases, median CPU per request was 2.97% lower, latency was 3.27% lower and peak RAM was 0.12 MiB lower relative to R30. Both signed routes reproduced R30's encoded bytes on all 10,000 inputs. Of those, 9,961 met the frozen pixel budgets against imgproxy.

In a separate ARM64 repetition against pinned imgproxy, 47 of the 60 former CPU-only failures passed every criterion on both routes. The direct sample retained 4,320 timed responses. R30 passed 49 on the same selection. [Case measurements and response hashes](benchmarks/results/v3/diagnostic-fa4320b/measurements.json) · [Native pilot](https://github.com/lansbe/pixstride/actions/runs/47312912431) · [Full native campaign](https://github.com/lansbe/pixstride/actions/runs/47315387578)

The fixed R31 pilot passed jointly on 6 of 8 cases across AMD64 and ARM64. Six reached the CPU threshold and six reached the RAM threshold. All eight passed both latency percentiles, swap, disk reads and disk writes. Replaying the two native shards reproduced the hosted result from 1,152 timed requests. [Native pilot measurements](benchmarks/results/v3/diagnostic-fa4320b/native-pilot)

### Band operations, convolution and JPEG measurements for candidate `13fd1ce`

The package uses fixed-stride band extraction and joining, batches normalized signed-short convolutions, and stores compact signed JPEG coefficient lookups. Across 161 paired ARM64 cases, median CPU per request was 1.03% lower, latency was 1.27% lower and peak RAM was 0.01 MiB higher relative to R31. Both signed routes reproduced R31's encoded bytes on all 10,000 inputs. Of those, 9,961 met the frozen pixel budgets against imgproxy.

In a separate ARM64 repetition against pinned imgproxy, 53 of the 60 former CPU-only failures passed every criterion on both routes. The direct sample retained 4,320 timed responses. R31 passed 47 on the same selection. [Case measurements and response hashes](benchmarks/results/v3/diagnostic-13fd1ce/measurements.json) · [Native pilot](https://github.com/lansbe/pixstride/actions/runs/47319222289) · [Full native campaign](https://github.com/lansbe/pixstride/actions/runs/47324057917)

The fixed R32 pilot passed jointly on 6 of 8 cases across AMD64 and ARM64. Seven reached the CPU threshold and six reached the RAM threshold. All eight passed both latency percentiles, swap, disk reads and disk writes. Replaying the two native shards reproduced the hosted result from 1,152 timed requests. [Native pilot measurements](benchmarks/results/v3/diagnostic-13fd1ce/native-pilot)

### JPEG crop, reduction, PNG and WebP measurements for candidate `656069c`

The package skips JPEG coefficient writes outside the decoded crop, batches vertical reductions and repeated alpha samples, bounds cropped WebP decoding, and accelerates the PNG Sub filter on ARM64. Across 392 paired ARM64 cases, median CPU per request was 1.53% lower, latency was 1.47% lower and peak RAM was 0.09 MiB lower relative to R32. Both signed routes reproduced R32's encoded bytes on all 10,000 inputs. Of those, 9,961 met the frozen pixel budgets against imgproxy.

In a separate ARM64 repetition against pinned imgproxy, 47 of the 60 former CPU-only failures passed every criterion on both routes. The direct sample retained 4,320 timed responses. R32 passed 53 on the same selection. [Case measurements and response hashes](benchmarks/results/v3/diagnostic-656069c/measurements.json) · [Native pilot](https://github.com/lansbe/pixstride/actions/runs/47327767478) · [Full native campaign](https://github.com/lansbe/pixstride/actions/runs/47331233694)

The fixed R33 pilot passed jointly on 6 of 8 cases across AMD64 and ARM64. Seven reached the CPU threshold and seven reached the RAM threshold. All eight passed both latency percentiles, swap, disk reads and disk writes. Replaying the two native shards reproduced the hosted result from 1,152 timed requests. [Native pilot measurements](benchmarks/results/v3/diagnostic-656069c/native-pilot)

### WebP alpha and PNG strip measurements for candidate `85ac6f0`

The package uses a single-byte lossless history for eligible WebP alpha streams, skips PNG reconstruction before an independent row outside the visible crop, and verifies standard zlib checksums on the original filtered bytes in each strip. Across 293 paired ARM64 cases, median CPU per request was 1.59% lower, latency was 1.66% lower and peak RAM was 0.47 MiB lower relative to R33. Both signed routes reproduced R33's encoded bytes on all 10,000 inputs. Of those, 9,961 met the frozen pixel budgets against imgproxy.

In a separate ARM64 repetition against pinned imgproxy, 48 of the 60 former CPU-only failures passed every criterion on both routes. The direct sample retained 4,320 timed responses. R33 passed 47 on the same selection. [Case measurements and response hashes](benchmarks/results/v3/diagnostic-85ac6f0/measurements.json) · [Native pilot](https://github.com/lansbe/pixstride/actions/runs/47335085371) · [Full native campaign](https://github.com/lansbe/pixstride/actions/runs/47338421658)

The fixed R34 pilot passed jointly on 6 of 8 cases across AMD64 and ARM64. Seven reached the CPU threshold and seven reached the RAM threshold. All eight passed both latency percentiles, swap, disk reads and disk writes. Replaying the two native shards reproduced the hosted result from 1,152 timed requests. [Native pilot measurements](benchmarks/results/v3/diagnostic-85ac6f0/native-pilot)

### Sequential JPEG and indexed PNG measurements for candidate `6e82565`

The package decodes short sequential JPEG DC differences in one lookup and reuses bounds on the priorities of unsplit palette clusters. Across 148 paired ARM64 cases, median CPU per request was 0.84% lower, latency was 0.67% lower and peak RAM was 0.03 MiB higher relative to R34. Both signed routes reproduced R33's encoded bytes on all 10,000 inputs. Of those, 9,961 met the frozen pixel budgets against imgproxy.

In a separate ARM64 repetition against pinned imgproxy, 50 of the 60 former CPU-only failures passed every criterion on both routes. The direct sample retained 4,320 timed responses. R34 passed 48 on the same selection. [Case measurements and response hashes](benchmarks/results/v3/diagnostic-6e82565/measurements.json) · [Native pilot](https://github.com/lansbe/pixstride/actions/runs/47338168108) · [Full native campaign](https://github.com/lansbe/pixstride/actions/runs/47340227903)

The fixed R35 pilot passed jointly on 6 of 8 cases across AMD64 and ARM64. Seven reached the CPU threshold and seven reached the RAM threshold. All eight passed both latency percentiles, swap, disk reads and disk writes. Replaying the two native shards reproduced the hosted result from 1,152 timed requests. [Native pilot measurements](benchmarks/results/v3/diagnostic-6e82565/native-pilot)

### Large worker responses and RGB runs for candidate `6fd5488`

The worker can loan immutable response pages until the parent has copied them. Sparse RGB runs use repeated packed colors. Across 139 paired ARM64 cases, median CPU per request was 1.26% lower, latency was 0.68% lower and peak RAM was 0.01 MiB higher relative to R35. Both signed routes reproduced R35's encoded bytes on all 10,000 inputs. Of those, 9,961 met the frozen pixel budgets against imgproxy.

In a separate ARM64 repetition against pinned imgproxy, 48 of the 60 former CPU-only failures passed every criterion on both routes. The direct sample retained 4,320 timed responses. R35 passed 50 on the same selection. R36 had ten peak-RAM failures and two CPU failures. [Case measurements and response hashes](benchmarks/results/v3/diagnostic-6fd5488/measurements.json) · [Native pilot](https://github.com/lansbe/pixstride/actions/runs/47344895814)

The fixed R36 pilot passed jointly on 6 of 8 cases across AMD64 and ARM64. Seven reached the CPU threshold and seven reached the RAM threshold. All eight passed both latency percentiles, swap, disk reads and disk writes. Replaying the two native shards reproduced the hosted result from 1,152 timed requests. [Native pilot measurements](benchmarks/results/v3/diagnostic-6fd5488/native-pilot)

### Resampling, palette search and photographic sharpening in candidate `46e9d0d`

Across 240 paired ARM64 cases, median CPU per request was 2.05% lower, latency was 1.96% lower and peak RAM was 0.05 MiB lower relative to R36. Both signed routes returned the same bytes as R36 on all 10,000 cases. Of these, 9,961 met the imgproxy pixel limits.

Against pinned imgproxy, both routes passed every threshold on 44/60 historical CPU failures in one ARM64 repetition. On a separate selection of 17 cases that failed on the hosted R35 runners, R37 passed 8/17 and R36 passed 8/17 on this machine. [Raw observations and case selections](benchmarks/results/v3/diagnostic-46e9d0d/measurements.json) · [Native V3 campaign](https://github.com/lansbe/pixstride/actions/runs/47354689724)

The fixed R37 pilot passed jointly on 7 of 8 cases across AMD64 and ARM64. All eight met the CPU threshold, both latency percentiles, swap, disk reads and disk writes. Seven met the RAM threshold. Replaying the two native shards reproduced the hosted result from 1,152 timed requests. [Native pilot measurements](benchmarks/results/v3/diagnostic-46e9d0d/native-pilot)

### Lossless WebP color transforms and AMD64 PNG reconstruction in candidate `e12f3ce`

Across 96 paired ARM64 workloads, median CPU per request was 6.58% lower, latency was 6.60% lower and peak RAM was 0.04 MiB lower relative to R37. Across the 68 lossless WebP cases in that sample, median CPU was 12.08% lower. Both signed routes returned the same bytes as R37 on all 10,000 inputs. Of these, 9,961 met the frozen imgproxy pixel limits. Separately, the AMD64 Paeth reconstruction kernel took 84.74% less time at the median across twelve RGB and RGBA sources.

Against pinned imgproxy, one ARM64 repetition passed all thresholds on both routes in 50/60 historical CPU failures. Of 17 cases that failed on the R35 hosted runners, R38 passed 10/17 on this machine, compared with 8/17 for R37. [Measurements and encoded hashes](benchmarks/results/v3/diagnostic-e12f3ce/measurements.json) · [Native V3 campaign](https://github.com/lansbe/pixstride/actions/runs/47358606784)

The fixed R38 pilot passed jointly on 7 of 8 cases across AMD64 and ARM64. All eight met the CPU threshold, both latency percentiles, swap, disk reads and disk writes. Seven met the RAM threshold. Replaying the two native shards reproduced the hosted result from 1,152 timed requests. [Native pilot measurements](benchmarks/results/v3/diagnostic-e12f3ce/native-pilot)

### Alpha sharpening, AMD64 WebP resizing and BMP conversion in candidate `8c46b04`

Across 167 paired ARM64 workloads, median CPU per request was 0.03% higher, latency was 0.15% lower and peak RAM was 0.00 MiB lower relative to R38. Both signed modes produced identical files to R38 on all 10,000 inputs. Of those, 9,961 met the frozen imgproxy pixel limits. On a separate AMD64 runner the WebP resampler reduced median CPU per request by 4.65% across 38 signed inputs.

Against pinned imgproxy, one ARM64 repetition passed all thresholds on both routes for 51/60 historical CPU failures. R39 passed 9/17 recent R35 failures in this check, compared with 10/17 on R38. [Measurements and encoded hashes](benchmarks/results/v3/diagnostic-8c46b04/measurements.json) · [Native V3 campaign](https://github.com/lansbe/pixstride/actions/runs/47363477401)

The R39 native pilot passed all criteria on 7/8 cases. The two native shards reproduced the hosted result from 1,152 timed requests. Counts by metric were CPU 7/8, peak RAM 8/8, HTTP p50 8/8, HTTP p95 8/8, peak swap 8/8, disk reads 8/8, disk writes 8/8. [Raw pilot measurements and replay](benchmarks/results/v3/diagnostic-8c46b04/native-pilot)

On AMD64, the 81-case R38–R39 comparison covered both signed modes. Median CPU per request fell 0.19% across 162 pairs. The 84 pairs selected from earlier CPU failures improved 0.08% at the median. All paired responses matched byte for byte. [Signed AMD64 timings and image identities](benchmarks/results/v3/diagnostic-8c46b04/paired-amd64)

### AVIF color conversion and lossless WebP histograms in candidate `a54f566`

AMD64 used 10.68% less median CPU across 59 signed AVIF-source requests and 4.74% less across 68 lossless WebP requests in matched-library comparisons. All responses matched byte for byte. The ARM64 WebP comparison used 5.84% less median CPU on the same 68 workloads.

Both packaged ARM64 routes reproduced R39 output on all 10,000 cases. Of those, 9,961 met the frozen pixel budgets against imgproxy. In one ARM64 repetition against imgproxy, 45/60 historical CPU misses and 11/17 recent losses met every threshold on both routes. The native campaign measures both architectures and three repetitions. [Measurements and hashes](benchmarks/results/v3/diagnostic-a54f566/measurements.json) · [Native V3 campaign](https://github.com/lansbe/pixstride/actions/runs/47370089175)

The R40 native pilot passed all criteria on 8/8 cases. The two native shards reproduced the hosted result from 1,152 timed requests. Counts by metric were CPU 8/8, peak RAM 8/8, HTTP p50 8/8, HTTP p95 8/8, peak swap 8/8, disk reads 8/8, disk writes 8/8. [Raw pilot measurements and replay](benchmarks/results/v3/diagnostic-a54f566/native-pilot)

On AMD64, paired CPU profiles covered 26 workloads selected from earlier failures. The native Pixstride route used 5–17% more CPU than imgproxy on the four JPEG crops, and 16–39% more on the three TIFF crops. [Per-request CPU times, profiles and image identities](benchmarks/results/v3/diagnostic-a54f566/amd64-profiles)

One ARM64 repetition against imgproxy on both signed routes passed jointly in 14 of 33 earlier R38 failures and 7 of 12 sampled R38 wins. These 45 selected cases account for 3,240 timed requests. [Selection and per-case results](benchmarks/results/v3/diagnostic-a54f566/r38-retest)

### Local raster transfers and sharpening in candidate `6f5a023`

Both signed ARM64 routes reproduced R40 output on all 10,000 inputs. Of these, 9,961 met the frozen decoded-pixel budgets against imgproxy. In the isolated transfer comparison, 11 transformations of the 4,004 × 3,003 TIFF used 23.36 MiB less peak RAM and 6.36% less CPU at the median. On AMD64 the cached default sharpening curve reduced median CPU by 0.56% across 88 paired requests.

In one ARM64 repetition against pinned imgproxy, 52/60 sampled historical CPU failures and 9/17 sampled R35 failures passed all seven criteria on both routes. The corresponding R38 retest passed 17/33 sampled failures and 5/12 controls. [Measurements, samples and hashes](benchmarks/results/v3/diagnostic-6f5a023/measurements.json) · [Native V3 campaign](https://github.com/lansbe/pixstride/actions/runs/47381572783)

### JPEG crops, bicubic enlargement and convolution in candidate c1fcea6

Both signed ARM64 routes reproduced the preceding candidate’s bytes in 10,000 cases. Of these, 9,961 met the frozen pixel tolerances against imgproxy. In the isolated convolution comparison, median CPU per request fell 2.13% on ARM64 and 2.30% on AMD64 across the same 88 workloads. The bicubic change saved 16–17% CPU on the profiled BMP transformation and 42–55% on two rotated enlargements across the two architectures.

One fresh ARM64 repetition against pinned imgproxy tested 70 cases selected from the R40 native campaign. Of 52 witnessed failures, R40 passed 22 locally and R42 passed 28. Of 18 passing controls, R40 passed 16 locally and R42 passed 15. Full qualification uses the twelve native comparisons per case. [Measurements and raw samples](benchmarks/results/v3/diagnostic-c1fcea6/measurements.json) · [Native campaign](https://github.com/lansbe/pixstride/actions/runs/47386313876)

## Historical resource qualification in protocol 3.1

Each of the 10,000 cases gets one vote. Pixstride must return a valid image within the frozen pixel budgets in all 12 comparisons (two architectures, two routing modes, three repetitions). The target is more than 90%, or at least 9,001 cases, **for every metric and for the same cases across all metrics**.

| Metric | Required result in every comparison |
| --- | --- |
| CPU time per request, peak cgroup RAM, peak swap, disk bytes read, disk bytes written | At least 25% lower, with a strict improvement even when the reference is zero |
| End-to-end HTTP p50 and p95 | Both strictly faster |

The report also counts strict wins and improvements of at least 25% for each metric, plus cases meeting each margin simultaneously. It shows regressions, equality, unavailable counters and invalid cases over the whole cohort. A reference value of zero precludes a strict win. Encoded HTTP response bytes are reported separately.

Both services get two CPUs, 1 GiB of RAM and a 1 GiB swap allowance on a Linux host with swap enabled. Peak swap comes from the fresh service cgroup's lifetime `memory.swap.peak`. Disk reads and writes are the changes in `io.stat` block-device bytes from just before the first timed batch through the final batch, after warmup. Cache hits can yield zero physical reads. HTTP responses go to the client and the service root filesystem is read-only. The collector retains the before/after per-device counters, omits ambiguous stacked-device accounting and distinguishes an unavailable counter from a measured zero. [Linux cgroup v2](https://docs.kernel.org/admin-guide/cgroup-v2.html) · [Docker swap limits](https://docs.docker.com/engine/containers/resource_constraints/#--memory-swap-details)

### Complete resource campaign

Unreleased Pixstride `666f80b` won all seven metrics in **0 of 10,000 cases** against imgproxy 4.0.25. The 600 native shards retained 4,320,000 timed responses. For every workload, imgproxy recorded zero peak swap, zero disk reads and zero disk writes in at least one required comparison. The upper bound for strict joint wins on these reference observations is therefore zero. Both services used a warm OS source cache and sent their encoded outputs over HTTP.

| Metric | Strict wins | ≥25% lower | Ties | Regressed | Missing counter | Outside pixel budget |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Peak RAM | 9,640 (96.40%) | 8,389 (83.89%) | 0 | 272 | 0 | 88 |
| CPU/request | 8,367 (83.67%) | 2,100 (21.00%) | 0 | 1,545 | 0 | 88 |
| HTTP p50 | 7,851 (78.51%) | 1,151 (11.51%) | 0 | 2,061 | 0 | 88 |
| HTTP p95 | 7,569 (75.69%) | 1,020 (10.20%) | 0 | 2,343 | 0 | 88 |
| Peak swap | 0 | 0 | 9,912 | 0 | 0 | 88 |
| Disk reads | 0 | 0 | 9,902 | 0 | 10 | 88 |
| Disk writes | 0 | 0 | 9,902 | 0 | 10 | 88 |
| Encoded response bytes (descriptive) | 2,944 (29.44%) | 211 (2.11%) | 3,720 | 3,248 | 0 | 88 |

Each row uses all 10,000 workloads. The ≥25% column is a subset of strict wins. A regression means Pixstride used more of that resource, or took longer, in at least one comparison. All HTTP requests completed successfully within their case deadlines. The 88 quality exclusions exceeded at least one decoded-pixel tolerance. In ten otherwise valid cases the paired block I/O counters were unavailable in at least one trial. All 600 shards passed validation across three workflow attempts. [Raw measurements, native image pins, fixture manifest and full summary](benchmarks/results/v3/resource-candidate-666f80b) · [Collection run](https://github.com/lansbe/pixstride/actions/runs/46522241638)

To replay this campaign, set `archive=benchmarks/results/v3/resource-candidate-666f80b` in the command under **Running the benchmark** and include `--versions "$archive/versions.json" --candidate-revision 666f80bfe63e71176431dc80c006628d635491e1`.

### Native resource pilot

The eight fixed workloads produced 1,152 timed responses on AMD64 and ARM64 at candidate `0456cd0`. All eight had usable counters and matched the pixel budgets. Both engines used zero swap, read zero disk bytes and wrote zero disk bytes in every comparison. Peak RAM was strictly lower in eight cases and at least 25% lower in six. CPU, p50 and p95 were strictly lower in seven cases each. Joint wins were 0/8. [Raw pilot, image pins and summary](benchmarks/results/v3/resource-pilot-0456cd0) · [Native pilot run](https://github.com/lansbe/pixstride/actions/runs/46521821059)

## Historical qualification in protocol 3.0

One case wins if all the following hold on **both AMD64 and ARM64**, in **both default and forced-native Pixstride**, in **each of three independent runs** against the corresponding imgproxy observation.

| Comparison | Required result for Pixstride |
| --- | --- |
| Output | HTTP 200, expected MIME, format, dimensions and static frame count, with decoded color and alpha inside the case's fixed error limits |
| Peak memory | At most 75% of imgproxy's peak cgroup bytes |
| CPU per request | Strictly lower |
| HTTP latency | Both p50 and p95 strictly lower |

Each case casts one vote. The target is **at least 9,001 of 10,000**. A tie in latency or CPU, an error from either service, an exceeded pixel budget or a missing successful measurement earns no win. A missing shard prevents a complete score. A 25% memory reduction is measured per case against the reference; averaging savings across unrelated cases would give a different answer. Encoded output bytes and the stronger 25%-lower latency and CPU comparison are reported separately.

## Historical 10,000-case measurements (3.0)

Protocol 3.0 disabled swap for both containers and recorded no disk counters. These results describe the original four metrics. Each campaign covers all 600 native shards. Architecture columns require both routing modes and three repetitions. A joint win also requires the same workload to pass on the other architecture.

| Pixstride build versus imgproxy 4.0.25 | AMD64 wins | ARM64 wins | Joint wins | Joint win rate |
| --- | ---: | ---: | ---: | ---: |
| Published 0.8.0 | 3,855 | 6,121 | **3,529** | **35.29%** |
| Candidate `4bcba68` | 7,189 | 7,409 | **6,710** | **67.10%** |

A replay of all 1,200 archived shards gives these per-metric counts. All 10,000 workloads stay in each denominator. Each win requires valid pixels and improvement in all 12 comparisons.

| Metric | Published strict wins | Published ≥25% lower | Candidate strict wins | Candidate ≥25% lower |
| --- | ---: | ---: | ---: | ---: |
| CPU/request | 7,120 | 1,668 | 8,368 | 2,148 |
| HTTP p50 | 6,669 | 867 | 7,870 | 1,177 |
| HTTP p95 | 6,363 | 737 | 7,610 | 1,037 |
| Peak RAM | 8,866 | 4,561 | 9,609 | 8,344 |
| Encoded response bytes (descriptive) | 2,995 | 210 | 2,931 | 211 |

Container distribution size is a per-build measurement. Summing the compressed layer sizes in the archived native OCI platform manifests gives 155,028,490 bytes for published Pixstride versus 97,850,267 for imgproxy on AMD64, and 152,569,769 versus 94,417,873 on ARM64. Per-request disk traffic is measured separately in protocol 3.1. [Published image manifests in the raw shards](benchmarks/results/v3/published-0.8.0)

The candidate gained 3,408 joint wins on workloads that 0.8.0 lost. It lost 227 workloads that 0.8.0 won. The target is 9,001. Runner timing variation can affect individual wins across campaigns. [Individual gains, losses and independent comparison](benchmarks/results/v3/candidate-4bcba68/comparison.json.gz)

| Default routing, Linux | Quality-valid cases | CPU ms/request, Pixstride / imgproxy | HTTP p50 ms, Pixstride / imgproxy | HTTP p95 ms, Pixstride / imgproxy | Peak MiB, Pixstride / imgproxy |
| --- | ---: | ---: | ---: | ---: | ---: |
| Published 0.8.0, amd64 | 9,709 | 6.67 / 7.94 | 6.77 / 7.58 | 7.71 / 8.79 | 16 / 21.9 |
| Published 0.8.0, arm64 | 9,709 | 7.98 / 8.35 | 8.27 / 8.37 | 8.82 / 9.04 | 15.6 / 23 |
| Candidate `4bcba68`, amd64 | 9,890 | 6.22 / 8.03 | 6.3 / 7.68 | 7.14 / 8.95 | 14.3 / 21.9 |
| Candidate `4bcba68`, arm64 | 9,890 | 7.22 / 8.28 | 7.56 / 8.36 | 8.08 / 8.97 | 13.9 / 23 |

Values are medians across eligible cases. Each case contributes its median across three repetitions. The eligible set requires valid responses and decoded pixels in every repetition and includes performance losses. Each paired comparison uses the imgproxy instance from that same run. The archive also reports resource ratios, p90 across cases, and forced-native measurements.

| Source scale | Workloads | Joint wins, 0.8.0 | Joint wins, candidate |
| --- | ---: | ---: | ---: |
| Boundary cases | 16 | 7 | 10 |
| 1 | 1,664 | 569 | 1,473 |
| 2 | 1,664 | 678 | 1,490 |
| 3 | 1,664 | 740 | 1,424 |
| 4 | 1,664 | 803 | 1,308 |
| 5 | 1,664 | 383 | 571 |
| 6 | 1,664 | 349 | 434 |

Larger scale numbers select larger sources within an input representation. Each scale includes the same transform families. Boundary cases have a separate set of extreme geometries.

| Distinct workloads that missed a condition | 0.8.0 | Candidate |
| --- | ---: | ---: |
| Pixel agreement | 291 | 110 |
| Peak memory | 5,373 | 1,574 |
| CPU/request | 2,701 | 1,579 |
| HTTP p50 | 3,172 | 2,082 |
| HTTP p95 | 3,493 | 2,346 |

Loss counts can overlap. Every engine returned valid HTTP responses within the deadlines in both campaigns. Among cases within the pixel budgets, 8,344 candidate workloads met the peak-memory threshold in every trial, up from 4,561 for 0.8.0. Of those 8,344 workloads, 1,633 missed at least one latency threshold.

Published 0.8.0 retained 4,320,000 timed responses. In 431 workloads all four performance metrics were at least 25% below imgproxy. Considering encoded file size separately, 210 of the 9,709 workloads with valid pixels in every trial produced files at least 25% smaller in every comparison. [Raw shards, manifest, image pins and summary](benchmarks/results/v3/published-0.8.0) · [Collection run](https://github.com/lansbe/pixstride/actions/runs/46350591151)

Candidate `4bcba68` retained 4,320,000 timed responses. In 783 workloads all four performance metrics were at least 25% below imgproxy. Considering encoded file size separately, 211 of the 9,890 workloads with valid pixels in every trial produced files at least 25% smaller in every comparison. [Raw shards, manifest, image pins and summary](benchmarks/results/v3/candidate-4bcba68) · [Collection run](https://github.com/lansbe/pixstride/actions/runs/46366877154)

## Published-image pilot

Pixstride 0.8.0 met the measured thresholds for **4 of 8 pilot cases** on both architectures and in both modes. AMD64 passed 4 of 8 and ARM64 passed 6 of 8. All eight produced valid outputs within the pixel budgets. Four missed the memory threshold, including two that also missed CPU and latency thresholds. The pilot measured one repetition and retained 1,152 timed responses. The separate AMD64 correctness check decoded all 10,000 imgproxy responses and confirmed the expected dimensions, format, MIME type and single-frame output for every case. Qualification requires timing all 10,000 cases in three repetitions. [Pilot run and raw artifacts](https://github.com/lansbe/pixstride/actions/runs/46349616851)

The repository retains both pilot shards, the reference checks, the Linux fixture manifest and the original summary in `benchmarks/results/v3/pilot-0.8.0/`. Recompute that historical pilot using harness commit `9e7eb14d4d6a094ca467541bf977db0ca83b7ecb`. The current reporter also reports CPU in milliseconds per request, latency in milliseconds and peak memory in MiB for each architecture and mode. It gives every case the same weight and reports the number of complete, quality-checked pairs behind each comparison.

## Intermediate runtime measurements

The first unreleased candidate, `177785a`, had **1,068 distinct confirmed losses** among 3,100 observed workloads. Even if every other workload passed, it could win at most **8,932 of 10,000**. Collection stopped after 87 completed AMD64 shards to free runners for the subsequent candidate. Those shards retained 626,400 timed responses. A final percentage requires all 600 shards. The archive gives one failing observation for each eliminated case, the original raw shards, their SHA-256 digests, the image pins and the input manifest. [Upper bound and loss witnesses](benchmarks/results/v3/interim-177785a/upper-bound.json) · [Collection run](https://github.com/lansbe/pixstride/actions/runs/46353008145)

Two subsequent diagnostic runs measured the same 200 cases in both Pixstride modes on both native architectures for one repetition. After the GIF, grayscale16 PNG and WebP changes, 147 of 200 cases met all four performance thresholds and their pixel budgets, up from 134. AMD64 moved from 148 to 162 joint passes and ARM64 from 141 to 152. On each architecture and mode, 196 of 200 met the pixel budgets in both runs. In the grayscale16 subset six more cases passed out of eight, and both eligible oriented WebPs became joint wins. Five net gains occurred outside the targeted cases. [First diagnostic](https://github.com/lansbe/pixstride/actions/runs/46355558457) · [Second diagnostic](https://github.com/lansbe/pixstride/actions/runs/46362720665)

The repository retains all four raw shards and independently built image pins for each diagnostic. Both used the same fixture manifest as the released-image pilot. [First diagnostic archive](benchmarks/results/v3/diagnostic-6c7ece4) · [Second diagnostic archive](benchmarks/results/v3/diagnostic-b497571)

The full candidate campaign includes the additional source-crop rounding correction. [Full candidate run for `4bcba68`](https://github.com/lansbe/pixstride/actions/runs/46366877154)

## Follow-up on JPEG crop agreement

The 10,000-case candidate uses commit `4bcba68`. Its 156×117 JPEG cropped to 34×21 BMP exceeded the allowed mean pixel error (2.806 versus a limit of 2). A subsequent change, `55873a0`, applies eligible JPEG shrink-on-load before mapping the original crop into the decoder's coordinate system. That image now matches imgproxy's visible pixels exactly.

A focused macOS ARM64 check compared all 288 explicit JPEG crop cases against output from the pinned Linux ARM64 imgproxy image. Exact visible matches rose from 206 to 254, and cases outside their pixel budgets fell from 31 to 9. The 240 unaffected files were byte-identical across the two Pixstride builds. The nine remaining misses use EXIF-oriented JPEGs. The focused check covers decoded agreement and selected local timings. [All 288 comparisons, response hashes and local measurements](benchmarks/results/v3/jpeg-crop-55873a0/verification.json.gz) · [JPEG correction](https://github.com/lansbe/pixstride/pull/57)

## Coverage

The suite combines source representations, geometry, encoder settings and transform chains. Boundary cases include single-pixel outputs, thin panoramas, odd dimensions and compressed sources up to the 50-million-pixel admission limit. The static output contract also exercises decoding of selected higher-precision and multi-frame inputs. Inspect any workload's source, transformation, expected dimensions and quality limits in the generated catalog. The scope is local-source sequential HTTP image processing. Remote acquisition, concurrent throughput, animation playback, cold-start latency and perceived visual quality require different measurements.

The matrix crosses 16 input representations, six source scales, 26 operation families and four variants, giving 9,984 requests. The other 16 test specific limits. Of the 10,000 cases, 2,395 have inputs of at least four megapixels and 939 have inputs of at least ten megapixels. Outputs include 20 QHD and 21 4K requests. The corpus covers EXIF orientation, 16-bit grayscale, a two-frame GIF, alpha, photographic content, high-entropy textures and SVG curves. JPEG, WebP and AVIF quality sweeps include 1 and 100. Output dimensions and codecs are fixed before either image service runs.

The quality-100 WebP cases exercise a difference between the engines. Pixstride 0.8.0 enables lossless WebP at this setting. imgproxy 4.0.25 passes quality 100 to libvips in its default lossy mode. The same URL can therefore produce different pixels, file sizes and encoding times. These cases keep their original pixel budgets and count toward the same 10,000-case total. [Pixstride WebP options](https://github.com/lansbe/pixstride/blob/v0.8.0/src/processing/native/encode.rs#L113-L126) · [imgproxy WebP options](https://github.com/imgproxy/imgproxy/blob/v4.0.25/vips/vips.c#L1300-L1308)

## Collection

Run `python3 scripts/benchmark_v3_catalog.py --expand` to list all 10,000 ranked requests and their expected outputs. The workflow also uploads that list as `v3-catalog`. The pilot checks all 10,000 reference requests on one warm imgproxy server and retains any contract failures in `v3-reference-contracts`. Only the separate native workers collect performance evidence.

Each shard runs on a native Linux VM. Each of the three engines starts in a fresh container for each case with the same two service CPUs, 1 GiB memory ceiling and PID limit. The client uses separate CPUs. The collector checks the first output independently and checks the response hash during timed requests. After two warmups, six balanced batches of four requests provide 24 latency samples per engine and case. The three repetitions stay separate so a noisy or losing run is visible.

Peak memory is the container's lifetime cgroup peak, including worker descendants, startup, file cache and kernel charges. It differs from process RSS or the encoded file size. Wall-clock latency includes the loopback HTTP request and response. The signed requests use local files without an application result cache. Shared runner hardware can vary across repetitions.

## Running the benchmark

Start the **Benchmark V3 (10,000 cases)** workflow in the Actions tab. Select `pilot` to time the fixed smoke set on both architectures, `preflight` to decode all 10,000 cases without scoring speed, or `measure` for the full performance campaign. On a commit that introduces the workflow, pushing an explicit `benchmark-v3-pilot-*` or `benchmark-v3-measure-*` Git tag starts the corresponding profile. Ordinary pushes and pull requests do not start a timing campaign. [Workflow](.github/workflows/benchmark-v3.yml)

To evaluate a runtime change before release, select **Build and measure the unreleased source at this commit**, or push a `benchmark-v3-candidate-pilot-*` or `benchmark-v3-candidate-measure-*` tag. Two native builders bind their image IDs to the same source revision, Dockerfile and Cargo.lock. Workers keep the published campaign’s imgproxy image, input bytes and thresholds. The report records the unreleased commit and scores it in `candidate_qualified`. To replay it, download `v3-candidate-pins` and pass `--versions candidate-pins.json --candidate-revision COMMIT_SHA` alongside the raw reports.

The full run uses 600 independent VM jobs: 100 shards on two architectures, three repetitions each. All successful trials together produce 4,320,000 timed HTTP responses. The workflow generates the image corpus once and distributes it to every runner. It retains compressed raw reports, including failed trials, and writes a JSON and Markdown summary. A pilot can validate the setup and identify bottlenecks. Its small, deliberately chosen sample cannot establish a 10,000-case win rate.

To inspect a finished measurement locally, download its raw artifacts into an empty directory and recompute the report from the same harness commit:

```sh
gh run download RUN_ID --repo lansbe/pixstride --pattern 'v3-raw-*' --dir /tmp/pixstride-v3-raw
python3 scripts/benchmark_v3_report.py \
  --reports /tmp/pixstride-v3-raw/v3-raw-*/report.json.gz \
  --output /tmp/pixstride-v3-result.json --markdown /tmp/pixstride-v3-result.md
```

The committed measurement archives can also be replayed from a checkout. For the published release, run the following command.

```sh
archive=benchmarks/results/v3/published-0.8.0
python3 scripts/benchmark_v3_report.py \
  --reports "$archive"/v3-raw-*.json.gz --fixtures-manifest "$archive/manifest.json" \
  --output /tmp/pixstride-v3-published.json --markdown /tmp/pixstride-v3-published.md
```

For the unreleased measurement, select `benchmarks/results/v3/candidate-4bcba68` and add `--versions "$archive/versions.json" --candidate-revision 4bcba68433a449212357c4bd0f7e79262993cb99` to the same command. Each archive's `summary.json.gz` includes the hashes of the uncompressed raw shards.

Use `--pilot` when replaying pilot reports. Keep the complete set of raw artifacts together with the harness commit, catalog hash, fixture manifest and OCI pins when sharing a score. [Earlier 1,000-case measurements](BENCHMARKS_V2.md)
