#!/usr/bin/env bash
set -euo pipefail
source scripts/cloud-env.sh

# WebKit resolves helper executables relative to its system install path.
xvfb-run -a dbus-run-session -- bwrap \
  --ro-bind / / --dev-bind /dev /dev --proc /proc \
  --bind /workspace /workspace --bind /tmp /tmp \
  --overlay-src /usr/lib/x86_64-linux-gnu --overlay-src "$toolbox_lib" \
  --ro-overlay /usr/lib/x86_64-linux-gnu "$@"
