"""Compare stored measurements without treating noisy hosted timings as gates."""


def regressions(values, previous, *, comparable, stable):
    for key, baseline in previous.items():
        # Full reports have additional workloads absent from PR reports.
        if key not in values:
            continue
        current = values[key]
        size = key.endswith("_bytes")
        throughput = key.endswith(("_s", "fps"))
        # Absolute noise floors protect sub-frame and near-zero measurements.
        floor = 0
        if key.endswith("pct"):
            floor = 1
        elif key.endswith("mib"):
            floor = 8
        elif key.endswith("ms"):
            floor = 20
        loss = baseline - current if throughput else current - baseline
        if loss > max(floor, baseline * (0.1 if size else 0.25)):
            yield key, size or (comparable and stable)
