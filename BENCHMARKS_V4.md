# Benchmark V4

V4 is a catalog of 25,000 signed HTTP image requests for comparing Pixstride with open-source imgproxy 4.0.26. Each request can be served by both with the same URL. V4 adds to [V3](BENCHMARKS_V3.md) and replaces nothing: the V3 catalog, fixtures, scripts, thresholds and results are unchanged.

## Status: not yet run

No V4 campaign has been collected and this document claims no result. What exists is the catalog, the fixture recipes and a validator. Before a campaign, these are still missing:

- **Corpus.** The fixtures have not been generated at full size. Only the 220 fixtures of at most 1.1 megapixels were written, twice with identical bytes, using a synthetic stand-in for the two upstream photos. The six pixel-limit fixtures and scales 2 to 5 have never been written, so no corpus checksum exists.
- **Reference preflight.** No V4 request has been sent to imgproxy or to Pixstride. Response dimensions come from a model of the resize plan (see [Validation](#validation)). A preflight equivalent to `scripts/benchmark_v3_reference.py` must confirm every request on imgproxy 4.0.26 first. Requests that either server refuses have to be replaced then.
- **Runner and pins.** There is no V4 runner, report or `benchmarks/versions-v4.json`. The V3 collector only knows the MIME types of JPEG, PNG, WebP, BMP and AVIF. `MIMES` and `PIL_FORMATS` in `scripts/benchmark_v4_catalog.py` add GIF and TIFF for a V4 collector.
- **Repository allowlist.** `.gitignore` lists public files one by one. `BENCHMARKS_V4.md` and `benchmarks/cases-v4.json` need their two lines there before they can be committed.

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
| 1 | 692 | 721 | 723 | 711 | 694 | 564 | 695 | 4,800 |
| 2 | 690 | 722 | 721 | 722 | 691 | 564 | 690 | 4,800 |
| 3 | 698 | 727 | 723 | 714 | 694 | 556 | 698 | 4,810 |
| 4 | 737 | 759 | 724 | 663 | 739 | 498 | 720 | 4,840 |
| 5 | 765 | 789 | 681 | 629 | 755 | 466 | 745 | 4,830 |
| Total | 3,729 | 3,908 | 3,665 | 3,517 | 3,747 | 2,710 | 3,724 | 25,000 |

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

Two rules can be reported from the same measurements:

- **Strict win.** Pixstride wins a workload when it is better than imgproxy on CPU time, peak RAM, HTTP p50 and HTTP p95 in every paired comparison, with pixels inside the budget. Any tie or loss in one comparison loses the workload.
- **Protocol 3.2 margins.** The [V3 thresholds](BENCHMARKS_V3.md#resource-qualification-in-protocol-32) apply unchanged: CPU time and peak RAM each at least 25% lower, p50 and p95 strictly faster, swap and disk I/O at least 25% lower or zero on both.

## Generate and validate

```sh
python3 scripts/benchmark_v4_catalog.py --check    # expand the catalog and compare it with benchmarks/cases-v4.json
python3 scripts/benchmark_v4_check.py              # prove the contract below; exits non-zero on any violation
python3 scripts/benchmark_v4_fixtures.py --output <corpus> --cache <downloads>   # needs Pillow 13.0.0
python3 scripts/benchmark_v4_fixtures.py --output <corpus> --check
```

The fixture generator downloads nothing new. It reuses the two pinned photos that V3 downloads, with other crops, sizes and encodings, and synthesizes the rest. Generating the corpus decodes and encodes about 600 megapixels, so it is a heavy job.

### Validation

`scripts/benchmark_v4_check.py` reads the catalog, the V3 and V2 catalogs, the Pixstride request parser and `COMPATIBILITY.md`. It checks:

- 25,000 workloads, unique identifiers, ranking, ten equal tiers, 250 shards that partition the catalog, two identical expansions, and the lock.
- The V3 disjointness figures above.
- Every options string against a mirror of `src/network/request/parse.rs` and `extended.rs`. Option names, resizing types, gravities, booleans and formats are read from the Rust source at run time.
- Every option name against the imgproxy open-source option list, the Pro-only list, and the option matrix of `COMPATIBILITY.md`. All 45 open-source options are either used (28) or excluded with a reason (17).
- Every declared response size against a re-implementation of Pixstride's resize plan (`scale.rs`, `geometry.rs`), which follows imgproxy. The same model reproduces the declared size of all 10,000 V3 workloads, which V3 campaigns have confirmed on imgproxy.
- Output limits per format, Pixstride's resize admission budget, a 32,767-pixel bound on vector renders, the pixel budgets, the exact flag, the coverage cells and the feature list.

## Not generated, not covered, and assumptions

**Fixture variants Pillow 13.0.0 cannot write.** Three are assembled by the generator instead: 16-bit RGB PNG and Adam7 PNG (scanlines compressed by Pillow's own zlib, chunks written by hand) and tiled TIFF (uncompressed tiles written by hand). Three are absent:

- 10-bit AVIF: the encoder has no bit-depth setting.
- HEIC and JPEG XL sources: no encoder or decoder in Pillow.
- 16-bit RGBA PNG and 16-bit TIFF: not attempted.

**Outputs left out.** HEIC, JPEG XL and ICO: Pillow cannot decode the first two to check them, and ICO is capped at 256 pixels. SVG output is a pass-through.

**Open-source options left out.** Watermark and presets need server configuration that the harness does not set. The five `max_*` security options need `IMGPROXY_ALLOW_SECURITY_OPTIONS`. `max_bytes` runs a server-specific quality search. `skip_processing` and `raw` return the source bytes. `enforce_thumbnail` needs embedded thumbnails. `preserve_hdr` needs a comparison deeper than eight bits. `cachebuster`, `expires`, `filename` and `return_attachment` do not change pixels. `format` is replaced by the `@extension` suffix, as in V3.

**Animation.** Both servers keep one frame by default, so the animated WebP and GIF sources measure the first frame only.

**Assumptions the preflight must settle.**

- The imgproxy option list was read from the current public documentation, not from the 4.0.26 source. No imgproxy was run.
- The V3 cross-check covers V3's options. Sizes for `fill-down`, `auto`, `min-width`, `min-height`, `extend_aspect_ratio` and `trim` rest on the Pixstride source and the imgproxy documentation alone.
- Trim workloads force the final size, so the response size does not depend on the detected box. The trimmed content can still differ between servers.
- Pixstride's filter, trim and vector-render budgets and both servers' processing timeouts are not modelled.
- Pixel agreement is unknown for CMYK JPEG, the embedded ICC profile, 32-bit BMP alpha, 16-bit sources, GIF quantization and `svg-text`, which uses the generic `sans-serif` family and depends on the fonts in each image.
- The catalog uses integer arithmetic and fixed tables only, with no randomness. It was generated on macOS only; identical output on Linux is expected, not tested.
