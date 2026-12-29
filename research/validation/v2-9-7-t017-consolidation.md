# v2.9.7 T017 — Shared-reader discovery and finding consolidation

## Observation and bounded disposition

Base: `0b708a669d66ec8ca2a053104a5136f77c0c693f` (T014/T015/T016/T021 integrated). T017 scope is six paths. Disposition **IMPLEMENTED** (instruction activation/structural contract) and **EFFECTIVENESS_UNKNOWN** (live independent reviewer behavior). No new dispatch role, gate, native parser, schema, command, dependency, pass/iteration charge or always-on bytes.

Before this change, [convergence §1](../../review-loop/convergence.md#1-review-coverage-intelligence--snapshot-s0) required collecting independent outputs before fixing, but [hierarchical L2](../../review-loop/hierarchical.md#level-2--adaptive-concurrent-unit-review) authorized per-unit Review→Fix→Verify and concurrent non-overlapping writers. A unit could write an owned contract while another observer still read it; writer partitions do not prove immutable reader references. This is a source-level activation ambiguity, not a measured live failure. L1 risk dispatch and L2 packet/specialist conditions remain; strategy now routes L2 through a frozen cohort before edits. Parent binds repo/base/target/index/working-tree/scope/dependencies and collects applicable independent discovery, including queued units, before shared changes. Critical findings are reported immediately and aborted outstanding coverage remains incomplete. Proven immutable isolated private work may overlap but publication waits. No new required reviews for low-risk single-lane tasks; existing cap and specialist policy unchanged. Drift invalidates affected approvals; moved candidates/inventory use the existing explicit native reconciliation with preserved charges, not a manual status update.

Consolidation preserves original evidence, IDs, affected locations and semantic sibling obligations; equal symptom with distinct root remains separate. Resolve conflict and prerequisite ordering before batching compatible work; preserve legitimate and optional findings distinctly, neither automatically fix nor silently discard. These are on-demand procedural rules, not an autonomous remediation engine.

## AC1/AC2 actual public controls

Run Node 22.23.2 `node --test tests/fixtures/v297/review-consolidation.test.mjs`. Actual temporary policy files are read/hashed before/after each write; both logical units read the common file while only A writes it. The synthetic fixture has known answers and does not exercise a live B3 host, native ledger reconciliation or private evaluator. Its independent expected findings and boundary assertions calibrate the procedure model.

| Control | Observed result |
| --- | --- |
| Premature shared edit | A's offset observation remains; B subsequently sees a different SHA-256 and only B3, losing two locations; mixed cohort rejected |
| Frozen cohort | 4 observations, 2 unique roots: A1/B1/B2 preserve 3 locations/evidence for offset; B3 separate limit root; B3 after offset prerequisite |
| Legitimate and optional | C1 intentional guard and C2 speculative optimization preserved; unavailable optional lane does not certify required scope; boundary expectations offset(0)=true, offset(-1)=false, limit(0)=false, limit(1)=true |
| Missing/aborted required unit | Both rejected; not complete |
| Conflicting prerequisites / absent evidence / unresolved dependency | All rejected; independent roots batch together only when prerequisites clear |
| Unpublished private write | Separate file written; common reader hash unchanged, all B1/B2/B3 returned, 2 roots retained |

Final Node TAP: **5/5 PASS**, zero fail/cancel/skip/todo. The earlier four-control run passed 4/4 before the extra positive isolation control. Distinct tests contain multiple assertions; do not count them as five actual workflow reviews.

## Native and hygiene evidence

Pinned Rust 1.100.0, Windows MSVC installed SDK; offline locked commands, native structural selector `v297_review_cohort_freeze_and_consolidation_contract`:
- RED added selector against unchanged source: 0P/1F/32 filtered, missing cohort barrier (cargo failure, test exit 101).
- GREEN after scoped changes: 1P/0F/32 filtered; mutation replacing "writer disjointness is not reader stability" with the inverse failed the exact intended assertion (RC101). Restored original bytes verified SHA256 equal and exact selector 1P/0F/32 filtered (RC0).
- Full `--test eval_contracts` 33 selected: **32P/1F**, 0 ignored/filtered (67.17 s). Existing `v293_pr_b1_minimal_sufficient_change_contracts` failed unchanged `skills/engineering/debugging/SKILL.md`: missing "redundant defensive layers". Exact rerun reproduced it; base 0b708a6 already uses "speculative/redundant guards". Outside T017 ownership, handed to Parent/T016 author; no test weakened, no whole-suite PASS claimed. Parent must re-run combined exact candidate after that correction.
- `cargo fmt --all --check` RC0; targeted `cargo clippy --locked --offline --test eval_contracts -- -D warnings` RC0.
- Native `b3 context measure --strict` RC0: 13,567 B always-on, strategy 5,197/5,200 B, zero warnings, six roles, max skill 3,998 B; runtime tokens UNKNOWN. No runtime source changes. Git diff --check RC0.
- Final fixture SHA256 `41F37BDB862404C7E6C476F27F8BDE3A446A12E51DD2D43D539F516DFEF64B67` (LF worktree).

## L1–L4 boundaries

- L1: existing S0 and dedup instructions present; frozen cohort/reader distinction and ordered root batching now explicit.
- L2: source reaches L2 before bounded fixes through strategy and hierarchical procedure; native structural evaluation distinguishes prior/mutated guidance. Actual production host activation UNKNOWN.
- L3: actual native structural selector plus public Node synthetic controls; no real agents dispatched by fixture.
- L4: demonstrated discrimination of mixed reader snapshots, missing facts, conflicting dependencies and legitimate controls in the public model. No causal first-pass quality, number of review rounds, model cost, live host behavior or real ledger freshness claim. Prior preregistered pilot unchanged. Final combined gate remains Parent/T013 responsibility.
