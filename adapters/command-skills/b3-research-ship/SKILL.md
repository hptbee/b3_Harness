---
name: b3-research-ship
description: "Full research-to-delivery lifecycle: discovery, verification, impl, PR, merge ($b3-research-ship). Not for read-only research."
---

# b3-research-ship

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo containing `workflows/research-ship.md`; else `BLOCKED`) and open `{B3_HOME}/workflows/research-ship.md` directly (single-hop; never copy `skills/` into a product repo) until terminal status (`PASS` | `PR_READY` | `LOCAL_ELIGIBLE_ONLY` | `MERGED_VERIFIED` | `FAIL` | `INCOMPLETE` | `BLOCKED`).

- Arguments: research request / existing plan path → run lifecycle; `resume [<run_id>]` → reconcile `{RUN_DIR}` (`b3 guard resolve-run --namespace research-ship`) with Git & source fingerprints and continue; `status [<run_id>|--all]` → read-only report.
- Provider-neutral governance: works in local Git repos (`mode=local`, `LOCAL_ELIGIBLE_ONLY`) and with the optional GitHub PR adapter (`mode=github`, `PROVIDER_UNAVAILABLE` stop on outage). Default `auto_merge: disabled` stops at `PR_READY` or `BLOCKED` unless canonical trunk policy authorizes `auto_merge`. Keep `{RUN_DIR}` under `~/.b3/state/<repo-key>/research-ship/runs/<run_id>/` via `current/<wt-key>`, `RESEARCHED != VERIFIED != IMPLEMENTED != RELEASED`, `PR_MERGED != RUNTIME_SERVED != DEPLOYED`, and continuous parallel research/verification/disjoint impl via `{B3_HOME}/workflows/references/dispatch-naming.md` with single-writer parent governance.
