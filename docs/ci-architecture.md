# B3 CI Architecture, Baseline & Test Ownership

> Canonical reference for B3's dependency-aware CI pipeline, test deduplication ownership matrix, and local preflight verification.

## 1. Test Coverage Ownership Matrix

| Test Group | Classification | Canonical Owner | Kept in Scripts / Non-Rust? |
| --- | --- | --- | --- |
| `b3` deterministic core (`fingerprint`, `snapshot`, `precommit`, `diff-scope`, `review-inventory`, `review-ledger`, `check-wave`, `check-worktree`, `mechanical-check`, `symbol-check`, `context-cache`, `evidence-check`, `merge-policy-check`, `runs`, `verify-*`, `test_proof`) | `UNIQUE_REQUIRED` | `src/` unit tests + `tests/native_core_behaviors.rs` + `tests/guard_security_and_behavior.rs` (mounts `tests/reliability/parser_roundtrips.rs`) | No — all deterministic checks run natively via `cargo test` |
| Planning intelligence (`plan-check`, `fingerprint`, `check-wave` admission) | `UNIQUE_REQUIRED` | `src/guard/plan.rs` + `tests/plan_intelligence.rs` (mounts `tests/reliability/concurrency_and_sensitivity.rs`) | No — native Rust |
| Run intelligence (`run-dispatch`, `run-check`, `check-worktree --health`, `b3 hook run` safety) | `UNIQUE_REQUIRED` | `src/guard/runs.rs` + `src/guard/worktree.rs` + `tests/run_intelligence.rs` (mounts `tests/reliability/sequence_model.rs`) | No — native Rust |
| Canonical state & linked worktree isolation (`~/.b3/state/<repo-key>/`) | `UNIQUE_REQUIRED` | `src/guard/runs.rs` + `tests/state_home_worktrees.rs` | No — native Rust |
| Unified TOML config, 5-layer precedence & adaptive routing (`b3 config`) | `UNIQUE_REQUIRED` | `src/config.rs` + `tests/config_and_routing.rs` | No — native Rust |
| Event hook protocol, Git shim `v3` & installer lifecycle (`b3 hook`) | `UNIQUE_REQUIRED` + `PLATFORM_SPECIFIC` | `src/hook/*` + `tests/hook_integration.rs` | No — native Rust |
| `b3 pr` protocol, hunk, lock, idempotency, bidi sanitization, large OS pipes | `UNIQUE_REQUIRED` | `src/pr/*` + `tests/pr_feedback_lifecycle.rs` | No — native Rust |
| Host adapters (`b3 sync`, `b3 install`, `B3_HOME` discovery, NTFS junctions, manifest tamper guards) | `UNIQUE_REQUIRED` + `PLATFORM_SPECIFIC` | `src/adapters/*` + `tests/adapters_and_hosts.rs` | No — native Rust |
| `bootstrap-b3.{ps1,sh}` SHA-256, in-use upgrade, rollback, lock, symlink/junction guards | `UNIQUE_REQUIRED` | `tests/bootstrap_lifecycle.rs` | Sole zero-Rust bootstrapper tested end-to-end |
| Markdown/YAML/eval/context-budget contracts (`AGENTS.md`, `rules/`, `workflows/`, `skills/`, [`evals/README.md`](../evals/README.md) `evals/*.yaml`) | `UNIQUE_REQUIRED` | `b3 context measure --strict` + `tests/eval_contracts.rs` | No — native Rust fast gate |
| Adversarial `merge-policy-check` + `b3 pr verify` + mock-`gh` | `UNIQUE_REQUIRED` | `tests/merge_policy_security.rs` | No — native Rust |
| Review convergence, ledger state machine & acceptance checks | `UNIQUE_REQUIRED` | `tests/review_convergence_acceptance.rs` | No — native Rust |

## 2. Current Dependency-Aware CI & Release Pipeline

