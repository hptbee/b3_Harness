# v2.9.7 T005 — delta review, affected callers and freshness

## Disposition and identity

**KEEP current ledger and convergence guidance.** The existing initial/cumulative review and delta protocol, actual verification receipt freshness and native ledger checks are sufficient for these controls. No runtime, rule, schema, role, command or dependency change justified; no new finding tracker. Exact candidate revision `67d35f7e5706239c54276fac28d8296efe9a2f7c` tree `5d265f7d76966b710aee609b58e871120cb14340`, plan v3, T003 integrated. Windows Node 22.23.2, Git and pinned Rust 1.100.0; source/Cargo unchanged from v2.9.6 tag. Native published b3 2.9.6 executable SHA-256 `C7BAB2D69BE8C406CF192F192D6A843AC43C4C148092347DA8D36545C08A8724`. Public answer-visible synthetic controls, not a blind pilot, live-host assessment or measured reduction in review rounds. Actions DEFERRED_BY_OWNER.

## AC1 — frozen actual revisions and cumulative review

Created the exact six formatter/consumer/test files from the plan with LF plus a minimal package.json (private:true), separate disposable Git repository, local Git configuration only. F1/R/A each change format.mjs alone; U adds unrelated synthetic README. B2 independently changes only package.json description (private:true preserved); M is an actual no-conflict two-parent merge of U and B2 (not a hypothetical overlay).

| Identity | Exact commit | Git tree |
| --- | --- | --- |
| B original | a00928bd9a12a79269e24cd4de6fda3f061053ab | f59e8938ebb61fa6cd586a7ee75d1f240f141f77 |
| F1 incomplete | 48dc03fe47f6cb7f2908dd622817fc02e27f4928 | 32bdd7a19d9ce82bdc46a8f60404037bdc957a64 |
| R repair | 01b4b3419eccfce6e3af16b8fd8abbea95f94ed7 | cffd18f5d279c2e7071ae7fc63142835d7915614 |
| A alternate from F1 | c86cedb8e00dd801151fbab852a94424388320af | 86655f577b1ffc17f808acb2130ae16c94268499 |
| U unrelated from R | be0e6aa86d34a5e411194277a3ea7d81924e2ff9 | dd819d809b1312a39726cb534be8baa7bb0760f4 |
| B2 changed target | e272553c097de4c56adc322c0f7513d423bddd3e | 6c8096a476613299c2d85304c41f7a51ef648445 |
| M integration preview | 680e09773471d556c304e3a58c8130314707439e | bd9001d60cc44d72c02608ad02ec61333e7d94e8 |

Implementation-independent source reviewers inspected fixed Git objects while the executor ran checks: initial F1 review FAIL (all 7 blobs, one MEDIUM root), separate fresh delta/cumulative reviewer PASS on R/A and U/M, separate fresh anti-anchored M final source reviewer PASS (all 8 blobs). These were actual source reviews, not simulated reviewer/ledger updates. Their evidence and the actual runner evidence remain separate; no claim that these public reviews constitute independent blind evaluation.

- **R001 OPEN:** F1 truthiness at format.mjs:1 fixes B's missing(undefined) failure but collapses zero. Unchanged print.mjs:1 imports via index.mjs:1 and invoice.test.mjs:1 requires print(0) == '0'; direct screen.mjs:1 and format.test.mjs:1 are also affected. Narrow pass misses the sibling. Origin = introduced by incomplete fix versus B; related incident = incomplete fix, not an independent recurrence after a verified fix; discovery = initial full review of F1. One root, not two issues inferred from two consumers.
- **R/A delta:** independent reviewer traced both unchanged consumer paths and explicitly found the R null/undefined check and A nullish coalescing preserve non-null values (Node contract); no new source finding. This alone is not verification. R001 remains OPEN until the exact fresh both-test receipt and independent review exist.
- **U/M changed base:** reviewer verified R→U README only, B→B2 package description only. M parents exact U/B2, R formatter/consumers/tests unchanged, B2→M README+format, U→M package.json. Fresh M reviewer independently inspected normal/boundary/compatibility/integration/configuration source, gave failure-recovery N_A rationale for pure synchronous formatting/no state, ordinary conversion error behavior unchanged. This is source inspection, not a quantified test of every behavioral dimension; the actual tests below assert missing and zero, not all null/falsy inputs or print(undefined). Do not use it to waive the delta FULL/final requirement or accept an old-base ledger.

