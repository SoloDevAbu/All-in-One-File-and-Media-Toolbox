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

Run `python bench/test_regression.py` to test the comparison policy. Omit --full and the last command for the PR workload. Never distribute an instrumented executable. The Desktop workflow packages production first, verifies NSIS installation or mounted DMG, and records production executable and installer bytes separately. It uploads checks, installers and benchmark JSON by target. Manual dispatch and Monday runs include the heavy workloads. For a manual size check follow the workflow's explicit --target build in a fresh checkout. Write the byte count of the production media-toolbox executable to production-bytes.txt beside native.json and workloads.json. Leave the single installer in the default bundle directory. Run `python bench/check.py REPORT_DIRECTORY RUST_TARGET`. Keep the reference JSON in bench/baselines under its Rust target name. A stable runner must match CPU, core count, RAM, OS release and target. Verify OS image, display, WebView version and background load separately.

## Method

- Measure process launch through two animation frames after Browse files appears. No filesystem cache flush. Sample the process tree with psutil including new WebKit XPC helpers on macOS. Sum RSS including shared pages and cumulative user and system CPU deltas. The primary idle window starts 0.5 s after ready. A second, overlapping window starts 8.5 s after ready to distinguish initial work. Both must span at least 60 s. The primary window determines target compliance. Idle sampling uses about 200 ms intervals and active sampling about 40 ms. Short-lived workers and peaks between samples can be missed. Close unrelated WebKit apps. XPC attribution is approximate.
- Generate 100 one-MiB files or 10,000 files of 4 KiB with one replaced by a 1 GiB file. Measure selection through final page, 90 scroll frames, checksum queue completion and 30 sidebar toggles from click through a title change and the following frame. Fast jobs can finish before all toggles. Capture max and p95 and check the last queue row. Track frame gaps from submission through completion, flagging a possible sustained pause at one second. Frame callbacks approximate presentation.
- Run isolated release workloads with 10 ms memory sampling. Queue throughput uses five cycles over distinct 4 KiB files and up to four workers. Sample RSS in the rest after each cycle. Cancel a 64 MiB checksum with staging enabled. Convert synthetic RGB PNGs to JPEG at 3840×2160 and 7680×4320. Stream SHA-256 over zero-filled files of 128 MiB, 1 GiB and 10 GiB plus one byte. Validate exact digests with independent Python hashlib vectors. Sparse extents and cache effects limit disk inferences.
- Fail on missing outputs, incomplete queues, cancellation residue, excessive mounted rows, sustained growth over 32 MiB across cycles or a streaming RSS increase over 16 MiB between 1 and 10 GiB. Sampling detects large regressions and cannot prove absence of leaks.
- Compare the target JSON with its reviewed file in bench/baselines. Flag changes worse than 25% with noise floors of 20 ms, 8 MiB or one CPU percentage point. Size growth above 10% fails. Shared timings are advisory. Set PERF_STABLE=1 only on a controlled runner with a matching host fingerprint to fail timing and memory regressions. Review repeated measurements before updating a reference. Absolute targets remain independently reported.

## Linux reference measurements

Debian 13 x86-64 cloud VM, AMD EPYC 9V74, five visible logical CPUs, four CPU quota, 32 GiB memory limit, Xvfb and WebKitGTK. These are observations from shared virtual hardware. Compare the Phase 1 base d67f0f6 instrumented with the original driver against the optimized release with the same interaction sequence. Measurements use a cold process and warmable filesystem caches. The new driver additionally checks the last virtual row, verifies the full queue count and waits eight extra seconds before interacting to collect the second idle window.

| 100-file native run | Before | After |
| --- | ---: | ---: |
| Launch through two frames | 2,093 ms | 1,699 ms |
| CPU during primary idle window | 6.962% | 6.732% |
| Mean idle RSS | 498.18 MiB | 499.94 MiB |
| Peak process tree RSS | 933.96 MiB | 639.85 MiB |
| Selection | 78 ms | 33 ms |
| Mounted file rows | 100 | 9 |
| Scroll frames/s | 60.00 | 56.18 |
| Maximum scroll frame interval | 24 ms | 31 ms |
| Interaction p95 | 245 ms | 114 ms |
| Slowest toggle | 595 ms | 163 ms |
| Submit through completion | 597 ms | 203 ms |
| Instrumented executable | 15,460,968 B | 15,513,632 B |

The startup budget passed on this run. The primary idle CPU, idle memory, scrolling and p95 targets missed. A second 61.11 s window beginning 8.5 s after ready averaged 0.065% CPU. This is consistent with concentrated early WebKit work. The application has no idle queue polling. The largest processing frame gap measured 88 ms. The original static list avoided recycling DOM nodes while scrolling 100 items. The virtual list trades some small-list scroll performance for bounded DOM size at larger scales. Repeated optimized runs varied. These measurements do not establish statistical significance or predict hardware-accelerated native results.

| Isolated workload | Before | After |
| --- | ---: | ---: |
| 100 inputs × 4 KiB, median of five | 2.652 ms | 1.002 ms |
| 100-input peak RSS | 7.78 MiB | 2.52 MiB |
| 4K RGB PNG to JPEG | 337.52 ms | 183.07 ms |
| 4K workload peak RSS | 77.39 MiB | 26.77 MiB |
| Cancel 64 MiB hash at 5% progress, including work before signal | 31.19 ms | 13.17 ms |
| 1 GiB and 10 GiB + 1 B checksum RSS | 2.32 / 2.32 MiB | 2.39 / 2.39 MiB |

The original 200-job and 20 MP limits exclude the larger scenarios. Optimized median times for 1,000 and 10,000 files were 8.70 and 74.62 ms. These throughput runs exclude fixture creation, discovery and webview rendering. Resting RSS after the five 10,000-file cycles was 7.04, 9.55, 9.55, 9.55 and 9.55 MiB. Synthetic 8K conversion took 1.09 s and peaked at 97.85 MiB. Other formats, bit depths and input entropy can require much more memory.

The native 10,000-file run (including one 1 GiB file) took 659 ms to select and 1,424 ms to complete after submission. It mounted nine input and eight job rows. Peak tree RSS was 663.09 MiB. Scrolling measured 51.25 FPS, interaction p95 was 177 ms and the largest processing frame gap was 220 ms. No one-second stall was observed, but the workload still showed visible jank.

| SHA-256 median MiB/s, alternating binaries | Before | After |
| --- | ---: | ---: |
| 128 MiB, five runs each | 1,274.7 | 1,335.3 |
| 1 GiB, three each | 1,297.9 | 1,277.7 |
| 10 GiB + 1 B, three each | 1,131.9 | 1,176.1 |

