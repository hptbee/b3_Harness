# GitHub Spec Kit (`github/spec-kit`)

## Source
- Repository: `https://github.com/github/spec-kit.git`
- Pinned commit: `f2010547121b3351e4923fe467205079e4593a32`
- License: `MIT` (`LICENSE`, GitHub, Inc.)

## Inspected Patterns
- `templates/commands/clarify.md`: repo-first local resolution before prompting, sorting minor builder defaults from material user decisions, capping interactive questions (`<= 5`) ranked by `Impact * Uncertainty`.
- `templates/commands/analyze.md`: cross-artifact scan flagging vague NFR adjectives ("fast", "robust"), untestable ACs, and bidirectional requirement-to-task traceability gaps.
- `templates/commands/converge.md` & `docs/how-to/evolving-specs.md`: completion coherence audit and incremental spec evolution without scrapping unaffected work.
- `templates/{spec,plan,tasks}-template.md`: mandatory multi-file spec scaffolding and sequential `[P]`/phase gates.

## B3 Synthesis Verdict
- **ADAPT** (`planning`, `clarification-gate.md`, `ship.md`): `<= 5` `Impact * Uncertainty` clarification triage, minor-vs-material split, vague-NFR scan, and bidirectional `REQ/INV <-> Task <-> Check` completion check.
- **REJECT**: Mandatory multi-file spec scaffolding on `XS`/`S` tasks and fixed sequential foundation barriers (`simplest-correct`, critical-path continuous dispatch).
