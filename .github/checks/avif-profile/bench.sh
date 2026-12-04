#!/bin/sh
set -eu
export DEBIAN_FRONTEND=noninteractive
sed -i 's/^Types: deb$/Types: deb deb-src/' /etc/apt/sources.list.d/ubuntu.sources
apt-get update -qq
apt-get install -y -qq --no-install-recommends build-essential clang lld meson nasm libdav1d-dev dpkg-dev git python3
mkdir /tmp/dav && cd /tmp/dav
version=$(dpkg-query -W -f='${source:Version}' libdav1d7)
apt-get source --only-source --download-only "dav1d=$version"
dpkg-source -x ./*.dsc source
cc -O2 -std=gnu11 /probe/measure.c -ldav1d -o measure
(cd source && git apply /probe/sign.patch)
cp source/src/recon_tmpl.c /tmp/baseline-coeff.c
cp source/src/arm/64/msac.S /tmp/baseline-msac.S
for kind in packaged scheduling fixed scalar; do
  cp /tmp/baseline-coeff.c source/src/recon_tmpl.c
  cp /tmp/baseline-msac.S source/src/arm/64/msac.S
  if [ "$kind" = fixed ]; then python3 /probe/fixed.py; fi
  if [ "$kind" = scalar ]; then python3 /probe/scalar.py; fi
  flags="-O3 -fno-semantic-interposition"
  if [ "$kind" = scheduling ];then flags="$flags -mtune=neoverse-v3";fi
  dst=build
  if [ "$kind" = scheduling ];then dst=tuned;fi
  if [ ! -d "$dst" ];then
    CC=clang meson setup "$dst" source --buildtype=plain -Denable_tests=false -Denable_tools=false -Db_lto=true -Db_lto_mode=thin "-Dc_args=$flags" '-Dc_link_args=-fuse-ld=lld'
  fi
  meson compile -C "$dst" -j2
  mkdir "$kind" && cp -L "$dst/src/libdav1d.so.7" "$kind/libdav1d.so.7"
done
sha256sum ./*.dsc ./*/libdav1d.so.7 /probe/sign.patch /corpus/manifest.json > /results/versions.sha256
lscpu > /results/cpu.txt
dpkg-query -W clang libdav1d7 gcc > /results/packages.tsv
python3 /probe/compare.py
