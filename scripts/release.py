"""Non-publishing candidate checks. Run from the repository root, Python 3.11+."""
import contextlib
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
HOST = ROOT / "src-tauri"
REPORT = ROOT / "candidate"
VERSION = json.loads((ROOT / "package.json").read_text())["version"]
ID = "com.solodevabu.toolbox"
TARGETS = {"x86_64-pc-windows-msvc": "windows-x86_64", "aarch64-apple-darwin": "darwin-aarch64"}
CLI = ["node", str(ROOT / "node_modules/@tauri-apps/cli/tauri.js")]


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def dump(path, data):
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf8")


def validate(version):
    require(re.fullmatch(r"(?:0|[1-9]\d{0,4})(?:\.(?:0|[1-9]\d{0,4})){2}", version, re.ASCII)
            and all(int(x) <= 65535 for x in version.split(".")) and version != "0.0.0",
            "Use a stable numeric SemVer compatible with Windows")
    return version


def sync():
    """Project the package.json authority into the two native manifests."""
    validate(VERSION)
    for name, pattern in (("Cargo.toml", r'(?m)^version = "[^"]+"'),
                          ("tauri.conf.json", r'"version": "[^"]+"')):
        path = HOST / name
        old = path.read_text()
        match = re.search(pattern, old)
        require(match, "Missing version field")
        value = f'version = "{VERSION}"' if name == "Cargo.toml" else f'"version": "{VERSION}"'
        path.write_text(old[:match.start()] + value + old[match.end():])
    subprocess.run(["cargo", "metadata", "--offline", "--manifest-path", str(HOST / "Cargo.toml"),
                    "--format-version", "1"], stdout=subprocess.DEVNULL, check=True)


def check():
    validate(VERSION)
    conf = json.loads((HOST / "tauri.conf.json").read_text())
    lock = tomllib.loads((HOST / "Cargo.lock").read_text())
    package = tomllib.loads((HOST / "Cargo.toml").read_text())["package"]
    versions = [p["version"] for p in lock["package"] if p["name"] == package["name"]]
    require(versions == [VERSION] and package["version"] == conf["version"] == VERSION, "Version mismatch")
    require(conf["identifier"] == ID and conf["productName"] == "File and Media Toolbox"
            and conf["bundle"]["publisher"] == "SoloDevAbu", "Identity migration requires review")
    windows = conf["bundle"]["windows"]
    require(windows["webviewInstallMode"]["type"] == "offlineInstaller" and not windows["allowDowngrades"]
            and windows["nsis"]["installMode"] == "currentUser", "Unexpected Windows install policy")
    config = conf["plugins"]["updater"]
    require(config == {"pubkey": "", "requireSignedVersion": True, "allowDowngrades": False},
            "Unsafe updater configuration")
    for name in ("icon.png", "icon.icns", "icon.ico"):
        path = "icons/" + name
        require(path in conf["bundle"]["icon"] and (HOST / path).stat().st_size > 256, "Missing product icon")
    print(f"Candidate identity verified {ID} {VERSION}")


