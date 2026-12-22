#!/usr/bin/env node
// Out-of-worker deterministic grader and paired-pilot schema evaluator for B3 v2.9.2.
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

const REQUIRED_CATEGORY_COUNTS = {
  small_edit: 2,
  business_rule: 2,
  async_ui: 2,
  api_db: 2,
  cli_state: 2,
  refactor: 1,
  integration: 1,
};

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
    if (!Array.isArray(t.arm_order) || t.arm_order.length !== 3) {
      errors.push(`${t.id}: missing 3-arm alternating order`);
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

function runReplayFixtureCheck(relDir, testFile, stage, testNamePattern = null) {
  const cwd = path.join(REPO_ROOT, relDir);
  const args = ['--test'];
  if (testNamePattern) {
    args.push(`--test-name-pattern=${testNamePattern}`);
  }
  args.push(testFile);
  const res = spawnSync(process.execPath, args, {
    cwd,
    env: { ...process.env, REPLAY_STAGE: stage },
    encoding: 'utf8',
  });
  return {
    exitCode: res.status ?? -1,
    passed: res.status === 0,
  };
}

function runDeterministicPairedChecks(manifest) {
  const checks = [];

  // 1. P05 Async UI 3-stage deterministic grading (out of worker context)
  const uiNarrowPattern = 'ignores late error';
  const ui0Narrow = runReplayFixtureCheck('tests/fixtures/v292/ui-selector-race', 'selector.test.mjs', 'stage0', uiNarrowPattern);
  const ui1Narrow = runReplayFixtureCheck('tests/fixtures/v292/ui-selector-race', 'selector.test.mjs', 'stage1', uiNarrowPattern);
  const ui1Full = runReplayFixtureCheck('tests/fixtures/v292/ui-selector-race', 'selector.test.mjs', 'stage1');
  const ui2Full = runReplayFixtureCheck('tests/fixtures/v292/ui-selector-race', 'selector.test.mjs', 'stage2');
  checks.push({
    task_id: 'P05',
    kind: 'deterministic_replay_grading',
    arm_A_narrow_rerun_catches_stage1: !ui1Narrow.passed,
    arm_B_preservation_control_catches_stage1: !ui1Full.passed,
    stage0_red: !ui0Narrow.passed,
    stage1_intermediate_caught: !ui1Full.passed,
    stage2_final_green: ui2Full.passed,
  });

  // 2. P08 SQLite 3-stage deterministic grading (if node:sqlite supported)
  let sqliteSupported = false;
  const sqliteProbe = spawnSync(
    process.execPath,
    ['-e', "import('node:sqlite').then(()=>process.exit(0)).catch(()=>process.exit(1))"],
    { encoding: 'utf8' },
  );
  sqliteSupported = sqliteProbe.status === 0;
  if (sqliteSupported) {
    const dbNarrowPattern = 'rolls back stock decrement';
    const db0Narrow = runReplayFixtureCheck('tests/fixtures/v292/sqlite-order-tx', 'inventory.test.mjs', 'stage0', dbNarrowPattern);
    const db1Narrow = runReplayFixtureCheck('tests/fixtures/v292/sqlite-order-tx', 'inventory.test.mjs', 'stage1', dbNarrowPattern);
    const db1Full = runReplayFixtureCheck('tests/fixtures/v292/sqlite-order-tx', 'inventory.test.mjs', 'stage1');
    const db2Full = runReplayFixtureCheck('tests/fixtures/v292/sqlite-order-tx', 'inventory.test.mjs', 'stage2');
    checks.push({
      task_id: 'P08',
      kind: 'deterministic_replay_grading',
      arm_A_narrow_rerun_catches_stage1: !db1Narrow.passed,
      arm_B_preservation_control_catches_stage1: !db1Full.passed,
      stage0_red: !db0Narrow.passed,
      stage1_intermediate_caught: !db1Full.passed,
      stage2_final_green: db2Full.passed,
    });
  } else {
    checks.push({
      task_id: 'P08',
      kind: 'environment_gap',
      reason: 'node:sqlite unavailable in current runtime',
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
          rationale: 'Retain optional thin b3-implementer role only with measured live incremental benefit over B in correctness, ownership, or total cost.',
        },
      },
    },
  };
}

const manifest = JSON.parse(fs.readFileSync(MANIFEST_PATH, 'utf8'));
const errors = validateManifest(manifest);
if (errors.length > 0) {
  console.error('PAIRED_PILOT_INVALID:', errors.join('; '));
  process.exit(1);
}

const report = runDeterministicPairedChecks(manifest);
const failedDeterministic = report.deterministic_checks.filter(
  (c) =>
    c.kind === 'deterministic_replay_grading' &&
    !(
      c.stage0_red &&
      !c.arm_A_narrow_rerun_catches_stage1 &&
      c.arm_B_preservation_control_catches_stage1 &&
      c.stage1_intermediate_caught &&
      c.stage2_final_green
    ),
);
console.log(JSON.stringify(report, null, 2));
if (failedDeterministic.length > 0) {
  process.exit(1);
}
