"""Collect release sizes and compare measurements on equivalent hosts."""

import json
import os
import platform
import sys
from pathlib import Path

import psutil

root = Path(sys.argv[1])
target = sys.argv[2]
release = Path("src-tauri/target") / target / "release"
windows = target.startswith("x86_64-pc-windows")
(installer,) = (release / "bundle").glob("nsis/*.exe" if windows else "dmg/*.dmg")
native = json.loads((root / "native.json").read_text())
backend = json.loads((root / "workloads.json").read_text())
cpu = platform.processor()
if platform.system() == "Darwin":
    import subprocess

    cpu = subprocess.check_output(
        ["sysctl", "-n", "machdep.cpu.brand_string"], text=True
    ).strip()
host = [
    target,
    cpu,
    native["cores"],
    round(psutil.virtual_memory().total / 2**30),
    platform.release(),
]
values = {
    k: native[k]
    for k in (
        "startup_ms",
        "idle_cpu_pct",
        "idle_mib",
        "peak_mib",
        "interaction_p95_ms",
        "interaction_max_ms",
        "scroll_fps",
        "queue_ms",
        "selection_ms",
    )
}
values.update(
    application_bytes=int((root / "production-bytes.txt").read_text()),
    installer_bytes=installer.stat().st_size,
)
for scenario, metrics in backend.items():
    for key in ("files_s", "mib_s", "peak_mib", "ms"):
        if key in metrics:
            values[scenario + "." + key] = metrics[key]
large = root / "large.json"
if large.exists():
    batch = json.loads(large.read_text())
    for key in (
        "selection_ms",
        "queue_ms",
        "interaction_p95_ms",
        "scroll_fps",
        "peak_mib",
    ):
        values["large." + key] = batch[key]

report = {"host": host, "metrics": values}
(root / (target + ".json")).write_text(json.dumps(report, indent=2) + "\n")
print("::notice::PERF " + json.dumps(report, separators=(",", ":")))
for key, target_value in {
    "startup_ms": 2000,
    "idle_cpu_pct": 1,
    "idle_mib": 150000000 / 2**20,
    "interaction_p95_ms": 100,
    "scroll_fps": 60,
}.items():
    value = values[key]
    if value < target_value if key == "scroll_fps" else value >= target_value:
        print(f"::warning::Target missed for {key} ({value}, goal {target_value:.2f})")

baseline = Path("bench/baselines") / (target + ".json")
if baseline.exists():
    reference = json.loads(baseline.read_text())
    comparable = host == reference["host"]
    if not comparable:
        print(
            "::warning::Hardware or OS differs from reference. Timing comparisons are advisory."
        )
    failures = []
    for key, previous in reference["metrics"].items():
        if key not in values:
            continue
        current = values[key]
        size = key.endswith("_bytes")
        throughput = key.endswith(("_s", "fps"))
        # Absolute noise floors protect sub-frame and near-zero measurements.
        floor = (
            1
            if key.endswith("pct")
            else 8
            if key.endswith("mib")
            else 20
            if key.endswith("ms")
            else 0
        )
        if (previous - current if throughput else current - previous) > max(
            floor, previous * (0.1 if size else 0.25)
        ):
            enforce = size or (comparable and os.getenv("PERF_STABLE") == "1")
            level = "error" if enforce else "warning"
            print(f"::{level}::Regression {key} from {previous} to {current}")
            if enforce:
                failures.append(key)
    if failures:
        sys.exit("Regression in " + ", ".join(failures))
else:
    print("::warning::First measurement for " + target + " requires baseline review.")
