# v2.9.9 T017 — Context and repeated-read characterization

**Disposition:** CHARACTERIZE. No source, workflow, cache, permission, dispatch, telemetry or native schema change. The evidence below ranks actual opportunities and limitations for T018/T019/T023; it does not establish runtime token savings, billed-cost reductions, live agent efficiency or quality uplift.

## Exact baseline and static context

Public B3-only scope. Published v2.9.8 baseline `97b3ad1afb6527fdb4062861bf77936067d4a997`, tree `4a8fee5cda84d14f1e3e13ed4e056d3c7dd05f6a`; current T017 worktree clean at `0ad696a0a399c77b2ec1b23609850a61abdbf447`, tree `4759431cb9a819b073d972516eaafb510ef62dd2` (Master Plan v5). Actual published Windows x64 binary, `b3 2.9.8`, SHA-256 `4775632A29A0EAAEF2D5AEC6A38C91289F968FFE0354FE8DFE7B89E7D32EBE6C`, executed `b3 context measure --strict` from each corresponding clean checkout with explicit process-local B3_HOME. Baseline RC0 (18.43 ms), current RC0 (15.37 ms); both warnings=0. These are two native **static** scans, not matched latency benchmarks.

| Native static LF-normalized byte measurement | Published baseline | T017 candidate docs | Difference |
| --- | ---: | ---: | ---: |
| always_on_total | 13,567 | 13,567 | 0 |
| AGENTS.md | 2,533 | 2,533 | 0 |
| 5 rule files combined | 5,094 | 5,094 | 0 |
| 39 skill frontmatters | 5,940 | 5,940 | 0 |
| ship_core_load | 10,434 | 10,434 | 0 |
| ship_refs_load | 5,997 | 5,997 | 0 |
| research_ship_core | 10,101 | 10,277 | +176 |
| research_ship_refs | 11,971 | 11,971 | 0 |
| context_routing | 2,999 | 2,999 | 0 |
| dispatch_naming | 9,196 | 9,196 | 0 |
| review_loop_op | 8,643 | 8,643 | 0 |
| review_hier_load | 21,881 | 21,951 | +70 |
| review_delta_load | 2,540 | 2,540 | 0 |
| review_iter_subag | 4,644 | 4,644 | 0 |
| standalone verify | 4,573 | 4,596 | +23 |
| standalone_rev_all | 9,415 | 9,415 | 0 |
| pr_feedback_load | 24,442 | 24,442 | 0 |
| review_loop_all (reference only) | 48,878 | 49,701 | +823 |
| 6 agent role files combined | 10,796 | 10,796 | 0 |
| max skill / max frontmatter | 3,998 / 213 | 3,998 / 213 | 0 / 0 |

Context output explicitly says `telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)`. Native "~tok" display is an approximate static conversion, **not** actual input tokens, cache hits, live host allocation, or billed cost. The on-demand differences stem from current scoped guidance: research-ship workflow 9,317→9,493 bytes, hierarchical review 13,238→13,308, review-loop spec 21,400→22,153; independently checked current vs baseline Git blob size and LF-normalized worktree bytes. No source/manifest edits in T017. Native limits still pass; future guide changes must preserve measured cap and correctness. No context byte improvement attributed to current campaign.

Read-only assessment of `src/context.rs`, `src/guard/packets.rs`, [context routing](../../workflows/references/context-routing.md), and [evaluation](../../docs/evaluation.md): existing native context measure is a static scan, context resolve returns instruction paths/skill hints, explicit staleness checks and context-cache components already exist. Known single-path edits skip broad discovery; route by relevant phase and use live/current provenance; on-demand context routing is <=1x/phase; no assumption that upstream host cache is shared. Native adaptive packet rendering already measures output bytes and trims optional fields, retaining mandatory refs/local instructions. In resume packets optional log excerpts trim before completed IDs/evidence attention/open findings; required material may expand budget, not silently disappear. T018 must demonstrate a real measured packet gap, not copy existing logic or drop required content.

## Native query replay (public, local, bounded)

