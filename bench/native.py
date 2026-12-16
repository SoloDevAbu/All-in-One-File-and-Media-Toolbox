"""Measure a release native-smoke build on a quiet, dedicated host."""

import itertools
import json
import os
import platform
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

import psutil

MIB = 1024**2


def webkit():
    # macOS launches helpers through XPC, outside the Unix parent chain.
    if sys.platform != "darwin":
        return set()
    return {
        p.pid
        for p in psutil.process_iter(["name"])
        if "webkit" in (p.info["name"] or "").lower()
    }


def sample(root, excluded):
    members = {root, *root.children(recursive=True)}
    for pid in webkit() - excluded:
        try:
            members.add(psutil.Process(pid))
        except psutil.NoSuchProcess:
            pass
    rss = 0
    cpu = {}
    for process in members:
        try:
            times = process.cpu_times()
            rss += process.memory_info().rss
            cpu[process.pid] = times.user + times.system
        except psutil.NoSuchProcess:
            continue
    return rss / MIB, cpu


def measure(binary, folder, count):
    excluded = webkit()
    start = time.perf_counter()
    app = subprocess.Popen(
        [binary],
        stdout=subprocess.PIPE,
        text=True,
        env=dict(os.environ, TOOLBOX_BENCH=str(folder)),
    )
    root = psutil.Process(app.pid)
    data = {
        "system": platform.system(),
        "arch": platform.machine(),
        "cores": os.cpu_count(),
        "binary_bytes": binary.stat().st_size,
    }
    idle = []
    settled = []
    peak = 0

    def read():
        for line in app.stdout:
            if line.startswith("PERF "):
                event = json.loads(line[5:])
                if "ready" in event:
                    data["startup_ms"] = (time.perf_counter() - start) * 1000
                data.update(event)

    reader = threading.Thread(target=read, daemon=True)
    reader.start()
    try:
        while app.poll() is None:
            try:
                rss, cpu = sample(root, excluded)
            except psutil.NoSuchProcess:
                break
            peak = max(peak, rss)
            elapsed = time.perf_counter() - start
            if elapsed > 300:
                raise TimeoutError(data)
            since_ready = elapsed - data.get("startup_ms", 1e9) / 1000
            if 0.5 < since_ready < 61.8 and not data.get("active"):
                idle.append((elapsed, rss, cpu))
            if 8.5 < since_ready < 69.8 and not data.get("active"):
                settled.append((elapsed, rss, cpu))
            time.sleep(0.2 if 0 < since_ready < 69 else 0.04)
        reader.join(5)
        if app.wait(timeout=5) or data.get("count") != count:
            raise RuntimeError(data)
    finally:
        if app.poll() is None:
            app.kill()
            app.wait()

    def usage(window):
        duration = window[-1][0] - window[0][0]
        if duration < 60:
            raise RuntimeError("Insufficient idle interval")
        seconds = sum(
            max(0, value - prev.get(pid, 0))
            for (_, _, prev), (_, _, curr) in itertools.pairwise(window)
            for pid, value in curr.items()
        )
        return duration, 100 * seconds / duration

    duration, idle_cpu = usage(idle)
    settled_duration, settled_cpu = usage(settled)
    data.update(
        peak_mib=peak,
        idle_seconds=duration,
        idle_cpu_pct=idle_cpu,
        settled_cpu_pct=settled_cpu,
        settled_seconds=settled_duration,
        idle_mib=sum(m for _, m, _ in idle) / len(idle),
        processes=len(idle[-1][2]),
    )
    return {k: round(v, 3) if isinstance(v, float) else v for k, v in data.items()}


if __name__ == "__main__":
    binary = Path(sys.argv[1]).resolve()
    count = int(sys.argv[2])
    with tempfile.TemporaryDirectory() as folder:
        for i in range(count):
            with open(Path(folder) / f"sample-{i}.bin", "wb") as f:
                f.truncate(MIB if count == 100 else (1024 * MIB if i == 0 else 4096))
        try:
            result = measure(binary, folder, count)
        except Exception as exc:
            print(f"::error::Native benchmark failed {exc}")
            raise
        if max(result["rendered"], result["jobs_rendered"]) > 64:
            raise RuntimeError("Row virtualization budget exceeded")
        print(json.dumps(result))
        Path(sys.argv[3]).write_text(json.dumps(result, indent=2) + "\n")
