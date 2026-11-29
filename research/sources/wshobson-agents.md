# Wshobson Agents (`wshobson/agents`)

## Source
- Repository: `https://github.com/wshobson/agents.git`
- Pinned commit: `c96b5f6552dba32e4492307493ee613581430715`
- License: `MIT` (`LICENSE`, Seth Hobson)

## Inspected Patterns
- `plugins/developer-essentials/skills/debugging-strategies/references/tools-and-techniques.md` & `plugins/agent-teams/skills/parallel-debugging/SKILL.md`: working-vs-broken differential matrices, `git bisect`, competing-hypothesis falsification.
- `plugins/skill-forge-essentials/skills/ai-debt-detector/SKILL.md`: identifying swallowed errors, missing cleanup/`finally`, and hallucinated APIs absent from lockfiles/types.
- `plugins/before-you-build/skills/before-you-build/SKILL.md`: checking the riskiest assumption before building speculative greenfield scope.
- `plugins/backend-development/skills/api-design-principles/SKILL.md`, `plugins/database-design/skills/postgresql-table-design/SKILL.md`, `plugins/developer-essentials/skills/{sql-optimization-patterns,auth-implementation-patterns,error-handling-patterns}/SKILL.md`, `plugins/python-development/skills/{python-observability,python-resilience}/SKILL.md`, `plugins/cicd-automation/skills/secrets-management/SKILL.md`: cross-stack API/idempotency, SQL indexing/migration, structured logging/redaction, bounded retry/timeout, and secret/injection hygiene.
- `plugins/backend-development/skills/{architecture-patterns,microservices-patterns,cqrs-implementation}/SKILL.md` & `plugins/application-performance/**`: heavy default Clean/DDD/CQRS prescriptions, vendor tool encyclopedias, bloated persona prompts.

## B3 Synthesis Verdict
- **ADAPT**: Concise concepts placed inside existing owners + on-demand `references/` (`debugging`, `residue-checklist.md`, `problem-solving`, `ef-core`, `api-design`, `api-security`, `nodejs-runtime`, `performance-engineering`).
- **REJECT**: Catalog sprawl, mandatory DDD/CQRS/microservices templates, vendor observability stacks, and multi-hundred-line role personas.
