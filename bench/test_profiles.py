import tempfile
import unittest
from pathlib import Path

from components import frontend
from native import recovery_stats


class Profiles(unittest.TestCase):
    def test_dashboard_counts_preloads_once_and_omits_deferred_modules(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "index.html").write_text(
                '<script type="module" src="/entry.js"></script>'
                '<link rel="modulepreload" href="/entry.js">'
                '<link rel="modulepreload" href="/vendor.js">'
                '<link rel="stylesheet" href="/style.css">'
            )
            for name in ("entry.js", "vendor.js", "style.css", "lazy.js"):
                (root / name).write_bytes(b"abc")
            self.assertEqual(
                frontend(root), {"/entry.js": 3, "/vendor.js": 3, "/style.css": 3}
            )

    def test_recovery_excludes_teardown_and_rejects_lingering_workers(self):
        data = [(i / 10, 132, {"desktop": 30, "webview": 102}) for i in range(30)]
        data.append((3, 0, {}))
        self.assertEqual(recovery_stats(data), (132, {"desktop": 30, "webview": 102}))
        for name in ("ffmpeg.exe", "ffprobe", "toolbox-documen"):
            data[23] = (2.3, 135, {name: 3})
            with self.assertRaisesRegex(RuntimeError, "worker"):
                recovery_stats(data)
        with self.assertRaisesRegex(RuntimeError, "interval"):
            recovery_stats([])


if __name__ == "__main__":
    unittest.main()
