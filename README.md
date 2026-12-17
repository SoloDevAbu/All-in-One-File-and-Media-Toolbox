# All-in-One-File-and-Media-Toolbox

A local desktop toolbox for Windows x64 and Apple Silicon. Phase 2 includes file information, checksums and a batch image editor. The packaged app works offline without external APIs, uploads, telemetry or CDN assets.

## Use the desktop app

Drop files, browse for files or add a folder (up to 16,384 regular files, including subfolders when using the image editor’s Folder button). Select the files to process, open a tool and start a batch. Search by tool name, category or format with Ctrl+K or Command+K.

- **File Information** displays metadata and can save a JSON report.
- **Checksum Generator** streams MD5, SHA-1 or SHA-256 and optionally saves a text digest. Use SHA-256 for integrity checks. MD5 and SHA-1 are for legacy compatibility.
- **[Image Compressor](docs/images/compress.png)** starts with Balanced WebP. Adjust quality, use a preset or request a file size in KiB. Compare uses scaled previews at the selected quality. Measure size runs the complete export in memory for the displayed file. Automatic optimization tries stronger PNG compression or, for lossy output larger than its input, reduces quality by up to 12 points. An explicit size target takes priority. A failed target produces an error and no output.
- **[Image Converter](docs/images/convert.png)** changes format, background and metadata policy. JPEG needs a solid background and defaults to white.
- **[Image Resizer](docs/images/resize.png)** fits within maximum dimensions, fills a frame by center cropping, stretches to exact dimensions or scales by percentage. Disable the upscaling guard to enlarge. Presets range from thumbnails to 4K.
- **[Crop & Transform](docs/images/crop.png)** edits an oriented original. Move the box or drag one of eight handles. Set the aspect ratio, enter pixel coordinates, flip or straighten. Use Result to inspect the transformed image. Drag the canvas to pan and double-click to fit.

Each image workspace offers all four panels. Combine edits there before exporting. Changing tools starts a new recipe. Checkboxes select the files to export. Clicking a thumbnail chooses the preview. A crop uses the same source pixel coordinates across the batch, so smaller inputs may fail individually. Use Ctrl or Command with Z to undo, Shift+Z to redo and Enter to export. The queue summarizes the image jobs still in the list, including larger outputs. Clear completed jobs to start fresh.

Under Output, use `{name}`, `{suffix}`, `{format}` and `{n}` for the source stem, settings suffix, output format and one-based padded sequence. For example, `{name}-{n}` produces `beach-0001.webp`. The extension is automatic. To keep nested folders, import with Folder, select a destination and enable Preserve subfolders.

### Static image compatibility

Every supported input (JPEG, PNG, WebP, AVIF, BMP, TIFF, single-image ICO and restricted SVG) can export to any row below, within the listed constraints. The editor normalizes pixels to 8-bit RGBA. Lossless encoding preserves that edited frame. High bit depth, HDR, layers, vector structure and arbitrary metadata do not round-trip. EXIF and ICC retention are opt-in and depend on what the source decoder exposes. No color-space conversion is performed using ICC profiles.

| Output | Encoding | Alpha | Optional metadata and restrictions |
| --- | --- | --- | --- |
| JPG | Lossy | Solid matte | EXIF, ICC |
| PNG | Lossless | Yes | EXIF, ICC |
| WebP | Lossy or lossless | Yes | EXIF and ICC on lossless output only, 16,383 px per side |
| AVIF | Lossy or lossless | Yes | EXIF, ICC, at most 12 MP for export |
| BMP | Uncompressed | Yes | Older viewers can ignore alpha |
| TIFF | Lossless | Yes | ICC |
| ICO | Lossless | Yes | One image, up to 256 × 256 |

Use static files up to 64 MiB, 36 MP and 16,384 px per side, including intermediate rotation bounds. The editor rejects detected animation and multiple images. SVG is input-only and rasterizes at intrinsic size. Use basic shapes and paths with inline presentation attributes, up to 2 MiB and 20,000 nodes. Outline text and flatten references, styles, filters and animation first. HEIC/HEIF with HEVC is unavailable pending codec distribution review.

Use Settings to choose theme, output folder, suffix, overwrite behavior and 1–4 workers. Files default to their source folder with a -processed suffix. Duplicate names get a number. Overwrite is off by default. Turning it on can replace existing files for single jobs. Batch and retried jobs keep both. The queue accepts 16,384 active jobs. The worker setting is a ceiling subject to CPU and memory limits. Wait for a quiet queue before submitting a replacement. Cancel or retry jobs there. Image cancellation takes effect between codec stages.

