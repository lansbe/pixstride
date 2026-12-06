# Changelog

Notable changes are recorded here for users, following [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and [Semantic Versioning](https://semver.org/spec/v2.0.0.html). During 0.x development, incompatible changes use a new minor version and are called out explicitly.

## [Unreleased]

### Changed

- **Incompatible:** WebP output with an explicit quality of 100 (`q:100`, `fq:webp:100` or a configured default) is now encoded with the lossy encoder at quality 100, as imgproxy does for the same URL. It was lossless before. Pixels, bytes and ETags change for these URLs, so refresh cached derivatives. Requests without a quality, and builds without the native codecs, keep the lossless built-in encoder.
- Static SVG sources rasterised at fewer than 16,384 pixels are rendered by librsvg instead of the bundled geometry renderer when the response is AVIF or WebP at a quality of 35 or less, or is sharpened without a blur. The two renderers differ slightly on shape edges, and these steps magnify the difference; pixels now match imgproxy for these URLs. Such requests use more CPU than before, and their pixels, bytes and ETags change.
- Lossy WebP output evaluates every prediction mode again, as the distribution libwebp does: the screening of directional predictions before quantization, used at efforts of 4 for qualities from 50 up to 100 exclusive, is removed. It chose slightly different predictions, with a little more error and a few more bytes on the images measured (about 0.8% RMSE and 0.5% bytes on a photograph at quality 80). Decoded pixels now match imgproxy's for the same URL across the quality range; pixels, bytes and ETags change from 0.9.0 at those qualities, so refresh cached derivatives. Encoding uses more CPU at those qualities. The build now compares lossy encodings at six qualities of that range with the distribution library, byte for byte.
- JPEG output from the native engine is written with Huffman tables fitted to each image, as imgproxy writes it, instead of the standard tables. Pixels are unchanged; files are smaller, by 1% to 30% on the images measured and by half at quality 1. Bytes and ETags change for every JPEG response of the native engine, so refresh cached derivatives. Encoding buffers the quantized coefficients of the whole image and uses somewhat more CPU and memory.
- The container image's JPEG library counts the Huffman symbols of a block from a bit mask of its nonzero coefficients, built by comparing the 64 coefficients at once with SSE2 or NEON, instead of testing all 63 positions in turn. The counts, and so the tables and every output byte, are the same; fitting the tables uses less CPU, most at high qualities. The build compares 96 optimized encodings with the distribution library, byte for byte.
- AVIF output is encoded with the unmodified settings of the AOM still preset: the shortcut that skipped trellis quantisation while searching modes from quality 70 is removed. Decoded pixels are now the same as imgproxy's for the same URL at every quality; they change slightly from 0.9.0 at quality 70 to 99, with their bytes and ETags, so refresh cached derivatives. Encoding uses a little more CPU at those qualities.
- AVIF and lossy WebP sources of 524,288 pixels or more, and deflate-compressed TIFF rasters of 4 MiB or more, are decoded on the processors one request may use: those available to the process divided by `PIXSTRIDE_CONCURRENCY`, at most four (two for WebP and TIFF). Smaller sources stay on one thread. Large sources respond sooner and use somewhat more CPU and memory; pixels are unchanged. `PIXSTRIDE_DECODE_THREADS=1` keeps every decode on one thread.
- An AVIF source decoded on several threads no longer uses the AV1 decoder's frame threading, which parses a whole frame into buffers before reconstructing it and gains nothing on a single image. Superblock rows and tiles still share the threads. Pixels are unchanged; large AVIF sources use less CPU and memory.
- On ARM64, a crop of a static SVG with an opaque background renders only the cropped window, as on x86-64, instead of the whole raster. Pixels are unchanged.
- A crop of a JPEG, a PNG or a deflate-compressed TIFF still decodes the rest of the file the first time, so that a damaged source is refused whatever the request. A worker now remembers the last 64 sources that passed this complete check, by a keyed 128-bit digest of their bytes, and reads identical bytes only as far as the crop needs. Damaged sources are never remembered: they are examined, and refused, on every request. Responses are unchanged; repeated crops of one source use less CPU and respond sooner.
- A JPEG crop that keeps up to seven eighths of the image, or comes from a source of 64 KiB of pixels or more, is decoded by the scanline reader that skips the samples outside the crop. It served crops of at most half of sources of 1 MiB or more before; larger crops and smaller sources decoded every sample and cropped afterwards. Pixels are unchanged.
- A crop of an 8-bit RGB or RGBA PNG of 1 MiB of samples or more that keeps at most half of the image, answered as BMP with no other processing, is written row by row into the response while the file is read, instead of being decoded into a raster and handed to the general pipeline. Bytes are unchanged; these requests use less CPU and memory.
- A PNG crop of bytes that already passed the complete check no longer computes the checksum of the rows it reads again. Responses are unchanged.
- The same memory serves a resize whose final crop leaves the bottom of a large 8-bit gray PNG out of the picture (a `fill` anchored above the bottom edge): identical bytes that already passed are read down to the rows the kept area can reach. Responses are unchanged.
- Static SVG geometry resized to PNG without other processing is drawn by the bundled geometry renderer, like every other output of the same documents, instead of the general vector renderer, which took several times longer. Edge pixels can differ slightly from 0.9.0 for these URLs, with their bytes and ETags.
- PNG output from the native engine returns the rows of the resized raster to the system as they are filtered, instead of keeping the raster and its filtered copy together until compression. Peak memory falls by up to the size of the raster on Linux; bytes are unchanged.
- BMP responses, decoded PNG rasters and the server's copy of each codec worker response are requested from the allocator as zeroed memory instead of being cleared after allocation. Large responses use less CPU; bytes are unchanged.
- On ARM64, a vertical box shrink by 17 to 256 rows in the container image's libvips adds its rows to sixteen-bit sums, sixteen samples at a time and two rows at once, instead of 32-bit sums eight samples at a time. It serves the large reductions of sources that their decoder cannot shrink, such as a 12-megapixel PNG reduced to a thumbnail. Pixels are unchanged; the build checks 300 shrinks against the rounded mean on every path.
- A local source file of 1 MiB or more reaches a pooled worker as its open descriptor, which the worker reads into its own memory in one pass, instead of through the pipe. The parent and the worker no longer wait on the pipe's lock for the length of the copy. The worker still decodes a private copy, and the parent still checks the end and the identity of the file before it grants the request.
- On Linux ARM64 processors with I8MM, a vertical resize in the container image's libvips multiplies four rows by their weights in one mixed-sign dot product, for filters of 4 to 67 rows, instead of one widening multiply per row. The sums are exact, so pixels are unchanged; the build compares every kernel with the scalar path. Other processors keep the row loop.
- A crop of a deflate-compressed TIFF of 4 MiB or more inflates the strips under the crop on the request's two decode threads, while one of them first reads the digest that says whether the file already passed the complete check. Each strip's rows have their own place in the crop, so the bytes are those of one thread; a damaged strip is refused as before. The crop responds sooner; CPU use is unchanged. `PIXSTRIDE_DECODE_THREADS=1` keeps it on one thread.
- A codec worker that lends the pages of a response of 128 KiB or more to the server now returns them to the system as the server copies them, instead of keeping the whole response until the copy is acknowledged. The worker's response and the server's copy are no longer in memory together, which lowers peak memory on Linux by up to the size of the response. Bytes are unchanged.
- A JPEG source resized to a JPEG of four megapixels or more is decoded row by row inside the processing pipeline when the request reads its rows in order, instead of being decoded in full first. Decoding and resizing then overlap with the compression of earlier rows, and the decoded copy of the whole source is no longer held. Pixels and bytes are unchanged.
- The bundled geometry renderer draws a static SVG as horizontal bands of at most an eighth of its rows (128 rows at least) instead of one pass. It kept the coverage of every shape until the whole canvas was drawn: 34 MiB for a 560-path document at 1440×1080. A crop that shows part of the raster gets that share of the bands, down to a single pass, because every band reads all the paths again. Pixels are unchanged: the renderer now converts only the rows it has just drawn to straight alpha, and the build compares banded renders with a single pass on translucent shapes, group opacity and gradients.
- BMP responses and BMP sources exchange red and blue sixteen bytes at a time on AMD64 processors with SSSE3 but without AVX-512 VBMI, where they went pixel by pixel. Bytes are unchanged. A test compares every exchange the test machine can run with the pixel loop on rows of 0 to 80 pixels.
- Lossy WebP sources reduced by the decoder use the planned horizontal shrink on AMD64 processors with AVX2 but without the AVX-512 extensions it required, in place of the scalar loop. Pixels are unchanged. On a build machine with AVX-512 the build check runs every row through both kernels.
- Eligible full-range 4:2:0 AVIF sources are converted to RGB thirty-two pixels at a time on AMD64 processors with AVX2 but without AVX-512 VBMI, where the conversion ran pixel by pixel. Pixels are unchanged. The build checks every kernel the build machine can run against all 16,777,216 YCbCr triples.
- Horizontal RGB and RGBA resizing on AMD64 processors with AVX2 but without AVX-512 VNNI uses a paired sixteen-bit product for each output pixel, in place of the generic vector path. Pixels are unchanged. The build compares this kernel, like the byte dot product, with scalar arithmetic at guarded row boundaries.
- Half turns and horizontal mirrors in the native engine, including the half turn of an EXIF orientation, reverse each row sixteen bytes at a time (SSSE3 or NEON) for one, three and four bytes a pixel, instead of copying pixel by pixel. Pixels are unchanged. The build checks half turns and both mirrors on every width from 1 to 137 pixels.
- A CMYK JPEG reduced to half its size or less, without a turn, a mirror or an EXIF orientation, is now reduced by the JPEG decoder before its conversion to sRGB, as other JPEGs already are. The colour conversion then covers a quarter of the stored pixels or fewer. Output pixels follow the decoder's reduction instead of a resampling of the full-size conversion.
- With a native concurrency of one, libvips pipelines and small encodes run on the calling thread of the codec worker instead of waking helper threads for every strip. Small requests use less CPU and respond sooner; pixels are unchanged.
- Resize coefficient tables are kept for the sixteen most recent kernel and scale pairs instead of being recomputed for every request. Pixels are unchanged.
- Reductions of RGBA PNG to JPEG that drop the pixel count at least eightfold average whole pixel blocks before the Lanczos pass, the split libvips uses, instead of running Lanczos over the full source. Pixels can differ slightly from 0.9.0.
- AVIF encoders reuse the quantizer tables of recent encodes, and libvips detects the CPU's vector targets once per process instead of once per operation, and finds each operation class by name once instead of searching all classes for every call. Output bytes are unchanged.

### Fixed

- Trim (`t`, `trim`) on an image with transparency was refused by the native engine: the corner colour it compared with carried the alpha value, which the comparison does not take, and on Linux the codec worker could end instead of answering. The edge is now judged as imgproxy judges it, in sRGB with transparent pixels over magenta, and the area found is cut from the image itself, alpha included. An explicit trim colour is compared by its red, green and blue values. Found by the V4 reference preflight.

## [0.9.0] - 2026-12-04

### Added

- The release candidate passed all seven V3 metrics and pixel checks in 9,285/10,000 cases (92.85%) against imgproxy 4.0.25, across both native architectures, routing modes and three repetitions. The result fell short of the 95% target. [Full native campaign](https://github.com/lansbe/pixstride/blob/v0.9.0/BENCHMARKS_V3.md).
- When upgrading from 0.8.0, refresh cached derivatives for affected transformations. Sampling and encoding changes can alter pixels, bytes and ETags for existing URLs. [Migration guide](https://github.com/lansbe/pixstride/blob/v0.9.0/COMPATIBILITY.md#upgrading-from-080).

- Reuse horizontal bicubic samples during axis-aligned enlargement and vectorize normalized signed-short convolution on ARM64 and SSE2.
- Skip discarded sequential JPEG amplitude bits together with their Huffman prefix when cropping.
- Stream eligible large local JPEG, PNG, TIFF, BMP and GIF files directly to the isolated worker in automatic mode to reduce peak memory.
- Reuse the default sharpening lookup table between requests. Custom curves and other floating-point rounding modes retain per-operation tables.
- Reduce CPU time when decoding eligible full-range AVIF on AMD64 processors with AVX-512 VBMI, and when encoding lossless WebP on AMD64 and ARM64.
- Share a bounded window of converted pixels when sharpening images with an alpha channel, reducing peak memory.
- Accelerate planar WebP resizing and BMP channel conversion on compatible AMD64 CPUs.
- Accelerate Paeth reconstruction of RGB and RGBA PNG rows on AMD64.
- Reduce CPU time during lossless WebP encoding by sharing histogram costs across color-transform candidates.
- Reduce repeated color conversions when sharpening photographs and converting linear RGB rows to sRGB.
- Store indexed PNG palette neighbors contiguously to reduce CPU and peak memory during quantization.
- Reduce CPU work during horizontal RGB and RGBA resizing on Linux ARM64 processors with I8MM and AMD64 processors with AVX-512 VNNI.
- Reduce row expansion work for sparse RGB PNGs. Linux codec workers can transfer large encoded responses through pipe-backed pages and release them after the server receives the complete frame.
- Decode eligible WebP alpha streams with one byte of history per pixel. Crop PNGs from the last independent scanline before the requested area and verify standard zlib streams in bounded strips.
- Reduce entropy decoding work for sequential JPEG and avoid repeated priority calculations when building indexed PNG palettes.
- Reduce work when cropping sequential JPEG and WebP images and when shrinking sparse RGBA PNGs. On ARM64, accelerate vertical resampling and reconstruction of multichannel PNG Sub rows.
- Reduce CPU work in native band extraction, band joining and normalized 16-bit sharpening, and reduce the memory used by sequential JPEG coefficient tables.
- Keep eligible RGBA PNGs in strips when exporting JPEG and expand indexed PNG crops only as requested. ARM64 builds reuse repeated Paeth pixels, handle wider WebP sampling intervals and reduce AVIF coefficient and SVG blending work.
- Exchange red and blue channels in packed BMP strips using NEON on ARM.
- Retain only the alpha rows still needed by supported WebP decoder outputs and rotate packed native pixel regions in blocks.
- Reuse distances between neighboring palette entries when dithering indexed output.
- Package the Linux HTTP service and its native codec worker as separate executables to reduce peak memory.
- Load librsvg when a native SVG request first needs it, reducing worker memory for raster and simple geometry inputs.
- Reuse horizontal sampling positions when decoding scaled WebP planes on ARM64.
- Reduce the work needed to compare and merge histograms when encoding lossless WebP. At efforts 1 through 4, large lossless WebP images can encode faster with a small change in file size.

- Reduce repeated work in grayscale resampling and indexed PNG palette selection. On AMD64, eligible crops of static SVGs with an opaque background can skip the full-size render used to determine transparency.

- Decode pairs of short sequential JPEG coefficients and reuse histogram work in lossless WebP encoding.
- For eligible full-resolution JPEGs that enlarge one axis and reduce the other, resample the stored pixels before applying orientation. Pixels and ETags can change for these requests.

- Reduce CPU time for fixed-quality lossy WebP encoding by screening directional predictions before quantization. WebP bytes and ETags can change at qualities from 50 up to 100 exclusive.

- Reconstruct the two independent PNG Paeth channels together for grayscale16 and grayscale-with-alpha input.

- Consume groups of JPEG entropy symbols when cropping or decoding at one-eighth scale allows an entire AC block to be discarded.
- Decode wide progressive JPEG refinement scans by visiting existing nonzero coefficients in zigzag order on ARM64 and SSSE3-capable AMD64 Linux runtimes.
- Decode eligible crops of plain 16-bit grayscale PNGs into their final eight-bit window, while validating all input rows and checksums.

- Reuse validated integer pixel dimensions for eligible static SVG raster requests, avoiding a second document parse for the image header.

- Decode highly compressed RGB PNGs using color runs and combine those runs directly during vertical downscaling.
- Reduce WebP work during horizontal downscaling and skip inverse transforms and coefficient scans for empty quantized blocks.
- Decode highly compressed static RGBA PNGs in strips, retaining repeated scanlines and color runs until the requested region is rendered.
- Reuse the input allocation when decoding large opaque indexed PNGs with uncompressed DEFLATE blocks.
- Downsample large opaque indexed PNGs directly from palette entries during vertical box reduction.
- Reduce CPU time in 8-bit AVIF encoding by processing four weighted AV1 coefficients together on ARM64 and x86-64.
- Convert requested regions of eligible full-range 4:2:0 AVIF and HEIF stills directly from their decoded planes, reducing peak memory.
- Batch the WebP arithmetic writer and skip equal histogram entries during lossless encoding in Linux builds.
- Reconstruct only the required scanline prefixes for large direct-colour and grayscale PNG crops while validating the entire compressed image. Expand repeated GIF palette indices in blocks and convert opaque 8-bit 4:2:0 AVIF inputs in paired rows on ARM64.
- Encode stripped grayscale stills directly into WebP and AVIF luma and chroma planes on Linux. AVIF keeps its sRGB colour signal. Changes to strip evaluation can affect some AVIF pixels and ETags.
- Expand large opaque indexed PNGs only in the regions requested by the processing graph. Decode opaque GIF dictionary phrases by copying previously emitted pixel spans.

- Decode eligible JPEG crops directly on the reduced scanline grid, including EXIF orientations and explicit rotations. Large opaque GIFs expand only requested regions from palette indices. Plain RGB8 PNGs reuse their inflated row buffer, and indexed PNG encoding reuses proven nearest palette entries.
- Render eligible SVG crops in their own viewport. Antialiasing along cropped edges can change encoded pixels and ETags.

- Decode eligible opaque first GIF frames directly into packed RGB. Map PNG and stripped TIFF crops back to stored rows before applying rotations and flips. Inspect supported SVG rasters in their original allocation before compacting opaque pixels.

- Reuse contiguous argument storage in native operations. Decode opaque GIF phrases from their already expanded prefixes and pack RGB rows in blocks. Share chroma arithmetic across adjacent AVIF input pixels.
- Retain only selected rows and columns when cropping eligible stripped TIFFs. The reader validates every strip, including strips outside the crop.
- Read eligible large uncompressed BMPs directly from their validated source rows. Crops and downscales can avoid allocating the complete decoded image.
- Decode stripped static WebP directly at the requested resolution, validate large PNG crops while retaining only their selected rows and columns, and omit generated EXIF in fully stripped still JPEG, AVIF and WebP exports.
- Expand uniform GIF palette runs without walking each dictionary link.
- Decode stripped RGB and grayscale JPEG regions with native scanlines and reuse the encoded TIFF allocation for eligible static RGB or grayscale strips.
- Render supported static SVG geometry with a bounded CPU renderer in Linux images. Fonts, external resources, complex paint and other viewports retain their existing handling.
- Reduce native codec discovery, still AVIF and WebP encoding overhead, and intermediate RGBA filter work.

- Decode plain 16-bit grayscale PNGs directly to the requested eight-bit intensity. Large inputs use bounded strips, and every row and checksum is validated before cropping. Reuse decoded static PNGs for header information when their metadata and dimensions permit it.

- Archive the 600 native V3.2 shards from unreleased candidate `3a2f4cd`. It qualified in 5,329/10,000 cases (53.29%) against imgproxy 4.0.25. The previous candidate qualified in 1,899 under the same rule. [Benchmark results](BENCHMARKS_V3.md)
- Benchmark V3 protocol 3.2 accepts measured zero pairs for swap, disk reads and disk writes. All twelve CPU, RAM, latency and output comparisons still apply. Historical campaigns retain their original scoring and can be replayed with the new rule.
- For eligible JPEG crops, map gravity and offsets to the stored axes before resizing. The crop now accounts for EXIF orientation, requested quarter-turns and flips in their display order. This changes the pixels and ETags of previously misaligned crops.
- Send image response headers and payload with a vectored write when the formatted headers fit the local buffer. Partial writes keep the original request deadline.
- Avoid duplicate raster buffers when decoding still WebP and single GIF or HEIF pages. Vertical box shrinking now accumulates rows in bounded strips before the Lanczos pass. SVG rendering reuses parsed source documents within a request.
- Reduce libvips operation setup costs with caching disabled and allocate resize coefficient tables in aligned blocks. The Linux images include the patch and the upstream sources.
- Fuse alpha conversion and byte rounding around the native Lanczos resize for straight RGBA8 images. Large RGB and RGBA BMP outputs write strips into their final row positions.
- Reduce memory and copying for large local files routed to isolated workers, static JPEG crops and native PNG output. Opaque canvases now fill their final background directly when their colour and geometry allow it.
- Extend benchmark V3 with protocol 3.1 for CPU, peak RAM, peak swap, disk reads, disk writes and HTTP p50/p95. The report gives per-metric and joint win rates, keeps zero ties, and replays historical protocol 3.0 evidence. Candidate `666f80b` won 0/10,000 jointly, with 9,640 strict RAM wins and 8,367 strict CPU wins.
- Add benchmark V3 for 10,000 frozen image workloads, including small images and admission-limit cases. A joint win requires correct output, at least 25% less peak memory, and lower CPU/request, p50 and p95 on both architectures in both modes across three repetitions. Published 0.8.0 won 3,529 cases and the unreleased `4bcba68` build won 6,710. [Benchmark protocol and results](BENCHMARKS_V3.md).

### Changed

- Updated the transitive `cookie` dependency used for source-cookie forwarding from 0.18.2 to 0.18.3. Existing cookie settings carry over. [PR #59](https://github.com/lansbe/pixstride/pull/59)
- For 8-bit lossy AVIF stills at quality 70–99, the native Linux encoder’s fastest automatic presets apply trellis quantization to the selected mode after a cheaper mode search. Encoded bytes and ETags may change.
- Correct the order of native resizing and explicit rotations or mirrors when one axis grows and the other shrinks. Affected pixels and ETags may change.
- Build the AVIF encoder with bounded link-time optimization in Linux images.
- Downscale eligible eight-bit JPEGs in the decoder before applying a source crop. Crop lengths and offsets use the actual decoded dimensions, matching imgproxy sampling. This can change pixels, encoded bytes and ETags.
- Match imgproxy source crop dimensions on native paths. Relative half-pixel lengths round up and absolute decimal lengths truncate. Affected crops can change pixels and ETags.
- Decode AVIF inputs with dav1d in the Linux native worker. AOM continues to encode AVIF output.
- Stream the decoded first GIF frame through eligible native crops and resizes to avoid a full-frame copy.
- Downscale eligible static WebPs in the decoder before explicit rotations and flips. The change can affect resampled pixels, encoded bytes and ETags.
- Build the container’s libvips without PDF, ImageMagick and scientific image importers. Pixstride uses its format-specific loaders for supported image requests.
- Decode eligible 16-bit grayscale PNGs one row at a time directly into the requested eight-bit grayscale raster. The worker uses the linked libvips grayscale conversion and verifies the complete PNG stream.
- Send native worker transform settings directly as JSON and group input frames into vectored pipe writes. The HTTP server releases its input buffer after upload so it can reclaim that memory while the worker processes the image.
- Downscale eligible RGBA8 PNGs before quarter-turns and flips for JPEG output. The native worker reuses the decoded source allocation for alpha multiplication. Resampling in source orientation can change JPEG pixels and encoded bytes.
- Decode eligible oriented JPEG downscales at a reduced JPEG resolution before applying EXIF and requested transforms. The decoder validates all rows before result cropping. JPEG decoder resampling can change pixels and ETags.
- Downscale eligible native images in source orientation before applying explicit rotation and flips. This changes resampling near edges and can change encoded bytes and ETags.
- Apply native blur, sharpen and pixelation before extending the output canvas, matching imgproxy. This reduces the area processed by filters and can change pixels at the content boundary.

### Fixed

- Preserve antialiased SVG edge coverage when the requested width and height scale differently.

## [0.8.0] - 2026-11-29

### Changed

- Scoped source-cookie forwarding uses the public suffix rules from psl 2.1.264. The update adds 39 rules and removes 8. Origins that use a shared parent domain for cookies should review their `Domain` attributes before upgrading. [Cookie migration guide](https://github.com/lansbe/pixstride/blob/v0.8.0/COMPATIBILITY.md#upgrading-from-070).
- Google Cloud Storage can reuse a service-account OAuth token for the metadata and data requests of one image fetch. reqsign-google 3.4.0 keeps eligible tokens in memory for the lifetime of the signer. [Upstream change](https://github.com/apache/reqsign/pull/932).
- PNG checksum processing uses crc32fast 1.5.6. It caches CPU kernel selection on x86 and only builds the ARM64 PMULL kernel when NEON is enabled. The checksum format is unchanged. [Upstream changes](https://github.com/srijs/rust-crc32fast/compare/v1.5.5...v1.5.6).

## [0.7.0] - 2026-11-28

### Changed

- AWS role profiles now resolve `role_arn` / `source_profile` chains using static or IAM Identity Center credentials. A selected invalid role profile stops credential resolution. Check the selected profile, its STS region and any additional `PIXSTRIDE_S3_ASSUME_ROLE_ARN` before upgrading. Operators moving from 0.5.0 should also review the earlier SSO and source-cookie changes. [Migration guide](https://github.com/lansbe/pixstride/blob/v0.7.0/COMPATIBILITY.md#upgrading-from-060).
- Google external-account credential files can omit the subject-token source format when the token is plain text. The AWS and Google updates use reqsign-core 3.3.4, which updates its time dependency to Jiff 1.0.
- Update fast_image_resize to 6.2.0 for the optional native RGBA8 PNG-to-JPEG resize path. The upstream WebAssembly floating-point optimization applies to a different pixel type and target. Published Pixstride benchmarks still measure 0.5.0.

### Security

- Update url to 2.5.9 and form_urlencoded to 1.2.3. The URL update addresses [RUSTSEC-2026-0592](https://rustsec.org/advisories/RUSTSEC-2026-0592.html) and improves dot-segment parsing. Scoped source cookies continue to distinguish literal carets in HTTP paths from percent-encoded carets.

## [0.6.0] - 2026-11-28

### Changed

- AWS credential resolution stops when a selected IAM Identity Center (SSO) profile fails. Deployments that relied on falling through to web identity, ECS or EC2 credentials must repair the SSO session or select the intended identity before upgrading. Named SSO sessions can refresh eligible tokens through the regional OIDC endpoint. See the [AWS migration notes](https://github.com/lansbe/pixstride/blob/v0.6.0/COMPATIBILITY.md#upgrading-from-050).
- Scoped source-cookie forwarding recognizes 14 additional public suffix rules in psl 2.1.258, including `fastedge.app` and `gcorecdn.com`. Origins on these shared domains should issue host-only cookies.
- Refresh the Ubuntu 26.04 and Rust 1.100.0 container index pins. The upstream changes concern RISC-V. The AMD64 and ARM64 base and toolchain manifests keep their previous digests.

### Fixed

- Update regex to 1.13.2 for upstream matching and search fixes, and bytes to 1.12.2 for buffer ordering, signed integer reads and memory retention. Pixstride uses these libraries for source URL rules and cloud HTTP bodies, respectively.

## [0.5.0] - 2026-11-21

### Added

- Add collection protocol 2.3 to compare explicit BMP V5 alpha from both engines. Keep all prior protocol results and the 2.2 sampling, deadline, resource limits, quality thresholds and victory criteria.
- Add explicit collection protocol 2.2 with a shared 3,600-second case deadline after protocol 2.1 missed nine responses on one heavy x86_64 trial. Preserve complete 2.0/2.1 cohorts and their failures; workload definitions, samples, resource limits, numerical budgets and victory gates remain fixed.
- Version collection protocol 2.1 explicitly, allowing 1,800 seconds per workload to complete heavy trials without changing the 1,000 cases, sampling, service resources, pixel budgets or strict victory gates. Preserve schema-2/600-second evidence and reject mixed or relabelled protocol cohorts.
- Add explicit unreleased V2 candidate campaigns with one native Docker build per architecture, immutable image artifacts, source/tree/Dockerfile/lock provenance and separate complete-cohort archives. Keep published pins and historical evidence intact.
- Introduce benchmark v2 with 1,000 distinct workloads, 20 processing families, twelve static input representations, five output codecs and ten difficulty tiers ordered before measurement. Add a deterministic shared corpus, failure-preserving native shard collector, complete-cohort/replay/quality validation, separate v2 target pins and immutable result archives. Native preflight validates coverage; full three-repeat timings remain a separate campaign. Keep the 25-case v1 evidence and published 0.4.0 preflight intact, including its 33 engine failures and 141 pixel-budget failures per mode/architecture.

- Verify published benchmark image identities against raw OCI index/platform digests, release version/source annotations, native image configs and runtime capabilities, independently of the harness revision. Default new runs to the current release pins while retaining the immutable 0.3.0 baseline.
- Record/check published-image comparisons separately from pre-release source cohorts, retaining all six native reports and every failed comparison. Share the strict CPU/p50/p95/peak and decoded-pixel gates, generate both-mode tables and median reductions, and run three independent native VMs per architecture without rebuilding the release.

### Changed

- Plan eligible native SVG rendering in the final orientation so turns and flips can use a smaller decoded raster. Apply the requested orientation and residual resize after rendering.

- Archive the full `5779424` and `28e1a37` comparisons with protocol 2.3. Every response and pixel budget passes. The SVG optimization brings the ten rotated SVG long chains to ten strict wins on Linux x86_64 in both modes and nine default / eight forced native on ARM64. Keep every case's metrics with the source and image pins.

- Stream plain RGB8 PNG rows directly into BMP for eligible flips and half-turns, with complete stream validation and the existing source and output limits. Use the lossless Rust PNG encoder for eligible grayscale and grayscale-alpha rasters, preserving genuine alpha and keeping color profiles, palette encoding, higher bit depths and interlacing on their corresponding paths.

- Record three complete 1,000-case protocol 2.2 comparisons on native Linux x86_64 and ARM64. Each completes all timed responses and passes the pixel budgets in both modes. The `a6cd40f` comparison reaches 777 strict wins on x86_64 and 803 on ARM64 in default mode. Publish the metrics and every loss in the benchmark documentation.

- Retain the exact 256-color palette through eligible opaque Indexed8 PNG quarter-turns and flips into lossless BMP8, avoiding RGB expansion and preserving complete-stream validation and resource limits. Extend bounded native DIB40/BI_RGB8 input to complete RGB palettes, preserving the one-band gray path and enforcing the decoded-byte ceiling before allocation. Small outputs, size targeting, other transforms, alpha and color-managed sources keep their existing routes; encoded bytes and ETags can change.
- Encode native BW8 BMP directly with a complete lossless gray palette when its exact file size is no larger than RGB24, retaining small-image byte-target successes. Add bounded native BI_RGB8/DIB40 grayscale-palette input for roundtrips, preserving palette mappings and source budgets before raster allocation; other native/built-in BMP routes stay unchanged.
- Render eligible bounded byte SVG rasters once, verify every alpha sample and use RGB processing only when all are opaque. Keep true transparency, antialiasing and metadata, with existing HDR/linear/large-raster fallbacks.
- Retain owned native response frames through HTTP output and encode RGB BMP directly into its output vector, eliminating duplicate payload allocations without changing encoded bytes, raster alignment, frame validation or worker limits.
- Decode complete opaque Indexed8 PNG palettes into bounded owned RGB, preserving palette output policy and native fallbacks for transparency, color management, interlace and other precision requirements.
- Build pinned libvips 8.18.7, quantizr 1.4.3, libheif 1.23.7 and AOM 3.15.3 for the Linux native worker, retain all native codecs and ship their corresponding sources and notices. Verify loaded SDK/runtime libraries and real codec roundtrips before accepting an image.
- Materialize eligible bounded byte rasters before SmartCrop analysis and native filters, avoiding repeated upstream evaluation while retaining higher-precision/large-image fallbacks. Identity crops and absent filters keep their direct route.
- Refresh README and benchmark results with the actual published 0.4.0 image: all 25 cases win CPU, p50, p95 and lifetime peak cgroup memory in default and forced-native modes, in every run on three native Linux VMs per architecture. Retain all 64,800 timed requests, output-size/pixel differences, hardware identities and earlier losses separately. These observations do not certify perceptual equivalence or a universal performance guarantee.

### Fixed

- Remove the unused Pebble binary from the runtime filesystem. It came from the Ubuntu base image and embeds the Go version affected by CVE-2026-97054.

- Preserve native BMP transparency through an explicit V5 alpha mask and decode the same layout on reimport. Choose background compositing precision from the source color space and premultiply transparent images for native blur and sharpening. On upgrade, invalidate cached transformations or change the signed cachebuster for outputs whose pixels, bytes or ETags can change.
- Require the canonical V2 candidate corpus and one collection identity during collection and import. Retain late imports in history according to their original start time.

- Keep opaque native RGB/grayscale samples unchanged when a background is supplied, and avoid charging convolution scratch to identity geometry such as large flips and quarter-turns. Preserve actual resize computation and pixel limits.
- Match mirrored integer pixelation blocks, preserve straight RGBA samples in native 32-bit BMP output, and composite transparent JPEG output over the requested background or white by default.
- Retain palette representation when stripping private metadata and inherit native PNG palette precision and quantizer defaults instead of silently exporting truecolor pixels.
- Match reduced WebP decoding and scaled SVG rendering before residual geometry, while preserving original source admission, crop coordinates and resource limits.
- Decode valid indexed PNG fixtures in the independent native smoke-check reader, including packed palette indices and transparency.
- Validate corrected source against all 1,000 imgproxy cases on native Linux x86_64 and ARM64: both default and forced-native modes complete every trial within the frozen numerical pixel budgets. Retain all 80 raw reports and the original 120-file corpus identity; preflight has no timing-win claim.
- Import opaque BI_RGB24/32 BMP directly into owned three-band RGB rasters, preserving row order and ignoring RGB32 padding. Avoid synthetic-alpha resampling and AVIF auxiliary alpha encoding while retaining real ICO/PNG alpha. Rounding, encoded representations and ETags can change.

## [0.4.0] - 2026-11-16

### Added

- Reusable 25-case benchmarks on native Linux AMD64 and ARM64, with one verified public corpus, pinned imgproxy 4.0.24, balanced signed HTTP requests, child-inclusive CPU, lifetime cgroup peaks, output sizes and decoded-pixel checks. Preserve every raw sample and both complete observed cohorts.
- Strict default/forced-native qualification requiring at least three independent runs per architecture. Keep failed observations separate from qualified snapshots and the published 0.3.0 baseline; verify source/image identities, archive hashes, statistics and generated documentation.
- Reusable native allocator/page-policy and JPEG filter-strip diagnostics, separate from HTTP performance qualification.

### Changed

- Default to `PIXSTRIDE_ENGINE=auto`: validated opaque PNG identities keep the built-in route, while other eligible transforms use reusable isolated native workers. Explicit `builtin` legacy routing and forced `native` remain available. Native routing/resampling can change pixels, encoded bytes and ETags; change signed cachebusters or invalidate transformed-image caches when upgrading.
- Reuse workers with bounded nonblocking framed pipes, absolute request deadlines, renewed per-image CPU limits, bounded admission and recycling after 256 successful images. Do not cache images, results or libvips operations.
- Move Docker builds/runtime from Alpine/musl to digest-pinned Ubuntu 26.04/glibc with distribution libvips/codecs and packaged security updates. Rust 1.100 remains required; the compiler is pinned to 1.100.0. Published 0.3.0 images retain their original Alpine behavior.
- Accelerate PNG filtering/compression with SSE2/NEON, crc32fast and libdeflate; decode eligible plain eight-bit PNGs with a bounded Rust decoder. Retain complete structure, CRC, DEFLATE, Adler/trailer, filter and original source-budget validation. Metadata/profile/HDR/palette/interlace/animation declarations retain the general route.
- Validate and move unchanged plain RGB8 PNG frames inside the isolated native worker instead of recompressing them. Keep byte targets, resource limits and fallback behavior.
- Reduce eligible JPEGs during decoding and stream eligible TIFFs, preserving original dimensions/admission and random access when geometry or quality retries need it. Release redundant source/raster ownership without weakening complete-source validation.
- Render eligible fontless SVG-to-PNG with resvg inside the bounded worker. Deny external resource resolution and preserve XML/source/pixel/deadline/address-space admission; unsupported declarations retain the native renderer.
- Use bounded SIMD premultiplied Lanczos3 for eligible plain RGBA8 PNG-to-JPEG downscaling, preserving geometry/DPR, requested quality and the existing pixel-agreement envelope. Other precision, metadata/HDR, linear-light or complex geometry retains the native route.
- Retain System allocation. GNU native workers use one glibc arena, startup base-page policy, default small allocation caches and fixed 4-MiB mmap/trim thresholds, with existing deadlines, 1-GiB address-space ceiling and recycling. Development-only mimalloc probes do not override service allocation.
- Stream eligible JPEG blur/sharpen output through up to 32 rows, capped at 4 MiB per strip; preserve native samples and materialized byte-target retries.
- Pin the benchmark client to spare CPUs outside the services' unchanged two-CPU cpuset. Record kernel-verified affinity and preserve older reports with their original protocol.
- Record final forced-native wins in all 25 cases on both architectures, in each of three runs. Default routing wins 25/25 AMD64 and 24/25 ARM64: graphics-crop p95 remains 0.71% higher in one ARM64 run, so the complete both-mode target is not met. Preserve the preceding cohort's two AMD64 p95 losses too. These shared-VM observations are not universal or certified equal-quality claims; some encoded files are larger. See [all cases, provenance and limits](BENCHMARKS.md#current-measured-result).

### Fixed

- Enforce exact encoded-byte limits for accelerated SVG-to-PNG output, including targets too small for a lossless result.
- Keep random source access when JPEG/TIFF geometry can discard rows, including implicit vertical fill/auto crops and fill-down. Reject truncated JPEG tails even when a crop uses only earlier rows.
- Correct allocator-diagnostic startup after client-affinity metadata changes and reject two-run publication/reading of new both-mode snapshots while retaining historical qualification criteria.
- Exercise the same host-driven default-routing container smoke checks in ordinary and tagged CI after the Ubuntu migration.

## [0.3.0] - 2026-11-14

### Changed

- Upgrade the native PNG palette fallback to color_quant 2.0.0 and use its separate RGB/alpha palette APIs. Corrected palette lookup and training can change quantized PNG bytes, pixels and ETags. Change the signed cachebuster or invalidate transformed-image caches when deploying; native imagequant output and GIF's separately locked quantizer are unaffected.
- Require Rust 1.100 and use Rust 1.100.0 for the pinned Alpine builder and native CI. This includes the Rust 1.99.1 FFI/linker regression fixes; the runtime Alpine release and image-processing contract are unchanged.

### Security

- Enforce `PIXSTRIDE_ALLOWED_SOURCES` on initial HTTP sources and every redirect destination after removing literal dot path segments. Previously allowed sources can now fail when they redirect outside the configured source patterns; update those patterns only for intended destinations.
- Add `Authorization` to `Vary` on Bearer-protected image responses so shared caches cannot reuse an authorized response for requests with missing or different credentials. Configured public cache TTLs remain available to authorized requests.
- Close keep-alive connections after a failed or truncated response write, preventing later pipelined requests from being processed after an incomplete response.
- Require `PIXSTRIDE_SIGNATURE_SIZE` to be 16–32 bytes (default 32), preventing practical exhaustive forgery of short HMAC signatures. Configurations using 1–15 bytes now fail server startup and the `sign` command. Before upgrading, configure every signer and server to use the same supported size and regenerate signed URLs; existing short signatures are no longer accepted.

## [0.2.0] - 2026-11-14

### Added

- Optional S3 client-side KMS decryption for authenticated V2 AES-GCM and V3 committing HKDF-SHA512 envelopes, bounded in-place payload authentication and MIME/Unicode context handling. Real TLS S3/KMS tests cover independent envelopes, SigV4 and tamper/downgrade rejection.
- CloudWatch SDK/profile credentials under the existing one-second export deadline; shared source identity transport for S3 roles and KMS. Optional cloud root CAs retain certificate/hostname verification.
- OSS origin/result debug headers from both engines and bounded gzip/deflate HTTP source decoding with separate wire-byte accounting.
- Optional staged startup configuration from AWS Secrets Manager, paginated decrypted SSM parameters, Google Secret Manager with CRC32C and local environment files. SDK OAuth/ADC and credential files are covered by synthetic protocol checks; native workers never load these sources.
- SDK metadata credentials behind a separate explicit opt-in; S3 roles/external IDs/path style and per-bucket regions, S3/GCS object versions, per-provider bucket deny lists and Swift v1/v2/v3 authentication with public regional catalog discovery and independent user/project domains.

- IPv4/IPv6 source fetching, explicit loopback/private/link-local and port policies, bounded download/redirect settings and configurable User-Agent/TLS verification. Real loopback IPv4/IPv6 checks cover redirects and per-request cookie isolation.
- Opt-in origin Cache-Control/Expires passthrough, subordinate to signed URL expiration, fallback policy and private cookie caching. Send an explicit restrictive Content-Security-Policy on responses.
- Bounded single byte ranges for admitted raw images, strong/date If-Range, conditional-response precedence, suffix/open-ended ranges and 206/416 responses without a second body allocation.

- Optional per-source cookie passthrough with RFC6265 rules, a pinned public suffix list, bounded per-request storage and no cookie state in pooled transports. Cookie-dependent image responses always disable shared caching.

- Opt-in HTTP keep-alive and pipelining with a 32-request connection limit, fixed pending-input buffer, idle expiry and signal-aware shutdown; verify reuse, request framing and shutdown on all CI platforms.

- Bounded URL rewriting/source patterns, preset-only policy, Client Hints, enforced formats, configurable HTTP routes, authenticated separate Prometheus listener and processed fallback images.
- SVG sanitization with bounded embedded PNG/JPEG resources; HEIF response MIME matching OSS and JPEG XL animation input.
- OTLP metrics/logs, optional W3C parent sampling and PEM TLS identity; direct Datadog/New Relic OTLP, four error-notice APIs and CloudWatch SigV4 with local protocol tests on all CI platforms.

- Native JPEG progressive/PNG interlaced and bounded palette settings, encoder effort/preset controls, processing defaults, preferred formats, truncated HMAC and explicit trusted signatures.

- Optional isolated libvips engine with native WebP/AVIF/HEIC/JPEG XL, broader static SVG, 16-bit colour/alpha, selected copyright metadata and bounded GIF/WebP animation.
- OSS URL presets, key rotation, expiration, DPR/zoom/minimum dimensions, extension, smart/fractional crops, watermark tiling/URL/Base64, per-format quality and bounded output-size search.
- HEAD, Bearer authorization, opt-in modern format negotiation, ETag/Last-Modified/TTL, UTF-8 disposition, CORS, Prometheus and optional bounded OTLP/HTTP traces.
- Optional S3/GCS/Azure/Swift readers with per-request credential loading and Keystone v3 token exchange, nested confined local paths, inbound IPv6/Unix sockets and native concurrency with explicit memory reservations.
- Pinned imgproxy 4.0.21 compatibility matrix, synthetic differential/native/HTTP/mutation/soak checks and macOS ARM64/Intel CI alongside Linux containers.
- A protected `develop` integration line, separate prerelease channels, automatic merged-branch deletion and a safe local cleanup command.
- Generated Markdown sections, documentation consistency checks and release preparation that synchronizes Cargo versions and the changelog.
- Automatic GitHub release notes from the reviewed changelog after both container architectures pass validation.

### Changed

- External crates and image libraries are permitted; feature-specific dependencies, resource limits and migration differences are documented in the [0.2.0 compatibility guide](https://github.com/lansbe/pixstride/blob/v0.2.0/COMPATIBILITY.md). Native and cloud capabilities are opt-in in Cargo; the container includes them.
- Building now requires fetching locked Cargo dependencies before offline checks. Python tooling requires Python 3.11+.
- Release version tags are immutable. Prereleases never update the stable Docker or GitHub `latest` release, and older releases cannot roll a channel backwards.

### Fixed

- Read exactly the bounded stat size for SDK object bodies, avoiding short-read rejection when the server returns fewer bytes than the prior maximum-sized request.
- Keep credential/configuration/certificate reads nonblocking and limited to regular targets while supporting rotating mounted symlinks; image-source confinement remains unchanged.
- Wait for listener readiness in the nonblocking acceptance regression, avoiding a scheduling race after TCP connect.

- Match OSS HTTP error statuses for Bearer authorization, invalid signatures, processing URLs, expiration and source pixel limits; add seven negative differential cases.

- Read startup entropy through the OS random device on glibc, musl and macOS; qualify JPEG XL animation input with the installed encoder API and allow configured watermark/fallback cloud sources.

- Match effective DPR, minimum-size priority, separate extension gravities, zoomed canvases and result limits including padding against 50 synthetic OSS comparisons; support RGB ICC retention with watermark composition and quoted local SVG references.
- Install Go explicitly in macOS CI for the pinned OSS reference build.

- Explicitly return accepted sockets to blocking mode on nonblocking listeners, preventing intermittent macOS HTTP 400 responses before request data arrives.
- Read a complete bounded health status line instead of assuming the first TCP read contains it.
- Use the platform C character type and GLib allocation cleanup in the locally patched libvips binding, including unsigned C char on Linux ARM64.

### Security

- Enforce allowed-source patterns on every HTTP redirect and on normalized initial HTTP paths, preventing literal `.` and `..` segments from escaping an allowed path prefix. Relative redirects that stay within the allowed prefix remain supported.

- Reject active foreign XML namespaces in SVG passthrough and remove them during sanitization; include an XHTML object regression alongside scripts/styles/external references.

- Bound native child lifetime, pipes, frame totals and encoding attempts; remove secrets from child environments and reject external/active SVG resources.
- Preserve host/public-address checks in cloud SDK transport, use conditional object reads and reject symlinks throughout nested local paths.

## [0.1.1] - 2026-11-08

### Security

- Bound cumulative DEFLATE, progressive JPEG, TIFF, SVG and filtered-resize work. These limits can reject otherwise valid, expensive inputs.
- Reuse immutable DEFLATE tables and bound GIF palette probing without caching image bodies.
- Restrict unsigned Host headers, preserve short overload deadlines and enforce watermark limits during the actual file read.
- Clarify libcurl callback ownership and validate Linux C/Rust ABI values for both container architectures.
- Scan and smoke-test the exact platform manifests promoted to release tags, preserving provenance and SBOM descriptors.

## [0.1.0] - 2026-11-08

### Added

- Initial public Rust image transformation server, custom codecs, signed URLs, explicit source-host allowlists and bounded local-file access.
- Linux AMD64/ARM64 Docker images, MIT licensing and deployment documentation.
- Historical CPU, loopback HTTP and RAM comparisons with their quality and environment limitations. This is not full imgproxy compatibility.

[Unreleased]: https://github.com/lansbe/pixstride/compare/v0.9.0...HEAD
[0.9.0]: https://github.com/lansbe/pixstride/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/lansbe/pixstride/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/lansbe/pixstride/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/lansbe/pixstride/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/lansbe/pixstride/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/lansbe/pixstride/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/lansbe/pixstride/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/lansbe/pixstride/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/lansbe/pixstride/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/lansbe/pixstride/releases/tag/v0.1.0
