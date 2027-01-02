# v2.9.11 T011 — Bounded plan fingerprint and invalidation correction

Status: **ALREADY_SUFFICIENT** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

## Source audit & evidence
Inspected `src/guard/fingerprint.rs` (`normalize_crlf` L10–16, `compute_whole_plan_fingerprint` L20–48, `push_unique_sorted` L68–86, `push_ordered_items` L88–96, `normalize_contract_fields` L152–179) and `src/guard/plan.rs` (`push_unindexed_line` L623–630, `Section::Decisions` L860–864, `Section::Tasks` L1091–1360, `compute_task_contract_fp` L3454–3560, `compute_invalidation` L4430–4575):
- `depends_on`, `scope`, `reqs`, `interfaces`, `consumed_outputs`, `watched_paths`, `claims`, `sources`, `evidence_conditions`, and `required_cases` are already whitespace-trimmed, normalized, sorted, and deduplicated.
- `acceptance_criteria` and `verification` normalize CRLF and trim outer whitespace while preserving order and internal whitespace (collapsing internal spaces would be unsafe for shell commands and exact criteria).
- `## Plan changes` / `## Decisions`, blank lines, version bumps, title/description prose, and descriptive `owner` prose are already excluded from `compute_task_contract_fp` and `compute_invalidation`.
- T004 baseline confirmed 45/45 Windows + 25/25 Linux + 5/5 owner-only plan probes: 0 over-invalidation on noncontract changes, exact affected + transitive invalidation on AC/cmd/scope/watched/shared-contract changes, and conservative `CONSERVATIVE_WIDEN` / `GLOBAL_INVARIANT_CHANGED` on unknown/global changes.

## Disposition & verification
- **Disposition:** `ALREADY_SUFFICIENT` — no production edits to `src/guard/plan.rs`; existing fingerprint schema preserved.
- **Verification selector:** `cargo test --offline --locked --test plan_intelligence selective_invalidation` (executed in Wave 4 verification).
