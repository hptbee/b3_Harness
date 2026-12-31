# v2.9.10 Wave 11 - frozen native before/after benchmark

## Protocol and provenance

Local Windows NT 10.0.26300.0, Intel i7-12700K, 20 logical processors, PowerShell 7.7.0, Git 2.47.0.windows.1, Node 22.23.2. No concurrent Dot Cargo build during scored serial measures; normal background load and cold OS-cache effects not isolated. Released source edb9a9ce2e2a6c2deac459bf51a638800291db5d, Windows x64 SHA256 012FFD32313EE4918787B9B9D4B5B6E65D7BD061A9866ECE3C5418E786806C73. Candidate native source 244c5f252a71e5da71028efedabd1707a6457241; unchanged src/config/Cargo input through current docs/eval work. Actual optimized release-profile build Rust 1.100.0, cargo build --offline --locked --release RC0, 151006.8807 ms, SHA256 F9FFD59B679BB985A6976ED581ECBBD360999DD3F3EFC685E034DE67A04B7D79, size 8,484,352 vs 8,459,264 (+25,088 B). Both version 2.9.9; candidate unpublished. No global install or dependency change.

Four independently audited private scripts froze before scored execution; input hashes, partial checkpoints, exact semantic assertions and no overwrite. Five alternating AB/BA matched pairs per scenario, distinct isolated state for writes, unchanged input, no best-of-five. A released/manual route, B candidate/optimized route; separate ordinary-inventory same-route old vs candidate. Setup/checkout/state initialization recorded separately, not included in scored timings. LOW ledger-free and explicit cap baseline genuinely use one inventory, not unnecessary config lookup. Verification fresh/fresh vs fresh/reuse is route adoption, not a new native algorithm. Runtime tokens, actual provider cost, model latency, per-arm CPU/memory, live handoff/review waits and whole workflow cost UNKNOWN/NOT_EXPOSED.

## Observations

All four scripts RC0; 65 matched pairs, 130 arm observations, 200 measured native invocations (170 RC0, 30 intentionally incomplete RC2), plus 40 setup RC0. Eight receipt controls and their fresh setup/source separately. No attempts discarded. Each list in ms in replication order 1–5; summary mean/median/sample SD/min–max. Negative delta is less elapsed; descriptive N=5 only.

