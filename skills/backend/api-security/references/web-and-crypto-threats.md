# Web, Injection, Crypto, and Secret Threats

Cross-stack security checklist complementing OWASP API Top 10 checks in `SKILL.md`.

## Injection & Path Safety

- **SQL injection:** always use parameterized queries or ORM bindings (`$1`, `@p0`, EF LINQ interpolation). Never concatenate user input into SQL; allowlist dynamic sort columns, directions, and table/identifier names.
- **XSS & output encoding:** rely on framework auto-escaping (`React` JSX text, Razor); avoid `dangerouslySetInnerHTML`, `innerHTML`, or raw HTML templates with untrusted data (sanitize with a strict allowlist like DOMPurify if rich HTML is required). Set a restrictive `Content-Security-Policy` where applicable.
- **Command injection:** execute subprocesses via argument arrays (`execFile`/`spawn` with `shell: false`, `ProcessStartInfo.ArgumentList`), never shell string interpolation (`exec`, `/bin/sh -c`, `cmd /c`).
- **Path traversal:** canonicalize paths (`path.resolve` + `fs.realpathSync` / `Path.GetFullPath`), verify the resolved path begins with `allowedRoot + path.sep` (not naive `includes('..')` checks), and reject null bytes.

## Cryptography & Secrets

- **Password hashing:** use `Argon2id` (preferred) or `scrypt`/`bcrypt` with current cost parameters; never use bare SHA-256/SHA-1/MD5 for passwords.
- **Randomness & comparisons:** generate tokens/keys/nonces exclusively with CSPRNG (`crypto.randomBytes`, `RandomNumberGenerator.Fill`). Compare HMACs, signatures, and secret tokens with constant-time functions (`crypto.timingSafeEqual`, `CryptographicOperations.FixedTimeEquals`).
- **Primitives:** use authenticated encryption (`AES-GCM`, `ChaCha20-Poly1305`) via vetted libraries; never invent custom ciphers or use ECB/static IVs.
- **Secrets & CI masking:** never commit keys/tokens or log secrets. Inject via secret managers/CI secrets, mask dynamic secret values in CI (`::add-mask::`), and redact auth headers/tokens from structured logs.

## CSRF, CORS & Webhooks

- **CORS:** configure an explicit origin allowlist; never reflect arbitrary `Origin` headers or combine `Access-Control-Allow-Origin: *` with `Access-Control-Allow-Credentials: true`.
- **CSRF:** for cookie-authenticated state-changing endpoints, enforce `SameSite=Lax`/`Strict` plus anti-CSRF tokens (or custom-header/Origin verification) and reject `GET` mutations.
- **Webhook raw-body verify:** verify provider HMAC signatures against the exact **raw request body bytes** with a replay timestamp check before parsing JSON (see `../../api-design/references/reliability-and-idempotency.md`).
