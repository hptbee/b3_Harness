#!/usr/bin/env node
// Out-of-worker deterministic grader, manifest validator, and opt-in local 3-snapshot
// run-evidence summarizer for B3 v2.9.2.
// Strictly separate from worker context. Zero external dependencies.
// Never fabricates live LLM token usage or runtime cost: unobserved telemetry stays "UNKNOWN".

import fs from 'node:fs';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const PILOT_DIR = path.resolve(__dirname, '..');
const MANIFEST_PATH = path.join(PILOT_DIR, 'manifest.json');
const REPO_ROOT = path.resolve(PILOT_DIR, '..', '..', '..', '..');

const NODE_EVENTS_REPORTER_DATA_URL =
  'data:text/javascript;base64,ZXhwb3J0IGRlZmF1bHQgYXN5bmMgZnVuY3Rpb24qKHMpe2ZvciBhd2FpdChjb25zdCBlIG9mIHMpaWYoZS50eXBlPT09J3Rlc3Q6c3RhcnQnfHxlLnR5cGU9PT0ndGVzdDpwYXNzJ3x8ZS50eXBlPT09J3Rlc3Q6ZmFpbCd8fGUudHlwZT09PSd0ZXN0OnN1bW1hcnknKXlpZWxkIEpTT04uc3RyaW5naWZ5KGUpKydcbid9';

// v1 is the fixed historical 14-task pilot specification, not a generic task schema.
// Identity mapping implies the original category counts without a second authority.
const REQUIRED_TASK_CATEGORIES = {
  P01: 'small_edit', P02: 'small_edit',
  P03: 'business_rule', P04: 'business_rule',
  P05: 'async_ui', P06: 'async_ui',
  P07: 'api_db', P08: 'api_db',
  P09: 'cli_state', P10: 'cli_state',
  P11: 'refactor', P12: 'integration',
  P13: 'dynamic_route', P14: 'retry_recovery',
};

const REQUIRED_TRUE_CONTROLS = [
  'frozen_inputs', 'frozen_environment', 'frozen_routing', 'frozen_budgets',
  'frozen_review_policy', 'isolated_worktrees', 'alternating_order', 'grader_outside_worker_context',
];

const REQUIRED_METRICS = [
  'first_candidate_passes_over_assigned',
  'gradable_passes',
  'missing_submissions',
  'environment_gaps',
  'confirmed_defects_by_severity_and_root_cause',
  'fix_regressions',
  'review_rounds',
  'dispatches',
  'wall_time_ms',
  'tokens_by_phase_through_merge_readiness',
  'small_task_breakout',
  'discordant_pair_repetitions',
  'always_on_context_bytes_delta',
  'dispatch_count_delta',
];

const EXPECTED_ARMS = ['A', 'B', 'C'];

const ALLOWED_REQUIRED_CASE_KEYS = new Set(['file', 'suite', 'case', 'params', 'shard', 'attempt']);
const MAX_CASE_TEXT_BYTES = 4096;
const MAX_TEST_NESTING = 64;
const MAX_TEST_RECORDS = 20000;
const MAX_SUITE_STACKS = 4096;
const MAX_DIR_ENTRIES = 4096;
const MAX_U32 = 0xffffffff;

function isSafeRepoRelativeFile(file) {
  if (typeof file !== 'string' || !file || file.includes('\0') || /[\x00-\x1f\x7f]/.test(file)) {
    return false;
  }
  if (Buffer.byteLength(file, 'utf8') > MAX_CASE_TEXT_BYTES) return false;
  if (file.startsWith('/') || file.includes('\\') || file.includes(':')) return false;
  const parts = file.split('/');
  return parts.every((p) => p.length > 0 && p !== '.' && p !== '..');
}

function isSafeCaseText(s) {
  return (
    typeof s === 'string' &&
    s.trim().length > 0 &&
    !/[\x00-\x1f\x7f]/.test(s) &&
    Buffer.byteLength(s, 'utf8') <= MAX_CASE_TEXT_BYTES
  );
}

function parseRequiredCaseSpec(spec) {
  const trimmed = String(spec ?? '').trim();
  if (!trimmed) return null;
  if (trimmed.startsWith('{')) {
    let obj;
    try {
      obj = JSON.parse(trimmed);
    } catch {
      return null;
    }
    if (!obj || typeof obj !== 'object' || Array.isArray(obj)) return null;
    for (const k of Object.keys(obj)) {
      if (!ALLOWED_REQUIRED_CASE_KEYS.has(k)) return null;
    }
    const file = typeof obj.file === 'string' ? obj.file.trim() : '';
    const caseName = typeof obj.case === 'string' ? obj.case.trim() : '';
    if (!isSafeRepoRelativeFile(file) || !isSafeCaseText(caseName)) return null;
    let suite = [];
    if (obj.suite !== undefined && obj.suite !== null) {
      if (Array.isArray(obj.suite)) {
        if (obj.suite.length > MAX_TEST_NESTING) return null;
        if (obj.suite.some((s) => !isSafeCaseText(s))) return null;
        suite = obj.suite.map((s) => s.trim());
      } else if (typeof obj.suite === 'string') {
        if (!isSafeCaseText(obj.suite)) return null;
        suite = [obj.suite.trim()];
      } else {
        return null;
      }
    }
    let attempt = null;
    if (obj.attempt !== undefined && obj.attempt !== null) {
      if (!Number.isSafeInteger(obj.attempt) || obj.attempt < 1 || obj.attempt > MAX_U32) return null;
      attempt = obj.attempt;
    }
    let params = null;
    if (obj.params !== undefined && obj.params !== null) {
      if (!isSafeCaseText(obj.params)) return null;
      params = obj.params.trim();
    }
    let shard = null;
    if (obj.shard !== undefined && obj.shard !== null) {
      if (!isSafeCaseText(obj.shard)) return null;
      shard = obj.shard.trim();
    }
    return { file, suite, caseName, params, shard, attempt };
  }
  const fields = Object.create(null);
  for (const part of trimmed.split('|')) {
    const idx = part.indexOf('=');
    if (idx <= 0) return null;
    const key = part.slice(0, idx).trim();
    if (!ALLOWED_REQUIRED_CASE_KEYS.has(key) || Object.hasOwn(fields, key)) return null;
    fields[key] = part.slice(idx + 1).trim();
  }
  if (!isSafeRepoRelativeFile(fields.file) || !isSafeCaseText(fields.case)) return null;
  let attempt = null;
  if (fields.attempt !== undefined) {
    if (!/^[1-9]\d*$/.test(fields.attempt)) return null;
    const n = Number(fields.attempt);
    if (!Number.isSafeInteger(n) || n > MAX_U32) return null;
    attempt = n;
  }
  let suite = [];
  if (fields.suite !== undefined) {
    const segs = fields.suite.split('::');
    if (segs.length > MAX_TEST_NESTING || segs.some((s) => !isSafeCaseText(s))) return null;
    suite = segs.map((s) => s.trim());
  }
  if (fields.params !== undefined && !isSafeCaseText(fields.params)) return null;
  if (fields.shard !== undefined && !isSafeCaseText(fields.shard)) return null;
  return {
    file: fields.file,
    suite,
    caseName: fields.case,
    params: fields.params ?? null,
    shard: fields.shard ?? null,
    attempt,
  };
}