| Scenario | A five elapsed ms | B five elapsed ms | A summary | B summary | Calls A→B and mean delta |
| --- | --- | --- | --- | --- | --- |
| ledger-0-automatic | 111.20, 86.82, 88.20, 90.42, 90.39 | 91.28, 87.44, 86.32, 86.39, 91.46 | 93.41/90.39/10.06/86.82-111.20 | 88.58/87.44/2.59/86.32-91.46 | 5→5; -5.17% |
| ledger-4-automatic | 125.87, 122.03, 123.08, 127.14, 117.26 | 122.19, 120.96, 125.03, 118.18, 110.93 | 123.07/123.08/3.85/117.26-127.14 | 119.46/120.96/5.37/110.93-125.03 | 10→5; -2.94% |
| ledger-5-automatic | 121.83, 122.08, 131.90, 119.99, 125.58 | 111.53, 111.41, 112.58, 113.40, 114.83 | 124.28/122.08/4.72/119.99-131.90 | 112.75/112.58/1.42/111.41-114.83 | 10→5; -9.27% |
| ledger-6-automatic | 123.76, 119.40, 122.05, 116.47, 118.88 | 113.10, 117.80, 117.34, 126.16, 115.52 | 120.11/119.40/2.84/116.47-123.76 | 117.98/117.34/4.93/113.10-126.16 | 10→5; -1.77% |
| ledger-8-automatic | 119.23, 122.52, 124.85, 123.15, 122.26 | 118.38, 115.52, 114.34, 117.18, 126.54 | 122.40/122.52/2.04/119.23-124.85 | 118.39/117.18/4.81/114.34-126.54 | 10→5; -3.28% |
| ledger-5-explicit-6 | 118.84, 113.95, 112.46, 119.74, 113.35 | 134.10, 115.56, 116.68, 114.26, 124.00 | 115.67/113.95/3.36/112.46-119.74 | 120.92/116.68/8.28/114.26-134.10 | 5→5; 4.54% |
| ledger-5-explicit-7 | 120.47, 113.62, 118.85, 118.14, 112.87 | 124.63, 118.24, 117.78, 118.01, 118.33 | 116.79/118.14/3.35/112.87-120.47 | 119.40/118.24/2.93/117.78-124.63 | 5→5; 2.23% |
| guard-M-LOW | 189.45, 192.50, 185.74, 181.14, 177.21 | 90.03, 104.34, 92.91, 89.03, 93.38 | 185.21/185.74/6.16/177.21-192.50 | 93.94/92.91/6.10/89.03-104.34 | 10→5; -49.28% |
| guard-XXL-CRITICAL | 399.24, 395.64, 378.42, 392.15, 394.46 | 198.02, 196.35, 193.08, 210.49, 195.26 | 391.98/394.46/8.00/378.42-399.24 | 198.64/196.35/6.87/193.08-210.49 | 10→5; -49.32% |
| same-route M-LOW | 98.55, 101.40, 88.23, 92.89, 93.34 | 93.72, 93.00, 93.27, 91.34, 89.59 | 94.88/93.34/5.16/88.23-101.40 | 92.19/93.00/1.70/89.59-93.72 | 5→5; -2.84% |
| same-route XXL-CRITICAL | 195.23, 196.53, 195.29, 200.60, 193.87 | 206.12, 199.63, 196.81, 197.11, 199.71 | 196.31/195.29/2.58/193.87-200.60 | 199.88/199.63/3.75/196.81-206.12 | 5→5; 1.82% |
| fresh/fresh vs fresh/reuse | 959.58, 909.43, 922.75, 929.34, 960.55 | 706.34, 704.16, 749.30, 703.32, 705.45 | 936.33/929.34/22.83/909.43-960.55 | 713.71/705.45/19.92/703.32-749.30 | 10→10 CLI; 10→5 subprocess; -23.78% |
| growth init | 613.97, 625.64, 619.37, 631.97, 627.29 | 630.53, 601.37, 644.17, 627.80, 615.67 | 623.65/625.64/7.04/613.97-631.97 | 623.91/627.80/16.17/601.37-644.17 | 5→5; 0.04% |
| growth reconcile | 1491.40, 1489.99, 1470.46, 1489.48, 1454.51 | 1477.15, 1513.58, 1505.84, 1477.98, 1475.27 | 1479.17/1489.48/16.25/1454.51-1491.40 | 1489.96/1477.98/18.26/1475.27-1513.58 | 5→5; 0.73% |
| growth proposal | 2039.83, 2081.65, 2080.26, 2030.35, 2036.71 | 2064.84, 2092.22, 2070.53, 2087.82, 2038.70 | 2053.76/2039.83/25.06/2030.35-2081.65 | 2070.82/2070.53/21.30/2038.70-2092.22 | 5→5; 0.83% |
| growth gate | 320.93, 323.94, 312.83, 313.54, 334.60 | 322.99, 329.15, 339.47, 324.64, 314.50 | 321.17/320.93/8.89/312.83-334.60 | 326.15/324.64/9.14/314.50-339.47 | 5→5; 1.55% |

## Interpretation and coverage

