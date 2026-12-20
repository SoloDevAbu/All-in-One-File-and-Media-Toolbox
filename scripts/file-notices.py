"""Ship notices for Phase 5 Rust additions, sharing identical license texts."""
import json
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[1] / "src-tauri"
packages = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked"], cwd=root))["packages"]
names = set("""kamadak-exif roxmltree crc32fast regex-lite time zip tar flate2 sevenz-rust2
    unicode-normalization cmov cfg_aliases constant_time_eq ctutils filetime hmac
    lzma-rust2 mutate_once nix pbkdf2 typed-path zeroize_derive""".split())
texts = {}
rows = []
for package in packages:
    name = package["name"]
    if name not in names:
        continue
    references = []
    folder = Path(package["manifest_path"]).parent
    for path in sorted(folder.iterdir()):
        if path.is_file() and path.name.upper().startswith(("LICENSE", "COPYING", "COPYRIGHT", "NOTICE")):
            text = path.read_text(encoding="utf-8").strip()
            index = texts.setdefault(text, len(texts) + 1)
            references.append(f"{path.name} [{index}]")
    if not references:
        raise SystemExit(f"Missing license for {name}")
    rows.append(f"{name} {package['version']} {package['license']} {package['repository']} " + ", ".join(references))
if missing := names.difference(p["name"] for p in packages):
    raise SystemExit(f"Check locked license inventory for {missing}")
with (root / "runtime" / "file-NOTICES.txt").open("w", encoding="utf-8") as output:
    print(*rows, sep="\n", file=output)
    for text, number in texts.items():
        print(f"\n[{number}]\n{text}", file=output)
