"""Measure generated media workloads, including descendants and staging files."""

import argparse
import os
import json
import shutil
import struct
import subprocess
import tempfile
import time
from pathlib import Path

import psutil

MIB = 1024**2


def staging_size(item):
    # Windows can report ACCESS_DENIED between delete-pending and unlink.
    # Only a confirmed disappearance counts as zero. Persistent errors fail.
    for attempt in range(4):
        try:
            return item.stat().st_size
        except FileNotFoundError:
            return 0
        except PermissionError as exc:
            if getattr(exc, "winerror", None) != 5 or attempt == 3:
                raise
            time.sleep(0.005)


def sparse_wave(path, gib):
    # A real RF64 PCM file. Holes read as silence. Exercise seeks beyond 32 bits.
    length = gib * 1024**3
    with path.open("wb") as f:
        f.write(
            struct.pack(
                "<4sI8sIQQQI",
                b"RF64",
                0xFFFFFFFF,
                b"WAVEds64",
                28,
                length + 72,
                length,
                length // 4,
                0,
            )
        )
        f.write(
            struct.pack(
                "<4sIHHIIHH4sI",
                b"fmt ",
                16,
                1,
                2,
                48000,
                192000,
                4,
                16,
                b"data",
                0xFFFFFFFF,
            )
        )
        f.truncate(length + 80)


def run(binary, kind, prepare=None):
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        env = None
        if prepare:
            prepare(root, kind)
            env = dict(os.environ, TEMP=folder, TMP=folder, TMPDIR=folder)
        if kind.startswith("seek"):
            sparse_wave(root / "source.wav", int(kind[4:]))
        peak = cpu = disk = 0
        gpu = None
        driver = shutil.which("nvidia-smi")
        last_gpu = 0
        memory = []
        prev = None
        with subprocess.Popen(
            [binary, kind, folder], env=env, stdout=subprocess.PIPE, text=True
        ) as p:
            process = psutil.Process(p.pid)
            while p.poll() is None:
                try:
                    now = time.monotonic()
                    rss = 0
                    clocks = {}
                    for task in [process, *process.children(recursive=True)]:
                        try:
                            rss += task.memory_info().rss
                            times = task.cpu_times()
                            clocks[task.pid] = times.user + times.system
                        except psutil.NoSuchProcess:
                            continue
                    if prev:
                        t, old = prev
                        if now - t >= 0.04:
                            cpu = max(
                                cpu,
                                100
                                * sum(
                                    max(0, c - old.get(pid, 0))
                                    for pid, c in clocks.items()
                                )
                                / (now - t),
                            )
                            prev = now, clocks
                    else:
                        prev = now, clocks
                    if driver and now - last_gpu >= 1:
                        last_gpu = now
                        value = subprocess.run(
                            [
                                driver,
                                "--query-gpu=utilization.gpu",
                                "--format=csv,noheader,nounits",
                            ],
                            check=False,
                            capture_output=True,
                            text=True,
                            timeout=5,
                        )
                        for line in value.stdout.splitlines():
                            if line.strip().isdigit():
                                gpu = max(gpu or 0, int(line))
                    peak = max(peak, rss)
                    memory.append(process.memory_info().rss)
                    stage = 0
                    for item in (root.rglob("*") if prepare else root.iterdir()):
                        if not item.name.startswith(("source.", "clip-")):
                            stage += staging_size(item)
                    disk = max(disk, stage)
                except psutil.NoSuchProcess:
                    pass
                time.sleep(0.015)
            output = p.stdout.read()
            if p.wait() != 0:
                raise RuntimeError(f"{kind} failed ({p.returncode})")
        if any(not f.name.startswith(("source.", "clip-")) for f in root.iterdir()):
            raise RuntimeError("Orphaned staging files")
        result = json.loads(output)
        result.update(
            peak_mib=round(peak / MIB, 2),
            peak_cpu_pct=round(cpu, 1) if cpu else None,
            device_gpu_pct=gpu,
            peak_staging_bytes=disk,
        )
        if kind in ("100", "1000", "repeat") and len(memory) > 5:
            result["parent_growth_mib"] = round(
                (memory[-2] - memory[len(memory) // 4]) / MIB, 2
            )
            if result["parent_growth_mib"] > 16:
                raise RuntimeError("Workload parent grew over 16 MiB after warmup")
        return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("binary")
    parser.add_argument("report", type=Path)
    parser.add_argument("--full", action="store_true")
    args = parser.parse_args()
    cases = ["720p", "1080p", "hardware", "gif", "timeline", "cancel", "100"]
    if args.full:
        cases.extend(["4k", "8k", "long", "seek1", "seek10", "seek12", "1000"])
    results = {}
    for name in cases:
        results[name] = run(args.binary, name)
        print("::notice::MEDIA", name, json.dumps(results[name]), flush=True)
        args.report.write_text(json.dumps(results, indent=2) + "\n")
