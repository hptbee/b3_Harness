# v2.9.11 T002 — Ledger and review baseline

**Handover status (2027-01-02):** Independent baseline review ACCEPT; native campaign task acceptance still pending. Owner stopped implementation; no production changes or new review loop. Original dated characterization below is preserved.

Status: **BASELINE_MEASURED — pending independent reviewer acceptance and integration**. No actual campaign ledger initialized, modified, or consumed. This is baseline characterization, not implementation or measured improvement. Synthetic fixture `REVIEWED` statuses model the native accounting protocol; they are not claims of actual human/model code review. No live Bugbot or hosted service was invoked.

## Provenance and previous selected controls (AC2)

Published v2.9.10 source commit `3b849e6f8e3dc87bd6a5c7330284b3f689573b74`, tree `78fb6cdb788bc8496dcac5c1a8e6db319ba4b830`. Prior selected Windows Cargo controls used clean candidate `5ec78dac04bd1a76d464fd9cf80e71fe652a3862` with identical source tree, Rust 1.100.0, isolated temporary state, file-only Git transport, six threads. Published Windows executable SHA-256 `5eb36963c1eaf41d133898208d7f6fd22ea2ce0107ea4b327a73b4b0e34acb8b` used for earlier read-only observations.

Prior command `cargo test --offline --locked --test review_convergence_acceptance v297_reconcile_`: RC0 8 passed, 0 failed/ignored, 71 filtered, elapsed 56.837s, raw log SHA-256 `b75c687aa0a53599419c953ad16cb73238d3f8a73d3571f5ca0e6faa7eec639d`. No duplicate execution. Exact passed selectors in `tests/review_convergence_acceptance.rs`:

- `v297_reconcile_same_tree_reuse_stale_global_and_receipt_refresh` — same-tree reviewed unit, specialists and receipt valid; pre-reconcile stale; final/cross stale and behavioral coverage UNVERIFIED; receipt obligation cannot be erased; metadata receipt refresh incurs no charge.
- `v297_reconcile_l_xl_budget_deficit_and_material_dependency_drift` — L→XL, 7/12 charges preserved, 5 remaining vs 6 required, deficit1; rejects merge policy and idempotent rerun.
- `v297_reconcile_structural_changes_and_blocker_lineage` — changed/repartitioned rows never silently resolve blocked findings.
- `v297_reconcile_history_recovery_concurrent_and_invalid_state` — immutable archive/history validation, concurrency and invalid state.
- `v297_reconcile_exact_cap_and_exhausted` — exact cap and exhausted handling.
- `v297_reconcile_native_partition_split_and_merge` — 1 reviewed → 2 pending on policy limit; no reused ID, spent1 unchanged; repeat unchanged bytes; merge to fresh ID, spent1 unchanged.
- `v297_reconcile_shared_contract_and_legacy_advance_requires_reconcile` — shared contract drift / legacy advance explicit reconcile.
- `v297_reconcile_active_bugbot_dispatch_preserved` — active dispatch cannot be erased by reconciliation.

New Linux probes used independently downloaded published binary (version command `b3 2.9.10`, checksum matched release `SHA256SUMS.txt`: `d8fa6a483eb41bbb07acb8985715be234fc18d45988fbb62066b1cc97b49025d`). No compilation, no network Git, no Codex CLI. Fresh temp repos per scenario, unique B3_STATE_DIR and personal/home roots, file-only Git protocol, fixed Git identities/dates; all Git commands and native calls with output/RC/elapsed ms recorded JSONL. Source and real campaign state were untouched. Prior Windows source tests above complement Linux published binary observations.

## AC1: published-native reconciliation matrix

