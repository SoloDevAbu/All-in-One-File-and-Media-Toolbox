#!/usr/bin/env bash
# Run from cloud_runtime.py in a fresh staging directory. Never overlay old .debs.
set -euo pipefail
mkdir -p lists/partial archives/partial sysroot
echo 'deb https://deb.debian.org/debian trixie main' > debian.list
apt_local() {
  /usr/bin/apt-get -o Debug::NoLocking=true -o APT::Update::Error-Mode=any \
    -o Dir::Etc::sourcelist="$PWD/debian.list" -o Dir::Etc::sourceparts=- \
    -o Dir::State::lists="$PWD/lists" -o Dir::Cache::archives="$PWD/archives" \
    -o Dir::Cache::pkgcache="" -o Dir::Cache::srcpkgcache="" "$@"
}
apt_local update
apt_local install -y --download-only --no-install-recommends \
  libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev xvfb nasm libvpx-dev libmp3lame-dev libopus-dev libdav1d-dev
for package in archives/*.deb; do
  dpkg-deb -x "$package" sysroot
done

# Some dev symlinks point to runtime libraries already in the base image.
for link in sysroot/usr/lib/x86_64-linux-gnu/*.so; do
  target=$(readlink "$link") || continue
  if [[ ! -e "$link" && -f "/usr/lib/x86_64-linux-gnu/$target" ]]; then
    ln -sfn "/usr/lib/x86_64-linux-gnu/$target" "$link"
  fi
done
