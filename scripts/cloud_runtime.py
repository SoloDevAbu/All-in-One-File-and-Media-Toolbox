"""Reuse only locally prepared, content-verified Debian x64 tooling.

A manifest detects corruption and mismatched inputs. It is not a signature.
Keep the cache private to a trusted workspace, outside the repository.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import stat
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
SCRIPTS = ROOT / "scripts"
MEDIA = ("build-media.sh", "build-avif.sh", "pack-media.py", "avif.c")


def digest(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def inventory(root):
    if root.is_symlink() or not root.is_dir():
        return {}
    files = {}
    for path in root.rglob("*"):
        mode = path.lstat().st_mode
        if stat.S_ISDIR(mode):
            continue
        if stat.S_ISLNK(mode):
            value = os.readlink(path)
        elif stat.S_ISREG(mode):
            value = digest(path)
        else:
            raise ValueError(f"Unexpected file type in {root}")
        files[str(path.relative_to(root))] = [mode, value]
    return files


def current(folder, stamp, key, ttl=None):
    try:
        record = json.loads(stamp.read_text())
        if ttl and not 0 <= time.time() - record["prepared"] < ttl:
            return False
        return (record["key"] == key and bool(record["files"])
                and record["files"] == inventory(folder))
    except (OSError, KeyError, ValueError, TypeError):
        return False


def key_for(name, base):
    paths = [Path(__file__), Path("/etc/os-release"), Path("/var/lib/dpkg/status")]
    if name == "sysroot":
        paths.append(SCRIPTS / "cloud-sysroot.sh")
    else:
        paths.extend(SCRIPTS / f for f in MEDIA)
        paths.append(SCRIPTS / "cloud-env.sh")
        for tool in ("cc", "ld", "nasm", "make", "pkg-config", "python3"):
            paths.append(Path(shutil.which(tool)))
    inputs = {str(p): digest(p) for p in paths}
    if name == "media":
        inputs["sysroot"] = json.loads((base / "sysroot.json").read_text())["files"]
        inputs["cpu"] = subprocess.check_output(["cc", "-dumpmachine"], text=True)
    return hashlib.sha256(json.dumps(inputs, sort_keys=True).encode()).hexdigest()


def prepare_media(stage, base):
    # Never compile in a previously configured source tree. The existing build
    # scripts verify both archives against their pinned SHA-256 before extraction.
    scripts = stage / "scripts"
    scripts.mkdir()
    for name in MEDIA:
        shutil.copyfile(SCRIPTS / name, scripts / name)
    build = stage / "build"
    build.mkdir()
    archives = base / "downloads"
    archives.mkdir(exist_ok=True)
    expected = set()
    for script in ("build-media.sh", "build-avif.sh"):
        for line in (scripts / script).read_text().splitlines():
            if line.startswith('echo "') and ' -c -' in line:
                checksum, filename = line.split('"')[1].split()
                expected.add((checksum, filename))
    for checksum, filename in expected:
        src = archives / filename
        if src.is_file() and not src.is_symlink() and digest(src) == checksum:
            shutil.copyfile(src, build / src.name)
    env = {k: os.environ[k] for k in (
        "PATH", "HOME", "PKG_CONFIG_PATH", "LIBRARY_PATH", "LD_LIBRARY_PATH",
        "toolbox_usr", "toolbox_lib", "JOBS", "HTTPS_PROXY", "https_proxy",
        "HTTP_PROXY", "http_proxy", "NO_PROXY", "no_proxy", "SSL_CERT_FILE",
        "CURL_CA_BUNDLE",
    ) if k in os.environ}
    env["MEDIA_BUILD"] = str(build)
    subprocess.run(["bash", "scripts/build-media.sh"], cwd=stage, env=env, check=True)
    for src in build.glob("*.tar.gz"):
        src.replace(archives / src.name)
    return stage / "src-tauri/runtime"


def check_runtime(runtime, allowed):
    # Subsequent installers verify and refresh their own files. Only exact
    # Linux vision artifacts may coexist with a reused media build.
    allowed.update(("libpdfium.so", "toolbox-documents", "document-NOTICES.txt", "file-NOTICES.txt",
                    "toolbox-vision", "libonnxruntime.so.1.23.2", "VISION-NOTICES.txt",
                    "eng.traineddata", "u2netp.onnx"))
    allowed.update(p.name for p in (ROOT / "docs/media-notices").iterdir())
    for existing in runtime.iterdir():
        if (existing.is_symlink() or not existing.is_file() or
                (existing.name not in allowed and
                 not existing.name.startswith(("pdf-", "pdfium-")))):
            raise ValueError(f"Unexpected runtime entry {existing}. Move it aside and retry.")


def prepare(name, base, refresh):
    start = time.monotonic()
    folder = base / name
    stamp = base / (name + ".json")
    key = key_for(name, base)
    ttl = 86400 if name == "sysroot" else None
    hit = not refresh and current(folder, stamp, key, ttl)
    if not hit:
        if folder.is_symlink():
            raise ValueError(f"Unexpected symlink at {folder}")
        with tempfile.TemporaryDirectory(dir=base) as work:
            stage = Path(work)
            if name == "sysroot":
                subprocess.run(["bash", SCRIPTS / "cloud-sysroot.sh"], cwd=stage, check=True)
                output = stage / "sysroot"
            else:
                output = prepare_media(stage, base)
            files = inventory(output)
            if not files:
                raise ValueError(f"Empty {name} build")
            metadata = stage / "manifest.json"
            metadata.write_text(json.dumps(dict(key=key, files=files, prepared=time.time())))
            if folder.exists():
                # Keep any pre-manifest installation intact on migration.
                folder.rename(stage / "previous" if stamp.exists() else base / (name + ".pre-cache"))
            output.rename(folder)
            metadata.replace(stamp)
    if name == "media":
        # Stage just the checked media files. PDF and document installers follow.
        runtime = ROOT / "src-tauri/runtime"
        if runtime.is_symlink():
            raise ValueError("Unexpected runtime symlink")
        runtime.mkdir(exist_ok=True)
        check_runtime(runtime, {p.name for p in folder.iterdir()})
        for src in folder.iterdir():
            dst = runtime / src.name
            if src.is_symlink() or dst.is_symlink():
                raise ValueError("Unexpected media symlink")
            if not dst.exists() or digest(src) != digest(dst) or src.stat().st_mode != dst.stat().st_mode:
                with tempfile.TemporaryDirectory(dir=runtime) as work:
                    tmp = Path(work) / src.name
                    shutil.copy2(src, tmp)
                    tmp.replace(dst)
    print(f"{name} {'verified' if hit else 'prepared'} in {time.monotonic()-start:.2f}s")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("component", choices=("sysroot", "media"))
    parser.add_argument("base", type=Path)
    parser.add_argument("--refresh", action="store_true")
    args = parser.parse_args()
    if platform.system() != "Linux" or platform.machine() != "x86_64":
        parser.error("Cloud tooling requires Linux x86_64")
    prepare(args.component, args.base, args.refresh)
