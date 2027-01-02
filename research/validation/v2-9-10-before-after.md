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

## Current Worktree Lifecycle candidate replay (Master Plan v12)

The original 65-pair cohort above remains historical. A separate current cohort used the same frozen scenarios and five counterbalanced pairs each, against the actual current release-profile Windows binary built from committed source ac2f634eb5803e873306fd5f2adafca1479a908d (Git tree 782d1dc62c6759bce6aa8373fa666b2ebc49f4f7, version 2.9.9, build RC0 98,328 ms, executable SHA256 9759D88A3268B306FAED8E159EF154C52467CCB603A15D0097274178D3422009). The released baseline executable is SHA256 012FFD32313EE4918787B9B9D4B5B6E65D7BD061A9866ECE3C5418E786806C73; initial v2.9.10 candidate F9FFD59B679BB985A6976ED581ECBBD360999DD3F3EFC685E034DE67A04B7D79 belongs to the earlier cohort, not the current one. The four recipes differ from their frozen predecessors only in new scratch output roots and local disposable historical Git reads. No campaign writes, original artifact overwrite, network or concurrent Cargo compilation during scoring. Input source HEAD/tree, old/current binary and configuration/script hashes plus eleven fixture Git identities were checked before and after. Normal host background activity was not controlled.

All four recipes RC0; 65 matched pairs, 130 arms, 200 scored native CLI invocations (170 RC0, 30 expected RC2). Separate setup: 40 CLI RC0. Actual verification subprocesses 10 versus 5 across the five reuse pairs, with 20 CLI calls. Eight extra receipt controls are recorded separately. Four growth stages are reported below as substeps of a single five-pair growth scenario (not four separate scenario counts). No result was discarded. Five observations per arm are milliseconds in repetition order; summary is mean/median/sample SD/min-max. Negative delta is lower elapsed time.

| Scenario | A five elapsed ms | B five elapsed ms | A summary | B summary | Calls A->B and mean delta |
| --- | --- | --- | --- | --- | --- |
| ledger-0-automatic | 153.10, 88.72, 124.23, 92.54, 124.87 | 91.12, 123.78, 89.66, 129.84, 91.60 | 116.69/124.23/26.53/88.72-153.10 | 105.20/91.60/19.85/89.66-129.84 | 5->5; -9.85% |
| ledger-4-automatic | 140.69, 165.77, 121.35, 120.55, 165.13 | 157.65, 153.01, 160.25, 154.80, 155.17 | 142.70/140.69/22.28/120.55-165.77 | 156.18/155.17/2.82/153.01-160.25 | 10->5; 9.45% |
| ledger-5-automatic | 158.95, 156.93, 159.40, 159.08, 168.02 | 155.39, 117.28, 154.63, 126.77, 155.40 | 160.47/159.08/4.33/156.93-168.02 | 141.90/154.63/18.45/117.28-155.40 | 10->5; -11.58% |
| ledger-6-automatic | 165.00, 156.94, 158.56, 166.03, 167.13 | 153.13, 122.58, 152.43, 120.27, 157.03 | 162.73/165.00/4.65/156.94-167.13 | 141.09/152.43/18.06/120.27-157.03 | 10->5; -13.30% |
| ledger-8-automatic | 161.91, 160.27, 162.34, 165.05, 156.47 | 156.58, 114.58, 154.96, 117.79, 152.02 | 161.21/161.91/3.16/156.47-165.05 | 139.19/152.02/21.09/114.58-156.58 | 10->5; -13.66% |
| ledger-5-explicit-6 | 153.01, 157.02, 119.60, 115.81, 157.45 | 128.89, 157.36, 158.37, 153.98, 152.24 | 140.58/153.01/21.00/115.81-157.45 | 150.17/153.98/12.15/128.89-158.37 | 5->5; 6.82% |
| ledger-5-explicit-7 | 152.87, 151.37, 117.70, 192.70, 164.54 | 117.21, 153.43, 165.40, 165.58, 126.08 | 155.84/152.87/27.01/117.70-192.70 | 145.54/153.43/22.58/117.21-165.58 | 5->5; -6.61% |
| guard-M-LOW | 228.78, 238.59, 229.42, 227.44, 217.55 | 131.75, 133.66, 134.58, 136.47, 90.39 | 228.36/228.78/7.48/217.55-238.59 | 125.37/133.66/19.63/90.39-136.47 | 10->5; -45.10% |
| guard-XXL-CRITICAL | 443.24, 401.38, 429.48, 385.64, 383.07 | 210.58, 210.75, 213.52, 213.83, 211.14 | 408.56/401.38/26.77/383.07-443.24 | 211.96/211.14/1.58/210.58-213.83 | 10->5; -48.12% |
| same-route M-LOW | 130.73, 126.99, 92.64, 91.05, 128.79 | 128.36, 93.04, 124.32, 128.72, 90.62 | 114.04/126.99/20.31/91.05-130.73 | 113.01/124.32/19.43/90.62-128.72 | 5->5; -0.90% |
| same-route XXL-CRITICAL | 212.78, 212.98, 181.10, 226.51, 222.05 | 209.47, 214.41, 217.78, 218.77, 177.27 | 211.09/212.98/17.78/181.10-226.51 | 207.54/214.41/17.31/177.27-218.77 | 5->5; -1.68% |
| fresh/fresh vs fresh/reuse | 1098.70, 1062.62, 1058.43, 1070.48, 1056.78 | 847.91, 833.60, 844.87, 826.59, 823.77 | 1069.40/1062.62/17.21/1056.78-1098.70 | 835.35/833.60/10.75/823.77-847.91 | 10->10 CLI; 10->5 subprocess; -21.89% |
| growth-init | 747.54, 755.17, 727.43, 779.23, 759.01 | 729.71, 773.12, 775.29, 774.64, 758.16 | 753.68/755.17/18.78/727.43-779.23 | 762.19/773.12/19.48/729.71-775.29 | 5->5; 1.13% |
| growth-reconcile | 1766.79, 1763.39, 1752.84, 1815.20, 1836.88 | 1763.42, 1802.25, 1756.57, 1966.95, 1819.24 | 1787.02/1766.79/36.79/1752.84-1836.88 | 1821.69/1802.25/85.32/1756.57-1966.95 | 5->5; 1.94% |
| growth-proposal | 2454.72, 2450.59, 2437.88, 2587.54, 2488.18 | 2489.65, 2469.55, 2506.19, 2557.83, 2488.31 | 2483.78/2454.72/60.91/2437.88-2587.54 | 2502.31/2489.65/33.64/2469.55-2557.83 | 5->5; 0.75% |
| growth-gate | 399.17, 395.95, 397.08, 399.62, 412.11 | 355.12, 356.46, 393.30, 399.24, 396.90 | 400.79/399.17/6.51/395.95-412.11 | 380.21/393.30/22.39/355.12-399.24 | 5->5; -5.14% |

