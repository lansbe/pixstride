#!/bin/sh
# Runs inside ubuntu:26.04: the project's patched libjpeg, then the timings.
set -eu
apt-get update -qq
apt-get install -y -qq --no-install-recommends build-essential ca-certificates cmake git ninja-build nasm pkg-config dpkg-dev clang >/dev/null
cp /repo/scripts/build_native_jpeg.sh /repo/scripts/libjpeg-*.patch /repo/scripts/jpeg_refinement_mask.h /repo/.github/checks/abi/jpeg_refinement_check.c /usr/local/bin/
sh /usr/local/bin/build_native_jpeg.sh /opt/px > /tmp/jpeg-build.log 2>&1 || { tail -40 /tmp/jpeg-build.log; exit 1; }
cc --version | head -1
P=/opt/px
export LD_LIBRARY_PATH=$P/lib
cd /repo/.github/perf-lab/micro
F=/repo/src/processing/native/jpeg_fast.c
H="-Dpixstride_jpeg_fast=pixstride_jpeg_fast_every"
for cc in gcc clang; do
  $cc -O3 -c $H ft6.c -I$P/include -o /tmp/ft6_$cc.o
  $cc -O3 -fwrapv -c $F -o /tmp/fast_$cc.o
  $cc /tmp/ft6_$cc.o /tmp/fast_$cc.o -L$P/lib -ljpeg -o /tmp/own_$cc
done
gcc -O3 -fwrapv -c noidct.c -o /tmp/noidct.o && gcc /tmp/ft6_gcc.o /tmp/noidct.o -L$P/lib -ljpeg -o /tmp/own_noidct
# the distribution's library, for the difference the project's patches make
gcc /tmp/ft6_gcc.o /tmp/fast_gcc.o -ljpeg -o /tmp/own_gcc_stock
for f in v3-photo-jpeg-4004x3003.jpg v3-photo-jpeg-2404x1803.jpg v3-photo-jpeg-604x453.jpg v3-oriented-jpeg-4004x3003.jpg v3-earth-progressive-1001x1001.jpg v3-earth-progressive-601x601.jpg; do
  for b in own_gcc own_clang own_noidct; do
    echo "== $f $b (patched libjpeg)"
    /tmp/$b /corpus/$f 300 | grep -E "full|mismatches|mutations"
  done
  echo "== $f own_gcc (stock libjpeg)"
  LD_LIBRARY_PATH= /tmp/own_gcc_stock /corpus/$f 0 | grep -E "full|mismatches"
done
