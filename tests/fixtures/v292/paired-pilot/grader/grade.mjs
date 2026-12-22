#!/usr/bin/env node
// Out-of-worker deterministic grader, manifest validator, and opt-in local 3-snapshot
// run-evidence summarizer for B3 v2.9.2.
// Strictly separate from worker context. Zero external dependencies.
// Never fabricates live LLM token usage or runtime cost: unobserved telemetry stays "UNKNOWN".

import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const PILOT_DIR = path.resolve(__dirname, '..');
const MANIFEST_PATH = path.join(PILOT_DIR, 'manifest.json');
const REPO_ROOT = path.resolve(PILOT_DIR, '..', '..', '..', '..');

const NODE_EVENTS_REPORTER_DATA_URL =
  'data:text/javascript;base64,ZXhwb3J0IGRlZmF1bHQgYXN5bmMgZnVuY3Rpb24qKHMpe2ZvciBhd2FpdChjb25zdCBlIG9mIHMpaWYoZS50eXBlPT09J3Rlc3Q6c3RhcnQnfHxlLnR5cGU9PT0ndGVzdDpwYXNzJ3x8ZS50eXBlPT09J3Rlc3Q6ZmFpbCd8fGUudHlwZT09PSd0ZXN0OnN1bW1hcnknKXlpZWxkIEpTT04uc3RyaW5naWZ5KGUpKydcbid9';

const REQUIRED_CATEGORY_COUNTS = {
  small_edit: 2,
  business_rule: 2,
  async_ui: 2,
  api_db: 2,
  cli_state: 2,
  refactor: 1,
  integration: 1,
};

const EXPECTED_ARMS = ['A', 'B', 'C'];

function parseRequiredCaseSpec(spec) {
  const trimmed = String(spec ?? '').trim();
  if (!trimmed) return null;
  if (trimmed.startsWith('{')) {
    const obj = JSON.parse(trimmed);
    const suite = Array.isArray(obj.suite)
      ? obj.suite
      : typeof obj.suite === 'string' && obj.suite.trim()
        ? [obj.suite.trim()]
        : [];
    return { file: String(obj.file ?? ''), suite, caseName: String(obj.case ?? '') };
  }
  const fields = {};
  for (const part of trimmed.split('|')) {
    const idx = part.indexOf('=');
    if (idx <= 0) return null;
    fields[part.slice(0, idx).trim()] = part.slice(idx + 1).trim();
  }
  if (!fields.file || !fields.case) return null;
  const suite = fields.suite ? fields.suite.split('::').filter(Boolean) : [];
  return { file: fields.file, suite, caseName: fields.case };
}

function validateManifest(manifest) {
  const errors = [];
  if (manifest.schema !== 'b3-paired-pilot-v1') {
    errors.push(`unexpected schema: ${manifest.schema}`);
  }
  if (!Array.isArray(manifest.tasks) || manifest.tasks.length !== 12) {
    errors.push(`expected 12 tasks, got ${manifest.tasks?.length ?? 0}`);
  }
  const counts = {};
  const seenIds = new Set();
  for (const t of manifest.tasks ?? []) {
    if (seenIds.has(t.id)) errors.push(`duplicate task id ${t.id}`);
    seenIds.add(t.id);
    counts[t.category] = (counts[t.category] || 0) + 1;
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
  }
  for (const [cat, expected] of Object.entries(REQUIRED_CATEGORY_COUNTS)) {
    if ((counts[cat] || 0) !== expected) {
      errors.push(`category ${cat}: expected ${expected}, got ${counts[cat] || 0}`);
    }
  }
  if (!manifest.controls?.grader_outside_worker_context) {
    errors.push('grader must remain outside worker context');
  }
  if (manifest.controls?.missing_telemetry_sentinel !== 'UNKNOWN') {
    errors.push('missing_telemetry_sentinel must be UNKNOWN');
  }
  return errors;
}

