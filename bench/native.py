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


def sample(root, excluded, details=None, *, names=False):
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
            size = process.memory_info().rss
            rss += size
            if details is not None:
                key = "desktop" if process.pid == root.pid else "helpers"
                if names and key == "helpers":
                    key = process.name().lower()
                details[key] = details.get(key, 0) + size / MIB
            cpu[process.pid] = times.user + times.system
        except psutil.NoSuchProcess:
            continue
    return rss / MIB, cpu


def recovery_stats(samples):
    # Stop half a second before exit so teardown can't masquerade as recovery.
    if not samples or samples[-1][0] - samples[0][0] < 2:
        raise RuntimeError("Missing settled post-processing interval")
    tail = [(rss, parts) for t, rss, parts in samples if 0.5 <= samples[-1][0] - t <= 1.5]
    if len(tail) < 2:
        raise RuntimeError("Too few post-processing samples")
    totals = {}
    for _, parts in tail:
        for name, rss in parts.items():
            if name.startswith(("toolbox-documen", "ffmpeg", "ffprobe")):
                raise RuntimeError("Processing worker survived workspace closure")
            totals[name] = totals.get(name, 0) + rss
    return (
        round(sum(r for r, _ in tail) / len(tail), 3),
        {k: round(v / len(tail), 2) for k, v in totals.items()},
    )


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
    idle_desktop = []
    recovered = []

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
                parts = {}
                rss, cpu = sample(root, excluded, parts, names="recovery_cycles" in data)
            except psutil.NoSuchProcess:
                break
            peak = max(peak, rss)
            elapsed = time.perf_counter() - start
            if elapsed > 300:
                raise TimeoutError(data)
            since_ready = elapsed - data.get("startup_ms", 1e9) / 1000
            if 0.5 < since_ready < 61.8 and not data.get("active"):
                idle.append((elapsed, rss, cpu))
                idle_desktop.append(parts["desktop"])
            if 8.5 < since_ready < 69.8 and not data.get("active"):
                settled.append((elapsed, rss, cpu))
            if data.get("recovery_cycles"):
                recovered.append((elapsed, rss, parts))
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
    recovery, components = recovery_stats(recovered)
    data.update(
        idle_desktop_mib=sum(idle_desktop) / len(idle_desktop),
        recovery_mib=recovery,
        recovery_components_mib=components,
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
        stages = {k: result.get(k) for k in (
            "main_to_setup_ms", "setup_ms", "main_to_load_ms", "dom_interactive_ms",
            "dom_content_ms", "render_start_ms", "page_sample_ms", "idle_desktop_mib",
            "recovery_cycles", "recovery_mib", "recovery_components_mib",
        )}
        print("::notice::STAGES", count, json.dumps(stages))
        print(json.dumps(result))
        Path(sys.argv[3]).write_text(json.dumps(result, indent=2) + "\n")
