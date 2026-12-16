# Performance contract

These are release targets on each supported platform. Keep unmet targets visible. Shared runners provide useful observations with variable load.

| Metric | Goal |
| --- | --- |
| Cold process to ready UI | <2 s |
| Idle CPU over at least 60 seconds | <1% of one logical CPU |
| Mean idle process tree RSS | <150 MB where achievable |
| UI scroll frames | 60 FPS |
| p95 typical input to rendered response | <100 ms |
| Processing | Responsive UI, no sustained freezes, no unbounded growth |
| Hashing | File-size independent memory |

## Architecture and cost

The Phase 1 implementation mounted every row, notified React per job transition, wrote history repeatedly, started a blocking task for each file and materialized unnecessary color buffers. The optimized path keeps the catalog and the three existing tools.

- Limit selected files and active jobs to 16,384 each. Pull one metadata page of 256 at a time on demand. Inspect headers on blocking threads. Render visible rows with four rows of overscan on each side. Load tool controls and queue code on first use in the desktop build.
- Keep originals in Rust. Generate one 128 px thumbnail at a time. Drop requests for rows leaving the viewport and evict least recently used thumbnails at 128 entries or 8 MiB estimated string storage. This excludes decoded webview surfaces.
- Share one FIFO with 1–4 workers. Reserve one CPU where possible. For conversions reserve half the available memory and estimate 768 MiB per job, with a minimum of one. Refresh budgets only during image work. Previews have a separate single decoder. These are scheduling estimates, not OS memory guarantees.
- Stream checksums through at most 256 KiB per worker. Static codecs still require decoded frames. Cap compressed inputs at 64 MiB, dimensions at 16,384 per side, area at 36 MP and decoder allocation hint at 320 MiB. Check cancellation per hash block and between codec stages. Publish staged outputs only after success.
- Coalesce updates by ID, throttle progress to 80 ms per job, wake on empty to nonempty and pull pages of 256. Persist the last 50 finished jobs once per completion page. Keep at most 16,384 finished records in the live queue, trimming to 15,000. No idle queue polling.
- Extend these workloads for every tool. Include normal and worst-case fixtures, validated outputs, concurrent execution, cancellation and cleanup. Budget external processes with the parent.

## Reproduce

Use the README prerequisites, an isolated test account and a visible, unoccluded window on a quiet machine. The native driver writes synthetic local history. Install Python 3.12 and psutil in a virtual environment. Use .exe suffixes for Windows. In Cloud source scripts/cloud-env.sh first and prefix native.py invocations with bash scripts/cloud-display.sh.

```sh
python -m pip install psutil==7.2.2
cargo build --manifest-path src-tauri/Cargo.toml --locked --release --example workload --features custom-protocol
python bench/workloads.py src-tauri/target/release/examples/workload /tmp/workloads.json --full
pnpm tauri build --no-bundle --features native-smoke
python bench/native.py src-tauri/target/release/media-toolbox 100 /tmp/native.json
python bench/native.py src-tauri/target/release/media-toolbox 10000 /tmp/large.json
```

Omit --full and the last command for the PR workload. Never distribute an instrumented executable. The Desktop workflow packages production first, verifies NSIS installation or mounted DMG, and records production executable and installer bytes separately. It uploads checks, installers and benchmark JSON by target. Manual dispatch and Monday runs include the heavy workloads. See bench/check.py for the size collection inputs.

## Method

- Measure process launch through two animation frames after Browse files appears. No filesystem cache flush. Sample the process tree with psutil including new WebKit XPC helpers on macOS. Sum RSS including shared pages and cumulative user and system CPU deltas. Idle sampling uses about 200 ms intervals and active sampling about 40 ms. Short-lived workers and peaks between samples can be missed. Close unrelated WebKit apps. XPC attribution is approximate.
- Generate 100 one-MiB files or 10,000 files of 4 KiB with one replaced by a 1 GiB file. Measure selection through final page, 90 scroll frames, checksum queue completion and 30 sidebar toggles from click through a title change and the following frame. Fast jobs can finish before all toggles. Capture max and p95 and check the last queue row. Frame callbacks approximate presentation.
- Run isolated release workloads with 10 ms memory sampling. Queue throughput uses five cycles over distinct 4 KiB files and up to four workers. Sample RSS in the rest after each cycle. Cancel a 64 MiB checksum with staging enabled. Convert synthetic RGB PNGs to JPEG at 3840×2160 and 7680×4320. Stream SHA-256 over zero-filled files of 128 MiB, 1 GiB and 10 GiB plus one byte. Sparse extents and cache effects limit disk inferences.
- Fail on missing outputs, incomplete queues, cancellation residue, excessive mounted rows, sustained growth over 32 MiB across cycles or a streaming RSS increase over 16 MiB between 1 and 10 GiB. Sampling detects large regressions and cannot prove absence of leaks.
- Compare the target JSON with its reviewed file in bench/baselines. Flag changes worse than 25% with noise floors of 20 ms, 8 MiB or one CPU percentage point. Size growth above 10% fails. Shared timings are advisory. Set PERF_STABLE=1 only on a controlled runner with a matching host fingerprint to fail timing and memory regressions. Review repeated measurements before updating a reference. Absolute targets remain independently reported.
