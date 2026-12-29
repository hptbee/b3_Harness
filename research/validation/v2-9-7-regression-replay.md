# v2.9.7 T009 — Regression replay

## Scope and decision

Master Plan v3, T009 (REQ4/5/6; INV1/2/3). Frozen input: `c7d30fb3c4f3850fe5ed30188d467870928f6031` (T005, T007, T008 integrated). Windows, Node 22.23.2. This is retrospective evidence and targeted replay, not a new defect tracker or a measured recurrence-rate study.

**AC1 KEEP / AC2 PASS (scoped evidence).** No runtime or guidance change is justified: the existing [debugging skill](../../skills/engineering/debugging/SKILL.md) already requires reproduction with broken invariant and ruled-out alternatives, the smallest authoritative fix, inspection of every affected caller and sibling entry point in scope, exact RED reason and same-behavior GREEN plus related valid control. [Convergence](../../review-loop/convergence.md) separates origin, discovery, relationship and evidence; it deduplicates invariant/trigger/root while preserving all affected locations, checks sibling paths before patching, and rejects weakened gates. [Lifecycle](../../docs/system-lifecycle.md) requires evaluation and human approval before a generalized lesson, with project lessons kept scoped. The roadmap's severe-immediate/second-independent-occurrence criterion is a minimum; existing debugging requires applicable siblings even on the first occurrence. No new rule, command, tracker, dependency, or default context content is needed.

## Root classification and sibling disposition

A duplicate is the same violated invariant, trigger and cause (retain every exposure). An incomplete fix introduces or leaves a related violation before the original correction is independently verified. A recurrence requires a new independent occurrence *after* verified correction, not another run, another caller, an intentional mutation or a similar risk in a different boundary. Different invariants/causes within one incident are distinct roots.

| Evidence | Violated invariant / trigger / authoritative cause | Relationship and sibling action |
|---|---|---|
| [T005 formatter receipts](v2-9-7-t005-delta.md) | Missing values display placeholder; valid zero must display zero. Original strict-null check missed undefined. F1 truthiness fix collapsed zero in shared formatter. | Original missing-value defect and introduced-by-fix preservation violation are linked; F1 was not verified. Screen and unchanged index-to-print caller share that root; inspect both immediately, not count as independent recurrence. Independent source reviews found one F1 MEDIUM root; R and A repair the authoritative formatter. |
| [T008 packet portability](v2-9-7-packet-portability.md) — optional excerpt | Bounded packet must retain mandatory evidence; optional excerpt may be dropped explicitly. Larger path/packet made optional excerpt absent; fixture incorrectly required it unconditionally. | Historical full-suite failure and ordinary/long reproductions are one incident. Step 11/12 same-assumption siblings exposed after interim fix constitute incomplete repair, not independent recurrence. Redaction and required blocker invariants are security-sensitive; inspect immediately, preserve no-leak checks, require independent positive redaction/tail evidence. No actual leak demonstrated. |
| T008 — parser marker | Intended positive execution must emit a real marker line, not a diagnostic containing its spelling. PowerShell 5 rejects shell && before execution; substring check accepted its error. | Distinct root in same incident, not a second occurrence of optional-excerpt root. Inspect marker and padding shell siblings immediately; portable separator plus exact raw emitted line at fixture boundary. |
| Historical v2.9.6 F04 | Each required case identity must be unique after parsing. Duplicate manifest declarations silently collapsed in grader. | Historical confirmed defect repaired by rejecting duplicate parsed identities while preserving genuinely distinct declarations. Fresh duplicate replay below. |
| [T007 Vitest evidence](v2-9-7-vitest-evidence.md) | Exact runner target identities and execution counts must be observed; wrong file/suite, duplicate identity, empty/skip/TODO, stale/malformed or failed unrelated stream cannot prove required execution. | Negative controls intentionally exercise converter/native runner-neutral ingestion, a different boundary and cause from F04 manifest declaration uniqueness. Not an independently observed product defect or demonstrated recurrence. The real alternate suite/file is valid. No adapter promotion. |

There is no observed independent recurrence after verified correction among these named root witnesses. This is not evidence that recurrence never occurs. Counts are limited to identified observations and executed controls; comparable recurrence opportunities, actual host/model effectiveness and quality improvement remain UNKNOWN. No generalized lesson promoted; evidence-backed existing lesson-candidate process remains owner-approved only.

## Actual replay and linked revisions

### Formatter: actual failure, repair and valid alternative

