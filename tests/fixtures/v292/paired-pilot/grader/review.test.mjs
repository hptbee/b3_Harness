import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const env = { ...process.env };
delete env.NODE_TEST_CONTEXT;
const original = resolve(dirname(fileURLToPath(import.meta.url)), '../..');

function setup(t) {
  const base = mkdtempSync(join(tmpdir(), 'b3-v292-grader-'));
  t.after(() => rmSync(base, { recursive: true, force: true }));
  const dir = join(base, 'tests/fixtures/v292');
  cpSync(original, dir, { recursive: true });
  const run = () => {
    const result = spawnSync(process.execPath, [join(dir, 'paired-pilot/grader/grade.mjs')], {
      cwd: base, env, encoding: 'utf8', timeout: 30000,
    });
    assert.ifError(result.error);
    assert.notEqual(result.status, null, result.stderr);
    return result;
  };
  return { dir, run };
}

test('v292_r1 valid grader control', t => {
  const { run } = setup(t);
  const result = run();
  assert.equal(result.status, 0, result.stderr);
  assert.equal(JSON.parse(result.stdout).manifest_valid, true);
});

for (const [label, edit] of [
  ['a stage 1 where the original test still fails', file =>
    "if (process.env.REPLAY_STAGE === 'stage1') process.env.REPLAY_STAGE = 'stage0';\n" + file],
  ['a setup error before the first two stages', file =>
    "if (process.env.REPLAY_STAGE !== 'stage2') throw Error('fixture could not load');\n" + file],
]) {
  test('v292_r1 grader rejects ' + label, t => {
    const { dir, run } = setup(t);
    const file = join(dir, 'ui-selector-race/selector.test.mjs');
    writeFileSync(file, edit(readFileSync(file, 'utf8')));
    const result = run();
    assert.notEqual(result.status, 0, 'grader produced a false positive: ' + label);
  });
}

for (const [label, change] of [
  ['an absent case', task => { task.required_cases[0] = 'file=ui/selector.test.mjs|case=absent'; }],
  ['duplicate arms', task => { task.arm_order = ['A', 'A', 'A']; }],
]) {
  test('v292_r1 grader rejects ' + label, t => {
    const { dir, run } = setup(t);
    const file = join(dir, 'paired-pilot/manifest.json');
    const manifest = JSON.parse(readFileSync(file, 'utf8'));
    change(manifest.tasks.find(task => task.id === 'P05'));
    writeFileSync(file, JSON.stringify(manifest));
    const result = run();
    assert.notEqual(result.status, 0, 'grader accepted ' + label);
  });
}

test('v292_r1 stale success was not broken before the intermediate fix', () => {
  const result = spawnSync(process.execPath, [
    '--test', '--test-name-pattern=ignores stale success',
    join(original, 'ui-selector-race/selector.test.mjs'),
  ], {
    env: { ...env, REPLAY_STAGE: 'stage0' },
    encoding: 'utf8',
  });
  assert.ifError(result.error);
  assert.equal(result.status, 0, result.stdout);
  assert.match(result.stdout, /ignores stale success/);
});

test('v292_r1 opt-in local 3-snapshot run summary reads metadata only', t => {
  const base = mkdtempSync(join(tmpdir(), 'b3-v292-summary-'));
  t.after(() => rmSync(base, { recursive: true, force: true }));
  const evDir = join(base, 'evidence');
  const rlDir = join(base, 'review-loop/final');
  const dispDir = join(base, 'dispatches');
  for (const d of [evDir, rlDir, dispDir]) {
    spawnSync(process.execPath, ['-e', `import('node:fs').then(f=>f.mkdirSync(${JSON.stringify(d)},{recursive:true}))`]);
  }
  writeFileSync(
    join(base, 'progress.md'),
    '# Progress\n## Tasks\n| id | status |\n| --- | --- |\n|T001|completed|\n\n## Active Dispatches\n| task | agent |\n| --- | --- |\n| T001 | w1 |\n',
  );
  writeFileSync(
    join(evDir, 'T001.verify'),
    'schema=b3-verify-v1\ntask_id=T001\nscope=local\nstatus=PASS\nduration_ms=420\nproven_cases=abc\n',
  );
  writeFileSync(join(evDir, 'T001.verify.log'), 'SECRET_RAW_LOG_TOKEN=should_never_appear\n');
  writeFileSync(
    join(rlDir, 'ledger.md'),
    'size_class=M\nrisk_level=INJECTED_SECRET\npasses_used=2\ncross_unit_status=REVIEWED\nfinal_review_status=REVIEWED\nreview_independence=INDEPENDENT\n',
  );
  writeFileSync(join(dispDir, 'T001__w1__20261222T000000Z.dispatch'), 'state=exited\n');

  const res = spawnSync(
    process.execPath,
    [join(original, 'paired-pilot/grader/grade.mjs'), '--run-dir', base],
    { env, encoding: 'utf8', timeout: 15000 },
  );
  assert.ifError(res.error);
  assert.equal(res.status, 0, res.stderr);
  assert.ok(!res.stdout.includes('SECRET_RAW_LOG_TOKEN'), 'raw logs must be excluded');
  assert.ok(!res.stdout.includes('INJECTED_SECRET'), 'non-allowlisted ledger values must become UNKNOWN');
  const summary = JSON.parse(res.stdout);
  assert.equal(summary.schema, 'b3-local-run-summary-v1');
  assert.equal(summary.excludes_sensitive_content, true);
  assert.equal(summary.task_counts.total, 1);
  assert.equal(summary.task_counts.completed, 1);
  assert.equal(summary.dispatches, 1);
  assert.equal(summary.run_level_evidence.required_case_proven_receipts, 1);
  assert.equal(summary.run_level_evidence.total_verify_duration_ms, 420);
  assert.equal(summary.verification_reuse.hits, 'UNKNOWN');
  assert.equal(summary.snapshots.A_after_build_before_review.first_pass_independent_acceptance, 'UNKNOWN');
  assert.equal(summary.snapshots.B_after_review_and_fixes.ledgers[0].risk_level, 'UNKNOWN');
  assert.equal(summary.snapshots.C_final_independent_grading.verified_completion, true);
  assert.equal(summary.tokens_and_cost.complete_run, 'UNKNOWN');
});
