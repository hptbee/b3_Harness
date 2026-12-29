# Decision 030 — Priorities after v2.9.7

**2026-12-29 · ADAPT · Planning only.** This decision changes the order of the [proposed milestones](../../docs/roadmap.md#proposed-follow-up-milestones). It grants no implementation, merge or release authority.

## Why start with a patch?

The owner supplied an external product audit of [v2.9.7 at 6e0523a](https://github.com/hptbee/b3_Harness/tree/6e0523afe25e037a76e74c4488ae7110a3fdc35f). It examined the whole product, including behavior that predates that release. Treat its observations as leads to reproduce. The audit's estimates are neither deadlines nor acceptance evidence.

The auditor reported 846 passes and 15 failures on Linux. Twelve involved enclosing Git or state topology, including a bare repository. Three involved configuration assertions. The audit environment had a placeholder `.git` above temporary fixtures. [PR #178](https://github.com/hptbee/b3_Harness/pull/178) records two successful 861-test Linux runs on the same revision. The counts alone do not establish the cause of any failure. Vary ancestry and concurrency separately, keep a real nested bare repository as a distinct control and preserve the original failure diagnostics.

Isolating confirmed fixes gives later measurements a stable baseline. Combining them with caching or review changes would make failures and cost differences harder to attribute.

## Disposition of audit findings

These local IDs map the review to the roadmap. Only the first four belong to the hotfix, alongside fixture isolation and release checks.

| ID | Evidence or question | Decision |
| --- | --- | --- |
| F01 | The auditor reported lost updates in 5 of 20 concurrent pairs despite 40 successful exits. [Config editing](../../src/config.rs) reads and validates before an [atomic file replacement](../../src/fs.rs). | **v2.9.8** Protect the whole transaction. Verify distinct keys, conflicting writes and rejection without partial updates. The reported frequency is specific to that run. |
| F02 | [State resolution](../../src/guard/paths.rs) selects an [enclosing Git root](../../src/git.rs) before validating the common directory. | **v2.9.8** Prove the selected identity against Git for supported topologies, including a valid parent checkout. Preserve rejection of invalid roots. |
| F03 | [The JSON parser](../../src/json.rs) trims a broader set of characters at the boundary than [RFC 8259 §2](https://www.rfc-editor.org/rfc/rfc8259#section-2) permits. | **v2.9.8** Cover both parser entry points and legal characters inside strings. |
| F04 | [PR resolution](../../src/pr/github.rs) assumes 300 files per page. [GitHub's commit endpoint](https://docs.github.com/en/rest/commits/commits#get-a-commit) distinguishes the default 300-file pagination threshold from the explicit `per_page` limit of 100. | **v2.9.8** Test consistent pagination and incomplete results with a mock. No live failed resolution was established. |
| F05 | The [product installer](../../src/adapters/product.rs) suggests tracking a machine-specific home pointer and protects a conflicting path. | **v2.9.11** Test local binding and shared version identity across two paths. Preserve overwrite protection and existing user files. |
| F06 | [Guard help](../../src/cli.rs) can omit required flags and examples. | **v2.9.11** Check examples and exit codes for five common guards against the CLI. |
| F07 | [Run errors](../../src/guard/runs.rs) can return plain text when JSON is requested. | **v2.9.11** Test the no-active-run case with a machine-readable error and preserve existing callers. |
| F08 | [Hook status](../../src/hook/install.rs) can show enabled preferences alongside missing installations. | **v2.9.11** Distinguish configuration, installation, effective behavior and live evidence. |
| F09 | [PR diagnostics](../../src/pr/github.rs) and [verification redaction](../../src/guard/verify.rs) differ. No disclosure was established. | **v2.9.11** Check redaction parity with synthetic diagnostic samples. |
| F10 | Some [process capture paths](../../src/process.rs) buffer entire streams. The audit did not measure memory exhaustion. | **v2.9.11** Test bounded capture, interruption, explicit truncation and cleanup. |

## What moves and what stays deferred

- **v2.9.9** takes the former v2.9.8 efficiency work. Measure repeated work and review overhead with the [existing protocol](../../docs/evaluation.md#optimization-measurement-proposed-methodology). Preserve [Decision 028](decision-028-v2-9-5-research-closure-and-deferred-optimizations.md) and the [v2.9.6 cache rejection](https://github.com/hptbee/b3_Harness/pull/137). Assess a changed base and shared Bugbot capacity independently under the [ledger contract](../../review-loop/spec.md#ledger-charge-accounting).
- **v2.9.10** takes the former v2.9.9 self-evaluation work, including [OBS-01 and OBS-02](../validation/v2-9-9-review-observations.md). Earlier plans and release records retain their original milestone labels. The [v2.9.7 public comparison](../validation/v2-9-7-extension-pilot-results.md) tied at 4/4 per arm. Quality, review rounds and cost require separate measurement.
- **v2.9.11** pilots optional previews and project-native proof alongside developer experience work. Use the [Vitest experiment](../validation/v2-9-7-vitest-evidence.md) before proposing a production adapter. Retain the small-change fast path.
- **v3.0 RC** evaluates compatibility, recovery and revision-bound approvals. Require a reproducible gap before adopting additional snapshots or fingerprints. [Stable criteria](../../docs/roadmap.md#v30-release-candidate--v30-stable) and [platform requirements](../../docs/roadmap.md#release-validation-policy) still apply.

Keep multi-repository orchestration, a separate runtime or scheduler, a model gateway, persistent telemetry and a dashboard [deferred](../../docs/roadmap.md#deferred-work). Revisit distribution and contributor tooling when adoption creates a concrete need. A pilot may conclude that existing behavior should stay unchanged.
