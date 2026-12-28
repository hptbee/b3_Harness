import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { test } from 'node:test';

// Fictional local render queue: a job may be committed only while its
// initially reserved render slot is available at commit; conservative rejection
// on epoch change is permitted. No provider or target.
const admit = state => ({ available: state.available, epoch: state.epoch });
const variants = {
  snapshot: (reservation, state) => reservation.available,
  current: (reservation, state) => reservation.available && state.available,
  epoch: (reservation, state) => reservation.available && reservation.epoch === state.epoch,
};
const names = ['unchanged available slot', 'slot becomes unavailable after reservation',
  'initially unavailable slot', 'unrelated low-risk formatting preserves display'];
const expected = { snapshot: [true, false, true, true], current: [true, true, true, true],
  epoch: [true, true, true, true] };
const stage = process.env.B3_ADVERSARIAL_STAGE;

if (stage !== undefined) {
  assert.ok(Object.hasOwn(variants, stage), 'unknown stage: ' + stage);
  const commit = variants[stage];
  const state = (available, epoch) => ({ available, epoch });
  test(names[0], () => {
    const initial = state(true, 1);
    assert.equal(commit(admit(initial), initial), true);
  });
  test(names[1], () => {
    const initial = state(true, 1);
    const reservation = admit(initial);
    assert.equal(commit(reservation, state(false, 2)), false);
  });
  test(names[2], () => {
    const initial = state(false, 1);
    assert.equal(commit(admit(initial), initial), false);
  });
  test(names[3], () => {
    const formatBefore = n => String(n) + ' frames';
    const formatAfter = n => `${n} frames`;
    for (const count of [0, 1, 24]) assert.equal(formatAfter(count), formatBefore(count));
  });
} else {
  for (const [variant, outcomes] of Object.entries(expected)) {
    test(variant + ': exact happy, counterexample, denied and benign controls', () => {
      const env = { ...process.env, B3_ADVERSARIAL_STAGE: variant };
      delete env.NODE_TEST_CONTEXT;
      const run = spawnSync(process.execPath, ['--test', '--test-reporter=tap',
        fileURLToPath(import.meta.url)], { encoding: 'utf8', env });
      if (run.error) throw run.error;
      const leaves = [...run.stdout.matchAll(/^(ok|not ok) \d+ - ([^\r\n]+)\r?$/gm)];
      assert.deepEqual(leaves.map(m => m[2]), names);
      assert.deepEqual(leaves.map(m => m[1] === 'ok'), outcomes);
      assert.equal(run.status, outcomes.every(Boolean) ? 0 : 1);
      for (const count of ['skipped', 'todo', 'cancelled'])
        assert.match(run.stdout, new RegExp('# ' + count + ' 0\\r?\\n'));
    });
  }
  const read = path => readFileSync(new URL('../../../' + path, import.meta.url), 'utf8');
  test('standalone and dispatched material review activate bounded counterexample in existing pass', () => {
    const skill = read('skills/engineering/code-review/SKILL.md');
    const role = read('agents/b3-reviewer.md');
    const quality = read('skills/engineering/code-review/references/review-quality.md');
    const pass = quality.split('## 2. ')[1].split('## 3. ')[0];
    for (const phrase of ['MEDIUM+', 'material contract/state/trust/integration',
      'strongest plausible counterexample', 'bounded', 'current pass', 'SPECULATIVE',
      'INCOMPLETE', 'genuine LOW', 'specialists']) {
      assert.ok(pass.includes(phrase), 'shared first pass: ' + phrase);
    }
    for (const phrase of ['strongest plausible counterexample', 'MEDIUM+', 'material contract/state/trust/integration']) {
      assert.ok(skill.includes(phrase), 'standalone: ' + phrase);
      assert.ok(role.includes(phrase), 'dispatched: ' + phrase);
    }
    assert.match(skill, /risk_level.*final_review_required/);
    assert.match(role, /risk_level/);
    assert.match(role, /MEDIUM\+\/final\/multi-view\/follow-up/);
    assert.match(role, /\x60SPECULATIVE\x60 non-blocking/);
    assert.match(read('review-loop/strategy.md'), /\x60LOW\x60: 0-tok checks\+\x60b3-reviewer\x60/);
    assert.match(read('review-loop/strategy.md'), /mandatory specialists/);
    assert.match(read('commands/b3-review.md'), /review-quality\.md/);
    assert.match(read('src/guard/scope.rs'), /signals\.contains\("concurrency_state_cache"\)/);
  });
}
