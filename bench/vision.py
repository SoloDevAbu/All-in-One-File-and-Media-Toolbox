"""Real worker protocol, quality, bounded batch, timing and memory regression."""
import json
import os
import random
import struct
import subprocess
import sys
import threading
import time
from pathlib import Path

import psutil
from PIL import Image, ImageDraw, ImageFont, ImageOps

runtime = Path("src-tauri/runtime").resolve()
worker = runtime / ("toolbox-vision.exe" if os.name == "nt" else "toolbox-vision")
library = next(runtime.glob("*onnxruntime*.*"))
report = {}
font = ImageFont.truetype(next(p for p in [
    "C:/Windows/Fonts/arial.ttf", "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"] if Path(p).exists()), 48)
truth = "Local tools keep files private"


def distance(a, b):
    prev = list(range(len(b)+1))
    for i, left in enumerate(a):
        row = [i+1]
        for j, right in enumerate(b):
            row.append(min(prev[j]+(left != right), prev[j+1]+1, row[-1]+1))
        prev = row
    return prev[-1]


def page(name):
    img = Image.new("RGB", (850, 240), "#dddddd" if name == "contrast" else "white")
    ImageDraw.Draw(img).text((40, 90), truth, fill="#909090" if name == "contrast" else "black", font=font)
    if name == "noise":
        rng = random.Random(6)
        for _ in range(3500):
            img.putpixel((rng.randrange(850), rng.randrange(240)), (20, 20, 20))
    if name == "rotate":
        return img.transpose(Image.Transpose.ROTATE_90)
    return img.rotate(3, fillcolor="white") if name == "skew" else img


def object_mask():
    silhouette = Image.new("L", (320, 320))
    draw = ImageDraw.Draw(silhouette)
    draw.ellipse((70, 55, 247, 260), fill=255)
    for x in range(110, 216, 5):
        draw.line((x, 85, x+9, 39), fill=255, width=2)
    return silhouette


def run(ocr, model):
    start = time.perf_counter()
    p = subprocess.Popen([worker, "eng"] if ocr else [worker, "cutout", library],
                         stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    proc = psutil.Process(p.pid)
    peak = [0]
    stop = threading.Event()

    def sample():
        while not stop.wait(.01):
            try:
                peak[0] = max(peak[0], sum(x.memory_info().rss for x in [proc, *proc.children(recursive=True)]))
            except psutil.NoSuchProcess:
                break
    sampler = threading.Thread(target=sample, daemon=True)
    sampler.start()
    stats = {}
    try:
        data = model.read_bytes()
        p.stdin.write(struct.pack("<I", len(data)))
        p.stdin.write(data)
        del data
        p.stdin.flush()
        if p.stdout.read(1) != b"V":
            raise ValueError("worker failed to initialize")
        stats["load_ms"] = round((time.perf_counter()-start)*1000, 2)
        cases = ["clean", "rotate", "noise", "contrast", "skew"] if ocr else ["silhouette", "repeat"]
        for name in cases:
            if ocr:
                img = page(name)
            else:
                ref = object_mask()
                img = ImageOps.colorize(ref, "white", "#d63826")
            start = time.perf_counter()
            p.stdin.write(struct.pack("<III", *img.size, 12 | (name == "noise") | ((name == "contrast") << 1)))
            p.stdin.write(img.tobytes())
            p.stdin.flush()
            n, = struct.unpack("<I", p.stdout.read(4))
            reply = p.stdout.read(n)
            metrics = {"ms": round((time.perf_counter()-start)*1000, 2)}
            if ocr:
                text = " ".join(line.split(" ", 6)[-1] for line in reply.decode().splitlines()[1:])
                metrics["cer"] = round(distance(truth, text)/len(truth), 4)
                metrics["wer"] = round(distance(truth.split(), text.split())/len(truth.split()), 4)
                if metrics["cer"] > .15 or metrics["wer"] > .4:
                    raise ValueError((name, text, metrics))
            else:
                a = {i for i, b in enumerate(ref.tobytes()) if b > 127}
                b = {i for i, v in enumerate(reply) if v > 127}
                metrics["iou"] = round(len(a & b)/len(a | b), 4)
                strands = {i for i in a if i < 320*55}
                metrics["strand_recall"] = round(len(strands & b)/len(strands), 4)
                if n != 320*320 or metrics["iou"] < .83:
                    raise ValueError(metrics)
            stats[name] = metrics
        stats["cpu_s"] = round(sum(proc.cpu_times()[:2]), 3)
        p.stdin.close()
        if p.wait(timeout=10) != 0:
            raise RuntimeError("worker exit failed")
    finally:
        stop.set()
        sampler.join()
        if p.poll() is None:
            p.kill()
            p.wait()
    stats["peak_rss_mib"] = round(peak[0]/2**20, 2)
    stats["bytes"] = model.stat().st_size
    report[model.name] = stats


run(True, runtime / "eng.traineddata")
run(False, runtime / "u2netp.onnx")
if len(sys.argv) == 3:
    run(True, Path(sys.argv[2]) / "eng-best.traineddata")
    run(False, Path(sys.argv[2]) / "u2net.onnx")
report["worker_bytes"] = worker.stat().st_size
report["ort_bytes"] = library.stat().st_size
print("::notice::VISION " + json.dumps(report))
Path(sys.argv[1]).write_text(json.dumps(report, indent=2))
