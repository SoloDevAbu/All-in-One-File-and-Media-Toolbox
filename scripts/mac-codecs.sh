#!/usr/bin/env bash
# Invoked from build-media.sh inside a private build directory. The production
# graph uses 8-bit realtime libvpx encoders and FFmpeg's own VP8/VP9 decoders.
set -euo pipefail
prefix="$PWD/codecs"
fetch() {
  local archive=$1 url=$2 digest=$3
  if [[ ! -f "$archive" ]]; then
    curl -fLsS --retry 3 "$url" -o "$archive"
  fi
  echo "$digest  $archive" | shasum -a 256 -c -
  tar -xzf "$archive"
}

# Keep MP3 and Opus decoding in FFmpeg. Only the encoder code referenced by
# libavcodec survives the final link into the replaceable media library.
fetch lame-3.100.tar.gz https://deb.debian.org/debian/pool/main/l/lame/lame_3.100.orig.tar.gz \
  ddfe36cab873794038ae2c1210557ad34857a4b6bdc515785d1da9e175b1da1e
(
  cd lame-3.100
  CFLAGS="-Oz -fPIC -fvisibility=hidden" ./configure --build=aarch64-apple-darwin --prefix="$prefix" \
    --disable-shared --enable-static --disable-frontend --disable-decoder
  make -j"${JOBS:-4}" install
  cp COPYING "$prefix/lame-LICENSE.txt"
)

fetch opus-1.6.1.tar.gz https://codeload.github.com/xiph/opus/tar.gz/refs/tags/v1.6.1 \
  bf0b97ec7a65890b8db90ef94c4d6c18de12584c3085031953a10986f5917745
cmake -S opus-1.6.1 -B opus-build -DCMAKE_INSTALL_PREFIX="$prefix" \
  -DOPUS_PACKAGE_VERSION=1.6.1 -DCMAKE_INSTALL_LIBDIR=lib -DCMAKE_BUILD_TYPE=MinSizeRel \
  -DCMAKE_C_FLAGS_MINSIZEREL="-Oz -DNDEBUG -fvisibility=hidden" \
  -DCMAKE_POSITION_INDEPENDENT_CODE=ON -DOPUS_BUILD_SHARED_LIBRARY=OFF
cmake --build opus-build -j"${JOBS:-4}" --target install
cp opus-1.6.1/COPYING "$prefix/opus-LICENSE.txt"
cp opus-1.6.1/LICENSE_PLEASE_READ.txt "$prefix/opus-patents.txt"

fetch libvpx-1.16.0.tar.gz https://codeload.github.com/webmproject/libvpx/tar.gz/refs/tags/v1.16.0 \
  7a479a3c66b9f5d5542a4c6a1b7d3768a983b1e5c14c60a9396edc9b649e015c
cd libvpx-1.16.0
./configure --target=arm64-darwin25-gcc --prefix="$prefix" --extra-cflags="-Oz -fvisibility=hidden" \
  --enable-small --enable-realtime-only --enable-pic --disable-vp8-decoder \
  --disable-vp9-decoder --disable-webm-io --disable-libyuv --disable-examples \
  --disable-docs --disable-tools --disable-unit-tests --disable-vp9-highbitdepth --disable-postproc
make -j"${JOBS:-4}" install
cp LICENSE "$prefix/vpx-LICENSE.txt"
cp PATENTS "$prefix/vpx-PATENTS.txt"
