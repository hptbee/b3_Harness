# Dependency Hygiene & L4 Unused-Dependency Pruning (On-Demand)

On-demand reference for [`../SKILL.md`](../SKILL.md) and [`../../../../workflows/references/static-analysis.md`](../../../../workflows/references/static-analysis.md) (`L4`).

> **Scope rule:** Keep major dependency upgrades and broad lockfile churn separate from behavior-preserving code refactors and feature PRs.

## 1. Frozen Lockfiles in CI

- Enforce deterministic installs (`npm ci`, `pnpm install --frozen-lockfile`, `yarn install --immutable`, `cargo --locked`, `uv sync --frozen`, `dotnet restore --locked-mode`) so CI fails on lockfile drift or unpinned transitive resolution.
- Commit lockfile updates only alongside explicit manifest changes; review unexpected registry, postinstall-script, or checksum diffs.

## 2. CVE Reachability Triage

- Separate **dev/build-only** advisories from **production-reachable** paths handling untrusted input.
- Trace whether the vulnerable symbol/code path is actually invoked by runtime code and reachable from untrusted data before emergency-patching or suppressing.
- Any suppression/ignore entry requires: CVE ID, reachability rationale, compensating control, and expiry/re-evaluation date (never silence advisories blindly).

## 3. Staged Semver Major Upgrades

- Isolate major version bumps from feature work and structural refactors (one upgrade wave per PR/task).
- Read release notes/migration guides for breaking API, runtime, or default-behavior changes; update callers in the same wave without speculative dual-version shims.
- Re-run full build, unit/integration suite, and live runtime smoke checks before marking complete.

## 4. License & Deprecation Review

- Verify license compatibility against project policy on newly added or major-bumped dependencies (including transitive obligations).
- Flag deprecated, archived, or unmaintained dependencies; prefer standard-library or actively maintained replacements with an explicit migration plan.

## 5. `L4` Unused Dependency Pruning (`static-analysis.md` §3)

- Detect unused/unreachable dependencies with native `L4` analyzers (`cargo udeps` / `cargo machete`, `knip`, `depcheck`, `pip-autoremove` / import-map audits).
- **Beyond-grep consumer check before removal:** `unit tests != runtime/production caller`. Check CLI entrypoints, dynamic `import()`/`require()`, bundler/compiler plugins, config files, scripts, peer-dependency requirements, and workspace cross-package imports before deleting from manifests.
- Re-run lockfile sync, build, and runtime smoke verification after pruning.
