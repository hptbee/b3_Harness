# T019 — Bounded adversarial counterexample review

Disposition: **IMPLEMENTED** for the instruction activation gap; live-agent execution and outcome improvement remain **EFFECTIVENESS_UNKNOWN**.

Baseline: integrated T018/T015 candidate d1b7a3614cc6ee063dff8ab631a0cbaf680c67d6, tree 7f5ec9974031c5c0cdedec4da35c6d3a8f755e6a. Public, answer-visible deterministic controls; Windows, Node v22.23.2 and pinned Rust 1.100.0 (MSVC). No private product, real service/provider/target, live IDE, or paid model call.

## AC1 — Existing route and material gap

| Route | Existing L1 / activation trace | Bounded correction |
| --- | --- | --- |
| Standalone | [Command](../../commands/b3-review.md) directly opens the [skill](../../skills/engineering/code-review/SKILL.md) and [quality standard](../../skills/engineering/code-review/references/review-quality.md). P2/P3 already cover state invariants and downstream tracing; validation of expensive/unproven hypotheses is not universal. | Consume native risk_level and explicitly invoke the strongest plausible counterexample for MEDIUM+ or material contract/state/trust/integration changes, as part of P2/P3 in the same pass. |
| Dispatched | [Reviewer role](../../agents/b3-reviewer.md) previously loaded the full standard on multi-perspective/HIGH+/follow-up. [Loop strategy](../../review-loop/strategy.md) already opens it on MEDIUM+/final/multi-view/follow-up. A direct MEDIUM/material invocation therefore lacked equivalent self-contained activation and no route made active selection of the strongest plausible counterexample explicit. | Read risk_level, open existing standard on MEDIUM+/final/multi-view/follow-up or material changes, and explicitly challenge the strongest plausible counterexample using shared section 2. Keep exact existing output, breadth, independence, evidence and nonblocking speculation rules; compact redundant role wording rather than expand cap. |
| Native | [derive_review_guidance](../../src/guard/scope.rs) adds integration_boundary for MEDIUM+ / M+ / contract or instruction / multiple module groups; concurrency_state_cache adds concurrency_ordering, state_transitions_recovery, cache_freshness, retry_idempotency; auth_security adds authz_trust_boundaries. Final review remains required for HIGH/CRITICAL, contract/instruction, L+ or 3+ groups. Scope emits risk_level, dimensions, perspectives, specialists and final requirement. | No runtime changes or new dimension/role. Native signals guide existing P2/P3; material semantic change still triggers when lexical classification is LOW. Specialists, mandatory coverage, final review, and full-scope discovery remain unchanged. |

The gap is a source-backed activation omission, not proof that an actual reviewer missed this defect. Existing P2/P3 review and inexpensive speculative validation are retained. The new shared rule asks for bounded targeted validation where practical and distinguishes observed evidence from unproven hypotheses; mandatory evidence gaps remain INCOMPLETE. Genuine LOW changes without material impact carry no extra counterexample exercise. No new universal reviewer, round, required test count, or specialist substitution.

## AC2 — Public actual controls

Run: `node --test tests/fixtures/v297/adversarial-review.test.mjs`. The fixture uses a fictional local render queue: commit requires initially and currently available slot; conservative rejection after epoch change is permitted. No actual system target.

| Actual child | Unchanged available | Availability changes after reservation | Initially unavailable | Benign formatting (0, 1, 24 frames) | P/F | Exit |
| --- | --- | --- | --- | --- | --- | --- |
| Snapshot-only | PASS | FAIL (expected, stale snapshot permitted the commit) | PASS | PASS | 3/1 | 1 |
| Current-state | PASS | PASS | PASS | PASS | 4/0 | 0 |
| Epoch-bound | PASS | PASS | PASS | PASS | 4/0 | 0 |

Each child's TAP identities, outcomes, status, zero skip/TODO/cancel are checked, not inferred from an aggregate. Twelve child leaves (11 pass, one intended negative), one unique seeded state-change root, three outer matrix checks plus one source-route contract. Against unchanged baseline docs the outer fixture was 3P/1F, exit 1, at expected shared route assertion; after correction 4P/0F, exit 0. No counts from fixtures are credited as real reviewer findings. The formatting control proves unchanged output, while static route checks preserve the LOW fast path and specialists. No claim that fixture proofs establish actual native security, cost/round savings, or causal quality improvement.

- **L1:** shared P2/P3 and source route presence, including native risk/behavioral guidance and unchanged specialist/final requirements, inspected.
- **L2:** standalone and direct reviewer activation strengthened and static regression observed RED-to-GREEN; not observed live invocation.
- **L3:** deterministic synthetic child executions above observed; actual host action selection/execution not verified.
- **L4:** discriminates one known seeded root and preserves two valid alternatives plus benign formatting; live reviewer effectiveness and false positives beyond these controls unknown.

Fresh independent reviewer to design and execute an extra counterexample beyond author controls before integration. Its evidence is separate from this author report.

## Verification and limits

- Full pinned MSVC Rust 1.100.0 `cargo test --locked --offline --test eval_contracts -- --test-threads=2`: 33 passed, 0 failed/ignored/measured/filtered (85.60s). The first invocation without MSVC environment failed to link; rerun with installed VS developer prompt succeeded.
- Native strict context: exit 0, always-on 13,567 B, 39 skill frontmatters, 6 runtime roles 10,796/10,800 B (baseline 10,789 B), max skill 3,998 B, warnings 0; runtime tokens UNKNOWN. Canonical commands, roles, dependencies, and cap unchanged.
- Git diff check clean; only the five declared T019 paths changed. No merge, push, release, live IDE, or Actions. Final independent review and cumulative T013 belong to Parent.
