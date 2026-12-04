#!/bin/sh
set -eu
# The inline coefficient-reader path is qualified for the AArch64 entropy DSP.
[ "$(dpkg --print-architecture)" = arm64 ] || exit 0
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
apt_source install -y --no-install-recommends clang lld meson libdav1d7
version=$(dpkg-query -W -f='${source:Version}' libdav1d7)
apt_source source --download-only --only-source "dav1d=$version"
dpkg-source -x ./*.dsc source
(cd source && git apply "$script_dir/dav1d-coefficient-sign.patch")
CC=clang meson setup build source --buildtype=plain -Denable_tests=false -Denable_tools=false \
    -Db_lto=true -Db_lto_mode=thin '-Dc_args=-O3 -fno-semantic-interposition' '-Dc_link_args=-fuse-ld=lld'
meson compile -C build -j 2
clang -std=c11 -O2 -Wall -Wextra -Werror -fuse-ld=lld -Ibuild -Isource -Isource/include -Ibuild/include \
    "$script_dir/dav1d_sign_check.c" build/src/libdav1d.so.*.p/msac.c.o \
    build/src/libdav1d.so.*.p/arm_64_msac.S.o -o sign-check
./sign-check
real=$(basename "$(readlink -f build/src/libdav1d.so.7)")
install -m 755 "build/src/$real" "$prefix/lib/$real"
ln -sf "$real" "$prefix/lib/libdav1d.so.7"
printf '%s\n' "$version" > "$prefix/lib/pixstride-dav1d-version"
cp -a "$prefix/lib/$real" "$prefix/lib/libdav1d.so.7" "$prefix/lib/pixstride-dav1d-version" /runtime/lib/
doc=/runtime/share/doc/pixstride/dav1d
mkdir -p "$doc"
cp ./*.dsc ./*.tar.* source/COPYING "$script_dir/dav1d-coefficient-sign.patch" \
    "$script_dir/dav1d_sign_check.c" "$0" "$doc/"
(cd "$doc" && sha256sum ./*.dsc ./*.tar.* dav1d-coefficient-sign.patch > SHA256SUMS)