Four 450-line TypeScript modules alpha, beta, gamma, delta: alpha→beta→gamma consumption, extra unchanged consumer of beta, delta reads embedded `docs/consumed.md`; `docs/unused.md` unreferenced in fixed fixture. Contract consumer supplemental fixture imports `Shared` from `src/shared/contracts.ts`. Initial L/MEDIUM, four units. Every baseline ledger initialized at explicit 12 cap, all units and cross/final synthetically recorded REVIEWED; native `check` RC0. Initial charged 6/12, cross/final REVIEWED. Reconcile once before mutation to bind native policy; mutation only within each fixture. Then native precheck, reconcile, postcheck. All 14 cases satisfy explicit assertions (same tree retains four, every other case retains none; every postcheck RC2; no charge/log/cap changes). The native command reports newly PENDING as well as STALE within its invalidated list, not necessarily same unit IDs.

| Scenario | Old reviewed retained | Current STALE/PENDING | Cross/final | Remaining / mandatory | Postcheck | Reconcile RC |
|---|---:|---:|---|---|---|---:|
| same-tree | 4/4 | 0/0 | STALE/STALE | 6/2 | RC2 | 0 |
| docs-unused | 0/4 | 2/2 | STALE/STALE | 6/6 | RC2 | 0 |
| docs-consumed | 0/4 | 2/2 | STALE/STALE | 6/6 | RC2 | 0 |
| isolated-module | 0/4 | 4/0 | STALE/STALE | 6/6 | RC2 | 0 |
| direct-transitive | 0/4 | 4/0 | STALE/STALE | 6/6 | RC2 | 0 |
| shared-contract | 0/4 | 2/2 | STALE/STALE | 6/6 | RC2 | 0 |
| graph-changed | 0/4 | 4/0 | STALE/STALE | 6/6 | RC2 | 0 |
| unknown-asset | 0/4 | 2/2 | STALE/STALE | 6/6 | RC2 | 0 |
| repo-policy | 0/4 | 2/2 | STALE/STALE | 6/6 | RC2 | 0 |
| personal-policy | 0/4 | 4/0 | STALE/STALE | 6/6 | RC2 | 0 |
| rename | 0/4 | 3/1 | STALE/STALE | 6/6 | RC2 | 0 |
| delete | 0/4 | 4/0 | STALE/STALE | 6/6 | RC2 | 0 |
| direct-only | 0/4 | 4/0 | STALE/STALE | 6/6 | RC2 | 0 |
| shared-contract-consumer | 0/4 | 2/2 | STALE/STALE | 6/6 | RC2 | 0 |

All 14 preserve `passes_used=6`, `max_passes=12` and exact pass-log lines; secondary readback independently compared each archive filename digest to actual archive SHA-256 and pre-reconcile ledger byte hash, 14/14 matching. Full case identities and exact command output in evidence manifests. Docs/contract/opaque asset changes also caused native repartition, so these rows are not pure dependency-isolation experiments; existing 8/8 selected tests explicitly cover split/merge. Identical tree with changed HEAD retained units but cross/final and behavioral evidence must be renewed; personal policy change without HEAD/tree movement invalidated every unit. No unsafe reuse demonstrated by these positive controls; future selective approach must test true consumer impacts, not infer semantics from unchanged fingerprints. Measured baseline opportunity: 4 units outstanding after isolated delta case instead of potentially one, but only a complete independent dependency witness may justify that reduction. No percentage improvement asserted. Timing logs record native commands, not real model reviewer elapsed time.

### Exact fixture identities (full SHAs in private raw summaries)

