# v2.9.9 state durability and quarantine recovery

A valid archive is **custody evidence, not governance authority**. The historical
17/40 ledger and receipt bytes survived, but the exact original cloud run marker
and complete native state were not recovered. The local Windows initial campaign
and later Windows technical runs are distinct identities. Never use another run's
marker, reconstruct historical metadata, reset charges, or silently reapprove review.

## Native checkpoint procedure

At an existing terminal, idle run boundary, verify that all native writers have
finished. Use a new absolute archive directory outside the product and configured
B3 state base, with an existing local non-link parent. The command uses existing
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

Do not invoke automatic capture from a live verification or ledger mutation: those
writers have independent locks or claims, and capturing at an arbitrary command
boundary can yield incomplete closure. Use the explicit terminal checkpoint only,
after all writers finish, and independently retain its digest. This is a
non-authoritative prospective mechanism; historical 17/40 remains blocked.