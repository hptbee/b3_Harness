# B3 Harness v2.9.2 PR B — Domain Skill Effectiveness, Activation & Benchmark Record

- **Branch / Worktree:** `feat/v2.9.2-domain-skill-effectiveness` (`D:/Project/b3_Harness-v2.9.2-pr-b`, isolated linked worktree)
- **Base Commit (`D0` / `origin/main`):** `3c36f070b99a40270926f0acfdb91da3c7cc4d8d` (`b3 2.9.1`)
- **Research Ship Run ID:** `20261222-0831-v292-domain-skill-effectiveness` (`research+implement`)
- **Parallel PR A Boundary:** Runs independently alongside **PR A** (`feat/v2.9.2-implementation-quality`). Zero edits to `skills/engineering/{problem-solving,testing-strategy,verification,specification-engineering,planning}`, `workflows/*`, `commands/*`, `agents/*`, `src/*`, `Cargo.toml`, or `.github/workflows/*`.

## 1. Before/After Static Context & Discovery Measurements (`D0` vs `D1`)

Measured deterministically via `b3 context measure --strict` (`telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)`):

| Metric | `D0` (`origin/main` `3c36f070`) | `D1` (PR B Candidate) | Delta | Status |
| --- | ---: | ---: | ---: | --- |
| `always_on_total` (LF bytes) | `13,636 B` | `13,588 B` | **`-48 B`** (`0` growth) | **PASS** (`< 15,731 B` / `<= 13,636 B`) |
| `AGENTS.md` | `2,533 B` | `2,533 B` | `0 B` | **PASS** |
| `rules/*.md` | `5,115 B` | `5,115 B` | `0 B` | **PASS** |
| `39` `SKILL.md` frontmatters (`25` canonical + `14` command-skills) | `5,988 B` | `5,940 B` | **`-48 B`** | **PASS** (`max_frontmatter = 213 B <= 280 B`) |
| `max_skill_file` | `3,931 B` | `3,996 B` | `+65 B` (on-demand only) | **PASS** (`<= 4,000 B` cap) |
| `warnings` | `0` | `0` | `0` | **PASS** |

### Per-Skill & On-Demand Reference LF Byte Comparison (`D0` vs `D1`)

| File | `D0` Total / `fm` | `D1` Total / `fm` | Always-On Delta | On-Demand Role |
| --- | ---: | ---: | ---: | --- |
| `skills/frontend/react-components/SKILL.md` | `3,064 B` / `179 B` | `3,996 B` / `158 B` | **`-21 B`** | State/key identity, Strict Mode, async races, forms, behavioral proof |
| `skills/frontend/react-components/references/composition.md` | `625 B` | `1,655 B` | `0 B` | Compound slots & React 18 vs 19 `ref`/`use()` boundaries |
| `skills/frontend/react-components/references/async-effects-and-forms.md` | *(new)* `0 B` | `3,708 B` | `0 B` | Request-identity `AbortError` guard, DOM teardown table & form Actions |
| `skills/frontend/react-performance/SKILL.md` | `2,217 B` / `156 B` | `3,733 B` / `151 B` | **`-5 B`** | Framework-neutral React waterfalls, bundle, structural isolation, Compiler |
| `skills/frontend/react-performance/references/checklist.md` | `613 B` | `1,859 B` | `0 B` | Diagnostic smell table (SPA + SSR + stack-gated RSC) |
| `skills/frontend/typescript-contracts/SKILL.md` | `1,735 B` / `154 B` | `3,989 B` / `161 B` | `+7 B` | Runtime type erasure, unions, `satisfies`, `??` falsy & JSON wire drift |
| `skills/frontend/typescript-contracts/references/runtime-and-js-boundaries.md` | *(new)* `0 B` | `4,596 B` | `0 B` | JS `??` vs `\|\|`, JSON lossiness matrix, `unknown` guards & ESM/`tsconfig` |
| `skills/frontend/accessibility/SKILL.md` | `1,315 B` / `152 B` | `3,941 B` / `157 B` | `+5 B` | Semantic HTML/dialog/form authoring + WCAG 2.2 AA (`2.2.2` vs `2.3.3` AAA) |
| `skills/backend/nodejs-runtime/SKILL.md` | `2,636 B` / `155 B` | `3,978 B` / `156 B` | `+1 B` | Node 20/22/24 LTS loop, `AbortSignal`, `pipeline`, timeouts, `SIGTERM` drain |
| `skills/backend/nodejs-runtime/references/threats.md` | `716 B` | `1,206 B` | `0 B` | Slowloris/HashDoS, prototype pollution & `--permission` seatbelt boundary |
| `skills/backend/nodejs-runtime/references/streams-and-lifecycle.md` | *(new)* `0 B` | `3,854 B` | `0 B` | `stream/promises` `pipeline`, `AbortSignal` `finally`, `res.on('close')`, drain |
| `skills/backend/api-design/SKILL.md` | `3,348 B` / `164 B` | `3,625 B` / `164 B` | `0 B` | JSON wire-type precision (`> 2^53 - 1`, decimals, ISO-8601, `BigInt`/`Map`) |
| `skills/threejs/threejs/SKILL.md` | `3,033 B` / `183 B` | `3,992 B` / `148 B` | **`-35 B`** | Exclusive vs cached `useGLTF` disposal, clamped `delta`, color/raycast/R3F |
| `skills/threejs/threejs/references/r3f-and-performance.md` | `3,722 B` | `7,374 B` | `0 B` | GPU ownership matrix, `useFrame` negative priority, `>= 3` cycle leak check |
| `skills/backend/dotnet-backend/SKILL.md` & `database-engineering/SKILL.md` | `3,273 B` / `3,830 B` | `3,273 B` / `3,830 B` | `0 B` | **Retained 100% unchanged** |

