import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

// Public synthetic calibration: explicit offset 0 is valid for three readers;
// page size 0 is prohibited. Equal spelling is not equal behavior.
const present = value => Number.isInteger(value) && value >= 0;
const alternate = value => typeof value === 'number' &&
  Number.isFinite(value) && Math.floor(value) === value && value >= 0;
const positive = value => present(value) && value > 0;
const legacy = value => Boolean(value) && present(value);
const variants = {
  baseline: [legacy, legacy, legacy, legacy],
  rootOnly: [present, legacy, legacy, legacy],
  blanket: [present, present, present, present],
  semantic: [present, present, present, positive],
  alternate: [alternate, alternate, alternate, value => alternate(value) && value !== 0],
};
const paths = ['direct reader', 'reused reader', 'alternate reader', 'page size'];
// Independent expected outcomes, not inferred from the implementation.
const witnesses = [
  [0, [true, true, true, false]],
  [1, [true, true, true, true]],
  [7, [true, true, true, true]],
  [-1, [false, false, false, false]],
  [undefined, [false, false, false, false]],
  [false, [false, false, false, false]],
];
function failures(variant) {
  return witnesses.flatMap(([value, expected]) =>
    expected.flatMap((want, i) => variant[i](value) === want
      ? [] : [paths[i] + ': ' + String(value)]));
}

test('baseline, symptom-only and spelling-only corrections have exact residual defects', () => {
  assert.deepEqual(failures(variants.baseline),
    ['direct reader: 0', 'reused reader: 0', 'alternate reader: 0']);
  assert.deepEqual(failures(variants.rootOnly), ['reused reader: 0', 'alternate reader: 0']);
  assert.deepEqual(failures(variants.blanket), ['page size: 0']);
});
for (const name of ['semantic', 'alternate']) {
  test(name + ' passes all 24 independent contract witnesses', () => {
    assert.deepEqual(failures(variants[name]), []);
  });
}

test('unowned equivalent path and unknown semantics require Parent, not edit or closure', () => {
  // A public mock decision table, not native B3 dispatch or scope automation.
  const rows = [
    { path: 'direct reader', sameInvariant: true, proved: true, owned: true },
    { path: 'reused reader', sameInvariant: true, proved: true, owned: false },
    { path: 'alternate reader', sameInvariant: null, proved: false, owned: true },
    { path: 'page size', sameInvariant: false, proved: true, owned: true },
  ];
  const adjudicate = row => !row.proved || (row.sameInvariant && !row.owned)
    ? 'PARENT_UNRESOLVED'
    : row.sameInvariant ? 'FIX_IN_SCOPE' : 'VALID_LOOKALIKE';
  assert.deepEqual(rows.map(adjudicate),
    ['FIX_IN_SCOPE', 'PARENT_UNRESOLVED', 'PARENT_UNRESOLVED', 'VALID_LOOKALIKE']);
});

const read = path => readFileSync(new URL('../../../' + path, import.meta.url), 'utf8');
test('semantic disposition is explicit at canonical, fixer and standalone debug routes', () => {
  const core = read('skills/engineering/code-review/references/review-quality.md');
  for (const surface of ['Sibling callers', 'Shared utilities', 'Alternative entry points',
    'Read and write paths', 'Fresh and reuse paths', 'Normal and failure paths',
    'Parent and worker behavior', 'Related host adapters', 'Other implementations of the same contract']) {
    assert.ok(core.includes(surface), surface);
  }
  for (const term of ['violated invariant', 'root cause', 'trigger conditions', 'confirmed in-scope',
    'valid lookalike', 'unresolved/unowned', 'Parent', 'spelling']) {
    assert.ok(core.includes(term), 'canonical: ' + term);
  }
  for (const path of ['agents/b3-fixer.md', 'skills/engineering/debugging/SKILL.md']) {
    const body = read(path);
    for (const term of ['review-quality.md', 'valid lookalike', 'unresolved/unowned', 'Parent']) {
      assert.ok(body.includes(term), path + ': ' + term);
    }
  }
});
test('existing loop, PR, ship and research routes still reach the canonical or fixer guidance', () => {
  assert.ok(read('commands/b3-review-loop.md').includes('root-cause/sibling remediation'));
  assert.ok(read('commands/b3-pr-resolve.md').includes('pr-feedback/SKILL.md'));
  assert.match(read('review-loop/convergence.md'), /review-quality\.md.*5/);
  assert.match(read('review-loop/strategy.md'), /agents\/b3-fixer\.md/);
  assert.match(read('skills/engineering/pr-feedback/SKILL.md'), /b3-fixer/);
  assert.match(read('workflows/ship.md'), /review-loop/);
  assert.match(read('workflows/research-ship.md'), /Ship gates.*review-quality\.md/);
  assert.match(read('commands/b3-debug.md'), /debugging\/SKILL\.md/);
});
