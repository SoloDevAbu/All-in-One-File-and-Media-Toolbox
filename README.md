# All-in-One-File-and-Media-Toolbox

Development scaffold for Windows x64 and Apple Silicon Macs. The only interaction is **Run setup check**. In the desktop app it calls a local Rust command. In browser preview it checks React state. No toolbox features are implemented.

## Local setup

Install Node.js 24, pnpm 11.25.0 (`npm install --global pnpm@11.25.0`), stable Rust with Cargo, rustfmt and Clippy, and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/). Windows needs MSVC C++ build tools and WebView2. On macOS install Xcode command line tools. Run from the repository root.

```sh
pnpm install --frozen-lockfile
cargo fetch --locked --manifest-path src-tauri/Cargo.toml
pnpm exec playwright install chromium
```

Use `pnpm dev` for browser development on port 3000 or `pnpm tauri dev` for desktop development. The latter starts Vite automatically and needs port 3000 free. Edit React in src and Rust in src-tauri. The shadcn/ui Button is local to src/components/ui. Tailwind runs through the Vite plugin.

## Codex Cloud

On the Debian 13 x64 image, run `bash scripts/cloud-install.sh` once and after dependency changes. Run `source scripts/cloud-env.sh` in each new Bash shell. The scripts use workspace-local Rust and Debian libraries under /workspace/.toolbox and preinstalled Chromium. For interactive browser preview run `pnpm dev --host 0.0.0.0`. Use the Cloud HTTP preview for port 3000 when available.

For a headless native check, build the smoke binary as below, then run `bash scripts/cloud-display.sh node scripts/native.mjs`. The wrapper starts Xvfb and D-Bus and mounts WebKit helpers in a temporary read-only overlay. It needs user namespaces, which require running the wrapper outside the restricted command sandbox in Codex. The same wrapper can launch the normal built binary by passing its path.

## Verification

```sh
pnpm test
pnpm build
pnpm test:e2e
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets --all-features -- -D warnings
cargo test --locked --manifest-path src-tauri/Cargo.toml
pnpm tauri build --debug --no-bundle --features native-smoke
pnpm test:native
```

Playwright serves dist on port 4173, rejects external requests, switches Chromium offline, clicks the button, and saves PNGs in test-results. Open the report with `pnpm exec playwright show-report`. Run browser checks before native tests because Playwright clears test-results.

The native check uses a separate debug build with embedded assets. It drives the real webview DOM, checks the Rust reply and exits. The Node runner verifies completion within 30 seconds. It assumes Cargo's default target directory and host architecture. Release builds omit the smoke driver.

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

The Desktop workflow runs on pushes, pull requests and manual dispatch. Each runner uploads a checks artifact with available reports, logs and screenshots even on test failure. Successful packaging adds an unsigned installer artifact. Signing and notarization require separate release credentials.

Use the Actions tab or an authenticated GitHub CLI with Actions read access. Substitute the numeric run ID in these commands.

```sh
gh run list --repo SoloDevAbu/All-in-One-File-and-Media-Toolbox
gh run view RUN_ID --log-failed
gh run download RUN_ID --dir /tmp/toolbox-results
```