T005 public disposable fixture baseline B `a00928bd9a12a79269e24cd4de6fda3f061053ab`; first fix F1 `48dc03fe47f6cb7f2908dd622817fc02e27f4928`; repaired R `01b4b3419eccfce6e3af16b8fd8abbea95f94ed7`; valid alternate A `c86cedb8e00dd801151fbab852a94424388320af`. F1's narrow missing-value test passed but preservation assertion expected zero text, not placeholder: actual two-case failure despite the original symptom disappearing. R nullish equality and A nullish coalescing each pass 2/2 on both behavioral cases. Independent source review rejects F1 and accepts both actual fixes; R001 VERIFIED at 2/5 ledger charges, not on the narrow or failed receipt. Actual T005 overall 10 TAP invocations, 16 leaves, 13 pass/3 intended fail.

| Raw execution log | SHA-256 |
|---|---|
| f1-both.log | 23C2D08792141B6583E00B542224C484761829C524745B9FE08AC71CDC6FF079 |
| r-both.log | CE00A3B9D3EB940C1E3A6BF735B3A58E757D6BF80DF0C67650083DE1EBF3382F |
| a-both.log | 143E2EF81A6EF5C9467781377680C311A88ACEA613726FE48BBD0AAF39701B85 |

Unrelated U `be0e6aa86d34a5e411194277a3ea7d81924e2ff9`: scoped receipt remains valid for unchanged scope, exact receipt stale. M `680e09773471d556c304e3a58c8130314707439e`: config delta requires FULL/final; old receipt/ledger rejected, fresh exact full verification and independent source review performed, old ledger still stale. No inferred complete merge gate. These tests cover supplied missing/zero inputs, not arbitrary JS semantics.

### Packet: same incident, two roots, actual failure and preservation

Historical `df79c99051f4079d2ddfddd8e37d9053e13381f6` full suite failed s41 optional excerpt (raw full log B8E44F4A9A1A870F8E902EC55A032C009817E5A1EECB1422D8FCEC96A5137B40, lines 911–920). Original task candidate `24aabc1224e4503bbb9b9cbf1fe65fd65a927193` reproduced ordinary and historical long root lengths 54/56: each selected one, RC101 at expected T002 excerpt assertion (line 15312); short 19 falsely passed because the parser diagnostic contained marker spelling. The first interim repair exposed optional-excerpt redaction siblings in step 11/12; no verified fix prior to those exposures.

Final #163 integrated `68156607fba1c0ee522f03bd94e669fb633af37f`, test source SHA 6307EB9F6449F964083C71E79EDDA230BF1326E8C216501ABCAAE68033D22C02: short/ordinary/historical long each selected 1, RC0 (37.47/36.84/37.74s). Independent ordinary helper 1/1. Real emitted marker line and independent unbounded positive diagnostic must establish execution and redaction; bounded optional excerpt is either retained or explicitly dropped with required blockers/findings preserved. The actual legitimate alternatives were a portable marker retained (packet bytes 3652/3932/3948) and separate explicitly omitted filler control (3262/3542/3558; unbounded 4362/4677/4695), without a packet-budget increase.

| Actual final log / disputed-sensitivity probe | SHA-256 |
|---|---|
| short 19 | F7D8D938814ED7B43CDBC85A9FC6D31EC3D41E5CFB76F52D251AE6522D770106 |
| ordinary 54 | 1654798539D43CA4B89EA6F99C78D83F26C5FE570220EFC2BF5E53C4546A3190 |
| historical long 56 | 902DED9A7EFCC428C48BD1F09E247E109CA1F732389A005661209737AB9CA5FD |
| old parser && mutation | 6F90F61ECC10A11C273AABEFA0070E89541B66538135B765DAA2BCF7026A1E13 |

Only disputed parser sensitivity was mutated: restoring old && yields RC101 at exact line 15293 (required emitted marker), not an unrelated compile/setup failure. This is intentional negative evidence, not observed recurrence. No product runtime or packet budget change. Other OS/actual host behavior remains UNKNOWN.

### Runner evidence and historical manifest identity

T007 actual Vitest 5.1.2 / Node 22.23.2 public fixture `3d182bc41393d49c6e2401161bfb149b41e16280`: 14 native command observations, 2 PASS / 12 reject (8 UNPROVEN, 4 FAIL). Actual primary 3/3 required identities; actual distinct alternate Beta 1 passes; same names in different file/suite must stay distinct. Primary receipt SHA 048528664FFE16D8EE22C705D872CD66289DECBFA8FF7370EE33978C4D135540; alternate SHA 5A43A2504FD387AB8AD987FEEC9811658706FF6A0C23D809CC7CF140DEA1CE75. Negative controls include actual same-identity duplicate emission rejected at converter, and intentional ambiguous duplicate at native ingestion; they are not product failures. Retain runner-neutral native boundaries, disposable converter and exact negative checks.

