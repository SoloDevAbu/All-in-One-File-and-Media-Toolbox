# Phase 1 dependency review

The review used the resolved Cargo and pnpm manifests. The following licenses permit commercial use subject to their respective conditions.

| Component | License |
| --- | --- |
| Tauri runtime, build crate, JavaScript API and CLI | MIT or Apache-2.0 |
| rfd native dialogs | MIT |
| image with JPEG, PNG and WebP features | MIT or Apache-2.0 |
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
