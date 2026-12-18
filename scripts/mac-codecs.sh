#!/usr/bin/env bash
# Invoked from build-media.sh inside a private build directory. The production
# graph uses 8-bit realtime libvpx encoders and FFmpeg's own VP8/VP9 decoders.
set -euo pipefail
prefix="$PWD/codecs"
archive=libvpx-1.16.0.tar.gz
if [[ ! -f "$archive" ]]; then
  curl -fLsS --retry 3 https://codeload.github.com/webmproject/libvpx/tar.gz/refs/tags/v1.16.0 -o "$archive"
fi
echo "7a479a3c66b9f5d5542a4c6a1b7d3768a983b1e5c14c60a9396edc9b649e015c  $archive" | shasum -a 256 -c -
tar -xzf "$archive"
cd libvpx-1.16.0
./configure --target=arm64-darwin25-gcc --prefix="$prefix" --extra-cflags="-Oz -fvisibility=hidden" \
  --enable-small --enable-realtime-only --enable-pic --disable-vp8-decoder \
  --disable-vp9-decoder --disable-webm-io --disable-libyuv --disable-examples \
  --disable-docs --disable-tools --disable-unit-tests --disable-vp9-highbitdepth --disable-postproc
make -j"${JOBS:-4}" install
cp LICENSE "$prefix/vpx-LICENSE.txt"
cp PATENTS "$prefix/vpx-PATENTS.txt"
