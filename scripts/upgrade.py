"""Exercise real installer transitions only on disposable GitHub-hosted runners."""
import contextlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
import zipfile
from release import ID, REPORT, VERSION, require, sha

WIN = sys.platform == "win32"
PRIOR = json.loads(Path(__file__).with_name("previous-installers.json").read_text())
EXT = ".exe" if WIN else ".dmg"


def fetch(folder, required):
    artifact, digest = PRIOR["windows" if WIN else "darwin"]
    api = f"repos/{PRIOR['repository']}/actions/artifacts/{artifact}"
    # A 404 after retention cannot be counted as an upgrade pass.
    info = subprocess.run(["gh", "api", api], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    if info.returncode or json.loads(info.stdout)["expired"]:
        require(not required, "Supply a retained prior installer and verified digest before candidate validation")
        print("::warning::Earlier artifact unavailable. Version-to-version upgrade unverified.")
        return
    require(json.loads(info.stdout)["workflow_run"]["head_sha"] == PRIOR["commit"], "Unexpected prior commit")
    path = folder / "earlier.zip"
    with path.open("wb") as out:
        subprocess.run(["gh", "api", api + "/zip"], stdout=out, stderr=subprocess.DEVNULL, check=True)
    require(sha(path) == digest, "Previous installer archive digest mismatch")
    with zipfile.ZipFile(path) as z:
        item, = z.infolist()
        require(item.filename.endswith(EXT) and item.file_size < 500_000_000, "Unexpected archive")
        with z.open(item) as src, (folder / ("previous" + EXT)).open("wb") as dest:
            shutil.copyfileobj(src, dest)


def run(*args):
    subprocess.run(args, check=True, timeout=300)


@contextlib.contextmanager
def mounted(dmg):
    with tempfile.TemporaryDirectory() as mount:
        run("hdiutil", "attach", "-readonly", "-nobrowse", "-mountpoint", mount, dmg)
        try:
            app, = Path(mount).glob("*.app")
            yield app
        finally:
            run("hdiutil", "detach", mount)


def verify(binary, version):
    require(binary.is_file(), "Missing executable")
    if WIN:
        import winreg
        base = r"Software\Microsoft\Windows\CurrentVersion\Uninstall"
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, base) as parent:
            keys = [winreg.EnumKey(parent, i) for i in range(winreg.QueryInfoKey(parent)[0])]
            matches = []
            for key in keys:
                with winreg.OpenKey(parent, key) as child:
                    try:
                        if winreg.QueryValueEx(child, "DisplayName")[0] == "File and Media Toolbox":
                            matches.append(winreg.QueryValueEx(child, "DisplayVersion")[0])
                    except FileNotFoundError:
                        continue
        require(matches == [version], f"Unexpected uninstall registration {matches}")
    else:
        import plistlib
        with (binary.parents[1] / "Info.plist").open("rb") as f:
            info = plistlib.load(f)
        require(info["CFBundleIdentifier"] == ID and info["CFBundleShortVersionString"] == version,
                "Wrong app identity or version")
    run(binary, "--verify-bundled-media")


def exercise(folder, delivered, destination):
    previous = folder / ("previous" + EXT)
    profile = (Path(os.environ["APPDATA"]) if WIN else Path.home() / "Library/Application Support") / ID
    profile.mkdir(parents=True, exist_ok=True)
    markers = {}
    for relative in ("destination.json", "vision-packs-v1/preservation.test", "WebView/IndexedDB/history.test",
                     "WebView/Local Storage/preferences.test", "workflow-presets.test"):
        path = profile / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        if not path.exists():
            path.write_bytes(b'null' if relative == 'destination.json' else os.urandom(256))
        markers[path] = sha(path)

    def intact():
        require(all(sha(p) == h for p, h in markers.items()), "Installer changed the user profile")

    if WIN:
        binary = destination / "media-toolbox.exe"

        def remove():
            run(destination / "uninstall.exe", "/S")
            for _ in range(150):
                if not binary.exists() and not (destination / "uninstall.exe").exists():
                    return
                time.sleep(0.2)
            raise RuntimeError("Uninstaller did not remove application")

        # The first install and its architecture check run in desktop.yml.
        remove()
        intact()
        if previous.exists():
            run(previous, "/S", f"/D={destination}")
            verify(binary, PRIOR["version"])
        run(delivered, "/S", "/UPDATER", f"/D={destination}")
        verify(binary, VERSION)
        intact()
        remove()
        intact()
        run(delivered, "/S", f"/D={destination}")
        verify(binary, VERSION)
    else:
        app = folder / "File and Media Toolbox.app"
        binary = app / "Contents/MacOS/media-toolbox"
        with mounted(delivered) as current:
            if previous.exists():
                with mounted(previous) as prior:
                    run("ditto", prior, app)
                verify(binary, PRIOR["version"])
                # The verifier applies the exact signed .app.tar.gz to this isolated copy.
                run("cargo", "run", "--locked", "--manifest-path", "src-tauri/Cargo.toml",
                    "--example", "verify_update", "--", folder / "update.tar.gz", folder / "update.tar.gz.sig",
                    folder / "test.pub", binary)
            else:
                run("ditto", current, app)
            verify(binary, VERSION)
            require(sha(binary) == sha(current / "Contents/MacOS/media-toolbox"), "DMG/update mismatch")
            intact()
            shutil.rmtree(app)
            intact()
            run("ditto", current, app)
            verify(binary, VERSION)
    intact()
    result = {"previous_version": PRIOR["version"] if previous.exists() else None,
              "version": VERSION, "reinstall": True, "profile_markers": len(markers), "sha256": sha(delivered)}
    (REPORT / "upgrade.json").write_text(json.dumps(result))
    print("::notice::Installer lifecycle", result)


if __name__ == "__main__":
    require(os.environ.get("RUNNER_ENVIRONMENT") == "github-hosted" and sys.platform in ("darwin", "win32"),
            "This test needs a disposable GitHub-hosted desktop runner")
    temp = Path(os.environ["RUNNER_TEMP"])
    folder = temp / "compatibility"
    if sys.argv[1] == "fetch":
        folder.mkdir()
        fetch(folder, sys.argv[2] == "required")
    else:
        delivered, = (temp / "delivered").glob("*" + EXT)
        require(sha(delivered) == Path("performance/installer.sha256").read_text().split()[0], "Unverified installer")
        exercise(folder, delivered, temp / "ToolboxInstall")
