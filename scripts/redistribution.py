"""Target-specific normal dependency closure. Keep build tools in the separate audit SBOM."""
import base64
import json
import re
from pathlib import Path
import subprocess
import tomllib

from release import ROOT, HOST, TARGETS, require, sha

REQUIRED = ("file-NOTICES.txt", "cargo-NOTICES.txt", "document-NOTICES.txt",
            "VISION-NOTICES.txt", "FFmpeg-LGPL.txt", "BUILD.txt", "media-packages.txt",
            "media-origins.txt", "libavif-license.txt")
NOTICES = ROOT / "docs/cargo-notices"


def npm_source(name, version):
    # This repository pins pnpm 11. Reject unfamiliar resolution formats.
    lock = (ROOT / "pnpm-lock.yaml").read_text()
    key = re.escape(name + "@" + version)
    matches = re.findall(r"^  '?" + key + r"'?:\n    resolution: \{integrity: sha512-([^}]+)\}$", lock, re.M)
    require(len(matches) == 1, f"Missing or ambiguous npm integrity for {name}@{version}")
    digest = base64.b64decode(matches[0], validate=True)
    require(len(digest) == 64, "Wrong npm digest length")
    url = f"https://registry.npmjs.org/{name}/-/{name.split('/')[-1]}-{version}.tgz"
    return {"externalReferences": [{"type": "distribution", "url": url}],
            "hashes": [{"alg": "SHA-512", "content": digest.hex()}]}


def cargo_expression(value):
    # Older manifests use a slash to express a choice of licenses.
    return re.sub(r"\s*/\s*", " OR ", value)


def packages(target):
    result = {}
    for root in (HOST, ROOT / "document-worker"):
        def cargo(*args):
            return subprocess.check_output(["cargo", *args, "--locked"], cwd=root).decode()

        features = ["--features", "custom-protocol"] if root == HOST else []
        tree = cargo("tree", *features, "--target", target, "--edges", "normal,no-proc-macro",
                     "--prefix", "none", "--format", "{p}")
        needed = {" ".join(line.split()[:2]) for line in tree.splitlines()}
        lock = tomllib.loads((root / "Cargo.lock").read_text())["package"]
        hashes = {f"{p['name']} v{p['version']}": p.get("checksum") for p in lock}
        for item in json.loads(cargo("metadata", "--format-version", "1"))["packages"]:
            key = f"{item['name']} v{item['version']}"
            if key not in needed:
                continue
            needed.remove(key)
            if item["source"]:
                require(hashes[key], f"Unpinned {key}")
                entry = result.setdefault(key, (item, hashes[key], []))
                require(entry[1] == hashes[key], f"Conflicting sources for {key}")
                entry[2].append(root.name)
        require(not needed, f"Unresolved runtime dependencies {needed}")
    return result


def generate(target, destination):
    require(target in TARGETS, "Unsupported release target")
    fallback = json.loads((NOTICES / "index.json").read_text())
    texts, rows, components = {}, [], []
    for key, (item, digest, users) in sorted(packages(target).items()):
        directory = Path(item["manifest_path"]).parent
        files = [p for p in sorted(directory.iterdir()) if p.is_file() and
                 p.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "COPYRIGHT",
                                             "NOTICE", "PATENTS", "UNLICENSE"))]
        if key in fallback:
            spec = fallback[key]
            revision = json.loads((directory / ".cargo_vcs_info.json").read_text())["git"]["sha1"]
            require(revision == spec["revision"], f"Review new upstream revision for {key}")
            files.extend(NOTICES / (name + ".txt") for name in spec["texts"])
        if item["name"] == "libwebp-sys":
            files.extend(directory / "vendor" / name for name in ("COPYING", "PATENTS"))
        refs = []
        for path in files:
            require(not path.is_symlink(), f"Unexpected linked notice {path.name}")
            text = path.read_text(encoding="utf8", errors="replace").strip()
            if text:
                refs.append(f"{path.name} [{texts.setdefault(text, len(texts)+1)}]")
        require(refs, f"Missing redistribution material for {key}")
        name, version = item["name"], item["version"]
        url = f"https://static.crates.io/crates/{name}/{name}-{version}.crate"
        rows.append(f"{key} {item['license']} {', '.join(item['authors'])} {url} {' '.join(refs)}")
        components.append({"type": "library", "name": name, "version": version,
                           "bom-ref": f"pkg:cargo/{name}@{version}",
                           "hashes": [{"alg": "SHA-256", "content": digest}],
                           "externalReferences": [{"type": "distribution", "url": url}],
                           "properties": [{"name": "toolbox:consumers", "value": ",".join(users)}],
                           **({"licenses": [{"expression": cargo_expression(item["license"])}]} if item["license"] else {})})
    require(components, "Empty target graph")
    with destination.open("w", encoding="utf8", newline="\n") as out:
        print(target, "Rust dependencies. Unmodified crate sources available at the URLs below.", file=out)
        print(*rows, sep="\n", file=out)
        for text, number in texts.items():
            print(f"\n[{number}]\n{text}", file=out)
    return components


def native_components(target, runtime):
    """Describe the engines behind the file hashes, including statically linked workers."""
    result = []

    def add(name, version, license_id=None, kind="library", reference=None):
        item = {"bom-ref": "native:" + name, "type": kind, "name": name, "version": version}
        if license_id:
            item["licenses"] = [{"expression": license_id}]
        if reference:
            item["externalReferences"] = [{"type": "distribution", "url": reference["url"],
                "hashes": [{"alg": "SHA-256", "content": reference["sha256"]}]}]
        result.append(item)

    windows = TARGETS[target].startswith("windows")
    if windows:
        pdf = json.loads((runtime / "pdfium-pypdfium2_raw-version.json").read_text())
        add("PDFium", ".".join(str(pdf[k]) for k in ("major", "minor", "build", "patch")), "BSD-3-Clause")
    add("FFmpeg", "8.1.4", "LGPL-2.1-or-later")
    add("libavif", "1.4.2", "BSD-2-Clause")
    add("Tesseract", "5.5.2", "Apache-2.0")
    add("Leptonica", "1.86.0", "BSD-2-Clause")
    add("ONNX Runtime", "1.23.2", "MIT")
    for file, license_id in (("eng.traineddata", "Apache-2.0"), ("u2netp.onnx", None)):
        add(file, "sha256:" + sha(runtime / file), license_id, "file")
    # Keep a missing license explicit for unclear terms, including model weights.
    pins = json.loads((ROOT / "scripts/platform-sources.json").read_text())["packages"]
    for package in (runtime / "media-packages.txt").read_text().splitlines():
        name, version = package.split()
        add(name, version, reference=pins.get(package))
    return result


def verify_runtime(installed):
    staged = HOST / "runtime"
    for name in REQUIRED:
        require((staged / name).stat().st_size > 0, f"Missing {name}")
    def manifest(folder):
        files = {}
        for path in folder.iterdir():
            require(path.is_file() and not path.is_symlink(), f"Unexpected entry {path.name}")
            files[path.name] = sha(path)
        return files
    expected = manifest(staged)
    require(manifest(installed) == expected, "Installed runtime differs from staged files")
    return expected


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser()
    parser.add_argument("target", choices=TARGETS)
    parser.add_argument("--output", type=Path, default=HOST / "runtime/cargo-NOTICES.txt")
    args = parser.parse_args()
    generate(args.target, args.output)