def inventory(target):
    """Conservative build inventory includes build and test dependencies."""
    from redistribution import cargo_expression, generate, native_components, npm_source
    installed = json.loads((ROOT / "performance/components.json").read_text())
    if TARGETS[target].startswith("windows"):
        installed["microsoft"] = json.loads((ROOT / "performance/microsoft.json").read_text())
    dump(REPORT / "installed.json", installed)
    with tempfile.TemporaryDirectory() as tmp:
        notices = Path(tmp) / "cargo-NOTICES.txt"
        selected = generate(target, notices)
        require(sha(notices) == installed["runtime"][notices.name], "Target notices changed")
    components = {}
    texts = {}
    index = []
    seen = set()
    for root in (HOST, ROOT / "document-worker"):
        packages = tomllib.loads((root / "Cargo.lock").read_text())["package"]
        graph = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--format-version", "1", "--locked"], cwd=root))
        for item in graph["packages"]:
            key = (item["name"], item["version"])
            if not item.get("source") or key in seen:
                continue
            seen.add(key)
            refs = []
            directory = Path(item["manifest_path"]).parent
            for path in sorted(directory.iterdir()):
                if path.is_file() and not path.is_symlink() and path.name.upper().startswith(
                        ("LICENSE", "LICENCE", "NOTICE", "COPYING", "COPYRIGHT")):
                    text = path.read_text(encoding="utf8", errors="replace").strip()
                    if text:
                        refs.append(str(texts.setdefault(text, len(texts)+1)))
            index.append(f"{key[0]} {key[1]} {item.get('license')} {item.get('repository')} " +
                         (",".join(refs) or "REVIEW-MISSING-TEXT"))
        lookup = {(p["name"], p["version"]): p.get("license") for p in graph["packages"]}
        for p in packages:
            k = p["name"], p["version"]
            entry = {"type": "library", "name": k[0], "version": k[1]}
            if lookup.get(k):
                entry["licenses"] = [{"expression": cargo_expression(lookup[k])}]
            if "checksum" in p:
                entry["hashes"] = [{"alg": "SHA-256", "content": p["checksum"]}]
            components["cargo:" + "@".join(k)] = entry
    with (REPORT / "cargo-notices.txt").open("w", encoding="utf8") as out:
        print(*sorted(index), sep="\n", file=out)
        for text, i in texts.items():
            print(f"\n[{i}]\n{text}", file=out)
    frontend = json.loads(subprocess.check_output([shutil.which("pnpm"), "licenses", "list", "--prod", "--json"]))
    for license_id, packages in frontend.items():
        for p in packages:
            for version in p["versions"]:
                components["npm:" + p["name"] + "@" + version] = dict(
                    type="library", name=p["name"], version=version, licenses=[{"expression": license_id}],
                    **npm_source(p["name"], version))
    runtime = HOST / "runtime"
    for file in sorted(runtime.iterdir()):
        require(file.is_file() and not file.is_symlink(), "Unexpected runtime entry")
        components["file:" + file.name] = {"type": "file", "name": file.name,
            "hashes": [{"alg": "SHA-256", "content": sha(file)}]}
    require(installed["runtime"] == {p.name: sha(p) for p in runtime.iterdir()},
            "Runtime changed since installation")
    selected.extend(native_components(target, runtime))
    selected.extend({"bom-ref": ref, **item} for ref, item in sorted(components.items())
                    if ref.startswith("npm:") and item["name"] not in {
                        "@fontsource-variable/inter", "@types/react", "@types/react-dom", "csstype"})
    for file in installed.get("microsoft", []):
        selected.append({"type": "application" if file["name"].lower().endswith(".exe") else "library",
                         "name": file["name"], "version": file["version"], "publisher": file["publisher"],
                         "bom-ref": "microsoft:" + file["name"],
                         "hashes": [{"alg": "SHA-256", "content": file["sha256"]}]})
    for path, data in installed["files"].items():
        selected.append({"type": "file", "name": path, "bom-ref": "installed:" + path,
                         "hashes": [{"alg": "SHA-256", "content": data["sha256"]}]})
    dump(REPORT / "target.cdx.json", {"bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1,
         "metadata": {"component": {"name": ID, "version": VERSION, "type": "application",
                                     "description": target + " normal Rust closure, production JS and installed files"}},
         "components": selected})
    for notice in runtime.glob("*.txt"):
        if "NOTICES" in notice.name or notice.name in ("media-packages.txt","BUILD.txt"):
            shutil.copyfile(notice, REPORT / notice.name)
    dump(REPORT / "sbom.cdx.json", {"bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1,
         "metadata": {"component": {"name": ID, "version": VERSION, "type": "application",
                                     "description": target + " build inventory and runtime files"}},
         "components": [{"bom-ref": ref, **item} for ref, item in sorted(components.items())]})


