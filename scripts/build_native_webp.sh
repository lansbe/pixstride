#!/bin/sh
# Rebuild the installed Ubuntu libwebp source with Pixstride’s encoder and rescaler changes.
set -eu
prefix=${1:-/opt/pixstride-codecs}
script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT HUP INT TERM
cd "$work"
# Reuse Ubuntu's configured mirror, suites and signing key for source packages.
sed 's/^Types: deb$/Types: deb deb-src/' /etc/apt/sources.list.d/ubuntu.sources > ubuntu.sources
apt_source() {
    apt-get -o "Dir::Etc::sourcelist=$work/ubuntu.sources" -o Dir::Etc::sourceparts=- "$@"
}
apt_source update
apt_source install -y --no-install-recommends libwebp7
version=$(dpkg-query -W -f='${source:Version}' libwebp7)
apt_source source --download-only --only-source "libwebp=$version"
dpkg-source -x ./*.dsc source
(cd source && git apply "$script_dir/libwebp-encoder-work.patch" &&
    git apply "$script_dir/libwebp-prediction-search.patch" &&
    git apply "$script_dir/libwebp-tile-entropy.patch" &&
    git apply "$script_dir/libwebp-histogram-ranges.patch" &&
    git apply "$script_dir/libwebp-lossless-clustering.patch" &&
    git apply "$script_dir/libwebp-planar-rescaler.patch" &&
    git apply "$script_dir/libwebp-alpha-rows.patch")
compiler=cc
lto=-flto=2
link_lto=$lto
if [ "$(dpkg --print-architecture)" = arm64 ]; then
    apt_source install -y --no-install-recommends clang lld
    compiler=clang
    lto=-flto=thin
    link_lto="-flto=thin -fuse-ld=lld"
fi
CC="$compiler" cmake -S source -B build -G Ninja -DCMAKE_BUILD_TYPE=Release \
    "-DCMAKE_C_FLAGS_RELEASE=-O3 -DNDEBUG -fno-semantic-interposition $lto" \
    "-DCMAKE_SHARED_LINKER_FLAGS=$link_lto -Wl,-Bsymbolic-functions" \
    -DBUILD_SHARED_LIBS=ON -DWEBP_BUILD_ANIM_UTILS=OFF -DWEBP_BUILD_CWEBP=OFF \
    -DWEBP_BUILD_DWEBP=OFF -DWEBP_BUILD_GIF2WEBP=OFF -DWEBP_BUILD_IMG2WEBP=OFF \
    -DWEBP_BUILD_VWEBP=OFF -DWEBP_BUILD_WEBPINFO=OFF -DWEBP_BUILD_WEBPMUX=OFF -DWEBP_BUILD_EXTRAS=OFF
cmake --build build --target webp --parallel 2
# Compare carry propagation and final bytes against the original one-bit writer.
cc -O2 -I source -ffunction-sections -fdata-sections -Wl,--gc-sections \
    "$script_dir/webp_writer_check.c" source/src/utils/bit_writer_utils.c source/src/utils/utils.c -o writer-check
./writer-check
cc -O2 -I source -ffunction-sections -fdata-sections -Wl,--gc-sections \
    "$script_dir/webp_rescaler_check.c" source/src/dsp/rescaler.c source/src/utils/rescaler_utils.c -o rescaler-check
./rescaler-check
cc -O2 -I source -ffunction-sections -fdata-sections -Wl,--gc-sections \
    "$script_dir/webp_tile_entropy_check.c" -lm -o tile-entropy-check
./tile-entropy-check
cc -O2 -I source -ffunction-sections -fdata-sections -Wl,--gc-sections \
    "$script_dir/webp_histogram_check.c" source/src/utils/utils.c -lm -o histogram-check
./histogram-check
cc -O2 -Wall -Wextra -Werror -I source/src "$script_dir/webp_prediction_check.c" -L build -l:libwebp.so.7 -o prediction-check
system=$(dpkg-query -L libwebp7 | awk '/\/libwebp\.so\.7$/ { print; exit }')
test -f "$system"
cc -std=c11 -O2 -Wall -Wextra -Werror -I source/src "$script_dir/webp_alpha_rows_check.c" "$system" -ldl -o alpha-rows-check
LD_PRELOAD="$system" ./alpha-rows-check "$work/build/libwebp.so.7"
LD_PRELOAD="$system" ./prediction-check > system.webp
LD_PRELOAD="$work/build/libwebp.so.7" ./prediction-check > private.webp
cmp system.webp private.webp
real=$(basename "$(readlink -f build/libwebp.so.7)")
install -m 755 "build/$real" "$prefix/lib/$real"
ln -sf "$real" "$prefix/lib/libwebp.so.7"
printf '%s\n' "$version" > "$prefix/lib/pixstride-webp-version"
cp -a "$prefix/lib/$real" "$prefix/lib/libwebp.so.7" "$prefix/lib/pixstride-webp-version" /runtime/lib/
doc=/runtime/share/doc/pixstride/webp
mkdir -p "$doc"
cp ./*.dsc ./*.tar.* "$doc/"
cp source/COPYING source/PATENTS "$script_dir/libwebp-encoder-work.patch" "$script_dir/libwebp-prediction-search.patch" "$script_dir/libwebp-tile-entropy.patch" "$script_dir/libwebp-histogram-ranges.patch" "$script_dir/libwebp-lossless-clustering.patch" "$script_dir/libwebp-planar-rescaler.patch" "$script_dir/libwebp-alpha-rows.patch" "$script_dir/webp_alpha_rows_check.c" "$script_dir/webp_histogram_check.c" "$script_dir/webp_tile_entropy_check.c" "$script_dir/webp_prediction_check.c" "$script_dir/webp_writer_check.c" "$script_dir/webp_rescaler_check.c" "$0" "$doc/"
(cd "$doc" && sha256sum ./*.dsc ./*.tar.* libwebp-encoder-work.patch libwebp-prediction-search.patch libwebp-tile-entropy.patch libwebp-histogram-ranges.patch libwebp-lossless-clustering.patch libwebp-planar-rescaler.patch libwebp-alpha-rows.patch > SHA256SUMS)