With the same released executable/current clean candidate, execute:

```text
b3 context resolve --repo-root <exact-current-checkout> --paths src/context.rs,src/guard/packets.rs --read-only-paths workflows/references/context-routing.md --host codex --format json
b3 context resolve --repo-root <exact-current-checkout> --paths src/context.rs,src/guard/packets.rs --read-only-paths workflows/references/context-routing.md --host codex --format json
b3 context resolve --repo-root <exact-current-checkout> --paths src/guard/runs.rs,src/guard/wave.rs --read-only-paths workflows/references/context-routing.md --host codex --format json
```

All three actual RC0 `CONTEXT_OK`; one preliminary read confirmed the exact JSON schema before recording this bounded replay. Observed wall 17.73 / 11.89 / 11.06 ms. Each returns one root instruction reference (AGENTS.md), no local instructions or suggested skills, `host_root_deduped;advisory_skill_hints;zero_git`; normalized JSON UTF-8 bytes 175 each (shell lines joined by LF). SHA-256 of each normalized result `8D6D16F708E3122BACA9A47AB0192C503A780C0150B72BF056CDF3C8BC4C3644`. No model, actual host instruction consumption, live skill activation or token measurement.

Two exact requests legitimately return identical responses, even for the intentionally **different** declared source scope in the third request. Thus output-byte hash alone cannot prove same query identity, current dependencies or eligibility for reuse. Keep revision, requested scope and authority/instruction fingerprints. The native query is cheap on this local fixture; one unnecessary repeat was only ~12 ms in the observed replay. Do not optimize the native resolver merely because an identical response occurs.

## Public immutable read inventory replay

A bounded local synthetic comparison demonstrates the difference between **git blob reads** and **bytes presented to a consumer**, not a B3 or model optimization. Current clean commit `0ad696a`, three known public docs, three sequential same-process requests per arm; prior Git blob IDs resolved once by exact commit:path. Actual `git cat-file blob <object-id>` child stdout captured as bytes with .NET ProcessStartInfo, RC0, no network. The ephemeral script stores no private source, prompt or transcript and changes no files or B3 state.

| Artifact | Git object ID | Bytes | SHA-256 |
| --- | --- | ---: | --- |
| AGENTS.md | e93240cd99447be5c026b5050035f8a375eb303b | 2,533 | B07CD549643004663EFCAEB16B1B9F3C90855581AC84A4FC3C2098E45D35EDB6 |
| workflows/references/context-routing.md | 08c4eeeaeb463a45b971ae35f7649286d58230cd | 2,999 | 55281C8C2147FA4AB0B078E77662AABF8AA9084940DC556FF8B64E3A0428C6DF |
| workflows/research-ship.md | 39a2f585df12aa3f546f0b731a47ef9dc3284d36 | 9,493 | B9EC6322454CD1BC9EC94BB1A17813D8B758CDFAC479177838D7E2CBCDC12787 |

Arm A fetches each blob on all requests. Arm B uses strictly process-local immutable byte arrays keyed by exact commit, path and resolved blob ID, starts empty each arm, and hashes the actual bytes again on each consumer request. This is a public immutable blob experiment, **not** live worktree caching. A preliminary metadata-only read replay (A 388.43/383.17 ms; B 177.61/119.15 ms) retained len/hash descriptors, not full content; those numbers are not pooled with the matched actual-byte experiment below.

| Matched trial, ABBA order | Actual Git blob read calls | In-process immutable hits | Git stdout bytes loaded | Consumer bytes rehashed | Wall ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| A1 | 9 | 0 | 45,075 | 45,075 | 398.08 |
| B1 | 3 | 6 | 15,025 | 45,075 | 128.04 |
| B2 | 3 | 6 | 15,025 | 45,075 | 125.96 |
| A2 | 9 | 0 | 45,075 | 45,075 | 374.48 |

