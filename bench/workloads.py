"""Run isolated workloads so high-water marks from one cannot hide another."""

import argparse
import itertools
import json
import statistics
import subprocess
import sys
import threading
import time
from pathlib import Path

import psutil

MIB = 1024**2


def run(binary, kind, n):
    with subprocess.Popen(
        [binary, kind, str(n)], stdout=subprocess.PIPE, text=True
    ) as proc:
        marks = []

        def read_marks():
            for line in proc.stdout:
                marks.append((time.monotonic(), json.loads(line)["ms"]))

        reader = threading.Thread(target=read_marks, daemon=True)
        reader.start()
        samples = []
        peak = 0
        cpu = 0.0
        process = psutil.Process(proc.pid)
        started = time.monotonic()
        while proc.poll() is None:
            try:
                mem = process.memory_info()
                times = process.cpu_times()
                cpu = max(cpu, times.user + times.system)
                rss = mem.rss / MIB
                peak = max(peak, rss, getattr(mem, "peak_wset", 0) / MIB)
                if rss:
                    samples.append((time.monotonic(), rss))
            except psutil.NoSuchProcess:
                break
            if time.monotonic() - started > 600:
                proc.kill()
                raise TimeoutError(kind)
            time.sleep(0.01)
        if proc.wait():
            raise RuntimeError((kind, n))
        reader.join()
        times = [ms for _, ms in marks]
        assert len(times) == (5 if kind in ("queue", "batch") else 1)
        ms = statistics.median(times)
        result = {
            "ms": round(ms, 3),
            "peak_mib": round(peak, 2),
            "sampled_cpu_seconds": round(cpu, 3),
        }
        if kind in ("queue", "batch"):
            # Workloads rest for 150 ms after each cycle. Sample inside each rest.
            rests = [
                min(r for t, r in samples if 0.02 <= t - mark <= 0.14)
                for mark, _ in marks
            ]
            result.update(
                files_s=round(n * 1000 / ms),
                rests_mib=[round(r, 2) for r in rests],
                cycles_ms=[round(v, 3) for v in times],
            )
            if (
                all(b > a + 1 for a, b in itertools.pairwise(rests))
                and rests[-1] - rests[0] > 32
            ):
                raise RuntimeError(f"Repeated memory growth: {rests}")
        if kind == "stream":
            result["mib_s"] = round(n / MIB * 1000 / ms, 1)
        return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("binary")
    parser.add_argument("report", type=Path)
    parser.add_argument("--full", action="store_true")
    parser.add_argument("--legacy", action="store_true")
    args = parser.parse_args()
    cases = [
        ("queue", 100),
        ("cancel", 64 * MIB),
        ("stream", 128 * MIB),
        ("image", 3840),
    ]
    if not args.legacy:
        cases.extend(
            [
                ("batch", 100),
                ("pipeline", 3840),
                ("preview", 1920),
                ("image_cancel", 1920),
                ("avif", 192),
            ]
        )
    if args.full:
        cases.extend([("stream", 1024 * MIB), ("stream", 10240 * MIB + 1)])
        if not args.legacy:
            cases.extend(
                [
                    ("queue", 1000),
                    ("queue", 10000),
                    ("image", 7680),
                    ("batch", 1000),
                    ("batch", 10000),
                    ("pipeline", 7680),
                    ("preview", 7680),
                ]
            )
    output = {}
    for kind, n in cases:
        name = f"{kind}_{n}"
        output[name] = run(args.binary, kind, n)
        print(name, output[name], flush=True)
        args.report.write_text(json.dumps(output, indent=2) + "\n")
    if (
        args.full
        and output["stream_10737418241"]["peak_mib"]
        > output["stream_1073741824"]["peak_mib"] + 16
    ):
        sys.exit("Checksum memory grew by more than 16 MiB")

    # Preserve the original gate input and job order. Two additional short
    # trials distinguish first-run variance from sustained conversion cost.
    if not args.legacy:
        image = output["image_3840"]
        image["trials_ms"] = [image["ms"]] + [
            run(args.binary, "image", 3840)["ms"] for _ in range(2)
        ]
        args.report.write_text(json.dumps(output, indent=2) + "\n")
        print("::notice::Workload samples (ms)", json.dumps({
            "queue_100": output["queue_100"]["cycles_ms"],
            "image_3840": image["trials_ms"],
        }))
