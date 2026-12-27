import json
import tempfile
import tarfile
from contextlib import nullcontext
import unittest
from pathlib import Path
from unittest.mock import patch
import release


class PolicyTests(unittest.TestCase):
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
