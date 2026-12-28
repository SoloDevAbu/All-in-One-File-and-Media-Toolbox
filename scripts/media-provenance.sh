#!/usr/bin/env bash
# Run immediately after building the codecs, before caching this exact runtime.
set -euo pipefail
out=src-tauri/runtime
record="$out/media-packages.txt"
: >"$record"
if [[ -n ${MINGW_PREFIX:-} ]]; then
  : >"$out/media-origins.txt"
  for library in "$out"/*.dll; do
    name=$(basename "$library")
    source="$MINGW_PREFIX/bin/$name"
    [[ -f $source ]] || continue
    cmp "$source" "$library"
    package=$(pacman -Qqo "$source")
    pacman -Q "$package" >> "$record"
    printf '%s  %s  %s\n' "$(sha256sum "$library" | cut -d' ' -f1)" "$name" "$(pacman -Q "$package")" >> "$out/media-origins.txt"
    # Include packages pulled in transitively, including MinGW support DLLs.
    while read -r notice; do
      [[ -f "$notice" ]] || continue
      cp "$notice" "$out/$package-$(basename "$notice").txt"
    done < <(pacman -Qlq "$package" | grep '/share/licenses/')
  done
  sort -u "$record" -o "$record"
elif [[ $(uname -s) == Darwin ]]; then
  prefix=$(brew --prefix dav1d)
  # Use the formula saved with the installed keg, not the current online formula.
  cp "$prefix/.brew/dav1d.rb" "$out/dav1d-formula.txt"
  printf 'dav1d %s\n' "$(basename "$(cd "$prefix" && pwd -P)")" >> "$record"
  shasum -a 256 "$out"/libdav1d*.dylib >"$out/media-origins.txt"
  printf '%s\n' 'lame 3.100' 'opus 1.6.1' 'libvpx 1.16.0' >> "$record"
fi
test -s "$record"
test -s "$out/media-origins.txt"