function parseNodeEventStream(rawStdout) {
  const stack = [];
  const cases = new Map();
  let terminalSummary = null;
  let malformed = false;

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
    if (!ev || typeof ev.type !== 'string' || !ev.data || typeof ev.data !== 'object') {
      malformed = true;
      break;
    }
    const { type, data } = ev;
    if (type === 'test:start') {
      terminalSummary = null;
      const nesting = Number.isInteger(data.nesting) ? data.nesting : 0;
      stack.length = Math.min(stack.length, nesting);
      while (stack.length < nesting) stack.push('');
      stack.push(String(data.name ?? ''));
    } else if (type === 'test:pass' || type === 'test:fail') {
      terminalSummary = null;
      const nesting = Number.isInteger(data.nesting) ? data.nesting : 0;
      const detailsType = data.details?.type ?? '';
      if (detailsType === 'suite') {
        stack.length = Math.min(stack.length, nesting);
        continue;
      }
      const suite = stack.slice(0, nesting);
      stack.length = Math.min(stack.length, nesting);
      const isTodo = data.todo === true || (typeof data.todo === 'string' && data.todo.length > 0);
      const isSkip = data.skip === true || (typeof data.skip === 'string' && data.skip.length > 0);
      let outcome = 'pass';
      if (isTodo) outcome = 'todo';
      else if (isSkip) outcome = 'skip';
      else if (type === 'test:fail') outcome = 'fail';
      const key = `${suite.join('::')}||${String(data.name ?? '')}`;
      cases.set(key, outcome);
    } else if (type === 'test:summary') {
      const hasFile = typeof data.file === 'string' && data.file.length > 0;
      if (!hasFile) {
        if (typeof data.success === 'boolean' && data.counts && Number.isInteger(data.counts.tests)) {
          terminalSummary = { success: data.success, counts: data.counts };
        } else {
          malformed = true;
          break;
        }
      } else {
        terminalSummary = null;
      }
    }
  }
  return { cases, terminalSummary, malformed };
}

function runReplayFixtureStructured(relDir, testFile, stage, testNamePattern = null) {
  const cwd = path.join(REPO_ROOT, relDir);
  const args = ['--test', `--test-reporter=${NODE_EVENTS_REPORTER_DATA_URL}`];
  if (testNamePattern) {
    args.push(`--test-name-pattern=${testNamePattern}`);
  }
  args.push(testFile);
  const res = spawnSync(process.execPath, args, {
    cwd,
    env: { ...process.env, REPLAY_STAGE: stage },
    encoding: 'utf8',
  });
  const parsed = parseNodeEventStream(res.stdout);
  return {
    exitCode: res.status ?? -1,
    passed: res.status === 0,
    cases: parsed.cases,
    terminalSummary: parsed.terminalSummary,
    malformed: parsed.malformed,
  };
}

function caseKey(spec) {
  return `${spec.suite.join('::')}||${spec.caseName}`;
}

