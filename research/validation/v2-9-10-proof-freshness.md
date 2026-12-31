# v2.9.10 F08 — proof-specific input freshness

## Problem
Tree/HEAD/scope/options alone do not establish equivalence. Native diff-scope uses resolved review sizing; inventory also uses limits and resolved parallel concurrency. Mechanical/symbol, lint and verification may consume host/Git/index/worktree/toolchain/config/command inputs. Native receipts separately enforce scope/closure/command/env/consumer freshness; do not impose exact HEAD on equivalently scoped native reuse when the consumer permits it.

## Reproducible native witnesses
Disposable clean fixture Git HEAD 7971d859de5b2332dc972488920d09381d4ab36d, Git tree 2f2990176cb278390d89ef324f803b8ef8b63a0a; fixture personal config isolated outside tracked tree. Candidate released-profile binary, no campaign mutations.
- Actual guard diff-scope --base-sha on same clean Git identity: personal review.sizing.xs_max_loc 100→100→200 yields S→S→XS, all RC0.
- Actual guard review-inventory --base-sha: process-local B3_MAX_CONCURRENCY 1→2 yields max_concurrency 1→2, same XS and Git identity, both RC0.
- Native scoped guard verify-run (app.ts) using a deterministic external side-effect counter and same command, tree/HEAD: E1 fresh, E2 auto unchanged reuse, E3 explicit unchanged reuse, E4 changed NODE_ENV auto fresh, E5 changed env against explicit old E1 fresh, E6 missing workflow proof omitted reuse-from and executed fresh. All RC0. Four actual executions and two native reuses across six attempts; counter SHA256 5B9065C64006F521C9619AB930FC0386ED77C872C1F8F3AC8E402DAD0831B304. Native scoped tree hash 8e35f5c7f28097663eb778814e87d8e533328590. No claim that a shell counter proves full native release acceptance.
- E1–E6 receipt SHA256: EA8D97C25F8F59180B8B1B72D683754F406FBCBDADBC44C6D4A681C003C1E3E1; FD9453562A8292F330681834CE637F03025D9AD9D8186FD01DBA076E96252F0E; ADE8E8CA59AAE0380F6287428B31FA4A969617A7B2F8BFAA1AB4161606020D91; 2521E5E1C52A5765FA926A3AB2499F367D06890DF353D6415106E482D0059AF8; DF7D596E275C51F47BCA4D53707D50BE0F8BDAC1DEA690AA9610690087E66DF0; 8C417FC0920725849C6FD7254DC35C63E292463CB39B8F3118995E18334A3B3D.
- This verifies environment and config variation on the same Git identity. Physical cross-OS/toolchain execution equivalence is not inferred; missing host/tool identity forces a fresh affected check.

## Correction
Canonical Ship and Review Loop refer to static-analysis §6 proof. It distinguishes exact guard/lint base/HEAD/tree/scope/options and resolved B3/policy inputs from native verification §1 scope/closure/command/input/consumer freshness (HEAD only when required). Relevant effective sizing/limits/concurrency, Git/index/filesystem/case/worktree/ownership and command/runner/OS/arch/toolchain/version/env/external config/dependencies/cases must be witnessed per proof. Invalid/missing/mismatch reruns affected check without reuse-from; no raw secrets, no generic cache, no widening scope or skipping mandatory gates. Independent review corrected initial overconstraint on all verification HEADs and accepted revised patch. Native static tests assert the exact distinction and reject old blanket tree-only wording. Always-on context unchanged; conditional references within existing caps.


### F09 delta revalidation (v11)
F09 mandatory ledger preflight changes shared Ship/strategy/static test paths, not F08 native input equivalence. Actual focused static-analysis contract selected 1/1 PASS on the integrated F09 candidate; native full static suite is rerun for current scoped task identity, prior receipts retained. This is not a new benchmark or full release proof.

### v12 current F08 proof-specific reinspection

Independent current canonical reinspection at 001eb0d ACCEPT: four T026 frontdoor route changes preserve exact guard/lint input obligations versus native verification scope/freshness. No new effective-config or verification algorithm change. The earlier same-Git-tree configuration/host/environment witness remains its own historical controlled evidence. The current T017 benchmark replay verifies changed-command/shared/source, failed/missing and scope-direction freshness controls with actual RC/exec outcomes; 20 scored receipt hashes and seven control receipt hashes independently matched. No generic cached proof or new approval claim. The exact current native static suite receipt revalidates this scoped guidance and source identities.
