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


def copy(src):
    dst = target / src.name
    if dst.name not in copied:
        copied.add(dst.name)
        shutil.copyfile(src, dst)
        dst.chmod(0o755)
        link(dst)
    return dst


def link(dst):
    if mac:
        for line in output("otool", "-L", dst).splitlines()[1:]:
            name = line.strip().split(" (")[0]
            if name.startswith(("/usr/lib/", "/System/")):
                continue
            lib = Path(name)
            if lib.name == dst.name:
                continue
            if not lib.exists():
                lib = prefix / "lib" / lib.name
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
    link(path)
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
    assert not any(p.name.startswith("libvpx") for p in target.glob("*.dylib"))
    assert "h264_videotoolbox" in encoders and "hevc_videotoolbox" in encoders
print(version)
