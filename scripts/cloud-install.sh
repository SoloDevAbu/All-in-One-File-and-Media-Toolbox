#!/usr/bin/env bash
set -euo pipefail
cd /workspace/All-in-One-File-and-Media-Toolbox
source scripts/cloud-env.sh
mkdir -p "$toolbox_base"

if ! command -v rustc >/dev/null; then
  curl -fsSL https://sh.rustup.rs -o "$toolbox_base/rustup-init.sh"
  sh "$toolbox_base/rustup-init.sh" -y --no-modify-path --profile minimal --component rustfmt,clippy
fi

# Use Debian's signed index and extract development packages without root.
mkdir -p "$toolbox_base"/{lists/partial,archives/partial,sysroot}
echo 'deb https://deb.debian.org/debian trixie main' > "$toolbox_base/debian.list"
apt_local() {
  /usr/bin/apt-get -o Debug::NoLocking=true \
    -o Dir::Etc::sourcelist="$toolbox_base/debian.list" -o Dir::Etc::sourceparts=- \
    -o Dir::State::lists="$toolbox_base/lists" -o Dir::Cache::archives="$toolbox_base/archives" \
    -o Dir::Cache::pkgcache="" -o Dir::Cache::srcpkgcache="" "$@"
}
apt_local update
apt_local install -y --download-only --no-install-recommends \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev xvfb nasm libvpx-dev libmp3lame-dev libopus-dev libdav1d-dev
for package in "$toolbox_base"/archives/*.deb; do
  dpkg-deb -x "$package" "$toolbox_base/sysroot"
done

# Some dev symlinks point to runtime libraries already in the base image.
for link in "$toolbox_lib"/*.so; do
  target=$(readlink "$link") || continue
  if [[ ! -e "$link" && -f "/usr/lib/x86_64-linux-gnu/$target" ]]; then
    ln -sfn "/usr/lib/x86_64-linux-gnu/$target" "$link"
  fi
done

pnpm install --frozen-lockfile
cargo fetch --locked --manifest-path src-tauri/Cargo.toml

export toolbox_lib toolbox_usr
bash scripts/build-media.sh
python3 scripts/pdf-runtime.py
python3 scripts/build-documents.py
