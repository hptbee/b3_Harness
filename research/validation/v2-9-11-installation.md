# v2.9.11 T015 — Portable installation policy and local pointer (F05)

Status: **IMPLEMENTED & VERIFIED** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

## Problem & baseline gap (F05)
In v2.9.10, `b3 install product` wrote an absolute machine-local path into `.b3/home`. When a repository tracked `.b3/home` in Git and another developer or checkout attached against a different canonical `B3_HOME` root, `b3 install product` either refused without `--force` or dirtied the tracked `.b3/home` file. Furthermore, when a pointer targeted a deleted or relocated directory outside a B3 checkout, `resolve_b3_home_for_repo` did not identify which pointer file held the broken target.

## Minimal compatible change
1. **`src/fs.rs` (`resolve_b3_home_from`, `resolve_b3_home_for_repo`):**
   - Added untracked `.b3/home.local` directly ahead of legacy `.b3/home` in resolution precedence (`--b3-home` → `B3_HOME` env → `.b3/home.local` → `.b3/home` → checkout CWD → `current_exe` ancestors → `~/.cursor/b3-home`).
   - Preserved all existing security checks (absolute path required, no `..`, no UNC/network paths, no symlinks/reparse points, regular file check).
   - Enhanced missing/invalid `B3Home` diagnostics to report the exact pointer file (`.b3/home.local` or `.b3/home`) and invalid target path while preserving the `B3Home directory invalid or missing:` prefix and exit code 1.
2. **`src/adapters/product.rs` (`update_product_gitignore`, `run`):**
   - Added `.b3/home.local` to the managed `.gitignore` block alongside `.b3/pr-feedback/` and `.b3/config.toml` (keeping `.b3/policy.toml` and legacy `.b3/home` trackable).
   - When `.b3/home` is Git-tracked (`git ls-files --error-unmatch -- .b3/home`) and points to a different root than requested `B3_HOME`, `b3 install product` writes the machine-local path to untracked `.b3/home.local`, leaves tracked `.b3/home` and the Git index byte-identical, and emits `LEGACY_POINTER_NOTICE:` with explicit `git rm --cached .b3/home` migration guidance.
   - Untracked `.b3/home` behavior and relocation preflight (`RELOCATE_CONFLICT`) remain 100% backward compatible.

## Verification evidence
- `cargo test --offline --locked --test adapters_and_hosts v2911_t015_`: **PASS** (1/1) — verifies two-checkout clone with tracked `.b3/home` → second checkout attach without `--force` writes gitignored `.b3/home.local`, preserves tracked `.b3/home`, Git index, and user `AGENTS.md` byte-for-byte, resolves via `.b3/home.local`, emits actionable missing-pointer diagnostic from an isolated binary outside the B3 checkout, and rejects UNC `.b3/home.local`.
- `cargo test --offline --locked --test adapters_and_hosts product_attach_sync_smart_b3_home_and_model_preferences -- --exact`: **PASS** (1/1).
- Static always-on context unchanged (`13,567 B`, 0 warnings).