| Case | Base SHA | Initial candidate HEAD | Result HEAD | Result tree |
|---|---|---|---|---|
| same-tree | `3606cd0fb08a1813b3b9d2a1117ae17307c96d60` | `5f9f55e918f11f8989c178de1d138412e4ca97ba` | `c2892669b9fdecabd5e2d85caad1793577249d0a` | `c07343151de5ce9c1005a4e0c652e2ffda367133` |
| docs-unused | `3606cd0fb08a1813b3b9d2a1117ae17307c96d60` | `5f9f55e918f11f8989c178de1d138412e4ca97ba` | `7230e995f3960af6ebfa8adee993952f347a6cda` | `1651e9e57092945b1a9d661026ac1b84df7bfe44` |
| docs-consumed | `3606cd0fb08a1813b3b9d2a1117ae17307c96d60` | `5f9f55e918f11f8989c178de1d138412e4ca97ba` | `61022adaa52ed05c7be5ee5fa4debd7038da0d6d` | `20bcdd9ce7398de1f70e5a68e7b9d5abe598c9d7` |
| isolated-module | `3606cd0fb08a1813b3b9d2a1117ae17307c96d60` | `5f9f55e918f11f8989c178de1d138412e4ca97ba` | `3adc750af5579e7bc6d81948f2a5dfe65454b429` | `899944eed4eeec03d3a96b1b824f6197b5ccd188` |
| direct-transitive | `3606cd0fb08a1813b3b9d2a1117ae17307c96d60` | `5f9f55e918f11f8989c178de1d138412e4ca97ba` | `d0cd9f767b27f6852459b734efbd8d975d743280` | `0a16b904e40db9e2823c7f55ac8021d75be1e115` |
| shared-contract | `3606cd0fb08a1813b3b9d2a1117ae17307c96d60` | `5f9f55e918f11f8989c178de1d138412e4ca97ba` | `ea51ed52f13a1cf550ee77d7a04f763d853bf8a1` | `16817e6267fd9340f667e285d103abad7a9c4b6d` |
| graph-changed | `3606cd0fb08a1813b3b9d2a1117ae17307c96d60` | `5f9f55e918f11f8989c178de1d138412e4ca97ba` | `2b8bf6fc6f004559bcc3c431514dfbdd7a3d2c54` | `36b311002f05c69d5b3c157f1919685336fb7e27` |
| unknown-asset | `3606cd0fb08a1813b3b9d2a1117ae17307c96d60` | `5f9f55e918f11f8989c178de1d138412e4ca97ba` | `55ebea263dc369610a7cc2a5bd2430b4f5baff32` | `0c973af4eb72406c9a882e5bd5bfbb74f24cf79e` |
| repo-policy | `3606cd0fb08a1813b3b9d2a1117ae17307c96d60` | `5f9f55e918f11f8989c178de1d138412e4ca97ba` | `5d8780df67f60ace8d96f839384821b1efc00a3d` | `29c0660e704906ce54764347ad7206e44b22b480` |
| personal-policy | `3606cd0fb08a1813b3b9d2a1117ae17307c96d60` | `5f9f55e918f11f8989c178de1d138412e4ca97ba` | `5f9f55e918f11f8989c178de1d138412e4ca97ba` | `c07343151de5ce9c1005a4e0c652e2ffda367133` |
| rename | `3606cd0fb08a1813b3b9d2a1117ae17307c96d60` | `5f9f55e918f11f8989c178de1d138412e4ca97ba` | `37176712798277c686cfdda9f89c4ad413f2cb22` | `1e991a35d3ede04f188fd8c4b2e8ce84f2f48828` |
| delete | `3606cd0fb08a1813b3b9d2a1117ae17307c96d60` | `5f9f55e918f11f8989c178de1d138412e4ca97ba` | `1cb5a80cef43666138030415164d6f449b9748f1` | `6e5bdf8e43c0b9b00da6b050420574ad02e49364` |
| direct-only | `893588afa0fd976553ea3713e8d93be0ac45a8eb` | `4ca2692dbdab2834a3b5c5c76ea4c1bf563b901b` | `abe27cb3021b89045bf1bea82db72165461ee156` | `104319231648605c39854da337c7c46b2902c97f` |
| shared-contract-consumer | `893588afa0fd976553ea3713e8d93be0ac45a8eb` | `4ca2692dbdab2834a3b5c5c76ea4c1bf563b901b` | `adc6fd7bb3fb69693fd7bad4cc305f4b088ef56c` | `d7bdb2222cba241c4f0cbeb8094161a7baee2a85` |

## AC2: capacity, repeated review and depth controls

