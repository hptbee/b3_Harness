# v2.9.11 T016 — CLI and hook readiness diagnostics (F06–F08)

Status: **IMPLEMENTED & VERIFIED** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

## Problem & baseline gap (F06–F08)
In v2.9.10, `b3 hook verify` and `b3 hook status` reported `VERIFY_OK` whenever the JSON hook config or Git hook shim matched the expected structural grammar, even when the configured `b3` executable path did not exist on disk. Users had no visibility into the gap between structural installation (`configured`) and effective executable availability (`effective`), nor clear separation from live IDE execution (`live=NOT_VERIFIED`).

## Minimal compatible change
1. **`src/hook/install.rs` (`extract_literal_b3_executable`, `inspect_configured_b3_binary`, `verify_json_host`, `verify_git_hooks`):**
   - Added pure read-only metadata inspection of configured `b3` executable paths extracted from JSON hook actions and Git hook shims (`B3_BIN=...`). Never executes any configured or untrusted binary.
   - Preserves existing `VERIFY_OK:` prefix and RC 0 structural verification contract (zero breaking changes to existing CLI/JSON/exit codes).
   - Appends explicit readiness state to structural `VERIFY_OK` output in both `b3 hook verify` and `b3 hook status`:
     - `[effective=READY live=NOT_VERIFIED]` when the configured regular executable exists (or bare `b3` is found on `PATH`).
     - `[effective=NOT_READY(MISSING_BINARY|REPARSE_BINARY|NOT_REGULAR_FILE|NOT_EXECUTABLE|MISSING_ON_PATH: <detail>) live=NOT_VERIFIED; fix: b3 hook install --host <host> --scope <scope> --b3-bin <valid-b3-path>]` when the configured binary is missing or invalid.

## Verification evidence
- `cargo test --offline --locked --test hook_integration v2911_t016_`: **PASS** (1/1) — verifies real binary reports `VERIFY_OK` + `effective=READY` + `live=NOT_VERIFIED`, nonexistent absolute binary for both Cursor JSON hooks and Git shims preserves structural `VERIFY_OK` RC 0 while surfacing `effective=NOT_READY(MISSING_BINARY: ...)` and actionable fix in both `verify` and `status`, and clean uninstall preserves user keys.
- `cargo test --offline --locked --test hook_integration pr5_claude_precompact_unsupported_hosts_and_hook_status_matrix -- --exact`: **PASS** (1/1).
- Live IDE hook firing remains honestly reported as `live=NOT_VERIFIED`.