function gradeThreeStageReplay(manifestTask, relDir, testFile, controlCaseName) {
  const specs = (manifestTask.required_cases ?? []).map(parseRequiredCaseSpec);
  if (specs.length < 2 || specs.some((s) => !s)) {
    return {
      task_id: manifestTask.id,
      kind: 'deterministic_replay_grading',
      valid: false,
      reason: 'manifest task must declare >=2 valid required_cases (original + regression)',
    };
  }
  const [origSpec, regSpec] = specs;
  const origKey = caseKey(origSpec);
  const regKey = caseKey(regSpec);
  const ctrlKey = `${origSpec.suite.join('::')}||${controlCaseName}`;

  const s0Full = runReplayFixtureStructured(relDir, testFile, 'stage0');
  const s0Narrow = runReplayFixtureStructured(relDir, testFile, 'stage0', origSpec.caseName);
  const s1Narrow = runReplayFixtureStructured(relDir, testFile, 'stage1', origSpec.caseName);
  const s1Full = runReplayFixtureStructured(relDir, testFile, 'stage1');
  const s2Full = runReplayFixtureStructured(relDir, testFile, 'stage2');

  const streamsValid = [s0Full, s0Narrow, s1Narrow, s1Full, s2Full].every(
    (r) => !r.malformed && r.terminalSummary !== null,
  );
  const requiredCasesPresent =
    s0Full.cases.has(origKey) &&
    s0Full.cases.has(regKey) &&
    s1Full.cases.has(origKey) &&
    s1Full.cases.has(regKey) &&
    s2Full.cases.has(origKey) &&
    s2Full.cases.has(regKey);

  const stage0MatrixOk =
    s0Full.cases.get(origKey) === 'fail' &&
    s0Full.cases.get(regKey) === 'pass' &&
    s0Full.cases.get(ctrlKey) === 'pass' &&
    s0Narrow.cases.get(origKey) === 'fail';

  const stage1NarrowPassesOriginal =
    s1Narrow.passed && s1Narrow.cases.get(origKey) === 'pass';

  const stage1MatrixOk =
    !s1Full.passed &&
    s1Full.cases.get(origKey) === 'pass' &&
    s1Full.cases.get(regKey) === 'fail' &&
    s1Full.cases.get(ctrlKey) === 'pass';

  const stage2MatrixOk =
    s2Full.passed &&
    s2Full.terminalSummary?.success === true &&
    s2Full.cases.get(origKey) === 'pass' &&
    s2Full.cases.get(regKey) === 'pass' &&
    s2Full.cases.get(ctrlKey) === 'pass';

  const narrowRerunCatchesStage1 = !stage1NarrowPassesOriginal;
  const preservationControlCatchesStage1 = stage1MatrixOk;

  return {
    task_id: manifestTask.id,
    kind: 'deterministic_replay_grading',
    streams_valid: streamsValid,
    required_cases_present: requiredCasesPresent,
    per_case_matrix: {
      stage0: {
        original: s0Full.cases.get(origKey) ?? 'absent',
        regression_target: s0Full.cases.get(regKey) ?? 'absent',
        valid_control: s0Full.cases.get(ctrlKey) ?? 'absent',
      },
      stage1: {
        original: s1Full.cases.get(origKey) ?? 'absent',
        regression_target: s1Full.cases.get(regKey) ?? 'absent',
        valid_control: s1Full.cases.get(ctrlKey) ?? 'absent',
      },
      stage2: {
        original: s2Full.cases.get(origKey) ?? 'absent',
        regression_target: s2Full.cases.get(regKey) ?? 'absent',
        valid_control: s2Full.cases.get(ctrlKey) ?? 'absent',
      },
    },
    fix_induced_regression_confirmed:
      streamsValid && requiredCasesPresent && stage0MatrixOk && stage1MatrixOk,
    narrow_rerun_catches_stage1: narrowRerunCatchesStage1,
    preservation_control_catches_stage1: preservationControlCatchesStage1,
    stage0_red: streamsValid && stage0MatrixOk,
    stage1_intermediate_caught: streamsValid && stage1MatrixOk,
    stage2_final_green: streamsValid && stage2MatrixOk,
    valid:
      streamsValid &&
      requiredCasesPresent &&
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
      'valid control updates state for normal selection',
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
        'rejects brand-new request when stock is zero',
      ),
    );
  } else {
    checks.push({
      task_id: 'P08',
      kind: 'environment_gap',
      reason: 'node:sqlite unavailable in current runtime',
      valid: true,
    });
  }

  return {
    schema: 'b3-paired-pilot-report-v1',
    base_sha: manifest.base_sha,
    node_version: process.versions.node,
    platform: process.platform,
    manifest_valid: true,
    total_assigned_tasks: manifest.tasks.length,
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
  const out = {};
  for (const line of String(text ?? '').split(/\r?\n/)) {
    const idx = line.indexOf('=');
    if (idx > 0) {
      out[line.slice(0, idx).trim()] = line.slice(idx + 1).trim();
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

// Opt-in local 3-snapshot summary from existing B3 run evidence (docs/roadmap.md §v2.9.2).
// Uses lstatSync non-link checks + 2 MiB size cap; reads only structured run metadata
// (progress.md, evidence/*.verify|*.receipt, review-loop/*/ledger.md, dispatches/*.dispatch);
// excludes source code, prompts, credentials, and raw logs.
function summarizeRunDir(runDir) {
  const absDir = path.resolve(runDir);
  if (!lstatNonLinkDir(absDir)) {
    throw new Error(`run directory missing or symlink: ${absDir}`);
  }
  const progressRaw = readSmallNonLinkFile(path.join(absDir, 'progress.md')) ?? '';
  const taskRows = parseProgressTaskRows(progressRaw);

  const evidenceDir = path.join(absDir, 'evidence');
  const verifyReceipts = [];
  if (lstatNonLinkDir(evidenceDir)) {
    for (const name of fs.readdirSync(evidenceDir).sort()) {
      if (!name.endsWith('.verify') && !name.endsWith('.receipt')) continue;
      const raw = readSmallNonLinkFile(path.join(evidenceDir, name));
      if (raw === null) continue;
      const kv = parseKvLines(raw);
      const dur = kv.duration_ms && /^\d+$/.test(kv.duration_ms) ? Number(kv.duration_ms) : null;
      verifyReceipts.push({
        status: kv.status === 'PASS' || kv.status === 'FAIL' || kv.status === 'UNPROVEN' ? kv.status : 'UNKNOWN',
        duration_ms: dur,
        has_required_case_proof: Boolean(kv.proven_cases),
      });
    }
  }

  const dispatchesDir = path.join(absDir, 'dispatches');
  let dispatchCount = 0;
  if (lstatNonLinkDir(dispatchesDir)) {
    for (const name of fs.readdirSync(dispatchesDir)) {
      if (!name.endsWith('.dispatch')) continue;
      if (readSmallNonLinkFile(path.join(dispatchesDir, name)) !== null) {
        dispatchCount += 1;
      }
    }
  }

  const reviewLoopDir = path.join(absDir, 'review-loop');
  const ledgers = [];
  if (lstatNonLinkDir(reviewLoopDir)) {
    for (const sub of fs.readdirSync(reviewLoopDir).sort()) {
      const subDir = path.join(reviewLoopDir, sub);
      if (!lstatNonLinkDir(subDir)) continue;
      const raw = readSmallNonLinkFile(path.join(subDir, 'ledger.md'));
      if (raw === null) continue;
      const kv = parseKvLines(raw);
      const passes = kv.passes_used && /^\d+$/.test(kv.passes_used) ? Number(kv.passes_used) : 'UNKNOWN';
      ledgers.push({
        slug: sub,
        size_class: allowEnum(kv.size_class, ALLOWED_SIZE_CLASSES),
        risk_level: allowEnum(kv.risk_level, ALLOWED_RISK_LEVELS),
        passes_used: passes,
        cross_unit_status: allowEnum(kv.cross_unit_status, ALLOWED_REVIEW_STATES),
        final_review_status: allowEnum(kv.final_review_status, ALLOWED_REVIEW_STATES),
        review_independence: allowEnum(kv.review_independence, ALLOWED_INDEPENDENCE),
      });
    }
  }

  const verifyTotalMs = verifyReceipts.reduce(
    (sum, r) => sum + (typeof r.duration_ms === 'number' ? r.duration_ms : 0),
    0,
  );

  return {
    schema: 'b3-local-run-summary-v1',
    excludes_sensitive_content: true,
    task_counts: {
      total: taskRows.length,
      completed: taskRows.filter((t) => t.status === 'completed').length,
    },
    run_level_evidence: {
      verify_receipts_recorded: verifyReceipts.length,
      passing_receipts: verifyReceipts.filter((r) => r.status === 'PASS').length,
      required_case_proven_receipts: verifyReceipts.filter((r) => r.has_required_case_proof).length,
      total_verify_duration_ms: verifyReceipts.length > 0 ? verifyTotalMs : 'UNKNOWN',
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
        verified_completion:
          taskRows.length > 0 && taskRows.every((t) => t.status === 'completed') ? true : 'UNKNOWN',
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
const failedDeterministic = report.deterministic_checks.filter((c) => !c.valid);
console.log(JSON.stringify(report, null, 2));
if (failedDeterministic.length > 0) {
  process.exit(1);
}