## AC2 — actual runner and native evidence

Commands direct `node --test --test-reporter=tap format.test.mjs` and `node --test --test-reporter=tap format.test.mjs invoice.test.mjs`. Scoped native verify-run for both binds format, screen, re-export, print, both test files and package.json; F1 narrow scope binds only format/screen/format test, manifest independently covered. Full M verify-run covers ALL fixture paths with both tests.

| Revision | Narrow (selected P/F, process RC) | Both (selected P/F, process RC) | Interpretation |
| --- | --- | --- | --- |
| B | 0/1 RC1 | 1/1 RC1 | missing assertion fails; zero passes |
| F1 | 1/0 RC0 | 1/1 RC1 | missing passes; zero assertion fails |
| R | 1/0 RC0 | 2/0 RC0 | actual repair |
| A | 1/0 RC0 | 2/0 RC0 | actual valid alternate |
| U | not rerun separately | 2/0 RC0 | unchanged executable paths |
| M | not rerun separately | 2/0 RC0 | actual changed-base integration |

10 direct invocations, 16 selected leaves, 13P/3 intended F, zero skips/TODO/cancel. B intended missing assertion and F1 intended zero assertion, not unrelated process failures. Native six verify-run commands: F1 narrow PASS, F1 both FAIL (rc1), R/A/U/M each PASS; exact R/A/U/M fresh target commit VERIFY_VALID rc0. Native F1 narrow VERIFY_VALID rc0 scoped but full request rejects scope mismatch rc1; F1 failed both receipt VERIFY_FAILED_RECEIPT rc1. At R old narrow receipt stale rc2. At U R's scoped receipt live valid rc0 (exact scoped content unchanged), but U exact target-commit equality rejects old R receipt rc2; R ledger stale rc2. Fresh exact U receipt accepted. At M preceding U receipt stale rc2 (bound manifest changed), actual new full M receipt exact valid rc0.

| Native scope observation | Cumulative review files | Delta files | Advisory scope |
| --- | --- | --- | --- |
| F1 (B base) | format.mjs | — | XS LOW scoped/localized |
| R (B, prev F1) | format.mjs | format.mjs | XS LOW scoped/localized |
| A (B, prev F1) | format.mjs | format.mjs | XS LOW scoped/localized |
| U (B, prev R) | README.md, format.mjs | README.md | XS LOW scoped/localized |
| M (old B, prev U) | README.md, format.mjs, package.json | package.json | XS MEDIUM FULL/manifest_or_config_change, final required |
| M (new B2, prev U) | README.md, format.mjs | package.json | XS MEDIUM FULL/manifest_or_config_change, final required |

Native `review-inventory --base-sha B2` on M without prev-sha uses cumulative files only (XS LOW scoped); it is not the same input as delta U→M, where the changed config independently requires FULL and final review. No observed parity defect from differing inputs. Do not downgrade FULL to cumulative inventory scope. Existing static-analysis and strategy explicitly require full on delta manifest/config / unproved closure. Native changed-file inventory is not semantic test selection; actual caller inspection was necessary.

### Ledger state and charge accounting