This diagram describes the [configured workflow](../.github/workflows/release.yml). Check [release availability](../adapters/README.md#release-availability) for actual downloads. For [v2.9.10](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.10) the hosted release workflow passed on the exact tagged commit `3b849e6f8e3dc87bd6a5c7330284b3f689573b74`, and published Windows x64, Linux x64 and macOS arm64/x64 binaries plus `SHA256SUMS.txt`. See the [release record](../CHANGELOG.md).

The [release validation policy](roadmap.md#release-validation-policy) makes representative live IDE workflow validation OPTIONAL from v2.9.7; the v2.9.7 campaign was DEFERRED_BY_OWNER / NOT_VERIFIED for those workflows. The configured workflows are native checks, not live IDE sessions. Windows and Linux native validation, MSRV and exact-candidate release gates remain mandatory. Local macOS readiness follows the conditional policy; the configured CI and hosted release workflows retain their stronger macOS verification and package requirements. Hosted Actions were DEFERRED_BY_OWNER for the published v2.9.9 campaign. For v2.9.10 the owner enabled hosted CI and the applicable hosted release checks passed. All applicable jobs remain required, including macOS. No skipped, cancelled or unavailable platform counts as PASS.

### Diagram G — CI, Verification & Release Pipeline

```mermaid
flowchart TD
    subgraph CI["CI (.github/workflows/ci.yml)"]
        CITrig["Open, non-draft pull requests targeting main"] --> FastGate["fast-gate (ubuntu-latest, timeout-minutes: 10): cargo fmt --check, cargo clippy --locked --all-targets -- -D warnings, cargo build --locked --bin b3, b3 context measure --strict, cargo test --locked --lib --test eval_contracts"]
        CITrig --> Msrv["msrv (ubuntu-latest, Rust 1.75.0, timeout-minutes: 15): cargo check --locked --all-targets, cargo test --locked --lib"]
        CITrig --> Verify["verify matrix (ubuntu-latest, macos-latest, windows-latest [core + security shards]; timeout-minutes: 25): platform clippy on macos/windows, cargo test --locked (unit + 13 integration suites), ./target/debug/b3 CLI smoke"]
        FastGate --> CIGate["ci-gate (ubuntu-latest, timeout-minutes: 5, runs even after upstream failure on eligible PRs): requires fast-gate == success, msrv == success, and verify == success"]
        Msrv --> CIGate
        Verify --> CIGate
    end

    subgraph Release["Release Binaries (.github/workflows/release.yml)"]
        RelTrig["Triggers: push tags v*.*.*, workflow_dispatch"] --> VerVer["verify-version: Cargo.toml == Cargo.lock, plus tag match on tag refs"]
        VerVer --> VerRelChk["verify-release-check (ubuntu-latest, timeout-minutes: 5): check passing push/workflow_dispatch CI run on exact GITHUB_SHA"]
        VerRelChk -->|"ci_verified != true"| VerRelMat["verify-release-matrix (timeout-minutes: 25): ubuntu full + ubuntu msrv-1.75 + macos full + windows core & security"]
        VerRelChk --> VerRel["verify-release (ubuntu-latest, timeout-minutes: 5, if: always): fail-closed gate requiring exact-SHA CI or full multi-OS + MSRV matrix"]
        VerRelMat --> VerRel
        VerVer --> BuildWin["build (windows-latest): x86_64-pc-windows-msvc + --version/fingerprint + bootstrap-b3.ps1 --dry-run smoke"]
        VerVer --> BuildMacArm["build (macos-15): aarch64-apple-darwin + --version/fingerprint smoke"]
        VerVer --> BuildMacInt["build (macos-15-intel): x86_64-apple-darwin + --version/fingerprint smoke"]
        VerVer --> BuildLin["build (ubuntu-latest): x86_64-unknown-linux-gnu + --version/fingerprint smoke"]
        BuildWin --> Package["package (ubuntu-latest, timeout-minutes: 10): verify 4 artifacts, SHA256SUMS.txt, bootstrap-b3.sh --dry-run target smoke"]
        BuildMacArm --> Package
        BuildMacInt --> Package
        BuildLin --> Package
    VerRel -->|"tag push only"| Publish["publish (ubuntu-latest, timeout-minutes: 10): gh release create (dist/b3-*, dist/SHA256SUMS.txt)"]
    Package -->|"tag push only"| Publish
    end
```

### Controls
- `ci.yml` runs checks on open, non-draft PRs targeting `main` when opened, reopened, updated with new commits, or marked ready for review. Draft events can show skipped jobs. Pushes and manual dispatches do not trigger CI.
- `release.yml` still requires exact-SHA verification. PR checks do not qualify for reuse, so expect the release verification matrix unless an eligible historical CI run exists.
- `concurrency` cancels superseded CI runs for the same PR. `release.yml` preserves tag builds (`cancel-in-progress: ${{ !startsWith(github.ref, 'refs/tags/') }}`).
- `actions/*` & `dtolnay/rust-toolchain`: all GitHub Actions in `ci.yml` and `release.yml` are pinned to verified immutable 40-char commit SHAs (`checkout`, `cache`, `upload-artifact`, `download-artifact`, `rust-toolchain`).
- `timeout-minutes`: explicit per-job timeouts (`ci.yml`: `fast-gate: 10`, `msrv: 15`, `verify: 25`, `ci-gate: 5`; `release.yml`: `verify-version: 5`, `verify-release-check: 5`, `verify-release-matrix: 25`, `verify-release: 5`, `build: 15`, `package: 10`, `publish: 10`).
- `release.yml` runs on pushes of `v*.*.*` tags and on `workflow_dispatch`. The `verify-release` job requires either a passing push or manual CI run on the exact `GITHUB_SHA`, or a successful fallback matrix across Linux, macOS, Windows and the Rust 1.75.0 MSRV. Only a tag push can publish, after both `verify-release` and `package` succeed. A manual dispatch can verify and package artifacts without publishing a release.
- **Artifact integrity** — the installers verify `SHA256SUMS.txt`. Build provenance attestations (`actions/attest-build-provenance`) remain deferred. They would need `id-token: write`, `attestations: write` and live runner verification.
- **Local Preflight & SHA-Bound Release Proof**: Run `.\scripts\ci-preflight.ps1` (Windows) or `bash scripts/ci-preflight.sh` (Unix; Bash 4 or newer) before pushing (`-Fast`/`--fast` runs `--lib --test eval_contracts`). Pass `-ReleaseProof <path>` / `--release-proof <path>` on a clean tree to emit a `b3-release-proof-v1` file bound to exact `HEAD` SHA and crate version, and verify it with `-VerifyReleaseProof <path>` / `--verify-release-proof <path>` (rejects stale/mismatched SHAs or dirty trees).
- **Verify Receipt Invalidation & CI/Local Parity**: `src/guard/verify.rs` (`is_dependency_or_config_manifest` / `manifest_git_pathspecs`) tracks common project lint, formatter, ignore, workspace, type-checker, and dead-code configs (such as `clippy.toml`, `eslint.config.*`, `.eslintignore`, `biome.json`, `ruff.toml`, `.golangci.yml`, `knip.json`, `tsconfig.*.json`, `pnpm-workspace.yaml`, `Makefile`, `.npmrc`) alongside package manifests as **supplementary protection** (`VERIFY_STALE`). Parent still explicitly passes imported custom configs/scripts in `--relevant-paths` or omits `--relevant-paths` (`ALL`) when full input closure cannot be proven. Project-native static analysis stays `WORKFLOW_ONLY` ([`../workflows/references/static-analysis.md`](../workflows/references/static-analysis.md)), keeping CI/local parity clean with `0` new Cargo or heavy CI dependencies.
