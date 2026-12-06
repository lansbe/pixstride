#!/bin/sh
# Build the optional, CPU-only static geometry renderer for the Linux image.
set -eu
out=$1
src=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT HUP INT TERM
cd "$work"
url=https://github.com/thorvg/thorvg/releases/download/v1.1.4/thorvg-1.1.4.tar.xz
curl --fail --location --retry 3 --proto '=https' --tlsv1.2 "$url" -o thorvg.tar.xz
printf '%s  thorvg.tar.xz\n' b448d88a005173e56d668d7baa08925b65569589226f73f2146775b0f796ce6c | sha256sum --check
tar xf thorvg.tar.xz
cd thorvg-1.1.4
git apply "$src/thorvg-fractional-rectangle.patch"
flags="-D_FORTIFY_SOURCE=3 -fstack-protector-strong -ffile-prefix-map=$work=/usr/src/pixstride-svg"
meson setup ../build --buildtype=release --default-library=static \
    "-Dcpp_args=$flags" -Dengines=cpu -Dloaders=svg -Dsavers= -Dbindings=capi \
    -Dfile=false -Dthreads=false -Dextra= -Dpartial=false -Dtools= -Dtests=false
meson compile -C ../build -j 2
mkdir -p "$out/lib" "$out/share/doc/pixstride/svg"
cc -O3 -std=c11 -fPIC -fvisibility=hidden -Wall -Wextra -Werror $flags \
    -I src/bindings/capi -c "$src/svg_geometry.c" -o ../geometry.o
c++ -shared -Wl,-z,defs,-z,relro,-z,now,--exclude-libs,ALL \
    -Wl,-soname,libpixstride-svg.so.1 -o "$out/lib/libpixstride-svg.so.1" \
    ../geometry.o ../build/src/libthorvg-1.a -lpthread -lm
strip --strip-unneeded "$out/lib/libpixstride-svg.so.1"
# The renderer draws in bands: every banded render must equal a single pass.
cc -O2 -std=c11 -Wall -Wextra -Werror -I src/bindings/capi -c "$src/svg_bands_check.c" -o ../bands-check.o
c++ ../bands-check.o ../geometry.o ../build/src/libthorvg-1.a -lpthread -lm -o ../bands-check
../bands-check
cp LICENSE "$out/share/doc/pixstride/svg/ThorVG-LICENSE"
cp ../thorvg.tar.xz "$src"/build_native_svg.sh "$src"/svg_geometry.c "$src"/svg_bands_check.c \
    "$src"/thorvg-fractional-rectangle.patch "$out/share/doc/pixstride/svg/"
