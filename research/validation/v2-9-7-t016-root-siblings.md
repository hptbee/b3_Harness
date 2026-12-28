# v2.9.7 T016: semantic root and sibling remediation

Baseline: `65a187de37ab345bd6878e9b221cc76bfb65182f` (public source and isolated worktree). Disposition: IMPLEMENTED (bounded instruction activation gap); actual agent remediation effectiveness UNKNOWN.

## Historical evidence and route audit

The merged Git diffs are evidence of separate corrections, not evidence of why earlier agents missed them or what they would have done under changed instructions.

| Merged PR/commit | Concrete behavior corrected | Relation |
| --- | --- | --- |
| #149 `2308de2690234be7c700ab268a3dc45427505fd5` | Grader accepted present/unique declared third or later witness records without requiring terminal pass/fail. Added all-specs observation across the full stages and tied validity to it. | Replay evidence must represent actual execution. |
| #151 `3ffcffa783b48baf4182b228af0c7b82014704e7` | Narrow detection was inferred from not passing the original case; missing invocation, wrong assertion failure or inconsistent stream must yield null, not detection. Full preservation metric now requires trustworthy stream and exit. | Related evidence invariant, distinct metric mechanism and trigger; not simply another copy of the #149 predicate. |
| #152 `bc87f8f5` | Marker/file/summary contamination, suite hook failures vs aggregation, incomplete/process-inconsistent streams, clean narrow evidence and unique valid receipt counting. Also repaired manifest arm definitions, rotating order, duplicate parsed identities, and source path identity. | Stream/suite/exit validity strengthens the shared execution-evidence contract, while manifest design, case identity, and metadata accounting are distinct mechanisms; preserve compatible controls. |
| #153 `46d9a78bd2dbb66b3704fdc1f1495f03b7a062de` | Terminal summary consistency previously allowed a false success flag even with no observed failure; now requires success iff no observed failure (including cancelled/suite failure). Also corrected unrelated source/installation guidance. | Related predicate at terminal summary boundary, not reason to blanket change all truthy checks; unrelated docs are independently scoped. |

At baseline, the canonical review-quality §5 already names invariant, cause, trigger, affected paths, controls and all nine sibling surfaces. The loop's convergence §3 references it, strategy Fix+Verify directs a nine-surface sweep and selects fixer or reused implementation agent, PR resolve routes via PR-feedback and fixer, and Ship/Research-Ship use the review/Ship gates. Debug command routes directly to the debugging skill (without starting Ship or a loop); the direct skill only told it to inspect affected siblings sharing the broken invariant. Fixer reported unowned siblings but did not name the evidence/disposition boundary for valid lookalikes or unresolved semantics. The canonical sweep did not explicitly distinguish a proven distinct contract from similar spelling or require disposition for each candidate sibling. This is an instruction-level activation gap, not a lack of the nine-surface discovery mechanism.

Changes: canonical §5 records contract/root/trigger/location and dispositions (confirmed in-scope, proven valid lookalike, unresolved/unowned to Parent), no spelling inference or blanket patch. Fixer and standalone debug explicitly apply those dispositions; standalone debug returns unresolved items to Parent/requester. The nine surfaces remain canonical and linked; no new scanner, global state, mandatory review turn, role, scope expansion or pass budget changes. Reviewer remains read-only; worker cannot edit/close unowned or unresolved work. Distinct defects and each affected path retain independent verification.

## Public controls

Exact selector: `node --test tests/fixtures/v297/root-cause-siblings.test.mjs` on Node v22.23.2. Four paths x six independently specified values gives 24 witnesses per variant; this is a synthetic known-answer control, not 24 independent roots/tasks. Three reader offsets permit zero; page size must be positive. The baseline uses identical falsy checks on all four, so the page-size occurrence is a valid lookalike.

| Variant | Passed / 24 | Exact remaining mismatches |
| --- | --- | --- |
| Baseline | 21 | direct/reuse/alternate reader at 0 |
| Root-only | 22 | reuse/alternate reader at 0 |
| Blanket | 23 | page size at 0 (fix-induced regression) |
| Semantic | 24 | none |
| Compatible alternate | 24 | none |

The mock disposition rows distinguish owned confirmed defect, unowned confirmed sibling, unresolved semantic scope, and proven valid lookalike. Both unowned and unresolved return to Parent; no native automation claim. Independent expected values also include positive integers, negatives, absent and false, with distinct alternative implementation.

The new structural assertions executed against untouched source before editing: 5 PASS / 1 FAIL, specifically canonical missing "confirmed in-scope". After patch 6/6 PASS, no skips or cancellations. During refinement, one fixture-only regex syntax error was corrected and re-run 6/6 PASS; this syntax error is not the intended RED. Initial uncompressed wording hit the existing agents total context cap (10,910 > 10,800); compaction retained all semantic clauses and the strict gate then returned zero warnings.

Native strict context using the existing compiled v2.9.7 context executable (context source unchanged by T016): 13,567 B always-on, agents roles 10,728 B, max skill 3,983 B, warnings 0, runtime tokens UNKNOWN. Final combined candidate must rerun native strict context and T013 gates.

## Evidence boundary

- L1: Canonical instruction and all nine surfaces retained; explicit semantic dispositions added.
- L2: Static route wiring asserted and observed missing clause prior to edits; no live host workflow activated.
- L3: Public Node fixture/route assertions executed, including exact negative and alternate behavior; no agent-generated remediation lifecycle claimed.
- L4: Bounded deterministic discrimination of incomplete/overbroad versus semantic changes; does not prove fewer escaped defects, review loops, false positives or real-world agent quality. No private source or blind evaluator exposure, no live IDE, no release claim.
