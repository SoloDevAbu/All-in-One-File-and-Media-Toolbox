#!/usr/bin/env bash
# Run immediately after building the codecs, before caching this exact runtime.
set -euo pipefail
out=src-tauri/runtime
record="$out/media-packages.txt"
: >"$record"
if [[ -n ${MINGW_PREFIX:-} ]]; then
  for library in "$out"/lib*.dll; do
    name=$(basename "$library")
    source="$MINGW_PREFIX/bin/$name"
    [[ -f $source ]] || continue
    cmp "$source" "$library"
    package=$(pacman -Qqo "$source")
    pacman -Q "$package" >> "$record"
    # Include packages pulled in transitively, including MinGW support DLLs.
    while read -r notice; do
      [[ -f "$notice" ]] || continue
      cp "$notice" "$out/$package-$(basename "$notice").txt"
    done < <(pacman -Qlq "$package" | grep '/share/licenses/')
  done
  sort -u "$record" -o "$record"
elif [[ $(uname -s) == Darwin ]]; then
  brew list --versions dav1d >> "$record"
  printf '%s\n' 'lame 3.100' 'opus 1.6.1' 'libvpx 1.16.0' >> "$record"
fi
test -s "$record"