For the streaming comparison, alternate run order per pair using bench.workloads.run with the two release workload executables. The single full-suite 10 GiB readings were 470.4 and 308.7 MiB/s respectively. Host variation exceeded the differences in the paired medians. There is no clear large-file speedup. The robust result is the small, size-independent hash working set. For future comparisons use controlled physical storage and record both cold and warm runs.

## Platform references

The checked-in JSON in bench/baselines uses the first successful hosted measurement for each Rust target. These initial observations are advisory for timing. New metrics added after a reference run are still reported in the uploaded JSON. Review multiple clean runs before adopting a controlled-runner baseline.

Windows x64, Windows Server 2022, 4 logical CPUs and 16 GiB, [run 49843524739](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/49843524739/job/153583210702) at dde4c53 measured 622 ms startup, 0.332% idle CPU, 296.33 MiB idle RSS, 337.10 MiB peak RSS, 64 FPS and 32.4 ms interaction p95. The idle RSS goal missed. The 10,411,520-byte executable ships with an offline WebView2 installer, contributing to the 301,969,026-byte NSIS package. CI installed it and verified x64. The macOS 15 job was never allocated a runner. Subsequent checks use macOS 26 ARM64.

macOS 26 ARM64, virtual Apple M1, 3 logical CPUs and 7 GiB, [run 49846986689](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/49846986689/job/153595565329) at d1b1edb measured 3,955 ms startup, 0.133% idle CPU, 198.67 MiB idle RSS, 237.42 MiB peak RSS, 60.69 FPS and 48 ms p95. Startup and idle RSS missed their targets. The 12,984,192-byte executable compressed into a 3,635,838-byte DMG. CI verified the checksum, mounted it and checked ARM64. Startup includes loading the instrumented release binary directly and waiting for WebKit. Profile a signed app launch on physical hardware before attributing the delay to a particular component.

The Linux production build measured 15,322,536 bytes. Production sizes exclude instrumentation. These are unsigned test builds. Packaging checks do not verify signing, notarization, interactive setup screens or cold launches on end-user hardware.

## Priorities before expanding the tool catalog

1. Profile first launch and separate native initialization, webview startup, font loading and initial React paint on the supported devices.
2. Record RSS alongside platform-private memory and shared pages, retaining whole-tree RSS for comparisons. Measure cancellation delays in high-bit-depth codecs with real files.
3. Repeat the full scheduled workload on dedicated machines, including cold disk reads. Extend each platform JSON with full-workload results after reviewing variance. Keep the PR tests fast and the scheduled coverage intact.

## Phase 2 image workloads

Keep the existing platform JSON, limits and comparison rules. The same workflow now exercises the shared image recipe. Run both commands in Reproduce, with and without `--full` for the workload driver. All scenarios run in separate processes. The CPU field is sampled cumulative process CPU time in seconds, including setup, validation and cleanup. The elapsed column measures processing in the Rust driver. Queue times are medians across five cycles. Compare memory with identical fixtures and runner settings.

| Workload | Elapsed | Sampled peak RSS | CPU seconds |
| --- | ---: | ---: | ---: |
| 100 small images | 57.8 ms | 4.57 MiB | 0.49 |
| 1,000 small images | 602.8 ms | 5.80 MiB | 5.09 |
| 10,000 small images | 5,296 ms | 17.81 MiB | 45.95 |
| 4K combined pipeline | 362.8 ms | 67.48 MiB | 0.82 |
| 8K combined pipeline | 1,576.6 ms | 225.18 MiB | 3.53 |
| Ten 1920-wide previews | 523.1 ms | 15.04 MiB | 0.62 |
| Ten 7680-wide previews | 1,091.7 ms | 125.74 MiB | 3.01 |
| 192-wide AVIF pipeline | 281.7 ms | 4.37 MiB | 0.29 |

Development sample on a shared Debian 13 x64 Cloud VM, Intel Xeon Platinum 8573C, five visible CPUs, four CPU quota and 32 GiB memory limit. These backend observations exclude the webview. The earlier Linux reference used AMD hardware. Use the target-specific Actions reports for platform comparisons. This table records a full suite during development before the final input checks and AVIF preview cap.

- Each batch queues distinct 48 × 27 PNGs with four workers requested. Crop, flip, rotate and fit precede lossy WebP. The test verifies publication and removes each result between cycles. The largest batch sustained 1,888 files/s. Resting RSS settled at 17.81 MiB for the last three cycles. This is a small-file scheduling measurement. Large photos have very different costs.
- The 4K and 8K pipelines use gradients, process a single file and decode the result to validate it. Preview measures a cold source followed by nine quality changes sharing the proxy. It excludes the 180 ms debounce and display time. The image cancellation test checks for leftover files after cancelling at decode completion. AVIF is slow even on a small fixture. It uses one thread, a 12 MP output cap and a smaller lossy preview. A running codec call must return before cancellation can take effect.
- PRs include the 100-image batch, 4K pipeline, 1920-wide previews, AVIF and image cancellation. Full runs add 1,000 and 10,000 images, the 8K pipeline and 8K previews alongside every existing heavy workload. A full 10 GiB + 1 byte checksum used 3.33 MiB peak RSS against 2.87 MiB at 1 GiB.
- The editor is a lazy chunk. Keep one proxy and reuse it for adjustments. Thumbnail and preview work share a single decoder slot outside the export pool. The existing 768 MiB per export estimate is a scheduling heuristic. Highly compressed inputs, transformed frames, trial outputs and codec scratch space can overlap. The release profile uses size optimization and link-time optimization, with explicit speed overrides for hot crates. CI tries LZMA for the Apple Silicon disk image and uses it only when smaller, before checksum and mount verification.

### JPEG tuning against Phase 1.1

The initial size-optimized build slowed the existing 4K PNG-to-JPEG case. Because image-rs generates JPEG loops for the caller's concrete pixel and writer types, optimizing the image dependency alone left those loops optimized for size. The local `src-tauri/jpeg` crate exposes two non-generic functions over borrowed RGB and RGBA buffers. Cargo builds just that adapter at optimization level 3. It adds no external codec.

On the Intel VM above, alternating release workload binaries three times each gave medians of 170 ms for 180fd9b, 512 ms for the initial Phase 2 build and 201 ms with this adapter. The isolated workload executable grew from 5,073,112 to 5,078,904 bytes. A repeat with different ordering measured 174 ms for Phase 1.1 and 197 ms with the adapter. Optimizing the entire application crate achieved 169 ms in one trial but grew the workload binary to 7,154,984 bytes. These are noisy comparisons and workload binaries exclude the desktop UI. Keep watching conversion time alongside the platform package sizes in CI.

