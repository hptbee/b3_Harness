# B3 CI Architecture, Baseline & Test Ownership

> Canonical reference for B3's dependency-aware CI pipeline, test deduplication ownership matrix, and local preflight verification.

## 1. Test Coverage Ownership Matrix

| Test Group | Classification | Canonical Owner | Kept in Scripts / Non-Rust? |
| --- | --- | --- | --- |
| `b3` deterministic core (`fingerprint`, `snapshot`, `precommit`, `diff-scope`, `review-inventory`, `review-ledger`, `check-wave`, `check-worktree`, `mechanical-check`, `symbol-check`, `context-cache`, `evidence-check`, `merge-policy-check`, `runs`, `verify-*`) | `UNIQUE_REQUIRED` | `src/` unit tests + `tests/native_core_behaviors.rs` + `tests/guard_security_and_behavior.rs` + `tests/native_golden_parity.rs` | No — all deterministic checks run natively via `cargo test` |
| `b3 pr` protocol, hunk, lock, idempotency, bidi sanitization, large OS pipes | `UNIQUE_REQUIRED` | `src/pr/*` + `tests/pr_feedback_lifecycle.rs` | No — native Rust |
| Host adapters & typed config (`b3 sync`, `b3 install`, `b3 config`, `B3_HOME` discovery, `config.toml` init, NTFS junctions, manifest tamper guards) | `UNIQUE_REQUIRED` + `PLATFORM_SPECIFIC` | `src/adapters/*` + `src/config.rs` + `tests/adapters_and_hosts.rs` | No — native Rust |
| `bootstrap-b3.{ps1,sh}` SHA-256, in-use upgrade, rollback, lock, symlink/junction guards | `UNIQUE_REQUIRED` | `tests/bootstrap_lifecycle.rs` | Sole zero-Rust bootstrapper tested end-to-end |
| Markdown/YAML/eval/context-budget contracts (`AGENTS.md`, `rules/`, `workflows/`, `skills/`, [`evals/README.md`](../evals/README.md) `evals/*.yaml`) | `UNIQUE_REQUIRED` | `b3 context measure --strict` + `tests/eval_contracts.rs` | No — native Rust fast gate |
| Adversarial `merge-policy-check` + `b3 pr verify` + mock-`gh` | `UNIQUE_REQUIRED` | `tests/merge_policy_security.rs` | No — native Rust |

## 2. Current Dependency-Aware CI & Release Pipeline

### Diagram G — CI, Verification & Release Pipeline

```mermaid
flowchart TD
    subgraph CI["CI (.github/workflows/ci.yml)"]
        CITrig["Triggers: push main, pull_request, workflow_dispatch"] --> FastGate["fast-gate (ubuntu-latest, timeout-minutes: 10): cargo fmt --check, cargo clippy --all-targets -- -D warnings, cargo build --bin b3, b3 context measure --strict, cargo test --lib --test eval_contracts"]
        FastGate --> Verify["verify matrix (ubuntu-latest, macos-latest, windows-latest; timeout-minutes: 15): cargo build --release, CLI smoke (--version, context measure --strict, sync --host antigravity/cursor --dry-run, guard fingerprint), full cargo test (unit + 8 integration suites)"]
        FastGate --> CIGate["ci-gate (ubuntu-latest, timeout-minutes: 5, if: always): requires fast-gate == success and verify == success"]
        Verify --> CIGate
    end

    subgraph Release["Release Binaries (.github/workflows/release.yml)"]
        RelTrig["Triggers: push tags v*.*.*, pull_request (Cargo.toml, Cargo.lock, src/**, scripts/bootstrap-b3.*, release.yml), workflow_dispatch"] --> BuildWin["build (windows-latest): x86_64-pc-windows-msvc + --version/fingerprint smoke"]
        RelTrig --> BuildLin["build (ubuntu-latest): x86_64-unknown-linux-gnu + --version/fingerprint smoke"]
        RelTrig --> BuildMacArm["build (macos-15): aarch64-apple-darwin + --version/fingerprint smoke"]
        RelTrig --> BuildMacInt["build (macos-15-intel): x86_64-apple-darwin + --version/fingerprint smoke"]
        BuildWin --> Package["package (ubuntu-latest, timeout-minutes: 10): verify 4 artifacts, SHA256SUMS.txt, bootstrap-b3.sh live Linux + --dry-run cross-target smoke"]
        BuildLin --> Package
        BuildMacArm --> Package
        BuildMacInt --> Package
        Package -->|"refs/tags/v* only"| Publish["publish (ubuntu-latest, timeout-minutes: 10): gh release create (dist/b3-*, dist/SHA256SUMS.txt)"]
    end
```

### Controls
- `concurrency`: cancels superseded PR/branch runs immediately (`ci.yml`); `release.yml` preserves tag builds (`cancel-in-progress: ${{ !startsWith(github.ref, 'refs/tags/') }}`).
- `actions/cache@v4`: caches Cargo registry/git DB and `target` cleanly per OS and toolchain `1.100.0` in `ci.yml`.
- `timeout-minutes`: explicit per-job timeouts (`ci.yml`: `fast-gate: 10`, `verify: 15`, `ci-gate: 5`; `release.yml`: `build: 15`, `package: 10`, `publish: 10`).
- `release.yml`: runs on tags `v*.*.*`, `workflow_dispatch`, or PRs touching `Cargo.toml`, `Cargo.lock`, `src/**`, `scripts/bootstrap-b3.*`, or `.github/workflows/release.yml` (skipped on docs-only PRs); `publish` runs only on `push` to `refs/tags/v*`.
- **Local Preflight**: Run `.\scripts\ci-preflight.ps1` (Windows) or `./scripts/ci-preflight.sh` (Unix) before pushing (`-Fast`/`--fast` runs `--lib --test eval_contracts`).
- **Verify Receipt Invalidation & CI/Local Parity**: `src/guard/verify.rs` (`is_dependency_or_config_manifest` / `manifest_git_pathspecs`) tracks common project lint, formatter, ignore, workspace, type-checker, and dead-code configs (such as `clippy.toml`, `eslint.config.*`, `.eslintignore`, `biome.json`, `ruff.toml`, `.golangci.yml`, `knip.json`, `tsconfig.*.json`, `pnpm-workspace.yaml`, `Makefile`, `.npmrc`) alongside package manifests as **supplementary protection** (`VERIFY_STALE`). Parent still explicitly passes imported custom configs/scripts in `--relevant-paths` or omits `--relevant-paths` (`ALL`) when full input closure cannot be proven. Project-native static analysis stays `WORKFLOW_ONLY` ([`../workflows/references/static-analysis.md`](../workflows/references/static-analysis.md)), keeping CI/local parity clean with `0` new Cargo or heavy CI dependencies.
