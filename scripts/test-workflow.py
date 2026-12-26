"""Exercise reuse and failure paths without mutating the checkout or downloading tools."""
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

from cloud_runtime import current, inventory, check_runtime

SCRIPTS = Path(__file__).resolve().parent


class WorkflowTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def test_repeat_vision_setup(self):
        for name in ("file-NOTICES.txt", "toolbox-vision", "libonnxruntime.so.1.23.2", "VISION-NOTICES.txt",
                     "eng.traineddata", "u2netp.onnx"):
            (self.root / name).touch()
        check_runtime(self.root, set())
        (self.root / "u2net.onnx").touch()
        with self.assertRaises(ValueError):
            check_runtime(self.root, set())

    def test_vision_fallback_keeps_the_same_digest_gate(self):
        def unavailable(args, check):
            self.assertTrue(check)
            if args[-1].startswith("https://raw.githubusercontent.com/"):
                raise subprocess.CalledProcessError(22, args)
            self.assertEqual(args[-1], "https://api.github.com/repos/tesseract-ocr/tessdata_best/contents/eng.traineddata?ref=main")
            self.assertIn("Accept: application/vnd.github.raw+json", args)
            Path(args[args.index("-o") + 1]).write_bytes(b"corrupt")

        with mock.patch.dict(os.environ, VISION_BUILD=str(self.root), TOOLBOX_DOWNLOADS=str(self.root)), \
                mock.patch.object(sys, "argv", ["build-vision.py", "--test-packs"]), \
                mock.patch.object(subprocess, "run", side_effect=unavailable) as curl:
            with self.assertRaisesRegex(ValueError, "Untrusted dependency"):
                runpy.run_path(str(SCRIPTS / "build-vision.py"))
            self.assertEqual(curl.call_count, 2)
            self.assertFalse((self.root / "eng-best.traineddata").exists())

    def test_local_manifest(self):
        root = self.root / "cache"
        root.mkdir()
        tool = root / "tool"
        tool.write_bytes(b"original")
        stamp = self.root / "manifest.json"
        record = dict(files=inventory(root), key="inputs", prepared=time.time())
        stamp.write_text(json.dumps(record))
        self.assertTrue(current(root, stamp, "inputs", 86400))
        self.assertFalse(current(root, stamp, "other"))
        if os.name == "posix":
            link = root / "alias"
            link.symlink_to(tool)
            self.assertFalse(current(root, stamp, "inputs"))
            link.unlink()
            mode = tool.stat().st_mode
            tool.chmod(0o755)
            self.assertFalse(current(root, stamp, "inputs"))
            tool.chmod(mode)
        tool.write_bytes(b"modified")
        self.assertFalse(current(root, stamp, "inputs"))
        tool.write_bytes(b"original")
        stamp.write_text(json.dumps(dict(record, prepared=0)))
        self.assertFalse(current(root, stamp, "inputs", 86400))
        stamp.write_text("{")
        self.assertFalse(current(root, stamp, "inputs"))

    def test_wheel_checksum(self):
        wheel = runpy.run_path(str(SCRIPTS / "pdf-runtime.py"))["wheel"]
        src = self.root / "source"
        data = b"known content"
        digest = hashlib.sha256(data).hexdigest()
        cached = self.root / (digest + ".whl")
        cached.write_bytes(data)
        self.assertEqual(wheel(src.as_uri(), digest, self.root), data)
        cached.write_bytes(b"corrupt")
        src.write_bytes(b"unexpected")
        with self.assertRaisesRegex(SystemExit, "checksum mismatch"):
            wheel(src.as_uri(), digest, self.root)
        src.write_bytes(data)
        self.assertEqual(wheel(src.as_uri(), digest, self.root), data)
        self.assertEqual(cached.read_bytes(), data)

    def test_frontend_reuse(self):
        env = dict(os.environ, GIT_DIR=subprocess.check_output(
            ["git", "rev-parse", "--absolute-git-dir"], text=True).strip())

        def run(mode, **extra):
            return subprocess.run(["node", SCRIPTS / "ci-frontend.mjs", mode],
                                  cwd=self.root, env={**env, **extra},
                                  capture_output=True, text=True)

        for name in ("src", "dist", "dist/native", "node_modules"):
            (self.root / name).mkdir()
        for name in ("src/main.tsx", "panel.html", "index.html", "dist/index.html", "dist/native/index.html", "package.json",
                     "pnpm-lock.yaml", "vite.config.ts", "tsconfig.json"):
            (self.root / name).write_text("initial")
        self.assertNotEqual(run("verify").returncode, 0)
        for mode in ("record", "verify"):
            result = run(mode)
            self.assertEqual(result.returncode, 0, result.stderr)
        # TAURI_ENV_PLATFORM comes from the Rust target triple, including Darwin.
        target = {"darwin": "aarch64-apple-darwin", "win32": "x86_64-pc-windows-msvc",
                  "linux": "x86_64-unknown-linux-gnu"}[sys.platform]
        result = run("verify", TAURI_ENV_PLATFORM=target.split("-")[2])
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertNotEqual(run("verify", GITHUB_RUN_ATTEMPT="new").returncode, 0)
        self.assertNotEqual(run("verify", TAURI_ENV_PLATFORM="foreign").returncode, 0)
        for name in ("src/main.tsx", "panel.html", "dist/index.html", "dist/native/index.html", "pnpm-lock.yaml"):
            (self.root / name).write_text("changed")
            self.assertNotEqual(run("verify").returncode, 0)
            (self.root / name).write_text("initial")


if __name__ == "__main__":
    unittest.main()