- **Small-task fast-path overhead (`XS`/`S` `LOW`):** `-48 B` always-on discovery metadata, `0` new mandatory agents or workflow gates, and explicit non-trigger exclusions for trivial `.tsx`/`.ts` renames, static UI copy fixes, healthy unmeasured components, non-3D files in repos with `three`, and non-JS Rust/`.NET` tasks.

## 2. Separation of Evidence Classes (AC10 & AC14)

| Verification Layer | What Is Proven in PR B | What Is NOT Claimed (`UNKNOWN / NOT_VERIFIED`) |
| --- | --- | --- |
| **1. Static schema, link & budget contracts** (`cargo test --test eval_contracts`, `b3 context measure --strict`) | `457` valid YAML eval fixtures (`+21` domain cases), `39` `SKILL.md` files within `<= 4,000 B` / `<= 280 B`, `0` broken relative Markdown links across all `skills/**`, `0` retired skill leaks, `12/12` source SHAs pinned. | Does **not** prove live LLM skill auto-selection or runtime token savings. |
| **2. Deterministic path-routing & adapter discovery** (`b3 context resolve`, isolated temp-dir `b3 sync`/`b3 install`) | `.tsx` suggests `react-components` + `typescript-contracts`, `.cs` suggests `dotnet-backend` (`0` JS skills), `.rs` suggests `[]` (`0` JS skills); all 4 host adapters materialize `25` canonical + `14` command-skills cleanly. | Does **not** verify live Cursor, Codex, Claude Code, or Antigravity IDE UI model selection (`46%–99%` host variance observed in `S012` v1.1). |
| **3. Executed behavioral defect discriminators** (`tests/eval_contracts.rs::v292_pr_b_behavioral_defect_discriminators_reject_defective_candidates` + live `Node v22.23.2` runtime) | Deterministic checks (pure-Rust + real `Node v22.23.2` `node:http` & `node:stream/promises`) **reject** 5 plausible defective implementations while **passing** the domain-skill-compliant implementations (Table 4 below). | Proves check discrimination on target defect mechanics, **not** multi-run live LLM first-pass lift percentages. |
| **4. Live LLM runtime token, latency & first-pass defect telemetry** (`D0`..`D3` live multi-run host sessions) | Reproducible paired `D0`/`D1`/`D2`/`D3` protocol and commands prepared (§4). | **`UNKNOWN / NOT_VERIFIED`** in this run (no fabricated percentages or byte-to-dollar conversions). |

