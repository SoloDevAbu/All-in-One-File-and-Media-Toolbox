# Development instructions

- Work in the existing checkout. Phase 4.2 includes file information, checksums, static images, video, audio, GIF, PDF and document processing. Share the image recipe, preview and queue across all four image workspaces. Share the media recipe and runtime across the media studios. Use the shared PDF viewer and PDF job adapter. Use the shared document worker and preview protocol. Keep other tools inactive until approved.
- Read README.md for platform prerequisites. In Codex Cloud run `source scripts/cloud-env.sh` from the root. Run `bash scripts/cloud-install.sh` first on a fresh machine.
- Use pnpm and Cargo with the committed lockfiles. Keep app resources local. Avoid telemetry, network APIs, remote fonts and CDN assets. Use scoped Tauri capabilities only as needed.
- Run `pnpm test`, `pnpm build`, then `pnpm test:e2e`. Inspect test-results and playwright-report for UI changes. For interactive development use port 3000.
- Run the README Rust checks and rebuild the native smoke binary before testing the desktop bridge. In Cloud use `bash scripts/cloud-display.sh node scripts/native.mjs` with user namespace support. Keep native-smoke out of release builds.
- Use `gh run list` and `gh run view RUN_ID --log-failed` for CI diagnosis. Verify the run's commit and architecture before reporting results. Never commit generated reports, binaries or credentials.

- Build the development runtime with `bash scripts/build-media.sh` after installing the documented native dependencies. Run `python3 scripts/build-documents.py` to build the document worker, notices and native test fixture. Then run `python3 scripts/pdf-runtime.py` to prepare PDF notices and install PDFium on Windows and Linux. Apple builds use system PDFKit and Core Graphics. Never persist document passwords or pass them on command lines. Package with `--config src-tauri/media.conf.json`. Keep library inventories, FFmpeg license checks, restricted protocols and installed-app tests intact.
- Run the document, PDF and media drivers in [PERFORMANCE.md](PERFORMANCE.md) in addition to the image and file benchmarks. Treat software fallback as a separate result from successful hardware encoding.

## Permanent performance requirements

- Read PERFORMANCE.md before changing processing, dependencies, UI or packaging. Preserve the budgets, measured platform references and PR and weekly checks in every phase. Report missed targets and regressions explicitly. Never loosen thresholds or replace measurements merely to pass CI.
- Keep heavy work in Rust with bounded memory, queues and concurrency. Stream large inputs. Limit IPC to paged metadata, small thumbnails and coalesced status. Virtualize large views. Avoid timers when idle and nested worker pools.
- Every new tool must extend the release workload suite with representative small and worst-case inputs, throughput, memory, cancellation, cleanup and repeated-run checks. Include native interactions during work and document cost, limits and licenses.
- Run both light and full checks for pipeline changes. Compare before and after on matching hosts, include the full app process tree and record the build, runner, sample window and limitations. Keep native-smoke instrumentation out of shipped packages.
