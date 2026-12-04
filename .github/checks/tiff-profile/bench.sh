#!/bin/sh
set -eu
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends build-essential ca-certificates curl libisal-dev python3-pil
mkdir /tmp/codec && cd /tmp/codec
curl -fsS --retry 3 https://static.crates.io/crates/libdeflate-sys/libdeflate-sys-1.26.1.crate -o source.crate
echo 'd7870e5fbd2766179a937c725fb11f4ca0ef025d982beb61bd3ce755425bd19c  source.crate' | sha256sum -c -
tar xf source.crate
src=libdeflate-sys-1.26.1/libdeflate
cc -O3 -fPIC -ffunction-sections -fdata-sections -I"$src" -c "$src"/lib/arm/cpu_features.c -o arm.o
cc -O3 -fPIC -ffunction-sections -fdata-sections -I"$src" -c "$src"/lib/x86/cpu_features.c -o x86.o
for unit in adler32 crc32 deflate_compress deflate_decompress gzip_compress gzip_decompress utils zlib_compress zlib_decompress; do
  cc -O3 -fPIC -ffunction-sections -fdata-sections -I"$src" -c "$src/lib/$unit.c" -o "$unit.o"
done
ar crs libdeflate.a ./*.o
cc -std=gnu11 -Wall -Wextra -Werror -O3 -I "$src" /probe/measure.c libdeflate.a -lisal -o measure
python3 /probe/fixtures.py /corpus /tmp/streams
lscpu > /results/cpu.txt
dpkg-query -W gcc libisal-dev > /results/packages.tsv
sha256sum source.crate /corpus/manifest.json /corpus/v3-photo-tiff-*.tiff > /results/hashes.txt
for file in /tmp/streams/*.bin; do
  ./measure "$file" >> /results/raw.txt
done