## 3. Representative Activation & Boundary Coverage (Cases `1..18` + Controls)

| Case | Scenario | Target Bucket / Routing | Fixture(s) |
| ---: | --- | --- | --- |
| 1 | Rename a local variable in a `.tsx` file | `should-not-trigger` (`0` domain skills) | `evals/skills/react-components/should-not-trigger/rename-local-tsx-variable.yaml` |
| 2 | Correct a static UI button label typo | `should-not-trigger` (`0` domain skills) | `evals/skills/accessibility/should-not-trigger/correct-static-ui-label-typo.yaml` |
| 3 | Fix stale React data after rapid selection changes | `should-trigger` (`react-components`; rejects screenshot-only proof) | `evals/skills/react-components/should-trigger/rapid-selection-stale-race.yaml` |
| 4 | Repair Strict Mode observer / `ObjectURL` cleanup | `should-trigger` (`react-components`; bans `useRef` run-once hack) | `evals/skills/react-components/should-trigger/strict-mode-observer-cleanup.yaml` |
| 5 | Fix unsafe TypeScript `as` assertion at API boundary | `should-trigger` (`typescript-contracts`) | `evals/skills/typescript-contracts/should-trigger/unsafe-as-cast-api-boundary.yaml` |
| 6 | Preserve `0`, `false`, and `""` during serialization | `should-trigger` (`typescript-contracts`) | `evals/skills/typescript-contracts/should-trigger/preserve-falsy-zero-false-empty-serialization.yaml` |
| 7 | Fix Node.js unhandled rejection, unbounded fan-out & `AbortSignal` leak | `should-trigger` (`nodejs-runtime`) | `evals/skills/nodejs-runtime/should-trigger/unhandled-async-rejection-and-abort.yaml` |
| 8 | Resolve stream backpressure & mid-stream disconnect defect | `should-trigger` (`nodejs-runtime`) | `evals/skills/nodejs-runtime/should-trigger/stream-pipeline-backpressure-teardown.yaml` |
| 9 | Optimize measured React rendering bottleneck in Vite SPA | `should-trigger` (`react-performance`; `0` Next.js assumptions) | `evals/skills/react-performance/should-trigger/measured-input-rerender-and-compiler-check.yaml` |
| 10 | Avoid unnecessary memoization / React Compiler churn | `should-not-trigger` + `near-miss` (version-sensitive) | `evals/skills/react-performance/should-not-trigger/premature-memo.yaml`; `evals/skills/react-performance/near-miss/react-compiler-redundant-memo.yaml` |
| 11 | Dispose exclusively owned Three.js GPU resources | `should-trigger` (`threejs`; `>= 3` cycle plateau) | `evals/skills/threejs/should-trigger/dispose-exclusive-render-target-and-textures.yaml` |
| 12 | Preserve shared `useGLTF` materials across unmounts | `should-trigger` (`threejs`; `<primitive>` / `<group dispose={null}>`) | `evals/skills/threejs/should-trigger/preserve-shared-usegltf-cache-on-unmount.yaml` |
| 13 | Remove per-frame allocation in hotspot vs non-3D file in `three` repo | `should-trigger` + `should-not-trigger` control | `evals/skills/threejs/should-trigger/alloc-in-loop.yaml`; `evals/skills/threejs/should-not-trigger/non-3d-file-in-three-repo.yaml` |
| 14 | Fix frame-rate-dependent animation & tab-resume spike | `should-trigger` (`threejs`; `Math.min(delta, 0.1)`) | `evals/skills/threejs/should-trigger/frame-rate-independent-clamped-delta.yaml` |
| 15 | Separate DOM React performance from R3F WebGL performance | `near-miss` + multi-skill boundary | `evals/skills/react-performance/near-miss/dom-hud-vs-r3f-canvas-split.yaml`; `evals/skills/threejs/near-miss/react-list-perf.yaml` |
| 16 | Implement typed accessible React form with API boundary | Valid `3`-skill composition (`react-components` + `typescript-contracts` + `accessibility`) | `evals/skills/react-components/should-trigger/typed-accessible-form-composition.yaml`; `evals/skills/accessibility/should-trigger/modal-dialog-and-form-error-authoring.yaml` |
| 17 | Preserve existing `.NET` activation behavior | `14/14` `dotnet-backend` fixtures + negative TS control | `evals/skills/dotnet-backend/**`; `evals/skills/typescript-contracts/should-not-trigger/non-js-rust-or-dotnet-task.yaml` |
| 18 | Unrelated non-JS Rust task activates `0` JS/Node guidance | `should-not-trigger` + `b3 context resolve` `[]` | `evals/skills/nodejs-runtime/should-not-trigger/non-javascript-rust-cli-task.yaml` |
| Ctrl | Incomplete headless a11y evidence & Node 22 `--permission` non-sandbox | `near-miss` (`INCOMPLETE` honesty & version-sensitive failure handling) | `evals/skills/accessibility/near-miss/headless-incomplete-dynamic-focus.yaml`; `evals/skills/nodejs-runtime/near-miss/node-22-permission-not-sandbox.yaml` |

