# v2.9.11 T005 — Developer experience and context baseline

**Handover status (2027-01-02):** Independent baseline review ACCEPT; native campaign task acceptance pending. Owner stopped implementation; no production changes or new review loop. Original dated characterization below is preserved.

**BASELINE_EXECUTED / independent review and integration pending.** This is characterization of the released v2.9.10 behavior, not an implementation or a measured speedup. Exact release `3b849e6f8e3dc87bd6a5c7330284b3f689573b74`, tree `78fb6cdb788bc8496dcac5c1a8e6db319ba4b830`. Windows fixture and publication evidence are separate from the newly executed Linux experiments below. No user install, original campaign state, production source, or remote object mutated.

## Existing verified coverage (reused, not rerun)

Actual released Windows binary v2.9.10 SHA-256 `5eb36963c1eaf41d133898208d7f6fd22ea2ce0107ea4b327a73b4b0e34acb8b`. `cargo test --offline --locked --test adapters_and_hosts product_attach_sync_smart_b3_home_and_model_preferences -- --exact` RC0, 1 passed, 0 failed/ignored, 37 filtered, 0.805 s; identical release source tree, Rust 1.100.0 local Windows. Log SHA-256 `c93a0d8030658d885d3b6442c04a9ce75c00586d909c558d926d6a6920731541`. Existing fixture exercises attach/sync across hosts, verify-only pre/postconditions, unmanaged manifest conflicts, ownership and model preferences. Actual prior publication handoff separately verified isolated fresh installs, v2.9.9 install, upgrade, rollback and re-upgrade with exact public asset checksums. Reuse that historical observed evidence only, not a new rollback execution nor proof of candidate behavior. Linux published-asset offline Bash bootstrap also passed during factual docs correction; installed binary reports 2.9.10 and matches `d8fa6a483eb41bbb07acb8985715be234fc18d45988fbb62066b1cc97b49025d`.

## AC1 — new released-binary characterization

Debian 13 x86_64 cloud, Git 2.56.1, actual Linux released v2.9.10 binary SHA-256 `d8fa6a483eb41bbb07acb8985715be234fc18d45988fbb62066b1cc97b49025d`. In a generated temporary root, unpack the exact `git archive 3b849e6f8e3dc87bd6a5c7330284b3f689573b74` twice (`canonical-A`, `canonical B`; archive SHA-256 `fb3a2211ea86b7302f8c5959d60834019e4500fb5e641aa32c7fe9ef11bfafcc`). No changes to original source. Use isolated HOME/USERPROFILE/B3_STATE_DIR, no inherited B3/GIT variables, Git config NOSYSTEM and GLOBAL=/dev/null; initialize product A with user-owned AGENTS.md, application.txt and .gitignore. Attach host `codex` without invoking Codex; this exercises the native adapter. Explicitly track and commit pointer in fixture A, clone A locally into product B, reattach same pinned checkout at different absolute source root. No repository access outside disposable fixtures except read-only release archive/binary. Fresh fixture A before/after attach index SHA-256 `9b89308770cbf740d4a3afd7663ba8e84e7f6aca8507224ad31646fd66edab85`; B before/after authorized temporary force dry-run and reattach SHA-256 `fee23ffef5e4a4c35a83e134096513707d1a1abf5b62d4c890e8bf9dce0a09b2`. Native attach preserved user AGENTS/application/personal config bytes. User-owned contents and raw evidence remain private to fixture custody.

### Two-root attachment and readiness

Commands use the actual binary; `<A>`, `<B>` represent canonical roots, `<pA>`, `<pB>` product repos, `<H>` isolated home, `<bin>` verified executable. Each row is one measured invocation; duration is wall-clock subprocess duration including startup, milliseconds, not a throughput claim.

| Command / control | RC | ms | Actual outcome |
| --- | ---: | ---: | --- |
| `install product --product-root <pA> --host codex --b3-home <A>` | 0 | 7.616 | Absolute `.b3/home` written, product-local preferences ignored, user files/index preserved |
| `install product --product-root <pB> --host codex --b3-home <B> --dry-run` | 1 | 8.092 | Refuses overwrite of tracked pointer from A; explicit force instruction |
| Same with `--force` (disposable fixture only) | 0 | 6.736 | Dry-run intended write, original pointer and index unchanged |
| Same without `--dry-run`, with `--force` (disposable fixture only) | 0 | 4.044 | Correct B pointer, tracked file dirty; index and user files unchanged |
| `install product --product-root <pB> --host codex --b3-home <B> --dry-run` with disposable Cargo.toml version set to 2.9.9 | 0 | 3.736 | Explicit warning binary v2.9.10 vs B3_HOME version v2.9.9; restored exact manifest afterwards |
| `install product --product-root <pA> --host codex --dry-run`, temporarily relocate canonical A without other fallback | 1 | 4.650 | `B3Home directory invalid or missing: <pA>`; suggests `--b3-home` / B3_HOME, but does not identify missing tracked pointer target; restored A |

