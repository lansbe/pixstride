# Additional third-party notices

The separate allocator diagnostic probes use the C mimalloc 3.3.2 source bundled with development dependency [libmimalloc-sys 0.1.49](https://crates.io/crates/libmimalloc-sys/0.1.49), under the MIT license. The service retains System allocation and does not link these components in its release dependency graph. This file accompanies diagnostic images in `/usr/share/doc/pixstride/`. The wrapper notice below also retains the attribution for historical mimalloc development comparisons.

## Native JPEG decoder

The Linux image rebuilds Ubuntu’s libjpeg-turbo source with changes to progressive AC refinement and sequential entropy decoding for both retained and discarded coefficients. Sequential Huffman decoding consumes blocks outside the horizontal crop without materializing their coefficients. A discarded block can consume trailing amplitude bits in the same lookup as the last complete symbol. A separate short-prefix table decodes the DC difference for eligible sequential scans. The paired lookup stores common signed amplitudes in a compact table and sends larger amplitudes to the regular decoder. The matching distribution source, build script, patches, and upstream license notices are included in `/usr/share/doc/pixstride/jpeg/`.

## Native mimalloc 3.3.2

```text
MIT License

Copyright (c) 2018-2025 Microsoft Corporation, Daan Leijen

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Rust mimalloc and libmimalloc-sys wrappers

```text
Copyright 2019 Octavian Oncescu

Permission is hereby granted, free of charge, to any
person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the
Software without restriction, including without
limitation the rights to use, copy, modify, merge,
publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software
is furnished to do so, subject to the following
conditions:

The above copyright notice and this permission notice
shall be included in all copies or substantial portions
of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.
```

## WebP codec library

The Linux image rebuilds the Ubuntu source package corresponding to the installed
`libwebp7`. Pixstride batches VP8 arithmetic output and skips repeated histogram
populations during lossless encoding. Color-transform candidates for a tile share the accumulated red or blue histogram costs. ARM64 and SSE2 implementations select nonempty tile bins eight at a time. The entropy estimator derives short Huffman streak lengths from the total number of zero and nonzero bins. When merging histograms, it tracks the
occupied range of each channel and reuses the prefix-code costs. At maximum
lossless quality, methods 1 through 4 group similar histograms before the final
search when the image contains enough distinct histograms. The alpha decoder also stores plain green residuals as one byte per pixel when the other Huffman alphabets are constant and the color cache is disabled. The lossy encoder uses the quantizer’s
empty-block flags for reconstruction and rate estimates. For fixed-quality lossy
method 4 at qualities from 50 up to 100 exclusive, it scores nearby predictors
after a preliminary squared-error comparison. The horizontal rescaler
groups source samples while preserving fixed-point rounding. On ARM64 the RGB
decoder shares horizontal sampling positions between matching planes and gathers up to 64 source bytes for four output pixels. On AMD64 processors with AVX-512 VBMI and VNNI, the decoder also gathers and accumulates planar samples with the same fixed-point rounding. The lossy decoder
retains unread alpha rows and filter history for supported output callbacks. Incremental decoding
remaps the final token partition after its bit reader is initialized. The Debian source and patches, Pixstride
patches, build script, BSD license and patent grant accompany the library under
`/usr/share/doc/pixstride/webp/`. Ubuntu supplies the shared SharpYUV library.

## Native AVIF and HEIC codec libraries

The Docker image dynamically links libheif 1.23.7 (LGPL-3.0) and
Alliance for Open Media libaom 3.15.3 (BSD-2-Clause and AOM Patent License 1.0).
Their exact source archives, SHA256 checksums, license and patent texts, source
URLs and rebuild script are included under `/usr/share/doc/pixstride/codecs/`.
The build script also remains available in this repository at
`scripts/build_native_codecs.sh`. Headers and the build SDK are excluded from
the runtime image. Replaceable shared libraries live in `/opt/pixstride-codecs/lib/`.

- libheif source: https://github.com/strukturag/libheif/releases/tag/v1.23.7
- AOM source commit: https://aomedia.googlesource.com/aom/+/b141d9c45db236335351c8a4b2a14b3ade27c937

The Linux build quantizes four adjacent weighted AV1 transform coefficients together on ARM64 and x86-64. The AOM patch and its scalar differential test accompany the source archive.

libheif registers dav1d and AOM for AV1 and x265/libde265 for HEVC internally.
The Linux build includes a Pixstride modification dated 2026-11-29 to the
libheif dav1d adapter. It uses one codec thread when the caller leaves the count
unspecified. A second change pairs adjacent pixels in the full-range YCbCr 4:2:0 to RGB24 conversion and retains per-channel rounding and clipping. The patch and checksum accompany libheif's original source under
`/usr/share/doc/pixstride/codecs/`.

Ubuntu supplies `libdav1d7` (BSD-2-Clause, VideoLAN and dav1d authors). The
package copyright and license notices are in `/usr/share/doc/libdav1d7/copyright`.
The ARM64 image rebuilds the matching Ubuntu source with an inline buffered
reader for AV1 coefficient signs. The decoder refills through its existing
entropy DSP. Its source archives, patch, build script, comparison test and BSD
license are in `/usr/share/doc/pixstride/dav1d/`. AMD64 loads Ubuntu’s binary.
The codec runtime check records the package version and loaded library SHA-256.
[Ubuntu dav1d package and source](https://packages.ubuntu.com/resolute/libdav1d7).

The x265, libde265 and libsharpyuv shared libraries remain Ubuntu
packages, with their distribution copyright and license notices retained under
`/usr/share/doc/`. These libraries are separate from Pixstride's MIT-licensed
Rust implementation.

## Native libvips and Quantizr

The Docker image dynamically links libvips 8.18.7 (LGPL-2.1) and
Quantizr 1.4.3 (MIT, Sergey Alexandrovich). Quantizr supplies the general PNG
palette quantization backend. libvips and its modules are rebuilt together;
the build applies `libvips-operation-work.patch` to bypass operation-cache bookkeeping when its entry limit is zero, allocate aligned reduction coefficients in contiguous blocks and reuse uncoded inputs during resampling, and accumulate vertical integer reductions in bounded strips. Premultiplied RGBA run sources can average constant spans before expanding the output strip. On Linux ARM64 with I8MM and AMD64 with AVX-512 VNNI, common horizontal kernels split their fixed-point weights into signed bytes for exact dot products. On ARM64, vertical byte reductions use widening multiplies across sixteen adjacent samples. Common packed band layouts use fixed-stride copies for extraction and joining. Sharpening three- and four-band images shares a bounded window of LabS tiles between luminance and chroma consumers. Linear RGB conversion initializes its lookup table once per row. Standard D65 Lab conversion uses precomputed reciprocals with binary32 input and round-to-nearest arithmetic. Normalized signed-short convolutions accumulate adjacent samples together with exact integer rounding. Packed pixel rotations use short fixed-size copies and blocked transposes. Single-page GIF and HEIF loads read from the decoded canvas or plane. HEIF frames of 524,288 pixels or more can be decoded on the number of codec threads the server allows. On AMD64 processors with AVX-512 VBMI and BW, the loader converts 32 planar full-range BT.601 pixels at a time and uses the scalar path for odd boundaries and tails. The GIF decoder expands uniform runs and reuses already decoded phrase prefixes on the first opaque canvas. Opaque GIF rows can pack multiple RGB pixels at a time. A complete opaque first frame covering the canvas can decode directly into a packed RGB allocation. Large opaque frames retain palette indices and expand only requested regions to RGB. Native objects allocate stable argument instances in one block. Still WebP can decode into its final memory buffer. The SVG loader reuses an exclusively owned header document when reopening the same immutable source at a different scale. For validated static geometry, the loader can also read the intrinsic pixel dimensions from the memory source and defer librsvg until pixels are requested. The source and target registries reuse sorted codec descriptors. Small still HEIF images can render into the encoder plane. Still WebP can import a complete output strip and omit remuxing when there are no metadata chunks. The Quantizr patch packs neighbor indices into single bytes and retains their distance bounds in a contiguous table. The patch is distributed with libvips under its LGPL-2.1 terms. All native format capabilities are checked before packaging.

The libvips patch reuses four horizontally filtered rows for axis-aligned bicubic enlargement of unsigned-byte images. Normalized signed-short convolution uses exact fixed-point NEON and SSE2 paths for eligible kernels. The libvips patch also shares the default sharpening table when the caller uses round-to-nearest.

Pixstride applies `quantizr-palette-search.patch` to reuse a nearby palette entry when its distance proves it is the unique nearest color. During clustering and dithered remapping, a previous assignment and distances to nearby palette centers can establish a unique nearest color. Uncertain matches use the original search tree. Leaf searches retain the original order for ties. During palette construction, the quantizer reuses an upper bound on the priority of each unsplit cluster and preserves the selection order for equal scores.

Exact corresponding source archives, the downstream patches, checksums, license texts, upstream source
URLs and `scripts/build_native_vips.sh` are included under
`/usr/share/doc/pixstride/vips/`. Development headers and tools stay in build
stages. Runtime libraries and modules live in `/opt/pixstride-codecs/lib/`.

- libvips source: https://github.com/libvips/libvips/releases/tag/v8.18.7
- Quantizr source commit: https://github.com/DarthSim/quantizr/tree/cfb26aaf3039ac1179d42a66cc7988c8c6feeba9


The private Linux libvips build resolves its librsvg backend on first use.
Raster inputs and SVGs handled entirely by the bounded geometry renderer
can run without mapping librsvg or its image loader dependencies.

## ThorVG

The Linux image uses ThorVG 1.1.4 (MIT, ThorVG Project) for static SVG geometry.
Its CPU renderer is built with the SVG loader, file access disabled, and a patch
that preserves fractional edge coverage on axis-aligned rectangles. ARM NEON batches pairs of pixels for translucent spans while retaining the original blend rounding at each endpoint. The runtime
contains the license, upstream source, patch, and build inputs under
`/usr/share/doc/pixstride/svg/`. [Upstream release](https://github.com/thorvg/thorvg/releases/tag/v1.1.4)
