# v2.9.11 T046 — Cross-workflow regression matrix

Status: **VERIFIED** on frozen expanded code candidate `1b0db3a4ee374b8a0cd1df3daa32ad2600ff672a` (`tree=714ca7352709adbfd6e157204af56852c3716308`) under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx` (`T048_FINAL_1b0db3a_v2.verify`, `VERIFY_PASS`, 755.33s; MSRV `1.75.0` `--lib` 263/263 PASS).

| Scenario | Covered by executed deterministic suite | Status |
| --- | --- | --- |
| A/B. Small low-risk vs small high-risk escalation | `scope.rs` `v2911_w9_w10_` + `guard_security_and_behavior` `f13_delta_manifest_` | **PASS** |
| C. Multi-file shared contract | `guard_security_and_behavior` + `review_convergence_acceptance` `v297_reconcile_` | **PASS** |
| D. Delta-only re-review & `--idempotent` replay | `scope.rs` `derive_delta_affected_modules` + `review_convergence_acceptance` `v2911_w9_` | **PASS** |
| E. Duplicate findings, `SEC-W12-1` fail-closed dedup & `FIXED → REOPENED` regression | `review_convergence_acceptance` `v2911_w9_idempotent_reviewed_update_and_finding_reopen` | **PASS** |
| F/I/J. Blocked continuation, interrupted campaign, cross-agent handover/resume | `run_intelligence` `v2911_w12_resume_packet_emits_cross_agent_handover_fields` + `s03_` + `v2910_f10_` | **PASS** |
| G. Stale verification & required-case proof | `native_core_behaviors` `v299_verification_tiers_` + `guard_security_and_behavior` `v292_required_case_proof_` | **PASS** |
| H. Independent review & native ledger accounting | Independent `b3-security-reviewer` (`U07` ACCEPT) + `b3-reviewer` (`U08` ACCEPT) stamped on `1b0db3a`; native ledger cap `10/12` (`deficit=2` for remaining `U05`/`U06`/`cross_unit`/`final_review`; `LEDGER_CAPACITY_INELIGIBLE: NO_MATERIAL_SCOPE_GROWTH` honestly preserved — no cap override) | **VERIFIED (GOVERNANCE_CAP_REACHED)** |
| K. Unknown dependency fallback | `scope.rs` `derive_suggested_test_targets` (`src/ui/Button.tsx`, `src/lib.rs`, `src/config.rs`, external repo → `full`) + `plan_intelligence` `selective_invalidation` | **PASS** |
| L. Portable install, hook readiness & mandatory full release gate | `adapters_and_hosts` (40/40, incl. Linux `ETXTBSY` `copied_executable_output` fix) + `hook_integration` (28/28) + `bootstrap_lifecycle` (15/15) + `T048_FINAL` full locked suite | **PASS** |
| M. R07–R09 Finding identity, multi-command zero-test/Jest, T032 reuse & T038 completion contracts | `review_convergence_acceptance` `v2911_r07_` + `guard_security_and_behavior` `v2911_r08_` + `native_core_behaviors` `v2911_r09_t032_` + `eval_contracts` `v2911_r09_t038_` + realigned T046 multi-target command (`12/12 PASS` on `37cfceb`) | **PASS** |