## Phase 3 permanent media workloads

Preserve all preceding file, image, application-size and installer gates. Include the bundled libraries in the installer measurement. Build the distribution first, then the instrumented binary. With the runtime in src-tauri/runtime and psutil installed, run from the repository root.

```sh
cargo build --manifest-path src-tauri/Cargo.toml --release --locked --features custom-protocol --example media_workload
python bench/media.py src-tauri/target/release/examples/media_workload media.json --full
pnpm tauri build --no-bundle --features native-smoke
python bench/desktop_media.py src-tauri/target/release/media-toolbox desktop-media.json
```

Use the target-specific release directory for explicit targets and append .exe on Windows. Prefix GUI commands in Cloud with `bash scripts/cloud-display.sh`. The driver exercises the same adapters as application jobs. In CI the full run includes manual dispatch and weekly schedules. A PR runs the lighter subset.

- Generate 24 fps test patterns and AAC tones. Encode one second at 720p and 1080p, compare the same 720p input with a hardware request, quantize a GIF, generate 12 thumbnails and waveform peaks, cancel a VP9 encode and verify cleanup. Report the actual hardware encoder or software fallback. The 100-file batch extracts MP3 from distinct short clips through the staging and publication path. Existing queue workloads exercise scheduling separately.
- Full adds 12 frames at 4K, six frames at 8K, a 30-minute A/V remux, 1,000 small extractions and final-second FLAC exports from sparse RF64 WAV files with payloads of 1, 10 and 12 GiB. These validate large offsets. They do not measure transcoding every byte. Retain the original full-file checksum workload. Limit repeated parent RSS growth after warmup to 16 MiB. Require successful decoding probes and no leaked stages.
- bench/media.py samples the release worker and descendants approximately every 15 ms. Elapsed times start after fixture creation. Peak RSS and CPU include fixture creation. Staging bytes are sampled logical lengths excluding source fixtures. Very short processes can escape sampling. CPU percentages use one logical CPU as 100%. When available, nvidia-smi reports device-wide load, not application attribution. Missing metrics are null. Instrumented desktop runs cover the actual WebView, app and helper processes. They drive repeated seeks in all three workspaces and report animation frame gaps. Use Instruments or Windows Performance Recorder on a physical target for GPU attribution and sustained 8K profiling.
- The exporter streams through FFmpeg with one eligible hardware job. Two independent Performance software jobs may overlap if the queue permits at least three workers and the memory budget permits four image slots. Power Saver requests one encoder thread. Filter and input decoder thread settings apply per input, and codecs can allocate internal workers. An individual allocation ceiling is not a total process memory limit. Oversized preview files are rejected, the export directory is monitored for free space, and the only retained preview proxy is the active one.

### Phase 2 comparison on Cloud Linux

Development snapshots from the shared Debian x64 Xeon VM, four-CPU quota and 32 GiB RAM. Both use the release native-smoke driver with Xvfb and software rendering, the same original 61-second initial and settled sample windows and process-tree RSS. Phase 2 is the retained 699dffe run. Phase 3 is the working build after b44aefa with coalesced seeks. These single observations are sensitive to VM contention. Use the CI results in the PR for packaged platform numbers.

| Measurement | Phase 2 | Phase 3 |
| --- | ---: | ---: |
| Instrumented executable bytes | 10,311,160 | 10,589,240 |
| 100 inputs, startup ms | 1,626 | 1,505 |
| Initial / settled idle CPU % | 7.05 / 0.065 | 7.24 / 0.098 |
| Idle / peak MiB | 495.71 / 654.92 | 520.03 / 674.58 |
| Interaction p95 ms | 179 | 146 |
| Scroll FPS | 51.02 | 51.69 |
| 10,000 inputs, selection / queue ms | 675 / 1,408 | 886 / 1,339 |
| 10,000 inputs, peak MiB | 685.39 | 732.11 |
| 10,000 inputs, interaction p95 ms | 190 | 168 |

Both builds missed the initial idle CPU, memory, interaction and scroll targets here. The 10,000-input selection slowdown exceeds 25% on this sample. Only 9 file rows and 8 job rows mounted. The Phase 3 release media smoke session peaked at 791.57 MiB and 365.8% sampled CPU with up to four processes. Worst animation frame gaps over twelve consecutive seeks were 137 ms video, 64 ms audio and 64 ms GIF. These include WebKit software rendering. No physical GPU was available.

The initial Phase 3 Apple Silicon packaging check at 91424e0 measured a 6,244,528-byte DMG, exceeding the permanent 10% size gate over 3,635,838 bytes. The prior Phase 2 DMG was 2,761,725 bytes. This remains a release blocker. Do not drop bundled libraries, count only the shell or relax the threshold.

### Follow-up release measurements

At ce75442 the light and full Linux drivers completed. In the full run, software MPEG-4 processing of the generated 720p, 1080p, 4K and 8K clips took 70, 383, 553 and 1,179 ms respectively. Sampled tree peaks were 52, 100, 363 and 1,313 MiB. The 8K sample reached 303% CPU and 5.19 MB staged. Linux used software fallback. Thumbnail requests averaged 18.3 ms, waveform extraction took 14.2 ms, cancellation and cleanup took 9.7 ms, and the long remux took 375 ms. Final-second RF64 exports took 51–54 ms. The 100 and 1,000 extraction runs took 2.43 and 24.17 seconds. A previous fixed 25 ms polling interval took 84.03 seconds for 1,000 extractions. Backing off from a short initial poll improved small-job throughput. Parent RSS growth after warmup was below 0.1 MiB in both batches.

A back-to-back rerun with the retained Phase 2 binaries on the same VM measured 10,000-input selection at 758 ms before and 739 ms after, interaction p95 at 164 and 194 ms, peak memory at 681 and 708 MiB and scroll rates of 52.17 and 53.07 FPS. The 10 GiB checksum took 26.32 and 10.14 seconds for Phase 2 and 9.76 and 11.26 seconds for Phase 3 in ABBA order. A previous Phase 3 sample took 32.77 seconds. The earlier selection and checksum slowdowns were not consistent. Memory and interaction targets still missed. A stricter playback test subsequently exposed WebKit's rejection of custom video URLs. Recheck native measurements after the bounded playback proxy change.

### Phase 3 installer and idle memory checks

The full DMG must stay at or below **3,999,421 bytes**. This includes the native executable, all media programs and libraries, UI assets, licenses and disk-image overhead. At 0e8aa51 the DMG was 6,271,792 bytes, 2,272,371 over budget. CI reports per-file raw and LZMA estimates from the mounted bundle to guide optimization. These estimates omit filesystem overhead and cannot replace the actual installer measurement.

