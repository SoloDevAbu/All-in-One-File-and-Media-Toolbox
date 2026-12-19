"""Use the same tree sampler and orphan checks as media workloads."""
import argparse
import json
from pathlib import Path

from media import run

parser = argparse.ArgumentParser()
parser.add_argument("binary")
parser.add_argument("report", type=Path)
parser.add_argument("--full", action="store_true")
args = parser.parse_args()
results = {}
for case in ["10", "100", "repeat"] + (["1000", "10000", "photos"] if args.full else []):
    results[case] = run(args.binary, case)
    print("::notice::PDF", case, json.dumps(results[case]), flush=True)
    args.report.write_text(json.dumps(results, indent=2) + "\n")