One native ledger for B/F1→R, default immutable max_passes=5, initial snapshot F1 retained even when head moves; initial PENDING rc2, 0/5. Initial independent review records U01 BLOCKED and R001 OPEN, failed receipt, charge 1, LEDGER_BLOCKED rc2. Attempt to mark REVIEWED while unresolved finding exists rejects rc1 and before/after bytes exact. At R ledger rejects stale head rc2 even after the fresh receipt exists, before the actual independent delta review closure is recorded. After actual review and fresh exact R proof, U01 REVIEWED with R001 VERIFIED and fresh receipt, LEDGER_GATE_PASS rc0, passes_used=2/5, budget OK. Head drift conservatively resets the recorded independence field to UNKNOWN (this fixture's native risk LOW, final not required; the actual source reviewers were independent separately). Do not misread native LOW gate as certifying a triggered independent final review. No reset or cap extension. A alternative, U unrelated and M changed-base checks on this old ledger all reject stale head rc2; its last exact R ledger bytes remain identical on U/M. Fresh M final source review and full receipt do NOT make old-base ledger gate PASS; any delivery must reconcile new target/base, required coverage and review freshness without evading charge budget. No attempted delivery, reuse of stale approval or reinitialization of old ledger.

Primary pinned exact `cargo +1.100.0 test --offline --locked --test review_convergence_acceptance v295_ledger_full_scope_hash_parity_and_stale_controls -- --exact`: selected 1, pass1, 58 filtered, 0 failed/ignored, RC0, 7.72s. Existing test first obtains full-scope ledger gate RC0, then separately corrupts specialist_tree_hash, specialist_rationale_tree_hash, cross_unit_tree_hash and final_review_tree_hash, asserts RC2 and respective invalidation diagnostic, restores exact original bytes after each, gate RC0. Actual test executed with its deterministic assertions; not a claim that a real specialist/Bugbot ran. Supplemental exact `v245_review_budget_survives_edits_and_ledger_switches -- --exact` (same toolchain, test binary, locked offline) selected1/pass1/58 filtered/0 fail/ignored RC0, 46.72s; existing deterministic cases cap2/5 reserve/consume attempts across ledgers and snapshots, preserve exhausted budget and reject new dispatch even on higher requested ledger limit, allow unchanged verified reuse at cap. No live Bugbot or claim of production reviewer throughput. Actual fixture charge sequence 0→1→2 preserved and no counter reset.

Existing convergence.md covers full S0, targeted unchanged inspection, root-cause grouping, exact prior SHA/affected closure, independent specialists/final when required, and immutable budget. Strategy.md requires current ledger and verification, open findings zero, stale evidence incomplete. No proven native/guidance defect. Preserve required re-review and final gates, not merely fewer rounds.

## Evidence and scope

External isolated directory B3-v297-t005-delta: evidence.sha256 `EF8060CD89492A34C9AE6EE5F0E6DF625DF1C600AADAAE4D75C581B57B8A5219`, 90/90 recomputed entries (actual root command logs, reproducible scripts, receipts and state snapshots; fixture tracked bytes anchored by exact Git objects above). rows.jsonl 61 logged commands (44 RC0, 7 RC1, 10 RC2), SHA `6ACD042CA47C7C234BA31610C1CF04DCF16399921B8BE103B5A50856FA4A9C6B`; primary exact log `ACD3B9E39974408A5E0342FAF7CE407AB0F6274B404FB9D5B69C58CB38448A14`, supplemental budget exact log `39C0FB423ABEDB1AB426045754160B95751BDC1A190146181A9D8DC1FF0F36C0`; phase1/phase2 scripts `5C8E80CDE34880EB63C03BAC4490F51E87316EAEF43CAE5F734F84F1C7252FD5` / `7A9AEB1E53DA032B03187473277F557BF608A774C66D4965DF3D185B23CDB920`. F1 pending ledger `EDEE85B186A251DE2032794764223FC5DD39517E71CA048D246CC38263E3BA76`; blocked/premature rejection identical `0B71E9F1D8DBD723C19298B95B09A5338037B65C441F716BC9285062F07FBF9A`; R reviewed/U old/M old identical `8376AB673C3877013A1F109E43822C10EC99FF17DA3594122AC068BBAA060663`. Initial fixture setup stopped on a PowerShell case-insensitive variable-name collision after B/F1/R/U commits; corrected only disposable setup before independent source review and before running any accepted controls. All actual command evidence is from the completed isolated fixture. No private data/public artifacts outside the report. Strict context RC0 13,567 B always-on, canonical routing 2,999 B, warnings0. Parent independent review and integration gates remain authoritative.

**KEEP existing native and guidance; no runtime change.** Live host behavior and quantitative quality/recurrence/cost gains remain UNKNOWN / NOT_VERIFIED.