The Apple build links the two tools to one shared media library with link-time optimization and dead code stripping. It discovers required exports from their object files. The loader paths, encoders and packaged VP8/VP9 round trips are checked independently of the byte gate. The app uses installer compression for the embedded UI, local Inter Latin and system fallback fonts. No runtime downloads are needed.

Measure idle memory over the same full process tree and windows as before. Phase 5.1 imports the virtual file list alongside native selection or discovery and tracks selection latency separately. Its locale formatter is created only when displaying a file timestamp. The history store and media temp directory are opened on demand. The thumbnail LRU retains at most 128 entries and 8 MiB during interaction, then contracts to 16 entries and 1 MiB after 60 seconds without thumbnail requests. Mounted rows keep their images. Windows uses a one-shot WebView2 low-memory hint after two quiet seconds on launch or five inactive seconds after interaction. Input, playback and jobs restore normal mode. Unsupported runtimes keep their default policy. No working-set eviction or forced garbage collection is used.

## Permanent PDF workloads (4.1)

Run after preparing both runtime libraries. Use the matching target directory in CI and append .exe on Windows.

```sh
cargo build --locked --manifest-path src-tauri/Cargo.toml --release --example pdf_workload --features custom-protocol
python3 bench/pdf.py src-tauri/target/release/examples/pdf_workload pdf.json
python3 bench/pdf.py src-tauri/target/release/examples/pdf_workload pdf-full.json --full
```

PR checks generate 10 and 100 text/vector pages plus a 100-job open, last-page thumbnail, report and close loop with a 16 MiB post-warmup growth limit. Manual and weekly full runs add 1,000 and 10,000 pages and ten generated 2,048 × 1,536 image pages. The driver checks output page count, first-page rendered equality for lossless jobs, cancellation and absence of orphaned stages. It reports open and first render separately, the mean of ten thumbnail renders, throughput, logical staging bytes and sampled CPU and RSS using the media tree sampler. Fixture generation contributes to resource peaks. A 15 ms sample can miss short peaks. The native smoke test records selection, reorder and scroll frame gaps on 100 pages and rejects more than 20 mounted tiles. The existing startup, idle, workload and installer gates still apply unchanged.

Development sample on the shared Linux x64 Cloud VM with release optimization and software rendering. Generated documents have repeated geometric artwork and selectable text. The image case downsamples synthetic photos with explicit lossy compression. Values are single observations, not production guarantees.

| Pages | Open ms | First render ms | Thumbnail mean ms | Compress ms | Peak RSS MiB | Peak CPU % | Peak staged bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 10 | 6.4 | 56.8 | 2.2 | 2.5 | 16.56 | 79.4 | 5,426 |
| 100 | 8.9 | 51.8 | 1.8 | 6.7 | 16.54 | 78.3 | 50,570 |
| 1,000 | 7.2 | 45.8 | 1.9 | 63.5 | 18.84 | 87.1 | 503,257 |
| 10,000 | 17.7 | 44.0 | 6.0 | 473.0 | 58.25 | 124.3 | 5,042,328 |
| 10 image pages | 0.5 | 52.7 | 9.0 | 1,587 | 76.16 | 178.4 | 11,071,875 |

10,000 pages compressed from 9,027,097 to 5,042,328 bytes at 21,140 pages/s. Cancellation including parse and cleanup took 72 ms. The 100-job repeat loop took 308 ms and remained within the growth guard. The image staging peak includes fixture publication. Earlier phases did not include PDF processing. Compare existing workloads on matching runners instead.

### Phase 4.1 size investigation

In the initial [8e1680f workflow](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/50468164601), both installers passed platform verification. The 12,205,568-byte Windows executable exceeded 11,452,672 bytes. The 8,431,515-byte Apple DMG exceeded 3,999,421 bytes. The preceding [Phase 3 build](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/50466637565) already measured 5,308,248 bytes on macOS. PDFium alone contributed an estimated 2,560,480 bytes with standalone LZMA compression. The full installer remains the authoritative measurement.

Paired Linux x64 release native-smoke sessions under Xvfb compared d98bbfa with 8e1680f on the same VM, using the original 61-second initial and settled CPU windows. Median of three 10,000-file runs per build in alternating order. Startup 1,358 → 1,325 ms, initial CPU 7.07 → 6.96%, settled CPU 0.15 → 0.20%, idle RSS 527.0 → 517.4 MiB, peak RSS 719.6 → 718.1 MiB, scrolling 51.3 → 56.1 fps, p95 interaction 179 → 164 ms, selection 602 → 692 ms and queue 1,306 → 1,370 ms. Both builds missed initial CPU, idle memory, scrolling and interaction goals in this software-rendered environment.

Profiling identified duplicate AV1 decoders and generic image decoder paths. Reusing the video runtime’s dav1d through a 112,864-byte libavif adapter and specializing PDF image operations reduced the uninstrumented Linux executable from 12,117,176 to 10,865,880 bytes in a development trial. The combined raw reduction was 1,138,432 bytes before license texts. Preserve the existing executable and complete-package gates. The installer includes the adapter, shared codec and notices.

### Apple runtime optimization

The 36f8ac1 [workflow](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/50489285950) measured a DMG of 8,149,122 bytes, including an estimated 2,560,480 compressed bytes of PDFium. Startup took 5,889.512 ms and idle RSS averaged 208.838 MiB. Windows measured 309,929,530 installer bytes, 581.869 ms and 134.325 MiB. Compare with the same complete package, two-frame readiness and process-tree windows. An Apple build now uses the system PDF frameworks on demand. CI rejects duplicate PDFium in the mounted bundle. All PDF workloads and installation checks still run. The macOS frontend uses the system font in place of an additional 48 KB variable font. No platform writes unchanged settings on mount or loads a utility-class conflict table for the primary button. The complete DMG limit remains 3,999,421 bytes.

## Phase 4.2 permanent document workloads

Prepare the bundled runtime with `python3 scripts/build-documents.py`. Run `cargo build --locked --release --manifest-path src-tauri/Cargo.toml --features custom-protocol --example document_workload` and `python3 bench/documents.py src-tauri/target/release/examples/document_workload documents.json`. Repeat with `--full` for scheduled coverage. Use the matching binary suffix and target folder for explicit targets. Desktop CI runs the same checks and preserves the complete installer and executable gates, platform baselines and every prior workload.

