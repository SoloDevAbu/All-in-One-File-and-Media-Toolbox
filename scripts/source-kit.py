"""Gather checked codec sources and relink recipes. Never package credentials or user data."""
import os
from pathlib import Path
import re
import shutil
import sys
from urllib.request import urlopen
from release import ROOT, HOST, require, sha


def build(folder):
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
    for name in ("BUILD.txt", "media-packages.txt", "FFmpeg-LGPL.txt"):
        shutil.copyfile(HOST / "runtime" / name, folder / name)
    shutil.copyfile(ROOT / "docs/RELINKING.md", folder / "README.md")
    (folder / "SHA256SUMS").write_text("".join(
        f"{sha(file)}  {file.relative_to(folder).as_posix()}\n"
        for file in sorted(folder.rglob("*")) if file.is_file() and file.name != "SHA256SUMS"))


if __name__ == "__main__":
    build(Path(sys.argv[1]))
