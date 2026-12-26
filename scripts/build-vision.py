"""Build a private, CPU-only worker. No Python or build tools ship with it."""
import hashlib
import os
import platform
import shutil
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path

root = Path(__file__).resolve().parents[1]
runtime = root / "src-tauri/runtime"
runtime.mkdir(exist_ok=True)
work = Path(os.environ.get("VISION_BUILD", root / "src-tauri/target/vision")).resolve()
cache = Path(os.environ.get("TOOLBOX_DOWNLOADS", work / "downloads")).resolve()
cache.mkdir(exist_ok=True, parents=True)
work.mkdir(exist_ok=True, parents=True)
win = sys.platform == "win32"
raw = "https://raw.githubusercontent.com/"
release = "https://github.com/"
arch, digest, dll = {
    ("darwin", "arm64"): ("osx-arm64", "b4d513ab2b26f088c66891dbbc1408166708773d7cc4163de7bdca0e9bbb7856", "libonnxruntime.1.23.2.dylib"),
    ("win32", "amd64"): ("win-x64", "0b38df9af21834e41e73d602d90db5cb06dbd1ca618948b8f1d66d607ac9f3cd", "onnxruntime.dll"),
    ("linux", "x86_64"): ("linux-x64", "1fa4dcaef22f6f7d5cd81b28c2800414350c10116f5fdd46a2160082551c5f9b", "libonnxruntime.so.1.23.2"),
}[sys.platform, platform.machine().lower()]


def fetch(name, url, expected):
    path = cache / name
    if not path.exists() or hashlib.sha256(path.read_bytes()).hexdigest() != expected:
        tmp = path.with_suffix(".part")
        curl = ["curl", "--proto", "=https", "--proto-redir", "=https", "-fsSL",
                "--retry", "2", "-o", tmp]
        try:
            subprocess.run([*curl, url], check=True)
        except subprocess.CalledProcessError:
            if not url.startswith(raw):
                raise
            # GitHub's raw host can return 503 independently of its contents API.
            # Only fixed build inputs reach here. Both routes use the same pin.
            owner, repo, ref, file = url[len(raw):].split("/", 3)
            api = f"https://api.github.com/repos/{owner}/{repo}/contents/{file}?ref={ref}"
            subprocess.run([*curl, "-H", "Accept: application/vnd.github.raw+json", api], check=True)
        if hashlib.sha256(tmp.read_bytes()).hexdigest() != expected:
            raise ValueError(f"Untrusted dependency: {name}")
        tmp.replace(path)
    return path


# Only the explicit developer test tier fetches optional packs. Never put
# them in the runtime or resolve model URLs from the desktop.
if sys.argv[1:] == ["--test-packs"]:
    fetch("eng-best.traineddata", raw+"tesseract-ocr/tessdata_best/main/eng.traineddata",
          "8280aed0782fe27257a68ea10fe7ef324ca0f8d85bd2fd145d1c2b560bcb66ba")
    fetch("u2net.onnx", release+"danielgatis/rembg/releases/download/v0.0.0/u2net.onnx",
          "8d10d2f3bb75ae3b6d527c77944fc5e7dcd94b29809d47a739a7a728a912b491")
    sys.exit(0)


def unpack(archive):
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as z:
            z.extractall(work)
    else:
        with tarfile.open(archive) as t:
            t.extractall(work, filter="data")


def cmake(*args):
    subprocess.run(["cmake", *args], check=True)


ort = f"onnxruntime-{arch}-1.23.2"
name = ort + (".zip" if win else ".tgz")
unpack(fetch(name, release + "microsoft/onnxruntime/releases/download/v1.23.2/" + name, digest))
unpack(fetch("lept.tgz", "https://codeload.github.com/DanBloomberg/leptonica/tar.gz/refs/tags/1.86.0",
             "b4447faf61a8786a9b211d58d4103d85d47fd3a5dd418d5a6bc525d41db54ccc"))
unpack(fetch("tess.tgz", "https://codeload.github.com/tesseract-ocr/tesseract/tar.gz/refs/tags/5.5.2",
             "6235ea0dae45ea137f59c09320406f5888383741924d98855bd2ce0d16b54f21"))
lept = work / "leptonica-1.86.0"
tess = work / "tesseract-5.5.2"
prefix = work / "static"
lb, tb = work / "lept-build", work / "tess-build"
opts = ["-A", "x64"] if win else ["-G", "Ninja"]
opts += ["-DCMAKE_BUILD_TYPE=Release", "-DSW_BUILD=OFF", "-DBUILD_SHARED_LIBS=OFF",
         "-DCMAKE_POLICY_VERSION_MINIMUM=3.5"]
cmake("-S", lept, "-B", lb, *opts, f"-DCMAKE_INSTALL_PREFIX={prefix}",
      *(f"-DENABLE_{lib}=OFF" for lib in "ZLIB PNG TIFF JPEG WEBP GIF OPENJPEG".split()))
