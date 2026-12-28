"""Attribute installer cost without changing what the size gate measures."""

import hashlib
import json
import lzma
import subprocess
import sys
from html.parser import HTMLParser
from pathlib import Path


class EntryAssets(HTMLParser):
    def __init__(self):
        super().__init__()
        self.paths = set()

    def handle_starttag(self, tag, attrs):
        attributes = dict(attrs)
        if tag == "script" and "src" in attributes:
            self.paths.add(attributes["src"])
        if tag == "link" and attributes.get("rel") in ("stylesheet", "modulepreload"):
            self.paths.add(attributes["href"])


def frontend(dist):
    parser = EntryAssets()
    parser.feed((dist / "index.html").read_text(encoding="utf8"))
    sizes = {}
    for url in sorted(parser.paths):
        file = (dist / url.removeprefix("/")).resolve()
        if not file.is_relative_to(dist.resolve()):
            raise ValueError("Non-local frontend asset")
        sizes[url] = file.stat().st_size
    if not any(name.endswith(".js") for name in sizes):
        raise ValueError("No dashboard JavaScript")
    return sizes


def offline_runtime(installer):
    # 7-Zip may not understand the runner's NSIS revision. Its listing is
    # supplemental attribution only. Never infer a size by subtraction.
    try:
        listing = subprocess.check_output(
            ["7z", "l", "-slt", "-ba", str(installer)], text=True, errors="replace"
        )
    except (OSError, subprocess.CalledProcessError):
        return None
    for record in listing.split("\n\n"):
        fields = dict(line.split(" = ", 1) for line in record.splitlines() if " = " in line)
        name = fields.get("Path", "").lower()
        if "webview2" in name and name.endswith(".exe") and fields.get("Size", "").isdigit():
            return int(fields["Size"])
    return None


def measure(bundle, installer=None):
    # Standalone LZMA estimates omit filesystem overhead and ULMO chunk boundaries.
    parts = {}
    for path in sorted(bundle.rglob("*")):
        if path.is_symlink() or not path.is_file():
            continue
        size = path.stat().st_size
        with path.open("rb") as stream:
            item = {"bytes": size, "sha256": hashlib.file_digest(stream, "sha256").hexdigest()}
        if installer is None and size >= 32000:
            item["lzma"] = len(lzma.compress(path.read_bytes(), preset=9))
        parts[path.relative_to(bundle).as_posix()] = item
    total = sum(item["bytes"] for item in parts.values())
    sizes = frontend(Path("dist"))
    report = {"initial": sizes, "installed_bytes": total, "files": parts}
    if installer is not None:
        report["webview2_offline_bytes"] = offline_runtime(installer)
        print("::notice::WebView2 offline payload bytes", report["webview2_offline_bytes"])
    print("::notice::Dashboard JS/CSS bytes", json.dumps(sizes))
    large = [
        f"{Path(name).name}={item['bytes']}/{item.get('lzma', '-')}"
        for name, item in parts.items() if item["bytes"] >= 32000
    ]
    print(f"::notice::Bundle bytes {total}, component raw/LZMA bytes " + ", ".join(large))
    return report


if __name__ == "__main__":
    sys.path.insert(0, str(Path("scripts").resolve()))
    from redistribution import verify_runtime

    bundle = Path(sys.argv[1])
    runtime = bundle / ("runtime" if len(sys.argv) > 2 else "Contents/Resources/runtime")
    verified = verify_runtime(runtime)
    result = measure(Path(sys.argv[1]), Path(sys.argv[2]) if len(sys.argv) > 2 else None)
    result["runtime"] = verified
    Path("performance").mkdir(exist_ok=True)
    Path("performance/components.json").write_text(json.dumps(result, indent=2) + "\n")