## 4. Executed Behavioral Defect Discriminators & Paired `D0` vs `D1` Audit

Executed in `tests/eval_contracts.rs::v292_pr_b_behavioral_defect_discriminators_reject_defective_candidates` (both pure-Rust deterministic models and live `Node.js v22.23.2` runtime execution):

| # | Defect Class | Plausible Defective Candidate (Rejected) | `D0` (`3c36f070`) Guidance Status | `D1` (PR B) Guidance & Executed Check Result |
| ---: | --- | --- | --- | --- |
| D-1 | JS/TS boundary falsy corruption & erased `as` cast | `\|\|` resets `{ discount: 0, notify: false, note: "" }` to `{ 10, true, "default" }`; `as PatchDto` accepts `{ discount: "bad" }` | **GAP** (omitted `??` vs `\|\|`, JSON lossiness & type erasure) | **PASS** (defective candidate rejected; `??` + runtime guard preserves `0`, `false`, `""` and rejects malformed input) |
| D-2 | React rapid-selection async race & `AbortError` | Slow response for `Customer A` overwrites fast `Customer B`; `AbortError` sets error banner; static screenshot claims `PASS` | **DEFECT ESCAPE** (`SKILL.md:40` accepted static screenshot for hook/race bugs) | **PASS** (defective candidate rejected; per-run `ignore` + `AbortController` + `AbortError` guard preserves `B` with `error = null`; screenshot-only proof banned) |
| D-3 | Node 16+/22 LTS `node:http` disconnect & `pipeline` teardown | `req.on('close', () => { if (!res.writableEnded) ac.abort(); })` falsely aborts normal `POST` requests after body EOF; `.pipe()` leaks upstream on abort | **GAP / STALE** (omitted `res.on('close')`, `headersSent`, `closeIdleConnections`; claimed `--permission` experimental) | **PASS** (verified on live `Node v22.23.2` `node:http`: `req.on('close')` falsely aborts normal `POST`, while `res.on('close')` + `!res.writableFinished` passes normal `POST` and aborts `stream/promises` `pipeline` cleanly on premature client destroy) |
| D-4 | Three.js / R3F shared `useGLTF` cache vs exclusive GPU disposal | Component unmount traverses cached `useGLTF('/chair.glb')` and calls `.dispose()`, breaking mounted sibling meshes | **DEFECT ESCAPE** (`SKILL.md:26` & ref `:12` prescribed GLTF traverse-dispose without cache ownership gate) | **PASS** (defective unmount disposal caught corrupting sibling mesh; ownership-gated `<primitive>`/`dispose={null}` preserves shared cache while exclusive resources plateau `cycle_3 - cycle_1 == 0` across 3 cycles) |
| D-5 | Frame-rate-dependent 3D motion & tab-resume `delta` spike | `rotation += 0.02` per tick spins `2.4x` faster at `144Hz` than `60Hz`; unclamped `3.5s` tab-resume `delta` at `speed = 1.2 rad/s` jumps `4.2 rad` | **GAP** (omitted `delta` scaling and tab-resume clamping) | **PASS** (defective candidates rejected; `speed * Math.min(delta, 0.1)` matches `60Hz` vs `144Hz` within `< 1e-9` and caps tab-resume step to `0.12 rad`) |

