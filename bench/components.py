"""Attribute installer cost without changing what the size gate measures."""

import lzma
import sys
from pathlib import Path


def measure(bundle):
    # A per-file estimate is useful for locating large dependencies. The actual
    # signed layout, file-system overhead and ULMO chunks affect the final DMG.
    parts = []
    total = 0
    for path in sorted(bundle.rglob("*")):
        if path.is_symlink() or not path.is_file():
            continue
        data = path.read_bytes()
        total += len(data)
        if len(data) >= 32000:
            parts.append(f"{path.name}={len(data)}/{len(lzma.compress(data, preset=9))}")
    print(f"::notice::Bundle bytes {total}, component raw/LZMA bytes " + ", ".join(parts))


if __name__ == "__main__":
    measure(Path(sys.argv[1]))
