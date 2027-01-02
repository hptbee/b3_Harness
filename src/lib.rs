pub mod adapters;
pub mod cli;
pub mod config;
pub mod context;
pub mod error;
pub mod fs;
pub mod git;
pub mod guard;
pub mod hook;
pub mod json;
pub mod pr;
pub mod process;
pub mod toml_lite;

use std::path::Path;

use cli::{
    help_text, parse_args, Command, GuardSubcommand, HookSubcommand, InstallSubcommand,
    PrSubcommand,
};
use error::B3Error;

/// Structured CLI output supporting separate `stdout`, `stderr`, and exit status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

fn non_empty_opt(s: &str) -> Option<&str> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/// Executes a parsed `b3` CLI invocation with full `stdout`/`stderr` separation.
pub fn dispatch_args_io(raw_args: &[String]) -> Result<CliOutput, B3Error> {
    let cmd = parse_args(raw_args)?;
    if let Command::Hook(HookSubcommand::Run {
        host,
        event,
        repo_root,
        mode,
        payload,
        git_args,
    }) = cmd
    {
        let resp = hook::dispatch::run_hook_cli(
            &host,
            non_empty_opt(&event),
            non_empty_opt(&repo_root),
            non_empty_opt(&mode),
            payload.as_deref(),
            &git_args,
        )?;
        return Ok(CliOutput {
            stdout: resp.stdout,
            stderr: resp.stderr,
            exit_code: resp.exit_code,
        });
    }
    let (stdout, exit_code) = dispatch_parsed(cmd)?;
    Ok(CliOutput {
        stdout,
        stderr: String::new(),
        exit_code,
    })
}

