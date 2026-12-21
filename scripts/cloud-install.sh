#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
base=/workspace/.toolbox
mkdir -p "$base"
exec 9>"$base/setup.lock"
flock 9
python3 scripts/cloud_runtime.py sysroot "$base" "$@"
source scripts/cloud-env.sh
if ! command -v rustc >/dev/null; then
  curl -fsSL https://sh.rustup.rs -o "$toolbox_base/rustup-init.sh"
  sh "$toolbox_base/rustup-init.sh" -y --no-modify-path --profile minimal --component rustfmt,clippy
fi
if ! rustfmt --version >/dev/null || ! cargo clippy --version >/dev/null; then
  rustup component add rustfmt clippy
fi
pnpm install --frozen-lockfile --prefer-offline
cargo fetch --locked --manifest-path src-tauri/Cargo.toml
cargo fetch --locked --manifest-path document-worker/Cargo.toml
export toolbox_lib toolbox_usr
python3 scripts/cloud_runtime.py media "$base" "$@"
TOOLBOX_DOWNLOADS="$base/downloads" python3 scripts/pdf-runtime.py
python3 scripts/build-documents.py
tools="$base/vision-tools"
if [[ ! -x "$tools/cmake/data/bin/cmake" || ! -x "$tools/bin/ninja" ]]; then
  python3 -m pip install --target "$tools" cmake==3.31.10 ninja==1.13.0
fi
PATH="$tools/cmake/data/bin:$tools/bin:$PATH" TOOLBOX_DOWNLOADS="$base/downloads" python3 scripts/build-vision.py
