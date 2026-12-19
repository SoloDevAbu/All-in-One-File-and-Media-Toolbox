#!/usr/bin/env bash
# Decode still AV1 through the same dav1d shared library as FFmpeg.
set -euo pipefail
root=$(pwd)
build=${MEDIA_BUILD:-"$root/src-tauri/target/media-build"}
out="$root/src-tauri/runtime"
mkdir -p "$build" "$out"
cd "$build"
if [[ ! -f avif-1.4.2.tar.gz ]]; then
  curl -fLsS --retry 3 https://codeload.github.com/AOMediaCodec/libavif/tar.gz/refs/tags/v1.4.2 -o avif-1.4.2.tar.gz
fi
if command -v sha256sum >/dev/null; then check=(sha256sum); else check=(shasum -a 256); fi
echo "2b645287340ba5a631d268b551dc2d72bd73ac33335962dd36dcdb6d8366921d  avif-1.4.2.tar.gz" | "${check[@]}" -c -
tar -xzf avif-1.4.2.tar.gz
cd libavif-1.4.2
cp LICENSE "$out/libavif-license.txt"
flags=(-Os -DNDEBUG -DAVIF_CODEC_DAV1D=1 -Iinclude -ffunction-sections -fdata-sections -fvisibility=hidden)
case "$(uname -s)" in
  Darwin)
    export PKG_CONFIG_PATH="$(brew --prefix dav1d)/lib/pkgconfig:${PKG_CONFIG_PATH:-}"
    name=libtoolbox_avif.dylib
    flags+=(-dynamiclib -fPIC -Wl,-dead_strip,-headerpad_max_install_names,-install_name,@loader_path/$name)
    ;;
  MINGW*|MSYS*|UCRT*)
    name=toolbox_avif.dll
    CC=gcc
    flags+=(-shared -s -Wl,--gc-sections,--exclude-all-symbols)
    ;;
  Linux)
    name=libtoolbox_avif.so
    flags+=(-shared -s -fPIC -Wl,--gc-sections,-z,defs)
    if [[ -n "${toolbox_usr:-}" ]]; then flags+=("-I$toolbox_usr/include" "-L$toolbox_lib"); fi
    ;;
  *) exit 1 ;;
esac
# libavif 1.4.2 core sources. No additional codecs, command-line tools or network I/O.
src=(alpha avif colr colrconvert diag exif gainmap io mem obu properties rawdata read reformat
     reformat_libsharpyuv reformat_libyuv sampletransform scale stream utils codec_dav1d)
files=(third_party/libyuv/source/{scale,scale_common,scale_any,row_common,planar_functions}.c)
flags+=(-Ithird_party/libyuv/include)
for file in "${src[@]}"; do files+=("src/$file.c"); done
"${CC:-cc}" "${flags[@]}" "${files[@]}" "$root/scripts/avif.c" $(pkg-config --cflags --libs dav1d) -lm -o "$out/$name"
if [[ "$name" == *.dylib ]]; then
  dylib="$out/$name"
  dep=$(otool -L "$dylib" | awk '/libdav1d.*dylib / {print $1; exit}')
  test -f "$out/${dep##*/}"
  install_name_tool -change "$dep" "@loader_path/${dep##*/}" "$dylib"
  strip -x "$dylib"
  codesign --force -s - "$dylib"
fi
