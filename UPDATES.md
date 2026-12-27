# Optional software updates

Settings → Software updates shows the installed version and provider. Without configuration the feature is inactive. Automatic checking is opt-in, once after launch with a 15 second delay. Remind me later defers it for 24 hours. A manual check still works. No polling, telemetry, automatic install or dependency on a server for file operations.

## Trust boundary

Only Windows x64 and macOS ARM64 builds support provisioning. Compile with TOOLBOX_UPDATE_BASE (HTTPS service directory with trailing slash), TOOLBOX_DOWNLOAD_ORIGIN (HTTPS storage origin ending in /) and TOOLBOX_UPDATE_PUBLIC_KEY (base64 public file contents from Tauri CLI). Never include user info, query, tokens or private keys. Use distinct keypairs per product and target since a Tauri signature binds **bytes and version**, not platform, notes or purchase. Keep private keys offline with encrypted independent backups. Plan rotation via a higher-version bridge signed by the existing key. On key loss or compromise suspend updates and require a separately authenticated platform-signed installer.

Only the main WebView can request status, check or install. The Rust adapter stores the latest offer in memory. It uses OS TLS, rejects redirects, validates [responses](DISTRIBUTION.md), renders notes as text and accepts only newer stable versions. HTTPS authenticates advisory metadata. Receipt of a manifest alone never authorizes code execution. Rust checks length, SHA-256 and the [official updater](https://v2.tauri.app/plugin/updater/) signature including signed app version. The JS plugin commands are unavailable. Do not sign unrelated files with these keys.

## Installation and recovery

Save edits first. Install and restart requires confirmation. Jobs, paused work or unsaved history can block the action. Jobs may start while bytes download, invalidating that attempt even if they finish. The scheduler excludes new jobs across the final handoff. The installer takes over restart on Windows. Apple replaces the application and restarts. Do not run from a read-only DMG.

Download data (up to 400 MiB plus verification overhead) stays in memory until verification. On interruption, invalid pass, bad digest or failed signature, the installed app is untouched. Retry from the beginning with a fresh grant. After OS installer handoff, power loss and disk errors may require repair. Check the installed version and free space, back up the profile, reinstall a verified same or newer build and review interrupted work before resuming. Never erase the profile to repair the application. No guarantee of Windows installer rollback.

Run `cargo test --locked --manifest-path src-tauri/Cargo.toml upgrades` with frozen pnpm dependencies. Loopback HTTP is test-only. The fixture exercises local authorization, expiry, truncation, retries and real temporary signatures. Linux installs a disposable executable. Target-specific candidate tests are described in [RELEASE.md](RELEASE.md).
