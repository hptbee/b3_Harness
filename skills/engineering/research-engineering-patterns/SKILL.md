---
name: research-engineering-patterns
description: "Research external repos/docs, adapt/reject patterns, record research/ provenance. Not product coding or debug."
---

# Research engineering patterns

Research inputs are not the system. Method: understand, compare, adapt, personalize, verify, record. Never aggregate GitHub skill packs.

## When to use

- Adding or improving a skill, rule, or workflow from outside material; comparing engineering approaches; deciding adopt vs reject; building a provenance record

## When not to use

- Bounded feature work needing only official stack docs, local debugging/verification, “copy this repo’s skills”, or employer playbook imports

Near miss: “read React docs to implement this component” → official docs in product work; “should we adopt this public React skill pack?” → this skill.

## Procedure

Follow `docs/research-methodology.md` end to end:

1. Bound the question.
2. Collect, pin, and license-check sources honestly: pin exact external **commit SHA** (never floating branches) and verify **per-subfolder `LICENSE`** (monorepos often lack a root `LICENSE` or mix subfolder terms).
3. Compare, extract, evaluate fit for a portable personal system.
4. Adapt or reject — rewrite; never paste third-party skill packs.
5. Verify against official docs or **real-task / eval pressure-testing**, or mark `UNKNOWN / INCOMPLETE`.
6. Record provenance under `research/` using the methodology template.

Do not promote into `knowledge/`, skills, or rules until a decision is recorded and pressure-tested (`docs/system-lifecycle.md`).

## Progressive disclosure

- Method, store map, and provenance template: `docs/research-methodology.md`
- Stores index: `research/README.md`
- Knowledge vs reference vs research: `docs/knowledge-system.md`
- Constraint: `rules/evidence-and-provenance.md`

## Verification

Research is verified when adapt/reject is explicit and a check against an official spec or a real task was done **or** the gap is marked `UNKNOWN / INCOMPLETE`.

Not verified: “stars are high”, “the repo looks complete”, “we copied it”.

## Failure handling

- Source unavailable → INCOMPLETE; do not reconstruct from memory as if cited
- Single low-authority source → do not promote to a rule; at most a candidate note
- Pattern is host-specific → extract the portable part or reject; never place it in core skills
- User asks to copy verbatim → refuse the copy, offer adapted synthesis instead
