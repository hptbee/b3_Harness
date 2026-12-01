use crate::error::{fail, B3Error};
use crate::guard::wave::MAX_CONCURRENCY_LIMIT;

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)]
pub enum Command {
    Version,
    Help,
    ContextMeasure {
        repo_root: String,
        strict: bool,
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
        subcommand: String,
        args: Vec<String>,
    },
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
    RunCheck {
        repo_root: String,
        namespace: String,
        run_id: String,
        baseline_plan: String,
        baseline_evidence_index: String,
        changed_tasks: String,
        changed_reqs: String,
        changed_contracts: String,
        changed_sources: String,
        changed_claims: String,
        changed_paths: String,
        host_workers: String,
        accept_result: String,
        packet: String,
        include_worktrees: bool,
        include_logs: bool,
        ignore_dirty_paths: String,
        format: String,
    },
    RunDispatch {
        repo_root: String,
        namespace: String,
        run_id: String,
        action: String,
        task_id: String,
        agent_id: String,
        plan_version: String,
        fingerprint: String,
        mode: String,
        worker_root: String,
        base_sha: String,
        write_paths: String,
        read_paths: String,
        stage: String,
        host_confirmed: bool,
        outcome: String,
    },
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
        passes_used: Option<i64>,
        force: bool,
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
b3 - B3 AI Engineering deterministic native core

USAGE:
  b3 --version | --help
  b3 context measure [--repo-root <path>] [--strict]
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
  verify-run        Execute verification command and write b3-verify-v1 receipt (--timeout-ms <ms>, 0=unbounded; default 600000)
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
  new-run           Create a timestamped run directory under ~/.b3/state and update current pointer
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
                "--sources" if iv.is_none() => sources = true,
                "--json" if iv.is_none() => json = true,
                "--dry-run" if iv.is_none() => dry_run = true,
                "--force" if iv.is_none() => force = true,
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
        || route_confirmed.is_some();
    if has_route_opts && action != "get" {
        return Err(fail(
            format!("CONFIG_FAIL: routing flags are only valid with 'config get --route', not 'config {action}'"),
            1,
        ));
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

fn parse_pr(args: &[String]) -> Result<PrSubcommand, B3Error> {
    if args.is_empty() {
        return Err(fail("PR_FAIL: missing pr subcommand", 1));
    }
    match args[0].as_str() {
        "verify" => parse_pr_verify(&args[1..]),
        sub @ ("fetch" | "reconcile" | "reply" | "resolve" | "comment") => {
            Ok(PrSubcommand::Github {
                subcommand: sub.to_string(),
                args: args[1..].to_vec(),
            })
        }
        other => Err(fail(format!("PR_FAIL: unknown pr subcommand '{other}'"), 1)),
    }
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
        let take = |idx: &mut usize| -> Result<String, B3Error> {
            if let Some(v) = iv {
                return Ok(v.to_string());
            }
            if *idx + 1 >= rest.len() {
                return Err(fail(format!("GH_VERIFY_ERROR: missing_value({flag})"), 1));
            }
            *idx += 1;
            Ok(rest[*idx].clone())
        };
        match flag {
            "--mode" => mode = take(&mut i)?,
            "--repo-root" => {
                repo_root = take(&mut i)?;
                has_repo_root = true;
            }
            "--repo" => repo = take(&mut i)?,
            "--pr-number" => pr_number = take(&mut i)?,
            "--gh-bin" => gh_bin = take(&mut i)?,
            "--bash-bin" => bash_bin = take(&mut i)?,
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
    if args.is_empty() || args[0] != "measure" {
        return Err(fail(
            "CONTEXT_FAIL: expected `b3 context measure [--repo-root <path>] [--strict]`",
            1,
        ));
    }
    let mut repo_root = String::new();
    let mut strict = false;
    let mut i = 1;
    while i < args.len() {
        let (flag, iv) = parse_opt(&args[i]);
        match flag {
            "--repo-root" => repo_root = take_val(args, &mut i, "--repo-root", iv, "CONTEXT_FAIL")?,
            "--strict" if iv.is_none() => strict = true,
            other => return Err(fail(format!("CONTEXT_FAIL: unknown option '{other}'"), 1)),
        }
        i += 1;
    }
    Ok(Command::ContextMeasure { repo_root, strict })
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

fn parse_guard(args: &[String]) -> Result<GuardSubcommand, B3Error> {
    if args.is_empty() {
        return Err(fail("GUARD_FAIL: missing guard subcommand", 1));
    }
    let sub = args[0].as_str();
    let rest = &args[1..];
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
            })
        }
        "check-freshness" => {
            let mut repo_root = ".".to_string();
            let mut approach_at_sha = String::new();
            let mut task_base_sha = String::new();
            let mut watched_paths = String::new();
            let mut owned_files = String::new();
            let mut ignore_dirty_paths = String::new();
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "FRESHNESS_FAIL")?;
                    }
                    "--approach-at-sha" => {
                        approach_at_sha =
                            take_val(rest, &mut i, "--approach-at-sha", iv, "FRESHNESS_FAIL")?;
                    }
                    "--task-base-sha" => {
                        task_base_sha =
                            take_val(rest, &mut i, "--task-base-sha", iv, "FRESHNESS_FAIL")?;
                    }
                    "--watched-paths" => {
                        watched_paths =
                            take_val(rest, &mut i, "--watched-paths", iv, "FRESHNESS_FAIL")?;
                    }
                    "--owned-files" => {
                        owned_files =
                            take_val(rest, &mut i, "--owned-files", iv, "FRESHNESS_FAIL")?;
                    }
                    "--ignore-dirty-paths" => {
                        ignore_dirty_paths =
                            take_val(rest, &mut i, "--ignore-dirty-paths", iv, "FRESHNESS_FAIL")?;
                    }
                    other => {
                        return Err(fail(format!("FRESHNESS_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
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
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "SNAPSHOT_FAIL")?;
                    }
                    other => {
                        return Err(fail(format!("SNAPSHOT_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::Snapshot { repo_root })
        }
        "new-run" => {
            let mut repo_root = ".".to_string();
            let mut slug = String::new();
            let mut timestamp = String::new();
            let mut namespace = "ship".to_string();
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "NEW_RUN_FAIL")?;
                    }
                    "--slug" => {
                        slug = take_val(rest, &mut i, "--slug", iv, "NEW_RUN_FAIL")?;
                    }
                    "--timestamp" => {
                        timestamp = take_val(rest, &mut i, "--timestamp", iv, "NEW_RUN_FAIL")?;
                    }
                    "--namespace" => {
                        namespace = take_val(rest, &mut i, "--namespace", iv, "NEW_RUN_FAIL")?;
                    }
                    other => {
                        return Err(fail(format!("NEW_RUN_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::NewRun {
                repo_root,
                slug,
                timestamp,
                namespace,
            })
        }
        "resolve-run" => {
            let mut repo_root = ".".to_string();
            let mut run_id = String::new();
            let mut namespace = "ship".to_string();
            let mut set_current = false;
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "RESOLVE_FAIL")?;
                    }
                    "--run-id" => {
                        run_id = take_val(rest, &mut i, "--run-id", iv, "RESOLVE_FAIL")?;
                    }
                    "--namespace" => {
                        namespace = take_val(rest, &mut i, "--namespace", iv, "RESOLVE_FAIL")?;
                    }
                    "--set-current" => {
                        set_current = true;
                    }
                    other => {
                        return Err(fail(format!("RESOLVE_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::ResolveRun {
                repo_root,
                run_id,
                namespace,
                set_current,
            })
        }
        "list-runs" => {
            let mut repo_root = ".".to_string();
            let mut namespace = "ship".to_string();
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "LIST_FAIL")?;
                    }
                    "--namespace" => {
                        namespace = take_val(rest, &mut i, "--namespace", iv, "LIST_FAIL")?;
                    }
                    other => {
                        return Err(fail(format!("LIST_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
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
            let mut allowed_paths = String::new();
            let mut require_verify_receipt = String::new();
            let mut ignore_dirty_paths = String::new();
            let mut expected_cmd = String::new();
            let mut relevant_paths = String::new();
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
            })
        }
        "check-worktree" => {
            let mut repo_root = ".".to_string();
            let mut expected_root = String::new();
            let mut expected_base_sha = String::new();
            let mut peer_roots = String::new();
            let mut require_isolated = false;
            let mut health = false;
            let mut namespace = "ship".to_string();
            let mut run_id = String::new();
            let mut format = "compact".to_string();
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "WORKTREE_FAIL")?;
                    }
                    "--expected-root" => {
                        expected_root =
                            take_val(rest, &mut i, "--expected-root", iv, "WORKTREE_FAIL")?;
                    }
                    "--expected-base-sha" => {
                        expected_base_sha =
                            take_val(rest, &mut i, "--expected-base-sha", iv, "WORKTREE_FAIL")?;
                    }
                    "--peer-roots" => {
                        peer_roots = take_val(rest, &mut i, "--peer-roots", iv, "WORKTREE_FAIL")?;
                    }
                    "--require-isolated" if iv.is_none() => {
                        require_isolated = true;
                    }
                    "--health" if iv.is_none() => {
                        health = true;
                    }
                    "--namespace" => {
                        namespace = take_val(rest, &mut i, "--namespace", iv, "WORKTREE_FAIL")?;
                    }
                    "--run-id" => {
                        run_id = take_val(rest, &mut i, "--run-id", iv, "WORKTREE_FAIL")?;
                    }
                    "--format" => {
                        let val = take_val(rest, &mut i, "--format", iv, "WORKTREE_FAIL")?;
                        if !matches!(val.as_str(), "compact" | "json") {
                            return Err(fail(
                                format!(
                                    "WORKTREE_FAIL: invalid --format '{val}' (expected compact or json)"
                                ),
                                1,
                            ));
                        }
                        format = val;
                    }
                    "--json" if iv.is_none() => {
                        format = "json".to_string();
                    }
                    other => {
                        return Err(fail(format!("WORKTREE_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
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
            let mut repo_root = ".".to_string();
            let mut namespace = "ship".to_string();
            let mut run_id = String::new();
            let mut baseline_plan = String::new();
            let mut baseline_evidence_index = String::new();
            let mut changed_tasks = String::new();
            let mut changed_reqs = String::new();
            let mut changed_contracts = String::new();
            let mut changed_sources = String::new();
            let mut changed_claims = String::new();
            let mut changed_paths = String::new();
            let mut host_workers = String::new();
            let mut accept_result = String::new();
            let mut packet = String::new();
            let mut include_worktrees = false;
            let mut include_logs = false;
            let mut ignore_dirty_paths = String::new();
            let mut format = "compact".to_string();
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "RUN_CHECK_FAIL")?;
                    }
                    "--namespace" => {
                        namespace = take_val(rest, &mut i, "--namespace", iv, "RUN_CHECK_FAIL")?;
                    }
                    "--run-id" => {
                        run_id = take_val(rest, &mut i, "--run-id", iv, "RUN_CHECK_FAIL")?;
                    }
                    "--baseline-plan" => {
                        baseline_plan =
                            take_val(rest, &mut i, "--baseline-plan", iv, "RUN_CHECK_FAIL")?;
                    }
                    "--baseline-evidence-index" => {
                        baseline_evidence_index = take_val(
                            rest,
                            &mut i,
                            "--baseline-evidence-index",
                            iv,
                            "RUN_CHECK_FAIL",
                        )?;
                    }
                    "--changed-tasks" => {
                        changed_tasks =
                            take_val(rest, &mut i, "--changed-tasks", iv, "RUN_CHECK_FAIL")?;
                    }
                    "--changed-reqs" => {
                        changed_reqs =
                            take_val(rest, &mut i, "--changed-reqs", iv, "RUN_CHECK_FAIL")?;
                    }
                    "--changed-contracts" => {
                        changed_contracts =
                            take_val(rest, &mut i, "--changed-contracts", iv, "RUN_CHECK_FAIL")?;
                    }
                    "--changed-sources" => {
                        changed_sources =
                            take_val(rest, &mut i, "--changed-sources", iv, "RUN_CHECK_FAIL")?;
                    }
                    "--changed-claims" => {
                        changed_claims =
                            take_val(rest, &mut i, "--changed-claims", iv, "RUN_CHECK_FAIL")?;
                    }
                    "--changed-paths" => {
                        changed_paths =
                            take_val(rest, &mut i, "--changed-paths", iv, "RUN_CHECK_FAIL")?;
                    }
                    "--host-workers" => {
                        host_workers =
                            take_val(rest, &mut i, "--host-workers", iv, "RUN_CHECK_FAIL")?;
                    }
                    "--accept-result" => {
                        accept_result =
                            take_val(rest, &mut i, "--accept-result", iv, "RUN_CHECK_FAIL")?;
                    }
                    "--packet" => {
                        packet = take_val(rest, &mut i, "--packet", iv, "RUN_CHECK_FAIL")?;
                    }
                    "--include-worktrees" if iv.is_none() => {
                        include_worktrees = true;
                    }
                    "--include-logs" if iv.is_none() => {
                        include_logs = true;
                    }
                    "--ignore-dirty-paths" => {
                        ignore_dirty_paths =
                            take_val(rest, &mut i, "--ignore-dirty-paths", iv, "RUN_CHECK_FAIL")?;
                    }
                    "--format" => {
                        let val = take_val(rest, &mut i, "--format", iv, "RUN_CHECK_FAIL")?;
                        if !matches!(val.as_str(), "compact" | "json") {
                            return Err(fail(
                                format!(
                                    "RUN_CHECK_FAIL: invalid --format '{val}' (expected compact or json)"
                                ),
                                1,
                            ));
                        }
                        format = val;
                    }
                    "--json" if iv.is_none() => {
                        format = "json".to_string();
                    }
                    other => {
                        return Err(fail(format!("RUN_CHECK_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::RunCheck {
                repo_root,
                namespace,
                run_id,
                baseline_plan,
                baseline_evidence_index,
                changed_tasks,
                changed_reqs,
                changed_contracts,
                changed_sources,
                changed_claims,
                changed_paths,
                host_workers,
                accept_result,
                packet,
                include_worktrees,
                include_logs,
                ignore_dirty_paths,
                format,
            })
        }
        "run-dispatch" => {
            let mut repo_root = ".".to_string();
            let mut namespace = "ship".to_string();
            let mut run_id = String::new();
            let mut action = String::new();
            let mut task_id = String::new();
            let mut agent_id = String::new();
            let mut plan_version = String::new();
            let mut fingerprint = String::new();
            let mut mode = String::new();
            let mut worker_root = String::new();
            let mut base_sha = String::new();
            let mut write_paths = String::new();
            let mut read_paths = String::new();
            let mut stage = String::new();
            let mut host_confirmed = false;
            let mut outcome = String::new();
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "DISPATCH_FAIL")?;
                    }
                    "--namespace" => {
                        namespace = take_val(rest, &mut i, "--namespace", iv, "DISPATCH_FAIL")?;
                    }
                    "--run-id" => {
                        run_id = take_val(rest, &mut i, "--run-id", iv, "DISPATCH_FAIL")?;
                    }
                    "--action" => {
                        action = take_val(rest, &mut i, "--action", iv, "DISPATCH_FAIL")?;
                    }
                    "--task-id" => {
                        task_id = take_val(rest, &mut i, "--task-id", iv, "DISPATCH_FAIL")?;
                    }
                    "--agent-id" => {
                        agent_id = take_val(rest, &mut i, "--agent-id", iv, "DISPATCH_FAIL")?;
                    }
                    "--plan-version" => {
                        plan_version =
                            take_val(rest, &mut i, "--plan-version", iv, "DISPATCH_FAIL")?;
                    }
                    "--fingerprint" => {
                        fingerprint = take_val(rest, &mut i, "--fingerprint", iv, "DISPATCH_FAIL")?;
                    }
                    "--mode" => {
                        mode = take_val(rest, &mut i, "--mode", iv, "DISPATCH_FAIL")?;
                    }
                    "--worker-root" => {
                        worker_root = take_val(rest, &mut i, "--worker-root", iv, "DISPATCH_FAIL")?;
                    }
                    "--base-sha" => {
                        base_sha = take_val(rest, &mut i, "--base-sha", iv, "DISPATCH_FAIL")?;
                    }
                    "--write-paths" => {
                        write_paths = take_val(rest, &mut i, "--write-paths", iv, "DISPATCH_FAIL")?;
                    }
                    "--read-paths" => {
                        read_paths = take_val(rest, &mut i, "--read-paths", iv, "DISPATCH_FAIL")?;
                    }
                    "--stage" => {
                        stage = take_val(rest, &mut i, "--stage", iv, "DISPATCH_FAIL")?;
                    }
                    "--host-confirmed" if iv.is_none() => {
                        host_confirmed = true;
                    }
                    "--outcome" => {
                        outcome = take_val(rest, &mut i, "--outcome", iv, "DISPATCH_FAIL")?;
                    }
                    other => {
                        return Err(fail(format!("DISPATCH_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::RunDispatch {
                repo_root,
                namespace,
                run_id,
                action,
                task_id,
                agent_id,
                plan_version,
                fingerprint,
                mode,
                worker_root,
                base_sha,
                write_paths,
                read_paths,
                stage,
                host_confirmed,
                outcome,
            })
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
            let mut plan_path = String::new();
            let mut evidence_index = String::new();
            let mut baseline_plan = String::new();
            let mut baseline_evidence_index = String::new();
            let mut verified_outputs = String::new();
            let mut active_tasks = String::new();
            let mut completed_tasks = String::new();
            let mut changed_tasks = String::new();
            let mut changed_reqs = String::new();
            let mut changed_contracts = String::new();
            let mut changed_sources = String::new();
            let mut changed_claims = String::new();
            let mut changed_paths = String::new();
            let mut mode = String::new();
            let mut repo_root = ".".to_string();
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--plan-path" => {
                        plan_path = take_val(rest, &mut i, "--plan-path", iv, "PLAN_CHECK_FAIL")?;
                    }
                    "--evidence-index" => {
                        evidence_index =
                            take_val(rest, &mut i, "--evidence-index", iv, "PLAN_CHECK_FAIL")?;
                    }
                    "--baseline-plan" => {
                        baseline_plan =
                            take_val(rest, &mut i, "--baseline-plan", iv, "PLAN_CHECK_FAIL")?;
                    }
                    "--baseline-evidence-index" => {
                        baseline_evidence_index = take_val(
                            rest,
                            &mut i,
                            "--baseline-evidence-index",
                            iv,
                            "PLAN_CHECK_FAIL",
                        )?;
                    }
                    "--verified-outputs" => {
                        verified_outputs =
                            take_val(rest, &mut i, "--verified-outputs", iv, "PLAN_CHECK_FAIL")?;
                    }
                    "--active-tasks" => {
                        active_tasks =
                            take_val(rest, &mut i, "--active-tasks", iv, "PLAN_CHECK_FAIL")?;
                    }
                    "--completed-tasks" => {
                        completed_tasks =
                            take_val(rest, &mut i, "--completed-tasks", iv, "PLAN_CHECK_FAIL")?;
                    }
                    "--changed-tasks" => {
                        changed_tasks =
                            take_val(rest, &mut i, "--changed-tasks", iv, "PLAN_CHECK_FAIL")?;
                    }
                    "--changed-reqs" => {
                        changed_reqs =
                            take_val(rest, &mut i, "--changed-reqs", iv, "PLAN_CHECK_FAIL")?;
                    }
                    "--changed-contracts" => {
                        changed_contracts =
                            take_val(rest, &mut i, "--changed-contracts", iv, "PLAN_CHECK_FAIL")?;
                    }
                    "--changed-sources" => {
                        changed_sources =
                            take_val(rest, &mut i, "--changed-sources", iv, "PLAN_CHECK_FAIL")?;
                    }
                    "--changed-claims" => {
                        changed_claims =
                            take_val(rest, &mut i, "--changed-claims", iv, "PLAN_CHECK_FAIL")?;
                    }
                    "--changed-paths" => {
                        changed_paths =
                            take_val(rest, &mut i, "--changed-paths", iv, "PLAN_CHECK_FAIL")?;
                    }
                    "--mode" => {
                        mode = take_val(rest, &mut i, "--mode", iv, "PLAN_CHECK_FAIL")?;
                    }
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "PLAN_CHECK_FAIL")?;
                    }
                    other => {
                        return Err(fail(
                            format!("PLAN_CHECK_FAIL: unknown option '{other}'"),
                            1,
                        ));
                    }
                }
                i += 1;
            }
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
            let mut base_sha = String::new();
            let mut target_ref = String::new();
            let mut ignore_dirty_paths = String::new();
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "SYMBOL_FAIL")?;
                    }
                    "--base-sha" => {
                        base_sha = take_val(rest, &mut i, "--base-sha", iv, "SYMBOL_FAIL")?;
                    }
                    "--target-ref" => {
                        target_ref = take_val(rest, &mut i, "--target-ref", iv, "SYMBOL_FAIL")?;
                    }
                    "--ignore-dirty-paths" => {
                        ignore_dirty_paths =
                            take_val(rest, &mut i, "--ignore-dirty-paths", iv, "SYMBOL_FAIL")?;
                    }
                    other => {
                        return Err(fail(format!("SYMBOL_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::SymbolCheck {
                repo_root,
                base_sha,
                target_ref,
                ignore_dirty_paths,
            })
        }
        "diff-scope" => {
            let mut repo_root = ".".to_string();
            let mut base_sha = String::new();
            let mut prev_sha = String::new();
            let mut target_ref = String::new();
            let mut ignore_dirty_paths = String::new();
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "DIFF_SCOPE_FAIL")?;
                    }
                    "--base-sha" => {
                        base_sha = take_val(rest, &mut i, "--base-sha", iv, "DIFF_SCOPE_FAIL")?;
                    }
                    "--prev-sha" => {
                        prev_sha = take_val(rest, &mut i, "--prev-sha", iv, "DIFF_SCOPE_FAIL")?;
                    }
                    "--target-ref" => {
                        target_ref = take_val(rest, &mut i, "--target-ref", iv, "DIFF_SCOPE_FAIL")?;
                    }
                    "--ignore-dirty-paths" => {
                        ignore_dirty_paths =
                            take_val(rest, &mut i, "--ignore-dirty-paths", iv, "DIFF_SCOPE_FAIL")?;
                    }
                    other => {
                        return Err(fail(
                            format!("DIFF_SCOPE_FAIL: unknown option '{other}'"),
                            1,
                        ));
                    }
                }
                i += 1;
            }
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
                    other => {
                        return Err(fail(format!("INVENTORY_FAIL: unknown option '{other}'"), 1));
                    }
                }
                i += 1;
            }
            Ok(GuardSubcommand::ReviewInventory {
                repo_root,
                base_sha,
                target_ref,
                ignore_dirty_paths,
                max_concurrency,
            })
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
            let mut passes_used: Option<i64> = None;
            let mut force = false;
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
                    "--passes-used" => {
                        let raw = take_val(rest, &mut i, "--passes-used", iv, "LEDGER_FAIL")?;
                        let v = raw.trim().parse::<i64>().map_err(|_| {
                            fail("LEDGER_FAIL: --passes-used must be non-negative", 1)
                        })?;
                        passes_used = Some(v);
                    }
                    "--force" if iv.is_none() => force = true,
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
                passes_used,
                force,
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
            })
        }
        "evidence-check" => {
            let mut repo_root = ".".to_string();
            let mut source_paths = String::new();
            let mut manifest_path = String::new();
            let mut write_manifest = false;
            let mut i = 0;
            while i < rest.len() {
                let (flag, iv) = parse_opt(&rest[i]);
                match flag {
                    "--repo-root" => {
                        repo_root = take_val(rest, &mut i, "--repo-root", iv, "EVIDENCE_MISSING")?;
                    }
                    "--source-paths" => {
                        source_paths =
                            take_val(rest, &mut i, "--source-paths", iv, "EVIDENCE_MISSING")?;
                    }
                    "--manifest-path" => {
                        manifest_path =
                            take_val(rest, &mut i, "--manifest-path", iv, "EVIDENCE_MISSING")?;
                    }
                    "--write-manifest" if iv.is_none() => write_manifest = true,
                    other => {
                        return Err(fail(
                            format!("EVIDENCE_MISSING: unknown option '{other}'"),
                            1,
                        ));
                    }
                }
                i += 1;
            }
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
    use super::{parse_args, Command, GuardSubcommand};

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
        let wt_default = parse_args(&to_args(&["guard", "check-worktree"]))
            .expect("parse check-worktree defaults");
        match wt_default {
            Command::Guard(GuardSubcommand::CheckWorktree {
                repo_root,
                expected_root,
                expected_base_sha,
                peer_roots,
                require_isolated,
                health,
                namespace,
                run_id,
                format,
            }) => {
                assert_eq!(repo_root, ".");
                assert_eq!(expected_root, "");
                assert_eq!(expected_base_sha, "");
                assert_eq!(peer_roots, "");
                assert!(!require_isolated);
                assert!(!health);
                assert_eq!(namespace, "ship");
                assert_eq!(run_id, "");
                assert_eq!(format, "compact");
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let wt_health = parse_args(&to_args(&[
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
        ]))
        .expect("parse check-worktree --health --json");
        match wt_health {
            Command::Guard(GuardSubcommand::CheckWorktree {
                repo_root,
                expected_root,
                expected_base_sha,
                peer_roots,
                require_isolated,
                health,
                namespace,
                run_id,
                format,
            }) => {
                assert_eq!(repo_root, "/tmp/repo");
                assert_eq!(expected_root, "/tmp/wt1");
                assert_eq!(expected_base_sha, "abc123");
                assert_eq!(peer_roots, "/tmp/wt2");
                assert!(require_isolated);
                assert!(health);
                assert_eq!(namespace, "research");
                assert_eq!(run_id, "2026-run");
                assert_eq!(format, "json");
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let wt_compact = parse_args(&to_args(&[
            "guard",
            "check-worktree",
            "--health",
            "--format=compact",
        ]))
        .expect("parse check-worktree --format=compact");
        match wt_compact {
            Command::Guard(GuardSubcommand::CheckWorktree { health, format, .. }) => {
                assert!(health);
                assert_eq!(format, "compact");
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let wt_bad_fmt =
            parse_args(&to_args(&["guard", "check-worktree", "--format", "yaml"])).unwrap_err();
        assert_eq!(wt_bad_fmt.code, 1);
        assert!(wt_bad_fmt.message.starts_with("WORKTREE_FAIL:"));

        let wt_unknown = parse_args(&to_args(&["guard", "check-worktree", "--bogus"])).unwrap_err();
        assert_eq!(wt_unknown.code, 1);
        assert!(wt_unknown
            .message
            .starts_with("WORKTREE_FAIL: unknown option '--bogus'"));

        let rc_default =
            parse_args(&to_args(&["guard", "run-check"])).expect("parse run-check defaults");
        match rc_default {
            Command::Guard(GuardSubcommand::RunCheck {
                repo_root,
                namespace,
                run_id,
                include_worktrees,
                include_logs,
                format,
                ..
            }) => {
                assert_eq!(repo_root, ".");
                assert_eq!(namespace, "ship");
                assert_eq!(run_id, "");
                assert!(!include_worktrees);
                assert!(!include_logs);
                assert_eq!(format, "compact");
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let rc_full = parse_args(&to_args(&[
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
        ]))
        .expect("parse run-check full");
        match rc_full {
            Command::Guard(GuardSubcommand::RunCheck {
                repo_root,
                namespace,
                run_id,
                baseline_plan,
                baseline_evidence_index,
                changed_tasks,
                changed_reqs,
                changed_contracts,
                changed_sources,
                changed_claims,
                changed_paths,
                host_workers,
                accept_result,
                packet,
                include_worktrees,
                include_logs,
                ignore_dirty_paths,
                format,
            }) => {
                assert_eq!(repo_root, "/tmp/repo");
                assert_eq!(namespace, "ship");
                assert_eq!(run_id, "r1");
                assert_eq!(baseline_plan, "base-plan.md");
                assert_eq!(baseline_evidence_index, "base-ev.json");
                assert_eq!(changed_tasks, "T1,T2");
                assert_eq!(changed_reqs, "R1");
                assert_eq!(changed_contracts, "C1");
                assert_eq!(changed_sources, "S1");
                assert_eq!(changed_claims, "CL1");
                assert_eq!(changed_paths, "src/a.rs");
                assert_eq!(host_workers, "w1");
                assert_eq!(accept_result, "T1=ok");
                assert_eq!(packet, "resume");
                assert!(include_worktrees);
                assert!(include_logs);
                assert_eq!(ignore_dirty_paths, ".b3/");
                assert_eq!(format, "json");
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let rc_json_alias =
            parse_args(&to_args(&["guard", "run-check", "--json"])).expect("run-check --json");
        match rc_json_alias {
            Command::Guard(GuardSubcommand::RunCheck { format, .. }) => {
                assert_eq!(format, "json");
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let rc_bad_fmt = parse_args(&to_args(&["guard", "run-check", "--format=xml"])).unwrap_err();
        assert_eq!(rc_bad_fmt.code, 1);
        assert!(rc_bad_fmt.message.starts_with("RUN_CHECK_FAIL:"));

        let rc_unknown = parse_args(&to_args(&["guard", "run-check", "--bogus"])).unwrap_err();
        assert_eq!(rc_unknown.code, 1);
        assert!(rc_unknown
            .message
            .starts_with("RUN_CHECK_FAIL: unknown option '--bogus'"));

        let rd_default =
            parse_args(&to_args(&["guard", "run-dispatch"])).expect("parse run-dispatch defaults");
        match rd_default {
            Command::Guard(GuardSubcommand::RunDispatch {
                repo_root,
                namespace,
                host_confirmed,
                action,
                ..
            }) => {
                assert_eq!(repo_root, ".");
                assert_eq!(namespace, "ship");
                assert!(!host_confirmed);
                assert_eq!(action, "");
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let rd_full = parse_args(&to_args(&[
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
        ]))
        .expect("parse run-dispatch full");
        match rd_full {
            Command::Guard(GuardSubcommand::RunDispatch {
                repo_root,
                namespace,
                run_id,
                action,
                task_id,
                agent_id,
                plan_version,
                fingerprint,
                mode,
                worker_root,
                base_sha,
                write_paths,
                read_paths,
                stage,
                host_confirmed,
                outcome,
            }) => {
                assert_eq!(repo_root, "/tmp/repo");
                assert_eq!(namespace, "ship");
                assert_eq!(run_id, "r1");
                assert_eq!(action, "admit");
                assert_eq!(task_id, "T1");
                assert_eq!(agent_id, "worker-1");
                assert_eq!(plan_version, "v2");
                assert_eq!(fingerprint, "fp123");
                assert_eq!(mode, "worktree");
                assert_eq!(worker_root, "/tmp/wt1");
                assert_eq!(base_sha, "deadbeef");
                assert_eq!(write_paths, "src/cli.rs");
                assert_eq!(read_paths, "src/lib.rs");
                assert_eq!(stage, "execute");
                assert!(host_confirmed);
                assert_eq!(outcome, "PASS");
            }
            other => panic!("unexpected command: {other:?}"),
        }

        let rd_unknown = parse_args(&to_args(&["guard", "run-dispatch", "--bogus"])).unwrap_err();
        assert_eq!(rd_unknown.code, 1);
        assert!(rd_unknown
            .message
            .starts_with("DISPATCH_FAIL: unknown option '--bogus'"));

        let help = super::help_text();
        assert!(help.contains("run-check"));
        assert!(help.contains("run-dispatch"));
        assert!(help.contains("--health"));
    }
}
