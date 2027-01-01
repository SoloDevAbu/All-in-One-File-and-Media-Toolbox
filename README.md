# All-in-One-File-and-Media-Toolbox

A local desktop toolbox for Windows x64 and Apple Silicon. It includes an optional desktop Drop Zone, batch workflows, reusable presets, local history, offline English OCR, foreground extraction, archive management, bulk renaming, metadata management, file information, checksums, batch image editing, local video, audio, GIF, PDF and document tools. The packaged app works offline without external APIs, uploads, telemetry or CDN assets.

See [release preparation](RELEASE.md), [optional updates](UPDATES.md), [distribution contract](DISTRIBUTION.md) and [readiness](RELEASE_READINESS.md). Only explicitly configured builds can check for updates. Automatic checks are off by default. There is no purchase check on local processing.

## Use the desktop app

Use Ctrl+K or ⌘K to search across tools. Down focuses the first match, Enter opens it, and Escape returns to the current draft. Star tools for quick access from **Favorites** on the dashboard. The grid or list choice and starred tool IDs stay on this device. See the [Phase 8.5 UI review](docs/ui-audit.md) for navigation and accessibility checks.

Drop files, browse for files or add a folder (up to 16,384 regular files, including subfolders in dropped folders and in the file, image and media workspaces). Select the files to process, open a tool and start a batch. Search by tool name, category or format with Ctrl+K or Command+K.

