# v2.9.10 - Self-evaluation observations from the v2.9.6 review

**INVESTIGATE / LOW / non-blocking.** Independent review of [PR #148](https://github.com/hptbee/b3_Harness/pull/148) raised these observations on candidate `46d9a78bd2dbb66b3704fdc1f1495f03b7a062de`. The published [v2.9.6 release](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.6) is separately bound to `ed2bd43cf9afd6362ae8137a12b6cb692a9c6b78`.

The filename preserves the original v2.9.9 assignment for historical links. [Decision 030](../decisions/decision-030-post-v2-9-7-roadmap.md) moves both investigations to [v2.9.10](../../docs/roadmap.md#v2910--harness-self-evaluation--workflow-quality). Neither observation is a release blocker, a confirmed production defect or a commitment to change behavior.

## OBS-01 - Experimental order distribution balance

- **Current contract:** The historical v1 manifest requires every arm to occupy every position at least once. `ABC` x12, `BCA` x1, `CAB` x1 meets that structural minimum and is correctly accepted despite a skewed distribution. Acceptance does not establish statistical counterbalance or actual execution.
- **Future investigation:** Define and preregister acceptable counterbalancing/order distribution, evaluate position effects and bias, and compare balanced rotation or suitable randomized designs. Report actual observed assignment distributions, not just the declared flag.
- **Acceptance for any future change:** Use representative balanced, skewed and incompatible permutations as discriminating controls; separate structural validity and statistical adequacy; report sample size, uncertainty, position effects and legitimate small-sample limits. Preserve historical manifest semantics or explicitly version any stronger contract; do not mislabel historical accepted designs as defects.

## OBS-02 - Narrow test selector precision

- **Current contract:** Historical Node replay uses an escaped regex for `--test-name-pattern`. A different test containing the original name can also be selected. Independent review observed an additional passing test in stage0 and stage1 narrow invocations; existing P05/P08 have no current collision. Unexpected failed matching tests are already rejected; legitimate passing controls remain compatible.
- **Future investigation:** Examine exact source/suite-qualified test identity, anchor/escape semantics, nested suites and duplicate names, Node runner version differences, expected versus observed identities, and narrow execution isolation.
- **Acceptance for any future change:** Use positive and negative substring collisions, duplicate/nested suite names, regex metacharacters, valid alternate passing controls and expected failures across supported Node versions. Prove selected identities and expected observation boundaries without losing legitimate historical replay behavior or weakening failure attribution. Distinguish a narrower execution measurement from overall replay correctness.

Record any new observations separately from the historical replay results.
