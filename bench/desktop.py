"""Phase 8.1 native interaction and short state comparisons, alongside native.py."""
import json
import os
import queue
import statistics
import subprocess
import sys
import threading
import time
from pathlib import Path

import psutil
from native import sample, webkit


def measure(binary, capture=None):
    excluded = webkit()
    states = {}
    events = queue.Queue()
    mode = "capture" if capture else "bench"
    with subprocess.Popen(
        [binary], env=dict(os.environ, TOOLBOX_DESKTOP=mode),
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, errors="replace"
    ) as app:
        def read():
            for line in app.stdout:
                events.put(line.strip())
        thread = threading.Thread(target=read, daemon=True)
        thread.start()
        root = psutil.Process(app.pid)
        phase = None
        started = time.monotonic()
        log = []
        try:
            while True:
                if time.monotonic() - started > 120:
                    raise TimeoutError(f"Drop Zone stalled at {phase}")
                if app.poll() is not None:
                    thread.join(timeout=2)
                while not events.empty():
                    line = events.get()
                    log.append(line)
                    if not line.startswith("PERF "):
                        continue
                    event = json.loads(line[5:])
                    if "failure" in event:
                        raise RuntimeError(event["failure"])
                    if "desktop" not in event:
                        continue
                    phase = event["desktop"]
                    states[phase] = []
                    if capture and phase in ("compact", "actions", "settings"):
                        title = "File and Media Toolbox" if phase == "settings" else "Toolbox Drop Zone"
                        time.sleep(0.35)
                        subprocess.run(["import", "-window", title, str(capture / f"drop-{phase}.png")],
                                       timeout=5, check=True)
                if app.returncode is not None:
                    break
                if phase:
                    try:
                        states[phase].append((time.monotonic(), *sample(root, excluded)))
                    except psutil.NoSuchProcess:
                        pass
                time.sleep(0.05)
            if app.returncode or "Native interaction passed" not in log:
                raise RuntimeError(" ".join(log)[-1500:])
        finally:
            if app.poll() is None:
                app.kill()

    report = {}
    for key in "main compact both actions panel processing recovered tray settings settled".split():
        rows = states[key]
        if not rows:
            raise RuntimeError(f"No samples for {key}")
        # Exclude transitions from idle averages, retain every sample for peaks.
        settled = rows if key == "processing" else rows[len(rows)//3:]
        duration = settled[-1][0] - settled[0][0]
        cpu = sum(max(0, value - prev.get(pid, value))
                  for (_, _, prev), (_, _, cur) in zip(settled, settled[1:])
                  for pid, value in cur.items())
        mean = statistics.mean(r[1] for r in settled)
        report[key] = dict(mean_mib=round(mean, 2), samples=len(settled),
                           delta_mib=round(mean - report.get("main", {}).get("mean_mib", mean), 2),
                           peak_mib=round(max(r[1] for r in rows), 2),
                           cpu_pct=round(cpu * 100 / duration, 2) if duration else None)
    return report


if __name__ == "__main__":
    try:
        folder = Path(sys.argv[4]) if sys.argv[3:4] == ["--capture"] else None
        if folder:
            folder.mkdir(parents=True, exist_ok=True)
        result = measure(sys.argv[1], folder)
        Path(sys.argv[2]).write_text(json.dumps(result, indent=2), encoding="utf8")
        print("::notice::DROPZONE " + json.dumps(result))
    except Exception as exc:
        print("::error::" + str(exc).replace("\n", " ")[:1500])
        raise
