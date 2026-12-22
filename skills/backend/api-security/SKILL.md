---
name: api-security
description: "API/web security: authn/authz, BOLA, injection, crypto, secrets, CSRF/CORS, mass assignment, SSRF. Not Node perf or a11y."
---

# API security

Map API findings to OWASP API Top 10 2023 IDs when claiming defects.

## When to use

- Endpoint authn/authz, IDOR/BOLA, admin vs user routes
- JWT/session cookies, CSRF/CORS, secrets, crypto primitives
- SQL/command/XSS/path-traversal injection, outbound SSRF, rate limits

## When not to use

- Event-loop / shutdown / supply-chain Node process ops → `nodejs-runtime`
- API pagination / error shape only → `api-design`
- Independent full loop → `review-loop/strategy.md` + `agents/b3-security-reviewer.md`

## Procedure

1. **Inventory endpoints:** method, auth requirement, resource ID, trust boundary.
2. **API1 BOLA:** every client-supplied ID is authorized as *this user's* (and tenant's) object.
3. **API3 Property authz:** bind explicit allowlisted DTO fields; no mass assignment or extra response fields leaked.
4. **API5 Function authz:** admin/privileged functions unreachable with standard user tokens.
5. **API2 Auth/session:** `HttpOnly`, `Secure`, `SameSite` cookies; token rotation; no user enumeration.
6. **API4 Resource limits:** rate limit expensive endpoints; bound pagination and payload sizes.
7. **API7 SSRF:** allowlist outbound hosts/schemes, resolve and block private/link-local IP ranges, disable unsafe redirects.
8. **Web, injection, crypto & secrets:** inspect SQL/command/XSS/path handling, CSRF/CORS, hashing/CSPRNG, and CI/log secret masking via `references/web-and-crypto-threats.md`. For lockfiles, CVE reachability triage, and staged dependency upgrades, see `../../engineering/refactoring/references/dependency-hygiene.md`.
9. **Evidence:** record request/response or exact code trace; severity ≠ confidence.

Rationalizations (ADAPT Trail of Bits): "small PR" and "just a refactor" do not skip authz or input checks.

## Verification

Repro unauthorized access or unsafe input attempt (isolating single identity, tenant, or role variables while holding others constant), or mark INCOMPLETE. Inspect cookie flags, CORS headers, and raw-body HMAC verify when present.

## Failure handling

- No running server → static review only, INCOMPLETE for dynamic authz
- Business-flow abuse (API6) needs domain context — label SPECULATIVE until confirmed

## Provenance

ADOPT OWASP API Top 10 2023 + OWASP ASVS/Cheat Sheets; ADAPT Trail of Bits risk-first triage.
