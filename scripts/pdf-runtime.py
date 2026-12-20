"""Install the platform PDF runtime and redistribution notices."""
import hashlib
import io
import os
import platform
import tempfile
import subprocess
import sys
import zipfile
from pathlib import Path

BUILDS = {
    "win32": [
        "https://files.pythonhosted.org/packages/fe/7f/8aa446529fa14523e5c18f89e823afc95526689f76a75efe68a82a10d850/pypdfium2-5.15.2-py3-none-win_amd64.whl",
        "74d1bace34fb01c660d0b64344d5a4b7d276942b7c6623c88ab59ea21c5acfbd"
    ],
    "linux": [
        "https://files.pythonhosted.org/packages/c8/e5/2e668bc1bc6fe22f9006694b5571a2dd2c9b874d6a21d16ee839c8f7f6ea/pypdfium2-5.15.2-py3-none-manylinux_2_17_x86_64.manylinux2014_x86_64.whl",
        "dc31aea5b0fb9fefc9b537a65f4113980b2c40798445736a7e6565bc85161e37"
    ]
}

def wheel(url, digest, cache):
    if cache:
        cache.mkdir(parents=True, exist_ok=True)
        path = cache / (digest + ".whl")
        if path.is_file() and not path.is_symlink():
            blob = path.read_bytes()
            if hashlib.sha256(blob).hexdigest() == digest:
                print("Reusing verified PDFium wheel")
                return blob
    blob = subprocess.check_output(["curl", "-fsSL", "--retry", "3", url])
    if hashlib.sha256(blob).hexdigest() != digest:
        raise SystemExit("PDFium checksum mismatch")
    if cache:
        with tempfile.TemporaryDirectory(dir=cache) as work:
            tmp = Path(work) / "download.whl"
            tmp.write_bytes(blob)
            tmp.replace(path)
    return blob


def install():
    expected = "arm64" if sys.platform == "darwin" else "x86_64"
    if platform.machine().lower().replace("amd64", "x86_64") != expected:
        raise SystemExit("Unsupported PDFium target")
    out = Path("src-tauri/runtime")
    out.mkdir(parents=True, exist_ok=True)
    for notice in Path("docs/pdf-notices").glob("*.txt"):
        (out / ("pdf-" + notice.name)).write_bytes(notice.read_bytes())
    if sys.platform == "darwin":
        if (out / "libpdfium.dylib").exists():
            raise SystemExit("Stale PDFium in runtime. Rebuild the runtime in a clean directory.")
        print("Using system PDFKit and Core Graphics")
        return
    url, digest = BUILDS[sys.platform]
    cache = os.environ.get("TOOLBOX_DOWNLOADS")
    blob = wheel(url, digest, Path(cache) if cache else None)
    with zipfile.ZipFile(io.BytesIO(blob)) as archive:
        for name in archive.namelist():
            if name.endswith((".so", ".dll", ".dylib")):
                (out / Path(name).name).write_bytes(archive.read(name))
            elif "license" in name.lower() or name.endswith("version.json"):
                (out / ("pdfium-" + name.replace("/", "-"))).write_bytes(archive.read(name))
    print("Installed PDFium from", url, digest)


if __name__ == "__main__":
    install()
