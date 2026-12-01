---
name: b3-research-ship
description: "Run the research-first autonomous delivery lifecycle (research, verification, formalization, optional impl, PR, merge gate). Not for lightweight read-only research."
---

# b3-research-ship

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo containing `workflows/research-ship.md`; else `BLOCKED`) and open `{B3_HOME}/workflows/research-ship.md` (`Preflight → Research Planning → Source Discovery → Analysis → Independent Verification → Formalization → [Implementation → Review/Editorial] → Branch/PR → Merge Eligibility → Post-Merge`).

- Arguments: research request / existing plan path → run lifecycle; `resume [<run_id>]` → reconcile `{RUN_DIR}` (`b3 guard resolve-run --namespace research-ship`) with Git & source fingerprints and continue; `status [<run_id>|--all]` → read-only report.
- Provider-neutral governance: works in local Git repos (`mode=local`, `LOCAL_ELIGIBLE_ONLY`) and with the optional GitHub PR adapter (`mode=github`, `PROVIDER_UNAVAILABLE` stop on outage). Default `auto_merge: disabled` stops at `PR_READY` or `BLOCKED` unless canonical trunk policy authorizes `auto_merge`. Keep `RESEARCHED != VERIFIED != IMPLEMENTED != RELEASED`, `PR_MERGED != RUNTIME_SERVED != DEPLOYED`, and continuous parallel research/verification/disjoint impl via `{B3_HOME}/workflows/references/dispatch-naming.md` with single-writer parent governance.