Historical F04 reviewer-confirmed bad revision `3ffcffa783b48baf4182b228af0c7b82014704e7`, repaired #152 `bc87f8f585e3ef662fe3f1497ea196760d91fa15`; final hardening `46d9a78bd2dbb66b3704fdc1f1495f03b7a062de`. Fresh independent replay extracted exact historical and candidate git archives of tests/fixtures/v292 to separate external directories, modified only manifest declarations, executed actual Node grade.mjs from each:

| Exact revision/input | Observed | Raw log SHA-256 |
|---|---|---|
| 3ffcffa / duplicate first P01 required_case | RC0 (incorrect acceptance) | 103A480342243132C2CD6A0EE61BBAC9DAAE5C28B1E44D211B90C8C8B9B4F931 |
| c7d30fb / byte-identical mutated manifest | RC1, PAIRED_PILOT_INVALID: P01: duplicate required_case identity at index 1 | C7E56CB62E534661476B9B071D4A2304CF95986F044E8C4D82E23B8ADBF0876F |
| c7d30fb / four legitimate distinct file/suite/qualifier declarations (existing F04 valid test) | RC0 | 103A480342243132C2CD6A0EE61BBAC9DAAE5C28B1E44D211B90C8C8B9B4F931 |

Archive historical SHA DC3A151D46B8BD9A331E2FB547E91E2CEF6AE52CF4340D42B842B505B542CD41; candidate SHA 4234826D98AAC463A3922AA0ED808E76F95A0A1B5CF959C4A137E6E2D762F54F. Duplicate manifest SHA 678F027489AA187776CE9634FE1F6D3F32F7F7761D295E6E1866A4C4DE54446C in both archives; valid alternative manifest SHA EC6CDA5AB212DD52A850E46488B38221CF3462B1D61C26A011D39B83C12CF508. The identical success reports are expected because P01 is manifest-only; rejection must happen at validation, before grading. This is direct regression replay, not a mutated product or synthetic stdout.

## Required verification and custody

At exact c7d30fb, actual `node --test tests/fixtures/v292/paired-pilot/grader/review.test.mjs`: 82 tests / 82 pass / 0 fail / 0 skip / 0 todo / 0 cancelled, RC0 (65.969s wall). Raw SHA 32D1785A99C6976B8258559D43DFB560451CBDD247FD5781389DD6B517490D36.

Actual `node tests/fixtures/v292/paired-pilot/grader/grade.mjs`: RC0; manifest valid; P05/P08 executed with valid streams and both intended RED reasons matched. Each matrix stage0 original/regression/control F/P/P, stage1 P/F/P, stage2 P/P/P. Narrow rerun misses stage1; preservation control catches it. Twelve other assigned tasks are manifest-only, not executed. Live host trials NOT_RUN_OFFLINE; no quality or review-round reduction claim. Raw SHA 103A480342243132C2CD6A0EE61BBAC9DAAE5C28B1E44D211B90C8C8B9B4F931.

External evidence root B3-v297-t009-replay: commands.json, f04-rows.json, exact archives/logs, prior-evidence-verification.json and sha256.txt, manifest SHA 62BFCD5B09372E55C20AF29F6BCD1EFB282F1D2D005CD70EE634951F5B1416EF. Independently rehashed 351 preceding evidence entries (97 T005, 115 T007, 139 T008), all matched retained manifests; verification JSON SHA 5836056431E6E5B3C9EEEAACB30356242A92DBE23FCD862C55517035DD93BB56. Prior manifests:

- T005: EF8060CD89492A34C9AE6EE5F0E6DF625DF1C600AADAAE4D75C581B57B8A5219; CF3AEF8850A784B3C359DA0E1FFF9DDB4070AF2B7EB8D6FD530844599DB1D8A9.
- T007: 1F722A29A62FBF380DD1AF2520E03BF98099CF85397EE7595E228F3FF958CFF9.
- T008: 8BD50295182EEE74AFB925D1576D76C742DE73F03DA3DF0D003953E6D7CFC86A; B283943A513521D6ECA3D3B86BBB5A36C698C41F410E7C8615CB717E3C652F05.

Retain exact previous evidence instead of rerunning unchanged tests unnecessarily. No default-context growth, no edits to debugging guidance; no release readiness claim. Parent owns independent review and integration.
