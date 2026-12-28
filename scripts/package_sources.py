"""Reviewed package revisions only. Never execute code from a recipe or unpack arbitrary paths."""
import json
import os
from pathlib import Path
import shutil
import tarfile

from release import ROOT, require, sha

PINS = ROOT / "scripts/platform-sources.json"


def collect(runtime, output, cache):
    """Stage matching local source inputs. Missing material remains a release blocker."""
    pins = json.loads(PINS.read_text())
    packages = (runtime / "media-packages.txt").read_text().splitlines()
    require(packages, "Empty media package list")
    output.mkdir()
    shutil.copyfile(PINS, output / PINS.name)
    missing = []
    for package in packages:
        if package in ("lame 3.100", "opus 1.6.1", "libvpx 1.16.0"):
            continue  # already verified by the five upstream archive pins
        spec = pins["packages"].get(package)
        if not spec:
            missing.append(package + " (unreviewed revision)")
            continue
        dest = output / spec["directory"]
        dest.mkdir()
        if package.startswith("mingw-"):
            recipes = cache / "mingw.tgz"
            if recipes.exists():
                copy_recipe(recipes, dest, pins["recipes"], spec)
            else:
                missing.append(package + " (MSYS2 recipe and patches)")
        else:
            formula = runtime / "dav1d-formula.txt"
            require(spec["url"] in formula.read_text() and spec["sha256"] in formula.read_text(),
                    "Changed Homebrew formula")
            shutil.copyfile(formula, dest / "dav1d.rb")
        source = cache / spec["archive"]
        if source.is_file():
            require(sha(source) == spec["sha256"], f"Wrong source for {package}")
            shutil.copyfile(source, dest / source.name)
        else:
            missing.append(package + " (" + source.name + ")")
    return missing


def copy_recipe(archive, dest, pin, spec):
    require(sha(archive) == pin["sha256"], "Unverified MSYS2 recipe archive")
    prefix = Path("MINGW-packages-" + pin["commit"]) / dest.name
    with tarfile.open(archive) as tar:
        for item in tar:
            path = Path(item.name)
            if path.parent == prefix and item.isfile():
                with tar.extractfile(item) as src, (dest / path.name).open("xb") as out:
                    shutil.copyfileobj(src, out)
    recipe = (dest / "PKGBUILD").read_text()
    require(sha(dest / "PKGBUILD") == spec["recipe_sha256"], "Unexpected recipe")
    require(spec.get("commit", spec["sha256"]) in recipe, "Source not in reviewed recipe")
    for patch in dest.glob("*.patch"):
        require(sha(patch) in recipe, "Unexpected patch digest")

def mpl_sources(bom, output):
    """Use the actual locked crate archives. Never substitute a repository branch."""
    cache = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/cache"
    output.mkdir()
    for item in bom["components"]:
        if not item["bom-ref"].startswith("pkg:cargo/"):
            continue
        if not any("MPL-2.0" in row["expression"] for row in item.get("licenses", [])):
            continue
        name = f"{item['name']}-{item['version']}.crate"
        digest, = [h["content"] for h in item["hashes"] if h["alg"] == "SHA-256"]
        source = next((file for file in cache.glob("*/" + name) if sha(file) == digest), None)
        require(source, f"Missing matching MPL source archive {name}")
        shutil.copyfile(source, output / name)
