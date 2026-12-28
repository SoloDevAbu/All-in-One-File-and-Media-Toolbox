"""Exercise real installer transitions only on disposable GitHub-hosted runners."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time
import zipfile
from release import ID, REPORT, VERSION, mounted, require, sha

WIN = sys.platform == "win32"
PRIOR = json.loads(Path(__file__).with_name("previous-installers.json").read_text())
EXT = ".exe" if WIN else ".dmg"


def fetch(folder):
    """Pin bytes while retained. After the published deadline explicitly build from pinned source."""
    import datetime
    artifact, digest = PRIOR["windows" if WIN else "darwin"]
    archive = os.environ.get("TOOLBOX_PREVIOUS_ARCHIVES")
    if archive:
        path = Path(archive) / f"{artifact}.zip"
    elif datetime.datetime.now(datetime.timezone.utc) >= datetime.datetime.fromisoformat(PRIOR["rebuild_after"]):
        with Path(os.environ["GITHUB_OUTPUT"]).open("a") as output:
            print("rebuild=" + PRIOR["commit"], file=output)
        return
    else:
        api = f"repos/{PRIOR['repository']}/actions/artifacts/{artifact}"
        info = json.loads(subprocess.check_output(["gh", "api", api], stderr=subprocess.DEVNULL))
        require(not info["expired"] and info["workflow_run"]["head_sha"] == PRIOR["commit"]
                and info["id"] == artifact and info["digest"] == "sha256:" + digest,
                "Unavailable or unexpected previous installer")
        path = folder / "earlier.zip"
        with path.open("xb") as out:
            subprocess.run(["gh", "api", api + "/zip"], stdout=out, stderr=subprocess.DEVNULL, check=True)
    extract(path, folder, digest)
    record(folder)


def extract(path, folder, digest):
    require(sha(path) == digest, "Previous installer archive digest mismatch")
    with zipfile.ZipFile(path) as z:
        item, = z.infolist()
        require(item.filename.endswith(EXT) and 0 < item.file_size < 500_000_000, "Unexpected archive")
        with z.open(item) as src, (folder / ("previous" + EXT)).open("xb") as dest:
            shutil.copyfileobj(src, dest)


def rebuild(folder):
    from release import HOST, ROOT
    prior = ROOT / "previous-source"
    target = "x86_64-pc-windows-msvc" if WIN else "aarch64-apple-darwin"

    def git(*args):
        return subprocess.check_output(["git", *args], cwd=prior).decode().strip()

    require(git("rev-parse", "HEAD") == PRIOR["commit"] and
            git("rev-parse", "HEAD^{tree}") == PRIOR["tree"] and
            not git("status", "--porcelain", "--ignored"), "Wrong or dirty previous source")
    require(json.loads((prior / "package.json").read_text())["version"] == PRIOR["version"] != VERSION,
            "Wrong previous version")
    # Reuse verified sidecars only while their source and recipes are identical.
    for name in ("vision", "document-worker", "scripts/build-media.sh", "scripts/build-avif.sh",
                 "scripts/avif.c", "scripts/mac-codecs.sh", "scripts/apple-media.mk", "scripts/pack-media.py",
                 "scripts/pdf-runtime.py", "scripts/build-vision.py", "scripts/build-documents.py"):
        require(git("rev-parse", "HEAD:" + name) == subprocess.check_output(
            ["git", "rev-parse", "HEAD:" + name], cwd=ROOT).decode().strip(),
            "Rebuild previous sidecars independently after changes to " + name)
    runtime = prior / "src-tauri/runtime"
    shutil.copytree(HOST / "runtime", runtime)
    pnpm = shutil.which("pnpm")
    subprocess.run([pnpm, "install", "--frozen-lockfile"], cwd=prior, check=True)
    # Restore the original frontend notices and build the actual 0.1.0 app and installer.
    subprocess.run([sys.executable, "scripts/file-notices.py"], cwd=prior, check=True)
    bundle = "nsis" if WIN else "dmg"
    subprocess.run([pnpm, "tauri", "build", "--target", target, "--bundles", bundle,
                    "--config", "src-tauri/media.conf.json", "--", "--locked"], cwd=prior, check=True)
    installer, = (prior / "src-tauri/target" / target / "release/bundle" / bundle).glob("*" + EXT)
    shutil.copyfile(installer, folder / ("previous" + EXT))
    (folder / "rebuilt").touch()
    record(folder)


def record(folder):
    (folder / "previous.sha256").write_text(sha(folder / ("previous" + EXT)))


def run(*args):
    subprocess.run(args, check=True, timeout=300)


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
    require(previous.is_file() and sha(previous) == (folder / "previous.sha256").read_text(),
            "Missing or modified verified predecessor")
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
            with mounted(previous) as prior:
                run("ditto", prior, app)
            verify(binary, PRIOR["version"])
            # The verifier applies the exact signed .app.tar.gz to this isolated copy.
            run("cargo", "run", "--locked", "--manifest-path", "src-tauri/Cargo.toml",
                "--example", "verify_update", "--", folder / "update.tar.gz", folder / "update.tar.gz.sig",
                folder / "test.pub", binary)
            verify(binary, VERSION)
            require(sha(binary) == sha(current / "Contents/MacOS/media-toolbox"), "DMG/update mismatch")
            intact()
            shutil.rmtree(app)
            intact()
            run("ditto", current, app)
            verify(binary, VERSION)
    intact()
    result = {"previous_version": PRIOR["version"],
              "previous_sha256": sha(previous), "previous_commit": PRIOR["commit"],
              "previous_origin": "rebuild" if (folder / "rebuilt").exists() else "archive",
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
        fetch(folder)
    elif sys.argv[1] == "rebuild":
        rebuild(folder)
    else:
        delivered, = (temp / "delivered").glob("*" + EXT)
        require(sha(delivered) == Path("performance/installer.sha256").read_text().split()[0], "Unverified installer")
        exercise(folder, delivered, temp / "ToolboxInstall")