- **[Automation](docs/automation.md)** opens Batch Processing, Workflow Builder and Preset Library. Press Ctrl/Command + Shift + B to filter a selection, configure up to 12 operations and preview compatibility. Ctrl/Command + Shift + Q opens the global queue. A batch can create renamed copies. The separate rename workspace requires confirmation for in-place changes.
- **[Archive Manager](docs/file-tools.md#archives)** creates ZIP, TAR, TAR.GZ and 7z files, compresses single files with GZIP, browses, tests and extracts into a new folder. Archive Extractor opens directly in extraction mode.
- **[Bulk File Renamer](docs/file-tools.md#rename)** previews ordered rules, flags conflicts and asks before changing names in place. Undo or recover the last operation here.
- **[Metadata Manager](docs/file-tools.md#metadata)** inspects tags and exports JSON. Edit or clean supported fields on copies. Metadata Remover opens the privacy controls. Check residual tags before sharing.
- **File Information** displays metadata and can save a JSON report.
- **Checksum Generator** streams MD5, SHA-1 or SHA-256 and optionally saves a text digest. Use SHA-256 for integrity checks. MD5 and SHA-1 are for legacy compatibility.
- **[Image Compressor](docs/images/compress.png)** starts with Balanced WebP. Adjust quality, use a preset or request a file size in KiB. Compare uses scaled previews at the selected quality. Measure size runs the complete export in memory for the displayed file. Automatic optimization tries stronger PNG compression or, for lossy output larger than its input, reduces quality by up to 12 points. An explicit size target takes priority. A failed target produces an error and no output.
- **[Image Converter](docs/images/convert.png)** changes format, background and metadata policy. JPEG needs a solid background and defaults to white.
- **[Image Resizer](docs/images/resize.png)** fits within maximum dimensions, fills a frame by center cropping, stretches to exact dimensions or scales by percentage. Disable the upscaling guard to enlarge. Presets range from thumbnails to 4K.
- **[Crop & Transform](docs/images/crop.png)** edits an oriented original. Move the box or drag one of eight handles. Set the aspect ratio, enter pixel coordinates, flip or straighten. Use Result to inspect the transformed image. Drag the canvas to pan and double-click to fit.

Each image workspace offers all four panels. Combine edits there before exporting. Changing tools starts a new recipe. Checkboxes select the files to export. Clicking a thumbnail chooses the preview. A crop uses the same source pixel coordinates across the batch, so smaller inputs may fail individually. Use Ctrl or Command with Z to undo, Shift+Z to redo and Enter to export. The queue summarizes the image jobs still in the list, including larger outputs. Clear completed jobs to start fresh.

Under Output, use `{name}`, `{suffix}`, `{format}` and `{n}` for the source stem, settings suffix, output format and one-based padded sequence. For example, `{name}-{n}` produces `beach-0001.webp`. The extension is automatic. To keep nested folders, import with Folder, select a destination and enable Preserve subfolders.

### Offline vision

- **[Text Recognition](docs/images/ocr.png)** reads English from images, clipboard screenshots and scanned PDFs. Review confidence, select a region and export text, Markdown, JSON, editable DOCX or a searchable PDF.
- **[Background Remover](docs/images/cutout.png)** previews a foreground mask with comparison, manual corrections, blur and background replacement. Export to lossless PNG or WebP.

Both standard models ship with the desktop app. See [instructions, limits and optional local packs](docs/vision.md).

### Document tools

Use **Document Tools** to convert documents, export worksheets and slides, or search and copy extracted text. The desktop app includes offline text, markup, PDF text, Office extraction and spreadsheet processing. Install the optional LibreOffice distribution for legacy Word and PowerPoint, layout conversion and PDF export. The workspace detects it locally. [Formats, screenshots, limits and license details](docs/documents.md).

### PDF tools

Open **PDF Tools** or search by operation. PDF previews and exports use the installed desktop engine. Select files in the strip. A batch uses the same settings for each selected PDF except when combining inputs. Originals are always preserved.

- **[Organize PDF](docs/images/pdf.png)** and **Merge PDFs** append the selected documents in file order. Add a PDF, then drag thumbnail handles or use Move up and Move down. Shift selects a range. Ctrl or Command toggles individual pages. Rotate, duplicate, insert a blank page after the current page, reverse or delete before export. Removing source documents resets the plan. Arrow keys navigate, Delete removes selected pages and Ctrl or Command with Z undoes an edit. Use Shift+Z with the same modifier to redo. Find text searches source pages and Enter cycles matching pages. Zoom and drag to pan.
- **Split PDF** writes individual pages or one file per comma-separated range. **Extract PDF Pages** keeps range order in one document. Use one-based inclusive ranges like `4,1-2`. Blank means all. Multi-file results go in a new numbered-output folder.
- **[Compress PDF](docs/images/pdf-compress.png)** starts lossless. Balanced and Maximum Compression enable lossy JPEG and downsampling. Custom allows changing the settings. Estimate savings runs a full temporary trial for the displayed file. See actual byte counts in the queue. Optimized files can grow. Lossy mode only changes eligible unmasked 8-bit RGB JPEG or plain/Flate images when smaller.
- **[PDF to Images](docs/images/pdf-raster.png)** renders pages at 36–600 DPI to PNG, JPEG or WebP. **Extract PDF Images** re-encodes supported direct page image objects at source resolution. Images nested in forms and separate transparency masks may be missed. **Images to PDF** accepts JPG, PNG and WebP in selection order with A4, US Letter or image-sized pages. **PDF to Text** exports selectable UTF-8 text in PDF reading order, which may differ from layout. The scan hint samples the first three pages. Use Text Recognition for scans.
- **Watermark PDF** adds ASCII lettering, a logo, numbers, headers and footers. Use an image for other lettering. **Crop PDF** changes visibility only. **PDF Information** exports JSON. **PDF Metadata** replaces document properties or removes them and XMP. Neither crop nor metadata removal is secure redaction.
- **Protect PDF** uses AES-256 and a password of at least eight characters, up to 127 UTF-8 bytes. **Unlock PDF** requires the correct current password. Use the same current password per batch. Other edits to encrypted PDFs require confirmation of unprotected output. Preview shows the source with page order and rotation, with other effects applied on export. Signed documents require confirmation before modification. Signatures are detected, not authenticated. Page composition can drop bookmarks, interactive forms and document-level features. Check important outputs independently.

Limits are 256 MiB per PDF, 128 inputs and 1 GiB of source PDFs per composition, 10,000 pages, 36 MP per rasterized page and 4 GiB per multi-output job. Structural rewrites need memory for the document graph. Corrupt or unsupported files may be rejected. See [architecture](ARCHITECTURE.md) for the local data boundary.

### Video, audio and animation

Start with a tool in [Video](docs/images/video.png), [Audio](docs/images/audio.png) or [GIF](docs/images/gif.png). Each opens a shared editor with different defaults. Combine edits before exporting. Select a thumbnail to inspect it and use checkboxes for batch membership. Changing tools starts a new edit.

1. Seek on the timeline. Space plays or pauses, arrows step through the source at its average frame interval, and I and O mark the range when controls are unfocused. Scroll through long media in 120-second windows. The volume slider controls monitoring. Change gain under Audio to affect the file.
2. Under Format, choose a container and an available codec. For video, use a preset or adjust quality, kbps or decimal target MB. The estimate is approximate. A size target can require up to four attempts. An oversized result is discarded. Stream copy resets video filters and can start on a nearby keyframe. Choose an encoder for precise cuts. Automatic and explicit hardware requests can fall back to MPEG-4 Part 2. Check the encoder in the result.
3. Under Edit, set times, equal split count, speed (0.5–2×), dimensions, crop, flip and rotation as applicable. Drag the crop box on a paused source. For a watermark enter up to 80 printable ASCII characters or add a still to the selection and choose it as the logo. For frame extraction set Start or use the current frame under Format. Audio includes a track selector, gain, fades, single-pass loudness normalization, resampling and channel conversion.
4. Preview export renders up to four seconds of source for a single clip. Playback uses lightweight proxies and depends on WebView codecs. Inspect still frames if playback is unavailable. Previews are unsuitable for judging exact pixels, sound quality or file size. For joining, order up to 16 clips or 64 still images using Move up. Clips must have matching audio availability unless muted. The first sets the canvas, and audio joins use 48 kHz stereo before output conversion.
5. Under Output select a folder, name template and processing mode. Balanced limits threads, Power Saver uses one codec thread, and Performance allows more threads or two concurrent software jobs where resources permit. Export with Ctrl or Command and Enter. Inspect individual errors, retry and cancel in Processing Queue. Media exports always keep existing files. Splits publish each completed part immediately. Cancelling leaves those parts in place.

| Output | Video or picture | Audio |
| --- | --- | --- |
| MP4, MOV, M4V | MPEG-4 Part 2, platform H.264 or HEVC | AAC |
| MKV | Same plus VP8 and VP9 | AAC, Opus, MP3 or FLAC |
| WebM | VP8 or VP9 | Opus |
| AVI | MPEG-4 Part 2 | MP3 or PCM |
| MPEG program stream | MPEG-2 | MP2 |
| MP3, WAV, AIFF, FLAC | — | MP3, 16-bit PCM or FLAC |
| M4A, AAC, OGG, Opus | — | AAC for M4A and ADTS, Opus for Ogg containers |
| GIF, PNG | Animation with 4–256 colors or single PNG | — |

All listed containers also work as inputs when the streams have enabled decoders. AV1 is decode and compatible stream copy only. H.264 and HEVC encoding depend on VideoToolbox or Windows Media Foundation and the device driver. Text subtitles can be copied when compatible, including MOV text in MP4, WebVTT in WebM, and SubRip or ASS in MKV. Only one audio track is exported. No HDR, color profile, arbitrary metadata or chapter preservation guarantee. GIF uses centisecond timing and binary transparency. Leave frame rate at zero to keep input timestamps where possible. Loop count zero repeats forever and −1 plays once.

Media limits include 36 MP per decoded frame, a seven-day duration, up to 8,192 pixels per explicit output dimension and 120 fps. Very large joins and high-resolution animations can require substantial RAM. Rename paths containing a percent sign to avoid FFmpeg sequence expansion. Use local regular files. The browser build only previews interactions. Installed desktop builds include their own offline engine.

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

Processing History migrates the former 50 records into a local, searchable database on first use. Retain 1,000, 10,000 or 100,000 records, disable new entries or clear records independently of processed files. File paths remain private to the local profile. See [review and recovery](docs/automation.md#recovery).

See [performance budgets and benchmarks](PERFORMANCE.md), [Architecture](ARCHITECTURE.md) and [dependency licenses](DEPENDENCIES.md).

## Local setup

Install Node.js 24, pnpm 11.25.0 (`npm install --global pnpm@11.25.0`), stable Rust with Cargo, rustfmt and Clippy, and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/). Windows needs MSVC C++ build tools and WebView2. On macOS install Xcode command line tools. Run from the repository root.

```sh
pnpm install --frozen-lockfile
cargo fetch --locked --manifest-path src-tauri/Cargo.toml
pnpm exec playwright install chromium
```

For native development and Rust media tests build the runtime once with `bash scripts/build-media.sh`, then `python3 scripts/pdf-runtime.py` and `python3 scripts/build-documents.py`, then `python3 scripts/build-vision.py` (Python 3.12, CMake 3.31, Ninja on Unix, C++17 and curl, use `python` on Windows). Apple Silicon uses the system PDFKit and Core Graphics frameworks. Rebuild in a clean runtime directory when switching from older macOS builds that included PDFium. Windows x64 and Linux x64 use the pinned PDFium runtime. The media build also builds the still-image AVIF adapter against the same dav1d. Rebuild the runtime when upgrading from Phase 3. Cloud installation runs these steps automatically. On Apple Silicon install `brew install pkgconf cmake dav1d`. On Windows run the script from an MSYS2 UCRT64 shell with the packages listed in the Desktop workflow. Run Cargo and Tauri with the MSVC toolchain. On Linux install a C toolchain, nasm, pkg-config and development headers for zlib, libvpx, LAME, Opus and dav1d. Build-time downloads need network access. End users do not need any command-line tools.

For Apple Silicon, use Xcode command-line tools and a clean runtime directory when switching from a previous build. The script verifies and builds libvpx 1.16.0, LAME 3.100 and Opus 1.6.1, then links the FFmpeg libraries into one replaceable dylib shared by FFmpeg and FFprobe. Keep the entire runtime directory together. The installed-app check encodes, probes and decodes VP8 and VP9 with a restricted PATH. See [DEPENDENCIES.md](DEPENDENCIES.md) for licensing and [PERFORMANCE.md](PERFORMANCE.md) for the complete installer budget.

Use `pnpm dev` for browser development on port 3000 or `pnpm tauri dev` for desktop development. The browser can preview navigation and select files. Processing, thumbnails and output folders use the desktop runtime. Desktop development starts Vite automatically and needs port 3000 free. Edit React in src and Rust in src-tauri. The shadcn/ui Button is local to src/components/ui. Tailwind runs through the Vite plugin.

## Codex Cloud

See the [development and CI guide](docs/workflow.md) for cache validation, handoffs, artifacts and private repository planning. Setup is safe to repeat in a trusted workspace. Use `bash scripts/cloud-install.sh --refresh` for immediate Debian and media rebuilds, with running app and build processes stopped.

On the Debian 13 x64 image, run `bash scripts/cloud-install.sh` once and after dependency changes. Run `source scripts/cloud-env.sh` in each new Bash shell. The scripts use workspace-local Rust and Debian libraries under /workspace/.toolbox and preinstalled Chromium. For interactive browser preview run `pnpm dev --host 0.0.0.0`. Use the Cloud HTTP preview for port 3000 when available.

For a headless native check, build the smoke binary as below, then run `bash scripts/cloud-display.sh node scripts/native.mjs`. The wrapper starts Xvfb and D-Bus and mounts WebKit helpers in a temporary read-only overlay. It needs user namespaces, which require running the wrapper outside the restricted command sandbox in Codex. The same wrapper can launch the normal built binary by passing its path.

## Verification

```sh
python3 scripts/test-workflow.py
pnpm test
pnpm build
pnpm test:e2e
# Full history tier on POSIX
FULL_HISTORY=1 pnpm test:e2e tests/batch.spec.ts
cargo fmt --manifest-path document-worker/Cargo.toml --check
cargo clippy --manifest-path document-worker/Cargo.toml --locked --all-targets -- -D warnings
cargo test --locked --manifest-path document-worker/Cargo.toml
python3 scripts/build-documents.py
python3 scripts/build-vision.py
python3 bench/vision.py vision-report.json  # requires Pillow and psutil
cargo fmt --manifest-path src-tauri/Cargo.toml --all --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets --all-features -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml
cargo test --locked --manifest-path src-tauri/Cargo.toml --test workflow -- --ignored --nocapture
pnpm tauri build --debug --no-bundle --features native-smoke
pnpm test:native
```

For independent Office interoperability checks use an isolated Python environment with `python -m pip install python-docx==1.2.0 python-pptx==1.0.2 openpyxl==3.1.5 msoffcrypto-tool==6.1.2 pypdf`. Run `python scripts/test-documents.py`. The suite generates encrypted fixtures and verifies rejection, editable structure, spreadsheet values, images and slides. With `TOOLBOX_OFFICE` set to the absolute path of a trusted LibreOffice launcher it also tests layout and legacy imports. On the Cloud desktop, source the environment file and run `bash scripts/cloud-display.sh --unshare-net python3 scripts/test-documents.py` to verify with networking disabled. Installing test dependencies requires network access.

Playwright serves dist on port 4173, rejects external requests, switches Chromium offline, clicks the button, and saves PNGs in test-results. Open the report with `pnpm exec playwright show-report`. Run browser checks before native tests because Playwright clears test-results.

The native check uses a debug build with embedded assets and a temporary PNG in place of the OS picker. It drives the webview through all four image exports, size measurement, SHA-256, file inspection, media timeline seeks, preview generation, advancing video and audio playback, pause, GIF rendering and three media exports, checks the results and exits. The Node runner verifies completion within 90 seconds. It assumes Cargo's default target directory and host architecture. Production packages omit the smoke driver. The separate performance build uses optimized code with instrumentation.

To reproduce the desktop screenshots on Linux with ImageMagick installed, run `bash scripts/cloud-display.sh python3 scripts/capture.py src-tauri/target/debug/media-toolbox` after building the debug smoke binary. The driver uses the local illustration in tests/fixtures and saves PNGs to test-results/native-images.

## Builds and CI

```sh
# Linux compilation check
pnpm tauri build --no-bundle
# Windows x64
pnpm tauri build --config src-tauri/media.conf.json --target x86_64-pc-windows-msvc --bundles nsis
# Apple Silicon
pnpm tauri build --config src-tauri/media.conf.json --target aarch64-apple-darwin --bundles dmg
```

The app bundles its resources and uses local IPC. Windows packaging includes the offline WebView2 installer. Dependency installation and packaging require network access. Keep runtime assets local and exclude telemetry, remote APIs and CDNs.

The Desktop workflow runs on main pushes, pull requests, weekly schedules and manual dispatch. Scheduled and manual runs include full performance workloads. Each runner uploads a checks artifact with available reports, logs and screenshots even on test failure. CI installs the Windows package and checks the executable architecture. It verifies and mounts the DMG and checks the app architecture. Successful checks publish unsigned installer artifacts. Signing and notarization require separate release credentials.

Use the Actions tab or an authenticated GitHub CLI with Actions read access. Substitute the numeric run ID in these commands.

```sh
gh run list --repo SoloDevAbu/All-in-One-File-and-Media-Toolbox
gh run view RUN_ID --log-failed
gh run download RUN_ID --dir /tmp/toolbox-results
```

## Desktop Drop Zone

On Windows x64 and Apple Silicon, click the panel icon in the header or open **Settings → Desktop integration**. Drag the Drop Zone by its text, pin it above other windows, adjust size and opacity, or press Escape to collapse it. Escape again hides it. Show it again from the main app, the optional tray/menu bar icon or a configured global shortcut.

Drop files or folders to see compatible actions. Choose a suggestion to export copies using your usual output folder, or use **Batch Processing** for custom settings. Archive inspection and in-place renaming open the corresponding studio for review. Star workflow presets in the Preset Library. The panel lists compatible favorites and recent workflows, including multi-step recipes. Presets requiring a separate watermark input need the main workspace. Selecting a favorite before adding files preselects it for review. The tray lists up to 12 favorite presets.

Default actions are per file type. Automatic processing is a separate opt-in for compatible dropped inputs and built-in copy-producing actions only. Browse and saved workflows always require a choice. The panel tracks one submission at a time. Cancel affects its batch only. Use **Queue** for all jobs, retry and recovery. **Output** opens the latest completed output's folder or the configured destination.

Login launch, close/minimize to tray, notifications and global hotkeys start off. Apply changes to register them. Use **Disable all** to free shortcuts. If another application owns a combination, choose a different one. Closing to tray keeps pending jobs alive. Use **Quit Toolbox** after finishing or cancelling work to exit completely. With login enabled the main window stays hidden when a desktop surface is available.

[Compact panel](docs/images/drop-compact.png) · [Image actions](docs/images/drop-actions.png) · [Desktop settings](docs/images/drop-settings.png)

See [release readiness](RELEASE_READINESS.md) for the Phase 8.2 audit and remaining limitations. Press Ctrl+K (⌘K on macOS) to search and Escape to return to your edits. Playback pauses during search. When a job depends on a password or file-specific options, reopen its tool to repeat it. Older saved archive presets never store passwords. Always check encryption before creating a sensitive archive.
