import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, writeFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { createHash } from 'node:crypto';

// Public synthetic policy data: 0 is a legitimate offset; limit must be >0.
// A caller depends on the shared offset policy. A separate limit defect has
// the same symptom (rejects/accepts a boundary) but a distinct invariant.
function sandbox(run) {
  const dir = mkdtempSync(join(tmpdir(), 'b3-cohort-'));
  try {
    const file = join(dir, 'policy.json');
    const write = data => writeFileSync(file, JSON.stringify(data));
    const read = () => JSON.parse(readFileSync(file, 'utf8'));
    const hash = () => createHash('sha256').update(readFileSync(file)).digest('hex');
    write({ offset: 'truthy', limit: 'nonnegative' });
    const isolate = () => {
      const privateFile = join(dir, 'private.json');
      writeFileSync(privateFile, readFileSync(file));
      return data => writeFileSync(privateFile, JSON.stringify(data));
    };
    return run({ write, read, hash, isolate });
  } finally { rmSync(dir, { recursive: true, force: true }); }
}
const finding = (id, invariant, trigger, root, location, evidence, prerequisite = null) =>
  ({ id, invariant, trigger, root, location, evidence, prerequisite });
function inspect(policy, unit) {
  if (unit === 'A') return policy.offset === 'truthy' ?
    [finding('A1', 'offset-present', 'zero', 'offset-policy', 'policy:1', 'offset 0 rejected')] : [];
  const findings = [];
  if (policy.offset === 'truthy') findings.push(
    finding('B1', 'offset-present', 'zero', 'offset-policy', 'caller:5', 'caller rejects 0'),
    finding('B2', 'offset-present', 'zero', 'offset-policy', 'alternate:8', 'sibling rejects 0'));
  if (policy.limit === 'nonnegative') findings.push(
    finding('B3', 'positive-limit', 'zero', 'limit-policy', 'caller:9', 'limit 0 accepted', 'offset-policy'));
  return findings;
}
function collect(snapshot, reports, required) {
  const byUnit = new Map();
  for (const report of reports) {
    assert.equal(report.snapshot, snapshot, 'mixed snapshot');
    assert(!byUnit.has(report.unit), 'duplicate unit report');
    byUnit.set(report.unit, report);
  }
  for (const unit of required) assert.equal(byUnit.get(unit)?.status, 'complete', 'unfinished required scope');
  const roots = new Map();
  const ids = new Set();
  const controls = [];
  for (const report of byUnit.values()) {
    if (report.status !== 'complete') continue;
    for (const f of report.findings) {
      // Optional/legitimate controls are accountable, not blockers.
      if (f.disposition) { controls.push(f); continue; }
      assert(!ids.has(f.id), 'duplicate finding ID');
      ids.add(f.id);
      assert(f.location && f.evidence, 'lost location/evidence');
      const key = JSON.stringify([f.invariant, f.trigger, f.root]);
      const group = roots.get(key) ?? [];
      assert(group.every(other => other.prerequisite === f.prerequisite), 'conflicting prerequisites');
      group.push(f);
      roots.set(key, group);
    }
  }
  return { roots: [...roots.values()], controls };
}
function batches(groups) {
  const pending = [...groups];
  const done = new Set();
  const result = [];
  while (pending.length) {
    const ready = pending.filter(g => !g[0].prerequisite || done.has(g[0].prerequisite));
    assert(ready.length, 'conflict or unresolved prerequisite');
    result.push(ready.map(g => g[0].root));
    ready.forEach(g => { done.add(g[0].root); pending.splice(pending.indexOf(g), 1); });
  }
  return result;
}
const report = (unit, snapshot, findings, status = 'complete') => ({ unit, snapshot, findings, status });

