# Development instructions

- Work in the existing checkout. Phase 1 includes file information, checksums and image conversion. Keep other tools inactive until approved.
- Read README.md for platform prerequisites. In Codex Cloud run `source scripts/cloud-env.sh` from the root. Run `bash scripts/cloud-install.sh` first on a fresh machine.
- Use pnpm and Cargo with both lockfiles. Keep app resources local. Avoid telemetry, network APIs, remote fonts and CDN assets. Use scoped Tauri capabilities only as needed.
- Run `pnpm test`, `pnpm build`, then `pnpm test:e2e`. Inspect test-results and playwright-report for UI changes. For interactive development use port 3000.
- Run the README Rust checks and rebuild the native smoke binary before testing the desktop bridge. In Cloud use `bash scripts/cloud-display.sh node scripts/native.mjs` with user namespace support. Keep native-smoke out of release builds.
- Use `gh run list` and `gh run view RUN_ID --log-failed` for CI diagnosis. Verify the run's commit and architecture before reporting results. Never commit generated reports, binaries or credentials.
