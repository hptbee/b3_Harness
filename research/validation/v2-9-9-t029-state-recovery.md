# v2.9.9 state durability and quarantine recovery

A valid archive is **custody evidence, not governance authority**. The historical
17/40 ledger and receipt bytes survived, but the exact original cloud run marker
and complete native state were not recovered. The local Windows initial campaign
and later Windows technical runs are distinct identities. Never use another run's
marker, reconstruct historical metadata, reset charges, or silently reapprove review.

## Native checkpoint procedure

As the Parent (not a worker/subagent), at an existing terminal, idle run boundary, verify that all native writers have
finished. Use a new absolute archive directory outside the product and configured
B3 state base, with an existing private, user-controlled, local non-link parent. Also keep the destination outside the Git common directory, primary repository and registered linked worktrees. Unsupported or unresolved Git layouts fail closed. The command uses existing
repo/namespace locks, native terminal/idleness and schema checks, inventory of every
file and empty directory in the canonical run subtree, and a second complete source
scan. Active claims, lock artifacts, transient files, invalid paths, links, ambiguous
case aliases and observed drift fail closed. The archive is staged and published
only into a new reserved destination; the manifest is published last as the commit marker. A left-behind partial directory or incomplete destination is not a valid archive. Payload and manifest files are flushed; crash/power-loss durability of directory metadata depends on the filesystem, so always verify the independently retained digest after recovery.

- `b3 guard state-backup --action snapshot --repo-root <repo> --namespace ship --run-id <id> --archive-dir <absolute-new-dir>`
- Save the printed manifest digest independently alongside the exact source revision,
  run identity and release evidence. Retain the full directory, not only selected
  ledger/receipt files. Do not put private campaign state in a public repository.
- `b3 guard state-backup --action verify --repo-root <repo> --namespace ship --run-id <id> --archive-dir <absolute-archive> --manifest-sha256 <independently-retained-digest>`
- `b3 guard state-backup --action restore-quarantine --repo-root <repo> --namespace ship --run-id <id> --archive-dir <absolute-archive> --manifest-sha256 <digest> --quarantine-dir <absolute-new-dir>`

On Unix, every newly created directory and file (including staging, payload and
manifest) uses creation modes 0700 and 0600 respectively, restricted further by
the process umask. Do not broaden them. On Windows, the command cannot verify the
effective ACL with the current dependency-free primitives. Writes require the
caller to first verify the parent is private and ACL-inheriting, and explicitly
supply the additional --private-parent-confirmed flag to the snapshot and restore-quarantine examples above; this acknowledges custody requirements, not
native ACL enforcement. Read-only verify does not require that flag. Neither
mode nor flag is governance authorization. Do not use shared/synchronizing
destinations with broader access. This procedure assumes no hostile concurrent
parent-directory/ACL mutation or concurrent Git worktree topology changes; independently verify digest and custody after
recovery.

The manifest capture_head records the caller worktree HEAD at capture time only,
not any historical reviewed/authorized revision. Original progress, ledger and
receipt bytes remain unchanged and carry their own identities.

Quarantine is a byte-verified non-native copy with an explicit manifest and payload.
It is never activated or put into canonical state. No existing archive or quarantine
is overwritten. Interrupted stages are retained for diagnosis, and a retry requires a
new destination. Current commands cannot prove that an archived ledger is the latest
accounting state once the authoritative original is missing. A digest of authentic
older bytes is not a monotonic ledger high-water mark. Authoritative restore,
automatic rollback/re-activation, repository relocation and successor authority are
therefore deliberately unsupported. Existing native ledger/check/receipt gates
remain mandatory. A historical archive can also contain references to external repo
material; custody of the run subtree does not certify those referenced sources,
platform validation, or freshness.

A Parent workflow checkpoint before environment disposal may invoke the documented command after all workers and reservations are confirmed quiescent, with the owner-selected private destination and independently retained manifest digest. Do not invoke automatic capture from a live verification or ledger mutation: those
writers have independent locks or claims, and capturing at an arbitrary command
boundary can yield incomplete closure. Use the explicit terminal checkpoint only,
after all writers finish, and independently retain its digest. This is a
non-authoritative prospective mechanism; historical 17/40 remains blocked. Unix creation-mode regression is included but actual Linux/macOS execution remains NOT_VERIFIED on this local Windows host.
The focused recovery test is mounted from tests/reliability/state_backup_recovery.rs into the existing state_home_worktrees test binary, preserving existing CI shard enumeration. Use cargo test --offline --locked --test state_home_worktrees state_backup_recovery::archive_terminal_run_and_restore_only_quarantine -- --exact for the focused gate.

The disposable stale-custody control captures A, advances the same native run through a real successful verification command, then captures B including the new native receipt. A remains valid custody; restoring A only to quarantine does not change the current-run pointer or newer native receipt. The canonical run destination is refused; the restored A intentionally lacks the new receipt, and B plus the live receipt retain identical bytes and the live receipt passes native verify-check. This proves stale custody isolation, not an accounting high-water mechanism or ledger recovery.
