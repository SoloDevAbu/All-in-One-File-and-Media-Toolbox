# Desktop dependency review

The review used the resolved Cargo and pnpm manifests. The following licenses permit commercial use subject to their respective conditions.

| Component | License |
| --- | --- |
| Tauri runtime, build crate, JavaScript API and CLI | MIT or Apache-2.0 |
| webview2-com 0.39 and windows-core 0.62 | MIT and MIT or Apache-2.0 respectively. Windows-only WebView2 memory policy. |
| rfd native dialogs | MIT |
| image with JPEG, PNG, WebP, BMP, TIFF and ICO features | MIT or Apache-2.0 |
| fast_image_resize 6.2, resvg and usvg 0.51 | MIT or Apache-2.0 |
| tiny-skia and tiny-skia-path 0.12 | BSD-3-Clause |
| libwebp-sys 0.14.5 and its bundled libwebp | MIT bindings, BSD-3-Clause codec with separate PATENTS grant |
| gamut-avif 2, gamut-core 3, gamut-av1 0.5 and heifer 1.7 (AVIF container metadata only) | MIT or Apache-2.0 |
| tiff 0.11 | MIT |
| walkdir 2 | Unlicense or MIT |
| png 0.18 (also a direct test fixture dependency) | MIT or Apache-2.0 |
| RustCrypto md-5, sha1, sha2 | MIT or Apache-2.0 |
| serde, serde_json, anyhow, tempfile, base64 | MIT or Apache-2.0 |
| TanStack Virtual (React and core), imagesize, sysinfo | MIT |
| psutil (benchmark runner only) | BSD-3-Clause |
| same-file | Unlicense or MIT |
| React, React DOM, Radix Slot, clsx, tailwind-merge | MIT |
| class-variance-authority | Apache-2.0 |
| Lucide React | ISC with inherited Feather MIT notices |
| Inter via Fontsource | SIL Open Font License 1.1 |
| Vite, React plugin, Tailwind and Vite plugin, Vitest, Testing Library, jsdom, type definitions | MIT |
| TypeScript and Playwright | Apache-2.0 |

The shadcn/ui button is maintained as local source under the upstream MIT terms. The Rust graph includes Unicode-3.0, ISC, BSD, Zlib, LLVM-exception and file-level MPL-2.0 components. MPL packages include cssparser, cssparser-macros, dtoa-short, option-ext and selectors. No changes were made to their sources. For distribution, preserve copyright and attribution notices and applicable license texts, and provide the corresponding MPL source availability information for shipped components. Dual-licensed crates offering LGPL also offer MIT or Apache choices. No standalone GPL processing engine is included.

The Windows package contains Microsoft's offline WebView2 runtime redistributable under Microsoft's terms. macOS supplies WebKit. Review platform redistribution terms, notices and signing as part of public release preparation. The dependency inventory is separate from a complete redistribution notice bundle.

Repeat the inventory after dependency updates with `pnpm licenses list --prod --json` and `cargo metadata --manifest-path src-tauri/Cargo.toml --locked --format-version 1`. Use the pinned lockfiles to identify versions and the published package license files to check obligations.

## Image distribution decisions

The existing image-rs codecs cover most formats. fast_image_resize adds SIMD dispatch for RGBA without an extra worker pool. The libwebp C encoder supplies lossy WebP through a small FFI wrapper. resvg is built without default text, font and raster image loaders. AVIF encoding uses gamut-avif. To accommodate the PDF engine without bundling two AV1 decoders, the still-image decoder shares dav1d with FFmpeg. Header, animation, primary item and metadata checks remain in heifer. The Rust loader uses libloading 0.8.9 (ISC) to open the local adapter. HEVC features are off. Patent rights for HEVC and platform codec availability need review before enabling HEIC.

This build avoids shipping a separate libvips installation and its LGPL distribution requirements. Additional JPEG, PNG and AV1 encoders (mozjpeg, oxipng and ravif) would duplicate functionality and add build or runtime costs. These are dependency and packaging tradeoffs. The benchmarks measure the selected pipeline, without a head-to-head comparison of all alternatives.

