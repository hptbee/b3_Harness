# v2.9 baseline audit of v2.8.1

**Decision — CHANGES_NEEDED.** The highest risks are premature dependency readiness, losing another task's evidence, permitting a duplicate PR reply and reporting a miswired hook as healthy. Fix these before using this baseline for a release candidate.

| Baseline | Evidence |
| --- | --- |
| Source | [main at 1eb3aeb](https://github.com/hptbee/b3_Harness/commit/1eb3aebdb2e4445610541bbabb9b44b4176f9da1) on 2026-12-19. The annotated tag [v2.8.1](https://github.com/hptbee/b3_Harness/releases/tag/v2.8.1) resolves to the same commit. |
| Scope | Repository-wide inventory with targeted source, contract and test inspection. No working tree or uncommitted product changes were supplied. All source links below pin this commit. |
| Findings | 15 confirmed by source or repository metadata. CRITICAL 0 · HIGH 5 · MEDIUM 7 · LOW 3. Confidence is HIGH for the specific control flow or metadata described. |
| Runtime coverage | **INCOMPLETE.** The Rust scenarios below are regression cases to run. Only the structural checks and isolated shell fixtures listed at the end ran in this audit. |
| Change boundary | Report only. No product, test, configuration, release or workflow changes. |

## Findings and regression cases

### High priority

#### R01 · HIGH · Pending integration can unlock downstream work

[Progress parser](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/paths.rs#L1450) · [proof admission](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/runs.rs#L2870) · [promotion](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/runs.rs#L3197) · [claim propagation](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/runs.rs#L3215)

A completed row qualifies for proof evaluation. After other checks pass, any integration value except `output_ready` on a non-isolated completed row becomes `integrated`. This includes explicit `pending` and spelling errors. A unit and its claims can satisfy dependencies requiring integration even though integration was never recorded.

**Regression.** In the [stage C test](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/tests/run_intelligence.rs#L10021), keep all source and review evidence valid. Set integration to `pending`, then an invalid value. Neither should prove integration or admit U002. Keep positive controls for `output_ready` and `integrated`. Require an explicit valid state and handle legacy rows separately.

#### R02 · HIGH · A committed shared output can remain eligible after it changes

[Drift check](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/runs.rs#L2997) · [receipt target](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/runs.rs#L3085) · [commit fingerprint](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/verify.rs#L2242) · [output publication](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/runs.rs#L3208)

The post-commit scope comparison excludes `output_ready`. When the row has a commit, receipt verification still targets that recorded commit. With no separate watched-path check, a subsequent commit to the same output can leave its older proof available to a consumer on the current checkout.

**Regression.** Extend the [dirty-worktree case](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/tests/run_intelligence.rs#L5286). Verify shared A at c1, record `completed/output_ready`, then commit a change to A's file at c2 and leave the tree clean. B depending on `A@output_ready` must wait for new evidence. An unrelated c2 must preserve readiness. Keep the isolated-worktree integration path separate.

#### R03 · HIGH · A fresh verification can replace a peer's receipt

[Valid IDs](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/plan.rs#L145) · [filename rule](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/paths.rs#L511) · [worker assignment](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/paths.rs#L652) · [removal](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/verify.rs#L4513) · [publication](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/verify.rs#L4777)

`T1` and `T1-a` are distinct valid task IDs. A worker assigned T1 passes the filename check for `T1-a.verify` because a hyphen is a suffix separator. When `--reuse-from` is absent, the destination identity checks before deletion and publication are skipped. A misrouted fresh check can remove the other task's existing receipt even if the new check later fails. This case needs no timing race. The v2.8.1 reuse checks and exact lookup priority solve different paths.

**Regression.** Extend the [worker ownership cases](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/tests/state_home_worktrees.rs#L928) with concurrently assigned IDs split by `-`, `_` and `.`. Verify that peer receipts and logs remain byte-identical for fresh and reused work, including omitted task IDs. Resolve exact task ownership before interpreting suffixes. Keep unambiguous same-task retries valid.

#### R04 · HIGH · Incomplete PR reads can unblock a duplicate mutation

[Thread read](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/pr/github.rs#L872) · [completeness check](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/pr/github.rs#L825) · [reply scan](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/pr/github.rs#L3182) · [absence classification](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/pr/github.rs#L3284) · [journal](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/pr/github.rs#L3316)

A pending reply with a marker and no returned comment ID enters reconciliation. A missing or null thread can produce no candidate, just like a complete scan with no matching reply. The single-thread read omits the snapshot that enables strict completeness checks. Both paths can persist `RECONCILED_ABSENT` and permit a retry. The [resolve path](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/pr/github.rs#L3161) also treats a missing [resolution flag](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/pr/github.rs#L1718) as false.

**Regression.** Mock a null thread, a wrong thread ID, incomplete comment pages, count mismatches and missing `isResolved`. Keep writes blocked on inconclusive evidence. Only an identified, complete negative result may clear the operation as absent. A positive marker must reconcile without reposting.

#### R05 · HIGH · Hook verification can accept the wrong event

[Codex event definition](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/hook/install.rs#L194) · [installer](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/hook/install.rs#L665) · [command detection](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/hook/install.rs#L384) · [verification](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/hook/install.rs#L698) · [success result](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/hook/install.rs#L905)

The installer encodes the host, event and matcher. Verification checks the event's array for a generic managed command. Grouped hooks also skip matcher and inner type validation. A valid Stop command copied into the PreToolUse group can therefore yield `VERIFY_OK` while the intended pre-tool handler is absent.

**Regression.** Mutate one field at a time in generated host fixtures. A wrong host, event, matcher or nested command type must fail verification. Preserve unrelated user hooks and accept the unchanged canonical entry. Recheck actual event delivery separately on each host.

### Medium priority

| ID | Evidence and effect | Repair and regression check |
| --- | --- | --- |
| R06 · MEDIUM | [Integrated scope drift](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/runs.rs#L3067) emits `SCOPE_MODIFIED_AFTER_COMMIT`. The [change classifier](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/runs.rs#L3246) looks only for `STALE` or `CHANGED`. The run flags A, yet the [invalidation pass](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/runs.rs#L3506) can retain completed consumer B without another change signal. | Use a structured change reason. In A → B → C with disjoint scopes, change only A after A and B complete. Without explicit change flags, revoke B's old proof and keep C waiting. Check an independent branch remains available. |
| R07 · MEDIUM | [Full inspection](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/runs.rs#L4102) and [resume](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/packets.rs#L1869) honor explicit progress blockers. The [task packet](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/packets.rs#L1380) builds a separate list and can emit [PACKET_OK](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/packets.rs#L1607) for an otherwise eligible task. This is conflicting guidance. It does not establish that a worker was launched. | Extend the [blocker fixture](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/tests/run_intelligence.rs#L5025) to request a task packet in compact and JSON format. Both must expose the run-level blocker. Removing it should restore the clean result. |
| R08 · MEDIUM | After the [pending write](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/pr/github.rs#L2422), a successful remote mutation can be followed by a failed local terminal write. The [append helper](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/pr/state.rs#L626) can return false, which the [success path](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/pr/github.rs#L2562) discards. The next action encounters pending state despite the earlier success response. | Fault only the final persistence step. Preserve the remote success and object ID, surface the incomplete journal and require reconciliation before the next write. Never repeat the remote operation to repair local state. |
| R09 · MEDIUM | [Explicit binary selection](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/hook/install.rs#L279) permits a renamed executable such as `b3-v2.8.1`. [Ownership detection](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/hook/install.rs#L378) only accepts `b3` and `b3.exe`. [Uninstall](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/hook/install.rs#L595) can leave generated JSON hooks behind and verification can reject an installation it created. | Either reject unsupported names before writing or track generated entries precisely. Exercise install, verify, upgrade and uninstall with a renamed binary and an adjacent user hook. |
| R10 · MEDIUM | A forced product relocation [reads the old home](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/adapters/product.rs#L465), [publishes the new one](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/adapters/product.rs#L621), then [updates skill links](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/adapters/product.rs#L654). An early [non-link conflict](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/adapters/product.rs#L126) can leave old links behind. Retry loses the earlier root and refuses those links as unowned. | Relocate from A to B with a conflicting user directory before a remaining A link. Preserve the directory. After the owner moves it, retry must succeed. Validate all destinations before publishing the new home and keep interrupted updates recoverable. |
| R11 · MEDIUM | [Project set](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/config.rs#L3304) and [validate](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/config.rs#L3377) use fresh defaults. [Runtime](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/config.rs#L1521) applies project settings over personal ones and [reverts an invalid sizing group](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/config.rs#L1369). With personal `xs_max_loc=250` and project `s_max_loc=200`, both files validate independently but the effective project setting is lost. | Check the merged candidate before reporting success. Test this pair and a valid override. Compare the validation result, warnings and `get --sources` against the effective sizing values. |
| R12 · MEDIUM | The [Unix preflight](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/scripts/ci-preflight.sh#L1) is tracked as mode `100644`. Both the [CI guide](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/docs/ci-architecture.md#L56) and [scripts guide](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/scripts/README.md#L13) tell contributors to invoke it directly as `./scripts/ci-preflight.sh`. A normal Unix checkout lacks the execute bit. | Track it as executable or document an explicit Bash invocation consistently. Check the Git mode and use a clean Unix checkout for the documented command. Verify the Bash version needed by [proof parsing](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/scripts/ci-preflight.sh#L102) separately on macOS. |

### Low priority

| ID | Evidence and effect | Repair and regression check |
| --- | --- | --- |
| R13 · LOW | [Duration parsing](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/plan.rs#L848) accepts any positive `u64`. [Critical-path accumulation](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/src/guard/plan.rs#L1891) adds weights unchecked. Two connected tasks with durations `u64::MAX` and 1 exceed the type and can panic with overflow checks or wrap without them. | Use checked addition and return a plan error. Test both overflow and the largest representable path in debug and release. |
| R14 · LOW | The [thread lifecycle reference](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/skills/engineering/pr-feedback/references/thread-lifecycle.md#L49) resolves to `skills/review-loop/convergence.md`, which is absent. | Correct the relative target to `../../../../review-loop/convergence.md` and check resolution against the tracked tree. |
| R15 · LOW | The [roadmap introduction](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/docs/roadmap.md#L3) still places v2.8.1 on a development branch. The [crate](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/Cargo.toml#L3), main and release tag agree on v2.8.1. | Refresh the baseline statement and check it against the tag when closing the milestone. |

## Coverage and remaining evidence

| Workflow | Checked on the baseline | Still to demonstrate |
| --- | --- | --- |
| Ship and research-ship | Progress parsing, source and claim propagation, committed output checks, dependency invalidation, worktree ownership, packet and resume paths. R01–R03, R06–R07, R13. | Interrupt and resume two shared workers and one isolated worker. Change a committed input and a research source independently. Reconcile before redispatch. |
| PR resolve and review | Pending writes, marker lookup, remote confirmation, journal persistence, review ledger and Bugbot reservation paths. R04 and R08. | Simulate incomplete reads and persistence failure first. On Cursor check one native dispatch per unchanged target, superseded responses and the optional `off`, `auto`, `required` modes. |
| Refactor and audit | Checked scope and inventory guidance, mechanical and symbol check requirements, read-only boundaries, and the command-to-adapter map. | Test a rename across consumers, a reverted manifest delta, and both empty-diff whole-repo and subsystem audits. Compare product and run state before and after read-only operations. |
| Runtime and release | Looked at timeout configuration, child and pipe cleanup, installer selection, hook identity, config precedence and release packaging. R05 and R09–R12. | Run native timeout, interruption, pipe, worktree and upgrade tests on the supported operating systems. Verify checksums against downloaded artifacts and preserve user settings during rollback. |

### Historical checks

- Revisited the [activation failures](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/research/validation/failures.md). The current descriptions narrow generic problem solving and architecture, consolidate React state and hooks, and separate backend, data, API design and authorization concerns. A description comparison cannot establish activation. Retest fresh discovery across project and global install paths.
- Rechecked the [v2.6 record](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/research/validation/v2-6-adaptive-autonomy.md), [v2.8 integration notes](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/research/validation/v2-8-intelligent-orchestration.md) and [v2.8.1 receipt and stage changes](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/research/validation/v2-8-1-daily-command-optimization.md). The pending-state and committed-drift scenarios extend the existing stage and recovery tests. Exact receipt lookup and canonical parsing on reuse do not cover R03.
- Carry forward the [deferred observations](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/research/validation/v2-8-1-daily-command-optimization.md#L65) as test targets. SR-02 covers concurrent publication. SR-04 covers incomplete directory reads and path identity. SR-05 covers file identity during open. SR-06 and SR-08 cover filesystem case and extension handling. R4 covers prefilter and canonical parser agreement. These are outside the 15 confirmed findings.

### Host and release evidence

| Host | Live result at this commit | First live check |
| --- | --- | --- |
| Cursor | NOT_VERIFIED | Fresh discovery, review and native Bugbot dispatch and reuse when available |
| Codex | NOT_VERIFIED | Project install, hook event mapping, parallel worktrees and interrupted resume |
| Antigravity | NOT_VERIFIED | Plugin discovery, overlapping tasks, exit and dispatch handoff |
| Claude Code | NOT_VERIFIED | Hook grouping, permission handling and recovery across compaction |

Historical [Cursor](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/research/validation/cursor-host-v2.md), [Codex](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/research/validation/codex-host-v1.md) and [Antigravity](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/research/validation/antigravity-host-v1.md) records describe earlier versions. A current CLI fixture or an earlier live observation cannot certify this tag.

The [release workflow](https://github.com/hptbee/b3_Harness/blob/1eb3aebdb2e4445610541bbabb9b44b4176f9da1/.github/workflows/release.yml#L158) defines four binaries. The [published release](https://github.com/hptbee/b3_Harness/releases/tag/v2.8.1) listed only the Windows x64 executable and `SHA256SUMS.txt` at inspection. Linux x64 and both macOS binaries were absent. This is a distribution gap for those targets. It does not show that their builds failed. The workflow definitions reported active, with zero Actions runs returned for the baseline commit at inspection. No real binary or checksum file was downloaded.

### Checks executed

| Check | Result |
| --- | --- |
| Recursive Git tree at the pinned SHA and local byte comparison using the Git blob ID for each fetched file | 754 tracked files inventoried. 238 selected files matched, including all 48 Rust source files, 14 files under tests, command and adapter sources, workflows, skills, rules, scripts and current validation records. Content matching is separate from manual review coverage. |
| Read-only Python inventory of the pinned snapshot | 14 command names matched 14 adapter names. 25 canonical skills plus 14 wrappers met the checked 4,000 byte file and 280 byte frontmatter limits. The LF byte calculation gave 2,555 + 5,115 + 5,988 = 13,658 always-on bytes. This measures static bytes only. |
| Static path and CI inventory | 563 literal relative Markdown link occurrences checked against the tracked tree. One missing destination, R14. All 13 top-level Rust integration test names appear in the Windows shard lists. 414 YAML fixture paths inventoried. |
| `bash -n scripts/bootstrap-b3.sh` and `bash -n scripts/ci-preflight.sh` | Both parsed successfully. Syntax checks do not check Git executable mode. |
| Isolated Linux x64 Bash fixture | Six expected outcomes. Dry run and installation of 2.8.0 succeeded. A mismatched pinned version and a bad checksum were rejected without changing the installed bytes. Upgrade to 2.8.1 and rollback restored the expected bytes and preserved a user file. |

**Reproduce the fixture.** Use disposable bundle and install directories, including a space in each path. Place a local stand-in named `b3-x86_64-unknown-linux-gnu` in the bundle that accepts only `--version` and prints `b3 <version>`. Generate a matching `SHA256SUMS.txt`. Run `bash scripts/bootstrap-b3.sh --release-dir "$bundle" --install-dir "$dest" --version v2.8.0` first with `--dry-run`, then without it. Add a sentinel in the install directory. Change the stand-in to 2.8.1 and regenerate the checksum while retaining the old pin. Next use the new pin with an all-zero checksum. Restore the correct checksum, upgrade using the new pin and run the same installer with `--rollback` in place of the version flag. Compare the executable, backup and sentinel after each step. No system installation is needed.

**Limits.** Targeted static review covered selected control paths and tests. The 414 YAML case bodies, 100 other research files and two knowledge files were excluded from content checks. No exhaustive line-by-line review is claimed. Rust, Cargo and PowerShell were unavailable. Native tests, formatting, Clippy, strict CLI context measurement, PowerShell bootstrap, live IDE behavior and runtime cost remain unverified here. No live PR feedback mutations were used as test cases.

## Recommended sequence

1. In the repair PR, add failing regression cases for R01–R05 first. Pair R06 and R07 with the proof changes, R08 with reconciliation and R09 with hook identity. Then address R10–R15. Keep valid neighboring cases green.
2. Run the focused tests and the full locked suite on the final repair commit. Check formatting, Clippy, release build and strict context measurement. Reconcile the deferred observations against evidence.
3. In the validation PR, record live capabilities per host and install, upgrade, checksum and rollback outcomes per advertised target. Keep gaps visible and defer the stable release decision until blockers are resolved.
