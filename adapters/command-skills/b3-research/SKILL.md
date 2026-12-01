---
name: b3-research
description: "Read-only bounded question, code explanation, or trade-off research ($b3-research). Stops when answered; not for full research-to-delivery."
---

# b3-research

**Action now:** resolve `B3_HOME` (`B3_HOME` env, `.b3/home`, host global fallback, or this repo) and answer the bounded engineering question read-only.

For external pattern adoption or rejection, use the evidence and attribution method in `{B3_HOME}/skills/engineering/research-engineering-patterns/SKILL.md`. Keep the result read-only.

1. **Known target:** read the named path, symbol, or source section directly. Check existing evidence for matching revision/edition, scope and conditions before retrieving it again. Keep attribution, inference, gaps and contradictions visible.
2. **Unknown target or cross-file impact:** open `{B3_HOME}/workflows/references/context-routing.md` on demand. Reuse fresh context-cache entries and discover available tools once per relevant phase. Widen the search only to answer an unresolved question.
3. **Routing and dispatch:** Reuse a matching resolved route or run `b3 config get --route research` once with host, complexity and risk. Stay inline for a routine question unless an explicit supported preference requires a separate researcher. Open `{B3_HOME}/workflows/references/dispatch-naming.md` only for a justified model switch or independent `SHARED_READ_ONLY` work. Parent shares scope, revision and checked references once, assigns distinct unknowns, and stops overlapping investigations when evidence suffices.
4. **Stop when answered:** give the conclusion, exact evidence and remaining uncertainty. Never start implementation, publish, or initialize `~/.b3/state/<repo-key>/research-ship/` state or manifests. Open `{B3_HOME}/workflows/research-ship.md` only when the user asks for the full lifecycle.