- Ledger: 35/35 matched pairs with exact ordinary field/row parity after separating forecast fields, cap/source, scope identity, min/spent/remaining/deficit/headroom, cross/final and NOT_EVALUATED. Fresh cap5, 4/5/6/8 units + final = minimum5/6/7/9, deficits0/1/2/4. Explicit cap6/7 for five units yields slack0/1. LOW fresh ledger-free output is hypothetical, never an actual mandatory charge. Old manual forecast possible; old init accepted pending work even when lower-bound capacity insufficient, not a false ledger gate PASS. New opt-in detects before init; no automatic cap change or authorization. Four required automatic cases 2→1 calls but only 1.77–9.27% wall reduction; explicit inputs +2.23–4.54% wall. Unknown config/shared budget fail closed via T013 controls.
- Workflow: 10/10 paired full guard/inventory path parity, 13 exact common fields and unit path union, full/delta/mechanical/symbol/specialist/final obligations retained. Route mean -49.28/-49.32% with 2→1 calls; same-route ordinary inventory 10/10 byte parity and M -2.84%, XXL +1.82% mixed. Thus measured savings are route-level, not general binary speedup. Prior same-binary route evidence separate.
- Verification: 20/20 paired calls RC0, exact proof identities and all 20 receipt hashes independently checked. 10→5 actual checks, wall 936.33→713.71 ms (-23.78%). Eight current controls: changed command RC0 fresh; changed shared/source RC1 fresh; failed/missing source RC0 fresh; scoped check as full RC1 without execution; scoped→full actual fresh RC0; full→scoped compatible reuse RC0 with zero execution. All expected, no false reuse/PASS observed, not global proof. Existing released reuse comparison previously 25.08%. No same-route receipt binary timing claim.
- Growth: 10/10 native disposable init RC0 L/MEDIUM four units cap12/spent0; reconcile RC2 XXL/MEDIUM 12 units min14 deficit2; proposal RC2 ELIGIBLE cap32/+20 applied=false; gate RC2 STALE. All original/current policy digests and 10 archive+ledger hashes corroborated; proposal/gate no writes, no review charges invented. Same-route timings similar, no speedup demonstrated. Actual cross-binary continuity independently verified T014. Interruption/resume/concurrency correctness native tests separate; no live dispatch/resume latency measurement. No fresh Native-agent pilot because context isolation/resources/telemetry not established; no rerun historical 270-attempt campaign.

## Private raw evidence hashes and frozen scripts

| Result | SHA256 | Script SHA256 |
| --- | --- | --- |
| native-before-after | 397E56846E55CD2F4E8C77E5EA34CC26026F07745E14781BB73C692D74C2D749 | CC356212F3EEE3F92C63A0D652764643420E7B09DC78941F6CCB98DC86EDF176 |
| same-route | F37E404C90F0E0AE45704533AF6718C6062ECCD5A50722274E238DF2AF77E9AA | A85BF1D3190313D6B5BB108484EBDCFF4C93B619CA7AC4177220BAEF6ECF7F7F |
| reuse-matched | 60D37870EBF39E46FF0E26F5C9C4EA30178F155772A155DA87EF2D70FBF3DD53 | 9B504090AD2B9347446BE0F5F0384E54DF40E2808BCF5EE94236B42BEAAAAC96 |
| growth-matched | 34C3B41614C2125A8EEDEE709403B584794A703A6874E4155736A59CB9F3362E | 3B9AA445B2D623FECF0FB9CDD513C1C7914C821447E09CED34C23F8477357B6F |

Independent raw recomputation and hash review ACCEPT: all four result/script/log/executable identities, 20 receipts and ten growth ledger/archive pairs matched. Config SHA66D79C440F6F1B71035AF03EBEACF53EE249492312CD2932AEB05AA9656A288D; execution status SHA6FEE30E98020B2FBEA578E0B7151DF9278A1D4F51625888B206768BFB93DF535. All raw data private. Total script elapsed including setup ~94.24s, not measured operation total.

Prioritize initial diagnostic and measured exact route reuse. Actual self-hosting plan-authoring/live-vs-historical dependency mismatches and repeated scoped proof-binding are a separate observed overhead (see [Wave 9](v2-9-10-optimization.md)); improve explicit authoring/ownership diagnostics rather than weakening freshness. Quality improvement, review-round reduction, runtime token/cost or whole-workflow speed are not demonstrated. No persistent cache or unsafe material-tree reuse.

### Wave 13 revalidation boundary
The original 65-pair, 200-scored-invocation measurements remain frozen historical results. Independent v9 review accepted their provenance and limitations; the current document receipt checks integrity only, not a repeat of the benchmark. Worktree Reuse and alternative-input freshness are separately measured under new tasks; no new model/latency or cost claim.

### F05 delta review (v10)
Source locking and test-only ledger changes do not reinterpret the frozen measured cohort. Current report integrity is reverified against changed watched sources; no new benchmark execution or overhead claim.