The suite creates 100/500/1,000 logical Word pages with explicit breaks, 300/600 slide ODP decks, 100,000/1,000,000 CSV rows, 100/1,000 repeated document exports, a 40-job growth check and mid-encode cancellation. It verifies Unicode markers, row counts and cleanup. Page counts are generated breaks, not a print pagination claim. The release sampler measures the adapter and descendants every 15 ms, including staging under the job temp root. Very short processes can escape sampling. Unsampled CPU is null. Repeated parent growth over 16 MiB, 1,536 MiB sampled RSS or 1 GiB scratch fail the document run. Startup and shutdown use observed worker file markers with 0.5 ms polling. Native desktop runs also time opening each workspace and track the webview process tree. Optional layout measurements run with TOOLBOX_OFFICE on the Linux development host. The standalone distribution size is reported separately from the installer.

The Linux x64 release trial processed 1,000 explicit pages in 33 ms at 8.14 MiB sampled peak RSS and 1,000,000 CSV rows in 0.89 s at 7.04 MiB peak, 119.8% sampled CPU and 69,286,953 staging bytes. A 600-slide extraction took about 10 ms. The 1,000-document batch completed in 6.84 s at 7.49 MiB peak with no measured parent growth after warmup. Cancellation returned in about 30 ms. The isolated Writer text-to-PDF trial took 0.59 s at 145.8 MiB peak. The Cloud LibreOffice development distribution occupied 532,472,473 apparent bytes. These are individual shared-host trials. The existing platform budgets remain authoritative.

In a follow-up trial, the two-row CSV to PDF export used 139.32 MiB sampled peak tree RSS, 481,535 temporary bytes and 296 ms. An exploratory conversion using Calc had consumed about 2.9 GB of RSS on this host even with a small sheet. The shipped path instead prints an escaped, size-limited data table through Writer.
## Phase 5 permanent file workloads

Build the release example alongside the existing measurement binaries with `--example file_workload`. Run `python3 bench/file_tools.py src-tauri/target/release/examples/file_workload file-tools.json` (use the target directory and .exe on Windows). The ordinary 100-file run measures real Deflate creation, browsing, extraction, name planning, staging, undo, cancellation rollback, metadata inspection, copy editing and verified cleanup. Add `--full` for 1,000 and 10,000 entries plus a separate 2 GiB + 1 byte zero-filled stream. The larger runs check extraction cancellation and staging cleanup. Reserve at least 5 GiB of free space.

The driver times processor calls in milliseconds and reports archive MiB/s, sampled process-tree CPU seconds, peak RSS and peak volume free-space delta at 50 ms intervals. Volume deltas include other activity, sparse files can cost less physical space, and short jobs may finish between samples. Use a quiet runner. The new metrics are in file-tools.json alongside all previous suites. Existing startup, process tree and production size gates still use the original references.

