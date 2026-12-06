#!/bin/sh
# Use the installed Ubuntu JPEG ABI and its matching distribution source.
set -eu
prefix=${1:-/opt/pixstride-codecs}
script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT HUP INT TERM
cd "$work"
sed 's/^Types: deb$/Types: deb deb-src/' /etc/apt/sources.list.d/ubuntu.sources > ubuntu.sources
apt_source() {
    apt-get -o "Dir::Etc::sourcelist=$work/ubuntu.sources" -o Dir::Etc::sourceparts=- "$@"
}
apt_source update
apt_source install -y --no-install-recommends libjpeg-turbo8
version=$(dpkg-query -W -f='${source:Version}' libjpeg-turbo8)
apt_source source --download-only --only-source "libjpeg-turbo=$version"
dpkg-source -x ./*.dsc source
(cd source && git apply "$script_dir/libjpeg-progressive-refinement.patch" "$script_dir/libjpeg-discarded-blocks.patch" &&
    git apply "$script_dir/libjpeg-paired-coefficients.patch" "$script_dir/libjpeg-symbol-counts.patch")
cp "$script_dir/jpeg_refinement_mask.h" source/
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
    -DWITH_JPEG8=ON -DWITH_TURBOJPEG=OFF -DENABLE_SHARED=ON -DENABLE_STATIC=OFF
cmake --build build --target jpeg cjpeg djpeg --parallel 2
cc -O2 -std=c11 -Wall -Wextra -Werror -DBITS_IN_JSAMPLE=8 -I "$script_dir" \
    "$script_dir/jpeg_refinement_check.c" -o mask-check
./mask-check
system=$(dpkg-query -L libjpeg-turbo8 | awk '/\/libjpeg\.so\.8$/ { print; exit }')
test -f "$system"
for mode in progressive restarted custom; do
    case $mode in
        progressive) set -- -progressive ;;
        restarted) set -- -progressive -restart 3B -grayscale ;;
        custom) set -- -scans source/testimages/test.scan ;;
    esac
    LD_PRELOAD="$system" build/cjpeg "$@" -outfile input.jpg source/testimages/testorig.ppm
    LD_PRELOAD="$system" build/djpeg -outfile original.ppm input.jpg
    LD_PRELOAD="$work/build/libjpeg.so.8" build/djpeg -outfile private.ppm input.jpg
    cmp original.ppm private.ppm
done
# Exercise skipped ACs in full, partial and 1/8-sized IDCT blocks with
# default and image-specific Huffman tables. Keep real block boundaries.
awk 'BEGIN {print "P3\n512 379\n255"; for (y=0;y<379;y++) for (x=0;x<512;x++) \
    print (x*37+y)%256,(x+7*y*y)%256,(x*y+13)%256}' > large.ppm
for tables in standard optimized restarted high_quality arithmetic progressive; do
    quality=92
    set --
    case $tables in
        optimized) set -- -optimize ;;
        restarted) set -- -restart 3B ;;
        arithmetic) set -- -arithmetic -restart 2B ;;
        progressive) set -- -progressive -restart 2B ;;
        high_quality) quality=100; set -- -sample 1x1 ;;
    esac
    LD_PRELOAD="$system" build/cjpeg "$@" -quality "$quality" -outfile input.jpg large.ppm
    for geometry in thumbnail partial crop right_edge scaled_crop full; do
        case $geometry in
            thumbnail) set -- -scale 1/8 ;;
            partial) set -- -scale 3/8 ;;
            right_edge) set -- -crop 13x15+499+364 ;;
            scaled_crop) set -- -scale 3/8 -crop 7x13+139+51 ;;
            crop) set -- -crop 73x59+55+51 ;;
            full) set -- ;;
        esac
        LD_PRELOAD="$system" build/djpeg "$@" -outfile original.ppm input.jpg
        LD_PRELOAD="$work/build/libjpeg.so.8" build/djpeg "$@" -outfile private.ppm input.jpg
        cmp original.ppm private.ppm
    done
done
# Fitted Huffman tables come from symbol counts. The private library counts
# another way: every optimized file must equal the distribution's byte for byte.
for image in source/testimages/testorig.ppm large.ppm; do
    for quality in 1 5 25 50 75 83 94 100; do
        for mode in plain full wide gray restarted single; do
            case $mode in
                plain) set -- ;;
                full) set -- -sample 1x1 ;;
                wide) set -- -sample 2x1 ;;
                gray) set -- -grayscale ;;
                restarted) set -- -restart 3B ;;
                single) set -- -restart 1 ;;
            esac
            LD_PRELOAD="$system" build/cjpeg -optimize -quality "$quality" "$@" -outfile original.jpg "$image" 2>/dev/null
            LD_PRELOAD="$work/build/libjpeg.so.8" build/cjpeg -optimize -quality "$quality" "$@" -outfile private.jpg "$image" 2>/dev/null
            cmp original.jpg private.jpg
        done
    done
done
real=$(basename "$(readlink -f build/libjpeg.so.8)")
install -m 755 "build/$real" "$prefix/lib/$real"
ln -sf "$real" "$prefix/lib/libjpeg.so.8"
printf '%s\n' "$version" > "$prefix/lib/pixstride-jpeg-version"
cp -a "$prefix/lib/$real" "$prefix/lib/libjpeg.so.8" "$prefix/lib/pixstride-jpeg-version" /runtime/lib/
doc=/runtime/share/doc/pixstride/jpeg
mkdir -p "$doc"
cp ./*.dsc ./*.tar.* source/LICENSE.md source/README.ijg "$script_dir/jpeg_refinement_mask.h" \
    "$script_dir/libjpeg-progressive-refinement.patch" "$script_dir/libjpeg-discarded-blocks.patch" \
    "$script_dir/libjpeg-paired-coefficients.patch" "$script_dir/libjpeg-symbol-counts.patch" \
    "$script_dir/jpeg_refinement_check.c" "$0" "$doc/"
(cd "$doc" && sha256sum ./*.dsc ./*.tar.* libjpeg-progressive-refinement.patch libjpeg-discarded-blocks.patch libjpeg-paired-coefficients.patch libjpeg-symbol-counts.patch jpeg_refinement_mask.h > SHA256SUMS)