fn dispatch_parsed(cmd: Command) -> Result<(String, i32), B3Error> {
    match cmd {
        Command::Version => Ok((format!("b3 {}", env!("CARGO_PKG_VERSION")), 0)),
        Command::Help => Ok((help_text().to_string(), 0)),
        Command::ContextMeasure { repo_root, strict } => {
            context::measure_context(&repo_root, strict)
        }
        Command::ContextResolve {
            repo_root,
            paths,
            read_only_paths,
            host,
            format,
        } => context::resolve_context_cli(&repo_root, &paths, &read_only_paths, &host, &format),
        Command::Config(cfg) => config::run_config_cli(
            &cfg.action,
            cfg.repo_root.as_deref(),
            cfg.user_home.as_deref(),
            cfg.scope.as_deref(),
            cfg.key.as_deref(),
            cfg.value.as_deref(),
            cfg.sources,
            cfg.json,
            cfg.dry_run,
            cfg.force,
            &cfg.overrides,
            cfg.route_role.as_deref(),
            cfg.route_complexity.as_deref(),
            cfg.route_risk.as_deref(),
            cfg.route_host.as_deref(),
            cfg.route_escalations,
            cfg.route_trigger.as_deref(),
            cfg.route_available.as_deref(),
            cfg.route_confirmed.as_deref(),
            cfg.route_confirmed_effort.as_deref(),
            cfg.route_inherit,
            cfg.route_run_id.as_deref(),
            cfg.route_namespace.as_deref(),
        ),
        Command::Sync {
            repo_root,
            host_name,
            dry_run,
            verify_only,
            force,
        } => adapters::sync::run(&repo_root, &host_name, dry_run, verify_only, force),
        Command::Install(inst_cmd) => match inst_cmd {
            InstallSubcommand::Product {
                product_root,
                b3_home,
                host_name,
                dry_run,
                force,
            } => adapters::product::run(&product_root, &b3_home, &host_name, dry_run, force),
            InstallSubcommand::Cursor {
                action,
                cursor_home,
                b3_home,
                user_home,
                dry_run,
                force,
            } => adapters::cursor::run(&action, &cursor_home, &b3_home, &user_home, dry_run, force),
            InstallSubcommand::Antigravity {
                action,
                plugin_root,
                b3_home,
                user_home,
                dry_run,
                force,
            } => adapters::antigravity::run(
                &action,
                &plugin_root,
                &b3_home,
                &user_home,
                dry_run,
                force,
            ),
            InstallSubcommand::Global {
                action,
                host_name,
                b3_home,
                cursor_home,
                plugin_root,
                user_home,
                dry_run,
                force,
            } => adapters::global::run(
                &action,
                &host_name,
                &b3_home,
                &cursor_home,
                &plugin_root,
                &user_home,
                dry_run,
                force,
            ),
        },
        Command::Pr(pr_cmd) => match pr_cmd {
            PrSubcommand::Verify {
                mode,
                repo_root,
                has_repo_root,
                repo,
                pr_number,
                gh_bin,
                bash_bin,
            } => pr::verify::run(
                &mode,
                &repo_root,
                has_repo_root,
                &repo,
                &pr_number,
                &gh_bin,
                &bash_bin,
            ),
            PrSubcommand::Github { subcommand, flags } => {
                fn resolve_proof_artifact(repo_root: &Path, receipt_path: &str) -> Option<String> {
                    guard::paths::resolve_artifact_path(
                        repo_root,
                        receipt_path,
                        guard::paths::ArtifactPurpose::Proof,
                    )
                    .map(|(_, resolved_rel)| resolved_rel)
                }
                fn check_verify_receipt(
                    repo_root: &Path,
                    rel_receipt: &str,
                    expected_cmd: &str,
                    req_csv: &str,
                    expected_head: &str,
                ) -> Result<(String, i32), B3Error> {
                    let repo_root_str = repo_root.to_string_lossy();
                    guard::verify::verify_check(
                        &repo_root_str,
                        rel_receipt,
                        expected_cmd,
                        req_csv,
                        "",
                        expected_head,
                        true,
                    )
                }
                let ops = pr::github::PrGuardOps {
                    resolve_proof_artifact,
                    verify_check: check_verify_receipt,
                };
                pr::github::run(subcommand, &flags, &ops)
            }
        },
        Command::Guard(sub) => {
            let out = match sub {
                GuardSubcommand::Fingerprint {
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
                } => {
                    if reqs.is_empty()
                        && interfaces.is_empty()
                        && consumed_outputs.is_empty()
                        && watched_paths.is_empty()
                        && claims.is_empty()
                        && sources.is_empty()
                        && evidence_conditions.is_empty()
                        && verification.is_empty()
                        && required_cases.is_empty()
                    {
                        guard::fingerprint::run(&depends_on, &scope, &criteria)?
                    } else {
                        let expand_csv = |vals: Vec<String>| -> Vec<String> {
                            vals.into_iter()
                                .flat_map(|v| crate::fs::split_csv_list(&v))
                                .collect()
                        };
                        let canonical_cases: Vec<String> = required_cases
                            .into_iter()
                            .map(|raw| {
                                guard::test_proof::RequiredTestCase::parse(&raw)
                                    .map(|c| c.canonical_id())
                                    .map_err(|e| {
                                        error::fail(
                                            format!(
                                                "FINGERPRINT_FAIL: invalid --required-case: {e}"
                                            ),
                                            1,
                                        )
                                    })
                            })
                            .collect::<Result<Vec<_>, _>>()?;
                        guard::fingerprint::run_extended(
                            &guard::fingerprint::ContractFingerprintInput {
                                depends_on: guard::plan::task_id_list(&depends_on),
                                scope: crate::fs::split_csv_list(&scope),
                                acceptance_criteria: criteria,
                                reqs: expand_csv(reqs),
                                interfaces,
                                consumed_outputs: expand_csv(consumed_outputs),
                                watched_paths: expand_csv(watched_paths),
                                claims: expand_csv(claims),
                                sources: expand_csv(sources),
                                evidence_conditions,
                                verification,
                                required_cases: canonical_cases,
                            },
                        )?
                    }
                }
                GuardSubcommand::CheckFreshness {
                    repo_root,
                    approach_at_sha,
                    task_base_sha,
                    watched_paths,
                    owned_files,
                    ignore_dirty_paths,
                } => guard::freshness::run(
                    &repo_root,
                    &approach_at_sha,
                    &task_base_sha,
                    &watched_paths,
                    &owned_files,
                    &ignore_dirty_paths,
                )?,
                GuardSubcommand::Snapshot { repo_root } => guard::snapshot::run(&repo_root)?,
                GuardSubcommand::NewRun {
                    repo_root,
                    slug,
                    timestamp,
                    namespace,
                } => guard::runs::new_run(&repo_root, &slug, &timestamp, &namespace)?,
                GuardSubcommand::WorktreeLifecycle {
                    repo_root,
                    namespace,
                    action,
                    run_id,
                    token,
                    head,
                    branch,
                    slug,
                    reason,
                } => guard::runs::worktree_lifecycle(&guard::runs::WorktreeLifecycleOptions {
                    repo_root: &repo_root,
                    namespace: &namespace,
                    action: &action,
                    run_id: &run_id,
                    token: &token,
                    head: &head,
                    branch: &branch,
                    slug: &slug,
                    reason: &reason,
                })?,
                GuardSubcommand::VerifyClaimStatus {
                    repo_root,
                    namespace,
                    run_id,
                    receipt_path,
                    log_path,
                } => {
                    return guard::runs::verification_claim_status(
                        &repo_root,
                        &namespace,
                        &run_id,
                        &receipt_path,
                        &log_path,
                    )
                }
                GuardSubcommand::VerifyClaimRecovery {
                    repo_root,
                    namespace,
                    run_id,
                    receipt_path,
                    log_path,
                    generation,
                    preview,
                } => {
                    return guard::verify::recover_verification_prelaunch(
                        &repo_root,
                        &namespace,
                        &run_id,
                        &receipt_path,
                        &log_path,
                        &generation,
                        preview,
                    )
                }
                GuardSubcommand::StateBackup {
                    repo_root,
                    namespace,
                    run_id,
                    action,
                    archive_dir,
                    manifest_sha256,
                    quarantine_dir,
                    private_parent_confirmed,
                } => guard::runs::state_backup_run(
                    &repo_root,
                    &namespace,
                    &run_id,
                    &action,
                    &archive_dir,
                    &manifest_sha256,
                    &quarantine_dir,
                    private_parent_confirmed,
                )?,
                GuardSubcommand::ResolveRun {
                    repo_root,
                    run_id,
                    namespace,
                    set_current,
                } => guard::runs::resolve_run(&repo_root, &run_id, &namespace, set_current)?,
                GuardSubcommand::ListRuns {
                    repo_root,
                    namespace,
                } => guard::runs::list_runs(&repo_root, &namespace)?,
                GuardSubcommand::Prune {
                    repo_root,
                    keep,
                    namespace,
                } => guard::runs::prune(&repo_root, keep, &namespace)?,
                GuardSubcommand::Precommit {
                    repo_root,
                    allowed_paths,
                    require_verify_receipt,
                    ignore_dirty_paths,
                    expected_cmd,
                    relevant_paths,
                    required_cases,
                } => guard::precommit::run_with_cases(
                    &repo_root,
                    &allowed_paths,
                    &require_verify_receipt,
                    &ignore_dirty_paths,
                    &expected_cmd,
                    &relevant_paths,
                    &required_cases,
                )?,
                GuardSubcommand::VerifyRun {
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
                } => {
                    return guard::verify::verify_run_with_case_options(
                        &repo_root,
                        &verify_cmd,
                        &receipt_path,
                        &task_id,
                        &scope,
                        &relevant_paths,
                        &ignore_dirty_paths,
                        &log_path,
                        &reuse_from,
                        timeout_ms,
                        guard::verify::VerifyCaseOptions {
                            required_cases: &required_cases,
                            test_results_format: &test_results_format,
                            test_results_file: &test_results_file,
                            attempt_id: &attempt_id,
                            recoverable_prelaunch,
                        },
                    );
                }
                GuardSubcommand::VerifyCheck {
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
                } => {
                    return guard::verify::verify_check_with_case_and_attempt_options(
                        &repo_root,
                        &receipt_path,
                        &expected_cmd,
                        &relevant_paths,
                        &ignore_dirty_paths,
                        &target_commit_sha,
                        has_target_commit_sha,
                        &expected_scope,
                        &required_cases,
                        &attempt_id,
                    );
                }
                GuardSubcommand::CheckWorktree {
                    repo_root,
                    expected_root,
                    expected_base_sha,
                    peer_roots,
                    require_isolated,
                    health,
                    namespace,
                    run_id,
                    format,
                } => {
                    if health {
                        return guard::runs::check_worktree_health(
                            &repo_root, &namespace, &run_id, &format,
                        );
                    }
                    guard::worktree::run(
                        &repo_root,
                        &expected_root,
                        &expected_base_sha,
                        &peer_roots,
                        require_isolated,
                    )?
                }
                GuardSubcommand::RunCheck(a) => {
                    return guard::runs::run_check(&guard::runs::RunCheckOptions {
                        repo_root: &a.repo_root,
                        namespace: &a.namespace,
                        run_id: &a.run_id,
                        baseline_plan_path: &a.baseline_plan,
                        baseline_evidence_index_path: &a.baseline_evidence_index,
                        changed_tasks_csv: &a.changed_tasks,
                        changed_reqs_csv: &a.changed_reqs,
                        changed_contracts_csv: &a.changed_contracts,
                        changed_sources_csv: &a.changed_sources,
                        changed_claims_csv: &a.changed_claims,
                        changed_paths_csv: &a.changed_paths,
                        host_workers: &a.host_workers,
                        accept_result: &a.accept_result,
                        packet: &a.packet,
                        include_worktrees: a.include_worktrees,
                        include_logs: a.include_logs,
                        resume_packet: a.resume_packet,
                        ignore_dirty_paths: &a.ignore_dirty_paths,
                        format: &a.format,
                    });
                }
                GuardSubcommand::RunDispatch(a) => {
                    return guard::runs::run_dispatch(&guard::runs::RunDispatchOptions {
                        repo_root: &a.repo_root,
                        namespace: &a.namespace,
                        run_id: &a.run_id,
                        action: &a.action,
                        task_id: &a.task_id,
                        agent_id: &a.agent_id,
                        plan_version: &a.plan_version,
                        fingerprint: &a.fingerprint,
                        mode: &a.mode,
                        worker_root: &a.worker_root,
                        base_sha: &a.base_sha,
                        write_paths: &a.write_paths,
                        read_paths: &a.read_paths,
                        stage: &a.stage,
                        host_confirmed: a.host_confirmed,
                        outcome: &a.outcome,
                        attempt_id: &a.attempt_id,
                    });
                }
                GuardSubcommand::CheckWave {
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
                } => {
                    return guard::wave::run(
                        &repo_root,
                        &wave_specs,
                        &wave_reads,
                        &expected_base_sha,
                        max_concurrency,
                        partition,
                        &protected_paths,
                        check_dirty_scope,
                        &ignore_dirty_paths,
                        &active_specs,
                        &active_reads,
                        &verified_dirty_paths,
                    );
                }
                GuardSubcommand::PlanCheck {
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
                } => {
                    return guard::plan::run(&guard::plan::PlanCheckOptions {
                        plan_path: &plan_path,
                        evidence_index_path: &evidence_index,
                        baseline_plan_path: &baseline_plan,
                        baseline_evidence_index_path: &baseline_evidence_index,
                        verified_outputs_csv: &verified_outputs,
                        active_tasks_csv: &active_tasks,
                        completed_tasks_csv: &completed_tasks,
                        changed_tasks_csv: &changed_tasks,
                        changed_reqs_csv: &changed_reqs,
                        changed_contracts_csv: &changed_contracts,
                        changed_sources_csv: &changed_sources,
                        changed_claims_csv: &changed_claims,
                        changed_paths_csv: &changed_paths,
                        mode: &mode,
                        repo_root: &repo_root,
                    });
                }
                GuardSubcommand::SymbolCheck {
                    repo_root,
                    base_sha,
                    target_ref,
                    ignore_dirty_paths,
                } => {
                    return guard::symbol::run(
                        &repo_root,
                        &base_sha,
                        &target_ref,
                        &ignore_dirty_paths,
                    );
                }
                GuardSubcommand::DiffScope {
                    repo_root,
                    base_sha,
                    prev_sha,
                    target_ref,
                    ignore_dirty_paths,
                } => {
                    return guard::ledger::scope_advisory::run_diff_scope(
                        &repo_root,
                        &base_sha,
                        &prev_sha,
                        &target_ref,
                        &ignore_dirty_paths,
                    );
                }
                GuardSubcommand::MechanicalCheck {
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
                } => {
                    return guard::mechanical::run(
                        &repo_root,
                        &base_sha,
                        &target_ref,
                        &allowed_paths,
                        &ignore_dirty_paths,
                        &obsoletes,
                        allow_mass_delete,
                        &wave_specs,
                        &worker_changes,
                        &worker_roots,
                        &worker_bases,
                        &protected_paths,
                        &dirty_digests,
                        has_dirty_digests,
                    );
                }
                GuardSubcommand::ReviewInventory {
                    repo_root,
                    base_sha,
                    target_ref,
                    ignore_dirty_paths,
                    max_concurrency,
                } => {
                    return guard::inventory::run(
                        &repo_root,
                        &base_sha,
                        &target_ref,
                        &ignore_dirty_paths,
                        max_concurrency,
                    );
                }
                GuardSubcommand::ReviewInventoryFeasibility {
                    repo_root,
                    base_sha,
                    target_ref,
                    ignore_dirty_paths,
                    max_concurrency,
                    max_passes,
                } => {
                    return guard::ledger::run_initial_capacity_feasibility(
                        &repo_root,
                        &base_sha,
                        &target_ref,
                        &ignore_dirty_paths,
                        max_concurrency,
                        max_passes,
                    );
                }
                GuardSubcommand::ReviewLedger {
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
                } => {
                    return guard::ledger::run_with_options(
                        &repo_root,
                        &action,
                        &ledger_path,
                        &base_sha,
                        &target_ref,
                        &ignore_dirty_paths,
                        max_concurrency,
                        max_passes,
                        &unit_id,
                        &status,
                        &findings,
                        &specialists,
                        &rationale,
                        &receipt_path,
                        &cross_unit_status,
                        &budget_status,
                        &review_independence,
                        &bugbot_status,
                        &bugbot_scope,
                        &bugbot_dispatch_id,
                        &behavioral_coverage,
                        &final_review_status,
                        passes_used,
                        force,
                        idempotent,
                        &proposal_sha256,
                    );
                }
                GuardSubcommand::ContextCache {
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
                } => {
                    return guard::cache::run(
                        &repo_root,
                        &action,
                        &cache_path,
                        &scope_id,
                        &anchor_paths,
                        &scope_paths,
                        &graph_index_sha,
                        &summary_ref,
                        &ignore_dirty_paths,
                        reuse_from.as_deref(),
                    );
                }
                GuardSubcommand::EvidenceCheck {
                    repo_root,
                    source_paths,
                    manifest_path,
                    write_manifest,
                } => {
                    return guard::evidence::run(
                        &repo_root,
                        &source_paths,
                        &manifest_path,
                        write_manifest,
                    );
                }
                GuardSubcommand::MergePolicyCheck {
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
                } => {
                    return guard::merge_policy::run(
                        &repo_root,
                        &policy_path,
                        pr_state.as_deref(),
                        ci_status.as_deref(),
                        review_status.as_deref(),
                        blocking_findings,
                        &governance_status,
                        &changed_paths,
                        post_merge,
                        &merged_sha,
                        &main_ref,
                        &target_ref,
                        &authority_ref,
                        &base_sha,
                        &head_sha,
                        &ledger_path,
                        &receipt_path,
                        &ignore_dirty_paths,
                        &pr_number,
                        &repo,
                        &target_branch,
                        local_only,
                        require_remote_ci,
                    );
                }
            };
            Ok((out, 0))
        }
        Command::Hook(hook_cmd) => match hook_cmd {
            HookSubcommand::Run { .. } => {
                unreachable!("HookSubcommand::Run handled in dispatch_args_io")
            }
            HookSubcommand::Install {
                host,
                scope,
                repo_root,
                user_home,
                b3_bin,
                dry_run,
                force,
            } => {
                let h = hook::install::HookHostTarget::parse(&host)?;
                let s = hook::install::HookScope::parse(&scope)?;
                let rr = if repo_root.trim().is_empty() {
                    None
                } else {
                    Some(Path::new(repo_root.trim()))
                };
                let uh = if user_home.trim().is_empty() {
                    None
                } else {
                    Some(Path::new(user_home.trim()))
                };
                let bb = if b3_bin.trim().is_empty() {
                    None
                } else {
                    Some(b3_bin.trim())
                };
                hook::install::install_hooks(h, s, rr, uh, bb, dry_run, force)
            }
            HookSubcommand::Uninstall {
                host,
                scope,
                repo_root,
                user_home,
                dry_run,
            } => {
                let h = hook::install::HookHostTarget::parse(&host)?;
                let s = hook::install::HookScope::parse(&scope)?;
                let rr = if repo_root.trim().is_empty() {
                    None
                } else {
                    Some(Path::new(repo_root.trim()))
                };
                let uh = if user_home.trim().is_empty() {
                    None
                } else {
                    Some(Path::new(user_home.trim()))
                };
                hook::install::uninstall_hooks(h, s, rr, uh, dry_run)
            }
            HookSubcommand::Verify {
                host,
                scope,
                repo_root,
                user_home,
            } => {
                let h = hook::install::HookHostTarget::parse(&host)?;
                let s = hook::install::HookScope::parse(&scope)?;
                let rr = if repo_root.trim().is_empty() {
                    None
                } else {
                    Some(Path::new(repo_root.trim()))
                };
                let uh = if user_home.trim().is_empty() {
                    None
                } else {
                    Some(Path::new(user_home.trim()))
                };
                hook::install::verify_hooks(h, s, rr, uh)
            }
            HookSubcommand::Status {
                repo_root,
                user_home,
            } => {
                let rr = if repo_root.trim().is_empty() {
                    None
                } else {
                    Some(Path::new(repo_root.trim()))
                };
                let uh = if user_home.trim().is_empty() {
                    None
                } else {
                    Some(Path::new(user_home.trim()))
                };
                hook::install::status_hooks(rr, uh)
            }
        },
    }
}
