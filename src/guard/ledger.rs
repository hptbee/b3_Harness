pub(crate) mod reconcile_dep;
pub(crate) mod scope_advisory;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::{resolve_config, ResolvedConfig, ReviewBugbotMode};
use crate::error::{fail, B3Error};
use crate::fs::{
    is_reparse_or_symlink_meta, normalize_path_value, normalize_repo_root, sha256_bytes_hex,
    sort_ordinal, split_canonical_path_csv, split_csv_list, split_path_csv_checked,
    test_checkpoint_path, test_path_match, test_test_path, write_atomic_lf,
};
use crate::git::{
    assert_valid_git_rev, git_err_detail, git_hash_text, is_hex40, resolve_scope_target_and_base,
    run_git, try_rev_parse_commit,
};
use crate::guard::inventory::{eval_level1_dispatch, is_oversized_unit_with};
use crate::guard::paths::{
    canonical_display_path, check_run_write_target, normalize_key_case, resolve_artifact_path,
    ArtifactPurpose, RunWriteAccess,
};
use crate::guard::runs::StateLockGuard;
use crate::guard::scope::{
    collect_scope_data, eval_risk_for_subset, eval_scope_overall_risk,
    get_tshirt_size_with_thresholds, normalize_size_class, risk_tier_rank, test_contract_path,
    test_doc_or_asset_path,
};
use crate::guard::snapshot::resolve_or_create_snapshot_sha;
use crate::guard::verify::{
    collect_tree_fingerprint_maps, hash_tree_fingerprint_maps, test_verify_receipt,
    test_verify_receipt_for_commit_or_ancestor, valid_receipt_rel_list,
    validate_receipt_covers_paths, TreeFingerprintMaps, VerifyReceiptResult,
};
use crate::guard::wave::resolve_concurrency_with_config;

#[derive(Debug, Clone, Default)]
pub(crate) struct LedgerUnit {
    pub unit_id: String,
    pub group: String,
    pub files_cnt: usize,
    pub lines_cnt: usize,
    pub risk: String,
    pub specialists: String,
    pub rationale: String,
    pub status: String,
    pub findings: String,
    pub verify_receipt: String,
    pub unit_tree_hash: String,
    pub files_csv: String,
}

#[derive(Debug, Clone)]
pub(crate) struct VerifiedReceiptRecord {
    pub unit_id: String,
    pub receipt_path: String,
    pub target_commit_sha: String,
    pub relevant_paths_csv: String,
}

#[derive(Debug, Clone)]
pub(crate) struct PassLogEntry {
    pub seq: i64,
    pub scope: String,
    pub kind: String,
    pub delta: i64,
}

#[derive(Debug, Clone)]
pub(crate) struct ReviewLedger {
    pub meta: HashMap<String, String>,
    pub units: Vec<LedgerUnit>,
    pub pass_entries: Vec<PassLogEntry>,
    pub verified_receipts: Vec<VerifiedReceiptRecord>,
}

#[derive(Debug, Clone)]
pub(crate) struct LedgerCheckResult {
    pub message: String,
    pub ledger: ReviewLedger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SizeClass {
    Xs = 0,
    S = 1,
    M = 2,
    L = 3,
    Xl = 4,
    Xxl = 5,
}

impl SizeClass {
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "XS" => Some(Self::Xs),
            "S" => Some(Self::S),
            "M" => Some(Self::M),
            "L" => Some(Self::L),
            "XL" => Some(Self::Xl),
            "XXL" => Some(Self::Xxl),
            _ => None,
        }
    }

    pub(crate) fn is_large(self) -> bool {
        matches!(self, Self::L | Self::Xl | Self::Xxl)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReviewIndependence {
    Unknown,
    Independent,
    SingleAgentLimit,
}

impl ReviewIndependence {
    pub(crate) fn parse(raw: &str) -> Self {
        match raw.trim() {
            "INDEPENDENT" => Self::Independent,
            "SINGLE_AGENT_LIMIT" => Self::SingleAgentLimit,
            _ => Self::Unknown,
        }
    }

    pub(crate) fn satisfies_mandatory_independent(self) -> bool {
        matches!(self, Self::Independent)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReviewState {
    Exempt,
    Missing { has_ledger_file: bool },
    Ready { independence: ReviewIndependence },
    IndependenceRequired { actual: ReviewIndependence },
    Blocked,
    Stale,
    Incomplete,
    Corrupt,
}

impl ReviewState {
    pub(crate) fn from_ledger_error_msg(msg: &str) -> Self {
        if msg.starts_with("LEDGER_MISSING:") {
            Self::Missing {
                has_ledger_file: true,
            }
        } else if msg.starts_with("LEDGER_CORRUPT:") {
            Self::Corrupt
        } else if msg.starts_with("LEDGER_STALE:") {
            Self::Stale
        } else if msg.starts_with("LEDGER_BLOCKED:") {
            Self::Blocked
        } else {
            Self::Incomplete
        }
    }

    pub(crate) fn allows_completion(self) -> bool {
        matches!(self, Self::Exempt | Self::Ready { .. })
    }

    pub(crate) fn allows_merge(self, require_independent: bool) -> bool {
        match self {
            Self::Ready { independence } => {
                !require_independent || independence.satisfies_mandatory_independent()
            }
            _ => false,
        }
    }

    pub(crate) fn editorial_authority_label(self) -> &'static str {
        match self {
            Self::Exempt
            | Self::Missing {
                has_ledger_file: false,
            } => "UNREVIEWED",
            Self::Missing {
                has_ledger_file: true,
            } => "MISSING",
            Self::Ready {
                independence: ReviewIndependence::SingleAgentLimit,
            }
            | Self::IndependenceRequired {
                actual: ReviewIndependence::SingleAgentLimit,
            } => "LEDGER_SINGLE_AGENT_LIMIT",
            Self::Ready { .. } => "LEDGER_PASS",
            Self::IndependenceRequired { .. } | Self::Incomplete => "INCOMPLETE",
            Self::Stale => "STALE",
            Self::Blocked => "BLOCKED",
            Self::Corrupt => "CORRUPT",
        }
    }
}

pub(crate) fn evaluate_run_review_state(
    ledger_required: bool,
    needs_independent_review: bool,
    has_task_single_agent_limit: bool,
    ledger_inspection: Option<&LedgerInspection>,
    eff_gate_state: Option<ReviewState>,
) -> ReviewState {
    let Some(l) = ledger_inspection else {
        return if ledger_required {
            ReviewState::Missing {
                has_ledger_file: false,
            }
        } else {
            ReviewState::Exempt
        };
    };
    if !matches!(l.state, ReviewState::Ready { .. }) {
        return l.state;
    }
    if let Some(failed) = eff_gate_state {
        if matches!(
            failed,
            ReviewState::Stale
                | ReviewState::Blocked
                | ReviewState::Corrupt
                | ReviewState::Missing { .. }
        ) {
            return failed;
        }
    }
    if needs_independent_review {
        if has_task_single_agent_limit {
            return ReviewState::IndependenceRequired {
                actual: ReviewIndependence::SingleAgentLimit,
            };
        }
        if !l.independence.satisfies_mandatory_independent() {
            return ReviewState::IndependenceRequired {
                actual: l.independence,
            };
        }
    }
    match eff_gate_state {
        Some(ReviewState::Incomplete) => ReviewState::Incomplete,
        _ => l.state,
    }
}

#[derive(Debug, Clone)]
pub(crate) struct LedgerInspection {
    pub state: ReviewState,
    pub independence: ReviewIndependence,
    pub base_sha: String,
    pub head_sha: String,
    pub review_independence: String,
    pub cross_unit_status: String,
    pub unit_count: usize,
    pub blocking_units: Vec<String>,
    pub detail: String,
}

enum RepoTreeSnapshot<'a> {
    WorkingTree(TreeFingerprintMaps),
    WorkingTreeRef(&'a TreeFingerprintMaps),
    Commit(Vec<(String, String)>),
}

impl<'a> RepoTreeSnapshot<'a> {
    fn build(
        root: &Path,
        target_commit_sha: &str,
        ign_paths: &[String],
        pre_maps: Option<&'a TreeFingerprintMaps>,
    ) -> Result<Self, B3Error> {
        if target_commit_sha.is_empty() {
            if let Some(maps) = pre_maps {
                return Ok(Self::WorkingTreeRef(maps));
            }
            let maps = collect_tree_fingerprint_maps(root, &[], ign_paths, "")?;
            return Ok(Self::WorkingTree(maps));
        }
        let no_env: [(&str, &str); 0] = [];
        let ls_res = run_git(
            root,
            &["ls-tree", "-r", "-z", "--full-tree", target_commit_sha],
            &no_env,
            None,
        )?;
        if ls_res.exit_code != 0 {
            let detail = git_err_detail(&ls_res);
            return Err(fail(
                format!("GIT_ERROR: git ls-tree target paths failed: {detail}"),
                1,
            ));
        }
        let mut entries = Vec::new();
        for rec in ls_res.stdout.split(|&b| b == 0) {
            if rec.is_empty() {
                continue;
            }
            let line = std::str::from_utf8(rec)
                .map_err(|_| fail("GIT_ERROR: unsupported_literal_git_path", 1))?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(tab) = trimmed.find('\t') {
                let p = normalize_path_value(&trimmed[tab + 1..]);
                if !p.is_empty() {
                    entries.push((p, trimmed.to_string()));
                }
            }
        }
        Ok(Self::Commit(entries))
    }

    fn scope_paths_tree_hash(
        &self,
        root: &Path,
        paths_arr: &[String],
        ign_paths: &[String],
    ) -> Result<String, B3Error> {
        let mut clean = Vec::new();
        for p in paths_arr {
            let np = normalize_path_value(p);
            if np.is_empty() || test_checkpoint_path(&np) {
                continue;
            }
            if !ign_paths.is_empty() && test_path_match(&np, ign_paths) {
                continue;
            }
            if !clean.iter().any(|x| x == &np) {
                clean.push(np);
            }
        }
        if clean.is_empty() {
            return Ok("none".to_string());
        }
        let sorted = sort_ordinal(clean, false);
        match self {
            Self::WorkingTree(maps) => {
                hash_tree_fingerprint_maps(root, &sorted.join(","), maps, Some(&sorted))
            }
            Self::WorkingTreeRef(maps) => {
                hash_tree_fingerprint_maps(root, &sorted.join(","), maps, Some(&sorted))
            }
            Self::Commit(entries) => {
                let lines = entries
                    .iter()
                    .filter(|(p, _)| test_path_match(p, &sorted))
                    .map(|(_, line)| line.clone());
                let manifest = format!(
                    "PATHS={}\n{}\n",
                    sorted.join(","),
                    sort_ordinal(lines, false).join("\n")
                );
                git_hash_text(&manifest)
            }
        }
    }

    fn bugbot_tree_hash(
        &self,
        root: &Path,
        review_files: &[String],
        ign_paths: &[String],
    ) -> Result<String, B3Error> {
        let maps = match self {
            Self::WorkingTree(m) => Some(m),
            Self::WorkingTreeRef(m) => Some(*m),
            Self::Commit(_) => None,
        };
        if let Some(m) = maps {
            let mut clean = Vec::new();
            let scope_iter = review_files
                .iter()
                .chain(m.cached_all.keys())
                .chain(m.dirty_all.iter());
            for p in scope_iter {
                let np = normalize_path_value(p);
                if np.is_empty() || test_checkpoint_path(&np) {
                    continue;
                }
                if !ign_paths.is_empty() && test_path_match(&np, ign_paths) {
                    continue;
                }
                if !clean.iter().any(|x| x == &np) {
                    clean.push(np);
                }
            }
            if clean.is_empty() {
                return Ok("none".to_string());
            }
            let sorted = sort_ordinal(clean, false);
            let mut manifest = String::from("BUGBOT_TREE_V2\n");
            manifest.push_str(&format!("PATHS={}\n", sorted.join(",")));
            for (ep, ev) in &m.effective {
                if (!ign_paths.is_empty() && test_path_match(ep, ign_paths))
                    || test_checkpoint_path(ep)
                {
                    continue;
                }
                if test_path_match(ep, &sorted) {
                    manifest.push_str(&format!("E {ev} {ep}\n"));
                }
            }
            for (cp, cv) in &m.cached_all {
                if (!ign_paths.is_empty() && test_path_match(cp, ign_paths))
                    || test_checkpoint_path(cp)
                {
                    continue;
                }
                if test_path_match(cp, &sorted) {
                    manifest.push_str(&format!("C {cv} {cp}\n"));
                }
            }
            for up in &m.untracked_all {
                if (!ign_paths.is_empty() && test_path_match(up, ign_paths))
                    || test_checkpoint_path(up)
                {
                    continue;
                }
                if test_path_match(up, &sorted) {
                    manifest.push_str(&format!("U {up}\n"));
                }
            }
            return git_hash_text(&manifest);
        }
        self.scope_paths_tree_hash(root, review_files, ign_paths)
    }
}

pub(crate) fn get_default_max_passes_with(
    size_class: &str,
    unit_count: usize,
    standard_iterations: i64,
) -> i64 {
    match normalize_size_class(size_class).unwrap_or("") {
        "L" | "XL" => 12,
        "XXL" => {
            let u = unit_count.max(1) as i64;
            let scaled = ((5 * u + 1) / 2) + 2;
            scaled.max(24)
        }
        _ => standard_iterations.max(1),
    }
}

/// Cross-unit charge obligation for an inventory-defined review scope.
fn requires_cross_unit(size_class: &str, unit_count: usize) -> bool {
    matches!(size_class, "L" | "XL" | "XXL") && unit_count > 1
}

/// Forecasts a fresh hypothetical ledger, not the current campaign's saved
/// ledger. This is an advisory local lower bound, never an acceptance gate.
fn initial_ledger_feasibility(
    size_class: &str,
    risk_level: &str,
    unit_count: usize,
    final_required: bool,
    resolved: &ResolvedConfig,
    planned_cap: Option<i64>,
) -> Vec<String> {
    let cfg = &resolved.config;
    let cross_required = requires_cross_unit(size_class, unit_count);
    let minimum = minimum_local_review_charges(unit_count, cross_required, final_required);
    let cap = planned_cap.unwrap_or_else(|| {
        get_default_max_passes_with(size_class, unit_count, cfg.review.max_iterations as i64)
    });
    let cap_source = if planned_cap.is_some() {
        "explicit_planned".to_string()
    } else {
        match size_class {
            "L" | "XL" => "size_fixed".to_string(),
            "XXL" => "size_scaled".to_string(),
            _ => format!(
                "review.max_iterations:{}",
                resolved
                    .sources
                    .get("review.max_iterations")
                    .map(|s| s.as_str())
                    .unwrap_or("unknown")
            ),
        }
    };
    // Some invalid resolved preferences (e.g. max_iterations) are recorded as
    // warnings rather than invalid_keys. A fallback is not a proven forecast.
    let config_known = resolved.layer_errors.is_empty()
        && resolved.invalid_keys.is_empty()
        && resolved.warnings.is_empty();
    let shared_required = cfg.review.bugbot == ReviewBugbotMode::Required;
    // Same fresh-scope triggers as the run gate; a fresh forecast does not
    // inspect existing ledgers or historical/effective review obligations.
    let ledger_required = shared_required
        || matches!(risk_level, "HIGH" | "CRITICAL")
        || matches!(size_class, "L" | "XL" | "XXL")
        || final_required;
    let slack = cap - minimum;
    let (disposition, reason) = if !config_known {
        ("UNKNOWN", "invalid_or_ambiguous_config")
    } else if shared_required {
        ("UNKNOWN", "mandatory_shared_bugbot_capacity_not_evaluated")
    } else if !ledger_required {
        (
            "LEDGER_NOT_REQUIRED",
            "fresh_scope_has_no_mandatory_ledger_trigger",
        )
    } else if slack < 0 {
        ("INSUFFICIENT", "local_minimum_exceeds_planned_cap")
    } else if slack == 0 {
        (
            "NO_REMEDIATION_HEADROOM",
            "local_minimum_equals_planned_cap",
        )
    } else {
        ("FEASIBLE_MINIMUM", "local_minimum_fits_planned_cap")
    };
    vec![
        "capacity_scope=INITIAL_HYPOTHETICAL_LOCAL_LOWER_BOUND".to_string(),
        "capacity_gate_acceptance=NOT_EVALUATED".to_string(),
        format!("capacity_disposition={disposition}"),
        format!("capacity_reason={reason}"),
        format!("capacity_config_known={config_known}"),
        format!(
            "capacity_ledger_required={}",
            if config_known {
                if ledger_required {
                    "true"
                } else {
                    "false"
                }
            } else {
                "unknown"
            }
        ),
        format!("capacity_unit_charges={unit_count}"),
        format!("capacity_cross_unit_required={cross_required}"),
        format!("capacity_final_review_required={final_required}"),
        "capacity_specialists=BUNDLED_NOT_ADDITIVE".to_string(),
        format!("capacity_bugbot_mode={}", cfg.review.bugbot.as_str()),
        format!(
            "capacity_shared_budget={}",
            if !config_known {
                "UNKNOWN"
            } else {
                match cfg.review.bugbot {
                    ReviewBugbotMode::Off => "NOT_APPLICABLE",
                    ReviewBugbotMode::Auto => "OPTIONAL_EXCLUDED",
                    ReviewBugbotMode::Required => "UNKNOWN",
                }
            }
        ),
        format!("capacity_cap={cap}"),
        format!("capacity_cap_source={cap_source}"),
        "capacity_spent=0".to_string(),
        format!("capacity_remaining={cap}"),
        format!("capacity_minimum_remaining_charges={minimum}"),
        format!("capacity_deficit={}", (-slack).max(0)),
        format!("capacity_planning_slack={slack}"),
        format!("capacity_remediation_headroom={}", slack.max(0)),
    ]
}

/// Executes opt-in read-only initial capacity forecasting with one native
/// inventory. The ordinary inventory renderer is policy-hashed historical
/// source; preserve it unchanged and check this presentation for exact parity.
pub fn run_initial_capacity_feasibility(
    repo_root_raw: &str,
    base_sha_raw: &str,
    target_ref_raw: &str,
    ignore_dirty_paths: &str,
    max_concurrency: i32,
    planned_cap: Option<i64>,
) -> Result<(String, i32), B3Error> {
    if planned_cap.is_some_and(|cap| cap <= 0) {
        return Err(fail(
            "INVENTORY_FAIL: --max-passes must be a positive integer",
            1,
        ));
    }
    let ignored = split_path_csv_checked(ignore_dirty_paths, "INVENTORY_FAIL", true, None)?;
    let repo_root = normalize_repo_root(repo_root_raw)?;
    let scope = resolve_scope_target_and_base(
        &repo_root,
        target_ref_raw,
        base_sha_raw,
        &ignored,
        "INVENTORY_FAIL",
        "commit",
    )?;
    let resolved = resolve_config(Some(&repo_root), None, &[]);
    let inv = crate::guard::inventory::build_inventory_with_cfg_and_untracked(
        &repo_root,
        &scope.base_sha,
        &scope.target_commit_sha,
        &ignored,
        max_concurrency,
        &resolved.config,
        "INVENTORY_FAIL",
        scope.cached_untracked,
    )?;
    if inv.is_empty {
        return Err(fail("EMPTY_DIFF", 2));
    }
    if let Some(pe) = inv.partition_error {
        return Err(fail(pe, 2));
    }

    let cf_out = if inv.contract_files.is_empty() {
        "none".to_string()
    } else {
        inv.contract_files.join(",")
    };
    let gf_out = if inv.generated_files.is_empty() {
        "none".to_string()
    } else {
        inv.generated_files.join(",")
    };
    let tf_out = if inv.test_files.is_empty() {
        "none".to_string()
    } else {
        inv.test_files.join(",")
    };
    let nf_out = if inv.noise_files.is_empty() {
        "none".to_string()
    } else {
        inv.noise_files.join(",")
    };

    let mut lines = vec![
        format!("size_class={}", inv.size_class),
        format!("files={}", inv.files_count),
        format!("lines={}", inv.lines_count),
        format!("risk_level={}", inv.risk_level),
        format!("risk_signals={}", inv.risk_signals),
        format!("recommended_specialists={}", inv.recommended_specialists),
        format!("l1_specialists={}", inv.l1_specialists),
        format!("l1_skip_rationale={}", inv.l1_skip_rationale),
        format!("recommended_verify_scope={}", inv.recommended_verify_scope),
        format!("verify_scope_reason={}", inv.verify_scope_reason),
        format!("recommended_perspectives={}", inv.recommended_perspectives),
        format!("required_behavioral_dims={}", inv.required_behavioral_dims),
        format!("final_review_required={}", inv.final_review_required),
        format!("final_review_triggers={}", inv.final_review_triggers),
        format!("change_types={}", inv.change_types),
        format!("contract_files={cf_out}"),
        format!("generated_files={gf_out}"),
        format!("test_files={tf_out}"),
        format!("noise_files={nf_out}"),
        format!("split_recommended={}", inv.split_recommended),
        format!("max_concurrency={}", inv.max_concurrency),
        format!("unit_count={}", inv.units.len()),
    ];
    lines.extend(initial_ledger_feasibility(
        inv.size_class,
        inv.risk_level,
        inv.units.len(),
        inv.final_review_required,
        &resolved,
        planned_cap,
    ));
    lines.extend([
        format!("capacity_base_sha={}", scope.base_sha),
        format!(
            "capacity_target_ref={}",
            if scope.target_ref.is_empty() {
                "working_tree"
            } else {
                &scope.target_ref
            }
        ),
        format!(
            "capacity_target_sha={}",
            if scope.target_commit_sha.is_empty() {
                "none"
            } else {
                &scope.target_commit_sha
            }
        ),
        format!(
            "capacity_ignore_dirty_paths={}",
            if ignored.is_empty() {
                "none".to_string()
            } else {
                ignored.join(",")
            }
        ),
    ]);
    for u in &inv.units {
        lines.push(format!(
            "unit|{}|{}|{}|{}|{}|{}|{}|{}",
            u.unit_id,
            u.group,
            u.files_cnt,
            u.lines_cnt,
            u.risk,
            u.specialists,
            u.signals,
            u.files_csv
        ));
    }
    Ok((lines.join("\n"), 0))
}

pub(crate) fn get_size_rank(size_class: &str) -> i32 {
    SizeClass::parse(size_class).map_or(-1, |s| s as i32)
}

fn test_waiver_attempt(rationale: &str) -> bool {
    let t = rationale.trim();
    t.get(..7)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("WAIVER:"))
}

fn has_explicit_skip_rationale(raw: &str) -> bool {
    let t = raw.trim();
    !t.is_empty() && !t.eq_ignore_ascii_case("none") && !test_waiver_attempt(t)
}

fn is_rationale_boundary(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '`' | '\''
                | '"'
                | ','
                | ';'
                | ':'
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '<'
                | '>'
                | '|'
        )
}

/// Splits a normalized skip rationale into alternating `(byte_range, is_quoted)` spans.
/// Quoted spans (`...`, '...', "...") are atomic complete path values so substring paths
/// inside a quoted path with spaces cannot falsely match another file (`#14`).
fn split_rationale_segments(text: &str) -> Vec<(std::ops::Range<usize>, bool)> {
    let mut out = Vec::new();
    let mut unquoted_start = 0usize;
    let mut i = 0usize;
    let bytes = text.as_bytes();
    while i < bytes.len() {
        let ch = text[i..].chars().next().unwrap();
        let ch_len = ch.len_utf8();
        if matches!(ch, '`' | '\'' | '"') {
            let prev_is_boundary = text[..i]
                .chars()
                .next_back()
                .map_or(true, is_rationale_boundary);
            if prev_is_boundary {
                let mut search = i + ch_len;
                let mut found_close = None;
                while let Some(rel) = text[search..].find(ch) {
                    let close_pos = search + rel;
                    let after_close = close_pos + ch_len;
                    let next_is_boundary = text[after_close..].chars().next().map_or(true, |c| {
                        is_rationale_boundary(c) || matches!(c, '.' | '!' | '?')
                    });
                    if next_is_boundary {
                        found_close = Some(close_pos);
                        break;
                    }
                    search = after_close;
                }
                if let Some(close_pos) = found_close {
                    if unquoted_start < i {
                        out.push((unquoted_start..i, false));
                    }
                    out.push(((i + ch_len)..close_pos, true));
                    i = close_pos + ch_len;
                    unquoted_start = i;
                    continue;
                }
            }
        }
        i += ch_len;
    }
    if unquoted_start < bytes.len() {
        out.push((unquoted_start..bytes.len(), false));
    }
    out
}

fn find_boundary_matches(haystack: &str, needle: &str) -> Vec<(usize, usize)> {
    let mut matches = Vec::new();
    if needle.is_empty() {
        return matches;
    }
    let nlen = needle.len();
    let mut start = 0usize;
    while let Some(rel) = haystack[start..].find(needle) {
        let pos = start + rel;
        let left_ok = haystack[..pos]
            .chars()
            .next_back()
            .map_or(true, is_rationale_boundary);
        let right_ok = haystack[pos + nlen..]
            .chars()
            .next()
            .map_or(true, is_rationale_boundary);
        if left_ok && right_ok {
            matches.push((pos, pos + nlen));
        }
        start = pos + haystack[pos..].chars().next().map_or(1, char::len_utf8);
    }
    matches
}

fn rationale_waives_exact_path(
    r_norm: &str,
    needle: &str,
    needle_idx: usize,
    all_triggering: &[String],
) -> bool {
    if needle.is_empty() {
        return false;
    }
    let segments = split_rationale_segments(r_norm);
    // 1. Atomic quoted path spans: exact full-string match only.
    for (range, is_quoted) in &segments {
        if *is_quoted && &r_norm[range.clone()] == needle {
            return true;
        }
    }
    // 2. Unquoted spans: boundary-delimited match that is not subsumed or ambiguously
    // overlapped by another distinct triggering file path of equal or greater length.
    for (range, is_quoted) in &segments {
        if *is_quoted {
            continue;
        }
        let seg = &r_norm[range.clone()];
        let cands = find_boundary_matches(seg, needle);
        if cands.is_empty() {
            continue;
        }
        for (cs, ce) in cands {
            let clen = ce - cs;
            let shadowed = all_triggering.iter().enumerate().any(|(oi, other)| {
                oi != needle_idx
                    && other != needle
                    && other.len() >= clen
                    && find_boundary_matches(seg, other)
                        .into_iter()
                        .any(|(os, oe)| os < ce && cs < oe)
            });
            if !shadowed {
                return true;
            }
        }
    }
    false
}

fn is_valid_ledger_meta_key(k: &str) -> bool {
    !k.is_empty()
        && k.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
        && k.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn validate_ledger_single_line(label: &str, val: &str) -> Result<(), B3Error> {
    if val.contains('\r') || val.contains('\n') || crate::fs::has_control_chars(val) {
        return Err(fail(
            format!("LEDGER_FAIL: {label} cannot contain newlines or control characters"),
            1,
        ));
    }
    Ok(())
}

fn serialize_review_ledger(ledger: &ReviewLedger) -> Result<String, B3Error> {
    const KEYS: &[&str] = &[
        "schema",
        "base_sha",
        "head_sha",
        "target_ref",
        "target_sha",
        "snapshot_sha",
        "size_class",
        "risk_level",
        "risk_signals",
        "recommended_specialists",
        "l1_specialists",
        "l1_skip_rationale",
        "contract_files",
        "generated_files",
        "max_concurrency",
        "max_passes",
        "passes_used",
        "budget_status",
        "review_independence",
        "cross_unit_status",
        "cross_unit_tree_hash",
        "reviewed_specialists",
        "specialist_rationale",
        "specialist_tree_hash",
        "specialist_rationale_tree_hash",
        "ledger_verify_receipt",
        "behavioral_coverage",
        "final_review_status",
        "final_review_tree_hash",
        "bugbot_mode",
        "bugbot_status",
        "bugbot_tree_hash",
        "bugbot_scope",
        "bugbot_snapshot_id",
        "bugbot_dispatch_id",
        "bugbot_attempt_seq",
        "bugbot_epoch",
        "bugbot_base_sha",
        "bugbot_head_sha",
        "bugbot_dispatches",
        "bugbot_dispatched_at",
        "unit_count",
    ];
    for (k, v) in &ledger.meta {
        if !is_valid_ledger_meta_key(k) {
            return Err(fail(format!("LEDGER_FAIL: invalid metadata key '{k}'"), 1));
        }
        validate_ledger_single_line(&format!("metadata '{k}'"), v)?;
    }
    let mut out = String::from("# B3 Review Coverage Ledger\n");
    for k in KEYS {
        if let Some(v) = ledger.meta.get(*k) {
            out.push_str(&format!("{k}={v}\n"));
        }
    }
    let mut extra_keys: Vec<&String> = ledger
        .meta
        .keys()
        .filter(|k| !KEYS.contains(&k.as_str()))
        .collect();
    extra_keys.sort();
    for k in extra_keys {
        out.push_str(&format!("{k}={}\n", ledger.meta[k]));
    }
    out.push_str("\n## Units\n");
    out.push_str("| unit_id | group | files_cnt | lines_cnt | risk | specialists | rationale | status | findings | verify_receipt | unit_tree_hash | files_csv |\n");
    out.push_str("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n");
    for u in &ledger.units {
        for (lbl, val) in [
            ("unit_id", u.unit_id.as_str()),
            ("group", u.group.as_str()),
            ("risk", u.risk.as_str()),
            ("specialists", u.specialists.as_str()),
            ("rationale", u.rationale.as_str()),
            ("status", u.status.as_str()),
            ("findings", u.findings.as_str()),
            ("verify_receipt", u.verify_receipt.as_str()),
            ("unit_tree_hash", u.unit_tree_hash.as_str()),
            ("files_csv", u.files_csv.as_str()),
        ] {
            validate_ledger_single_line(&format!("unit {} {lbl}", u.unit_id), val)?;
        }
        let esc = crate::guard::paths::escape_md_table_cell;
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            esc(&u.unit_id),
            esc(&u.group),
            u.files_cnt,
            u.lines_cnt,
            esc(&u.risk),
            esc(&u.specialists),
            esc(&u.rationale),
            esc(&u.status),
            esc(&u.findings),
            esc(&u.verify_receipt),
            esc(&u.unit_tree_hash),
            esc(&u.files_csv)
        ));
    }
    if !ledger.pass_entries.is_empty() {
        out.push_str("\n## Pass Log\n");
        for p in &ledger.pass_entries {
            validate_ledger_single_line("pass log scope", &p.scope)?;
            validate_ledger_single_line("pass log kind", &p.kind)?;
            if p.scope.contains('|') || p.kind.contains('|') {
                return Err(fail(
                    "LEDGER_FAIL: pass log scope/kind cannot contain '|'",
                    1,
                ));
            }
            out.push_str(&format!(
                "pass|{}|{}|{}|{}\n",
                p.seq, p.scope, p.kind, p.delta
            ));
        }
    }
    Ok(out)
}

fn is_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_valid_bugbot_scope(s: &str) -> bool {
    matches!(
        s,
        "full_committed" | "full_working_tree" | "uncommitted" | "partial_unit"
    )
}

// One lazy digest for a captured snapshot and fixed inputs; evidence keys remain independent.
fn lazy_full_scope_hash(
    mut compute: impl FnMut() -> Result<String, B3Error>,
) -> impl FnMut() -> Result<String, B3Error> {
    let mut digest: Option<String> = None;
    move || {
        if let Some(value) = &digest {
            return Ok(value.clone());
        }
        let value = compute()?;
        digest = Some(value.clone());
        Ok(value)
    }
}

fn cross_unit_scope_paths(tracked_paths: &[String]) -> &[String] {
    // Always hash all tracked reviewed + risk-bearing noise files (not contract_files alone)
    // so post-L3 edits to any non-contract unit or risky noise file invalidate cross_unit_status.
    tracked_paths
}

fn risk_bearing_noise_paths(scope: &crate::guard::scope::ScopeData) -> Vec<String> {
    scope
        .noise_files
        .iter()
        .filter(|nf| crate::guard::scope::is_risk_bearing_noise_file(nf, Some(&scope.file_signals)))
        .cloned()
        .collect()
}

fn risk_tier_name(rank: u8) -> &'static str {
    match rank {
        4 => "CRITICAL",
        3 => "HIGH",
        2 => "MEDIUM",
        _ => "LOW",
    }
}

fn merge_csv_unique(a: &str, b: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    for src in [a, b] {
        for tok in split_csv_list(src) {
            let t = tok.trim();
            if !t.is_empty() && !t.eq_ignore_ascii_case("none") && !out.iter().any(|x| x == t) {
                out.push(t.to_string());
            }
        }
    }
    if out.is_empty() {
        "none".to_string()
    } else {
        sort_ordinal(out, false).join(",")
    }
}

fn merge_path_lists(a: &[String], b: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in a.iter().chain(b.iter()) {
        let t = p.trim();
        if !t.is_empty() && !t.eq_ignore_ascii_case("none") && !out.iter().any(|x| x == t) {
            out.push(t.to_string());
        }
    }
    sort_ordinal(out, false)
}

fn effective_size_label<'a>(recorded: &'a str, live: &'a str) -> &'a str {
    if get_size_rank(recorded) >= get_size_rank(live) {
        recorded
    } else {
        live
    }
}

fn effective_risk_label(recorded_rank: u8, live_rank: u8) -> &'static str {
    risk_tier_name(recorded_rank.max(live_rank))
}

fn is_valid_final_review_status(s: &str) -> bool {
    matches!(
        s,
        "N_A" | "PENDING" | "REVIEWED" | "INCOMPLETE" | "STALE" | "BLOCKED"
    )
}

fn is_security_or_integrity_dim(dim: &str) -> bool {
    matches!(
        dim,
        "authz_trust_boundaries" | "ownership_isolation" | "data_integrity"
    )
}

fn parse_behavioral_coverage_entries(raw: &str) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        return Ok(map);
    }
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut depth = 0usize;
    for ch in trimmed.chars() {
        match ch {
            '(' => {
                depth += 1;
                cur.push(ch);
            }
            ')' => {
                if depth == 0 {
                    return Err("unbalanced parentheses in behavioral_coverage".to_string());
                }
                depth -= 1;
                cur.push(ch);
            }
            ',' | ';' if depth == 0 => {
                let p = cur.trim();
                if !p.is_empty() {
                    parts.push(p.to_string());
                }
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    let tail = cur.trim();
    if !tail.is_empty() {
        parts.push(tail.to_string());
    }
    if depth != 0 {
        return Err("unbalanced parentheses in behavioral_coverage".to_string());
    }
    for entry in parts {
        let Some((dim_raw, val_raw)) = entry.split_once('=') else {
            return Err(format!(
                "invalid behavioral_coverage entry '{entry}' (expected dim=STATUS)"
            ));
        };
        let dim = dim_raw.trim().to_ascii_lowercase();
        let val = val_raw.trim();
        if dim.is_empty()
            || !dim
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err(format!("invalid behavioral dimension '{dim}'"));
        }
        let val_up = val.to_ascii_uppercase();
        let valid = matches!(val_up.as_str(), "VERIFIED" | "INSPECTED" | "UNVERIFIED")
            || (val_up.starts_with("N_A(") && val.ends_with(')'));
        if !valid {
            return Err(format!(
                "invalid behavioral_coverage status '{val}' for '{dim}' (expected VERIFIED|INSPECTED|N_A(reason)|UNVERIFIED)"
            ));
        }
        if map.insert(dim.clone(), val.to_string()).is_some() {
            return Err(format!("duplicate behavioral_coverage dimension '{dim}'"));
        }
    }
    Ok(map)
}

fn validate_behavioral_coverage_against_live(
    raw: &str,
    required_dims_csv: &str,
    risk_level: &str,
    live_review_files: &[String],
    verified_receipts: &[VerifiedReceiptRecord],
    unit_receipts_valid_all: bool,
) -> Result<(), B3Error> {
    let parsed = parse_behavioral_coverage_entries(raw)
        .map_err(|e| fail(format!("LEDGER_CORRUPT: {e}"), 1))?;
    let required_dims: Vec<String> = split_csv_list(required_dims_csv)
        .into_iter()
        .filter(|d| !d.is_empty() && d != "none")
        .collect();
    if required_dims.is_empty() {
        return Ok(());
    }
    let live_code_files: Vec<String> = live_review_files
        .iter()
        .filter(|f| !(test_doc_or_asset_path(f) || test_test_path(f)))
        .cloned()
        .collect();
    let has_full_code_receipt = !live_code_files.is_empty()
        && verified_receipts.iter().any(|r| {
            validate_receipt_covers_paths(&r.relevant_paths_csv, &live_code_files).is_none()
        })
        || unit_receipts_valid_all;

    let mut missing = Vec::new();
    let mut unverified = Vec::new();
    let mut bad_na = Vec::new();
    let mut missing_receipt_for_verified = Vec::new();

    for dim in &required_dims {
        let Some(status_raw) = parsed.get(dim) else {
            missing.push(dim.as_str());
            continue;
        };
        let status_up = status_raw.to_ascii_uppercase();
        if status_up == "UNVERIFIED" {
            unverified.push(dim.as_str());
        } else if status_up.starts_with("N_A(") && status_raw.ends_with(')') {
            let reason = status_raw[4..status_raw.len() - 1].trim();
            if reason.is_empty()
                || reason.eq_ignore_ascii_case("none")
                || test_waiver_attempt(reason)
                || (matches!(risk_level, "HIGH" | "CRITICAL") && is_security_or_integrity_dim(dim))
            {
                bad_na.push(dim.as_str());
            }
        } else if status_up == "VERIFIED" && !live_code_files.is_empty() && !has_full_code_receipt {
            missing_receipt_for_verified.push(dim.as_str());
        }
    }

    if !missing.is_empty() {
        return Err(fail(
            format!(
                "LEDGER_STALE: behavioral_coverage missing required dimension(s) ({})",
                missing.join(",")
            ),
            2,
        ));
    }
    if !unverified.is_empty() {
        return Err(fail(
            format!(
                "LEDGER_INCOMPLETE: behavioral_coverage has UNVERIFIED dimension(s) ({})",
                unverified.join(",")
            ),
            2,
        ));
    }
    if !bad_na.is_empty() {
        return Err(fail(
            format!(
                "LEDGER_BLOCKED: behavioral_coverage invalid or disallowed N_A waiver on ({})",
                bad_na.join(",")
            ),
            2,
        ));
    }
    if !missing_receipt_for_verified.is_empty() {
        return Err(fail(
            format!(
                "LEDGER_INCOMPLETE: behavioral_coverage VERIFIED lacks covering verify_receipt for ({})",
                missing_receipt_for_verified.join(",")
            ),
            2,
        ));
    }
    Ok(())
}

fn default_bugbot_scope(target_ref: &str) -> &'static str {
    if target_ref == "working_tree" {
        "full_working_tree"
    } else {
        "full_committed"
    }
}

const BUGBOT_IN_FLIGHT_TIMEOUT_SECS: u64 = 600;
static BUGBOT_EPOCH_SEQ: AtomicU64 = AtomicU64::new(1);

fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn generate_bugbot_epoch() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = BUGBOT_EPOCH_SEQ.fetch_add(1, Ordering::Relaxed);
    let raw = format!("{}-{nanos}-{seq}", std::process::id());
    sha256_bytes_hex(raw.as_bytes())[..16].to_string()
}

fn resolve_effective_merge_base(
    root: &Path,
    base_sha: &str,
    head_sha: &str,
) -> Result<String, B3Error> {
    if !is_hex40(base_sha) || !is_hex40(head_sha) {
        return Ok("none".to_string());
    }
    let no_env: [(&str, &str); 0] = [];
    let res = run_git(root, &["merge-base", base_sha, head_sha], &no_env, None)?;
    if res.exit_code == 0 {
        let mb = String::from_utf8_lossy(&res.stdout).trim().to_string();
        if is_hex40(&mb) {
            return Ok(mb);
        }
    }
    Ok("none".to_string())
}

#[allow(clippy::too_many_arguments)]
fn compute_bugbot_snapshot_id(
    root: &Path,
    base_sha: &str,
    merge_base: &str,
    target_ref: &str,
    head_or_target_sha: &str,
    full_tree_hash: &str,
    scope: &str,
    mode: ReviewBugbotMode,
) -> String {
    let repo_key = normalize_key_case(&canonical_display_path(root));
    let target_kind = if target_ref == "working_tree" {
        "working_tree"
    } else {
        "commit"
    };
    let payload = format!(
        "b3-bugbot-snapshot-v2\nrepo={repo_key}\nbase={base_sha}\nmerge_base={merge_base}\ntarget_kind={target_kind}\nhead={head_or_target_sha}\ntree={full_tree_hash}\nscope={scope}\nmode={}\n",
        mode.as_str()
    );
    sha256_bytes_hex(payload.as_bytes())
}

fn compute_bugbot_attempt_id(snapshot_id: &str, attempt: u64, epoch: &str) -> String {
    let payload = if !epoch.is_empty() && epoch != "none" {
        format!("b3-bugbot-attempt-v2\nsnapshot={snapshot_id}\nattempt={attempt}\nepoch={epoch}\n")
    } else {
        format!("b3-bugbot-attempt-v1\nsnapshot={snapshot_id}\nattempt={attempt}\n")
    };
    sha256_bytes_hex(payload.as_bytes())
}

const MAX_REVIEW_LOOP_REL_SEGS: usize = 4;

fn is_safe_review_slug(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && !s.starts_with('.')
        && !s.contains('/')
        && !s.contains('\\')
        && !s.chars().any(char::is_control)
}

fn find_review_loop_rel(ledger_full: &Path) -> Option<(PathBuf, String)> {
    let file_name = ledger_full.file_name().and_then(|n| n.to_str())?;
    let mut parts: Vec<String> = Vec::new();
    let mut cur = ledger_full.parent()?;
    for _ in 0..MAX_REVIEW_LOOP_REL_SEGS {
        let name = cur.file_name().and_then(|n| n.to_str())?;
        if name.eq_ignore_ascii_case("review-loop") {
            parts.reverse();
            parts.push(file_name.to_string());
            return Some((cur.to_path_buf(), parts.join("/")));
        }
        if !is_safe_review_slug(name) {
            return None;
        }
        parts.push(name.to_string());
        cur = cur.parent()?;
    }
    None
}

fn ensure_safe_coord_parent_dir(dir: &Path, label: &str) -> Result<(), B3Error> {
    match std::fs::symlink_metadata(dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(fail(format!("LEDGER_FAIL: inspect {label} failed: {e}"), 1)),
        Ok(meta) if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() => Err(fail(
            format!("LEDGER_FAIL: {label} is not a safe directory"),
            2,
        )),
        Ok(_) => Ok(()),
    }
}

fn resolve_bugbot_coord_base_dir(ledger_full: &Path) -> Result<PathBuf, B3Error> {
    let parent = ledger_full.parent().unwrap_or_else(|| Path::new("."));
    let base_dir = if let Some((dir, _)) = find_review_loop_rel(ledger_full) {
        dir
    } else if let Some(dir) = parent
        .ancestors()
        .take(5)
        .find(|a| {
            a.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("review-loop"))
        })
        .map(|a| a.to_path_buf())
    {
        dir
    } else if let Some(ev_dir) = parent.ancestors().take(5).find(|a| {
        a.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("evidence"))
    }) {
        let run_root = ev_dir.parent().unwrap_or(ev_dir);
        ensure_safe_coord_parent_dir(run_root, "coord run parent")?;
        run_root.join("review-loop")
    } else {
        parent.to_path_buf()
    };
    ensure_safe_coord_parent_dir(&base_dir, "review-loop base directory")?;
    Ok(base_dir)
}

fn find_bugbot_coord_dir_readonly(
    ledger_full: &Path,
    snapshot_id: &str,
) -> Result<Option<PathBuf>, B3Error> {
    if snapshot_id.len() < 32 || !is_hex64(snapshot_id) {
        return Ok(None);
    }
    let coord_root = resolve_bugbot_coord_base_dir(ledger_full)?.join(".bugbot-coord");
    match std::fs::symlink_metadata(&coord_root) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(fail(
                format!("LEDGER_FAIL: inspect .bugbot-coord failed: {e}"),
                1,
            ))
        }
        Ok(meta) if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() => {
            return Err(fail(
                "LEDGER_FAIL: .bugbot-coord is not a safe directory",
                2,
            ));
        }
        Ok(_) => {}
    }
    let snap_dir = coord_root.join(&snapshot_id[..32]);
    match std::fs::symlink_metadata(&snap_dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(fail(
                format!("LEDGER_FAIL: inspect bugbot snapshot coord dir failed: {e}"),
                1,
            ))
        }
        Ok(meta) if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() => {
            return Err(fail("LEDGER_FAIL: bugbot snapshot coord dir is unsafe", 2));
        }
        Ok(_) => {}
    }
    Ok(Some(snap_dir))
}

fn resolve_bugbot_coord_dir(ledger_full: &Path, snapshot_id: &str) -> Result<PathBuf, B3Error> {
    if snapshot_id.len() < 32 || !is_hex64(snapshot_id) {
        return Err(fail("LEDGER_FAIL: invalid bugbot_snapshot_id", 1));
    }
    let coord_root = resolve_bugbot_coord_base_dir(ledger_full)?.join(".bugbot-coord");
    if let Ok(meta) = std::fs::symlink_metadata(&coord_root) {
        if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() {
            return Err(fail(
                "LEDGER_FAIL: .bugbot-coord is not a safe directory",
                2,
            ));
        }
    }
    let snap_dir = coord_root.join(&snapshot_id[..32]);
    if let Ok(meta) = std::fs::symlink_metadata(&snap_dir) {
        if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() {
            return Err(fail("LEDGER_FAIL: bugbot snapshot coord dir is unsafe", 2));
        }
    }
    std::fs::create_dir_all(&snap_dir)
        .map_err(|e| fail(format!("LEDGER_FAIL: create coord dir failed: {e}"), 1))?;
    Ok(snap_dir)
}

#[derive(Debug, Clone, Default)]
struct BugbotCoordState {
    snapshot_id: String,
    attempt_seq: u64,
    epoch: String,
    status: String,
    dispatch_id: String,
    dispatched_at: u64,
    owner_ledger: String,
    tree_hash: String,
    scope: String,
    base_sha: String,
    head_sha: String,
    spent_passes: i64,
    effective_max_passes: i64,
    budget_exhausted: bool,
    blockers: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
struct PendingCoordWrite {
    dir: PathBuf,
    state: BugbotCoordState,
    mark_exhausted_if_ledger_exhausted: bool,
}

fn combine_effective_max(shared_max: i64, local_max: i64) -> i64 {
    match (shared_max > 0, local_max > 0) {
        (true, true) => shared_max.min(local_max),
        (true, false) => shared_max,
        (false, true) => local_max,
        (false, false) => 0,
    }
}

fn is_canonical_unit_blocker_token(tok: &str) -> Option<&str> {
    let (uid, rest) = tok.split_once(':')?;
    if !uid.starts_with('U') || uid.len() < 2 || !uid[1..].bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (status, _) = rest.split_once(':')?;
    if matches!(
        status,
        "PENDING" | "REVIEWED" | "INCOMPLETE" | "STALE" | "BLOCKED"
    ) {
        Some(uid)
    } else {
        None
    }
}

fn parse_owner_blocker_components(raw: &str) -> Vec<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut segments: Vec<String> = Vec::new();
    for chunk in trimmed.split("; ") {
        let c = chunk.trim();
        if c.is_empty() {
            continue;
        }
        let is_start = c == "cross_unit:BLOCKED"
            || c == "final_review:BLOCKED"
            || is_canonical_unit_blocker_token(c).is_some();
        if is_start || segments.is_empty() {
            segments.push(c.to_string());
        } else if let Some(last) = segments.last_mut() {
            last.push_str("; ");
            last.push_str(c);
        }
    }
    let mut out = Vec::with_capacity(segments.len());
    for (idx, seg) in segments.into_iter().enumerate() {
        let comp_key = if seg == "cross_unit:BLOCKED" {
            "cross_unit".to_string()
        } else if seg == "final_review:BLOCKED" {
            "final_review".to_string()
        } else if let Some(uid) = is_canonical_unit_blocker_token(&seg) {
            format!("unit:{uid}")
        } else {
            format!("legacy:{idx}")
        };
        out.push((comp_key, seg));
    }
    out
}

fn ledger_active_blocker_map(ledger: &ReviewLedger) -> BTreeMap<String, String> {
    let mut active = BTreeMap::new();
    for u in &ledger.units {
        if u.status == "BLOCKED" || contains_unresolved_finding_word(&u.findings) {
            // Sanitize `;` alongside newlines so crafted finding text can never split
            // into phantom `cross_unit:BLOCKED`, `final_review:BLOCKED`, or `U0N:...` tokens.
            let f = replace_run_chars(u.findings.trim(), &['\r', '\n', ';'], ", ");
            active.insert(
                format!("unit:{}", u.unit_id),
                format!("{}:{}:{}", u.unit_id, u.status, f),
            );
        }
    }
    if ledger.meta.get("cross_unit_status").map(String::as_str) == Some("BLOCKED") {
        active.insert("cross_unit".to_string(), "cross_unit:BLOCKED".to_string());
    }
    if ledger.meta.get("final_review_status").map(String::as_str) == Some("BLOCKED") {
        active.insert(
            "final_review".to_string(),
            "final_review:BLOCKED".to_string(),
        );
    }
    active
}

fn review_independence_satisfied(ledger: &ReviewLedger, requires_indep: bool) -> bool {
    !requires_indep
        || ledger.meta.get("review_independence").map(String::as_str) == Some("INDEPENDENT")
}

struct LiveCandidateFreshness<'a> {
    can_clear: bool,
    live_requires_indep: bool,
    live_head: &'a str,
    orig_head: &'a str,
    unit_hashes: HashMap<String, String>,
    cross_unit_hash: String,
    final_review_hash: String,
    reviewed_unit_now: Option<&'a str>,
    reviewed_cross_unit_now: bool,
    reviewed_final_review_now: bool,
}

fn reconcile_owner_blockers(
    existing: Option<&str>,
    ledger: &ReviewLedger,
    freshness: Option<&LiveCandidateFreshness<'_>>,
) -> Option<String> {
    let active = ledger_active_blocker_map(ledger);
    let mut merged: BTreeMap<String, String> = BTreeMap::new();

    if let Some(prev_raw) = existing {
        let passes_used: i64 = ledger
            .meta
            .get("passes_used")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let ledger_head = ledger.meta.get("head_sha").map(String::as_str);
        let can_clear = freshness.map_or(true, |f| f.can_clear);
        let is_indep = review_independence_satisfied(ledger, true);
        let norm_size = ledger
            .meta
            .get("size_class")
            .map(|s| s.trim().to_ascii_uppercase())
            .unwrap_or_default();
        let unit_files_all: Vec<String> = ledger
            .units
            .iter()
            .flat_map(|u| split_canonical_path_csv(&u.files_csv))
            .collect();
        let has_instruction_unit = unit_files_all
            .iter()
            .any(|p| crate::guard::scope::is_behavioral_instruction_path(p));
        let unit_module_groups: HashSet<String> = unit_files_all
            .iter()
            .filter(|p| !(test_doc_or_asset_path(p) || test_test_path(p)))
            .map(|p| crate::guard::scope::get_raw_module_group(p))
            .collect();
        let meta_requires_final_rev = matches!(norm_size.as_str(), "L" | "XL" | "XXL")
            || matches!(
                ledger
                    .meta
                    .get("risk_level")
                    .map(|s| s.trim().to_ascii_uppercase())
                    .as_deref(),
                Some("HIGH" | "CRITICAL")
            )
            || ledger
                .meta
                .get("contract_files")
                .is_some_and(|c| !c.trim().is_empty() && c.trim() != "none")
            || has_instruction_unit
            || unit_module_groups.len() >= 3;
        let req_indep_for_scope = freshness.map_or(meta_requires_final_rev, |f| {
            f.live_requires_indep || meta_requires_final_rev
        }) || ledger
            .units
            .iter()
            .any(|u| matches!(u.risk.as_str(), "HIGH" | "CRITICAL"));
        let unit_is_fresh_reviewed = |u: &LedgerUnit| -> bool {
            if u.status != "REVIEWED" || contains_unresolved_finding_word(&u.findings) {
                return false;
            }
            let unit_req_indep =
                req_indep_for_scope || matches!(u.risk.as_str(), "HIGH" | "CRITICAL");
            if unit_req_indep && !is_indep {
                return false;
            }
            match freshness {
                None => true,
                Some(f) => {
                    f.can_clear
                        && f.unit_hashes
                            .get(&u.unit_id)
                            .is_some_and(|h| h == &u.unit_tree_hash)
                        && ledger_head == Some(f.live_head)
                        && (f.orig_head == f.live_head
                            || f.reviewed_unit_now == Some(u.unit_id.as_str()))
                }
            }
        };
        let cu_status = ledger.meta.get("cross_unit_status").map(String::as_str);
        let cu_is_fresh_reviewed = cu_status == Some("REVIEWED")
            && review_independence_satisfied(ledger, req_indep_for_scope)
            && match freshness {
                None => true,
                Some(f) => {
                    f.can_clear
                        && ledger
                            .meta
                            .get("cross_unit_tree_hash")
                            .is_some_and(|h| h == &f.cross_unit_hash)
                        && ledger_head == Some(f.live_head)
                        && (f.orig_head == f.live_head || f.reviewed_cross_unit_now)
                }
            };
        let fr_status = ledger.meta.get("final_review_status").map(String::as_str);
        // R4-01: final_review_status=REVIEWED always requires review_independence=INDEPENDENT
        // (matching `invoke_review_ledger_check_inner`).
        let fr_is_fresh_reviewed = fr_status == Some("REVIEWED")
            && is_indep
            && match freshness {
                None => true,
                Some(f) => {
                    f.can_clear
                        && ledger
                            .meta
                            .get("final_review_tree_hash")
                            .is_some_and(|h| h == &f.final_review_hash)
                        && ledger_head == Some(f.live_head)
                        && (f.orig_head == f.live_head || f.reviewed_final_review_now)
                }
            };
        let all_units_reviewed = if ledger.units.is_empty() {
            fr_is_fresh_reviewed && ledger.meta.contains_key("behavioral_coverage")
        } else {
            ledger.units.iter().all(unit_is_fresh_reviewed)
        };
        let cross_unit_required = requires_cross_unit(&norm_size, ledger.units.len());
        let cross_unit_ok = if cross_unit_required {
            cu_is_fresh_reviewed
        } else {
            cu_is_fresh_reviewed || cu_status == Some("N_A")
        };
        let parsed_prev = parse_owner_blocker_components(prev_raw);
        let had_final_rev_blocker = parsed_prev.iter().any(|(k, _)| k == "final_review");
        let had_cross_unit_blocker = parsed_prev.iter().any(|(k, _)| k == "cross_unit");
        let final_rev_ok = match fr_status {
            Some("REVIEWED") => fr_is_fresh_reviewed,
            Some("N_A") => !had_final_rev_blocker && !meta_requires_final_rev,
            Some(_) => false,
            None => !had_final_rev_blocker && !meta_requires_final_rev,
        };
        let legacy_all_clear = can_clear
            && passes_used > 0
            && all_units_reviewed
            && cross_unit_ok
            && (!had_cross_unit_blocker || cu_is_fresh_reviewed)
            && final_rev_ok;

        for (comp_key, tok) in parsed_prev {
            if active.contains_key(&comp_key) {
                continue;
            }
            let resolved = if !can_clear || passes_used <= 0 {
                false
            } else if let Some(uid) = comp_key.strip_prefix("unit:") {
                ledger
                    .units
                    .iter()
                    .any(|u| u.unit_id == uid && unit_is_fresh_reviewed(u))
            } else if comp_key == "cross_unit" {
                cu_is_fresh_reviewed
            } else if comp_key == "final_review" {
                fr_is_fresh_reviewed
            } else {
                legacy_all_clear
            };
            if !resolved {
                merged.insert(comp_key, tok);
            }
        }
    }

    for (k, v) in active {
        merged.insert(k, v);
    }

    if merged.is_empty() {
        return None;
    }

    let mut unit_parts: Vec<(String, String)> = Vec::new();
    let mut cu_part: Option<String> = None;
    let mut fr_part: Option<String> = None;
    let mut legacy_parts: Vec<String> = Vec::new();
    for (k, v) in merged {
        if k == "cross_unit" {
            cu_part = Some(v);
        } else if k == "final_review" {
            fr_part = Some(v);
        } else if let Some(uid) = k.strip_prefix("unit:") {
            unit_parts.push((uid.to_string(), v));
        } else {
            legacy_parts.push(v);
        }
    }
    unit_parts.sort_by(|a, b| a.0.cmp(&b.0));
    // Emit legacy tokens FIRST so subsequent canonical component headers (`U01:...`,
    // `cross_unit:BLOCKED`, `final_review:BLOCKED`) always start fresh tokens on re-parse.
    let mut ordered: Vec<String> = legacy_parts;
    ordered.extend(unit_parts.into_iter().map(|(_, v)| v));
    if let Some(c) = cu_part {
        ordered.push(c);
    }
    if let Some(f) = fr_part {
        ordered.push(f);
    }
    Some(ordered.join("; "))
}

fn sync_ledger_blockers_for_snapshot(
    dir: &Path,
    target_snap_id: &str,
    ledger: &ReviewLedger,
    owner: &str,
    freshness: Option<&LiveCandidateFreshness<'_>>,
    pending: &mut Vec<PendingCoordWrite>,
) -> Result<(), B3Error> {
    if target_snap_id.is_empty() || target_snap_id == "none" {
        return Ok(());
    }
    let key = sha256_bytes_hex(owner.as_bytes());
    let update = |state: &mut BugbotCoordState| {
        if state.snapshot_id != target_snap_id {
            return false;
        }
        let existing = state.blockers.get(&key).map(String::as_str);
        match reconcile_owner_blockers(existing, ledger, freshness) {
            None => state.blockers.remove(&key).is_some(),
            Some(next) if existing == Some(next.as_str()) => false,
            Some(next) => {
                state.blockers.insert(key, next);
                true
            }
        }
    };
    if let Some(item) = pending.iter_mut().find(|item| item.dir == dir) {
        update(&mut item.state);
    } else if let Some(mut state) = read_bugbot_coord_state(dir)? {
        if update(&mut state) {
            pending.push(PendingCoordWrite {
                dir: dir.to_owned(),
                state,
                mark_exhausted_if_ledger_exhausted: false,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
fn sync_ledger_blockers(
    dir: &Path,
    ledger: &ReviewLedger,
    owner: &str,
    pending: &mut Vec<PendingCoordWrite>,
) -> Result<(), B3Error> {
    let snap = ledger
        .meta
        .get("bugbot_snapshot_id")
        .map(String::as_str)
        .unwrap_or("");
    sync_ledger_blockers_for_snapshot(dir, snap, ledger, owner, None, pending)
}

fn is_active_coord_owner(
    cst: &BugbotCoordState,
    snap_id: &str,
    scope: &str,
    dispatch_id: &str,
    owner_key: &str,
) -> bool {
    cst.snapshot_id == snap_id
        && cst.scope == scope
        && cst.dispatch_id == dispatch_id
        && cst.owner_ledger == owner_key
        && cst.status == "dispatched"
}

fn flush_pending_coord_writes(
    pending: Vec<PendingCoordWrite>,
    ledger_exhausted: bool,
    eff_max_p: i64,
) -> Result<(), B3Error> {
    for mut item in pending {
        let cap = combine_effective_max(item.state.effective_max_passes, eff_max_p);
        item.state.effective_max_passes = cap;
        if item.mark_exhausted_if_ledger_exhausted
            && (ledger_exhausted || (cap > 0 && item.state.spent_passes >= cap))
        {
            item.state.budget_exhausted = true;
        }
        write_bugbot_coord_state(&item.dir, &item.state)?;
    }
    Ok(())
}

fn read_bugbot_coord_state(snap_dir: &Path) -> Result<Option<BugbotCoordState>, B3Error> {
    let state_path = snap_dir.join("state.kv");
    match std::fs::symlink_metadata(&state_path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(fail(
                format!("LEDGER_FAIL: inspect bugbot coord state failed: {e}"),
                1,
            ))
        }
        Ok(m) if is_reparse_or_symlink_meta(&m) || !m.is_file() => {
            return Err(fail("LEDGER_FAIL: bugbot coord state is unsafe", 2));
        }
        Ok(_) => {}
    }
    let raw = std::fs::read_to_string(&state_path).map_err(|e| {
        fail(
            format!("LEDGER_FAIL: read bugbot coord state failed: {e}"),
            1,
        )
    })?;
    let mut kv: HashMap<String, String> = HashMap::new();
    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(eq) = t.find('=') {
            kv.insert(t[..eq].trim().to_string(), t[eq + 1..].trim().to_string());
        }
    }
    let get = |k: &str| kv.get(k).cloned().unwrap_or_default();
    let mut blockers: BTreeMap<String, String> = kv
        .iter()
        .filter_map(|(k, v)| {
            k.strip_prefix("blocker.")
                .map(|id| (id.to_string(), v.clone()))
        })
        .collect();
    // Preserve pre-upgrade reports. Never silently clear an ambiguous legacy owner.
    if let Some(summary) = kv.get("unresolved_findings").filter(|s| !s.is_empty()) {
        blockers.insert(
            sha256_bytes_hex(get("blocker_ledger").as_bytes()),
            summary.clone(),
        );
    }
    Ok(Some(BugbotCoordState {
        snapshot_id: get("snapshot_id"),
        attempt_seq: get("attempt_seq").parse().unwrap_or(0),
        epoch: get("epoch"),
        status: get("status"),
        dispatch_id: get("dispatch_id"),
        dispatched_at: get("dispatched_at").parse().unwrap_or(0),
        owner_ledger: get("owner_ledger"),
        tree_hash: get("tree_hash"),
        scope: get("scope"),
        base_sha: get("base_sha"),
        head_sha: get("head_sha"),
        spent_passes: get("spent_passes").parse().unwrap_or(0),
        effective_max_passes: get("effective_max_passes").parse().unwrap_or(0),
        budget_exhausted: get("budget_exhausted").eq_ignore_ascii_case("true"),
        blockers,
    }))
}

fn write_bugbot_coord_state(snap_dir: &Path, st: &BugbotCoordState) -> Result<(), B3Error> {
    let state_path = snap_dir.join("state.kv");
    if let Ok(m) = std::fs::symlink_metadata(&state_path) {
        if is_reparse_or_symlink_meta(&m) {
            return Err(fail("LEDGER_FAIL: bugbot coord state is an unsafe link", 2));
        }
    }
    let mut body = format!(
        "snapshot_id={}\nattempt_seq={}\nepoch={}\nstatus={}\ndispatch_id={}\ndispatched_at={}\nowner_ledger={}\ntree_hash={}\nscope={}\nbase_sha={}\nhead_sha={}\nspent_passes={}\neffective_max_passes={}\nbudget_exhausted={}\n",
        st.snapshot_id,
        st.attempt_seq,
        st.epoch,
        st.status,
        st.dispatch_id,
        st.dispatched_at,
        st.owner_ledger,
        st.tree_hash,
        st.scope,
        st.base_sha,
        st.head_sha,
        st.spent_passes,
        st.effective_max_passes,
        st.budget_exhausted
    );
    for (owner, summary) in &st.blockers {
        body.push_str(&format!("blocker.{owner}={summary}\n"));
    }
    write_atomic_lf(&state_path, &body)
}

fn ledger_recorded_lock_snaps(ledger: &ReviewLedger) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(sid) = ledger.meta.get("bugbot_snapshot_id") {
        if is_hex64(sid) {
            out.push(sid.clone());
        }
    }
    if out.is_empty() {
        if let Some(did) = ledger.meta.get("bugbot_dispatch_id") {
            if is_hex64(did) {
                out.push(did.clone());
            }
        }
    }
    out
}

fn acquire_ordered_snap_locks(
    ledger_full: &Path,
    snap_ids: &[String],
) -> Result<(HashMap<String, PathBuf>, Vec<StateLockGuard>), B3Error> {
    let mut coord_dirs = HashMap::new();
    let mut uniq_targets: Vec<(String, PathBuf)> = Vec::new();
    for sid in snap_ids {
        if !is_hex64(sid) || coord_dirs.contains_key(sid) {
            continue;
        }
        let dir = resolve_bugbot_coord_dir(ledger_full, sid)?;
        let canon = normalize_key_case(&canonical_display_path(&dir));
        coord_dirs.insert(sid.clone(), dir.clone());
        if !uniq_targets.iter().any(|(k, _)| k == &canon) {
            uniq_targets.push((canon, dir));
        }
    }
    uniq_targets.sort_by(|a, b| a.0.cmp(&b.0));
    let mut locks = Vec::with_capacity(uniq_targets.len() + 1);
    // Serialize budget decisions across snapshot IDs before taking narrower locks.
    if let Some((_, dir)) = uniq_targets.first() {
        locks.push(StateLockGuard::acquire(
            dir.parent().expect("snapshot root"),
            "LEDGER_FAIL",
        )?);
    }
    for (_, dir) in uniq_targets {
        locks.push(StateLockGuard::acquire(&dir, "LEDGER_FAIL")?);
    }
    Ok((coord_dirs, locks))
}

// Execution evidence belongs to one snapshot. The review budget spans edits
// and stage changes within the same run and review base. Count each reservation
// once from its own state.kv, including work already dispatched on other trees.
fn other_snapshot_budget(live_dir: &Path, base: &str) -> Result<(i64, i64, bool), B3Error> {
    let root = live_dir.parent().expect("snapshot directory has a parent");
    let io_error = |e| fail(format!("LEDGER_FAIL: inspect Bugbot review budget: {e}"), 1);
    let mut used = 0i64;
    let mut cap = 0;
    let mut exhausted = false;
    for entry in std::fs::read_dir(root).map_err(io_error)? {
        let entry = entry.map_err(io_error)?;
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path == live_dir || name.len() != 32 || !name.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let meta = std::fs::symlink_metadata(&path).map_err(io_error)?;
        if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() {
            return Err(fail("LEDGER_FAIL: unsafe Bugbot budget directory", 2));
        }
        let Some(state) = read_bugbot_coord_state(&path)? else {
            continue;
        };
        if !is_hex64(&state.snapshot_id)
            || !state.snapshot_id.starts_with(name.as_ref())
            || !is_hex40(&state.base_sha)
            || state.spent_passes < 0
        {
            return Err(fail("LEDGER_CORRUPT: invalid Bugbot budget state", 2));
        }
        if state.base_sha == base {
            used = used
                .saturating_add(state.spent_passes)
                .saturating_add(i64::from(state.status == "dispatched"));
            cap = combine_effective_max(cap, state.effective_max_passes);
            exhausted |= state.budget_exhausted;
        }
    }
    Ok((used, cap, exhausted))
}

fn queue_supersede_coord_dispatch(
    snap_dir: &Path,
    owner_key: &str,
    dispatch_id: &str,
    local_max_passes: i64,
    mark_exhausted: bool,
    pending: &mut Vec<PendingCoordWrite>,
) -> Result<(), B3Error> {
    if let Some(mut cst) = read_bugbot_coord_state(snap_dir)? {
        if cst.owner_ledger == owner_key
            && (dispatch_id.is_empty() || cst.dispatch_id == dispatch_id)
            && cst.status == "dispatched"
        {
            cst.status = "superseded".to_string();
            cst.dispatched_at = 0;
            cst.spent_passes += 1;
            cst.effective_max_passes =
                combine_effective_max(cst.effective_max_passes, local_max_passes);
            if mark_exhausted
                || (cst.effective_max_passes > 0 && cst.spent_passes >= cst.effective_max_passes)
            {
                cst.budget_exhausted = true;
            }
            pending.push(PendingCoordWrite {
                dir: snap_dir.to_path_buf(),
                state: cst,
                mark_exhausted_if_ledger_exhausted: false,
            });
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn persist_abandoned_bugbot_exhausted(
    ledger: &mut ReviewLedger,
    ledger_full: &Path,
    owner_key: &str,
    live_coord_dir: &Path,
    live_snap_id: &str,
    eff_scope: &str,
    prev_id: &str,
    passes_after_abandon: i64,
    eff_max_chk: i64,
    abandoned_kind: &str,
    mut pending: Vec<PendingCoordWrite>,
) -> Result<(), B3Error> {
    ledger
        .meta
        .insert("passes_used".to_string(), passes_after_abandon.to_string());
    ledger.pass_entries.push(PassLogEntry {
        seq: passes_after_abandon,
        scope: "bugbot".to_string(),
        kind: abandoned_kind.to_string(),
        delta: 1,
    });
    if eff_max_chk > 0 && passes_after_abandon > eff_max_chk {
        ledger
            .meta
            .insert("budget_status".to_string(), "EXHAUSTED".to_string());
    }
    ledger
        .meta
        .insert("bugbot_status".to_string(), "incomplete".to_string());
    ledger
        .meta
        .insert("bugbot_tree_hash".to_string(), "none".to_string());
    ledger
        .meta
        .insert("bugbot_snapshot_id".to_string(), "none".to_string());
    ledger
        .meta
        .insert("bugbot_dispatch_id".to_string(), "none".to_string());
    ledger
        .meta
        .insert("bugbot_base_sha".to_string(), "none".to_string());
    ledger
        .meta
        .insert("bugbot_head_sha".to_string(), "none".to_string());
    ledger
        .meta
        .insert("bugbot_dispatched_at".to_string(), "0".to_string());
    if let Some(mut cs) = read_bugbot_coord_state(live_coord_dir)? {
        if is_active_coord_owner(&cs, live_snap_id, eff_scope, prev_id, owner_key) {
            cs.status = "incomplete".to_string();
            cs.dispatched_at = 0;
            cs.spent_passes += 1;
            cs.effective_max_passes = combine_effective_max(cs.effective_max_passes, eff_max_chk);
            cs.budget_exhausted = true;
            pending.push(PendingCoordWrite {
                dir: live_coord_dir.to_path_buf(),
                state: cs,
                mark_exhausted_if_ledger_exhausted: false,
            });
        }
    }
    let rendered = serialize_review_ledger(ledger)?;
    flush_pending_coord_writes(pending, true, eff_max_chk)?;
    write_atomic_lf(ledger_full, &rendered)?;
    update_active_ledger_pointer(ledger_full)?;
    Ok(())
}

fn has_filtered_dirty_paths(maps: &TreeFingerprintMaps, ign_paths: &[String]) -> bool {
    maps.dirty_all.iter().any(|p| {
        let np = normalize_path_value(p);
        !np.is_empty()
            && !test_checkpoint_path(&np)
            && (ign_paths.is_empty() || !test_path_match(&np, ign_paths))
    })
}

fn repo_has_uncommitted_masking_changes(
    root: &Path,
    ign_paths: &[String],
    pre_wt: Option<(&TreeFingerprintMaps, &str)>,
) -> Result<bool, B3Error> {
    if let Some((maps, _)) = pre_wt {
        return Ok(has_filtered_dirty_paths(maps, ign_paths));
    }
    let maps = collect_tree_fingerprint_maps(root, &[], ign_paths, "")?;
    Ok(has_filtered_dirty_paths(&maps, ign_paths))
}

#[allow(clippy::too_many_arguments)]
fn validate_bugbot_scope_for_target(
    root: &Path,
    target_ref: &str,
    target_commit_sha: &str,
    base_sha: &str,
    scope: &str,
    ign_paths: &[String],
    pre_wt: Option<(&TreeFingerprintMaps, &str)>,
    check_live_dirty: bool,
) -> Result<(), B3Error> {
    if target_ref != "working_tree" {
        if matches!(scope, "full_working_tree" | "uncommitted") {
            return Err(fail(
                format!(
                    "LEDGER_INCOMPLETE: bugbot_scope={scope} cannot certify commit-bound target ({target_ref})"
                ),
                2,
            ));
        }
        if check_live_dirty {
            let live_checkout_head = try_rev_parse_commit(root, "HEAD")?.ok_or_else(|| {
                fail(
                    "LEDGER_INCOMPLETE: checkout HEAD cannot be resolved for committed Bugbot review",
                    2,
                )
            })?;
            if !target_commit_sha.is_empty() && live_checkout_head != target_commit_sha {
                return Err(fail(
                    format!(
                        "LEDGER_INCOMPLETE: checkout HEAD ({live_checkout_head}) does not match target '{target_ref}' ({target_commit_sha}); native Bugbot inspects the active checkout"
                    ),
                    2,
                ));
            }
            if scope == "full_committed" && !base_sha.is_empty() && !target_commit_sha.is_empty() {
                let eff_mb = resolve_effective_merge_base(root, base_sha, target_commit_sha)?;
                if eff_mb != base_sha {
                    return Err(fail(
                        format!(
                            "LEDGER_INCOMPLETE: effective merge-base ({eff_mb}) does not match base_sha ({base_sha}) for target ({target_commit_sha})"
                        ),
                        2,
                    ));
                }
            }
            if scope == "full_committed"
                && repo_has_uncommitted_masking_changes(root, ign_paths, pre_wt)?
            {
                return Err(fail(
                    format!(
                        "LEDGER_INCOMPLETE: working tree has uncommitted changes masking committed target ({target_ref}); native Bugbot branch changes inspects committed+staged+unstaged"
                    ),
                    2,
                ));
            }
        }
    } else if scope == "full_committed" {
        return Err(fail(
            "LEDGER_INCOMPLETE: bugbot_scope=full_committed requires a commit-bound --target-ref",
            2,
        ));
    }
    Ok(())
}

fn update_active_ledger_pointer(ledger_full: &Path) -> Result<(), B3Error> {
    let Some((review_dir, rel_val)) = find_review_loop_rel(ledger_full) else {
        return Ok(());
    };
    let pointer = review_dir.join("active-ledger");
    if let Ok(meta) = std::fs::symlink_metadata(&pointer) {
        if is_reparse_or_symlink_meta(&meta) {
            return Err(fail(
                "LEDGER_FAIL: review-loop/active-ledger is an unsafe link",
                2,
            ));
        }
    }
    write_atomic_lf(&pointer, &format!("{rel_val}\n"))?;
    Ok(())
}

fn is_valid_unit_id_str(s: &str) -> bool {
    let Some(rest) = s.strip_prefix('U') else {
        return false;
    };
    rest.len() >= 2 && rest.bytes().all(|b| b.is_ascii_digit())
}

fn read_review_ledger_text(full_path: &Path) -> Result<String, B3Error> {
    let meta_fs = std::fs::symlink_metadata(full_path)
        .map_err(|e| fail(format!("LEDGER_FAIL: failed inspecting ledger: {e}"), 1))?;
    if is_reparse_or_symlink_meta(&meta_fs) || !meta_fs.is_file() {
        return Err(fail(
            "LEDGER_FAIL: ledger path is not a regular non-link file",
            2,
        ));
    }
    if meta_fs.len() > 2 * 1024 * 1024 {
        return Err(fail("LEDGER_CORRUPT: ledger exceeds size limit", 1));
    }
    std::fs::read_to_string(full_path)
        .map_err(|e| fail(format!("LEDGER_FAIL: failed reading ledger: {e}"), 1))
}

pub(crate) fn parse_review_ledger(full_path: &Path) -> Result<ReviewLedger, B3Error> {
    parse_review_ledger_text(&read_review_ledger_text(full_path)?)
}

fn parse_review_ledger_text(raw: &str) -> Result<ReviewLedger, B3Error> {
    let normalized = raw.replace("\r\n", "\n");
    if normalized.contains('\r') {
        return Err(fail("LEDGER_CORRUPT: bare carriage return", 1));
    }
    let mut meta: HashMap<String, String> = HashMap::new();
    let mut units: Vec<LedgerUnit> = Vec::new();
    let mut pass_entries: Vec<PassLogEntry> = Vec::new();

    for raw_ln in normalized.split('\n') {
        let ln = raw_ln.trim();
        if ln.is_empty() || ln.starts_with('#') {
            continue;
        }
        if crate::fs::has_control_chars(ln) {
            return Err(fail("LEDGER_CORRUPT: control character in ledger", 1));
        }
        if ln.starts_with('|') {
            let Some(cols) = crate::guard::paths::split_md_table_cells(ln) else {
                // Separator row: still require canonical 12-column width.
                if ln.trim_matches('|').split('|').count() != 12 {
                    return Err(fail("LEDGER_CORRUPT: malformed unit row column count", 1));
                }
                continue;
            };
            if cols.len() != 12 {
                return Err(fail("LEDGER_CORRUPT: malformed unit row column count", 1));
            }
            if cols[0] == "unit_id" {
                continue;
            }
            if !is_valid_unit_id_str(&cols[0]) {
                return Err(fail(
                    format!("LEDGER_CORRUPT: invalid unit_id '{}'", cols[0]),
                    1,
                ));
            }
            if units.iter().any(|u| u.unit_id == cols[0]) {
                return Err(fail(
                    format!("LEDGER_CORRUPT: duplicate unit_id '{}'", cols[0]),
                    1,
                ));
            }
            if cols[2].is_empty()
                || !cols[2].bytes().all(|b| b.is_ascii_digit())
                || cols[3].is_empty()
                || !cols[3].bytes().all(|b| b.is_ascii_digit())
            {
                return Err(fail("LEDGER_CORRUPT: invalid unit row numeric field", 1));
            }
            units.push(LedgerUnit {
                unit_id: cols[0].clone(),
                group: cols[1].clone(),
                files_cnt: cols[2]
                    .parse()
                    .map_err(|_| fail("LEDGER_CORRUPT: invalid unit row numeric field", 1))?,
                lines_cnt: cols[3]
                    .parse()
                    .map_err(|_| fail("LEDGER_CORRUPT: invalid unit row numeric field", 1))?,
                risk: cols[4].clone(),
                specialists: cols[5].clone(),
                rationale: cols[6].clone(),
                status: cols[7].clone(),
                findings: cols[8].clone(),
                verify_receipt: cols[9].clone(),
                unit_tree_hash: cols[10].clone(),
                files_csv: cols[11].clone(),
            });
            continue;
        }
        if ln.starts_with("pass|") {
            let cols: Vec<&str> = ln.split('|').collect();
            if cols.len() == 5 {
                let Ok(seq) = cols[1].parse::<i64>() else {
                    return Err(fail("LEDGER_CORRUPT: invalid pass log seq", 1));
                };
                let Ok(delta) = cols[4].parse::<i64>() else {
                    return Err(fail("LEDGER_CORRUPT: invalid pass log delta", 1));
                };
                if seq <= 0 || delta <= 0 {
                    return Err(fail("LEDGER_CORRUPT: invalid pass log bounds", 1));
                }
                if let Some(prev) = pass_entries.last() {
                    if seq <= prev.seq {
                        return Err(fail("LEDGER_CORRUPT: non-monotonic pass log seq", 1));
                    }
                }
                pass_entries.push(PassLogEntry {
                    seq,
                    scope: cols[2].to_string(),
                    kind: cols[3].to_string(),
                    delta,
                });
            } else {
                return Err(fail("LEDGER_CORRUPT: malformed pass log row", 1));
            }
            continue;
        }
        let Some(eq) = ln.find('=') else {
            return Err(fail(format!("LEDGER_CORRUPT: unexpected line '{ln}'"), 1));
        };
        if eq < 1 {
            return Err(fail(format!("LEDGER_CORRUPT: unexpected line '{ln}'"), 1));
        }
        let k = ln[..eq].trim().to_string();
        if !is_valid_ledger_meta_key(&k) {
            return Err(fail(format!("LEDGER_CORRUPT: invalid key '{k}'"), 1));
        }
        let v = ln[eq + 1..].trim().to_string();
        if meta.contains_key(&k) {
            return Err(fail(format!("LEDGER_CORRUPT: duplicate key '{k}'"), 1));
        }
        meta.insert(k, v);
    }

    for req in [
        "schema",
        "base_sha",
        "head_sha",
        "target_ref",
        "target_sha",
        "snapshot_sha",
        "size_class",
        "risk_level",
        "risk_signals",
        "recommended_specialists",
        "l1_specialists",
        "l1_skip_rationale",
        "contract_files",
        "generated_files",
        "max_concurrency",
        "max_passes",
        "passes_used",
        "budget_status",
        "cross_unit_status",
        "cross_unit_tree_hash",
        "unit_count",
    ] {
        if !meta.get(req).is_some_and(|v| !v.is_empty()) {
            return Err(fail(format!("LEDGER_CORRUPT: missing key '{req}'"), 1));
        }
    }

    let origin = meta.get("adaptive_origin");
    let adaptive_policy = meta.get("adaptive_policy_sha256");
    if origin.is_some() != adaptive_policy.is_some()
        || [
            "adaptive_policy_values",
            "adaptive_origin_head",
            "adaptive_origin_snapshot",
            "adaptive_origin_inventory_sha256",
            "adaptive_origin_repo_identity",
            "adaptive_origin_base",
            "adaptive_origin_target",
        ]
        .iter()
        .any(|key| origin.is_some() != meta.contains_key(*key))
        || [
            "adaptive_origin_head",
            "adaptive_origin_snapshot",
            "adaptive_origin_base",
        ]
        .iter()
        .any(|key| meta.get(*key).is_some_and(|v| !is_hex40(v)))
        || [
            "adaptive_origin_inventory_sha256",
            "adaptive_origin_repo_identity",
        ]
        .iter()
        .any(|key| meta.get(*key).is_some_and(|v| !is_hex64(v)))
        || origin.is_some_and(|s| !matches!(s.as_str(), "default" | "explicit"))
        || adaptive_policy.is_some_and(|s| !is_hex64(s))
        || meta
            .get("adaptive_cap_restricted")
            .is_some_and(|s| s != "true")
        || (origin.is_some_and(|s| s == "explicit")
            && !meta.contains_key("adaptive_cap_restricted"))
        || meta.get("adaptive_transition").is_some_and(|s| {
            !matches!(s.as_str(), "v1" | "mandatory_v1" | "mandatory_v2")
                || origin.map(String::as_str) != Some("default")
                || !meta.contains_key("reconciled_from_sha256")
                || meta.contains_key("adaptive_cap_restricted")
        })
    {
        return Err(fail(
            "LEDGER_CORRUPT: invalid adaptive capacity provenance",
            1,
        ));
    }

    if meta["schema"] != "b3-review-ledger-v1" {
        return Err(fail(
            format!("LEDGER_CORRUPT: unsupported schema '{}'", meta["schema"]),
            1,
        ));
    }
    if !is_hex40(&meta["base_sha"]) {
        return Err(fail("LEDGER_CORRUPT: invalid base_sha", 1));
    }
    if !is_hex40(&meta["head_sha"]) {
        return Err(fail("LEDGER_CORRUPT: invalid head_sha", 1));
    }

    if meta["target_ref"] == "working_tree" {
        if meta["target_sha"] != "none" {
            return Err(fail("LEDGER_CORRUPT: invalid target_sha", 1));
        }
    } else if !is_hex40(&meta["target_sha"]) {
        return Err(fail("LEDGER_CORRUPT: invalid target_sha", 1));
    }

    if meta["max_passes"].is_empty()
        || !meta["max_passes"].bytes().all(|b| b.is_ascii_digit())
        || meta["passes_used"].is_empty()
        || !meta["passes_used"].bytes().all(|b| b.is_ascii_digit())
    {
        return Err(fail("LEDGER_CORRUPT: invalid pass counter", 1));
    }

    if !meta
        .get("review_independence")
        .is_some_and(|v| !v.is_empty())
    {
        return Err(fail("LEDGER_CORRUPT: missing review_independence", 1));
    }
    if !matches!(
        meta["review_independence"].as_str(),
        "UNKNOWN" | "INDEPENDENT" | "SINGLE_AGENT_LIMIT"
    ) {
        return Err(fail(
            format!(
                "LEDGER_CORRUPT: invalid review_independence '{}'",
                meta["review_independence"]
            ),
            1,
        ));
    }

    if !matches!(meta["budget_status"].as_str(), "OK" | "EXHAUSTED") {
        return Err(fail(
            format!(
                "LEDGER_CORRUPT: invalid budget_status '{}'",
                meta["budget_status"]
            ),
            1,
        ));
    }

    if !matches!(
        meta["cross_unit_status"].as_str(),
        "PENDING" | "INCOMPLETE" | "REVIEWED" | "BLOCKED" | "STALE" | "N_A"
    ) {
        return Err(fail(
            format!(
                "LEDGER_CORRUPT: invalid cross_unit_status '{}'",
                meta["cross_unit_status"]
            ),
            1,
        ));
    }

    if normalize_size_class(&meta["size_class"]).is_none() {
        return Err(fail(
            format!(
                "LEDGER_CORRUPT: invalid size_class '{}'",
                meta["size_class"]
            ),
            1,
        ));
    }
    let declared_units = meta["unit_count"].parse::<usize>().unwrap_or(usize::MAX);
    if declared_units != units.len() {
        return Err(fail("LEDGER_CORRUPT: unit_count mismatch", 1));
    }

    // Option C (C2): All-or-nothing tamper-evident validation for v1 dependency witness keys.
    let witness_ver = meta.get("reconcile_dep_witness_version");
    if [
        "reconcile_dep_witness_snapshot",
        "reconcile_dep_witness_sha256",
        "reconcile_unit_witnesses",
    ]
    .iter()
    .any(|k| witness_ver.is_some() != meta.contains_key(*k))
    {
        return Err(fail(
            "LEDGER_CORRUPT: incomplete dependency witness metadata",
            1,
        ));
    }
    if let Some(ver) = witness_ver {
        if ver != reconcile_dep::WITNESS_VERSION {
            return Err(fail(
                format!("LEDGER_CORRUPT: unsupported reconcile_dep_witness_version '{ver}'"),
                1,
            ));
        }
        let w_snap = &meta["reconcile_dep_witness_snapshot"];
        let w_sha = &meta["reconcile_dep_witness_sha256"];
        let w_raw = &meta["reconcile_unit_witnesses"];
        if !is_hex40(w_snap) || !is_hex64(w_sha) {
            return Err(fail(
                "LEDGER_CORRUPT: invalid dependency witness snapshot or sha256",
                1,
            ));
        }
        let parsed_w = reconcile_dep::parse_unit_witnesses(w_raw)
            .map_err(|e| fail(format!("LEDGER_CORRUPT: {e}"), 1))?;
        let unit_rows: Vec<(String, String, String)> = units
            .iter()
            .map(|u| {
                (
                    u.unit_id.clone(),
                    u.files_csv.clone(),
                    u.unit_tree_hash.clone(),
                )
            })
            .collect();
        let expected_sha = reconcile_dep::compute_witness_sha256(w_snap, &parsed_w, &unit_rows);
        if w_sha != &expected_sha {
            return Err(fail(
                "LEDGER_CORRUPT: dependency witness sha256 mismatch",
                1,
            ));
        }
    }

    if let Some(bm) = meta.get("bugbot_mode") {
        if ReviewBugbotMode::parse(bm).is_none() {
            return Err(fail(
                format!("LEDGER_CORRUPT: invalid bugbot_mode '{bm}'"),
                1,
            ));
        }
    }
    if let Some(bs) = meta.get("bugbot_status") {
        if !matches!(
            bs.as_str(),
            "not_run" | "dispatched" | "completed" | "unavailable" | "incomplete" | "failed"
        ) {
            return Err(fail(
                format!("LEDGER_CORRUPT: invalid bugbot_status '{bs}'"),
                1,
            ));
        }
    }
    if let Some(bh) = meta.get("bugbot_tree_hash") {
        if bh != "none" && !is_hex40(bh) {
            return Err(fail("LEDGER_CORRUPT: invalid bugbot_tree_hash", 1));
        }
    }
    if let Some(bsc) = meta.get("bugbot_scope") {
        if !is_valid_bugbot_scope(bsc) {
            return Err(fail(
                format!("LEDGER_CORRUPT: invalid bugbot_scope '{bsc}'"),
                1,
            ));
        }
    }
    if let Some(bid) = meta.get("bugbot_dispatch_id") {
        if bid != "none" && !is_hex64(bid) {
            return Err(fail("LEDGER_CORRUPT: invalid bugbot_dispatch_id", 1));
        }
    }
    if let Some(bbs) = meta.get("bugbot_base_sha") {
        if bbs != "none" && !is_hex40(bbs) {
            return Err(fail("LEDGER_CORRUPT: invalid bugbot_base_sha", 1));
        }
    }
    if let Some(bhs) = meta.get("bugbot_head_sha") {
        if bhs != "none" && !is_hex40(bhs) {
            return Err(fail("LEDGER_CORRUPT: invalid bugbot_head_sha", 1));
        }
    }
    if let Some(bd) = meta.get("bugbot_dispatches") {
        if bd.is_empty() || !bd.bytes().all(|b| b.is_ascii_digit()) || bd.parse::<i64>().is_err() {
            return Err(fail("LEDGER_CORRUPT: invalid bugbot_dispatches", 1));
        }
    }
    for k in ["bugbot_attempt_seq", "bugbot_dispatched_at"] {
        if meta.get(k).is_some_and(|v| v.parse::<u64>().is_err()) {
            return Err(fail(format!("LEDGER_CORRUPT: invalid {k}"), 1));
        }
    }
    if let Some(bc) = meta.get("behavioral_coverage") {
        if let Err(e) = parse_behavioral_coverage_entries(bc) {
            return Err(fail(format!("LEDGER_CORRUPT: {e}"), 1));
        }
    }
    if let Some(frs) = meta.get("final_review_status") {
        if !is_valid_final_review_status(frs) {
            return Err(fail(
                format!("LEDGER_CORRUPT: invalid final_review_status '{frs}'"),
                1,
            ));
        }
    }
    if let Some(sph) = meta.get("specialist_tree_hash") {
        if sph != "none" && !is_hex40(sph) {
            return Err(fail("LEDGER_CORRUPT: invalid specialist_tree_hash", 1));
        }
    }
    if let Some(srh) = meta.get("specialist_rationale_tree_hash") {
        if srh != "none" && !is_hex40(srh) {
            return Err(fail(
                "LEDGER_CORRUPT: invalid specialist_rationale_tree_hash",
                1,
            ));
        }
    }
    let has_ledger_rev_sp = meta
        .get("reviewed_specialists")
        .is_some_and(|s| !s.trim().is_empty() && s.trim() != "none");
    let has_ledger_sp_rat = meta
        .get("specialist_rationale")
        .is_some_and(|s| !s.trim().is_empty() && s.trim() != "none");
    if has_ledger_rev_sp
        && !meta
            .get("specialist_tree_hash")
            .is_some_and(|h| is_hex40(h))
    {
        return Err(fail(
            "LEDGER_CORRUPT: specialist evidence requires valid specialist_tree_hash",
            1,
        ));
    }
    if has_ledger_sp_rat
        && !meta
            .get("specialist_rationale_tree_hash")
            .or_else(|| meta.get("specialist_tree_hash"))
            .is_some_and(|h| is_hex40(h))
    {
        return Err(fail(
            "LEDGER_CORRUPT: specialist rationale requires valid specialist_rationale_tree_hash",
            1,
        ));
    }
    if let Some(frh) = meta.get("final_review_tree_hash") {
        if frh != "none" && !is_hex40(frh) {
            return Err(fail("LEDGER_CORRUPT: invalid final_review_tree_hash", 1));
        }
    }
    if meta.get("final_review_status").map(String::as_str) == Some("REVIEWED")
        && !meta
            .get("final_review_tree_hash")
            .is_some_and(|h| is_hex40(h))
    {
        return Err(fail(
            "LEDGER_CORRUPT: final_review_status=REVIEWED requires valid final_review_tree_hash",
            1,
        ));
    }

    let used_p_hdr: i64 = meta["passes_used"]
        .parse()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid passes_used range", 1))?;
    let max_p_hdr: i64 = meta["max_passes"]
        .parse()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid max_passes range", 1))?;
    if max_p_hdr <= 0 || used_p_hdr < 0 {
        return Err(fail("LEDGER_CORRUPT: invalid pass counter bounds", 1));
    }
    let logged_passes = pass_entries.iter().try_fold(0i64, |sum, p| {
        sum.checked_add(p.delta)
            .ok_or_else(|| fail("LEDGER_CORRUPT: pass log overflow", 1))
    })?;
    if pass_entries.last().is_some_and(|p| p.seq > used_p_hdr) {
        return Err(fail(
            "LEDGER_CORRUPT: pass log sequence exceeds passes_used",
            1,
        ));
    }
    if used_p_hdr < logged_passes {
        return Err(fail(
            format!(
                "LEDGER_CORRUPT: passes_used ({used_p_hdr}) below pass log total ({logged_passes})"
            ),
            1,
        ));
    }

    Ok(ReviewLedger {
        meta,
        units,
        pass_entries,
        verified_receipts: Vec::new(),
    })
}

fn resolve_ledger_target_commit(root: &Path, target_ref_val: &str) -> Result<String, B3Error> {
    try_rev_parse_commit(root, target_ref_val)?.ok_or_else(|| {
        fail(
            format!("LEDGER_STALE: target_ref '{target_ref_val}' cannot be resolved"),
            2,
        )
    })
}

fn contains_unresolved_finding_word(findings: &str) -> bool {
    const TAGS: &[&str] = &[
        "OPEN",
        "FIXED",
        "CONFIRMED",
        "NEW",
        "INVESTIGATING",
        "REOPENED",
        "UNRESOLVED",
        "BLOCKED",
    ];
    let bytes = findings.as_bytes();
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut i = 0;
    while i < bytes.len() {
        if !is_word(bytes[i]) {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && is_word(bytes[i]) {
            i += 1;
        }
        let tok = &findings[start..i];
        if TAGS.iter().any(|t| tok.eq_ignore_ascii_case(t)) {
            return true;
        }
    }
    false
}

pub(crate) fn invoke_review_ledger_check(
    root: &Path,
    ledger_full: &Path,
    ledger_rel: &str,
    ign_paths: &[String],
) -> Result<LedgerCheckResult, B3Error> {
    invoke_review_ledger_check_for_commit(root, ledger_full, ledger_rel, ign_paths, None)
}

pub(crate) fn invoke_review_ledger_check_for_commit(
    root: &Path,
    ledger_full: &Path,
    ledger_rel: &str,
    ign_paths: &[String],
    receipt_commit_sha: Option<&str>,
) -> Result<LedgerCheckResult, B3Error> {
    let resolved = resolve_config(Some(root), None, &[]);
    if let Some(err) = resolved.key_validation_error("review.bugbot") {
        return Err(fail(format!("LEDGER_BLOCKED: CONFIG_INVALID: {err}"), 2));
    }
    let cfg = resolved.config;
    invoke_review_ledger_check_inner(
        root,
        ledger_full,
        ledger_rel,
        ign_paths,
        &cfg,
        receipt_commit_sha,
        None,
        None,
    )
}

fn assert_no_bugbot_mode_downgrade(
    ledger: &ReviewLedger,
    live: ReviewBugbotMode,
) -> Result<(), B3Error> {
    let ledger_bb_mode = ledger
        .meta
        .get("bugbot_mode")
        .and_then(|s| ReviewBugbotMode::parse(s));
    if ledger_bb_mode == Some(ReviewBugbotMode::Required) && live != ReviewBugbotMode::Required {
        return Err(fail(
            format!(
                "LEDGER_STALE: ledger bugbot_mode=required invalidated by live config ({})",
                live.as_str()
            ),
            2,
        ));
    }
    if ledger_bb_mode == Some(ReviewBugbotMode::Auto) && live == ReviewBugbotMode::Off {
        return Err(fail(
            "LEDGER_STALE: ledger bugbot_mode=auto invalidated by live config (off)",
            2,
        ));
    }
    Ok(())
}

fn validate_ledger_specialist_hashes(
    ledger: &ReviewLedger,
    full_scope_hash: &mut impl FnMut() -> Result<String, B3Error>,
) -> Result<(), B3Error> {
    let ledger_rev_sp = ledger
        .meta
        .get("reviewed_specialists")
        .map(String::as_str)
        .filter(|s| !s.is_empty() && *s != "none");
    let ledger_sp_rat = ledger
        .meta
        .get("specialist_rationale")
        .map(String::as_str)
        .filter(|s| !s.is_empty() && *s != "none");
    if ledger_rev_sp.is_some() || ledger_sp_rat.is_some() {
        let cur_sp_hash = full_scope_hash()?;
        if ledger_rev_sp.is_some() {
            let recorded_sp_hash = ledger
                .meta
                .get("specialist_tree_hash")
                .map(String::as_str)
                .unwrap_or("none");
            if cur_sp_hash != recorded_sp_hash {
                return Err(fail("LEDGER_STALE: specialist evidence invalidated", 2));
            }
        }
        if ledger_sp_rat.is_some() {
            let recorded_rat_hash = ledger
                .meta
                .get("specialist_rationale_tree_hash")
                .or_else(|| ledger.meta.get("specialist_tree_hash"))
                .map(String::as_str)
                .unwrap_or("none");
            if cur_sp_hash != recorded_rat_hash {
                return Err(fail("LEDGER_STALE: specialist rationale invalidated", 2));
            }
        }
    }
    Ok(())
}

fn validate_noise_specialists(
    live_scope: &crate::guard::scope::ScopeData,
    ledger: &ReviewLedger,
) -> Result<(), B3Error> {
    if live_scope.noise_files.is_empty() {
        return Ok(());
    }
    let noise_risk = eval_risk_for_subset(
        &live_scope.noise_files,
        Some(&live_scope.file_signals),
        Some(&live_scope.file_lines),
    );
    if noise_risk.recommended_specialists == "none" {
        return Ok(());
    }
    let ledger_rev_sp = ledger
        .meta
        .get("reviewed_specialists")
        .map(String::as_str)
        .filter(|s| !s.is_empty() && *s != "none");
    let ledger_sp_rat = ledger
        .meta
        .get("specialist_rationale")
        .map(String::as_str)
        .filter(|s| !s.is_empty() && *s != "none");
    let mut covered_sp: HashSet<String> = ledger
        .units
        .iter()
        .flat_map(|u| split_csv_list(&u.specialists))
        .collect();
    if let Some(lsp) = ledger_rev_sp {
        for sp in split_csv_list(lsp) {
            covered_sp.insert(sp);
        }
    }
    let mut all_rationales: Vec<&str> = ledger.units.iter().map(|u| u.rationale.as_str()).collect();
    if let Some(lsr) = ledger_sp_rat {
        all_rationales.push(lsr);
    }
    if noise_risk.risk_level == "CRITICAL" {
        let missing_crit: Vec<String> = split_csv_list(&noise_risk.recommended_specialists)
            .into_iter()
            .filter(|sp| !covered_sp.contains(sp))
            .collect();
        if !missing_crit.is_empty() {
            let missing_csv = missing_crit.join(",");
            if all_rationales.iter().any(|r| test_waiver_attempt(r)) {
                return Err(fail(
                    format!("LEDGER_BLOCKED: unverified CRITICAL specialist waiver rejected on noise files (missing {missing_csv}; self-declared waivers are disabled without trusted owner approval)"),
                    2,
                ));
            }
            return Err(fail(
                format!("LEDGER_INCOMPLETE: mandatory CRITICAL specialist ({missing_csv}) required on noise files (waivers disabled without trusted owner approval)"),
                2,
            ));
        }
    } else {
        // #14/M09: Bind skip rationale to the EXACT noise file(s) that triggered each
        // missing specialist so a skip rationale for `assets/theme.min.css` never waives
        // a specialist triggered by `src/api/bundle.min.js`.
        let mut missing_noise_sp: Vec<String> = Vec::new();
        for sp in split_csv_list(&noise_risk.recommended_specialists) {
            if covered_sp.contains(&sp) {
                continue;
            }
            let sp_low = sp.to_ascii_lowercase();
            let mut triggering_files: Vec<&String> = live_scope
                .noise_files
                .iter()
                .filter(|nf| {
                    let single = eval_risk_for_subset(
                        std::slice::from_ref(*nf),
                        Some(&live_scope.file_signals),
                        Some(&live_scope.file_lines),
                    );
                    split_csv_list(&single.recommended_specialists)
                        .iter()
                        .any(|s| s == &sp)
                })
                .collect();
            if triggering_files.is_empty() {
                triggering_files = live_scope.noise_files.iter().collect();
            }
            // #14/M09: Parse quoted spans (`...`, '...', "...") as atomic complete Git paths
            // (never substring-matching inside a quoted path) and discard unquoted matches
            // subsumed by a longer triggering file path, while keeping exact case-sensitive
            // matching and non-boundary filename chars like `@`.
            let norm_triggering: Vec<String> = triggering_files
                .iter()
                .map(|nf| nf.replace('\\', "/"))
                .collect();
            let all_waived = norm_triggering.iter().enumerate().all(|(idx, nf_norm)| {
                all_rationales.iter().any(|rat| {
                    if !has_explicit_skip_rationale(rat) {
                        return false;
                    }
                    let r_norm = rat.replace('\\', "/");
                    let r_low = r_norm.to_ascii_lowercase();
                    r_low.contains(&sp_low)
                        && rationale_waives_exact_path(&r_norm, nf_norm, idx, &norm_triggering)
                })
            });
            if !all_waived {
                missing_noise_sp.push(sp);
            }
        }
        if !missing_noise_sp.is_empty() {
            return Err(fail(
                format!(
                    "LEDGER_INCOMPLETE: missing noise-triggered specialist ({}) or valid skip rationale",
                    missing_noise_sp.join(",")
                ),
                2,
            ));
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn validate_bound_verify_receipt(
    root: &Path,
    receipt_path: &str,
    owner_label: &str,
    required_paths_csv: &str,
    ign_paths: &[String],
    receipt_target_sha: &str,
    allow_ancestor_receipt: bool,
    pre_wt: Option<(&TreeFingerprintMaps, &str)>,
    receipt_cache: &mut HashMap<String, (VerifyReceiptResult, bool)>,
) -> Result<(String, bool), B3Error> {
    let (vr, exact_commit_match) = receipt_cache
        .entry(receipt_path.to_string())
        .or_insert_with(|| {
            if allow_ancestor_receipt {
                test_verify_receipt_for_commit_or_ancestor(
                    root,
                    receipt_path,
                    ign_paths,
                    receipt_target_sha,
                )
            } else if let (true, Some((maps, lh))) = (receipt_target_sha.is_empty(), pre_wt) {
                let (res, _) = crate::guard::verify::test_verify_receipt_with_maps(
                    root,
                    receipt_path,
                    ign_paths,
                    "",
                    "",
                    "",
                    "",
                    false,
                    Some(maps),
                    Some(lh),
                );
                (res, false)
            } else {
                let res =
                    test_verify_receipt(root, receipt_path, ign_paths, "", "", receipt_target_sha);
                let exact = res.state.is_valid() && !receipt_target_sha.is_empty();
                (res, exact)
            }
        });
    match vr.state {
        crate::guard::verify::VerificationState::FreshPass
        | crate::guard::verify::VerificationState::ValidatedReuse => {}
        crate::guard::verify::VerificationState::Stale => {
            return Err(fail(
                format!(
                    "LEDGER_STALE: {owner_label} receipt invalid ({})",
                    vr.message
                ),
                2,
            ));
        }
        crate::guard::verify::VerificationState::Missing
        | crate::guard::verify::VerificationState::Unproven
        | crate::guard::verify::VerificationState::Failed
        | crate::guard::verify::VerificationState::Timeout
        | crate::guard::verify::VerificationState::InputMutated
        | crate::guard::verify::VerificationState::Corrupt => {
            return Err(fail(
                format!(
                    "LEDGER_INCOMPLETE: {owner_label} receipt invalid ({})",
                    vr.message
                ),
                2,
            ));
        }
    }
    if !required_paths_csv.trim().is_empty() {
        let Some(valid_paths) = valid_receipt_rel_list(required_paths_csv) else {
            return Err(fail(
                format!(
                    "LEDGER_INCOMPLETE: {owner_label} receipt invalid (VERIFY_CHECK_FAIL: invalid relevant_paths)"
                ),
                2,
            ));
        };
        if let Some(uncovered) = validate_receipt_covers_paths(&vr.relevant_paths_csv, &valid_paths)
        {
            return Err(fail(
                format!(
                    "LEDGER_INCOMPLETE: {owner_label} receipt invalid (VERIFY_SCOPE_MISMATCH: uncovered path ({}))",
                    uncovered.join(",")
                ),
                2,
            ));
        }
    }
    Ok((vr.relevant_paths_csv.clone(), *exact_commit_match))
}

#[allow(clippy::too_many_arguments)]
fn invoke_review_ledger_check_inner(
    root: &Path,
    ledger_full: &Path,
    ledger_rel: &str,
    ign_paths: &[String],
    cfg: &crate::config::B3Config,
    receipt_commit_sha: Option<&str>,
    pre_wt: Option<(&TreeFingerprintMaps, &str)>,
    pre_parsed: Option<ReviewLedger>,
) -> Result<LedgerCheckResult, B3Error> {
    if is_reconciliation_history_file(ledger_full) {
        return Err(fail(
            "LEDGER_FAIL: archived ledger is historical evidence, not an active review target",
            2,
        ));
    }
    let mut ledger = match pre_parsed {
        Some(l) => l,
        None => {
            if !ledger_full.is_file() {
                return Err(fail(format!("LEDGER_MISSING: {ledger_rel}"), 1));
            }
            parse_review_ledger(ledger_full)?
        }
    };
    let norm_size = normalize_size_class(&ledger.meta["size_class"]).ok_or_else(|| {
        fail(
            format!(
                "LEDGER_CORRUPT: invalid size_class '{}'",
                ledger.meta["size_class"]
            ),
            1,
        )
    })?;

    let target_ref_val = ledger.meta["target_ref"].clone();
    let target_commit_sha = if target_ref_val != "working_tree" {
        ledger.meta["target_sha"].clone()
    } else {
        String::new()
    };
    let (receipt_target_sha, allow_ancestor_receipt) = if !target_commit_sha.is_empty() {
        (target_commit_sha.as_str(), false)
    } else {
        let commit_sha = receipt_commit_sha.map(str::trim).unwrap_or("");
        (commit_sha, !commit_sha.is_empty())
    };

    let max_p: i64 = ledger.meta["max_passes"].parse().unwrap_or(0);
    let used_p: i64 = ledger.meta["passes_used"].parse().unwrap_or(0);
    if max_p <= 0 {
        return Err(fail(
            format!("LEDGER_INCOMPLETE: unbounded or invalid max_passes ({max_p})"),
            2,
        ));
    }
    if ledger.meta["budget_status"] == "EXHAUSTED" || used_p > max_p {
        return Err(fail(
            format!("LEDGER_INCOMPLETE: budget exhausted (passes={used_p}/{max_p})"),
            2,
        ));
    }
    let reviewed_cnt_chk = ledger
        .units
        .iter()
        .filter(|u| u.status == "REVIEWED")
        .count() as i64;
    let min_req_passes = reviewed_cnt_chk
        + i64::from(ledger.meta["cross_unit_status"] == "REVIEWED")
        + i64::from(ledger.meta.get("final_review_status").map(String::as_str) == Some("REVIEWED"));
    if used_p < min_req_passes {
        return Err(fail(
            format!(
                "LEDGER_INCOMPLETE: passes_used ({used_p}) below minimum reviewed passes ({min_req_passes})"
            ),
            2,
        ));
    }
    if matches!(norm_size, "L" | "XL") && ledger.units.len() > 4 {
        return Err(fail(
            format!(
                "LEDGER_INCOMPLETE: {norm_size} PR exceeds max 4 units ({})",
                ledger.units.len()
            ),
            2,
        ));
    }
    for u in &ledger.units {
        if is_oversized_unit_with(
            u.files_cnt,
            u.lines_cnt,
            cfg.review.max_loc_per_unit,
            cfg.review.max_files_per_unit,
        ) {
            return Err(fail(
                format!(
                    "LEDGER_INCOMPLETE: oversized unit {} ({}f, {}L)",
                    u.unit_id, u.files_cnt, u.lines_cnt
                ),
                2,
            ));
        }
    }

    if target_ref_val != "working_tree" {
        if let Some(exp_commit) = receipt_commit_sha.map(str::trim).filter(|s| !s.is_empty()) {
            if target_commit_sha != exp_commit {
                return Err(fail(
                    format!(
                        "LEDGER_STALE: ledger_head_mismatch: target_sha ({target_commit_sha}) does not match committed target ({exp_commit})"
                    ),
                    2,
                ));
            }
        }
        let sha = resolve_ledger_target_commit(root, &target_ref_val)?;
        if sha != target_commit_sha {
            return Err(fail(
                format!("LEDGER_STALE: target_ref '{target_ref_val}' moved ({target_commit_sha}->{sha})"),
                2,
            ));
        }
        if ledger.meta["head_sha"] != sha {
            return Err(fail(
                format!(
                    "LEDGER_STALE: head_sha moved ({}->{sha})",
                    ledger.meta["head_sha"]
                ),
                2,
            ));
        }
    } else {
        let Some(sha) = try_rev_parse_commit(root, "HEAD")? else {
            return Err(fail("LEDGER_STALE: HEAD cannot be resolved", 2));
        };
        if let Some(exp_commit) = receipt_commit_sha.map(str::trim).filter(|s| !s.is_empty()) {
            if sha != exp_commit {
                return Err(fail(
                    format!(
                        "LEDGER_STALE: ledger_head_mismatch: working_tree checkout HEAD ({sha}) does not match committed target ({exp_commit})"
                    ),
                    2,
                ));
            }
        }
        if sha != ledger.meta["head_sha"] {
            return Err(fail(
                format!(
                    "LEDGER_STALE: head_sha moved ({}->{sha})",
                    ledger.meta["head_sha"]
                ),
                2,
            ));
        }
    }

    // Always verify base_sha ancestry against effective head_sha across ALL target_ref
    // values (including working_tree) and ALL review.bugbot modes (including off).
    let eff_head_for_anc = if !target_commit_sha.is_empty() {
        target_commit_sha.clone()
    } else if let Some((_, h)) = pre_wt.filter(|(_, h)| is_hex40(h)) {
        h.to_string()
    } else {
        ledger.meta["head_sha"].clone()
    };
    if is_hex40(&ledger.meta["base_sha"]) && is_hex40(&eff_head_for_anc) {
        let eff_mb_chk =
            resolve_effective_merge_base(root, &ledger.meta["base_sha"], &eff_head_for_anc)?;
        if eff_mb_chk != ledger.meta["base_sha"] {
            return Err(fail(
                format!(
                    "LEDGER_STALE: effective merge-base ({eff_mb_chk}) does not match base_sha ({})",
                    ledger.meta["base_sha"]
                ),
                2,
            ));
        }
    }

    let live_scope = collect_scope_data(
        root,
        &ledger.meta["base_sha"],
        &target_commit_sha,
        ign_paths,
        "LEDGER_FAIL",
    )?;
    if live_scope.review_files.is_empty() && live_scope.noise_files.is_empty() {
        return Err(fail("LEDGER_INCOMPLETE: empty diff target", 2));
    }

    let live_size = get_tshirt_size_with_thresholds(
        live_scope.review_files.len(),
        live_scope.total_lines,
        &cfg.review.sizing,
    );
    if get_size_rank(live_size) > get_size_rank(norm_size) {
        return Err(fail(
            format!("LEDGER_STALE: size_class escalated ({norm_size}->{live_size})"),
            2,
        ));
    }

    let live_overall_risk = eval_scope_overall_risk(&live_scope);
    let recorded_risk_rank = risk_tier_rank(&ledger.meta["risk_level"]).ok_or_else(|| {
        fail(
            format!(
                "LEDGER_CORRUPT: invalid risk_level '{}'",
                ledger.meta["risk_level"].trim().to_ascii_uppercase()
            ),
            1,
        )
    })?;
    let live_overall_rank = risk_tier_rank(live_overall_risk.risk_level).unwrap_or(4);
    if live_overall_rank > recorded_risk_rank {
        return Err(fail(
            format!(
                "LEDGER_STALE: overall risk escalated ({}->{})",
                ledger.meta["risk_level"], live_overall_risk.risk_level
            ),
            2,
        ));
    }
    let tracked_paths = crate::guard::scope::tracked_review_and_risk_noise_paths(&live_scope);
    let live_contracts: Vec<String> = live_scope
        .review_files
        .iter()
        .filter(|f| test_contract_path(f))
        .cloned()
        .collect();
    let recorded_contracts: Vec<String> = ledger
        .meta
        .get("contract_files")
        .map(|s| {
            split_csv_list(s)
                .into_iter()
                .filter(|c| !c.is_empty() && c != "none")
                .collect()
        })
        .unwrap_or_default();
    let eff_size = effective_size_label(norm_size, live_size);
    let eff_risk = effective_risk_label(recorded_risk_rank, live_overall_rank);
    let eff_signals = merge_csv_unique(
        ledger
            .meta
            .get("risk_signals")
            .map(String::as_str)
            .unwrap_or(""),
        &live_overall_risk.risk_signals,
    );
    let eff_contracts = merge_path_lists(&recorded_contracts, &live_contracts);
    let eff_guidance = crate::guard::scope::derive_review_guidance(
        eff_size,
        eff_risk,
        &eff_signals,
        &live_scope.review_files,
        &eff_contracts,
        &live_scope.noise_files,
    );
    let rev_indep = ledger.meta["review_independence"].clone();

    let mut assigned_set = HashSet::new();
    for u in &ledger.units {
        for uf in split_canonical_path_csv(&u.files_csv) {
            if !assigned_set.insert(uf) {
                return Err(fail(
                    "LEDGER_INCOMPLETE: duplicate assigned review path; reconcile inventory",
                    2,
                ));
            }
        }
    }
    let uncovered = sort_ordinal(
        live_scope
            .review_files
            .iter()
            .filter(|f| !assigned_set.contains(f.as_str()))
            .cloned(),
        false,
    );
    if !uncovered.is_empty() {
        return Err(fail(
            format!(
                "LEDGER_INCOMPLETE: uncovered files ({})",
                uncovered.join(",")
            ),
            2,
        ));
    }

    if assigned_set
        .iter()
        .any(|f| !live_scope.review_files.contains(f))
    {
        return Err(fail(
            "LEDGER_STALE: removed or renamed assigned paths; reconcile inventory",
            2,
        ));
    }
    let unit_count = ledger.units.len();
    // Explicit cross_unit/final_review blockers always fail closed with LEDGER_BLOCKED
    // regardless of size, unit count, Bugbot mode, or 0-unit noise-only checks.
    if ledger.meta["cross_unit_status"] == "BLOCKED" {
        return Err(fail("LEDGER_BLOCKED: cross_unit blocked", 2));
    }
    if ledger.meta.get("final_review_status").map(String::as_str) == Some("BLOCKED") {
        return Err(fail("LEDGER_BLOCKED: final_review blocked", 2));
    }
    // High-risk NOISE_ONLY diffs have zero unit rows; they pass only with INDEPENDENT
    // review_independence, final_review_status=REVIEWED, and present behavioral_coverage.
    if unit_count == 0 && matches!(eff_risk, "HIGH" | "CRITICAL") {
        let noise_only_covered = live_scope.review_files.is_empty()
            && !tracked_paths.is_empty()
            && ledger.meta.get("final_review_status").map(String::as_str) == Some("REVIEWED")
            && ledger.meta.contains_key("behavioral_coverage");
        if !noise_only_covered {
            return Err(fail(
                format!("LEDGER_INCOMPLETE: high_risk_requires_review_units ({eff_risk})"),
                2,
            ));
        }
    }
    let mut verified_receipts = Vec::new();
    let mut receipt_cache: HashMap<String, (VerifyReceiptResult, bool)> = HashMap::new();
    let pre_maps = if target_commit_sha.is_empty() {
        pre_wt.map(|(m, _)| m)
    } else {
        None
    };
    let tree_snap = RepoTreeSnapshot::build(root, &target_commit_sha, ign_paths, pre_maps)?;
    let history_opt = inspect_reconciliation_history(root, ledger_full, &ledger, &[], false)?;
    if history_opt.is_some() {
        let reconcile_hash = tree_snap.bugbot_tree_hash(root, &tracked_paths, ign_paths)?;
        require_reconciled_candidate(
            root,
            &ledger,
            ign_paths,
            &ledger.meta["head_sha"],
            &reconcile_hash,
            cfg,
        )?;
    }
    let live_risk_noise = risk_bearing_noise_paths(&live_scope);
    let mut any_unit_high_or_crit = false;

    for u in &ledger.units {
        let uid = &u.unit_id;
        if u.status == "BLOCKED" {
            return Err(fail(format!("LEDGER_BLOCKED: unit {uid}"), 2));
        }
        if u.status == "STALE" {
            return Err(fail(format!("LEDGER_STALE: unit {uid}"), 2));
        }
        if u.status != "REVIEWED" {
            return Err(fail(
                format!("LEDGER_INCOMPLETE: unit {uid} status={}", u.status),
                2,
            ));
        }
        if contains_unresolved_finding_word(&u.findings) {
            return Err(fail(
                format!(
                    "LEDGER_INCOMPLETE: unresolved findings in {uid} ({})",
                    u.findings
                ),
                2,
            ));
        }

        let u_files = split_canonical_path_csv(&u.files_csv);
        let live_u_risk = eval_risk_for_subset(
            &u_files,
            Some(&live_scope.file_signals),
            Some(&live_scope.file_lines),
        );
        if matches!(live_u_risk.risk_level, "HIGH" | "CRITICAL") {
            any_unit_high_or_crit = true;
        }
        if live_u_risk.risk_level != u.risk {
            return Err(fail(
                format!(
                    "LEDGER_STALE: unit {uid} risk changed ({}->{})",
                    u.risk, live_u_risk.risk_level
                ),
                2,
            ));
        }
        if live_u_risk.recommended_specialists != "none" {
            let rec_sp = split_csv_list(&u.specialists);
            let missing_sp: Vec<String> = split_csv_list(&live_u_risk.recommended_specialists)
                .into_iter()
                .filter(|sp| !rec_sp.iter().any(|r| r == sp))
                .collect();
            if !missing_sp.is_empty() {
                let missing_csv = missing_sp.join(",");
                if live_u_risk.risk_level == "CRITICAL" {
                    if test_waiver_attempt(&u.rationale) {
                        return Err(fail(
                            format!("LEDGER_BLOCKED: unverified CRITICAL specialist waiver rejected on {uid} (missing {missing_csv}; self-declared waivers are disabled without trusted owner approval)"),
                            2,
                        ));
                    }
                    return Err(fail(
                        format!("LEDGER_INCOMPLETE: mandatory CRITICAL specialist ({missing_csv}) required on {uid} (waivers disabled without trusted owner approval)"),
                        2,
                    ));
                } else if !has_explicit_skip_rationale(&u.rationale) {
                    let msg = if live_u_risk.risk_level == "HIGH" {
                        format!("LEDGER_INCOMPLETE: missing specialist ({missing_csv}) or valid HIGH skip rationale on {uid}")
                    } else {
                        format!("LEDGER_INCOMPLETE: missing specialist ({missing_csv}) or rationale on {uid}")
                    };
                    return Err(fail(msg, 2));
                }
            }
        }

        let mut scope_paths = u_files.clone();
        scope_paths.extend(live_contracts.iter().cloned());
        scope_paths.extend(live_risk_noise.iter().cloned());
        let cur_u_hash = tree_snap.scope_paths_tree_hash(root, &scope_paths, ign_paths)?;
        if cur_u_hash != u.unit_tree_hash {
            return Err(fail(
                format!("LEDGER_STALE: unit {uid} invalidated (files or shared contracts changed)"),
                2,
            ));
        }

        let live_u_files = u_files.len();
        let live_u_lines: usize = u_files
            .iter()
            .filter_map(|f| live_scope.file_lines.get(f))
            .sum();
        if is_oversized_unit_with(
            live_u_files,
            live_u_lines,
            cfg.review.max_loc_per_unit,
            cfg.review.max_files_per_unit,
        ) {
            return Err(fail(
                format!(
                    "LEDGER_INCOMPLETE: oversized unit {uid} ({live_u_files}f, {live_u_lines}L)"
                ),
                2,
            ));
        }

        let has_code_file = u_files
            .iter()
            .any(|f| !(test_doc_or_asset_path(f) || test_test_path(f)));
        if u.verify_receipt == "none" {
            if has_code_file && matches!(u.risk.as_str(), "HIGH" | "CRITICAL") {
                return Err(fail(
                    format!(
                        "LEDGER_INCOMPLETE: missing verify_receipt for {} unit {uid}",
                        u.risk
                    ),
                    2,
                ));
            }
        } else {
            let (rel_csv, exact_commit_match) = validate_bound_verify_receipt(
                root,
                &u.verify_receipt,
                &format!("unit {uid}"),
                &u.files_csv,
                ign_paths,
                receipt_target_sha,
                allow_ancestor_receipt,
                pre_wt,
                &mut receipt_cache,
            )?;
            if !receipt_target_sha.is_empty() && exact_commit_match {
                verified_receipts.push(VerifiedReceiptRecord {
                    unit_id: uid.clone(),
                    receipt_path: u.verify_receipt.clone(),
                    target_commit_sha: receipt_target_sha.to_string(),
                    relevant_paths_csv: rel_csv,
                });
            }
        }
    }
    ledger.verified_receipts = verified_receipts;

    let mut ledger_receipt_covers_tracked = false;
    if let Some(l_rcpt) = ledger
        .meta
        .get("ledger_verify_receipt")
        .map(String::as_str)
        .filter(|s| !s.is_empty() && *s != "none")
    {
        let tracked_csv = tracked_paths.join(",");
        let (rel_csv, exact_commit_match) = validate_bound_verify_receipt(
            root,
            l_rcpt,
            "ledger",
            &tracked_csv,
            ign_paths,
            receipt_target_sha,
            allow_ancestor_receipt,
            pre_wt,
            &mut receipt_cache,
        )?;
        ledger_receipt_covers_tracked = !tracked_paths.is_empty();
        if !receipt_target_sha.is_empty() && exact_commit_match {
            ledger.verified_receipts.push(VerifiedReceiptRecord {
                unit_id: "LEDGER".to_string(),
                receipt_path: l_rcpt.to_string(),
                target_commit_sha: receipt_target_sha.to_string(),
                relevant_paths_csv: rel_csv,
            });
        }
    }

    let mut full_scope_hash = lazy_full_scope_hash(|| {
        tree_snap.scope_paths_tree_hash(root, cross_unit_scope_paths(&tracked_paths), ign_paths)
    });
    validate_ledger_specialist_hashes(&ledger, &mut full_scope_hash)?;
    // Enforce specialists contributed by noise files (files outside any unit)
    // consistently whether ordinary review units exist (`unit_count > 0`) or not (`unit_count == 0`).
    validate_noise_specialists(&live_scope, &ledger)?;

    let cu_status = ledger.meta["cross_unit_status"].clone();
    match cu_status.as_str() {
        "BLOCKED" => return Err(fail("LEDGER_BLOCKED: cross_unit blocked", 2)),
        "STALE" => return Err(fail("LEDGER_STALE: cross_unit stale", 2)),
        "PENDING" | "INCOMPLETE" => {
            return Err(fail(
                format!("LEDGER_INCOMPLETE: cross_unit_status={cu_status}"),
                2,
            ));
        }
        "REVIEWED" => {
            let cur_cu_hash = full_scope_hash()?;
            if cur_cu_hash != ledger.meta["cross_unit_tree_hash"] {
                return Err(fail("LEDGER_STALE: cross_unit invalidated", 2));
            }
        }
        "N_A" => {
            if requires_cross_unit(eff_size, unit_count) {
                return Err(fail("LEDGER_INCOMPLETE: cross_unit_status=N_A", 2));
            }
        }
        _ => {
            return Err(fail(
                format!("LEDGER_CORRUPT: invalid cross_unit_status '{cu_status}'"),
                1,
            ));
        }
    }

    // Recompute required behavioral dimensions from effective declared/recorded + live scope
    // so omitting ledger keys or down-scoping risk cannot bypass checks once recorded.
    if (matches!(eff_size, "L" | "XL" | "XXL")
        || matches!(eff_risk, "HIGH" | "CRITICAL")
        || eff_guidance.final_review_required)
        && eff_guidance.required_behavioral_dims != "none"
        && !ledger.meta.contains_key("behavioral_coverage")
    {
        return Err(fail(
            "LEDGER_INCOMPLETE: behavioral_coverage required on effective candidate",
            2,
        ));
    }
    if let Some(bc_raw) = ledger.meta.get("behavioral_coverage") {
        let has_unassigned_tracked_code = tracked_paths.iter().any(|p| {
            !assigned_set.contains(p.as_str()) && !(test_doc_or_asset_path(p) || test_test_path(p))
        });
        let all_code_units_have_receipt = ledger.units.iter().all(|u| {
            let u_files = split_canonical_path_csv(&u.files_csv);
            let has_code = u_files
                .iter()
                .any(|f| !(test_doc_or_asset_path(f) || test_test_path(f)));
            !has_code || u.verify_receipt != "none"
        });
        validate_behavioral_coverage_against_live(
            bc_raw,
            &eff_guidance.required_behavioral_dims,
            eff_risk,
            &tracked_paths,
            &ledger.verified_receipts,
            ledger_receipt_covers_tracked
                || (all_code_units_have_receipt
                    && !ledger.units.is_empty()
                    && !has_unassigned_tracked_code),
        )?;
    }

    if eff_guidance.final_review_required && !ledger.meta.contains_key("final_review_status") {
        return Err(fail(
            "LEDGER_INCOMPLETE: final_review required on effective candidate",
            2,
        ));
    }
    if let Some(fr_st) = ledger.meta.get("final_review_status") {
        match fr_st.as_str() {
            "BLOCKED" => return Err(fail("LEDGER_BLOCKED: final_review blocked", 2)),
            "STALE" => return Err(fail("LEDGER_STALE: final_review stale", 2)),
            "PENDING" | "INCOMPLETE" => {
                return Err(fail(
                    format!("LEDGER_INCOMPLETE: final_review_status={fr_st}"),
                    2,
                ));
            }
            "REVIEWED" => {
                let recorded_fr_hash = ledger
                    .meta
                    .get("final_review_tree_hash")
                    .map(String::as_str)
                    .unwrap_or("none");
                let cur_fr_hash = full_scope_hash()?;
                if cur_fr_hash != recorded_fr_hash {
                    return Err(fail("LEDGER_STALE: final_review invalidated", 2));
                }
            }
            "N_A" => {
                if eff_guidance.final_review_required {
                    return Err(fail(
                        format!(
                            "LEDGER_INCOMPLETE: final_review required ({}) cannot be N_A",
                            eff_guidance.final_review_triggers
                        ),
                        2,
                    ));
                }
            }
            _ => {
                return Err(fail(
                    format!("LEDGER_CORRUPT: invalid final_review_status '{fr_st}'"),
                    1,
                ));
            }
        }
    }

    if target_ref_val == "working_tree" {
        if let Some(exp_commit) = receipt_commit_sha.map(str::trim).filter(|s| !s.is_empty()) {
            let wt_maps = match &tree_snap {
                RepoTreeSnapshot::WorkingTree(m) => Some(m),
                RepoTreeSnapshot::WorkingTreeRef(m) => Some(*m),
                RepoTreeSnapshot::Commit(_) => None,
            };
            if wt_maps.is_some_and(|m| has_filtered_dirty_paths(m, ign_paths)) {
                return Err(fail(
                    format!(
                        "LEDGER_INCOMPLETE: working_tree evidence cannot certify committed target ({exp_commit}) while uncommitted or staged changes exist"
                    ),
                    2,
                ));
            }
            if cfg.review.bugbot != ReviewBugbotMode::Off
                && ledger.meta.get("bugbot_scope").map(String::as_str) == Some("uncommitted")
                && ledger.meta["base_sha"] != exp_commit
            {
                return Err(fail(
                    format!(
                        "LEDGER_INCOMPLETE: bugbot_scope=uncommitted cannot certify committed target ({exp_commit})"
                    ),
                    2,
                ));
            }
        }
    }

    assert_no_bugbot_mode_downgrade(&ledger, cfg.review.bugbot)?;

    let mut bugbot_tag = String::new();
    if cfg.review.bugbot != ReviewBugbotMode::Off {
        let bb_mode_str = cfg.review.bugbot.as_str();
        let bb_status = ledger
            .meta
            .get("bugbot_status")
            .map(String::as_str)
            .unwrap_or("not_run");
        let bb_hash = ledger
            .meta
            .get("bugbot_tree_hash")
            .map(String::as_str)
            .unwrap_or("none");
        let bb_scope = ledger
            .meta
            .get("bugbot_scope")
            .map(String::as_str)
            .unwrap_or_else(|| default_bugbot_scope(&target_ref_val));
        let bb_snapshot_id = ledger
            .meta
            .get("bugbot_snapshot_id")
            .map(String::as_str)
            .unwrap_or("none");
        let bb_dispatch_id = ledger
            .meta
            .get("bugbot_dispatch_id")
            .map(String::as_str)
            .unwrap_or("none");
        let bb_attempt_seq: u64 = ledger
            .meta
            .get("bugbot_attempt_seq")
            .or_else(|| ledger.meta.get("bugbot_dispatches"))
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let bb_epoch = ledger
            .meta
            .get("bugbot_epoch")
            .map(String::as_str)
            .unwrap_or("");
        let bb_base_sha = ledger
            .meta
            .get("bugbot_base_sha")
            .map(String::as_str)
            .unwrap_or("none");
        let bb_head_sha = ledger
            .meta
            .get("bugbot_head_sha")
            .map(String::as_str)
            .unwrap_or("none");
        let live_checkout_head = try_rev_parse_commit(root, "HEAD")?.unwrap_or_default();
        let live_head_for_bb = if !target_commit_sha.is_empty() {
            target_commit_sha.clone()
        } else if let Some((_, h)) = pre_wt.filter(|(_, h)| is_hex40(h)) {
            h.to_string()
        } else {
            live_checkout_head.clone()
        };
        let eff_mb =
            resolve_effective_merge_base(root, &ledger.meta["base_sha"], &live_head_for_bb)?;
        let cur_bb_hash = tree_snap.bugbot_tree_hash(root, &tracked_paths, ign_paths)?;
        let expected_live_snap_id = compute_bugbot_snapshot_id(
            root,
            &ledger.meta["base_sha"],
            &eff_mb,
            &target_ref_val,
            &live_head_for_bb,
            &cur_bb_hash,
            bb_scope,
            cfg.review.bugbot,
        );
        let id_stale = if bb_snapshot_id != "none" && !bb_snapshot_id.is_empty() {
            bb_snapshot_id != expected_live_snap_id
                || bb_dispatch_id
                    != compute_bugbot_attempt_id(&expected_live_snap_id, bb_attempt_seq, bb_epoch)
        } else {
            bb_dispatch_id != "none" && bb_dispatch_id != expected_live_snap_id
        };
        let checkout_mismatch = target_ref_val != "working_tree"
            && (live_checkout_head.is_empty() || live_checkout_head != target_commit_sha);
        let mb_mismatch = target_ref_val != "working_tree"
            && bb_scope == "full_committed"
            && eff_mb != ledger.meta["base_sha"];
        let dirty_masking = if bb_scope == "full_committed" && target_ref_val != "working_tree" {
            repo_has_uncommitted_masking_changes(root, ign_paths, pre_wt)?
        } else {
            false
        };
        let is_scope_invalid = (target_ref_val != "working_tree"
            && matches!(bb_scope, "full_working_tree" | "uncommitted"))
            || (target_ref_val == "working_tree" && bb_scope == "full_committed");
        let is_partial = bb_scope == "partial_unit"
            || (bb_scope == "uncommitted" && ledger.meta["base_sha"] != live_head_for_bb);
        let is_stale = bb_hash != cur_bb_hash
            || (bb_base_sha != "none" && bb_base_sha != ledger.meta["base_sha"])
            || (bb_head_sha != "none" && bb_head_sha != live_head_for_bb)
            || id_stale;

        if let Some(coord_dir) =
            find_bugbot_coord_dir_readonly(ledger_full, &expected_live_snap_id)?
        {
            if let Some(cst) = read_bugbot_coord_state(&coord_dir)? {
                let scope_matches =
                    bb_scope.is_empty() || bb_scope == "none" || cst.scope == bb_scope;
                if cst.snapshot_id == expected_live_snap_id
                    && scope_matches
                    && !cst.blockers.is_empty()
                {
                    return Err(fail(
                        format!(
                            "LEDGER_BLOCKED: unresolved confirmed findings remain on snapshot ({}): {}",
                            &expected_live_snap_id[..12],
                            cst.blockers.values().cloned().collect::<Vec<_>>().join("; ")
                        ),
                        2,
                    ));
                }
            }
        }

        if cfg.review.bugbot == ReviewBugbotMode::Required {
            if bb_status != "completed" {
                return Err(fail(
                    format!(
                        "LEDGER_INCOMPLETE: review.bugbot=required requires completed Bugbot execution (bugbot_status={bb_status})"
                    ),
                    2,
                ));
            }
            if checkout_mismatch {
                return Err(fail(
                    format!(
                        "LEDGER_INCOMPLETE: checkout HEAD ({live_checkout_head}) does not match target '{target_ref_val}' ({target_commit_sha})"
                    ),
                    2,
                ));
            }
            if mb_mismatch {
                return Err(fail(
                    format!(
                        "LEDGER_INCOMPLETE: effective merge-base ({eff_mb}) does not match base_sha ({})",
                        ledger.meta["base_sha"]
                    ),
                    2,
                ));
            }
            if is_scope_invalid {
                return Err(fail(
                    format!(
                        "LEDGER_INCOMPLETE: bugbot_scope={bb_scope} cannot certify target ({target_ref_val})"
                    ),
                    2,
                ));
            }
            if is_partial {
                return Err(fail(
                    format!(
                        "LEDGER_INCOMPLETE: partial Bugbot coverage ({bb_scope}) cannot certify whole-PR review.bugbot=required"
                    ),
                    2,
                ));
            }
            if dirty_masking {
                return Err(fail(
                    format!(
                        "LEDGER_INCOMPLETE: working tree has uncommitted changes masking committed target ({target_ref_val}) for bugbot_scope=full_committed"
                    ),
                    2,
                ));
            }
            if bb_dispatch_id == "none" {
                return Err(fail(
                    "LEDGER_INCOMPLETE: missing pre-dispatch bugbot_dispatch_id",
                    2,
                ));
            }
            if is_stale {
                return Err(fail(
                    "LEDGER_STALE: bugbot evidence invalidated by target, SHA, base, or policy change",
                    2,
                ));
            }
        }
        let mut tags = Vec::new();
        if bb_status == "completed" && is_stale {
            tags.push("stale");
        }
        if bb_status == "completed"
            && (is_partial || is_scope_invalid || dirty_masking || checkout_mismatch || mb_mismatch)
        {
            tags.push("partial");
        }
        let suffix = if tags.is_empty() {
            String::new()
        } else {
            format!(",{}", tags.join(","))
        };
        bugbot_tag = format!(" bugbot={bb_mode_str}({bb_status}{suffix})");
    }

    let requires_indep = matches!(eff_risk, "HIGH" | "CRITICAL")
        || any_unit_high_or_crit
        || eff_guidance.final_review_required
        || ledger.meta.get("final_review_status").map(String::as_str) == Some("REVIEWED");
    if !review_independence_satisfied(&ledger, requires_indep) {
        if rev_indep == "SINGLE_AGENT_LIMIT" {
            return Err(fail(
                "LEDGER_INCOMPLETE: single_agent_limit_blocks_high_risk",
                2,
            ));
        }
        if rev_indep == "UNKNOWN" {
            return Err(fail(
                "LEDGER_INCOMPLETE: review_independence_unknown_blocks_high_risk",
                2,
            ));
        }
        return Err(fail(
            "LEDGER_INCOMPLETE: final_review requires review_independence=INDEPENDENT when HIGH/CRITICAL or final_review_required=true",
            2,
        ));
    }

    let cap_val = ledger.meta["max_passes"].parse::<i64>().unwrap_or(0);
    let spent_val = ledger.meta["passes_used"].parse::<i64>().unwrap_or(0);
    let check_default_cap =
        get_default_max_passes_with(norm_size, unit_count, cfg.review.max_iterations as i64);
    let check_ceiling = check_default_cap.saturating_mul(2);
    let check_mand_used = history_opt
        .as_ref()
        .map_or(0, |h| h.mandatory_transition_count);
    let diag = compute_capacity_diagnostics(
        &ledger,
        cap_val,
        spent_val,
        0,
        0,
        check_ceiling,
        check_mand_used,
        ledger.units.len(),
        0,
        false,
        false,
        None,
    );
    let message = format!(
        "LEDGER_GATE_PASS: size={norm_size} risk={} units={unit_count}/{unit_count} cross_unit={cu_status} review_independence={rev_indep}{bugbot_tag} {}",
        ledger.meta["risk_level"],
        diag.format_compact(true)
    );
    Ok(LedgerCheckResult { message, ledger })
}

fn message_mentions_unit_id(message: &str, unit_id: &str) -> bool {
    !unit_id.is_empty()
        && message
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .any(|t| t == unit_id)
}

/// Strictly validates a review ledger in read-only mode via `invoke_review_ledger_check`
/// without mutating or writing any state.
pub(crate) fn inspect_review_ledger_readonly(
    repo_root: &Path,
    ledger_path: &str,
    ign_paths: &[String],
    pre_wt: Option<(&TreeFingerprintMaps, &str)>,
) -> LedgerInspection {
    let empty_with = |state: ReviewState, detail: String| LedgerInspection {
        state,
        independence: ReviewIndependence::Unknown,
        base_sha: String::new(),
        head_sha: String::new(),
        review_independence: String::new(),
        cross_unit_status: String::new(),
        unit_count: 0,
        blocking_units: Vec::new(),
        detail,
    };

    let Some((ledger_full, ledger_rel)) =
        resolve_artifact_path(repo_root, ledger_path, ArtifactPurpose::ReviewLedger)
    else {
        return empty_with(
            ReviewState::Corrupt,
            "LEDGER_FAIL: invalid --ledger-path".to_string(),
        );
    };

    if !ledger_full.is_file() {
        return empty_with(
            ReviewState::Missing {
                has_ledger_file: true,
            },
            format!("LEDGER_MISSING: {ledger_rel}"),
        );
    }

    let parsed = match parse_review_ledger(&ledger_full) {
        Ok(l) => l,
        Err(e) => {
            let state = if e.message.starts_with("LEDGER_MISSING:") {
                ReviewState::Missing {
                    has_ledger_file: true,
                }
            } else {
                ReviewState::Corrupt
            };
            return empty_with(state, e.message);
        }
    };

    let base_sha = parsed.meta.get("base_sha").cloned().unwrap_or_default();
    let head_sha = parsed.meta.get("head_sha").cloned().unwrap_or_default();
    let review_independence = parsed
        .meta
        .get("review_independence")
        .cloned()
        .unwrap_or_default();
    let independence = ReviewIndependence::parse(&review_independence);
    let cross_unit_status = parsed
        .meta
        .get("cross_unit_status")
        .cloned()
        .unwrap_or_default();
    let unit_count = parsed.units.len();
    let unit_flags: Vec<(String, bool)> = parsed
        .units
        .iter()
        .map(|u| {
            (
                u.unit_id.clone(),
                u.status != "REVIEWED" || contains_unresolved_finding_word(&u.findings),
            )
        })
        .collect();

    let resolved = resolve_config(Some(repo_root), None, &[]);
    if let Some(err) = resolved.key_validation_error("review.bugbot") {
        return LedgerInspection {
            base_sha,
            head_sha,
            ..empty_with(
                ReviewState::Blocked,
                format!("LEDGER_BLOCKED: CONFIG_INVALID: {err}"),
            )
        };
    }
    let cfg = resolved.config;
    match invoke_review_ledger_check_inner(
        repo_root,
        &ledger_full,
        &ledger_rel,
        ign_paths,
        &cfg,
        None,
        pre_wt,
        Some(parsed),
    ) {
        Ok(chk) => {
            let state = ReviewState::Ready { independence };
            LedgerInspection {
                state,
                independence,
                base_sha,
                head_sha,
                review_independence,
                cross_unit_status,
                unit_count,
                blocking_units: Vec::new(),
                detail: chk.message,
            }
        }
        Err(e) => {
            let state = ReviewState::from_ledger_error_msg(&e.message);
            let mut blocking_units: Vec<String> = unit_flags
                .into_iter()
                .filter(|(uid, has_issue)| *has_issue || message_mentions_unit_id(&e.message, uid))
                .map(|(uid, _)| uid)
                .collect();
            blocking_units.dedup();
            LedgerInspection {
                state,
                independence,
                base_sha,
                head_sha,
                review_independence,
                cross_unit_status,
                unit_count,
                blocking_units,
                detail: e.message,
            }
        }
    }
}

/// Validates a passing review ledger against effective declared + live run requirements
/// (`size_class`, `risk_level`, `ReviewGuidance`, and unfiltered committed scope) used by `run-check`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn check_ledger_effective_run_gates(
    repo_root: &Path,
    ledger_path: &Path,
    ign_paths: &[String],
    eff_size: &str,
    eff_risk: &str,
    eff_guidance: &crate::guard::scope::ReviewGuidance,
    tracked_paths: &[String],
    committed_scope: Option<&crate::guard::scope::ScopeData>,
    run_verified_code_receipt_ok: bool,
    pre_wt: Option<(&TreeFingerprintMaps, &str)>,
) -> Result<(), B3Error> {
    let ledger = parse_review_ledger(ledger_path)?;
    let target_ref_val = ledger
        .meta
        .get("target_ref")
        .map(String::as_str)
        .unwrap_or("working_tree");
    let target_commit_sha = if target_ref_val != "working_tree" {
        ledger.meta.get("target_sha").cloned().unwrap_or_default()
    } else {
        String::new()
    };
    let rev_indep = ledger
        .meta
        .get("review_independence")
        .map(String::as_str)
        .unwrap_or("UNKNOWN");
    let high_or_crit = matches!(eff_risk, "HIGH" | "CRITICAL");
    let broad_size = matches!(eff_size, "L" | "XL" | "XXL");

    if (high_or_crit || eff_guidance.final_review_required) && rev_indep != "INDEPENDENT" {
        return Err(fail(
            format!(
                "LEDGER_INCOMPLETE: review_independence={rev_indep} blocks effective risk={eff_risk} final_review_required={}",
                eff_guidance.final_review_required
            ),
            2,
        ));
    }

    // R4-02: Never let dirty-path exclusions drop committed tracked paths from effective
    // hash or specialist checks; keep only ignore patterns that do not overlap `tracked_paths`.
    let tracked_hits_ignore =
        !ign_paths.is_empty() && tracked_paths.iter().any(|p| test_path_match(p, ign_paths));
    let eff_ign: Vec<String> = if tracked_hits_ignore {
        ign_paths
            .iter()
            .filter(|ig| {
                !tracked_paths
                    .iter()
                    .any(|p| test_path_match(p, std::slice::from_ref(*ig)))
            })
            .cloned()
            .collect()
    } else {
        ign_paths.to_vec()
    };

    // Validate explicit ledger_verify_receipt over full `tracked_paths` before full check
    // (preserving `VERIFY_SCOPE_MISMATCH` diagnostics on narrow receipts and validating against
    // `&eff_ign` without stale filtered `pre_wt` maps when committed paths overlap `ign_paths`).
    let mut verified_receipts = Vec::new();
    let mut receipt_cache: HashMap<String, (VerifyReceiptResult, bool)> = HashMap::new();
    let mut ledger_receipt_covers_tracked = false;
    if let Some(l_rcpt) = ledger
        .meta
        .get("ledger_verify_receipt")
        .map(String::as_str)
        .filter(|s| !s.is_empty() && *s != "none")
    {
        let receipt_target_sha = if !target_commit_sha.is_empty() {
            target_commit_sha.as_str()
        } else {
            ""
        };
        let tracked_csv = tracked_paths.join(",");
        let rcpt_pre_wt = if tracked_hits_ignore { None } else { pre_wt };
        let (rel_csv, exact_commit_match) = validate_bound_verify_receipt(
            repo_root,
            l_rcpt,
            "ledger",
            &tracked_csv,
            &eff_ign,
            receipt_target_sha,
            false,
            rcpt_pre_wt,
            &mut receipt_cache,
        )?;
        ledger_receipt_covers_tracked = !tracked_paths.is_empty();
        if !receipt_target_sha.is_empty() && exact_commit_match {
            verified_receipts.push(VerifiedReceiptRecord {
                unit_id: "LEDGER".to_string(),
                receipt_path: l_rcpt.to_string(),
                target_commit_sha: receipt_target_sha.to_string(),
                relevant_paths_csv: rel_csv,
            });
        }
    }

    // ARCH-02 / SEC-02: When dirty-path exclusions overlapped any committed tracked path,
    // delegate full ledger validation (unit coverage, unit risk/specialists/receipts/hashes,
    // noise specialists, Bugbot hash, cross_unit/final_review hashes) to the canonical
    // `invoke_review_ledger_check_inner` under `&eff_ign` with unfiltered working-tree maps.
    if tracked_hits_ignore || committed_scope.is_some() {
        let resolved_cfg = resolve_config(Some(repo_root), None, &[]);
        if let Some(err) = resolved_cfg.key_validation_error("review.bugbot") {
            return Err(fail(format!("LEDGER_BLOCKED: CONFIG_INVALID: {err}"), 2));
        }
        let ledger_rel = ledger_path.to_string_lossy().replace('\\', "/");
        invoke_review_ledger_check_inner(
            repo_root,
            ledger_path,
            &ledger_rel,
            &eff_ign,
            &resolved_cfg.config,
            None,
            if tracked_hits_ignore { None } else { pre_wt },
            Some(ledger.clone()),
        )?;
    }

    let cu_st = ledger
        .meta
        .get("cross_unit_status")
        .map(String::as_str)
        .unwrap_or("PENDING");
    let need_tree = (broad_size && ledger.units.len() > 1)
        || cu_st == "REVIEWED"
        || eff_guidance.final_review_required;
    let tree_snap = if need_tree {
        let pre_maps = if target_commit_sha.is_empty() && !tracked_hits_ignore {
            pre_wt.map(|(m, _)| m)
        } else {
            None
        };
        Some(RepoTreeSnapshot::build(
            repo_root,
            &target_commit_sha,
            &eff_ign,
            pre_maps,
        )?)
    } else {
        None
    };

    let mut full_scope_hash = lazy_full_scope_hash(|| {
        tree_snap
            .as_ref()
            .expect("tree_snap built for required review")
            .scope_paths_tree_hash(repo_root, tracked_paths, &eff_ign)
    });
    match cu_st {
        "BLOCKED" => return Err(fail("LEDGER_BLOCKED: cross_unit blocked", 2)),
        "STALE" => return Err(fail("LEDGER_STALE: cross_unit stale", 2)),
        "REVIEWED" => {
            let recorded_cu_hash = ledger
                .meta
                .get("cross_unit_tree_hash")
                .map(String::as_str)
                .unwrap_or("none");
            let cur_cu_hash = full_scope_hash()?;
            if cur_cu_hash != recorded_cu_hash {
                return Err(fail("LEDGER_STALE: cross_unit invalidated", 2));
            }
        }
        "N_A" => {
            if broad_size && ledger.units.len() > 1 {
                return Err(fail(
                    format!("LEDGER_INCOMPLETE: effective size={eff_size} requires cross_unit_status=REVIEWED (got N_A)"),
                    2,
                ));
            }
        }
        _ => {
            let msg = if broad_size && ledger.units.len() > 1 {
                format!("LEDGER_INCOMPLETE: effective size={eff_size} requires cross_unit_status=REVIEWED (got {cu_st})")
            } else {
                format!("LEDGER_INCOMPLETE: cross_unit_status={cu_st}")
            };
            return Err(fail(msg, 2));
        }
    }

    if eff_guidance.final_review_required {
        let Some(fr_st) = ledger.meta.get("final_review_status").map(String::as_str) else {
            return Err(fail(
                format!(
                    "LEDGER_INCOMPLETE: missing required final_review_status ({})",
                    eff_guidance.final_review_triggers
                ),
                2,
            ));
        };
        match fr_st {
            "BLOCKED" => return Err(fail("LEDGER_BLOCKED: final_review blocked", 2)),
            "STALE" => return Err(fail("LEDGER_STALE: final_review stale", 2)),
            "REVIEWED" => {
                let recorded_fr_hash = ledger
                    .meta
                    .get("final_review_tree_hash")
                    .map(String::as_str)
                    .unwrap_or("none");
                let cur_fr_hash = full_scope_hash()?;
                if cur_fr_hash != recorded_fr_hash {
                    return Err(fail("LEDGER_STALE: final_review invalidated", 2));
                }
            }
            "N_A" => {
                return Err(fail(
                    format!(
                        "LEDGER_INCOMPLETE: final_review required ({}) cannot be N_A",
                        eff_guidance.final_review_triggers
                    ),
                    2,
                ));
            }
            _ => {
                return Err(fail(
                    format!("LEDGER_INCOMPLETE: final_review_status={fr_st}"),
                    2,
                ));
            }
        }
    }

    if (high_or_crit || eff_guidance.final_review_required || broad_size)
        && eff_guidance.required_behavioral_dims != "none"
    {
        let Some(bc_raw) = ledger.meta.get("behavioral_coverage").map(String::as_str) else {
            return Err(fail(
                format!(
                    "LEDGER_INCOMPLETE: missing required behavioral_coverage ({})",
                    eff_guidance.required_behavioral_dims
                ),
                2,
            ));
        };
        let assigned_set: HashSet<String> = ledger
            .units
            .iter()
            .flat_map(|u| split_canonical_path_csv(&u.files_csv))
            .collect();
        let has_unassigned_tracked_code = tracked_paths.iter().any(|p| {
            !assigned_set.contains(p.as_str()) && !(test_doc_or_asset_path(p) || test_test_path(p))
        });
        let all_code_units_have_receipt = ledger.units.iter().all(|u| {
            let u_files = split_canonical_path_csv(&u.files_csv);
            let has_code = u_files
                .iter()
                .any(|f| !(test_doc_or_asset_path(f) || test_test_path(f)));
            !has_code || u.verify_receipt != "none"
        });
        validate_behavioral_coverage_against_live(
            bc_raw,
            &eff_guidance.required_behavioral_dims,
            eff_risk,
            tracked_paths,
            &verified_receipts,
            run_verified_code_receipt_ok
                || ledger_receipt_covers_tracked
                || (all_code_units_have_receipt
                    && !ledger.units.is_empty()
                    && !has_unassigned_tracked_code),
        )?;
    }

    Ok(())
}

fn is_reconciliation_history_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|name| {
            let Some(stem) = name
                .strip_prefix("ledger-history-")
                .and_then(|s| s.strip_suffix(".md"))
            else {
                return false;
            };
            stem.split_once('-').is_some_and(|(prefix, digest)| {
                prefix.len() == 16
                    && prefix.bytes().all(|b| b.is_ascii_hexdigit())
                    && is_hex64(digest)
            })
        })
}

fn ledger_history_prefix(path: &Path) -> String {
    let key = normalize_key_case(&canonical_display_path(path));
    format!(
        "ledger-history-{}-",
        &sha256_bytes_hex(key.as_bytes())[..16]
    )
}

fn validate_reconciliation_history(
    root: &Path,
    full_path: &Path,
    ledger: &ReviewLedger,
    raw: &[u8],
    allow_interrupted: bool,
) -> Result<bool, B3Error> {
    inspect_reconciliation_history(root, full_path, ledger, raw, allow_interrupted)
        .map(|oldest| oldest.is_some())
}

/// Legacy transition limit retained strictly for validating historical `mandatory_v1` archive edges.
const LEGACY_MAX_MANDATORY_V1_TRANSITIONS: usize = 2;

/// Number of consecutive prior mandatory adaptations carrying the exact same unresolved finding set
/// before rejecting another adaptation as `NO_PROGRESS_STAGNATION` (allows a genuinely revised
/// second attempt while preventing infinite loops on an unchanging blocking defect).
const MAX_CONSECUTIVE_SAME_UNRESOLVED_ADAPTATIONS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MandatoryCapacityPlan {
    mandatory_floor: i64,
    raw_reserve: i64,
    applied_reserve: i64,
    proposed_cap: i64,
    remediation_ceiling: i64,
}

/// Pure integer-safe C11 capacity formula for `mandatory_v2`:
/// - `mandatory_floor = spent + mandatory_remaining`
/// - `reserve = ceil(mandatory_remaining * 0.25) = (mandatory_remaining + 3) / 4` (only when `deficit > 0`)
/// - `proposed_cap = min(remediation_ceiling, mandatory_floor + reserve)`
///
/// Returns `Ok(Ok(plan))` when eligible, `Ok(Err(reason))` when sufficient or ceiling exceeded.
fn compute_mandatory_v2_capacity(
    cap: i64,
    spent: i64,
    mandatory_remaining: i64,
    remediation_ceiling: i64,
) -> Result<Result<MandatoryCapacityPlan, &'static str>, B3Error> {
    if spent > cap {
        return Ok(Err("EXHAUSTED"));
    }
    let remaining = cap
        .checked_sub(spent)
        .ok_or_else(|| fail("LEDGER_FAIL: mandatory capacity underflow", 1))?;
    let deficit = mandatory_remaining
        .checked_sub(remaining)
        .ok_or_else(|| fail("LEDGER_FAIL: mandatory deficit overflow", 1))?
        .max(0);
    if deficit == 0 || mandatory_remaining <= 0 {
        return Ok(Err("SUFFICIENT_CURRENT_CAPACITY"));
    }
    let mandatory_floor = spent
        .checked_add(mandatory_remaining)
        .ok_or_else(|| fail("LEDGER_FAIL: mandatory capacity overflow", 1))?;
    if mandatory_floor <= cap {
        return Ok(Err("SUFFICIENT_CURRENT_CAPACITY"));
    }
    if mandatory_floor > remediation_ceiling {
        return Ok(Err("MANDATORY_CEILING_EXCEEDED"));
    }
    let raw_reserve = mandatory_remaining
        .checked_add(3)
        .map(|n| n / 4)
        .ok_or_else(|| fail("LEDGER_FAIL: mandatory reserve overflow", 1))?;
    let unclipped = mandatory_floor
        .checked_add(raw_reserve)
        .ok_or_else(|| fail("LEDGER_FAIL: mandatory capacity overflow", 1))?;
    let proposed_cap = unclipped.min(remediation_ceiling);
    let applied_reserve = (proposed_cap - mandatory_floor).max(0);
    Ok(Ok(MandatoryCapacityPlan {
        mandatory_floor,
        raw_reserve,
        applied_reserve,
        proposed_cap,
        remediation_ceiling,
    }))
}

#[derive(Debug, Clone)]
struct CapacityDiagnostics {
    capacity: i64,
    spent: i64,
    remaining: i64,
    reviewed_applicable: usize,
    invalidated_count: usize,
    mandatory_remaining: i64,
    mandatory_floor: i64,
    planning_reserve: i64,
    remediation_ceiling: i64,
    mandatory_transitions_used: usize,
    remaining_after_mandatory: i64,
    deficit: i64,
    capacity_origin: &'static str,
    headroom_status: &'static str,
    progress_reason: &'static str,
    available_action: &'static str,
}

impl CapacityDiagnostics {
    fn format_compact(&self, include_base_counters: bool) -> String {
        if include_base_counters {
            format!(
                "capacity={} spent={} remaining={} reviewed_applicable={} invalidated_count={} mandatory_remaining={} mandatory_floor={} planning_reserve={} remediation_ceiling={} mandatory_transitions_used={} remaining_after_mandatory={} deficit={} capacity_origin={} headroom_status={} progress_reason={} available_action={}",
                self.capacity,
                self.spent,
                self.remaining,
                self.reviewed_applicable,
                self.invalidated_count,
                self.mandatory_remaining,
                self.mandatory_floor,
                self.planning_reserve,
                self.remediation_ceiling,
                self.mandatory_transitions_used,
                self.remaining_after_mandatory,
                self.deficit,
                self.capacity_origin,
                self.headroom_status,
                self.progress_reason,
                self.available_action
            )
        } else {
            format!(
                "reviewed_applicable={} invalidated_count={} mandatory_remaining={} mandatory_floor={} planning_reserve={} remediation_ceiling={} remaining_after_mandatory={} capacity_origin={} headroom_status={} progress_reason={} available_action={}",
                self.reviewed_applicable,
                self.invalidated_count,
                self.mandatory_remaining,
                self.mandatory_floor,
                self.planning_reserve,
                self.remediation_ceiling,
                self.remaining_after_mandatory,
                self.capacity_origin,
                self.headroom_status,
                self.progress_reason,
                self.available_action
            )
        }
    }
}

fn is_no_progress_reason(reason: &str) -> bool {
    matches!(
        reason,
        "CANDIDATE_OSCILLATION"
            | "DUPLICATE_MANDATORY_CANDIDATE"
            | "NO_PROGRESS_FORMATTING_ONLY"
            | "NO_PROGRESS_STAGNATION"
            | "NO_PROGRESS_UNRESOLVED_FINDING"
            | "EXPLICIT_PASS_INFLATION"
            | "NO_MATERIAL_SCOPE_GROWTH"
    )
}

#[allow(clippy::too_many_arguments)]
fn compute_capacity_diagnostics(
    ledger: &ReviewLedger,
    capacity: i64,
    spent: i64,
    mandatory_remaining: i64,
    planning_reserve: i64,
    remediation_ceiling: i64,
    mandatory_transitions_used: usize,
    reviewed_applicable: usize,
    invalidated_count: usize,
    shared_bugbot_unknown: bool,
    proposal_eligible: bool,
    ineligible_reason: Option<&'static str>,
) -> CapacityDiagnostics {
    let remaining = (capacity - spent).max(0);
    let mandatory_floor = spent.saturating_add(mandatory_remaining);
    let remaining_after_mandatory = remaining - mandatory_remaining;
    let deficit = (mandatory_remaining - remaining).max(0);
    let exhausted = ledger.meta.get("budget_status").map(String::as_str) == Some("EXHAUSTED")
        || spent > capacity;
    let capacity_origin = match ledger.meta.get("adaptive_origin").map(String::as_str) {
        None => "unknown",
        Some("explicit") => "explicit",
        Some("default") if ledger.meta.contains_key("adaptive_cap_restricted") => "restricted",
        Some("default") => "default",
        Some(_) => "unknown",
    };
    let headroom_status = if shared_bugbot_unknown {
        "UNKNOWN_SHARED_BUDGET"
    } else if exhausted {
        "EXHAUSTED"
    } else if deficit > 0 {
        "DEFICIT"
    } else if remaining_after_mandatory == 0 && mandatory_remaining > 0 {
        "ZERO_HEADROOM"
    } else {
        "SUFFICIENT"
    };
    let progress_reason = if shared_bugbot_unknown {
        "UNKNOWN_SHARED_BUDGET"
    } else if exhausted {
        "EXHAUSTED"
    } else if deficit == 0 {
        "SUFFICIENT_CURRENT_CAPACITY"
    } else if proposal_eligible {
        "ELIGIBLE"
    } else {
        ineligible_reason.unwrap_or("INELIGIBLE")
    };
    let available_action = if shared_bugbot_unknown {
        "RESOLVE_SHARED_BUDGET"
    } else if exhausted {
        "ESCALATE_EXHAUSTED"
    } else if deficit == 0 {
        "NONE_REQUIRED"
    } else if capacity_origin == "explicit" || capacity_origin == "restricted" {
        "ESCALATE_EXPLICIT_CAP"
    } else if capacity_origin == "unknown" {
        "ESCALATE_UNKNOWN_ORIGIN"
    } else if proposal_eligible {
        "RUN_CAPACITY_PROPOSAL"
    } else if matches!(
        ineligible_reason,
        Some("MANDATORY_CEILING_EXCEEDED" | "MANDATORY_TRANSITION_LIMIT_REACHED")
    ) {
        "ESCALATE_CEILING_REACHED"
    } else if ineligible_reason.is_some_and(is_no_progress_reason) {
        "ESCALATE_NO_PROGRESS"
    } else {
        "ESCALATE_INELIGIBLE"
    };
    CapacityDiagnostics {
        capacity,
        spent,
        remaining,
        reviewed_applicable,
        invalidated_count,
        mandatory_remaining,
        mandatory_floor,
        planning_reserve,
        remediation_ceiling,
        mandatory_transitions_used,
        remaining_after_mandatory,
        deficit,
        capacity_origin,
        headroom_status,
        progress_reason,
        available_action,
    }
}

/// Deterministic set of canonical unresolved finding identities across all units in a ledger.
fn unresolved_finding_keys(ledger: &ReviewLedger) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for u in &ledger.units {
        let raw = u.findings.trim();
        if raw.is_empty() || raw.eq_ignore_ascii_case("none") {
            continue;
        }
        let (_, parts) = split_finding_entries(raw);
        for part in parts {
            if let Some((id, rest)) = extract_structured_finding_key(part) {
                let (st, desc) = split_finding_status_and_desc(rest);
                if entry_status_is_unresolved(st, part) {
                    keys.insert(format!(
                        "{}|{}|{}",
                        u.unit_id,
                        id,
                        normalize_finding_desc(desc)
                    ));
                }
            } else if contains_unresolved_finding_word(part) {
                keys.insert(format!(
                    "{}|RAW|{}",
                    u.unit_id,
                    normalize_finding_desc(part)
                ));
            }
        }
    }
    keys
}

struct ReconciliationHistory {
    oldest_digest: String,
    oldest: ReviewLedger,
    accepted_scope: Option<(String, ReviewLedger)>,
    accepted: Option<(String, ReviewLedger)>,
    cap_restricted: bool,
    pending_archive: bool,
    cross_was_applicable: bool,
    final_was_applicable: bool,
    mandatory_transition_count: usize,
    mandatory_candidate_hashes: HashSet<String>,
    prior_reconciled_candidates: HashSet<String>,
    prior_reconciled_trees: HashSet<String>,
    last_reconcile_edge: Option<(ReviewLedger, ReviewLedger)>,
    last_mandatory_unresolved_keys: BTreeSet<String>,
    consecutive_same_unresolved_mandatory_cycles: usize,
}

/// Return the oldest digest-validated predecessor and historical explicit obligations.
fn inspect_reconciliation_history(
    root: &Path,
    full_path: &Path,
    ledger: &ReviewLedger,
    raw: &[u8],
    allow_interrupted: bool,
) -> Result<Option<ReconciliationHistory>, B3Error> {
    let marker = ledger.meta.get("reconciled_from_sha256");
    let has_identity = ledger.meta.contains_key("reconcile_repo_identity");
    let has_fingerprint = ledger.meta.contains_key("reconcile_candidate_hash");
    let has_policy = ledger.meta.contains_key("reconcile_policy_sha256");
    if marker.is_some() != has_identity
        || marker.is_some() != has_fingerprint
        || marker.is_some() != has_policy
        || (marker.is_none() && ledger.meta.contains_key("reconcile_reserved_units"))
    {
        return Err(fail(
            "LEDGER_CORRUPT: incomplete reconciliation identity",
            1,
        ));
    }
    let prefix = ledger_history_prefix(full_path);
    let parent = full_path
        .parent()
        .ok_or_else(|| fail("LEDGER_FAIL: missing ledger parent", 1))?;
    let mut histories = Vec::new();
    for entry in std::fs::read_dir(parent).map_err(|e| {
        fail(
            format!("LEDGER_FAIL: inspect reconciliation history: {e}"),
            1,
        )
    })? {
        let entry = entry.map_err(|e| {
            fail(
                format!("LEDGER_FAIL: inspect reconciliation history: {e}"),
                1,
            )
        })?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if let Some(digest) = name
            .strip_prefix(&prefix)
            .and_then(|n| n.strip_suffix(".md"))
        {
            if !is_hex64(digest) {
                return Err(fail(
                    "LEDGER_CORRUPT: invalid reconciliation history name",
                    1,
                ));
            }
            histories.push(digest.to_string());
        }
    }
    let digest = if let Some(digest) = marker {
        if !is_hex64(digest)
            || !is_hex64(&ledger.meta["reconcile_repo_identity"])
            || !is_hex40(&ledger.meta["reconcile_candidate_hash"])
            || !is_hex64(&ledger.meta["reconcile_policy_sha256"])
            || !histories.iter().any(|h| h == digest)
        {
            return Err(fail(
                "LEDGER_CORRUPT: missing or invalid reconciliation predecessor",
                1,
            ));
        }
        digest.clone()
    } else if histories.is_empty() {
        return Ok(None);
    } else if allow_interrupted && histories.len() == 1 && histories[0] == sha256_bytes_hex(raw) {
        // The immutable predecessor is written before the active ledger. A retry
        // is permitted only when the still-active bytes are exactly its source.
        histories.remove(0)
    } else {
        return Err(fail(
            "LEDGER_STALE: missing reconciliation identity; resume reconciliation",
            2,
        ));
    };
    // Verify every predecessor and the monotonic accounting chain. The archive
    // contains exact prior bytes, including previous archive links.
    let mut descendant = ledger.clone();
    let mut oldest_digest = digest.clone();
    let mut cross_was_applicable = false;
    let mut final_was_applicable = false;
    let mut next = Some(digest);
    let mut seen = HashSet::new();
    let mut edges = Vec::new();
    while let Some(d) = next {
        oldest_digest = d.clone();
        if !is_hex64(&d) || !seen.insert(d.clone()) {
            return Err(fail(
                "LEDGER_CORRUPT: invalid reconciliation history chain",
                1,
            ));
        }
        let predecessor = parent.join(format!("{prefix}{d}.md"));
        let m = std::fs::symlink_metadata(&predecessor).map_err(|e| {
            fail(
                format!("LEDGER_FAIL: inspect reconciliation predecessor: {e}"),
                1,
            )
        })?;
        if !m.is_file() || is_reparse_or_symlink_meta(&m) || m.len() > 2 * 1024 * 1024 {
            return Err(fail("LEDGER_CORRUPT: unsafe reconciliation predecessor", 1));
        }
        let bytes = std::fs::read(&predecessor).map_err(|e| {
            fail(
                format!("LEDGER_FAIL: read reconciliation predecessor: {e}"),
                1,
            )
        })?;
        if sha256_bytes_hex(&bytes) != d {
            return Err(fail(
                "LEDGER_CORRUPT: reconciliation predecessor digest changed",
                1,
            ));
        }
        let prev = parse_review_ledger_text(
            std::str::from_utf8(&bytes)
                .map_err(|_| fail("LEDGER_CORRUPT: invalid historical ledger encoding", 1))?,
        )?;
        let cap = descendant.meta["max_passes"].parse::<i64>().unwrap_or(0);
        let used = descendant.meta["passes_used"].parse::<i64>().unwrap_or(0);
        let prev_cap = prev.meta["max_passes"].parse::<i64>().unwrap_or(0);
        let prev_used = prev.meta["passes_used"].parse::<i64>().unwrap_or(0);
        let log_preserved = prev.pass_entries.len() <= descendant.pass_entries.len()
            && prev
                .pass_entries
                .iter()
                .zip(&descendant.pass_entries)
                .all(|(a, b)| {
                    a.seq == b.seq && a.scope == b.scope && a.kind == b.kind && a.delta == b.delta
                });
        let exact_new_charges = descendant
            .pass_entries
            .iter()
            .skip(prev.pass_entries.len())
            .try_fold(prev_used, |seq, entry| {
                seq.checked_add(entry.delta).filter(|n| *n == entry.seq)
            })
            == Some(used);
        let receipts_preserved = prev
            .units
            .iter()
            .filter(|u| u.verify_receipt != "none")
            .all(|u| {
                let paths = split_canonical_path_csv(&u.files_csv);
                descendant.units.iter().all(|new| {
                    new.verify_receipt != "none"
                        || !split_canonical_path_csv(&new.files_csv)
                            .iter()
                            .any(|p| paths.contains(p))
                })
            })
            && (!prev
                .meta
                .get("ledger_verify_receipt")
                .is_some_and(|r| r != "none")
                || descendant
                    .meta
                    .get("ledger_verify_receipt")
                    .is_some_and(|r| r != "none"));
        if (cap > prev_cap) != descendant.meta.contains_key("adaptive_transition")
            || used < prev_used
            || !log_preserved
            || !exact_new_charges
            || !receipts_preserved
            || [
                "adaptive_origin",
                "adaptive_policy_sha256",
                "adaptive_policy_values",
                "adaptive_origin_head",
                "adaptive_origin_snapshot",
                "adaptive_origin_inventory_sha256",
                "adaptive_origin_repo_identity",
                "adaptive_origin_base",
                "adaptive_origin_target",
            ]
            .iter()
            .any(|key| descendant.meta.get(*key) != prev.meta.get(*key))
            || prev
                .meta
                .get("reconcile_repo_identity")
                .is_some_and(|id| descendant.meta.get("reconcile_repo_identity") != Some(id))
            || (prev.meta.contains_key("adaptive_cap_restricted")
                && !descendant.meta.contains_key("adaptive_cap_restricted"))
            || descendant.meta["base_sha"] != prev.meta["base_sha"]
            || descendant.meta["target_ref"] != prev.meta["target_ref"]
            || (prev.meta["budget_status"] == "EXHAUSTED"
                && descendant.meta["budget_status"] != "EXHAUSTED")
            || (prev.meta["review_independence"] == "SINGLE_AGENT_LIMIT"
                && descendant.meta["review_independence"] != "SINGLE_AGENT_LIMIT")
        {
            return Err(fail(
                "LEDGER_CORRUPT: reconciliation reset prior budget, lineage, or pass log",
                1,
            ));
        }
        cross_was_applicable |= prev.meta["cross_unit_status"] != "N_A";
        final_was_applicable |= prev
            .meta
            .get("final_review_status")
            .is_some_and(|status| status != "N_A");
        edges.push((d.clone(), prev.clone(), descendant));
        next = prev.meta.get("reconciled_from_sha256").cloned();
        descendant = prev;
    }
    let extra: Vec<&String> = histories.iter().filter(|d| !seen.contains(*d)).collect();
    if !extra.is_empty()
        && !(allow_interrupted && extra.len() == 1 && *extra[0] == sha256_bytes_hex(raw))
    {
        return Err(fail(
            "LEDGER_STALE: interrupted or divergent reconciliation history; resume reconciliation",
            2,
        ));
    }
    if edges.iter().any(|(_, prev, next)| {
        prev.meta["max_passes"].parse::<i64>().unwrap_or(0)
            < next.meta["max_passes"].parse::<i64>().unwrap_or(0)
    }) {
        validate_adaptive_origin(root, &descendant)?;
    }
    let mut accepted_scope: Option<(String, ReviewLedger)> = None;
    let mut accepted: Option<(String, ReviewLedger)> = None;
    let mut restricted = descendant.meta.contains_key("adaptive_cap_restricted")
        || descendant.meta.get("adaptive_origin").map(String::as_str) != Some("default");
    let mut earlier_cross = false;
    let mut earlier_final = false;
    let mut mandatory_transition_count = 0usize;
    let mut mandatory_candidate_hashes: HashSet<String> = HashSet::new();
    let mut prior_reconciled_candidates: HashSet<String> = HashSet::new();
    let mut prior_reconciled_trees: HashSet<String> = HashSet::new();
    let mut last_reconcile_edge: Option<(ReviewLedger, ReviewLedger)> = None;
    let mut last_mandatory_unresolved_keys: BTreeSet<String> = BTreeSet::new();
    let mut consecutive_same_unresolved_mandatory_cycles = 0usize;
    let mut expected_running_cap = descendant.meta["max_passes"].parse::<i64>().unwrap_or(0);
    for (digest, prev, next) in edges.iter().rev() {
        earlier_cross |= prev.meta["cross_unit_status"] != "N_A";
        earlier_final |= prev
            .meta
            .get("final_review_status")
            .is_some_and(|s| s != "N_A");
        let previous_cap = prev.meta["max_passes"].parse::<i64>().unwrap_or(0);
        let next_cap = next.meta["max_passes"].parse::<i64>().unwrap_or(0);
        let prev_used = prev.meta["passes_used"].parse::<i64>().unwrap_or(0);
        let next_used = next.meta["passes_used"].parse::<i64>().unwrap_or(0);
        let candidate_moved = prev.meta.get("reconcile_candidate_hash")
            != next.meta.get("reconcile_candidate_hash")
            || prev.meta["head_sha"] != next.meta["head_sha"]
            || prev.meta["snapshot_sha"] != next.meta["snapshot_sha"]
            || !prev.meta.contains_key("reconcile_candidate_hash");
        if next_cap <= previous_cap
            && !next.meta.contains_key("adaptive_transition")
            && next.meta.contains_key("reconcile_candidate_hash")
            && candidate_moved
        {
            let prev_ch = tracked_candidate_hash_for_historical_ledger(root, prev)?;
            prior_reconciled_candidates.insert(prev_ch);
            if is_hex40(&prev.meta["snapshot_sha"]) {
                let prev_tree = assert_valid_git_rev(
                    root,
                    &prev.meta["snapshot_sha"],
                    "tree",
                    "LEDGER_FAIL",
                    "historical snapshot tree",
                )?;
                prior_reconciled_trees.insert(prev_tree);
            }
            if !last_mandatory_unresolved_keys.is_empty()
                && unresolved_finding_keys(prev) != last_mandatory_unresolved_keys
            {
                consecutive_same_unresolved_mandatory_cycles = 0;
                last_mandatory_unresolved_keys.clear();
            }
        }
        if next_cap > previous_cap {
            if restricted || previous_cap != expected_running_cap {
                return Err(fail(
                    "LEDGER_CORRUPT: adaptive transition exceeds explicit capacity restriction",
                    1,
                ));
            }
            let transition_kind = next
                .meta
                .get("adaptive_transition")
                .map(String::as_str)
                .unwrap_or("");
            if transition_kind == "mandatory_v1" {
                validate_mandatory_adaptive_transition(
                    root,
                    prev,
                    next,
                    digest,
                    earlier_cross,
                    earlier_final,
                    mandatory_transition_count,
                    &mandatory_candidate_hashes,
                    last_reconcile_edge.as_ref(),
                )?;
                let cur_unresolved = last_reconcile_edge
                    .as_ref()
                    .map(|(pre_r, _)| unresolved_finding_keys(pre_r))
                    .unwrap_or_else(|| unresolved_finding_keys(prev));
                if !cur_unresolved.is_empty() && cur_unresolved == last_mandatory_unresolved_keys {
                    consecutive_same_unresolved_mandatory_cycles += 1;
                } else {
                    consecutive_same_unresolved_mandatory_cycles =
                        usize::from(!cur_unresolved.is_empty());
                    last_mandatory_unresolved_keys = cur_unresolved;
                }
                mandatory_transition_count += 1;
                if let Some(ch) = prev.meta.get("reconcile_candidate_hash") {
                    mandatory_candidate_hashes.insert(ch.clone());
                }
                accepted = Some((digest.clone(), next.clone()));
                expected_running_cap = next_cap;
            } else if transition_kind == "mandatory_v2" {
                validate_mandatory_v2_adaptive_transition(
                    root,
                    prev,
                    next,
                    digest,
                    earlier_cross,
                    earlier_final,
                    &mandatory_candidate_hashes,
                    &prior_reconciled_candidates,
                    &prior_reconciled_trees,
                    last_reconcile_edge.as_ref(),
                    &last_mandatory_unresolved_keys,
                    consecutive_same_unresolved_mandatory_cycles,
                )?;
                let cur_unresolved = last_reconcile_edge
                    .as_ref()
                    .map(|(pre_r, _)| unresolved_finding_keys(pre_r))
                    .unwrap_or_else(|| unresolved_finding_keys(prev));
                if !cur_unresolved.is_empty() && cur_unresolved == last_mandatory_unresolved_keys {
                    consecutive_same_unresolved_mandatory_cycles += 1;
                } else {
                    consecutive_same_unresolved_mandatory_cycles =
                        usize::from(!cur_unresolved.is_empty());
                    last_mandatory_unresolved_keys = cur_unresolved;
                }
                mandatory_transition_count += 1;
                if let Some(ch) = prev.meta.get("reconcile_candidate_hash") {
                    mandatory_candidate_hashes.insert(ch.clone());
                }
                accepted = Some((digest.clone(), next.clone()));
                expected_running_cap = next_cap;
            } else {
                let anchor = accepted_scope
                    .as_ref()
                    .map(|(_, l)| l)
                    .unwrap_or(&descendant);
                validate_adaptive_transition(
                    root,
                    prev,
                    next,
                    anchor,
                    digest,
                    earlier_cross,
                    earlier_final,
                    restricted,
                )?;
                if !last_mandatory_unresolved_keys.is_empty()
                    && unresolved_finding_keys(prev) != last_mandatory_unresolved_keys
                {
                    consecutive_same_unresolved_mandatory_cycles = 0;
                    last_mandatory_unresolved_keys.clear();
                }
                accepted_scope = Some((digest.clone(), next.clone()));
                accepted = Some((digest.clone(), next.clone()));
                expected_running_cap = next_cap;
            }
        } else if next_cap == previous_cap
            && next_used == prev_used
            && !next.meta.contains_key("adaptive_transition")
            && next.meta.contains_key("reconcile_candidate_hash")
            && candidate_moved
        {
            last_reconcile_edge = Some((prev.clone(), next.clone()));
        }
        if next_cap < previous_cap {
            restricted = true;
            expected_running_cap = next_cap;
        }
        restricted |= next.meta.contains_key("adaptive_cap_restricted");
    }
    Ok(Some(ReconciliationHistory {
        oldest_digest,
        oldest: descendant,
        accepted_scope,
        accepted,
        cap_restricted: restricted,
        pending_archive: !extra.is_empty(),
        cross_was_applicable,
        final_was_applicable,
        mandatory_transition_count,
        mandatory_candidate_hashes,
        prior_reconciled_candidates,
        prior_reconciled_trees,
        last_reconcile_edge,
        last_mandatory_unresolved_keys,
        consecutive_same_unresolved_mandatory_cycles,
    }))
}

/// Validate the existing lineage candidate without stamping any new evidence.
fn require_reconciled_candidate(
    root: &Path,
    ledger: &ReviewLedger,
    ignored: &[String],
    head: &str,
    candidate_hash: &str,
    cfg: &crate::config::B3Config,
) -> Result<(), B3Error> {
    let identity = sha256_bytes_hex(normalize_key_case(&canonical_display_path(root)).as_bytes());
    if !ignored.is_empty()
        || ledger.meta["reconcile_repo_identity"] != identity
        || ledger.meta["head_sha"] != head
        || ledger.meta["reconcile_candidate_hash"] != candidate_hash
        || ledger.meta["reconcile_policy_sha256"] != sha256_bytes_hex(format!("{cfg:?}").as_bytes())
    {
        return Err(fail(
            "LEDGER_STALE: reconciled candidate changed; repeat --action reconcile",
            2,
        ));
    }
    Ok(())
}

/// Local lower bound; specialist work bundled into a terminal review is not an extra charge.
fn minimum_local_review_charges(
    pending_units: usize,
    cross_pending: bool,
    final_pending: bool,
) -> i64 {
    pending_units as i64 + i64::from(cross_pending) + i64::from(final_pending)
}

fn minimum_pending_review_charges(ledger: &ReviewLedger) -> i64 {
    minimum_local_review_charges(
        ledger
            .units
            .iter()
            .filter(|u| u.status != "REVIEWED")
            .count(),
        !matches!(
            ledger.meta["cross_unit_status"].as_str(),
            "N_A" | "REVIEWED"
        ),
        ledger
            .meta
            .get("final_review_status")
            .is_some_and(|s| !matches!(s.as_str(), "N_A" | "REVIEWED")),
    )
}

fn proposal_inventory(
    root: &Path,
    ledger: &ReviewLedger,
    commit: &str,
    cfg: &crate::config::B3Config,
) -> Result<crate::guard::inventory::InventoryResult, B3Error> {
    let concurrency = ledger.meta["max_concurrency"]
        .parse::<i32>()
        .ok()
        .filter(|n| *n > 0)
        .ok_or_else(|| fail("LEDGER_CORRUPT: invalid max_concurrency", 1))?;
    let inventory = crate::guard::inventory::build_inventory_with_cfg(
        root,
        &ledger.meta["base_sha"],
        commit,
        &[],
        concurrency,
        cfg,
        "LEDGER_FAIL",
    )?;
    let mut actual: Vec<_> = inventory
        .units
        .iter()
        .map(|u| sort_ordinal(u.files.clone(), false))
        .collect();
    let mut recorded: Vec<_> = ledger
        .units
        .iter()
        .map(|u| sort_ordinal(split_canonical_path_csv(&u.files_csv), false))
        .collect();
    actual.sort();
    recorded.sort();
    if inventory.is_empty
        || inventory.partition_error.is_some()
        || actual != recorded
        || ledger.meta["size_class"] != inventory.size_class
    {
        return Err(fail(
            "LEDGER_STALE: proposal inventory does not match recorded candidate",
            2,
        ));
    }
    Ok(inventory)
}

fn proposal_default_cap(
    inventory: &crate::guard::inventory::InventoryResult,
    cfg: &crate::config::B3Config,
) -> Result<i64, B3Error> {
    // The shared default formula multiplies by five for XXL. Explicitly bound
    // that arithmetic before using it, even when inventory limits change.
    let units = i64::try_from(inventory.units.len().max(1))
        .map_err(|_| fail("LEDGER_FAIL: inventory capacity overflow", 1))?;
    units
        .checked_mul(5)
        .and_then(|n| n.checked_add(1))
        .ok_or_else(|| fail("LEDGER_FAIL: inventory capacity overflow", 1))?;
    Ok(get_default_max_passes_with(
        inventory.size_class,
        inventory.units.len(),
        cfg.review.max_iterations as i64,
    ))
}

/// Only inputs consumed by the native inventory/default formula belong to the
/// adaptive policy. Historical validation reconstructs these frozen values;
/// unrelated settings may change without invalidating a past capacity edge.
fn adaptive_policy_values(cfg: &crate::config::B3Config) -> String {
    let r = &cfg.review;
    let s = &r.sizing;
    [
        r.max_iterations as usize,
        r.max_loc_per_unit,
        r.max_files_per_unit,
        s.xs_max_loc,
        s.xs_max_files,
        s.s_max_loc,
        s.s_max_files,
        s.m_max_loc,
        s.m_max_files,
        s.l_max_loc,
        s.l_max_files,
        s.xl_max_loc,
        s.xl_max_files,
    ]
    .iter()
    .map(usize::to_string)
    .chain(std::iter::once(r.bugbot.as_str().to_string()))
    .collect::<Vec<_>>()
    .join(",")
}

fn adaptive_policy_hash(values: &str) -> String {
    // Formula/transition semantics version is part of the policy contract.
    // Changing those semantics requires a new version, not reinterpretation.
    // Normalize source line endings for host-independent classification identity.
    let scope_hash = sha256_bytes_hex(include_str!("scope.rs").replace("\r\n", "\n").as_bytes());
    let inventory_hash = sha256_bytes_hex(
        include_str!("inventory.rs")
            .replace("\r\n", "\n")
            .as_bytes(),
    );
    sha256_bytes_hex(
        format!("b3-adaptive-budget-v1\n{scope_hash}\n{inventory_hash}\n{values}").as_bytes(),
    )
}

fn adaptive_policy_sha256(cfg: &crate::config::B3Config) -> String {
    adaptive_policy_hash(&adaptive_policy_values(cfg))
}

fn historical_adaptive_policy(ledger: &ReviewLedger) -> Result<crate::config::B3Config, B3Error> {
    let values = ledger
        .meta
        .get("adaptive_policy_values")
        .ok_or_else(|| fail("LEDGER_CORRUPT: missing historical adaptive policy", 1))?;
    if ledger.meta.get("adaptive_policy_sha256") != Some(&adaptive_policy_hash(values)) {
        return Err(fail(
            "LEDGER_STALE: historical adaptive classification policy cannot be reproduced",
            2,
        ));
    }
    let mut fields = values.split(',').collect::<Vec<_>>();
    if fields.pop() != Some("off") || fields.len() != 13 {
        return Err(fail(
            "LEDGER_CORRUPT: invalid historical adaptive policy",
            1,
        ));
    }
    let nums = fields
        .iter()
        .map(|field| field.parse::<usize>())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| {
            fail(
                "LEDGER_CORRUPT: invalid historical adaptive policy number",
                1,
            )
        })?;
    if !(1..=20).contains(&nums[0])
        || !(100..=50_000).contains(&nums[1])
        || !(5..=1000).contains(&nums[2])
    {
        return Err(fail("LEDGER_CORRUPT: historical adaptive policy bounds", 1));
    }
    let mut cfg = crate::config::B3Config::default();
    cfg.review.max_iterations = nums[0] as u32;
    cfg.review.max_loc_per_unit = nums[1];
    cfg.review.max_files_per_unit = nums[2];
    cfg.review.bugbot = ReviewBugbotMode::Off;
    cfg.review.sizing = crate::config::ReviewSizingConfig {
        xs_max_loc: nums[3],
        xs_max_files: nums[4],
        s_max_loc: nums[5],
        s_max_files: nums[6],
        m_max_loc: nums[7],
        m_max_files: nums[8],
        l_max_loc: nums[9],
        l_max_files: nums[10],
        xl_max_loc: nums[11],
        xl_max_files: nums[12],
    };
    if !cfg.review.sizing.violations().is_empty() || adaptive_policy_values(&cfg) != *values {
        return Err(fail(
            "LEDGER_CORRUPT: invalid historical adaptive sizing policy",
            1,
        ));
    }
    Ok(cfg)
}

fn adaptive_minimum(
    ledger: &ReviewLedger,
    inventory: &crate::guard::inventory::InventoryResult,
    historical_cross: bool,
    historical_final: bool,
) -> Result<i64, B3Error> {
    let live_rank = risk_tier_rank(inventory.risk_level)
        .ok_or_else(|| fail("LEDGER_CORRUPT: invalid inventory risk level", 1))?;
    let recorded_rank = risk_tier_rank(&ledger.meta["risk_level"])
        .ok_or_else(|| fail("LEDGER_CORRUPT: invalid ledger risk level", 1))?;
    let signals = merge_csv_unique(&ledger.meta["risk_signals"], &inventory.risk_signals);
    let contracts = merge_path_lists(
        &split_csv_list(&ledger.meta["contract_files"])
            .into_iter()
            .filter(|path| path != "none")
            .collect::<Vec<_>>(),
        &inventory.contract_files,
    );
    let guidance = crate::guard::scope::derive_review_guidance(
        inventory.size_class,
        effective_risk_label(recorded_rank, live_rank),
        &signals,
        &inventory.review_files,
        &contracts,
        &inventory.noise_files,
    );
    let cross_required =
        requires_cross_unit(inventory.size_class, inventory.units.len()) || historical_cross;
    let final_required = guidance.final_review_required || historical_final;
    Ok(minimum_pending_review_charges(ledger)
        + i64::from(cross_required && ledger.meta["cross_unit_status"] == "N_A")
        + i64::from(
            final_required
                && !ledger
                    .meta
                    .get("final_review_status")
                    .is_some_and(|status| status != "N_A"),
        ))
}

fn validate_adaptive_accounting(ledger: &ReviewLedger) -> Result<(), B3Error> {
    let spent = ledger.meta["passes_used"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid passes_used", 1))?;
    let logged = ledger.pass_entries.iter().try_fold(0i64, |seq, entry| {
        seq.checked_add(entry.delta).filter(|sum| *sum == entry.seq)
    });
    if logged != Some(spent) {
        return Err(fail(
            "LEDGER_CORRUPT: adaptive requires complete chronological pass log",
            1,
        ));
    }
    let recorded_minimum = ledger
        .units
        .iter()
        .filter(|u| u.status == "REVIEWED")
        .count() as i64
        + i64::from(ledger.meta["cross_unit_status"] == "REVIEWED")
        + i64::from(
            ledger
                .meta
                .get("final_review_status")
                .is_some_and(|s| s == "REVIEWED"),
        );
    if spent < recorded_minimum {
        return Err(fail(
            "LEDGER_CORRUPT: proposal has undercharged recorded reviews",
            1,
        ));
    }
    Ok(())
}

fn validate_adaptive_source_identity(root: &Path, ledger: &ReviewLedger) -> Result<(), B3Error> {
    let identity = sha256_bytes_hex(normalize_key_case(&canonical_display_path(root)).as_bytes());
    if ledger.meta.get("reconcile_repo_identity") != Some(&identity)
        || !ledger
            .meta
            .get("reconciled_from_sha256")
            .is_some_and(|v| is_hex64(v))
        || !ledger
            .meta
            .get("reconcile_candidate_hash")
            .is_some_and(|v| is_hex40(v))
        || !ledger
            .meta
            .get("reconcile_policy_sha256")
            .is_some_and(|v| is_hex64(v))
        || (ledger.meta["target_ref"] != "working_tree"
            && ledger.meta["target_sha"] != ledger.meta["head_sha"])
    {
        return Err(fail(
            "LEDGER_CORRUPT: incompatible adaptive source identity",
            1,
        ));
    }
    validate_adaptive_accounting(ledger)
}
fn adaptive_inventory_sha256(inventory: &crate::guard::inventory::InventoryResult) -> String {
    let paths = sort_ordinal(inventory.review_files.clone(), false);
    let mut rows = inventory
        .units
        .iter()
        .map(|u| {
            (
                sort_ordinal(u.files.clone(), false),
                u.files_cnt,
                u.lines_cnt,
            )
        })
        .collect::<Vec<_>>();
    rows.sort();
    sha256_bytes_hex(
        format!(
            "b3-adaptive-inventory-v1\n{}\n{}\n{}\n{paths:?}\n{rows:?}",
            inventory.size_class, inventory.files_count, inventory.lines_count
        )
        .as_bytes(),
    )
}

/// The oldest available archive must still identify the original native
/// baseline, not a quietly smaller inventory selected before first reconcile.
fn validate_adaptive_origin(root: &Path, oldest: &ReviewLedger) -> Result<(), B3Error> {
    if oldest.meta.get("adaptive_origin").map(String::as_str) != Some("default") {
        return Ok(());
    }
    validate_adaptive_accounting(oldest)?;
    let cfg = historical_adaptive_policy(oldest)?;
    let origin_head = &oldest.meta["adaptive_origin_head"];
    let origin_snapshot = &oldest.meta["adaptive_origin_snapshot"];
    let origin_tree = assert_valid_git_rev(
        root,
        origin_head,
        "tree",
        "LEDGER_FAIL",
        "adaptive original HEAD",
    )?;
    let compatible = oldest.meta["adaptive_origin_repo_identity"]
        == sha256_bytes_hex(normalize_key_case(&canonical_display_path(root)).as_bytes())
        && oldest.meta["adaptive_origin_base"] == oldest.meta["base_sha"]
        && oldest.meta["adaptive_origin_target"] == oldest.meta["target_ref"]
        && resolve_effective_merge_base(root, origin_head, &oldest.meta["head_sha"])?
            == *origin_head
        && origin_tree
            == assert_valid_git_rev(
                root,
                origin_snapshot,
                "tree",
                "LEDGER_FAIL",
                "adaptive original snapshot",
            )?
        && origin_tree
            == assert_valid_git_rev(
                root,
                &oldest.meta["head_sha"],
                "tree",
                "LEDGER_FAIL",
                "adaptive first archive HEAD",
            )?
        && origin_tree
            == assert_valid_git_rev(
                root,
                &oldest.meta["snapshot_sha"],
                "tree",
                "LEDGER_FAIL",
                "adaptive first archive snapshot",
            )?;
    if !compatible {
        return Err(fail(
            "LEDGER_INCOMPLETE: adaptive original inventory baseline is incompatible",
            2,
        ));
    }
    let inventory = proposal_inventory(root, oldest, origin_head, &cfg)?;
    if oldest.meta["adaptive_origin_inventory_sha256"] != adaptive_inventory_sha256(&inventory)
        || oldest.meta["max_passes"].parse::<i64>().ok()
            != Some(proposal_default_cap(&inventory, &cfg)?)
    {
        return Err(fail(
            "LEDGER_INCOMPLETE: adaptive original inventory/default not proven",
            2,
        ));
    }
    Ok(())
}
fn adaptive_origin_cap(
    root: &Path,
    ledger: &ReviewLedger,
    anchor: &ReviewLedger,
    cfg: &crate::config::B3Config,
) -> Result<
    (
        crate::guard::inventory::InventoryResult,
        crate::guard::inventory::InventoryResult,
    ),
    B3Error,
> {
    let head = &ledger.meta["head_sha"];
    let old_head = &anchor.meta["head_sha"];
    let base = &ledger.meta["base_sha"];
    if base != &anchor.meta["base_sha"]
        || ledger.meta["target_ref"] != anchor.meta["target_ref"]
        || resolve_effective_merge_base(root, base, head)? != *base
        || resolve_effective_merge_base(root, old_head, head)? != *old_head
        || assert_valid_git_rev(root, head, "tree", "LEDGER_FAIL", "adaptive HEAD")?
            != assert_valid_git_rev(
                root,
                &ledger.meta["snapshot_sha"],
                "tree",
                "LEDGER_FAIL",
                "adaptive snapshot",
            )?
        || assert_valid_git_rev(
            root,
            old_head,
            "tree",
            "LEDGER_FAIL",
            "adaptive baseline HEAD",
        )? != assert_valid_git_rev(
            root,
            &anchor.meta["snapshot_sha"],
            "tree",
            "LEDGER_FAIL",
            "adaptive baseline snapshot",
        )?
    {
        return Err(fail(
            "LEDGER_STALE: incompatible adaptive baseline snapshot or ancestry",
            2,
        ));
    }
    Ok((
        proposal_inventory(root, ledger, head, cfg)?,
        proposal_inventory(root, anchor, old_head, cfg)?,
    ))
}

/// Native inventory cannot prove semantic intent. Require at least one
/// actual prior review path to evolve in the cumulative commit delta, and
/// refuse disconnected path additions as the sole evidence of scope growth.
fn adaptive_prior_scope_changed(
    root: &Path,
    current: &ReviewLedger,
    anchor: &ReviewLedger,
    anchor_inventory: &crate::guard::inventory::InventoryResult,
) -> Result<bool, B3Error> {
    let delta = collect_scope_data(
        root,
        &anchor.meta["head_sha"],
        &current.meta["head_sha"],
        &[],
        "LEDGER_FAIL",
    )?;
    Ok(delta
        .review_files
        .iter()
        .any(|path| anchor_inventory.review_files.contains(path)))
}
fn adaptive_eligibility(
    ledger: &ReviewLedger,
    current: &crate::guard::inventory::InventoryResult,
    anchor: &crate::guard::inventory::InventoryResult,
    cfg: &crate::config::B3Config,
    restricted: bool,
    minimum: i64,
    prior_scope_changed: bool,
) -> Result<Option<&'static str>, B3Error> {
    let cap = ledger.meta["max_passes"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid capacity", 1))?;
    let spent = ledger.meta["passes_used"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid charges", 1))?;
    let proposed = proposal_default_cap(current, cfg)?;
    let previous_default = proposal_default_cap(anchor, cfg)?;
    let reason = if !ledger.meta.contains_key("adaptive_origin") {
        Some("CAP_ORIGIN_UNKNOWN")
    } else if restricted
        || ledger.meta.get("adaptive_origin").map(String::as_str) != Some("default")
        || ledger.meta.contains_key("adaptive_cap_restricted")
    {
        Some("EXPLICIT_CAP_RESTRICTION")
    } else if ledger.meta.get("adaptive_policy_sha256") != Some(&adaptive_policy_sha256(cfg))
        || ledger.meta.get("adaptive_policy_values") != Some(&adaptive_policy_values(cfg))
    {
        Some("CLASSIFICATION_POLICY_CHANGED")
    } else if ledger.meta["budget_status"] == "EXHAUSTED" || spent > cap {
        Some("EXHAUSTED")
    } else if proposed <= cap
        || proposed <= previous_default
        || (get_size_rank(current.size_class) <= get_size_rank(anchor.size_class)
            && current.units.len() <= anchor.units.len())
        || current.files_count < anchor.files_count
        || current.lines_count <= anchor.lines_count
        || !anchor
            .review_files
            .iter()
            .all(|path| current.review_files.contains(path))
    {
        Some("NO_MATERIAL_SCOPE_GROWTH")
    } else if !prior_scope_changed {
        Some("DISCONNECTED_SCOPE_GROWTH")
    } else if minimum <= cap - spent {
        Some("SUFFICIENT_CURRENT_CAPACITY")
    } else {
        None
    };
    Ok(reason)
}

fn tracked_candidate_hash_for_historical_ledger(
    root: &Path,
    ledger: &ReviewLedger,
) -> Result<String, B3Error> {
    if let Some(ch) = ledger.meta.get("reconcile_candidate_hash") {
        if is_hex40(ch) {
            return Ok(ch.clone());
        }
    }
    let base = &ledger.meta["base_sha"];
    let head = &ledger.meta["head_sha"];
    let scope = collect_scope_data(root, base, head, &[], "LEDGER_FAIL")?;
    let tracked = crate::guard::scope::tracked_review_and_risk_noise_paths(&scope);
    RepoTreeSnapshot::build(root, head, &[], None)?.bugbot_tree_hash(root, &tracked, &[])
}

/// Evaluates whether a reconciled unchanged-size/tier ledger qualifies for a bounded
/// mandatory-obligation capacity transition (`adaptive_transition=mandatory_v1`, Option C4).
#[allow(clippy::too_many_arguments)]
fn mandatory_adaptive_eligibility(
    root: &Path,
    ledger: &ReviewLedger,
    current_inventory: &crate::guard::inventory::InventoryResult,
    cfg: &crate::config::B3Config,
    restricted: bool,
    minimum: i64,
    mandatory_transition_count: usize,
    mandatory_candidate_hashes: &HashSet<String>,
    last_reconcile_edge: Option<&(ReviewLedger, ReviewLedger)>,
) -> Result<(Option<i64>, Option<&'static str>, i64), B3Error> {
    let cap = ledger.meta["max_passes"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid capacity", 1))?;
    let spent = ledger.meta["passes_used"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid charges", 1))?;
    let scope_default = proposal_default_cap(current_inventory, cfg)?;
    let max_remediation_cap = scope_default
        .checked_mul(2)
        .ok_or_else(|| fail("LEDGER_FAIL: capacity ceiling overflow", 1))?;
    let remaining = cap - spent;
    let deficit_now = (minimum - remaining).max(0);
    if deficit_now == 0 {
        return Ok((
            None,
            Some("SUFFICIENT_CURRENT_CAPACITY"),
            max_remediation_cap,
        ));
    }
    if !ledger.meta.contains_key("adaptive_origin") {
        return Ok((None, Some("CAP_ORIGIN_UNKNOWN"), max_remediation_cap));
    }
    if restricted
        || ledger.meta.get("adaptive_origin").map(String::as_str) != Some("default")
        || ledger.meta.contains_key("adaptive_cap_restricted")
    {
        return Ok((None, Some("EXPLICIT_CAP_RESTRICTION"), max_remediation_cap));
    }
    if ledger.meta.get("adaptive_policy_sha256") != Some(&adaptive_policy_sha256(cfg))
        || ledger.meta.get("adaptive_policy_values") != Some(&adaptive_policy_values(cfg))
    {
        return Ok((
            None,
            Some("CLASSIFICATION_POLICY_CHANGED"),
            max_remediation_cap,
        ));
    }
    if ledger.meta["budget_status"] == "EXHAUSTED" || spent > cap {
        return Ok((None, Some("EXHAUSTED"), max_remediation_cap));
    }
    if ledger
        .pass_entries
        .iter()
        .any(|p| p.scope == "manual" || p.kind.contains("explicit_passes"))
    {
        return Ok((None, Some("EXPLICIT_PASS_INFLATION"), max_remediation_cap));
    }
    let Some(cur_candidate_hash) = ledger.meta.get("reconcile_candidate_hash") else {
        return Ok((None, Some("NO_MATERIAL_SCOPE_GROWTH"), max_remediation_cap));
    };
    let Some((pre_rec, post_rec)) = last_reconcile_edge else {
        return Ok((None, Some("NO_MATERIAL_SCOPE_GROWTH"), max_remediation_cap));
    };
    let pre_rec_hash = tracked_candidate_hash_for_historical_ledger(root, pre_rec)?;
    let post_rec_hash = post_rec
        .meta
        .get("reconcile_candidate_hash")
        .map(String::as_str)
        .unwrap_or("");
    // Require a genuinely mutated tracked candidate across the latest reconciliation edge
    // (blocks non-risk noise commits such as `benign.min.js`) AND forbid post-reconcile
    // idle pass-burning from manufacturing or inflating a deficit on an unchanged candidate.
    if post_rec_hash != cur_candidate_hash || pre_rec_hash == post_rec_hash {
        return Ok((None, Some("NO_MATERIAL_SCOPE_GROWTH"), max_remediation_cap));
    }
    let post_cap = post_rec.meta["max_passes"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid post-reconcile capacity", 1))?;
    let post_spent = post_rec.meta["passes_used"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid post-reconcile charges", 1))?;
    let post_min = minimum_pending_review_charges(post_rec);
    let deficit_at_reconcile = (post_min - (post_cap - post_spent)).max(0);
    if deficit_at_reconcile == 0 || deficit_now > deficit_at_reconcile {
        return Ok((None, Some("NO_MATERIAL_SCOPE_GROWTH"), max_remediation_cap));
    }
    if mandatory_candidate_hashes.contains(cur_candidate_hash) {
        return Ok((
            None,
            Some("DUPLICATE_MANDATORY_CANDIDATE"),
            max_remediation_cap,
        ));
    }
    if mandatory_transition_count >= LEGACY_MAX_MANDATORY_V1_TRANSITIONS {
        return Ok((
            None,
            Some("MANDATORY_TRANSITION_LIMIT_REACHED"),
            max_remediation_cap,
        ));
    }
    let min_required_cap = spent
        .checked_add(minimum)
        .ok_or_else(|| fail("LEDGER_FAIL: mandatory capacity overflow", 1))?;
    if min_required_cap <= cap {
        return Ok((
            None,
            Some("SUFFICIENT_CURRENT_CAPACITY"),
            max_remediation_cap,
        ));
    }
    if min_required_cap > max_remediation_cap {
        return Ok((
            None,
            Some("MANDATORY_CEILING_EXCEEDED"),
            max_remediation_cap,
        ));
    }
    Ok((Some(min_required_cap), None, max_remediation_cap))
}

fn is_whitespace_significant_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let base = lower.rsplit('/').next().unwrap_or(&lower);
    matches!(base, "makefile" | "gnumakefile")
        || [
            ".py", ".pyi", ".yml", ".yaml", ".mk", ".haml", ".pug", ".sass",
        ]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

/// Returns `true` for strictly benign non-unit minified/sourcemap noise that cannot carry
/// risk-bearing changes (fail closed on all other non-unit paths such as `Cargo.lock`, workflows,
/// or risk-bearing minified assets like `src/auth/bundle.min.js`, R8).
fn is_benign_non_unit_noise(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    (lower.ends_with(".min.js") || lower.ends_with(".min.css") || lower.ends_with(".map"))
        && !crate::guard::scope::is_risk_bearing_noise_file(path, None)
}

/// Returns `true` when the snapshot tree delta between `pre_rec` and `post_rec` consists strictly
/// of whitespace/blank-line formatting changes on existing non-whitespace-significant tracked files.
/// Uses NUL-delimited `-z --no-renames` diff over `snapshot_sha` trees (uniform across committed
/// and `working_tree` targets, avoiding C-quoting, trimming, rename-swap, and risk-noise issues).
fn is_formatting_only_commit_delta(
    root: &Path,
    pre_rec: &ReviewLedger,
    post_rec: &ReviewLedger,
) -> Result<bool, B3Error> {
    let pre_snap = &pre_rec.meta["snapshot_sha"];
    let post_snap = &post_rec.meta["snapshot_sha"];
    if pre_snap == post_snap || !is_hex40(pre_snap) || !is_hex40(post_snap) {
        return Ok(false);
    }
    let collect_unit_files = |l: &ReviewLedger| -> BTreeSet<String> {
        l.units
            .iter()
            .flat_map(|u| split_canonical_path_csv(&u.files_csv))
            .collect()
    };
    let pre_files = collect_unit_files(pre_rec);
    let post_files = collect_unit_files(post_rec);
    if pre_files != post_files || post_files.is_empty() {
        return Ok(false);
    }
    let ns_out = run_git(
        root,
        &[
            "diff",
            "--name-status",
            "--no-renames",
            "-z",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            pre_snap,
            post_snap,
        ],
        &[] as &[(&str, &str)],
        None,
    )?;
    if ns_out.exit_code != 0 {
        return Err(fail(
            format!(
                "LEDGER_FAIL: failed to inspect formatting delta {}..{}: {}",
                pre_snap,
                post_snap,
                String::from_utf8_lossy(&ns_out.stderr).trim()
            ),
            1,
        ));
    }
    let mut toks = ns_out.stdout.split(|&b| b == 0).peekable();
    let mut modified_tracked: Vec<String> = Vec::new();
    while let Some(st_bytes) = toks.next() {
        if st_bytes.is_empty() {
            break;
        }
        let Some(path_bytes) = toks.next() else {
            return Ok(false);
        };
        let Ok(status) = std::str::from_utf8(st_bytes) else {
            return Ok(false);
        };
        let Ok(path) = std::str::from_utf8(path_bytes) else {
            return Ok(false);
        };
        if !post_files.contains(path) {
            if is_benign_non_unit_noise(path) {
                continue;
            }
            return Ok(false);
        }
        if status != "M" || is_whitespace_significant_path(path) {
            return Ok(false);
        }
        modified_tracked.push(path.to_string());
    }
    if modified_tracked.is_empty() {
        return Ok(false);
    }
    let mut diff_args: Vec<&str> = vec![
        "diff",
        "-w",
        "--ignore-blank-lines",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        pre_snap,
        post_snap,
        "--",
    ];
    for p in &modified_tracked {
        diff_args.push(p.as_str());
    }
    let diff_out = run_git(root, &diff_args, &[] as &[(&str, &str)], None)?;
    if diff_out.exit_code != 0 {
        return Err(fail(
            format!(
                "LEDGER_FAIL: failed to compute whitespace-ignored delta {}..{}: {}",
                pre_snap,
                post_snap,
                String::from_utf8_lossy(&diff_out.stderr).trim()
            ),
            1,
        ));
    }
    Ok(diff_out.stdout.iter().all(|b| b.is_ascii_whitespace()))
}

/// Returns `true` when `pre_rec` had a unit with unresolved findings whose own tree hash,
/// proven non-unknown dependency witness, AND all cross-cutting invalidation channels
/// (crate root, macro/external impl, manifest/contract/instruction, referenced non-`.rs` assets)
/// remained completely untouched across `pre_rec -> post_rec` (R2).
fn has_untouched_blocked_unit(
    root: &Path,
    pre_rec: &ReviewLedger,
    post_rec: &ReviewLedger,
) -> Result<bool, B3Error> {
    let pre_snap = &pre_rec.meta["snapshot_sha"];
    let post_snap = &post_rec.meta["snapshot_sha"];
    if !is_hex40(pre_snap) || !is_hex40(post_snap) || pre_snap == post_snap {
        return Ok(false);
    }
    let pre_w = pre_rec
        .meta
        .get("reconcile_unit_witnesses")
        .and_then(|s| reconcile_dep::parse_unit_witnesses(s).ok());
    let post_w = post_rec
        .meta
        .get("reconcile_unit_witnesses")
        .and_then(|s| reconcile_dep::parse_unit_witnesses(s).ok());
    let mut candidate_untouched = false;
    for u_old in &pre_rec.units {
        if u_old.status != "BLOCKED" && !contains_unresolved_finding_word(&u_old.findings) {
            continue;
        }
        let Some(u_new) = post_rec
            .units
            .iter()
            .find(|u| u.unit_id == u_old.unit_id && u.files_csv == u_old.files_csv)
        else {
            continue;
        };
        if u_old.unit_tree_hash != u_new.unit_tree_hash {
            continue;
        }
        let witness_unchanged = match (&pre_w, &post_w) {
            (Some(pw), Some(nw)) => match (pw.get(&u_old.unit_id), nw.get(&u_new.unit_id)) {
                (Some(a), Some(b)) => {
                    !a.starts_with("unknown:") && !b.starts_with("unknown:") && a == b
                }
                _ => false,
            },
            _ => false,
        };
        if witness_unchanged {
            candidate_untouched = true;
            break;
        }
    }
    if !candidate_untouched {
        return Ok(false);
    }
    let delta = reconcile_dep::inspect_git_delta_between(root, pre_snap, post_snap)?;
    Ok(!(delta.has_crate_root_change
        || delta.has_macro_or_external_impl
        || delta.has_manifest_or_build
        || delta.has_shared_contract
        || delta.has_behavioral_instruction
        || delta.has_delete_or_rename
        || !delta.changed_non_rs_paths.is_empty()))
}

/// Evaluates whether a reconciled unchanged-size/tier ledger qualifies for Option C Phase 2
/// progress-aware bounded-reserve capacity adaptation (`adaptive_transition=mandatory_v2`, C10-C12).
#[allow(clippy::too_many_arguments)]
fn mandatory_v2_adaptive_eligibility(
    root: &Path,
    ledger: &ReviewLedger,
    current_inventory: &crate::guard::inventory::InventoryResult,
    cfg: &crate::config::B3Config,
    restricted: bool,
    minimum: i64,
    mandatory_candidate_hashes: &HashSet<String>,
    prior_reconciled_candidates: &HashSet<String>,
    prior_reconciled_trees: &HashSet<String>,
    last_reconcile_edge: Option<&(ReviewLedger, ReviewLedger)>,
    last_mandatory_unresolved_keys: &BTreeSet<String>,
    consecutive_same_unresolved_mandatory_cycles: usize,
) -> Result<(Option<MandatoryCapacityPlan>, Option<&'static str>, i64), B3Error> {
    let cap = ledger.meta["max_passes"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid capacity", 1))?;
    let spent = ledger.meta["passes_used"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid charges", 1))?;
    let scope_default = proposal_default_cap(current_inventory, cfg)?;
    let max_remediation_cap = scope_default
        .checked_mul(2)
        .ok_or_else(|| fail("LEDGER_FAIL: capacity ceiling overflow", 1))?;
    let remaining = cap - spent;
    let deficit_now = (minimum - remaining).max(0);
    if deficit_now == 0 {
        return Ok((
            None,
            Some("SUFFICIENT_CURRENT_CAPACITY"),
            max_remediation_cap,
        ));
    }
    if !ledger.meta.contains_key("adaptive_origin") {
        return Ok((None, Some("CAP_ORIGIN_UNKNOWN"), max_remediation_cap));
    }
    if restricted
        || ledger.meta.get("adaptive_origin").map(String::as_str) != Some("default")
        || ledger.meta.contains_key("adaptive_cap_restricted")
    {
        return Ok((None, Some("EXPLICIT_CAP_RESTRICTION"), max_remediation_cap));
    }
    if ledger.meta.get("adaptive_policy_sha256") != Some(&adaptive_policy_sha256(cfg))
        || ledger.meta.get("adaptive_policy_values") != Some(&adaptive_policy_values(cfg))
    {
        return Ok((
            None,
            Some("CLASSIFICATION_POLICY_CHANGED"),
            max_remediation_cap,
        ));
    }
    if ledger.meta["budget_status"] == "EXHAUSTED" || spent > cap {
        return Ok((None, Some("EXHAUSTED"), max_remediation_cap));
    }
    if ledger
        .pass_entries
        .iter()
        .any(|p| p.scope == "manual" || p.kind.contains("explicit_passes"))
    {
        return Ok((None, Some("EXPLICIT_PASS_INFLATION"), max_remediation_cap));
    }
    let Some(cur_candidate_hash) = ledger.meta.get("reconcile_candidate_hash") else {
        return Ok((None, Some("NO_MATERIAL_SCOPE_GROWTH"), max_remediation_cap));
    };
    let Some((pre_rec, post_rec)) = last_reconcile_edge else {
        return Ok((None, Some("NO_MATERIAL_SCOPE_GROWTH"), max_remediation_cap));
    };
    // SEC-01b: Resolve canonical Git tree OIDs (`^{tree}`) so empty commits
    // (`git commit --allow-empty`, different commit SHA, identical tree) and `working_tree`
    // initial-commit `A -> B -> A_revert` oscillations are detected identically across modes.
    let pre_tree = assert_valid_git_rev(
        root,
        &pre_rec.meta["snapshot_sha"],
        "tree",
        "LEDGER_FAIL",
        "pre-reconcile snapshot tree",
    )?;
    let post_tree = assert_valid_git_rev(
        root,
        &post_rec.meta["snapshot_sha"],
        "tree",
        "LEDGER_FAIL",
        "post-reconcile snapshot tree",
    )?;
    if pre_tree == post_tree {
        return Ok((None, Some("NO_MATERIAL_SCOPE_GROWTH"), max_remediation_cap));
    }
    let pre_rec_hash = tracked_candidate_hash_for_historical_ledger(root, pre_rec)?;
    let post_rec_hash = post_rec
        .meta
        .get("reconcile_candidate_hash")
        .map(String::as_str)
        .unwrap_or("");
    if post_rec_hash != cur_candidate_hash || pre_rec_hash == post_rec_hash {
        return Ok((None, Some("NO_MATERIAL_SCOPE_GROWTH"), max_remediation_cap));
    }
    let post_cap = post_rec.meta["max_passes"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid post-reconcile capacity", 1))?;
    let post_spent = post_rec.meta["passes_used"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid post-reconcile charges", 1))?;
    let post_min = minimum_pending_review_charges(post_rec);
    let deficit_at_reconcile = (post_min - (post_cap - post_spent)).max(0);
    if deficit_at_reconcile == 0 || deficit_now > deficit_at_reconcile {
        return Ok((None, Some("NO_MATERIAL_SCOPE_GROWTH"), max_remediation_cap));
    }
    if mandatory_candidate_hashes.contains(cur_candidate_hash) {
        return Ok((
            None,
            Some("DUPLICATE_MANDATORY_CANDIDATE"),
            max_remediation_cap,
        ));
    }
    if prior_reconciled_candidates.contains(cur_candidate_hash)
        || prior_reconciled_trees.contains(&post_tree)
    {
        return Ok((None, Some("CANDIDATE_OSCILLATION"), max_remediation_cap));
    }
    if is_formatting_only_commit_delta(root, pre_rec, post_rec)? {
        return Ok((
            None,
            Some("NO_PROGRESS_FORMATTING_ONLY"),
            max_remediation_cap,
        ));
    }
    if has_untouched_blocked_unit(root, pre_rec, post_rec)? {
        return Ok((
            None,
            Some("NO_PROGRESS_UNRESOLVED_FINDING"),
            max_remediation_cap,
        ));
    }
    let cur_unresolved = unresolved_finding_keys(pre_rec);
    if !cur_unresolved.is_empty()
        && &cur_unresolved == last_mandatory_unresolved_keys
        && consecutive_same_unresolved_mandatory_cycles
            >= MAX_CONSECUTIVE_SAME_UNRESOLVED_ADAPTATIONS
    {
        return Ok((None, Some("NO_PROGRESS_STAGNATION"), max_remediation_cap));
    }
    match compute_mandatory_v2_capacity(cap, spent, minimum, max_remediation_cap)? {
        Ok(plan) => Ok((Some(plan), None, max_remediation_cap)),
        Err(reason) => Ok((None, Some(reason), max_remediation_cap)),
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_mandatory_v2_adaptive_transition(
    root: &Path,
    prev: &ReviewLedger,
    descendant: &ReviewLedger,
    digest: &str,
    historical_cross: bool,
    historical_final: bool,
    mandatory_candidate_hashes: &HashSet<String>,
    prior_reconciled_candidates: &HashSet<String>,
    prior_reconciled_trees: &HashSet<String>,
    last_reconcile_edge: Option<&(ReviewLedger, ReviewLedger)>,
    last_mandatory_unresolved_keys: &BTreeSet<String>,
    consecutive_same_unresolved_mandatory_cycles: usize,
) -> Result<(), B3Error> {
    validate_adaptive_source_identity(root, prev)?;
    let frozen_cfg = historical_adaptive_policy(prev)?;
    let cfg = &frozen_cfg;
    let current = proposal_inventory(root, prev, &prev.meta["head_sha"], cfg)?;
    let minimum = adaptive_minimum(prev, &current, historical_cross, historical_final)?;
    let (eligible_plan, reason, _) = mandatory_v2_adaptive_eligibility(
        root,
        prev,
        &current,
        cfg,
        false,
        minimum,
        mandatory_candidate_hashes,
        prior_reconciled_candidates,
        prior_reconciled_trees,
        last_reconcile_edge,
        last_mandatory_unresolved_keys,
        consecutive_same_unresolved_mandatory_cycles,
    )?;
    let Some(plan) = eligible_plan else {
        return Err(fail(
            format!(
                "LEDGER_CORRUPT: invalid mandatory_v2 adaptive history: {}",
                reason.unwrap_or("INELIGIBLE")
            ),
            1,
        ));
    };
    let mut expected = prev.clone();
    expected
        .meta
        .insert("max_passes".to_string(), plan.proposed_cap.to_string());
    expected
        .meta
        .insert("reconciled_from_sha256".to_string(), digest.to_string());
    expected.meta.insert(
        "adaptive_transition".to_string(),
        "mandatory_v2".to_string(),
    );
    if serialize_review_ledger(descendant)? != serialize_review_ledger(&expected)? {
        return Err(fail(
            "LEDGER_CORRUPT: mandatory_v2 adaptive transition changed non-capacity state",
            1,
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn validate_mandatory_adaptive_transition(
    root: &Path,
    prev: &ReviewLedger,
    descendant: &ReviewLedger,
    digest: &str,
    historical_cross: bool,
    historical_final: bool,
    mandatory_transition_count: usize,
    mandatory_candidate_hashes: &HashSet<String>,
    last_reconcile_edge: Option<&(ReviewLedger, ReviewLedger)>,
) -> Result<(), B3Error> {
    validate_adaptive_source_identity(root, prev)?;
    let frozen_cfg = historical_adaptive_policy(prev)?;
    let cfg = &frozen_cfg;
    let current = proposal_inventory(root, prev, &prev.meta["head_sha"], cfg)?;
    let minimum = adaptive_minimum(prev, &current, historical_cross, historical_final)?;
    let (eligible_cap, reason, _) = mandatory_adaptive_eligibility(
        root,
        prev,
        &current,
        cfg,
        false,
        minimum,
        mandatory_transition_count,
        mandatory_candidate_hashes,
        last_reconcile_edge,
    )?;
    let Some(new_cap) = eligible_cap else {
        return Err(fail(
            format!(
                "LEDGER_CORRUPT: invalid mandatory adaptive history: {}",
                reason.unwrap_or("INELIGIBLE")
            ),
            1,
        ));
    };
    let mut expected = prev.clone();
    expected
        .meta
        .insert("max_passes".to_string(), new_cap.to_string());
    expected
        .meta
        .insert("reconciled_from_sha256".to_string(), digest.to_string());
    expected.meta.insert(
        "adaptive_transition".to_string(),
        "mandatory_v1".to_string(),
    );
    if serialize_review_ledger(descendant)? != serialize_review_ledger(&expected)? {
        return Err(fail(
            "LEDGER_CORRUPT: mandatory adaptive transition changed non-capacity state",
            1,
        ));
    }
    Ok(())
}

/// A cap-changing edge must be exactly the native transition from the
/// archived source. Later native writes archive that immediate successor.
#[allow(clippy::too_many_arguments)]
fn validate_adaptive_transition(
    root: &Path,
    prev: &ReviewLedger,
    descendant: &ReviewLedger,
    anchor: &ReviewLedger,
    digest: &str,
    historical_cross: bool,
    historical_final: bool,
    restricted: bool,
) -> Result<(), B3Error> {
    validate_adaptive_source_identity(root, prev)?;
    let frozen_cfg = historical_adaptive_policy(prev)?;
    let cfg = &frozen_cfg;
    let (current, old) = adaptive_origin_cap(root, prev, anchor, cfg)?;
    let minimum = adaptive_minimum(prev, &current, historical_cross, historical_final)?;
    let previous_default = proposal_default_cap(&old, cfg)?;
    let restriction = restricted
        || anchor.meta["max_passes"].parse::<i64>().ok() != Some(previous_default)
        || prev.meta["max_passes"].parse::<i64>().ok().unwrap_or(0) < previous_default;
    let prior_scope_changed = adaptive_prior_scope_changed(root, prev, anchor, &old)?;
    if let Some(reason) = adaptive_eligibility(
        prev,
        &current,
        &old,
        cfg,
        restriction,
        minimum,
        prior_scope_changed,
    )? {
        return Err(fail(
            format!("LEDGER_CORRUPT: invalid adaptive history: {reason}"),
            1,
        ));
    }
    let mut expected = prev.clone();
    expected.meta.insert(
        "max_passes".to_string(),
        proposal_default_cap(&current, cfg)?.to_string(),
    );
    expected
        .meta
        .insert("reconciled_from_sha256".to_string(), digest.to_string());
    expected
        .meta
        .insert("adaptive_transition".to_string(), "v1".to_string());
    if serialize_review_ledger(descendant)? != serialize_review_ledger(&expected)? {
        return Err(fail(
            "LEDGER_CORRUPT: adaptive transition changed non-capacity state",
            1,
        ));
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
struct CapacityObservation {
    message: String,
    proposal_sha256: String,
    eligible_cap: Option<i64>,
    transition_tag: Option<&'static str>,
    minimum_remaining: i64,
    planning_reserve: i64,
    remediation_ceiling: i64,
    mandatory_transitions_used: usize,
    unchanged: bool,
    raw: String,
}

/// Observe exact candidate and independently derived capacity without writing.
fn capacity_proposal_observation(
    root: &Path,
    ledger_full: &Path,
    expected_base: &str,
    expected_target: &str,
    allow_interrupted: bool,
) -> Result<CapacityObservation, B3Error> {
    let raw = read_review_ledger_text(ledger_full)?;
    let ledger = parse_review_ledger_text(&raw)?;
    if expected_base != ledger.meta["base_sha"]
        || (!expected_target.is_empty() && expected_target != ledger.meta["target_ref"])
    {
        return Err(fail(
            "LEDGER_STALE: incompatible proposal base or target",
            2,
        ));
    }
    let Some(history) = inspect_reconciliation_history(
        root,
        ledger_full,
        &ledger,
        raw.as_bytes(),
        allow_interrupted,
    )?
    else {
        return Err(fail(
            "LEDGER_INCOMPLETE: no reconciled scope-growth history",
            2,
        ));
    };
    if !ledger.meta.contains_key("reconciled_from_sha256") {
        return Err(fail(
            "LEDGER_INCOMPLETE: no reconciled scope-growth history",
            2,
        ));
    }
    let history_hash = &history.oldest_digest;
    let oldest = history
        .accepted_scope
        .as_ref()
        .map(|(_, ledger)| ledger)
        .unwrap_or(&history.oldest);
    let cfg = resolve_config(Some(root), None, &[]);
    if !cfg.layer_errors.is_empty() || !cfg.invalid_keys.is_empty() {
        return Err(fail(
            "LEDGER_FAIL: CONFIG_INVALID: proposal policy indeterminate",
            2,
        ));
    }
    assert_no_bugbot_mode_downgrade(&ledger, cfg.config.review.bugbot)?;
    // Shared Bugbot capacity has its own minimum cap and persistent
    // commitments. Do not assert eligibility while that basis is unresolved.
    let coord = resolve_bugbot_coord_base_dir(ledger_full)?.join(".bugbot-coord");
    let shared = match std::fs::symlink_metadata(&coord) {
        Ok(_) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => {
            return Err(fail(
                format!("LEDGER_FAIL: inspect shared capacity: {e}"),
                1,
            ))
        }
    };
    if cfg.config.review.bugbot != ReviewBugbotMode::Off || shared {
        return Err(fail(
            "LEDGER_INCOMPLETE: proposal shared Bugbot capacity UNKNOWN",
            2,
        ));
    }
    let cfg = cfg.config;
    let head = assert_valid_git_rev(root, "HEAD", "commit", "LEDGER_FAIL", "HEAD")?;
    let base = &ledger.meta["base_sha"];
    let target = &ledger.meta["target_ref"];
    let old_head = &oldest.meta["head_sha"];
    let tree = assert_valid_git_rev(root, &head, "tree", "LEDGER_FAIL", "HEAD")?;
    let recorded_tree = assert_valid_git_rev(
        root,
        &ledger.meta["snapshot_sha"],
        "tree",
        "LEDGER_FAIL",
        "snapshot",
    )?;
    let old_tree = assert_valid_git_rev(root, old_head, "tree", "LEDGER_FAIL", "historical HEAD")?;
    let old_snapshot = assert_valid_git_rev(
        root,
        &oldest.meta["snapshot_sha"],
        "tree",
        "LEDGER_FAIL",
        "historical snapshot",
    )?;
    if head != ledger.meta["head_sha"]
        || tree != recorded_tree
        || old_tree != old_snapshot
        || (target != "working_tree"
            && (resolve_ledger_target_commit(root, target)? != head
                || ledger.meta["target_sha"] != head))
        || resolve_effective_merge_base(root, base, old_head)? != *base
        || resolve_effective_merge_base(root, base, &head)? != *base
        || resolve_effective_merge_base(root, old_head, &head)? != *old_head
        || repo_has_uncommitted_masking_changes(root, &[], None)?
    {
        return Err(fail("LEDGER_STALE: capacity proposal requires exact clean candidate and historical snapshots", 2));
    }
    let live_target = if target == "working_tree" {
        ""
    } else {
        head.as_str()
    };
    let scope = collect_scope_data(root, base, live_target, &[], "LEDGER_FAIL")?;
    let tracked = crate::guard::scope::tracked_review_and_risk_noise_paths(&scope);
    let candidate_hash = RepoTreeSnapshot::build(root, live_target, &[], None)?.bugbot_tree_hash(
        root,
        &tracked,
        &[],
    )?;
    require_reconciled_candidate(root, &ledger, &[], &head, &candidate_hash, &cfg)?;
    let current_inventory = proposal_inventory(root, &ledger, &head, &cfg)?;
    let old_inventory = proposal_inventory(root, oldest, old_head, &cfg)?;
    if !history.cap_restricted {
        validate_adaptive_origin(root, &history.oldest)?;
        validate_adaptive_source_identity(root, &ledger)?;
    }
    let cap = ledger.meta["max_passes"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid max_passes", 1))?;
    let spent = ledger.meta["passes_used"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid passes_used", 1))?;
    let recorded_minimum = ledger
        .units
        .iter()
        .filter(|u| u.status == "REVIEWED")
        .count() as i64
        + i64::from(ledger.meta["cross_unit_status"] == "REVIEWED")
        + i64::from(
            ledger
                .meta
                .get("final_review_status")
                .is_some_and(|s| s == "REVIEWED"),
        );
    if spent < recorded_minimum {
        return Err(fail(
            "LEDGER_CORRUPT: proposal has undercharged recorded reviews",
            1,
        ));
    }
    if ledger.meta["budget_status"] == "EXHAUSTED" || spent > cap {
        return Err(fail(
            "LEDGER_INCOMPLETE: exhausted budget cannot be restored",
            2,
        ));
    }
    let scope_default = proposal_default_cap(&current_inventory, &cfg)?;
    let max_remediation_cap = scope_default
        .checked_mul(2)
        .ok_or_else(|| fail("LEDGER_FAIL: capacity ceiling overflow", 1))?;
    let mut proposed = cap.max(scope_default);
    let historical_default = proposal_default_cap(&old_inventory, &cfg)?;
    let minimum = adaptive_minimum(
        &ledger,
        &current_inventory,
        history.cross_was_applicable,
        history.final_was_applicable,
    )?;
    let historical_cap = oldest.meta["max_passes"].parse::<i64>().unwrap_or(0);
    let prior_scope_changed = adaptive_prior_scope_changed(root, &ledger, oldest, &old_inventory)?;
    let scope_restricted =
        history.cap_restricted || historical_cap != historical_default || cap < historical_cap;
    let mut reason = adaptive_eligibility(
        &ledger,
        &current_inventory,
        &old_inventory,
        &cfg,
        scope_restricted,
        minimum,
        prior_scope_changed,
    )?;
    let mut transition_kind = if reason.is_none() { "v1" } else { "none" };
    let mut transition_tag: Option<&'static str> = reason.is_none().then_some("v1");
    let mut planning_reserve = 0i64;

    // Option C Phase 2 (C10-C12): When structural growth does not apply on an unchanged size/tier
    // with a genuine reconciled mandatory-review deficit, evaluate progress-aware `mandatory_v2`.
    if reason == Some("NO_MATERIAL_SCOPE_GROWTH") && minimum > cap - spent {
        let (mand_plan, mand_reason, _) = mandatory_v2_adaptive_eligibility(
            root,
            &ledger,
            &current_inventory,
            &cfg,
            history.cap_restricted,
            minimum,
            &history.mandatory_candidate_hashes,
            &history.prior_reconciled_candidates,
            &history.prior_reconciled_trees,
            history.last_reconcile_edge.as_ref(),
            &history.last_mandatory_unresolved_keys,
            history.consecutive_same_unresolved_mandatory_cycles,
        )?;
        if let Some(plan) = mand_plan {
            reason = None;
            proposed = plan.proposed_cap;
            planning_reserve = plan.applied_reserve;
            transition_kind = "mandatory_v2";
            transition_tag = Some("mandatory_v2");
        } else if let Some(mr) = mand_reason {
            reason = Some(mr);
        }
    }

    if history.pending_archive && reason.is_some() {
        return Err(fail(
            "LEDGER_STALE: interrupted post-adaptive transition; resume update or reconcile",
            2,
        ));
    }
    let last_accepted_opt = history.accepted.as_ref().map(|(_, l)| l);
    let unchanged = last_accepted_opt.is_some_and(|acc| {
        let acc_cap = acc.meta["max_passes"].parse::<i64>().unwrap_or(0);
        ledger.meta["head_sha"] == acc.meta["head_sha"]
            && cap == acc_cap
            && !history.cap_restricted
            && ledger.meta["budget_status"] != "EXHAUSTED"
            && matches!(
                reason,
                Some("NO_MATERIAL_SCOPE_GROWTH")
                    | Some("DUPLICATE_MANDATORY_CANDIDATE")
                    | Some("SUFFICIENT_CURRENT_CAPACITY")
            )
    });
    let remaining = cap - spent;
    let after = proposed - spent;
    let slack = after - minimum;
    let reviewed_units_cnt = ledger
        .units
        .iter()
        .filter(|u| u.status == "REVIEWED")
        .count();
    let invalidated_units_cnt = ledger.units.len().saturating_sub(reviewed_units_cnt);
    let mut diag = compute_capacity_diagnostics(
        &ledger,
        cap,
        spent,
        minimum,
        planning_reserve,
        max_remediation_cap,
        history.mandatory_transition_count,
        reviewed_units_cnt,
        invalidated_units_cnt,
        false,
        reason.is_none(),
        reason,
    );
    if reason.is_none() {
        diag.available_action = "APPLY_ADAPT_CAPACITY";
    }
    // Bind the exact observed lineage, ledger identity and deterministic calculation.
    let ledger_path_hash =
        sha256_bytes_hex(normalize_key_case(&canonical_display_path(ledger_full)).as_bytes());
    let ledger_hash = sha256_bytes_hex(raw.as_bytes());
    let policy_hash = &ledger.meta["reconcile_policy_sha256"];
    let identity = &ledger.meta["reconcile_repo_identity"];
    let predecessor = &ledger.meta["reconciled_from_sha256"];
    let proposal = format!(
        "repo_identity={identity} ledger_identity={ledger_path_hash} ledger_sha256={ledger_hash} historical_sha256={history_hash} predecessor_sha256={predecessor} base_sha={base} head_sha={head} tree={tree} target_ref={target} policy_sha256={policy_hash} candidate_hash={candidate_hash} historical_head={old_head} historical_size={} historical_units={} historical_default={historical_default} current_size={} current_units={} cap={cap} spent={spent} remaining={remaining} minimum_remaining_charges={minimum} deficit={} proposed_cap={proposed} additional_capacity={} proposed_remaining={after} planning_slack={slack} transition_kind={transition_kind} max_remediation_cap={max_remediation_cap} mandatory_transitions_used={} {} budget_scope=local_b3_lower_bound",
        old_inventory.size_class,
        old_inventory.units.len(),
        current_inventory.size_class,
        current_inventory.units.len(),
        (minimum - remaining).max(0),
        proposed - cap,
        history.mandatory_transition_count,
        diag.format_compact(false),
    );
    let proposal_id = sha256_bytes_hex(format!("b3-capacity-proposal-v1\n{proposal}").as_bytes());
    let diagnostic = match reason {
        None => "LEDGER_CAPACITY_ELIGIBLE".to_string(),
        Some(reason) => format!("LEDGER_CAPACITY_INELIGIBLE: {reason}"),
    };
    Ok(CapacityObservation {
        message: format!(
            "{diagnostic}: capacity_proposal_sha256={proposal_id} {proposal} applied=false"
        ),
        proposal_sha256: proposal_id,
        eligible_cap: reason.is_none().then_some(proposed),
        transition_tag,
        minimum_remaining: minimum,
        planning_reserve,
        remediation_ceiling: max_remediation_cap,
        mandatory_transitions_used: history.mandatory_transition_count,
        unchanged,
        raw,
    })
}

fn review_ledger_capacity_proposal(
    root: &Path,
    ledger_full: &Path,
    expected_base: &str,
    expected_target: &str,
) -> Result<(String, i32), B3Error> {
    // Advisory observations must not create even a temporary native state lock.
    let first =
        capacity_proposal_observation(root, ledger_full, expected_base, expected_target, false)?;
    let second =
        capacity_proposal_observation(root, ledger_full, expected_base, expected_target, false)?;
    if first != second {
        return Err(fail(
            "LEDGER_STALE: capacity proposal observation changed",
            2,
        ));
    }
    Ok((first.message, 2))
}

fn archive_ledger_source(root: &Path, ledger_full: &Path, raw: &[u8]) -> Result<String, B3Error> {
    let digest = sha256_bytes_hex(raw);
    let predecessor =
        ledger_full.with_file_name(format!("{}{digest}.md", ledger_history_prefix(ledger_full)));
    check_run_write_target(root, &predecessor, RunWriteAccess::OwnerOnly)?;
    match std::fs::symlink_metadata(&predecessor) {
        Ok(m) if m.is_file() && !is_reparse_or_symlink_meta(&m) && m.len() == raw.len() as u64 => {
            if std::fs::read(&predecessor)
                .map_err(|e| fail(format!("LEDGER_FAIL: read historical source: {e}"), 1))?
                != raw
            {
                return Err(fail(
                    "LEDGER_CORRUPT: historical source digest collision",
                    1,
                ));
            }
        }
        Ok(_) => return Err(fail("LEDGER_FAIL: unsafe historical ledger path", 1)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            crate::fs::write_atomic_bytes(&predecessor, raw)?
        }
        Err(e) => {
            return Err(fail(
                format!("LEDGER_FAIL: inspect historical source: {e}"),
                1,
            ))
        }
    }
    Ok(digest)
}

fn adapt_review_capacity(
    root: &Path,
    ledger_full: &Path,
    expected_base: &str,
    expected_target: &str,
    expected_proposal_sha256: &str,
) -> Result<(String, i32), B3Error> {
    let _lock = StateLockGuard::acquire(ledger_full.parent().unwrap_or(root), "LEDGER_FAIL")?;
    let first =
        capacity_proposal_observation(root, ledger_full, expected_base, expected_target, true)?;
    let second =
        capacity_proposal_observation(root, ledger_full, expected_base, expected_target, true)?;
    if first != second {
        return Err(fail(
            "LEDGER_STALE: adaptive capacity observation changed",
            2,
        ));
    }
    let pinned_sha = expected_proposal_sha256.trim().to_ascii_lowercase();
    if !pinned_sha.is_empty() && first.proposal_sha256 != pinned_sha {
        return Err(fail(
            "LEDGER_STALE: capacity proposal sha256 mismatch; rerun --action capacity-proposal",
            2,
        ));
    }
    let Some(cap) = first.eligible_cap else {
        return if first.unchanged {
            update_active_ledger_pointer(ledger_full)?;
            Ok((format!("LEDGER_CAPACITY_UNCHANGED: {}", first.message), 0))
        } else {
            Ok((first.message, 2))
        };
    };
    let transition_tag = first.transition_tag.unwrap_or("v1");
    let mut ledger = parse_review_ledger_text(&first.raw)?;
    let previous = ledger.meta["max_passes"].clone();
    let digest = sha256_bytes_hex(first.raw.as_bytes());
    ledger
        .meta
        .insert("max_passes".to_string(), cap.to_string());
    ledger
        .meta
        .insert("reconciled_from_sha256".to_string(), digest.clone());
    ledger.meta.insert(
        "adaptive_transition".to_string(),
        transition_tag.to_string(),
    );
    let rendered = serialize_review_ledger(&ledger)?;
    archive_ledger_source(root, ledger_full, first.raw.as_bytes())?;
    write_atomic_lf(ledger_full, &rendered)?;
    update_active_ledger_pointer(ledger_full)?;
    let spent = ledger.meta["passes_used"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid charges", 1))?;
    let remaining = cap - spent;
    let minimum = first.minimum_remaining;
    let mandatory_floor = spent.saturating_add(minimum);
    let slack = remaining - minimum;
    let new_mand_count = first.mandatory_transitions_used
        + usize::from(matches!(transition_tag, "mandatory_v1" | "mandatory_v2"));
    let remaining_deficit = (-slack).max(0);
    let adapt_action = if remaining_deficit > 0 {
        "RUN_CAPACITY_PROPOSAL"
    } else {
        "PROCEED_MANDATORY_REVIEWS"
    };
    Ok((format!("LEDGER_CAPACITY_ADAPTED: previous_cap={previous} new_cap={cap} spent={spent} remaining={remaining} minimum_remaining_charges={minimum} mandatory_floor={mandatory_floor} planning_reserve={} planning_slack={slack} remediation_ceiling={} remaining_deficit={remaining_deficit} transition_kind={transition_tag} mandatory_transitions_used={new_mand_count} available_action={adapt_action} historical_sha256={digest} applied=true gate_acceptance=NOT_EVALUATED", first.planning_reserve, first.remediation_ceiling), 0))
}

/// Repartition the existing review lineage; this never records a review or spends a pass.
/// A unit is reusable only if its exact canonical path set and native verification
/// fingerprint still agree with the authoritative inventory. The native inventory
/// has no complete consumer graph, so material tree changes invalidate all units.
fn reconcile_review_ledger(
    root: &Path,
    ledger_full: &Path,
    ledger_rel: &str,
    expected_base: &str,
    expected_target: &str,
    ignored: &[String],
) -> Result<(String, i32), B3Error> {
    if !ignored.is_empty() {
        return Err(fail("LEDGER_FAIL: reconcile requires unmasked scope", 1));
    }
    let resolved = resolve_config(Some(root), None, &[]);
    if let Some(err) = resolved.key_validation_error("review.bugbot") {
        return Err(fail(format!("LEDGER_FAIL: CONFIG_INVALID: {err}"), 2));
    }
    let cfg = resolved.config;
    // Match native Bugbot lock order: coordination root before ledger. Holding
    // the root lock serializes all snapshot writers while we inspect blockers.
    let coord_root = if cfg.review.bugbot != ReviewBugbotMode::Off {
        let dir = resolve_bugbot_coord_base_dir(ledger_full)?.join(".bugbot-coord");
        ensure_safe_coord_parent_dir(&dir, "Bugbot reconciliation directory")?;
        std::fs::create_dir_all(&dir).map_err(|e| {
            fail(
                format!("LEDGER_FAIL: create Bugbot coordination directory: {e}"),
                1,
            )
        })?;
        Some(dir)
    } else {
        None
    };
    let _coord_lock = coord_root
        .as_ref()
        .map(|dir| StateLockGuard::acquire(dir, "LEDGER_FAIL"))
        .transpose()?;
    let _lock = StateLockGuard::acquire(ledger_full.parent().unwrap_or(root), "LEDGER_FAIL")?;
    let mut ledger = parse_review_ledger(ledger_full)?;
    let raw = std::fs::read(ledger_full)
        .map_err(|e| fail(format!("LEDGER_FAIL: read reconciliation source: {e}"), 1))?;
    validate_reconciliation_history(root, ledger_full, &ledger, &raw, true)?;
    let before = serialize_review_ledger(&ledger)?;
    assert_no_bugbot_mode_downgrade(&ledger, cfg.review.bugbot)?;
    let base = ledger.meta["base_sha"].clone();
    let old_head = ledger.meta["head_sha"].clone();
    let target = ledger.meta["target_ref"].clone();
    // The caller must confirm the actual current integration base. Never adopt a
    // different base, switch targets, or implicitly reset a lineage.
    if expected_base.trim() != base
        || (!expected_target.trim().is_empty() && expected_target.trim() != target)
    {
        return Err(fail(
            "LEDGER_STALE: incompatible reconciliation base or target",
            2,
        ));
    }
    let repo_identity =
        sha256_bytes_hex(normalize_key_case(&canonical_display_path(root)).as_bytes());
    if ledger
        .meta
        .get("reconcile_repo_identity")
        .is_some_and(|v| v != &repo_identity)
    {
        return Err(fail(
            "LEDGER_STALE: reconciliation repository identity changed",
            2,
        ));
    }
    let target_commit = if target == "working_tree" {
        String::new()
    } else {
        if ledger.meta["target_sha"] != old_head {
            return Err(fail("LEDGER_CORRUPT: target/head identity mismatch", 1));
        }
        resolve_ledger_target_commit(root, &target)?
    };
    let live_head = if target_commit.is_empty() {
        assert_valid_git_rev(root, "HEAD", "commit", "LEDGER_FAIL", "HEAD")?
    } else {
        target_commit.clone()
    };
    if resolve_effective_merge_base(root, &base, &old_head)? != base
        || resolve_effective_merge_base(root, &base, &live_head)? != base
        || resolve_effective_merge_base(root, &old_head, &live_head)? != old_head
    {
        return Err(fail(
            "LEDGER_STALE: incompatible reconciliation ancestry or merge-base",
            2,
        ));
    }
    let cap = ledger.meta["max_passes"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid max_passes", 1))?;
    let spent = ledger.meta["passes_used"]
        .parse::<i64>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid passes_used", 1))?;
    let logged = ledger.pass_entries.last().map_or(0, |p| p.seq);
    let old_min = ledger
        .units
        .iter()
        .filter(|u| u.status == "REVIEWED")
        .count() as i64
        + i64::from(ledger.meta["cross_unit_status"] == "REVIEWED")
        + i64::from(ledger.meta.get("final_review_status").map(String::as_str) == Some("REVIEWED"));
    if cap <= 0
        || spent < old_min
        || logged > spent
        || (spent > cap && ledger.meta["budget_status"] != "EXHAUSTED")
    {
        return Err(fail(
            "LEDGER_CORRUPT: inconsistent reconciliation budget",
            1,
        ));
    }
    let concurrency = ledger.meta["max_concurrency"]
        .parse::<i32>()
        .map_err(|_| fail("LEDGER_CORRUPT: invalid max_concurrency", 1))?;
    if concurrency <= 0 {
        return Err(fail("LEDGER_CORRUPT: nonpositive max_concurrency", 1));
    }
    let inv = crate::guard::inventory::build_inventory_with_cfg(
        root,
        &base,
        &target_commit,
        ignored,
        concurrency,
        &cfg,
        "LEDGER_FAIL",
    )?;
    let inventory_stamp = format!("{inv:?}");
    if inv.is_empty {
        return Err(fail("LEDGER_FAIL: EMPTY_DIFF", 2));
    }
    if let Some(pe) = inv.partition_error {
        return Err(fail(pe, 2));
    }
    let live_scope = collect_scope_data(root, &base, &target_commit, ignored, "LEDGER_FAIL")?;
    let risk_noise = risk_bearing_noise_paths(&live_scope);
    let tracked = crate::guard::scope::tracked_review_and_risk_noise_paths(&live_scope);
    let tree_snap = RepoTreeSnapshot::build(root, &target_commit, ignored, None)?;
    let full_hash = tree_snap.scope_paths_tree_hash(root, &tracked, ignored)?;
    let mut snapshot = if target_commit.is_empty() {
        resolve_or_create_snapshot_sha(root, "LEDGER_FAIL")?
    } else {
        target_commit.clone()
    };
    let old_snapshot = ledger.meta["snapshot_sha"].clone();
    let snapshot_tree = assert_valid_git_rev(root, &snapshot, "tree", "LEDGER_FAIL", "snapshot")?;
    let old_snapshot_tree =
        if is_hex40(&old_snapshot) && try_rev_parse_commit(root, &old_snapshot)?.is_some() {
            Some(assert_valid_git_rev(
                root,
                &old_snapshot,
                "tree",
                "LEDGER_FAIL",
                "old snapshot",
            )?)
        } else {
            None
        };
    // A detached working-tree snapshot can have a different commit timestamp but
    // the same tree. Retain it on identical HEAD/tree so retries are idempotent.
    if old_head == live_head && old_snapshot_tree.as_deref() == Some(&snapshot_tree) {
        snapshot = old_snapshot.clone();
    }

    let old_size = ledger.meta["size_class"].clone();
    let old_risk_rank = risk_tier_rank(&ledger.meta["risk_level"])
        .ok_or_else(|| fail("LEDGER_CORRUPT: invalid risk level", 1))?;
    let live_risk_rank = risk_tier_rank(inv.risk_level).unwrap_or(4);
    let size = effective_size_label(&old_size, inv.size_class).to_string();
    let risk = effective_risk_label(old_risk_rank, live_risk_rank).to_string();
    let signals = merge_csv_unique(&ledger.meta["risk_signals"], &inv.risk_signals);
    let old_contracts: Vec<String> = split_csv_list(&ledger.meta["contract_files"])
        .into_iter()
        .filter(|p| p != "none")
        .collect();
    let contracts = merge_path_lists(&old_contracts, &inv.contract_files);
    let guidance = crate::guard::scope::derive_review_guidance(
        &size,
        &risk,
        &signals,
        &inv.review_files,
        &contracts,
        &inv.noise_files,
    );
    let policy_escalated = live_risk_rank > old_risk_rank
        || ledger.meta["recommended_specialists"] != inv.recommended_specialists
        || ledger.meta["l1_specialists"] != inv.l1_specialists
        || ledger.meta["l1_skip_rationale"] != inv.l1_skip_rationale
        || inv
            .contract_files
            .iter()
            .any(|p| !old_contracts.contains(p));

    let mut old_paths = HashSet::new();
    let mut reserved_ids: HashSet<String> = ledger
        .pass_entries
        .iter()
        .filter(|p| is_valid_unit_id_str(&p.scope))
        .map(|p| p.scope.clone())
        .collect();
    if let Some(ids) = ledger.meta.get("reconcile_reserved_units") {
        for id in split_csv_list(ids) {
            if !is_valid_unit_id_str(&id) {
                return Err(fail(
                    "LEDGER_CORRUPT: invalid reconciliation reserved unit",
                    1,
                ));
            }
            reserved_ids.insert(id);
        }
    }
    let mut old_sets = Vec::with_capacity(ledger.units.len());
    for old in &ledger.units {
        let paths = sort_ordinal(split_canonical_path_csv(&old.files_csv), false);
        if paths.is_empty()
            || paths.len() != old.files_cnt
            || paths.iter().any(|p| !old_paths.insert(p.clone()))
            || risk_tier_rank(&old.risk).is_none()
            || !matches!(
                old.status.as_str(),
                "PENDING" | "IN_PROGRESS" | "REVIEWED" | "INCOMPLETE" | "STALE" | "BLOCKED"
            )
        {
            return Err(fail(
                "LEDGER_CORRUPT: inconsistent original unit inventory",
                1,
            ));
        }
        reserved_ids.insert(old.unit_id.clone());
        old_sets.push(paths);
    }
    let mut rows = Vec::with_capacity(inv.units.len());
    let mut matched = HashSet::new();
    let mut unit_changed = false;
    for fresh in &inv.units {
        let paths = sort_ordinal(fresh.files.clone(), false);
        let old_idx = old_sets.iter().position(|p| *p == paths);
        let unit_id = if let Some(i) = old_idx {
            matched.insert(i);
            ledger.units[i].unit_id.clone()
        } else {
            let mut n = 1usize;
            loop {
                let id = format!("U{n:02}");
                if reserved_ids.insert(id.clone()) {
                    break id;
                }
                n += 1;
            }
        };
        let mut fp_paths = fresh.files.clone();
        fp_paths.extend(inv.contract_files.iter().cloned());
        fp_paths.extend(risk_noise.iter().cloned());
        let hash = tree_snap.scope_paths_tree_hash(root, &fp_paths, ignored)?;
        let mut row = LedgerUnit {
            unit_id,
            group: fresh.group.clone(),
            files_cnt: fresh.files_cnt,
            lines_cnt: fresh.lines_cnt,
            risk: fresh.risk.to_string(),
            specialists: "none".to_string(),
            rationale: "none".to_string(),
            status: "PENDING".to_string(),
            findings: "none".to_string(),
            verify_receipt: "none".to_string(),
            unit_tree_hash: hash,
            files_csv: fresh.files_csv.clone(),
        };
        if let Some(i) = old_idx {
            let old = &ledger.units[i];
            // A blocked or unresolved unit must never disappear or become approved
            // just because its paths were repartitioned or a file was deleted.
            row.findings = old.findings.clone();
            row.verify_receipt = old.verify_receipt.clone();
            row.status = old.status.clone();
            if old.unit_tree_hash != row.unit_tree_hash
                || old.risk != row.risk
                || old.lines_cnt != row.lines_cnt
            {
                unit_changed = true;
                if old.status != "BLOCKED" {
                    row.status = "STALE".to_string();
                }
            } else {
                row.specialists = old.specialists.clone();
                row.rationale = old.rationale.clone();
            }
        } else {
            unit_changed = true;
            // Prior receipt bindings remain explicit obligations on overlapping
            // repartitioned scopes; a fresh receipt must cover the entire new unit.
            if let Some(old) = ledger
                .units
                .iter()
                .enumerate()
                .filter(|(i, u)| {
                    u.verify_receipt != "none" && old_sets[*i].iter().any(|p| paths.contains(p))
                })
                .map(|(_, u)| u)
                .next()
            {
                row.verify_receipt = old.verify_receipt.clone();
            }
        }
        rows.push((row, old_idx));
    }
    let mut repartitioned = false;
    for (i, old) in ledger.units.iter().enumerate() {
        if !matched.contains(&i) {
            unit_changed = true;
            repartitioned = true;
            if old.status == "BLOCKED" || contains_unresolved_finding_word(&old.findings) {
                return Err(fail(
                    format!(
                        "LEDGER_BLOCKED: cannot map unresolved unit {} across repartition",
                        old.unit_id
                    ),
                    2,
                ));
            }
        }
    }
    if rows.iter().any(|(_, old_idx)| old_idx.is_none()) {
        repartitioned = true;
    }

    let policy_changed = ledger
        .meta
        .get("reconcile_policy_sha256")
        .is_some_and(|h| h != &sha256_bytes_hex(format!("{cfg:?}").as_bytes()));
    let independence_required = matches!(risk.as_str(), "HIGH" | "CRITICAL")
        || inv
            .units
            .iter()
            .any(|u| matches!(u.risk, "HIGH" | "CRITICAL"))
        || guidance.final_review_required
        || ledger
            .meta
            .get("final_review_status")
            .is_some_and(|s| s != "N_A");
    let snapshot_changed = old_snapshot_tree.as_deref() != Some(&snapshot_tree);
    let mut global_invalidation_reason: Option<&'static str> = None;
    macro_rules! set_global {
        ($reason:expr) => {
            if global_invalidation_reason.is_none() {
                global_invalidation_reason = Some($reason);
            }
        };
    }
    if policy_escalated {
        set_global!("policy_escalated");
    } else if repartitioned {
        set_global!("unit_repartitioned");
    } else if independence_required && ledger.meta["review_independence"] != "INDEPENDENT" {
        set_global!("independence_not_satisfied");
    } else if policy_changed {
        set_global!("policy_changed");
    } else if old_snapshot_tree.is_none() {
        set_global!("old_snapshot_unresolvable");
    } else if old_snapshot != old_head && !ledger.meta.contains_key("reconciled_from_sha256") {
        set_global!("legacy_unreconciled_snapshot");
    }
    let mut dependent_drift = global_invalidation_reason.is_some();
    if !dependent_drift {
        let historical = collect_scope_data(root, &base, &old_snapshot, ignored, "LEDGER_FAIL")?;
        let historical_paths: HashSet<String> = historical.review_files.into_iter().collect();
        if historical_paths != old_paths {
            dependent_drift = true;
            set_global!("historical_path_set_mismatch");
        }
    }
    if target_commit.is_empty()
        && !ledger.meta.contains_key("reconciled_from_sha256")
        && !ledger
            .meta
            .get("cross_unit_tree_hash")
            .is_some_and(|h| h == &full_hash && ledger.meta["cross_unit_status"] == "REVIEWED")
        && !ledger.meta.get("final_review_tree_hash").is_some_and(|h| {
            h == &full_hash
                && ledger.meta.get("final_review_status").map(String::as_str) == Some("REVIEWED")
        })
        && !(ledger.units.len() == 1 && ledger.units[0].unit_tree_hash == full_hash)
    {
        // Legacy working-tree snapshots record initialization, not a complete
        // dependency fingerprint at each review. No whole-scope witness -> stale.
        dependent_drift = true;
        set_global!("legacy_working_tree_unwitnessed");
    }
    // A fingerprint difference with identical snapshot trees may be index/working
    // tree drift. Consumer closure cannot be inferred in this case.
    if unit_changed && !snapshot_changed {
        dependent_drift = true;
        set_global!("unit_drift_on_same_tree");
    }
    let candidate_hash = tree_snap.bugbot_tree_hash(root, &tracked, ignored)?;
    let bound_scope_changed = [
        "cross_unit_tree_hash",
        "final_review_tree_hash",
        "specialist_tree_hash",
        "specialist_rationale_tree_hash",
    ]
    .iter()
    .any(|k| {
        ledger
            .meta
            .get(*k)
            .is_some_and(|h| is_hex40(h) && h != &full_hash)
    }) || ledger
        .meta
        .get("reconcile_candidate_hash")
        .is_some_and(|h| h != &candidate_hash);
    let material_change = old_head != live_head
        || snapshot_changed
        || unit_changed
        || size != old_size
        || policy_escalated
        || bound_scope_changed
        || dependent_drift
        || ledger
            .meta
            .get("reconcile_policy_sha256")
            .is_some_and(|h| h != &sha256_bytes_hex(format!("{cfg:?}").as_bytes()));
    if material_change {
        if ledger.meta.get("bugbot_status").map(String::as_str) == Some("dispatched") {
            return Err(fail(
                "LEDGER_INCOMPLETE: active Bugbot dispatch must be resolved before reconciliation",
                2,
            ));
        }
        if let Some(dir) = &coord_root {
            for entry in std::fs::read_dir(dir).map_err(|e| {
                fail(
                    format!("LEDGER_FAIL: inspect prior Bugbot coordination: {e}"),
                    1,
                )
            })? {
                let entry = entry.map_err(|e| {
                    fail(
                        format!("LEDGER_FAIL: inspect prior Bugbot coordination: {e}"),
                        1,
                    )
                })?;
                let name = entry.file_name();
                let Some(name) = name.to_str() else { continue };
                if name.len() != 32 || !name.bytes().all(|b| b.is_ascii_hexdigit()) {
                    continue;
                }
                ensure_safe_coord_parent_dir(&entry.path(), "prior Bugbot snapshot")?;
                if let Some(state) = read_bugbot_coord_state(&entry.path())? {
                    if state.base_sha == base
                        && (!state.blockers.is_empty() || state.status == "dispatched")
                    {
                        return Err(fail("LEDGER_BLOCKED: unresolved prior Bugbot coordination prevents candidate reconciliation", 2));
                    }
                }
            }
        }
    }
    if bound_scope_changed && !snapshot_changed {
        dependent_drift = true;
        set_global!("bound_scope_drift_on_same_tree");
    }
    if material_change
        && target_commit.is_empty()
        && repo_has_uncommitted_masking_changes(root, ignored, None)?
    {
        // The snapshot commit alone cannot prove index/worktree equivalence.
        dependent_drift = true;
        set_global!("working_tree_masking_changes");
    }

    // Option C (C2/C3): Selective invalidation when a clean committed snapshot changes AND
    // deterministic v1 dependency witnesses exist without any global invalidation trigger.
    let prior_witnesses: Option<std::collections::BTreeMap<String, String>> = if ledger
        .meta
        .get("reconcile_dep_witness_version")
        .map(String::as_str)
        == Some(reconcile_dep::WITNESS_VERSION)
        && ledger
            .meta
            .get("reconcile_dep_witness_snapshot")
            .map(String::as_str)
            == Some(old_snapshot.as_str())
    {
        ledger
            .meta
            .get("reconcile_unit_witnesses")
            .and_then(|raw_w| reconcile_dep::parse_unit_witnesses(raw_w).ok())
    } else {
        None
    };

    let mut delta_facts_opt: Option<reconcile_dep::DeltaFacts> = None;
    let mut new_witness_bundle: Option<reconcile_dep::SnapshotWitnessBundle> = None;
    let mut selective_active = false;
    if snapshot_changed && !dependent_drift {
        if target_commit.is_empty() {
            dependent_drift = true;
            set_global!("working_tree_unprovable");
        } else if prior_witnesses.is_none() {
            dependent_drift = true;
            set_global!("missing_dependency_proof");
        } else {
            let delta = reconcile_dep::inspect_git_delta_between(root, &old_snapshot, &snapshot)?;
            let risk_noise_changed = delta.changed_paths.iter().any(|p| {
                risk_noise.iter().any(|rn| rn == p)
                    || crate::guard::scope::is_risk_bearing_noise_file(p, None)
            });
            if delta.has_delete_or_rename {
                dependent_drift = true;
                set_global!("delete_or_rename");
            } else if delta.has_manifest_or_build {
                dependent_drift = true;
                set_global!("manifest_or_build_changed");
            } else if delta.has_shared_contract {
                dependent_drift = true;
                set_global!("shared_contract_changed");
            } else if delta.has_behavioral_instruction {
                dependent_drift = true;
                set_global!("behavioral_instruction_changed");
            } else if delta.has_macro_or_external_impl {
                dependent_drift = true;
                set_global!("changed_macro_or_external_impl");
            } else if risk_noise_changed {
                dependent_drift = true;
                set_global!("risk_noise_changed");
            } else {
                selective_active = true;
            }
            delta_facts_opt = Some(delta);
        }
    }

    // Always compute fresh v1 witnesses for clean committed snapshots so subsequent reconciles
    // benefit from deterministic selective invalidation (never retroactively altering legacy proof).
    if !target_commit.is_empty() && (snapshot_changed || prior_witnesses.is_none()) {
        let witness_inputs: Vec<(String, Vec<String>, String)> = rows
            .iter()
            .map(|(r, _)| {
                (
                    r.unit_id.clone(),
                    split_canonical_path_csv(&r.files_csv),
                    r.unit_tree_hash.clone(),
                )
            })
            .collect();
        new_witness_bundle = Some(reconcile_dep::compute_snapshot_witnesses(
            root,
            &snapshot,
            &witness_inputs,
        )?);
    }

    let mut reused = Vec::new();
    let mut invalidated = Vec::new();
    let mut directly_changed_units = Vec::new();
    let mut dependency_affected_units = Vec::new();
    let mut unknown_dependency_units = Vec::new();
    let mut invalidation_reasons = Vec::new();
    let mut refresh_receipts = Vec::new();
    let mut cache = HashMap::new();
    for (row, old_idx) in &mut rows {
        let mut unit_reason: Option<String> = None;
        if let Some(oi) = *old_idx {
            let old = &ledger.units[oi];
            let direct_mod = old.unit_tree_hash != row.unit_tree_hash
                || old.risk != row.risk
                || old.lines_cnt != row.lines_cnt;
            if direct_mod {
                directly_changed_units.push(row.unit_id.clone());
                unit_reason = Some("direct_change".to_string());
            } else if dependent_drift {
                if row.status != "BLOCKED" {
                    row.status = "STALE".to_string();
                }
                row.specialists = "none".to_string();
                row.rationale = "none".to_string();
                let gr = global_invalidation_reason.unwrap_or("global_drift");
                if gr == "missing_dependency_proof" || gr == "working_tree_unprovable" {
                    unknown_dependency_units.push(row.unit_id.clone());
                } else {
                    dependency_affected_units.push(row.unit_id.clone());
                }
                unit_reason = Some(gr.to_string());
            } else if selective_active {
                let old_w = prior_witnesses
                    .as_ref()
                    .and_then(|m| m.get(&row.unit_id))
                    .map(String::as_str);
                let new_w = new_witness_bundle
                    .as_ref()
                    .and_then(|b| b.unit_witnesses.get(&row.unit_id))
                    .map(String::as_str);
                let (can_reuse, dep_cat, reason_str) = match (old_w, new_w) {
                    (Some(ow), Some(nw))
                        if ow.starts_with("pure_doc:") && nw.starts_with("pure_doc:") =>
                    {
                        if ow == nw {
                            (true, 0u8, String::new())
                        } else {
                            (false, 1u8, "doc_closure_changed".to_string())
                        }
                    }
                    (Some(ow), Some(nw))
                        if ow.starts_with("rust_module:") && nw.starts_with("rust_module:") =>
                    {
                        let crate_root_changed = delta_facts_opt
                            .as_ref()
                            .is_some_and(|d| d.has_crate_root_change);
                        let non_rs_ref =
                            match (new_witness_bundle.as_ref(), delta_facts_opt.as_ref()) {
                                (Some(b), Some(d)) => {
                                    reconcile_dep::unit_references_changed_non_rs(
                                        b,
                                        &row.unit_id,
                                        &d.changed_non_rs_paths,
                                    )
                                }
                                _ => false,
                            };
                        if crate_root_changed {
                            (false, 1u8, "crate_root_changed".to_string())
                        } else if ow != nw {
                            (false, 1u8, "dep_closure_changed".to_string())
                        } else if non_rs_ref {
                            (false, 1u8, "referenced_asset_changed".to_string())
                        } else {
                            (true, 0u8, String::new())
                        }
                    }
                    (_, Some(nw)) if nw.starts_with("unknown:") => {
                        let r = nw.strip_prefix("unknown:").unwrap_or("unprovable");
                        (false, 2u8, format!("unknown_{r}"))
                    }
                    (Some(ow), _) if ow.starts_with("unknown:") => {
                        let r = ow.strip_prefix("unknown:").unwrap_or("unprovable");
                        (false, 2u8, format!("unknown_{r}"))
                    }
                    _ => (false, 2u8, "unknown_missing_unit_witness".to_string()),
                };
                if !can_reuse {
                    if row.status != "BLOCKED" {
                        row.status = "STALE".to_string();
                    }
                    row.specialists = "none".to_string();
                    row.rationale = "none".to_string();
                    if dep_cat == 1 {
                        dependency_affected_units.push(row.unit_id.clone());
                    } else {
                        unknown_dependency_units.push(row.unit_id.clone());
                    }
                    unit_reason = Some(reason_str);
                }
            }
        } else {
            directly_changed_units.push(row.unit_id.clone());
            unit_reason = Some("new_or_repartitioned_unit".to_string());
        }
        // An unchanged unit's review can remain usable even if its separately
        // bound verification receipt needs replacement. Keep the stale reference
        // (the native check must reject it); metadata-only refresh incurs no charge.
        if row.verify_receipt != "none"
            && validate_bound_verify_receipt(
                root,
                &row.verify_receipt,
                &row.unit_id,
                &row.files_csv,
                ignored,
                &target_commit,
                false,
                None,
                &mut cache,
            )
            .is_err()
        {
            refresh_receipts.push(row.unit_id.clone());
        }
        if row.status == "REVIEWED"
            && (contains_unresolved_finding_word(&row.findings) || !is_hex40(&row.unit_tree_hash))
        {
            return Err(fail(
                format!("LEDGER_CORRUPT: invalid reviewed unit {}", row.unit_id),
                1,
            ));
        }
        if old_idx.is_some() && row.status == "REVIEWED" {
            reused.push(row.unit_id.clone());
        } else {
            invalidated.push(row.unit_id.clone());
            if let Some(r) = unit_reason {
                invalidation_reasons.push(format!("{}:{r}", row.unit_id));
            } else {
                invalidation_reasons.push(format!(
                    "{}:prior_{}",
                    row.unit_id,
                    row.status.to_ascii_lowercase()
                ));
            }
        }
    }
    ledger.units = rows.into_iter().map(|(row, _)| row).collect();
    if let Some(ref bundle) = new_witness_bundle {
        ledger.meta.insert(
            "reconcile_dep_witness_version".to_string(),
            reconcile_dep::WITNESS_VERSION.to_string(),
        );
        ledger.meta.insert(
            "reconcile_dep_witness_snapshot".to_string(),
            bundle.snapshot_sha.clone(),
        );
        ledger.meta.insert(
            "reconcile_dep_witness_sha256".to_string(),
            bundle.witness_sha256.clone(),
        );
        ledger.meta.insert(
            "reconcile_unit_witnesses".to_string(),
            reconcile_dep::serialize_unit_witnesses(&bundle.unit_witnesses),
        );
    } else if target_commit.is_empty() {
        for k in [
            "reconcile_dep_witness_version",
            "reconcile_dep_witness_snapshot",
            "reconcile_dep_witness_sha256",
            "reconcile_unit_witnesses",
        ] {
            ledger.meta.remove(k);
        }
    }
    ledger
        .meta
        .insert("head_sha".to_string(), live_head.clone());
    if !target_commit.is_empty() {
        ledger
            .meta
            .insert("target_sha".to_string(), target_commit.clone());
    }
    ledger.meta.insert("snapshot_sha".to_string(), snapshot);
    ledger.meta.insert("size_class".to_string(), size.clone());
    ledger.meta.insert("risk_level".to_string(), risk.clone());
    ledger.meta.insert("risk_signals".to_string(), signals);
    ledger.meta.insert(
        "recommended_specialists".to_string(),
        inv.recommended_specialists,
    );
    ledger
        .meta
        .insert("l1_specialists".to_string(), inv.l1_specialists);
    ledger.meta.insert(
        "l1_skip_rationale".to_string(),
        inv.l1_skip_rationale.to_string(),
    );
    ledger.meta.insert(
        "contract_files".to_string(),
        if contracts.is_empty() {
            "none".to_string()
        } else {
            contracts.join(",")
        },
    );
    ledger.meta.insert(
        "generated_files".to_string(),
        if inv.generated_files.is_empty() {
            "none".to_string()
        } else {
            inv.generated_files.join(",")
        },
    );
    ledger
        .meta
        .insert("unit_count".to_string(), ledger.units.len().to_string());
    let need_cross = requires_cross_unit(&size, ledger.units.len());
    if ledger.meta["cross_unit_status"] != "BLOCKED" {
        if need_cross && (material_change || ledger.meta["cross_unit_status"] == "N_A") {
            ledger
                .meta
                .insert("cross_unit_status".to_string(), "STALE".to_string());
            ledger
                .meta
                .insert("cross_unit_tree_hash".to_string(), "none".to_string());
        } else if !need_cross && ledger.meta["cross_unit_status"] != "N_A" && material_change {
            // Existing explicit incomplete review obligations cannot be silently waived.
            ledger
                .meta
                .insert("cross_unit_status".to_string(), "STALE".to_string());
            ledger
                .meta
                .insert("cross_unit_tree_hash".to_string(), "none".to_string());
        }
    }
    let existing_final = ledger.meta.get("final_review_status").map(String::as_str);
    if existing_final != Some("BLOCKED")
        && (guidance.final_review_required || existing_final.is_some_and(|s| s != "N_A"))
        && (material_change || existing_final.is_none() || existing_final == Some("N_A"))
    {
        ledger
            .meta
            .insert("final_review_status".to_string(), "STALE".to_string());
        ledger
            .meta
            .insert("final_review_tree_hash".to_string(), "none".to_string());
    }
    if material_change {
        let required = matches!(size.as_str(), "L" | "XL" | "XXL")
            || matches!(risk.as_str(), "HIGH" | "CRITICAL")
            || guidance.final_review_required
            || ledger.meta.contains_key("behavioral_coverage");
        if required {
            let dims: Vec<String> = split_csv_list(&guidance.required_behavioral_dims)
                .into_iter()
                .filter(|d| d != "none")
                .map(|d| format!("{d}=UNVERIFIED"))
                .collect();
            if dims.is_empty() {
                ledger.meta.remove("behavioral_coverage");
            } else {
                ledger
                    .meta
                    .insert("behavioral_coverage".to_string(), dims.join(","));
            }
        }
        for name in [
            "reviewed_specialists",
            "specialist_tree_hash",
            "specialist_rationale",
            "specialist_rationale_tree_hash",
        ] {
            ledger.meta.remove(name);
        }
    }
    if ledger
        .meta
        .get("ledger_verify_receipt")
        .is_some_and(|r| r != "none")
    {
        let r = &ledger.meta["ledger_verify_receipt"];
        if validate_bound_verify_receipt(
            root,
            r,
            "ledger",
            &tracked.join(","),
            ignored,
            &target_commit,
            false,
            None,
            &mut cache,
        )
        .is_err()
        {
            refresh_receipts.push("LEDGER".to_string());
        }
    }
    // Keep all Bugbot metadata intact. Its native snapshot/base/head/tree check
    // rejects old results; the existing dispatch path accounts for supersession
    // and shared coordination. Reconciliation cannot spend or erase a dispatch.
    let bugbot_stale = cfg.review.bugbot == ReviewBugbotMode::Required
        && (ledger.meta.get("bugbot_status").map(String::as_str) != Some("completed")
            || material_change);
    let minimum = minimum_pending_review_charges(&ledger);
    let remaining = (cap - spent).max(0);
    let deficit = (minimum - remaining).max(0);
    let exhausted = ledger.meta["budget_status"] == "EXHAUSTED" || spent > cap;
    let reconcile_mode = if !snapshot_changed && !dependent_drift {
        "same_tree"
    } else if selective_active {
        "selective"
    } else {
        "conservative"
    };
    let join_or_none_vec = |v: &[String]| -> String {
        if v.is_empty() {
            "none".to_string()
        } else {
            v.join(",")
        }
    };
    let mut msg = format!(
        "LEDGER_RECONCILED: path={ledger_rel} size={old_size}->{size} risk={risk} reused={} invalidated={} receipt_refresh={} passes={spent}/{cap} remaining={remaining} minimum_remaining_charges={minimum} deficit={deficit} full_scope_hash={full_hash} reconcile_mode={reconcile_mode} directly_changed_units={} dependency_affected_units={} unknown_dependency_units={} global_invalidation_reason={} invalidation_reasons={}",
        join_or_none_vec(&reused),
        join_or_none_vec(&invalidated),
        join_or_none_vec(&refresh_receipts),
        join_or_none_vec(&directly_changed_units),
        join_or_none_vec(&dependency_affected_units),
        join_or_none_vec(&unknown_dependency_units),
        global_invalidation_reason.unwrap_or("none"),
        join_or_none_vec(&invalidation_reasons),
    );
    if cfg.review.bugbot != ReviewBugbotMode::Off {
        msg.push_str(if bugbot_stale {
            " bugbot_remaining=REQUIRED_OR_REUSED budget_scope=local_b3_lower_bound"
        } else {
            " budget_scope=local_b3_lower_bound"
        });
    }
    // Check the current target and inventory/fingerprints again immediately before
    // publishing. Native locking excludes competing ledger writers; moving Git
    // targets and dirty paths must not produce a mixed-candidate result.
    let live_head_again = if target_commit.is_empty() {
        assert_valid_git_rev(root, "HEAD", "commit", "LEDGER_FAIL", "HEAD")?
    } else {
        resolve_ledger_target_commit(root, &target)?
    };
    let again = collect_scope_data(root, &base, &target_commit, ignored, "LEDGER_FAIL")?;
    let tracked_again = crate::guard::scope::tracked_review_and_risk_noise_paths(&again);
    let snap_again = RepoTreeSnapshot::build(root, &target_commit, ignored, None)?;
    let hash_again = snap_again.scope_paths_tree_hash(root, &tracked_again, ignored)?;
    let candidate_again = snap_again.bugbot_tree_hash(root, &tracked_again, ignored)?;
    let live_config_again = resolve_config(Some(root), None, &[]);
    let inventory_again = crate::guard::inventory::build_inventory_with_cfg(
        root,
        &base,
        &target_commit,
        ignored,
        concurrency,
        &live_config_again.config,
        "LEDGER_FAIL",
    )?;
    if live_head_again != live_head
        || tracked_again != tracked
        || full_hash != hash_again
        || candidate_hash != candidate_again
        || live_config_again.config != cfg
        || live_config_again
            .key_validation_error("review.bugbot")
            .is_some()
        || format!("{inventory_again:?}") != inventory_stamp
    {
        return Err(fail(
            "LEDGER_STALE: candidate mutated during reconciliation; retry",
            2,
        ));
    }
    let digest = sha256_bytes_hex(&raw);
    let predecessor =
        ledger_full.with_file_name(format!("{}{digest}.md", ledger_history_prefix(ledger_full)));
    let pending_archive = predecessor.exists();
    if serialize_review_ledger(&ledger)? != before
        || !ledger.meta.contains_key("reconciled_from_sha256")
        || ledger.meta.get("reconcile_candidate_hash") != Some(&candidate_hash)
        || policy_changed
        || pending_archive
    {
        ledger
            .meta
            .insert("reconcile_repo_identity".to_string(), repo_identity);
        ledger
            .meta
            .insert("reconcile_candidate_hash".to_string(), candidate_hash);
        ledger.meta.insert(
            "reconcile_policy_sha256".to_string(),
            sha256_bytes_hex(format!("{cfg:?}").as_bytes()),
        );
        let mut ids: Vec<String> = reserved_ids.into_iter().collect();
        ids.sort();
        if !ids.is_empty() {
            ledger
                .meta
                .insert("reconcile_reserved_units".to_string(), ids.join(","));
        }
        ledger.meta.remove("adaptive_transition");
        ledger
            .meta
            .insert("reconciled_from_sha256".to_string(), digest.clone());
        let rendered = serialize_review_ledger(&ledger)?;
        archive_ledger_source(root, ledger_full, &raw)?;
        write_atomic_lf(ledger_full, &rendered)?;
        update_active_ledger_pointer(ledger_full)?;
        msg.push_str(&format!(" historical_sha256={digest}"));
    } else {
        if ledger.meta.contains_key("reconciled_from_sha256") {
            update_active_ledger_pointer(ledger_full)?;
        }
        msg.push_str(" unchanged=true");
    }
    let tier_cap = proposal_default_cap(&inventory_again, &cfg)?;
    let max_rem_cap = tier_cap.saturating_mul(2);
    let cap_fixed = ledger.meta.get("adaptive_origin").map(String::as_str) != Some("default")
        || ledger.meta.contains_key("adaptive_cap_restricted");
    let shared_bugbot_unknown = cfg.review.bugbot != ReviewBugbotMode::Off || coord_root.is_some();
    let rec_hist = inspect_reconciliation_history(
        root,
        ledger_full,
        &ledger,
        serialize_review_ledger(&ledger)?.as_bytes(),
        false,
    )
    .ok()
    .flatten();
    let rec_hist_count = rec_hist
        .as_ref()
        .map_or(0, |h| h.mandatory_transition_count);
    let (mandatory_plan_opt, mandatory_reason_opt) =
        if deficit > 0 && !cap_fixed && !exhausted && !shared_bugbot_unknown && tier_cap <= cap {
            if let Some(ref h) = rec_hist {
                match mandatory_v2_adaptive_eligibility(
                    root,
                    &ledger,
                    &inventory_again,
                    &cfg,
                    h.cap_restricted,
                    minimum,
                    &h.mandatory_candidate_hashes,
                    &h.prior_reconciled_candidates,
                    &h.prior_reconciled_trees,
                    h.last_reconcile_edge.as_ref(),
                    &h.last_mandatory_unresolved_keys,
                    h.consecutive_same_unresolved_mandatory_cycles,
                ) {
                    Ok((plan, reason, _)) => (plan, reason),
                    Err(_) => (None, Some("INELIGIBLE")),
                }
            } else {
                (None, Some("NO_MATERIAL_SCOPE_GROWTH"))
            }
        } else {
            (None, None)
        };
    let mandatory_eligible = mandatory_plan_opt.is_some();
    let plan_reserve = mandatory_plan_opt.map_or(0, |p| p.applied_reserve);
    let proposal_likely_eligible = deficit > 0
        && !cap_fixed
        && !exhausted
        && !shared_bugbot_unknown
        && (tier_cap > cap || mandatory_eligible);
    let diag = compute_capacity_diagnostics(
        &ledger,
        cap,
        spent,
        minimum,
        plan_reserve,
        max_rem_cap,
        rec_hist_count,
        reused.len(),
        invalidated.len(),
        shared_bugbot_unknown,
        proposal_likely_eligible,
        if proposal_likely_eligible {
            None
        } else {
            mandatory_reason_opt
        },
    );
    msg.push(' ');
    msg.push_str(&format!("mandatory_transitions_used={rec_hist_count} "));
    msg.push_str(&diag.format_compact(false));
    if deficit > 0 {
        let headroom_hint = if cap_fixed {
            "EXPLICIT_CAP_FIXED"
        } else if tier_cap > cap || mandatory_eligible {
            "CHECK_CAPACITY_PROPOSAL"
        } else {
            "NONE_WITHOUT_TIER_GROWTH"
        };
        msg.push_str(&format!(" adaptive_headroom={headroom_hint}"));
    }
    if exhausted {
        msg.push_str(" budget_status=EXHAUSTED");
    }
    let independence_blocked =
        independence_required && ledger.meta["review_independence"] == "SINGLE_AGENT_LIMIT";
    if independence_blocked {
        msg.push_str(" independence=SINGLE_AGENT_LIMIT");
    }
    Ok((
        msg,
        if exhausted || deficit > 0 || independence_blocked {
            2
        } else {
            0
        },
    ))
}

/// Extracts a structured finding key (`<ID>:<rest>`) when the prefix is an identifier token.
fn extract_structured_finding_key(entry: &str) -> Option<(String, &str)> {
    let trimmed = entry.trim();
    let (id, rest) = trimmed.split_once(':')?;
    let id_t = id.trim();
    if id_t.is_empty()
        || !id_t.as_bytes()[0].is_ascii_alphabetic()
        || !id_t
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    Some((id_t.to_ascii_uppercase(), rest.trim()))
}

/// Splits a structured finding payload (`<STATUS> [description]`) into `(status_upper, description)`.
fn split_finding_status_and_desc(rest: &str) -> (&'static str, &str) {
    const STATUS_TAGS: &[&str] = &[
        "VERIFIED_FIXED",
        "INVESTIGATING",
        "UNRESOLVED",
        "CONFIRMED",
        "WONT_FIX",
        "DISMISSED",
        "REOPENED",
        "BLOCKED",
        "WAIVED",
        "FIXED",
        "OPEN",
        "NEW",
    ];
    let trimmed = rest.trim();
    let up = trimmed.to_ascii_uppercase();
    for &tag in STATUS_TAGS {
        if up == tag {
            return (tag, "");
        }
        if up.starts_with(tag) {
            let after = &trimmed[tag.len()..];
            if let Some(first) = after.chars().next() {
                if first.is_whitespace() || first == ':' {
                    return (tag, after.trim_start_matches([':', ' ', '\t']));
                }
            }
        }
    }
    ("", trimmed)
}

fn normalize_finding_desc(desc: &str) -> String {
    let mut out = String::new();
    let mut prev_ws = true;
    for ch in desc.trim_start_matches([':', ' ', '\t']).trim_end().chars() {
        if ch.is_ascii_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch.to_ascii_lowercase());
            prev_ws = false;
        }
    }
    out
}

/// Returns true only when two normalized descriptions for the same local finding ID
/// represent the same defect: exact normalized match, or an unambiguous bare-ID
/// status update (`allow_bare_match == true`, i.e., at most one distinct non-empty
/// description exists for this ID in the current findings list).
fn finding_descs_match(a: &str, b: &str, allow_bare_match: bool) -> bool {
    a == b || (allow_bare_match && (a.is_empty() || b.is_empty()))
}

fn prev_fixed_matches_incoming(
    prev_all: Option<&std::collections::HashSet<String>>,
    prev_fixed: Option<&std::collections::HashSet<String>>,
    incoming_nonempty: Option<&std::collections::HashSet<String>>,
    desc_norm: &str,
) -> bool {
    let Some(p_fixed) = prev_fixed else {
        return false;
    };
    if p_fixed.is_empty() {
        return false;
    }
    if !desc_norm.is_empty() && p_fixed.contains(desc_norm) {
        return true;
    }
    // Bare-ID cross-match (either side empty) is allowed ONLY when `prev` had a single
    // unambiguous finding for this ID and it was fixed.
    let prev_single_fixed = prev_all.is_some_and(|all| all.len() == 1) && p_fixed.len() == 1;
    if !prev_single_fixed {
        return false;
    }
    let p_only = p_fixed.iter().next().map(String::as_str).unwrap_or("");
    let inc_count = incoming_nonempty.map_or(0, std::collections::HashSet::len);
    if desc_norm.is_empty() {
        inc_count == 0
            || (inc_count == 1
                && (p_only.is_empty() || incoming_nonempty.is_some_and(|s| s.contains(p_only))))
    } else {
        p_only.is_empty() && inc_count == 1
    }
}

fn split_finding_entries(raw: &str) -> (char, Vec<&str>) {
    let trimmed = raw.trim();
    if trimmed.contains(';') {
        (
            ';',
            trimmed
                .split(';')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect(),
        )
    } else {
        let comma_parts: Vec<&str> = trimmed
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        let structured_count = comma_parts
            .iter()
            .filter(|p| extract_structured_finding_key(p).is_some())
            .count();
        if structured_count >= 2 {
            (',', comma_parts)
        } else {
            (';', vec![trimmed])
        }
    }
}

fn entry_status_is_unresolved(st: &str, full_entry: &str) -> bool {
    if !st.is_empty() {
        matches!(
            st,
            "OPEN"
                | "FIXED"
                | "CONFIRMED"
                | "NEW"
                | "INVESTIGATING"
                | "REOPENED"
                | "UNRESOLVED"
                | "BLOCKED"
        )
    } else {
        contains_unresolved_finding_word(full_entry)
    }
}

/// Deduplicates structured `<ID>:<STATUS>` finding entries without silently dropping distinct
/// defects that share a local ID (R02), preserving fail-closed `SEC-W12-1` unresolved status
/// and automatically transitioning previously `FIXED` findings to `REOPENED` on regression (T025).
fn normalize_and_dedup_findings(prev: &str, incoming: &str) -> String {
    let inc = incoming.trim();
    if inc.eq_ignore_ascii_case("none") || inc.is_empty() {
        return inc.to_string();
    }
    let (sep, parts) = split_finding_entries(inc);
    if parts.is_empty()
        || !parts
            .iter()
            .any(|p| extract_structured_finding_key(p).is_some())
    {
        return inc.to_string();
    }

    let mut prev_all_descs: HashMap<String, std::collections::HashSet<String>> = HashMap::new();
    let mut prev_fixed_descs: HashMap<String, std::collections::HashSet<String>> = HashMap::new();
    let (_, prev_parts) = split_finding_entries(prev);
    for p in prev_parts {
        if let Some((k, rest)) = extract_structured_finding_key(p) {
            let (st, desc) = split_finding_status_and_desc(rest);
            let norm = normalize_finding_desc(desc);
            prev_all_descs
                .entry(k.clone())
                .or_default()
                .insert(norm.clone());
            if matches!(st, "FIXED" | "VERIFIED_FIXED") {
                prev_fixed_descs.entry(k).or_default().insert(norm);
            }
        }
    }

    // R07: Precompute distinct non-empty descriptions per ID across `incoming` so bare-ID
    // ambiguity detection is completely order-independent (bare-first, bare-middle, bare-last).
    let mut incoming_nonempty_descs: HashMap<String, std::collections::HashSet<String>> =
        HashMap::new();
    for part in &parts {
        if let Some((k, rest)) = extract_structured_finding_key(part) {
            let (_, desc) = split_finding_status_and_desc(rest);
            let norm = normalize_finding_desc(desc);
            if !norm.is_empty() {
                incoming_nonempty_descs.entry(k).or_default().insert(norm);
            }
        }
    }

    struct FindingEntry {
        id: Option<String>,
        status_tag: &'static str,
        desc_norm: String,
        text: String,
    }

    let mut entries: Vec<FindingEntry> = Vec::with_capacity(parts.len());
    for part in parts {
        if let Some((k, rest)) = extract_structured_finding_key(part) {
            let (st, desc) = split_finding_status_and_desc(rest);
            let desc_norm = normalize_finding_desc(desc);
            let inc_set = incoming_nonempty_descs.get(&k);
            let was_fixed = prev_fixed_matches_incoming(
                prev_all_descs.get(&k),
                prev_fixed_descs.get(&k),
                inc_set,
                &desc_norm,
            );
            let effective_st = if was_fixed && matches!(st, "OPEN" | "CONFIRMED" | "NEW") {
                "REOPENED"
            } else {
                st
            };
            let normalized_entry = if was_fixed && matches!(st, "OPEN" | "CONFIRMED" | "NEW") {
                let tail = &rest[st.len()..];
                format!("{k}:REOPENED{tail}")
            } else {
                format!("{k}:{rest}")
            };
            // R02-2: classify unresolved status from parsed status tag (not description words like "(new)").
            let incoming_unresolved = entry_status_is_unresolved(effective_st, &normalized_entry);
            let allow_bare_match = inc_set.map_or(true, |s| s.len() <= 1);

            let matched_idx = entries.iter().position(|e| {
                e.id.as_deref() == Some(k.as_str())
                    && finding_descs_match(&e.desc_norm, &desc_norm, allow_bare_match)
            });

            if let Some(idx) = matched_idx {
                // SEC-W12-1 & R02-2: fail closed — never let a resolved entry overwrite an
                // unresolved/reopened entry, and never downgrade REOPENED to OPEN/CONFIRMED/NEW.
                let existing_unresolved =
                    entry_status_is_unresolved(entries[idx].status_tag, &entries[idx].text);
                if existing_unresolved && !incoming_unresolved {
                    continue;
                }
                if entries[idx].status_tag == "REOPENED" && effective_st != "REOPENED" {
                    continue;
                }
                // Retain the richer description when updating status with an unambiguous bare entry.
                let keep_existing_desc = !entries[idx].desc_norm.is_empty() && desc_norm.is_empty();
                if !keep_existing_desc {
                    entries[idx].status_tag = effective_st;
                    entries[idx].desc_norm = desc_norm;
                    entries[idx].text = normalized_entry;
                } else {
                    let updated = extract_structured_finding_key(&entries[idx].text).and_then(
                        |(_, existing_rest)| {
                            let (existing_st, existing_desc) =
                                split_finding_status_and_desc(existing_rest);
                            let next_st = if !effective_st.is_empty() {
                                effective_st
                            } else {
                                existing_st
                            };
                            (!next_st.is_empty() && !existing_desc.is_empty())
                                .then(|| (next_st, format!("{k}:{next_st} {existing_desc}")))
                        },
                    );
                    if let Some((next_st, next_text)) = updated {
                        entries[idx].status_tag = next_st;
                        entries[idx].text = next_text;
                    }
                }
            } else {
                entries.push(FindingEntry {
                    id: Some(k),
                    status_tag: effective_st,
                    desc_norm,
                    text: normalized_entry,
                });
            }
        } else {
            entries.push(FindingEntry {
                id: None,
                status_tag: "",
                desc_norm: String::new(),
                text: part.to_string(),
            });
        }
    }

    let joiner = if sep == ';' { "; " } else { ", " };
    entries
        .into_iter()
        .map(|e| e.text)
        .collect::<Vec<_>>()
        .join(joiner)
}

#[allow(clippy::too_many_arguments)]
pub fn run(
    repo_root_raw: &str,
    action: &str,
    ledger_path: &str,
    base_sha_raw: &str,
    target_ref_raw: &str,
    ignore_dirty_paths: &str,
    max_concurrency: i32,
    max_passes: Option<i64>,
    unit_id: &str,
    status: &str,
    findings: &str,
    specialists: &str,
    rationale: &str,
    receipt_path: &str,
    cross_unit_status: &str,
    budget_status: &str,
    review_independence: &str,
    bugbot_status: &str,
    bugbot_scope: &str,
    bugbot_dispatch_id: &str,
    behavioral_coverage: &str,
    final_review_status: &str,
    passes_used: Option<i64>,
    force: bool,
) -> Result<(String, i32), B3Error> {
    run_with_idempotent(
        repo_root_raw,
        action,
        ledger_path,
        base_sha_raw,
        target_ref_raw,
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
        false,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn run_with_idempotent(
    repo_root_raw: &str,
    action: &str,
    ledger_path: &str,
    base_sha_raw: &str,
    target_ref_raw: &str,
    ignore_dirty_paths: &str,
    max_concurrency: i32,
    max_passes: Option<i64>,
    unit_id: &str,
    status: &str,
    findings: &str,
    specialists: &str,
    rationale: &str,
    receipt_path: &str,
    cross_unit_status: &str,
    budget_status: &str,
    review_independence: &str,
    bugbot_status: &str,
    bugbot_scope: &str,
    bugbot_dispatch_id: &str,
    behavioral_coverage: &str,
    final_review_status: &str,
    passes_used: Option<i64>,
    force: bool,
    idempotent: bool,
) -> Result<(String, i32), B3Error> {
    run_with_options(
        repo_root_raw,
        action,
        ledger_path,
        base_sha_raw,
        target_ref_raw,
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
        "",
    )
}

#[allow(clippy::too_many_arguments)]
pub fn run_with_options(
    repo_root_raw: &str,
    action: &str,
    ledger_path: &str,
    base_sha_raw: &str,
    target_ref_raw: &str,
    ignore_dirty_paths: &str,
    max_concurrency: i32,
    max_passes: Option<i64>,
    unit_id: &str,
    status: &str,
    findings: &str,
    specialists: &str,
    rationale: &str,
    receipt_path: &str,
    cross_unit_status: &str,
    budget_status: &str,
    review_independence: &str,
    bugbot_status: &str,
    bugbot_scope: &str,
    bugbot_dispatch_id: &str,
    behavioral_coverage: &str,
    final_review_status: &str,
    passes_used: Option<i64>,
    force: bool,
    idempotent: bool,
    proposal_sha256: &str,
) -> Result<(String, i32), B3Error> {
    let act = action.trim().to_ascii_lowercase();
    if !matches!(
        act.as_str(),
        "init" | "update" | "check" | "reconcile" | "capacity-proposal" | "adapt-capacity"
    ) {
        return Err(fail(
            "LEDGER_FAIL: --action must be init, update, check, reconcile, capacity-proposal, or adapt-capacity",
            1,
        ));
    }
    if idempotent && act != "update" {
        return Err(fail(
            "LEDGER_FAIL: --idempotent is only valid with --action update",
            1,
        ));
    }
    let proposal_sha_arg = proposal_sha256.trim().to_ascii_lowercase();
    if !proposal_sha_arg.is_empty() {
        if act != "adapt-capacity" {
            return Err(fail(
                "LEDGER_FAIL: --proposal-sha256 is only valid with --action adapt-capacity",
                1,
            ));
        }
        if !is_hex64(&proposal_sha_arg) {
            return Err(fail(
                "LEDGER_FAIL: invalid --proposal-sha256 (expected 64-char hex)",
                1,
            ));
        }
    }

    let bb_scope_arg = if !bugbot_scope.trim().is_empty() {
        let norm = bugbot_scope.trim().to_ascii_lowercase();
        if !is_valid_bugbot_scope(&norm) {
            return Err(fail(
                format!(
                    "LEDGER_FAIL: invalid --bugbot-scope '{norm}' (expected full_committed|full_working_tree|uncommitted|partial_unit)"
                ),
                1,
            ));
        }
        norm
    } else {
        String::new()
    };
    let bb_id_arg = if !bugbot_dispatch_id.trim().is_empty() {
        let norm = bugbot_dispatch_id.trim().to_ascii_lowercase();
        if !is_hex64(&norm) {
            return Err(fail(
                "LEDGER_FAIL: invalid --bugbot-dispatch-id (expected 64-char hex)",
                1,
            ));
        }
        norm
    } else {
        String::new()
    };

    let repo_root = normalize_repo_root(repo_root_raw)?;
    let Some((ledger_full, ledger_rel)) =
        resolve_artifact_path(&repo_root, ledger_path, ArtifactPurpose::ReviewLedger)
    else {
        return Err(fail("LEDGER_FAIL: invalid --ledger-path", 1));
    };
    if is_reconciliation_history_file(&ledger_full) {
        return Err(fail(
            "LEDGER_FAIL: archived ledger is historical evidence, not an active review target",
            2,
        ));
    }
    let _owner_locks = if matches!(
        act.as_str(),
        "init" | "update" | "reconcile" | "adapt-capacity"
    ) {
        let locks =
            super::paths::acquire_owner_publication_locks(&repo_root, &ledger_full, "LEDGER_FAIL")?;
        check_run_write_target(&repo_root, &ledger_full, RunWriteAccess::OwnerOnly)?;
        locks
    } else {
        None
    };
    let ignored = split_path_csv_checked(ignore_dirty_paths, "LEDGER_FAIL", true, None)?;

    if matches!(
        act.as_str(),
        "reconcile" | "capacity-proposal" | "adapt-capacity"
    ) {
        if force
            || max_passes.is_some()
            || passes_used.is_some()
            || max_concurrency != 0
            || (act != "reconcile" && !ignored.is_empty())
            || [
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
            ]
            .iter()
            .any(|s| !s.trim().is_empty())
        {
            return Err(fail(
                format!("LEDGER_FAIL: {act} cannot record reviews or modify budget/dispatch state"),
                1,
            ));
        }
        if act == "capacity-proposal" {
            return review_ledger_capacity_proposal(
                &repo_root,
                &ledger_full,
                base_sha_raw,
                target_ref_raw,
            );
        }
        if act == "adapt-capacity" {
            return adapt_review_capacity(
                &repo_root,
                &ledger_full,
                base_sha_raw,
                target_ref_raw,
                &proposal_sha_arg,
            );
        }
        return reconcile_review_ledger(
            &repo_root,
            &ledger_full,
            &ledger_rel,
            base_sha_raw,
            target_ref_raw,
            &ignored,
        );
    }
    if act == "init" {
        let resolved = resolve_config(Some(&repo_root), None, &[]);
        let adaptive_origin_known = resolved.layer_errors.is_empty()
            && !resolved
                .invalid_keys
                .keys()
                .any(|key| key.starts_with("review.") || key == "parallel.max_concurrency");
        if let Some(err) = resolved.key_validation_error("review.bugbot") {
            return Err(fail(format!("LEDGER_FAIL: CONFIG_INVALID: {err}"), 2));
        }
        let cfg = resolved.config;
        if cfg.review.bugbot == ReviewBugbotMode::Off
            && (!bb_scope_arg.is_empty() || !bb_id_arg.is_empty())
        {
            return Err(fail(
                "LEDGER_FAIL: cannot use --bugbot-scope or --bugbot-dispatch-id while review.bugbot is off",
                1,
            ));
        }
        if !bb_id_arg.is_empty() {
            return Err(fail(
                "LEDGER_FAIL: --bugbot-dispatch-id is only valid with --action update",
                1,
            ));
        }
        let max_concurrency =
            resolve_concurrency_with_config(max_concurrency, &cfg, "LEDGER_FAIL")?;
        if ledger_full.is_dir() {
            return Err(fail("LEDGER_FAIL: --ledger-path is a directory", 1));
        }
        if let Some(p) = ledger_full.parent() {
            std::fs::create_dir_all(p)
                .map_err(|e| fail(format!("LEDGER_FAIL: failed creating ledger dir: {e}"), 1))?;
        }
        let mut needed_init_snaps: Vec<String> = Vec::new();
        let (init_coord_dirs, _init_snap_locks, _ledger_lock) = {
            let mut acquired = None;
            for attempt in 0..4 {
                if ledger_full.is_file() {
                    if let Ok(l) = parse_review_ledger(&ledger_full) {
                        for sid in ledger_recorded_lock_snaps(&l) {
                            if !needed_init_snaps.contains(&sid) {
                                needed_init_snaps.push(sid);
                            }
                        }
                    }
                }
                let (cd_map, snap_locks) =
                    acquire_ordered_snap_locks(&ledger_full, &needed_init_snaps)?;
                let ledger_lock = StateLockGuard::acquire(
                    ledger_full.parent().unwrap_or(&repo_root),
                    "LEDGER_FAIL",
                )?;
                let post_snaps = if ledger_full.is_file() {
                    parse_review_ledger(&ledger_full)
                        .ok()
                        .map(|l| ledger_recorded_lock_snaps(&l))
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                if post_snaps.iter().all(|s| cd_map.contains_key(s)) {
                    acquired = Some((cd_map, snap_locks, ledger_lock));
                    break;
                }
                for sid in post_snaps {
                    if !needed_init_snaps.contains(&sid) {
                        needed_init_snaps.push(sid);
                    }
                }
                if attempt == 3 {
                    return Err(fail(
                        "LEDGER_STALE: concurrent ledger mutation during init; retry",
                        2,
                    ));
                }
            }
            acquired.expect("init lock loop breaks or returns")
        };
        if let Some(mp) = max_passes {
            if mp <= 0 {
                return Err(fail(
                    "LEDGER_FAIL: --max-passes must be a positive integer",
                    1,
                ));
            }
        }
        let ri_init = if !review_independence.trim().is_empty() {
            review_independence.trim().to_ascii_uppercase()
        } else {
            "UNKNOWN".to_string()
        };
        if !matches!(
            ri_init.as_str(),
            "UNKNOWN" | "INDEPENDENT" | "SINGLE_AGENT_LIMIT"
        ) {
            return Err(fail(
                format!("LEDGER_FAIL: invalid --review-independence '{ri_init}'"),
                1,
            ));
        }

        let scope_res = resolve_scope_target_and_base(
            &repo_root,
            target_ref_raw,
            base_sha_raw,
            &ignored,
            "LEDGER_FAIL",
            "commit",
        )?;
        let target_trim = scope_res.target_ref;
        let target_commit_sha = scope_res.target_commit_sha;
        let resolved_base = scope_res.base_sha;
        let head_sha = if !target_commit_sha.is_empty() {
            target_commit_sha.clone()
        } else {
            assert_valid_git_rev(&repo_root, "HEAD", "commit", "LEDGER_FAIL", "HEAD")?
        };

        let owner_key = normalize_key_case(&canonical_display_path(&ledger_full));
        let mut init_pending_coord: Vec<PendingCoordWrite> = Vec::new();
        let history_prefix = ledger_history_prefix(&ledger_full);
        let history_parent = ledger_full.parent().unwrap_or(&repo_root);
        let has_history = std::fs::read_dir(history_parent)
            .map_err(|e| {
                fail(
                    format!("LEDGER_FAIL: inspect reconciliation history: {e}"),
                    1,
                )
            })?
            .filter_map(Result::ok)
            .any(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| n.starts_with(&history_prefix) && n.ends_with(".md"))
            });
        if has_history {
            return Err(fail(
                "LEDGER_FAIL: cannot reset reconciled review lineage; restore active ledger",
                1,
            ));
        }
        if ledger_full.is_file() {
            let parsed_existing = parse_review_ledger(&ledger_full);
            if parsed_existing
                .as_ref()
                .is_ok_and(|l| l.meta.contains_key("reconciled_from_sha256"))
            {
                return Err(fail(
                    "LEDGER_FAIL: cannot reset reconciled review lineage; use --action reconcile",
                    1,
                ));
            }
            if !force {
                let Ok(existing_led) = parsed_existing else {
                    return Err(fail(
                        format!("LEDGER_CORRUPT: cannot overwrite corrupt ledger '{ledger_rel}' without --force"),
                        1,
                    ));
                };
                if existing_led.meta["base_sha"] == resolved_base {
                    assert_no_bugbot_mode_downgrade(&existing_led, cfg.review.bugbot)?;
                    let p_used: i64 = existing_led.meta["passes_used"].parse().unwrap_or(0);
                    let bb_disp: i64 = existing_led
                        .meta
                        .get("bugbot_dispatches")
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    let bb_active = existing_led
                        .meta
                        .get("bugbot_status")
                        .is_some_and(|s| !s.is_empty() && s != "not_run");
                    if p_used > 0
                        || bb_disp > 0
                        || bb_active
                        || existing_led.meta["budget_status"] == "EXHAUSTED"
                        || existing_led.meta["review_independence"] == "SINGLE_AGENT_LIMIT"
                    {
                        return Err(fail(
                            format!("LEDGER_FAIL: cannot reset active ledger '{ledger_rel}' on same base_sha without --force"),
                            1,
                        ));
                    }
                }
            } else if let Ok(ref existing_led) = parsed_existing {
                if existing_led.meta["base_sha"] == resolved_base {
                    assert_no_bugbot_mode_downgrade(existing_led, cfg.review.bugbot)?;
                }
                if existing_led.meta["base_sha"] == resolved_base
                    && existing_led.meta["review_independence"] == "SINGLE_AGENT_LIMIT"
                    && !review_independence
                        .trim()
                        .eq_ignore_ascii_case("SINGLE_AGENT_LIMIT")
                {
                    return Err(fail(
                        "LEDGER_FAIL: cannot clear SINGLE_AGENT_LIMIT via init --force on same base_sha",
                        1,
                    ));
                }
                let old_p: i64 = existing_led.meta["passes_used"].parse().unwrap_or(0);
                let old_m: i64 = existing_led.meta["max_passes"].parse().unwrap_or(0);
                let old_exh = existing_led.meta["budget_status"] == "EXHAUSTED"
                    || (old_m > 0 && old_p.saturating_add(1) >= old_m);
                for sid in ledger_recorded_lock_snaps(existing_led) {
                    if let Some(cd) = init_coord_dirs.get(&sid) {
                        queue_supersede_coord_dispatch(
                            cd,
                            &owner_key,
                            "",
                            old_m,
                            old_exh,
                            &mut init_pending_coord,
                        )?;
                    }
                }
            } else if !review_independence
                .trim()
                .eq_ignore_ascii_case("SINGLE_AGENT_LIMIT")
                || cfg.review.bugbot != ReviewBugbotMode::Required
            {
                let ex_meta = std::fs::symlink_metadata(&ledger_full)
                    .map_err(|e| fail(format!("LEDGER_FAIL: stat existing ledger: {e}"), 1))?;
                if is_reparse_or_symlink_meta(&ex_meta) || !ex_meta.is_file() {
                    return Err(fail(
                        "LEDGER_FAIL: existing ledger is not a regular non-link file",
                        1,
                    ));
                }
                if ex_meta.len() > 2 * 1024 * 1024 {
                    return Err(fail("LEDGER_FAIL: existing ledger exceeds 2 MiB", 1));
                }
                let raw_existing = std::fs::read_to_string(&ledger_full)
                    .map_err(|e| fail(format!("LEDGER_FAIL: read existing ledger: {e}"), 1))?;
                let mut has_sal = false;
                let mut existing_bb_mode: Option<ReviewBugbotMode> = None;
                let mut existing_base: Option<&str> = None;
                for ln in raw_existing.lines() {
                    if let Some((k, v)) = ln.split_once('=') {
                        let kt = k.trim();
                        let vt = v.trim();
                        if kt == "review_independence"
                            && vt.eq_ignore_ascii_case("SINGLE_AGENT_LIMIT")
                        {
                            has_sal = true;
                        } else if kt == "bugbot_mode" && existing_bb_mode.is_none() {
                            existing_bb_mode = ReviewBugbotMode::parse(vt);
                        } else if kt == "base_sha" && is_hex40(vt) && existing_base.is_none() {
                            existing_base = Some(vt);
                        }
                    }
                }
                let same_or_unknown_base = existing_base.map_or(true, |b| b == resolved_base);
                if same_or_unknown_base {
                    if existing_bb_mode == Some(ReviewBugbotMode::Required)
                        && cfg.review.bugbot != ReviewBugbotMode::Required
                    {
                        return Err(fail(
                            format!(
                                "LEDGER_STALE: ledger bugbot_mode=required invalidated by live config ({})",
                                cfg.review.bugbot.as_str()
                            ),
                            2,
                        ));
                    }
                    if existing_bb_mode == Some(ReviewBugbotMode::Auto)
                        && cfg.review.bugbot == ReviewBugbotMode::Off
                    {
                        return Err(fail(
                            "LEDGER_STALE: ledger bugbot_mode=auto invalidated by live config (off)",
                            2,
                        ));
                    }
                    if has_sal
                        && !review_independence
                            .trim()
                            .eq_ignore_ascii_case("SINGLE_AGENT_LIMIT")
                    {
                        return Err(fail(
                            "LEDGER_FAIL: cannot clear SINGLE_AGENT_LIMIT via init --force on same base_sha",
                            1,
                        ));
                    }
                }
            }
        }

        let inv = crate::guard::inventory::build_inventory_with_cfg(
            &repo_root,
            &resolved_base,
            &target_commit_sha,
            &ignored,
            max_concurrency,
            &cfg,
            "LEDGER_FAIL",
        )?;
        if inv.is_empty {
            return Err(fail("LEDGER_FAIL: EMPTY_DIFF", 2));
        }
        if let Some(pe) = inv.partition_error {
            return Err(fail(pe, 2));
        }
        let initial_inventory_sha256 = adaptive_inventory_sha256(&inv);
        let effective_max_passes = max_passes.unwrap_or_else(|| {
            get_default_max_passes_with(
                inv.size_class,
                inv.units.len(),
                cfg.review.max_iterations as i64,
            )
        });

        let snap_sha = if !target_commit_sha.is_empty() {
            target_commit_sha.clone()
        } else {
            resolve_or_create_snapshot_sha(&repo_root, "LEDGER_FAIL")?
        };

        let init_scope_opt = if inv.noise_files.is_empty() {
            None
        } else {
            Some(collect_scope_data(
                &repo_root,
                &resolved_base,
                &target_commit_sha,
                &ignored,
                "LEDGER_FAIL",
            )?)
        };
        let init_risk_noise = init_scope_opt
            .as_ref()
            .map(risk_bearing_noise_paths)
            .unwrap_or_default();
        let tree_snap = RepoTreeSnapshot::build(&repo_root, &target_commit_sha, &ignored, None)?;
        let mut unit_rows = Vec::with_capacity(inv.units.len());
        for u in &inv.units {
            let mut fp_paths = u.files.clone();
            fp_paths.extend(inv.contract_files.iter().cloned());
            fp_paths.extend(init_risk_noise.iter().cloned());
            let u_hash = tree_snap.scope_paths_tree_hash(&repo_root, &fp_paths, &ignored)?;
            unit_rows.push(LedgerUnit {
                unit_id: u.unit_id.clone(),
                group: u.group.clone(),
                files_cnt: u.files_cnt,
                lines_cnt: u.lines_cnt,
                risk: u.risk.to_string(),
                specialists: "none".to_string(),
                rationale: "none".to_string(),
                status: "PENDING".to_string(),
                findings: "none".to_string(),
                verify_receipt: "none".to_string(),
                unit_tree_hash: u_hash,
                files_csv: u.files_csv.clone(),
            });
        }

        let need_cross = requires_cross_unit(inv.size_class, unit_rows.len());
        let cross_status = if need_cross { "PENDING" } else { "N_A" };
        let cross_hash = if need_cross {
            let cu_tracked = if let Some(ref sc_init) = init_scope_opt {
                crate::guard::scope::tracked_review_and_risk_noise_paths(sc_init)
            } else {
                inv.review_files.clone()
            };
            let cross_paths = cross_unit_scope_paths(&cu_tracked);
            tree_snap.scope_paths_tree_hash(&repo_root, cross_paths, &ignored)?
        } else {
            "none".to_string()
        };

        let mut meta = HashMap::new();
        meta.insert("schema".to_string(), "b3-review-ledger-v1".to_string());
        meta.insert("base_sha".to_string(), resolved_base);
        meta.insert("head_sha".to_string(), head_sha);
        meta.insert(
            "target_ref".to_string(),
            if target_trim.is_empty() {
                "working_tree".to_string()
            } else {
                target_trim
            },
        );
        meta.insert(
            "target_sha".to_string(),
            if target_commit_sha.is_empty() {
                "none".to_string()
            } else {
                target_commit_sha.clone()
            },
        );
        meta.insert("snapshot_sha".to_string(), snap_sha.clone());
        meta.insert("size_class".to_string(), inv.size_class.to_string());
        meta.insert("risk_level".to_string(), inv.risk_level.to_string());
        meta.insert("risk_signals".to_string(), inv.risk_signals);
        meta.insert(
            "recommended_specialists".to_string(),
            inv.recommended_specialists,
        );
        meta.insert("l1_specialists".to_string(), inv.l1_specialists);
        meta.insert(
            "l1_skip_rationale".to_string(),
            inv.l1_skip_rationale.to_string(),
        );
        meta.insert(
            "contract_files".to_string(),
            if inv.contract_files.is_empty() {
                "none".to_string()
            } else {
                inv.contract_files.join(",")
            },
        );
        meta.insert(
            "generated_files".to_string(),
            if inv.generated_files.is_empty() {
                "none".to_string()
            } else {
                inv.generated_files.join(",")
            },
        );
        meta.insert(
            "max_concurrency".to_string(),
            inv.max_concurrency.to_string(),
        );
        meta.insert("max_passes".to_string(), effective_max_passes.to_string());
        // Reinitializing an existing ledger is governed by the legacy init
        // contract, never evidence of a fresh default adaptive-budget lineage.
        let explicit_adaptive_restriction = max_passes.is_some() || ledger_full.exists();
        if adaptive_origin_known {
            meta.insert(
                "adaptive_origin".to_string(),
                if explicit_adaptive_restriction {
                    "explicit"
                } else {
                    "default"
                }
                .to_string(),
            );
            meta.insert(
                "adaptive_policy_sha256".to_string(),
                adaptive_policy_sha256(&cfg),
            );
            meta.insert(
                "adaptive_policy_values".to_string(),
                adaptive_policy_values(&cfg),
            );
            meta.insert("adaptive_origin_head".to_string(), meta["head_sha"].clone());
            meta.insert("adaptive_origin_snapshot".to_string(), snap_sha.clone());
            meta.insert(
                "adaptive_origin_inventory_sha256".to_string(),
                initial_inventory_sha256,
            );
            meta.insert(
                "adaptive_origin_repo_identity".to_string(),
                sha256_bytes_hex(
                    normalize_key_case(&canonical_display_path(&repo_root)).as_bytes(),
                ),
            );
            meta.insert("adaptive_origin_base".to_string(), meta["base_sha"].clone());
            meta.insert(
                "adaptive_origin_target".to_string(),
                meta["target_ref"].clone(),
            );
        }
        if explicit_adaptive_restriction {
            meta.insert("adaptive_cap_restricted".to_string(), "true".to_string());
        }
        meta.insert("passes_used".to_string(), "0".to_string());
        meta.insert("budget_status".to_string(), "OK".to_string());
        meta.insert("review_independence".to_string(), ri_init);
        meta.insert("cross_unit_status".to_string(), cross_status.to_string());
        meta.insert("cross_unit_tree_hash".to_string(), cross_hash);
        let bc_init = behavioral_coverage.trim();
        if !bc_init.is_empty() {
            validate_ledger_single_line("--behavioral-coverage", bc_init)?;
            let _ = parse_behavioral_coverage_entries(bc_init)
                .map_err(|e| fail(format!("LEDGER_FAIL: {e}"), 1))?;
            meta.insert("behavioral_coverage".to_string(), bc_init.to_string());
        } else if (matches!(inv.size_class, "L" | "XL" | "XXL")
            || matches!(inv.risk_level, "HIGH" | "CRITICAL")
            || inv.final_review_required)
            && inv.required_behavioral_dims != "none"
        {
            // Materialize outstanding mandatory coverage rather than letting
            // an absent optional CLI field appear to waive live obligations.
            let pending = split_csv_list(&inv.required_behavioral_dims)
                .into_iter()
                .map(|d| format!("{d}=UNVERIFIED"))
                .collect::<Vec<_>>()
                .join(",");
            meta.insert("behavioral_coverage".to_string(), pending);
        }
        let fr_init = final_review_status.trim().to_ascii_uppercase();
        if !fr_init.is_empty() {
            if !is_valid_final_review_status(&fr_init) || fr_init == "REVIEWED" {
                return Err(fail(
                    format!("LEDGER_FAIL: invalid initial --final-review-status '{fr_init}' (expected N_A|PENDING|INCOMPLETE|STALE|BLOCKED)"),
                    1,
                ));
            }
            meta.insert("final_review_status".to_string(), fr_init);
            meta.insert("final_review_tree_hash".to_string(), "none".to_string());
        } else if inv.final_review_required {
            meta.insert("final_review_status".to_string(), "PENDING".to_string());
            meta.insert("final_review_tree_hash".to_string(), "none".to_string());
        }
        if cfg.review.bugbot != ReviewBugbotMode::Off {
            let init_target_ref = meta["target_ref"].clone();
            let init_bb_scope = if !bb_scope_arg.is_empty() {
                validate_bugbot_scope_for_target(
                    &repo_root,
                    &init_target_ref,
                    &target_commit_sha,
                    &meta["base_sha"],
                    &bb_scope_arg,
                    &ignored,
                    None,
                    false,
                )?;
                bb_scope_arg.clone()
            } else {
                default_bugbot_scope(&init_target_ref).to_string()
            };
            meta.insert(
                "bugbot_mode".to_string(),
                cfg.review.bugbot.as_str().to_string(),
            );
            meta.insert("bugbot_status".to_string(), "not_run".to_string());
            meta.insert("bugbot_tree_hash".to_string(), "none".to_string());
            meta.insert("bugbot_scope".to_string(), init_bb_scope);
            meta.insert("bugbot_snapshot_id".to_string(), "none".to_string());
            meta.insert("bugbot_dispatch_id".to_string(), "none".to_string());
            meta.insert("bugbot_attempt_seq".to_string(), "0".to_string());
            meta.insert("bugbot_epoch".to_string(), generate_bugbot_epoch());
            meta.insert("bugbot_base_sha".to_string(), "none".to_string());
            meta.insert("bugbot_head_sha".to_string(), "none".to_string());
            meta.insert("bugbot_dispatches".to_string(), "0".to_string());
            meta.insert("bugbot_dispatched_at".to_string(), "0".to_string());
        }
        meta.insert("unit_count".to_string(), unit_rows.len().to_string());
        if !target_commit_sha.is_empty() {
            let witness_inputs: Vec<(String, Vec<String>, String)> = unit_rows
                .iter()
                .map(|r| {
                    (
                        r.unit_id.clone(),
                        split_canonical_path_csv(&r.files_csv),
                        r.unit_tree_hash.clone(),
                    )
                })
                .collect();
            let wb = reconcile_dep::compute_snapshot_witnesses(
                &repo_root,
                &target_commit_sha,
                &witness_inputs,
            )?;
            meta.insert(
                "reconcile_dep_witness_version".to_string(),
                reconcile_dep::WITNESS_VERSION.to_string(),
            );
            meta.insert(
                "reconcile_dep_witness_snapshot".to_string(),
                wb.snapshot_sha,
            );
            meta.insert(
                "reconcile_dep_witness_sha256".to_string(),
                wb.witness_sha256,
            );
            meta.insert(
                "reconcile_unit_witnesses".to_string(),
                reconcile_dep::serialize_unit_witnesses(&wb.unit_witnesses),
            );
        }

        let ledger = ReviewLedger {
            meta,
            units: unit_rows,
            pass_entries: Vec::new(),
            verified_receipts: Vec::new(),
        };
        let rendered = serialize_review_ledger(&ledger)?;
        flush_pending_coord_writes(init_pending_coord, false, 0)?;
        write_atomic_lf(&ledger_full, &rendered)?;
        update_active_ledger_pointer(&ledger_full)?;
        return Ok((
            format!(
                "LEDGER_INIT: path={ledger_rel} size={} risk={} units={} max_passes={effective_max_passes} snapshot={snap_sha}",
                inv.size_class,
                inv.risk_level,
                ledger.units.len()
            ),
            0,
        ));
    }

    if !ledger_full.is_file() {
        return Err(fail(format!("LEDGER_MISSING: {ledger_rel}"), 1));
    }

    if act == "update" {
        let resolved_upd = resolve_config(Some(&repo_root), None, &[]);
        if let Some(err) = resolved_upd.key_validation_error("review.bugbot") {
            return Err(fail(format!("LEDGER_FAIL: CONFIG_INVALID: {err}"), 2));
        }
        let cfg_upd = resolved_upd.config;
        let bb_val_pre = if !bugbot_status.trim().is_empty() {
            let norm = bugbot_status.trim().to_ascii_lowercase();
            if !matches!(
                norm.as_str(),
                "not_run" | "dispatched" | "completed" | "unavailable" | "incomplete" | "failed"
            ) {
                return Err(fail(
                    format!("LEDGER_FAIL: invalid --bugbot-status '{norm}'"),
                    1,
                ));
            }
            norm
        } else {
            String::new()
        };
        let need_coord_lock_for_review_sync = bb_val_pre.is_empty()
            && (!unit_id.trim().is_empty()
                || !cross_unit_status.trim().is_empty()
                || !final_review_status.trim().is_empty()
                || !specialists.trim().is_empty()
                || !rationale.trim().is_empty()
                || !review_independence.trim().is_empty()
                || passes_used.is_some());
        let compute_live_snap = |led: &ReviewLedger| -> Result<String, B3Error> {
            let tref = led.meta["target_ref"].as_str();
            let tcommit = if tref != "working_tree" {
                resolve_ledger_target_commit(&repo_root, tref)?
            } else {
                String::new()
            };
            let bb_sc = if !bb_scope_arg.is_empty() {
                bb_scope_arg.clone()
            } else {
                led.meta
                    .get("bugbot_scope")
                    .cloned()
                    .unwrap_or_else(|| default_bugbot_scope(tref).to_string())
            };
            let ls = collect_scope_data(
                &repo_root,
                &led.meta["base_sha"],
                &tcommit,
                &ignored,
                "LEDGER_FAIL",
            )?;
            let trk = crate::guard::scope::tracked_review_and_risk_noise_paths(&ls);
            let ts = RepoTreeSnapshot::build(&repo_root, &tcommit, &ignored, None)?;
            let bbh = ts.bugbot_tree_hash(&repo_root, &trk, &ignored)?;
            let hd = if !tcommit.is_empty() {
                tcommit
            } else {
                assert_valid_git_rev(&repo_root, "HEAD", "commit", "LEDGER_FAIL", "HEAD")?
            };
            let mb = resolve_effective_merge_base(&repo_root, &led.meta["base_sha"], &hd)?;
            Ok(compute_bugbot_snapshot_id(
                &repo_root,
                &led.meta["base_sha"],
                &mb,
                tref,
                &hd,
                &bbh,
                &bb_sc,
                cfg_upd.review.bugbot,
            ))
        };
        let (locked_coord_dirs, _snap_locks, _ledger_lock, mut ledger) = if !bb_val_pre.is_empty()
            || need_coord_lock_for_review_sync
        {
            let mut needed_snaps: Vec<String> = Vec::new();
            let mut acquired = None;
            for attempt in 0..4 {
                let pre_led = parse_review_ledger(&ledger_full)?;
                assert_no_bugbot_mode_downgrade(&pre_led, cfg_upd.review.bugbot)?;
                if !bb_val_pre.is_empty() {
                    if cfg_upd.review.bugbot == ReviewBugbotMode::Off {
                        return Err(fail(
                            "LEDGER_FAIL: cannot record --bugbot-status while review.bugbot is off",
                            1,
                        ));
                    }
                    for sid in ledger_recorded_lock_snaps(&pre_led) {
                        if !needed_snaps.contains(&sid) {
                            needed_snaps.push(sid);
                        }
                    }
                } else if cfg_upd.review.bugbot != ReviewBugbotMode::Off {
                    for sid in ledger_recorded_lock_snaps(&pre_led) {
                        if !needed_snaps.contains(&sid) {
                            needed_snaps.push(sid);
                        }
                    }
                }
                let mut pre_live_opt: Option<String> = None;
                let check_live_snap = cfg_upd.review.bugbot != ReviewBugbotMode::Off
                    && (!bb_val_pre.is_empty() || need_coord_lock_for_review_sync);
                if check_live_snap {
                    let pre_live = compute_live_snap(&pre_led)?;
                    if (bb_val_pre == "dispatched"
                        || find_bugbot_coord_dir_readonly(&ledger_full, &pre_live)?.is_some())
                        && !needed_snaps.contains(&pre_live)
                    {
                        needed_snaps.push(pre_live.clone());
                    }
                    pre_live_opt = Some(pre_live);
                }
                let (cd_map, snap_locks) = acquire_ordered_snap_locks(&ledger_full, &needed_snaps)?;
                let ledger_lock = StateLockGuard::acquire(
                    ledger_full.parent().unwrap_or(&repo_root),
                    "LEDGER_FAIL",
                )?;
                let locked_led = parse_review_ledger(&ledger_full)?;
                assert_no_bugbot_mode_downgrade(&locked_led, cfg_upd.review.bugbot)?;
                let need_post_snaps =
                    !bb_val_pre.is_empty() || cfg_upd.review.bugbot != ReviewBugbotMode::Off;
                let mut missing_post = Vec::new();
                if need_post_snaps {
                    for sid in ledger_recorded_lock_snaps(&locked_led) {
                        if !cd_map.contains_key(&sid) && !missing_post.contains(&sid) {
                            missing_post.push(sid);
                        }
                    }
                    if check_live_snap {
                        let live_meta_changed = locked_led.meta.get("base_sha")
                            != pre_led.meta.get("base_sha")
                            || locked_led.meta.get("target_ref") != pre_led.meta.get("target_ref")
                            || locked_led.meta.get("bugbot_scope")
                                != pre_led.meta.get("bugbot_scope");
                        let post_live = match (live_meta_changed, pre_live_opt) {
                            (false, Some(pl)) => pl,
                            _ => compute_live_snap(&locked_led)?,
                        };
                        if (bb_val_pre == "dispatched"
                            || find_bugbot_coord_dir_readonly(&ledger_full, &post_live)?.is_some())
                            && !cd_map.contains_key(&post_live)
                            && !missing_post.contains(&post_live)
                        {
                            missing_post.push(post_live);
                        }
                    }
                }
                if missing_post.is_empty() {
                    acquired = Some((cd_map, snap_locks, ledger_lock, locked_led));
                    break;
                }
                for sid in missing_post {
                    if !needed_snaps.contains(&sid) {
                        needed_snaps.push(sid);
                    }
                }
                if attempt == 3 {
                    return Err(fail(
                        "LEDGER_STALE: concurrent ledger mutation during Bugbot update; retry",
                        2,
                    ));
                }
            }
            acquired.expect("update lock loop breaks or returns")
        } else {
            let ledger_lock =
                StateLockGuard::acquire(ledger_full.parent().unwrap_or(&repo_root), "LEDGER_FAIL")?;
            let locked_led = parse_review_ledger(&ledger_full)?;
            assert_no_bugbot_mode_downgrade(&locked_led, cfg_upd.review.bugbot)?;
            (HashMap::new(), Vec::new(), ledger_lock, locked_led)
        };
        let owner_key = normalize_key_case(&canonical_display_path(&ledger_full));
        // Seal an exact cap-changing successor before the first ordinary write.
        // A retry can recover its pending archive only if the active bytes match.
        let adaptive_source = if ledger.meta.contains_key("adaptive_transition") {
            Some(read_review_ledger_text(&ledger_full)?)
        } else {
            None
        };

        let old_head_for_update = &ledger.meta["head_sha"];
        let recorded_target = ledger.meta["target_ref"].clone();
        let live_target = if recorded_target == "working_tree" {
            String::new()
        } else {
            resolve_ledger_target_commit(&repo_root, &recorded_target)?
        };
        let live_head_for_update = if live_target.is_empty() {
            assert_valid_git_rev(&repo_root, "HEAD", "commit", "LEDGER_FAIL", "HEAD")?
        } else {
            live_target.clone()
        };
        let update_ancestry =
            resolve_effective_merge_base(&repo_root, old_head_for_update, &live_head_for_update)?;
        // Legacy same-lineage ancestor returns are necessary to independently
        // resolve an old Bugbot snapshot blocker; a sibling history is not.
        if resolve_effective_merge_base(
            &repo_root,
            &ledger.meta["base_sha"],
            &live_head_for_update,
        )? != ledger.meta["base_sha"]
            || (update_ancestry != *old_head_for_update && update_ancestry != live_head_for_update)
        {
            return Err(fail(
                "LEDGER_STALE: incompatible review update ancestry or merge-base",
                2,
            ));
        }
        let reconciled = validate_reconciliation_history(
            &repo_root,
            &ledger_full,
            &ledger,
            adaptive_source.as_deref().unwrap_or("").as_bytes(),
            adaptive_source.is_some(),
        )?;
        // Legacy multi-unit evidence cannot safely advance across a material HEAD
        // change: an unchanged sibling's scoped hash alone proves no consumer
        // dependency closure. Allow only commit advancement of the same recorded
        // snapshot tree (the normal dirty-review -> commit flow).
        let stamps_review = [status, cross_unit_status, final_review_status]
            .iter()
            .any(|s| s.trim().eq_ignore_ascii_case("REVIEWED"))
            || !specialists.trim().is_empty()
            || !rationale.trim().is_empty()
            || !bugbot_status.trim().is_empty();
        if !reconciled
            && ledger.units.len() > 1
            && stamps_review
            && old_head_for_update != &live_head_for_update
        {
            let old_snapshot = &ledger.meta["snapshot_sha"];
            let old_tree = assert_valid_git_rev(
                &repo_root,
                old_snapshot,
                "tree",
                "LEDGER_FAIL",
                "old snapshot",
            )?;
            let new_tree = assert_valid_git_rev(
                &repo_root,
                &live_head_for_update,
                "tree",
                "LEDGER_FAIL",
                "live candidate",
            )?;
            if old_tree != new_tree
                || (live_target.is_empty()
                    && repo_has_uncommitted_masking_changes(&repo_root, &ignored, None)?)
            {
                return Err(fail("LEDGER_STALE: material multi-unit HEAD advancement requires --action reconcile", 2));
            }
        }
        let review_evidence = [status, cross_unit_status, final_review_status]
            .iter()
            .any(|s| {
                matches!(
                    s.trim().to_ascii_uppercase().as_str(),
                    "REVIEWED" | "INCOMPLETE" | "BLOCKED"
                )
            })
            || !specialists.trim().is_empty()
            || !rationale.trim().is_empty()
            || !behavioral_coverage.trim().is_empty()
            || (!unit_id.trim().is_empty() && !findings.trim().is_empty());
        // Fresh committed reviews must not follow a moving ref. Reconciliation
        // is the explicit boundary for advancing a ledger (including same-tree
        // continuity). Only an immutable literal commit permits omitted
        // target-ref; mutable refs require the exact reviewed snapshot SHA.
        if !reconciled && review_evidence && !live_target.is_empty() {
            let snapshot = &ledger.meta["snapshot_sha"];
            if &live_target != snapshot {
                return Err(fail(
                    "LEDGER_STALE: committed review snapshot changed; use --action reconcile",
                    2,
                ));
            }
            let supplied = target_ref_raw.trim();
            let mutable_ref = !is_hex40(&recorded_target);
            if (mutable_ref || !supplied.is_empty()) && supplied != snapshot {
                return Err(fail(
                    "LEDGER_STALE: committed review update requires --target-ref <recorded snapshot_sha>",
                    2,
                ));
            }
        }
        if reconciled {
            let scope = collect_scope_data(
                &repo_root,
                &ledger.meta["base_sha"],
                &live_target,
                &ignored,
                "LEDGER_FAIL",
            )?;
            let paths = crate::guard::scope::tracked_review_and_risk_noise_paths(&scope);
            let snap = RepoTreeSnapshot::build(&repo_root, &live_target, &ignored, None)?;
            let hash = snap.bugbot_tree_hash(&repo_root, &paths, &ignored)?;
            require_reconciled_candidate(
                &repo_root,
                &ledger,
                &ignored,
                &live_head_for_update,
                &hash,
                &cfg_upd,
            )?;
            if !receipt_path.trim().is_empty() {
                let (bound, required) = if unit_id.trim().is_empty() {
                    (
                        ledger
                            .meta
                            .get("ledger_verify_receipt")
                            .map(String::as_str)
                            .unwrap_or("none"),
                        paths.join(","),
                    )
                } else {
                    let u = ledger
                        .units
                        .iter()
                        .find(|u| u.unit_id == unit_id.trim())
                        .ok_or_else(|| fail("LEDGER_FAIL: unknown receipt unit", 1))?;
                    (u.verify_receipt.as_str(), u.files_csv.clone())
                };
                if receipt_path.trim() == "none" && bound != "none" {
                    return Err(fail("LEDGER_INCOMPLETE: reconciled receipt binding requires fresh replacement, not removal", 2));
                }
                if receipt_path.trim() != "none" {
                    validate_bound_verify_receipt(
                        &repo_root,
                        receipt_path.trim(),
                        "reconciled",
                        &required,
                        &ignored,
                        &live_target,
                        false,
                        None,
                        &mut HashMap::new(),
                    )?;
                }
            }
            if review_evidence && target_ref_raw.trim() != ledger.meta["snapshot_sha"] {
                return Err(fail("LEDGER_STALE: reconciled review update requires --target-ref <recorded snapshot_sha>", 2));
            }
            if review_evidence
                && ledger.meta["review_independence"] == "INDEPENDENT"
                && !review_independence
                    .trim()
                    .eq_ignore_ascii_case("INDEPENDENT")
            {
                return Err(fail("LEDGER_INCOMPLETE: explicitly confirm independent review for reconciled evidence", 2));
            }
            for (key, value) in [
                ("cross_unit_status", cross_unit_status),
                ("final_review_status", final_review_status),
            ] {
                if ledger.meta.get(key).map(String::as_str) == Some("BLOCKED")
                    && !value.trim().is_empty()
                    && !matches!(
                        value.trim().to_ascii_uppercase().as_str(),
                        "REVIEWED" | "BLOCKED"
                    )
                {
                    return Err(fail(
                        format!("LEDGER_BLOCKED: cannot waive {key} blocker"),
                        2,
                    ));
                }
            }
        }
        let cur_max_passes: i64 = ledger.meta["max_passes"].parse().unwrap_or(0);
        if let Some(mp) = max_passes {
            if mp <= 0 {
                return Err(fail(
                    "LEDGER_FAIL: --max-passes must be a positive integer",
                    1,
                ));
            }
            if mp > cur_max_passes {
                return Err(fail(
                    format!("LEDGER_CORRUPT: cannot raise max_passes ({cur_max_passes}->{mp})"),
                    1,
                ));
            }
        }
        if let Some(pu) = passes_used {
            if pu < 0 {
                return Err(fail("LEDGER_FAIL: --passes-used must be non-negative", 1));
            }
        }

        let orig_head_sha = ledger.meta["head_sha"].clone();
        let orig_ri = ledger.meta["review_independence"].clone();
        let ri_explicit = !review_independence.trim().is_empty();
        let mut upgraded_unknown_to_indep = false;
        if ri_explicit {
            let ri_upd = review_independence.trim().to_ascii_uppercase();
            if !matches!(
                ri_upd.as_str(),
                "UNKNOWN" | "INDEPENDENT" | "SINGLE_AGENT_LIMIT"
            ) {
                return Err(fail(
                    format!("LEDGER_FAIL: invalid --review-independence '{ri_upd}'"),
                    1,
                ));
            }
            if ledger.meta["review_independence"] == "SINGLE_AGENT_LIMIT" && ri_upd == "INDEPENDENT"
            {
                return Err(fail(
                    "LEDGER_FAIL: cannot upgrade SINGLE_AGENT_LIMIT to INDEPENDENT",
                    1,
                ));
            }
            if ledger.meta["review_independence"] == "SINGLE_AGENT_LIMIT" && ri_upd == "UNKNOWN" {
                return Err(fail("LEDGER_FAIL: cannot clear SINGLE_AGENT_LIMIT", 1));
            }
            if orig_ri == "UNKNOWN" && ri_upd == "INDEPENDENT" {
                upgraded_unknown_to_indep = true;
            }
            ledger
                .meta
                .insert("review_independence".to_string(), ri_upd);
        }

        let target_ref_val = ledger.meta["target_ref"].clone();
        let mut target_commit_sha = if target_ref_val != "working_tree" {
            ledger.meta["target_sha"].clone()
        } else {
            String::new()
        };

        let mut found_idx: Option<usize> = None;
        let mut st_val = String::new();
        let mut added_new_spec = false;
        let cu_val = if !cross_unit_status.trim().is_empty() {
            cross_unit_status.trim().to_ascii_uppercase()
        } else {
            String::new()
        };
        let fr_val = if !final_review_status.trim().is_empty() {
            let norm = final_review_status.trim().to_ascii_uppercase();
            if !is_valid_final_review_status(&norm) {
                return Err(fail(
                    format!("LEDGER_FAIL: invalid --final-review-status '{norm}'"),
                    1,
                ));
            }
            norm
        } else {
            String::new()
        };
        let bc_val = behavioral_coverage.trim();
        if !bc_val.is_empty() {
            validate_ledger_single_line("--behavioral-coverage", bc_val)?;
            let _ = parse_behavioral_coverage_entries(bc_val)
                .map_err(|e| fail(format!("LEDGER_FAIL: {e}"), 1))?;
            ledger
                .meta
                .insert("behavioral_coverage".to_string(), bc_val.to_string());
        }
        let bb_val = if !bugbot_status.trim().is_empty() {
            let norm = bugbot_status.trim().to_ascii_lowercase();
            if !matches!(
                norm.as_str(),
                "not_run" | "dispatched" | "completed" | "unavailable" | "incomplete" | "failed"
            ) {
                return Err(fail(
                    format!("LEDGER_FAIL: invalid --bugbot-status '{norm}'"),
                    1,
                ));
            }
            if cfg_upd.review.bugbot == ReviewBugbotMode::Off {
                return Err(fail(
                    "LEDGER_FAIL: cannot record --bugbot-status while review.bugbot is off",
                    1,
                ));
            }
            norm
        } else {
            String::new()
        };
        if cfg_upd.review.bugbot == ReviewBugbotMode::Off
            && (!bb_scope_arg.is_empty() || !bb_id_arg.is_empty())
        {
            return Err(fail(
                "LEDGER_FAIL: cannot use --bugbot-scope or --bugbot-dispatch-id while review.bugbot is off",
                1,
            ));
        }

        let target_u = unit_id.trim();
        let mut prev_unit_snapshot: Option<LedgerUnit> = None;
        if !target_u.is_empty() {
            found_idx = ledger.units.iter().position(|u| u.unit_id == target_u);
            let Some(idx) = found_idx else {
                return Err(fail(
                    format!("LEDGER_FAIL: unknown --unit-id '{target_u}'"),
                    1,
                ));
            };
            prev_unit_snapshot = Some(ledger.units[idx].clone());
            let u = &mut ledger.units[idx];

            if !findings.trim().is_empty() {
                validate_ledger_single_line("--findings", findings)?;
                u.findings = normalize_and_dedup_findings(&u.findings, findings);
            }
            if !status.trim().is_empty() {
                st_val = status.trim().to_ascii_uppercase();
                if !matches!(
                    st_val.as_str(),
                    "PENDING" | "IN_PROGRESS" | "REVIEWED" | "INCOMPLETE" | "STALE" | "BLOCKED"
                ) {
                    return Err(fail(
                        format!("LEDGER_FAIL: invalid unit --status '{st_val}'"),
                        1,
                    ));
                }
                if st_val == "REVIEWED" && contains_unresolved_finding_word(&u.findings) {
                    return Err(fail(
                        format!(
                            "LEDGER_FAIL: cannot mark unit '{target_u}' REVIEWED while unresolved findings remain ({})",
                            u.findings
                        ),
                        1,
                    ));
                }
                u.status = st_val.clone();
            }
            if !specialists.trim().is_empty() {
                validate_ledger_single_line("--specialists", specialists)?;
                let old_sp_list: Vec<&str> = u
                    .specialists
                    .split(',')
                    .filter(|s| !s.is_empty() && *s != "none")
                    .collect();
                let sp_arr: Vec<String> = split_csv_list(specialists)
                    .into_iter()
                    .map(|item| item.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                if sp_arr
                    .iter()
                    .any(|ns_item| !old_sp_list.contains(&ns_item.as_str()))
                {
                    added_new_spec = true;
                }
                u.specialists = if sp_arr.is_empty() {
                    "none".to_string()
                } else {
                    sort_ordinal(sp_arr, false).join(",")
                };
            }
            if !rationale.trim().is_empty() {
                validate_ledger_single_line("--rationale", rationale)?;
                u.rationale = rationale.trim().to_string();
            }
            if !receipt_path.trim().is_empty() {
                if receipt_path.trim() == "none" {
                    u.verify_receipt = "none".to_string();
                } else {
                    let Some((_, r_rel)) = resolve_artifact_path(
                        &repo_root,
                        receipt_path,
                        ArtifactPurpose::VerifyReceipt,
                    ) else {
                        return Err(fail("LEDGER_FAIL: invalid --receipt-path", 1));
                    };
                    u.verify_receipt = r_rel;
                }
            }
        }
        let mut need_sp_hash = false;
        let mut need_rat_hash = false;
        let mut refreshed_ledger_sp = false;
        if target_u.is_empty() {
            if !specialists.trim().is_empty() {
                validate_ledger_single_line("--specialists", specialists)?;
                let old_sp_list: Vec<String> = ledger
                    .meta
                    .get("reviewed_specialists")
                    .map(|s| {
                        split_csv_list(s)
                            .into_iter()
                            .filter(|x| !x.is_empty() && x != "none")
                            .collect()
                    })
                    .unwrap_or_default();
                let sp_arr: Vec<String> = split_csv_list(specialists)
                    .into_iter()
                    .map(|item| item.trim().to_string())
                    .filter(|s| !s.is_empty() && s != "none")
                    .collect();
                if sp_arr.is_empty() {
                    ledger.meta.remove("reviewed_specialists");
                    ledger.meta.remove("specialist_tree_hash");
                } else {
                    if sp_arr
                        .iter()
                        .any(|ns_item| !old_sp_list.iter().any(|o| o == ns_item))
                    {
                        added_new_spec = true;
                    }
                    ledger.meta.insert(
                        "reviewed_specialists".to_string(),
                        sort_ordinal(sp_arr, false).join(","),
                    );
                    need_sp_hash = true;
                    refreshed_ledger_sp = true;
                }
            }
            if !rationale.trim().is_empty() {
                validate_ledger_single_line("--rationale", rationale)?;
                let r_clean = rationale.trim().to_string();
                if r_clean.is_empty() || r_clean.eq_ignore_ascii_case("none") {
                    ledger.meta.remove("specialist_rationale");
                    ledger.meta.remove("specialist_rationale_tree_hash");
                } else {
                    ledger
                        .meta
                        .insert("specialist_rationale".to_string(), r_clean);
                    need_rat_hash = true;
                }
            }
            if !receipt_path.trim().is_empty() {
                if receipt_path.trim() == "none" {
                    ledger.meta.remove("ledger_verify_receipt");
                } else {
                    let Some((_, r_rel)) = resolve_artifact_path(
                        &repo_root,
                        receipt_path,
                        ArtifactPurpose::VerifyReceipt,
                    ) else {
                        return Err(fail("LEDGER_FAIL: invalid --receipt-path", 1));
                    };
                    ledger
                        .meta
                        .insert("ledger_verify_receipt".to_string(), r_rel);
                }
            }
        }

        let bb_prev_status_for_scope = ledger
            .meta
            .get("bugbot_status")
            .map(String::as_str)
            .unwrap_or("not_run");
        let need_bb_scope_check = bb_val == "dispatched"
            || bb_val == "completed"
            || (matches!(
                bb_val.as_str(),
                "failed" | "incomplete" | "unavailable" | "not_run"
            ) && bb_prev_status_for_scope == "completed");

        // R4-F1 / ARCH-01 / SEC-01: Upgrading `UNKNOWN -> INDEPENDENT` must never
        // retroactively validate prior non-independent `REVIEWED` evidence across
        // `check` or subsequent `.bugbot-coord` blocker syncs.
        if upgraded_unknown_to_indep {
            if fr_val != "REVIEWED"
                && ledger.meta.get("final_review_status").map(String::as_str) == Some("REVIEWED")
            {
                ledger
                    .meta
                    .insert("final_review_status".to_string(), "STALE".to_string());
                ledger
                    .meta
                    .insert("final_review_tree_hash".to_string(), "none".to_string());
            }
            if cu_val != "REVIEWED"
                && ledger.meta.get("cross_unit_status").map(String::as_str) == Some("REVIEWED")
            {
                ledger
                    .meta
                    .insert("cross_unit_status".to_string(), "STALE".to_string());
                ledger
                    .meta
                    .insert("cross_unit_tree_hash".to_string(), "none".to_string());
            }
            let owner_hash_key = sha256_bytes_hex(owner_key.as_bytes());
            let mut blocked_unit_ids: HashSet<String> = HashSet::new();
            for dir in locked_coord_dirs.values() {
                if let Some(st) = read_bugbot_coord_state(dir)? {
                    if let Some(raw_blk) = st.blockers.get(&owner_hash_key) {
                        for (comp_key, _) in parse_owner_blocker_components(raw_blk) {
                            if let Some(uid) = comp_key.strip_prefix("unit:") {
                                blocked_unit_ids.insert(uid.to_string());
                            }
                        }
                    }
                }
            }
            let metadata_only_upgrade = fr_val != "REVIEWED" && cu_val != "REVIEWED";
            for (i, u) in ledger.units.iter_mut().enumerate() {
                let reviewed_this_call = found_idx == Some(i) && st_val == "REVIEWED";
                if !reviewed_this_call
                    && u.status == "REVIEWED"
                    && (metadata_only_upgrade || blocked_unit_ids.contains(&u.unit_id))
                {
                    // R4-F4 / SEC-03b: Keep `u.unit_tree_hash` intact while marking `STALE`
                    // so subsequent content drift before `--status REVIEWED` still detects
                    // `unit_drifted` and clears stale unit specialists/rationales.
                    u.status = "STALE".to_string();
                }
            }
        }

        let unit_sp_explicit = !specialists.trim().is_empty();
        let unit_rat_explicit = !rationale.trim().is_empty();
        let need_unit_drift_check =
            found_idx.is_some() && (st_val == "REVIEWED" || unit_sp_explicit || unit_rat_explicit);

        let mut live_scope_upd = None;
        let mut live_contracts_upd: Vec<String> = Vec::new();
        if need_unit_drift_check
            || cu_val == "REVIEWED"
            || fr_val == "REVIEWED"
            || need_sp_hash
            || need_rat_hash
            || need_bb_scope_check
        {
            if target_ref_val != "working_tree" {
                // Use the immutable candidate captured before validation. A
                // subsequent ref move must never change which tree is stamped.
                let tr_sha = live_target.clone();
                target_commit_sha = tr_sha.clone();
                ledger.meta.insert("target_sha".to_string(), tr_sha.clone());
                ledger.meta.insert("head_sha".to_string(), tr_sha.clone());
                ledger.meta.insert("snapshot_sha".to_string(), tr_sha);
            }
            let base_sha = ledger.meta["base_sha"].clone();
            let ls = collect_scope_data(
                &repo_root,
                &base_sha,
                &target_commit_sha,
                &ignored,
                "LEDGER_FAIL",
            )?;
            if need_unit_drift_check
                || cu_val == "REVIEWED"
                || fr_val == "REVIEWED"
                || need_sp_hash
                || need_rat_hash
            {
                let live_size = get_tshirt_size_with_thresholds(
                    ls.review_files.len(),
                    ls.total_lines,
                    &cfg_upd.review.sizing,
                );
                let assigned: HashSet<String> = ledger
                    .units
                    .iter()
                    .flat_map(|u| split_canonical_path_csv(&u.files_csv))
                    .collect();
                let actual: HashSet<String> = ls.review_files.iter().cloned().collect();
                if assigned != actual
                    || get_size_rank(live_size) > get_size_rank(&ledger.meta["size_class"])
                {
                    return Err(fail(
                        "LEDGER_STALE: review inventory changed; use --action reconcile",
                        2,
                    ));
                }
            }
            let contracts: Vec<String> = ls
                .review_files
                .iter()
                .filter(|f| test_contract_path(f))
                .cloned()
                .collect();
            let metadata_contracts = if reconciled {
                let recorded: Vec<String> = split_csv_list(&ledger.meta["contract_files"])
                    .into_iter()
                    .filter(|p| p != "none")
                    .collect();
                merge_path_lists(&recorded, &contracts)
            } else {
                contracts.clone()
            };
            ledger.meta.insert(
                "contract_files".to_string(),
                if metadata_contracts.is_empty() {
                    "none".to_string()
                } else {
                    metadata_contracts.join(",")
                },
            );
            if !ls.review_files.is_empty() || !ls.noise_files.is_empty() {
                let overall = eval_scope_overall_risk(&ls);
                let (l1_sp, l1_skip) = eval_level1_dispatch(
                    &contracts,
                    &overall.recommended_specialists,
                    overall.risk_level,
                    &ls.review_files,
                );
                let risk_level = if reconciled {
                    effective_risk_label(
                        risk_tier_rank(&ledger.meta["risk_level"]).unwrap_or(4),
                        risk_tier_rank(overall.risk_level).unwrap_or(4),
                    )
                } else {
                    overall.risk_level
                };
                let signals = if reconciled {
                    merge_csv_unique(&ledger.meta["risk_signals"], &overall.risk_signals)
                } else {
                    overall.risk_signals
                };
                ledger
                    .meta
                    .insert("risk_level".to_string(), risk_level.to_string());
                ledger.meta.insert("risk_signals".to_string(), signals);
                ledger.meta.insert(
                    "recommended_specialists".to_string(),
                    overall.recommended_specialists,
                );
                ledger.meta.insert("l1_specialists".to_string(), l1_sp);
                ledger
                    .meta
                    .insert("l1_skip_rationale".to_string(), l1_skip.to_string());
            }
            live_contracts_upd = contracts;
            live_scope_upd = Some(ls);
        }

        let need_unit_hash = need_unit_drift_check;
        let need_cu_hash = cu_val == "REVIEWED";
        let need_fr_hash = fr_val == "REVIEWED";
        let upd_tree_snap = if need_unit_hash
            || need_cu_hash
            || need_fr_hash
            || need_sp_hash
            || need_rat_hash
            || need_bb_scope_check
        {
            Some(RepoTreeSnapshot::build(
                &repo_root,
                &target_commit_sha,
                &ignored,
                None,
            )?)
        } else {
            None
        };

        let mut unit_same_hash_reuse = false;
        if let Some(idx) = found_idx {
            if need_unit_drift_check {
                let ls = live_scope_upd
                    .as_ref()
                    .expect("live_scope_upd populated when need_unit_drift_check");
                let u_files = split_canonical_path_csv(&ledger.units[idx].files_csv);
                let live_u_lines: usize = u_files.iter().filter_map(|f| ls.file_lines.get(f)).sum();
                let live_u_risk =
                    eval_risk_for_subset(&u_files, Some(&ls.file_signals), Some(&ls.file_lines));
                let upd_risk_noise = risk_bearing_noise_paths(ls);
                let mut hash_paths = u_files.clone();
                hash_paths.extend(live_contracts_upd.iter().cloned());
                hash_paths.extend(upd_risk_noise.iter().cloned());
                let u_hash = upd_tree_snap
                    .as_ref()
                    .expect("upd_tree_snap populated")
                    .scope_paths_tree_hash(&repo_root, &hash_paths, &ignored)?;
                let old_u_hash = ledger.units[idx].unit_tree_hash.clone();
                let can_reuse_unit_evidence =
                    is_hex40(&old_u_hash) && is_hex40(&u_hash) && old_u_hash == u_hash;
                unit_same_hash_reuse = can_reuse_unit_evidence;
                if !can_reuse_unit_evidence {
                    // R4-03 / R5-01: Reuse prior unit specialists/rationale ONLY when both
                    // previous and current hashes are valid, non-none, and identical.
                    // Never allow evidence to survive content drift or a `unit_tree_hash="none"`
                    // transition without explicit re-confirmation.
                    if !unit_sp_explicit {
                        ledger.units[idx].specialists = "none".to_string();
                    } else if ledger.units[idx].specialists != "none" {
                        added_new_spec = true;
                    }
                    if !unit_rat_explicit {
                        ledger.units[idx].rationale = "none".to_string();
                    }
                    if st_val != "REVIEWED" && (unit_sp_explicit || unit_rat_explicit) {
                        // R4-F2 / SEC-03 / R5-01: Bind freshly supplied specialist/rationale to
                        // the current tree hash while marking previously REVIEWED units STALE
                        // so subsequent drift (or transition through `"none"`) is still detected.
                        ledger.units[idx].unit_tree_hash = u_hash.clone();
                        if ledger.units[idx].status == "REVIEWED" {
                            ledger.units[idx].status = "STALE".to_string();
                        }
                    }
                }
                if st_val == "REVIEWED" {
                    let head_now = if !target_commit_sha.is_empty() {
                        target_commit_sha.clone()
                    } else {
                        assert_valid_git_rev(&repo_root, "HEAD", "commit", "LEDGER_FAIL", "HEAD")?
                    };
                    let u = &mut ledger.units[idx];
                    u.files_cnt = u_files.len();
                    u.lines_cnt = live_u_lines;
                    u.risk = live_u_risk.risk_level.to_string();
                    u.unit_tree_hash = u_hash;
                    ledger.meta.insert("head_sha".to_string(), head_now);
                }
                if ledger.units[idx].unit_tree_hash != old_u_hash
                    && ledger.meta.contains_key("reconcile_dep_witness_version")
                {
                    if let (Some(w_snap), Some(w_raw)) = (
                        ledger.meta.get("reconcile_dep_witness_snapshot").cloned(),
                        ledger.meta.get("reconcile_unit_witnesses").cloned(),
                    ) {
                        if let Ok(w_map) = reconcile_dep::parse_unit_witnesses(&w_raw) {
                            let rows_for_hash: Vec<(String, String, String)> = ledger
                                .units
                                .iter()
                                .map(|row| {
                                    (
                                        row.unit_id.clone(),
                                        row.files_csv.clone(),
                                        row.unit_tree_hash.clone(),
                                    )
                                })
                                .collect();
                            let refreshed = reconcile_dep::compute_witness_sha256(
                                &w_snap,
                                &w_map,
                                &rows_for_hash,
                            );
                            ledger
                                .meta
                                .insert("reconcile_dep_witness_sha256".to_string(), refreshed);
                        }
                    }
                }
            }
        }

        let mut full_scope_hash = lazy_full_scope_hash(|| {
            let ls = live_scope_upd.as_ref().expect("live_scope_upd populated");
            let tracked = crate::guard::scope::tracked_review_and_risk_noise_paths(ls);
            upd_tree_snap
                .as_ref()
                .expect("upd_tree_snap populated")
                .scope_paths_tree_hash(&repo_root, cross_unit_scope_paths(&tracked), &ignored)
        });
        if !cu_val.is_empty() {
            if !matches!(
                cu_val.as_str(),
                "N_A" | "PENDING" | "REVIEWED" | "INCOMPLETE" | "STALE" | "BLOCKED"
            ) {
                return Err(fail(
                    format!("LEDGER_FAIL: invalid --cross-unit-status '{cu_val}'"),
                    1,
                ));
            }
            ledger
                .meta
                .insert("cross_unit_status".to_string(), cu_val.clone());
            if cu_val == "REVIEWED" {
                let cu_hash = full_scope_hash()?;
                let head_now = if !target_commit_sha.is_empty() {
                    target_commit_sha.clone()
                } else {
                    assert_valid_git_rev(&repo_root, "HEAD", "commit", "LEDGER_FAIL", "HEAD")?
                };
                ledger.meta.insert("head_sha".to_string(), head_now);
                ledger
                    .meta
                    .insert("cross_unit_tree_hash".to_string(), cu_hash);
            } else {
                ledger
                    .meta
                    .insert("cross_unit_tree_hash".to_string(), "none".to_string());
            }
        }
        if !fr_val.is_empty() {
            ledger
                .meta
                .insert("final_review_status".to_string(), fr_val.clone());
            if fr_val == "REVIEWED" {
                let fr_hash = full_scope_hash()?;
                let head_now = if !target_commit_sha.is_empty() {
                    target_commit_sha.clone()
                } else {
                    assert_valid_git_rev(&repo_root, "HEAD", "commit", "LEDGER_FAIL", "HEAD")?
                };
                ledger.meta.insert("head_sha".to_string(), head_now);
                ledger
                    .meta
                    .insert("final_review_tree_hash".to_string(), fr_hash);
            } else {
                ledger
                    .meta
                    .insert("final_review_tree_hash".to_string(), "none".to_string());
            }
        }
        if target_u.is_empty() && (need_sp_hash || need_rat_hash) && live_scope_upd.is_some() {
            let sp_hash = full_scope_hash()?;
            let head_now = if !target_commit_sha.is_empty() {
                target_commit_sha.clone()
            } else {
                assert_valid_git_rev(&repo_root, "HEAD", "commit", "LEDGER_FAIL", "HEAD")?
            };
            ledger.meta.insert("head_sha".to_string(), head_now);
            // R4-F3 / SEC-04: Preserve legacy `specialist_tree_hash` onto
            // `specialist_rationale_tree_hash` before overwriting `specialist_tree_hash`
            // so pre-R4 ledgers cannot silently revalidate a stale skip rationale.
            if need_sp_hash
                && !need_rat_hash
                && ledger
                    .meta
                    .get("specialist_rationale")
                    .is_some_and(|s| !s.trim().is_empty() && s.trim() != "none")
                && !ledger.meta.contains_key("specialist_rationale_tree_hash")
            {
                if let Some(prev_sp_h) = ledger.meta.get("specialist_tree_hash").cloned() {
                    ledger
                        .meta
                        .insert("specialist_rationale_tree_hash".to_string(), prev_sp_h);
                }
            }
            if need_sp_hash {
                ledger
                    .meta
                    .insert("specialist_tree_hash".to_string(), sp_hash.clone());
            }
            if need_rat_hash {
                ledger
                    .meta
                    .insert("specialist_rationale_tree_hash".to_string(), sp_hash);
            }
        }

        let mut bb_reused = false;
        let mut computed_bb_live_snap: Option<(String, String)> = None;
        let mut bb_executed_terminal = false;
        let mut bb_dispatch_out: Option<String> = None;
        let mut bb_decision: Option<&'static str> = None;
        let mut bb_abandoned_delta: i64 = 0;
        let mut bb_abandoned_kind: Option<&'static str> = None;
        let mut pending_coord_writes: Vec<PendingCoordWrite> = Vec::new();

        let is_idempotent_unit_noop = idempotent
            && found_idx.is_some()
            && st_val == "REVIEWED"
            && unit_same_hash_reuse
            && ledger.meta["review_independence"] == orig_ri
            && ledger.meta["head_sha"] == orig_head_sha
            && adaptive_source.is_none()
            && cu_val.is_empty()
            && fr_val.is_empty()
            && bugbot_status.trim().is_empty()
            && behavioral_coverage.trim().is_empty()
            && passes_used.is_none()
            && max_passes.is_none()
            && budget_status.trim().is_empty()
            && prev_unit_snapshot.as_ref().is_some_and(|prev| {
                let cur = &ledger.units[found_idx.unwrap()];
                prev.status == "REVIEWED"
                    && cur.findings == prev.findings
                    && cur.specialists == prev.specialists
                    && cur.rationale == prev.rationale
                    && cur.verify_receipt == prev.verify_receipt
            });
        let unit_pass = !is_idempotent_unit_noop
            && found_idx.is_some()
            && (matches!(st_val.as_str(), "REVIEWED" | "INCOMPLETE" | "BLOCKED") || added_new_spec);
        let cu_pass = matches!(cu_val.as_str(), "REVIEWED" | "INCOMPLETE" | "BLOCKED");
        let fr_pass = matches!(fr_val.as_str(), "REVIEWED" | "INCOMPLETE" | "BLOCKED");
        let ledger_sp_pass = found_idx.is_none() && refreshed_ledger_sp && !cu_pass && !fr_pass;
        let cur_passes: i64 = ledger.meta["passes_used"].parse().unwrap_or(0);
        let non_bb_delta = i64::from(unit_pass)
            + i64::from(cu_pass)
            + i64::from(fr_pass)
            + i64::from(ledger_sp_pass);
        let base_non_bb_passes = cur_passes
            .checked_add(non_bb_delta)
            .ok_or_else(|| fail("LEDGER_CORRUPT: pass counter overflow", 1))?;
        let bs_req = budget_status.trim().to_ascii_uppercase();
        if !bs_req.is_empty() && bs_req != "OK" && bs_req != "EXHAUSTED" {
            return Err(fail(
                format!("LEDGER_FAIL: invalid --budget-status '{bs_req}'"),
                1,
            ));
        }
        if bs_req == "OK"
            && ledger.meta.get("budget_status").map(String::as_str) == Some("EXHAUSTED")
        {
            return Err(fail(
                "LEDGER_FAIL: cannot reset EXHAUSTED budget_status to OK",
                1,
            ));
        }
        if let Some(pu) = passes_used {
            if pu < cur_passes {
                return Err(fail(
                    format!(
                        "LEDGER_FAIL: passes_used cannot be reduced or reset ({cur_passes}->{pu})"
                    ),
                    1,
                ));
            }
            if pu < base_non_bb_passes {
                return Err(fail(
                    format!(
                        "LEDGER_FAIL: passes_used ({pu}) cannot bypass consumed passes (minimum {})",
                        base_non_bb_passes
                    ),
                    1,
                ));
            }
        }
        let eff_max_chk: i64 = max_passes.unwrap_or(cur_max_passes);
        let base_eff_passes = passes_used
            .unwrap_or(base_non_bb_passes)
            .max(base_non_bb_passes);
        if bs_req == "OK" && eff_max_chk > 0 && base_eff_passes > eff_max_chk {
            return Err(fail(
                format!(
                    "LEDGER_FAIL: cannot set budget_status=OK while passes_used ({base_eff_passes}) exceeds max_passes ({eff_max_chk})"
                ),
                1,
            ));
        }
        let eff_budget_st = if bs_req == "EXHAUSTED" || ledger.meta["budget_status"] == "EXHAUSTED"
        {
            "EXHAUSTED"
        } else {
            "OK"
        };

        if !bb_val.is_empty() {
            let prev_status = ledger
                .meta
                .get("bugbot_status")
                .cloned()
                .unwrap_or_else(|| "not_run".to_string());
            let prev_id = ledger
                .meta
                .get("bugbot_dispatch_id")
                .cloned()
                .unwrap_or_else(|| "none".to_string());
            let prev_snap = ledger
                .meta
                .get("bugbot_snapshot_id")
                .filter(|s| !s.is_empty() && *s != "none")
                .cloned()
                .unwrap_or_else(|| prev_id.clone());
            let prev_disp: i64 = ledger
                .meta
                .get("bugbot_dispatches")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            let prev_seq: u64 = ledger
                .meta
                .get("bugbot_attempt_seq")
                .and_then(|s| s.parse().ok())
                .unwrap_or(prev_disp as u64);
            let prev_epoch = ledger
                .meta
                .get("bugbot_epoch")
                .filter(|s| !s.is_empty() && *s != "none")
                .cloned()
                .unwrap_or_default();
            let prev_dispatched_at: u64 = ledger
                .meta
                .get("bugbot_dispatched_at")
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            let recorded_scope = ledger
                .meta
                .get("bugbot_scope")
                .cloned()
                .unwrap_or_else(|| default_bugbot_scope(&target_ref_val).to_string());

            if bb_val == "dispatched" {
                let eff_scope = if !bb_scope_arg.is_empty() {
                    bb_scope_arg.clone()
                } else {
                    recorded_scope.clone()
                };
                validate_bugbot_scope_for_target(
                    &repo_root,
                    &target_ref_val,
                    &target_commit_sha,
                    &ledger.meta["base_sha"],
                    &eff_scope,
                    &ignored,
                    None,
                    true,
                )?;
                let ls = live_scope_upd
                    .as_ref()
                    .expect("live_scope_upd populated when bb_val == dispatched");
                let bb_tracked = crate::guard::scope::tracked_review_and_risk_noise_paths(ls);
                let bb_hash = upd_tree_snap
                    .as_ref()
                    .expect("upd_tree_snap populated")
                    .bugbot_tree_hash(&repo_root, &bb_tracked, &ignored)?;
                let head_now = if !target_commit_sha.is_empty() {
                    target_commit_sha.clone()
                } else {
                    assert_valid_git_rev(&repo_root, "HEAD", "commit", "LEDGER_FAIL", "HEAD")?
                };
                let eff_mb =
                    resolve_effective_merge_base(&repo_root, &ledger.meta["base_sha"], &head_now)?;
                let live_snap_id = compute_bugbot_snapshot_id(
                    &repo_root,
                    &ledger.meta["base_sha"],
                    &eff_mb,
                    &target_ref_val,
                    &head_now,
                    &bb_hash,
                    &eff_scope,
                    cfg_upd.review.bugbot,
                );
                computed_bb_live_snap = Some((live_snap_id.clone(), head_now.clone()));
                let live_coord_dir = locked_coord_dirs.get(&live_snap_id).cloned().ok_or_else(|| {
                    fail(
                        "LEDGER_STALE: concurrent workspace or ledger mutation during Bugbot dispatch; retry",
                        2,
                    )
                })?;
                let coord_opt = read_bugbot_coord_state(&live_coord_dir)?
                    .filter(|c| c.snapshot_id == live_snap_id && c.scope == eff_scope);
                let now_secs = current_unix_secs();

                let own_completed = prev_status == "completed"
                    && prev_snap == live_snap_id
                    && recorded_scope == eff_scope
                    && prev_id != "none"
                    && !prev_id.is_empty();
                let coord_completed_id = coord_opt.as_ref().filter(|c| {
                    c.status == "completed" && !c.dispatch_id.is_empty() && c.dispatch_id != "none"
                });
                let abandoning_for_sibling_reuse =
                    coord_completed_id.is_some() && !own_completed && prev_status == "dispatched";
                if abandoning_for_sibling_reuse {
                    bb_abandoned_delta = 1;
                    let same_own_snap = prev_snap == live_snap_id && recorded_scope == eff_scope;
                    bb_abandoned_kind = Some(if same_own_snap {
                        "bugbot:timed_out"
                    } else {
                        "bugbot:superseded"
                    });
                    if !same_own_snap && is_hex64(&prev_snap) {
                        if let Some(old_cd) = locked_coord_dirs.get(&prev_snap) {
                            queue_supersede_coord_dispatch(
                                old_cd,
                                &owner_key,
                                &prev_id,
                                eff_max_chk,
                                false,
                                &mut pending_coord_writes,
                            )?;
                        }
                    }
                    let passes_after_abandon = base_eff_passes
                        .checked_add(bb_abandoned_delta)
                        .ok_or_else(|| fail("LEDGER_CORRUPT: Bugbot pass counter overflow", 1))?;
                    if eff_budget_st == "EXHAUSTED"
                        || (eff_max_chk > 0 && passes_after_abandon > eff_max_chk)
                    {
                        persist_abandoned_bugbot_exhausted(
                            &mut ledger,
                            &ledger_full,
                            &owner_key,
                            &live_coord_dir,
                            &live_snap_id,
                            &eff_scope,
                            &prev_id,
                            passes_after_abandon,
                            eff_max_chk,
                            bb_abandoned_kind.unwrap_or("bugbot:superseded"),
                            pending_coord_writes,
                        )?;
                        return Err(fail(
                            format!(
                                "LEDGER_INCOMPLETE: bugbot_decision=BUDGET_EXHAUSTED passes={passes_after_abandon}/{eff_max_chk}"
                            ),
                            2,
                        ));
                    }
                }

                if (own_completed || coord_completed_id.is_some())
                    && eff_budget_st != "EXHAUSTED"
                    && (eff_max_chk <= 0
                        || base_eff_passes
                            .checked_add(bb_abandoned_delta)
                            .is_some_and(|p| p <= eff_max_chk))
                {
                    let reused_id = if own_completed {
                        if let Some(mut cst) = read_bugbot_coord_state(&live_coord_dir)? {
                            if is_active_coord_owner(
                                &cst,
                                &live_snap_id,
                                &eff_scope,
                                &prev_id,
                                &owner_key,
                            ) {
                                cst.status = "completed".to_string();
                                cst.dispatched_at = 0;
                                cst.spent_passes += 1;
                                pending_coord_writes.push(PendingCoordWrite {
                                    dir: live_coord_dir.clone(),
                                    state: cst,
                                    mark_exhausted_if_ledger_exhausted: true,
                                });
                            }
                        }
                        prev_id.clone()
                    } else {
                        let cs = coord_completed_id.expect("checked is_some");
                        ledger.meta.insert("head_sha".to_string(), head_now.clone());
                        ledger.meta.insert(
                            "bugbot_mode".to_string(),
                            cfg_upd.review.bugbot.as_str().to_string(),
                        );
                        ledger
                            .meta
                            .insert("bugbot_status".to_string(), "completed".to_string());
                        ledger.meta.insert("bugbot_tree_hash".to_string(), bb_hash);
                        ledger.meta.insert("bugbot_scope".to_string(), eff_scope);
                        ledger
                            .meta
                            .insert("bugbot_snapshot_id".to_string(), live_snap_id);
                        ledger
                            .meta
                            .insert("bugbot_dispatch_id".to_string(), cs.dispatch_id.clone());
                        ledger
                            .meta
                            .insert("bugbot_attempt_seq".to_string(), cs.attempt_seq.to_string());
                        ledger
                            .meta
                            .insert("bugbot_epoch".to_string(), cs.epoch.clone());
                        ledger.meta.insert(
                            "bugbot_base_sha".to_string(),
                            ledger.meta["base_sha"].clone(),
                        );
                        ledger.meta.insert("bugbot_head_sha".to_string(), head_now);
                        ledger
                            .meta
                            .insert("bugbot_dispatched_at".to_string(), "0".to_string());
                        cs.dispatch_id.clone()
                    };
                    bb_reused = true;
                    bb_decision = Some("REUSED");
                    bb_dispatch_out = Some(reused_id);
                } else {
                    let same_own_inflight = prev_status == "dispatched"
                        && prev_snap == live_snap_id
                        && recorded_scope == eff_scope
                        && prev_id != "none";
                    let own_timed_out = prev_dispatched_at > 0
                        && now_secs.saturating_sub(prev_dispatched_at)
                            > BUGBOT_IN_FLIGHT_TIMEOUT_SECS;
                    let active_coord_inflight = coord_opt.as_ref().filter(|c| {
                        c.status == "dispatched"
                            && !c.dispatch_id.is_empty()
                            && c.dispatch_id != "none"
                            && !(c.dispatched_at > 0
                                && now_secs.saturating_sub(c.dispatched_at)
                                    > BUGBOT_IN_FLIGHT_TIMEOUT_SECS)
                    });
                    let cross_inflight = active_coord_inflight.and_then(|c| {
                        if c.owner_ledger != owner_key {
                            Some(c.dispatch_id.clone())
                        } else {
                            None
                        }
                    });
                    if same_own_inflight && !own_timed_out {
                        return Err(fail(
                            format!(
                                "LEDGER_IN_FLIGHT: path={ledger_rel} bugbot_decision=IN_FLIGHT bugbot_dispatch_id={prev_id}"
                            ),
                            2,
                        ));
                    }
                    if let Some(inf_id) = cross_inflight {
                        return Err(fail(
                            format!(
                                "LEDGER_IN_FLIGHT: path={ledger_rel} bugbot_decision=IN_FLIGHT bugbot_dispatch_id={inf_id}"
                            ),
                            2,
                        ));
                    }
                    if prev_status == "dispatched" {
                        bb_abandoned_delta = 1;
                        bb_abandoned_kind = Some(if same_own_inflight {
                            "bugbot:timed_out"
                        } else {
                            "bugbot:superseded"
                        });
                        if prev_snap != live_snap_id && is_hex64(&prev_snap) {
                            if let Some(old_cd) = locked_coord_dirs.get(&prev_snap) {
                                queue_supersede_coord_dispatch(
                                    old_cd,
                                    &owner_key,
                                    &prev_id,
                                    eff_max_chk,
                                    false,
                                    &mut pending_coord_writes,
                                )?;
                            }
                        }
                    }
                    let passes_after_abandon = base_eff_passes
                        .checked_add(bb_abandoned_delta)
                        .ok_or_else(|| fail("LEDGER_CORRUPT: Bugbot pass counter overflow", 1))?;
                    let prev_coord = read_bugbot_coord_state(&live_coord_dir)?;
                    let prev_spent = prev_coord.as_ref().map(|c| c.spent_passes).unwrap_or(0);
                    let shared_max = prev_coord
                        .as_ref()
                        .map(|c| c.effective_max_passes)
                        .unwrap_or(0);
                    let (other_spent, other_cap, other_exhausted) =
                        other_snapshot_budget(&live_coord_dir, &ledger.meta["base_sha"])?;
                    let eff_cap = combine_effective_max(
                        combine_effective_max(shared_max, other_cap),
                        eff_max_chk,
                    );
                    let prev_exhausted = prev_coord.as_ref().is_some_and(|c| c.budget_exhausted);
                    let own_timeout_unbilled = same_own_inflight
                        && own_timed_out
                        && prev_coord.as_ref().is_some_and(|c| {
                            is_active_coord_owner(
                                c,
                                &live_snap_id,
                                &eff_scope,
                                &prev_id,
                                &owner_key,
                            )
                        });
                    let own_timeout_on_live = i64::from(own_timeout_unbilled);
                    let cross_timeout_on_live = i64::from(prev_coord.as_ref().is_some_and(|c| {
                        c.status == "dispatched"
                            && c.owner_ledger != owner_key
                            && c.dispatched_at > 0
                            && now_secs.saturating_sub(c.dispatched_at)
                                > BUGBOT_IN_FLIGHT_TIMEOUT_SECS
                    }));
                    let shared_spent_after_abandon =
                        prev_spent + own_timeout_on_live + cross_timeout_on_live;
                    let eff_spent_for_new = passes_after_abandon
                        .max(other_spent.saturating_add(shared_spent_after_abandon));
                    if eff_budget_st == "EXHAUSTED"
                        || prev_exhausted
                        || other_exhausted
                        || (eff_cap > 0 && eff_spent_for_new >= eff_cap)
                    {
                        if bb_abandoned_delta > 0 {
                            persist_abandoned_bugbot_exhausted(
                                &mut ledger,
                                &ledger_full,
                                &owner_key,
                                &live_coord_dir,
                                &live_snap_id,
                                &eff_scope,
                                &prev_id,
                                passes_after_abandon,
                                eff_max_chk,
                                bb_abandoned_kind.unwrap_or("bugbot:superseded"),
                                pending_coord_writes,
                            )?;
                        } else if cross_timeout_on_live > 0 {
                            if let Some(mut cst) = prev_coord {
                                cst.status = "timed_out".to_string();
                                cst.dispatched_at = 0;
                                cst.spent_passes = shared_spent_after_abandon;
                                cst.effective_max_passes = eff_cap;
                                cst.budget_exhausted = true;
                                write_bugbot_coord_state(&live_coord_dir, &cst)?;
                            }
                        }
                        return Err(fail(
                            format!(
                                "LEDGER_INCOMPLETE: bugbot_decision=BUDGET_EXHAUSTED passes={eff_spent_for_new}/{eff_cap}"
                            ),
                            2,
                        ));
                    }
                    let next_attempt = prev_disp.checked_add(1).ok_or_else(|| {
                        fail("LEDGER_CORRUPT: Bugbot dispatch counter overflow", 1)
                    })?;
                    let coord_seq = prev_coord.as_ref().map(|c| c.attempt_seq).unwrap_or(0);
                    let next_seq = coord_seq
                        .max(prev_seq)
                        .max(prev_disp as u64)
                        .checked_add(1)
                        .ok_or_else(|| {
                            fail("LEDGER_CORRUPT: Bugbot attempt counter overflow", 1)
                        })?;
                    let use_epoch = if !prev_epoch.is_empty() {
                        prev_epoch
                    } else {
                        generate_bugbot_epoch()
                    };
                    let attempt_id = compute_bugbot_attempt_id(&live_snap_id, next_seq, &use_epoch);
                    ledger
                        .meta
                        .insert("bugbot_dispatches".to_string(), next_attempt.to_string());
                    ledger
                        .meta
                        .insert("bugbot_attempt_seq".to_string(), next_seq.to_string());
                    ledger
                        .meta
                        .insert("bugbot_epoch".to_string(), use_epoch.clone());
                    ledger.meta.insert("head_sha".to_string(), head_now.clone());
                    ledger.meta.insert(
                        "bugbot_mode".to_string(),
                        cfg_upd.review.bugbot.as_str().to_string(),
                    );
                    ledger
                        .meta
                        .insert("bugbot_status".to_string(), "dispatched".to_string());
                    ledger
                        .meta
                        .insert("bugbot_tree_hash".to_string(), bb_hash.clone());
                    ledger
                        .meta
                        .insert("bugbot_scope".to_string(), eff_scope.clone());
                    ledger
                        .meta
                        .insert("bugbot_snapshot_id".to_string(), live_snap_id.clone());
                    ledger
                        .meta
                        .insert("bugbot_dispatch_id".to_string(), attempt_id.clone());
                    ledger.meta.insert(
                        "bugbot_base_sha".to_string(),
                        ledger.meta["base_sha"].clone(),
                    );
                    ledger
                        .meta
                        .insert("bugbot_head_sha".to_string(), head_now.clone());
                    ledger
                        .meta
                        .insert("bugbot_dispatched_at".to_string(), now_secs.to_string());
                    pending_coord_writes.push(PendingCoordWrite {
                        dir: live_coord_dir,
                        state: BugbotCoordState {
                            snapshot_id: live_snap_id,
                            attempt_seq: next_seq,
                            epoch: use_epoch,
                            status: "dispatched".to_string(),
                            dispatch_id: attempt_id.clone(),
                            dispatched_at: now_secs,
                            owner_ledger: owner_key.clone(),
                            tree_hash: bb_hash,
                            scope: eff_scope,
                            base_sha: ledger.meta["base_sha"].clone(),
                            head_sha: head_now,
                            spent_passes: shared_spent_after_abandon,
                            effective_max_passes: eff_cap,
                            budget_exhausted: false,
                            blockers: prev_coord
                                .as_ref()
                                .map(|c| c.blockers.clone())
                                .unwrap_or_default(),
                        },
                        mark_exhausted_if_ledger_exhausted: false,
                    });
                    bb_decision = Some("NEW");
                    bb_dispatch_out = Some(attempt_id);
                }
            } else if bb_val == "completed" {
                if !bb_scope_arg.is_empty() && bb_scope_arg != recorded_scope {
                    return Err(fail(
                        format!(
                            "LEDGER_STALE: --bugbot-scope ({bb_scope_arg}) does not match pre-dispatch bugbot_scope ({recorded_scope})"
                        ),
                        2,
                    ));
                }
                if prev_id == "none" || prev_id.is_empty() {
                    return Err(fail(
                        "LEDGER_INCOMPLETE: missing pre-dispatch bugbot_dispatch_id; run --bugbot-status dispatched first",
                        2,
                    ));
                }
                if bb_id_arg.is_empty() {
                    return Err(fail(
                        "LEDGER_INCOMPLETE: missing --bugbot-dispatch-id for --bugbot-status completed",
                        2,
                    ));
                }
                if bb_id_arg != prev_id {
                    return Err(fail(
                        format!(
                            "LEDGER_STALE: late or mismatched --bugbot-dispatch-id (supplied={bb_id_arg}, recorded={prev_id})"
                        ),
                        2,
                    ));
                }
                if !matches!(prev_status.as_str(), "dispatched" | "completed") {
                    return Err(fail(
                        format!(
                            "LEDGER_STALE: cannot complete Bugbot from status '{prev_status}' without active dispatch"
                        ),
                        2,
                    ));
                }
                validate_bugbot_scope_for_target(
                    &repo_root,
                    &target_ref_val,
                    &target_commit_sha,
                    &ledger.meta["base_sha"],
                    &recorded_scope,
                    &ignored,
                    None,
                    true,
                )?;
                let ls = live_scope_upd
                    .as_ref()
                    .expect("live_scope_upd populated when bb_val == completed");
                let bb_tracked = crate::guard::scope::tracked_review_and_risk_noise_paths(ls);
                let bb_hash = upd_tree_snap
                    .as_ref()
                    .expect("upd_tree_snap populated")
                    .bugbot_tree_hash(&repo_root, &bb_tracked, &ignored)?;
                let head_now = if !target_commit_sha.is_empty() {
                    target_commit_sha.clone()
                } else {
                    assert_valid_git_rev(&repo_root, "HEAD", "commit", "LEDGER_FAIL", "HEAD")?
                };
                let eff_mb =
                    resolve_effective_merge_base(&repo_root, &ledger.meta["base_sha"], &head_now)?;
                let live_snap_id = compute_bugbot_snapshot_id(
                    &repo_root,
                    &ledger.meta["base_sha"],
                    &eff_mb,
                    &target_ref_val,
                    &head_now,
                    &bb_hash,
                    &recorded_scope,
                    cfg_upd.review.bugbot,
                );
                let has_explicit_snap = ledger
                    .meta
                    .get("bugbot_snapshot_id")
                    .is_some_and(|s| !s.is_empty() && s != "none");
                let attempt_matches = if has_explicit_snap {
                    live_snap_id == prev_snap
                        && compute_bugbot_attempt_id(&live_snap_id, prev_seq, &prev_epoch)
                            == prev_id
                } else {
                    live_snap_id == prev_id
                };
                if !attempt_matches {
                    return Err(fail(
                        format!(
                            "LEDGER_STALE: target or policy mutated since Bugbot dispatch (recorded={prev_id}, live_snapshot={live_snap_id}); refusing to stamp late response"
                        ),
                        2,
                    ));
                }
                if prev_status == "completed" {
                    if let Some(cd) = locked_coord_dirs.get(&live_snap_id) {
                        if let Some(mut cst) = read_bugbot_coord_state(cd)? {
                            if is_active_coord_owner(
                                &cst,
                                &live_snap_id,
                                &recorded_scope,
                                &prev_id,
                                &owner_key,
                            ) {
                                cst.status = "completed".to_string();
                                cst.dispatched_at = 0;
                                cst.spent_passes += 1;
                                pending_coord_writes.push(PendingCoordWrite {
                                    dir: cd.clone(),
                                    state: cst,
                                    mark_exhausted_if_ledger_exhausted: true,
                                });
                            }
                        }
                    }
                    bb_reused = true;
                    bb_decision = Some("REUSED");
                } else {
                    let cd = locked_coord_dirs.get(&live_snap_id).ok_or_else(|| {
                        fail(
                            "LEDGER_STALE: snapshot lock missing during Bugbot completion; retry",
                            2,
                        )
                    })?;
                    let Some(mut cst) = read_bugbot_coord_state(cd)? else {
                        return Err(fail(
                            format!(
                                "LEDGER_STALE: missing active coordination reservation for dispatch_id={prev_id}"
                            ),
                            2,
                        ));
                    };
                    if !is_active_coord_owner(
                        &cst,
                        &live_snap_id,
                        &recorded_scope,
                        &prev_id,
                        &owner_key,
                    ) {
                        return Err(fail(
                            format!(
                                "LEDGER_STALE: superseded or inactive dispatch_id={prev_id} cannot complete (coord status={}, active={})",
                                cst.status, cst.dispatch_id
                            ),
                            2,
                        ));
                    }
                    cst.status = "completed".to_string();
                    cst.dispatched_at = 0;
                    cst.spent_passes += 1;
                    pending_coord_writes.push(PendingCoordWrite {
                        dir: cd.clone(),
                        state: cst,
                        mark_exhausted_if_ledger_exhausted: true,
                    });
                    ledger.meta.insert("head_sha".to_string(), head_now.clone());
                    ledger.meta.insert(
                        "bugbot_mode".to_string(),
                        cfg_upd.review.bugbot.as_str().to_string(),
                    );
                    ledger
                        .meta
                        .insert("bugbot_status".to_string(), "completed".to_string());
                    ledger.meta.insert("bugbot_tree_hash".to_string(), bb_hash);
                    ledger
                        .meta
                        .insert("bugbot_scope".to_string(), recorded_scope);
                    ledger
                        .meta
                        .insert("bugbot_snapshot_id".to_string(), live_snap_id);
                    ledger
                        .meta
                        .insert("bugbot_dispatch_id".to_string(), prev_id.clone());
                    ledger.meta.insert(
                        "bugbot_base_sha".to_string(),
                        ledger.meta["base_sha"].clone(),
                    );
                    ledger.meta.insert("bugbot_head_sha".to_string(), head_now);
                    ledger
                        .meta
                        .insert("bugbot_dispatched_at".to_string(), "0".to_string());
                    if prev_disp == 0 {
                        ledger
                            .meta
                            .insert("bugbot_dispatches".to_string(), "1".to_string());
                    }
                }
                bb_dispatch_out = Some(prev_id);
            } else {
                if bb_val == "not_run" && (prev_status == "dispatched" || prev_disp > 0) {
                    return Err(fail(
                        "LEDGER_FAIL: cannot reset bugbot_status to 'not_run' after dispatch attempts",
                        1,
                    ));
                }
                if prev_status == "dispatched" {
                    if bb_id_arg.is_empty() {
                        return Err(fail(
                            format!(
                                "LEDGER_INCOMPLETE: missing --bugbot-dispatch-id for --bugbot-status {bb_val} on active dispatch"
                            ),
                            2,
                        ));
                    }
                    if bb_id_arg != prev_id {
                        return Err(fail(
                            format!(
                                "LEDGER_STALE: late or mismatched --bugbot-dispatch-id (supplied={bb_id_arg}, recorded={prev_id}) cannot update active dispatch"
                            ),
                            2,
                        ));
                    }
                    bb_executed_terminal = true;
                    if is_hex64(&prev_snap) {
                        let cd = locked_coord_dirs.get(&prev_snap).ok_or_else(|| {
                            fail(
                                "LEDGER_STALE: snapshot lock missing during Bugbot update; retry",
                                2,
                            )
                        })?;
                        if let Some(mut cst) = read_bugbot_coord_state(cd)? {
                            if !is_active_coord_owner(
                                &cst,
                                &prev_snap,
                                &recorded_scope,
                                &prev_id,
                                &owner_key,
                            ) {
                                return Err(fail(
                                    format!(
                                        "LEDGER_STALE: superseded or inactive dispatch_id={prev_id} cannot transition to '{bb_val}' (coord status={}, active={})",
                                        cst.status, cst.dispatch_id
                                    ),
                                    2,
                                ));
                            }
                            cst.status = bb_val.clone();
                            cst.dispatched_at = 0;
                            cst.spent_passes += 1;
                            pending_coord_writes.push(PendingCoordWrite {
                                dir: cd.clone(),
                                state: cst,
                                mark_exhausted_if_ledger_exhausted: true,
                            });
                        }
                    }
                } else if prev_status == "completed" {
                    if !bb_id_arg.is_empty() {
                        return Err(fail(
                            format!(
                                "LEDGER_STALE: late {bb_val} with --bugbot-dispatch-id ({bb_id_arg}) cannot overwrite completed result ({prev_id})"
                            ),
                            2,
                        ));
                    }
                    let ls = live_scope_upd
                        .as_ref()
                        .expect("live_scope_upd populated when prev_status == completed");
                    let bb_tracked = crate::guard::scope::tracked_review_and_risk_noise_paths(ls);
                    let bb_hash = upd_tree_snap
                        .as_ref()
                        .expect("upd_tree_snap populated")
                        .bugbot_tree_hash(&repo_root, &bb_tracked, &ignored)?;
                    let head_now = if !target_commit_sha.is_empty() {
                        target_commit_sha.clone()
                    } else {
                        assert_valid_git_rev(&repo_root, "HEAD", "commit", "LEDGER_FAIL", "HEAD")?
                    };
                    let eff_mb = resolve_effective_merge_base(
                        &repo_root,
                        &ledger.meta["base_sha"],
                        &head_now,
                    )?;
                    let live_snap_id = compute_bugbot_snapshot_id(
                        &repo_root,
                        &ledger.meta["base_sha"],
                        &eff_mb,
                        &target_ref_val,
                        &head_now,
                        &bb_hash,
                        &recorded_scope,
                        cfg_upd.review.bugbot,
                    );
                    if live_snap_id == prev_snap {
                        return Err(fail(
                            format!(
                                "LEDGER_STALE: cannot overwrite fresh completed Bugbot result ({prev_id}) with '{bb_val}'"
                            ),
                            2,
                        ));
                    }
                } else if !bb_id_arg.is_empty() {
                    return Err(fail(
                        format!(
                            "LEDGER_STALE: late or mismatched --bugbot-dispatch-id ({bb_id_arg}) ignored in status '{prev_status}'"
                        ),
                        2,
                    ));
                }

                ledger.meta.insert(
                    "bugbot_mode".to_string(),
                    cfg_upd.review.bugbot.as_str().to_string(),
                );
                ledger
                    .meta
                    .insert("bugbot_status".to_string(), bb_val.clone());
                ledger
                    .meta
                    .insert("bugbot_tree_hash".to_string(), "none".to_string());
                ledger
                    .meta
                    .insert("bugbot_snapshot_id".to_string(), "none".to_string());
                ledger
                    .meta
                    .insert("bugbot_dispatch_id".to_string(), "none".to_string());
                ledger
                    .meta
                    .insert("bugbot_base_sha".to_string(), "none".to_string());
                ledger
                    .meta
                    .insert("bugbot_head_sha".to_string(), "none".to_string());
                ledger
                    .meta
                    .insert("bugbot_dispatched_at".to_string(), "0".to_string());
                if !bb_scope_arg.is_empty() {
                    ledger
                        .meta
                        .insert("bugbot_scope".to_string(), bb_scope_arg.clone());
                }
            }
        }

        if ledger.meta["head_sha"] != orig_head_sha
            && !ri_explicit
            && ledger.meta["review_independence"] == "INDEPENDENT"
        {
            ledger
                .meta
                .insert("review_independence".to_string(), "UNKNOWN".to_string());
        }

        let mut auto_delta = bb_abandoned_delta + non_bb_delta;
        let bb_pass = (auto_delta - bb_abandoned_delta) == 0
            && !bb_reused
            && (bb_executed_terminal
                || matches!(bb_val.as_str(), "completed" | "incomplete" | "failed"));
        if bb_pass {
            auto_delta += 1;
        }

        let min_next_passes = cur_passes
            .checked_add(auto_delta)
            .ok_or_else(|| fail("LEDGER_CORRUPT: pass counter overflow", 1))?;
        let new_passes = if let Some(pu) = passes_used {
            if pu < min_next_passes {
                return Err(fail(
                    format!("LEDGER_FAIL: passes_used ({pu}) cannot bypass consumed passes (minimum {min_next_passes})"),
                    1,
                ));
            }
            pu
        } else {
            min_next_passes
        };

        ledger
            .meta
            .insert("passes_used".to_string(), new_passes.to_string());
        // Bind blocker synchronization strictly to the LIVE candidate snapshot identity.
        // Never fall back to a stale recorded `bugbot_snapshot_id` (R3-01), so reviewing
        // candidate B can never clear unresolved blockers belonging to candidate A.
        if cfg_upd.review.bugbot != ReviewBugbotMode::Off
            && (!bb_val.is_empty() || need_coord_lock_for_review_sync)
        {
            let sync_tref = ledger.meta["target_ref"].as_str();
            let sync_tcommit = if sync_tref != "working_tree" {
                if !target_commit_sha.is_empty() {
                    target_commit_sha.clone()
                } else {
                    resolve_ledger_target_commit(&repo_root, sync_tref)?
                }
            } else {
                String::new()
            };
            let sync_scope_str = if !bb_scope_arg.is_empty() {
                bb_scope_arg.clone()
            } else {
                ledger
                    .meta
                    .get("bugbot_scope")
                    .cloned()
                    .unwrap_or_else(|| default_bugbot_scope(sync_tref).to_string())
            };
            let owned_sync_ls;
            let sync_ls = if let Some(ls) = live_scope_upd.as_ref() {
                ls
            } else {
                owned_sync_ls = collect_scope_data(
                    &repo_root,
                    &ledger.meta["base_sha"],
                    &sync_tcommit,
                    &ignored,
                    "LEDGER_FAIL",
                )?;
                &owned_sync_ls
            };
            let built_sync_tree = if upd_tree_snap.is_none() {
                Some(RepoTreeSnapshot::build(
                    &repo_root,
                    &sync_tcommit,
                    &ignored,
                    None,
                )?)
            } else {
                None
            };
            let sync_tree = upd_tree_snap
                .as_ref()
                .or(built_sync_tree.as_ref())
                .expect("sync_tree initialized");
            let sync_tracked = crate::guard::scope::tracked_review_and_risk_noise_paths(sync_ls);
            let (sync_snap_id, sync_head) = if let Some((sid, hd)) = computed_bb_live_snap {
                (sid, hd)
            } else {
                let sync_bb_hash =
                    sync_tree.bugbot_tree_hash(&repo_root, &sync_tracked, &ignored)?;
                let sh = if !sync_tcommit.is_empty() {
                    sync_tcommit.clone()
                } else {
                    assert_valid_git_rev(&repo_root, "HEAD", "commit", "LEDGER_FAIL", "HEAD")?
                };
                let sync_mb =
                    resolve_effective_merge_base(&repo_root, &ledger.meta["base_sha"], &sh)?;
                let sid = compute_bugbot_snapshot_id(
                    &repo_root,
                    &ledger.meta["base_sha"],
                    &sync_mb,
                    sync_tref,
                    &sh,
                    &sync_bb_hash,
                    &sync_scope_str,
                    cfg_upd.review.bugbot,
                );
                (sid, sh)
            };
            let target_dir = if let Some(dir) = locked_coord_dirs.get(&sync_snap_id) {
                Some(dir)
            } else if find_bugbot_coord_dir_readonly(&ledger_full, &sync_snap_id)?.is_some() {
                return Err(fail(
                    "LEDGER_STALE: concurrent workspace or ledger mutation during review update; retry",
                    2,
                ));
            } else {
                None
            };
            if let Some(dir) = target_dir {
                let can_clear = if sync_tref == "working_tree" {
                    true
                } else {
                    let live_chk_head =
                        try_rev_parse_commit(&repo_root, "HEAD")?.unwrap_or_default();
                    let head_ok = !live_chk_head.is_empty() && live_chk_head == sync_tcommit;
                    let mask_ok = sync_scope_str != "full_committed"
                        || !repo_has_uncommitted_masking_changes(&repo_root, &ignored, None)?;
                    head_ok && mask_ok
                };
                let sync_contracts: Vec<String> = sync_ls
                    .review_files
                    .iter()
                    .filter(|f| test_contract_path(f))
                    .cloned()
                    .collect();
                let sync_risk_noise = risk_bearing_noise_paths(sync_ls);
                let mut unit_hashes = HashMap::with_capacity(ledger.units.len());
                for u in &ledger.units {
                    let mut paths = split_canonical_path_csv(&u.files_csv);
                    paths.extend(sync_contracts.iter().cloned());
                    paths.extend(sync_risk_noise.iter().cloned());
                    let uh = sync_tree.scope_paths_tree_hash(&repo_root, &paths, &ignored)?;
                    unit_hashes.insert(u.unit_id.clone(), uh);
                }
                let cu_hash_live = if upd_tree_snap.is_some() && live_scope_upd.is_some() {
                    // Both synchronization inputs borrow the same update snapshot and scope.
                    full_scope_hash()?
                } else {
                    sync_tree.scope_paths_tree_hash(
                        &repo_root,
                        cross_unit_scope_paths(&sync_tracked),
                        &ignored,
                    )?
                };
                let fr_hash_live = cu_hash_live.clone();
                let sync_overall = eval_scope_overall_risk(sync_ls);
                let sync_size = get_tshirt_size_with_thresholds(
                    sync_ls.review_files.len(),
                    sync_ls.total_lines,
                    &cfg_upd.review.sizing,
                );
                let sync_guidance = crate::guard::scope::derive_review_guidance(
                    sync_size,
                    sync_overall.risk_level,
                    &sync_overall.risk_signals,
                    &sync_ls.review_files,
                    &sync_contracts,
                    &sync_ls.noise_files,
                );
                let live_requires_indep = matches!(sync_overall.risk_level, "HIGH" | "CRITICAL")
                    || ledger
                        .units
                        .iter()
                        .any(|u| matches!(u.risk.as_str(), "HIGH" | "CRITICAL"))
                    || sync_guidance.final_review_required;
                let freshness = LiveCandidateFreshness {
                    can_clear,
                    live_requires_indep,
                    live_head: &sync_head,
                    orig_head: &orig_head_sha,
                    unit_hashes,
                    cross_unit_hash: cu_hash_live,
                    final_review_hash: fr_hash_live,
                    reviewed_unit_now: if st_val == "REVIEWED" {
                        found_idx.map(|i| ledger.units[i].unit_id.as_str())
                    } else {
                        None
                    },
                    reviewed_cross_unit_now: cu_val == "REVIEWED",
                    reviewed_final_review_now: fr_val == "REVIEWED",
                };
                sync_ledger_blockers_for_snapshot(
                    dir,
                    &sync_snap_id,
                    &ledger,
                    &owner_key,
                    Some(&freshness),
                    &mut pending_coord_writes,
                )?;
            }
        }
        if new_passes > cur_passes {
            let delta = new_passes - cur_passes;
            let scope_lbl = if unit_pass {
                ledger.units[found_idx.expect("unit_pass implies found_idx")]
                    .unit_id
                    .clone()
            } else if cu_pass {
                "cross_unit".to_string()
            } else if fr_pass || ledger_sp_pass {
                "final_review".to_string()
            } else if bb_pass || bb_abandoned_delta > 0 || !bb_val.is_empty() {
                "bugbot".to_string()
            } else {
                "manual".to_string()
            };
            let mut kind_lbl = if unit_pass && !st_val.is_empty() {
                format!("unit:{st_val}")
            } else if cu_pass {
                format!("cross_unit:{cu_val}")
            } else if fr_pass {
                format!("final_review:{fr_val}")
            } else if ledger_sp_pass || added_new_spec {
                if found_idx.is_none() {
                    "ledger:specialists".to_string()
                } else {
                    "unit:specialists".to_string()
                }
            } else if let Some(ab_kind) = bb_abandoned_kind {
                ab_kind.to_string()
            } else if bb_pass || !bb_val.is_empty() {
                format!("bugbot:{bb_val}")
            } else {
                "explicit_passes".to_string()
            };
            if new_passes > min_next_passes && !kind_lbl.contains("explicit_passes") {
                kind_lbl.push_str(":explicit_passes");
            }
            ledger.pass_entries.push(PassLogEntry {
                seq: new_passes,
                scope: scope_lbl,
                kind: kind_lbl,
                delta,
            });
        }

        if let Some(mp) = max_passes {
            if mp < cur_max_passes {
                ledger
                    .meta
                    .insert("adaptive_cap_restricted".to_string(), "true".to_string());
            }
            ledger.meta.insert("max_passes".to_string(), mp.to_string());
        }
        let eff_max_p: i64 = ledger.meta["max_passes"].parse().unwrap_or(0);
        if !budget_status.trim().is_empty() {
            let bs = budget_status.trim().to_ascii_uppercase();
            if bs != "OK" && bs != "EXHAUSTED" {
                return Err(fail(
                    format!("LEDGER_FAIL: invalid --budget-status '{bs}'"),
                    1,
                ));
            }
            if bs == "OK"
                && ledger.meta.get("budget_status").map(String::as_str) == Some("EXHAUSTED")
            {
                return Err(fail(
                    "LEDGER_FAIL: cannot reset EXHAUSTED budget_status to OK",
                    1,
                ));
            }
            if bs == "OK" && eff_max_p > 0 && new_passes > eff_max_p {
                return Err(fail(
                    format!("LEDGER_FAIL: cannot set budget_status=OK while passes_used ({new_passes}) exceeds max_passes ({eff_max_p})"),
                    1,
                ));
            }
            ledger.meta.insert("budget_status".to_string(), bs);
        } else if eff_max_p > 0 && new_passes > eff_max_p {
            ledger
                .meta
                .insert("budget_status".to_string(), "EXHAUSTED".to_string());
        }

        let ledger_exhausted = ledger.meta.get("budget_status").map(String::as_str)
            == Some("EXHAUSTED")
            || (eff_max_p > 0 && new_passes >= eff_max_p);
        if reconciled {
            if adaptive_source.is_none() {
                validate_reconciliation_history(&repo_root, &ledger_full, &ledger, &[], false)?;
            }
            let now_cfg = resolve_config(Some(&repo_root), None, &[]);
            if now_cfg.key_validation_error("review.bugbot").is_some() || now_cfg.config != cfg_upd
            {
                return Err(fail(
                    "LEDGER_STALE: reconciliation policy changed during update",
                    2,
                ));
            }
            let now_head = if live_target.is_empty() {
                assert_valid_git_rev(&repo_root, "HEAD", "commit", "LEDGER_FAIL", "HEAD")?
            } else {
                resolve_ledger_target_commit(&repo_root, &recorded_target)?
            };
            let scope = collect_scope_data(
                &repo_root,
                &ledger.meta["base_sha"],
                &live_target,
                &ignored,
                "LEDGER_FAIL",
            )?;
            let paths = crate::guard::scope::tracked_review_and_risk_noise_paths(&scope);
            let hash = RepoTreeSnapshot::build(&repo_root, &live_target, &ignored, None)?
                .bugbot_tree_hash(&repo_root, &paths, &ignored)?;
            require_reconciled_candidate(
                &repo_root, &ledger, &ignored, &now_head, &hash, &cfg_upd,
            )?;
        }
        if !reconciled
            && review_evidence
            && !live_target.is_empty()
            && resolve_ledger_target_commit(&repo_root, &recorded_target)? != live_target
        {
            return Err(fail(
                "LEDGER_STALE: committed review snapshot changed during update; use --action reconcile",
                2,
            ));
        }
        if let Some(raw) = adaptive_source {
            let digest = archive_ledger_source(&repo_root, &ledger_full, raw.as_bytes())?;
            ledger.meta.remove("adaptive_transition");
            ledger
                .meta
                .insert("reconciled_from_sha256".to_string(), digest);
            validate_reconciliation_history(&repo_root, &ledger_full, &ledger, &[], false)?;
        }
        // Validate/serialize before flushing coord state so serialization errors never mutate state.
        let rendered = serialize_review_ledger(&ledger)?;
        // Flush coord state before mutating ledger so a crash never drops blocker updates.
        flush_pending_coord_writes(pending_coord_writes, ledger_exhausted, eff_max_p)?;
        write_atomic_lf(&ledger_full, &rendered)?;
        update_active_ledger_pointer(&ledger_full)?;
        let mut msg = format!("LEDGER_UPDATED: path={ledger_rel}");
        if let Some(dec) = bb_decision {
            msg.push_str(&format!(" bugbot_decision={dec}"));
        }
        if let Some(did) = bb_dispatch_out {
            msg.push_str(&format!(" bugbot_dispatch_id={did}"));
        }
        if bb_reused {
            msg.push_str(" bugbot_reused=true");
        }
        if is_idempotent_unit_noop {
            msg.push_str(" idempotent_noop=true");
        }
        return Ok((msg, 0));
    }

    // check
    let chk_res = invoke_review_ledger_check(&repo_root, &ledger_full, &ledger_rel, &ignored)?;
    Ok((chk_res.message, 0))
}

fn replace_run_chars(input: &str, targets: &[char], replacement: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_run = false;
    for ch in input.chars() {
        if targets.contains(&ch) {
            if !in_run {
                out.push_str(replacement);
                in_run = true;
            }
        } else {
            in_run = false;
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{
        initial_ledger_feasibility, invoke_review_ledger_check_for_commit, run as ledger_run,
        ResolvedConfig, ReviewBugbotMode,
    };
    use crate::fs::write_atomic_lf;
    use crate::guard::runs::{new_run, resolve_artifact_path, resolve_run, ArtifactPurpose};
    use crate::guard::test_support::{git_ok, init_test_repo};
    use crate::guard::verify::verify_run;
    use std::fs;

    fn capacity_test_config() -> ResolvedConfig {
        ResolvedConfig {
            config: crate::config::B3Config::default(),
            sources: std::collections::BTreeMap::from([(
                "review.max_iterations".to_string(),
                crate::config::ConfigSource::Default,
            )]),
            warnings: Vec::new(),
            invalid_keys: std::collections::BTreeMap::new(),
            layer_errors: Vec::new(),
            personal_path: std::path::PathBuf::new(),
            project_path: None,
            files_read: 0,
        }
    }

    fn capacity_fields(lines: &[String]) -> std::collections::HashMap<&str, &str> {
        lines
            .iter()
            .map(|line| line.split_once('=').unwrap())
            .collect()
    }

    #[test]
    fn initial_ledger_feasibility_arithmetic_matrix() {
        let cfg = capacity_test_config();
        for size in ["XS", "S", "M", "L", "XL", "XXL"] {
            for risk in ["LOW", "MEDIUM", "HIGH", "CRITICAL"] {
                for count in [0usize, 1, 4, 5, 6, 8, 12, 18] {
                    for dynamic_trigger in [false, true] {
                        let broad = ["L", "XL", "XXL"].contains(&size);
                        let cross = broad && count > 1;
                        let final_required =
                            dynamic_trigger || broad || ["HIGH", "CRITICAL"].contains(&risk);
                        let minimum = count as i64 + i64::from(cross) + i64::from(final_required);
                        let default_cap = match size {
                            "L" | "XL" => 12,
                            "XXL" => (24i64).max(2 + (count.max(1) as i64 * 5 + 1) / 2),
                            _ => 5,
                        };
                        for explicit in [None, Some(1), Some(5), Some(i64::MAX)] {
                            let result = initial_ledger_feasibility(
                                size,
                                risk,
                                count,
                                final_required,
                                &cfg,
                                explicit,
                            );
                            let fields = capacity_fields(&result);
                            let cap = explicit.unwrap_or(default_cap);
                            let slack = cap - minimum;
                            assert_eq!(fields["capacity_cap"], cap.to_string());
                            assert_eq!(fields["capacity_spent"], "0");
                            assert_eq!(fields["capacity_remaining"], cap.to_string());
                            assert_eq!(fields["capacity_unit_charges"], count.to_string());
                            assert_eq!(fields["capacity_cross_unit_required"], cross.to_string());
                            assert_eq!(
                                fields["capacity_final_review_required"],
                                final_required.to_string()
                            );
                            assert_eq!(
                                fields["capacity_minimum_remaining_charges"],
                                minimum.to_string()
                            );
                            assert_eq!(fields["capacity_planning_slack"], slack.to_string());
                            assert_eq!(fields["capacity_deficit"], (-slack).max(0).to_string());
                            assert_eq!(
                                fields["capacity_remediation_headroom"],
                                slack.max(0).to_string()
                            );
                            assert_eq!(fields["capacity_gate_acceptance"], "NOT_EVALUATED");
                            assert_eq!(
                                fields["capacity_ledger_required"],
                                final_required.to_string()
                            );
                            let expected = if !final_required {
                                "LEDGER_NOT_REQUIRED"
                            } else if slack < 0 {
                                "INSUFFICIENT"
                            } else if slack == 0 {
                                "NO_REMEDIATION_HEADROOM"
                            } else {
                                "FEASIBLE_MINIMUM"
                            };
                            assert_eq!(
                                fields["capacity_disposition"], expected,
                                "{size}/{risk}/{count}/{explicit:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn initial_ledger_feasibility_config_and_shared_budget_unknown() {
        let mut cfg = capacity_test_config();
        cfg.config.review.max_iterations = 7;
        cfg.sources.insert(
            "review.max_iterations".to_string(),
            crate::config::ConfigSource::Project,
        );
        let result = initial_ledger_feasibility("S", "HIGH", 6, true, &cfg, None);
        let fields = capacity_fields(&result);
        assert_eq!(fields["capacity_cap"], "7");
        assert_eq!(
            fields["capacity_cap_source"],
            "review.max_iterations:project"
        );
        assert_eq!(fields["capacity_disposition"], "NO_REMEDIATION_HEADROOM");
        cfg.config.review.bugbot = ReviewBugbotMode::Auto;
        let result = initial_ledger_feasibility("S", "LOW", 1, false, &cfg, None);
        assert_eq!(
            capacity_fields(&result)["capacity_shared_budget"],
            "OPTIONAL_EXCLUDED"
        );
        assert_eq!(
            capacity_fields(&result)["capacity_disposition"],
            "LEDGER_NOT_REQUIRED"
        );
        cfg.config.review.bugbot = ReviewBugbotMode::Required;
        let result = initial_ledger_feasibility("S", "LOW", 1, false, &cfg, Some(20));
        let fields = capacity_fields(&result);
        assert_eq!(fields["capacity_disposition"], "UNKNOWN");
        assert_eq!(fields["capacity_shared_budget"], "UNKNOWN");
        assert_eq!(fields["capacity_ledger_required"], "true");
        assert_eq!(fields["capacity_gate_acceptance"], "NOT_EVALUATED");
        cfg.config.review.bugbot = ReviewBugbotMode::Off;
        // Any invalid configuration leaves the overall feasibility observation unknown.
        cfg.invalid_keys
            .insert("models.routing".to_string(), vec!["invalid".to_string()]);
        let result = initial_ledger_feasibility("XS", "LOW", 1, false, &cfg, None);
        assert_eq!(capacity_fields(&result)["capacity_disposition"], "UNKNOWN");
        cfg.invalid_keys.remove("models.routing");
        // Relevant invalid configuration cannot be interpreted as successful feasibility
        // using only its fallback values, even with a large explicit cap.
        for key in [
            "review.max_iterations",
            "review.sizing.xs_max_loc",
            "parallel.max_concurrency",
        ] {
            cfg.invalid_keys
                .insert(key.to_string(), vec!["invalid".to_string()]);
            let result = initial_ledger_feasibility("S", "HIGH", 5, true, &cfg, Some(20));
            let fields = capacity_fields(&result);
            assert_eq!(fields["capacity_disposition"], "UNKNOWN");
            assert_eq!(fields["capacity_config_known"], "false");
            assert_eq!(fields["capacity_ledger_required"], "unknown");
            cfg.invalid_keys.remove(key);
        }
        cfg.warnings
            .push("invalid max_iterations; keeping previous value".to_string());
        let result = initial_ledger_feasibility("S", "HIGH", 4, true, &cfg, None);
        let fields = capacity_fields(&result);
        assert_eq!(fields["capacity_disposition"], "UNKNOWN");
        assert_eq!(fields["capacity_shared_budget"], "UNKNOWN");
        cfg.warnings.clear();
        cfg.layer_errors.push("unreadable layer".to_string());
        let result = initial_ledger_feasibility("S", "HIGH", 4, true, &cfg, None);
        assert_eq!(capacity_fields(&result)["capacity_disposition"], "UNKNOWN");
    }

    #[test]
    fn v295_same_snapshot_full_scope_hash_computed_once() {
        use super::{lazy_full_scope_hash, RepoTreeSnapshot};
        use std::cell::Cell;
        use std::path::Path;

        let (repo, _state) = init_test_repo("v295-ledger-hash");
        write_atomic_lf(&repo.join("a.txt"), "a\n").unwrap();
        git_ok(&repo, &["add", "a.txt"]);
        git_ok(&repo, &["commit", "-m", "a"]);
        let head = git_ok(&repo, &["rev-parse", "HEAD"]);
        let repo_str = repo.as_str();
        let root = Path::new(&repo_str);
        let paths = vec!["a.txt".to_string()];
        let ignores = vec!["a.txt".to_string()];
        let wt = RepoTreeSnapshot::build(root, "", &[], None).unwrap();
        let RepoTreeSnapshot::WorkingTree(ref maps) = wt else {
            panic!("expected owned working tree");
        };
        let wt_ref = RepoTreeSnapshot::WorkingTreeRef(maps);
        let commit = RepoTreeSnapshot::build(root, &head, &[], None).unwrap();
        for snap in [&wt, &wt_ref, &commit] {
            for ignore in [&[][..], ignores.as_slice()] {
                let expected = snap.scope_paths_tree_hash(root, &paths, ignore).unwrap();
                let count = Cell::new(0);
                let mut digest = lazy_full_scope_hash(|| {
                    count.set(count.get() + 1);
                    snap.scope_paths_tree_hash(root, &paths, ignore)
                });
                assert_eq!(count.get(), 0, "skipped branches must not hash");
                for _ in 0..3 {
                    assert_eq!(digest().unwrap(), expected);
                }
                assert_eq!(count.get(), 1);
                if !ignore.is_empty() {
                    assert_eq!(expected, "none");
                }
            }
        }
    }

    #[test]
    fn working_tree_commit_bound_ledger_caches_exact_commit_receipt_and_excludes_ancestor_only() {
        let (repo, _state) = init_test_repo("ledger-cache");
        fs::create_dir_all(repo.join("docs")).unwrap();
        write_atomic_lf(&repo.join(".gitignore"), ".b3/\n").unwrap();
        write_atomic_lf(&repo.join("docs/a.md"), "v0\n").unwrap();
        git_ok(&repo, &["add", ".gitignore", "docs/a.md"]);
        git_ok(&repo, &["commit", "-m", "c0"]);
        let c0 = git_ok(&repo, &["rev-parse", "HEAD"]);

        write_atomic_lf(&repo.join("docs/a.md"), "v1\n").unwrap();
        git_ok(&repo, &["add", "docs/a.md"]);
        git_ok(&repo, &["commit", "-m", "c1"]);

        let r_str = repo.as_str();
        let run_id = new_run(&r_str, "ledcache", "20261201-2035", "ship").unwrap();
        let run_dir = resolve_run(&r_str, &run_id, "ship", false)
            .unwrap()
            .trim()
            .replace('\\', "/");
        let anc_arg = format!("{run_dir}/evidence/anc.verify");
        let exact_arg = format!("{run_dir}/evidence/exact.verify");
        let led_arg = format!("{run_dir}/evidence/ledger.md");

        assert_eq!(
            verify_run(
                &r_str,
                "echo anc",
                &anc_arg,
                "U01",
                "scoped",
                "docs/a.md",
                "",
                ""
            )
            .unwrap()
            .1,
            0
        );

        git_ok(&repo, &["commit", "--allow-empty", "-m", "c2"]);
        let c2 = git_ok(&repo, &["rev-parse", "HEAD"]);
        assert_eq!(
            verify_run(
                &r_str,
                "echo exact",
                &exact_arg,
                "U01",
                "scoped",
                "docs/a.md",
                "",
                ""
            )
            .unwrap()
            .1,
            0
        );

        let (led_full, led_rel) =
            resolve_artifact_path(&repo, &led_arg, ArtifactPurpose::ReviewLedger).unwrap();
        let (_, exact_rel) =
            resolve_artifact_path(&repo, &exact_arg, ArtifactPurpose::VerifyReceipt).unwrap();
        assert_eq!(
            ledger_run(
                &r_str,
                "init",
                &led_arg,
                &c0,
                "",
                "",
                0,
                None,
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "INDEPENDENT",
                "",
                "",
                "",
                "",
                "",
                None,
                false,
            )
            .unwrap()
            .1,
            0
        );

        assert_eq!(
            ledger_run(
                &r_str, "update", &led_arg, "", "", "", 0, None, "U01", "REVIEWED", "none", "", "",
                &exact_arg, "", "", "", "", "", "", "", "", None, false,
            )
            .unwrap()
            .1,
            0
        );
        let chk_exact =
            invoke_review_ledger_check_for_commit(&repo, &led_full, &led_rel, &[], Some(&c2))
                .unwrap();
        assert_eq!(chk_exact.ledger.verified_receipts.len(), 1);
        assert_eq!(chk_exact.ledger.verified_receipts[0].unit_id, "U01");
        assert_eq!(
            chk_exact.ledger.verified_receipts[0].receipt_path,
            exact_rel
        );
        assert_eq!(chk_exact.ledger.verified_receipts[0].target_commit_sha, c2);

        assert_eq!(
            ledger_run(
                &r_str, "update", &led_arg, "", "", "", 0, None, "U01", "REVIEWED", "none", "", "",
                &anc_arg, "", "", "", "", "", "", "", "", None, false,
            )
            .unwrap()
            .1,
            0
        );
        let chk_anc =
            invoke_review_ledger_check_for_commit(&repo, &led_full, &led_rel, &[], Some(&c2))
                .unwrap();
        assert!(
            chk_anc.ledger.verified_receipts.is_empty(),
            "ancestor-only receipt must not populate verified_receipts"
        );

        let ro_pass = super::inspect_review_ledger_readonly(&repo, &led_arg, &[], None);
        assert!(matches!(ro_pass.state, super::ReviewState::Ready { .. }));
        assert_eq!(ro_pass.unit_count, 1);
        assert!(ro_pass.blocking_units.is_empty());

        // Pending unit -> INCOMPLETE with blocking_units = ["U01"] without mutating ledger.
        assert_eq!(
            ledger_run(
                &r_str, "update", &led_arg, "", "", "", 0, None, "U01", "PENDING", "none", "", "",
                "", "", "", "", "", "", "", "", "", None, false,
            )
            .unwrap()
            .1,
            0
        );
        let ro_inc = super::inspect_review_ledger_readonly(&repo, &led_arg, &[], None);
        assert_eq!(ro_inc.state, super::ReviewState::Incomplete);
        assert_eq!(ro_inc.blocking_units, vec!["U01".to_string()]);
    }

    #[test]
    fn resolve_bugbot_coord_base_dir_rejects_unsafe_link_or_non_dir() {
        use super::resolve_bugbot_coord_base_dir;
        use crate::guard::test_support::TempDirGuard;

        let tmp = TempDirGuard::new("coord-base-safe");
        let run_root = tmp.join("run");
        let ev_dir = run_root.join("evidence");
        let target_dir = tmp.join("outside");
        fs::create_dir_all(&ev_dir).unwrap();
        fs::create_dir_all(&target_dir).unwrap();

        // File in place of sibling `review-loop` fails closed.
        let sibling_rl = run_root.join("review-loop");
        fs::write(&sibling_rl, "not-a-dir").unwrap();
        let err_file = resolve_bugbot_coord_base_dir(&ev_dir.join("ledger.md")).unwrap_err();
        assert!(err_file.message.contains("not a safe directory"));
        fs::remove_file(&sibling_rl).unwrap();

        // Symlink / Windows junction in place of `review-loop` fails closed.
        #[cfg(unix)]
        std::os::unix::fs::symlink(&target_dir, &sibling_rl).unwrap();
        #[cfg(windows)]
        {
            let st = std::process::Command::new("cmd")
                .args([
                    "/C",
                    "mklink",
                    "/J",
                    &sibling_rl.to_string_lossy(),
                    &target_dir.to_string_lossy(),
                ])
                .output()
                .unwrap();
            assert!(st.status.success(), "{st:?}");
        }
        let err_link = resolve_bugbot_coord_base_dir(&ev_dir.join("ledger.md")).unwrap_err();
        assert!(err_link.message.contains("not a safe directory"));
    }

    #[test]
    fn h01_sync_ledger_blockers_preserves_unresolved_blocker_on_fresh_or_reset_ledger() {
        use super::{
            read_bugbot_coord_state, sha256_bytes_hex, sync_ledger_blockers,
            write_bugbot_coord_state, BugbotCoordState, ReviewLedger,
        };
        use crate::guard::test_support::TempDirGuard;
        use std::collections::{BTreeMap, HashMap};

        let tmp = TempDirGuard::new("h01-coord-blockers");
        let coord_dir = tmp.join("coord");
        fs::create_dir_all(&coord_dir).unwrap();

        let owner = "evidence/ledger.md";
        let owner_key = sha256_bytes_hex(owner.as_bytes());
        let mut blockers = BTreeMap::new();
        blockers.insert(owner_key.clone(), "F1:HIGH:open".to_string());

        let initial = BugbotCoordState {
            snapshot_id: "snap-1".to_string(),
            attempt_seq: 1,
            epoch: "epoch-1".to_string(),
            status: "completed".to_string(),
            dispatch_id: "disp-1".to_string(),
            dispatched_at: 100,
            owner_ledger: owner.to_string(),
            tree_hash: "tree-1".to_string(),
            scope: "src/lib.rs".to_string(),
            base_sha: "base-1".to_string(),
            head_sha: "head-1".to_string(),
            spent_passes: 1,
            effective_max_passes: 3,
            budget_exhausted: false,
            blockers,
        };
        write_bugbot_coord_state(&coord_dir, &initial).unwrap();

        // Fresh/reset ledger (passes_used = 0) with no findings must NOT clear the blocker.
        let mut meta = HashMap::new();
        meta.insert("bugbot_snapshot_id".to_string(), "snap-1".to_string());
        meta.insert("bugbot_dispatch_id".to_string(), "disp-1".to_string());
        meta.insert("passes_used".to_string(), "0".to_string());
        let reset_ledger = ReviewLedger {
            meta,
            units: Vec::new(),
            pass_entries: Vec::new(),
            verified_receipts: Vec::new(),
        };
        let mut pending = Vec::new();
        sync_ledger_blockers(&coord_dir, &reset_ledger, owner, &mut pending).unwrap();
        assert!(
            pending.is_empty(),
            "reset ledger (passes_used=0) must not queue blocker removal"
        );
        let after_reset = read_bugbot_coord_state(&coord_dir).unwrap().unwrap();
        assert_eq!(
            after_reset.blockers.get(&owner_key).map(String::as_str),
            Some("F1:HIGH:open"),
            "unresolved blocker must survive reset ledger sync"
        );

        // A ledger that actually executed a review pass (passes_used >= 1) AND has an
        // INCOMPLETE unit must still NOT clear the existing blocker (H01).
        let mut meta_pass = reset_ledger.meta.clone();
        meta_pass.insert("passes_used".to_string(), "1".to_string());
        let incomplete_ledger = ReviewLedger {
            meta: meta_pass.clone(),
            units: vec![super::LedgerUnit {
                unit_id: "U01".to_string(),
                status: "INCOMPLETE".to_string(),
                findings: "none".to_string(),
                ..Default::default()
            }],
            pass_entries: Vec::new(),
            verified_receipts: Vec::new(),
        };
        let mut pending_inc = Vec::new();
        sync_ledger_blockers(&coord_dir, &incomplete_ledger, owner, &mut pending_inc).unwrap();
        assert!(
            pending_inc.is_empty(),
            "INCOMPLETE unit with passes_used=1 must not queue blocker removal"
        );

        // Missing or non-terminal cross_unit_status must NOT clear the blocker (U03-2).
        let pending_cu_ledger = ReviewLedger {
            meta: meta_pass.clone(),
            units: vec![super::LedgerUnit {
                unit_id: "U01".to_string(),
                status: "REVIEWED".to_string(),
                findings: "none".to_string(),
                ..Default::default()
            }],
            pass_entries: Vec::new(),
            verified_receipts: Vec::new(),
        };
        let mut pending_cu = Vec::new();
        sync_ledger_blockers(&coord_dir, &pending_cu_ledger, owner, &mut pending_cu).unwrap();
        assert!(
            pending_cu.is_empty(),
            "missing/non-terminal cross_unit_status must not queue blocker removal"
        );

        // Only a completed pass (passes_used >= 1) with all units REVIEWED, terminal
        // cross_unit_status (REVIEWED|N_A), and no blocking findings may clear the blocker.
        meta_pass.insert("cross_unit_status".to_string(), "N_A".to_string());
        let passed_ledger = ReviewLedger {
            meta: meta_pass,
            units: vec![super::LedgerUnit {
                unit_id: "U01".to_string(),
                status: "REVIEWED".to_string(),
                findings: "none".to_string(),
                ..Default::default()
            }],
            pass_entries: Vec::new(),
            verified_receipts: Vec::new(),
        };
        let mut pending_pass = Vec::new();
        sync_ledger_blockers(&coord_dir, &passed_ledger, owner, &mut pending_pass).unwrap();
        assert_eq!(pending_pass.len(), 1);
        for w in pending_pass {
            write_bugbot_coord_state(&w.dir, &w.state).unwrap();
        }
        let after_pass = read_bugbot_coord_state(&coord_dir).unwrap().unwrap();
        assert!(
            after_pass.blockers.is_empty(),
            "blocker must clear after a completed review pass with all units REVIEWED and no blocking findings"
        );
    }

    #[test]
    fn pr101b_h01_cross_unit_blocker_needs_cross_unit_resolution() {
        use super::{
            read_bugbot_coord_state, sha256_bytes_hex, sync_ledger_blockers,
            write_bugbot_coord_state, BugbotCoordState, LedgerUnit, ReviewLedger,
        };
        use crate::guard::test_support::TempDirGuard;

        let tmp = TempDirGuard::new("pr101b-h01");
        let dir = tmp.join("coord");
        fs::create_dir_all(&dir).unwrap();
        let owner = "review-loop/a/ledger.md";
        let key = sha256_bytes_hex(owner.as_bytes());
        let sibling_key = sha256_bytes_hex(b"review-loop/b/ledger.md");
        let mut state = BugbotCoordState {
            snapshot_id: "snapshot-a".to_string(),
            dispatch_id: "dispatch-a".to_string(),
            status: "completed".to_string(),
            owner_ledger: owner.to_string(),
            ..Default::default()
        };
        state
            .blockers
            .insert(key.clone(), "cross_unit:BLOCKED".to_string());
        state
            .blockers
            .insert(sibling_key.clone(), "U03:BLOCKED:F03 OPEN".to_string());
        let mut ledger = ReviewLedger {
            meta: [
                ("bugbot_snapshot_id".to_string(), state.snapshot_id.clone()),
                ("bugbot_dispatch_id".to_string(), state.dispatch_id.clone()),
                ("passes_used".to_string(), "3".to_string()),
                ("size_class".to_string(), "L".to_string()),
                ("review_independence".to_string(), "INDEPENDENT".to_string()),
                ("unit_count".to_string(), "2".to_string()),
            ]
            .into_iter()
            .collect(),
            units: ["U01", "U02"]
                .into_iter()
                .map(|id| LedgerUnit {
                    unit_id: id.to_string(),
                    status: "REVIEWED".to_string(),
                    findings: "none".to_string(),
                    ..Default::default()
                })
                .collect(),
            pass_entries: Vec::new(),
            verified_receipts: Vec::new(),
        };

        for status in ["INCOMPLETE", "PENDING", "STALE", "N_A", "REVIEWED"] {
            write_bugbot_coord_state(&dir, &state).unwrap();
            ledger
                .meta
                .insert("cross_unit_status".to_string(), status.to_string());
            let mut pending = Vec::new();
            sync_ledger_blockers(&dir, &ledger, owner, &mut pending).unwrap();
            for write in pending {
                write_bugbot_coord_state(&write.dir, &write.state).unwrap();
            }
            let after = read_bugbot_coord_state(&dir).unwrap().unwrap();
            assert_eq!(
                after.blockers.get(&sibling_key),
                state.blockers.get(&sibling_key)
            );
            assert_eq!(
                after.blockers.contains_key(&key),
                status != "REVIEWED",
                "required cross-unit status {status} on a multi-unit L ledger"
            );
        }
    }

    #[test]
    fn r004_bugbot_redispatch_preserves_existing_coord_blockers_when_not_completed() {
        use super::{
            parse_review_ledger, read_bugbot_coord_state, resolve_bugbot_coord_dir,
            serialize_review_ledger, write_bugbot_coord_state,
        };
        use crate::guard::test_support::TempDirGuard;

        struct PersonalConfigGuard(Option<Option<String>>);
        impl Drop for PersonalConfigGuard {
            fn drop(&mut self) {
                crate::config::swap_test_config_personal_override(self.0.take());
            }
        }

        let (repo, _state) = init_test_repo("r004-redispatch-blockers");
        let cfg_dir = TempDirGuard::new("r004-personal-cfg");
        let cfg_path = cfg_dir.join("config.toml");
        write_atomic_lf(&cfg_path, "[review]\nbugbot = \"auto\"\n").unwrap();
        let _cfg_guard = PersonalConfigGuard(crate::config::swap_test_config_personal_override(
            Some(Some(cfg_path.to_string_lossy().into_owned())),
        ));

        fs::create_dir_all(repo.join("docs")).unwrap();
        write_atomic_lf(&repo.join(".gitignore"), ".b3/\n").unwrap();
        write_atomic_lf(&repo.join("docs/a.md"), "v0\n").unwrap();
        git_ok(&repo, &["add", ".gitignore", "docs/a.md"]);
        git_ok(&repo, &["commit", "-m", "c0"]);
        let c0 = git_ok(&repo, &["rev-parse", "HEAD"]);

        write_atomic_lf(&repo.join("docs/a.md"), "v1\n").unwrap();
        git_ok(&repo, &["add", "docs/a.md"]);
        git_ok(&repo, &["commit", "-m", "c1"]);

        let r_str = repo.as_str();
        let run_id = new_run(&r_str, "r004bb", "20261201-2040", "ship").unwrap();
        let run_dir = resolve_run(&r_str, &run_id, "ship", false)
            .unwrap()
            .trim()
            .replace('\\', "/");
        let led_arg = format!("{run_dir}/evidence/ledger.md");
        let (led_full, _led_rel) =
            resolve_artifact_path(&repo, &led_arg, ArtifactPurpose::ReviewLedger).unwrap();

        assert_eq!(
            ledger_run(
                &r_str,
                "init",
                &led_arg,
                &c0,
                "",
                "",
                0,
                Some(3),
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "INDEPENDENT",
                "",
                "",
                "",
                "",
                "",
                None,
                false,
            )
            .unwrap()
            .1,
            0
        );

        assert_eq!(
            ledger_run(
                &r_str,
                "update",
                &led_arg,
                "",
                "",
                "",
                0,
                None,
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "dispatched",
                "",
                "",
                "",
                "",
                None,
                false,
            )
            .unwrap()
            .1,
            0
        );

        let mut led_after_first = parse_review_ledger(&led_full).unwrap();
        let snap_id = led_after_first.meta["bugbot_snapshot_id"].clone();
        let coord_dir = resolve_bugbot_coord_dir(&led_full, &snap_id).unwrap();
        let root = coord_dir.parent().unwrap();
        let lock_path = root.join(".state.lock");
        let ledger_before = fs::read(&led_full).unwrap();
        let coord_before = fs::read(coord_dir.join("state.kv")).unwrap();
        let repeat_dispatch = || {
            ledger_run(
                &r_str,
                "update",
                &led_arg,
                "",
                "",
                "",
                0,
                None,
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "dispatched",
                "",
                "",
                "",
                "",
                None,
                false,
            )
        };
        // Actual native ownership: no synthetic lock, no platform shim or sleeps.
        // Holder remains alive throughout the contender's bounded acquisition loop.
        let holder = crate::guard::runs::StateLockGuard::acquire(root, "TEST").unwrap();
        let token = fs::read(&lock_path).unwrap();
        let busy = repeat_dispatch().unwrap_err();
        assert_eq!(busy.code, 1);
        assert!(busy.message.contains("state lock held by another process"));
        assert!(busy
            .message
            .contains(&lock_path.to_string_lossy().into_owned()));
        assert_eq!(fs::read(&lock_path).unwrap(), token);
        assert_eq!(fs::read(&led_full).unwrap(), ledger_before);
        assert_eq!(fs::read(coord_dir.join("state.kv")).unwrap(), coord_before);
        drop(holder);
        assert!(!lock_path.exists());
        let inflight = repeat_dispatch().unwrap_err();
        assert_eq!(inflight.code, 2);
        assert!(inflight.message.contains("bugbot_decision=IN_FLIGHT"));
        assert_eq!(fs::read(&led_full).unwrap(), ledger_before);
        assert_eq!(fs::read(coord_dir.join("state.kv")).unwrap(), coord_before);
        let mut cst = read_bugbot_coord_state(&coord_dir).unwrap().unwrap();
        cst.status = "timed_out".to_string();
        cst.dispatched_at = 0;
        cst.blockers
            .insert("legacy_key".to_string(), "F01:HIGH:open".to_string());
        write_bugbot_coord_state(&coord_dir, &cst).unwrap();

        // Back-date ledger dispatched_at so re-dispatch proceeds past the in-flight timeout.
        led_after_first
            .meta
            .insert("bugbot_dispatched_at".to_string(), "1".to_string());
        write_atomic_lf(
            &led_full,
            &serialize_review_ledger(&led_after_first).unwrap(),
        )
        .unwrap();

        assert_eq!(
            ledger_run(
                &r_str,
                "update",
                &led_arg,
                "",
                "",
                "",
                0,
                None,
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "",
                "dispatched",
                "",
                "",
                "",
                "",
                None,
                false,
            )
            .unwrap()
            .1,
            0
        );
        let after_redispatch = read_bugbot_coord_state(&coord_dir).unwrap().unwrap();
        assert_eq!(after_redispatch.status, "dispatched");
        assert_eq!(
            after_redispatch
                .blockers
                .get("legacy_key")
                .map(String::as_str),
            Some("F01:HIGH:open"),
            "re-dispatch must preserve existing blockers on prev_coord"
        );
    }

    #[test]
    fn pr101r8_rationale_quoted_and_overlapping_path_matching() {
        let files = vec![
            "apps/Client Portal/api/bundle.min.js".to_string(),
            "Portal/api/bundle.min.js".to_string(),
        ];
        // Backtick, single-quote, and double-quote spans must match ONLY the exact full path.
        for q in ['`', '\'', '"'] {
            let r = format!(
                "Skip b3-architecture-reviewer for {q}apps/Client Portal/api/bundle.min.js{q} because it's vendored"
            );
            assert!(
                super::rationale_waives_exact_path(&r, &files[0], 0, &files),
                "quoted full path ({q}) must match"
            );
            assert!(
                !super::rationale_waives_exact_path(&r, &files[1], 1, &files),
                "suffix inside quoted path ({q}) must NOT match"
            );
        }
        // Unquoted path with spaces must NOT waive the subsumed shorter suffix path.
        let unquoted =
            "Skip b3-architecture-reviewer for apps/Client Portal/api/bundle.min.js because vendored";
        assert!(super::rationale_waives_exact_path(
            unquoted, &files[0], 0, &files
        ));
        assert!(!super::rationale_waives_exact_path(
            unquoted, &files[1], 1, &files
        ));
        // Explicitly naming both paths in separate quoted spans waives both.
        let both = "Skip b3-architecture-reviewer for `apps/Client Portal/api/bundle.min.js` and `Portal/api/bundle.min.js`";
        assert!(super::rationale_waives_exact_path(
            both, &files[0], 0, &files
        ));
        assert!(super::rationale_waives_exact_path(
            both, &files[1], 1, &files
        ));
        // Sentence-ending punctuation immediately after a closing quote (`.`, `!`, `?`)
        // must still close the quoted span atomically even when the quoted path is not in
        // `all_triggering` (F2).
        let only_suffix = vec!["Portal/api/bundle.min.js".to_string()];
        for punct in ['.', '!', '?'] {
            let r = format!(
                "Skip b3-architecture-reviewer for `apps/Client Portal/api/bundle.min.js`{punct}"
            );
            assert!(
                !super::rationale_waives_exact_path(&r, &only_suffix[0], 0, &only_suffix),
                "quoted path followed by `{punct}` must stay atomic and NOT waive suffix"
            );
            assert!(
                super::rationale_waives_exact_path(&r, &files[0], 0, &files),
                "quoted full path followed by `{punct}` must still match"
            );
        }
    }

    #[test]
    fn v293_prc_review_state_matrix() {
        use super::{
            evaluate_run_review_state, LedgerInspection, ReviewIndependence, ReviewState, SizeClass,
        };

        assert!(SizeClass::parse("l").is_some_and(SizeClass::is_large));
        assert!(SizeClass::parse("XXL").is_some_and(SizeClass::is_large));
        assert!(!SizeClass::parse("M").is_some_and(SizeClass::is_large));
        assert_eq!(SizeClass::parse("INVALID"), None);
        assert!(SizeClass::Xs < SizeClass::Xxl);

        assert!(ReviewIndependence::parse("INDEPENDENT").satisfies_mandatory_independent());
        assert!(!ReviewIndependence::parse("SINGLE_AGENT_LIMIT").satisfies_mandatory_independent());
        assert!(!ReviewIndependence::parse("").satisfies_mandatory_independent());

        let mk_insp = |state: ReviewState, indep: ReviewIndependence| LedgerInspection {
            state,
            independence: indep,
            base_sha: String::new(),
            head_sha: String::new(),
            review_independence: String::new(),
            cross_unit_status: String::new(),
            unit_count: 1,
            blocking_units: Vec::new(),
            detail: String::new(),
        };

        // Low-risk exempt when no ledger required or present
        let exempt = evaluate_run_review_state(false, false, false, None, None);
        assert_eq!(exempt, ReviewState::Exempt);
        assert!(exempt.allows_completion());
        assert_eq!(exempt.editorial_authority_label(), "UNREVIEWED");

        // Missing required ledger fails completion
        let missing = evaluate_run_review_state(true, true, false, None, None);
        assert_eq!(
            missing,
            ReviewState::Missing {
                has_ledger_file: false
            }
        );
        assert!(!missing.allows_completion());

        // Ready independent ledger passes both completion and merge
        let ready_ind = mk_insp(
            ReviewState::Ready {
                independence: ReviewIndependence::Independent,
            },
            ReviewIndependence::Independent,
        );
        let ok_st = evaluate_run_review_state(true, true, false, Some(&ready_ind), None);
        assert!(ok_st.allows_completion());
        assert!(ok_st.allows_merge(true));
        assert_eq!(ok_st.editorial_authority_label(), "LEDGER_PASS");

        // Failed effective gate overrides base Ready state (never emits LEDGER_PASS)
        let eff_fail = evaluate_run_review_state(
            true,
            true,
            false,
            Some(&ready_ind),
            Some(ReviewState::Incomplete),
        );
        assert_eq!(eff_fail, ReviewState::Incomplete);
        assert!(!eff_fail.allows_completion());
        assert_eq!(eff_fail.editorial_authority_label(), "INCOMPLETE");

        // Non-failing eff_gate_state (Ready / Exempt) cannot bypass independence checks (Finding 2)
        for non_fail in [
            ReviewState::Exempt,
            ReviewState::Ready {
                independence: ReviewIndependence::Independent,
            },
        ] {
            let blocked =
                evaluate_run_review_state(true, true, true, Some(&ready_ind), Some(non_fail));
            assert_eq!(
                blocked,
                ReviewState::IndependenceRequired {
                    actual: ReviewIndependence::SingleAgentLimit
                }
            );
        }

        // SINGLE_AGENT_LIMIT blocked when independent review is mandatory
        let ready_sal = mk_insp(
            ReviewState::Ready {
                independence: ReviewIndependence::SingleAgentLimit,
            },
            ReviewIndependence::SingleAgentLimit,
        );
        let sal_blocked = evaluate_run_review_state(true, true, false, Some(&ready_sal), None);
        assert_eq!(
            sal_blocked,
            ReviewState::IndependenceRequired {
                actual: ReviewIndependence::SingleAgentLimit
            }
        );
        assert!(!sal_blocked.allows_completion());
        assert_eq!(
            sal_blocked.editorial_authority_label(),
            "LEDGER_SINGLE_AGENT_LIMIT"
        );
        assert!(!ready_sal.state.allows_merge(true));
        assert!(ready_sal.state.allows_merge(false));

        // Task-level single_agent_limit blocks HIGH declared risk even with independent ledger
        let task_sal = evaluate_run_review_state(true, true, true, Some(&ready_ind), None);
        assert_eq!(
            task_sal,
            ReviewState::IndependenceRequired {
                actual: ReviewIndependence::SingleAgentLimit
            }
        );

        // Error prefix mapping
        assert_eq!(
            ReviewState::from_ledger_error_msg("LEDGER_STALE: drift"),
            ReviewState::Stale
        );
        assert_eq!(
            ReviewState::from_ledger_error_msg("LEDGER_BLOCKED: finding"),
            ReviewState::Blocked
        );
        assert_eq!(
            ReviewState::from_ledger_error_msg("LEDGER_CORRUPT: parse"),
            ReviewState::Corrupt
        );
    }

    #[test]
    fn ia26_persist_abandoned_bugbot_exhausted_flushes_coord_before_ledger() {
        use super::{
            persist_abandoned_bugbot_exhausted, BugbotCoordState, PendingCoordWrite, ReviewLedger,
        };
        use std::collections::{BTreeMap, HashMap};
        let tmp = std::env::temp_dir().join(format!(
            "b3-ia26-coord-order-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let ledger_path = tmp.join("ledger.md");
        let orig_ledger = "# Review Ledger\n- passes_used: 1\n- bugbot_status: pending\n";
        fs::write(&ledger_path, orig_ledger).unwrap();

        // Create a regular file where coord dir should be so flush_pending_coord_writes fails.
        let bad_coord_dir = tmp.join("blocked-coord-dir");
        fs::write(&bad_coord_dir, "not a directory\n").unwrap();

        let mut ledger = ReviewLedger {
            meta: HashMap::new(),
            units: Vec::new(),
            pass_entries: Vec::new(),
            verified_receipts: Vec::new(),
        };
        ledger
            .meta
            .insert("schema".to_string(), "b3-review-ledger-v1".to_string());
        ledger
            .meta
            .insert("passes_used".to_string(), "1".to_string());
        let pending = vec![PendingCoordWrite {
            dir: bad_coord_dir.clone(),
            state: BugbotCoordState {
                snapshot_id: "snap1".to_string(),
                attempt_seq: 1,
                epoch: "1".to_string(),
                status: "incomplete".to_string(),
                dispatch_id: "d1".to_string(),
                dispatched_at: 0,
                owner_ledger: "owner1".to_string(),
                tree_hash: "0".repeat(40),
                scope: "final".to_string(),
                base_sha: "0".repeat(40),
                head_sha: "0".repeat(40),
                spent_passes: 2,
                effective_max_passes: 2,
                budget_exhausted: true,
                blockers: BTreeMap::new(),
            },
            mark_exhausted_if_ledger_exhausted: false,
        }];

        let err = persist_abandoned_bugbot_exhausted(
            &mut ledger,
            &ledger_path,
            "owner1",
            &tmp.join("live-coord"),
            "snap1",
            "final",
            "d1",
            2,
            2,
            "bugbot_abandoned",
            pending,
        )
        .expect_err("coord flush failure must fail persist_abandoned_bugbot_exhausted");
        assert!(
            !err.message.is_empty(),
            "expected error message on coord flush failure"
        );
        assert_eq!(
            fs::read_to_string(&ledger_path).unwrap(),
            orig_ledger,
            "ledger must remain untouched when coord persistence fails"
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn v2911_r07_finding_identity_and_unambiguous_dedup_matrix() {
        use super::normalize_and_dedup_findings;

        // Case A: Ambiguous word-prefix descriptions sharing local ID MUST NOT collapse (both directions).
        assert_eq!(
            normalize_and_dedup_findings(
                "none",
                "F001:OPEN Missing validation; F001:OPEN Missing validation in payment service"
            ),
            "F001:OPEN Missing validation; F001:OPEN Missing validation in payment service"
        );
        assert_eq!(
            normalize_and_dedup_findings(
                "none",
                "F001:OPEN Missing validation in payment service; F001:OPEN Missing validation"
            ),
            "F001:OPEN Missing validation in payment service; F001:OPEN Missing validation"
        );
        assert_eq!(
            normalize_and_dedup_findings(
                "none",
                "F101:OPEN null deref; F101:CONFIRMED null deref in a()"
            ),
            "F101:OPEN null deref; F101:CONFIRMED null deref in a()"
        );

        // Case B: Distinct descriptions sharing local ID preserved.
        assert_eq!(
            normalize_and_dedup_findings(
                "none",
                "F001:OPEN Missing validation in billing; F001:OPEN Missing validation in account"
            ),
            "F001:OPEN Missing validation in billing; F001:OPEN Missing validation in account"
        );

        // Case C: Bare-ID update MUST NOT bulk-mutate multiple distinct findings (all 3 orderings).
        assert_eq!(
            normalize_and_dedup_findings(
                "none",
                "F001:OPEN Missing validation in billing; F001:OPEN Missing validation in account; F001:FIXED"
            ),
            "F001:OPEN Missing validation in billing; F001:OPEN Missing validation in account; F001:FIXED"
        );
        assert_eq!(
            normalize_and_dedup_findings(
                "none",
                "F001:OPEN Missing validation in billing; F001:FIXED; F001:OPEN Missing validation in account"
            ),
            "F001:OPEN Missing validation in billing; F001:FIXED; F001:OPEN Missing validation in account"
        );
        assert_eq!(
            normalize_and_dedup_findings(
                "none",
                "F001:FIXED; F001:OPEN Missing validation in billing; F001:OPEN Missing validation in account"
            ),
            "F001:FIXED; F001:OPEN Missing validation in billing; F001:OPEN Missing validation in account"
        );

        // Unambiguous single bare-ID update IS preserved (both bare-last & bare-first + exact dup).
        assert_eq!(
            normalize_and_dedup_findings(
                "none",
                "F001:OPEN Missing validation in billing; F001:FIXED"
            ),
            "F001:FIXED Missing validation in billing"
        );
        assert_eq!(
            normalize_and_dedup_findings(
                "none",
                "F001:OPEN; F001:CONFIRMED Missing validation in billing"
            ),
            "F001:CONFIRMED Missing validation in billing"
        );
        assert_eq!(
            normalize_and_dedup_findings(
                "none",
                "F001:OPEN Missing validation in billing; F001:OPEN missing  validation in billing; F001:FIXED"
            ),
            "F001:FIXED missing  validation in billing"
        );

        // Exact normalized duplicates collapse cleanly.
        assert_eq!(
            normalize_and_dedup_findings(
                "none",
                "F001:OPEN : Missing  validation; F001:CONFIRMED missing validation"
            ),
            "F001:CONFIRMED missing validation"
        );

        // Case F: prev_fixed reopen rules.
        // F1: Exact match among multiple prev_fixed -> REOPENED only for matched finding.
        assert_eq!(
            normalize_and_dedup_findings(
                "F001:FIXED billing; F001:FIXED account",
                "F001:OPEN billing"
            ),
            "F001:REOPENED billing"
        );
        // F2a/F2b: Prefix does NOT cross-reopen in either direction.
        assert_eq!(
            normalize_and_dedup_findings(
                "F001:FIXED Missing validation",
                "F001:OPEN Missing validation in payment service"
            ),
            "F001:OPEN Missing validation in payment service"
        );
        assert_eq!(
            normalize_and_dedup_findings(
                "F001:FIXED Missing validation in payment service",
                "F001:OPEN Missing validation"
            ),
            "F001:OPEN Missing validation"
        );
        // F3a/F3b/F3c/F3d/F3e: Ambiguous bare-ID prev/incoming does NOT false-reopen.
        assert_eq!(
            normalize_and_dedup_findings("F001:FIXED billing; F001:FIXED account", "F001:OPEN"),
            "F001:OPEN"
        );
        assert_eq!(
            normalize_and_dedup_findings("F001:FIXED billing; F001:OPEN account", "F001:OPEN"),
            "F001:OPEN"
        );
        assert_eq!(
            normalize_and_dedup_findings("F001:FIXED", "F001:OPEN billing; F001:OPEN account"),
            "F001:OPEN billing; F001:OPEN account"
        );
        assert_eq!(
            normalize_and_dedup_findings("F001:FIXED; F001:OPEN account", "F001:OPEN account"),
            "F001:OPEN account"
        );
        assert_eq!(
            normalize_and_dedup_findings("F001:FIXED billing", "F001:OPEN account; F001:OPEN"),
            "F001:OPEN account"
        );
        // F4: Single unambiguous bare-ID reopen preserved (both directions).
        assert_eq!(
            normalize_and_dedup_findings("F001:FIXED billing", "F001:OPEN"),
            "F001:REOPENED"
        );
        assert_eq!(
            normalize_and_dedup_findings("F101:FIXED", "F101:OPEN regression"),
            "F101:REOPENED regression"
        );

        // SEC-W12-1 & R02-2 invariants preserved.
        assert_eq!(
            normalize_and_dedup_findings("none", "F303:OPEN; F303:VERIFIED_FIXED"),
            "F303:OPEN"
        );
        assert_eq!(
            normalize_and_dedup_findings("none", "F001:OPEN billing; F001:VERIFIED_FIXED"),
            "F001:OPEN billing"
        );
        assert_eq!(
            normalize_and_dedup_findings("none", "F001:OPEN; F001:VERIFIED_FIXED billing"),
            "F001:OPEN"
        );
        assert_eq!(
            normalize_and_dedup_findings(
                "none",
                "F001:OPEN auth bypass (new); F001:DISMISSED auth bypass (new)"
            ),
            "F001:OPEN auth bypass (new)"
        );
        assert_eq!(
            normalize_and_dedup_findings("none", "F001:REOPENED billing; F001:OPEN billing"),
            "F001:REOPENED billing"
        );
        assert_eq!(
            normalize_and_dedup_findings("none", "F001:REOPENED billing; F001:FIXED"),
            "F001:REOPENED billing"
        );

        // Mixed plain-text + structured + comma-in-desc preserved.
        assert_eq!(
            normalize_and_dedup_findings(
                "none",
                "F1 OPEN; F001:OPEN Missing validation; F001:OPEN Missing validation in payment service"
            ),
            "F1 OPEN; F001:OPEN Missing validation; F001:OPEN Missing validation in payment service"
        );
        assert_eq!(
            normalize_and_dedup_findings("none", "F202:OPEN deref in foo(a, b)"),
            "F202:OPEN deref in foo(a, b)"
        );
    }

    #[test]
    fn v2911_c6_adaptive_policy_sha256_matches_v2910_baseline() {
        let got = super::adaptive_policy_sha256(&crate::config::B3Config::default());
        assert_eq!(
            got, "203dcb799a1081a21ba85a2d5a1b421c92a7fb163aa60ca168c2e63784c045ee",
            "adaptive_policy_sha256 must match published v2.9.10 baseline (keep scope.rs and inventory.rs byte-identical to v2.9.10)"
        );
    }

    #[test]
    fn v2911_c11_mandatory_v2_bounded_reserve_and_ceiling_examples() {
        use super::compute_mandatory_v2_capacity;

        // Owner Example A: spent=24, mandatory=15, ceiling=70 -> floor=39, reserve=4, proposed=43
        let a = compute_mandatory_v2_capacity(32, 24, 15, 70)
            .unwrap()
            .unwrap();
        assert_eq!(a.mandatory_floor, 39);
        assert_eq!(a.raw_reserve, 4);
        assert_eq!(a.applied_reserve, 4);
        assert_eq!(a.proposed_cap, 43);

        // Owner Example B: spent=39, mandatory=3, ceiling=70 -> floor=42, reserve=1, proposed=43
        let b = compute_mandatory_v2_capacity(39, 39, 3, 70)
            .unwrap()
            .unwrap();
        assert_eq!(b.mandatory_floor, 42);
        assert_eq!(b.raw_reserve, 1);
        assert_eq!(b.applied_reserve, 1);
        assert_eq!(b.proposed_cap, 43);

        // Owner Example C: spent=62, mandatory=7, ceiling=70 -> floor=69, raw_reserve=2, clipped=1, proposed=70
        let c = compute_mandatory_v2_capacity(62, 62, 7, 70)
            .unwrap()
            .unwrap();
        assert_eq!(c.mandatory_floor, 69);
        assert_eq!(c.raw_reserve, 2);
        assert_eq!(c.applied_reserve, 1);
        assert_eq!(c.proposed_cap, 70);

        // Owner Example D: spent=68, mandatory=5, ceiling=70 -> floor=73 > 70 -> MANDATORY_CEILING_EXCEEDED
        let d = compute_mandatory_v2_capacity(68, 68, 5, 70).unwrap();
        assert_eq!(d, Err("MANDATORY_CEILING_EXCEEDED"));

        // Current PR #193 realistic shape: spent=39/39, mandatory=15, ceiling=70 -> floor=54, reserve=4, proposed=58
        let pr193 = compute_mandatory_v2_capacity(39, 39, 15, 70)
            .unwrap()
            .unwrap();
        assert_eq!(pr193.mandatory_floor, 54);
        assert_eq!(pr193.applied_reserve, 4);
        assert_eq!(pr193.proposed_cap, 58);

        // Small scope S (default=5, ceiling=10): spent=5/5, mandatory=1 -> floor=6, reserve=1, proposed=7
        let small = compute_mandatory_v2_capacity(5, 5, 1, 10).unwrap().unwrap();
        assert_eq!(small.mandatory_floor, 6);
        assert_eq!(small.applied_reserve, 1);
        assert_eq!(small.proposed_cap, 7);

        // Sufficient existing reserve MUST NOT allocate additional capacity.
        assert_eq!(
            compute_mandatory_v2_capacity(43, 39, 3, 70).unwrap(),
            Err("SUFFICIENT_CURRENT_CAPACITY")
        );
        assert_eq!(
            compute_mandatory_v2_capacity(43, 39, 4, 70).unwrap(),
            Err("SUFFICIENT_CURRENT_CAPACITY")
        );
        assert_eq!(
            compute_mandatory_v2_capacity(43, 39, 0, 70).unwrap(),
            Err("SUFFICIENT_CURRENT_CAPACITY")
        );
    }
}