Published native commands used:
- `b3 guard review-inventory --base-sha <base> --capacity-feasibility --max-passes <5|6|7|12>`: read-only hypothetical local lower bound, never acceptance.
- `b3 guard review-ledger --action init --ledger-path <isolated path> --base-sha <base> --review-independence INDEPENDENT [--max-passes 12]`; native `update`, `check`, `reconcile --base-sha`, `capacity-proposal --base-sha`, `adapt-capacity --base-sha`. Actual exact argv including `new-run` and `resolve-run` in raw evidence.

| Forecast cap | Minimum | Slack | Bugbot off result | Required Bugbot result |
|---:|---:|---:|---|---|
| 5 | 6 | -1 | INSUFFICIENT | UNKNOWN |
| 6 | 6 | 0 | NO_REMEDIATION_HEADROOM | UNKNOWN |
| 7 | 6 | 1 | FEASIBLE_MINIMUM | UNKNOWN |
| 12 | 6 | 6 | FEASIBLE_MINIMUM | UNKNOWN |

All forecast calls RC0, capacity_gate_acceptance=NOT_EVALUATED; required shared budget reported UNKNOWN, not PASS. Read-only proposal before reconciled history RC2 unchanged bytes. Ordinary update max 12→13 RC1 (`LEDGER_CORRUPT`), unchanged bytes. Same exact candidate `--unit-id U01 --status REVIEWED` twice succeeds, charges 1 each (2/12, both historical pass entries). This demonstrates duplicate **recorded** successful review events consume budget, not proof repeated model dispatch occurred. Reconcile on initial incomplete working-tree witness conservatively invalidated rows (history preserved); explicit cap proposal RC2. Parent-side admission must avoid accidental duplicate dispatch before launching, not deduplicate genuine performed review charges or treat status-only equality as proof.

Actual default-cap L→XXL native growth: 4→12 units, one historical charge, before 1/12, remaining11, mandatory14, deficit3. Before growth `NO_MATERIAL_SCOPE_GROWTH` RC2. Verified growth proposal RC2 `LEDGER_CAPACITY_ELIGIBLE` (diagnostic only); native adaptation RC0 changed absolute ceiling to 32, historical charge 1, remaining31, mandatory14, slack17. Repeat adaptation RC0 `LEDGER_CAPACITY_UNCHANGED`, byte-identical ledger, no further capacity. Equivalent explicit 12-cap growth proposal and adaptation both RC2 `EXPLICIT_CAP_RESTRICTION`, bytes unchanged and cap12. Proposal did not mutate bytes; historical accounting continuity asserted. No final gate acceptance claimed.

Disposable required-Bugbot dispatch reservation: first native `--bugbot-status dispatched` RC0 `NEW`; repeated same-snapshot reservation RC2 `IN_FLIGHT` with same immutable dispatch ID. No provider execution, completion or simulated provider PASS. Existing selected active-dispatch reconciliation test complements this output. Actual `REUSED` service result not exercised here.

Observed native depth outputs (not inferred from intended case labels): XS ordinary docs and single isolated code both LOW, no specialists/L1/final, ledger not required; L four-module scenario MEDIUM with no specialist/L1 and mandatory final due size; L shared-contract mutation HIGH (native risk escalation and global invalidation); XS auth-token addition and repo policy mutation CRITICAL, security specialist and L1 required, final=true. No model execution or depth quality comparison in baseline. `review-loop/hierarchical.md` specifies LOW single fresh reviewer, MEDIUM baseline reviewer plus triggered specialist or justified skip, HIGH fresh reviewer/specialists/receipt, CRITICAL no waiver. `review-loop/convergence.md` specifies root-cause dedup, reassessment on repeated findings, coverage-growth and severity-aware stagnation, budget reserve; these are mostly orchestration guidance, not a native measure of model progress. Existing native atomic Bugbot reservation and cap semantics are hard; avoid duplicating them.

Prior actual campaign forecast at plan v2 HEAD `7bc0de22ac5c3fd9e380322da47e9cf398996f9d` against released main: M, LOW, 8 docs/369 lines, four units, scoped, LEDGER_NOT_REQUIRED, NOT_EVALUATED, personal cap5, spent0, minimum4, deficit0, slack1. Forecast only, not actual ledger or current identity after later edits.

