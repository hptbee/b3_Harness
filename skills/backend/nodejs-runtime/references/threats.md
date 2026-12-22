# Node Threat & Supply-Chain Index

Authority: synthesized from Node.js security advisories (`nodejs/nodejs.org` `21d5dd04`, MIT) and ECMA-262 / OWASP guidance (`mdn/content` `c67af599`, original B3 prose).

| Threat | First mitigation |
| --- | --- |
| HTTP DoS / Slowloris / JSON HashDoS | Non-zero `headersTimeout < requestTimeout`, strict body-size limits before `JSON.parse`, upstream proxy limits |
| Prototype pollution | Schema validate (`additionalProperties: false`); use `Map` or `{ __proto__: null }` for dynamic keys and `Object.hasOwn` (never recursive merge or `for...in` on untrusted input) |
| Permission Model misuse (`--permission`) | Treat as trusted-code blast-radius seatbelt (Node 22.13+/24 `--permission`; Node 20 `--experimental-permission`), never a sandbox for untrusted code |
| Malicious or stale dependencies | Frozen lockfile CI checks, reachability triage, staged updates |
| Inspector DNS rebinding / RCE | Never expose `--inspect` on `0.0.0.0` or shared/public interfaces |

## Supply-Chain & Dependency Hygiene

See `../../../engineering/refactoring/references/dependency-hygiene.md` for frozen lockfile CI checks, CVE reachability triage, and staged dependency updates.
