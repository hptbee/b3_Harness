use crate::error::{fail, B3Error};
use crate::guard::wave::MAX_CONCURRENCY_LIMIT;
pub use crate::pr::{PrGithubAction, PrGithubFlags};

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum Command {
    Version,
    Help,
    ContextMeasure {
        repo_root: String,
        strict: bool,
    },
    ContextResolve {
        repo_root: String,
        paths: String,
        read_only_paths: String,
        host: String,
        format: String,
    },
    Config(ConfigCommand),
    Guard(GuardSubcommand),
    Pr(PrSubcommand),
    Sync {
        repo_root: String,
        host_name: String,
        dry_run: bool,
        verify_only: bool,
        force: bool,
    },
    Install(InstallSubcommand),
    Hook(HookSubcommand),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookSubcommand {
    Run {
        host: String,
        event: String,
        repo_root: String,
        mode: String,
        payload: Option<String>,
        git_args: Vec<String>,
    },
    Install {
        host: String,
        scope: String,
        repo_root: String,
        user_home: String,
        b3_bin: String,
        dry_run: bool,
        force: bool,
    },
    Uninstall {
        host: String,
        scope: String,
        repo_root: String,
        user_home: String,
        dry_run: bool,
    },
    Verify {
        host: String,
        scope: String,
        repo_root: String,
        user_home: String,
    },
    Status {
        repo_root: String,
        user_home: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigCommand {
    pub action: String,
    pub repo_root: Option<String>,
    pub user_home: Option<String>,
    pub scope: Option<String>,
    pub key: Option<String>,
    pub value: Option<String>,
    pub sources: bool,
    pub json: bool,
    pub dry_run: bool,
    pub force: bool,
    pub overrides: Vec<(String, String)>,
    pub route_role: Option<String>,
    pub route_complexity: Option<String>,
    pub route_risk: Option<String>,
    pub route_host: Option<String>,
    pub route_escalations: u8,
    pub route_trigger: Option<String>,
    pub route_available: Option<String>,
    pub route_confirmed: Option<String>,
    pub route_confirmed_effort: Option<String>,
    pub route_inherit: bool,
    pub route_run_id: Option<String>,
    pub route_namespace: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallSubcommand {
    Product {
        product_root: String,
        b3_home: String,
        host_name: String,
        dry_run: bool,
        force: bool,
    },
    Cursor {
        action: String,
        cursor_home: String,
        b3_home: String,
        user_home: String,
        dry_run: bool,
        force: bool,
    },
    Antigravity {
        action: String,
        plugin_root: String,
        b3_home: String,
        user_home: String,
        dry_run: bool,
        force: bool,
    },
    Global {
        action: String,
        host_name: String,
        b3_home: String,
        cursor_home: String,
        plugin_root: String,
        user_home: String,
        dry_run: bool,
        force: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PrSubcommand {
    Verify {
        mode: String,
        repo_root: String,
        has_repo_root: bool,
        repo: String,
        pr_number: String,
        gh_bin: String,
        bash_bin: String,
    },
    Github {
        subcommand: PrGithubAction,
        flags: PrGithubFlags,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RunCheckArgs {
    pub repo_root: String,
    pub namespace: String,
    pub run_id: String,
    pub baseline_plan: String,
    pub baseline_evidence_index: String,
    pub changed_tasks: String,
    pub changed_reqs: String,
    pub changed_contracts: String,
    pub changed_sources: String,
    pub changed_claims: String,
    pub changed_paths: String,
    pub host_workers: String,
    pub accept_result: String,
    pub packet: String,
    pub include_worktrees: bool,
    pub include_logs: bool,
    pub resume_packet: bool,
    pub ignore_dirty_paths: String,
    pub format: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RunDispatchArgs {
    pub repo_root: String,
    pub namespace: String,
    pub run_id: String,
    pub action: String,
    pub task_id: String,
    pub agent_id: String,
    pub plan_version: String,
    pub fingerprint: String,
    pub mode: String,
    pub worker_root: String,
    pub base_sha: String,
    pub write_paths: String,
    pub read_paths: String,
    pub stage: String,
    pub host_confirmed: bool,
    pub outcome: String,
    pub attempt_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardSubcommand {
    Fingerprint {
        depends_on: String,
        scope: String,
        criteria: Vec<String>,
        reqs: Vec<String>,
        interfaces: Vec<String>,
        consumed_outputs: Vec<String>,
        watched_paths: Vec<String>,
        claims: Vec<String>,
        sources: Vec<String>,
        evidence_conditions: Vec<String>,
        verification: Vec<String>,
        required_cases: Vec<String>,
    },
    CheckFreshness {
        repo_root: String,
        approach_at_sha: String,
        task_base_sha: String,
        watched_paths: String,
        owned_files: String,
        ignore_dirty_paths: String,
    },
    Snapshot {
        repo_root: String,
    },
    NewRun {
        repo_root: String,
        slug: String,
        timestamp: String,
        namespace: String,
    },
    WorktreeLifecycle {
        repo_root: String,
        namespace: String,
        action: String,
        run_id: String,
        token: String,
        head: String,
        branch: String,
        slug: String,
        reason: String,
    },
    VerifyClaimRecovery {
        repo_root: String,
        namespace: String,
        run_id: String,
        receipt_path: String,
        log_path: String,
        generation: String,
        preview: bool,
    },
    VerifyClaimStatus {
        repo_root: String,
        namespace: String,
        run_id: String,
        receipt_path: String,
        log_path: String,
    },
    StateBackup {
        repo_root: String,
        namespace: String,
        run_id: String,
        action: String,
        archive_dir: String,
        manifest_sha256: String,
        quarantine_dir: String,
        private_parent_confirmed: bool,
    },
    ResolveRun {
        repo_root: String,
        run_id: String,
        namespace: String,
        set_current: bool,
    },
    ListRuns {
        repo_root: String,
        namespace: String,
    },
    Prune {
        repo_root: String,
        keep: i32,
        namespace: String,
    },
    Precommit {
        repo_root: String,
        allowed_paths: String,
        require_verify_receipt: String,
        ignore_dirty_paths: String,
        expected_cmd: String,
        relevant_paths: String,
        required_cases: Vec<String>,
    },
    VerifyRun {
        repo_root: String,
        verify_cmd: String,
        receipt_path: String,
        task_id: String,
        scope: String,
        relevant_paths: String,
        ignore_dirty_paths: String,
        log_path: String,
        reuse_from: String,
        timeout_ms: Option<u64>,
        required_cases: Vec<String>,
        test_results_format: String,
        test_results_file: String,
        attempt_id: String,
        recoverable_prelaunch: bool,
    },
    VerifyCheck {
        repo_root: String,
        receipt_path: String,
        expected_cmd: String,
        relevant_paths: String,
        ignore_dirty_paths: String,
        target_commit_sha: String,
        has_target_commit_sha: bool,
        expected_scope: String,
        required_cases: Vec<String>,
        attempt_id: String,
    },
    CheckWorktree {
        repo_root: String,
        expected_root: String,
        expected_base_sha: String,
        peer_roots: String,
        require_isolated: bool,
        health: bool,
        namespace: String,
        run_id: String,
        format: String,
    },
    RunCheck(RunCheckArgs),
    RunDispatch(RunDispatchArgs),
    CheckWave {
        repo_root: String,
        wave_specs: String,
        wave_reads: String,
        expected_base_sha: String,
        max_concurrency: i32,
        partition: bool,
        protected_paths: String,
        check_dirty_scope: bool,
        ignore_dirty_paths: String,
        active_specs: String,
        active_reads: String,
        verified_dirty_paths: String,
    },
    PlanCheck {
        plan_path: String,
        evidence_index: String,
        baseline_plan: String,
        baseline_evidence_index: String,
        verified_outputs: String,
        active_tasks: String,
        completed_tasks: String,
        changed_tasks: String,
        changed_reqs: String,
        changed_contracts: String,
        changed_sources: String,
        changed_claims: String,
        changed_paths: String,
        mode: String,
        repo_root: String,
    },
    SymbolCheck {
        repo_root: String,
        base_sha: String,
        target_ref: String,
        ignore_dirty_paths: String,
    },
    DiffScope {
        repo_root: String,
        base_sha: String,
        prev_sha: String,
        target_ref: String,
        ignore_dirty_paths: String,
    },
    MechanicalCheck {
        repo_root: String,
        base_sha: String,
        target_ref: String,
        allowed_paths: String,
        ignore_dirty_paths: String,
        obsoletes: String,
        allow_mass_delete: bool,
        wave_specs: String,
        worker_changes: String,
        worker_roots: String,
        worker_bases: String,
        protected_paths: String,
        dirty_digests: String,
        has_dirty_digests: bool,
    },
    ReviewInventory {
        repo_root: String,
        base_sha: String,
        target_ref: String,
        ignore_dirty_paths: String,
        max_concurrency: i32,
    },
    ReviewInventoryFeasibility {
        repo_root: String,
        base_sha: String,
        target_ref: String,
        ignore_dirty_paths: String,
        max_concurrency: i32,
        max_passes: Option<i64>,
    },
    ReviewLedger {
        repo_root: String,
        action: String,
        ledger_path: String,
        base_sha: String,
        target_ref: String,
        ignore_dirty_paths: String,
        max_concurrency: i32,
        max_passes: Option<i64>,
        unit_id: String,
        status: String,
        findings: String,
        specialists: String,
        rationale: String,
        receipt_path: String,
        cross_unit_status: String,
        budget_status: String,
        review_independence: String,
        bugbot_status: String,
        bugbot_scope: String,
        bugbot_dispatch_id: String,
        behavioral_coverage: String,
        final_review_status: String,
        passes_used: Option<i64>,
        force: bool,
        idempotent: bool,
        proposal_sha256: String,
    },
    ContextCache {
        repo_root: String,
        action: String,
        cache_path: String,
        scope_id: String,
        anchor_paths: String,
        scope_paths: String,
        graph_index_sha: String,
        summary_ref: String,
        ignore_dirty_paths: String,
        reuse_from: Option<String>,
    },
    EvidenceCheck {
        repo_root: String,
        source_paths: String,
        manifest_path: String,
        write_manifest: bool,
    },
    MergePolicyCheck {
        repo_root: String,
        policy_path: String,
        pr_state: Option<String>,
        ci_status: Option<String>,
        review_status: Option<String>,
        blocking_findings: i32,
        governance_status: String,
        changed_paths: String,
        post_merge: bool,
        merged_sha: String,
        main_ref: String,
        target_ref: String,
        authority_ref: String,
        base_sha: String,
        head_sha: String,
        ledger_path: String,
        receipt_path: String,
        ignore_dirty_paths: String,
        pr_number: String,
        repo: String,
        target_branch: String,
        local_only: bool,
        require_remote_ci: bool,
    },
}

pub fn help_text() -> &'static str {
    "\
b3 - B3 Harness deterministic native core

USAGE:
  b3 --version | --help
  b3 context measure [--repo-root <path>] [--strict]
  b3 context resolve --paths <csv> [--read-only-paths <csv>] [--repo-root <path>] [--host auto|cursor|codex|claude|antigravity] [--format compact|json]
  b3 config <show|get|set|validate|init> [args] [flags]
  b3 pr <verify|fetch|reconcile|reply|resolve|comment> [flags]
  b3 sync --host cursor|codex|claude|antigravity [--repo-root <dir>] [--dry-run] [--verify-only] [--force]
  b3 install <product|cursor|antigravity|global> [flags]
  b3 hook <run|install|uninstall|verify|status> [flags]
  b3 guard <subcommand> [flags]

GUARD SUBCOMMANDS:
  fingerprint       Compute canonical task/step fingerprint
  check-freshness   Verify HEAD & working tree freshness vs approach/base SHAs
  snapshot          Create snapshot commit excluding .b3 checkpoint dirs
  precommit         Validate staged index, allowed paths, secrets, and verify receipts
  verify-run        Execute verification and write receipt (--timeout-ms <ms>, 0=unbounded; default 600000; --recoverable-prelaunch for Windows inline Parent)
  verify-check      Validate b3-verify-v1 receipt against working tree or target commit
  check-worktree    Validate worktree identity, isolation, and peer non-overlap (or --health)
  check-wave        Validate wave task ownership conflicts, reads, and partition plan
  plan-check        Validate Ship/Research plans, DAG readiness, fingerprints, and invalidation
  symbol-check      Detect removed symbols with dangling refs or orphan internal symbols
  diff-scope        Classify T-shirt size, changed/noise files, delta files, and risk signals
  mechanical-check  Run mechanical scope, leftover, obsolete, safety, and ownership gates
  review-inventory  Build scope inventory, specialists dispatch, and cohesive review units
  review-ledger     Manage b3-review-ledger-v1 coverage state and pass budget
  context-cache     Record and verify b3-context-v1 anchor/graph/summary cache freshness
  evidence-check    Write or validate SHA-256 b3-evidence-v1 manifests
  merge-policy-check Enforce provider-neutral pre-merge and post-merge governance policy
  state-backup      Snapshot, verify or quarantine terminal idle native run state
  new-run           Create a timestamped run directory under ~/.b3/state and update current pointer
  worktree-lifecycle Inspect, release, or atomically reuse a worktree's run ownership
  verify-recovery   Read-only claim status; preview/recover exact V3 prelaunch cohort (Windows; --generation <sha256>, --receipt-path, --log-path)
  resolve-run       Resolve active/named run path (use --run-id <id> --set-current to adopt safely)
  list-runs         List runs for a namespace
  prune             Prune older PASS runs keeping the newest N
  run-check         Compute run intelligence status, next action, and resume packet
  run-dispatch      Record or close immutable native worker dispatch state"
}

fn parse_opt(arg: &str) -> (&str, Option<&str>) {
    if let Some((flag, val)) = arg.split_once('=') {
        if flag.starts_with("--") {
            return (flag, Some(val));
        }
    }
    (arg, None)
}

fn take_val(
    args: &[String],
    idx: &mut usize,
    opt: &str,
    inline_val: Option<&str>,
    err_prefix: &str,
) -> Result<String, B3Error> {
    if let Some(v) = inline_val {
        return Ok(v.to_string());
    }
    if *idx + 1 >= args.len() {
        return Err(fail(format!("{err_prefix}: missing value for {opt}"), 1));
    }
    *idx += 1;
    Ok(args[*idx].clone())
}

pub fn parse_args(args: &[String]) -> Result<Command, B3Error> {
    if args.is_empty() {
        return Ok(Command::Help);
    }
    match args[0].as_str() {
        "-V" | "--version" => Ok(Command::Version),
        "-h" | "--help" | "help" => Ok(Command::Help),
        "config" => parse_config(&args[1..]).map(Command::Config),
        "context" => parse_context(&args[1..]),
        "guard" => parse_guard(&args[1..]).map(Command::Guard),
        "pr" => parse_pr(&args[1..]).map(Command::Pr),
        "sync" => parse_sync(&args[1..]),
        "install" => parse_install(&args[1..]).map(Command::Install),
        "hook" => parse_hook(&args[1..]).map(Command::Hook),
        other => Err(fail(format!("B3_CLI_FAIL: unknown command '{other}'"), 1)),
    }
}

fn parse_config(args: &[String]) -> Result<ConfigCommand, B3Error> {
    let (action, rest): (String, &[String]) = if args.is_empty() || args[0].starts_with('-') {
        ("show".to_string(), args)
    } else {
        match args[0].as_str() {
            sub @ ("show" | "get" | "set" | "validate" | "init") => (sub.to_string(), &args[1..]),
            other => {
                return Err(fail(
                    format!("CONFIG_FAIL: unknown config subcommand '{other}'"),
                    1,
                ));
            }
        }
    };

    let mut repo_root: Option<String> = None;
    let mut user_home: Option<String> = None;
    let mut scope: Option<String> = None;
    let mut key: Option<String> = None;
    let mut value: Option<String> = None;
    let mut sources = false;
    let mut json = false;
    let mut dry_run = false;
    let mut force = false;
    let mut overrides: Vec<(String, String)> = Vec::new();
    let mut route_role: Option<String> = None;
    let mut route_complexity: Option<String> = None;
    let mut route_risk: Option<String> = None;
    let mut route_host: Option<String> = None;
    let mut route_escalations: u8 = 0;
    let mut route_trigger: Option<String> = None;
    let mut route_available: Option<String> = None;
    let mut route_confirmed: Option<String> = None;
    let mut route_confirmed_effort: Option<String> = None;
    let mut route_inherit = false;
    let mut route_run_id: Option<String> = None;
    let mut route_namespace: Option<String> = None;

    let mut i = 0usize;
    let mut positional_only = false;
    while i < rest.len() {
        let arg = &rest[i];
        if !positional_only && arg == "--" {
            positional_only = true;
            i += 1;
            continue;
        }
        if !positional_only && arg.starts_with('-') {
            let (flag, iv) = parse_opt(arg);
            match flag {
                "--repo-root" => {
                    repo_root = Some(take_val(rest, &mut i, "--repo-root", iv, "CONFIG_FAIL")?);
                }
                "--user-home" => {
                    user_home = Some(take_val(rest, &mut i, "--user-home", iv, "CONFIG_FAIL")?);
                }
                "--scope" => {
                    scope = Some(take_val(rest, &mut i, "--scope", iv, "CONFIG_FAIL")?);
                }
                "--key" => {
                    key = Some(take_val(rest, &mut i, "--key", iv, "CONFIG_FAIL")?);
                }
                "--value" => {
                    value = Some(take_val(rest, &mut i, "--value", iv, "CONFIG_FAIL")?);
                }
                "--override" => {
                    let kv = take_val(rest, &mut i, "--override", iv, "CONFIG_FAIL")?;
                    let (k, v) = kv.split_once('=').ok_or_else(|| {
                        fail(
                            format!("CONFIG_FAIL: --override expects KEY=VALUE, got '{kv}'"),
                            1,
                        )
                    })?;
                    overrides.push((k.trim().to_string(), v.to_string()));
                }
                "--route" => {
                    route_role = Some(take_val(rest, &mut i, "--route", iv, "CONFIG_FAIL")?);
                }
                "--complexity" => {
                    route_complexity =
                        Some(take_val(rest, &mut i, "--complexity", iv, "CONFIG_FAIL")?);
                }
                "--risk" => {
                    route_risk = Some(take_val(rest, &mut i, "--risk", iv, "CONFIG_FAIL")?);
                }
                "--host" => {
                    route_host = Some(take_val(rest, &mut i, "--host", iv, "CONFIG_FAIL")?);
                }
                "--escalations" => {
                    let raw = take_val(rest, &mut i, "--escalations", iv, "CONFIG_FAIL")?;
                    route_escalations = raw.trim().parse::<u8>().map_err(|_| {
                        fail(format!("CONFIG_FAIL: invalid --escalations '{raw}'"), 1)
                    })?;
                }
                "--trigger" => {
                    route_trigger = Some(take_val(rest, &mut i, "--trigger", iv, "CONFIG_FAIL")?);
                }
                "--available-models" => {
                    route_available = Some(take_val(
                        rest,
                        &mut i,
                        "--available-models",
                        iv,
                        "CONFIG_FAIL",
                    )?);
                }
                "--confirmed-model" => {
                    route_confirmed = Some(take_val(
                        rest,
                        &mut i,
                        "--confirmed-model",
                        iv,
                        "CONFIG_FAIL",
                    )?);
                }
                "--confirmed-reasoning-effort" => {
                    route_confirmed_effort = Some(take_val(
                        rest,
                        &mut i,
                        "--confirmed-reasoning-effort",
                        iv,
                        "CONFIG_FAIL",
                    )?);
                }
                "--inherit" if iv.is_none() => route_inherit = true,
                "--run-id" => {
                    route_run_id = Some(take_val(rest, &mut i, "--run-id", iv, "CONFIG_FAIL")?);
                }
                "--namespace" => {
                    route_namespace =
                        Some(take_val(rest, &mut i, "--namespace", iv, "CONFIG_FAIL")?);
                }
                "--sources" if iv.is_none() => sources = true,
                "--json" if iv.is_none() => json = true,
                "--dry-run" if iv.is_none() => dry_run = true,
                "--force" if iv.is_none() => force = true,
                "-h" | "--help" if iv.is_none() => {
                    return Err(fail(
                        "Usage: b3 config [show|get|set|validate|init] [--repo-root <dir>] [--user-home <dir>] [--scope personal|project] [--json] [--sources] [--dry-run] [--force] [--override KEY=VAL] [--route <role> [--inherit] [--run-id <id> --namespace <ship|research-ship>]]",
                        0,
                    ));
                }
                other => return Err(fail(format!("CONFIG_FAIL: unknown option '{other}'"), 1)),
            }
        } else if key.is_none() && matches!(action.as_str(), "get" | "set") {
            key = Some(arg.clone());
        } else if value.is_none() && action == "set" {
            value = Some(arg.clone());
        } else {
            return Err(fail(format!("CONFIG_FAIL: unexpected argument '{arg}'"), 1));
        }
        i += 1;
    }

    let has_route_opts = route_role.is_some()
        || route_complexity.is_some()
        || route_risk.is_some()
        || route_host.is_some()
        || route_escalations != 0
        || route_trigger.is_some()
        || route_available.is_some()
        || route_confirmed.is_some()
        || route_confirmed_effort.is_some()
        || route_inherit
        || route_run_id.is_some()
        || route_namespace.is_some();
    if has_route_opts && action != "get" {
        return Err(fail(
            format!("CONFIG_FAIL: routing flags are only valid with 'config get --route', not 'config {action}'"),
            1,
        ));
    }
    if route_inherit && route_role.is_none() {
        return Err(fail("CONFIG_FAIL: --inherit requires --route <role>", 1));
    }
    if (route_run_id.is_some() || route_namespace.is_some()) && route_role.is_none() {
        return Err(fail(
            "CONFIG_FAIL: --run-id/--namespace requires --route <role>",
            1,
        ));
    }
    if route_run_id.is_some() != route_namespace.is_some() {
        return Err(fail(
            "CONFIG_FAIL: --run-id and --namespace must be provided together",
            1,
        ));
    }
    if let Some(ns) = route_namespace.as_deref() {
        if !matches!(ns.trim(), "ship" | "research-ship") {
            return Err(fail(
                format!(
                    "CONFIG_FAIL: invalid --namespace '{}' (expected ship or research-ship)",
                    ns.trim()
                ),
                1,
            ));
        }
    }
    if !overrides.is_empty() && !matches!(action.as_str(), "show" | "get") {
        return Err(fail(
            format!("CONFIG_FAIL: --override is only valid with 'config show|get', not 'config {action}'"),
            1,
        ));
    }

    Ok(ConfigCommand {
        action,
        repo_root,
        user_home,
        scope,
        key,
        value,
        sources,
        json,
        dry_run,
        force,
        overrides,
        route_role,
        route_complexity,
        route_risk,
        route_host,
        route_escalations,
        route_trigger,
        route_available,
        route_confirmed,
        route_confirmed_effort,
        route_inherit,
        route_run_id,
        route_namespace,
    })
}

fn parse_hook(rest: &[String]) -> Result<HookSubcommand, B3Error> {
    if rest.is_empty() {
        return Err(fail(
            "HOOK_CLI_FAIL: missing hook subcommand (expected run|install|uninstall|verify|status)",
            1,
        ));
    }
    if matches!(rest[0].as_str(), "-h" | "--help") {
        return Err(fail(
            "Usage: b3 hook <run|install|uninstall|verify|status> [flags]",
            0,
        ));
    }
    let sub = rest[0].as_str();
    let tail = &rest[1..];
    match sub {
        "run" => {
            let mut host = String::new();
            let mut event = String::new();
            let mut repo_root = String::new();
            let mut mode = String::new();
            let mut payload: Option<String> = None;
            let mut git_args: Vec<String> = Vec::new();
            let mut i = 0usize;
            while i < tail.len() {
                if tail[i] == "--" {
                    git_args = tail[i + 1..].to_vec();
                    break;
                }
                let (flag, iv) = parse_opt(&tail[i]);
                match flag {
                    "--host" => host = take_val(tail, &mut i, "--host", iv, "HOOK_CLI_FAIL")?,
                    "--event" => event = take_val(tail, &mut i, "--event", iv, "HOOK_CLI_FAIL")?,
                    "--repo-root" => {
                        repo_root = take_val(tail, &mut i, "--repo-root", iv, "HOOK_CLI_FAIL")?;
                    }
                    "--mode" => mode = take_val(tail, &mut i, "--mode", iv, "HOOK_CLI_FAIL")?,
                    "--payload" => {
                        payload = Some(take_val(tail, &mut i, "--payload", iv, "HOOK_CLI_FAIL")?);
                    }
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail(
                            "Usage: b3 hook run --host cursor|claude|codex|antigravity|git [--event <name>] [--repo-root <dir>] [--mode enforce|audit|off] [--payload <json>] [-- <git-args>...]",
                            0,
                        ));
                    }
                    other => {
                        return Err(fail(format!("HOOK_CLI_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            if host.trim().is_empty() {
                return Err(fail(
                    "HOOK_CLI_FAIL: --host is required for 'b3 hook run'",
                    1,
                ));
            }
            Ok(HookSubcommand::Run {
                host,
                event,
                repo_root,
                mode,
                payload,
                git_args,
            })
        }
        "install" => {
            let mut host = "all".to_string();
            let mut scope = "project".to_string();
            let mut repo_root = String::new();
            let mut user_home = String::new();
            let mut b3_bin = String::new();
            let mut dry_run = false;
            let mut force = false;
            let mut i = 0usize;
            while i < tail.len() {
                let (flag, iv) = parse_opt(&tail[i]);
                match flag {
                    "--host" => host = take_val(tail, &mut i, "--host", iv, "HOOK_CLI_FAIL")?,
                    "--scope" => scope = take_val(tail, &mut i, "--scope", iv, "HOOK_CLI_FAIL")?,
                    "--repo-root" => {
                        repo_root = take_val(tail, &mut i, "--repo-root", iv, "HOOK_CLI_FAIL")?;
                    }
                    "--user-home" => {
                        user_home = take_val(tail, &mut i, "--user-home", iv, "HOOK_CLI_FAIL")?;
                    }
                    "--b3-bin" => {
                        b3_bin = take_val(tail, &mut i, "--b3-bin", iv, "HOOK_CLI_FAIL")?;
                    }
                    "--dry-run" if iv.is_none() => dry_run = true,
                    "--force" if iv.is_none() => force = true,
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail(
                            "Usage: b3 hook install [--host cursor|claude|codex|antigravity|git|all] [--scope project|global] [--repo-root <dir>] [--user-home <dir>] [--b3-bin <path>] [--dry-run] [--force]",
                            0,
                        ));
                    }
                    other => {
                        return Err(fail(format!("HOOK_CLI_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(HookSubcommand::Install {
                host,
                scope,
                repo_root,
                user_home,
                b3_bin,
                dry_run,
                force,
            })
        }
        "uninstall" => {
            let mut host = "all".to_string();
            let mut scope = "project".to_string();
            let mut repo_root = String::new();
            let mut user_home = String::new();
            let mut dry_run = false;
            let mut i = 0usize;
            while i < tail.len() {
                let (flag, iv) = parse_opt(&tail[i]);
                match flag {
                    "--host" => host = take_val(tail, &mut i, "--host", iv, "HOOK_CLI_FAIL")?,
                    "--scope" => scope = take_val(tail, &mut i, "--scope", iv, "HOOK_CLI_FAIL")?,
                    "--repo-root" => {
                        repo_root = take_val(tail, &mut i, "--repo-root", iv, "HOOK_CLI_FAIL")?;
                    }
                    "--user-home" => {
                        user_home = take_val(tail, &mut i, "--user-home", iv, "HOOK_CLI_FAIL")?;
                    }
                    "--dry-run" if iv.is_none() => dry_run = true,
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail(
                            "Usage: b3 hook uninstall [--host cursor|claude|codex|antigravity|git|all] [--scope project|global] [--repo-root <dir>] [--user-home <dir>] [--dry-run]",
                            0,
                        ));
                    }
                    other => {
                        return Err(fail(format!("HOOK_CLI_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(HookSubcommand::Uninstall {
                host,
                scope,
                repo_root,
                user_home,
                dry_run,
            })
        }
        "verify" => {
            let mut host = "all".to_string();
            let mut scope = "project".to_string();
            let mut repo_root = String::new();
            let mut user_home = String::new();
            let mut i = 0usize;
            while i < tail.len() {
                let (flag, iv) = parse_opt(&tail[i]);
                match flag {
                    "--host" => host = take_val(tail, &mut i, "--host", iv, "HOOK_CLI_FAIL")?,
                    "--scope" => scope = take_val(tail, &mut i, "--scope", iv, "HOOK_CLI_FAIL")?,
                    "--repo-root" => {
                        repo_root = take_val(tail, &mut i, "--repo-root", iv, "HOOK_CLI_FAIL")?;
                    }
                    "--user-home" => {
                        user_home = take_val(tail, &mut i, "--user-home", iv, "HOOK_CLI_FAIL")?;
                    }
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail(
                            "Usage: b3 hook verify [--host cursor|claude|codex|antigravity|git|all] [--scope project|global] [--repo-root <dir>] [--user-home <dir>]",
                            0,
                        ));
                    }
                    other => {
                        return Err(fail(format!("HOOK_CLI_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(HookSubcommand::Verify {
                host,
                scope,
                repo_root,
                user_home,
            })
        }
        "status" => {
            let mut repo_root = String::new();
            let mut user_home = String::new();
            let mut i = 0usize;
            while i < tail.len() {
                let (flag, iv) = parse_opt(&tail[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(tail, &mut i, "--repo-root", iv, "HOOK_CLI_FAIL")?;
                    }
                    "--user-home" => {
                        user_home = take_val(tail, &mut i, "--user-home", iv, "HOOK_CLI_FAIL")?;
                    }
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail(
                            "Usage: b3 hook status [--repo-root <dir>] [--user-home <dir>]",
                            0,
                        ));
                    }
                    other => {
                        return Err(fail(format!("HOOK_CLI_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(HookSubcommand::Status {
                repo_root,
                user_home,
            })
        }
        other => Err(fail(
            format!("HOOK_CLI_FAIL: unknown hook subcommand '{other}'"),
            1,
        )),
    }
}

fn parse_sync(rest: &[String]) -> Result<Command, B3Error> {
    let mut repo_root = String::new();
    let mut host_name = String::new();
    let mut dry_run = false;
    let mut verify_only = false;
    let mut force = false;
    let mut i = 0usize;
    while i < rest.len() {
        let (flag, iv) = parse_opt(&rest[i]);
        match flag {
            "--repo-root" => {
                repo_root = take_val(rest, &mut i, "--repo-root", iv, "SYNC_FAIL")?;
            }
            "--host" => {
                host_name = take_val(rest, &mut i, "--host", iv, "SYNC_FAIL")?;
            }
            "--dry-run" if iv.is_none() => dry_run = true,
            "--verify-only" if iv.is_none() => verify_only = true,
            "--force" if iv.is_none() => force = true,
            pos @ ("cursor" | "codex" | "claude" | "antigravity") if iv.is_none() => {
                host_name = pos.to_string();
            }
            "-h" | "--help" if iv.is_none() => {
                return Err(fail(
                    "Usage: b3 sync --host cursor|codex|claude|antigravity [--repo-root <dir>] [--dry-run] [--verify-only] [--force]",
                    0,
                ));
            }
            other => {
                return Err(fail(format!("SYNC_FAIL: unknown option '{other}'"), 1));
            }
        }
        i += 1;
    }
    Ok(Command::Sync {
        repo_root,
        host_name,
        dry_run,
        verify_only,
        force,
    })
}

fn parse_install(args: &[String]) -> Result<InstallSubcommand, B3Error> {
    if args.is_empty() {
        return Err(fail("INSTALL_FAIL: missing install subcommand", 1));
    }
    if matches!(args[0].as_str(), "-h" | "--help") {
        return Err(fail(
            "Usage: b3 install <product|cursor|antigravity|global> [flags]",
            0,
        ));
    }
    match args[0].as_str() {
        "product" => parse_install_product(&args[1..]),
        "cursor" => parse_install_cursor(&args[1..]),
        "antigravity" => parse_install_antigravity(&args[1..]),
        "global" => parse_install_global(&args[1..]),
        other => Err(fail(
            format!("INSTALL_FAIL: unknown install subcommand '{other}'"),
            1,
        )),
    }
}

fn parse_install_cursor(rest: &[String]) -> Result<InstallSubcommand, B3Error> {
    let mut action = "install".to_string();
    let mut action_set = false;
    let mut cursor_home = String::new();
    let mut b3_home = String::new();
    let mut user_home = String::new();
    let mut dry_run = false;
    let mut force = false;
    let mut i = 0usize;
    while i < rest.len() {
        let (flag, iv) = parse_opt(&rest[i]);
        match flag {
            pos @ ("install" | "update" | "verify" | "uninstall") if iv.is_none() => {
                if action_set {
                    return Err(fail(format!("error: duplicate action '{pos}'"), 1));
                }
                action = pos.to_string();
                action_set = true;
            }
            "--action" => {
                let v = take_val(rest, &mut i, "--action", iv, "INSTALL_FAIL")?;
                if action_set {
                    return Err(fail(format!("error: duplicate action '{v}'"), 1));
                }
                action = v;
                action_set = true;
            }
            "--cursor-home" => {
                cursor_home = take_val(rest, &mut i, "--cursor-home", iv, "INSTALL_FAIL")?;
            }
            "--b3-home" => {
                b3_home = take_val(rest, &mut i, "--b3-home", iv, "INSTALL_FAIL")?;
            }
            "--user-home" => {
                user_home = take_val(rest, &mut i, "--user-home", iv, "INSTALL_FAIL")?;
            }
            "--dry-run" if iv.is_none() => dry_run = true,
            "--force" if iv.is_none() => force = true,
            "-h" | "--help" if iv.is_none() => {
                return Err(fail(
                    "Usage: b3 install cursor [install|update|verify|uninstall] [--cursor-home <dir>] [--b3-home <dir>] [--user-home <dir>] [--dry-run] [--force]",
                    0,
                ));
            }
            other => return Err(fail(format!("INSTALL_FAIL: unknown option '{other}'"), 1)),
        }
        i += 1;
    }
    Ok(InstallSubcommand::Cursor {
        action,
        cursor_home,
        b3_home,
        user_home,
        dry_run,
        force,
    })
}

fn parse_install_antigravity(rest: &[String]) -> Result<InstallSubcommand, B3Error> {
    let mut action = "install".to_string();
    let mut action_set = false;
    let mut plugin_root = String::new();
    let mut b3_home = String::new();
    let mut user_home = String::new();
    let mut dry_run = false;
    let mut force = false;
    let mut i = 0usize;
    while i < rest.len() {
        let (flag, iv) = parse_opt(&rest[i]);
        match flag {
            pos @ ("install" | "update" | "verify" | "uninstall") if iv.is_none() => {
                if action_set {
                    return Err(fail(format!("error: duplicate action '{pos}'"), 1));
                }
                action = pos.to_string();
                action_set = true;
            }
            "--action" => {
                let v = take_val(rest, &mut i, "--action", iv, "INSTALL_FAIL")?;
                if action_set {
                    return Err(fail(format!("error: duplicate action '{v}'"), 1));
                }
                action = v;
                action_set = true;
            }
            "--plugin-root" => {
                plugin_root = take_val(rest, &mut i, "--plugin-root", iv, "INSTALL_FAIL")?;
            }
            "--b3-home" => {
                b3_home = take_val(rest, &mut i, "--b3-home", iv, "INSTALL_FAIL")?;
            }
            "--user-home" => {
                user_home = take_val(rest, &mut i, "--user-home", iv, "INSTALL_FAIL")?;
            }
            "--dry-run" if iv.is_none() => dry_run = true,
            "--force" if iv.is_none() => force = true,
            "-h" | "--help" if iv.is_none() => {
                return Err(fail(
                    "Usage: b3 install antigravity [install|update|verify|uninstall] [--plugin-root <dir>] [--b3-home <dir>] [--user-home <dir>] [--dry-run] [--force]",
                    0,
                ));
            }
            other => return Err(fail(format!("INSTALL_FAIL: unknown option '{other}'"), 1)),
        }
        i += 1;
    }
    Ok(InstallSubcommand::Antigravity {
        action,
        plugin_root,
        b3_home,
        user_home,
        dry_run,
        force,
    })
}

fn parse_install_global(rest: &[String]) -> Result<InstallSubcommand, B3Error> {
    let mut action = "install".to_string();
    let mut action_set = false;
    let mut host_name = "all".to_string();
    let mut b3_home = String::new();
    let mut cursor_home = String::new();
    let mut plugin_root = String::new();
    let mut user_home = String::new();
    let mut dry_run = false;
    let mut force = false;
    let mut i = 0usize;
    while i < rest.len() {
        let (flag, iv) = parse_opt(&rest[i]);
        match flag {
            pos @ ("install" | "update" | "verify" | "uninstall") if iv.is_none() => {
                if action_set {
                    return Err(fail(format!("error: duplicate action '{pos}'"), 1));
                }
                action = pos.to_string();
                action_set = true;
            }
            "--action" => {
                let v = take_val(rest, &mut i, "--action", iv, "INSTALL_FAIL")?;
                if action_set {
                    return Err(fail(format!("error: duplicate action '{v}'"), 1));
                }
                action = v;
                action_set = true;
            }
            "--host" => {
                host_name = take_val(rest, &mut i, "--host", iv, "INSTALL_FAIL")?;
            }
            "--b3-home" => {
                b3_home = take_val(rest, &mut i, "--b3-home", iv, "INSTALL_FAIL")?;
            }
            "--cursor-home" => {
                cursor_home = take_val(rest, &mut i, "--cursor-home", iv, "INSTALL_FAIL")?;
            }
            "--plugin-root" | "--antigravity-plugin-root" => {
                plugin_root = take_val(rest, &mut i, "--plugin-root", iv, "INSTALL_FAIL")?;
            }
            "--user-home" => {
                user_home = take_val(rest, &mut i, "--user-home", iv, "INSTALL_FAIL")?;
            }
            "--dry-run" if iv.is_none() => dry_run = true,
            "--force" if iv.is_none() => force = true,
            "-h" | "--help" if iv.is_none() => {
                return Err(fail(
                    "Usage: b3 install global [install|update|verify|uninstall] [--host cursor|antigravity|all] [--b3-home <dir>] [--cursor-home <dir>] [--plugin-root <dir>] [--user-home <dir>] [--dry-run] [--force]",
                    0,
                ));
            }
            other => return Err(fail(format!("INSTALL_FAIL: unknown option '{other}'"), 1)),
        }
        i += 1;
    }
    Ok(InstallSubcommand::Global {
        action,
        host_name,
        b3_home,
        cursor_home,
        plugin_root,
        user_home,
        dry_run,
        force,
    })
}

fn parse_install_product(rest: &[String]) -> Result<InstallSubcommand, B3Error> {
    let mut product_root = String::new();
    let mut b3_home = String::new();
    let mut host_name = "cursor".to_string();
    let mut dry_run = false;
    let mut force = false;
    let mut i = 0usize;
    while i < rest.len() {
        let (flag, iv) = parse_opt(&rest[i]);
        match flag {
            "--product-root" => {
                product_root = take_val(rest, &mut i, "--product-root", iv, "INSTALL_FAIL")?;
            }
            "--b3-home" => {
                b3_home = take_val(rest, &mut i, "--b3-home", iv, "INSTALL_FAIL")?;
            }
            "--host" => {
                host_name = take_val(rest, &mut i, "--host", iv, "INSTALL_FAIL")?;
            }
            "--dry-run" if iv.is_none() => dry_run = true,
            "--force" if iv.is_none() => force = true,
            "-h" | "--help" if iv.is_none() => {
                return Err(fail(
                    "Usage: b3 install product [--product-root <dir>] [--b3-home <dir>] [--host cursor|codex|claude|antigravity] [--dry-run] [--force]",
                    0,
                ));
            }
            other => {
                return Err(fail(format!("INSTALL_FAIL: unknown option '{other}'"), 1));
            }
        }
        i += 1;
    }
    Ok(InstallSubcommand::Product {
        product_root,
        b3_home,
        host_name,
        dry_run,
        force,
    })
}

const PR_BOOLEAN_FLAGS: &[&str] = &[
    "include-resolved",
    "include-bodies",
    "authorize-write",
    "authorize-resolve",
    "draft",
];

fn allowed_pr_flags_for(action: PrGithubAction) -> &'static [&'static str] {
    match action {
        PrGithubAction::Fetch => &[
            "repo",
            "pr",
            "include-resolved",
            "include-bodies",
            "thread-id",
            "comment-id",
            "max-pages",
        ],
        PrGithubAction::Reconcile => &["repo", "pr", "repo-root", "max-pages"],
        PrGithubAction::Reply => &[
            "repo",
            "pr",
            "repo-root",
            "expected-head",
            "target-kind",
            "target-id",
            "body-file",
            "idempotency-key",
            "authorize-write",
            "draft",
            "max-pages",
        ],
        PrGithubAction::Resolve => &[
            "repo",
            "pr",
            "repo-root",
            "expected-head",
            "thread-id",
            "fix-commit",
            "evidence-file",
            "authorize-resolve",
            "draft",
            "max-pages",
        ],
        PrGithubAction::Comment => &[
            "repo",
            "pr",
            "repo-root",
            "expected-head",
            "mode",
            "event",
            "summary-file",
            "inline-json",
            "idempotency-key",
            "authorize-write",
            "authorize-review-event",
            "draft",
            "max-pages",
        ],
    }
}

fn pr_invalid_args_err(msg: impl Into<String>) -> B3Error {
    let payload = crate::pr::state::pr_fail("PR_INVALID_ARGS", msg, 1, Vec::new()).payload;
    fail(payload.to_json_string(), 1)
}

fn parse_pr(args: &[String]) -> Result<PrSubcommand, B3Error> {
    if args.is_empty() {
        return Err(fail("PR_FAIL: missing pr subcommand", 1));
    }
    if matches!(args[0].as_str(), "-h" | "--help") {
        return Err(fail(
            "Usage: b3 pr <verify|fetch|reconcile|reply|resolve|comment> [flags]",
            0,
        ));
    }
    match args[0].as_str() {
        "verify" => parse_pr_verify(&args[1..]),
        "fetch" => parse_pr_github(PrGithubAction::Fetch, &args[1..]),
        "reconcile" => parse_pr_github(PrGithubAction::Reconcile, &args[1..]),
        "reply" => parse_pr_github(PrGithubAction::Reply, &args[1..]),
        "resolve" => parse_pr_github(PrGithubAction::Resolve, &args[1..]),
        "comment" => parse_pr_github(PrGithubAction::Comment, &args[1..]),
        other => Err(fail(format!("PR_FAIL: unknown pr subcommand '{other}'"), 1)),
    }
}

fn parse_pr_github(action: PrGithubAction, rest: &[String]) -> Result<PrSubcommand, B3Error> {
    let cmd = action.as_str();
    let allowed = allowed_pr_flags_for(action);
    let mut parsed = PrGithubFlags::default();
    let mut i = 0usize;
    while i < rest.len() {
        let arg = &rest[i];
        if matches!(arg.as_str(), "-h" | "--help") {
            return Err(fail(format!("Usage: b3 pr {cmd} [flags]"), 0));
        }
        if !arg.starts_with("--") {
            return Err(pr_invalid_args_err(format!(
                "Unexpected positional argument: {arg}"
            )));
        }
        let (flag, iv) = parse_opt(arg);
        let name = &flag[2..];
        if name.is_empty() || !allowed.contains(&name) {
            return Err(pr_invalid_args_err(format!(
                "Flag --{name} is not allowed for subcommand {cmd}"
            )));
        }
        if PR_BOOLEAN_FLAGS.contains(&name) {
            if iv.is_some() {
                return Err(pr_invalid_args_err(format!(
                    "Flag --{name} does not accept a value"
                )));
            }
            parsed.bools.insert(name.to_string());
        } else if let Some(v) = iv {
            parsed.values.insert(name.to_string(), v.to_string());
        } else {
            if i + 1 >= rest.len() || rest[i + 1].starts_with("--") {
                return Err(pr_invalid_args_err(format!("Missing value for --{name}")));
            }
            i += 1;
            parsed.values.insert(name.to_string(), rest[i].clone());
        }
        i += 1;
    }
    Ok(PrSubcommand::Github {
        subcommand: action,
        flags: parsed,
    })
}

fn parse_pr_verify(rest: &[String]) -> Result<PrSubcommand, B3Error> {
    let mut mode = String::new();
    let mut repo_root = String::new();
    let mut has_repo_root = false;
    let mut repo = String::new();
    let mut pr_number = String::new();
    let mut gh_bin = String::new();
    let mut bash_bin = String::new();
    let mut i = 0usize;
    while i < rest.len() {
        let (flag, iv) = parse_opt(&rest[i]);
        match flag {
            "--mode" => mode = take_val(rest, &mut i, "--mode", iv, "GH_VERIFY_ERROR")?,
            "--repo-root" => {
                repo_root = take_val(rest, &mut i, "--repo-root", iv, "GH_VERIFY_ERROR")?;
                has_repo_root = true;
            }
            "--repo" => repo = take_val(rest, &mut i, "--repo", iv, "GH_VERIFY_ERROR")?,
            "--pr-number" => {
                pr_number = take_val(rest, &mut i, "--pr-number", iv, "GH_VERIFY_ERROR")?;
            }
            "--gh-bin" => gh_bin = take_val(rest, &mut i, "--gh-bin", iv, "GH_VERIFY_ERROR")?,
            "--bash-bin" => {
                bash_bin = take_val(rest, &mut i, "--bash-bin", iv, "GH_VERIFY_ERROR")?;
            }
            "-h" | "--help" if iv.is_none() => {
                return Err(fail(
                    "Usage: b3 pr verify --mode <pre-merge|post-merge> --pr-number <n> [--repo-root <dir>] [--repo <owner/repo>] [--gh-bin <path>] [--bash-bin <path>]",
                    0,
                ));
            }
            other => {
                return Err(fail(format!("GH_VERIFY_ERROR: unknown_option({other})"), 1));
            }
        }
        i += 1;
    }
    Ok(PrSubcommand::Verify {
        mode,
        repo_root,
        has_repo_root,
        repo,
        pr_number,
        gh_bin,
        bash_bin,
    })
}

fn parse_context(args: &[String]) -> Result<Command, B3Error> {
    const CTX_USAGE: &str = "Usage: b3 context <measure|resolve> [flags]\n  b3 context measure [--repo-root <path>] [--strict]\n  b3 context resolve --paths <csv> [--read-only-paths <csv>] [--repo-root <path>] [--host auto|cursor|codex|claude|antigravity] [--format compact|json]";
    if matches!(args.first().map(String::as_str), Some("-h" | "--help")) {
        return Err(fail(CTX_USAGE, 0));
    }
    match args.first().map(String::as_str) {
        Some("measure") => {
            let mut repo_root = String::new();
            let mut strict = false;
            let mut i = 1;
            while i < args.len() {
                let (flag, iv) = parse_opt(&args[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(args, &mut i, "--repo-root", iv, "CONTEXT_FAIL")?
                    }
                    "--strict" if iv.is_none() => strict = true,
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail(
                            "Usage: b3 context measure [--repo-root <path>] [--strict]",
                            0,
                        ));
                    }
                    other => {
                        return Err(fail(format!("CONTEXT_FAIL: unknown option '{other}'"), 1))
                    }
                }
                i += 1;
            }
            Ok(Command::ContextMeasure { repo_root, strict })
        }
        Some("resolve") => {
            let mut repo_root = String::new();
            let mut paths = String::new();
            let mut read_only_paths = String::new();
            let mut host = "auto".to_string();
            let mut format = "compact".to_string();
            let mut i = 1;
            while i < args.len() {
                let (flag, iv) = parse_opt(&args[i]);
                match flag {
                    "--repo-root" => {
                        repo_root =
                            take_val(args, &mut i, "--repo-root", iv, "CONTEXT_RESOLVE_FAIL")?
                    }
                    "--paths" => {
                        paths = take_val(args, &mut i, "--paths", iv, "CONTEXT_RESOLVE_FAIL")?
                    }
                    "--read-only-paths" => {
                        read_only_paths = take_val(
                            args,
                            &mut i,
                            "--read-only-paths",
                            iv,
                            "CONTEXT_RESOLVE_FAIL",
                        )?
                    }
                    "--host" => {
                        host = take_val(args, &mut i, "--host", iv, "CONTEXT_RESOLVE_FAIL")?
                    }
                    "--format" => {
                        format = take_val(args, &mut i, "--format", iv, "CONTEXT_RESOLVE_FAIL")?
                    }
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail(
                            "Usage: b3 context resolve --paths <csv> [--read-only-paths <csv>] [--repo-root <path>] [--host auto|cursor|codex|claude|antigravity] [--format compact|json]",
                            0,
                        ));
                    }
                    other => {
                        return Err(fail(
                            format!("CONTEXT_RESOLVE_FAIL: unknown option '{other}'"),
                            1,
                        ))
                    }
                }
                i += 1;
            }
            Ok(Command::ContextResolve {
                repo_root,
                paths,
                read_only_paths,
                host,
                format,
            })
        }
        _ => Err(fail(
            "CONTEXT_FAIL: expected `b3 context measure ...` or `b3 context resolve ...`",
            1,
        )),
    }
}

fn parse_max_concurrency(raw: &str, err_prefix: &str) -> Result<i32, B3Error> {
    let val = raw.trim().parse::<i32>().map_err(|_| {
        fail(
            format!(
                "{err_prefix}: --max-concurrency must be between 1 and {MAX_CONCURRENCY_LIMIT}"
            ),
            1,
        )
    })?;
    if !(1..=MAX_CONCURRENCY_LIMIT).contains(&val) {
        return Err(fail(
            format!(
                "{err_prefix}: --max-concurrency must be between 1 and {MAX_CONCURRENCY_LIMIT}"
            ),
            1,
        ));
    }
    Ok(val)
}

fn parse_format_val(raw: &str, err_prefix: &str) -> Result<String, B3Error> {
    if !matches!(raw, "compact" | "json") {
        return Err(fail(
            format!("{err_prefix}: invalid --format '{raw}' (expected compact or json)"),
            1,
        ));
    }
    Ok(raw.to_string())
}

fn parse_guard(args: &[String]) -> Result<GuardSubcommand, B3Error> {
    if args.is_empty() {
        return Err(fail("GUARD_FAIL: missing guard subcommand", 1));
    }
    if matches!(args[0].as_str(), "-h" | "--help") {
        return Err(fail(help_text(), 0));
    }
    let sub = args[0].as_str();
    let rest = &args[1..];
    macro_rules! parse_flags {
        (
            $err:literal;
            str: { $($sflag:literal => $($svar:ident).+),* $(,)? }
            $(; bool: { $($bflag:literal => $($bvar:ident).+),* $(,)? })?
            $(; fmt: $($fmt:ident).+)?
        ) => {{
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    $($sflag => $($svar).+ = take_val(rest, &mut i, $sflag, iv, $err)?,)*
                    $($($bflag if iv.is_none() => $($bvar).+ = true,)*)?
                    $(
                        "--format" => {
                            let val = take_val(rest, &mut i, "--format", iv, $err)?;
                            $($fmt).+ = parse_format_val(&val, $err)?;
                        }
                        "--json" if iv.is_none() => $($fmt).+ = "json".to_string(),
                    )?
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail(format!("Usage: b3 guard {sub} [flags]"), 0));
                    }
                    other => return Err(fail(format!("{}: unknown option '{other}'", $err), 1)),
                }
                i += 1;
            }
        }};
    }
    match sub {
        "fingerprint" => {
            let mut depends_on = String::new();
            let mut scope = String::new();
            let mut criteria = Vec::new();
            let mut reqs = Vec::new();
            let mut interfaces = Vec::new();
            let mut consumed_outputs = Vec::new();
            let mut watched_paths = Vec::new();
            let mut claims = Vec::new();
            let mut sources = Vec::new();
            let mut evidence_conditions = Vec::new();
            let mut verification = Vec::new();
            let mut required_cases = Vec::new();
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--depends-on" => {
                        depends_on =
                            take_val(rest, &mut i, "--depends-on", iv, "FINGERPRINT_FAIL")?;
                    }
                    "--scope" => {
                        scope = take_val(rest, &mut i, "--scope", iv, "FINGERPRINT_FAIL")?;
                    }
                    "--criteria" => {
                        criteria.push(take_val(
                            rest,
                            &mut i,
                            "--criteria",
                            iv,
                            "FINGERPRINT_FAIL",
                        )?);
                    }
                    "--reqs" => {
                        reqs.push(take_val(rest, &mut i, "--reqs", iv, "FINGERPRINT_FAIL")?);
                    }
                    "--interfaces" => {
                        interfaces.push(take_val(
                            rest,
                            &mut i,
                            "--interfaces",
                            iv,
                            "FINGERPRINT_FAIL",
                        )?);
                    }
                    "--consumed-outputs" => {
                        consumed_outputs.push(take_val(
                            rest,
                            &mut i,
                            "--consumed-outputs",
                            iv,
                            "FINGERPRINT_FAIL",
                        )?);
                    }
                    "--watched-paths" => {
                        watched_paths.push(take_val(
                            rest,
                            &mut i,
                            "--watched-paths",
                            iv,
                            "FINGERPRINT_FAIL",
                        )?);
                    }
                    "--claims" => {
                        claims.push(take_val(rest, &mut i, "--claims", iv, "FINGERPRINT_FAIL")?);
                    }
                    "--sources" => {
                        sources.push(take_val(rest, &mut i, "--sources", iv, "FINGERPRINT_FAIL")?);
                    }
                    "--evidence-conditions" => {
                        evidence_conditions.push(take_val(
                            rest,
                            &mut i,
                            "--evidence-conditions",
                            iv,
                            "FINGERPRINT_FAIL",
                        )?);
                    }
                    "--verification" => {
                        verification.push(take_val(
                            rest,
                            &mut i,
                            "--verification",
                            iv,
                            "FINGERPRINT_FAIL",
                        )?);
                    }
                    "--required-case" => {
                        required_cases.push(take_val(
                            rest,
                            &mut i,
                            "--required-case",
                            iv,
                            "FINGERPRINT_FAIL",
                        )?);
                    }
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail("Usage: b3 guard fingerprint [flags]", 0));
                    }
                    other => {
                        return Err(fail(
                            format!("FINGERPRINT_FAIL: unknown option '{other}'"),
                            1,
                        ));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::Fingerprint {
                depends_on,
                scope,
                criteria,
                reqs,
                interfaces,
                consumed_outputs,
                watched_paths,
                claims,
                sources,
                evidence_conditions,
                verification,
                required_cases,
            })
        }
        "check-freshness" => {
            let mut repo_root = ".".to_string();
            let (
                mut approach_at_sha,
                mut task_base_sha,
                mut watched_paths,
                mut owned_files,
                mut ignore_dirty_paths,
            ) = Default::default();
            parse_flags!(
                "FRESHNESS_FAIL";
                str: {
                    "--repo-root" => repo_root,
                    "--approach-at-sha" => approach_at_sha,
                    "--task-base-sha" => task_base_sha,
                    "--watched-paths" => watched_paths,
                    "--owned-files" => owned_files,
                    "--ignore-dirty-paths" => ignore_dirty_paths,
                }
            );
            Ok(GuardSubcommand::CheckFreshness {
                repo_root,
                approach_at_sha,
                task_base_sha,
                watched_paths,
                owned_files,
                ignore_dirty_paths,
            })
        }
        "snapshot" => {
            let mut repo_root = ".".to_string();
            parse_flags!("SNAPSHOT_FAIL"; str: { "--repo-root" => repo_root });
            Ok(GuardSubcommand::Snapshot { repo_root })
        }
        "new-run" => {
            let (mut repo_root, mut namespace) = (".".into(), "ship".into());
            let (mut slug, mut timestamp) = Default::default();
            parse_flags!(
                "NEW_RUN_FAIL";
                str: {
                    "--repo-root" => repo_root,
                    "--slug" => slug,
                    "--timestamp" => timestamp,
                    "--namespace" => namespace,
                }
            );
            Ok(GuardSubcommand::NewRun {
                repo_root,
                slug,
                timestamp,
                namespace,
            })
        }
        "worktree-lifecycle" => {
            let (mut repo_root, mut namespace) = (".".into(), "ship".into());
            let (mut action, mut run_id, mut token, mut head, mut branch, mut slug, mut reason) =
                Default::default();
            parse_flags!("WORKTREE_LIFECYCLE_FAIL"; str: {
                "--repo-root" => repo_root,
                "--namespace" => namespace,
                "--action" => action,
                "--run-id" => run_id,
                "--expected-token" => token,
                "--expected-head" => head,
                "--expected-branch" => branch,
                "--slug" => slug,
                "--reason" => reason,
            });
            Ok(GuardSubcommand::WorktreeLifecycle {
                repo_root,
                namespace,
                action,
                run_id,
                token,
                head,
                branch,
                slug,
                reason,
            })
        }
        "verify-recovery" => {
            let (mut repo_root, mut namespace) = (".".into(), "ship".into());
            let (mut action, mut run_id, mut receipt_path, mut log_path, mut generation) =
                Default::default();
            parse_flags!("VERIFY_RECOVERY_FAIL"; str: {
                "--repo-root" => repo_root,
                "--namespace" => namespace,
                "--action" => action,
                "--run-id" => run_id,
                "--receipt-path" => receipt_path,
                "--log-path" => log_path,
                "--generation" => generation,
            });
            if run_id.trim().is_empty() {
                return Err(fail("VERIFY_RECOVERY_FAIL: explicit --run-id required", 1));
            }
            match action.as_str() {
                "status" if generation.is_empty() => Ok(GuardSubcommand::VerifyClaimStatus {
                    repo_root, namespace, run_id, receipt_path, log_path,
                }),
                "preview" | "recover" if crate::fs::is_hex64_lower(&generation)
                    && !receipt_path.trim().is_empty() && !log_path.trim().is_empty() =>
                {
                    Ok(GuardSubcommand::VerifyClaimRecovery {
                        repo_root, namespace, run_id, receipt_path, log_path, generation,
                        preview: action == "preview",
                    })
                }
                _ => Err(fail(
                    "VERIFY_RECOVERY_FAIL: use --action status, or preview|recover with exact --generation, --receipt-path and --log-path",
                    1,
                )),
            }
        }
        "state-backup" => {
            let (mut repo_root, mut namespace) = (".".into(), "ship".into());
            let (mut run_id, mut action, mut archive_dir, mut manifest_sha256, mut quarantine_dir) =
                Default::default();
            let mut private_parent_confirmed = false;
            parse_flags!("STATE_BACKUP_FAIL"; str: {
                "--repo-root" => repo_root,
                "--namespace" => namespace,
                "--run-id" => run_id,
                "--action" => action,
                "--archive-dir" => archive_dir,
                "--manifest-sha256" => manifest_sha256,
                "--quarantine-dir" => quarantine_dir,
            }; bool: { "--private-parent-confirmed" => private_parent_confirmed });
            Ok(GuardSubcommand::StateBackup {
                repo_root,
                namespace,
                run_id,
                action,
                archive_dir,
                manifest_sha256,
                quarantine_dir,
                private_parent_confirmed,
            })
        }
        "resolve-run" => {
            let (mut repo_root, mut namespace) = (".".into(), "ship".into());
            let mut run_id = String::new();
            let mut set_current = false;
            parse_flags!(
                "RESOLVE_FAIL";
                str: {
                    "--repo-root" => repo_root,
                    "--run-id" => run_id,
                    "--namespace" => namespace,
                };
                bool: { "--set-current" => set_current }
            );
            Ok(GuardSubcommand::ResolveRun {
                repo_root,
                run_id,
                namespace,
                set_current,
            })
        }
        "list-runs" => {
            let (mut repo_root, mut namespace) = (".".into(), "ship".into());
            parse_flags!(
                "LIST_FAIL";
                str: { "--repo-root" => repo_root, "--namespace" => namespace }
            );
            Ok(GuardSubcommand::ListRuns {
                repo_root,
                namespace,
            })
        }
        "prune" => {
            let mut repo_root = ".".to_string();
            let mut keep = 10i32;
            let mut namespace = "ship".to_string();
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "PRUNE_FAIL")?;
                    }
                    "--keep" => {
                        let raw = take_val(rest, &mut i, "--keep", iv, "PRUNE_FAIL")?;
                        keep = raw
                            .trim()
                            .parse::<i32>()
                            .map_err(|_| fail("PRUNE_FAIL: --keep must be an integer >= 0", 1))?;
                    }
                    "--namespace" => {
                        namespace = take_val(rest, &mut i, "--namespace", iv, "PRUNE_FAIL")?;
                    }
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail("Usage: b3 guard prune [flags]", 0));
                    }
                    other => {
                        return Err(fail(format!("PRUNE_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::Prune {
                repo_root,
                keep,
                namespace,
            })
        }
        "precommit" => {
            let mut repo_root = ".".to_string();
            let (
                mut allowed_paths,
                mut require_verify_receipt,
                mut ignore_dirty_paths,
                mut expected_cmd,
                mut relevant_paths,
            ) = Default::default();
            let mut required_cases = Vec::new();
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "PRECOMMIT_FAIL")?;
                    }
                    "--allowed-paths" => {
                        allowed_paths =
                            take_val(rest, &mut i, "--allowed-paths", iv, "PRECOMMIT_FAIL")?;
                    }
                    "--require-verify-receipt" => {
                        require_verify_receipt = take_val(
                            rest,
                            &mut i,
                            "--require-verify-receipt",
                            iv,
                            "PRECOMMIT_FAIL",
                        )?;
                    }
                    "--ignore-dirty-paths" => {
                        ignore_dirty_paths =
                            take_val(rest, &mut i, "--ignore-dirty-paths", iv, "PRECOMMIT_FAIL")?;
                    }
                    "--expected-cmd" => {
                        expected_cmd =
                            take_val(rest, &mut i, "--expected-cmd", iv, "PRECOMMIT_FAIL")?;
                    }
                    "--relevant-paths" => {
                        relevant_paths =
                            take_val(rest, &mut i, "--relevant-paths", iv, "PRECOMMIT_FAIL")?;
                    }
                    "--required-case" => {
                        required_cases.push(take_val(
                            rest,
                            &mut i,
                            "--required-case",
                            iv,
                            "PRECOMMIT_FAIL",
                        )?);
                    }
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail("Usage: b3 guard precommit [flags]", 0));
                    }
                    other => {
                        return Err(fail(format!("PRECOMMIT_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::Precommit {
                repo_root,
                allowed_paths,
                require_verify_receipt,
                ignore_dirty_paths,
                expected_cmd,
                relevant_paths,
                required_cases,
            })
        }
        "verify-run" => {
            let mut repo_root = ".".to_string();
            let mut verify_cmd = String::new();
            let mut receipt_path = String::new();
            let mut task_id = String::new();
            let mut scope = String::new();
            let mut relevant_paths = String::new();
            let mut ignore_dirty_paths = String::new();
            let mut log_path = String::new();
            let mut reuse_from = String::new();
            let mut timeout_ms: Option<u64> = None;
            let mut required_cases = Vec::new();
            let mut test_results_format = String::new();
            let mut test_results_file = String::new();
            let mut attempt_id = String::new();
            let mut recoverable_prelaunch = false;
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "VERIFY_RUN_FAIL")?;
                    }
                    "--verify-cmd" => {
                        verify_cmd = take_val(rest, &mut i, "--verify-cmd", iv, "VERIFY_RUN_FAIL")?;
                    }
                    "--receipt-path" => {
                        receipt_path =
                            take_val(rest, &mut i, "--receipt-path", iv, "VERIFY_RUN_FAIL")?;
                    }
                    "--task-id" => {
                        task_id = take_val(rest, &mut i, "--task-id", iv, "VERIFY_RUN_FAIL")?;
                    }
                    "--scope" => {
                        scope = take_val(rest, &mut i, "--scope", iv, "VERIFY_RUN_FAIL")?;
                    }
                    "--relevant-paths" => {
                        relevant_paths =
                            take_val(rest, &mut i, "--relevant-paths", iv, "VERIFY_RUN_FAIL")?;
                    }
                    "--ignore-dirty-paths" => {
                        ignore_dirty_paths =
                            take_val(rest, &mut i, "--ignore-dirty-paths", iv, "VERIFY_RUN_FAIL")?;
                    }
                    "--log-path" => {
                        log_path = take_val(rest, &mut i, "--log-path", iv, "VERIFY_RUN_FAIL")?;
                    }
                    "--reuse-from" => {
                        reuse_from = take_val(rest, &mut i, "--reuse-from", iv, "VERIFY_RUN_FAIL")?;
                    }
                    "--required-case" => {
                        required_cases.push(take_val(
                            rest,
                            &mut i,
                            "--required-case",
                            iv,
                            "VERIFY_RUN_FAIL",
                        )?);
                    }
                    "--test-results-format" => {
                        test_results_format =
                            take_val(rest, &mut i, "--test-results-format", iv, "VERIFY_RUN_FAIL")?;
                    }
                    "--test-results-file" => {
                        test_results_file =
                            take_val(rest, &mut i, "--test-results-file", iv, "VERIFY_RUN_FAIL")?;
                    }
                    "--attempt-id" => {
                        attempt_id = take_val(rest, &mut i, "--attempt-id", iv, "VERIFY_RUN_FAIL")?;
                    }
                    "--recoverable-prelaunch" if iv.is_none() => {
                        recoverable_prelaunch = true;
                    }
                    "--timeout-ms" => {
                        let raw = take_val(rest, &mut i, "--timeout-ms", iv, "VERIFY_RUN_FAIL")?;
                        let parsed = raw.trim().parse::<u64>().map_err(|_| {
                            fail(format!("VERIFY_RUN_FAIL: invalid --timeout-ms '{raw}'"), 1)
                        })?;
                        if parsed > crate::guard::verify::MAX_VERIFY_TIMEOUT_MS {
                            return Err(fail(
                                format!(
                                    "VERIFY_RUN_FAIL: --timeout-ms {parsed} exceeds max {}",
                                    crate::guard::verify::MAX_VERIFY_TIMEOUT_MS
                                ),
                                1,
                            ));
                        }
                        timeout_ms = Some(parsed);
                    }
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail("Usage: b3 guard verify-run [flags] [--recoverable-prelaunch] (Windows inline Parent only; no reuse/required/raw results)", 0));
                    }
                    other => {
                        return Err(fail(
                            format!("VERIFY_RUN_FAIL: unknown option '{other}'"),
                            1,
                        ));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::VerifyRun {
                repo_root,
                verify_cmd,
                receipt_path,
                task_id,
                scope,
                relevant_paths,
                ignore_dirty_paths,
                log_path,
                reuse_from,
                timeout_ms,
                required_cases,
                test_results_format,
                test_results_file,
                attempt_id,
                recoverable_prelaunch,
            })
        }
        "verify-check" => {
            let mut repo_root = ".".to_string();
            let mut receipt_path = String::new();
            let mut expected_cmd = String::new();
            let mut relevant_paths = String::new();
            let mut ignore_dirty_paths = String::new();
            let mut target_commit_sha = String::new();
            let mut has_target_commit_sha = false;
            let mut expected_scope = String::new();
            let mut required_cases = Vec::new();
            let mut attempt_id = String::new();
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "VERIFY_CHECK_FAIL")?;
                    }
                    "--receipt-path" => {
                        receipt_path =
                            take_val(rest, &mut i, "--receipt-path", iv, "VERIFY_CHECK_FAIL")?;
                    }
                    "--expected-cmd" => {
                        expected_cmd =
                            take_val(rest, &mut i, "--expected-cmd", iv, "VERIFY_CHECK_FAIL")?;
                    }
                    "--relevant-paths" => {
                        relevant_paths =
                            take_val(rest, &mut i, "--relevant-paths", iv, "VERIFY_CHECK_FAIL")?;
                    }
                    "--ignore-dirty-paths" => {
                        ignore_dirty_paths = take_val(
                            rest,
                            &mut i,
                            "--ignore-dirty-paths",
                            iv,
                            "VERIFY_CHECK_FAIL",
                        )?;
                    }
                    "--target-commit-sha" => {
                        has_target_commit_sha = true;
                        target_commit_sha =
                            take_val(rest, &mut i, "--target-commit-sha", iv, "VERIFY_CHECK_FAIL")?;
                    }
                    "--expected-scope" => {
                        expected_scope =
                            take_val(rest, &mut i, "--expected-scope", iv, "VERIFY_CHECK_FAIL")?;
                    }
                    "--required-case" => {
                        required_cases.push(take_val(
                            rest,
                            &mut i,
                            "--required-case",
                            iv,
                            "VERIFY_CHECK_FAIL",
                        )?);
                    }
                    "--attempt-id" => {
                        attempt_id =
                            take_val(rest, &mut i, "--attempt-id", iv, "VERIFY_CHECK_FAIL")?;
                    }
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail("Usage: b3 guard verify-check [flags]", 0));
                    }
                    other => {
                        return Err(fail(
                            format!("VERIFY_CHECK_FAIL: unknown option '{other}'"),
                            1,
                        ));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::VerifyCheck {
                repo_root,
                receipt_path,
                expected_cmd,
                relevant_paths,
                ignore_dirty_paths,
                target_commit_sha,
                has_target_commit_sha,
                expected_scope,
                required_cases,
                attempt_id,
            })
        }
        "check-worktree" => {
            let (mut repo_root, mut namespace, mut format) =
                (".".into(), "ship".into(), "compact".into());
            let (mut expected_root, mut expected_base_sha, mut peer_roots, mut run_id) =
                Default::default();
            let (mut require_isolated, mut health) = (false, false);
            parse_flags!(
                "WORKTREE_FAIL";
                str: {
                    "--repo-root" => repo_root,
                    "--expected-root" => expected_root,
                    "--expected-base-sha" => expected_base_sha,
                    "--peer-roots" => peer_roots,
                    "--namespace" => namespace,
                    "--run-id" => run_id,
                };
                bool: {
                    "--require-isolated" => require_isolated,
                    "--health" => health,
                };
                fmt: format
            );
            Ok(GuardSubcommand::CheckWorktree {
                repo_root,
                expected_root,
                expected_base_sha,
                peer_roots,
                require_isolated,
                health,
                namespace,
                run_id,
                format,
            })
        }
        "run-check" => {
            let mut a = RunCheckArgs {
                repo_root: ".".into(),
                namespace: "ship".into(),
                format: "compact".into(),
                ..Default::default()
            };
            parse_flags!(
                "RUN_CHECK_FAIL";
                str: {
                    "--repo-root" => a.repo_root,
                    "--namespace" => a.namespace,
                    "--run-id" => a.run_id,
                    "--baseline-plan" => a.baseline_plan,
                    "--baseline-evidence-index" => a.baseline_evidence_index,
                    "--changed-tasks" => a.changed_tasks,
                    "--changed-reqs" => a.changed_reqs,
                    "--changed-contracts" => a.changed_contracts,
                    "--changed-sources" => a.changed_sources,
                    "--changed-claims" => a.changed_claims,
                    "--changed-paths" => a.changed_paths,
                    "--host-workers" => a.host_workers,
                    "--accept-result" => a.accept_result,
                    "--packet" => a.packet,
                    "--ignore-dirty-paths" => a.ignore_dirty_paths,
                };
                bool: {
                    "--include-worktrees" => a.include_worktrees,
                    "--include-logs" => a.include_logs,
                    "--resume-packet" => a.resume_packet,
                };
                fmt: a.format
            );
            Ok(GuardSubcommand::RunCheck(a))
        }
        "run-dispatch" => {
            let mut a = RunDispatchArgs {
                repo_root: ".".into(),
                namespace: "ship".into(),
                ..Default::default()
            };
            parse_flags!(
                "DISPATCH_FAIL";
                str: {
                    "--repo-root" => a.repo_root,
                    "--namespace" => a.namespace,
                    "--run-id" => a.run_id,
                    "--action" => a.action,
                    "--task-id" => a.task_id,
                    "--agent-id" => a.agent_id,
                    "--plan-version" => a.plan_version,
                    "--fingerprint" => a.fingerprint,
                    "--mode" => a.mode,
                    "--worker-root" => a.worker_root,
                    "--base-sha" => a.base_sha,
                    "--write-paths" => a.write_paths,
                    "--read-paths" => a.read_paths,
                    "--stage" => a.stage,
                    "--outcome" => a.outcome,
                    "--attempt-id" => a.attempt_id,
                };
                bool: {
                    "--host-confirmed" => a.host_confirmed,
                }
            );
            Ok(GuardSubcommand::RunDispatch(a))
        }
        "check-wave" => {
            let mut repo_root = ".".to_string();
            let mut wave_specs = String::new();
            let mut wave_reads = String::new();
            let mut expected_base_sha = String::new();
            let mut max_concurrency = 0i32;
            let mut partition = false;
            let mut protected_paths = String::new();
            let mut check_dirty_scope = false;
            let mut ignore_dirty_paths = String::new();
            let mut active_specs = String::new();
            let mut active_reads = String::new();
            let mut verified_dirty_paths = String::new();
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "WAVE_FAIL")?;
                    }
                    "--wave-specs" => {
                        wave_specs = take_val(rest, &mut i, "--wave-specs", iv, "WAVE_FAIL")?;
                    }
                    "--wave-reads" => {
                        wave_reads = take_val(rest, &mut i, "--wave-reads", iv, "WAVE_FAIL")?;
                    }
                    "--expected-base-sha" => {
                        expected_base_sha =
                            take_val(rest, &mut i, "--expected-base-sha", iv, "WAVE_FAIL")?;
                    }
                    "--max-concurrency" => {
                        let raw = take_val(rest, &mut i, "--max-concurrency", iv, "WAVE_FAIL")?;
                        max_concurrency = parse_max_concurrency(&raw, "WAVE_FAIL")?;
                    }
                    "--partition" if iv.is_none() => partition = true,
                    "--protected-paths" => {
                        protected_paths =
                            take_val(rest, &mut i, "--protected-paths", iv, "WAVE_FAIL")?;
                    }
                    "--check-dirty-scope" if iv.is_none() => check_dirty_scope = true,
                    "--ignore-dirty-paths" => {
                        ignore_dirty_paths =
                            take_val(rest, &mut i, "--ignore-dirty-paths", iv, "WAVE_FAIL")?;
                    }
                    "--active-specs" => {
                        active_specs = take_val(rest, &mut i, "--active-specs", iv, "WAVE_FAIL")?;
                    }
                    "--active-reads" => {
                        active_reads = take_val(rest, &mut i, "--active-reads", iv, "WAVE_FAIL")?;
                    }
                    "--verified-dirty-paths" => {
                        verified_dirty_paths =
                            take_val(rest, &mut i, "--verified-dirty-paths", iv, "WAVE_FAIL")?;
                    }
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail("Usage: b3 guard check-wave [flags]", 0));
                    }
                    other => {
                        return Err(fail(format!("WAVE_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::CheckWave {
                repo_root,
                wave_specs,
                wave_reads,
                expected_base_sha,
                max_concurrency,
                partition,
                protected_paths,
                check_dirty_scope,
                ignore_dirty_paths,
                active_specs,
                active_reads,
                verified_dirty_paths,
            })
        }
        "plan-check" => {
            let mut repo_root = ".".to_string();
            let (
                mut plan_path,
                mut evidence_index,
                mut baseline_plan,
                mut baseline_evidence_index,
                mut verified_outputs,
                mut active_tasks,
                mut completed_tasks,
            ) = Default::default();
            let (
                mut changed_tasks,
                mut changed_reqs,
                mut changed_contracts,
                mut changed_sources,
                mut changed_claims,
                mut changed_paths,
                mut mode,
            ) = Default::default();
            parse_flags!(
                "PLAN_CHECK_FAIL";
                str: {
                    "--plan-path" => plan_path,
                    "--evidence-index" => evidence_index,
                    "--baseline-plan" => baseline_plan,
                    "--baseline-evidence-index" => baseline_evidence_index,
                    "--verified-outputs" => verified_outputs,
                    "--active-tasks" => active_tasks,
                    "--completed-tasks" => completed_tasks,
                    "--changed-tasks" => changed_tasks,
                    "--changed-reqs" => changed_reqs,
                    "--changed-contracts" => changed_contracts,
                    "--changed-sources" => changed_sources,
                    "--changed-claims" => changed_claims,
                    "--changed-paths" => changed_paths,
                    "--mode" => mode,
                    "--repo-root" => repo_root,
                }
            );
            Ok(GuardSubcommand::PlanCheck {
                plan_path,
                evidence_index,
                baseline_plan,
                baseline_evidence_index,
                verified_outputs,
                active_tasks,
                completed_tasks,
                changed_tasks,
                changed_reqs,
                changed_contracts,
                changed_sources,
                changed_claims,
                changed_paths,
                mode,
                repo_root,
            })
        }
        "symbol-check" => {
            let mut repo_root = ".".to_string();
            let (mut base_sha, mut target_ref, mut ignore_dirty_paths) = Default::default();
            parse_flags!(
                "SYMBOL_FAIL";
                str: {
                    "--repo-root" => repo_root,
                    "--base-sha" => base_sha,
                    "--target-ref" => target_ref,
                    "--ignore-dirty-paths" => ignore_dirty_paths,
                }
            );
            Ok(GuardSubcommand::SymbolCheck {
                repo_root,
                base_sha,
                target_ref,
                ignore_dirty_paths,
            })
        }
        "diff-scope" => {
            let mut repo_root = ".".to_string();
            let (mut base_sha, mut prev_sha, mut target_ref, mut ignore_dirty_paths) =
                Default::default();
            parse_flags!(
                "DIFF_SCOPE_FAIL";
                str: {
                    "--repo-root" => repo_root,
                    "--base-sha" => base_sha,
                    "--prev-sha" => prev_sha,
                    "--target-ref" => target_ref,
                    "--ignore-dirty-paths" => ignore_dirty_paths,
                }
            );
            Ok(GuardSubcommand::DiffScope {
                repo_root,
                base_sha,
                prev_sha,
                target_ref,
                ignore_dirty_paths,
            })
        }
        "mechanical-check" => {
            let mut repo_root = ".".to_string();
            let mut base_sha = String::new();
            let mut target_ref = String::new();
            let mut allowed_paths = String::new();
            let mut ignore_dirty_paths = String::new();
            let mut obsoletes = String::new();
            let mut allow_mass_delete = false;
            let mut wave_specs = String::new();
            let mut worker_changes = String::new();
            let mut worker_roots = String::new();
            let mut worker_bases = String::new();
            let mut protected_paths = String::new();
            let mut dirty_digests = String::new();
            let mut has_dirty_digests = false;
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "MECHANICAL_FAIL")?;
                    }
                    "--base-sha" => {
                        base_sha = take_val(rest, &mut i, "--base-sha", iv, "MECHANICAL_FAIL")?;
                    }
                    "--target-ref" => {
                        target_ref = take_val(rest, &mut i, "--target-ref", iv, "MECHANICAL_FAIL")?;
                    }
                    "--allowed-paths" => {
                        allowed_paths =
                            take_val(rest, &mut i, "--allowed-paths", iv, "MECHANICAL_FAIL")?;
                    }
                    "--ignore-dirty-paths" => {
                        ignore_dirty_paths =
                            take_val(rest, &mut i, "--ignore-dirty-paths", iv, "MECHANICAL_FAIL")?;
                    }
                    "--obsoletes" => {
                        obsoletes = take_val(rest, &mut i, "--obsoletes", iv, "MECHANICAL_FAIL")?;
                    }
                    "--allow-mass-delete" if iv.is_none() => allow_mass_delete = true,
                    "--wave-specs" => {
                        wave_specs = take_val(rest, &mut i, "--wave-specs", iv, "MECHANICAL_FAIL")?;
                    }
                    "--worker-changes" => {
                        worker_changes =
                            take_val(rest, &mut i, "--worker-changes", iv, "MECHANICAL_FAIL")?;
                    }
                    "--worker-roots" => {
                        worker_roots =
                            take_val(rest, &mut i, "--worker-roots", iv, "MECHANICAL_FAIL")?;
                    }
                    "--worker-bases" => {
                        worker_bases =
                            take_val(rest, &mut i, "--worker-bases", iv, "MECHANICAL_FAIL")?;
                    }
                    "--protected-paths" => {
                        protected_paths =
                            take_val(rest, &mut i, "--protected-paths", iv, "MECHANICAL_FAIL")?;
                    }
                    "--dirty-digests" => {
                        has_dirty_digests = true;
                        dirty_digests =
                            take_val(rest, &mut i, "--dirty-digests", iv, "MECHANICAL_FAIL")?;
                    }
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail("Usage: b3 guard mechanical-check [flags]", 0));
                    }
                    other => {
                        return Err(fail(
                            format!("MECHANICAL_FAIL: unknown option '{other}'"),
                            1,
                        ));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::MechanicalCheck {
                repo_root,
                base_sha,
                target_ref,
                allowed_paths,
                ignore_dirty_paths,
                obsoletes,
                allow_mass_delete,
                wave_specs,
                worker_changes,
                worker_roots,
                worker_bases,
                protected_paths,
                dirty_digests,
                has_dirty_digests,
            })
        }
        "review-inventory" => {
            let mut repo_root = ".".to_string();
            let mut base_sha = String::new();
            let mut target_ref = String::new();
            let mut ignore_dirty_paths = String::new();
            let mut max_concurrency = 0i32;
            let mut capacity_feasibility = false;
            let mut max_passes = None;
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "INVENTORY_FAIL")?;
                    }
                    "--base-sha" => {
                        base_sha = take_val(rest, &mut i, "--base-sha", iv, "INVENTORY_FAIL")?;
                    }
                    "--target-ref" => {
                        target_ref = take_val(rest, &mut i, "--target-ref", iv, "INVENTORY_FAIL")?;
                    }
                    "--ignore-dirty-paths" => {
                        ignore_dirty_paths =
                            take_val(rest, &mut i, "--ignore-dirty-paths", iv, "INVENTORY_FAIL")?;
                    }
                    "--max-concurrency" => {
                        let raw =
                            take_val(rest, &mut i, "--max-concurrency", iv, "INVENTORY_FAIL")?;
                        max_concurrency = parse_max_concurrency(&raw, "INVENTORY_FAIL")?;
                    }
                    "--capacity-feasibility" if iv.is_none() => capacity_feasibility = true,
                    "--max-passes" => {
                        let raw = take_val(rest, &mut i, "--max-passes", iv, "INVENTORY_FAIL")?;
                        let cap = raw
                            .trim()
                            .parse::<i64>()
                            .ok()
                            .filter(|cap| *cap > 0)
                            .ok_or_else(|| {
                                fail("INVENTORY_FAIL: --max-passes must be a positive integer", 1)
                            })?;
                        max_passes = Some(cap);
                    }
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail("Usage: b3 guard review-inventory [flags] [--capacity-feasibility [--max-passes <positive-integer>]]", 0));
                    }
                    other => {
                        return Err(fail(format!("INVENTORY_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            if capacity_feasibility {
                Ok(GuardSubcommand::ReviewInventoryFeasibility {
                    repo_root,
                    base_sha,
                    target_ref,
                    ignore_dirty_paths,
                    max_concurrency,
                    max_passes,
                })
            } else if max_passes.is_some() {
                Err(fail(
                    "INVENTORY_FAIL: --max-passes requires --capacity-feasibility",
                    1,
                ))
            } else {
                Ok(GuardSubcommand::ReviewInventory {
                    repo_root,
                    base_sha,
                    target_ref,
                    ignore_dirty_paths,
                    max_concurrency,
                })
            }
        }
        "review-ledger" => {
            let mut repo_root = ".".to_string();
            let mut action = String::new();
            let mut ledger_path = String::new();
            let mut base_sha = String::new();
            let mut target_ref = String::new();
            let mut ignore_dirty_paths = String::new();
            let mut max_concurrency = 0i32;
            let mut max_passes: Option<i64> = None;
            let mut unit_id = String::new();
            let mut status = String::new();
            let mut findings = String::new();
            let mut specialists = String::new();
            let mut rationale = String::new();
            let mut receipt_path = String::new();
            let mut cross_unit_status = String::new();
            let mut budget_status = String::new();
            let mut review_independence = String::new();
            let mut bugbot_status = String::new();
            let mut bugbot_scope = String::new();
            let mut bugbot_dispatch_id = String::new();
            let mut behavioral_coverage = String::new();
            let mut final_review_status = String::new();
            let mut passes_used: Option<i64> = None;
            let mut force = false;
            let mut idempotent = false;
            let mut proposal_sha256 = String::new();
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "LEDGER_FAIL")?;
                    }
                    "--action" => {
                        action = take_val(rest, &mut i, "--action", iv, "LEDGER_FAIL")?;
                    }
                    "--ledger-path" => {
                        ledger_path = take_val(rest, &mut i, "--ledger-path", iv, "LEDGER_FAIL")?;
                    }
                    "--base-sha" => {
                        base_sha = take_val(rest, &mut i, "--base-sha", iv, "LEDGER_FAIL")?;
                    }
                    "--target-ref" => {
                        target_ref = take_val(rest, &mut i, "--target-ref", iv, "LEDGER_FAIL")?;
                    }
                    "--ignore-dirty-paths" => {
                        ignore_dirty_paths =
                            take_val(rest, &mut i, "--ignore-dirty-paths", iv, "LEDGER_FAIL")?;
                    }
                    "--max-concurrency" => {
                        let raw = take_val(rest, &mut i, "--max-concurrency", iv, "LEDGER_FAIL")?;
                        max_concurrency = parse_max_concurrency(&raw, "LEDGER_FAIL")?;
                    }
                    "--max-passes" => {
                        let raw = take_val(rest, &mut i, "--max-passes", iv, "LEDGER_FAIL")?;
                        let v = raw.trim().parse::<i64>().map_err(|_| {
                            fail("LEDGER_FAIL: --max-passes must be a positive integer", 1)
                        })?;
                        max_passes = Some(v);
                    }
                    "--unit-id" => {
                        unit_id = take_val(rest, &mut i, "--unit-id", iv, "LEDGER_FAIL")?;
                    }
                    "--status" => {
                        status = take_val(rest, &mut i, "--status", iv, "LEDGER_FAIL")?;
                    }
                    "--findings" => {
                        findings = take_val(rest, &mut i, "--findings", iv, "LEDGER_FAIL")?;
                    }
                    "--specialists" => {
                        specialists = take_val(rest, &mut i, "--specialists", iv, "LEDGER_FAIL")?;
                    }
                    "--rationale" => {
                        rationale = take_val(rest, &mut i, "--rationale", iv, "LEDGER_FAIL")?;
                    }
                    "--receipt-path" => {
                        receipt_path = take_val(rest, &mut i, "--receipt-path", iv, "LEDGER_FAIL")?;
                    }
                    "--cross-unit-status" => {
                        cross_unit_status =
                            take_val(rest, &mut i, "--cross-unit-status", iv, "LEDGER_FAIL")?;
                    }
                    "--budget-status" => {
                        budget_status =
                            take_val(rest, &mut i, "--budget-status", iv, "LEDGER_FAIL")?;
                    }
                    "--review-independence" => {
                        review_independence =
                            take_val(rest, &mut i, "--review-independence", iv, "LEDGER_FAIL")?;
                    }
                    "--bugbot-status" => {
                        bugbot_status =
                            take_val(rest, &mut i, "--bugbot-status", iv, "LEDGER_FAIL")?;
                    }
                    "--bugbot-scope" => {
                        bugbot_scope = take_val(rest, &mut i, "--bugbot-scope", iv, "LEDGER_FAIL")?;
                    }
                    "--bugbot-dispatch-id" => {
                        bugbot_dispatch_id =
                            take_val(rest, &mut i, "--bugbot-dispatch-id", iv, "LEDGER_FAIL")?;
                    }
                    "--behavioral-coverage" => {
                        behavioral_coverage =
                            take_val(rest, &mut i, "--behavioral-coverage", iv, "LEDGER_FAIL")?;
                    }
                    "--final-review-status" => {
                        final_review_status =
                            take_val(rest, &mut i, "--final-review-status", iv, "LEDGER_FAIL")?;
                    }
                    "--passes-used" => {
                        let raw = take_val(rest, &mut i, "--passes-used", iv, "LEDGER_FAIL")?;
                        let v = raw.trim().parse::<i64>().map_err(|_| {
                            fail("LEDGER_FAIL: --passes-used must be non-negative", 1)
                        })?;
                        passes_used = Some(v);
                    }
                    "--force" if iv.is_none() => force = true,
                    "--idempotent" if iv.is_none() => idempotent = true,
                    "--proposal-sha256" => {
                        proposal_sha256 =
                            take_val(rest, &mut i, "--proposal-sha256", iv, "LEDGER_FAIL")?;
                    }
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail("Usage: b3 guard review-ledger [flags]", 0));
                    }
                    other => {
                        return Err(fail(format!("LEDGER_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::ReviewLedger {
                repo_root,
                action,
                ledger_path,
                base_sha,
                target_ref,
                ignore_dirty_paths,
                max_concurrency,
                max_passes,
                unit_id,
                status,
                findings,
                specialists,
                rationale,
                receipt_path,
                cross_unit_status,
                budget_status,
                review_independence,
                bugbot_status,
                bugbot_scope,
                bugbot_dispatch_id,
                behavioral_coverage,
                final_review_status,
                passes_used,
                force,
                idempotent,
                proposal_sha256,
            })
        }
        "context-cache" => {
            let mut repo_root = ".".to_string();
            let mut action = String::new();
            let mut cache_path = String::new();
            let mut scope_id = String::new();
            let mut anchor_paths = String::new();
            let mut scope_paths = String::new();
            let mut graph_index_sha = String::new();
            let mut summary_ref = String::new();
            let mut ignore_dirty_paths = String::new();
            let mut reuse_from: Option<String> = None;
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "CONTEXT_ERROR")?;
                    }
                    "--action" => {
                        action = take_val(rest, &mut i, "--action", iv, "CONTEXT_ERROR")?;
                    }
                    "--cache-path" => {
                        cache_path = take_val(rest, &mut i, "--cache-path", iv, "CONTEXT_ERROR")?;
                    }
                    "--scope-id" => {
                        scope_id = take_val(rest, &mut i, "--scope-id", iv, "CONTEXT_ERROR")?;
                    }
                    "--anchor-paths" => {
                        anchor_paths =
                            take_val(rest, &mut i, "--anchor-paths", iv, "CONTEXT_ERROR")?;
                    }
                    "--scope-paths" => {
                        scope_paths = take_val(rest, &mut i, "--scope-paths", iv, "CONTEXT_ERROR")?;
                    }
                    "--graph-index-sha" => {
                        graph_index_sha =
                            take_val(rest, &mut i, "--graph-index-sha", iv, "CONTEXT_ERROR")?;
                    }
                    "--summary-ref" => {
                        summary_ref = take_val(rest, &mut i, "--summary-ref", iv, "CONTEXT_ERROR")?;
                    }
                    "--ignore-dirty-paths" => {
                        ignore_dirty_paths =
                            take_val(rest, &mut i, "--ignore-dirty-paths", iv, "CONTEXT_ERROR")?;
                    }
                    "--reuse-from" => {
                        reuse_from =
                            Some(take_val(rest, &mut i, "--reuse-from", iv, "CONTEXT_ERROR")?);
                    }
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail("Usage: b3 guard context-cache [flags]", 0));
                    }
                    other => {
                        return Err(fail(format!("CONTEXT_ERROR: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::ContextCache {
                repo_root,
                action,
                cache_path,
                scope_id,
                anchor_paths,
                scope_paths,
                graph_index_sha,
                summary_ref,
                ignore_dirty_paths,
                reuse_from,
            })
        }
        "evidence-check" => {
            let mut repo_root = ".".to_string();
            let (mut source_paths, mut manifest_path) = Default::default();
            let mut write_manifest = false;
            parse_flags!(
                "EVIDENCE_MISSING";
                str: {
                    "--repo-root" => repo_root,
                    "--source-paths" => source_paths,
                    "--manifest-path" => manifest_path,
                };
                bool: { "--write-manifest" => write_manifest }
            );
            Ok(GuardSubcommand::EvidenceCheck {
                repo_root,
                source_paths,
                manifest_path,
                write_manifest,
            })
        }
        "merge-policy-check" => {
            let mut repo_root = ".".to_string();
            let mut policy_path = String::new();
            let mut pr_state: Option<String> = None;
            let mut ci_status: Option<String> = None;
            let mut review_status: Option<String> = None;
            let mut blocking_findings = 0i32;
            let mut governance_status = "CLEAR".to_string();
            let mut changed_paths = String::new();
            let mut post_merge = false;
            let mut merged_sha = String::new();
            let mut main_ref = String::new();
            let mut target_ref = String::new();
            let mut authority_ref = String::new();
            let mut base_sha = String::new();
            let mut head_sha = String::new();
            let mut ledger_path = String::new();
            let mut receipt_path = String::new();
            let mut ignore_dirty_paths = String::new();
            let mut pr_number = String::new();
            let mut repo = String::new();
            let mut target_branch = String::new();
            let mut local_only = false;
            let mut require_remote_ci = false;
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "MERGE_BLOCKED")?;
                    }
                    "--policy-path" => {
                        policy_path = take_val(rest, &mut i, "--policy-path", iv, "MERGE_BLOCKED")?;
                    }
                    "--pr-state" => {
                        pr_state = Some(take_val(rest, &mut i, "--pr-state", iv, "MERGE_BLOCKED")?);
                    }
                    "--ci-status" => {
                        ci_status =
                            Some(take_val(rest, &mut i, "--ci-status", iv, "MERGE_BLOCKED")?);
                    }
                    "--review-status" => {
                        review_status = Some(take_val(
                            rest,
                            &mut i,
                            "--review-status",
                            iv,
                            "MERGE_BLOCKED",
                        )?);
                    }
                    "--blocking-findings" => {
                        let raw =
                            take_val(rest, &mut i, "--blocking-findings", iv, "MERGE_BLOCKED")?;
                        blocking_findings = raw.trim().parse::<i32>().map_err(|_| {
                            fail(format!("MERGE_BLOCKED: invalid_blocking_findings={raw}"), 1)
                        })?;
                    }
                    "--governance-status" => {
                        governance_status =
                            take_val(rest, &mut i, "--governance-status", iv, "MERGE_BLOCKED")?;
                    }
                    "--changed-paths" => {
                        changed_paths =
                            take_val(rest, &mut i, "--changed-paths", iv, "MERGE_BLOCKED")?;
                    }
                    "--post-merge" if iv.is_none() => post_merge = true,
                    "--merged-sha" => {
                        merged_sha = take_val(rest, &mut i, "--merged-sha", iv, "MERGE_BLOCKED")?;
                    }
                    "--main-ref" => {
                        main_ref = take_val(rest, &mut i, "--main-ref", iv, "MERGE_BLOCKED")?;
                    }
                    "--target-ref" => {
                        target_ref = take_val(rest, &mut i, "--target-ref", iv, "MERGE_BLOCKED")?;
                    }
                    "--authority-ref" => {
                        authority_ref =
                            take_val(rest, &mut i, "--authority-ref", iv, "MERGE_BLOCKED")?;
                    }
                    "--base-sha" => {
                        base_sha = take_val(rest, &mut i, "--base-sha", iv, "MERGE_BLOCKED")?;
                    }
                    "--head-sha" => {
                        head_sha = take_val(rest, &mut i, "--head-sha", iv, "MERGE_BLOCKED")?;
                    }
                    "--ledger-path" => {
                        ledger_path = take_val(rest, &mut i, "--ledger-path", iv, "MERGE_BLOCKED")?;
                    }
                    "--receipt-path" => {
                        receipt_path =
                            take_val(rest, &mut i, "--receipt-path", iv, "MERGE_BLOCKED")?;
                    }
                    "--ignore-dirty-paths" => {
                        ignore_dirty_paths =
                            take_val(rest, &mut i, "--ignore-dirty-paths", iv, "MERGE_BLOCKED")?;
                    }
                    "--pr-number" => {
                        pr_number = take_val(rest, &mut i, "--pr-number", iv, "MERGE_BLOCKED")?;
                    }
                    "--repo" => {
                        repo = take_val(rest, &mut i, "--repo", iv, "MERGE_BLOCKED")?;
                    }
                    "--target-branch" => {
                        target_branch =
                            take_val(rest, &mut i, "--target-branch", iv, "MERGE_BLOCKED")?;
                    }
                    "--local-only" if iv.is_none() => local_only = true,
                    "--require-remote-ci" if iv.is_none() => require_remote_ci = true,
                    "-h" | "--help" if iv.is_none() => {
                        return Err(fail("Usage: b3 guard merge-policy-check [flags]", 0));
                    }
                    other => {
                        return Err(fail(format!("MERGE_BLOCKED: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::MergePolicyCheck {
                repo_root,
                policy_path,
                pr_state,
                ci_status,
                review_status,
                blocking_findings,
                governance_status,
                changed_paths,
                post_merge,
                merged_sha,
                main_ref,
                target_ref,
                authority_ref,
                base_sha,
                head_sha,
                ledger_path,
                receipt_path,
                ignore_dirty_paths,
                pr_number,
                repo,
                target_branch,
                local_only,
                require_remote_ci,
            })
        }
        other => Err(fail(
            format!("GUARD_FAIL: unknown guard subcommand '{other}'"),
            1,
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_args, Command, GuardSubcommand, RunCheckArgs, RunDispatchArgs};

    fn to_args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parse_check_wave_and_mechanical_check_continuous_flags() {
        let parsed = parse_args(&to_args(&[
            "guard",
            "check-wave",
            "--wave-specs",
            "T2=src/b.rs",
            "--active-specs=T1=src/a.rs",
            "--active-reads",
            "T1=src/common.rs",
            "--verified-dirty-paths",
            "src/done.rs",
            "--partition",
        ]))
        .expect("parse check-wave");

        match parsed {
            Command::Guard(GuardSubcommand::CheckWave {
                wave_specs,
                active_specs,
                active_reads,
                verified_dirty_paths,
                partition,
                ..
            }) => {
                assert_eq!(wave_specs, "T2=src/b.rs");
                assert_eq!(active_specs, "T1=src/a.rs");
                assert_eq!(active_reads, "T1=src/common.rs");
                assert_eq!(verified_dirty_paths, "src/done.rs");
                assert!(partition);
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let err_wave = parse_args(&to_args(&["guard", "check-wave", "--bogus"])).unwrap_err();
        assert_eq!(err_wave.code, 1);
        assert!(err_wave
            .message
            .starts_with("WAVE_FAIL: unknown option '--bogus'"));

        let parsed_mc = parse_args(&to_args(&[
            "guard",
            "mechanical-check",
            "--wave-specs",
            "T1=src/a.rs",
            "--worker-roots",
            "T1=/tmp/wt1",
            "--worker-bases=T1=0123456789abcdef0123456789abcdef01234567",
        ]))
        .expect("parse mechanical-check --worker-bases");

        match parsed_mc {
            Command::Guard(GuardSubcommand::MechanicalCheck {
                wave_specs,
                worker_roots,
                worker_bases,
                ..
            }) => {
                assert_eq!(wave_specs, "T1=src/a.rs");
                assert_eq!(worker_roots, "T1=/tmp/wt1");
                assert_eq!(worker_bases, "T1=0123456789abcdef0123456789abcdef01234567");
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn parse_config_commands_and_routing_flags() {
        let show = parse_args(&to_args(&[
            "config",
            "show",
            "--sources",
            "--json",
            "--override",
            "parallel.max_concurrency=8",
        ]))
        .expect("parse config show");
        match show {
            Command::Config(cfg) => {
                assert_eq!(cfg.action, "show");
                assert!(cfg.sources);
                assert!(cfg.json);
                assert_eq!(
                    cfg.overrides,
                    vec![("parallel.max_concurrency".to_string(), "8".to_string())]
                );
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let set = parse_args(&to_args(&[
            "config",
            "set",
            "parallel.execution_mode",
            "sequential",
            "--scope",
            "project",
            "--dry-run",
        ]))
        .expect("parse config set");
        match set {
            Command::Config(cfg) => {
                assert_eq!(cfg.action, "set");
                assert_eq!(cfg.key.as_deref(), Some("parallel.execution_mode"));
                assert_eq!(cfg.value.as_deref(), Some("sequential"));
                assert_eq!(cfg.scope.as_deref(), Some("project"));
                assert!(cfg.dry_run);
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let route = parse_args(&to_args(&[
            "config",
            "get",
            "--route",
            "b3-reviewer",
            "--complexity=high",
            "--risk",
            "HIGH",
            "--host",
            "codex",
            "--escalations",
            "1",
            "--trigger",
            "complexity_increase",
        ]))
        .expect("parse config get --route");
        match route {
            Command::Config(cfg) => {
                assert_eq!(cfg.action, "get");
                assert_eq!(cfg.route_role.as_deref(), Some("b3-reviewer"));
                assert_eq!(cfg.route_complexity.as_deref(), Some("high"));
                assert_eq!(cfg.route_risk.as_deref(), Some("HIGH"));
                assert_eq!(cfg.route_host.as_deref(), Some("codex"));
                assert_eq!(cfg.route_escalations, 1);
                assert_eq!(cfg.route_trigger.as_deref(), Some("complexity_increase"));
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let vr = parse_args(&to_args(&[
            "guard",
            "verify-run",
            "--verify-cmd",
            "cargo test",
            "--receipt-path",
            ".b3/ship/verify/t1.verify",
            "--scope",
            "full",
            "--reuse-from",
            ".b3/ship/verify/base.verify,self",
        ]))
        .expect("parse verify-run --reuse-from");
        match vr {
            Command::Guard(GuardSubcommand::VerifyRun {
                scope,
                reuse_from,
                timeout_ms,
                ..
            }) => {
                assert_eq!(scope, "full");
                assert_eq!(reuse_from, ".b3/ship/verify/base.verify,self");
                assert_eq!(timeout_ms, None);
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let vr_timeout = parse_args(&to_args(&[
            "guard",
            "verify-run",
            "--verify-cmd",
            "cargo test",
            "--receipt-path",
            ".b3/ship/verify/t1.verify",
            "--timeout-ms",
            "5000",
        ]))
        .expect("parse verify-run --timeout-ms 5000");
        match vr_timeout {
            Command::Guard(GuardSubcommand::VerifyRun { timeout_ms, .. }) => {
                assert_eq!(timeout_ms, Some(5000));
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let vr_unbounded = parse_args(&to_args(&[
            "guard",
            "verify-run",
            "--verify-cmd",
            "cargo test",
            "--receipt-path",
            ".b3/ship/verify/t1.verify",
            "--timeout-ms=0",
        ]))
        .expect("parse verify-run --timeout-ms=0");
        match vr_unbounded {
            Command::Guard(GuardSubcommand::VerifyRun { timeout_ms, .. }) => {
                assert_eq!(timeout_ms, Some(0));
            }
            other => panic!("unexpected command: {other:?}"),
        }

        assert!(parse_args(&to_args(&["guard", "verify-run", "--timeout-ms", "abc",])).is_err());
        assert!(parse_args(&to_args(&[
            "guard",
            "verify-run",
            "--timeout-ms",
            "86400001",
        ]))
        .is_err());

        let vc = parse_args(&to_args(&[
            "guard",
            "verify-check",
            "--receipt-path",
            ".b3/ship/verify/t1.verify",
            "--expected-scope=full",
        ]))
        .expect("parse verify-check --expected-scope");
        match vc {
            Command::Guard(GuardSubcommand::VerifyCheck { expected_scope, .. }) => {
                assert_eq!(expected_scope, "full");
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let fp_ext = parse_args(&to_args(&[
            "guard",
            "fingerprint",
            "--scope",
            "src/a.rs",
            "--criteria",
            "AC1",
            "--reqs",
            "REQ1",
            "--interfaces",
            "Produces: fn a()",
            "--watched-paths",
            "Cargo.toml",
        ]))
        .expect("parse extended fingerprint");
        match fp_ext {
            Command::Guard(GuardSubcommand::Fingerprint {
                reqs,
                interfaces,
                watched_paths,
                ..
            }) => {
                assert_eq!(reqs, vec!["REQ1"]);
                assert_eq!(interfaces, vec!["Produces: fn a()"]);
                assert_eq!(watched_paths, vec!["Cargo.toml"]);
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let pc = parse_args(&to_args(&[
            "guard",
            "plan-check",
            "--plan-path",
            "master-plan.md",
            "--verified-outputs",
            "T001=integrated",
        ]))
        .expect("parse plan-check");
        match pc {
            Command::Guard(GuardSubcommand::PlanCheck {
                plan_path,
                verified_outputs,
                ..
            }) => {
                assert_eq!(plan_path, "master-plan.md");
                assert_eq!(verified_outputs, "T001=integrated");
            }
            other => panic!("unexpected command: {other:?}"),
        }
        assert!(parse_args(&to_args(&[
            "guard",
            "plan-check",
            "--plan-path",
            "master-plan.md",
            "--admit",
        ]))
        .is_err());
    }

    #[test]
    fn parse_check_worktree_health_and_run_intelligence_flags() {
        let parse = |items: &[&str]| parse_args(&to_args(items));
        let assert_err = |items: &[&str], prefix: &str| {
            let err = parse(items).unwrap_err();
            assert_eq!(err.code, 1);
            assert!(err.message.starts_with(prefix), "got: {}", err.message);
        };
        let wt = |repo_root: &str,
                  expected_root: &str,
                  expected_base_sha: &str,
                  peer_roots: &str,
                  require_isolated: bool,
                  health: bool,
                  namespace: &str,
                  run_id: &str,
                  format: &str| {
            Command::Guard(GuardSubcommand::CheckWorktree {
                repo_root: repo_root.into(),
                expected_root: expected_root.into(),
                expected_base_sha: expected_base_sha.into(),
                peer_roots: peer_roots.into(),
                require_isolated,
                health,
                namespace: namespace.into(),
                run_id: run_id.into(),
                format: format.into(),
            })
        };
        let rc_default = || RunCheckArgs {
            repo_root: ".".into(),
            namespace: "ship".into(),
            format: "compact".into(),
            ..Default::default()
        };
        let rd_default = || RunDispatchArgs {
            repo_root: ".".into(),
            namespace: "ship".into(),
            ..Default::default()
        };

        assert_eq!(
            parse(&["guard", "check-worktree"]).expect("parse check-worktree defaults"),
            wt(".", "", "", "", false, false, "ship", "", "compact")
        );
        assert_eq!(
            parse(&[
                "guard",
                "check-worktree",
                "--repo-root",
                "/tmp/repo",
                "--expected-root=/tmp/wt1",
                "--expected-base-sha",
                "abc123",
                "--peer-roots",
                "/tmp/wt2",
                "--require-isolated",
                "--health",
                "--namespace",
                "research",
                "--run-id=2026-run",
                "--json",
            ])
            .expect("parse check-worktree --health --json"),
            wt(
                "/tmp/repo",
                "/tmp/wt1",
                "abc123",
                "/tmp/wt2",
                true,
                true,
                "research",
                "2026-run",
                "json"
            )
        );
        assert_eq!(
            parse(&["guard", "check-worktree", "--health", "--format=compact"])
                .expect("parse check-worktree --format=compact"),
            wt(".", "", "", "", false, true, "ship", "", "compact")
        );
        assert_err(
            &["guard", "check-worktree", "--format", "yaml"],
            "WORKTREE_FAIL:",
        );
        assert_err(
            &["guard", "check-worktree", "--bogus"],
            "WORKTREE_FAIL: unknown option '--bogus'",
        );

        assert_eq!(
            parse(&["guard", "run-check"]).expect("parse run-check defaults"),
            Command::Guard(GuardSubcommand::RunCheck(rc_default()))
        );
        assert_eq!(
            parse(&[
                "guard",
                "run-check",
                "--repo-root",
                "/tmp/repo",
                "--namespace",
                "ship",
                "--run-id",
                "r1",
                "--baseline-plan",
                "base-plan.md",
                "--baseline-evidence-index",
                "base-ev.json",
                "--changed-tasks",
                "T1,T2",
                "--changed-reqs",
                "R1",
                "--changed-contracts",
                "C1",
                "--changed-sources",
                "S1",
                "--changed-claims",
                "CL1",
                "--changed-paths",
                "src/a.rs",
                "--host-workers",
                "w1",
                "--accept-result",
                "T1=ok",
                "--packet",
                "resume",
                "--include-worktrees",
                "--include-logs",
                "--ignore-dirty-paths",
                ".b3/",
                "--format",
                "json",
            ])
            .expect("parse run-check full"),
            Command::Guard(GuardSubcommand::RunCheck(RunCheckArgs {
                repo_root: "/tmp/repo".into(),
                namespace: "ship".into(),
                run_id: "r1".into(),
                baseline_plan: "base-plan.md".into(),
                baseline_evidence_index: "base-ev.json".into(),
                changed_tasks: "T1,T2".into(),
                changed_reqs: "R1".into(),
                changed_contracts: "C1".into(),
                changed_sources: "S1".into(),
                changed_claims: "CL1".into(),
                changed_paths: "src/a.rs".into(),
                host_workers: "w1".into(),
                accept_result: "T1=ok".into(),
                packet: "resume".into(),
                include_worktrees: true,
                include_logs: true,
                resume_packet: false,
                ignore_dirty_paths: ".b3/".into(),
                format: "json".into(),
            }))
        );
        assert_eq!(
            parse(&["guard", "run-check", "--json"]).expect("run-check --json"),
            Command::Guard(GuardSubcommand::RunCheck(RunCheckArgs {
                format: "json".into(),
                ..rc_default()
            }))
        );
        assert_eq!(
            parse(&["guard", "run-check", "--resume-packet"]).expect("run-check --resume-packet"),
            Command::Guard(GuardSubcommand::RunCheck(RunCheckArgs {
                resume_packet: true,
                ..rc_default()
            }))
        );
        assert_eq!(
            parse(&["guard", "run-check", "--resume-packet", "--json"])
                .expect("run-check --resume-packet --json"),
            Command::Guard(GuardSubcommand::RunCheck(RunCheckArgs {
                resume_packet: true,
                format: "json".into(),
                ..rc_default()
            }))
        );
        assert_err(&["guard", "run-check", "--format=xml"], "RUN_CHECK_FAIL:");
        assert_err(
            &["guard", "run-check", "--bogus"],
            "RUN_CHECK_FAIL: unknown option '--bogus'",
        );

        assert_eq!(
            parse(&["guard", "run-dispatch"]).expect("parse run-dispatch defaults"),
            Command::Guard(GuardSubcommand::RunDispatch(rd_default()))
        );
        assert_eq!(
            parse(&[
                "guard",
                "run-dispatch",
                "--repo-root",
                "/tmp/repo",
                "--namespace=ship",
                "--run-id",
                "r1",
                "--action",
                "admit",
                "--task-id",
                "T1",
                "--agent-id",
                "worker-1",
                "--plan-version",
                "v2",
                "--fingerprint",
                "fp123",
                "--mode",
                "worktree",
                "--worker-root",
                "/tmp/wt1",
                "--base-sha",
                "deadbeef",
                "--write-paths",
                "src/cli.rs",
                "--read-paths",
                "src/lib.rs",
                "--stage",
                "execute",
                "--host-confirmed",
                "--outcome",
                "PASS",
            ])
            .expect("parse run-dispatch full"),
            Command::Guard(GuardSubcommand::RunDispatch(RunDispatchArgs {
                repo_root: "/tmp/repo".into(),
                namespace: "ship".into(),
                run_id: "r1".into(),
                action: "admit".into(),
                task_id: "T1".into(),
                agent_id: "worker-1".into(),
                plan_version: "v2".into(),
                fingerprint: "fp123".into(),
                mode: "worktree".into(),
                worker_root: "/tmp/wt1".into(),
                base_sha: "deadbeef".into(),
                write_paths: "src/cli.rs".into(),
                read_paths: "src/lib.rs".into(),
                stage: "execute".into(),
                host_confirmed: true,
                outcome: "PASS".into(),
                attempt_id: String::new(),
            }))
        );
        assert_err(
            &["guard", "run-dispatch", "--bogus"],
            "DISPATCH_FAIL: unknown option '--bogus'",
        );
        assert_eq!(
            parse_args(&to_args(&[
                "guard",
                "resolve-run",
                "--repo-root",
                "/tmp/repo",
                "--run-id",
                "r1",
                "--set-current",
            ]))
            .expect("parse resolve-run --set-current"),
            Command::Guard(GuardSubcommand::ResolveRun {
                repo_root: "/tmp/repo".into(),
                run_id: "r1".into(),
                namespace: "ship".into(),
                set_current: true,
            })
        );
        assert_err(
            &["guard", "resolve-run", "--set-current=false"],
            "RESOLVE_FAIL: unknown option '--set-current'",
        );

        let help = super::help_text();
        assert!(help.contains("run-check"));
        assert!(help.contains("run-dispatch"));
        assert!(help.contains("--health"));
    }

    #[test]
    fn parse_context_cache_reuse_from() {
        let parse = |items: &[&str]| parse_args(&to_args(items));
        assert_eq!(
            parse(&[
                "guard",
                "context-cache",
                "--action",
                "check",
                "--reuse-from",
                "/state/r1/ctx/a.ctx,/state/r2/ctx/b.ctx",
                "--scope-id",
                "s1",
            ])
            .expect("parse context-cache --reuse-from"),
            Command::Guard(GuardSubcommand::ContextCache {
                repo_root: ".".into(),
                action: "check".into(),
                cache_path: String::new(),
                scope_id: "s1".into(),
                anchor_paths: String::new(),
                scope_paths: String::new(),
                graph_index_sha: String::new(),
                summary_ref: String::new(),
                ignore_dirty_paths: String::new(),
                reuse_from: Some("/state/r1/ctx/a.ctx,/state/r2/ctx/b.ctx".into()),
            })
        );
        assert_eq!(
            parse(&[
                "guard",
                "context-cache",
                "--action=check",
                "--cache-path",
                "/state/r2/ctx/c.ctx",
                "--reuse-from=/state/r1/ctx/a.ctx",
            ])
            .expect("parse context-cache --reuse-from="),
            Command::Guard(GuardSubcommand::ContextCache {
                repo_root: ".".into(),
                action: "check".into(),
                cache_path: "/state/r2/ctx/c.ctx".into(),
                scope_id: String::new(),
                anchor_paths: String::new(),
                scope_paths: String::new(),
                graph_index_sha: String::new(),
                summary_ref: String::new(),
                ignore_dirty_paths: String::new(),
                reuse_from: Some("/state/r1/ctx/a.ctx".into()),
            })
        );
        assert_eq!(
            parse(&[
                "guard",
                "context-cache",
                "--action",
                "check",
                "--cache-path",
                "/state/r1/ctx/a.ctx",
            ])
            .expect("parse context-cache without --reuse-from"),
            Command::Guard(GuardSubcommand::ContextCache {
                repo_root: ".".into(),
                action: "check".into(),
                cache_path: "/state/r1/ctx/a.ctx".into(),
                scope_id: String::new(),
                anchor_paths: String::new(),
                scope_paths: String::new(),
                graph_index_sha: String::new(),
                summary_ref: String::new(),
                ignore_dirty_paths: String::new(),
                reuse_from: None,
            })
        );
        let err = parse(&[
            "guard",
            "context-cache",
            "--action",
            "check",
            "--reuse-from",
        ])
        .unwrap_err();
        assert_eq!(err.code, 1);
        assert_eq!(err.message, "CONTEXT_ERROR: missing value for --reuse-from");
    }

    #[test]
    fn parses_typed_pr_subcommands_and_consistent_help_flags() {
        use super::{PrGithubAction, PrSubcommand};

        let parsed = parse_args(&to_args(&[
            "pr",
            "reply",
            "--repo",
            "acme/demo",
            "--pr=42",
            "--authorize-write",
            "--draft",
        ]))
        .expect("parse pr reply");
        match parsed {
            Command::Pr(PrSubcommand::Github { subcommand, flags }) => {
                assert_eq!(subcommand, PrGithubAction::Reply);
                assert_eq!(flags.str_opt("repo"), Some("acme/demo"));
                assert_eq!(flags.str_opt("pr"), Some("42"));
                assert!(flags.bool_flag("authorize-write"));
                assert!(flags.bool_flag("draft"));
            }
            other => panic!("unexpected parsed command: {other:?}"),
        }

        let bad = parse_args(&to_args(&["pr", "fetch", "--unknown-flag"])).unwrap_err();
        assert_eq!(bad.code, 1);
        assert!(bad.message.contains("PR_INVALID_ARGS"), "{}", bad.message);

        let verify_missing = parse_args(&to_args(&["pr", "verify", "--mode"])).unwrap_err();
        assert_eq!(verify_missing.code, 1);
        assert_eq!(
            verify_missing.message,
            "GH_VERIFY_ERROR: missing value for --mode"
        );

        for help_cmd in [
            &["config", "--help"][..],
            &["config", "get", "-h"][..],
            &["context", "--help"][..],
            &["context", "measure", "-h"][..],
            &["install", "--help"][..],
            &["install", "product", "--help"][..],
            &["pr", "--help"][..],
            &["pr", "verify", "--help"][..],
            &["pr", "resolve", "-h"][..],
            &["guard", "--help"][..],
            &["guard", "precommit", "--help"][..],
            &["guard", "merge-policy-check", "-h"][..],
        ] {
            let err = parse_args(&to_args(help_cmd)).unwrap_err();
            assert_eq!(err.code, 0, "help should exit 0 for {help_cmd:?}");
            assert!(
                err.message.contains("Usage: b3") || err.message.contains("SUBCOMMANDS:"),
                "unexpected help message for {help_cmd:?}: {}",
                err.message
            );
        }
    }
}