## Scope, design constraints and measurement conclusions

- Hard: exact candidate/review snapshot and receipt validation, complete mandatory coverage/independence, unresolved finding/blocker lineage, charge log and capacity restrictions, required Bugbot fail-closed, critical no waiver. Keep cross/final freshness.
- Adaptive: independently proved unit scope/dependency closure, inventory-derived risk depth and existing verified native scope-growth adjustment; unknown dependencies, unsupported parser, contracts/assets/config, changed graph, rename/delete/repartition, stale/legacy witness all conservatively stale.
- Guidance: root-cause dedup, bounded stagnation reassessment, plan reserve/slack and select reviewer perspectives within hard obligations. No new general governance subsystem.
- Source `src/guard/ledger.rs:5999–6005` intentionally invalidates all on changed material tree; path/contract/risk-noise fingerprint and matching exact sorted file sets alone do not prove consumer closure. `src/guard/inventory.rs:216–277,733–762` heuristic quoted relative imports/stem matches, candidate-local undirected partition, not authoritative transitive dependency witness. Do not elevate heuristic to proof. Preserve exact history and explicit uncertainty. Previous v2.9.10 four claims and 6/47 history untouched; no exception transfers.
- For W2/W5 compare exact frozen fixtures, distinguish unchanged reviewed rows from re-partitioned pending rows, maintain zero unsafe reuse. Measure actual invalidated units, review charges avoided only where real observed behavior and prerequisites permit, mandatory headroom, native calls/time. Model review depth/stagnation efficiency remains unmeasured. Do not rerun unrelated suites or infer model token savings.

## Raw evidence integrity (private; do not commit artifact files)

Three probe sets, all process exits 0; 491 recorded Git/native calls: RC0 451, RC1 1 deliberate rejection, RC2 39 expected native stale/incomplete/blocked/eligibility diagnostics. No unexpected RC or failed probe assertion. 14 reconciliation cases, two forecast modes (8 forecasts), two native growth cases, four depth cases. Existing 8/8 selected tests reused independently; no additional Cargo execution. Reproducible script and full case state summaries, raw stdout/stderr/times and command argv frozen with SHA-256 below. Supplemental scripts load the first script’s helper definitions, not prior results; paths are private. Archive equality was cross-checked directly from fixture archive files.

| Artifact | SHA-256 |
|---|---|
| b3-v2911-t002.ylzy0N/evidence.jsonl | `e2dc5fa37b4b53d3201f36cfafa89ffd40c273f53200f085f695dfec38ece021` |
| b3-v2911-t002.ylzy0N/probe.py | `2421e7f445b233ee0ec70d9f05c34fde07160f446151aa3b1eea91423c9e9ff7` |
| b3-v2911-t002.ylzy0N/summary.json | `c531004097748051c5a46b489b2473092b3a1263990257e50315eb2d541fe57a` |
| b3-v2911-t002-extra.q7F0h9/evidence.jsonl | `75fc60f9dfaa19eea4cc18575b5bfbbaad5f7cc4c36ef2dcb445abf90828f29d` |
| b3-v2911-t002-extra.q7F0h9/extra.py | `6d5374558fdcbeefc4516bbe266203ae68eb34e88af4c4c40dcb1f489b8dda56` |
| b3-v2911-t002-extra.q7F0h9/summary.json | `d1d640344268e0063421fdda6f60bbd3f56cc7f3e63cff59fc85b9dc069e6689` |
| b3-v2911-t002-last.2LY7YB/evidence.jsonl | `c95c9856463d15891414fcb8c8d6db433cb1855879571d35f6c544a86903bede` |
| b3-v2911-t002-last.2LY7YB/last.py | `8d614b2491a0ab66f036c91e16765dda62a8f62479b496af47eeefdf5a8a9df3` |
| b3-v2911-t002-last.2LY7YB/summary.json | `896ea40d9bcec470e945df4c0844c85d6a2fa3856b9beacc2c8413a7c6ae309e` |
