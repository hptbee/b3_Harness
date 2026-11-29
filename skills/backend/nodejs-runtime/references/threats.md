# Node Threat & Supply-Chain Index

| Threat | First mitigation |
| --- | --- |
| HTTP DoS / Slowloris | `headersTimeout`, `requestTimeout`, proxy limits |
| Prototype pollution | Schema parse; never recursive merge untrusted JSON onto `Object.prototype` paths |
| Malicious or stale deps | Frozen lockfile CI checks, reachability triage, staged updates |
| Inspector DNS rebinding | Never expose `--inspect` on public/shared interfaces |

## Supply-Chain & Dependency Hygiene

See `../../../engineering/refactoring/references/dependency-hygiene.md` for frozen lockfile CI checks, CVE reachability triage, and staged dependency updates.

Official: https://nodejs.org/en/learn/getting-started/security-best-practices