test('writer-disjoint fix changes a still-running independent reader’s actual shared input', () => sandbox(({ read, write, hash }) => {
  const initial = hash();
  const a = report('A', initial, inspect(read(), 'A'));
  // A only writes its own policy file; B reads it despite writing elsewhere.
  write({ ...read(), offset: 'present' });
  const b = report('B', hash(), inspect(read(), 'B'));
  assert.notEqual(b.snapshot, initial);
  assert.deepEqual(b.findings.map(f => f.id), ['B3']);
  assert.throws(() => collect(initial, [a, b], ['A', 'B']), /mixed snapshot/);
}));
test('frozen discovery retains all duplicate/sibling locations and distinct roots', () => sandbox(({ read, write, hash }) => {
  const snapshot = hash();
  const a = report('A', snapshot, inspect(read(), 'A'));
  const b = report('B', snapshot, inspect(read(), 'B'));
  const controls = [{ id: 'C1', disposition: 'ACCEPTED', location: 'caller:12', evidence: 'intentional positive guard' },
    { id: 'C2', disposition: 'SPECULATIVE', location: 'caller:15', evidence: 'optional optimization unproven' }];
  const frozen = collect(snapshot, [a, b, report('C', snapshot, controls), report('optional', snapshot, [], 'unavailable')], ['A', 'B']);
  assert.equal(frozen.roots.length, 2);
  assert.deepEqual(frozen.roots[0].map(f => [f.id, f.location, f.evidence]), [
    ['A1', 'policy:1', 'offset 0 rejected'], ['B1', 'caller:5', 'caller rejects 0'],
    ['B2', 'alternate:8', 'sibling rejects 0']]);
  assert.deepEqual(frozen.roots[1].map(f => f.id), ['B3']);
  assert.deepEqual(frozen.controls, controls);
  assert.deepEqual(batches(frozen.roots), [['offset-policy'], ['limit-policy']]);
  write({ offset: 'present', limit: 'positive' });
  assert.deepEqual([...inspect(read(), 'A'), ...inspect(read(), 'B')], []);
  // Explicit legitimate boundary outcomes survive the fix.
  const offset = n => read().offset === 'present' && Number.isInteger(n) && n >= 0;
  const limit = n => read().limit === 'positive' && Number.isInteger(n) && n > 0;
  assert.deepEqual([offset(0), offset(-1), limit(0), limit(1)], [true, false, false, true]);
}));
test('critical abort/missing required result cannot certify completed discovery', () => sandbox(({ read, hash }) => {
  const snapshot = hash();
  const a = report('A', snapshot, inspect(read(), 'A'));
  assert.throws(() => collect(snapshot, [a], ['A', 'B']), /unfinished required scope/);
  assert.throws(() => collect(snapshot, [a, report('B', snapshot, [], 'aborted')], ['A', 'B']), /unfinished required scope/);
}));
test('lost facts and incompatible prerequisites are rejected; independent groups can batch', () => sandbox(({ read, hash }) => {
  const s = hash();
  const a = inspect(read(), 'A');
  const b = inspect(read(), 'B');
  assert.throws(() => collect(s, [report('A', s, [{ ...a[0], evidence: '' }])], ['A']), /lost location/);
  assert.throws(() => collect(s, [report('A', s, a), report('B', s, [{ ...b[0], prerequisite: 'limit-policy' }])], ['A', 'B']), /conflicting prerequisites/);
  const independent = collect(s, [report('A', s, a), report('B', s, [{ ...b[2], prerequisite: null }])], ['A', 'B']);
  assert.deepEqual(batches(independent.roots), [['offset-policy', 'limit-policy']]);
  assert.throws(() => batches([[{ ...a[0], prerequisite: 'missing' }]]), /unresolved prerequisite/);
}));

test('unpublished private fix preserves shared reader identity before cohort completion', () => sandbox(({ read, hash, isolate }) => {
  const snapshot = hash();
  const a = report('A', snapshot, inspect(read(), 'A'));
  const privateWrite = isolate();
  privateWrite({ offset: 'present', limit: 'nonnegative' });
  const b = report('B', hash(), inspect(read(), 'B'));
  assert.equal(b.snapshot, snapshot);
  assert.deepEqual(b.findings.map(f => f.id), ['B1', 'B2', 'B3']);
  assert.equal(collect(snapshot, [a, b], ['A', 'B']).roots.length, 2);
}));