All 36 per-request artifact identity results match ordered vector digest `BEFA4A3845F4294C71A9B603D9FFBA66FA388C4A98BC7F0D5D8E47E42D71A29D` across four trials (nine per trial). A median 386.28 ms, range 374.48–398.08; B median 127.00 ms, range 125.96–128.04 (about 67% less elapsed within this synthetic script only). Actual child read calls and bytes loaded reduce 9→3 and 45,075→15,025; **consumer content volume does not change**. Small n=2 per arm, OS caches prewarmed by identity resolution/preliminary replay, other processes not fully controlled; no inference about production disk physical reads, cold path, tail latency or a typical engineering task. Exact identity inventory work is outside timed arms equally. No agent file-read observation or production speedup claimed.

Stale negative: same path `workflows/research-ship.md` at published baseline has different blob `66ace56b4743716c47d945c4f5296bfe44a829f6` / 9,317 bytes; current blob 39a2f585… / 9,493 bytes, so exact revision/path/blob key is incompatible, cache hit rejected. A changed requested scope with identical query output was the separate native control above. This illustrates preserving immutable references within one consumer's explicit lifetime; never silently use stale working-tree content, skip fresh independent review, or assume different models share this memory. Content/host/billed-token reductions UNKNOWN; do not introduce a new global cache for an already supported guidance path.

## Actual campaign metadata and ranked follow-up

Sources: [T002 historical execution baseline](v2-9-9-t002-execution-baseline.md), [T004 test profile](v2-9-9-t004-test-profile.md), [T005 duplicate execution](v2-9-9-t005-duplicate-execution.md), [T006 verification tiers](v2-9-9-t006-verification-tiers.md), [T007 ledger continuity](v2-9-9-t007-ledger-continuity.md), [T008 parser recovery](v2-9-9-t008-parser-recovery.md). Only already published/current scoped B3 evidence and local synthetic metadata; no unrelated repository, private source, user prompts, raw transcript, environment secrets or centralized telemetry.

| Priority | Observed issue / evidence | Classification and follow-up |
| --- | --- | --- |
| 1 | T002 historical same candidate direct/full proof pairs: fac20f4 1717.773 + 2290.582 s; e6b24bb 1978.245 + 2222.420 s. Exact 97b3ad1 single full Windows proof 2468.981 s. | Large actual repetition; still need exact equivalent identity/freshness/obligations. Different candidate/conditions prevent causal speed comparison. T005/T009/T021 prevent unnecessary launch; T023 reports actual avoided equivalent executions, not full tests removed. |
| 2 | T005 controlled baseline two simultaneous same-identity native executions (2531/2462 ms child durations, 2 command markers), then a third completed reuse without another marker; candidate controlled owner/contender and stale/required-case controls. | Count real execution markers separately from requests/consumers, no timing comparison across unrelated identities. Current implementation and exact integrated governance acceptance separate. T019 measure dispatch/verification ownership and only address proved residual gap. |
| 3 | T008 actual historical parser false negative and redundant cancelled full rerun; diagnostic replay validates same archived raw logs without reexecuting suite. Existing T007 report separate same-source fixture correction and repeated exact validation after actual finding. | Distinguish parser/runner/evidence failure from product. Failed historical formal receipt stays FAIL; canceled/incomplete not reusable. Corrective review requires actual change plus verification; a review-only or parser-only replay is not a corrective round. |
| 4 | T004 measurement owner deferred one proposed matched concurrency benchmark when two other scoped Windows compiler jobs were active, avoiding invalid timing; T007 report records T005 marker assertion failure while another compile active and a bounded barrier follow-up. | Real coordination decision and scope interaction; waiting duration and scheduling/agent cost not measured. Do not infer all parallel tasks are waste. T019 should inspect admission, reader snapshots, ownership and exact dependency convergence first. |
| 5 | T017 measured repeated native metadata query and synthetic prerequisite reads; same result does not imply same scope. On-demand references substantial (review_loop_all 49,701 bytes reference-only), but always-on stable. | Local immutable reference handling may avoid repeat retrieval; consumer bytes unchanged in actual-byte replay. T018 measure real packet bytes/refs and negative fallbacks; do not add more mandatory summaries, broad handoffs or tiny-task overhead. |

### Runtime metric coverage

