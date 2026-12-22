---
name: typescript-contracts
description: "TS/JS contracts: runtime parse, unions, narrowing, ??/JSON drift, DTOs. Not REST, tsc-only proof, or trivial .ts edits."
---

# TypeScript and JavaScript boundary contracts

Static types vanish at runtime. Validate untrusted inputs at boundaries, preserve valid falsy values, and keep types honest.

## When to use

- Trust-boundary parsing (`fetch`/`res.json()`, `JSON.parse`, URL/form inputs, storage, `postMessage`, `process.env`, `catch (err: unknown)`)
- Replacing `any`, unsafe `as`, unsound `x is T` predicates, or `!` assertions
- Discriminated unions, exhaustive `never`, DTO/JSON wire drift (`0`/`false`/`""`, `null` vs omitted, `Date`, `BigInt`), shallow-copy mutation, or ESM/CJS boundaries

## When not to use

- Trivial `.ts`/`.js` renames, formatting, or local constants → edit directly
- React lifecycle → `../react-components/SKILL.md`; HTTP contracts → `../../backend/api-design/SKILL.md`; Node loop/streams → `../../backend/nodejs-runtime/SKILL.md`
- Treating `"tsc passed"` as behavioral proof → `../../engineering/verification/SKILL.md`

## Procedure

1. **Runtime type erasure:** TS types, `readonly`, and `as` emit zero runtime checks or immutability. Parse untrusted payloads as `unknown` at entrypoints (repo validator or guards); internal callers trust parsed types.
2. **Discriminated unions:** replace optional-field bags (`{ loading?: boolean; data?: T }`) with tagged unions and exhaustive `never` checks.
3. **Sound narrowing & `satisfies`:** guard `typeof null === 'object'` and dynamic indexing (`arr[i]` can be `undefined`). Base `x is T` on real checks. Use finite key unions with `as const satisfies Record<K, V>` when required keys and literal/readonly values matter (`satisfies Record<string, string>` enforces neither).
4. **Falsy values & shallow copies:** use `??` (not `||`) and `!= null` so `0`, `false`, `""`, `0n` survive. Spread (`{ ...o }`) and `Object.freeze` are **shallow** — isolate nested mutable arrays/objects via `structuredClone` or fresh factories.
5. **Wire drift & modules:** distinguish omitted (`k?: T`), `undefined`, and `T | null`; guard JSON lossiness (`> 2^53 - 1`, `Date`, `Map`/`Set`, `BigInt`). Honor repo `tsconfig.json` without silent edits: under `verbatimModuleSyntax`, use top-level `import type { Foo }` for erased types (inline `import { type Foo }` retains a runtime side-effect import); match `nodenext` vs `bundler` extensions and keep `node:*` out of client bundles ([`references/runtime-and-js-boundaries.md`](references/runtime-and-js-boundaries.md)).

## Verification

Match proof to task scope (else `INCOMPLETE`; no unneeded deps):
- **Pure JS:** executed project/native runtime test (no `tsc`).
- **Type-only TS:** project typecheck (`tsc --noEmit`).
- **Runtime boundaries:** valid + malformed payload tests.
- **Falsy / serialization:** round-trip tests preserving `0`, `false`, `""` (`null` vs omitted).
- **Module boundaries:** module-resolution / runtime import check.

## Failure handling

- `strict: false` repo → enforce boundary guards and null checks on touched paths without silently editing `tsconfig.json`.
- Branded/conditional types → only when preventing real domain mix-ups (IDs, units).

## Provenance

ADAPT TypeScript Handbook/`tsconfig` Reference (`0f42ac73`) & ECMA-262 (`mdn/content` `c67af599`; `decision-020`, `decision-025`).
