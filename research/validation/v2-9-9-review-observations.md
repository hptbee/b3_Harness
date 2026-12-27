# v2.9.9 - Future self-evaluation observations from v2.9.6 review

**Status: INVESTIGATE / LOW / non-blocking.** Origin: independent review of [PR #148](https://github.com/hptbee/b3_Harness/pull/148), reviewed candidate `46d9a78bd2dbb66b3704fdc1f1495f03b7a062de`. The owner accepted these as future investigation for v2.9.9; neither is a release blocker or a production runtime defect. No implementation commitment. The published [v2.9.6 release](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.6) is separately bound to `ed2bd43cf9afd6362ae8137a12b6cb692a9c6b78`.

## OBS-01 - Experimental order distribution balance

- **Current contract:** The historical v1 manifest requires every arm to occupy every position at least once. `ABC` x12, `BCA` x1, `CAB` x1 meets that structural minimum and is correctly accepted despite a skewed distribution. Acceptance does not establish statistical counterbalance or actual execution.
- **Future investigation:** Define and preregister acceptable counterbalancing/order distribution, evaluate position effects and bias, and compare balanced rotation or suitable randomized designs. Report actual observed assignment distributions, not just the declared flag.
- **Acceptance for any future change:** Use representative balanced, skewed and incompatible permutations as discriminating controls; separate structural validity and statistical adequacy; report sample size, uncertainty, position effects and legitimate small-sample limits. Preserve historical manifest semantics or explicitly version any stronger contract; do not mislabel historical accepted designs as defects.

## OBS-02 - Narrow test selector precision

- **Current contract:** Historical Node replay uses an escaped regex for `--test-name-pattern`. A different test containing the original name can also be selected. Independent review observed an additional passing test in stage0 and stage1 narrow invocations; existing P05/P08 have no current collision. Unexpected failed matching tests are already rejected; legitimate passing controls remain compatible.
- **Future investigation:** Examine exact source/suite-qualified test identity, anchor/escape semantics, nested suites and duplicate names, Node runner version differences, expected versus observed identities, and narrow execution isolation.
- **Acceptance for any future change:** Use positive and negative substring collisions, duplicate/nested suite names, regex metacharacters, valid alternate passing controls and expected failures across supported Node versions. Prove selected identities and expected observation boundaries without losing legitimate historical replay behavior or weakening failure attribution. Distinguish a narrower execution measurement from overall replay correctness.

Keep these in the [v2.9.9 self-evaluation roadmap](../../docs/roadmap.md#v299--harness-self-evaluation). The v2.9.7 recurrence-prevention, v2.9.8 efficiency and v3.0 RC/stable boundaries remain unchanged.