Observed semantic controls: exact ordinary inventory parity, complete unit-path/risk/scope/final-review parity for duplicate guard routes, and unchanged policy digest 203dcb799a1081a21ba85a2d5a1b421c92a7fb163aa60ca168c2e63784c045ee in all growth arms. Both growth arms execute actual init RC0 with cap12/spent0, reconcile RC2 with minimum14/deficit2, capacity-proposal RC2 ELIGIBLE/proposed32/applied=false, and unchanged ledger bytes after proposal/check RC2 LEDGER_STALE. Forecast remains hypothetical, not an actual campaign ledger grant.

| Receipt control | Native RC | Actual check executions |
| --- | ---: | ---: |
| different-command | 0 | 1 |
| changed-shared | 1 | 1 |
| changed-source | 1 | 1 |
| failed-source | 0 | 1 |
| missing-source | 0 | 1 |
| scoped-check-as-full | 1 | 0 |
| scoped-to-full | 0 | 1 |
| full-to-scoped | 0 | 0 |

Current duplicate guard routes reduced calls 2 to 1 and mean wall time 45.10% (M LOW) and 48.12% (XXL CRITICAL); same-route inventory wall difference was -0.90% and -1.68%. Existing receipt reuse retained 50% fewer actual checks and -21.89% narrow mean wall. Initial forecast automation saved a CLI call where required, but measured wall differences are mixed (including +9.45% for four units and +6.82% explicit cap6). Growth stage changes are mixed (+1.13%, +1.94%, +0.75%, -5.14%); no generalized native speedup is claimed. All five repetitions are reported, not selected best cases. No new live model/host pilot, real provider cost, token usage, independent first-pass quality, review-round reduction, or worktree workflow timing conclusion. New lifecycle behavior is separately native-tested; this replay does not establish final full-candidate or ledger acceptance.

### Current raw artifact identities

