---
name: b3-review-loop
description: "Run the autonomous independent review-and-fix loop until PASS, FAIL, STUCK, or cap. Not for single-pass review."
---

# b3-review-loop

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo) and run `{B3_HOME}/review-loop/strategy.md` **to completion** (gate, `STUCK`, or cap; never yield after pass 1).

- **Lean load:** skip `spec.md`, `sizing.md`, `review-loop/models.md`, and (for `XS`/`S`/`M`) `hierarchical.md` unless needed; standalone runs resolve `{RUN_DIR}` via `b3 guard new-run`/`resolve-run` under `~/.b3/state/<repo-key>/ship/runs/<id>/`, storing state in `{RUN_DIR}/review-loop/<slug>/` and proofs in `{RUN_DIR}/evidence/` (`b3 guard verify-run`/`verify-check`, `review-inventory`/`review-ledger`). Run independent unit/specialist reviews (`SHARED_READ_ONLY`) and non-overlapping confirmed fixes concurrently per `{B3_HOME}/workflows/references/dispatch-naming.md`. For 1 pass use `/b3-review`; publish only the final verified PR outcome via `{B3_HOME}/skills/engineering/pr-feedback/SKILL.md` (`pr-template.md`).
