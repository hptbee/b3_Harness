import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseNodeEventStream } from './grade.mjs';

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
    '# Progress\n- run_status: PASS\n## Tasks\n| id | status |\n| --- | --- |\n|T001|completed|\n\n## Active Dispatches\n| task | agent |\n| --- | --- |\n| T001 | w1 |\n',
  );
  const caseObj = { file: 'tests/a.test.mjs', case: 'c1' };
  const caseId = JSON.stringify(caseObj);
  const caseSha = createHash('sha256')
    .update(`b3-proven-cases-v1\n${Buffer.byteLength(caseId, 'utf8')}:${caseId}\n`, 'utf8')
    .digest('hex');
  writeFileSync(
    join(evDir, 'T001.verify'),
    `schema=b3-verify-v1\ntask_id=T001\nscope=local\nstatus=PASS\nexit_code=0\nduration_ms=420\nproven_cases_format=node-test-events\nproven_cases=${JSON.stringify([caseObj])}\nproven_cases_sha256=${caseSha}\n`,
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

for (const [what, change] of [
  ['wrong file with correct suite and case', t => {
    t.required_cases[0] = t.required_cases[0].replace('ui/selector.test.mjs', 'ui/unexecuted.test.mjs');
  }],
  ['third mandatory case that never executed', t => {
    t.required_cases.push('file=ui/selector.test.mjs|suite=ui selector A->B->A race|case=missing');
  }],
  ['unobserved attempt qualifier', t => { t.required_cases[0] += '|attempt=17'; }],
]) {
  test('v292_r2 grader rejects ' + what, t => {
    const { dir, run } = setup(t);
    const file = join(dir, 'paired-pilot/manifest.json');
    const manifest = JSON.parse(readFileSync(file, 'utf8'));
    change(manifest.tasks.find(x => x.id === 'P05'));
    writeFileSync(file, JSON.stringify(manifest));
    const result = run();
    assert.notEqual(result.status, 0, 'grader accepted ' + what);
  });
}

const ctrl = 'valid control updates state for normal selection';
for (const [why, replacement] of [
  ['empty skip reason', "t => { t.skip(''); return; }"],
  ['empty todo reason', "t => { t.todo(''); return; }"],
  ['two records with identical identity', null],
]) {
  test('v292_r2 cannot prove control with ' + why, t => {
    const { dir, run } = setup(t);
    const file = join(dir, 'ui-selector-race/selector.test.mjs');
    const raw = readFileSync(file, 'utf8');
    const before = "it('" + ctrl + "', async () => {";
    const after = replacement
      ? "it('" + ctrl + "', " + replacement + ");\n  it('different valid case', async () => {"
      : "it.skip('" + ctrl + "', () => {});\n  " + before;
    assert.ok(raw.includes(before));
    writeFileSync(file, raw.replace(before, after));
    const result = run();
    assert.notEqual(result.status, 0, 'invalid proof accepted: ' + why);
  });
}

test('v292_r2 a test setup exception must not prove the expected product failure', t => {
  const { dir, run } = setup(t);
  const file = join(dir, 'ui-selector-race/selector.test.mjs');
  const raw = readFileSync(file, 'utf8');
  const anchor = 'const reqA1 = deferred();';
  assert.ok(raw.includes(anchor));
  writeFileSync(file, raw.replace(anchor,
    "if (STAGE === 'stage0') throw Error('test setup failed before exercising controller');\n    " + anchor));
  const result = run();
  assert.notEqual(result.status, 0, 'wrong reason for RED');
});

test('v292_r2 failed run cannot claim verified completion from completed rows', t => {
  const { dir } = setup(t);
  const base = join(dir, 'run');
  mkdirSync(join(base, 'evidence'), { recursive: true });
  writeFileSync(join(base, 'progress.md'),
    '# Progress\n- run_status: FAIL\n## Tasks\n| id | status |\n| --- | --- |\n| T001 | completed |\n');
  writeFileSync(join(base, 'evidence/T001.verify'),
    'schema=b3-verify-v1\ntask_id=T001\nstatus=FAIL\nexit_code=1\nproven_cases=[]\n');
  const result = spawnSync(process.execPath,
    [join(dir, 'paired-pilot/grader/grade.mjs'), '--run-dir', base],
    { env, encoding: 'utf8', timeout: 15000 });
  assert.ifError(result.error);
  assert.equal(result.status, 0, result.stderr);
  const report = JSON.parse(result.stdout);
  assert.equal(report.task_counts.completed, 1);
  assert.notEqual(report.snapshots.C_final_independent_grading.verified_completion, true);
  assert.equal(report.run_level_evidence.required_case_proven_receipts, 0);
  assert.equal(report.run_level_evidence.total_verify_duration_ms, 'UNKNOWN');
});

test('v292_r2 adversarial summary guards reject forged sha, dup keys, blocked sibling ledger, partial duration, and mutated status', t => {
  const { dir } = setup(t);
  const runSummary = (sub, setupFn) => {
    const base = join(dir, sub);
    mkdirSync(join(base, 'evidence'), { recursive: true });
    mkdirSync(join(base, 'review-loop/old'), { recursive: true });
    setupFn(base);
    const res = spawnSync(
      process.execPath,
      [join(dir, 'paired-pilot/grader/grade.mjs'), '--run-dir', base],
      { env, encoding: 'utf8', timeout: 15000 },
    );
    assert.ifError(res.error);
    assert.equal(res.status, 0, res.stderr);
    return JSON.parse(res.stdout);
  };

  const goodLedger =
    'size_class=M\nrisk_level=MEDIUM\npasses_used=1\ncross_unit_status=REVIEWED\nfinal_review_status=REVIEWED\nreview_independence=INDEPENDENT\n';
  const goodProgress = '# Progress\n- run_status: PASS\n## Tasks\n| id | status |\n| --- | --- |\n| T001 | completed |\n';

  // 1. Forged proven_cases_sha256 + duplicate conflicting KV keys + missing second duration_ms
  const r1 = runSummary('adv-forged', (base) => {
    writeFileSync(join(base, 'progress.md'), goodProgress);
    writeFileSync(join(base, 'review-loop/old/ledger.md'), goodLedger);
    writeFileSync(
      join(base, 'evidence/T001.verify'),
      'schema=b3-verify-v1\ntask_id=T001\nstatus=PASS\nexit_code=0\nduration_ms=100\nproven_cases_format=node-test-events\nproven_cases=[{"file":"tests/a.mjs","case":"c1"}]\nproven_cases_sha256=' + '0'.repeat(64) + '\n',
    );
    writeFileSync(
      join(base, 'evidence/T002.verify'),
      'schema=b3-verify-v1\nstatus=FAIL\nexit_code=1\nstatus=PASS\nexit_code=0\n',
    );
  });
  assert.equal(r1.run_level_evidence.required_case_proven_receipts, 0);
  assert.equal(r1.run_level_evidence.total_verify_duration_ms, 'UNKNOWN');
  assert.equal(r1.snapshots.C_final_independent_grading.verified_completion, false);

  // 2. Sibling blocked ledger overrides passing old ledger
  const r2 = runSummary('adv-ledger', (base) => {
    writeFileSync(join(base, 'progress.md'), goodProgress);
    writeFileSync(join(base, 'review-loop/old/ledger.md'), goodLedger);
    mkdirSync(join(base, 'review-loop/cur'), { recursive: true });
    writeFileSync(
      join(base, 'review-loop/cur/ledger.md'),
      'size_class=M\nrisk_level=HIGH\npasses_used=1\ncross_unit_status=BLOCKED\nfinal_review_status=INCOMPLETE\nreview_independence=SINGLE_AGENT_LIMIT\n',
    );
    writeFileSync(join(base, 'evidence/T001.verify'), 'schema=b3-verify-v1\nstatus=PASS\nexit_code=0\nduration_ms=10\n');
  });
  assert.equal(r2.snapshots.C_final_independent_grading.verified_completion, 'UNKNOWN');

  // 3. INPUT_MUTATED with exit_code=0 must be false, and duplicate run_status must be UNKNOWN
  const r3 = runSummary('adv-mutated', (base) => {
    writeFileSync(
      join(base, 'progress.md'),
      '# Progress\n- run_status: PASS\n- run_status: FAIL\n## Tasks\n| id | status |\n| --- | --- |\n| T001 | completed |\n',
    );
    writeFileSync(join(base, 'review-loop/old/ledger.md'), goodLedger);
    writeFileSync(join(base, 'evidence/T001.verify'), 'schema=b3-verify-v1\nstatus=INPUT_MUTATED\nexit_code=0\nduration_ms=10\n');
  });
  assert.equal(r3.run_status, 'UNKNOWN');
  assert.equal(r3.snapshots.C_final_independent_grading.verified_completion, false);

  // 4. AUD-1: corrupt/duplicate-key sibling ledger must not be dropped to allow verified_completion=true
  const r4 = runSummary('adv-dup-ledger', (base) => {
    writeFileSync(join(base, 'progress.md'), goodProgress);
    writeFileSync(join(base, 'review-loop/old/ledger.md'), goodLedger);
    mkdirSync(join(base, 'review-loop/cur'), { recursive: true });
    writeFileSync(
      join(base, 'review-loop/cur/ledger.md'),
      'final_review_status=BLOCKED\nfinal_review_status=REVIEWED\ncross_unit_status=REVIEWED\nreview_independence=INDEPENDENT\n',
    );
    writeFileSync(join(base, 'evidence/T001.verify'), 'schema=b3-verify-v1\nstatus=PASS\nexit_code=0\nduration_ms=10\n');
  });
  assert.equal(r4.snapshots.C_final_independent_grading.verified_completion, 'UNKNOWN');

  // 5. AUD-2 + AUD-4: oversized receipt marks CORRUPT (verified_completion=false); wrong schema blocks true
  const r5 = runSummary('adv-oversized-receipt', (base) => {
    writeFileSync(join(base, 'progress.md'), goodProgress);
    writeFileSync(join(base, 'review-loop/old/ledger.md'), goodLedger);
    writeFileSync(join(base, 'evidence/T001.verify'), 'schema=b3-verify-v1\nstatus=PASS\nexit_code=0\nduration_ms=10\n');
    writeFileSync(join(base, 'evidence/T002.verify'), 'x'.repeat(2 * 1024 * 1024 + 16));
  });
  assert.equal(r5.snapshots.C_final_independent_grading.verified_completion, false);

  const r6 = runSummary('adv-wrong-schema', (base) => {
    writeFileSync(join(base, 'progress.md'), goodProgress);
    writeFileSync(join(base, 'review-loop/old/ledger.md'), goodLedger);
    const badCase = { file: 'tests/a.mjs', case: 'c1', extra: 1 };
    const badId = JSON.stringify({ file: 'tests/a.mjs', case: 'c1' });
    const badSha = createHash('sha256')
      .update(`b3-proven-cases-v1\n${Buffer.byteLength(badId, 'utf8')}:${badId}\n`, 'utf8')
      .digest('hex');
    writeFileSync(
      join(base, 'evidence/T001.verify'),
      `schema=other-v0\nstatus=PASS\nexit_code=0\nduration_ms=10\nproven_cases_format=node-test-events\nproven_cases=${JSON.stringify([badCase])}\nproven_cases_sha256=${badSha}\n`,
    );
  });
  assert.equal(r6.run_level_evidence.required_case_proven_receipts, 0);
  assert.equal(r6.snapshots.C_final_independent_grading.verified_completion, 'UNKNOWN');
});

test('v292_r2 grader rejects empty params qualifier and unsafe path in manifest', t => {
  for (const mutate of [
    (task) => { task.required_cases[0] = '{"file":"ui/selector.test.mjs","suite":["ui selector A->B->A race"],"case":"ignores late error from B after switching back to A","params":""}'; },
    (task) => { task.required_cases[0] = 'file=../escape.test.mjs|case=x'; },
  ]) {
    const { dir, run } = setup(t);
    const mf = join(dir, 'paired-pilot/manifest.json');
    const manifest = JSON.parse(readFileSync(mf, 'utf8'));
    mutate(manifest.tasks.find((x) => x.id === 'P05'));
    writeFileSync(mf, JSON.stringify(manifest));
    const res = run();
    assert.notEqual(res.status, 0, 'grader must reject invalid required_case spec');
  }
});

test('v292_r3_1 parseNodeEventStream reconciles per-file summary by entryFile while preserving file', () => {
  const entry = '/repo/tests/entry.test.mjs';
  const helper = '/repo/tests/helper.mjs';
  const mkStream = (perFileTests) =>
    [
      { type: 'test:start', data: { nesting: 0, name: 'Outer', file: entry, entryFile: entry } },
      { type: 'test:start', data: { nesting: 1, name: 'helper_case', file: helper, entryFile: entry } },
      {
        type: 'test:pass',
        data: { nesting: 1, name: 'helper_case', details: { type: 'test' }, file: helper, entryFile: entry },
      },
      {
        type: 'test:pass',
        data: { nesting: 0, name: 'Outer', details: { type: 'suite' }, file: entry, entryFile: entry },
      },
      {
        type: 'test:summary',
        data: {
          success: true,
          file: entry,
          counts: { tests: perFileTests, failed: 0, passed: perFileTests, skipped: 0, todo: 0, cancelled: 0 },
        },
      },
      {
        type: 'test:summary',
        data: {
          success: true,
          counts: { tests: 1, failed: 0, passed: 1, skipped: 0, todo: 0, cancelled: 0 },
        },
      },
    ]
      .map((e) => JSON.stringify(e))
      .join('\n');

  const ok = parseNodeEventStream(mkStream(1));
  assert.equal(ok.malformed, false);
  assert.equal(ok.summaryConsistent, true);
  const recs = ok.cases.get(JSON.stringify([['Outer'], 'helper_case']));
  assert.equal(recs.length, 1);
  assert.equal(recs[0].file, helper);
  assert.equal(recs[0].summaryFile, entry);

  for (const badCount of [0, 2]) {
    const bad = parseNodeEventStream(mkStream(badCount));
    assert.equal(bad.summaryConsistent, false, `must reject per-file tests=${badCount}`);
  }

  const badType = parseNodeEventStream(
    JSON.stringify({
      type: 'test:start',
      data: { nesting: 0, name: 'x', file: helper, entryFile: 123 },
    }),
  );
  assert.equal(badType.malformed, true);
});
