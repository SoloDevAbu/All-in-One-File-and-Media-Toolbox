"""Gather checked codec sources and relink recipes. Never package credentials or user data."""
import json
import os
from pathlib import Path
import re
import shutil
import sys
from urllib.request import urlopen
from release import ROOT, HOST, REPORT, require, sha, dump
from package_sources import collect, mpl_sources


def build(folder):
    require(not folder.exists() or not any(folder.iterdir()), "Use an empty kit directory")
    installed = json.loads((REPORT / "installed.json").read_text())["runtime"]
    runtime = HOST / "runtime"
    require(installed == {p.name: sha(p) for p in runtime.iterdir()}, "Runtime no longer matches installer")
    scripts = ROOT / "scripts"
    dest = folder / "scripts"
    dest.mkdir(parents=True, exist_ok=True)
    for name in ("build-media.sh", "pack-media.py", "mac-codecs.sh", "apple-media.mk",
                 "build-avif.sh", "avif.c", "media-provenance.sh"):
        shutil.copyfile(scripts / name, dest / name)
    downloads = Path(os.environ.get("TOOLBOX_DOWNLOADS", HOST / "target/media-build"))
    archives = []
    for name in ("build-media.sh", "build-avif.sh"):
        text = (scripts / name).read_text()
        match = re.search(r"(https://\S+) -o (\S+)", text)
        archives.append((match[2], match[1], re.search(r'echo "([0-9a-f]{64}) ', text)[1]))
    source = (scripts / "mac-codecs.sh").read_text().replace("\\\n", " ")
    archives.extend(re.findall(r"^fetch (\S+) (https://\S+)\s+([0-9a-f]{64})", source, re.M))
    require(len(archives) == 5, "Reconcile changed source inputs")
    for name, url, digest in archives:
        path = folder / name
        if (downloads / name).is_file():
            shutil.copyfile(downloads / name, path)
        elif not path.exists():
            with urlopen(url, timeout=90) as response, path.open("wb") as f:
                shutil.copyfileobj(response, f)
        require(sha(path) == digest, "Source digest mismatch for " + name)
    for name in ("BUILD.txt", "media-packages.txt", "media-origins.txt", "FFmpeg-LGPL.txt"):
        require(name in installed, f"Missing media evidence {name}")
    for name in installed:
        if name.endswith(".txt"):
            shutil.copyfile(runtime / name, folder / name)
    for name in ("installed.json", "target.cdx.json"):
        shutil.copyfile(REPORT / name, folder / name)
    mpl_sources(json.loads((folder / "target.cdx.json").read_text(encoding="utf8")), folder / "mpl")
    dump(folder / "archives.json", [{"file": n, "url": u, "sha256": d} for n, u, d in archives])
    # Never equate an upstream Apple encoder tarball with an MSYS2 build.
    unresolved = collect(runtime, folder / "packages", downloads)
    dump(folder / "pending-sources.json", unresolved)
    if unresolved:
        print("::warning::Corresponding package sources still required for", ", ".join(unresolved))
    shutil.copyfile(ROOT / "docs/RELINKING.md", folder / "README.md")
    (folder / "SHA256SUMS").write_text("".join(
        f"{sha(file)}  {file.relative_to(folder).as_posix()}\n"
        for file in sorted(folder.rglob("*")) if file.is_file() and file.name != "SHA256SUMS"))


if __name__ == "__main__":
    folder = Path(sys.argv[1])
    if sys.argv[2:] == ["--verify"]:
        listed = {}
        for line in (folder / "SHA256SUMS").read_text().splitlines():
            digest, name = line.split("  ", 1)
            require(name not in listed, "Duplicate checksum")
            listed[name] = digest
        actual = {p.relative_to(folder).as_posix(): sha(p) for p in folder.rglob("*")
                  if p.is_file() and p != folder / "SHA256SUMS"}
        require(actual == listed, "Missing, extra or modified kit file")
        pending = json.loads((folder / "pending-sources.json").read_text())
        require(not pending, f"Missing matching source packages and patches for {pending}")
    else:
        build(folder)
