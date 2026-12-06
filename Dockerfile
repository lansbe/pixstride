FROM rust:1.100.0-slim-trixie@sha256:6f14b2b4b278ec0d50aa1d69541c304ce0f95e0f6268487aa9924af1c2e9aebe AS toolchain
FROM ubuntu:26.04@sha256:d66b366dac61b575bee2aef07e9c26e8070096fbe84a3d4d3eb0da069b5d76db AS codecs-build
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates cmake curl git libdav1d-dev libde265-dev libsharpyuv-dev libx265-dev ninja-build nasm pkg-config \
    && rm -rf /var/lib/apt/lists/*
COPY scripts/build_native_codecs.sh /usr/local/bin/build-native-codecs
COPY scripts/libheif-dav1d-threads.patch scripts/libaom-matrix-quantization.patch .github/checks/abi/aom_matrix_check.c /usr/local/bin/
RUN sh /usr/local/bin/build-native-codecs /opt/pixstride-codecs
COPY .github/checks/abi/avif_decoder.c /tmp/avif_decoder.c
RUN --network=none export PKG_CONFIG_PATH=/opt/pixstride-codecs/lib/pkgconfig LD_LIBRARY_PATH=/opt/pixstride-codecs/lib \
    && cc -std=c11 -Wall -Wextra -Werror /tmp/avif_decoder.c $(pkg-config --cflags --libs libheif) -o /tmp/avif_decoder \
    && /tmp/avif_decoder /tmp/decoder-probe.avif && rm /tmp/avif_decoder /tmp/decoder-probe.avif

COPY scripts/build_native_webp.sh scripts/libwebp-encoder-work.patch scripts/libwebp-tile-entropy.patch scripts/libwebp-histogram-ranges.patch scripts/libwebp-lossless-clustering.patch scripts/libwebp-planar-rescaler.patch scripts/libwebp-alpha-rows.patch .github/checks/abi/webp_alpha_rows_check.c .github/checks/abi/webp_histogram_check.c .github/checks/abi/webp_tile_entropy_check.c .github/checks/abi/webp_prediction_check.c .github/checks/abi/webp_writer_check.c .github/checks/abi/webp_rescaler_check.c /usr/local/bin/
RUN sh /usr/local/bin/build_native_webp.sh /opt/pixstride-codecs
COPY scripts/build_native_jpeg.sh scripts/libjpeg-progressive-refinement.patch scripts/libjpeg-discarded-blocks.patch scripts/libjpeg-paired-coefficients.patch scripts/libjpeg-symbol-counts.patch scripts/jpeg_refinement_mask.h .github/checks/abi/jpeg_refinement_check.c /usr/local/bin/
RUN sh /usr/local/bin/build_native_jpeg.sh /opt/pixstride-codecs
COPY scripts/build_native_dav1d.sh scripts/dav1d-coefficient-sign.patch .github/checks/abi/dav1d_sign_check.c /usr/local/bin/
RUN sh /usr/local/bin/build_native_dav1d.sh /opt/pixstride-codecs

FROM ubuntu:26.04@sha256:d66b366dac61b575bee2aef07e9c26e8070096fbe84a3d4d3eb0da069b5d76db AS vips-build
COPY --from=toolchain /usr/local/cargo /usr/local/cargo
COPY --from=toolchain /usr/local/rustup /usr/local/rustup
ENV CARGO_HOME=/usr/local/cargo RUSTUP_HOME=/usr/local/rustup PATH=/usr/local/cargo/bin:$PATH
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates libcurl4-openssl-dev libssl-dev openssl pkg-config libvips-dev libjxl-dev \
    libdav1d7 libde265-0 libx265-215 libsharpyuv0 python3 fonts-dejavu-core \
    && rm -rf /var/lib/apt/lists/* && rustup component add rustfmt clippy
COPY --from=codecs-build /opt/pixstride-codecs/ /opt/pixstride-codecs/
ENV LD_LIBRARY_PATH=/opt/pixstride-codecs/lib PKG_CONFIG_PATH=/opt/pixstride-codecs/lib/pkgconfig
RUN apt-get update && apt-get install -y --no-install-recommends \
    meson ninja-build cbindgen git curl libdav1d-dev libde265-dev libx265-dev libsharpyuv-dev \
    && rm -rf /var/lib/apt/lists/*
COPY scripts/build_native_vips.sh /usr/local/bin/build-native-vips
COPY scripts/libvips-operation-work.patch scripts/quantizr-palette-search.patch .github/checks/abi/reduceh_dot_check.cpp .github/checks/abi/xyz_d65_check.c .github/checks/abi/heif_rgb_check.c /usr/local/bin/
RUN sh /usr/local/bin/build-native-vips /opt/pixstride-codecs
ENV VIPS_PLUGIN_PATH=/opt/pixstride-codecs/lib/vips-modules-8.18

COPY .github/checks/abi/svg_deferred.c /tmp/svg_deferred.c
RUN --network=none cc -std=c11 -Wall -Wextra -Werror /tmp/svg_deferred.c $(pkg-config --cflags --libs vips) -ldl -o /tmp/svg_deferred \
    && /tmp/svg_deferred && rm /tmp/svg_deferred /tmp/svg_deferred.c

COPY .github/checks/abi/gray_reduce.c /tmp/gray_reduce.c
RUN --network=none cc -std=c11 -Wall -Wextra -Werror /tmp/gray_reduce.c $(pkg-config --cflags --libs vips) -o /tmp/gray_reduce \
    && /tmp/gray_reduce && rm /tmp/gray_reduce /tmp/gray_reduce.c

COPY .github/checks/abi/bicubic_region_check.c .github/checks/abi/band_layout_check.c .github/checks/abi/short_convolution_check.c .github/checks/abi/vertical_reduce_check.c .github/checks/abi/vertical_shrink_check.c /tmp/
RUN --network=none set -eu; for probe in bicubic_region_check band_layout_check short_convolution_check vertical_reduce_check vertical_shrink_check; do \
        cc -O2 -std=c11 -Wall -Wextra -Werror "/tmp/$probe.c" $(pkg-config --cflags --libs vips) -o "/tmp/$probe"; \
        "/tmp/$probe"; rm "/tmp/$probe" "/tmp/$probe.c"; \
    done

COPY .github/checks/abi/packed_rotation.c /tmp/packed_rotation.c
RUN --network=none cc -std=c11 -Wall -Wextra -Werror /tmp/packed_rotation.c $(pkg-config --cflags --libs vips) -o /tmp/packed_rotation \
    && /tmp/packed_rotation && rm /tmp/packed_rotation /tmp/packed_rotation.c

COPY .github/checks/abi/heif_regions.c /tmp/heif_regions.c
RUN --network=none cc -std=c11 -Wall -Wextra -Werror /tmp/heif_regions.c $(pkg-config --cflags --libs vips libheif) -o /tmp/heif_regions \
    && /tmp/heif_regions /tmp/region-probe.avif && rm /tmp/heif_regions /tmp/region-probe.avif /tmp/heif_regions.c

FROM vips-build AS vector-build
COPY scripts/build_native_svg.sh scripts/thorvg-fractional-rectangle.patch /src/
COPY src/processing/native/svg_geometry.c .github/checks/abi/svg_bands_check.c /src/
RUN sh /src/build_native_svg.sh /vector-runtime

FROM ubuntu:26.04@sha256:d66b366dac61b575bee2aef07e9c26e8070096fbe84a3d4d3eb0da069b5d76db AS codec-runtime
# The base image includes Pebble, while Pixstride is the runtime entry point.
RUN apt-get update && apt-get upgrade -y && apt-get install -y --no-install-recommends \
    libcurl4t64 ca-certificates libvips42t64 libdav1d7 libde265-0 libx265-215 libsharpyuv0 fonts-dejavu-core \
    && test -s /usr/share/doc/libdav1d7/copyright \
    && rm -f /usr/bin/pebble \
    && rm -rf /var/lib/apt/lists/*
COPY --from=codecs-build /runtime/lib/ /opt/pixstride-codecs/lib/
COPY --from=codecs-build /runtime/share/ /usr/share/
COPY --from=vips-build /vips-runtime/lib/ /opt/pixstride-codecs/lib/
COPY --from=vips-build /vips-runtime/share/ /usr/share/
COPY --from=vector-build /vector-runtime/lib/ /opt/pixstride-codecs/lib/
COPY --from=vector-build /vector-runtime/share/ /usr/share/
COPY scripts/build_native_vips.sh /usr/share/doc/pixstride/vips/build_native_vips.sh
COPY scripts/build_native_codecs.sh /usr/share/doc/pixstride/codecs/build_native_codecs.sh
COPY THIRD_PARTY_NOTICES.md /usr/share/doc/pixstride/THIRD_PARTY_NOTICES.md
ENV LD_LIBRARY_PATH=/opt/pixstride-codecs/lib VIPS_PLUGIN_PATH=/opt/pixstride-codecs/lib/vips-modules-8.18

FROM codec-runtime AS codec-runtime-check
USER root
RUN apt-get update && apt-get install -y --no-install-recommends python3 && rm -rf /var/lib/apt/lists/*
COPY scripts/native_codecs_check.py /checks/scripts/native_codecs_check.py
COPY .github/checks/project/test_native_codecs.py /checks/.github/checks/project/test_native_codecs.py
RUN PIXSTRIDE_CODEC_TEST_PREFIX=/opt/pixstride-codecs python3 -m unittest discover -s /checks/.github/checks/project -p test_native_codecs.py -v \
    && python3 /checks/scripts/native_codecs_check.py > /codec-check.json

FROM vips-build AS compile
COPY --from=vector-build /vector-runtime/lib/ /opt/pixstride-codecs/lib/
RUN test -s /opt/pixstride-codecs/lib/libpixstride-svg.so.1
WORKDIR /build
COPY Cargo.toml Cargo.lock build.rs ./
COPY vendor ./vendor
COPY src ./src
COPY .github/checks/abi/ .github/checks/abi/
COPY scripts/native_codecs_check.py ./scripts/
ENV RUSTFLAGS="--remap-path-prefix=/build=/src"
RUN cargo fetch --locked
RUN --network=none python3 scripts/native_codecs_check.py \
    && sh .github/checks/abi/run-abi-check.sh . \
    && cargo fmt --check \
    && cargo clippy --locked --offline -- -D warnings \
    && cargo test --locked --offline \
    && cargo clippy --all-features --locked --offline -- -D warnings \
    && cargo test --all-features --locked --offline \
    && cargo build --release --all-features --locked --offline \
    && nm -D --defined-only target/release/pixstride | awk '$3 ~ /^(mi_|malloc$|calloc$|realloc$|reallocarray$|free$|cfree$|posix_memalign$|aligned_alloc$|memalign$|valloc$|pvalloc$|strdup$|strndup$|malloc_usable_size$)/ { bad=1 } END { exit(bad) }'
FROM compile AS build
# Compile only the final crate twice. LTO keeps HTTP/cloud libraries in the
# server and codec libraries in the worker. Both use the same feature set.
RUN --network=none mkdir -p /package \
    && cargo rustc --release --all-features --locked --offline -- --cfg pixstride_packaged_worker \
    && install -m 755 target/release/pixstride /package/pixstride-codecs \
    && cargo rustc --release --all-features --locked --offline -- --cfg pixstride_packaged_service \
    && install -m 755 target/release/pixstride /package/pixstride
COPY scripts/native_check.py scripts/native_pool_check.py scripts/image_fixtures.py scripts/server_check.py scripts/source_check.py scripts/compatibility.py scripts/telemetry_check.py scripts/config_check.py scripts/s3_crypto_check.py ./scripts/
RUN --network=none python3 scripts/native_check.py --binary /package/pixstride \
    && python3 scripts/native_pool_check.py --binary /package/pixstride \
    && python3 scripts/telemetry_check.py --binary /package/pixstride \
    && python3 scripts/config_check.py --binary /package/pixstride \
    && python3 scripts/s3_crypto_check.py --binary /package/pixstride \
    && python3 scripts/server_check.py --binary /package/pixstride

FROM codec-runtime AS runtime
COPY --from=codec-runtime-check /codec-check.json /usr/share/doc/pixstride/codecs/runtime-check.json
COPY --from=build /package/ /usr/local/bin/
LABEL org.opencontainers.image.source="https://github.com/lansbe/pixstride" \
      org.opencontainers.image.licenses="MIT" \
      org.opencontainers.image.description="Bounded image transformation server written in Rust"
USER 65532:65532
ENV PIXSTRIDE_BIND=0.0.0.0 PIXSTRIDE_PORT=8080 MALLOC_ARENA_MAX=1 \
    MALLOC_MMAP_THRESHOLD_=4194304 MALLOC_TRIM_THRESHOLD_=4194304 GLIBC_TUNABLES=glibc.malloc.hugetlb=0
EXPOSE 8080
STOPSIGNAL SIGTERM
HEALTHCHECK --interval=30s --timeout=3s --start-period=3s --retries=3 CMD ["pixstride", "healthcheck"]
ENTRYPOINT ["pixstride"]
