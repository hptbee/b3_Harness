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
  const run = (runEnv = env) => {
    const result = spawnSync(process.execPath, [join(dir, 'paired-pilot/grader/grade.mjs')], {
      cwd: base, env: runEnv, encoding: 'utf8', timeout: 30000,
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
  ['a stage 1 original with test-local setup failure', file => {
    const anchor = "it('ignores late error from B after switching back to A', async () => {";
    assert.ok(file.includes(anchor));
    return file.replace(anchor, anchor +
      "\n    if (STAGE === 'stage1') throw Error('fixture setup failed');");
  }],
  ...['skip', 'todo'].map(directive => [
    'a stage 1 original marked ' + directive,
    file => {
      const anchor = "it('ignores late error from B after switching back to A', async () => {";
      assert.ok(file.includes(anchor));
      return file.replace(anchor, anchor.replace('async ()', 'async t') +
        "\n    if (STAGE === 'stage1') { t." + directive + "(''); return; }");
    },
  ]),
]) {
  test('v292_r1 grader rejects ' + label, t => {
    const { dir, run } = setup(t);
    const file = join(dir, 'ui-selector-race/selector.test.mjs');
    writeFileSync(file, edit(readFileSync(file, 'utf8')));
    const result = run();
    assert.equal(result.status, 1, 'grader produced a false positive: ' + label);
    if (label === 'a stage 1 where the original test still fails') {
      const report = JSON.parse(result.stdout);
      const row = report.deterministic_checks.find(r => r.task_id === 'P05');
      assert.equal(row.valid, false);
      assert.equal(row.execution_observed, true, 'observed failed grade is still executed');
      assert.equal(row.narrow_rerun_catches_stage1, true, 'observed original failure detects stage 1');
      assert.ok(report.executed_replay_tasks.includes('P05'));
    } else if (label === 'a stage 1 original with test-local setup failure') {
      const report = JSON.parse(result.stdout);
      const row = report.deterministic_checks.find(r => r.task_id === 'P05');
      assert.equal(row.execution_observed, true);
      assert.equal(row.valid, false);
      assert.equal(row.narrow_rerun_catches_stage1, null, 'wrong failure reason is not detection');
      assert.equal(row.preservation_control_catches_stage1, false);
    } else {
      assertReplayNotObserved(result, null);
    }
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
    if (label === 'an absent case') assertReplayNotObserved(result, null);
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
    assertReplayNotObserved(result);
  });
}

// A fourth fixture case is distinct from the hardcoded preservation control.
const additionalCase = 'additional required case updates selector state';
for (const directive of [null, 'skip', 'todo']) {
  test('v296 additional required case ' + (directive ?? 'fully observed'), t => {
    const { dir, run } = setup(t);
    const manifestFile = join(dir, 'paired-pilot/manifest.json');
    const manifest = JSON.parse(readFileSync(manifestFile, 'utf8'));
    manifest.tasks.find(task => task.id === 'P05').required_cases.push(
      'file=ui/selector.test.mjs|suite=ui selector A->B->A race|case=' + additionalCase,
    );
    writeFileSync(manifestFile, JSON.stringify(manifest));
    const fixture = join(dir, 'ui-selector-race/selector.test.mjs');
    const source = readFileSync(fixture, 'utf8');
    const anchor = "  it('valid control updates state for normal selection', async () => {";
    assert.ok(source.includes(anchor));
    const directiveStage = directive === 'todo' ? 'stage1' : 'stage0';
    const directiveLine = directive
      ? "if (STAGE === '" + directiveStage + "') { t." + directive + "(''); return; }"
      : '';
    const extra = `  it('${additionalCase}', async t => {
    ${directiveLine}
    const ctrl = createSelectorController(async id => ({ id, version: 'v1' }), STAGE);
    await ctrl.select('B');
    assert.equal(ctrl.getState().status, 'ready');
    assert.deepEqual(ctrl.getState().data, { id: 'B', version: 'v1' });
  });\n\n`;
    writeFileSync(fixture, source.replace(anchor, extra + anchor));
    const result = run();
    if (directive) {
      assertReplayNotObserved(result);
      const row = JSON.parse(result.stdout).deterministic_checks.find(r => r.task_id === 'P05');
      assert.equal(row.required_cases_present, true, 'directive is present, not executed');
      assert.equal(row.streams_valid, true);
      assert.equal(row.stage0_red_reason_matched, true);
      assert.equal(row.stage1_red_reason_matched, true);
    } else {
      assert.equal(result.status, 0, result.stderr);
      assertReplayEvidence(JSON.parse(result.stdout), sqliteAvailable(env));
    }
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

function assertReplayEvidence(report, hasSqlite) {
  assert.deepEqual(report.replay_fixture_tasks, ['P05', 'P08']);
  assert.deepEqual(report.manifest_spec_only_tasks, [
    'P01', 'P02', 'P03', 'P04', 'P06', 'P07', 'P09', 'P10', 'P11', 'P12', 'P13', 'P14',
  ]);
  assert.deepEqual(report.executed_replay_tasks, hasSqlite ? ['P05', 'P08'] : ['P05']);
  assert.deepEqual(report.deterministic_checks.map(row => row.task_id), ['P05', 'P08']);
  for (const row of report.deterministic_checks) {
    if (row.task_id === 'P08' && !hasSqlite) {
      assert.equal(row.kind, 'environment_gap');
      assert.equal(row.valid, null, 'a non-executed replay is not a passing grade');
      assert.equal(row.execution_observed, false);
      assert.ok(!Object.hasOwn(row, 'per_case_matrix'));
      continue;
    }
    assert.equal(row.kind, 'deterministic_replay_grading');
    assert.equal(row.execution_observed, true);
    assert.equal(row.valid, true);
    assert.equal(row.stage0_red_reason_matched, true);
    assert.equal(row.stage1_red_reason_matched, true);
    assert.equal(row.narrow_rerun_catches_stage1, false);
    assert.equal(row.preservation_control_catches_stage1, true);
    assert.deepEqual(row.per_case_matrix, {
      stage0: { original: 'fail', regression_target: 'pass', valid_control: 'pass' },
      stage1: { original: 'pass', regression_target: 'fail', valid_control: 'pass' },
      stage2: { original: 'pass', regression_target: 'pass', valid_control: 'pass' },
    });
  }
  assert.equal(report.live_host_trials.status, 'NOT_RUN_OFFLINE');
}

function sqliteAvailable(probeEnv) {
  const probe = spawnSync(process.execPath,
    ['-e', "import('node:sqlite').then(()=>process.exit(0)).catch(()=>process.exit(1))"],
    { env: probeEnv, encoding: 'utf8', timeout: 10000 });
  assert.ifError(probe.error);
  assert.ok(probe.status === 0 || probe.status === 1, probe.stderr);
  return probe.status === 0;
}

test('v296_t001 exact replay evidence on unchanged v1 manifest', t => {
  const { run } = setup(t);
  const result = run();
  assert.equal(result.status, 0, result.stderr);
  const report = JSON.parse(result.stdout);
  assert.equal(report.manifest_valid, true);
  assert.equal(report.base_sha, '3c36f070b99a40270926f0acfdb91da3c7cc4d8d');
  assertReplayEvidence(report, sqliteAvailable(env));
});

test('v296_t001 v1 metrics are order-independent and SHA validation checks shape', t => {
  const { dir, run } = setup(t);
  const file = join(dir, 'paired-pilot/manifest.json');
  const manifest = JSON.parse(readFileSync(file, 'utf8'));
  // This metadata-only alternate is a syntactically valid SHA, not actual baseline provenance.
  manifest.base_sha = '1234567890abcdef1234567890abcdef12345678';
  manifest.required_metrics.reverse();
  writeFileSync(file, JSON.stringify(manifest));
  const result = run();
  assert.equal(result.status, 0, result.stderr);
  const report = JSON.parse(result.stdout);
  assert.equal(report.base_sha, '1234567890abcdef1234567890abcdef12345678');
  assertReplayEvidence(report, sqliteAvailable(env));
});

test('v296_t001 manifest rejects null root before replay', t => {
  const { dir, run } = setup(t);
  writeFileSync(join(dir, 'paired-pilot/manifest.json'), 'null');
  const result = run();
  assert.equal(result.status, 1);
  assert.match(result.stderr, /^PAIRED_PILOT_INVALID: manifest must be an object/);
  assert.equal(result.stdout, '');
});

test('v296_t001 no SQLite is an environment gap, not executed evidence', t => {
  let gapEnv = env;
  if (sqliteAvailable(env)) {
    if (!process.allowedNodeEnvironmentFlags.has('--no-experimental-sqlite')) {
      t.skip('current SQLite-enabled runtime lacks a supported SQLite opt-out');
      return;
    }
    gapEnv = { ...env, NODE_OPTIONS: [env.NODE_OPTIONS, '--no-experimental-sqlite'].filter(Boolean).join(' ') };
    assert.equal(sqliteAvailable(gapEnv), false, 'SQLite opt-out must actually disable SQLite');
  }
  const { run } = setup(t);
  const result = run(gapEnv);
  assert.equal(result.status, 0, result.stderr);
  assertReplayEvidence(JSON.parse(result.stdout), false);
});

function assertInvalidManifest(run, file, raw, change, diagnostic) {
  const manifest = JSON.parse(raw);
  change(manifest);
  writeFileSync(file, JSON.stringify(manifest));
  const result = run();
  assert.equal(result.status, 1, 'invalid manifest must exit 1');
  assert.match(result.stderr, /^PAIRED_PILOT_INVALID:/);
  assert.ok(result.stderr.includes(diagnostic), result.stderr);
  assert.equal(result.stdout, '', 'validation must fail before replay');
}

for (const field of [
  'frozen_inputs', 'frozen_environment', 'frozen_routing', 'frozen_budgets',
  'frozen_review_policy', 'isolated_worktrees', 'alternating_order', 'grader_outside_worker_context',
]) {
  test('v296_t001 strict control ' + field, t => {
    const { dir, run } = setup(t);
    const file = join(dir, 'paired-pilot/manifest.json');
    const raw = readFileSync(file, 'utf8');
    for (const value of [false, undefined, 'true', 1]) {
      assertInvalidManifest(run, file, raw, m => { m.controls[field] = value; }, field);
    }
  });
}

for (const [label, diagnostic, change] of [
  ['missing capture first candidate', 'first_candidate', m => { delete m.controls.candidate_capture.first_candidate; }],
  ['blank capture integrated candidate', 'integrated_candidate', m => { m.controls.candidate_capture.integrated_candidate = ' '; }],
  ['absent capture metadata', 'candidate_capture', m => { delete m.controls.candidate_capture; }],
  ['non-string capture metadata', 'first_candidate', m => { m.controls.candidate_capture.first_candidate = true; }],
  ['missing required metrics', 'required_metrics', m => { delete m.required_metrics; }],
  ['dropped required metric', 'required_metrics', m => { m.required_metrics = m.required_metrics.filter(x => x !== 'environment_gaps'); }],
  ['duplicate metric replacing required metric', 'required_metrics', m => { m.required_metrics[1] = m.required_metrics[0]; }],
  ['unknown metric', 'required_metrics', m => { m.required_metrics[1] = 'not_a_v1_metric'; }],
  ['missing grading focus', 'hidden_grading_focus', m => { delete m.tasks[0].hidden_grading_focus; }],
  ['blank grading focus', 'hidden_grading_focus', m => { m.tasks[0].hidden_grading_focus = ' '; }],
  ['non-string grading focus', 'hidden_grading_focus', m => { m.tasks[0].hidden_grading_focus = 1; }],
  ['non-string task id without string coercion', 'task id', m => { m.tasks[0].id = { toString: null }; }],
  ['unknown P99 id preserving category counts', 'P99', m => { m.tasks[0].id = 'P99'; }],
  ['swapped P01/P03 categories preserving counts', 'category', m => {
    [m.tasks[0].category, m.tasks[2].category] = [m.tasks[2].category, m.tasks[0].category];
  }],
  ['duplicate id', 'duplicate task id', m => { m.tasks[1].id = 'P01'; }],
  ['missing version', 'version', m => { delete m.version; }],
  ['wrong version', 'version', m => { m.version = '9.9.9'; }],
  ['invalid base SHA', 'base_sha', m => { m.base_sha = 'not_a_sha'; }],
  ['missing base SHA', 'base_sha', m => { delete m.base_sha; }],
  ['truncated base SHA', 'base_sha', m => { m.base_sha = m.base_sha.slice(0, -1); }],
  ['unsafe path', 'malformed required_case', m => { m.tasks[0].required_cases[0] = 'file=../escape.mjs|case=x'; }],
  ['non-array tasks', 'expected 14 tasks', m => { m.tasks = {}; }],
  ['null task', 'task', m => { m.tasks[0] = null; }],
]) {
  test('v296_t001 manifest rejects ' + label, t => {
    const { dir, run } = setup(t);
    const file = join(dir, 'paired-pilot/manifest.json');
    assertInvalidManifest(run, file, readFileSync(file, 'utf8'), change, diagnostic);
  });
}

function assertReplayNotObserved(result, narrowMetric) {
  assert.equal(result.status, 1, 'invalid replay must exit 1');
  const report = JSON.parse(result.stdout);
  const row = report.deterministic_checks.find(r => r.task_id === 'P05');
  assert.equal(row.valid, false);
  assert.ok(!report.executed_replay_tasks.includes('P05'), 'unobserved P05 must not appear as executed');
  assert.equal(row.execution_observed, false);
  if (narrowMetric !== undefined) assert.equal(row.narrow_rerun_catches_stage1, narrowMetric);
}

test('v296_t001 fewer than two required cases cannot count as executed', t => {
  const { dir, run } = setup(t);
  const p = join(dir, 'paired-pilot/manifest.json');
  const m = JSON.parse(readFileSync(p, 'utf8'));
  m.tasks.find(task => task.id === 'P05').required_cases.pop();
  writeFileSync(p, JSON.stringify(m));
  assertReplayNotObserved(run());
});

test('v296_t001 missing fixture cannot count as executed', t => {
  const { dir, run } = setup(t);
  rmSync(join(dir, 'ui-selector-race/selector.test.mjs'));
  assertReplayNotObserved(run(), null);
});
