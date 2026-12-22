# JS & TS Runtime, Serialization, and Module Boundaries

Authority: synthesized in original B3 wording from TypeScript Handbook/`tsconfig` Reference (`0f42ac73`, CC-BY-4.0/MIT) and ECMA-262 specs (`mdn/content` `c67af599`). Load on demand from `../SKILL.md`.

## 1. Nullish vs Falsy & Shallow Immutability Pitfalls

- **Defaulting without clobbering falsy values:** `input.limit || 20` turns `0` into `20` (`""` and `false` fail the same way). Use `input.limit ?? 20` (falls back only on `null`/`undefined`; parenthesize with `&&`/`||`) and `value != null` instead of `if (value)` when `0`, `false`, `""`, or `0n` is valid.
- **Shallow spread / `Object.freeze` / erased `readonly`:**
  - `{ ...defaults }`, `[...arr]`, and `Object.freeze(defaults)` are **shallow** — nested arrays/objects (`defaults.tags.push('x')`) remain shared and mutable across callers.
  - TypeScript `readonly` and `Readonly<T>` provide **zero** runtime immutability (completely erased at emit).
  - Protect nested mutable data by returning fresh objects from a factory function, cloning (`structuredClone(defaults)` or cloning nested collections), or recursively freezing static config.

## 2. `JSON.parse` / `JSON.stringify` & DTO Drift Matrix

| Value | JSON Behavior | Safe Contract Handling |
| --- | --- | --- |
| `JSON.parse(raw)` | Returns `any`; throws `SyntaxError` | `try/catch`, bind to `unknown`, schema-validate |
| `{ a: undefined }` vs `[undefined]` | Object key drops; array item → `null` | Distinguish `PATCH` omitted ("no change") vs `null` ("clear") |
| `NaN`, `±Infinity` | Silently serialize as `null` | Guard `Number.isFinite(n)` before serializing |
| Int `> Number.MAX_SAFE_INTEGER` (`2^53 - 1`) | Silently rounded during `JSON.parse` | Encode 64-bit IDs/snowflakes and exact money as strings (or safe minor units) |
| `BigInt` (`123n`) | Throws `TypeError` in `JSON.stringify` | Convert to explicit string DTO field |
| `Map` / `Set` | Silently serializes as `"{}"` | Convert to `Record<string, V>` / `[K, V][]` / `T[]` |
| `Date` | Serializes to ISO string; stays `string` after parse | Type wire DTO as ISO `string` or parse into `Date` at boundary |

## 3. Sound Narrowing & `satisfies` (TS 4.9+)

- **Object & error guards:** `const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === 'object' && v !== null && !Array.isArray(v);`. In `catch (err: unknown)`, narrow via `err instanceof Error ? err.message : String(err)`.
- **Finite keys & literal preservation:** `const routes = { home: '/' } satisfies Record<string, string>` does **not** enforce a finite required key set and leaves `routes.home` widened to mutable `string`. Use a finite key union + `as const satisfies`:
  ```ts
  type RouteKey = 'home' | 'settings';
  const routes = { home: '/', settings: '/settings' } as const satisfies Record<RouteKey, string>;
  // Enforces all RouteKey entries, rejects typos, and preserves literal '/' | '/settings' (readonly).
  ```
- **Indexed access:** without `noUncheckedIndexedAccess`, `items[i]` / `map[k]` pretend to return `T` instead of `T | undefined` — guard dynamic lookups at runtime.

## 4. `verbatimModuleSyntax`, `moduleResolution` & Runtime Boundaries

- **Never silently edit `tsconfig.json`.**
- **`verbatimModuleSyntax` (`import type` vs inline `type`):**
  - `import type { Foo } from './mod'` — erased completely; emits **zero** runtime import and triggers no module side effects.
  - `import { type Foo } from './mod'` — strips `Foo` but **retains `import './mod';` at runtime** (executing module side effects or failing if `./mod` is type-only/non-existent at runtime). Use inline `type` only when combining value + type imports (`import { makeFoo, type Foo } from './mod'`).
- **`moduleResolution: "nodenext"` vs `"bundler"`:** Node ESM requires explicit runtime extensions (`'./util.js'`) on relative imports even from `.ts` source; `"bundler"` allows extensionless relative imports (which break unbundled Node ESM consumers).
- **Browser vs Node:** never import `node:*`, `Buffer`, or server secrets into client-reachable modules; share pure `import type` contracts or runtime-agnostic schemas.