Before Phase 5, [main after #8](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/50627566062) measured Windows x64 at 626.594 ms startup, 132.563 MiB idle and 310,721,046 installer bytes. Apple Silicon was 4,095.752 ms, 207.343 MiB and 6,282,825 bytes. The latter already exceeded the 3,999,421-byte installer ceiling. Compare fresh runs on similar hosts and report new growth separately. The workflow downloads the uploaded installer and checks its name and SHA-256 against the locally installed or mounted binary package.
### Linux development measurements

A shared x86-64 Cloud run with the isolated archive worker and synthetic PNGs measured the following processor calls. These elapsed times are observations, not UI latency guarantees. The sample interval can miss short-lived children.

| Files | Create ZIP ms | Browse ms | Extract ms | Plan ms | Rename ms | Undo ms | Cancel and roll back ms | Inspect ms | Edit ms | Clean and verify ms |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 10,000 | 298.8 | 44.1 | 257.8 | 99.9 | 450.9 | 694.0 | 294.5 | 163.2 | 7,498.8 | 7,610.9 |

Peak sampled process-tree RSS was 22.3 MiB with 9.06 sampled CPU seconds and 120.8 MiB peak volume delta. The separate 2 GiB + 1 byte stream produced 367.6 MiB/s creation and 306.5 MiB/s extraction with 8.2 MiB peak sampled RSS. Cancelling extraction and discarding its staging folder took 47.4 ms. Zero-filled input compresses unusually well. Do not project these rates onto arbitrary data or other hosts.
The initial desktop-linked implementation measured 12,093,752 bytes for the Linux production executable. Isolating archive and Office container work in the existing worker brought the application to 11,533,720 bytes. Packing native script and style resources brought it to 11,225,304 bytes, compared with 10,961,912 in Phase 4.3. The worker itself grew from 2,841,656 to 3,716,280 bytes. The two binaries together grew 1,138,016 bytes. Repeated document license texts now use numbered references, shrinking that inventory from 1,287,435 to 343,647 bytes relative to the first isolated build. The additional file notices use 43,391 bytes. These are uncompressed Linux files, not installer measurements.

On this shared software-rendered Linux display the 100-file native comparison with Phase 4.3 measured startup of 1,531 vs 1,587 ms, idle tree RSS of 574.45 vs 574.66 MiB, mean idle CPU of 7.62% vs 6.10%, p95 interaction of 151 vs 119 ms and scrolling at 48.2 vs 53.0 FPS. Idle CPU, memory, latency and FPS missed targets in both samples. The 10,000-file case loaded the selection in 708 vs 701 ms. Hosted samples can be noisy, especially during software rendering. Keep these results separate from the native Windows and macOS checks.

### Apple packaging experiment

On [c4020c4](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/50660507614), both native installer checks and both verification downloads passed. Windows x64 passed the size gates at 11,353,088 executable and 311,205,906 installer bytes. The Apple Silicon DMG measured 6,726,753 bytes, 443,928 above main after #8. The first hosted Apple launch measured 6,948 ms and mean idle tree RSS was 208.03 MiB. One sample cannot establish a startup cause.

For that DMG, the mounted bundle's per-file LZMA estimates compared with main grew 185,816 bytes for the desktop and 243,448 for the document worker. The media dylib was unchanged at an estimated 2,218,256 bytes. These are component estimates only. The actual whole DMG remains the gate.

In a controlled local comparison of the same 23 Apple JS and CSS assets, concatenating them in filename order and applying LZMA preset 9 produced 125,736 bytes with original text and 153,956 bytes with individually precompressed assets. macOS now leaves those resources to the disk image compressor and uses the default Tauri provider at startup. Windows and Linux retain on-demand zlib for executable size. See the PR for final platform measurements.

## Phase 5.1 measurement protocol

Run the existing suites above. With psutil installed, also run `python3 bench/test_profiles.py`. The Desktop jobs persist `performance/components.json`, `native.json` and `desktop-media.json`. JSON size values are bytes. Timings from shared runners are observations. The existing baseline, host comparison, release gates and readiness definition are unchanged.

- `main_to_setup_ms` and `main_to_load_ms` are cumulative Rust elapsed times from entry to Tauri setup and page load completion. `setup_ms` includes the tiny smoke fixture. DOM, render start (module execution reaches the React mount) and page sample timestamps use the browser navigation clock. These clocks overlap. Never add them. The external startup timer still runs from process launch through the visible Browse files control and two frames. Neither a pre-rendered shell nor an early IPC reply counts as ready.
- Dashboard size sums the actual emitted JS, module preloads and CSS referenced by the HTML, counting duplicate references once. This measures uncompressed resources before native packing. Dynamic workspace chunks and fonts still count toward the full delivered installer. On Windows, a 7-Zip NSIS listing may expose the raw offline WebView2 installer size. An unavailable listing produces null. Installed files and their byte counts are recorded independently. On macOS the mounted app includes per-file LZMA estimates for files at least 32,000 bytes. Neither diagnostic replaces the full installer measurement and downloaded SHA-256 check.
- `idle_desktop_mib` isolates the root within the original sampled tree. The root includes platform libraries. Helpers include application-rendered content. RSS can count shared pages multiple times. No process is subtracted from acceptance metrics. The original initial and settled idle windows run before processing. After all existing queue assertions, clear the completed session and inputs, then switch between Settings and Dashboard 5 times (30 with 10,000 inputs). The separate media driver returns to an empty dashboard after the existing image, media, PDF and document operations.
- Both drivers leave a 3.5-second quiet interval. The final second ending half a second before exit measures early recovery, avoiding teardown. A surviving FFmpeg, FFprobe or document worker in this window fails the run. This check cannot establish long-term stability by itself. Keep the five-cycle workload memory checks and scheduled full workloads. Peak RSS includes the added recovery exercises, so a change in peak can include new work. Compare using the same instrumented driver on both revisions.

### Installer feasibility and review boundaries

[PR #9](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/pull/9) shipped a 6,687,417-byte test DMG. Closing its 2,687,996-byte gap would require a 40.2% reduction in the *whole* package. Its desktop, shared media library and worker alone measured 2,690,008, 2,218,256 and 1,076,980 bytes under independent LZMA compression. Even just the first two estimates total 4,908,264 bytes. These are diagnostic comparisons, not a mathematical lower bound. Keep the full 3,999,421-byte gate unless the owner explicitly approves a new policy.

Keep full Rust LTO, one codegen unit, stripping and size tuning outside measured hot kernels. Preserve unwinding for job isolation and cleanup. The two Cargo locks serve different processes. Normal dependency trees include multiple miniz_oxide, quick-xml and weezl versions through different transitive codec and parser constraints. Do not force incompatible versions or combine workers across trust boundaries. The PNG and WebP paths now select the same encoders directly. PNG uses one shared writer type. BMP and ICO select their existing encoders without generic format dispatch. This lets the linker discard redundant specialized writer paths. JPEG quality, color conversion, AVIF and packaged self-check coverage are unchanged.

Keep ULMO when it beats the original image, shared FFmpeg, shared dav1d, system PDFKit on Apple, PDFium on Windows and the indexed notices. On Windows the offline WebView2 installer is a mandatory payload, including on test machines that already have the runtime. A bootstrapper or a system-only assumption would lose offline installation. Possible future experiments include linker maps for the shared media library and identifying common code across ZIP and image compression implementations. Retest every decoder, encoder, isolation guarantee and license inventory. Dropping codecs, moving components to a downloader or replacing portable operations with a platform API that supports fewer formats is outside this budget review.

### Merged Phase 5 baseline and Phase 5.1 trials

[Main at 5daa79f](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/50744345469) has the same source tree as the [#9 head](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/50737989912). Use the main run as the comparison point. Both employed Windows Server 2022 x64 and Apple Silicon macOS 26. Windows CPU models differed. Even the identically labelled Apple M1 virtual runners produced appreciably different timings.

| Phase 5 | Startup ms | Idle CPU % | Idle MiB | Peak MiB | p95 ms | FPS | 4K ms | Queue files/s | Executable B | Installer B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Windows #9 | 642 | 0.204 | 133.75 | 297.40 | 32.2 | 64 | 295.4 | 11,106 | 11,353,088 | 311,208,387 |
| Windows main | 495 | 0.179 | 133.46 | 295.24 | 32.5 | 64 | 247.0 | 16,216 | 11,353,088 | 311,203,780 |
| macOS #9 | 4,967 | 0.191 | 208.23 | 242.84 | 46 | 60.04 | 119.3 | 10,032 | 8,050,288 | 6,687,417 |
| macOS main | 5,675 | 0.205 | 207.60 | 241.88 | 65 | 60.61 | 154.7 | 16,305 | 8,050,288 | 6,687,421 |

In the [first Phase 5.1 run](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/50746488914) macOS took 2,087 ms to reach the setup hook, 2.92 ms inside setup, 3,423 ms from main to WebView load and 4,662 ms overall. The 93.38 MiB desktop accounted for less than half of the 207.79 MiB mean tree RSS. Windows reached setup in 413 ms and took 1.16 ms in setup. Its root accounted for 21.22 of 142.29 MiB. The intervals include native framework and WebView costs. These measurements cannot identify an exact unavoidable minimum. Application configuration I/O alone cannot explain the observed delays. Avoid warming the WebView before the clock starts or excluding WebKit processes.

The first trial removed 42,233 bytes from initial JS but selecting 100 items rose from 54.7 to 363.2 ms on Windows and from 182 to 405 ms on macOS. The virtualized panel suspended on its first render even after module prefetch. Install the resolved component directly when the import completes. The entry JS is 270,879 bytes on Linux vs 313,049 before, with 21,805 bytes of CSS on both builds.

Five alternating x86-64 Linux development trials measured medians of 249.5 → 225.1 ms for the 4K PNG to JPEG case and 95,033 → 102,108 files/s for the 100-file SHA-256 queue. The ranges overlapped. The Phase 5 fixture executable predates the final browser readiness fix. Do not use this comparison as a native release result. The queue includes file opens, canonicalization, hashing, progress and scheduling. No path or metadata revalidation was dropped. Reports retain each queue cycle and repeat the short 4K case twice after all original workloads. The original first 4K result and five-cycle queue median still feed the gates.

For planning only, consider a **7,000,000-byte** macOS full installer review limit with independent component budgets, about 4.7% above the merged DMG. This would need separate owner approval and validation over multiple signed release candidates. Keep the existing Windows limits. The initial Windows trial measured a 295,136,992-byte offline WebView2 payload and 39,081,290 bytes of installed application files before installer compression. These values cannot be added to estimate final NSIS size. Compare actual signed and unsigned artifacts separately.

## Phase 6 vision workloads

Keep all earlier checks, including the complete installer size gates. Run `python3 bench/vision.py /tmp/vision.json` after preparing the worker. This uses real inference on deterministic inputs with local fonts. It checks clean, rotated, noisy, low-contrast and skewed text, CER, WER, foreground IoU, thin strands, repeat inference, clean shutdown, initialization, CPU time and sampled worker RSS. The native desktop run also drives both workspaces with the full process tree sampled by desktop_media.py. The installed-app probe invokes both bundled models. Scheduled and dispatch jobs additionally run the 3,840² mask and optional pack lifecycle tests. To reproduce, run `python3 scripts/build-vision.py --test-packs` and `VISION_PACKS="$PWD/src-tauri/target/vision/downloads" cargo test --manifest-path src-tauri/Cargo.toml --locked --test vision -- --ignored --nocapture`. Optional packs stay out of the installer.

### Linux x64 Cloud observations

One run on the development host, with a 10 ms worker RSS sampler. Load includes process launch and piping the model. Timings exclude desktop decoding and export. No accelerator was used. CPU seconds cover initialization and the entire set of cases for each model.

| Model | Model bytes | Load ms | Frame ms | Peak MiB | CPU seconds | Quality |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| English fast | 4,113,088 | 88 | 15–79 | 25.83 | 0.21 | CER and WER 0 on five generated lines |
| Compact foreground | 4,574,861 | 62 | 672–976 | 311.91 | 1.68 | IoU 0.9525 |
| English best | 15,400,601 | 111 | 35–182 | 60.01 | 0.38 | CER and WER 0 on the same lines |
| Full foreground | 175,997,641 | 1,499 | 1,381–1,478 | 634.31 | 4.13 | IoU 0.9624 |

The compact foreground worker peaked at 506.79 MiB with default arena and memory patterns, then 306.61 MiB with both disabled on the same test. IoU was unchanged. Synthetic strand recall ranged from 1 for compact to 0 for full. This measures a limited geometric fixture, not photographic hair quality. Review difficult subjects by eye. A CPU-only stock runtime kept the implementation small enough to avoid a custom operator build. Benchmark a reduced runtime separately before adopting it. No hardware acceleration claims.

Linux required components were 5,512,264 bytes for the worker including OCR, 22,326,072 for ONNX Runtime, 8,687,949 for both standard models and 374,944 for notices. Optional data uses 191,398,242 bytes for both packs plus filesystem overhead. Installation stages one extra copy until atomic promotion. Inference uses memory pipes. Temporary storage includes one staged export, clipboard PNGs up to 128 MiB combined, the source PDF assembled for an image, or text and document worker staging for DOCX. Output sizes depend on content. No Linux figure substitutes for full native installer measurements.

### First hosted Phase 6 package measurements

[Desktop on fbbc7fb](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/50828099428) measured both production packages before the follow-up encoder reuse and app-local Windows CRT work. Both installed probes and the re-downloaded SHA-256 checks passed. Compare to the [PR #10 builds](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/50789803535). These are individual hosted runs, with timing variability.

| Target | Base installed B | With vision B | Base installer B | With vision B | Worker B | ONNX library B |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Windows x64 | 39,081,290 | 67,161,035 | 311,195,232 | 322,534,780 | 4,444,672 | 14,186,016 |
| macOS ARM64 | 18,271,863 | 67,038,644 | 6,671,793 | 20,815,846 | 4,332,624 | 35,138,784 |

Each package includes English fast (4,113,088 bytes) and U²-Net P (4,574,861 bytes). The standard Windows payload adds about 28 MB installed before the CRT. The corresponding Apple delta is about 49 MB. Windows still includes the offline WebView2 installer. The Apple host's individual LZMA estimates were 1,587,612 bytes for English, 4,204,556 for U²-Net P, 1,450,764 for the OCR worker and 6,161,368 for ONNX. The foreground model alone exceeds the 3,999,421-byte installer ceiling on that basis. Keep measuring the actual complete DMG. Removing the mandatory runtime or moving weights to a download conflicts with offline installation.

The existing DMG gate already failed before Phase 6. The first Windows release executable was 11,613,696 bytes, a new size miss. For planning only, consider a full **23,000,000-byte DMG** review limit (roughly ten percent over this first measured package), with separate tracking of 7 MB for the non-vision base and each worker, notice and model contribution. This needs explicit owner approval and several signed-build measurements. No threshold or reference changes are included.

The follow-up routes resizing through the existing RGBA resampler and dispatches directly to PNG and WebP encoders. On the same Linux x64 release smoke build this reduced the executable from 11,466,008 to 11,389,048 bytes before the additional IPC consolidation. The release builds also shorten Cargo registry source paths in panic diagnostics to `crates/<package-version>/...`, retaining file and line information. The earlier Linux binary contained 545 absolute registry paths. The Windows target uses the system UI font like macOS and requests multiple rounds of MSVC identical code folding. Preserve unwinding, full offline dependencies and full package measurement.

## Phase 7 workflow and history measurements

`cargo test --manifest-path src-tauri/Cargo.toml --locked --test workflow -- --include-ignored --nocapture` generates independent files and submits checksum → rename copies at 100, 1,000 and 10,000 inputs to the actual queue. It includes planning and staged publication, excludes fixture creation and requires every task to complete. The ordinary tier also runs grouped archive creation, extraction, filter and image conversion, interruption, source replacement, disk guard, cancellation, retry, ordering and pause tests. The interruption test exits a separate process with a partially staged job, then checks recovery against its on-disk journal.

The initial Linux x64 debug trial serialized every workflow and copied each intermediate for renaming. It took 0.248 / 2.250 / 20.721 seconds. After moving only private intermediates and allowing independent lightweight jobs to share the existing scheduler, one run measured 0.122 / 0.960 / 6.680 seconds. The latter overlapped release compilation. These development observations are workload-specific. They do not establish a speedup relative to an older product with no workflow runner.

Run `FULL_HISTORY=1 pnpm test:e2e tests/batch.spec.ts` on POSIX after `pnpm build`. Ordinary jobs use 1,000 rows. Full jobs seed 100,000 deterministic rows in the actual WebView-compatible IndexedDB schema. Playwright checks indexed search, keyset navigation in both directions and at most 50 displayed records. The Linux Chromium runs measured 220 / 325 ms and 366 / 416 ms for input-to-assertion search and page advance respectively. This includes browser automation, rendering and any debounce. The second run shared CPU with Rust verification. These samples warrant further profiling against the 100 ms interaction target. Native p95 and process-tree checks remain separate.

The initial Vite entry JS went from 271.80 kB (87.08 kB gzip) on Phase 6 to 274.35 kB (87.96 kB gzip). The library and builder are split from the desktop entry point. The original full process-tree benchmarks, both architecture checks, downloaded installer fingerprints and package limits still apply. The Phase 6 merge's macOS job could not acquire a hosted runner. The last measured Phase 6 DMG was already over budget. Check the PR for actual head measurements and separate platform limitations. No benchmark reference or threshold changed.

On the same Cloud x64 optimized native-smoke target the complete desktop executable grew from 11,360,984 B to 11,649,496 B (+288,512 B). This measures the instrumented Linux executable only. Native production executable and installer gates remain independent.

The follow-up build shares a single typed RGBA view across the resizer's source, destination and internal Lanczos scratch images. A direct comparison against the previous API checks source preservation and identical output pixels with and without cropping. That change alone measured 11,475,224 B. With Tauri's permission-based command pruning and the queue scheduling adjustment the Linux smoke executable measured **10,002,808 B**. Static capabilities grant event listen and unlisten. No application command or processing component is removed. Recheck the command inventory if introducing dynamic permissions. The Vite entry measured 274.45 kB (87.99 kB gzip).

The Linux 10,000-item WebKit checksum run took 1,344 ms on Phase 6 and 3,476 ms in the initial Phase 7 run. Persisting all results carries a cost compared with retaining 50. Overlapping the throttle interval with each history transaction measured 2,983 ms in a development trial. This remains slower at the UI than Phase 6. The backend-only 10,000-item full trial measured 129,215 → 147,270 files/s. These are separate samples on shared hardware. The queue still waits for disk backpressure and an offline test covers stalled and rejected writes.

## Phase 8.1 desktop states

Run `python bench/desktop.py <release-native-smoke-binary> performance/desktop.json` on an isolated desktop after the ordinary native and media measurements. The harness samples the same process tree and new macOS WebKit helpers about every 50 ms. It records mean RSS, change from main, peak RSS and process CPU time per elapsed second. Each stationary window spans about 3.6 seconds, with its first third excluded from means. Processing covers the whole observed export interval. Short comparisons cannot replace the existing 60-second idle check or establish sustained CPU usage.

The smoke binary injects a native drop event for a generated 2048 × 1536 PNG, exercises actual restricted panel commands, hides main, verifies one full-size WebP and reopens with disconnected coordinates. Panel-only retains the hidden main controller. Tray-only destroys the panel and hides main. Linux exercises the equivalent hidden state without an OS tray. Native runner probes also check tray creation, shortcut registration and release, and menu routing. Physical shell drag gestures, hotkey delivery by the OS and login sessions need separate desktop verification. The existing startup, memory, installer and processing checks remain unchanged.

## Phase 8.2 readiness checks

Keep the same startup boundary, process-tree accounting, installer ceiling and workloads. The desktop harness now records `settled` after five panel reopens. Compare it to `settings` in the same run, with the same main view. These short samples include transitions. Use native.py for 60-second idle. Compare queue time at identical history retention and starting occupancy. A full history also incurs index deletions. Separate the headless queue microbenchmark from end-to-end completion including IPC and IndexedDB.

The full Playwright history test now checks trimming 100,000 records to 1,000. The ordinary offline suite switches across the entire catalog at the supported minimum window and verifies editor state across search. Set REVIEW_SHOTS to a temporary directory to capture every view. See [release readiness](RELEASE_READINESS.md) for evidence and packaging constraints.

## Phase 8.3 release checks

Retain all gates. The updater UI is lazy, checks are opt-in and download allocation occurs only on an explicit install. A signed payload can take up to 400 MiB plus verifier and platform overhead. Profile private installs separately. Record installer bytes after signing and stapling, executable, installed directory, offline WebView2 and update payload independently. Never count a tarred update instead of the DMG.

Linux x64 virtual desktop, 5 cores, release-profile native-smoke, 10,000 inputs, one observation each from 8.2 and 8.3. Startup 1581 → 1482 ms, idle CPU 7.55 → 7.53%, idle tree 575.30 → 574.01 MiB, peak 838.31 → 839.50 MiB, recovery 818.81 → 778.75 MiB, queue 2926 → 3099 ms, p95 170 → 163 ms, scroll 54.98 → 51.22 FPS. The separate panel probe settled 28.61 → 29.48 MiB above its main-window sample. A 100-input run had slower startup (1435 → 1957 ms). These are mixed observations on a virtual display. No supported-platform improvement inferred. See the Phase 8.3 PR for native measurements and gating results.

## Phase 8.4 remediation

Paired single Linux x64 Cloud observations, five visible CPUs, same host, release native-smoke, network-isolated Xvfb, 60-second idle sampling and five recovery cycles. Compared a clean source export of merged #15 (34f7692) with the 8.4 application build. No change to benchmarks or budgets. Timing is noisy. The full media test used software fallback and GPU data was unavailable.

| Inputs and revision | Startup ms | Idle CPU % | Idle MiB | Peak MiB | Recovered MiB | Queue ms | Interaction p95 ms | Scroll FPS |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 100, 8.3 | 1841 | 7.76 | 529.48 | 718.21 | 708.69 | 390 | 93 | 40.47 |
| 100, 8.4 | 1484 | 6.91 | 529.70 | 727.48 | 721.39 | 246 | 147 | 49.78 |
| 10,000, 8.3 | 1694 | 7.02 | 516.21 | 768.86 | 741.35 | 2849 | 207 | 48.05 |
| 10,000, 8.4 | 1853 | 6.75 | 528.83 | 772.93 | 747.82 | 3130 | 193 | 49.83 |

The panel probe's compact delta rose from 160.24 to 163.64 MiB and settled delta from 29.07 to 40.25 MiB. Panel-only delta fell from 219.60 to 217.18 MiB. Linux lacks the Windows and Apple tray integrations. The mixed results and higher recovery RSS do not establish an overall performance gain. Investigate repeated cycles under Instruments and Windows Performance Recorder. The separate real-file workflow took 0.118 / 0.849 / 7.170 seconds for 100 / 1,000 / 10,000 inputs. The checkpoint serializer borrows the source array and plan. Each publication claim retains its lock and durable flush. History eviction now needs only the first matching batch key.

[PR #15](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/52122101353) Apple M1 virtual had main-to-setup 2743 ms, setup 4 ms, main-to-load 4370 ms and externally measured startup 5537 ms. Post-recovery RSS included 141.75 MiB WebContent, 95.77 MiB desktop and 23.36 MiB networking. Avoid attributing the whole delay to React or the setup callback. Measure WebKit process launch, page loading and first usable frames independently on the same OS. Preserve offline content and the existing readiness definition. For provisioned builds keep update verification enabled. Review [Phase 8.4](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/pull/16) per-target results independently.