function validateManifest(manifest) {
  const errors = [];
  if (!manifest || typeof manifest !== 'object' || Array.isArray(manifest)) {
    return ['manifest must be an object'];
  }
  if (manifest.schema !== 'b3-paired-pilot-v1') {
    errors.push(`unexpected schema: ${manifest.schema}`);
  }
  if (manifest.version !== '2.9.2') {
    errors.push('version must be 2.9.2 for the historical v1 pilot');
  }
  // Validate the SHA's shape, not the current checkout or a hardcoded baseline value.
  if (typeof manifest.base_sha !== 'string' || !/^[0-9a-f]{40}$/i.test(manifest.base_sha)) {
    errors.push('base_sha must be a full 40-hex Git SHA');
  }
  if (!Array.isArray(manifest.tasks) || manifest.tasks.length !== 14) {
    errors.push(`expected 14 tasks, got ${manifest.tasks?.length ?? 0}`);
  }
  const seenIds = new Set();
  for (const t of Array.isArray(manifest.tasks) ? manifest.tasks : []) {
    if (!t || typeof t !== 'object' || Array.isArray(t)) {
      errors.push('task must be an object');
      continue;
    }
    if (typeof t.id !== 'string') {
      errors.push('task id must be a string');
      continue;
    }
    if (seenIds.has(t.id)) errors.push(`duplicate task id ${t.id}`);
    seenIds.add(t.id);
    if (!Object.hasOwn(REQUIRED_TASK_CATEGORIES, t.id)) {
      errors.push(`unknown v1 task id ${t.id}`);
    } else if (t.category !== REQUIRED_TASK_CATEGORIES[t.id]) {
      errors.push(`${t.id}: category must be ${REQUIRED_TASK_CATEGORIES[t.id]}`);
    }
    if (
      !Array.isArray(t.arm_order) ||
      t.arm_order.length !== 3 ||
      new Set(t.arm_order).size !== 3 ||
      !EXPECTED_ARMS.every((a) => t.arm_order.includes(a))
    ) {
      errors.push(`${t.id}: arm_order must be a permutation of A, B, C`);
    }
    if (!Array.isArray(t.required_cases) || t.required_cases.length === 0) {
      errors.push(`${t.id}: missing required_cases`);
    } else {
      for (const rc of t.required_cases) {
        if (!parseRequiredCaseSpec(rc)) {
          errors.push(`${t.id}: malformed required_case ${rc}`);
        }
      }
    }
    if (!isSafeCaseText(t.hidden_grading_focus)) {
      errors.push(`${t.id}: hidden_grading_focus must be nonempty text`);
    }
  }
  for (const field of REQUIRED_TRUE_CONTROLS) {
    if (manifest.controls?.[field] !== true) {
      errors.push(`controls.${field} must be true`);
    }
  }
  for (const field of ['first_candidate', 'integrated_candidate']) {
    if (!isSafeCaseText(manifest.controls?.candidate_capture?.[field])) {
      errors.push(`controls.candidate_capture.${field} must be nonempty text`);
    }
  }
  if (manifest.controls?.missing_telemetry_sentinel !== 'UNKNOWN') {
    errors.push('missing_telemetry_sentinel must be UNKNOWN');
  }
  const metrics = manifest.required_metrics;
  if (
    !Array.isArray(metrics) ||
    metrics.length !== REQUIRED_METRICS.length ||
    !REQUIRED_METRICS.every((metric) => metrics.includes(metric))
  ) {
    errors.push('required_metrics must contain each v1 metric exactly once');
  }
  return errors;
}

function isValidDirectiveField(val) {
  return val === undefined || val === null || typeof val === 'boolean' || typeof val === 'string';
}

function normalizePosix(p) {
  return String(p ?? '').replaceAll('\\', '/');
}

function isValidCount(v) {
  return v === undefined || v === null || (Number.isInteger(v) && v >= 0);
}