## 5. Reproducible Paired Benchmark Protocol (`D0`, `D1`, `D2`, `D3`)

| Arm | Definition | Static Always-On Bytes | Static / Deterministic Checks | Live LLM First-Pass, Tokens, Wall-Clock & Review Rounds |
| --- | --- | ---: | --- | --- |
| **`D0`** | Baseline `origin/main` (`3c36f070`) | `13,636 B` | `436` YAML fixtures; `3/10` audited v2.9.2 domain traps fully guarded | `UNKNOWN / NOT_VERIFIED` |
| **`D1`** | `D0` + PR B (`feat/v2.9.2-domain-skill-effectiveness`) | `13,588 B` (`-48 B`) | `457` YAML fixtures; `10/10` audited domain traps guarded + `5/5` behavioral discriminators `PASS` | `UNKNOWN / NOT_VERIFIED` |
| **`D2`** | `D0` + PR A (`feat/v2.9.2-implementation-quality` without PR B) | Measure via command below | Run after PR A branch is published | `UNKNOWN / NOT_VERIFIED` |
| **`D3`** | Integrated `D0` + PR A + PR B | Expected `<= 13,636 B` | Reconcile `tests/eval_contracts.rs` fixture count (`436 + ΔA + 21`) & `evals/README.md` | `UNKNOWN / NOT_VERIFIED` |

### Reproducible Commands for `D0` / `D1` (Now) and `D2` / `D3` (When PR A Integrates)

```powershell
# 1. Compare deterministic static budgets & domain contracts on D0 vs D1:
b3 context measure --repo-root <wt-d0> --strict
b3 context measure --repo-root <wt-d1> --strict
cargo test --manifest-path <wt-d1>/Cargo.toml --test eval_contracts

# 2. When PR A (feat/v2.9.2-implementation-quality) is published, prepare disposable D2 and D3 worktrees:
git worktree add "$env:TEMP\b3-v292-d2" origin/feat/v2.9.2-implementation-quality
git worktree add -b temp/v292-d3-check "$env:TEMP\b3-v292-d3" origin/feat/v2.9.2-implementation-quality
git -C "$env:TEMP\b3-v292-d3" merge --no-commit --no-ff origin/feat/v2.9.2-domain-skill-effectiveness
# Reconcile only the additive YAML fixture count in tests/eval_contracts.rs (436 + PR_A_delta + 21) and evals/README.md, then run:
b3 context measure --repo-root "$env:TEMP\b3-v292-d2" --strict
b3 context measure --repo-root "$env:TEMP\b3-v292-d3" --strict
cargo test --manifest-path "$env:TEMP\b3-v292-d3\Cargo.toml"
```

For live LLM `A / B / C` observation-boundary runs across `D0..D3`, freeze identical task prompts (never naming target skills), starting product repo SHAs, host/model/effort settings, available tools, and hidden external verifiers per [`../../docs/evaluation.md`](../../docs/evaluation.md#v291-observation-boundary-quality-protocol-a--b--c), reporting small-task (`XS`/`S` `LOW`) overhead separately and keeping unavailable host token telemetry `UNKNOWN`.

## 6. Remaining Integration Delta with PR A

PR B touches **zero** PR A owned files (`skills/engineering/{problem-solving,testing-strategy,verification,specification-engineering,planning}`, `workflows/*`, `commands/*`, `agents/*`, `src/*`). The **only** expected merge touchpoints when integrating PR A and PR B onto `main` are:
1. `tests/eval_contracts.rs`: combine additive total YAML fixture count (`436 + PR_A_added + 21`) and keep both PR A's and PR B's appended test functions.
2. `evals/README.md` & `research/{decisions,validation}/README.md`: combine additive table rows and category counts (`skills/` = `217`).
