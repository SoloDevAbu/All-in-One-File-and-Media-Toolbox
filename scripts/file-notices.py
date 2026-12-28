"""Ship notices for desktop integrations, file tools and production frontend, sharing identical license texts."""
import json
from pathlib import Path
import shutil
import subprocess

root = Path(__file__).resolve().parents[1] / "src-tauri"
packages = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked"], cwd=root))["packages"]
# Worker dependencies are inventoried separately by build-documents.py.
names = set("kamadak-exif mutate_once roxmltree crc32fast regex-lite time unicode-normalization".split())
names.update(("tauri-plugin-autostart", "tauri-plugin-single-instance", "tauri-plugin-global-shortcut",
              "global-hotkey", "auto-launch", "tray-icon"))
names.update("tauri-plugin-updater reqwest minisign-verify native-tls hyper-tls tokio-native-tls osakit security-framework security-framework-sys schannel".split())
texts = {}
shadcn = (root.parent / "docs/cargo-notices/shadcn.txt").read_text(encoding="utf8").strip()
if not shadcn:
    raise SystemExit("Missing shadcn/ui notice")
texts[shadcn] = 1
rows = ["shadcn/ui Button (local adaptation) MIT https://github.com/shadcn-ui/ui [1]"]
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
# Use the frozen installation, including transitive JS dependencies and Inter.
pnpm = shutil.which("pnpm")
if not pnpm:
    raise SystemExit("Install pnpm before generating frontend notices")
frontend = json.loads(subprocess.check_output(
    [pnpm, "licenses", "list", "--prod", "--json"], cwd=root.parent))
modules = (root.parent / "node_modules").resolve()
seen = set()
for license_id, entries in sorted(frontend.items()):
    for entry in sorted(entries, key=lambda e: e["name"]):
        seen.add(entry["name"])
        refs = set()
        for folder in entry["paths"]:
            folder = Path(folder).resolve()
            if not folder.is_relative_to(modules):
                raise SystemExit(f"Unexpected production package path for {entry['name']}")
            for path in sorted(folder.iterdir()):
                if path.is_file() and path.name.upper().startswith(("LICENSE", "NOTICE", "COPYING")):
                    if not path.resolve().is_relative_to(folder):
                        raise SystemExit("Unexpected external license link")
                    text = path.read_text(encoding="utf-8").strip()
                    if text:
                        refs.add(texts.setdefault(text, len(texts) + 1))
        if not refs:
            raise SystemExit(f"Missing production license for {entry['name']}")
        rows.append(f"{entry['name']} {', '.join(entry['versions'])} {license_id} " +
                    " ".join(f"[{i}]" for i in sorted(refs)))
if not {"react", "lucide-react", "@fontsource-variable/inter"}.issubset(seen):
    raise SystemExit("Incomplete frontend installation")
with (root / "runtime" / "file-NOTICES.txt").open("w", encoding="utf-8") as output:
    print(*rows, sep="\n", file=output)
    for text, number in texts.items():
        print(f"\n[{number}]\n{text}", file=output)
