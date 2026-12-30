# v2.9.9 T020 — PR readiness attribution

Baseline 09d4bccad481142bc1c2b6d3ecf195d2b4330b29, tree
999a0be89cd3fd3b9e2b8673bdc210fa136d75cc, after T012/T016/T019.
Tested source/test/template tree before this report:
4b7b396e25953a3eeb40514f17f42a6ce7ebd9c9 (isolated cloud clone).

## Finding and actual characterization

Existing merge-policy-check is a read-only first-blocker authority;
run-check is a local evidence/status observation, not provider or owner
approval. However, all four successful premerge manual-review routes
returned the same PR_READY RC2 line regardless of whether the provider
was read, a target/base was actually bound, local receipt evidence was
validated, or hosted CI was optional and unknown.

Actual paired disposable native baseline: local-only exact target/base/HEAD
and mock GitHub PR42 (optional hosted CI UNKNOWN, mergeable null) both
returned RC2 and byte-identical stdout:

    PR_READY: auto_merge=disabled

Used existing T012 Linux executable SHA-256
b80f4440aa4734e12eb095c2af1dda5c6b0a13371a2d38d93f60b9a3da728903.
Git comparison from c7ffaca4 to the current baseline verified no changes
to merge_policy.rs, pr/verify.rs, cli.rs or scope.rs. These fixtures
require no review/CI, so intervening ledger changes were not exercised.
Mock provider served deterministic local JSON, no real network read.
No production defect in gate acceptance claimed: this was an actual
missing information/attribution gap.

## Minimal correction

- Keep historic PR_READY prefix and RC2, all prior first-blocker paths
  and MERGE_AUTHORIZED RC0 behavior unchanged; never infer merge authority.
- Four premerge PR_READY paths append only observations already acquired
  by that branch. Local mode identifies provider/hosted CI/mergeability
  as NOT_CHECKED, actual bound target anchor/SHA and HEAD/ref where
  available, UNKNOWN when unbound, required vs optional local CI and
  actual validated local evidence. GitHub mode attaches observed PR
  identity, exact checked target and HEAD, ref, required and observed
  hosted CI, and mergeability including UNKNOWN; local CI is NOT_CHECKED.
  Provider READBACK is an observation, not proof of mergeability or
  complete provider authority. Both explicitly say merge_authority
  NOT_GRANTED. Bounded token rendering declines unsafe/empty values
  rather than allowing unsanitized multi-field output; no additional
  provider read, policy evaluation or Git query.
- Hook behavior, current gates, release status classification, ledger
  accounting and all mutation/authorization boundaries remain unchanged.
  No new CLI/slash/schema/runtime, no aggregation of unknown observations.
- PR template includes internal-only summary guidance before expensive
  gates, composing existing run-check, diff-scope/review-inventory,
  current receipts, native ledger/forecast, merge-policy and provider
  readback, actual CI/platform requirements and evidence, owner decision
  and next blocker/action. CANDIDATE_READY is local only; PR_READY RC2
  is not merge authorization. No assumption of hosted CI/macOS PASS
  or optional status without actual applicability policy. Existing
  capacity-proposal is read-only where applicable; reconcile is a writer,
  not implicitly invoked by reporting. Shared/unknown capacity remains
  UNKNOWN. Public PR content remains tool-neutral and remote writes
  require explicit authorization; no internal evidence/paths in public
  text. Consolidated redundant template wording without dropping these
  constraints.

Template bytes 4604→4514 (-90). It is on-demand only and not part of
the capped ship/research template+resume aggregates. Those are unchanged:
ship 3471+2526=5997/6000; research 4141+3431+4399=11971/12000.
No always-on files, context limits or dependency changes. Full strict
context remains an integration gate (unrelated static-analysis budget
work is T021 scope).

## Actual corrected evidence

