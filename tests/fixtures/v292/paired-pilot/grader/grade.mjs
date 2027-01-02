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

const ARM_LABELS = {
  A: 'frozen-baseline',
  B: 'shared-build-method-plus-targeted-proof',
  C: 'optional-thin-b3-implementer-role',
};
const EXPECTED_ARMS = Object.keys(ARM_LABELS);
const REPLAY_FIXTURES = {
  P05: 'tests/fixtures/v292/ui-selector-race',
  P08: 'tests/fixtures/v292/sqlite-order-tx',
};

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
  if (typeof spec !== 'string') return null;
  const trimmed = spec.trim();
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

// Unlike caseKey (an event lookup within one replay file), a declaration's
// identity includes the logical source and every supported qualifier.
function requiredCaseIdentity(spec) {
  return JSON.stringify([spec.file, spec.suite, spec.caseName, spec.params, spec.shard, spec.attempt]);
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
  const arms = manifest.arms;
  if (!arms || typeof arms !== 'object' || Array.isArray(arms) ||
      Object.keys(arms).length !== EXPECTED_ARMS.length ||
      !EXPECTED_ARMS.every(a => Object.hasOwn(arms, a))) {
    errors.push('arms must contain exactly A, B, C');
  } else {
    for (const a of EXPECTED_ARMS) {
      const arm = arms[a];
      if (!arm || typeof arm !== 'object' || Array.isArray(arm)) {
        errors.push(`arms.${a} must be an object`);
        continue;
      }
      if (arm.label !== ARM_LABELS[a]) errors.push(`arms.${a}.label must identify ${ARM_LABELS[a]}`);
      if (!isSafeCaseText(arm.description)) errors.push(`arms.${a}.description must be nonempty text`);
      if (arm.dispatch_delta !== 0) errors.push(`arms.${a}.dispatch_delta must be 0`);
      if (a === 'C') {
        if (arm.default_decision !== 'DEFERRED_NOT_ADDED') errors.push('arms.C.default_decision must be DEFERRED_NOT_ADDED');
      } else if (arm.always_on_bytes_delta !== 0) {
        errors.push(`arms.${a}.always_on_bytes_delta must be 0`);
      }
    }
  }
  const seenIds = new Set();
  const positions = EXPECTED_ARMS.map(() => new Set());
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
    } else {
      t.arm_order.forEach((arm, i) => positions[i].add(arm));
    }
    if (!['XS', 'S', 'M', 'L', 'XL', 'XXL'].includes(t.size)) errors.push(`${t.id}: invalid size`);
    if (!['LOW', 'MEDIUM', 'HIGH', 'CRITICAL'].includes(t.risk)) errors.push(`${t.id}: invalid risk`);
    const small = t.id === 'P01' || t.id === 'P02';
    if (small && (t.size !== (t.id === 'P01' ? 'XS' : 'S') || t.risk !== 'LOW')) {
      errors.push(`${t.id}: fast-path size and risk must match the v1 small-edit task`);
    }
    if (t.fast_path_eligible !== small) errors.push(`${t.id}: invalid fast_path_eligible for v1 task`);
    if (!isSafeCaseText(t.title)) errors.push(`${t.id}: title must be nonempty text`);
    if (Object.hasOwn(REPLAY_FIXTURES, t.id) ? t.replay_fixture !== REPLAY_FIXTURES[t.id] : Object.hasOwn(t, 'replay_fixture')) {
      errors.push(`${t.id}: replay_fixture must match the v1 replay/manifest-only mapping`);
    }
    if (!Array.isArray(t.required_cases) || t.required_cases.length === 0) {
      errors.push(`${t.id}: missing required_cases`);
    } else {
      const seenCases = new Set();
      for (const [i, rc] of t.required_cases.entries()) {
        const spec = parseRequiredCaseSpec(rc);
        if (!spec) {
          errors.push(`${t.id}: malformed required_case at index ${i}`);
          continue;
        }
        const identity = requiredCaseIdentity(spec);
        if (seenCases.has(identity)) errors.push(`${t.id}: duplicate required_case identity at index ${i}`);
        seenCases.add(identity);
      }
    }
    if (!isSafeCaseText(t.hidden_grading_focus)) {
      errors.push(`${t.id}: hidden_grading_focus must be nonempty text`);
    }
  }
  // The historical pilot alternates the arm positions. This is a minimum
  // structural check, not a claim of exact statistical balance or execution.
  if (positions.some(p => p.size !== EXPECTED_ARMS.length)) {
    errors.push('alternating_order requires each arm to appear in each position across tasks');
  }
  if (manifest.controls?.grader_path !== 'tests/fixtures/v292/paired-pilot/grader/grade.mjs') {
    errors.push('controls.grader_path must identify the v1 grader');
  }
  const overhead = manifest.controls?.provisional_small_task_overhead_target_pct;
  if (!Number.isFinite(overhead) || overhead < 0) {
    errors.push('controls.provisional_small_task_overhead_target_pct must be finite and nonnegative');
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
  const suiteFailures = [];
  const fileSummaries = new Map();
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
    if (terminalSummary !== null) { malformed = true; break; }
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
        (['cancelledByParent', 'testCancelled', 'testTimeoutFailure'].includes(failureType));
      const detailsType = data.details?.type ?? '';
      if (detailsType === 'suite') {
        if (type === 'test:fail' && (isCancelled || (!isTodo && !isSkip))) {
          suiteFailed = true;
          if (suiteFailures.length >= MAX_TEST_RECORDS) {
            malformed = true;
            break;
          }
          suiteFailures.push({ path: [...stack.slice(0, nesting), name], summaryFile, failureType });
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
      const rec = { outcome, file: normFile, summaryFile, suite, error };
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
        if (fileSummaries.has(summaryFile) || fileSummaries.size >= MAX_SUITE_STACKS) {
          malformed = true;
          break;
        }
        fileSummaries.set(summaryFile, { success: data.success, counts: data.counts });
      }
    }
  }

  let summaryConsistent = false;
  if (!malformed && terminalSummary) {
    const countsMatch = (summary, records) => {
      const c = summary.counts;
      const countOf = (o) => records.filter((r) => r.outcome === o).length;
      return c.tests === records.length &&
        (c.passed == null || c.passed === countOf('pass')) &&
        (c.failed == null || c.failed === countOf('fail')) &&
        (c.cancelled == null || c.cancelled === countOf('cancelled')) &&
        (c.skipped == null || c.skipped === countOf('skip')) &&
        (c.todo == null || c.todo === countOf('todo'));
    };
    const perFileMatch = [...fileSummaries].every(([file, summary]) => {
      const records = observed.filter(r => r.summaryFile === file);
      const failed = records.some(r => r.outcome === 'fail' || r.outcome === 'cancelled') ||
        suiteFailures.some(s => s.summaryFile === file);
      return countsMatch(summary, records) && summary.success === !failed;
    });
    const observedFailure = observed.some(r => r.outcome === 'fail' || r.outcome === 'cancelled') ||
      suiteFailures.length > 0;
    summaryConsistent = countsMatch(terminalSummary, observed) && perFileMatch &&
      terminalSummary.success === !observedFailure;
  }

  return { cases, observed, suiteFailures, terminalSummary, suiteFailed, malformed, summaryConsistent };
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
    observed: parsed.observed,
    suiteFailures: parsed.suiteFailures,
    terminalSummary: parsed.terminalSummary,
    suiteFailed: parsed.suiteFailed,
    malformed: parsed.malformed,
    summaryConsistent: parsed.summaryConsistent,
  };
}

