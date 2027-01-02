# Agent evals

Roles covered: `agents/b3-planner.md`, `agents/b3-security-reviewer.md`, `agents/b3-architecture-reviewer.md`, `agents/b3-performance-reviewer.md`.

| Agent | Fixtures |
| --- | --- |
| `b3-planner` | should-trigger / should-not-trigger / near-miss (spec+plan/spec-only/plan-only vs XS inline/valid-plan reuse vs edit/approval) |
| `b3-performance-reviewer` | should-trigger / should-not-trigger / near-miss (hot-path vs copy vs architecture) |
| `b3-architecture-reviewer` | should-trigger / should-not-trigger / near-miss (design-only approach vs copy vs missing-diff) |
| `b3-security-reviewer` | should-trigger / should-not-trigger / near-miss (auth boundary diff vs LOW copy-only vs attempted reviewer edit/self-approval) |

Methods they invoke stay in skill evals.

Manual judge: `description` vs `input`. Automated runner: **not implemented**.
