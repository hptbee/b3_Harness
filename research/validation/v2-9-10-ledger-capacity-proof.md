# v2.9.10 T013 - capacity diagnostic evidence binding

The implementation and its non-guidance read dependencies are unchanged from source commit 244c5f252a71e5da71028efedabd1707a6457241 at plan-v8 baseline 68668ce790e5352d0a31bfd8e669da1de34575a8 (scoped Git diff RC0). The earlier native receipt bound live hierarchical guidance; proposed T016 guidance evolution exposed that dependency. Plan v8 distinguishes frozen historical guidance from live implementation/behavior evidence. This report preserves the original proof boundary and binds the new T013#4 native behavioral run; it is not a substitute for that run. See [Wave 7-8 safe reuse and compatibility evidence](v2-9-10-safe-reuse.md).

## Preserved source and verification evidence

- Opt-in read-only initial hypothetical capacity uses one authoritative inventory and existing charge/cap rules. Forecast RC0 is diagnostic only, not ledger acceptance or authorization; shared required or ambiguous configuration is UNKNOWN.
- Released binary RED: unknown option RC1. First candidate direct native selector 1/2 (one failure: invalid max_iterations recorded as warning instead of invalid_keys); corrected all warning/key/layer ambiguity to UNKNOWN. Corrected unit selector initial_ledger_feasibility 2/2 PASS RC0 (0 failed/ignored/measured; 245 filtered). Original exact native integration selector v2910_initial_ledger_feasibility VERIFY_PASS RC0, 14,961 ms, fresh receipt SHA256 96cd22e6706767ab5ea05aa4460a58448be1bbe334ae0f3d60c73c4d980a28fc; two matching active test declarations, success log not retained. Historical selectors v297_capacity 3/3 (107.55 s), v297_adaptive_capacity 3/3 (43.78 s), v299_t007 3/3 (11.29 s), all RC0, zero failures/ignored/measured and 76 filtered each. These counts are historical exact-source evidence, not newly executed at v8.
- Policy-hashed inventory.rs blob 6913aef57d18dd9e00a72ca4b8472a8e4d1d40fc and scope.rs blob 77328bd54474e6f217ea6359e3185fbf7e37f7ee remain exact, with no adaptive policy/history validator change. Independent correctness/accounting and architecture reviews accepted corrected source; ordinary/opt-in output parity tested.
- Release-profile build: cargo build --release --offline --locked RC0, 151,006 ms; actual executable SHA256 F9FFD59B679BB985A6976ED581ECBBD360999DD3F3EFC685E034DE67A04B7D79, observed version 2.9.9, private not published. This is a candidate build, not release or publish evidence.

## Cross-binary historical compatibility

Clean disposable old-release init RC0: L/MEDIUM, 4 units, cap12/spent0; source ledger SHA256 7247840D463E6C593C2DE404F420F18F7F84C652B2FC79C1B2AE100C0C9958AE. With actual candidate native reconcile RC2 on legitimate growth: XXL/MEDIUM, 12 units, cap12/spent0, minimum14/deficit2. Preserved adaptive policy SHA256 203dcb799a1081a21ba85a2d5a1b421c92a7fb163aa60ca168c2e63784c045ee. Native capacity-proposal RC2 ELIGIBLE, proposed32 (+20), minimum14/slack18, applied=false, reconciled ledger bytes unchanged by proposal; actual gate RC2 LEDGER_STALE U01. No actual acceptance, grant, real ledger mutation, or review-count claim. Raw clean evidence SHA256 5A46DC0CE653004B894D1F5573556C21CA8D3C519773AC35357FBB937DFEAE89; first dirty-fixture rejected attempt kept separately (4808F8A40132615B0D95F58B7C1C72C3D036F568BAC568DA263DAC610939911C).

T013#4 requires native verification on the newly bound report and actual implementation paths with the unchanged plan selector. The current receipt and independent acceptance are recorded by the parent; T016 independently validates live guidance, and T018 validates the final integrated candidate. No historical evidence is overwritten as if it were a fresh full-candidate result.

### Wave 13 v9 revalidation

The earlier native forecast and historical proof are unchanged; independent current review accepted its read-only semantics, not a real capacity grant. The existing campaign ledger retains 6/12 charges. Current task receipt reruns the exact initial-ledger-feasibility selector; actual reconciliation and expanded worktree boundaries are separate. No historical charge or report result is modified.

### Wave 14 v10 scoped revalidation

The F05 delta changes config mutation lock handling and adds a ledger test-only busy/IN_FLIGHT control; forecast and historical accounting semantics remain unchanged. Independent reinspection at 07da48d accepted this boundary, and the direct exact initial-ledger-feasibility selector passed 2/2 (RC0, 14.65 s). The v10 native task receipt must be obtained separately; prior v9 evidence remains historical and is not a new cumulative ledger gate.

### Wave 15 v11 scoped revalidation

The Worktree Lifecycle delta adds owner-publication locking before existing ledger mutation authorization; forecast, cap, charge and approval semantics are unchanged. Independent reinspection at b2e064e accepted the scoped boundary, and the current direct initial-ledger-feasibility selector passed 2/2 (RC0, 12.57 s). Native T013 v11 task verification is recorded separately; previous receipts remain historical and no cumulative ledger acceptance is inferred.

### Wave 16 v12 scoped revalidation

T026 adds a managed-pointer identity rejection in inspect_lifecycle_pointer: absent generation or worktree root is not treated as a legacy pointer for lifecycle transitions. Reinspection at 6164232 confirms the only new T013 native watched-source delta since the integrated T024 baseline is this ten-line runs.rs guard; ledger forecast arithmetic, inventory/scope inputs, cap and charge accounting, and the exact selector remain unchanged. Fresh v12 native scoped execution is recorded separately. Previous receipts remain historical and this forecast does not confer ownership or authorize ledger mutation.

### Wave 16 v12 legacy-transition revalidation

The actual correction at 001eb0d retains a genuine old-format pointer's exact pre-publication token during interrupted first release; managed stale epochs and incompatible identities are still rejected. The T013 shared native source delta is confined to lifecycle origin/history/checkpoint and release/status handling in runs.rs, with no change to forecast arithmetic, inventory/scope classification, cap or charge policy, or the exact capacity selector. A fresh current native scoped receipt is recorded separately; previous task receipts remain historical and no lifecycle transition or ledger grant is inferred from a forecast.