History keeps the last 50 finished records locally, including paths and results. Clear it from Processing History. Other categories are marked coming soon.

See [performance budgets and benchmarks](PERFORMANCE.md), [Architecture](ARCHITECTURE.md) and [dependency licenses](DEPENDENCIES.md).

## Local setup

Install Node.js 24, pnpm 11.25.0 (`npm install --global pnpm@11.25.0`), stable Rust with Cargo, rustfmt and Clippy, and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/). Windows needs MSVC C++ build tools and WebView2. On macOS install Xcode command line tools. Run from the repository root.

```sh
pnpm install --frozen-lockfile
cargo fetch --locked --manifest-path src-tauri/Cargo.toml
pnpm exec playwright install chromium
```

Use `pnpm dev` for browser development on port 3000 or `pnpm tauri dev` for desktop development. The browser can preview navigation and select files. Processing, thumbnails and output folders use the desktop runtime. Desktop development starts Vite automatically and needs port 3000 free. Edit React in src and Rust in src-tauri. The shadcn/ui Button is local to src/components/ui. Tailwind runs through the Vite plugin.

## Codex Cloud

On the Debian 13 x64 image, run `bash scripts/cloud-install.sh` once and after dependency changes. Run `source scripts/cloud-env.sh` in each new Bash shell. The scripts use workspace-local Rust and Debian libraries under /workspace/.toolbox and preinstalled Chromium. For interactive browser preview run `pnpm dev --host 0.0.0.0`. Use the Cloud HTTP preview for port 3000 when available.

For a headless native check, build the smoke binary as below, then run `bash scripts/cloud-display.sh node scripts/native.mjs`. The wrapper starts Xvfb and D-Bus and mounts WebKit helpers in a temporary read-only overlay. It needs user namespaces, which require running the wrapper outside the restricted command sandbox in Codex. The same wrapper can launch the normal built binary by passing its path.

## Verification

```sh
pnpm test
pnpm build
pnpm test:e2e
cargo fmt --manifest-path src-tauri/Cargo.toml --all --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets --all-features -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml
pnpm tauri build --debug --no-bundle --features native-smoke
pnpm test:native
```

Playwright serves dist on port 4173, rejects external requests, switches Chromium offline, clicks the button, and saves PNGs in test-results. Open the report with `pnpm exec playwright show-report`. Run browser checks before native tests because Playwright clears test-results.

The native check uses a debug build with embedded assets and a temporary PNG in place of the OS picker. It drives the webview through all four image exports, size measurement, SHA-256 and file inspection, checks the results and exits. The Node runner verifies completion within 30 seconds. It assumes Cargo's default target directory and host architecture. Production packages omit the smoke driver. The separate performance build uses optimized code with instrumentation.

To reproduce the desktop screenshots on Linux with ImageMagick installed, run `bash scripts/cloud-display.sh python3 scripts/capture.py src-tauri/target/debug/media-toolbox` after building the debug smoke binary. The driver uses the local illustration in tests/fixtures and saves PNGs to test-results/native-images.

## Builds and CI

```sh
# Linux compilation check
pnpm tauri build --no-bundle
# Windows x64
pnpm tauri build --target x86_64-pc-windows-msvc --bundles nsis
# Apple Silicon
pnpm tauri build --target aarch64-apple-darwin --bundles dmg
```

The app bundles its resources and uses local IPC. Windows packaging includes the offline WebView2 installer. Dependency installation and packaging require network access. Keep runtime assets local and exclude telemetry, remote APIs and CDNs.

The Desktop workflow runs on main pushes, pull requests, weekly schedules and manual dispatch. Scheduled and manual runs include full performance workloads. Each runner uploads a checks artifact with available reports, logs and screenshots even on test failure. CI installs the Windows package and checks the executable architecture. It verifies and mounts the DMG and checks the app architecture. Successful checks publish unsigned installer artifacts. Signing and notarization require separate release credentials.

Use the Actions tab or an authenticated GitHub CLI with Actions read access. Substitute the numeric run ID in these commands.

```sh
gh run list --repo SoloDevAbu/All-in-One-File-and-Media-Toolbox
gh run view RUN_ID --log-failed
gh run download RUN_ID --dir /tmp/toolbox-results
```
