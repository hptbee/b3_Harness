# Test quality (quick)

## Strong

- Name describes behavior (`rejects empty email`)
- One risk per test when splitting is cheap
- Failure message would tell a human what broke
- Uses production types/APIs, not a parallel fake world
- **Independent literal expectations:** derive expected outputs independently (hardcoded domain literals), never by calling or duplicating prod calculation helpers
- **Mutation spot-check:** briefly invert/break a critical branch or boundary to confirm the new test actually fails

## Weak & banned padding

- `test('works')` or snapshot of an entire page for a one-line logic change
- **Mock-echo / call-count-only:** configures mock to return X and asserts X or call count without verifying real behavior
- **Render-only:** mounts/renders UI without asserting user-visible behavior, state transitions, or accessible output
- **Test-only prod seams:** adding `destroy()`, `resetForTest()`, or test-only branches to production code
- Passes immediately on existing code without targeting new risk
- **Blind skip deletion:** never delete skipped/ignored tests without unskipping and running them (or proving the underlying feature was removed)

## After a bug

The new test must fail on the old code (or you must state why that is impossible).