| Metric group requested by owner | Actual evidence at this stage |
| --- | --- |
| Repeated file reads | Only synthetic Git object replay counts above; real model/file-read requests UNKNOWN |
| Repeated instruction loads, full diffs, repository discovery, prior report reads, unchanged evidence | Native static scope and three controlled metadata requests; actual model/agent rates UNKNOWN |
| Oversized handoffs and context lost after interruption | Existing packets/resume mechanisms inspected; actual handoff size distribution and lost context UNKNOWN |
| Repeated dispatch and agent initialization | No authenticated complete agent-dispatch timing series; UNKNOWN; distinct independent review not duplicate by default |
| Repeated verification commands | T002 actual historical pairs and T005 exact controlled marker evidence; true campaign-wide count/eligible denominator UNKNOWN |
| Corrective review rounds, review-only reruns, first/final independent acceptance | T008/T007 corrections documented as separate events; no complete common session/event boundary; aggregate UNKNOWN. Do not infer from commit count. |
| Escaped defect, fix-induced regression, recurring finding | Specific prior confirmed defects preserved; rate/denominator UNKNOWN |
| Active execution/wait/coordination and human interventions | Recorded historical gate/suite elapsed values and one coordination deferral; total active/wait/critical-path and population human interventions UNKNOWN |
| Real runtime tokens, cached tokens, billing | UNKNOWN. No host telemetry or provider cache assumption. |

### Handoff to T018/T019/T023

T018: focus on required vs optional packet specimens and exact `packet_budget.bytes`; use current compact/JSON render parity and scope/identity bounds; measure actual packet byte distributions and repeated references on matched public fixtures. Require long-path expansion, missing/stale/ambiguous ref and removed source/log/blocker negatives, exact raw redaction, and fresh independent reviewer handoff. The current synthetic metadata result or static reference size alone does not justify changing packet rendering. DEFER if no material improvement under required positive/negative controls. Maintain <=13,567 always-on bytes.

T019: priority is real active/completed execution and worker admission identity, not adding an agent runtime. Capture request/dispatch attempt ID, scope, source revision, dependency edges, start/terminal/result, worker status and exact verification marker; distinguish same task retries from genuine independent reviews. Count idle/wait from monotonic timestamps if available, no double-count concurrent work. Existing bounded ownership and stale/failed rejection remain mandatory, not a repeated-work metric loophole.

T023: use public/synthetic React/Node/TS bug fix, cross-file contract/refactor, and corrective-round tasks with matched inputs, same evidence boundary, independent oracle, order balanced before/after; opt-in ephemeral metadata-only rows. Collect all 15 owner metrics (verified outcome, reviewer calls and corrective rounds separate, repeated exact subject+revision+scope reads/dispatch/verification, escaped/fix-induced/recurring adjudication, active and waiting time, user intervention, actual runtime tokens and cost when exposed). Record a repeated operation only under comparable identity, not text similarity. Record complement missing/unknown metrics, not zeros; no cost per completed task if zero denominator. Existing [T002 protocol](v2-9-9-t002-execution-baseline.md) supplies denominator and timing definitions. No private source/prompt/transcript/raw log committed, no centralized persistent tracking; no model-provider cache or billing claims. Host-with/without B3 comparison remains v2.9.10.

Verification summary: actual published native strict RC0 on both revisions, current always-on 13,567 bytes/zero warnings; bounded native metadata 3/3 RC0; public immutable read replay with exact-byte consumer parity 4/4 trial identity; stale identity and distinct-scope discriminators preserved. No production/test optimization or new full tests, no runtime/cost uplift or release/governance authority. All work local and report-only.

**Evidence provenance limitation:** The native strict/query outputs and ABBA timings above were observed in actual author tool transcripts; no separate durable raw-output archive was retained. The independent reviewer authenticated the immutable Git blob identities, byte counts, hashes and arithmetic, not the raw timing transcript or a live host measurement. Treat elapsed values as author-observed, bounded descriptive results; do not present independently verified timing improvement. No rerun was performed solely to create an archive.
