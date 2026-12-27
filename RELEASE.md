# Release preparation

**Verification only. Nothing in this repository publishes.** Read [readiness](RELEASE_READINESS.md), [licensing](DEPENDENCIES.md), [distribution](DISTRIBUTION.md) and [updates](UPDATES.md) first.

## Version and identity

0.2.0 is an internal upgrade target from 0.1.0, not a public release. Edit package.json, run `python scripts/release.py sync` with the locked dependencies available and inspect Cargo.toml, Cargo.lock and tauri.conf.json. Run `python scripts/release.py check` and `python scripts/test-release.py`. Use increasing numeric stable SemVer, each field at most 65535. Keep File and Media Toolbox, com.solodevabu.toolbox, SoloDevAbu, the executable, current-user NSIS path and profile origins stable. Reconcile publisher with certificate identity before signing.

## Verification lane

1. Require review and main-only deployment rules for the GitHub environment `release-candidate`. Set **no secrets**. Review workflow changes and pin trusted tooling before any private signing. Dispatch Release candidate verification on reviewed main with its exact version. No dispatch from a feature branch.
2. It generates changes from the pinned predecessor and calls Desktop once with full tests plus independent npm and Cargo audits. Ordinary CI uses the same optimized production packaging. Only the separate debug test app has native-smoke. Verify commit, runner architecture, independent platform results, performance gates, installer fingerprints after upload/download and the final assessment. Look at failed steps even if artifacts exist.
3. Each runner signs the raw NSIS or tarred app with an ephemeral key and verifies exact bytes and signed version via the Tauri plugin. Temporary keys are discarded. Candidate reports include hashes, test manifest, SBOM, licenses and lifecycle results. The manual run also collects [source inputs](docs/RELINKING.md). Test signatures confer no production trust. All public artifacts are development evidence.
4. scripts/previous-installers.json pins the prior tested PR #14 artifacts by repository, commit, version, artifact ID and archive SHA-256. Replace these pins together under review before retention expires. Ordinary CI warns on unavailable predecessors. A manual candidate requires them. Never substitute a current installer. Use disposable hosts. NSIS verifies one uninstall entry and exercises silent upgrade, removal and reinstallation. Mac tests the updater on an isolated prior app against a mounted DMG. Profile sentinels are filesystem tests. Also test real prior WebView data, valid optional packs, interrupted installation, reboot and offline startup on clean physical systems before approval.

## Private operator rehearsal

Only after external approvals, use clean, disposable target-native workspaces outside public automation. Follow desktop.yml through locked runtime builds, media provenance, PDF, vision, document and license preparation and validation. Do not reuse public binary caches or any smoke output. Isolate signing from unreviewed scripts. Provision [public configuration](UPDATES.md) and separate per-platform updater keys. Use an external secret manager for the encrypted key file and signing password. Never print them or store them in git, command arguments, logs or artifacts.

- Set TOOLBOX_SIGN_CANDIDATE to the exact version, TOOLBOX_PRIVATE_OUTPUT to a new private directory outside git, TOOLBOX_CHANGELOG to a reviewed plain text file and TAURI_SIGNING_PRIVATE_KEY_PATH and TAURI_SIGNING_PRIVATE_KEY_PASSWORD via a protected environment.
- Windows x64 needs an authorized signing identity in the certificate store, SDK signtool, WINDOWS_CERT_SHA1 (certificate locator only) and WINDOWS_TIMESTAMP_URL (HTTPS RFC3161). Tauri uses SHA-256. Verify the app and NSIS with Authenticode and inspect publisher, timestamp and chain.
- Apple Silicon needs Xcode, an Apple Developer ID Application certificate with private key, APPLE_SIGNING_IDENTITY including team ID and a NOTARY_PROFILE in the local keychain. Sign nested code before compiling vision pins. Require the team, hardened runtime, accepted notarization, stapling and Gatekeeper check. Build and notarize the final DMG separately.
- Run `python scripts/sign-candidate.py` locally. It fails on missing inputs, unsupported hosts or failed verification and never uploads. Keep output quarantined. Recreate inventory, source kit and hashes for those exact bytes, validate the signed installer and updater in a private staging environment and repeat the complete test matrix. Never promote CI artifacts or infer release clearance from a successful command.

## Recovery

Stop offering the affected version, revoke outstanding grants and retain verified packages and profiles. Investigate installation logs before retry. For shipped defects rebuild the last known-good source at a higher version and revalidate. Never disable signature or downgrade checks. Roll back infrastructure by reverting this feature branch before rollout. Preserve local data and any recovery journals. Consult [updates](UPDATES.md) for key loss.