The initial script expected dry-run RC0 and stopped at actual RC1. The refusal is retained in raw evidence; continuation explicitly selected the documented `--force` option only in the fixture and did not rerun attach A. `git diff -- .b3/home` proves dirty tracked old/new absolute paths. No actual stale Linux executable was available; mismatch experiment altered only a disposable canonical manifest, not an actual obsolete binary. Actual older executable upgrade/rollback evidence is the separate prior release handoff; no general cross-version conclusion inferred. This establishes **F05 path portability gap** and existing ownership/index preservation, not a failure of the safe overwrite refusal itself.

### Configuration precedence

Personal `parallel.max_concurrency=3`, hooks `audit`; project concurrency 5, hooks `off` (project hook mode not authoritative). Command: `config get <key> --sources --json --repo-root <pB> --user-home <H>` unless specified.

| Input | RC | ms | Resolved value/source |
| --- | ---: | ---: | --- |
| Concurrency project value | 0 | 5.157 | 5 / project |
| `B3_MAX_CONCURRENCY=7` | 0 | 4.433 | 7 / env |
| env 7 plus `--override parallel.max_concurrency=9` | 0 | 5.632 | 9 / invocation |
| invalid env value | 0 | 3.636 | 5 / project |
| `hooks.mode` project off vs personal audit | 0 | 5.359 | audit / personal |
| temporary invalid project concurrency 999 | 0 | 10.830 | 3 / personal |
| same invalid project `config validate --json --repo-root <pB> --user-home <H>` | 1 | 13.302 | valid=false, explicit expected `auto` or 1–64; keep previous value; restored original config bytes |

Keep existing resolver and strict trust boundary. Config query JSON has stable `key`, `value`, `source` and validation JSON has `valid`, `checked`, `errors`; no need to replace them. A distinct clean read-only status can diagnose invalid fallback without forcing changes.

### Hooks, configured vs ready

All hook install/verify/uninstall use `--host cursor --scope project --repo-root <pB> --user-home <H>`, status uses `--repo-root <pB> --user-home <H>`. Before first install create a custom JSON key `userSetting=preserve` in fixture `.cursor/hooks.json`; semantic value preserved across installs and uninstalls. No live IDE session was launched.

| Control | RC | ms | Actual outcome |
| --- | ---: | ---: | --- |
| status before config file | 0 | 10.125 | HOOK_CONFIG audit, VERIFY_MISSING Cursor and other absent hosts |
| verify before config file | 1 | 2.103 | VERIFY_MISSING |
| install with `--b3-bin <bin>` | 0 | 2.053 | Config updated |
| verify installed real path | 0 | 2.137 | VERIFY_OK structural |
| status configured | 0 | 13.118 | audit; Cursor VERIFY_OK, absent hosts reported |
| uninstall | 0 | 3.906 | 5 managed wrappers removed, custom setting preserved |
| verify after uninstall | 1 | 1.970 | VERIFY_MISSING exact five events |
| install with `--b3-bin <nonexistent-absolute>/b3` | 0 | 1.679 | Fixture managed hook entries installed |
| verify missing executable | 0 | 5.150 | VERIFY_OK despite nonexistent configured B3 path |
| status missing executable | 0 | 7.675 | Cursor VERIFY_OK despite absent binary |
| uninstall missing-binary fixture | 0 | 4.151 | Removes five managed entries, preserves custom setting |

This is a **concrete F06–F08 readiness observability gap**: native verify/status validates configured hook shape rather than availability/effectiveness of the binary. Never interpret VERIFY_OK as live/effective proof. Keep compatibility and the distinction configured/installed/effective/live-verified, rather than converting structural verification into mandatory host launch. Real stale executable-path readiness remains NOT_VERIFIED; no live IDE is claimed. No security/auth, hook-tier or mandatory workflow gate changes proposed. Existing `pr5_claude_precompact_unsupported_hosts_and_hook_status_matrix`, `installer_lifecycle_user_hooks_unicode_spaces_and_opt_in_safety`, and `t004_json_binary_preflight_protects_every_selected_host_and_git_shim` are sibling regression selectors for a later bounded change.

## AC2 — actual native routing/context and guidance duplication

