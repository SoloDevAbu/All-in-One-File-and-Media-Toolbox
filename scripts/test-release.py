import json
import tempfile
import tarfile
from contextlib import nullcontext
import unittest
from pathlib import Path
from unittest.mock import patch
import release
import redistribution
import package_sources
import upgrade
import zipfile


class PolicyTests(unittest.TestCase):
    def test_previous_archive_checks_bytes_before_extraction(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            path = root / "old.zip"
            with zipfile.ZipFile(path, "w") as z:
                z.writestr("setup" + upgrade.EXT, b"previous")
            with self.assertRaises(ValueError):
                upgrade.extract(path, root, "0" * 64)
            upgrade.extract(path, root, release.sha(path))
            self.assertEqual((root / ("previous" + upgrade.EXT)).read_bytes(), b"previous")

    def test_runtime_drift_and_missing_text(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            stage, installed = root / "runtime", root / "installed"
            for directory in (stage, installed):
                directory.mkdir()
                for name in (*redistribution.REQUIRED, "worker"):
                    (directory / name).write_bytes(b"original")
            with patch.object(redistribution, "HOST", root):
                redistribution.verify_runtime(installed)
                (installed / "worker").write_bytes(b"modified")
                with self.assertRaises(ValueError):
                    redistribution.verify_runtime(installed)
                (stage / "cargo-NOTICES.txt").write_bytes(b"")
                with self.assertRaisesRegex(ValueError, "Missing cargo"):
                    redistribution.verify_runtime(installed)

    def test_platform_sources_are_revision_specific(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            package = "mingw-w64-ucrt-x86_64-lame 4.1-1"
            (root / "media-packages.txt").write_text(package + "\nunknown 1.0-1\n")
            pending = package_sources.collect(root, root / "missing", root)
            self.assertEqual(len(pending), 3)
            self.assertIn("unreviewed revision", pending[-1])
            (root / "lame-4.1.tar.gz").write_bytes(b"not the package source")
            with self.assertRaisesRegex(ValueError, "Wrong source"):
                package_sources.collect(root, root / "changed", root)
            (root / "mingw.tgz").write_bytes(b"modified recipes")
            with self.assertRaisesRegex(ValueError, "Unverified MSYS2"):
                package_sources.collect(root, root / "wrong-recipes", root)

    def test_npm_source_integrity(self):
        version = json.loads((release.ROOT / "node_modules/react/package.json").read_text())["version"]
        source = redistribution.npm_source("react", version)
        self.assertEqual(len(source["hashes"][0]["content"]), 128)
        with self.assertRaises(ValueError):
            redistribution.npm_source("react", "0.0.0-unknown")

    def test_semver(self):
        for version in ["01.0.2", "0.1", "1.2.3-beta", "0.0.0", "1.2.65536", "v1.0.0", "1.2.3+extra"]:
            with self.assertRaises(ValueError):
                release.validate(version)
        self.assertEqual(release.validate("1.20.3"), "1.20.3")

    def test_wrong_identity_or_signing_policy(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in ("Cargo.toml", "Cargo.lock"):
                (root / name).write_bytes((release.HOST / name).read_bytes())
            config = json.loads((release.HOST / "tauri.conf.json").read_text())
            with patch.object(release, "HOST", root):
                for path, value in [(("identifier",), "foreign"), (("version",), "0.0.1"),
                                    (("bundle", "windows", "allowDowngrades"), True),
                                    (("plugins", "updater", "requireSignedVersion"), False)]:
                    copy = json.loads(json.dumps(config))
                    block = copy
                    for key in path[:-1]:
                        block = block[key]
                    block[path[-1]] = value
                    release.dump(root / "tauri.conf.json", copy)
                    with self.assertRaises(ValueError):
                        release.check()

    def test_update_uses_only_the_mounted_app(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            app = root / "mounted/File and Media Toolbox.app"
            app.mkdir(parents=True)
            (app / "binary").write_bytes(b"exact downloaded bytes")
            (app.parent / "sibling").write_bytes(b"omit")
            with patch.object(release, "mounted", return_value=nullcontext(app)) as mount:
                archive = release.mac_update(root / "candidate.dmg", root)
            mount.assert_called_once_with(root / "candidate.dmg")
            with tarfile.open(archive) as f:
                self.assertEqual(f.getnames(), [app.name, app.name + "/binary"])
                self.assertEqual(f.extractfile(app.name + "/binary").read(), b"exact downloaded bytes")

    def test_candidate_produces_no_release(self):
        jobs = (release.ROOT / ".github/workflows/candidate.yml").read_text()
        self.assertIn("environment: release-candidate", jobs)
        self.assertIn("github.ref == 'refs/heads/main'", jobs)
        for unsafe in ["contents: write", "secrets: inherit", "gh release", "native-smoke", "pull_request_target"]:
            self.assertNotIn(unsafe, jobs)


if __name__ == "__main__":
    unittest.main()