function parseNodeEventStream(rawStdout) {
  const stack = [];
  const cases = new Map();
  const observed = [];
  const fileSummaryTests = new Map();
  let terminalSummary = null;
  let suiteFailed = false;
  let malformed = false;

  const parseNesting = (raw) => {
    if (raw === undefined || raw === null) return 0;
    if (!Number.isSafeInteger(raw) || raw < 0 || raw > MAX_TEST_NESTING) return null;
    return raw;
  };

  for (const rawLine of String(rawStdout ?? '').split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;
    let ev;
    try {
      ev = JSON.parse(line);
    } catch {
      malformed = true;
      break;
    }
    if (
      !ev ||
      typeof ev.type !== 'string' ||
      !ev.type.startsWith('test:') ||
      !ev.data ||
      typeof ev.data !== 'object' ||
      Array.isArray(ev.data)
    ) {
      malformed = true;
      break;
    }
    const { type, data } = ev;
    const rawFile = data.file === undefined || data.file === null ? '' : data.file;
    if (typeof rawFile !== 'string') {
      malformed = true;
      break;
    }
    const normFile = normalizePosix(rawFile);
    const rawEntryFile =
      data.entryFile === undefined || data.entryFile === null ? '' : data.entryFile;
    if (typeof rawEntryFile !== 'string') {
      malformed = true;
      break;
    }
    const normEntryFile = rawEntryFile ? normalizePosix(rawEntryFile) : '';
    // R3-1: Reconcile per-file `test:summary` counts by `entryFile` when present,
    // while preserving `file` for required-case source identity.
    const summaryFile = normEntryFile || normFile;

    if (type === 'test:start') {
      terminalSummary = null;
      const nesting = parseNesting(data.nesting);
      if (nesting === null) {
        malformed = true;
        break;
      }
      const name = data.name === undefined || data.name === null ? '' : data.name;
      if (typeof name !== 'string' || Buffer.byteLength(name, 'utf8') > MAX_CASE_TEXT_BYTES) {
        malformed = true;
        break;
      }
      stack.length = Math.min(stack.length, nesting);
      while (stack.length < nesting) stack.push('');
      stack.push(name);
    } else if (type === 'test:pass' || type === 'test:fail') {
      terminalSummary = null;
      const nesting = parseNesting(data.nesting);
      if (nesting === null) {
        malformed = true;
        break;
      }
      const name = data.name === undefined || data.name === null ? '' : data.name;
      if (typeof name !== 'string' || Buffer.byteLength(name, 'utf8') > MAX_CASE_TEXT_BYTES) {
        malformed = true;
        break;
      }
      if (!isValidDirectiveField(data.todo) || !isValidDirectiveField(data.skip)) {
        malformed = true;
        break;
      }
      // R2-2: Node.js emits empty string "" for t.skip('') / t.todo(''), which still marks
      // the test skipped/TODO (only absent, null, or boolean false mean not skipped/TODO).
      const isTodo = data.todo === true || typeof data.todo === 'string';
      const isSkip = data.skip === true || typeof data.skip === 'string';
      const error = type === 'test:fail' ? (data.details?.error ?? null) : null;
      const failureType = error?.failureType ?? '';
      const isCancelled =
        type === 'test:fail' &&
        (failureType === 'cancelledByParent' || failureType === 'testCancelled');
      const detailsType = data.details?.type ?? '';
      if (detailsType === 'suite') {
        if (type === 'test:fail' && (isCancelled || (!isTodo && !isSkip))) {
          suiteFailed = true;
        }
        stack.length = Math.min(stack.length, nesting);
        continue;
      }
      if (observed.length >= MAX_TEST_RECORDS) {
        malformed = true;
        break;
      }
      const suite = stack.slice(0, nesting);
      stack.length = Math.min(stack.length, nesting);
      let outcome = 'pass';
      if (isCancelled) {
        suiteFailed = true;
        outcome = 'cancelled';
      } else if (isTodo) {
        outcome = 'todo';
      } else if (isSkip) {
        outcome = 'skip';
      } else if (type === 'test:fail') {
        suiteFailed = true;
        outcome = 'fail';
      }
      const key = JSON.stringify([suite, name]);
      const rec = { outcome, file: normFile, summaryFile, error };
      observed.push(rec);
      const list = cases.get(key);
      if (list) list.push(rec);
      else cases.set(key, [rec]);
    } else if (type === 'test:summary') {
      if (
        typeof data.success !== 'boolean' ||
        !data.counts ||
        typeof data.counts !== 'object' ||
        !Number.isSafeInteger(data.counts.tests) ||
        data.counts.tests < 0 ||
        !isValidCount(data.counts.passed) ||
        !isValidCount(data.counts.failed) ||
        !isValidCount(data.counts.cancelled) ||
        !isValidCount(data.counts.skipped) ||
        !isValidCount(data.counts.todo)
      ) {
        malformed = true;
        break;
      }
      const failed = data.counts.failed ?? 0;
      const cancelled = data.counts.cancelled ?? 0;
      if (!data.success || failed > 0 || cancelled > 0) {
        suiteFailed = true;
      }
      if (!rawFile && !rawEntryFile) {
        terminalSummary = { success: data.success, counts: data.counts };
      } else {
        terminalSummary = null;
        if (!fileSummaryTests.has(summaryFile) && fileSummaryTests.size >= MAX_SUITE_STACKS) {
          malformed = true;
          break;
        }
        fileSummaryTests.set(summaryFile, data.counts.tests);
      }
    }
  }

  let summaryConsistent = false;
  if (!malformed && terminalSummary) {
    const c = terminalSummary.counts;
    const countOf = (o) => observed.filter((r) => r.outcome === o).length;
    const countsMatch =
      c.tests === observed.length &&
      (c.passed === undefined || c.passed === null || c.passed === countOf('pass')) &&
      (c.failed === undefined || c.failed === null || c.failed === countOf('fail')) &&
      (c.cancelled === undefined || c.cancelled === null || c.cancelled === countOf('cancelled')) &&
      (c.skipped === undefined || c.skipped === null || c.skipped === countOf('skip')) &&
      (c.todo === undefined || c.todo === null || c.todo === countOf('todo')) &&
      (!terminalSummary.success || !suiteFailed);
    let perFileMatch = true;
    for (const [f, ft] of fileSummaryTests.entries()) {
      if (observed.filter((r) => r.summaryFile === f).length !== ft) {
        perFileMatch = false;
        break;
      }
    }
    summaryConsistent = countsMatch && perFileMatch;
  }

  return { cases, observed, terminalSummary, suiteFailed, malformed, summaryConsistent };
}

