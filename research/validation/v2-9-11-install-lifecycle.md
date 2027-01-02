# v2.9.11 T017 — Installation and upgrade lifecycle regression

Status: **VERIFIED** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

## Executed lifecycle & regression controls
All tests ran offline, locked (`--offline --locked`, Rust `1.100.0`, Windows MSVC, 6 build jobs) with isolated temporary roots and zero mutation of user installations:

| Suite / Selector | Result | Duration | Coverage |
| --- | --- | ---: | --- |
| `cargo test --offline --locked --test bootstrap_lifecycle` | **15/15 PASS** | 13.43s | Fresh install, dry-run no-mutation, pinned version match/mismatch, bad/malformed checksum rejection, symlink/junction destination & ancestor rejection, concurrent installs, hanging smoke check rollback, upgrade over in-use binary & idempotent rollback, offline & private-repo auth failure. |
| `cargo test --offline --locked --test adapters_and_hosts v2911_t015_` | **1/1 PASS** | 1.74s | Two-checkout clone with tracked `.b3/home` → portable `.b3/home.local` without dirtying tracked `.b3/home` or Git index, actionable missing-pointer diagnostic, UNC negative. |
| `cargo test --offline --locked --test adapters_and_hosts product_attach_sync_smart_b3_home_and_model_preferences -- --exact` | **1/1 PASS** | 0.89s | Cross-host sync, verify-only, unmanaged conflict, coexistence guard, smart `B3_HOME` resolution, model preferences. |
| `cargo test --offline --locked --test hook_integration v2911_t016_` | **1/1 PASS** | 1.09s | Cursor JSON + Git shim configured vs effective binary readiness (`READY` vs `NOT_READY(MISSING_BINARY)`), `live=NOT_VERIFIED`, structural RC 0 preserved, clean uninstall. |
| `cargo test --offline --locked --test hook_integration pr5_claude_precompact_unsupported_hosts_and_hook_status_matrix -- --exact` | **1/1 PASS** | 1.13s | Host capability matrix, `runtime_token_telemetry=UNKNOWN(host_owned)`, PreCompact advisory & secret redaction. |

## Limitations preserved
- Live IDE host firing remains `NOT_VERIFIED`.
- Cross-platform Linux/macOS native CI will be evaluated in Wave 8 (T023) under the existing Draft PR / CI contract.
