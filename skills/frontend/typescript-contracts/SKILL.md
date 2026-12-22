---
name: typescript-contracts
description: "TS/JS contracts: runtime parse, unions, narrowing, ??/JSON drift, DTOs. Not REST, tsc-only proof, or trivial .ts edits."
---

# TypeScript and JavaScript boundary contracts

Static types vanish at runtime. Validate untrusted inputs at boundaries, preserve valid falsy values, and keep types honest without type-level gymnastics.

## When to use

- Trust-boundary parsing (`fetch`/`res.json()`, `JSON.parse`, URL/form inputs, `localStorage`, `postMessage`, `process.env`, `catch (err: unknown)`)
- Replacing `any`, unsafe `as` casts, unsound `x is T` predicates, or `!` assertions
- Discriminated unions, exhaustive `never` switches, DTO/JSON wire drift (`0`/`false`/`""`, `null` vs `undefined`/absent, `Date`, `BigInt`), and ESM/CJS or browser/Node boundaries

## When not to use

- Trivial `.ts` renames, formatting, or local constants with no boundary/type risk → edit directly
- React component/effect lifecycle → `../react-components/SKILL.md`; HTTP endpoint status/pagination/idempotency → `../../backend/api-design/SKILL.md`
- Treating `"tsc passed"` as behavioral proof → `../../engineering/verification/SKILL.md`

## Procedure

1. **Runtime type erasure:** TS types and `as MyDto` casts emit **zero** runtime checks. Parse untrusted payloads (`JSON.parse`, `res.json()`, storage, env, messages) as `unknown` via a schema validator (Zod/Valibot/Ajv/repo parser) or property guards; internal callers consume parsed types without re-validating every hop.
2. **Discriminated unions:** replace optional-field bags (`{ loading?: boolean; data?: T; error?: E }`) with tagged unions and exhaustive `default: { const _exhaustive: never = state; ... }` handling.
3. **Sound `unknown` narrowing & `satisfies`:** guard `typeof null === 'object'` and dynamic index lookups (`arr[i]` / `map[k]` can be `undefined` at runtime). Base `x is T` predicates on real property checks (never internal `as`). Prefer `satisfies` (TS 4.9+) over `as` to validate shape without widening or hiding errors.
4. **Preserve falsy values (`??` over `||`):** use nullish coalescing (`??`) for defaults so valid `0`, `false`, and `""` are never clobbered by `||` or `if (!val)`.
5. **Optional, nullable & JSON wire drift:** distinguish omitted key (`k?: T`), `undefined`, and `T | null` (`exactOptionalPropertyTypes`). Guard `JSON.stringify`/`JSON.parse` lossiness (`undefined` object keys drop while array items become `null`; integers `> 2^53 - 1` round; `Date` becomes string; `Map`/`Set` become `"{}"`; `BigInt` throws `TypeError`) and never mutate shared default/cached objects ([`references/runtime-and-js-boundaries.md`](references/runtime-and-js-boundaries.md)).
6. **DTO split & restrained generics:** create/patch DTOs ≠ persisted entities; constrain generics only for real reuse.
7. **Compiler & module boundaries:** honor repo `tsconfig.json` (`strict`, `verbatimModuleSyntax` `import type`, `moduleResolution: "bundler" | "nodenext"`); never silently weaken `tsconfig.json` or leak `node:*`/server modules into client code.

## Progressive disclosure

- [`references/runtime-and-js-boundaries.md`](references/runtime-and-js-boundaries.md) — `??` vs `||`, `JSON` drift table, `unknown` guards, reference mutation, and ESM/CJS/`tsconfig` boundaries

## Verification

`tsc --noEmit` (or project typecheck) **plus** an executed runtime test proving invalid boundary payloads fail and valid falsy inputs (`0`, `false`, `""`) survive parsing/serialization; else `INCOMPLETE`.

## Failure handling

- `strict: false` repo → enforce runtime boundary guards and explicit null checks on touched paths without silently editing `tsconfig.json`; note the gap.
- Branded/conditional types → use only when preventing real domain mix-ups (IDs, units).

## Provenance

ADAPT TypeScript Handbook/`tsconfig` Reference (`0f42ac73`, CC-BY-4.0/MIT) and ECMA-262 runtime/JSON semantics (`mdn/content` `c67af599`, original B3 prose; `decision-020` & `decision-024`).