Two current Linux `context resolve --repo-root <pA|pB> --paths application.txt --read-only-paths AGENTS.md --format json` calls, exact pinned B3_HOME A/B: RC0, 5.067/6.176 ms, **175 bytes each** emitted JSON, root instructions AGENTS.md, no local instructions or suggested skills, actual fixture AGENTS.md 32 bytes each. Separate `context measure --strict` in exact source A: RC0, 3.802 ms, 13,567 B always-on, warnings 0, max skill file 3,998 B and frontmatter 213 B. This is native static size only; do not equate to host input tokens.

Prior Windows at doc-only commit bed58534: two `context resolve --paths ... --format json` calls (docs and verification source+test with read-only dependency), each RC0/7 ms, AGENTS.md root only, no local instructions/skills. `context measure --strict` RC0/15 ms, 13,567 always-on B, 0 warnings; `config get --route planning` RC0/6 ms, generic host inherits model/effort. One invocation per observation, no statistical or runtime token conclusion.

New Linux fixture logged **27 B3 invocations: 22 RC0, 5 intentional/observed RC1** (tracked-pointer dry-run refusal, missing hook before and after uninstall, missing canonical path, invalid project validation). The 22 RC0 include three missing-binary structurally successful operations; RC0 is not an assertion that all readiness was valid. Also 7 logged setup/inspection Git invocations (all RC0), total 34 logged calls; unlogged archive/tar setup is not included in the native workflow count. Native calls classify as 6 attachment/diagnostic, 7 config, 11 hook, 3 context. No repeated equivalent full test, no hosted workflow.

Current Ship requires lifecycle `status`; native run-check rejected an empty run for missing master-plan.md rather than calling it resumable. After exact v2 plan and all-pending progress materialization, run-check reported T001 eligible and no valid completions; real T001 acceptance only after complete receipt and independent review. **KEEP** exact state, mandatory readiness/verification/receipt checks, trust boundary and hook structure checks; missing binary diagnosis is not a substitute. **INVESTIGATE** only redundant re-reading of identical unchanged config/context/status within one authoritative operation if native equivalence and freshness are proven; current sampled calls correspond to distinct states/inputs, so measurable duplicate improvement NOT_DEMONSTRATED. Keep thin host adapters and 14 commands. Reading docs or `--help` is not workflow activation. Host tokens/cost/live IDE remain UNKNOWN/NOT_VERIFIED.

## Existing project-native proof and optional preview

Read `research/validation/v2-9-7-vitest-evidence.md` and `src/guard/test_proof.rs`: actual earlier Vitest 5.1.2 Windows experiment used a project-owned disposable converter → existing `b3-test-results-v1`; 14 verify-run invocations (2 PASS, 12 rejected), exact file/suite/case identity, wrong file/suite, required skip/TODO, zero executed, failed suite, ambiguous duplicate, stale raw/output, malformed JSON negative controls. Native parser supports params/shard/attempt and bounded reports. T005 does not claim current live Vitest proof. W7 T018 should use real React/TS/Node producer and unchanged consumer with failing intended assertion→corrected PASS, missing/skip/zero/stale/wrong-file/duplicate rejection and alternative valid implementation. Keep runner-neutral interface; only implement project-owned adapter if a new native gap is actually proved. T019 optional preview remains an experiment: two revision-bound artifacts/acceptance iterations, unchanged consumer/negative state, affected-slice replan, executed behavior separately; no mandatory preview, no new command or architecture. No live host or general adapter claim.

## Evidence and disposition

Raw command ledger retains exact argv, cwd, limited explicit env override, stdout/stderr, exit and duration per invocation. Private `commands.json` SHA-256 `fd6cdbfc02dc572ff0a4d87cdd146083d3215a5b8c42600a56f8b01f78a61ccd`; reproduction scripts hashes: `run.py` `82002f777add0e6c651c91e82f9f6f05e6236a3f81ca64b378c54157e1f004cb`; `continue.py` `9d50e58c223d0a5e29b3a5549693eaa791853eb9289b4ef452ea88b9e212934e`; `more.py` `dca347b456ba46cdcd3341d29623e1356759e8f1ff177f5dd9903ac7cf4245de`; `config.py` `02163ccc463fb0685c99847c7dd5fd359025b809640b860425bd260d2cbd6e72`. Initial dry-run mismatch and resumed evidence retained; observed timing is descriptive single-shot, not calibrated performance. **Adopt investigation of F05 and hook effective-readiness only in existing W6 task scope** with independent positive/negative/sibling controls. **KEEP** config precedence, scoped adapter ownership, user-file/index preservation and existing bootstrap; **DEFER** mandatory preview, new production Vitest adapter, duplicate context changes without measured equivalence, and unsupported live IDE/old Linux binary claims. T006 can freeze these actual observations as baseline before feature changes. No production behavior changed.
