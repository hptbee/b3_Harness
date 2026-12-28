# v2.9.7 T022 — Review capacity proposal (partial)

**Disposition:** PARTIAL — native read-only proposal supported; owner-authorized native amendment application BLOCKED. No capacity increase, waiver, new human approval mechanism, or actual campaign ledger mutation is authorized by this result.

## Source characterization and decision

- Baseline: f2601fd31d390322fee367b9de7db64341f0dc98. Existing ledger initialization computes the scope default, update rejects a higher cap, reconciliation retains cap, and digest-linked predecessor validation rejects any increased cap. Existing exact-cap completion and sticky EXHAUSTED behavior remain unchanged.
- Worktree ownership (RunWriteAccess::OwnerOnly) is not human ownership: its contract is the active owning worktree or Parent, not an authenticated person. Repo-local policy/config, PR author strings, rationale, hashes and agent-accessible GitHub credentials cannot establish independent human approval. Existing CRITICAL specialist waivers are disabled without trusted owner approval; native merge-policy approval has a distinct operation-specific scope.
- No established native human-owner amendment credential/verifier was identified. A general approval framework, config-based permission escalation, or a caller-supplied confirmation flag would violate the authorization boundary. Require separately approved owner-controlled enrollment and an independently reviewed verifier that the implementation agent cannot invoke or impersonate to manufacture approval. Any future apply transition must revalidate exact revision, prior raw ledger and historical chain, policy, inventory and authorized bound atomically under existing lock order; preserve all charges, findings, blockers, receipts, independence and exhaustion state. None of that future application is implemented or represented as verified here.

## Supported native advisory

`b3 guard review-ledger --action capacity-proposal --ledger-path <active> --base-sha <exact-base>` (optional exact recorded target ref) is an advisory, not a writer. It returns RC2 OWNER_AUTHORIZATION_REQUIRED and applied=false; a valid proposal never returns LEDGER_GATE_PASS.

- Validate exact raw ledger and full digest-linked history (normal history integrity checks preserved), existing frontier and oldest archived snapshot. Reuse existing native inventory under current policy for both immutable committed snapshots. Require clean exact current HEAD (including a clean working_tree target with matching snapshot tree), compatible ancestry and exact reconciled candidate/policy fingerprint. Reject missing/unreproducible history, partition mismatches, stale or dirty identity and invalid policy.
- Genuine scope growth requires increased size or unit count and an increased normal default. Propose at most the actual current-scope default, never an arbitrary amount. Existing cap remains unchanged; reject no growth, already-sufficient/higher cap, explicit cap reductions observable in the archived history, undercharged accounting, or exhausted budget. Shared Bugbot configured or persistent coordination present means UNKNOWN, not presumed capacity.
- Report prior/current native inventory, current cap/spend, remaining local charges, current local minimum pending unit/cross/final charges (required cross/final obligations derived from effective current native guidance and historical explicit obligations even if recorded N_A/absent; lower bound, not review rounds or complete gate evidence), deficit, proposed cap/additional/remaining and planning slack. Bind the proposed tuple to exact repo, ledger path and bytes, history, current candidate tree/hash/base/target and current policy identities.
- Observe twice without acquiring a write lock, creating snapshots, changing pointer/ledger/archive, or publishing anything; changing observations reject STALE. A proposal is not an executable approval. No amendment action, capacity mutation, positive applied-amendment tests, or gate waiver exists. Full T022 remains blocked on trusted human authorization design/enrollment and apply acceptance.

## Local discriminating verification

Pinned Rust 1.100.0, Windows x64 MSVC, offline/locked, isolated detached worktree and target. An initial attempt did not execute tests because the linker was not on PATH (RC101); after initialization of the installed Visual C++ x64 environment, the focused selector passed. The initial implementation local run (before independent-review remediation) was:

```text
cargo +1.100.0 test --offline --locked --test review_convergence_acceptance v297_ -- --nocapture
```

10/10 PASS, 0 failures/ignored/measured, 59 filtered, RC0, 52.47 s. This includes the two new proposal tests and eight pre-existing v2.9.7 reconciliation tests:

- v297_capacity_proposal_preserves_ledger_and_requires_owner_authorization: L to XXL, preserved prior charge/pass log and exact active/archive directory bytes, actual count-derived bound, deterministic repeated RC2, mutation flag rejection, ordinary forbidden cap increase, stale dirty/target/history controls and incomplete native check.
- v297_capacity_proposal_rejects_non_growth_exhaustion_and_shared_constraints: unchanged reconciliation/no growth, XL to XXL, enabled and persistent shared Bugbot constraints, later explicit reduction, and exhaustion all distinguish eligibility correctly and preserve bytes.

Native log SHA256 486E946D91516E1D27EAACA12FCC8AF391512D8862A94690F65800DEC3E1030D. Formatting and Clippy all-targets warnings denied returned RC0; strict context returned RC0, always-on 13,567 B, zero warnings. These are historical isolated initial implementation results, not current post-review results or final exact-candidate T013 receipts. Actual application-positive cases remain NOT_VERIFIED, not silently omitted or represented as PASS.

## Independent review remediation (F01, plus coverage controls)

- Confirmed F01 (MEDIUM): ordinary native update accepted N_A for mandatory cross-unit and final review metadata without a charge. A disposable direct-CLI L→XXL fixture had 12 actual units, cap 12, spent 0; initial proposal reported minimum 14 and deficit 2. After the native N_A update returned RC0, the initial proposal incorrectly reported minimum 12 and deficit 0 (RC2 still, no cap changed). Native gate remained incomplete. Original reproduction JSON SHA256 05AD72FC9469071B5CCF3DE61CF2ADFF2478D4737CDCD49965405658A7729A6A.
- Smallest correction scoped to proposal: reuse current exact inventory and native effective guidance (recorded/live risk and signals/contracts) for required cross/final obligations, and retain explicit applicable cross/final recorded in every digest-validated predecessor. An N_A or absent required field adds the outstanding charge to the local lower bound; do not change ordinary reconciliation/update, elevate metadata, clear a blocker or spend a charge.
- Same exact contradictory fixture after correction returned RC2 OWNER_AUTHORIZATION_REQUIRED/applied=false, minimum 14, deficit 2, planning slack 18. The active ledger SHA256 remained 7D15A6D7DEB7CCEDD34D7B4437A79BA03BC9DE937A9A63BB5D5468299103E11E before and after proposal. Post-fix reproduction JSON SHA256 DA56628AB3D19D068C2ADBCE72778DA363D1D47FA4C283521E333F3D9EAEED11.
- Added focused native controls: actual N_A mutation with preserved minimum and exact active/history bytes, clean HEAD movement after reconciliation (even same tree) and valid Bugbot-off config drift both rejected stale, restored candidate remains eligible, and a genuine same-class XXL native-unit growth case with actual default formula, unchanged bytes/cap. Three proposal selectors passed (3/3; RC0, 17.89 s; 67 filtered).

Final isolated post-review suite: same pinned Rust command above, 11/11 PASS (three proposal controls and eight existing reconciliation controls), 0 failures/ignored/measured, 59 filtered, RC0, 53.03 s; raw log SHA256 5ACFB326166CE1C29D825C456B10F34364B437A168CBC0DC3A34496ACD917432. Formatting RC0, all-target Clippy warnings denied RC0, strict context RC0 (13,567 always-on bytes, zero warnings). These results replace the earlier isolated implementation results as current local evidence; they are not full T013 exact-candidate results.
