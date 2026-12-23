# Pre-Review Implementation Convergence & Self-Check (On-Demand)

Run as the **implementer's** lightweight check after Build + Verify and **before** independent code review on `>=M` or `>=MEDIUM`-risk changes (omit on clear `XS`/`S`+`LOW` fast path). Reuse existing `AC1..ACn`, task records, verification receipts, and live context (`0` extra routine agent or full review round).

> **Boundary:** Implementation convergence cannot declare review `PASS` or substitute for independent code review (`b3-reviewer` / v2.9 review gates retain review verdict ownership).

## 1. Gap Classification

Compare the **actual candidate** (and integrated cross-task behavior when individual tasks cannot prove it) against original user intent, accepted `REQ`/`INV`, `AC1..ACn`, shared contracts, failure modes, preserved behavior, and executed evidence:

| Class | Meaning | Required Action |
| --- | --- | --- |
| `MISSING` | Required behavior or consumer wiring is absent | Implement in scope and verify before review |
| `PARTIAL` | Behavior exists but misses required cases, states, or boundaries | Complete the remaining scope and reverify |
| `CONTRADICTS` | Behavior conflicts with a requirement, invariant, or preserved guarantee | Fix root cause to satisfy contract (never silently weaken ACs) |
| `UNREQUESTED` | Additional behavior exceeds authorized scope | Verify necessity/authorization first; remove only unauthorized drift |
| `UNVERIFIED` | Required behavior lacks fresh executed proof on current candidate | Run missing check or disclose `UNKNOWN / INCOMPLETE` (never reinterpret as `PASS`) |

Resolve confirmed in-scope gaps (classifying `product_defect`, `faulty_test`, `selection_mistake`, or `infrastructure_failure` per [`build-method.md`](build-method.md); never weaken tests or ACs) and reverify the failing case plus smallest regression/valid control before handing off to independent review.

## 2. Integrated 10-Point Implementer Self-Check

Check only applicable items inline (no separate per-task report required):
1. All requested outcomes implemented?
2. Original guarantees and valid positive behaviors preserved?
3. All relevant callers, producers, and consumers connected end-to-end?
4. Important failure, retry, timeout, and cleanup/rollback paths handled explicitly?
5. Planning assumptions still valid (or selectively replanned)?
6. Key tests capable of catching the intended bug (independent expectations, not mirrored prod logic)?
7. No missed entrypoints, equivalent siblings, or parallel/duplicated invariant implementations?
8. No unnecessary layers, abstractions, caches, speculative fallbacks/compat shims, or future-proofing?
9. No obsolete code, superseded fix residue, temporary scaffolding, or stray mutations left behind?
10. Delivered candidate (`HEAD` + tree) matches the verified candidate?

Return a compact criterion-mapped handoff: criteria -> observed outcomes, evidence refs, changed scope, resolved convergence fixes, remaining gaps, `pending_shared_checks`, and relevant failure delta + log ref.
