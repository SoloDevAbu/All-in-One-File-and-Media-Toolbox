#!/usr/bin/env bash
# Build a shared LGPL FFmpeg runtime. No network support or external players.
set -euo pipefail
trap 'echo "::error::Media build failed at line $LINENO"' ERR
root=$(pwd)
out="$root/src-tauri/runtime"
mkdir -p "$out"
build=${MEDIA_BUILD:-"$root/src-tauri/target/media-build"}
mkdir -p "$build"
cd "$build"
if [[ ! -f ffmpeg.tar.gz ]]; then
  curl -fLsS --retry 3 https://codeload.github.com/FFmpeg/FFmpeg/tar.gz/refs/tags/n8.1.4 -o ffmpeg.tar.gz
fi
if command -v sha256sum >/dev/null; then check=(sha256sum); else check=(shasum -a 256); fi
echo "accaca88bdcfa2ee534ab8fbd49c8d6ec204067f203e4113e02dc9c8cb8446b0  ffmpeg.tar.gz" | "${check[@]}" -c -
tar -xzf ffmpeg.tar.gz
cd FFmpeg-n8.1.4
opts=()
linkage=(--disable-static --enable-shared)
targets=(install)
case "$(uname -s)" in
  Darwin)
    opts+=(--enable-videotoolbox --enable-encoder=h264_videotoolbox,hevc_videotoolbox --install-name-dir=@rpath)
    (cd "$build" && bash "$root/scripts/mac-codecs.sh")
    cp "$build"/codecs/{vpx,lame,opus}-*.txt "$out/"
    export PKG_CONFIG_PATH="$build/codecs/lib/pkgconfig:$(brew --prefix)/lib/pkgconfig"
    linkage=(--enable-static --disable-shared --enable-pic)
    targets=(-f Makefile -f "$root/scripts/apple-media.mk" apple-runtime)
    opts+=(--optflags=-Oz --enable-lto)
    opts+=("--extra-cflags=-I$build/codecs/include -I$(brew --prefix)/include" "--extra-ldflags=-L$build/codecs/lib -L$(brew --prefix)/lib -Wl,-dead_strip,-headerpad_max_install_names")
    ;;
  MINGW*|MSYS*|UCRT*) opts+=(--enable-d3d11va --enable-mediafoundation --enable-encoder=h264_mf,hevc_mf);;
  Linux)
    if [[ -n "${toolbox_usr:-}" ]]; then
      opts+=("--extra-cflags=-I$toolbox_usr/include -I$toolbox_usr/include/opus" "--extra-ldflags=-L$toolbox_lib")
    fi ;;
esac
./configure --prefix="$build/install" --disable-autodetect "${linkage[@]}" \
  --disable-network --disable-doc --disable-debug --disable-ffplay --disable-everything \
  --enable-small --enable-zlib --enable-libmp3lame --enable-libopus --enable-libvpx --enable-libdav1d \
  --enable-protocol=file,pipe --enable-indev=lavfi \
  --enable-demuxer=mov,matroska,avi,mpegps,mpegts,mpegvideo,mp3,wav,flac,aac,ogg,aiff,gif,image2,image_png_pipe,image_jpeg_pipe,image_webp_pipe,image_bmp_pipe \
  --enable-muxer=mp4,ipod,mov,matroska,webm,avi,mpeg1system,mpeg2vob,mp3,wav,flac,adts,ogg,opus,aiff,gif,image2,image2pipe,null,pcm_s16le \
  --enable-parser=h264,hevc,av1,vp8,vp9,mpeg4video,mpegvideo,mpegaudio,aac,opus,flac,vorbis,png,mjpeg,gif,ac3 \
  --enable-decoder=h264,hevc,libdav1d,vp8,vp9,mpeg4,mpeg1video,mpeg2video,mjpeg,prores,msmpeg4v3,rawvideo,gif,png,bmp,webp,mp3,mp3float,mp2,aac,alac,opus,vorbis,flac,ac3,eac3,pcm_s16le,pcm_s16be,pcm_s24le,pcm_s24be,pcm_s32le,pcm_s32be,pcm_f32le,pcm_u8,wrapped_avframe,movtext,subrip,ass,webvtt \
  --enable-encoder=mpeg4,mpeg2video,libvpx_vp8,libvpx_vp9,mjpeg,png,gif,mp2,libmp3lame,aac,flac,libopus,pcm_s16le,pcm_s16be,wrapped_avframe,movtext,subrip,webvtt \
  --enable-bsf=aac_adtstoasc,h264_mp4toannexb,hevc_mp4toannexb,extract_extradata,vp9_superframe \
  --enable-filter=scale,format,fps,setsar,setpts,asetpts,trim,atrim,crop,transpose,hflip,vflip,pad,overlay,split,palettegen,paletteuse,concat,amix,volume,afade,loudnorm,atempo,aresample,aformat,anull,null,color,sine,testsrc2,anullsrc,showwavespic,apad,rotate \
  "${opts[@]}"
make -j"${JOBS:-4}" "${targets[@]}"
cp COPYING.LGPLv2.1 "$out/FFmpeg-LGPL.txt"
cp ffbuild/config.sh "$build/configuration.txt" 2>/dev/null || cp config.h "$build/configuration.txt"
cd "$root"
python3 scripts/pack-media.py "$build/install" "$out"
bash scripts/build-avif.sh