Private raw evidence remains outside the repository. SHA256 values identify exact retained artifacts, not a claim that raw/private paths are publicly available.

| Scenario recipe | Frozen source recipe SHA256 | Current recipe SHA256 | Current result SHA256 | Current console SHA256 | Recipe wall |
| --- | --- | --- | --- | --- | ---: |
| native-before-after | CC356212F3EEE3F92C63A0D652764643420E7B09DC78941F6CCB98DC86EDF176 | 3877CCC5F127E30311C97146FBF1B526B8169D76A60F97B5481309815FDDF3AD | D30A4642971F0A98D2E33243A50E4418FEC2B40F4431CD19DCADE520541F6A05 | 50DD75FEBDE9AB474A90817D435FDDC9A31E5BEA3D1F5BB346AD701F4C53CAE6 | 15.93 s |
| same-route | A85BF1D3190313D6B5BB108484EBDCFF4C93B619CA7AC4177220BAEF6ECF7F7F | 5B6BFE25E16C2DE214DA0C5495EB3A7C482BAA8484C9E438B192065DD56A9430 | 05D44935809625CD08E9A32B840B9A9FD0E6F505B0EC4FD4548FF84C340309A2 | 10772C471766AE76C3980E4C2561479BFB25A8CAE8DC17EAD2DA392557C11DB5 | 3.59 s |
| reuse-matched | 9B504090AD2B9347446BE0F5F0384E54DF40E2808BCF5EE94236B42BEAAAAC96 | 64C92BEDB63974C961328FFECC84A9E3DBF9507777D93DF6AFD40159CAEF35F5 | 3562D5A0D7AA4AF7165531FD014E0562EE8C5E733D130BE029D08A62EC4139AD | 6E56E6A22CA9E1E01665EFA9EB5FA3D792E571B4FF1F58F0EC11CB8FD81F3AEB | 19.61 s |
| growth-matched | 3B9AA445B2D623FECF0FB9CDD513C1C7914C821447E09CED34C23F8477357B6F | 870DEAD13C6808D69D12CD9FB2729BF48CAAC9AB4057B52F7E6B4A420F0CA758 | 9F77A1DDDEE736ABA9F60B883E6D4EDA89B222F5A95E86F67D7DE93F870227CE | 7C09FC71FE3FE9D658B56ABC2CBC63877C05AF5DBCFCF12FA9F834A043AC30C2 | 73.42 s |

- Frozen-input manifest SHA256 63E7A85ABE969FFC87ED3507E02C4DE5C152CFB919ED135F92F1089A5767306E; complete execution manifest SHA256 E030B6EF31A385BE7DE34023651F20E98E2D976E24F82EB5941E786ED8654D09.
- Effective frozen personal configuration SHA256 66D79C440F6F1B71035AF03EBEACF53EE249492312CD2932AEB05AA9656A288D; ledger-case input SHA256 3C2B8C9B1731703D5B5B1BEE1EAB884DCE0961F9A15C36857C71DF2F0E0C452E. Eleven frozen fixture HEAD/tree identities retained in the private manifest.
- All current recipe outputs and preceding historical raw evidence are distinct; setup and negative controls are excluded from scored wall ratios.

### v12 final tier-contract integrity revalidation
The previous current measured 65-pair cohort remains bound to source ac2f634 and its actual executable. The later tier-invariant repair changed canonical documentation only; measured src/Cargo/test/strategy paths and executable hash are identical, all four current raw result hashes and frozen/execution manifests rechecked unchanged. Independent plan review accepted preserving that genuine measured cohort. This report revalidation is an integrity receipt due the changed workflow-overhead report dependency; no new scored execution, no claim timings were measured on the later Git SHA and no unnecessary repetition.

### Formal U15 guidance change and measured-cohort integrity
Independent actual reinspection at 356ea8c verified unchanged measured src/Cargo/tests and binary bytes, all 11 fixture HEAD/tree/clean identities, four recipe/result/log hashes, configuration and frozen/execution manifests. The current strategy final-pass rule changed to RC0 plus §6 input proof; the scored explicit native duplicate-guard and verify-run reuse scenarios do not measure that final workflow skip policy. U11 clean mutation docs and Unreleased also do not alter scored inputs. Preserve the ac2f634 cohort exactly, no new scoring or broad workflow inference. Actual watched strategy/report dependency changed; current native report integrity receipt is required and does not replace original measurements.
