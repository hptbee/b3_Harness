# Node Threat & Supply-Chain Index

| Threat | First mitigation |
| --- | --- |
| HTTP DoS / Slowloris | `headersTimeout`, `requestTimeout`, proxy limits |
| Prototype pollution | Schema parse; never recursive merge untrusted JSON onto `Object.prototype` paths |
| Malicious or stale deps | Frozen lockfile CI checks, reachability triage, staged updates |
| Inspector DNS rebinding | Never expose `--inspect` on public/shared interfaces |

## Supply-Chain & Dependency Hygiene

- **Frozen lockfiles in CI:** enforce deterministic installs (`npm ci`, `pnpm install --frozen-lockfile`, `yarn install --immutable`, or `--locked` equivalents) so builds fail on lockfile drift.
- **CVE reachability triage:** distinguish dev/build-only advisories from production-reachable code paths; verify whether the vulnerable function and untrusted input path actually exist in the app before suppressing or emergency-patching.
- **Staged major updates:** isolate major dependency upgrades from feature PRs; inspect changelogs/breaking behavior and run full test + smoke suites before merging.

Official: https://nodejs.org/en/learn/getting-started/security-best-practices
