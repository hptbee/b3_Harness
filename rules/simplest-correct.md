---
type: rule
strength: strong
scope: architecture
source: synthesized
authority: high
---

# Simplest correct solution

Strong guideline: prefer the **simplest architecture meeting stated requirements** over speculative layers, buses, or service splits.

Do not adopt Clean Architecture, CQRS, microservices, or mediators by default; extra architecture needs a **named requirement** (scale, isolation, team boundary, consistency, compliance, security, portability) recorded in notes. Not shortest function bodies (`engineering-principles`).

Method: `skills/architecture/simplest-correct/SKILL.md`. Safety/correctness wins (`docs/precedence.md`).
