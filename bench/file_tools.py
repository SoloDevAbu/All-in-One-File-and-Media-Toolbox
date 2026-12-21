"""Measure real file operations. Count 1 selects the separate large-stream case."""
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from time import monotonic

import psutil


def measure(binary, count):
    with tempfile.TemporaryDirectory() as temp:
        free = shutil.disk_usage(temp).free
        cpu = {}
        memory = disk = 0
        start = monotonic()
        with subprocess.Popen([binary, temp, str(count)], stdout=subprocess.PIPE) as child:
            try:
                root = psutil.Process(child.pid)
                while child.poll() is None:
                    if monotonic() - start > 1200:
                        raise TimeoutError("file workload")
                    try:
                        rss = 0
                        for proc in [root, *root.children(recursive=True)]:
                            rss += proc.memory_info().rss
                            times = proc.cpu_times()
                            cpu[proc.pid] = times.user + times.system
                        memory = max(memory, rss)
                    except psutil.NoSuchProcess:
                        pass
                    disk = max(disk, free - shutil.disk_usage(temp).free)
                    try:
                        child.wait(timeout=0.05)
                    except subprocess.TimeoutExpired:
                        pass
                if child.returncode:
                    raise subprocess.CalledProcessError(child.returncode, child.args)
                data = json.load(child.stdout)
            finally:
                if child.poll() is None:
                    child.kill()
        data.update(peakRssBytes=memory, peakVolumeDeltaBytes=disk, cpuSeconds=sum(cpu.values()))
        for op in ("create", "extract"):
            data[op + "MiBPerSecond"] = data["bytes"] / 1048576 * 1000 / data[op + "Ms"]
        print(json.dumps(data), flush=True)
        return data


if __name__ == "__main__":
    counts = [100, 1000, 10000, 1] if "--full" in sys.argv else [100]
    Path(sys.argv[2]).write_text(json.dumps([measure(sys.argv[1], n) for n in counts], indent=2))
