# v2.9.11 T046 — Cross-workflow regression matrix

Status: **VERIFIED** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

| Scenario | Covered by executed deterministic suite | Status |
| --- | --- | --- |
| A/B. Small low-risk vs small high-risk escalation | `scope.rs` `v2911_w9_w10_` + `guard_security_and_behavior` `f13_delta_manifest_` | **PASS** |
| C. Multi-file shared contract | `guard_security_and_behavior` + `review_convergence_acceptance` `v297_reconcile_` | **PASS** |
| D. Delta-only re-review & `--idempotent` replay | `scope.rs` `derive_delta_affected_modules` + `review_convergence_acceptance` `v2911_w9_` | **PASS** |
| E. Duplicate findings & `FIXED → REOPENED` regression | `review_convergence_acceptance` `v2911_w9_idempotent_reviewed_update_and_finding_reopen` | **PASS** |
| F/I/J. Blocked continuation, interrupted campaign, cross-agent handover/resume | `run_intelligence` `v2911_w12_resume_packet_emits_cross_agent_handover_fields` + `s03_` + `v2910_f10_` | **PASS** |
| G. Stale verification & required-case proof | `native_core_behaviors` `v299_verification_tiers_` + `guard_security_and_behavior` `v292_required_case_proof_` | **PASS** |
| H. Independent review & ledger accounting | Native Review Ledger `LEDGER_GATE_PASS` + `b3-security-reviewer` + `b3-reviewer` | **PASS** |
| K. Unknown dependency fallback | `scope.rs` `derive_suggested_test_targets` (`src/ui/Button.tsx` → `full`) + `plan_intelligence` `selective_invalidation` | **PASS** |
| L. Portable install, hook readiness & mandatory full release gate | `adapters_and_hosts` (40/40) + `hook_integration` (28/28) + `bootstrap_lifecycle` (15/15) + full `T048` locked suite | **PASS** |
