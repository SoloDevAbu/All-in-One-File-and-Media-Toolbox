"""Local protected signing lane. No upload, release, or auto-publication action."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
from urllib.parse import urlsplit
from release import check, dump, HOST, ID, mac_update, require, ROOT, sha, sign_update, TARGETS, VERSION

WIN = sys.platform == "win32"


def run(*args, **kwargs):
    subprocess.run(args, check=True, **kwargs)


def credentials():
    target = "x86_64-pc-windows-msvc" if WIN else "aarch64-apple-darwin"
    require(sys.platform in ("win32", "darwin") and f"host: {target}" in
            subprocess.check_output(["rustc", "-vV"], text=True), "Wrong signing host")
    require(os.environ.get("TOOLBOX_SIGN_CANDIDATE") == VERSION, "Confirm the exact version")
    require(not os.environ.get("GITHUB_ACTIONS"), "Signing is outside public CI")
    require(not subprocess.check_output(["git", "status", "--porcelain"]), "Use a clean reviewed commit")
    for name in ("TOOLBOX_UPDATE_BASE", "TOOLBOX_DOWNLOAD_ORIGIN"):
        url = urlsplit(os.environ[name])
        require(url.scheme == "https" and url.hostname and not url.username and not url.password
                and not url.fragment and not url.query and url.path.endswith("/"), "Invalid HTTPS configuration")
    key = Path(os.environ.pop("TAURI_SIGNING_PRIVATE_KEY_PATH")).resolve(strict=True)
    require(not key.is_relative_to(ROOT) and key.is_file(), "Keep the key outside the checkout")
    require(not os.environ.get("TAURI_SIGNING_PRIVATE_KEY"), "Only an external signing key file is supported")
    password = os.environ.pop("TAURI_SIGNING_PRIVATE_KEY_PASSWORD")
    require(password and os.environ["TOOLBOX_UPDATE_PUBLIC_KEY"].strip(), "Missing signing inputs")
    return target, key, password


def notarize(item):
    with tempfile.TemporaryDirectory() as tmp:
        archive = item
        if item.suffix == ".app":
            archive = Path(tmp) / "application.zip"
            run("ditto", "-c", "-k", "--keepParent", item, archive)
        result = subprocess.check_output(["xcrun", "notarytool", "submit", archive, "--keychain-profile",
                                          os.environ["NOTARY_PROFILE"], "--wait", "--output-format", "json"])
        require(json.loads(result)["status"] == "Accepted",
                "Notarization was not accepted")
    run("xcrun", "stapler", "staple", item)
    run("xcrun", "stapler", "validate", item)
    run("codesign", "--verify", "--deep", "--strict", item)


def build(target, output):
    bundle = HOST / "target" / target / "release/bundle"
    require(not bundle.exists(), "Use a fresh private packaging target")
    from redistribution import generate
    tools = HOST / "runtime"
    generate(target, tools / "cargo-NOTICES.txt")
    for file in ("BUILD.txt", "VISION-NOTICES.txt", "file-NOTICES.txt", "document-NOTICES.txt",
                 "eng.traineddata", "u2netp.onnx", "media-packages.txt", "media-origins.txt", "FFmpeg-LGPL.txt"):
        require((tools / file).is_file(), f"Missing {file}")
    for file in (ROOT / "docs/media-notices").iterdir():
        shutil.copyfile(file, tools / file.name)
    args = [shutil.which("pnpm"), "tauri", "build", "--config", "src-tauri/media.conf.json", "--target", target]
    if WIN:
        cert = os.environ["WINDOWS_CERT_SHA1"]
        require(re.fullmatch(r"[a-fA-F0-9]{40}", cert), "Invalid signing certificate identifier")
        timestamp = os.environ["WINDOWS_TIMESTAMP_URL"]
        require(timestamp.startswith("https://"), "Set HTTPS timestamp service")
        config = {"bundle": {"windows": {"certificateThumbprint": cert, "timestampUrl": timestamp,
                                          "tsp": True, "digestAlgorithm": "sha256"}}}
        run(*args, "--config", json.dumps(config), "--bundles", "nsis", "--", "--locked")
        installer, = bundle.glob("nsis/*.exe")
        binary = bundle.parent / "media-toolbox.exe"
        for item in (installer, binary):
            run("signtool", "verify", "/pa", "/all", "/v", item)
        return installer, installer
    identity = os.environ["APPLE_SIGNING_IDENTITY"]
    require(identity.startswith("Developer ID Application: ") and os.environ["NOTARY_PROFILE"], "Missing Developer ID")
    # Bind vision hashes after signing the nested runtime, before compiling the host.
    for file in sorted(tools.iterdir()):
        if file.suffix == ".dylib" or file.name in ("ffmpeg", "ffprobe", "toolbox-documents", "toolbox-vision"):
            run("codesign", "--force", "--options", "runtime", "--timestamp", "--sign", identity, file)
    run(*args, "--bundles", "app", "--", "--locked")
    app, = bundle.glob("macos/*.app")
    run(app / "Contents/MacOS/media-toolbox", "--verify-bundled-media")
    team = re.search(r"\(([A-Z0-9]{10})\)$", identity)
    require(team, "Include the expected Apple Team ID")
    run("codesign", "--verify", "--strict", "--deep", "-R",
        f'anchor apple generic and identifier "{ID}" and certificate leaf[subject.OU] = "{team[1]}" '
        'and certificate leaf[field.1.2.840.113635.100.6.1.13] exists', app)
    notarize(app)
    run("spctl", "--assess", "--type", "execute", app)
    dmg = output / f"Toolbox-{VERSION}-arm64.dmg"
    with tempfile.TemporaryDirectory() as tmp:
        run("ditto", app, Path(tmp) / app.name)
        (Path(tmp) / "Applications").symlink_to("/Applications")
        run("hdiutil", "create", "-srcfolder", tmp, "-format", "ULMO", "-volname", "File and Media Toolbox", dmg)
    run("codesign", "--timestamp", "--sign", identity, dmg)
    notarize(dmg)
    run("hdiutil", "verify", dmg)
    return dmg, mac_update(dmg, output)


def main():
    check()
    target, key, password = credentials()
    output = Path(os.environ["TOOLBOX_PRIVATE_OUTPUT"]).resolve()
    require(not output.is_relative_to(ROOT), "Use an external private directory")
    output.mkdir(mode=0o700)
    installer, payload = build(target, output)
    if WIN:
        installer = payload = Path(shutil.copyfile(installer, output / installer.name))
    pub = output / "verification.pub"
    pub.write_text(os.environ["TOOLBOX_UPDATE_PUBLIC_KEY"].strip())
    signature = sign_update(payload, key, pub, False, password)
    dump(output / "update.json", {"product": ID, "version": VERSION, "target": TARGETS[target], "notes":
         Path(os.environ["TOOLBOX_CHANGELOG"]).read_text(encoding="utf8"), "sha256": sha(payload),
         "bytes": payload.stat().st_size, "signature": signature})
    (output / "SHA256SUMS").write_text("".join(f"{sha(p)}  {p.name}\n" for p in {installer, payload}))


if __name__ == "__main__":
    main()