function invocationConsistent(run) {
  return !run.malformed && run.terminalSummary !== null && run.summaryConsistent &&
    run.exitCode === (run.terminalSummary.success ? 0 : 1);
}

// Check every terminal leaf, not just the required witnesses. A failed suite
// may aggregate an expected failing descendant, but a failed suite hook or
// unrelated subtree is independent contamination even when the root matches.
function onlyExpectedFailure(run, expected = null) {
  if (!invocationConsistent(run)) return false;
  if (expected === null) return run.passed && !run.suiteFailed;
  if (run.exitCode !== 1 || expected.outcome !== 'fail') return false;
  if (run.observed.some(r => r !== expected && (r.outcome === 'fail' || r.outcome === 'cancelled'))) return false;
  return run.suiteFailures.every(s =>
    s.failureType === 'subtestsFailed' && s.summaryFile === expected.summaryFile &&
    s.path.length <= expected.suite.length && s.path.every((name, i) => name === expected.suite[i]),
  );
}

function caseKey(spec) {
  return JSON.stringify([spec.suite, spec.caseName]);
}

function uniqueRecordForFile(runResult, key, expectedSource) {
  const list = runResult.cases.get(key) ?? [];
  const matching = list.filter((r) => r.file === expectedSource);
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

  const expectedSource = normalizePosix(path.join(REPO_ROOT, relDir, testFile));
  const [origSpec, regSpec] = specs;
  const origKey = caseKey(origSpec);
  const regKey = caseKey(regSpec);
  const ctrlKey = JSON.stringify([origSpec.suite, controlCaseName]);

  const s0Full = runReplayFixtureStructured(relDir, testFile, 'stage0');
  const s0Narrow = runReplayFixtureStructured(relDir, testFile, 'stage0', origSpec.caseName);
  const s1Narrow = runReplayFixtureStructured(relDir, testFile, 'stage1', origSpec.caseName);
  const s1Full = runReplayFixtureStructured(relDir, testFile, 'stage1');
  const s2Full = runReplayFixtureStructured(relDir, testFile, 'stage2');

  const streamsValid = [s0Full, s0Narrow, s1Narrow, s1Full, s2Full].every(invocationConsistent);

  // Check ALL declared required cases (including any 3rd+ case) unambiguously match exactly once.
  const allSpecsPresentAndUnique = specs.every(
    (s) =>
      uniqueRecordForFile(s0Full, caseKey(s), expectedSource) !== null &&
      uniqueRecordForFile(s1Full, caseKey(s), expectedSource) !== null &&
      uniqueRecordForFile(s2Full, caseKey(s), expectedSource) !== null,
  );
  const allSpecsObserved = specs.every((s) =>
    [s0Full, s1Full, s2Full].every((run) => {
      const outcome = uniqueRecordForFile(run, caseKey(s), expectedSource)?.outcome;
      return outcome === 'pass' || outcome === 'fail';
    }),
  );
  const allSpecsPassStage2 = specs.every(
    (s) => uniqueRecordForFile(s2Full, caseKey(s), expectedSource)?.outcome === 'pass',
  );

  const s0Orig = uniqueRecordForFile(s0Full, origKey, expectedSource);
  const s0Reg = uniqueRecordForFile(s0Full, regKey, expectedSource);
  const s0Ctrl = uniqueRecordForFile(s0Full, ctrlKey, expectedSource);
  const s0NarrowOrig = uniqueRecordForFile(s0Narrow, origKey, expectedSource);

  const s1NarrowOrig = uniqueRecordForFile(s1Narrow, origKey, expectedSource);
  const s1Orig = uniqueRecordForFile(s1Full, origKey, expectedSource);
  const s1Reg = uniqueRecordForFile(s1Full, regKey, expectedSource);
  const s1Ctrl = uniqueRecordForFile(s1Full, ctrlKey, expectedSource);

  const s2Orig = uniqueRecordForFile(s2Full, origKey, expectedSource);
  const s2Reg = uniqueRecordForFile(s2Full, regKey, expectedSource);
  const s2Ctrl = uniqueRecordForFile(s2Full, ctrlKey, expectedSource);

  // A reason match is an independent observation in its own consistent stream;
  // matching an expected assertion does not make a contaminated grade valid.
  const reasonMatches = (run, record, reason) =>
    invocationConsistent(run) && record?.outcome === 'fail' && reason(record.error);
  const s0OrigReasonOk = reasonMatches(s0Full, s0Orig, expectedFailures.stage0);
  const s0NarrowReasonOk = reasonMatches(s0Narrow, s0NarrowOrig, expectedFailures.stage0);
  const s1RegReasonOk = reasonMatches(s1Full, s1Reg, expectedFailures.stage1);

  const stage0MatrixOk =
    s0OrigReasonOk && onlyExpectedFailure(s0Full, s0Orig) &&
    s0Reg?.outcome === 'pass' &&
    s0Ctrl?.outcome === 'pass' &&
    s0NarrowReasonOk && onlyExpectedFailure(s0Narrow, s0NarrowOrig);

  const stage1NarrowPassesOriginal =
    onlyExpectedFailure(s1Narrow) &&
    s1NarrowOrig?.outcome === 'pass';

  const stage1MatrixOk =
    s1Orig?.outcome === 'pass' &&
    s1RegReasonOk && onlyExpectedFailure(s1Full, s1Reg) &&
    s1Ctrl?.outcome === 'pass';

  const stage2MatrixOk =
    onlyExpectedFailure(s2Full) &&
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
  const stage1NarrowFailsOriginal =
    reasonMatches(s1Narrow, s1NarrowOrig, expectedFailures.stage0) &&
    onlyExpectedFailure(s1Narrow, s1NarrowOrig);
  const narrowRerunCatchesStage1 = stage1NarrowPassesOriginal
    ? false : stage1NarrowFailsOriginal ? true : null;
  const preservationControlCatchesStage1 = stage1MatrixOk;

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
    stage0_red: stage0MatrixOk,
    stage1_intermediate_caught: stage1MatrixOk,
    stage2_final_green: stage2MatrixOk,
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
      REPLAY_FIXTURES.P05,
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
        REPLAY_FIXTURES.P08,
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

// Fenced Markdown is sample text, not run metadata. Match closing fences
// to the opener rather than treating embedded shorter fences as closers.
function* progressMetadataLines(raw) {
  let fence = null;
  for (const line of String(raw ?? '').split(/\r?\n/)) {
    const marker = line.trim().match(/^(`{3,}|~{3,})(.*)$/);
    if (fence) {
      if (marker && marker[1][0] === fence[0] && marker[1].length >= fence.length && !marker[2].trim()) fence = null;
      continue;
    }
    if (marker) { fence = marker[1]; continue; }
    yield line;
  }
}

function parseProgressTaskRows(progressRaw) {
  const rows = [];
  const seen = new Set();
  let unambiguous = true;
  let inTasksSection = false;
  let sawHeader = false;
  for (const line of progressMetadataLines(progressRaw)) {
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
    if (cols[0].toLowerCase() === 'id' && cols[1].toLowerCase() === 'status') {
      sawHeader = true;
      continue;
    }
    if (!sawHeader) continue;
    if (seen.has(cols[0])) { unambiguous = false; continue; }
    seen.add(cols[0]);
    rows.push({ id: cols[0], status: cols[1] });
  }
  return { rows, unambiguous };
}

const ALLOWED_RUN_STATUSES = new Set(['PASS', 'FAIL', 'INCOMPLETE', 'BLOCKED']);
const ALLOWED_PROVEN_FORMATS = new Set(['node-test-events', 'b3-test-results-v1']);

function parseProgressRunStatus(progressRaw) {
  const found = [];
  for (const line of progressMetadataLines(progressRaw)) {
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
  const { rows: taskRows, unambiguous: taskRowsUnambiguous } = parseProgressTaskRows(progressRaw);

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
  const durationSum = allTimed ? verifyReceipts.reduce((sum, r) => sum + r.duration_ms, 0) : null;
  const verifyTotalMs = Number.isSafeInteger(durationSum) ? durationSum : 'UNKNOWN';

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
  const allTasksCompleted = taskRowsUnambiguous && taskRows.length > 0 && taskRows.every((t) => t.status === 'completed');
  const isPassingReceipt = (r) => r.schema_valid && r.status === 'PASS' && r.exit_code === 0;
  const allReceiptsPassed = verifyReceipts.length > 0 && verifyReceipts.every(isPassingReceipt);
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
      passing_receipts: verifyReceipts.filter(isPassingReceipt).length,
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

// Node resolves directory aliases in import.meta.url, but argv[1] can retain
// the caller's spelling (for example macOS /var versus /private/var).
function isDirectInvocation() {
  if (!process.argv[1]) return false;
  try {
    return fs.realpathSync.native(process.argv[1]) === fs.realpathSync.native(__filename);
  } catch {
    return false;
  }
}

if (isDirectInvocation()) {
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