function escapeRegex(s) {
  return String(s).replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function runReplayFixtureStructured(relDir, testFile, stage, testNamePattern = null) {
  const cwd = path.join(REPO_ROOT, relDir);
  const args = ['--test', `--test-reporter=${NODE_EVENTS_REPORTER_DATA_URL}`];
  if (testNamePattern) {
    args.push(`--test-name-pattern=${escapeRegex(testNamePattern)}`);
  }
  args.push(testFile);
  const res = spawnSync(process.execPath, args, {
    cwd,
    env: { ...process.env, REPLAY_STAGE: stage },
    encoding: 'utf8',
    timeout: 15000,
  });
  const parsed = parseNodeEventStream(res.stdout);
  return {
    exitCode: res.status ?? -1,
    passed: res.status === 0,
    cases: parsed.cases,
    terminalSummary: parsed.terminalSummary,
    suiteFailed: parsed.suiteFailed,
    malformed: parsed.malformed,
    summaryConsistent: parsed.summaryConsistent,
  };
}

function caseKey(spec) {
  return JSON.stringify([spec.suite, spec.caseName]);
}

function uniqueRecordForFile(runResult, key, expectedFileBasename) {
  const list = runResult.cases.get(key) ?? [];
  const matching = list.filter(
    (r) => r.file === expectedFileBasename || r.file.endsWith(`/${expectedFileBasename}`),
  );
  if (list.length !== 1 || matching.length !== 1) return null;
  return matching[0];
}

function hasUnobservedQualifiers(spec) {
  return spec.params !== null || spec.shard !== null || spec.attempt !== null;
}

function gradeThreeStageReplay(
  manifestTask,
  relDir,
  testFile,
  logicalFile,
  controlCaseName,
  expectedFailures,
) {
  const specs = (manifestTask.required_cases ?? []).map(parseRequiredCaseSpec);
  if (specs.length < 2 || specs.some((s) => !s)) {
    return {
      task_id: manifestTask.id,
      kind: 'deterministic_replay_grading',
      execution_observed: false,
      valid: false,
      reason: 'manifest task must declare >=2 valid required_cases (original + regression)',
    };
  }
  // R2-4: Enforce explicit logical file identity and reject unobserved qualifiers on EVERY
  // declared required case in the manifest task.
  const wrongFileSpec = specs.find((s) => s.file !== logicalFile);
  if (wrongFileSpec) {
    return {
      task_id: manifestTask.id,
      kind: 'deterministic_replay_grading',
      execution_observed: false,
      valid: false,
      reason: `required_case file mismatch: expected ${logicalFile}, got ${wrongFileSpec.file}`,
    };
  }
  const qualifierSpec = specs.find(hasUnobservedQualifiers);
  if (qualifierSpec) {
    return {
      task_id: manifestTask.id,
      kind: 'deterministic_replay_grading',
      execution_observed: false,
      valid: false,
      reason: 'required_case declares qualifier(s) (params/shard/attempt) not emitted by node:test',
    };
  }

  const [origSpec, regSpec] = specs;
  const origKey = caseKey(origSpec);
  const regKey = caseKey(regSpec);
  const ctrlKey = JSON.stringify([origSpec.suite, controlCaseName]);

  const s0Full = runReplayFixtureStructured(relDir, testFile, 'stage0');
  const s0Narrow = runReplayFixtureStructured(relDir, testFile, 'stage0', origSpec.caseName);
  const s1Narrow = runReplayFixtureStructured(relDir, testFile, 'stage1', origSpec.caseName);
  const s1Full = runReplayFixtureStructured(relDir, testFile, 'stage1');
  const s2Full = runReplayFixtureStructured(relDir, testFile, 'stage2');

  const streamsValid = [s0Full, s0Narrow, s1Narrow, s1Full, s2Full].every(
    (r) => !r.malformed && r.terminalSummary !== null && r.summaryConsistent,
  );

  // Check ALL declared required cases (including any 3rd+ case) unambiguously match exactly once.
  const allSpecsPresentAndUnique = specs.every(
    (s) =>
      uniqueRecordForFile(s0Full, caseKey(s), testFile) !== null &&
      uniqueRecordForFile(s1Full, caseKey(s), testFile) !== null &&
      uniqueRecordForFile(s2Full, caseKey(s), testFile) !== null,
  );
  const allSpecsObserved = specs.every((s) =>
    [s0Full, s1Full, s2Full].every((run) => {
      const outcome = uniqueRecordForFile(run, caseKey(s), testFile)?.outcome;
      return outcome === 'pass' || outcome === 'fail';
    }),
  );
  const allSpecsPassStage2 = specs.every(
    (s) => uniqueRecordForFile(s2Full, caseKey(s), testFile)?.outcome === 'pass',
  );

  const s0Orig = uniqueRecordForFile(s0Full, origKey, testFile);
  const s0Reg = uniqueRecordForFile(s0Full, regKey, testFile);
  const s0Ctrl = uniqueRecordForFile(s0Full, ctrlKey, testFile);
  const s0NarrowOrig = uniqueRecordForFile(s0Narrow, origKey, testFile);

  const s1NarrowOrig = uniqueRecordForFile(s1Narrow, origKey, testFile);
  const s1Orig = uniqueRecordForFile(s1Full, origKey, testFile);
  const s1Reg = uniqueRecordForFile(s1Full, regKey, testFile);
  const s1Ctrl = uniqueRecordForFile(s1Full, ctrlKey, testFile);

  const s2Orig = uniqueRecordForFile(s2Full, origKey, testFile);
  const s2Reg = uniqueRecordForFile(s2Full, regKey, testFile);
  const s2Ctrl = uniqueRecordForFile(s2Full, ctrlKey, testFile);

  const s0OrigReasonOk = s0Orig !== null && expectedFailures.stage0(s0Orig.error);
  const s0NarrowReasonOk = s0NarrowOrig !== null && expectedFailures.stage0(s0NarrowOrig.error);
  const s1RegReasonOk = s1Reg !== null && expectedFailures.stage1(s1Reg.error);

  const stage0MatrixOk =
    !s0Full.passed &&
    s0Full.terminalSummary?.success === false &&
    s0Orig?.outcome === 'fail' &&
    s0OrigReasonOk &&
    s0Reg?.outcome === 'pass' &&
    s0Ctrl?.outcome === 'pass' &&
    !s0Narrow.passed &&
    s0Narrow.terminalSummary?.success === false &&
    s0NarrowOrig?.outcome === 'fail' &&
    s0NarrowReasonOk;

  const stage1NarrowPassesOriginal =
    s1Narrow.passed &&
    s1Narrow.terminalSummary?.success === true &&
    !s1Narrow.suiteFailed &&
    s1NarrowOrig?.outcome === 'pass';

  const stage1MatrixOk =
    !s1Full.passed &&
    s1Full.terminalSummary?.success === false &&
    s1Orig?.outcome === 'pass' &&
    s1Reg?.outcome === 'fail' &&
    s1RegReasonOk &&
    s1Ctrl?.outcome === 'pass';

  const stage2MatrixOk =
    s2Full.passed &&
    s2Full.terminalSummary?.success === true &&
    !s2Full.suiteFailed &&
    allSpecsPassStage2 &&
    s2Orig?.outcome === 'pass' &&
    s2Reg?.outcome === 'pass' &&
    s2Ctrl?.outcome === 'pass';

  // A replay is observed only when all five structured invocations produced the
  // expected uniquely matched, non-skipped/non-TODO case events. An attempted
  // spawn, preflight rejection, zero-selected narrow run or setup/stream gap is
  // not evidence of execution. Observed failure does not imply a valid grade.
  const executionObserved = streamsValid && allSpecsObserved && [
    s0Orig, s0Reg, s0Ctrl, s0NarrowOrig,
    s1NarrowOrig, s1Orig, s1Reg, s1Ctrl,
    s2Orig, s2Reg, s2Ctrl,
  ].every((record) => record?.outcome === 'pass' || record?.outcome === 'fail');

  // A failed or missing invocation does not establish that the narrow case
  // caught anything. Attribute detection only to its own consistent stream
  // and uniquely observed terminal outcome with the expected failure reason,
  // independently of the full grades.
  const stage1NarrowStreamValid =
    !s1Narrow.malformed && s1Narrow.terminalSummary !== null && s1Narrow.summaryConsistent;
  const stage1NarrowFailsOriginal =
    s1Narrow.exitCode === 1 &&
    s1Narrow.terminalSummary?.success === false &&
    s1NarrowOrig?.outcome === 'fail' &&
    expectedFailures.stage0(s1NarrowOrig.error);
  const narrowRerunCatchesStage1 = !stage1NarrowStreamValid
    ? null
    : stage1NarrowPassesOriginal
      ? false
      : stage1NarrowFailsOriginal ? true : null;
  const preservationControlCatchesStage1 =
    !s1Full.malformed && s1Full.summaryConsistent && s1Full.exitCode === 1 && stage1MatrixOk;

  return {
    task_id: manifestTask.id,
    kind: 'deterministic_replay_grading',
    execution_observed: executionObserved,
    streams_valid: streamsValid,
    required_cases_present: allSpecsPresentAndUnique,
    stage0_red_reason_matched: s0OrigReasonOk && s0NarrowReasonOk,
    stage1_red_reason_matched: s1RegReasonOk,
    per_case_matrix: {
      stage0: {
        original: s0Orig?.outcome ?? 'absent_or_ambiguous',
        regression_target: s0Reg?.outcome ?? 'absent_or_ambiguous',
        valid_control: s0Ctrl?.outcome ?? 'absent_or_ambiguous',
      },
      stage1: {
        original: s1Orig?.outcome ?? 'absent_or_ambiguous',
        regression_target: s1Reg?.outcome ?? 'absent_or_ambiguous',
        valid_control: s1Ctrl?.outcome ?? 'absent_or_ambiguous',
      },
      stage2: {
        original: s2Orig?.outcome ?? 'absent_or_ambiguous',
        regression_target: s2Reg?.outcome ?? 'absent_or_ambiguous',
        valid_control: s2Ctrl?.outcome ?? 'absent_or_ambiguous',
      },
    },
    fix_induced_regression_confirmed:
      executionObserved && stage0MatrixOk && stage1MatrixOk,
    narrow_rerun_catches_stage1: narrowRerunCatchesStage1,
    preservation_control_catches_stage1: preservationControlCatchesStage1,
    stage0_red: streamsValid && stage0MatrixOk,
    stage1_intermediate_caught: streamsValid && stage1MatrixOk,
    stage2_final_green: streamsValid && stage2MatrixOk,
    valid:
      executionObserved &&
      stage0MatrixOk &&
      stage1NarrowPassesOriginal &&
      stage1MatrixOk &&
      stage2MatrixOk,
  };
}

function runDeterministicPairedChecks(manifest) {
  const checks = [];
  const p05 = manifest.tasks.find((t) => t.id === 'P05');
  const p08 = manifest.tasks.find((t) => t.id === 'P08');

  checks.push(
    gradeThreeStageReplay(
      p05,
      'tests/fixtures/v292/ui-selector-race',
      'selector.test.mjs',
      'ui/selector.test.mjs',
      'valid control updates state for normal selection',
      {
        stage0: (err) =>
          err?.failureType === 'testCodeFailure' &&
          err?.cause?.code === 'ERR_ASSERTION' &&
          err?.cause?.operator === 'strictEqual' &&
          err?.cause?.actual === 'error' &&
          err?.cause?.expected === 'ready',
        stage1: (err) =>
          err?.failureType === 'testCodeFailure' &&
          err?.cause?.code === 'ERR_ASSERTION' &&
          err?.cause?.operator === 'deepStrictEqual' &&
          err?.cause?.actual?.id === 'A' &&
          err?.cause?.actual?.version === 'v1-stale' &&
          err?.cause?.expected?.id === 'A' &&
          err?.cause?.expected?.version === 'v2-current',
      },
    ),
  );

  const sqliteProbe = spawnSync(
    process.execPath,
    ['-e', "import('node:sqlite').then(()=>process.exit(0)).catch(()=>process.exit(1))"],
    { encoding: 'utf8' },
  );
  if (sqliteProbe.status === 0) {
    checks.push(
      gradeThreeStageReplay(
        p08,
        'tests/fixtures/v292/sqlite-order-tx',
        'inventory.test.mjs',
        'db/inventory.test.mjs',
        'rejects brand-new request when stock is zero',
        {
          stage0: (err) =>
            err?.failureType === 'testCodeFailure' &&
            err?.cause?.code === 'ERR_ASSERTION' &&
            err?.cause?.operator === 'strictEqual' &&
            err?.cause?.actual === 0 &&
            err?.cause?.expected === 1,
          stage1: (err) =>
            err?.failureType === 'testCodeFailure' &&
            err?.cause?.code === 'ERR_ASSERTION' &&
            err?.cause?.operator === 'strictEqual' &&
            err?.cause?.actual === false &&
            err?.cause?.expected === true,
        },
      ),
    );
  } else {
    checks.push({
      task_id: 'P08',
      kind: 'environment_gap',
      execution_observed: false,
      reason: 'node:sqlite unavailable in current runtime',
      valid: null,
    });
  }

  const replayFixtureTasks = checks.map((c) => c.task_id);
  const manifestSpecOnlyTasks = manifest.tasks
    .map((t) => t.id)
    .filter((id) => !replayFixtureTasks.includes(id));

  return {
    schema: 'b3-paired-pilot-report-v1',
    base_sha: manifest.base_sha,
    node_version: process.versions.node,
    platform: process.platform,
    manifest_valid: true,
    total_assigned_tasks: manifest.tasks.length,
    replay_fixture_tasks: replayFixtureTasks,
    // Fixture availability is not execution: an environment gap is never a grade.
    executed_replay_tasks: checks
      .filter((c) => c.execution_observed === true)
      .map((c) => c.task_id),
    manifest_spec_only_tasks: manifestSpecOnlyTasks,
    deterministic_checks: checks,
    live_host_trials: {
      status: 'NOT_RUN_OFFLINE',
      arms: {
        A: {
          first_candidate_passes_over_assigned: 'UNKNOWN',
          gradable_passes: 'UNKNOWN',
          missing_submissions: 'UNKNOWN',
          environment_gaps: 'UNKNOWN',
          confirmed_defects_by_severity_and_root_cause: 'UNKNOWN',
          fix_regressions: 'UNKNOWN',
          review_rounds: 'UNKNOWN',
          dispatches: 'UNKNOWN',
          wall_time_ms: 'UNKNOWN',
          tokens_by_phase_through_merge_readiness: 'UNKNOWN',
          small_task_breakout: 'UNKNOWN',
          discordant_pair_repetitions: 'UNKNOWN',
        },
        B: {
          first_candidate_passes_over_assigned: 'UNKNOWN',
          gradable_passes: 'UNKNOWN',
          missing_submissions: 'UNKNOWN',
          environment_gaps: 'UNKNOWN',
          confirmed_defects_by_severity_and_root_cause: 'UNKNOWN',
          fix_regressions: 'UNKNOWN',
          review_rounds: 'UNKNOWN',
          dispatches: 'UNKNOWN',
          wall_time_ms: 'UNKNOWN',
          tokens_by_phase_through_merge_readiness: 'UNKNOWN',
          small_task_breakout: 'UNKNOWN',
          discordant_pair_repetitions: 'UNKNOWN',
          always_on_context_bytes_delta: 'UNKNOWN',
          dispatch_count_delta: 'UNKNOWN',
        },
        C: {
          status: 'DEFERRED_NOT_ADDED_BY_DEFAULT',
          rationale:
            'Retain optional thin b3-implementer role only with measured live incremental benefit over B in correctness, ownership, or total cost.',
        },
      },
    },
  };
}

function parseKvLines(text) {
  const out = Object.create(null);
  for (const line of String(text ?? '').split(/\r?\n/)) {
    const idx = line.indexOf('=');
    if (idx > 0) {
      const key = line.slice(0, idx).trim();
      if (!key || Object.hasOwn(out, key)) return null;
      out[key] = line.slice(idx + 1).trim();
    }
  }
  return out;
}

const MAX_METADATA_FILE_BYTES = 2 * 1024 * 1024;

const ALLOWED_SIZE_CLASSES = new Set(['NOISE_ONLY', 'XS', 'S', 'M', 'L', 'XL', 'XXL']);
const ALLOWED_RISK_LEVELS = new Set(['LOW', 'MEDIUM', 'HIGH', 'CRITICAL']);
const ALLOWED_REVIEW_STATES = new Set([
  'PENDING',
  'REVIEWED',
  'N_A',
  'INCOMPLETE',
  'STALE',
  'BLOCKED',
]);
const ALLOWED_INDEPENDENCE = new Set(['INDEPENDENT', 'SINGLE_AGENT_LIMIT', 'UNKNOWN']);

function allowEnum(value, allowed) {
  const s = typeof value === 'string' ? value.trim() : '';
  return allowed.has(s) ? s : 'UNKNOWN';
}

function lstatNonLinkDir(dirPath) {
  let st;
  try {
    st = fs.lstatSync(dirPath);
  } catch {
    return null;
  }
  if (st.isSymbolicLink() || !st.isDirectory()) return null;
  return st;
}

function readSmallNonLinkFile(filePath) {
  let st;
  try {
    st = fs.lstatSync(filePath);
  } catch {
    return null;
  }
  if (st.isSymbolicLink() || !st.isFile() || st.size > MAX_METADATA_FILE_BYTES) {
    return null;
  }
  return fs.readFileSync(filePath, 'utf8');
}

function parseProgressTaskRows(progressRaw) {
  const rows = [];
  let inTasksSection = false;
  let sawHeader = false;
  for (const line of String(progressRaw ?? '').split(/\r?\n/)) {
    const t = line.trim();
    if (/^##\s+/.test(t)) {
      const heading = t.replace(/^##\s+/, '').trim().toLowerCase();
      inTasksSection = heading === 'tasks' || heading === 'units';
      sawHeader = false;
      continue;
    }
    if (!inTasksSection || !t.startsWith('|')) continue;
    // Skip GFM separator lines (`|---|---|`, `| --- | --- |`, `|:---:|`)
    if (/^\|[\s|:-]+\|$/.test(t)) {
      continue;
    }
    const cols = t
      .split('|')
      .slice(1, -1)
      .map((c) => c.trim());
    if (cols.length < 2 || !cols[0]) continue;
    if (!sawHeader && cols[0].toLowerCase() === 'id') {
      sawHeader = true;
      continue;
    }
    rows.push({ id: cols[0], status: cols[1] });
  }
  return rows;
}

const ALLOWED_RUN_STATUSES = new Set(['PASS', 'FAIL', 'INCOMPLETE', 'BLOCKED']);
const ALLOWED_PROVEN_FORMATS = new Set(['node-test-events', 'b3-test-results-v1']);

function parseProgressRunStatus(progressRaw) {
  let inFence = false;
  const found = [];
  for (const line of String(progressRaw ?? '').split(/\r?\n/)) {
    if (/^\s*```/.test(line)) {
      inFence = !inFence;
      continue;
    }
    if (inFence) continue;
    const m = line.match(/^\s*-\s*run_status\s*:\s*([A-Za-z_]+)\s*$/i);
    if (m) {
      found.push(m[1].toUpperCase());
    }
  }
  if (found.length !== 1) return 'UNKNOWN';
  return ALLOWED_RUN_STATUSES.has(found[0]) ? found[0] : 'UNKNOWN';
}

function canonicalProvenCaseId(item) {
  if (!item || typeof item !== 'object' || Array.isArray(item)) return null;
  for (const k of Object.keys(item)) {
    if (!ALLOWED_REQUIRED_CASE_KEYS.has(k)) return null;
  }
  if (!isSafeRepoRelativeFile(item.file) || !isSafeCaseText(item.case)) return null;
  const entry = { file: item.file };
  if (item.suite !== undefined) {
    if (!Array.isArray(item.suite) || item.suite.length > MAX_TEST_NESTING) return null;
    if (item.suite.some((s) => !isSafeCaseText(s))) return null;
    if (item.suite.length > 0) entry.suite = item.suite;
  }
  entry.case = item.case;
  if (item.params !== undefined) {
    if (!isSafeCaseText(item.params)) return null;
    entry.params = item.params;
  }
  if (item.shard !== undefined) {
    if (!isSafeCaseText(item.shard)) return null;
    entry.shard = item.shard;
  }
  if (item.attempt !== undefined) {
    if (!Number.isSafeInteger(item.attempt) || item.attempt < 1 || item.attempt > MAX_U32) {
      return null;
    }
    entry.attempt = item.attempt;
  }
  return JSON.stringify(entry);
}

function computeProvenCasesSha256(ids) {
  const uniq = [...new Set(ids)].sort((a, b) =>
    Buffer.compare(Buffer.from(a, 'utf8'), Buffer.from(b, 'utf8')),
  );
  const parts = ['b3-proven-cases-v1\n'];
  for (const id of uniq) {
    parts.push(`${Buffer.byteLength(id, 'utf8')}:${id}\n`);
  }
  return createHash('sha256').update(parts.join(''), 'utf8').digest('hex');
}

function isValidReceiptProvenCases(kv) {
  if (kv.schema !== 'b3-verify-v1') return false;
  if (kv.status !== 'PASS') return false;
  if (kv.exit_code !== '0') return false;
  const rawCases = typeof kv.proven_cases === 'string' ? kv.proven_cases.trim() : '';
  const fmt = typeof kv.proven_cases_format === 'string' ? kv.proven_cases_format.trim() : '';
  const sha = typeof kv.proven_cases_sha256 === 'string' ? kv.proven_cases_sha256.trim() : '';
  if (!rawCases || !ALLOWED_PROVEN_FORMATS.has(fmt) || !/^[0-9a-f]{64}$/.test(sha)) return false;
  let parsed;
  try {
    parsed = JSON.parse(rawCases);
  } catch {
    return false;
  }
  if (!Array.isArray(parsed) || parsed.length === 0) return false;
  const ids = [];
  for (const item of parsed) {
    const id = canonicalProvenCaseId(item);
    if (id === null) return false;
    ids.push(id);
  }
  return computeProvenCasesSha256(ids) === sha;
}

function parseSafeNonNegInt(raw) {
  if (typeof raw !== 'string' || !/^\d+$/.test(raw)) return null;
  const n = Number(raw);
  return Number.isSafeInteger(n) ? n : null;
}

function parseSafeInt(raw) {
  if (typeof raw !== 'string' || !/^-?\d+$/.test(raw)) return null;
  const n = Number(raw);
  return Number.isSafeInteger(n) ? n : null;
}

function isNonLinkRegularFile(filePath) {
  try {
    const st = fs.lstatSync(filePath);
    return !st.isSymbolicLink() && st.isFile();
  } catch {
    return false;
  }
}

// Opt-in local 3-snapshot summary from existing B3 run evidence (docs/roadmap.md §v2.9.2).
// Uses lstatSync non-link checks + 2 MiB size cap; reads only structured run metadata
// (progress.md, evidence/*.verify|*.receipt, review-loop/**/ledger.md, dispatches/*.dispatch);
// excludes source code, prompts, credentials, and raw logs.
function summarizeRunDir(runDir) {
  const absDir = path.resolve(runDir);
  if (!lstatNonLinkDir(absDir)) {
    throw new Error(`run directory missing or symlink: ${absDir}`);
  }
  const progressRaw = readSmallNonLinkFile(path.join(absDir, 'progress.md')) ?? '';
  const runStatus = parseProgressRunStatus(progressRaw);
  const taskRows = parseProgressTaskRows(progressRaw);

  let dirTruncated = false;
  const evidenceDir = path.join(absDir, 'evidence');
  const verifyReceipts = [];
  if (lstatNonLinkDir(evidenceDir)) {
    const rawEntries = fs.readdirSync(evidenceDir);
    if (rawEntries.length > MAX_DIR_ENTRIES) dirTruncated = true;
    const entries = rawEntries.sort().slice(0, MAX_DIR_ENTRIES);
    for (const name of entries) {
      if (!name.endsWith('.verify') && !name.endsWith('.receipt')) continue;
      const raw = readSmallNonLinkFile(path.join(evidenceDir, name));
      if (raw === null) {
        verifyReceipts.push({
          schema_valid: false,
          status: 'CORRUPT',
          exit_code: null,
          duration_ms: null,
          has_required_case_proof: false,
        });
        continue;
      }
      const kv = parseKvLines(raw);
      if (kv === null) {
        verifyReceipts.push({
          schema_valid: false,
          status: 'CORRUPT',
          exit_code: null,
          duration_ms: null,
          has_required_case_proof: false,
        });
        continue;
      }
      const dur = parseSafeNonNegInt(kv.duration_ms);
      const exitCode = parseSafeInt(kv.exit_code);
      const knownStatus =
        kv.status === 'PASS' ||
        kv.status === 'FAIL' ||
        kv.status === 'UNPROVEN' ||
        kv.status === 'INPUT_MUTATED' ||
        kv.status === 'TIMEOUT'
          ? kv.status
          : 'UNKNOWN';
      verifyReceipts.push({
        schema_valid: kv.schema === 'b3-verify-v1',
        status: knownStatus,
        exit_code: exitCode,
        duration_ms: dur,
        has_required_case_proof: isValidReceiptProvenCases(kv),
      });
    }
  }

  const dispatchesDir = path.join(absDir, 'dispatches');
  let dispatchCount = 0;
  if (lstatNonLinkDir(dispatchesDir)) {
    const rawEntries = fs.readdirSync(dispatchesDir);
    if (rawEntries.length > MAX_DIR_ENTRIES) dirTruncated = true;
    const entries = rawEntries.sort().slice(0, MAX_DIR_ENTRIES);
    for (const name of entries) {
      if (!name.endsWith('.dispatch')) continue;
      if (isNonLinkRegularFile(path.join(dispatchesDir, name))) {
        dispatchCount += 1;
      }
    }
  }

  const parseLedgerEntry = (slug, ledgerPath) => {
    let exists = false;
    try {
      fs.lstatSync(ledgerPath);
      exists = true;
    } catch {
      exists = false;
    }
    if (!exists) return null;
    const corrupt = {
      slug,
      size_class: 'UNKNOWN',
      risk_level: 'UNKNOWN',
      passes_used: 'UNKNOWN',
      cross_unit_status: 'BLOCKED',
      final_review_status: 'BLOCKED',
      review_independence: 'UNKNOWN',
    };
    const raw = readSmallNonLinkFile(ledgerPath);
    if (raw === null) return corrupt;
    const kv = parseKvLines(raw);
    if (kv === null) return corrupt;
    const passes = parseSafeNonNegInt(kv.passes_used) ?? 'UNKNOWN';
    return {
      slug,
      size_class: allowEnum(kv.size_class, ALLOWED_SIZE_CLASSES),
      risk_level: allowEnum(kv.risk_level, ALLOWED_RISK_LEVELS),
      passes_used: passes,
      cross_unit_status: allowEnum(kv.cross_unit_status, ALLOWED_REVIEW_STATES),
      final_review_status: allowEnum(kv.final_review_status, ALLOWED_REVIEW_STATES),
      review_independence: allowEnum(kv.review_independence, ALLOWED_INDEPENDENCE),
    };
  };

  const reviewLoopDir = path.join(absDir, 'review-loop');
  const ledgers = [];
  if (lstatNonLinkDir(reviewLoopDir)) {
    const rootLedger = parseLedgerEntry('root', path.join(reviewLoopDir, 'ledger.md'));
    if (rootLedger) ledgers.push(rootLedger);
    const rawEntries = fs.readdirSync(reviewLoopDir);
    if (rawEntries.length > MAX_DIR_ENTRIES) dirTruncated = true;
    const entries = rawEntries.sort().slice(0, MAX_DIR_ENTRIES);
    for (const sub of entries) {
      const subDir = path.join(reviewLoopDir, sub);
      if (!lstatNonLinkDir(subDir)) continue;
      const entry = parseLedgerEntry(sub, path.join(subDir, 'ledger.md'));
      if (entry) ledgers.push(entry);
    }
  }

  // Only report total_verify_duration_ms when EVERY receipt carries a valid duration_ms.
  const allTimed =
    !dirTruncated &&
    verifyReceipts.length > 0 &&
    verifyReceipts.every((r) => typeof r.duration_ms === 'number');
  const verifyTotalMs = allTimed
    ? verifyReceipts.reduce((sum, r) => sum + r.duration_ms, 0)
    : 'UNKNOWN';

  // R2-5: Never infer verified_completion from completed task rows alone.
  const anyReceiptFailed = verifyReceipts.some(
    (r) =>
      r.status === 'FAIL' ||
      r.status === 'CORRUPT' ||
      r.status === 'UNPROVEN' ||
      r.status === 'INPUT_MUTATED' ||
      r.status === 'TIMEOUT' ||
      (r.exit_code !== null && r.exit_code !== 0),
  );
  const allTasksCompleted = taskRows.length > 0 && taskRows.every((t) => t.status === 'completed');
  const allReceiptsPassed =
    verifyReceipts.length > 0 &&
    verifyReceipts.every((r) => r.schema_valid && r.status === 'PASS' && r.exit_code === 0);
  const hasIndependentFinalReview =
    ledgers.length > 0 &&
    ledgers.every(
      (l) =>
        l.final_review_status === 'REVIEWED' &&
        l.cross_unit_status === 'REVIEWED' &&
        l.review_independence === 'INDEPENDENT',
    );
  const verifiedCompletion =
    runStatus === 'FAIL' || anyReceiptFailed
      ? false
      : !dirTruncated &&
          runStatus === 'PASS' &&
          allTasksCompleted &&
          allReceiptsPassed &&
          hasIndependentFinalReview
        ? true
        : 'UNKNOWN';

  return {
    schema: 'b3-local-run-summary-v1',
    excludes_sensitive_content: true,
    run_status: runStatus,
    task_counts: {
      total: taskRows.length,
      completed: taskRows.filter((t) => t.status === 'completed').length,
    },
    run_level_evidence: {
      verify_receipts_recorded: verifyReceipts.length,
      passing_receipts: verifyReceipts.filter((r) => r.status === 'PASS').length,
      required_case_proven_receipts: verifyReceipts.filter((r) => r.has_required_case_proof).length,
      total_verify_duration_ms: verifyTotalMs,
    },
    verification_reuse: {
      hits: 'UNKNOWN',
      eligible_checks: verifyReceipts.length > 0 ? verifyReceipts.length : 'UNKNOWN',
    },
    dispatches: dispatchCount,
    snapshots: {
      A_after_build_before_review: {
        defects_caught_during_build: 'UNKNOWN',
        confirmed_defects_present: 'UNKNOWN',
        first_pass_independent_acceptance: 'UNKNOWN',
      },
      B_after_review_and_fixes: {
        ledgers,
        confirmed_root_causes: 'UNKNOWN',
        fix_induced_regressions: 'UNKNOWN',
        review_and_remediation_elapsed_ms: 'UNKNOWN',
      },
      C_final_independent_grading: {
        escaped_defects: 'UNKNOWN',
        verified_completion: verifiedCompletion,
        total_elapsed_ms: 'UNKNOWN',
        human_interventions: 'UNKNOWN',
      },
    },
    tokens_and_cost: {
      implementation: 'UNKNOWN',
      review_and_fixes: 'UNKNOWN',
      complete_run: 'UNKNOWN',
    },
  };
}

export { parseNodeEventStream };

if (process.argv[1] && path.resolve(process.argv[1]) === __filename) {
  const runDirFlagIdx = process.argv.indexOf('--run-dir');
  if (runDirFlagIdx !== -1) {
    const runDirArg = process.argv[runDirFlagIdx + 1];
    if (!runDirArg) {
      console.error('USAGE: grade.mjs --run-dir <path>');
      process.exit(1);
    }
    console.log(JSON.stringify(summarizeRunDir(runDirArg), null, 2));
    process.exit(0);
  }

  const manifest = JSON.parse(fs.readFileSync(MANIFEST_PATH, 'utf8'));
  const errors = validateManifest(manifest);
  if (errors.length > 0) {
    console.error('PAIRED_PILOT_INVALID:', errors.join('; '));
    process.exit(1);
  }

  const report = runDeterministicPairedChecks(manifest);
  const failedDeterministic = report.deterministic_checks.filter(
    (c) => c.kind !== 'environment_gap' && c.valid !== true,
  );
  console.log(JSON.stringify(report, null, 2));
  if (failedDeterministic.length > 0) {
    process.exit(1);
  }
}
