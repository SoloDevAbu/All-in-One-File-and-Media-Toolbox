# Development and CI

## Start or resume

1. Check `git status --short --branch`, `git rev-parse HEAD`, `git diff --stat HEAD` and the PR head. Check untracked work separately. Reconcile any differences before continuing.
2. Use the [architecture map](../ARCHITECTURE.md) and `git grep -n -e PATTERN -- src src-tauri/src` with the relevant paths. Read affected sections and callers. Avoid generated trees, assets, fixtures, vendor sources and broad lockfile dumps unless investigating those inputs. Reopen changed evidence and expand for correctness or security.
3. Use one independently verifiable milestone at a time. Keep a short handoff in the task or the PR for a pushed milestone. Include phase, milestone, branch and SHA, dirty paths, completed work and decisions, checks with inputs and host, failures or blockers, remaining scope and the next action. Verify commits and CI again on resumption. Another task may have neither local files nor caches. Avoid checkpoint commits, permanent transcripts, parallel rediscovery and automatic model or effort changes.

## Setup and checks

Use [README](../README.md) prerequisites. Check the running server and checkout before starting another. Prefer the existing pnpm store, Chromium and Cargo incremental targets. Change inputs through the lockfiles. Avoid clean builds unless reproducing a clean installation or isolating a stale build.

On Debian x64 the Cloud setup entry is `bash scripts/cloud-install.sh`. Source `scripts/cloud-env.sh` in each shell. Keep `/workspace/.toolbox` private to a trusted environment. Setup serializes writers, checks the signed Debian index on rebuild, expires the sysroot after 24 hours and checks content, modes, links, package state, scripts and relevant compiler inputs. Media rebuilds use fresh staging and pinned archive digests. PDFium rechecks the wheel digest. Cargo still verifies the locked worker build and regenerates notices. `--refresh` forces sysroot and media preparation. Stop running apps and builds first. Move unexpected runtime files aside for inspection. The first migration keeps any prior untracked sysroot as `sysroot.pre-cache`.

Local hashes detect drift. They cannot authenticate an untrusted machine. Use a fresh environment after a trust change. Never transfer caches from forks, credentials, compiled targets or app data across trust boundaries. Treat Cloud persistence as opportunistic. Retain the current environment install command, without another unconditional install on every shell. No separate server, model change or subscription is needed.

| Change | Fast feedback |
| --- | --- |
| React | `pnpm test src/App.test.tsx` or the relevant suite. Rebuild before Playwright if sources or build inputs changed |
| Rust | `cargo test --locked --manifest-path src-tauri/Cargo.toml --test media` or affected targets. Include callers, native bridge and worker when shared types or paths change |
| Workflow | `python3 scripts/test-workflow.py`, `actionlint .github/workflows/desktop.yml`, Bash syntax, real setup and invalidation, CI event and artifact review |