Matched direct correct-source native observations on the same disposable
fixture (local before origin re-added, then mocked provider) both RC2.
Local exact target/head and provider not checked:

    PR_READY: auto_merge=disabled mode=local provider=NOT_CHECKED target_anchor=refs/heads/main target_sha=e7af0b97279a768d231b0e8eb706e2c4a046248f head_ref=refs/heads/feat/readiness head_sha=5b80cb45ee6b478be2a35686113d7e7d92077b75 hosted_ci=NOT_CHECKED mergeable=NOT_CHECKED local_ci_required=false local_ci=NOT_REQUIRED merge_authority=NOT_GRANTED

Mock GitHub, optional UNKNOWN CI and unknown mergeability:

    PR_READY: auto_merge=disabled mode=github provider=READBACK pr=octo/t020-fixture#42 target_ref=main target_sha=e7af0b97279a768d231b0e8eb706e2c4a046248f head_ref=feat/readiness head_sha=5b80cb45ee6b478be2a35686113d7e7d92077b75 hosted_ci_required=false hosted_ci=UNKNOWN mergeable=UNKNOWN local_ci=NOT_CHECKED merge_authority=NOT_GRANTED

Pinned Linux x86_64 Rust/Cargo 1.100.0 (rustc 0ef1bc386), private
incremental target max 2 jobs, offline/locked. Actual command:

    cargo test --locked --offline --test merge_policy_security -- --exact v299_t020_pr_ready_attribution_preserves_gate_boundaries v29_g4_github_pr_disabled_enforces_review_ledger_when_review_unknown v29_r003_local_disabled_feature_branch_rejects_narrow_intermediate_ledger_when_base_omitted merge_policy_empty_required_paths_allows_scoped_receipt_while_verify_check_still_rejects_empty --test-threads=1

Actual RC0 **4 passed, 0 failed/ignored/measured, 27 filtered**, 12.30s
test execution, wall 76.007s including 63s build. New paired control
covers local exact and unbound target; head mismatch; actual valid
local receipt vs no hosted observation; provider exact optional
UNKNOWN vs required UNKNOWN and FAIL; live base drift; unavailable
provider RC2 distinct from PR_READY; stale local receipt blocks.
Existing required-review selector checks missing ledger, legacy explicit
caller PASS compatibility, valid bound ledger, then native disposable
budget exhaustion blocks with ledger_check_failed/budget exhausted and
bytes unchanged by the gate. Existing local selector rejects stale or
narrow intermediate evidence against required full base; scope sibling
retains local receipt coverage rules.

Scoped lint initial cargo-clippy proxy requested default rustup sync;
interrupted RC130 before lint result, logs retained. No source/test
change. Existing installed pinned cargo-clippy with explicit
RUSTUP_HOME/toolchain, offline:

    cargo-clippy clippy --locked --offline --lib --bin b3 --test merge_policy_security -- -D warnings

Actual RC0, wall 25.362s. Pinned fmt --all -- --check and staged diff check
RC0. No full suite or duplicate suite.

Native corrected binary SHA-256
41c7960209b0bed7466037247c7c637588a8008c4cd737bf5ea00019756c45f9.

Private durable evidence archive V299-T020-4b7b396-cloud-evidence.tar.gz:
SHA-256 4c43344c09f28eb7f9623ef4668a8c087b75119d55e8fcf9875257d293838a66,
manifest SHA-256 511c9cb725a37aaa8be52e5bb625363324efe542c6ee61478d0acb6f8c7049e4,
33/33 manifest entries verified. Exact source patch, commands, identity,
fixture inputs, raw original/fixed provider/local outputs, test/lint
stdout/stderr and RCs, interrupted lint history retained.

## Readiness boundary

This scoped Linux verification and independent review of the report do
not constitute final version release readiness, Windows/macOS/hosted
CI execution, actual campaign ledger acceptance or owner approval.
No real PR, ledger or provider mutation. Required missing evidence
remains a blocker; optional/deferred status must be grounded in the
actual scoped policy and owner decision, not created by this output.
