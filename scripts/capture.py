"""Capture the native image and media workspaces in the Cloud Xvfb test session."""

import json
import os
import subprocess
import sys
import time
from pathlib import Path

screens = Path("test-results/native-images")
screens.mkdir(parents=True, exist_ok=True)
expected = {"batch", "workflow", "presets", "history", "ocr","cutout","archive", "rename", "metadata", "compress", "convert", "crop", "resize", "video", "audio", "gif", "pdf", "pdf-compress", "pdf-raster", "doc-sheet","doc-text","doc-slides","doc-extract"}
with subprocess.Popen(
    [sys.argv[1]],
    stdout=subprocess.PIPE,
    env=dict(os.environ, TOOLBOX_CAPTURE="1"),
    text=True,
) as app:
    for line in app.stdout:
        print(line, end="", flush=True)
        if not line.startswith("PERF "):
            continue
        name = json.loads(line[5:]).get("capture")
        if name in expected:
            # WebKit may report a decoded image before Xvfb paints the frame.
            # Sample midway through the driver's 950 ms hold on this screen.
            time.sleep(0.5)
            subprocess.run(
                [
                    "import",
                    "-window",
                    "File and Media Toolbox",
                    str(screens / f"{name}.png"),
                ],
                check=True,
            )
            expected.remove(name)
    if app.wait() or expected:
        raise SystemExit("Could not capture every native workspace")
