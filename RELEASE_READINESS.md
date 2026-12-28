# Phase 8.4 commercial readiness

**NO-GO for sales.** Based on merged PR #15 (34f7692). No distribution, billing, budget or signing authorization. Retain the previous assessments below as historical evidence only.

### A. Resolved technical and security issues

* [RustSec](https://rustsec.org/advisories/RUSTSEC-2026-0724.html) now lists a 5.x backport. zbus and macros 5.19.0 → 5.19.1 resolve the Linux D-Bus malformed-header denial of service. GTK field-offset 0.3.6 → 0.3.8 removes a yank. cargo-audit 0.23.0 with RustSec revision 9cf119a found zero vulnerabilities across the 587-entry desktop and 132-entry worker scans. Three unmaintained Linux-only warnings remain. pnpm full and production audits found zero. No suppression. Recheck both registries before each release.
* Disabled update providers no longer register the native updater plugin or allocate its session. Keep the status command, configured path and temporary-key tests. Avoid redundant tray menu construction, counting every history row for existence, and cloning checkpoint recipes and paths. No change to journal sync or recovery semantics.
* Linux validation includes 35 frontend tests, production frontend build, 14 Playwright tests plus three full-history cases, real-file Rust and signature tests, large and optional vision tiers, independent Office interoperability, release checks and both target notice generations. See the Phase 8.4 PR for commit-specific tests, measured results and any unavailable checks.
* GitHub reported the pinned predecessor artifact IDs, SHA-256 digests and source commit for both platforms. Cloud storage denied direct archive downloads. [Windows run 12441bf](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/52315558489/job/161796816906) verified the ZIP, installed 0.1.0 (installer SHA-256 `30129a836508f6f50d30307a60553afbdc9e42169c8abf49d332d544c4eb357e`), upgraded to 0.2.0, checked five profile markers, uninstalled and reinstalled. Temporary signatures and Microsoft checks passed. macOS 26 had no runner in this attempt. [Rebuild path](RELEASE.md) pins the original source tree after expiry, rejects drift and records provenance. Rehearse on both isolated hosts before relying on the fallback.

### B. Verified redistribution materials

[Target review](DEPENDENCIES.md#phase-84-target-review) maps 28 relevant missing top-level Cargo texts to versioned evidence and standard license material. Both target inventories generated on Linux. Distinguish authorship review from text coverage. Users can read packaged notices offline in Settings → Third-party licenses. Both SBOM formats passed CycloneDX 1.5 schema checks on local fixtures. The [kit](docs/RELINKING.md) collects four locked MPL sources and matching reviewed package inputs and records source URLs, hashes, packaging recipes and outstanding inputs. Compare per-file installed hashes against staging, versioned Microsoft evidence and signed output independently. A generated inventory is not legal approval.

### C. Remaining zero-cost work

Rehearse the predecessor build, test real previous profiles, compare actual signed and installed inventories, collect the package sources and patches listed by the kit, test relinking, reconcile original copyright notices and validate upgrades, uninstall, repair, rollback and interrupted updates on both architectures. Track the upstream single-instance migration. Profile Apple WebKit startup and idle memory with matching host and display, including XPC processes. Require existing performance gates. Recheck with the candidate workflow on reviewed main only.

| Platform | PR #15 startup / idle | PR #15 complete installer | Unapproved planning headroom |
|---|---|---:|---:|
| Windows x64 | 489 ms / 131.84 MiB | 322.83 MB | 33.17 MB to 356 MB (10.27%) |
| macOS ARM64 | 5,537 ms / 199.30 MiB | 20.70 MB | 2.30 MB to 23 MB (11.11%) |

First 8.4 Windows build (12441bf, Intel vs prior AMD, both Server 2022) measured 577.22 ms startup, 131.66 MiB idle, 322,861,007 installer bytes (+32,893) including 295,200,992 offline WebView2 bytes. This leaves 33.14 MB to the proposed limit. The installed directory was 67,775,419 bytes with 711,218 bytes of indexed target notices. The host change limits timing comparisons.

See [paired Linux measurements](PERFORMANCE.md#phase-84-remediation) and the [Phase 8.4 PR](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/pull/16) for platform results. Linux 10,000-input p95 fell 207 → 193 ms, but queue time rose 2849 → 3130 ms and settled panel overhead rose 29.07 → 40.25 MiB. Linux measurements cannot fill it. Previous full packages suggest those decimal planning envelopes are reasonable for testing, but reserve at least the observed WebView2 refresh delta plus signing overhead before approval. Neither estimate is a signed-build measurement. The Apple installer still exceeds the 3,999,421-byte gate. Do not remove offline engines, assets or licenses to hit it.

### D. Owner decisions

Approve or reject new budgets only after repeated complete builds. Select territories, model policy, source hosting, support period, private build and artifact controls, distribution channel, entitlement and refund policies. Confirm project branding rights and exposure of prior public test artifacts. Keep automatic updates opt-in.

### E. External legal clarification

Obtain written review of both model weights and DUTS training rights, Xcode SDK-derived bindings, Microsoft CRT and WebView2 agreements, compiler exceptions, LGPL replacement under signing, MPL availability, codec patents by territory, encryption exports, fonts and all residual attribution. Do not offer paid downloads until resolved.

### F. Payment or production credentials

Development, existing public standard CI within applicable allowances, offline processing, local source preservation, audits and disposable signature tests require no new spend. Private runners, hosted APIs, commercial model replacements and overages are avoidable through local verification, owner-operated storage and cleared free alternatives, with maintenance, access and quality tradeoffs. Never enable overages. An offline standalone WebView2 installer trades size for independence from network setup.

Production needs separately controlled signing keys, trusted timestamping, entitlement infrastructure and tested recovery. Developer ID distribution and notarization require Apple Developer Program access, normally a recurring fee unless already covered or waived. Trusted Authenticode requires an eligible identity, potentially a paid certificate or service. Unsigned private tests cannot replace these release controls. Legal fees, royalties, hosting and payment processing depend on agreements and volume. No universal new purchase amount can be established. No purchases or paid enrollment authorized.

## Historical Phase 8.3 release readiness

**NO-GO.** Base 6893103 includes Phase 8.2. [Release checks](RELEASE.md), [upgrades](UPDATES.md) and [distribution](DISTRIBUTION.md) prepare private verification only. See the Phase 8.3 PR for commit-specific CI results. No policy approval or public release.

| Severity | Evidence and action before release |
|---|---|
| Blocker | PR #14 measured a 20,682,197-byte DMG against 3,999,421. Full 8.1 and 8.2 builds near 20.69 MB and Windows near 322.8 MB support testing 23 MB and 356 MB decimal as provisional limits. Confirm headroom after updater, signing, stapling and WebView2 refreshes. Only the owner may change budgets. |
| Blocker | [Distribution inventory](DEPENDENCIES.md#phase-83-distribution-inventory) and [source kit](docs/RELINKING.md) leave DUTS, codec rights, matching package sources, attribution and Microsoft terms open. |
| Blocker | Local desktop lock audit found [RUSTSEC-2026-0724](https://rustsec.org/advisories/RUSTSEC-2026-0724.html) in zbus 5.19.0 via the Linux dependency of single-instance. Neither shipping target selects it. Track a compatible upstream fix for 6.9.0 or later. Keep the check failing until resolved. |
| Blocker | No production credentials, deployed entitlement service or authenticated real-device update rehearsal. Verify signed, timestamped and notarized artifacts, prior user data, restart, power failure, disk exhaustion, rollback repair and purchase revocation before sale. |
| High | PR #14 macOS startup 4613 ms and idle 199.55 MiB miss targets. Windows 552 ms and 132.56 MiB. Repeat under matching OS and hardware. [Linux results](PERFORMANCE.md#phase-83-release-checks) show mixed large-batch and panel recovery outcomes. |

## Phase 8.2 historical assessment

**NO-GO for commercial release.** Phase 8.1 merged at 42a0323. Use the Phase 8.2 PR for the exact tested SHA, runner versions, post-build numbers and installer verification. This assessment does not authorize distribution or change any gate.

## Feature verification

| Area | Evidence on Linux x64 | Boundary |
|---|---|---|
| Dashboard, settings, navigation, all 67 catalog entries | Playwright offline at 720 × 540, dark and light/system coverage across suite, no horizontal main overflow, search preserves edits | Opening every tool does not exercise every configuration |
| Still images, video, audio, GIF | Rust real files, native exports, playback and timeline smoke | GPU encoders and physical audio output depend on hardware |
| PDFs and documents | Render, ranges, signatures, encrypted inputs, Office package checks and LibreOffice interoperability | Apple PDFKit and installed Office versions require platform checks |
| Archive, rename, metadata | Round trips, hostile entries, limits, transaction recovery, output reread | Recheck locked files and volume permissions on real systems |
| English OCR and cutouts | Real local inference, searchable PDF and DOCX, model errors, high resolution and cancellation | Synthetic OCR CER 0 on test cards, standard silhouette IoU 0.9525. Optional model IoU 0.9624 but zero strand recall on that fixture |
| Batch, workflow, presets and history | Real 100 / 1,000 / 10,000 jobs, retries, recovery, disk guard, legacy migration, 100,000-row search and retention | No in-place commercial installer upgrade tested |
| Drop Zone, tray and shortcuts | Settings, routing, cancellation and native panel probe with injected paths and denied queue IPC | Physical shell drops, conflicting OS shortcuts, login, focus, tray clicks and display unplug require target devices |

## Changes and privacy

- Reduced vertical space in compact layouts, added search recovery and visible keyboard focus, retained in-progress edits, paused playback during search and kept the last pointer movement on crop.
- Removed redundant same-batch plan conversion, skipped unnecessary history counts, bounded deletion pages, stopped obsolete searches and coalesced refreshes. Released thumbnail cache on hide and removed collapsed panel action trees.
- Rejected unsafe path forms before filesystem access, scoped clipboard events and directed macOS folder opening to Finder. Preserve local-only grants, scoped IPC, cancellation, rollback and no-replace publication.
- Prevented password-protected archives becoming reusable plaintext recipes and reconstruction from redacted snapshots. Existing recipes lack provenance. Review encryption before using old presets. Local history retains paths until deletion or expiry. Disabling new history does not purge existing data.
- Native smoke and real inference run with network isolation. Both Linux media binaries expose only file and pipe. CI also checks restored binaries. Production npm and both RustSec audits found zero known vulnerabilities in this snapshot. Three unmaintained Linux D-Bus packages remain advisory. This is a scoped review, not a penetration test.

## Open issues by severity

**Blocker · installer gate.** [PR #13 run](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/51961316694) measured macOS 20,688,525 bytes against 3,999,421. The standard mask alone took 4,204,556 bytes in a separate LZMA estimate. It is implausible to meet this cap with current assets. Keep the existing gate. Seek separate approval after comparing multiple production builds.

**Blocker · commercial rights.** [Dependency evidence](DEPENDENCIES.md#phase-82-redistribution-review) identifies the model author's separate DUTS terms warning. Dataset rights, Microsoft CRT and WebView2 entitlement, matching LGPL source/relinking materials, transitive attribution and codec patents require qualified review. No evidence of legal clearance.

**High · platform validation and performance.** PR #13 macOS startup 3,381 ms and idle 159.43 MiB miss 2,000 ms and 143.05 MiB. Its 4K sample took 118.704 ms and queue throughput was 16,558 files/s on a different host from the historical reference. Windows startup was 413 ms and idle 132.41 MiB. Idle CPU was 0.101% / 0.128% and p95 was 44 / 32.4 ms respectively. Repeat on comparable physical hosts including long sessions and the device checks above. Validate migration with real prior installations. Treat any missing installer checks as unresolved.

## Packaging and comparison

PR #13 measured installed bytes, including notices. Runtime groups exclude the host executable. WebView2 is a separate offline payload, not part of app-directory bytes.

| Component | macOS ARM64 | Windows x64 |
|---|---:|---:|
| Desktop | 7,685,376 | 9,857,536 |
| Document worker | 2,698,736 | 3,354,624 |
| Vision worker | 4,209,280 | 4,444,672 |
| ORT | 35,138,784 | 14,186,016 |
| English + segmentation | 8,687,949 | 8,687,949 |
| PDF | system | 7,835,648 |
| App directory including media, other libraries and notices | 66,539,766 | 66,859,580 |
| WebView2 offline payload | system | 295,200,992 |
| Complete installer | 20,688,525 | 322,808,455 |

For discussion only, round PR #13 plus roughly 10% up to 23 MB DMG and 356 MB NSIS (decimal), tracking WebView2 separately and within the total. Revisit with repeated measurements and require owner approval. ORT reduction requires both model graphs. Keep the single shared Apple media library, system PDFKit, offline Windows bootstrapper and all standard resources. No engine removed. Dashboard entry JS grew from 274,360 to about 275,620 bytes. See [benchmark method](PERFORMANCE.md#phase-82-readiness-checks) and PR measurements for the unchanged 60-second idle samples, 10,000 inputs, hidden-window recovery and complete packages.