Before redistribution, include the applicable MIT copyright and permission notices, BSD conditions and disclaimers, and any required Apache license, modification and NOTICE material. For libwebp preserve the vendor COPYING and PATENTS files and check third-party notices in the locked source. The codec license and patent grants have separate terms. Review regional codec patent requirements and generate a complete platform-specific notice bundle before public release.

scripts/build-avif.sh verifies [libavif 1.4.2](https://github.com/AOMediaCodec/libavif/tree/v1.4.2) by SHA-256 and builds the read path with the dav1d backend. It uses the bundled libyuv scaling sources, without a second copy of the AV1 codec. Retain libavif-license.txt (BSD-2-Clause and third-party notices, including libyuv terms) and the dav1d notices. The adapter exposes only an RGBA decode function. The installed-app check verifies alpha and color without a system codec search.

## Offline media distribution

FFmpeg and FFprobe share one runtime for decoding, encoding, muxing, filtering, GIF palettes and playback proxies. Adding Symphonia or a second GIF engine would duplicate decoding, timestamp and error handling. The app uses no separately installed player. The developer build downloads the [FFmpeg n8.1.4 source archive](https://codeload.github.com/FFmpeg/FFmpeg/tar.gz/refs/tags/n8.1.4) and validates SHA-256 against scripts/build-media.sh. That script lists enabled codecs, muxers, filters and protocols. Network protocols, automatic library discovery, GPL, nonfree and version-3-only options are excluded. The packager checks the configuration and selected encoders and records the runtime version in BUILD.txt.

| Component | Terms and use |
| --- | --- |
| FFmpeg 8.1.4 | LGPL 2.1 or later in this configuration, dynamically linked programs and libraries. No libx264 or libx265. |
| LAME | LGPL, MP3 encoding. Retain source, copyright, license, modification and relinking rights. |
| libvpx and dav1d | BSD-style terms, VP8/9 encoding and AV1 decoding. Preserve notices, disclaimers and applicable patent grants. |
| libopus and zlib | BSD-style Opus license with separate patent grants, zlib license for compression support. |
| font8x8 0.3.1, fs2 0.4.3 and http-range 0.1.6 | MIT, MIT or Apache-2.0, and MIT respectively. Bitmap text, free-space monitoring and local asset range support. |
| VideoToolbox and Media Foundation | OS components used through platform APIs. Availability and hardware support vary. |

On Apple Silicon, scripts/mac-codecs.sh verifies the [libvpx 1.16.0 source](https://codeload.github.com/webmproject/libvpx/tar.gz/refs/tags/v1.16.0) and includes its LICENSE and PATENTS. Its 8-bit realtime encoders match the app’s YUV420p exports. FFmpeg supplies VP8 and VP9 decoding. On the same target, the script builds [LAME 3.100](https://deb.debian.org/debian/pool/main/l/lame/lame_3.100.orig.tar.gz) without its standalone frontend and redundant MP3 decoder, plus [Opus 1.6.1](https://codeload.github.com/xiph/opus/tar.gz/refs/tags/v1.6.1). FFmpeg retains MP3 and Opus decoding. The runtime includes upstream license texts and the Opus patent reference.

The FFmpeg configure flags for static archives describe an intermediate build step. scripts/apple-media.mk links those archives and the encoder archives for libvpx, LAME and Opus into libtoolbox-media.dylib and links both command-line programs dynamically to that library. Retain the makefile with the corresponding sources and build flags so recipients can rebuild and replace it.

The runtime includes FFmpeg's LGPL text and the CI package copies the notices under docs/media-notices. The codec attribution files there are from Debian copyright inventories, including packaging notes and references to system license directories. The Rust notices come from the locked crates. Before commercial release, reconcile them with each actual Homebrew and MSYS2 package, including any compiler support libraries. Publish the complete corresponding source of the exact LGPL binaries, patches, configuration and build scripts alongside the binaries, and permit replacement, relinking and reverse engineering for debugging modifications. Preserve the source and notices beyond artifact expiry. Review [FFmpeg's legal checklist](https://ffmpeg.org/legal.html). Package manager versions can change on cache rebuilds.

Open-source licenses alone do not settle patent obligations. Obtain distribution advice for the intended jurisdictions, especially for AVC, HEVC, MPEG-4 Visual, MPEG-2 and AAC. Use of a platform encoder does not establish a patent license for the product. No patent clearance, code signing or notarization is claimed for these engineering builds.

## PDF runtime and redistribution

| Component | Distribution and purpose |
| --- | --- |
| PDFium 159.0.8149.0 | BSD-style Chromium/PDFium terms plus component notices. Native page import, text, rendering, inspection and verification. |
| pdfium-render 0.9.7 | MIT or Apache-2.0. Runtime binding, thread-safe calls, image 0.25 integration, PDFium 8125 API level. |
| lopdf 0.48.0 | MIT. Native object editing, compression and password protection via RustCrypto. Default features disabled. |
| getrandom 0.3.4, zeroize 1.9.2 | MIT or Apache-2.0. System randomness for encryption keys and preview tokens, clearing owned secret buffers. |

scripts/pdf-runtime.py verifies the exact SHA-256 of each pypdfium2 5.15.2 wheel before extracting the native library, version data and supplied licenses. The wheels target Windows AMD64 and Linux x86-64. On macOS the app uses the system PDFKit and Core Graphics frameworks through a small Objective-C bridge built with the cc crate (MIT or Apache-2.0). No Apple framework binaries are redistributed. No Python package runs in the shipped app. Keep the PDFium build notices and their included third-party terms, including font, Unicode and image libraries, with the distribution. The wheels report empty feature flags and omit V8 and XFA. The build also copies docs/pdf-notices. Review the full locked transitive inventory per target, applicable font rights and encryption export obligations before commercial release. Recheck version, platform requirements, security fixes, ABI and notices together when updating pins.

On Apple Silicon, lopdf assembles pages and PDFKit and Core Graphics provide text and rendering. PDFium handles both operations elsewhere. lopdf adds object-level transformations and encryption without another external program. QPDF would duplicate manipulation and require another packaged native dependency. pdf-extract would duplicate text extraction. Existing image encoders handle PNG, JPEG and WebP. Windows bundles PDFium for independent offline use.

## Phase 4.2 document runtime

The separate [worker lockfile](document-worker/Cargo.lock) pins the code shipped with the desktop app. See [document processing and redistribution](docs/documents.md#dependencies-and-redistribution) for the selection rationale, direct licenses, MPL-2.0 source obligations and the optional LibreOffice installation. Keep `document-NOTICES.txt` beside the worker. LibreOffice and the test readers are excluded from the base installer.

Independent validation uses python-docx, python-pptx, openpyxl and msoffcrypto-tool (MIT) and pypdf (BSD-3-Clause). These run on generated test files during development or CI. The installed application requires neither Python nor these packages.
## Phase 5

| Locked component | Use | License |
| --- | --- | --- |
| zip 9.10.0 | ZIP64, Deflate, AES, Office raw part copying | MIT |
| tar 0.4.47, flate2 1.1.11, crc32fast 1.5.6 | TAR records, GZIP and PNG checksums | MIT or Apache-2.0 |
| sevenz-rust2 0.28.0, lzma-rust2 0.26.1 | 7z, LZMA2 and AES | Apache-2.0 |
| regex-lite 0.1.9, time 0.3.55 | Bounded rename patterns and UTC formatting | MIT or Apache-2.0 |
| unicode-normalization 0.1.26 | NFC collision keys | MIT or Apache-2.0 plus Unicode-3.0 |
| kamadak-exif 0.6.2, mutate_once 0.1.2 | EXIF inspection | BSD-2-Clause |
| roxmltree 0.21.3 | Bounded XMP and Office properties | MIT or Apache-2.0 |

These licenses permit commercial use with their respective notice and attribution conditions. Keep the bundled `file-NOTICES.txt` and `document-NOTICES.txt` generated during runtime preparation. They include locked additions and their attribution texts with identical licenses referenced by index. ZIP, TAR and 7z run in the document worker. ZIP and GZIP share its existing zlib-rs backend. Review the inventory when changing the lock, native bindings, codecs or distribution region, including encryption export rules. No additional sidecar is shipped. Using Rust archive readers with limited features avoids a second native distribution of libarchive. The bounded EXIF reader and existing PDF, document and media adapters avoid an ExifTool interpreter and associated startup and packaging costs. The trade-off is the [explicit format and field subset](docs/file-tools.md).

## Phase 6 offline vision

The [build recipe](scripts/build-vision.py) verifies SHA-256 before extraction and creates VISION-NOTICES.txt alongside the required engines. Include that file in every distribution. The application does not bundle Python, PyTorch or a model downloader.

| Component | Origin and terms | Distribution considerations |
| --- | --- | --- |
| Tesseract 5.5.2 | [Apache-2.0](https://github.com/tesseract-ocr/tesseract/blob/5.5.2/LICENSE) | Static worker, LSTM recognition. No training tools, curl, libarchive or display. |
| Leptonica 1.86.0 | [BSD-style license](https://github.com/DanBloomberg/leptonica/blob/1.86.0/leptonica-license.txt) | Preserve copyright, terms and disclaimer. External image codecs disabled. |
| English data | [fast](https://github.com/tesseract-ocr/tessdata_fast/blob/main/LICENSE) and optional [best](https://github.com/tesseract-ocr/tessdata_best/blob/main/LICENSE), each Apache-2.0 | Independent language data licenses. English LSTM files distributed unchanged. |
| Microsoft ONNX Runtime | [1.23.2 CPU binaries](https://github.com/microsoft/onnxruntime/releases/tag/v1.23.2), MIT plus ThirdPartyNotices.txt | Ship one architecture's shared library and both notices. Single-thread CPU execution. No accelerator providers required. |
| Foreground weights | [U²-Net](https://github.com/xuebinqin/U-2-Net) by Qin et al., Apache-2.0 project. [rembg](https://github.com/danielgatis/rembg) MIT, [ONNX conversions](https://github.com/danielgatis/rembg/releases/tag/v0.0.0) | Keep both notices. Standard u2netp and optional u2net are pinned separately. |

The library and English dataset licenses permit commercial redistribution with attribution and the applicable notices. The [U²-Net owner confirms the project license covers the released weights](https://github.com/xuebinqin/U-2-Net/issues/208#issuecomment-847883906) and [identifies DUTS as the training dataset for both variants](https://github.com/xuebinqin/U-2-Net/issues/208#issuecomment-848093240). The ONNX files come from rembg. Keep upstream Apache-2.0 and rembg MIT notices, including attribution and identification of the conversion. No training images are bundled. The model author explicitly directs users to review dataset terms independently. The dataset site denied access from the development environment, so that review remains open before commercial release. A permissive inference-runtime license alone grants no rights to a model. Do not substitute unreviewed packs. The synthetic test card, vase, noise and silhouette are generated from project sources. Font rasterization in tests uses local fonts, with no bundled test font.

The Windows worker and ONNX Runtime import the Visual C++ 14 release runtime. CMake's InstallRequiredSystemLibraries selects app-local x64 CRT files from the Visual Studio 2022 VC143 redistributable directory. These Microsoft binaries are proprietary. Distribution is subject to the applicable Visual Studio license and [REDIST list](https://learn.microsoft.com/en-us/visualstudio/releases/2022/redistribution). Confirm distribution entitlement and service these local copies with each security update. Do not ship debug CRT files or copy from Windows system directories.

### Phase 7

No additional runtime library, executable, model or package manager dependency. IndexedDB is provided by the existing system WebView. The implementation uses the current Rust standard library for file locks and existing serde, tempfile, getrandom, fs2, walkdir, Tauri and React dependencies. Desktop preset export uses the existing native file dialog and no-replace persistence.

## Phase 8.1 desktop integrations

Windows and macOS use Tauri's tray-icon 0.27.0, tauri-plugin-single-instance 2.5.5, tauri-plugin-global-shortcut 2.4.1 with global-hotkey 0.8.0, and tauri-plugin-autostart 2.7.0 (MIT or Apache-2.0). auto-launch 0.6.1 is MIT. Preserve their license and copyright notices under the selected terms. AppKit and Win32 supply window opacity. No external runtime, service, API or additional frontend dependency is needed. The lockfile includes the single-instance plugin's Linux D-Bus graph. RustSec marks zvariant, zvariant_derive and zbus_names unmaintained. Neither distribution target pulls these packages into its build. Recheck advisories and the target trees when updating the plugins.

## Phase 8.2 redistribution review

No dependency change. The locked desktop build now includes Inter's OFL text, production frontend package notices and the six desktop integration crate notices in `file-NOTICES.txt`. Run `python3 scripts/file-notices.py` after the frozen install. This supplements the codec, PDF, document and vision notices. It is not a comprehensive legal clearance of all transitive libraries.

- Both bundled media programs must enumerate only file and pipe in addition to passing configuration checks. See [FFmpeg legal checklist](https://ffmpeg.org/legal.html) and [pinned source](https://github.com/FFmpeg/FFmpeg/tree/n8.1.4). Preserve exact corresponding source, build flags, changes, relinking and redistribution rights for the actual linked libraries. Check patent exposure by distribution territory, including OS codecs.
- Rechecked the upstream [weight statement](https://github.com/xuebinqin/U-2-Net/issues/208#issuecomment-847883906) and [training provenance](https://github.com/xuebinqin/U-2-Net/issues/208#issuecomment-848093240). The standard ONNX conversion and [English data](https://github.com/tesseract-ocr/tessdata_fast) match the SHA-256 pins in scripts/build-vision.py. Keep the Apache-2.0 dataset/model notices and rembg attribution. Resolve the separate [DUTS](https://saliencydetection.net/duts/) terms before distribution. The dataset site and Microsoft REDIST page returned HTTP 403 here. Confirm VC143 distribution entitlement and the offline WebView2 agreement against the actual shipping binaries.
- Retain [ORT 1.23.2](https://github.com/microsoft/onnxruntime/tree/v1.23.2) MIT and third-party notices. A [reduced build](https://onnxruntime.ai/docs/build/custom.html) must support both the bundled and optional graphs, data types and operator versions. Recheck real masks, cancellation, RAM and performance for each target before adopting it. No runtime substitution in this phase.

## Phase 8.3 distribution inventory

- [Official updater 2.14.1](https://crates.io/crates/tauri-plugin-updater/2.14.1) and reqwest 0.13.5 use MIT or Apache-2.0. minisign-verify 0.3.2 is MIT. Use native TLS and the installed OS trust store. scripts/file-notices.py ships the locked updater, verification, transport and platform binding notices alongside existing frontend notices. Never bundle an updater signing secret.
- Read candidate/sbom.cdx.json (both Cargo locks including build/test and other targets, production JS and runtime file hashes), cargo-notices.txt (indexed Cargo texts), worker notices, file-NOTICES, VISION-NOTICES, media-packages and BUILD.txt with the mounted/installed component inventory. Reconcile missing texts, license choices, fonts, Apple frameworks and platform binaries against the actual signed product before sale. The Linux inventory flagged 50 Cargo packages without a recognized top-level text. This superset does not identify 50 shipped violations.
- Rechecked the two upstream U²-Net comments above. Keep the separate DUTS clearance open. The dataset, Microsoft VC143 REDIST and [WebView2](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) sites returned HTTP 403 through the Cloud proxy. Obtain applicable terms, entitlement and distribution approval for the exact redistributables including offline setup. Verify signatures and preserve version-specific notices. An installed SDK or runtime does not prove permission.
- Match [FFmpeg's checklist](https://ffmpeg.org/legal.html) to the exact configuration and codec libraries. Retain attribution, copyright, LGPL text, replacement rights and corresponding source. Verify patent obligations by country and codec, including AAC, H.264 and HEVC even with system acceleration. See [relinking](docs/RELINKING.md) for the five digest-pinned upstream archives and outstanding distribution-specific sources. Verify separately all native package revisions, build options and applicable notices. No commercial clearance is inferred.

## Phase 8.4 target review

Run `python scripts/redistribution.py x86_64-pc-windows-msvc` or `python scripts/redistribution.py aarch64-apple-darwin` immediately before packaging for that target. Each overwrites the staged cargo-NOTICES.txt. The signing lane regenerates it. Compare the broad SBOM with candidate/target.cdx.json, installed.json, staged notices and the installer fingerprint. The latter SBOM covers the union of both locked normal Cargo trees excluding proc macros, production pnpm dependencies and individual installed files. A resolved dependency can be dead-stripped. Build macros can generate shipped code. Neither tree alone proves linkage. OS frameworks, test tools and optional user models are distinct from embedded resources.

| Target | Registry crates | Without recognized top-level text in original scan | Native boundary |
|---|---:|---:|---|
| Windows x64 | 338 | 13 | Windows bindings, bundled PDFium, offline Evergreen, app-local VC143, MSYS2 DLLs |
| macOS ARM64 | 331 | 26 | objc2, Apple WebKit and PDFKit on system, combined shared media library and Homebrew dav1d |

Of 50 broad findings, 11 overlap, 28 are in at least one target closure and 22 are outside both. The 11 shared cases are alloc-stdlib, eight gamut crates, libwebp-sys and selectors 0.36.1. See [revision map](docs/cargo-notices/index.json). For each pinned crate verify .cargo_vcs_info.json against the map. Use the package repository at that revision and the following paths.

* [Dropbox LICENSE](https://github.com/dropbox/rust-alloc-no-stdlib/blob/ae42d22078b98549e987d2f03d12df7b984fde47/LICENSE), [gamut LICENSE-MIT](https://github.com/justin13888/gamut/blob/9eeac9c72d6f077b7bb3e23f0e9c0def2f4ec323/LICENSE-MIT) and [WebView2 Rust bindings LICENSE](https://github.com/wravery/webview2-rs/blob/edc2caf886175ccaebe86078c9cfe1ae2a187328/LICENSE) supply upstream texts. The latter covers two bindings only.
* All 15 Apple cases use the identical [objc2 LICENSE.md](https://github.com/madsmtm/objc2/blob/d7d2fa23ceaa5e6096c923b081040e5d81b3b9df/LICENSE.md) across five revisions. Preserve its SDK caveat. For these and libwebp-sys, include author metadata and [MIT terms](https://github.com/spdx/license-list-data/blob/main/text/MIT.txt) with attribution indexed separately. Verify original copyright holders and Apple SDK terms externally. Preserve vendor/COPYING and PATENTS from the libwebp-sys crate independently.
* Include MPL 2.0 for selectors from Debian common-licenses, unmodified source URLs and Cargo checksums. Mirror all shipped MPL sources with durable access. Preserve all original notices. An indexed license expression or generic text cannot resolve missing ownership evidence. Keep the [shadcn adaptation](https://github.com/shadcn-ui/ui/blob/main/LICENSE.md), Inter OFL and Lucide/Feather notices. Confirm ownership of project logos and icons before sale.

### Runtime decisions

* [Author statement](https://github.com/xuebinqin/U-2-Net/issues/208#issuecomment-847883906) covers released weights under the repository license. [Both models used DUTS](https://github.com/xuebinqin/U-2-Net/issues/208#issuecomment-848093240). The dataset site denied access here. Do not treat weight licensing, rembg conversion, ORT's MIT license or user import as permission from the dataset owners. Keep both models under review. A documented permissive training corpus and reproducible training would require new quality, edge detail, latency, memory and size evidence. Simple color keying loses general foreground extraction. No equivalent cleared drop-in was established.
* Both pinned graphs use ONNX opset 11 with float initializers and Add, Cast, Concat, Constant, Conv, Gather, MaxPool, Relu, Resize, Shape, Sigmoid, Slice and Unsqueeze. A [custom ORT build](https://github.com/microsoft/onnxruntime/blob/v1.23.2/docs/Reduced_Operator_Kernel_build.md) must also cover optimized kernels, shapes and integer operations. No type stripping or custom runtime adopted without both target benchmarks, security servicing and bit/quality comparisons. Keep English fast and optional best data independent of segmentation.
* [Microsoft distribution guidance](https://github.com/MicrosoftDocs/edge-developer/blob/main/microsoft-edge/webview2/concepts/distribution.md) explicitly describes including the Evergreen Standalone Installer for offline clients. Confirm the accepted binary agreement separately. A bootstrapper saves about 295 MB at the cost of offline installation. A fixed runtime adds update responsibility. The [VC143 REDIST list](https://learn.microsoft.com/en-us/visualstudio/releases/2022/redistribution) was inaccessible here. Verify entitlement under the actual build license. Static linking the worker alone cannot remove the prebuilt ORT DLL's CRT imports. Check version and Microsoft signature evidence in installed.json.
* [FFmpeg checklist](https://github.com/FFmpeg/web/blob/master/src/legal) requires attention to actual distribution. MSYS2 packages must match DLLs, including LAME and any mpg123, winpthreads, GCC support, zlib, Opus, dav1d and VPX dependencies. Preserve applicable LGPL terms for mpg123, MinGW component notices and compiler runtime exceptions. Never infer a package license from a filename. A bespoke Windows LAME build without decoding could avoid mpg123 only after import-table, export quality, timing and size comparison. Replacing FFmpeg with OS codecs loses format coverage. No codec change or patent clearance.
* Cargo audit still warns on zbus_names 4.3.5, zvariant 5.15.1 and zvariant_derive 5.15.1. The plugin's Linux backend uses zbus 5. The maintained 6.x API requires upstream migration. Replacing single-instance with an ad hoc lock would lose activation semantics. The GTK-only yanked field-offset was upgraded to 0.3.8. Duplicates include platform binding generations, phf, getrandom and smallvec. Keep incompatible major/minor constraints separate. No blanket update or advisory exception.

Platform SBOM generation uses the production custom-protocol feature, normalized legacy Cargo dual-license expressions, the pnpm lock integrity and exact registry archive URLs. Windows and Apple use system fonts per vite.config.ts. Inter, React type packages and csstype remain in the broad inventory only. The unmodified MPL sources selected here are cssparser 0.36.0, dtoa-short 0.3.5, option-ext 0.2.0 and selectors 0.36.1. See [reviewed input pins](scripts/platform-sources.json) and [kit validation](docs/RELINKING.md#private-package-inputs). For cross-target inspection use `--output` with a scratch path to avoid replacing staged notices.

### Alternative foreground models

The [rembg release inventory](https://github.com/danielgatis/rembg/releases/tag/v0.0.0) lists 4,574,861 bytes for u2netp.onnx, 175,997,641 for optional u2net.onnx and 178,648,008 for isnet-general-use.onnx. These are uncompressed files. IS-Net would add about 174 MB before installer compression. [DIS5K terms](https://github.com/xuebinqin/DIS/blob/main/DIS5K-Dataset-Terms-of-Use.pdf) limit direct dataset use to non-commercial research or education. Obtain separate evidence for any converted weights and training lineage. [BiRefNet](https://github.com/ZhengPeng7/BiRefNet#commercial-use-of-the-released-weights) expressly permits commercial use of its released weights under MIT, with the author's own legal interpretation and disclaimer. The training tables include DUTS for some tasks. Reported 1024-pixel GPU benchmarks (15.3 FPS, 3.5 GB for BiRefNet on RTX 5090) cannot predict CPU latency, quality on our edge fixture, or ONNX package size. Neither is a validated equivalent. No new model or training data is included.

The latest published [single-instance 2.5.5 manifest](https://crates.io/crates/tauri-plugin-single-instance/2.5.5) requires zbus ^5.9 on Linux. Both reviewed production Cargo graphs have license expressions for every registry dependency. Neither includes standalone GPL nor LGPL crates. This finding excludes native codecs. The target SBOM associates installed hashes with the component inventory, package-specific source digests where reviewed, PDFium version metadata on Windows and separate model identities. Check the pins again whenever an engine recipe changes.