Preserve the complete [verification sequence](../README.md#verification) and [performance contract](../PERFORMANCE.md) at completion. Reuse a result only for identical inputs, configuration and host. Verify the full path when impact is uncertain. Keep real files, generated large workloads and independent native checks. Each measurement owns its fixtures and cleanup. Avoid committing datasets or caching multi-GiB inputs.

For noisy commands keep a private temporary log and propagate the result, for example in Bash

```bash
(
  umask 077
  log=$(mktemp) || exit 1
  echo "Local report $log"
  cargo test --locked --manifest-path src-tauri/Cargo.toml >"$log" 2>&1 || {
    result=$?
    tail -40 "$log"
    exit "$result"
  }
  grep 'test result:' "$log"
)
```

Use `set -eo pipefail` for pipelines. Inspect surrounding diagnostics before retrying. Distinguish code, dependency, host and service failures. Sanitize logs, including signed download URLs, before sharing. Discard scratch logs after diagnosis.

## Public workflow

Desktop runs on PRs, pushes to main, weekly and by dispatch. Only a newer PR run for the same number supersedes another. There is no feature push duplicate. Retain both standard hosted jobs on every change, including docs. Notices, scripts, config and build inputs cross directory boundaries. There are no path filters, synthetic passes or manual prerequisites. Keep check names, independent failures, read-only permissions and external vulnerability alerts. Inspect the matching SHA, event, attempt, target, annotations and artifact expiration before rerunning. Rerun only a failed job for verified transient faults. Use scheduled full tests unless an earlier full run is needed.

* Each native job checks the Rust host and tests its own font selection. The CI-only Tauri override verifies the source, config, lockfile, runtime, revision, job identity and actual built files before each reuse. Keep new frontend inputs in `scripts/ci-frontend.mjs`. Never pass this override to normal local packaging.
* Build debug smoke, uninstrumented production and optimized measurement binaries separately. Record production size before relinking. The example executables already resolve the development runtime via their examples path. Compiling them with the measurement app shares the release dependency graph. Keep these binaries out of installers.
* Only reuse the native media cache for its exact target and recipe. Bump the key for changes to the runner ABI, toolchain, unpinned codec packages or security rebuilds. Check build flags and installed sidecars. Keep PDF, worker and notices outside this cache. Avoid fallback keys and shared compiler outputs. Reassess any new cache with matched restore, build, save and storage measurements.
* Install NSIS and mount the final DMG before uploading those same files. Checks and installers last 14 days for PRs, 30 for main. Performance reports last 30 days for both. Weekly and manual artifacts last 90 days, subject to host policy. Download the matching installer and performance artifacts from one attempt. In the extracted installer directory use `shasum -a 256 -c /path/to/installer.sha256` on macOS or compare `Get-FileHash *.exe -Algorithm SHA256` with the report on Windows. The digest checks transport integrity. Publisher identity requires separate signing.
* These are validation builds. There is no release publication, production signing, notarization or update generation in Desktop. Keep future release approvals, signing keys and release concurrency separate.

## Explicit future private transition

Leave public CI active. Standard hosted runner compute is currently free for public projects. Check [Actions billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions) and [runner pricing](https://docs.github.com/en/billing/reference/actions-runner-pricing) again before any private move. Verify the actual owner plan, other repositories, included compute already used by eligible services, shared artifact and Packages storage, separate cache usage, retention caps, branch protections and security scanning eligibility. Configure usage alerts and hard spending stops where supported before enabling any chargeable usage. Review weekly and at 50%, 75%, 90% and 100% of budget. Do not assume alerts stop spending. If capacity is insufficient, resolve it before switching. Require explicit owner approval for any transition. No private switch or billing automation runs here.

For a planning spreadsheet use measured job seconds excluding queue time. Round each job separately. Substitute current private rates and owner balances. Include failed, cancelled and rerun jobs for real forecasts.

- Run compute = Σ ceil(job seconds / 60) × applicable rate.
- Monthly compute = PR count × runs per PR × routine cost + main pushes × main cost + full runs × full cost + other jobs. Subtract remaining shared compute only once, flooring overage at zero.
- Steady monthly artifact GiB-hours ≈ Σ monthly uploads × compressed bytes × retention days × 24 / 2³⁰. Use actual hourly inventory for billing. Model caches separately using their own occupancy and applicable limits.

[PR #7 run](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/50620180415) took 1,268 Windows and 925 macOS seconds. At the [observed list rates](https://github.com/github/docs/blob/92b5c4d58ad626ce9babb7aef4e37f687f76f1ca/data/reusables/billing/actions-standard-runner-prices.md) of USD 0.010 and 0.062 per minute respectively, that models USD 1.212 before allowances including installer validation. A [historical full attempt](https://github.com/SoloDevAbu/All-in-One-File-and-Media-Toolbox/actions/runs/50357061475/attempts/3) took 2,465 and 1,164 seconds, or USD 1.66. It predates PDF and document workloads. Future signed release costs are unknown.

Illustrative 30-day steady state with two complete routine runs and one main push per PR, four full runs, no retries, above timings and PR #7 artifact sizes on every run. Account-specific charges are unknown. Refresh inputs after workload changes.

| PRs | Gross private compute USD | Mean artifacts GiB with new retention |
| ---: | ---: | ---: |
| 4 | 21.18 | 5.88 |
| 12 | 50.27 | 10.48 |
| 24 | 93.90 | 17.39 |

### Vision changes

Run the pinned vision builder after changing the native worker, then rebuild the Rust desktop so its embedded engine digests match. Use `cargo test --manifest-path src-tauri/Cargo.toml --locked --test vision` and `pnpm test src/vision/plan.test.ts` for iteration. See [the permanent workloads](../PERFORMANCE.md#phase-6-vision-workloads) for the large tier. Build tools and checked downloads stay outside the repository in Cloud. Optional model fixtures stay out of runtime, media caches and installer uploads. Keep CI's installed self-check on both platforms.

### Phase 7 checks

Run `cargo test --locked --manifest-path src-tauri/Cargo.toml --test workflow` and `pnpm test:e2e tests/batch.spec.ts` after building. The full tier adds the ignored real-file workload and FULL_HISTORY=1. See PERFORMANCE.md. Keep legacy and native checks enabled.

After repeated failures to allocate a macOS 26 hosted runner on #11 and its merge, first attempts still request macOS 26. PR reruns use standard macOS 15 Apple Silicon with a separate media cache key. The matrix name describes the original label. Verify the actual host notice, Rust target and installed architecture. Use the retry for runner acquisition failures. Never treat an alternate OS image as resolving a macOS 26 application failure. Main, manual and scheduled builds continue on 26. Preserve all gates.
