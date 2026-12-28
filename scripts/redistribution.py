"""Target-specific normal dependency closure. Keep build tools in the separate audit SBOM."""
import json
from pathlib import Path
import subprocess
import tomllib

from release import ROOT, HOST, TARGETS, require, sha

REQUIRED = ("file-NOTICES.txt", "cargo-NOTICES.txt", "document-NOTICES.txt",
            "VISION-NOTICES.txt", "FFmpeg-LGPL.txt", "BUILD.txt", "media-packages.txt",
            "media-origins.txt", "libavif-license.txt")
NOTICES = ROOT / "docs/cargo-notices"


def packages(target):
    result = {}
    for root in (HOST, ROOT / "document-worker"):
        def cargo(*args):
            return subprocess.check_output(["cargo", *args, "--locked"], cwd=root).decode()

        tree = cargo("tree", "--target", target, "--edges", "normal,no-proc-macro",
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
                           **({"licenses": [{"expression": item["license"]}]} if item["license"] else {})})
    require(components, "Empty target graph")
    with destination.open("w", encoding="utf8", newline="\n") as out:
        print(target, "Rust dependencies. Unmodified crate sources available at the URLs below.", file=out)
        print(*rows, sep="\n", file=out)
        for text, number in texts.items():
            print(f"\n[{number}]\n{text}", file=out)
    return components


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
    import sys
    generate(sys.argv[1], HOST / "runtime/cargo-NOTICES.txt")
