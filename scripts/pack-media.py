"""Collect only the shared libraries actually linked by our two CLI programs."""

import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

prefix, target = map(Path, sys.argv[1:])
mac = sys.platform == "darwin"
win = bool(os.getenv("MINGW_PREFIX")) or sys.platform.startswith(
    ("win", "msys", "cygwin")
)


def output(*argv):
    return subprocess.check_output(argv, text=True)


copied = set()
if mac:
    brew = Path(output("brew", "--prefix").strip())
    mac_lib_dirs = [
        prefix / "lib",
        brew / "lib",
        brew / "opt" / "dav1d" / "lib",
    ]


def mac_library(name, owner):
    # Resolve install names before relocating a dependency. @loader_path is
    # relative to the original library, not the copy in the runtime directory.
    path = Path(name)
    if path.is_absolute() and path.is_file():
        return path
    for directory in [owner.parent, *mac_lib_dirs]:
        candidate = directory / path.name
        if candidate.is_file():
            return candidate
    raise FileNotFoundError(f"{owner.name} cannot resolve {name}")


def copy(src):
    dst = target / src.name
    if dst.name not in copied:
        copied.add(dst.name)
        shutil.copyfile(src, dst)
        dst.chmod(0o755)
        link(dst, src)
    return dst


def link(dst, src):
    if mac:
        lines = output("otool", "-arch", "arm64", "-L", dst).splitlines()
        print(f"::notice::{dst.name} links " + " ".join(lines[1:]), flush=True)
        for line in lines[1:]:
            # Universal Mach-O files also print an architecture header.
            if not line[:1].isspace():
                continue
            name = re.split(r"\s+\(", line.strip(), maxsplit=1)[0]
            if name.startswith(("/usr/lib/", "/System/")):
                continue
            if Path(name).name == dst.name:
                continue
            try:
                lib = mac_library(name, src)
            except FileNotFoundError as error:
                raise SystemExit(f"::error::{error}") from error
            copy(lib)
            subprocess.run(
                ["install_name_tool", "-change", name, "@loader_path/" + lib.name, dst],
                check=True,
            )
        if dst.suffix == ".dylib":
            subprocess.run(
                ["install_name_tool", "-id", "@loader_path/" + dst.name, dst],
                check=True,
            )
        # Preserve all exported symbols required by the dynamic loader.
        subprocess.run(["strip", "-x", dst], check=True)
        subprocess.run(["codesign", "--force", "-s", "-", dst], check=True)
    if win:
        for name in re.findall(r"(?i)DLL Name: (\S+)", output("objdump", "-p", dst)):
            for root in [prefix / "bin", Path(os.environ["MINGW_PREFIX"]) / "bin"]:
                if (root / name).exists():
                    copy(root / name)
                    break


for tool in ["ffmpeg", "ffprobe"]:
    shutil.copyfile(
        prefix / "bin" / (tool + (".exe" if win else "")),
        target / (tool + (".exe" if win else "")),
    )
    path = target / (tool + (".exe" if win else ""))
    path.chmod(0o755)
    link(path, prefix / "bin" / path.name)
if not win and not mac:
    for lib in (prefix / "lib").glob("*.so.*"):
        if lib.name.count(".") == 2:
            copy(lib)
    os.environ["LD_LIBRARY_PATH"] = str(target) + ":" + os.getenv("LD_LIBRARY_PATH", "")
ffmpeg = target / ("ffmpeg.exe" if win else "ffmpeg")
version = output(ffmpeg, "-version")
assert "--disable-network" in version and not any(
    s in version for s in ("--enable-gpl", "--enable-nonfree", "--enable-version3")
)
(target / "BUILD.txt").write_text(version)
encoders = output(ffmpeg, "-hide_banner", "-encoders")
for name in ("libvpx ", "libvpx-vp9", "libmp3lame", "libopus", "gif", "aac", "mpeg4"):
    assert name in encoders, name
if mac:
    library = "libtoolbox-media.dylib"
    for tool in ("ffmpeg", "ffprobe"):
        assert "@loader_path/" + library in output("otool", "-L", target / tool)
    assert (target / library).is_file()
    assert not re.search(
        r"/lib(?:av(?:device|filter|format|codec|util)|sw(?:resample|scale))\.",
        output("otool", "-L", target / library),
    ), "FFmpeg is still linked as separate libraries"
    assert not any(
        p.name.startswith(("libvpx", "libmp3lame", "libmpg123", "libopus"))
        for p in target.glob("*.dylib")
    ), "Unexpected duplicate codec libraries"
    assert "h264_videotoolbox" in encoders and "hevc_videotoolbox" in encoders
print(version)
