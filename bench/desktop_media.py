"""Sample the native release smoke session including WebView and FFmpeg children."""

import collections
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import psutil
from native import recovery_stats, sample, webkit


def measure(binary):
    excluded = webkit()
    peak = workers = 0
    previous = None
    cpu = 0
    recent = collections.deque(maxlen=100)
    with (
        tempfile.TemporaryFile() as log,
        subprocess.Popen(
            [binary], stdout=log, stderr=log, env=dict(os.environ, TOOLBOX_RECOVERY="1")
        ) as app,
    ):
        root = psutil.Process(app.pid)
        started = time.monotonic()
        while app.poll() is None:
            now = time.monotonic()
            if now - started > 120:
                app.kill()
                raise TimeoutError("Native media benchmark exceeded two minutes")
            try:
                components = {}
                rss, clocks = sample(root, excluded, components, names=True)
                recent.append((now, rss, components))
                peak = max(peak, rss)
                workers = max(workers, len(clocks))
                if previous:
                    stamp, old = previous
                    if now - stamp >= 0.2:
                        usage = sum(
                            max(0, t - old.get(pid, 0)) for pid, t in clocks.items()
                        )
                        cpu = max(cpu, 100 * usage / (now - stamp))
                        previous = now, clocks
                else:
                    previous = now, clocks
            except psutil.NoSuchProcess:
                pass
            time.sleep(0.025)
        log.seek(0)
        output = log.read().decode(errors="replace")
        if app.wait() or "Native interaction passed" not in output:
            raise RuntimeError(output[-2000:])
        events = [
            json.loads(line[5:])
            for line in output.splitlines()
            if line.startswith("PERF ")
        ]
        timings = {e["timeline"]: e for e in events if "timeline" in e}
        if set(timings) != {"video", "audio", "gif"}:
            raise RuntimeError("Missing native media timeline measurements")
        if not any(e.get("recovering") for e in events) or not recent:
            raise RuntimeError("Missing recovery interval")
        recovery, components = recovery_stats(recent)
        return {
            "recovery_mib": recovery,
            "recovery_components_mib": components,
            "peak_mib": round(peak, 2),
            "peak_cpu_pct": round(cpu, 2),
            "max_processes": workers,
            "timelines": timings,
            "vision_ms": {e["vision"]:e["ms"] for e in events if "vision" in e},
            "pdf": next(e["pdf"] for e in events if "pdf" in e),
            "documents": next(e["documents"] for e in events if "documents" in e),
        }


if __name__ == "__main__":
    result = measure(sys.argv[1])
    Path(sys.argv[2]).write_text(json.dumps(result, indent=2) + "\n")
    print("::notice::MEDIA desktop", json.dumps(result))