cmake("--build", lb, "--config", "Release", "--parallel", "4")
cmake("--install", lb, "--config", "Release")
with (tess / "CMakeLists.txt").open("a") as f:
    f.write(f"""
add_executable(toolbox-vision "{root.as_posix()}/vision/worker.cpp")
target_compile_features(toolbox-vision PRIVATE cxx_std_17)
target_include_directories(toolbox-vision PRIVATE "{(work / ort).as_posix()}/include")
target_link_libraries(toolbox-vision PRIVATE libtesseract ${{CMAKE_DL_LIBS}})
if(MSVC)
  set(CMAKE_INSTALL_SYSTEM_RUNTIME_LIBS_SKIP TRUE)
  include(InstallRequiredSystemLibraries)
  file(WRITE "${{CMAKE_BINARY_DIR}}/vision-crt.txt" "${{CMAKE_INSTALL_SYSTEM_RUNTIME_LIBS}}")
endif()
""")
cmake("-S", tess, "-B", tb, *opts, f"-DCMAKE_PREFIX_PATH={prefix}",
      "-DBUILD_TRAINING_TOOLS=OFF", "-DDISABLE_CURL=ON", "-DDISABLE_ARCHIVE=ON",
      "-DDISABLE_TIFF=ON", "-DGRAPHICS_DISABLED=ON", "-DENABLE_NATIVE=OFF")
cmake("--build", tb, "--config", "Release", "--target", "toolbox-vision", "--parallel", "4")
worker = next(tb.rglob("toolbox-vision.exe" if win else "toolbox-vision"))
shutil.copy(worker, runtime)
if win:
    # ONNX Runtime depends on the MSVC release CRT even with a static OCR
    # build. Use the toolchain's app-local redist list, never System32.
    copied = set()
    for item in (tb / "vision-crt.txt").read_text().split(";"):
        path = Path(item)
        if path.name.lower().startswith(("vcruntime140", "msvcp140", "concrt140")):
            if path.parent.name != "Microsoft.VC143.CRT" or path.suffix.lower() != ".dll":
                raise ValueError(f"Unexpected CRT origin {path}")
            shutil.copy(path, runtime)
            copied.add(path.name.lower())
    required = {"msvcp140.dll", "msvcp140_1.dll", "vcruntime140.dll", "vcruntime140_1.dll"}
    if not required.issubset(copied):
        raise RuntimeError(f"Missing x64 VS 2022 release redistributables: {required - copied}")
else:
    subprocess.run(["strip", runtime / worker.name], check=True)
    if sys.platform == "darwin":
        subprocess.run(["codesign", "-fs", "-", runtime / worker.name], check=True)
shutil.copy(work / ort / "lib" / dll, runtime)
shutil.copy(fetch("eng.traineddata", raw + "tesseract-ocr/tessdata_fast/main/eng.traineddata",
                  "7d4322bd2a7749724879683fc3912cb542f19906c83bcc1a52132556427170b2"), runtime)
shutil.copy(fetch("u2netp.onnx", release + "danielgatis/rembg/releases/download/v0.0.0/u2netp.onnx",
                  "309c8469258dda742793dce0ebea8e6dd393174f89934733ecc8b14c76f4ddd8"), runtime)
notices = {
    "Tesseract 5.5.2": tess / "LICENSE",
    "Leptonica 1.86.0": lept / "leptonica-license.txt",
    "ONNX Runtime 1.23.2": work / ort / "LICENSE",
    "ONNX third parties": work / ort / "ThirdPartyNotices.txt",
    "English fast": fetch("tessdata_fast.txt", raw+"tesseract-ocr/tessdata_fast/main/LICENSE",
                         "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30"),
    "English best (optional)": fetch("tessdata_best.txt", raw+"tesseract-ocr/tessdata_best/main/LICENSE",
                                   "a6cba85bc92e0cff7a450b1d873c0eaa2e9fc96bf472df0247a26bec77bf3ff9"),
    "U-2-Net (Qin et al.), https://github.com/xuebinqin/U-2-Net. Converted to ONNX by rembg.": fetch("U2-LICENSE", raw+"xuebinqin/U-2-Net/master/LICENSE",
                                 "c71d239df91726fc519c6eb72d318ec65820627232b2f796219e87dcf35d0ab4"),
    "rembg ONNX conversions": fetch("rembg.txt", raw+"danielgatis/rembg/master/LICENSE.txt",
                                    "90a3215072968fd304669c5389f04f1274a587abdd0507d99dead0f5511f8999"),
}
with (runtime / "VISION-NOTICES.txt").open("wb") as f:
    for title, path in notices.items():
        f.write(f"\n\n{title}\n".encode() + path.read_bytes())
