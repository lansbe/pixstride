# Benchmark V4

V4 is a catalog of 25,000 signed HTTP image requests for comparing Pixstride with open-source imgproxy 4.0.26. Each request can be served by both with the same URL. V4 adds to [V3](BENCHMARKS_V3.md) and replaces nothing: the V3 catalog, fixtures, scripts, thresholds and results are unchanged.

## Status: preflight and pilot passed, no campaign measured

The 25,000 workloads have not been measured, and this document claims no result. A pilot of 12 workloads has run; it checks the machinery and qualifies nothing.

What exists:

- **Catalog, fixture recipes and validator.** `scripts/benchmark_v4_catalog.py`, `scripts/benchmark_v4_fixtures.py`, `scripts/benchmark_v4_check.py` and the lock `benchmarks/cases-v4.json`.
- **Pins.** `benchmarks/versions-v4.json` pins imgproxy 4.0.26 and Pixstride 0.9.0 by image digest, Pillow 13.0.0, the catalog lock and the corpus checksum.
- **Collector.** `scripts/benchmark_v4.py` runs the V3 protocol 3.2 collector on the V4 catalog. `scripts/benchmark_v4_binding.py` executes private copies of the V3 modules with the V4 catalog, pins and MIME tables, GIF and TIFF included. No V3 or V2 file is changed. `scripts/benchmark_v4_candidate.py` binds an unreleased build to the same pins.
- **Reference preflight.** `scripts/benchmark_v4_reference.py` sends requests to warm servers, untimed, and lists every refused or mismatching workload.
- **Host preparation.** `scripts/benchmark_v4_host.py` binds the runner's own processes to the client processors before a timed shard. See [Host preparation](#host-preparation).
- **Report.** `scripts/benchmark_v4_report.py` scores the three rules of [Qualification](#qualification).
- **Workflow.** `.github/workflows/benchmark-v4.yml`, planned by `scripts/benchmark_v4_plan.py`. See [Run](#run).

What has run on GitHub Actions, on 6 December 2026:

- **Corpus.** All 418 fixtures were generated at full size on `ubuntu-24.04`, in two runs, with the same checksum: `cd023db2c7c5c9606dc102cdc8e76ce43e931f47c0412b35e704b4cfbc6a3f89`. It is pinned.
- **First reference preflight** (run 47610553352). All 25,000 requests of the first catalog went, untimed, to imgproxy 4.0.26 and to both modes of an unreleased Pixstride build (commit `60cf205`), on both architectures. Each architecture gave the same verdicts. 24,857 workloads were served by all three with the declared content type and size. 143 were refused by one side:
  - **imgproxy, 54.** A gray PNG with alpha asked as BMP, without a background or a filter, gets HTTP 500. Pixstride serves these. The catalog now asks them as TIFF, which has the same pixel class and budget. The 22 requests of that kind that set a background or a filter are served by imgproxy and still ask for BMP.
  - **Pixstride, 87.** Trim on a source with alpha, or on an SVG, ended the worker (HTTP 422). This was a defect of the build, corrected in the source since.
  - **Pixstride, 2.** The 685×548 SVG stretched to 5120×2880 and to 6016×3384 is refused by Pixstride's resize admission (HTTP 422); imgproxy serves both. The catalog now fills these two sizes instead. See [Not generated, not covered, and assumptions](#not-generated-not-covered-and-assumptions).
- **Second reference preflight** (run 47616502723), on the corrected catalog and a later unreleased build (commit `3c42f70`). All 25,000 requests were served on both architectures by imgproxy 4.0.26 and by both Pixstride modes, with the declared content type and size. The list of workloads to correct is empty.

- **Pilot** (run 47619273961), on an unreleased build (commit `434d3c7`). One repetition of 12 workloads, timed in containers on both architectures: 1,728 retained requests, scored by the V4 report. Every workload was served within its deadline with pixels inside its budget. 11 of the 12 were strict wins and 10 passed the protocol 3.2 margins. The strict loss is a CMYK JPEG resized to 512×384 as AVIF at quality 1 (`v4-s4-jpeg-cmyk-avif-quality-2`): Pixstride used about twice the CPU and latency of imgproxy on both architectures (231 ms against 108 ms on amd64, 174 ms against 87 ms on arm64). The other protocol loss is an SVG extended to an aspect ratio (`v4-s3-svg-text-extend-aspect-1`): on arm64 its CPU was about a quarter lower than imgproxy's and the report scored it short of the 25% margin. Twelve workloads say nothing about the other 24,988.
- **Second pilot** (run 47644750804), on a later unreleased build (commit `51b6562`). The same 12 workloads, one repetition, 1,728 retained requests. Every workload was served within its deadline with pixels inside its budget. All 12 were strict wins and 11 passed the protocol 3.2 margins. The protocol loss is the same CMYK JPEG as AVIF at quality 1: its CPU was lower than imgproxy's on both architectures in both modes, by 7% in the closest comparison (amd64, default routing), which is short of the 25% margin. This pilot was scored before the report had the repeated-win rule.

What has not run:

- **Pixstride 0.9.0.** The preflights and the pilot used unreleased builds. No V4 request has been sent to the released image, which has the trim defect: it would refuse those 87 requests.
- **Measure mode.** No campaign of the 25,000 workloads has been timed.

## How V4 differs from V3

| | V3 | V4 |
|---|---|---|
| Workloads | 10,000 in 100 shards | 25,000 in 250 shards of 100 |
| Fixtures | 112 | 418, all new files |
| Source kinds | 16 in the matrix | 48 in the matrix, 24 boundary kinds |
| Matrix units (pixels per aspect unit) | 39, 63, 97, 151, 601, 1001 | 23, 59, 137, 347, 757 (primes) |
| Operation families | 26 | 50 in the matrix, 35 boundary families |
| Output containers | JPEG, PNG, WebP, BMP, AVIF | the same, plus GIF and TIFF |
| Processing options | 14 | 28, under all 56 names the Pixstride parser accepts for them |
| Boundary workloads | 16 | 1,000 |
| Runner's own processes | on any processor, the two measured ones included | bound to the client processors before each timed shard |
| Rules reported | protocol 3.2 margins | protocol 3.2 margins, strict wins, repeated wins |

Measured by `scripts/benchmark_v4_check.py` against the expanded V3 catalog:

- No V4 request (source, options, format) exists in V3, and no identifier or fixture file name is shared with V3 or V2.
- No V4 fixture has the dimensions of a V3 fixture of the same kind or container. One bare size, 1×1, occurs in both: V3 has a 1×1 PNG, V4 has 1×1 JPEG, WebP, GIF, BMP and TIFF.
- Three options strings occur in both catalogs, in 666 V4 workloads: the empty string (346), `fl:1:0` (160) and `fl:0:1` (160). The empty string is the only way to request a pure conversion. A flip has three possible values in all. Every other V4 options string is absent from V3, also after alias normalization and after parsing both to a request state.
- Free option values are disjoint from V3's (blur and sharpen strength, pixel size, colours, pixel ratios, zoom factors, paddings, focus points, crop fractions, gravity offsets, trim thresholds). The exception is quality 1 and 100, the two ends of the range.

## Coverage

24,000 matrix workloads: 48 source kinds × 5 scales × 50 families × 2 variants. 1,000 boundary workloads: 300 tiny, 360 block-boundary, 200 extreme-aspect, 60 pixel-limit and 80 large-output.

**Source kinds** (240 matrix fixtures, 500 workloads per kind, 510 for the eight that also feed large outputs):

| Container | Kinds |
|---|---|
| JPEG (15) | 4:4:4, 4:2:2, 4:2:0, progressive, grayscale, CMYK, embedded ICC profile (Adobe RGB primaries), restart markers, EXIF orientations 2 to 8 |
| PNG (9) | RGB8, RGBA8, RGB16, gray8, gray+alpha8, gray16, indexed, indexed with tRNS, Adam7 interlaced |
| WebP (5) | lossy, lossy with alpha, lossless, lossless with alpha, animated (3 frames) |
| AVIF (4) | 4:2:0, 4:4:4, alpha, grayscale 4:0:0 |
| GIF (3) | static, animated (3 frames), transparent |
| TIFF (4) | uncompressed, deflate, LZW, tiled |
| BMP (2) | 24-bit, 32-bit |
| SVG (6) | geometry, strokes, gradients, text, transforms, opacity groups |

Matrix sources range from 23×23 to 3785×3028 pixels (529 to 11,460,980). Every edge is one to five times a prime unit, so no matrix edge is a multiple of eight.

**Boundary fixtures** (178): 60 tiny sources of 1 to 16 pixels in six containers; 72 sources one pixel either side of the 8, 16, 24, 48, 64, 128, 192, 512 and 1024 pixel edges in JPEG, WebP, AVIF and PNG; 40 strips from 256:1 up to 99991×1 (30 of them at 1000:1 or more); 6 large sources, three of them between 49.98 and 49.99 megapixels under the 50-megapixel admission limit.

**Families** (480 workloads each in the matrix): identity, fit-down, fit-enlarge, single-dimension, force-down, force-up, fill-cardinal, fill-offset, fill-focus, fill-smart, fill-down, auto, min-width, min-height, dpr-force, dpr-fill, zoom-uniform, zoom-anisotropic, crop-cardinal, crop-offset, crop-focus, crop-smart, crop-fractional, crop-fill, extend-cardinal, extend-offset, extend-aspect, extend-transparent, padding-uniform, padding-asymmetric, background, rotate-only, flip-only, rotate-flip-resize, rotate-crop, no-autorotate, blur-light, blur-heavy, sharpen, pixelate, effects-stack, trim, jpeg-quality, webp-quality, avif-quality, format-quality, metadata, long-chain-crop, long-chain-canvas, long-chain-dpr.

Across them: all five resizing types; the nine compass gravities, smart gravity and focus points for both resize and crop; pixel and relative offsets; rotations of 90, 180 and 270 degrees; all three flips; 1,407 enlargements beyond the source in both axes; 225 outputs larger than 4K, up to 6016×3384; 2,166 chains of four or more operations, 1,440 of them with eight; 18 quality settings from 1 to 100 for each of JPEG, WebP and AVIF; 495 workloads that must be pixel-exact.

**Workloads by output format and scale** (scale 0 holds the boundary fixtures):

| Scale | JPEG | PNG | WebP | AVIF | BMP | GIF | TIFF | Total |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 0 | 147 | 190 | 93 | 78 | 174 | 62 | 176 | 920 |
| 1 | 692 | 721 | 723 | 711 | 684 | 564 | 705 | 4,800 |
| 2 | 690 | 722 | 721 | 722 | 682 | 564 | 699 | 4,800 |
| 3 | 698 | 727 | 723 | 714 | 685 | 556 | 707 | 4,810 |
| 4 | 737 | 759 | 724 | 663 | 727 | 498 | 732 | 4,840 |
| 5 | 765 | 789 | 681 | 629 | 741 | 466 | 759 | 4,830 |
| Total | 3,729 | 3,908 | 3,665 | 3,517 | 3,693 | 2,710 | 3,778 | 25,000 |

By source container: JPEG 7,710, PNG 4,700, SVG 3,030, WebP 2,690, AVIF 2,120, TIFF 2,090, GIF 1,580, BMP 1,080.

AVIF and GIF outputs stay at or below 400,000 pixels and WebP at or below 1,600,000, as V3 keeps slow encoders small. Eight large-output WebP workloads at 3840×2560 are the exception. GIF outputs are fewer because nine families request specific formats: four lossless only, one alpha-capable only and four lossy only.

**Required cells.** The validator fails if any of these is empty:

| Matrix | Cells |
|---|---:|
| kind × family × scale, exactly two variants each | 12,000 |
| kind × output format × scale (AVIF and GIF: scales 1 to 4) | 1,584 |
| kind × output format | 336 |
| family × output format, within the formats a family may request | 308 |
| source container × output format | 56 |
| the same, for conversions with no option or quality alone | 56 |
| scale × output format | 42 |
| work-unit decile × output format, and × source container | 70 and 80 |

Workloads are ranked by `input_pixels + output_pixels × (pipeline_passes + encoder_weight)`, the V3 formula, with nominal weights of 6 for GIF and 1 for TIFF. Shard *n* takes every 250th workload of that ranking.

## Qualification

Pixel budgets follow the V3 rule: mean absolute error 6 and RMSE 12 for lossy outputs, 4 and 10 for filtered or SVG-derived lossless outputs, 2 and 5 for other lossless outputs, alpha 1 and 3, and zero for exact workloads. V3 never requests GIF or TIFF. V4 gives GIF the lossy budget, because it is palette-quantized, and TIFF the lossless one. Both are assumptions until a pilot confirms them.

Three rules are reported from the same measurements:

- **Strict win.** Pixstride wins a workload when it is better than imgproxy on CPU time, peak RAM, HTTP p50 and HTTP p95 in every paired comparison, with pixels inside the budget. Any tie or loss in one comparison loses the workload.
- **Protocol 3.2 margins.** The [V3 thresholds](BENCHMARKS_V3.md#resource-qualification-in-protocol-32) apply unchanged: CPU time and peak RAM each at least 25% lower, p50 and p95 strictly faster, swap and disk I/O at least 25% lower or zero on both.
- **Repeated win.** Pixels are inside the budget in every paired comparison. On each architecture, in each Pixstride mode, the comparison is a strict win, on all four metrics at once, in more than half of the repetitions: two of three in a campaign. A loss that neither of the other two repetitions of the same architecture and mode repeats is set aside. Two such losses in one architecture and mode lose the workload, on any metrics.

A paired comparison is one architecture, one Pixstride mode (default or forced-native routing) and one repetition: twelve per workload in a campaign, four in a pilot. A workload that passes protocol 3.2 is always a strict win, and a strict win is always a repeated win. In a pilot, which has one repetition, the strict and repeated rules are the same. The report gives the three counts, the loss reasons of each rule, and the rules by output format, scale, category, source container, family and source kind. The workflow asks for the V3 campaign target under protocol 3.2: 95%, which is 23,750 of 25,000 workloads, jointly and on each of the seven metrics. The strict and repeated rules are reported as counts, without a target.

The repeated rule exists because of how p95 is taken. A comparison retains 24 requests for each engine, in six batches of four, and p95 is the second highest of the 24 latencies. One disturbed batch on the runner is enough to move it, whichever engine is being served at that moment. The strict rule counts that as a loss. The repeated rule asks whether the loss comes back when the same workload is measured again on another runner. The strict count stays in the report next to it, and the losses that the repeated rule sets aside are the difference between the two counts.

## Generate and validate

```sh
python3 scripts/benchmark_v4_catalog.py --check    # expand the catalog and compare it with benchmarks/cases-v4.json
python3 scripts/benchmark_v4_check.py              # prove the contract below; exits non-zero on any violation
python3 scripts/benchmark_v4_fixtures.py --output <corpus> --cache <downloads>   # needs Pillow 13.0.0
python3 scripts/benchmark_v4_fixtures.py --output <corpus> --check
```

`benchmark_v4_check.py` also checks `benchmarks/versions-v4.json` and the workflow (see [Validation](#validation)).

The fixture generator downloads nothing new. It reuses the two pinned photos that V3 downloads, with other crops, sizes and encodings, and synthesizes the rest. Generating the corpus decodes and encodes about 600 megapixels, so it is a heavy job.

## Run

`.github/workflows/benchmark-v4.yml` starts from `workflow_dispatch`, with the inputs `mode` and `candidate`, or from a tag. A dispatch needs the workflow file on the default branch. A tag runs the commit it points to. With `candidate`, both native images are built from that commit and used in place of Pixstride 0.9.0.

| Mode | Tags | What runs |
|---|---|---|
| `preflight` | `benchmark-v4-preflight-*`, `benchmark-v4-candidate-preflight-*` | Generates the corpus and prints its SHA-256 in the run summary. Then sends all 25,000 requests, untimed, to imgproxy and to both Pixstride modes on warm servers: 20 jobs, ten groups of 25 shards on each architecture. The artifact `v4-reference-contracts` lists every refused or mismatching workload. The run fails while that list is not empty. |
| `pilot` | `benchmark-v4-pilot-*`, `benchmark-v4-candidate-pilot-*` | The twelve workloads of the lock's `pilot` list, as shard 0, once on each architecture, with the full timed protocol. Never qualifies. |
| `measure` | `benchmark-v4-measure-*`, `benchmark-v4-candidate-measure-*` | 250 shards on 2 architectures, 3 repetitions: 1,500 jobs of 100 workloads, 10,800,000 timed responses when complete. |

One job matrix holds at most 256 jobs, so each architecture and repetition is a job of its own with one entry per shard. The six jobs share their steps through a YAML anchor and run three shards at a time each. Runners, service limits, swap allowance, warmups, batches, engine order and the seven metrics are those of the V3 workflow. One step is added before each timed shard: [Host preparation](#host-preparation).

The order of a first campaign:

1. Run `preflight`. Correct the catalog and repeat until no workload is listed. A catalog change needs `scripts/benchmark_v4_catalog.py --write` and the new `catalog_sha256` in `benchmarks/versions-v4.json`.
2. Pin the corpus checksum that the last preflight printed: add `corpus_sha256` to `benchmarks/versions-v4.json`, or run `scripts/benchmark_v4_plan.py pin` on the `manifest.json` of the artifact `v4-corpus-manifest`. Commit it.
3. Run `pilot`, then `measure`. Both refuse a corpus that differs from the pin. `measure` and every timed run of an unreleased build also refuse a missing pin.

```sh
gh workflow run benchmark-v4.yml -f mode=preflight -f candidate=false
git tag benchmark-v4-preflight-1 && git push origin benchmark-v4-preflight-1    # the same, for a commit off the default branch
```

The scripts also run one at a time on native Linux with Docker, cgroup v2 and Pillow 13.0.0:

```sh
python3 scripts/benchmark_v4_reference.py run --fixtures <corpus> --shards 7 --output shard-7.json.gz    # imgproxy alone, one shard
python3 scripts/benchmark_v4_reference.py run --fixtures <corpus> --shards 0-24 --output group-0.json.gz \
    --engine imgproxy --engine pixstride_default --engine pixstride_native
python3 scripts/benchmark_v4_reference.py merge --reports <files> --output contracts.json --markdown contracts.md
python3 scripts/benchmark_v4.py --fixtures <corpus> --mode pilot --shard-index 0 --output report.json
python3 scripts/benchmark_v4.py --fixtures <corpus> --mode measure --shard-index 17 --repetition 2 --output report.json
python3 scripts/benchmark_v4_report.py --pilot --reports <amd64 report> <arm64 report> --output result.json --markdown result.md
python3 scripts/benchmark_v4_plan.py pin --manifest <corpus>/manifest.json
```

The preflight records, for every response, the HTTP status, the content type and the decoded size next to the declared one. Its verdict is the collector's own response check. `merge` needs every shard of each architecture it is given, or `--allow-partial`. `--case <id>` restricts the preflight or the collector to named workloads. A collector report made that way is marked `partial-shard` and the report script refuses it. On a host without Linux cgroups the preflight still runs, as a contract check only.

### Host preparation

The collector serves the three engines on the first two processors of the runner and sends its requests from the others. On a GitHub-hosted runner nothing else is bound, so the runner's own services also run on the two measured processors.

This was measured on six runners, three of each architecture, that replayed whole V3 shards through the shared collector while a sampler recorded the CPU time of every process ten times a second (run 47659194467). On each runner the agent of the runner service (`provjobd`) used 1.4 to 2.3 seconds of CPU on several threads, in one burst, between 190 and 670 seconds after the collection started. While it runs on the measured processors, an engine that decodes on two threads is left with one processor: its latency rises to its CPU time, and its CPU time does not change. On the one runner where the burst met a two-thread AVIF decode, four Pixstride requests and one imgproxy request took their full CPU time: 131 ms for Pixstride, against a median of 71 ms. The V3 campaign under way at that time (run 47646651122) lost the same workload in two of its three repetitions on amd64, at the same point of the shard.

`scripts/benchmark_v4_host.py` runs as root before the collector of a timed shard. It binds every user-space thread of the host to the client processors, and what those threads start later inherits the binding. Kernel threads are left alone. So is the container runtime: a container inherits the binding of the process that starts it, which then disagrees with the cpuset that gives the container the two measured processors. A first version that also bound the runtime made 14 of 1,344 two-thread Pixstride AVIF requests on arm64 take their full CPU time, without any burst (run 47664177025). The collector is bound with the rest, so the step records the processors in `BENCHMARK_V4_PROCESSORS` and `scripts/benchmark_v4.py` takes them back before it splits them. The step fails if a process refuses the binding.

With the step, on six other runners (run 47667104897), the burst happened on every runner and ran on the client processors. No two-thread AVIF request took its full CPU time: 0 of 2,688 for Pixstride and 0 of 1,224 for imgproxy. The slowest request measured during a burst was within 5% of its workload's median latency on four runners, 11% above it on a fifth and 24% above it on the sixth. The spread of the later requests of a batch was the same as without the step: at the 99th percentile, 0.2 to 0.9 ms above the batch median in both runs.

The step applies to the three engines alike and changes nothing inside a container. It does not remove the other disturbance seen in the V3 campaign: single batches whose CPU time and latency both rise, for any of the three engines, on some runner models far more than on others. The repeated-win rule of [Qualification](#qualification) is the reading that sets those aside.

### Validation

`scripts/benchmark_v4_check.py` reads the catalog, the V3 and V2 catalogs, the Pixstride request parser and `COMPATIBILITY.md`. It checks:

- 25,000 workloads, unique identifiers, ranking, ten equal tiers, 250 shards that partition the catalog, two identical expansions, and the lock.
- The V3 disjointness figures above.
- Every options string against a mirror of `src/network/request/parse.rs` and `extended.rs`. Option names, resizing types, gravities, booleans and formats are read from the Rust source at run time.
- Every option name against the imgproxy open-source option list, the Pro-only list, and the option matrix of `COMPATIBILITY.md`. All 45 open-source options are either used (28) or excluded with a reason (17).
- Every declared response size against a re-implementation of Pixstride's resize plan (`scale.rs`, `geometry.rs`), which follows imgproxy. The same model reproduces the declared size of all 10,000 V3 workloads, which V3 campaigns have confirmed on imgproxy.
- Output limits per format, Pixstride's resize admission budget, a 32,767-pixel bound on vector renders, the pixel budgets, the exact flag, the coverage cells and the feature list.
- `benchmarks/versions-v4.json`: the V3 fields, both images pinned by tag and digest, the catalog lock, and a corpus checksum that is either a SHA-256 or absent.
- The workflow: one collect job for each architecture and repetition on the right runner, all sharing the planned matrix of 250 shards and the same steps; preflight groups that partition the shards; actions pinned to commits; read-only permissions; dispatch and `benchmark-v4-*` tags as the only triggers.

## Not generated, not covered, and assumptions

**Fixture variants Pillow 13.0.0 cannot write.** Three are assembled by the generator instead: 16-bit RGB PNG and Adam7 PNG (scanlines compressed by Pillow's own zlib, chunks written by hand) and tiled TIFF (uncompressed tiles written by hand). Three are absent:

- 10-bit AVIF: the encoder has no bit-depth setting.
- HEIC and JPEG XL sources: no encoder or decoder in Pillow.
- 16-bit RGBA PNG and 16-bit TIFF: not attempted.

**Outputs left out.** HEIC, JPEG XL and ICO: Pillow cannot decode the first two to check them, and ICO is capped at 256 pixels. SVG output is a pass-through.

**Open-source options left out.** Watermark and presets need server configuration that the harness does not set. The five `max_*` security options need `IMGPROXY_ALLOW_SECURITY_OPTIONS`. `max_bytes` runs a server-specific quality search. `skip_processing` and `raw` return the source bytes. `enforce_thumbnail` needs embedded thumbnails. `preserve_hdr` needs a comparison deeper than eight bits. `cachebuster`, `expires`, `filename` and `return_attachment` do not change pixels. `format` is replaced by the `@extension` suffix, as in V3.

**Requests one server refuses.** V4 holds only requests that both servers answer. The preflight found two classes that one of them refuses, and the catalog avoids both:

- imgproxy 4.0.26 answers HTTP 500 to a gray PNG with alpha asked as BMP when the request sets neither a background nor a filter. V4 asks those 54 requests as TIFF.
- Pixstride refuses a resize whose intermediate (source rows × target width) exceeds 16,000,000 pixels. A vector is drawn at one scale before its other axis is resampled, so stretching the 685×548 SVG to 5120×2880 or 6016×3384 resamples a 5120×4096 or 6016×4813 render and is refused with HTTP 422. imgproxy serves both. V4 fills these two sizes from the SVG instead (`rs:fill`), which draws and cuts without resampling. No V4 request measures a vector stretched beyond that limit.

**Animation.** Both servers keep one frame by default, so the animated WebP and GIF sources measure the first frame only.

**Assumptions the preflight must settle.**

- The imgproxy option list was read from the current public documentation, not from the 4.0.26 source.
- The V3 cross-check covers V3's options. Sizes for `fill-down`, `auto`, `min-width`, `min-height`, `extend_aspect_ratio` and `trim` rest on the Pixstride source and the imgproxy documentation alone.
- Trim workloads force the final size, so the response size does not depend on the detected box. The trimmed content can still differ between servers.
- Pixstride's filter, trim and vector-render budgets and both servers' processing timeouts are not modelled.
- Pixel agreement is unknown for CMYK JPEG, the embedded ICC profile, 32-bit BMP alpha, 16-bit sources, GIF quantization and `svg-text`, which uses the generic `sans-serif` family and depends on the fonts in each image.
- The catalog uses integer arithmetic and fixed tables only, with no randomness. The lock is written on macOS; the workflow regenerates the catalog on Linux and compares it with the lock before anything else.
- The corpus is generated once per workflow run on `ubuntu-24.04`. Two runs at full size gave the pinned checksum. A different checksum stops a pilot or a campaign before any measurement.
- Both servers run under the V3 service limits: two CPUs, 1 GiB of memory and the default processing timeouts. Every pixel-limit and large-output workload of the corrected catalog was answered inside them in the untimed preflight. Timed runs have not been tried.
- Time and storage are not estimated: corpus generation, the size of the corpus artifact that every job downloads, and the duration of 1,500 shard jobs.
