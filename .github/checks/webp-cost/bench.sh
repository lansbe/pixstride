set -eu
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends cmake ninja-build build-essential ca-certificates dpkg-dev git
cd /tmp
sed 's/^Types: deb$/Types: deb deb-src/' /etc/apt/sources.list.d/ubuntu.sources > ubuntu.sources
apt_src() { apt-get -o Dir::Etc::sourcelist=/tmp/ubuntu.sources -o Dir::Etc::sourceparts=- "$@"; }
apt_src update -qq
apt_src install -y -qq --no-install-recommends libwebp7
version=$(dpkg-query -W -f='${source:Version}' libwebp7)
apt_src source --download-only --only-source "libwebp=$version"
dpkg-source -x ./*.dsc source
cd source
for f in encoder-work prediction-search tile-entropy histogram-ranges lossless-clustering planar-rescaler alpha-rows; do git apply "/project/scripts/libwebp-$f.patch"; done
cc --version >/result/compiler.txt
printf '%s\n' "$version" >/result/libwebp-version
for variant in control trial; do
 if [ "$variant" = trial ]; then git apply /project/.github/checks/webp-cost/streaks.patch; git apply /project/.github/checks/webp-cost/tile.patch; fi
 cmake -G Ninja -S . -B /tmp/webp-build -DCMAKE_BUILD_TYPE=Release '-DCMAKE_C_FLAGS_RELEASE=-O3 -DNDEBUG -fno-semantic-interposition -flto=2' '-DCMAKE_SHARED_LINKER_FLAGS=-flto=2 -Wl,-Bsymbolic-functions' -DBUILD_SHARED_LIBS=ON -DWEBP_BUILD_ANIM_UTILS=OFF -DWEBP_BUILD_CWEBP=OFF -DWEBP_BUILD_DWEBP=OFF -DWEBP_BUILD_GIF2WEBP=OFF -DWEBP_BUILD_IMG2WEBP=OFF -DWEBP_BUILD_VWEBP=OFF -DWEBP_BUILD_WEBPINFO=OFF -DWEBP_BUILD_WEBPMUX=OFF -DWEBP_BUILD_EXTRAS=OFF
 cmake --build /tmp/webp-build --target webp --parallel 2
 dir="/result/$variant";mkdir -p "$dir";so=$(basename "$(readlink -f /tmp/webp-build/libwebp.so.7)");cp -L /tmp/webp-build/libwebp.so.7 "$dir/$so"
 printf 'FROM %s\nCOPY %s /opt/pixstride-codecs/lib/%s\n' benchmark-r38-base "$so" "$so" >"$dir/Dockerfile"
done
cc -O2 -I . -ffunction-sections -fdata-sections /project/.github/checks/webp-cost/check.c -Wl,--gc-sections -lm -o /tmp/check
/tmp/check > /result/rows.txt
