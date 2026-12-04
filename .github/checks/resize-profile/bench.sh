#!/bin/sh
set -eu
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y --no-install-recommends -qq curl ca-certificates build-essential libhwy-dev libvips-dev meson ninja-build pkg-config
cd /tmp
curl --fail --location --retry 3 --silent --show-error https://github.com/libvips/libvips/releases/download/v8.18.7/vips-8.18.7.tar.xz -o vips.tar.xz
echo '5baaead3b0bb20ffdb9e9ff09aa9fda08620923df77b63b436654cb5e0b3bf94  vips.tar.xz' | sha256sum -c -
mkdir src
tar xf vips.tar.xz --strip-components=1 -C src
meson setup build src --buildtype=release -Dexamples=false -Dcplusplus=false -Ddocs=false -Dintrospection=disabled
object=libvips/resample/libresample.a.p/reduceh_hwy.cpp.o
ninja -C build -j2 "$object"
g++ -std=c++17 -O3 /probe/measure.cpp build/"$object" -lhwy -o probe
lscpu > /results/cpu.txt
dpkg-query -W g++ libhwy-dev > /results/packages.tsv
sha256sum vips.tar.xz /probe/measure.cpp /probe/dot-reduce.h build/"$object" >/results/versions.sha256
./probe >/results/measurements.tsv
