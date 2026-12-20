"""Build the separately locked, on-demand document worker and license inventory."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

base = Path(__file__).resolve().parents[1]
crate = base / "document-worker"
runtime = base / "src-tauri/runtime"
runtime.mkdir(exist_ok=True)
subprocess.run([sys.executable, base / "scripts/file-notices.py"], check=True)
subprocess.run(["cargo", "build", "--release", "--locked"], cwd=crate, check=True)
graph = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--format-version", "1"], cwd=crate))
binary = "toolbox-documents" + (".exe" if os.name == "nt" else "")
staged = runtime / (binary + ".new")
shutil.copy2(Path(graph["target_directory"]) / "release" / binary, staged)
staged.replace(runtime / binary)
if sys.platform == "darwin":
    subprocess.run(["codesign", "--force", "--sign", "-", runtime / binary], check=True)

# Keep a reference for every filename and the full text of every distinct notice.
texts = {}
with (runtime / "document-NOTICES.txt").open("w", encoding="utf-8") as out:
    for package in graph["packages"]:
        if not package["source"]:
            continue
        print(package["name"], package["version"], package["license"],
              package["repository"] or "", file=out)
        root = Path(package["manifest_path"]).parent
        for path in sorted(root.iterdir()):
            if path.is_file() and path.name.upper().startswith(("COPYING", "LICENSE", "COPYRIGHT", "NOTICE")):
                text = path.read_text(encoding="utf-8", errors="replace")
                number = texts.setdefault(text, len(texts) + 1)
                print(f"{path.name} [{number}]", file=out)
        print(file=out)
    for text, number in texts.items():
        print(f"[{number}]\n{text}", file=out)
print("Document worker bytes", (runtime / binary).stat().st_size)

# A small OpenDocument slide deck for the native smoke feature only.
from zipfile import ZipFile
fixture = base / "src-tauri/target/test-slides.odp"
fixture.parent.mkdir(exist_ok=True)
with ZipFile(fixture, "w") as deck:
    deck.writestr("mimetype", "application/vnd.oasis.opendocument.presentation")
    deck.writestr("META-INF/manifest.xml", """<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.presentation"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>""")
    deck.writestr("content.xml", """<office:document-content xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0"><office:body><office:presentation>""" +
        "".join(f'<draw:page draw:name="Slide {n}"><draw:frame><draw:text-box><text:p>{n:02}   /   {line}</text:p><text:p>{detail}</text:p></draw:text-box></draw:frame></draw:page>' for n,(line, detail) in enumerate([
            ("Field notes", "A visual study in repetition"),
            ("Geometry in the landscape", "A few simple shapes suggest a mountain range."),
            ("Layers of color", "Each layer changes how we read the distance between peaks."),
            ("Light and shadow", "From the cool blue horizon to warm ochre in the foreground.")
        ], 1)) + "</office:presentation></office:body></office:document-content>")
