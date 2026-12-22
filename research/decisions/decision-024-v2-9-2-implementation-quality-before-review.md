# Decision 024 — v2.9.2 Implementation Quality Before Review

- **Status:** Accepted (`feat/v2.9.2-implementation-quality`, based on `origin/main` `3c36f070`)
- **Scope:** Authorized task to first review handoff — one shared Build method, wrong-implementation prevention, discriminating tests, structured required-case verification proof, lightweight pre-handoff self-check/repair, three-stage regression replays, and reproducible 12-task paired pilot.
- **Ownership boundary:** Specification, decomposition, independent reviewer behavior, Cursor Bugbot priority and `off|auto|required` policy, finalization, `#102` evidence ownership/freshness policy, CI workflows, and release ownership remain intact.

## 1. Provenance of Selected Design Sources

No external checkout, vendored framework, experimental reporter, or Cargo/npm runtime dependency is required. Selected ideas were adapted into B3's host-neutral canonical core and portable Rust guard:

| Source Family | Selected Concept | Decision | B3 v2.9.2 Adaptation |
| --- | --- | --- | --- |
| Superpowers, `mattpocock/skills`, ECC | Focused RED->GREEN, observable behavior through real boundaries, cumulative diff self-checks | `ADAPT` | Placed compactly in `skills/engineering/problem-solving/references/build-method.md` and `skills/engineering/testing-strategy/{SKILL.md,references/test-quality.md}`; rejected mandatory TDD deletion rituals and per-task transcripts. |
| Oh My Codex, Oh My OpenAgent, BMAD | Evidence-based execution, selective delegation, risk-based isolation | `ADAPT` | Reused existing `dispatch-naming.md` and `ship.md` admission/isolation gates; rejected extra default agent roles or mandatory dispatch hops. |
| GSD, OpenSpec, Spec Kit | Bounded correction, task identity revalidation, acceptance comparison | `ADAPT` | Extended `build-method.md` and `implementation-convergence.md` to revalidate packet identity/scope on resume/drift and map criteria to observed outcomes without adding a second ledger. |
| gstack, SWE-bench, Aider | Failure classification, separate repair vs preservation checks, compact failure deltas | `ADAPT` | Added explicit `product_defect`/`faulty_test`/`selection_mistake`/`infrastructure_failure` triage, failing-case + smallest regression/valid-control iteration, and compact failure delta + log ref handoff. |
| `cargo-mutants`, Proptest | Optional targeted mutations (checking surviving variants for equivalence) and seeded shrinkable state sequences | `ADAPT` (opt-in only) | Kept out of the default path in `testing-strategy/references/test-quality.md`; zero mandatory Cargo/npm dependencies added. |

## 2. Architectural Decisions

1. **One shared Build method (`references/build-method.md`), zero always-on context growth:** Referenced once from `problem-solving/SKILL.md` Build step; omitted on clear `XS`/`S` `LOW` fast paths. `b3-implement` and its command-skill adapter retain the direct `problem-solving/SKILL.md` path; Ship Build applies equivalent obligations inline and in admitted workers; Research Ship inherits them only at authorized Phase G while `research-only` stays read-only on product code; `debugging`, `refactoring`, and `b3-fixer` reuse applicable checks strictly within existing scope and permission boundaries.
2. **Portable structured required-case proof (`src/guard/test_proof.rs`):** Separates command exit 0, explicit required-case execution, and AC proof. Supports `node-test-events` (Node native `node:test` pilot) and runner-neutral `b3-test-results-v1` consumed from same-run captured output (before short output is discarded) or an auto-cleaned temp file (`B3_VERIFY_RESULTS_PATH`), with zero duplicate execution, zero permanent raw logs, zero stdout guessing, and backwards-compatible optional `b3-verify-v1` metadata (`proven_cases_format`, `proven_cases`, `proven_cases_sha256`, `status=UNPROVEN`, `failure_kind=case_unproven`, `unproven_reason`). Preserves plain command receipts for lint/build/non-test probes, `#102` ownership/freshness, and legacy plans/packets without `required_cases`.
3. **Optional `b3-implementer` role (Arm C) — DEFERRED / NOT ADDED by default:** No dedicated `agents/b3-implementer.md` role is added. Arm B achieves shared Build obligations and deterministic required-case proof with `0` added dispatches and `0 B` added always-on context. Arm C may only be reconsidered if paired live-host trials demonstrate measurable incremental benefit over Arm B in correctness, ownership, or total cost without increasing dispatch count.
