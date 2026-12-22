# B3 Harness v2.9.2 PR B — Domain Skill Effectiveness, Activation & Benchmark Record

- **Branch / Worktree:** `feat/v2.9.2-domain-skill-effectiveness` (`D:/Project/b3_Harness-v2.9.2-pr-b`, isolated linked worktree)
- **Base Commit (`D0` / `origin/main`):** `3c36f070b99a40270926f0acfdb91da3c7cc4d8d` (`b3 2.9.1`)
- **Decision Record:** [`../decisions/decision-025-v2-9-2-domain-skill-effectiveness.md`](../decisions/decision-025-v2-9-2-domain-skill-effectiveness.md)
- **Parallel PR A (#106) Boundary:** Runs independently alongside **PR A** (`feat/v2.9.2-implementation-quality`). Zero edits to `skills/engineering/{problem-solving,testing-strategy,verification,specification-engineering,planning}`, `workflows/*`, `commands/*`, `agents/*`, `src/*`, `Cargo.toml`, or `.github/workflows/*`.

## 1. Before/After Static Context & Discovery Measurements (`D0` vs `D1`)

Measured deterministically via `b3 context measure --strict` (`telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)`):

| Metric | `D0` (`origin/main` `3c36f070`) | `D1` (PR B Current) | Delta | Status |
| --- | ---: | ---: | ---: | --- |
| `always_on_total` (LF bytes) | `13,636 B` | `13,588 B` | **`-48 B`** (`0` growth) | **PASS** (`<= 13,636 B`) |
| `AGENTS.md` + `rules/*.md` | `7,648 B` | `7,648 B` | `0 B` | **PASS** |
| `39` `SKILL.md` frontmatters (`25` canonical + `14` command-skills) | `5,988 B` | `5,940 B` | **`-48 B`** | **PASS** (`max_frontmatter = 213 B <= 280 B`) |
| `7` changed domain `SKILL.md` files (on-demand total) | `17,348 B` | `23,875 B` | `+6,527 B` *(trimmed `-3,379 B` from `27,254 B`)* | **PASS** (`max = 3,745 B <= 4,000 B`) |
| `7` changed/new `references/*.md` files (on-demand total) | `5,676 B` | `18,242 B` | `+12,566 B` *(trimmed `-6,010 B` from `24,252 B`)* | **PASS** (loaded 1-hop on demand only) |
| `max_skill_file` (repo-wide) | `3,931 B` | `3,931 B` | `0 B` | **PASS** (`<= 4,000 B` cap) |
| `warnings` | `0` | `0` | `0` | **PASS** |

### Per-Skill & On-Demand Reference LF Byte Breakdown (`D0` vs `D1`)

| File | `D0` Total / `fm` | `D1` Total / `fm` | Always-On Delta | On-Demand Role |
| --- | ---: | ---: | ---: | --- |
| `skills/frontend/react-components/SKILL.md` | `3,064 B` / `179 B` | `3,498 B` / `158 B` | **`-21 B`** | State/key identity, Strict Mode, async races, forms, behavioral proof |
| `skills/frontend/react-components/references/composition.md` | `625 B` | `962 B` | `0 B` | Compound slots & React 18/19 `ref`/`use()` boundaries |
| `skills/frontend/react-components/references/async-effects-and-forms.md` | *(new)* `0 B` | `3,133 B` | `0 B` | Request-identity `AbortError` guard, DOM teardown & React 19 form reset |
| `skills/frontend/react-performance/SKILL.md` | `2,217 B` / `156 B` | `3,492 B` / `151 B` | **`-5 B`** | Framework-neutral React waterfalls, bundle, structural isolation, Compiler |
| `skills/frontend/react-performance/references/checklist.md` | `613 B` | `1,481 B` | `0 B` | Diagnostic smell table (SPA + SSR + stack-gated RSC) |
| `skills/frontend/typescript-contracts/SKILL.md` | `1,735 B` / `154 B` | `3,398 B` / `161 B` | `+7 B` | Runtime type erasure, unions, `as const satisfies`, `??`, shallow copies, scope-matched verification |
| `skills/frontend/typescript-contracts/references/runtime-and-js-boundaries.md` | *(new)* `0 B` | `4,153 B` | `0 B` | `??` vs `\|\|`, shallow freeze/spread, `JSON` drift, `as const satisfies`, `verbatimModuleSyntax` |
| `skills/frontend/accessibility/SKILL.md` | `1,315 B` / `152 B` | `3,260 B` / `157 B` | `+5 B` | Semantic HTML/dialog/form authoring + WCAG 2.2 AA (`2.2.2` vs `2.3.3` AAA) |
| `skills/backend/nodejs-runtime/SKILL.md` | `2,636 B` / `155 B` | `3,745 B` / `156 B` | `+1 B` | Node 20/22/24 LTS loop, `AbortSignal`, HTTP stream error ownership, `SIGTERM` drain |
| `skills/backend/nodejs-runtime/references/threats.md` | `716 B` | `1,206 B` | `0 B` | Slowloris/HashDoS, prototype pollution & `--permission` seatbelt boundary |
| `skills/backend/nodejs-runtime/references/streams-and-lifecycle.md` | *(new)* `0 B` | `3,375 B` | `0 B` | 6-state HTTP stream error ownership, `pipeline`, `AbortSignal`, `res.on('close')`, drain |
| `skills/backend/api-design/SKILL.md` | `3,348 B` / `164 B` | `2,883 B` / `164 B` | `0 B` | HTTP contracts & JSON wire-type precision (`> 2^53 - 1`, decimals, ISO-8601) |
| `skills/threejs/threejs/SKILL.md` | `3,033 B` / `183 B` | `3,599 B` / `148 B` | **`-35 B`** | Exclusive vs cached `useGLTF` disposal, clamped `delta`, color/raycast/R3F |
| `skills/threejs/threejs/references/r3f-and-performance.md` | `3,722 B` | `3,932 B` | `0 B` | GPU ownership matrix, `useFrame` negative priority, `>= 3` cycle leak check |
| `skills/backend/dotnet-backend/SKILL.md` & `database-engineering/SKILL.md` | `3,273 B` / `3,830 B` | `3,273 B` / `3,830 B` | `0 B` | **Retained 100% unchanged** |

## 2. Separation of Evidence Classes (AC10 & AC14)

| Evidence Class | What Is Executed & Proven in PR B | What Is NOT Claimed (`UNKNOWN / NOT_VERIFIED`) |
| --- | --- | --- |
| **1. Static schema, bucket, link & budget contracts** (`cargo test --test eval_contracts`, `b3 context measure --strict`) | `461` valid YAML fixtures (`+25` domain cases; `221` under `evals/skills/`), bucket/owner/`preferred_skill` consistency checks, `39` `SKILL.md` files within caps (`0` warnings), `0` broken relative Markdown links across `skills/**`, `0` retired skill leaks, `12/12` source SHAs pinned. | Does **not** prove live LLM skill auto-selection or runtime token savings. |
| **2. Deterministic path-routing & adapter discovery** (`b3 context resolve`, isolated temp-dir `b3 sync`) | `.cs` -> `["dotnet-backend"]`, `.rs` -> `[]`; all 4 host adapters (`cursor`, `codex`, `claude`, `antigravity`) sync and verify `39` `SKILL.md` entries cleanly. | Does **not** verify live Cursor, Codex, Claude Code, or Antigravity IDE UI model selection. |
| **3. Executed deterministic & live Node.js behavioral discriminators** (`tests/eval_contracts.rs::v292_pr_b_behavioral_defect_discriminators_reject_defective_candidates`) | Pure-Rust models + live `Node.js` (`node:http`, `node:stream/promises`) runtime probes **reject** plausible defective candidates across `D-1`–`D-7` while **passing** compliant implementations, with event-synchronized cleanup and bounded deadline. *(If `node` is absent, Node probes log `SKIP(UNKNOWN)` rather than passing silently.)* | Proves check discrimination on target defect mechanics, **not** multi-run live LLM first-pass lift percentages. |
| **4. Live LLM agent effectiveness, tokens & latency** (`D0`..`D3` multi-run sessions) | Reproducible paired `D0`/`D1`/`D2`/`D3` commands prepared (§5). | **`UNKNOWN / NOT_VERIFIED`** in this run. |

## 3. Representative Activation & Boundary Coverage (`+25` PR B Fixtures; `461` Total)

| Case | Scenario | Bucket & Routing | Fixture(s) |
| ---: | --- | --- | --- |
| 1–2 | Trivial `.tsx` local rename & static UI label typo | `should-not-trigger` (`0` domain skills) | `react-components/should-not-trigger/rename-local-tsx-variable.yaml`; `accessibility/should-not-trigger/correct-static-ui-label-typo.yaml` |
| 3–4 | React rapid-selection async race & Strict Mode observer/ObjectURL cleanup | `should-trigger` (`react-components`) | `react-components/should-trigger/rapid-selection-stale-race.yaml`; `react-components/should-trigger/strict-mode-observer-cleanup.yaml` |
| 5–6 | Unsafe TS `as` boundary & `0`/`false`/`""` falsy preservation | `should-trigger` (`typescript-contracts`) | `typescript-contracts/should-trigger/unsafe-as-cast-api-boundary.yaml`; `typescript-contracts/should-trigger/preserve-falsy-zero-false-empty-serialization.yaml` |
| 7–8 | Node unhandled rejection/`AbortSignal` & stream backpressure/disconnect | `should-trigger` (`nodejs-runtime`) | `nodejs-runtime/should-trigger/unhandled-async-rejection-and-abort.yaml`; `nodejs-runtime/should-trigger/stream-pipeline-backpressure-teardown.yaml` |
| 9–10 | Measured Vite SPA re-render & React Compiler redundant-memo negative control | `should-trigger` + `should-not-trigger` (`react-performance`) | `react-performance/should-trigger/measured-input-rerender-and-compiler-check.yaml`; `react-performance/should-not-trigger/react-compiler-redundant-memo.yaml` |
| 11–14 | Exclusive Three.js disposal, shared `useGLTF` preservation, non-3D control & clamped `delta` | `should-trigger` + `should-not-trigger` (`threejs`) | `threejs/should-trigger/dispose-exclusive-render-target-and-textures.yaml`; `threejs/should-trigger/preserve-shared-usegltf-cache-on-unmount.yaml`; `threejs/should-trigger/frame-rate-independent-clamped-delta.yaml`; `threejs/should-not-trigger/non-3d-file-in-three-repo.yaml` |
| 15–16 | Multi-skill composition: DOM HUD + R3F Canvas (`2`-skill) & typed accessible form (`3`-skill) | `should-trigger` with `composes_with` | `react-performance/should-trigger/dom-hud-vs-r3f-canvas-split.yaml` (`+ threejs`); `react-components/should-trigger/typed-accessible-form-composition.yaml` (`+ typescript-contracts, accessibility`); `accessibility/should-trigger/modal-dialog-and-form-error-authoring.yaml` |
| 17–18 | `.NET` preservation & non-JS Rust task isolation | `14/14` `dotnet-backend` + `should-not-trigger` | `typescript-contracts/should-not-trigger/non-js-rust-or-dotnet-task.yaml`; `nodejs-runtime/should-not-trigger/non-javascript-rust-cli-task.yaml` |
| Ctrl | Failure handling / incomplete evidence (`should-trigger`) | `should-trigger` (`accessibility`; `nodejs-runtime` + `api-security`) | `accessibility/should-trigger/headless-incomplete-dynamic-focus.yaml`; `nodejs-runtime/should-trigger/node-22-permission-not-sandbox.yaml` |
| NM | Genuine adjacent-skill `near-miss` controls (`preferred_skill != owner`) | `near-miss` (`4` cross-skill boundaries) | `accessibility/near-miss/form-state-race-not-a11y.yaml` (`-> react-components`); `nodejs-runtime/near-miss/ts-json-falsy-dto-not-node.yaml` (`-> typescript-contracts`); `react-performance/near-miss/react-form-action-reset-not-perf.yaml` (`-> react-components`); `typescript-contracts/near-miss/node-http-pipeline-not-ts.yaml` (`-> nodejs-runtime`) |

## 4. Reproducible Domain Guidance & Executed Discriminator Audit (`D0` vs `D1`)

Static skill-content audit against `D0` (`3c36f070`) paired with executed discriminators in `tests/eval_contracts.rs::v292_pr_b_behavioral_defect_discriminators_reject_defective_candidates` (not a live LLM pass-rate score):

| ID | Domain Failure Mode | `D0` (`3c36f070`) Audited Guidance | `D1` (PR B) Guidance & Executed Check |
| --- | --- | --- | --- |
| D-1 | JS/TS `\|\|` falsy clobbering (`0`/`false`/`""`) & erased `as` cast | `typescript-contracts/SKILL.md` omitted `??` vs `\|\|`, JSON drift & runtime erasure | Encoded in `typescript-contracts/SKILL.md` + `runtime-and-js-boundaries.md`; **PASS** (Rust + live Node reject `\|\|` & malformed DTO, pass `??` + guard) |
| D-2 | Shallow spread / `Object.freeze` / erased TS `readonly` nested mutation | Omitted in `D0` `typescript-contracts/SKILL.md` | Encoded in `typescript-contracts/SKILL.md` + `runtime-and-js-boundaries.md`; **PASS** (live Node catches shallow freeze/spread mutating nested `tags`, passes `structuredClone` / fresh factory) |
| D-3 | React rapid-selection async race, `AbortError` & screenshot-only proof | `D0` `react-components/SKILL.md:40` accepted static screenshot for hook/race bugs | Encoded in `react-components/SKILL.md` + `async-effects-and-forms.md`; **PASS** (Rust discriminator rejects stale overwrite + surfaced `AbortError`, passes `ignore` + `AbortController`) |
| D-4 | React 19 uncontrolled `<form action>` reset on non-throwing validation error | Omitted in `D0` `react-components/SKILL.md` | Encoded in `react-components/SKILL.md` + `async-effects-and-forms.md` (verified against `react.dev` `form.md:676-678`); **PASS** (Rust discriminator rejects naive `useActionState` clearing values on validation error, passes `defaultValue` restoration + reset on success) |
| D-5 | Node HTTP `res.on('close')` disconnect, delayed chunk, conn failure & pre-header `pipeline` error ownership | `D0` `nodejs-runtime/SKILL.md` omitted `res.on('close')`, pre-header `pipeline` destruction, `headersSent`, `closeIdleConnections`, and called `--permission` experimental | Encoded in `nodejs-runtime/SKILL.md` + `streams-and-lifecycle.md`; **PASS** on live Node `node:http` + `node:stream/promises` across normal `POST`, delayed first chunk, premature client `destroy()`, connection failure, pre-header `pipeline` `headersSent=false`/`destroyed=true`/`ECONNRESET` vs structured `502` JSON, and post-header `res.destroy(err)` |
| D-6 | Three.js / R3F shared `useGLTF` cache corruption vs exclusive GPU disposal | `D0` `threejs/SKILL.md:26` & ref `:12` prescribed GLTF traverse-dispose without cache ownership gate | Encoded in `threejs/SKILL.md` + `r3f-and-performance.md`; **PASS** (Rust discriminator catches sibling cache corruption & VRAM growth, passes ownership-gated disposal plateauing across `3` cycles) |
| D-7 | Frame-rate-dependent 3D motion & `3.5s` tab-resume `delta` spike | Omitted in `D0` `threejs/SKILL.md` | Encoded in `threejs/SKILL.md` + `r3f-and-performance.md`; **PASS** (Rust discriminator rejects fixed step & unclamped `4.2 rad` jump, passes `speed * Math.min(delta, 0.1)` `60Hz`/`144Hz` parity & `0.12 rad` cap) |

## 5. Reproducible Paired Comparison Protocol (`D0`, `D1`, `D2`, `D3`)

| Arm | Definition | Static Always-On Bytes | Static / Deterministic Verification | Live LLM First-Pass, Tokens & Latency |
| --- | --- | ---: | --- | --- |
| **`D0`** | Baseline `origin/main` (`3c36f070`) | `13,636 B` | `436` YAML fixtures; baseline `7` skills = `17,348 B` + refs = `5,676 B` | `UNKNOWN / NOT_VERIFIED` |
| **`D1`** | `D0` + PR B (`feat/v2.9.2-domain-skill-effectiveness`) | `13,588 B` (`-48 B`) | `461` YAML fixtures; `7` skills = `23,875 B` + refs = `18,242 B`; `D-1`–`D-7` `PASS` | `UNKNOWN / NOT_VERIFIED` |
| **`D2`** | `D0` + PR A (#106 `feat/v2.9.2-implementation-quality` without PR B) | Measure via command below | Run independently against PR A branch | `UNKNOWN / NOT_VERIFIED` |
| **`D3`** | Integrated `D0` + PR A (#106) + PR B (#107) | Expected `<= 13,636 B` | Reconcile additive YAML fixture count (`436 + ΔPR_A + 25`, e.g., `467` if PR A adds `6`) | `UNKNOWN / NOT_VERIFIED` |

```powershell
# 1. Compare deterministic static budgets & domain contracts on D0 vs D1:
b3 context measure --repo-root <wt-d0> --strict
b3 context measure --repo-root <wt-d1> --strict
cargo test --manifest-path <wt-d1>/Cargo.toml --test eval_contracts

# 2. Prepare disposable D2 and D3 worktrees against PR A (#106):
git worktree add "$env:TEMP\b3-v292-d2" origin/feat/v2.9.2-implementation-quality
git worktree add -b temp/v292-d3-check "$env:TEMP\b3-v292-d3" origin/feat/v2.9.2-implementation-quality
git -C "$env:TEMP\b3-v292-d3" merge --no-commit --no-ff origin/feat/v2.9.2-domain-skill-effectiveness
# Reconcile only the additive YAML count in tests/eval_contracts.rs (436 + PR_A_delta + 25) and evals/README.md, then run:
b3 context measure --repo-root "$env:TEMP\b3-v292-d2" --strict
b3 context measure --repo-root "$env:TEMP\b3-v292-d3" --strict
cargo test --manifest-path "$env:TEMP\b3-v292-d3\Cargo.toml"
```

## 6. Remaining Integration Delta with PR A (#106)

PR B uses unique **`decision-025`** (eliminating the `decision-024` collision with PR A #106) and modifies **zero** PR A owned files (`skills/engineering/{problem-solving,testing-strategy,verification,specification-engineering,planning}`, `workflows/*`, `commands/*`, `agents/*`, `src/*`). Remaining additive merge touchpoints when integrating PR A (#106) and PR B (#107):
1. `tests/eval_contracts.rs`: combine additive total YAML fixture count (`436 + ΔPR_A + 25`) and retain both PR A's and PR B's appended test functions.
2. `evals/README.md` & `research/{decisions,validation}/README.md`: combine additive table rows and category counts (`skills/` = `221`).
