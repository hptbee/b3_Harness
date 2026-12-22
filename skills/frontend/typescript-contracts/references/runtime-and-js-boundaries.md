# JS & TS Runtime, Serialization, and Module Boundaries

Authority: synthesized in original B3 wording from TypeScript Handbook/`tsconfig` Reference (`0f42ac73`, CC-BY-4.0/MIT) and ECMA-262 specifications (`mdn/content` `c67af599`). Load on demand from `../SKILL.md`.

## 1. Nullish vs Falsy & Reference Semantics (JavaScript Pitfalls)

- **Defaulting without clobbering valid values:**
  - Bug: `const limit = input.limit || 20;` (`limit: 0` becomes `20`), `const query = input.q || 'all';` (`q: ""` becomes `'all'`), `const enabled = input.enabled || true;` (`enabled: false` becomes `true`).
  - Fix: `const limit = input.limit ?? 20;` (falls back **only** on `null` or `undefined`; parenthesize when combining `??` with `&&` or `||`).
- **Truthiness narrowing trap:** `if (value)` excludes `0`, `-0`, `0n`, `""`, `false`, and `NaN` alongside `null`/`undefined`. Use `value != null` (or explicit `!== undefined && !== null`) when `0`, `false`, or `""` is valid domain data.
- **Shared reference mutation:** never reuse a mutable default object/array across calls or cache entries (`const DEFAULT_OPTS = { tags: [] }; opts.tags.push(...)` mutates future callers). Return fresh objects, clone (`structuredClone` / spread), or mark shared constants `readonly` / `Object.freeze`.

## 2. `JSON.parse` / `JSON.stringify` & DTO Drift Matrix

| Value / Pattern | `JSON.stringify` / `JSON.parse` Behavior | Safe Contract Handling |
| --- | --- | --- |
| `JSON.parse(raw)` return type | Typed as `any` in TS lib; throws `SyntaxError` on bad input | Wrap in `try/catch`, bind result to `unknown`, then schema-validate |
| `{ a: undefined }` vs `[undefined]` | Object key `"a"` is **omitted**; array slot becomes `null` | Distinguish `PATCH` omitted field ("no change") from `null` ("clear value") explicitly |
| `NaN`, `Infinity`, `-Infinity` | Silently serialize as `null` | Validate `Number.isFinite(n)` before serializing numeric metrics/prices |
| Integer `> Number.MAX_SAFE_INTEGER` (`2^53 - 1`) | Silently rounded during `JSON.parse` before validators run | Encode 64-bit IDs/snowflakes and exact decimal money as JSON strings (or integer minor units within safe range) |
| `BigInt` (`123n`) | Throws `TypeError` in `JSON.stringify` | Convert to explicit string DTO field at wire boundary |
| `Map` / `Set` | Silently serializes as `"{}"` (all entries lost!) | Convert to `Record<string, V>` / `[K, V][]` or `T[]` in wire DTOs |
| `Date` | Serializes to ISO-8601 string; `JSON.parse` leaves it a `string` (`dto.createdAt.getTime()` crashes if cast with `as`) | Type wire DTO fields as ISO `string` (or transform via runtime parser into `Date`) |

## 3. Sound `unknown` Narrowing & `satisfies`

- **Object guard:** `function isRecord(v: unknown): v is Record<string, unknown> { return typeof v === 'object' && v !== null && !Array.isArray(v); }` (`typeof null === 'object'` and arrays pass `typeof === 'object'`).
- **Error narrowing:** in `catch (err: unknown)`, narrow via `err instanceof Error ? err.message : String(err)` (or check structured error codes via `isRecord(err) && typeof err.code === 'string'`).
- **`satisfies` (TS 4.9+):** `const routes = { home: '/' } satisfies Record<string, string>;` verifies excess/missing shape at compile time while preserving literal keys/values — unlike `: Record<string, string>` (widens keys) or `as Record<string, string>` (hides type errors).
- **Indexed access:** unless `noUncheckedIndexedAccess` is enabled in `tsconfig.json`, `items[idx]` and `map[key]` pretend to return `T` rather than `T | undefined`. Guard dynamic lookups at runtime before dereferencing.

## 4. Module & Runtime Boundaries (`tsconfig` & Bundler vs Node)

- **Never silently edit `tsconfig.json`** out of task scope; match existing compiler flags:
  - `verbatimModuleSyntax`: use explicit `import type { Foo } from './foo'` (or `import { type Foo }`) for type-only imports so bundlers/Node ESM never emit dead runtime imports or elide intentional side-effect modules.
  - `moduleResolution: "nodenext"` vs `"bundler"`: Node ESM requires explicit runtime file extensions on relative imports (`import { x } from './util.js'`) even from `.ts` source, whereas `"bundler"` allows extensionless relative imports for bundled apps (breaking unbundled Node ESM consumers if published as a library).
- **Browser vs Node boundary:** never import `node:*` (`node:fs`, `node:crypto`), `Buffer`, or `process.env` server secrets into modules reachable from browser/client entrypoints; share pure types (`import type`) or runtime-agnostic validation schemas across client/server packages.
