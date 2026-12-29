import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { test } from 'node:test';

// Display-count contract: zero is a valid explicit count, while omission
// retains the default of 10. Both direct and reused readers share that rule.
const baseline = value => value || 10;
const complete = value => value ?? 10;
const alternate = value => value === undefined || value === null ? 10 : value;
const variants = {
  stage0: [baseline, baseline],
  stage1: [value => value || 0, baseline],
  stage2: [complete, complete],
  alternate: [alternate, alternate],
};
const stage = process.env.B3_PRESERVATION_STAGE;
const names = ['original: explicit zero', 'preservation: omitted count', 'sibling: reused explicit zero'];
const matrix = {
  stage0: [false, true, false],
  stage1: [true, false, false],
  stage2: [true, true, true],
  alternate: [true, true, true],
};

if (stage !== undefined) {
  assert.ok(Object.hasOwn(variants, stage), 'unknown stage: ' + stage);
  const [direct, reused] = variants[stage];
  test(names[0], () => assert.equal(direct(0), 0));
  test(names[1], () => assert.equal(direct(undefined), 10));
  test(names[2], () => assert.equal(reused(0), 0));
} else {
  for (const [variant, expected] of Object.entries(matrix)) {
    test(variant + ' executes exact original/preservation/sibling witnesses', () => {
      const env = { ...process.env, B3_PRESERVATION_STAGE: variant };
      delete env.NODE_TEST_CONTEXT;
      const run = spawnSync(process.execPath, ['--test', '--test-reporter=tap',
        fileURLToPath(import.meta.url)], {
        encoding: 'utf8',
        env,
      });
      if (run.error) throw run.error;
      const leaves = [...run.stdout.matchAll(/^(ok|not ok) \d+ - ([^\r\n]+)\r?$/gm)];
      assert.deepEqual(leaves.map(match => match[2]), names);
      assert.deepEqual(leaves.map(match => match[1] === 'ok'), expected);
      assert.equal(run.status, expected.every(Boolean) ? 0 : 1);
      assert.match(run.stdout, /# skipped 0\r?\n/);
      assert.match(run.stdout, /# todo 0\r?\n/);
      assert.match(run.stdout, /# cancelled 0\r?\n/);
    });
  }
  const read = path => readFileSync(new URL('../../../' + path, import.meta.url), 'utf8');
  test('acceptance requires current per-finding applicable witnesses, not a generic green check', () => {
    const core = read('skills/engineering/code-review/references/review-quality.md');
    const section = core.split('## 6. ')[1].split('## 7. ')[0];
    for (const phrase of ['per finding', 'original', 'preservation', 'sibling', 'case identities',
      'candidate', 'evidence', 'FIXED', 'UNVERIFIED', 'VERIFIED', 'applicable', 'no universal three tests']) {
      assert.ok(section.includes(phrase), 'review-quality section 6: ' + phrase);
    }
    const verification = read('skills/engineering/verification/SKILL.md');
    for (const phrase of ['per finding', 'original/preservation/sibling', 'applicable', 'case identities',
      'candidate', 'receipt', 'FIXED', 'UNVERIFIED', 'review-quality.md']) {
      assert.ok(verification.includes(phrase), 'verification: ' + phrase);
    }
    const fixer = read('agents/b3-fixer.md');
    assert.match(fixer, /verification\/SKILL\.md/);
    assert.match(fixer, /review-quality\.md/);
    const producer = fixer.split('4. Map edits to IDs:')[1];
    assert.ok(producer, 'fixer acceptance rule');
    for (const phrase of ['review-quality.md', 'section 6', 'verify_cmd', '--reuse-from',
      'applicable', 'candidate', 'case identities', 'FIXED', 'UNVERIFIED', 'VERIFIED only',
      'Never emit']) {
      assert.ok(producer.includes(phrase), 'fixer producer: ' + phrase);
    }
    assert.ok(!producer.includes('VERIFIED` on green check'), 'generic green upgrade');
    assert.match(read('commands/b3-review.md'), /review-quality\.md/);
    assert.match(read('workflows/ship.md'), /review-quality\.md/);
    assert.match(read('workflows/research-ship.md'), /review-quality\.md/);
  });
}