def sign_update(package, key_file, pubkey, test, password=None):
    """Route private signing credentials only to the CLI. Never print key output."""
    env = {**os.environ, "TAURI_SIGNING_PRIVATE_KEY_PATH": str(key_file)}
    env.pop("TAURI_SIGNING_PRIVATE_KEY", None)
    if not test:
        require(password, "Missing signing password")
        env["TAURI_SIGNING_PRIVATE_KEY_PASSWORD"] = password
    if test:
        env["TAURI_SIGNING_PRIVATE_KEY_PASSWORD"] = ""
    subprocess.run([*CLI, "signer", "sign", "--app-version", VERSION, str(package)],
                   check=True, env=env, stdout=subprocess.DEVNULL)
    detached = Path(str(package) + ".sig")
    subprocess.run(["cargo", "run", "--locked", "--manifest-path", str(HOST / "Cargo.toml"),
                    "--example", "verify_update", "--", package, detached, pubkey], check=True)
    return detached.read_text().strip()


@contextlib.contextmanager
def mounted(dmg):
    with tempfile.TemporaryDirectory() as mount:
        subprocess.run(["hdiutil", "attach", "-readonly", "-nobrowse", "-mountpoint", mount, dmg],
                       check=True, timeout=300)
        try:
            app, = Path(mount).glob("*.app")
            yield app
        finally:
            subprocess.run(["hdiutil", "detach", mount], check=True, timeout=300)


def mac_update(dmg, tmp):
    # A DMG-only Tauri build is free to remove its intermediate macos/ bundle.
    with mounted(dmg) as app:
        payload = Path(tmp) / (app.name + ".tar.gz")
        subprocess.run(["tar", "-czf", payload, "-C", app.parent, app.name], check=True,
                       env={**os.environ, "COPYFILE_DISABLE": "1"})
    return payload


def evidence(target):
    check()
    require(target in TARGETS, "Unknown target")
    REPORT.mkdir(exist_ok=True)
    bundle = HOST / "target" / target / "release/bundle"
    windows = TARGETS[target].startswith("windows")
    installer, = bundle.glob("nsis/*.exe" if windows else "dmg/*.dmg")
    require(Path("performance/installer.sha256").read_text().strip() == f"{sha(installer)}  {installer.name}",
            "Installer changed after verification")
    require(not any(os.getenv(k) for k in ("TAURI_SIGNING_PRIVATE_KEY", "TAURI_SIGNING_PRIVATE_KEY_PATH",
                                         "APPLE_CERTIFICATE", "APPLE_SIGNING_IDENTITY")), "Test jobs must be secret-free")
    with tempfile.TemporaryDirectory() as tmp:
        key = Path(tmp) / "ephemeral.key"
        subprocess.run([*CLI, "signer", "generate", "--ci", "-w", key], check=True, stdout=subprocess.DEVNULL)
        pub = Path(str(key) + ".pub")
        payload = installer if windows else mac_update(installer, tmp)
        signature = sign_update(payload, key, pub, True)
        if not windows:
            folder = Path(os.environ["RUNNER_TEMP"]) / "compatibility"
            shutil.copyfile(payload, folder / "update.tar.gz")
            shutil.copyfile(str(payload) + ".sig", folder / "update.tar.gz.sig")
            shutil.copyfile(pub, folder / "test.pub")
        sums = {p.name: sha(p) for p in (installer, payload)}
        (REPORT / "SHA256SUMS").write_text("".join(f"{v}  {k}\n" for k, v in sums.items()))
        manifest = {"product": ID, "target": TARGETS[target], "version": VERSION, "notes": "Verification only",
                    "bytes": payload.stat().st_size, "sha256": sha(payload), "signature": signature}
        dump(REPORT / "manifest.json", {"test_only": True, "publishable": False,
             "platform_signed": False, "notarized": False, "commit": os.environ["GITHUB_SHA"],
             "installer": {"bytes": installer.stat().st_size, "sha256": sha(installer)},
             "test_public_key": pub.read_text().strip(), "update": manifest})
    inventory(target)


if __name__ == "__main__":
    action = sys.argv[1]
    if action == "sync":
        sync()
    elif action == "evidence":
        evidence(sys.argv[2])
    else:
        require(action == "check", "Unknown action")
    check()
