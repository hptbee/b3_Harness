# Skill design standard

Skills are the reusable methods of this system. Each skill solves one focused problem and is loaded only when that problem is present. Authority conflicts follow [`precedence.md`](precedence.md); activation and quality evaluation follow [`evaluation.md`](evaluation.md).

This standard applies to every skill. Catalog: [`../skills/README.md`](../skills/README.md).

## Portfolio value, ownership & pruning

- **Value bar:** A skill earns discovery budget only for a distinct reusable method, observed demand, or material risk reduction — not merely because a framework is popular or to restate facts a model already recites.
- **Single canonical owner:** One canonical skill owns each responsibility. Move specialist checklists, decision tables, or threat matrices into `references/` via progressive disclosure rather than duplicating always-loaded instructions across rules, workflows, or sibling skills.
- **Implementation preference:** Keep `existing → stdlib → native tools → custom` as the default implementation order, subject to stated requirements, and delegate mechanical checks to existing native `b3`, host, or project tools rather than writing new verification machinery.
- **Model-neutral outcomes:** Write core instructions around outcomes, invariants, observable checks, and failure handling. Never tie canonical skills to a specific model generation or create hardcoded model-specific skill variants. Remove outdated workarounds only when evidence supports the change; never equate model knowledge with reliable execution under real constraints.
- **Evidence-gated pruning & merging:** Remove or consolidate a B3-owned skill only after tracing every incoming reference, explicit invocation, host manifest/sync consumer, and unique invariant to a reachable owner (or proven coverage elsewhere). Low usage alone or an arbitrary skill-count target is never valid deletion evidence; when evidence is insufficient, mark **`DEFER`** and keep the skill intact. Never delete user-owned skills or relax safety/verification guarantees.

## Layout

```text
skill-name/
├── SKILL.md
├── references/     # optional; load on demand
├── scripts/        # optional; run, do not paste
└── examples/       # optional; concrete cases
```

Do not invent extra top-level files inside a skill unless a later standard says otherwise. Empty `references/`, `scripts/`, or `examples/` directories are omitted until they have real content.

## SKILL.md shape

Use YAML frontmatter where the host supports it:

```yaml
---
name: example-skill
description: >
  Clear description of when this skill should be activated
  and what problem it solves. Include should-not-trigger cues.
---
```

`name` is the directory name (kebab-case). `description` is the trigger surface: agents and hosts decide activation from it, so it must be specific.

The body should stay short. Typical sections:

1. When to use / when not to use
2. Procedure (the actual method)
3. Progressive disclosure (what to open next)
4. Verification
5. Failure handling
6. Portability notes (if any)

## Requirements

### Trigger quality

The `description` is the always-on discovery surface. Keep it short, specific, and task/outcome-oriented:

- Lead with **positive discriminating triggers** (the concrete problem, seam, or failure mode) written in realistic user phrasing, not only internal taxonomy names.
- Add **negative / near-miss cues** only where real overlap exists (e.g., separating general `code-review` from `accessibility`, or `database-engineering` from unrelated mentions of a database).
- **Preserve legitimate multi-skill composition:** do not artificially forbid co-activation when a single task genuinely requires two distinct methods (e.g., `api-design` + `api-security`, or `react-components` + `accessibility`).

Activation evals under `evals/skills/` classify cases as:

```text
should-trigger
should-not-trigger
near-miss
```

A near-miss is a request that looks related but belongs to a different skill (for example "review this PR for accessibility" vs general `code-review`). If a skill's description and "when not to use" text cannot separate these buckets, tighten them or consolidate overlapping skills.

### Concise instructions

The main file is the procedure, not the encyclopedia. If a section is growing past what an agent needs on every invocation, move it to `references/`. Static context caps enforced by `b3 context measure --strict` (fails CI with `exit 1` on violation): `SKILL.md` ≤ `4,000 B` and YAML frontmatter ≤ `280 B`.

### Progressive disclosure

`SKILL.md` tells the agent **when and how** to use supporting material. It does not inline all of it.

- skill `references/` — task aids: checklists, decision tables, longer how-to
- `scripts/` — deterministic helpers (lint parsers, eval runners, report formatters)
- `examples/` — worked cases, including failure cases

The agent should open supporting files only when the current step needs them.

### References (not knowledge, not research)

```text
knowledge  = what the system knows          → knowledge/
reference  = material used to perform a task → this skill’s references/ (or shared references/)
research   = where conclusions came from     → research/
```

Skill-local example:

```text
skills/frontend/react-performance/
├── SKILL.md
└── references/
    └── checklist.md
```

Prefer pointing at official docs or `knowledge/` entries over restating them. Each substantial reference should make its authority class obvious. Do not park unprocessed GitHub clones in `references/`.

### Scripts

Scripts are for mechanical work the model should not improvise. Deterministic core checks execute via the native Rust `b3` CLI (`b3 guard`, `b3 pr`, `b3 context`, `b3 sync`, `b3 install`); skill-local helpers must be host-agnostic when possible (plain shell, Node, or Python). Adapters may wrap them; they must not be the only way to apply the skill.

### Examples

Examples show shape, not a mandate to copy output. Include at least one negative or incomplete example when the skill has a known failure mode (for example a review that marked a failed test run as PASS).

### Verification

Every skill that can change or judge a system must say what evidence counts. “Looks correct” is not evidence. If verification cannot be performed, the skill must require an `UNKNOWN / INCOMPLETE` outcome.

### Failure handling

State what to do when:

- required tools are missing
- the repo under change does not fit the skill’s assumptions
- evidence is partial
- the skill is the wrong skill (hand off, do not stretch)

### Portability

Skills are portable core. Do not depend on Cursor rules, Claude hooks, Antigravity workflows/rules, or Codex-only paths. If a host needs a mapping, put it in `adapters/` and keep the skill text host-agnostic.

## What a skill is not

- Not a dump of another repository’s `SKILL.md`
- Not a catch-all “engineering everything” pack
- Not a rule (no standing constraint without a method)
- Not a workflow (no multi-role orchestration)
- Not personal taste presented as industry law (that is a profile or `knowledge/personal/`)
- Not a research source dump (that is `research/sources/`)

## Authoring checklist

Before adding a skill:

- [ ] Name is focused and kebab-case
- [ ] Frontmatter `description` encodes should / should-not trigger
- [ ] Body is concise; extras are in supporting dirs
- [ ] Verification and failure handling are explicit
- [ ] No host-specific coupling
- [ ] No company-specific or project-specific lock-in
- [ ] Provenance recorded in `research/` if the method was adapted from research
- [ ] At least a sketch of `should-trigger` / `should-not-trigger` / `near-miss` cases for later evals
