# Rejected: Mandatory Spec Artifacts, Duplicate Skill Sprawl & Ceremony Bloat

Evaluated during WS1–WS8 synthesis (`2026-11-29`) and refined in the WS-G portfolio reassessment under B3 Core Value (*Maximum Engineering Quality × Maximum Safe Parallelism × Minimum Necessary Context × Minimum Total Cost per Verified Result*):

1. **Mandatory Multi-File Spec Engines for Every Task (`github/spec-kit@f201054`, `Fission-AI/OpenSpec@bf31e0b`):**
   - Reject mandatory `spec.md`/`plan.md`/`tasks.md` scaffolding on `XS`/`S` work, phase-locked sequential foundation barriers, and separate `<context>` prompt injection CLIs. B3 uses proportional adaptive planning (`planning` + `specification-engineering` + `clarification-gate.md`) and continuous critical-path scheduling; `specification-engineering` explicitly supports spec-only requests without mandatory `spec.md` files.
2. **Duplicate / Colliding Skill Sprawl (`wshobson/agents@c96b5f6`, `mblode/agent-skills@56bf97e`, `cdvel/architecture-skills@fb1be75`):**
   - While WS-G removed the arbitrary "1 new skill only" cap and approved 4 non-overlapping canonical skills (`specification-engineering`, `database-engineering`, `observability-reliability`, `concurrency-safety`), we **reject** new standalone skills that collide with existing failure modes, triggers, or agent caps:
     - `system-architecture` (`DEFER` / `REJECT NEW` — would collide with `simplest-correct` failure modes and the `8,500 B` agent cap; `IMPROVE` `simplest-correct/SKILL.md` in place).
     - `dependency-management` (`REJECT NEW` — handled as shared `REFERENCE` `skills/engineering/refactoring/references/dependency-hygiene.md` moved from `nodejs-runtime/references/threats.md`, linked from `refactoring`, `api-security`, `threats.md`, and `static-analysis.md`).
     - `application-verification` (`REJECT NEW` — would collide with `verification` triggers; `IMPROVE` `verification` + `references/runtime-verification.md` + `testing-strategy`).
     - Standalone `tidy` / `test-audit` / `agent-ready-repo` / codebase gardening skills (`KEEP` `0 B` via `refactoring` + `residue-checklist.md` + `static-analysis.md`).
3. **Architecture Astronautics & Doc-Gen Ceremony (`wshobson/agents@c96b5f6`, `cdvel/architecture-skills@fb1be75`):**
   - Reject default Clean/Hexagonal/DDD/CQRS/microservices templates (`rules/simplest-correct.md` requires named scale/boundary requirements), 19-section `ARCHITECTURE.md` / glossary pipelines, and 14-field YAML ADR ceremony.
4. **Dogmatic / Host-Coupled / Persona Bloat (`obra/superpowers@22f0b46`, `cursor/plugins@4d5593e`):**
   - Reject mandatory TDD delete-code rituals (`decision-005` / `reject-tdd-iron-law-default.md`), 1000-LOC mechanical blockers (`LOC` alone != overengineering), host-locked polling loops (`ralph-loop`, cron PR babysitters), multi-hundred-line persona prompts, and un-licensed sub-plugins lacking verifiable `LICENSE` provenance.
5. **Direct Unchecked `static-analysis.md` / `b3-reviewer` Coupling:**
   - Reject stripping self-contained digest/baseline guards from `b3-reviewer.md`/`b3-fixer.md` or coupling `static-analysis.md` into `simplest-correct`/`b3-architecture-reviewer.md`.
