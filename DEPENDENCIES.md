# Desktop dependency review

The review used the resolved Cargo and pnpm manifests. The following licenses permit commercial use subject to their respective conditions.

| Component | License |
| --- | --- |
| Tauri runtime, build crate, JavaScript API and CLI | MIT or Apache-2.0 |
| rfd native dialogs | MIT |
| image with JPEG, PNG, WebP, BMP, TIFF and ICO features | MIT or Apache-2.0 |
| fast_image_resize 6.2, resvg and usvg 0.51 | MIT or Apache-2.0 |
| tiny-skia and tiny-skia-path 0.12 | BSD-3-Clause |
| libwebp-sys 0.14.5 and its bundled libwebp | MIT bindings, BSD-3-Clause codec with separate PATENTS grant |
| gamut-avif 2, gamut-core 3, gamut-av1 0.5 and heifer 1.7 (AVIF only) | MIT or Apache-2.0 |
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

The existing image-rs codecs cover most formats. fast_image_resize adds SIMD dispatch for RGBA without an extra worker pool. The libwebp C encoder supplies lossy WebP through a small FFI wrapper. resvg is built without default text, font and raster image loaders. The AVIF pair uses Rust codecs with explicit thread limits, avoiding extra system libraries and assembler prerequisites. HEVC features are off. Patent rights for HEVC and platform codec availability need review before enabling HEIC.

This build avoids shipping a separate libvips installation and its LGPL distribution requirements. Additional JPEG, PNG and AV1 encoders (mozjpeg, oxipng and ravif) would duplicate functionality and add build or runtime costs. These are dependency and packaging tradeoffs. The benchmarks measure the selected pipeline, without a head-to-head comparison of all alternatives.

Before redistribution, include the applicable MIT copyright and permission notices, BSD conditions and disclaimers, and any required Apache license, modification and NOTICE material. For libwebp preserve the vendor COPYING and PATENTS files and check third-party notices in the locked source. The codec license and patent grants have separate terms. Review regional codec patent requirements and generate a complete platform-specific notice bundle before public release.
