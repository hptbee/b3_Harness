use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, ErrorKind};
use std::path::{Component, Path, PathBuf};

use crate::error::{fail, B3Error};
use crate::fs::{
    expand_windows_long_existing_prefix, get_repo_relative_path, has_control_chars,
    has_reparse_in_path_steps, is_hex64_lower, is_reparse_or_symlink, is_reparse_or_symlink_meta,
    is_unc_or_network_path, is_valid_task_id, normalize_path_value, paths_equal_fs,
    read_small_nonlink_file, resolve_safe_repo_write_path, resolve_unresolved_path,
    sha256_bytes_hex, split_csv_list, strip_windows_verbatim_prefix, test_checkpoint_staging_path,
    test_contained_repo_path, test_secret_path, valid_timestamp_utc, write_atomic_lf,
};
use crate::git::{
    find_git_top_level_pure_fs, is_bare_admin_boundary_pure_fs,
    resolve_verified_git_common_dir_pure_fs, test_repo_case_insensitive,
};
use crate::guard::fingerprint::CANONICAL_FINGERPRINT_VERSION;
use crate::guard::plan::{
    parse_plan_markdown, validate_plan, CanonicalPlan, PlanContractContext, PlanKind,
};
use crate::guard::push_unique_str;

use crate::json::parse_json_strict;

/// Purpose separating cryptographic proof paths, run-owned artifacts, and evidence inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtifactPurpose {
    /// Cryptographic verification receipt (`*.verify` or `*.receipt`) in an evidence location.
    VerifyReceipt,
    /// Verification command log (`*.log`) inside `<state_root>/<ns>/runs/<id>/`.
    VerifyLog,
    /// Review ledger (`*.md`) in an evidence location.
    ReviewLedger,
    /// Evidence manifest (`*.manifest`) in an evidence location.
    EvidenceManifest,
    /// Context cache file (`*.ctx` or `context-cache*.txt`) inside `<state_root>/<ns>/runs/<id>/`.
    ContextCache,
    /// Existing run-owned artifact read reference (e.g., `summary_ref`) inside `<state_root>/<ns>/runs/<id>/`.
    RunArtifact,
    /// Generic canonical proof path (`*.verify`, `review-ledger*.md`, `ledger.md`, `*.manifest`).
    Proof,
    /// Input files hashed by `evidence-check`: inside `<state_root>/<ns>/runs/<id>/` or a safe contained product repo file.
    EvidenceSource,
}

/// Trusted run-level capability metadata filename written atomically by `new-run` (F04).
pub(crate) const RUN_SCHEMA_FILENAME: &str = ".run-schema";
/// Monotonic per-run attempt sequence high-water filename at `{RUN_DIR}/.attempt-seq` (F03).
pub(crate) const ATTEMPT_SEQ_FILENAME: &str = ".attempt-seq";
pub(crate) const RUN_SCHEMA_VERSION_V2: &str = "b3-run-schema-v2";

/// Run-level schema mode determined strictly by trusted `.run-schema` metadata (never inferred
/// from absent fields on individual artifacts, F04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunSchemaMode {
    /// Genuine pre-v2.9.3 run directory with no `.run-schema` and zero attempt-aware artifacts.
    LegacyV1,
    /// v2.9.3+ run directory initialized with `.run-schema` requiring monotonic attempt identity.
    AttemptAwareV2,
}

/// Canonical per-run dispatch attempt identity (`"{task_id}#{seq}"`, `seq >= 1`, F03).
/// Strictly independent of `RequiredTestCase.attempt`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DispatchAttemptId {
    pub(crate) task_id: String,
    pub(crate) seq: u64,
}

impl DispatchAttemptId {
    pub(crate) fn new(task_id: &str, seq: u64) -> Result<Self, B3Error> {
        let tid = task_id.trim();
        if !is_valid_task_id(tid) || seq == 0 {
            return Err(fail(
                format!("DISPATCH_CORRUPT: invalid attempt identity ({tid}#{seq})"),
                1,
            ));
        }
        Ok(Self {
            task_id: tid.to_string(),
            seq,
        })
    }

    pub(crate) fn parse(raw: &str) -> Result<Self, B3Error> {
        let trimmed = raw.trim();
        let Some((tid, seq_str)) = trimmed.split_once('#') else {
            return Err(fail(
                format!("DISPATCH_CORRUPT: invalid attempt_id '{trimmed}' (expected TASK#SEQ)"),
                1,
            ));
        };
        if !is_valid_task_id(tid)
            || seq_str.is_empty()
            || seq_str.starts_with('0')
            || !seq_str.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(fail(
                format!("DISPATCH_CORRUPT: invalid attempt_id '{trimmed}'"),
                1,
            ));
        }
        let seq = seq_str
            .parse::<u64>()
            .ok()
            .filter(|&v| v >= 1)
            .ok_or_else(|| {
                fail(
                    format!("DISPATCH_CORRUPT: invalid attempt_id '{trimmed}'"),
                    1,
                )
            })?;
        Ok(Self {
            task_id: tid.to_string(),
            seq,
        })
    }

    pub(crate) fn as_string(&self) -> String {
        format!("{}#{}", self.task_id, self.seq)
    }
}

pub(crate) fn parse_canonical_attempt_seq(raw: &str) -> Option<u64> {
    let t = raw.trim();
    if t.is_empty() || t.starts_with('0') || !t.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse::<u64>().ok().filter(|&v| v >= 1)
}

pub(crate) fn write_run_schema_v2(run_dir: &Path) -> Result<(), B3Error> {
    let body = format!(
        "schema={RUN_SCHEMA_VERSION_V2}\nattempt_identity=required\nfingerprint_contract={CANONICAL_FINGERPRINT_VERSION}\n"
    );
    write_atomic_lf(&run_dir.join(RUN_SCHEMA_FILENAME), &body)
}

fn is_verify_receipt_candidate_name(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    low.ends_with(".verify")
        || low.ends_with(".receipt")
        || low.contains(".verify.tmp.")
        || low.contains(".receipt.tmp.")
}

fn scan_receipts_for_attempt_markers(dir: &Path, depth: usize) -> Result<bool, B3Error> {
    const MAX_SCAN_DEPTH: usize = 8;
    if depth > MAX_SCAN_DEPTH {
        return Err(fail(
            "RUN_SCHEMA_CORRUPT: excessive directory nesting while scanning run evidence",
            1,
        ));
    }
    let meta = match fs::symlink_metadata(dir) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => {
            return Err(fail(
                format!("RUN_SCHEMA_CORRUPT: cannot inspect {}: {e}", dir.display()),
                1,
            ));
        }
    };
    if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() {
        return Err(fail(
            format!(
                "RUN_SCHEMA_CORRUPT: unsafe or non-directory evidence path {}",
                dir.display()
            ),
            1,
        ));
    }
    for ent in fs::read_dir(dir).map_err(|e| {
        fail(
            format!("RUN_SCHEMA_CORRUPT: cannot read {}: {e}", dir.display()),
            1,
        )
    })? {
        let p = ent
            .map_err(|e| {
                fail(
                    format!("RUN_SCHEMA_CORRUPT: cannot iterate {}: {e}", dir.display()),
                    1,
                )
            })?
            .path();
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let em = fs::symlink_metadata(&p).map_err(|e| {
            fail(
                format!("RUN_SCHEMA_CORRUPT: cannot inspect {}: {e}", p.display()),
                1,
            )
        })?;
        if is_reparse_or_symlink_meta(&em) {
            return Err(fail(
                format!("RUN_SCHEMA_CORRUPT: symlinked entry '{fname}' in run evidence"),
                1,
            ));
        }
        if em.is_dir() {
            if scan_receipts_for_attempt_markers(&p, depth + 1)? {
                return Ok(true);
            }
            continue;
        }
        if !em.is_file() || !is_verify_receipt_candidate_name(fname) {
            continue;
        }
        let raw = read_nonlink_file_checked(&p, fname, "RUN_SCHEMA_CORRUPT")?;
        if raw.lines().any(|l| {
            let t = l.trim_start();
            t.starts_with("attempt_seq=")
                || t.starts_with("attempt_id=")
                || t.starts_with("fp_version=")
                || t.starts_with("verifier_kind=")
        }) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn dir_has_attempt_aware_artifacts(run_dir: &Path) -> Result<bool, B3Error> {
    match fs::symlink_metadata(run_dir.join(ATTEMPT_SEQ_FILENAME)) {
        Ok(_) => return Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            return Err(fail(
                format!("RUN_SCHEMA_CORRUPT: cannot inspect .attempt-seq: {e}"),
                1,
            ));
        }
    }
    let disp_dir = run_dir.join("dispatches");
    match fs::symlink_metadata(&disp_dir) {
        Ok(m) if !is_reparse_or_symlink_meta(&m) && m.is_dir() => {
            match fs::symlink_metadata(disp_dir.join(ATTEMPT_SEQ_FILENAME)) {
                Ok(_) => return Ok(true),
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(fail(
                        format!("RUN_SCHEMA_CORRUPT: cannot inspect dispatches/.attempt-seq: {e}"),
                        1,
                    ));
                }
            }
            for ent in fs::read_dir(&disp_dir).map_err(|e| {
                fail(
                    format!("RUN_SCHEMA_CORRUPT: cannot scan dispatches: {e}"),
                    1,
                )
            })? {
                let p = ent
                    .map_err(|e| {
                        fail(
                            format!("RUN_SCHEMA_CORRUPT: cannot read dispatches: {e}"),
                            1,
                        )
                    })?
                    .path();
                let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let em = fs::symlink_metadata(&p).map_err(|e| {
                    fail(
                        format!("RUN_SCHEMA_CORRUPT: cannot inspect dispatch entry '{fname}': {e}"),
                        1,
                    )
                })?;
                if is_reparse_or_symlink_meta(&em) {
                    return Err(fail(
                        format!("RUN_SCHEMA_CORRUPT: symlinked dispatch entry '{fname}'"),
                        1,
                    ));
                }
                if !em.is_file() {
                    continue;
                }
                let low = fname.to_ascii_lowercase();
                if !(low.ends_with(".dispatch") || low.contains(".dispatch.tmp.")) {
                    continue;
                }
                let raw = read_nonlink_file_checked(&p, fname, "RUN_SCHEMA_CORRUPT")?;
                if raw.lines().any(|l| {
                    let t = l.trim_start();
                    t.starts_with("attempt_seq=") || t.starts_with("attempt_id=")
                }) {
                    return Ok(true);
                }
            }
        }
        Ok(_) => {
            return Err(fail(
                "RUN_SCHEMA_CORRUPT: dispatches directory is unsafe or not a directory",
                1,
            ));
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            return Err(fail(
                format!("RUN_SCHEMA_CORRUPT: cannot inspect dispatches directory: {e}"),
                1,
            ));
        }
    }
    for ent in fs::read_dir(run_dir)
        .map_err(|e| fail(format!("RUN_SCHEMA_CORRUPT: cannot scan run_dir: {e}"), 1))?
    {
        let p = ent
            .map_err(|e| fail(format!("RUN_SCHEMA_CORRUPT: cannot read run_dir: {e}"), 1))?
            .path();
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !is_verify_receipt_candidate_name(fname) {
            continue;
        }
        let em = fs::symlink_metadata(&p).map_err(|e| {
            fail(
                format!("RUN_SCHEMA_CORRUPT: cannot inspect '{fname}': {e}"),
                1,
            )
        })?;
        if is_reparse_or_symlink_meta(&em) {
            return Err(fail(
                format!("RUN_SCHEMA_CORRUPT: symlinked receipt '{fname}'"),
                1,
            ));
        }
        if !em.is_file() {
            continue;
        }
        let raw = read_nonlink_file_checked(&p, fname, "RUN_SCHEMA_CORRUPT")?;
        if raw.lines().any(|l| {
            let t = l.trim_start();
            t.starts_with("attempt_seq=")
                || t.starts_with("attempt_id=")
                || t.starts_with("fp_version=")
                || t.starts_with("verifier_kind=")
        }) {
            return Ok(true);
        }
    }
    for sub in ["evidence", "review-loop"] {
        if scan_receipts_for_attempt_markers(&run_dir.join(sub), 0)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Resolves trusted run schema mode for `run_dir` (F04).
/// Fails closed with `RUN_SCHEMA_CORRUPT` if `.run-schema` is malformed/symlinked OR if `.run-schema`
/// is missing in a run directory containing attempt-aware dispatches/receipts (downgrade attack).
pub(crate) fn read_run_schema_mode(run_dir: &Path) -> Result<RunSchemaMode, B3Error> {
    let schema_path = run_dir.join(RUN_SCHEMA_FILENAME);
    match fs::symlink_metadata(&schema_path) {
        Ok(meta) => {
            if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
                return Err(fail(
                    "RUN_SCHEMA_CORRUPT: .run-schema is not a safe regular file",
                    1,
                ));
            }
            let raw = read_nonlink_file_checked(&schema_path, ".run-schema", "RUN_SCHEMA_CORRUPT")?;
            let mut kv: HashMap<&str, &str> = HashMap::new();
            for line in raw.lines().filter(|l| !l.trim().is_empty()) {
                let Some((k, v)) = line.split_once('=') else {
                    return Err(fail("RUN_SCHEMA_CORRUPT: malformed line in .run-schema", 1));
                };
                let key = k.trim();
                let val = v.trim();
                if kv.insert(key, val).is_some() {
                    return Err(fail(
                        format!("RUN_SCHEMA_CORRUPT: duplicate key '{key}' in .run-schema"),
                        1,
                    ));
                }
            }
            let valid_keys = kv.len() == 3
                && kv.get("schema").copied() == Some(RUN_SCHEMA_VERSION_V2)
                && kv.get("attempt_identity").copied() == Some("required")
                && kv.get("fingerprint_contract").copied() == Some(CANONICAL_FINGERPRINT_VERSION);
            if !valid_keys {
                return Err(fail(
                    "RUN_SCHEMA_CORRUPT: unsupported or tampered .run-schema metadata",
                    1,
                ));
            }
            Ok(RunSchemaMode::AttemptAwareV2)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {
            if dir_has_attempt_aware_artifacts(run_dir)? {
                return Err(fail(
                    "RUN_SCHEMA_CORRUPT: missing .run-schema in run containing attempt-aware artifacts (legacy downgrade refused)",
                    1,
                ));
            }
            Ok(RunSchemaMode::LegacyV1)
        }
        Err(e) => Err(fail(
            format!("RUN_SCHEMA_CORRUPT: cannot inspect .run-schema: {e}"),
            1,
        )),
    }
}

/// Write-ownership policy for native run artifact writers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunWriteAccess<'a> {
    /// Only the owning worktree (or an unclaimed/adopted run with no live peer owner) may write.
    OwnerOnly,
    /// Also allows a linked worker worktree without its own active run to write verification outputs
    /// scoped to an `in_progress` task assigned to its `worker_root` in `progress.md`.
    VerifyArtifact {
        task_id: Option<&'a str>,
        expected_attempt: Option<&'a DispatchAttemptId>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DispatchMode {
    SharedReadOnly,
    SharedDisjointWrites,
    IsolatedWrites,
    Sequential,
}

impl DispatchMode {
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw {
            "SHARED_READ_ONLY" => Some(Self::SharedReadOnly),
            "SHARED_DISJOINT_WRITES" => Some(Self::SharedDisjointWrites),
            "ISOLATED_WRITES" => Some(Self::IsolatedWrites),
            "SEQUENTIAL" => Some(Self::Sequential),
            _ => None,
        }
    }

    pub(crate) fn parse_ci(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "SHARED_READ_ONLY" => Some(Self::SharedReadOnly),
            "SHARED_DISJOINT_WRITES" => Some(Self::SharedDisjointWrites),
            "ISOLATED_WRITES" => Some(Self::IsolatedWrites),
            "SEQUENTIAL" => Some(Self::Sequential),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::SharedReadOnly => "SHARED_READ_ONLY",
            Self::SharedDisjointWrites => "SHARED_DISJOINT_WRITES",
            Self::IsolatedWrites => "ISOLATED_WRITES",
            Self::Sequential => "SEQUENTIAL",
        }
    }

    pub(crate) fn is_read_only(self) -> bool {
        matches!(self, Self::SharedReadOnly)
    }

    pub(crate) fn is_isolated(self) -> bool {
        matches!(self, Self::IsolatedWrites)
    }

    pub(crate) fn is_sequential(self) -> bool {
        matches!(self, Self::Sequential)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DispatchExitOutcome {
    Completed,
    Failed,
    Cancelled,
    Rejected,
}

impl DispatchExitOutcome {
    pub(crate) fn parse(raw: &str) -> Option<Self> {
        match raw {
            "completed" => Some(Self::Completed),
            "failed" => Some(Self::Failed),
            "cancelled" => Some(Self::Cancelled),
            "rejected" => Some(Self::Rejected),
            _ => None,
        }
    }

    pub(crate) fn parse_exit_arg(raw: &str) -> Option<Self> {
        let t = raw.trim();
        if t.is_empty() {
            Some(Self::Completed)
        } else {
            Self::parse(t)
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Rejected => "rejected",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DispatchState {
    Active,
    Completed,
    Failed,
    Cancelled,
    Rejected,
    Superseded,
}

impl DispatchState {
    pub(crate) fn parse_record_fields(
        state: &str,
        exit_outcome: &str,
        exited_at_utc: &str,
    ) -> Result<Self, &'static str> {
        match state {
            "active" => {
                if !exit_outcome.is_empty() || !exited_at_utc.is_empty() {
                    return Err("active dispatch cannot carry exit_outcome or exited_at_utc");
                }
                Ok(Self::Active)
            }
            "exited" => {
                if !valid_timestamp_utc(exited_at_utc) {
                    return Err("exited dispatch requires valid exited_at_utc");
                }
                let outcome = DispatchExitOutcome::parse(exit_outcome)
                    .ok_or("exited dispatch requires valid exit_outcome")?;
                Ok(match outcome {
                    DispatchExitOutcome::Completed => Self::Completed,
                    DispatchExitOutcome::Failed => Self::Failed,
                    DispatchExitOutcome::Cancelled => Self::Cancelled,
                    DispatchExitOutcome::Rejected => Self::Rejected,
                })
            }
            _ => Err("invalid dispatch state"),
        }
    }

    pub(crate) fn with_superseded(self, seq: Option<u64>, latest_seq: Option<u64>) -> Self {
        match (seq, latest_seq) {
            (Some(s), Some(latest)) if latest > s => Self::Superseded,
            _ => self,
        }
    }

    pub(crate) fn transition_exit(
        self,
        outcome: DispatchExitOutcome,
    ) -> Result<Self, &'static str> {
        if !self.is_active() {
            return Err("DISPATCH_ALREADY_EXITED");
        }
        Ok(match outcome {
            DispatchExitOutcome::Completed => Self::Completed,
            DispatchExitOutcome::Failed => Self::Failed,
            DispatchExitOutcome::Cancelled => Self::Cancelled,
            DispatchExitOutcome::Rejected => Self::Rejected,
        })
    }

    pub(crate) fn is_active(self) -> bool {
        matches!(self, Self::Active)
    }

    pub(crate) fn is_completed(self) -> bool {
        matches!(self, Self::Completed)
    }

    pub(crate) fn retains_worker_write_auth(self) -> bool {
        matches!(self, Self::Active)
    }

    pub(crate) fn is_usable_for_proof(self) -> bool {
        matches!(self, Self::Active | Self::Completed)
    }

    pub(crate) fn is_usable_for_reuse_source(self) -> bool {
        matches!(self, Self::Completed)
    }

    pub(crate) fn wire_state(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Completed
            | Self::Failed
            | Self::Cancelled
            | Self::Rejected
            | Self::Superseded => "exited",
        }
    }

    pub(crate) fn wire_exit_outcome(self) -> &'static str {
        match self {
            Self::Active => "",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::Rejected => "rejected",
            Self::Superseded => "superseded",
        }
    }

    /// Parent verification may bind before worker exit and still finish after `Active -> Completed`
    /// transition; workers require strict `before == after` (handled by `same_record`).
    pub(crate) fn parent_lease_compatible(before: Self, after: Self) -> bool {
        (before == after && after.is_usable_for_proof())
            || (before == Self::Active && after == Self::Completed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TaskCheckpointStatus {
    Pending,
    Incomplete,
    InProgress,
    Verified,
    Completed,
    Blocked,
    Failed,
    Unknown(String),
}

impl TaskCheckpointStatus {
    pub(crate) fn parse(raw: &str) -> Self {
        let low = raw.trim().to_ascii_lowercase();
        match low.as_str() {
            "" | "pending" => Self::Pending,
            "incomplete" => Self::Incomplete,
            "in_progress" => Self::InProgress,
            "verified" => Self::Verified,
            "completed" => Self::Completed,
            "blocked" => Self::Blocked,
            "failed" => Self::Failed,
            _ => Self::Unknown(low),
        }
    }

    pub(crate) fn allows_active_dispatch(&self) -> bool {
        matches!(self, Self::Pending | Self::Incomplete | Self::InProgress)
    }

    pub(crate) fn allows_output_integration(&self) -> bool {
        matches!(self, Self::InProgress | Self::Verified | Self::Completed)
    }

    pub(crate) fn requires_review_evidence(&self) -> bool {
        matches!(self, Self::Verified | Self::Completed)
    }

    pub(crate) fn is_completed(&self) -> bool {
        matches!(self, Self::Completed)
    }

    pub(crate) fn is_in_progress(&self) -> bool {
        matches!(self, Self::InProgress)
    }

    pub(crate) fn is_verified(&self) -> bool {
        matches!(self, Self::Verified)
    }

    pub(crate) fn is_pending(&self) -> bool {
        matches!(self, Self::Pending)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IntegrationState {
    Pending,
    OutputReady,
    Integrated,
    Invalid(String),
}

impl IntegrationState {
    pub(crate) fn parse_cell(raw: &str) -> Self {
        match raw.to_ascii_lowercase().as_str() {
            "pending" => Self::Pending,
            "output_ready" => Self::OutputReady,
            "integrated" => Self::Integrated,
            other => Self::Invalid(other.to_string()),
        }
    }

    pub(crate) fn effective_for_status(
        status: &TaskCheckpointStatus,
        integration: Option<&Self>,
    ) -> Option<Self> {
        match (status, integration) {
            (TaskCheckpointStatus::Completed, None) => Some(Self::Integrated),
            (_, opt) => opt.cloned(),
        }
    }

    pub(crate) fn invalid_for_status<'a>(
        status: &TaskCheckpointStatus,
        integration: Option<&'a Self>,
    ) -> Option<&'a str> {
        match (status, integration) {
            (TaskCheckpointStatus::Completed, Some(Self::Invalid(cell))) => Some(cell.as_str()),
            (_, Some(Self::Invalid(cell))) if !cell.is_empty() => Some(cell.as_str()),
            _ => None,
        }
    }

    pub(crate) fn is_contradictory_for_status(
        status: &TaskCheckpointStatus,
        integration: Option<&Self>,
    ) -> bool {
        (matches!(integration, Some(Self::Integrated)) && !status.is_completed())
            || (!status.allows_output_integration()
                && matches!(integration, Some(Self::OutputReady | Self::Integrated)))
    }

    pub(crate) fn is_unintegrated_worktree_row(
        status: &TaskCheckpointStatus,
        integration: Option<&Self>,
    ) -> bool {
        if status.is_pending() {
            return false;
        }
        !matches!(
            Self::effective_for_status(status, integration),
            Some(Self::Integrated)
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TaskReviewVerdict {
    Missing,
    Pass { single_agent_limit: bool },
    NotApplicable,
    Negative(String),
    Incomplete(String),
}

impl TaskReviewVerdict {
    pub(crate) fn parse(raw: &str) -> Self {
        let low = raw.trim().to_ascii_lowercase();
        match low.as_str() {
            "" => Self::Missing,
            "blocked" | "fail" | "failed" | "request_changes" | "changes_needed" | "stuck" => {
                Self::Negative(low)
            }
            "pass" | "reviewed" => Self::Pass {
                single_agent_limit: false,
            },
            "pass(single_agent_limit)" | "reviewed(single_agent_limit)" => Self::Pass {
                single_agent_limit: true,
            },
            "n_a" | "not_applicable" => Self::NotApplicable,
            _ => Self::Incomplete(low),
        }
    }

    pub(crate) fn is_negative(&self) -> bool {
        matches!(self, Self::Negative(_))
    }

    pub(crate) fn is_single_agent_limit(&self) -> bool {
        match self {
            Self::Pass {
                single_agent_limit: true,
            } => true,
            Self::Incomplete(s) => s.contains("single_agent_limit"),
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TaskState {
    Pending,
    Incomplete,
    Running,
    Verified,
    OutputReady,
    Integrated,
    Blocked,
    Invalidated,
    Failed,
}

impl TaskState {
    pub(crate) fn from_checkpoint(
        status: &TaskCheckpointStatus,
        integration: Option<&IntegrationState>,
    ) -> Self {
        Self::from_checkpoint_and_proof(status, integration, false)
    }

    pub(crate) fn from_checkpoint_and_proof(
        status: &TaskCheckpointStatus,
        integration: Option<&IntegrationState>,
        proof_invalidated: bool,
    ) -> Self {
        if proof_invalidated {
            return Self::Invalidated;
        }
        if IntegrationState::invalid_for_status(status, integration).is_some()
            || (!matches!(status, TaskCheckpointStatus::Blocked)
                && IntegrationState::is_contradictory_for_status(status, integration))
        {
            return Self::Failed;
        }
        match status {
            TaskCheckpointStatus::Pending => Self::Pending,
            TaskCheckpointStatus::Incomplete => Self::Incomplete,
            TaskCheckpointStatus::InProgress => Self::Running,
            TaskCheckpointStatus::Blocked => Self::Blocked,
            TaskCheckpointStatus::Failed | TaskCheckpointStatus::Unknown(_) => Self::Failed,
            TaskCheckpointStatus::Verified | TaskCheckpointStatus::Completed => {
                match IntegrationState::effective_for_status(status, integration) {
                    Some(IntegrationState::Integrated) => Self::Integrated,
                    Some(IntegrationState::OutputReady) => Self::OutputReady,
                    _ => Self::Verified,
                }
            }
        }
    }

    pub(crate) fn checkpoint_blocker(self) -> Option<&'static str> {
        match self {
            Self::Blocked => Some("CHECKPOINT_BLOCKED"),
            Self::Failed => Some("CHECKPOINT_FAILED"),
            _ => None,
        }
    }

    pub(crate) fn admits_new_dispatch(self) -> bool {
        !matches!(self, Self::Blocked | Self::Failed)
    }

    pub(crate) fn needs_attention(self) -> bool {
        matches!(self, Self::Failed)
    }

    pub(crate) fn unlocks_dependents_in_mode(&self, mode: Option<DispatchMode>) -> bool {
        match self {
            Self::Integrated => true,
            Self::OutputReady => !mode.is_some_and(DispatchMode::is_isolated),
            _ => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BoundDispatchRecord {
    pub(crate) file_name: String,
    pub(crate) run_id: String,
    pub(crate) attempt_seq: Option<u64>,
    pub(crate) attempt_id: String,
    pub(crate) task_id: String,
    pub(crate) agent_id: String,
    pub(crate) dispatch_plan_version: String,
    pub(crate) dispatch_fingerprint: String,
    pub(crate) mode: DispatchMode,
    pub(crate) worker_root: String,
    pub(crate) base_sha: String,
    pub(crate) stage: String,
    pub(crate) write_paths: Vec<String>,
    pub(crate) read_paths: Vec<String>,
    pub(crate) recorded_at_utc: String,
    pub(crate) state: DispatchState,
}

impl BoundDispatchRecord {
    pub(crate) fn from_record(rec: &DispatchRecord) -> Self {
        let file_name = rec
            .file_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        Self {
            file_name,
            run_id: rec.run_id.clone(),
            attempt_seq: rec.attempt_seq,
            attempt_id: rec.attempt_id.clone(),
            task_id: rec.task_id.clone(),
            agent_id: rec.agent_id.clone(),
            dispatch_plan_version: rec.dispatch_plan_version.clone(),
            dispatch_fingerprint: rec.dispatch_fingerprint.clone(),
            mode: rec.mode,
            worker_root: exact_worker_root_path(&rec.worker_root),
            base_sha: rec.base_sha.clone(),
            stage: rec.stage.clone(),
            write_paths: rec.write_paths.clone(),
            read_paths: rec.read_paths.clone(),
            recorded_at_utc: rec.recorded_at_utc.clone(),
            state: rec.state,
        }
    }

    fn same_identity_fields(&self, other: &Self, case_ins: bool) -> bool {
        self.file_name == other.file_name
            && self.run_id == other.run_id
            && self.attempt_seq == other.attempt_seq
            && self.attempt_id == other.attempt_id
            && self.task_id == other.task_id
            && self.agent_id == other.agent_id
            && self.dispatch_plan_version == other.dispatch_plan_version
            && self.dispatch_fingerprint == other.dispatch_fingerprint
            && self.mode == other.mode
            && paths_equal_fs(&self.worker_root, &other.worker_root, case_ins)
            && self.base_sha == other.base_sha
            && self.stage == other.stage
            && self.write_paths == other.write_paths
            && self.read_paths == other.read_paths
            && self.recorded_at_utc == other.recorded_at_utc
    }

    pub(crate) fn same_record(&self, other: &Self, case_ins: bool) -> bool {
        self.same_identity_fields(other, case_ins) && self.state == other.state
    }

    pub(crate) fn same_record_for_parent_lease(&self, before: &Self, case_ins: bool) -> bool {
        self.same_identity_fields(before, case_ins)
            && DispatchState::parent_lease_compatible(before.state, self.state)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BoundLegacyProgress {
    pub(crate) task_id: String,
    pub(crate) impl_agent: String,
    pub(crate) dispatch_plan_version: String,
    pub(crate) dispatch_fingerprint: String,
    pub(crate) mode_upper: String,
    pub(crate) worker_root_norm: String,
    pub(crate) phase: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BoundDispatchIdentity {
    Dispatch(BoundDispatchRecord),
    LegacyProgress(BoundLegacyProgress),
}

impl BoundDispatchIdentity {
    pub(crate) fn same_identity(&self, other: &Self, case_ins: bool) -> bool {
        match (self, other) {
            (Self::Dispatch(a), Self::Dispatch(b)) => a.same_record(b, case_ins),
            (Self::LegacyProgress(a), Self::LegacyProgress(b)) => {
                a.task_id == b.task_id
                    && a.impl_agent == b.impl_agent
                    && a.dispatch_plan_version == b.dispatch_plan_version
                    && a.dispatch_fingerprint == b.dispatch_fingerprint
                    && a.mode_upper == b.mode_upper
                    && paths_equal_fs(&a.worker_root_norm, &b.worker_root_norm, case_ins)
                    && a.phase == b.phase
            }
            _ => false,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) enum VerifyWriteLease {
    Unscoped,
    Parent {
        run_dir: PathBuf,
        bound_attempt: Option<Box<BoundDispatchRecord>>,
    },
    Worker {
        run_dir: PathBuf,
        identity: Box<BoundDispatchIdentity>,
        had_canonical_plan: bool,
    },
}

impl VerifyWriteLease {
    pub(crate) fn bound_dispatch_record(&self) -> Option<&BoundDispatchRecord> {
        match self {
            Self::Parent { bound_attempt, .. } => bound_attempt.as_deref(),
            Self::Worker { identity, .. } => match identity.as_ref() {
                BoundDispatchIdentity::Dispatch(rec) => Some(rec),
                BoundDispatchIdentity::LegacyProgress(_) => None,
            },
            Self::Unscoped => None,
        }
    }

    pub(crate) fn matches(&self, other: &Self, case_ins: bool) -> bool {
        match (self, other) {
            (Self::Unscoped, Self::Unscoped) => true,
            (
                Self::Parent {
                    run_dir: a,
                    bound_attempt: ba,
                },
                Self::Parent {
                    run_dir: b,
                    bound_attempt: bb,
                },
            ) => {
                let same_dir = paths_equal_fs(
                    &exact_worker_root_path(&a.to_string_lossy()),
                    &exact_worker_root_path(&b.to_string_lossy()),
                    case_ins,
                );
                let attempt_ok = match (ba, bb) {
                    (Some(cur), Some(exp)) => cur.same_record_for_parent_lease(exp, case_ins),
                    (None, None) => true,
                    _ => false,
                };
                same_dir && attempt_ok
            }
            (
                Self::Worker {
                    run_dir: a,
                    identity: ia,
                    had_canonical_plan: cur_plan,
                },
                Self::Worker {
                    run_dir: b,
                    identity: ib,
                    had_canonical_plan: exp_plan,
                },
            ) => {
                !(*exp_plan && !*cur_plan)
                    && paths_equal_fs(
                        &exact_worker_root_path(&a.to_string_lossy()),
                        &exact_worker_root_path(&b.to_string_lossy()),
                        case_ins,
                    )
                    && ia.same_identity(ib, case_ins)
            }
            _ => false,
        }
    }
}

/// Ownership classification of a relative path inside a repository's shared state directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatePathClass {
    /// Managed exclusively by native `b3` commands (`current/*`, `.state.lock`, root files).
    NativeOwned,
    /// Verification or evidence manifest path (`<ns>/runs/<run_id>/evidence/...`, `*.verify`, `review-ledger*.md`, `sources.manifest`).
    Evidence,
    /// Worktree-owned agent artifact inside `<ns>/runs/<run_id>/...` (excluding protected proof/native files).
    AgentRunFile { namespace: String, run_id: String },
}

pub(crate) fn is_ship_namespace_icase(seg: &str) -> bool {
    seg.eq_ignore_ascii_case("ship") || seg.eq_ignore_ascii_case("research-ship")
}

pub(crate) fn is_protected_run_proof_file(leaf: &str) -> bool {
    let lower = leaf.to_ascii_lowercase();
    lower.ends_with(".verify")
        || (lower.starts_with("review-ledger") && lower.ends_with(".md"))
        || lower == "sources.manifest"
}

/// Returns `true` when an in-repo relative path targets protected product-local `.b3/`
/// configuration or governance files (`policy.toml`, `config.toml`, `home`).
pub(crate) fn is_protected_dot_b3_config_rel(rel_slash: &str) -> bool {
    let segs: Vec<&str> = rel_slash.split('/').filter(|s| !s.is_empty()).collect();
    for (idx, seg) in segs.iter().enumerate() {
        if !seg.eq_ignore_ascii_case(".b3") {
            continue;
        }
        let Some(&next) = segs.get(idx + 1) else {
            continue;
        };
        if next.eq_ignore_ascii_case("home") {
            return true;
        }
        if idx + 2 == segs.len()
            && (next.eq_ignore_ascii_case("policy.toml")
                || next.eq_ignore_ascii_case("config.toml"))
        {
            return true;
        }
    }
    false
}

/// Classifies a normalized forward-slash path relative to `<state_root>`.
pub fn classify_state_rel_path(rel_slash: &str) -> StatePathClass {
    let segs: Vec<&str> = rel_slash.split('/').filter(|s| !s.is_empty()).collect();
    if segs.len() >= 4
        && is_ship_namespace_icase(segs[0])
        && segs[1].eq_ignore_ascii_case("runs")
        && valid_run_id(segs[2])
    {
        let leaf = *segs.last().unwrap_or(&"");
        if segs.len() == 4
            && (segs[3].eq_ignore_ascii_case(RUN_SCHEMA_FILENAME)
                || segs[3].eq_ignore_ascii_case(ATTEMPT_SEQ_FILENAME)
                || super::verify::is_verification_claim_filename(segs[3])
                || segs[3].to_ascii_lowercase().starts_with(".verify-cohort-"))
        {
            return StatePathClass::NativeOwned;
        }
        if segs[3].eq_ignore_ascii_case("evidence")
            || segs[3].eq_ignore_ascii_case("dispatches")
            || (segs.len() == 4 && is_protected_run_proof_file(segs[3]))
            || (segs[3].eq_ignore_ascii_case("review-loop")
                && ((segs.len() == 5 && leaf.eq_ignore_ascii_case("active-ledger"))
                    || (segs.len() >= 5
                        && segs[4..]
                            .iter()
                            .any(|s| s.eq_ignore_ascii_case(".bugbot-coord")))
                    || (segs.len() >= 5
                        && (leaf.eq_ignore_ascii_case("ledger.md")
                            || is_protected_run_proof_file(leaf)))))
        {
            return StatePathClass::Evidence;
        }
        return StatePathClass::AgentRunFile {
            namespace: segs[0].to_ascii_lowercase(),
            run_id: segs[2].to_string(),
        };
    }
    StatePathClass::NativeOwned
}

pub(crate) fn display_clean(path: &Path) -> String {
    strip_windows_verbatim_prefix(&path.to_string_lossy())
}

pub(crate) fn canonical_display_path(path: &Path) -> String {
    let resolved =
        fs::canonicalize(path).unwrap_or_else(|_| expand_windows_long_existing_prefix(path));
    display_clean(&resolved)
}

pub(crate) fn canonical_norm_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    canonical_display_path(Path::new(trimmed))
}

pub(crate) fn exact_worker_root_path(raw: &str) -> String {
    if raw.trim().is_empty() {
        return String::new();
    }
    #[cfg(windows)]
    let pre: std::borrow::Cow<'_, str> = if let Some(rest) = raw.strip_prefix(r"\\?\UNC\") {
        if rest.trim().is_empty() {
            return String::new();
        }
        std::borrow::Cow::Borrowed(raw)
    } else if let Some(rest) = raw.strip_prefix("//?/UNC/") {
        if rest.trim().is_empty() {
            return String::new();
        }
        std::borrow::Cow::Owned(format!(r"\\?\UNC\{}", rest.replace('/', "\\")))
    } else if let Some(rest) = raw.strip_prefix(r"\\?\") {
        if rest.trim().is_empty() {
            return String::new();
        }
        std::borrow::Cow::Borrowed(raw)
    } else if let Some(rest) = raw.strip_prefix("//?/") {
        if rest.trim().is_empty() {
            return String::new();
        }
        std::borrow::Cow::Owned(format!(r"\\?\{}", rest.replace('/', "\\")))
    } else {
        std::borrow::Cow::Borrowed(raw)
    };
    #[cfg(windows)]
    let path = Path::new(pre.as_ref());
    #[cfg(not(windows))]
    let path = Path::new(raw);
    let resolved =
        fs::canonicalize(path).unwrap_or_else(|_| expand_windows_long_existing_prefix(path));
    #[cfg(windows)]
    let mut norm = {
        let raw_norm = resolved.to_string_lossy().replace('\\', "/");
        if let Some(rest) = raw_norm.strip_prefix("//?/UNC/") {
            format!("//{rest}")
        } else if let Some(rest) = raw_norm.strip_prefix("//?/") {
            rest.to_string()
        } else {
            raw_norm
        }
    };
    #[cfg(not(windows))]
    let mut norm = resolved.to_string_lossy().into_owned();
    while let Some(stripped) = norm.strip_prefix("./") {
        norm = stripped.to_string();
    }
    if norm.len() > 1 {
        let trimmed_len = norm.trim_end_matches('/').len();
        if trimmed_len == 0 {
            norm.truncate(1);
        } else if cfg!(windows)
            && trimmed_len == 2
            && norm.len() > 2
            && norm.as_bytes()[0].is_ascii_alphabetic()
            && norm.as_bytes()[1] == b':'
        {
            norm.truncate(3);
        } else {
            norm.truncate(trimmed_len);
        }
    }
    norm
}

pub(crate) fn is_safe_abs_worker_root(raw: &str) -> bool {
    if raw.trim().is_empty() {
        return false;
    }
    let p = Path::new(raw);
    p.is_absolute()
        && !p.components().any(|c| matches!(c, Component::ParentDir))
        && !is_control_or_network_path(raw)
        && !has_reparse_in_path_steps(p, p)
}

pub(crate) fn normalize_key_case(disp: &str) -> String {
    if cfg!(windows) {
        disp.to_ascii_lowercase()
    } else {
        disp.to_string()
    }
}

pub(crate) fn clean_repo_name(raw_name: &str) -> String {
    let clean = sanitized_slug(raw_name);
    if clean.is_empty() {
        "repo".to_string()
    } else {
        clean
    }
}

pub(crate) fn canonical_key_string(path: &Path) -> String {
    normalize_key_case(&exact_worker_root_path(&path.to_string_lossy()))
}

pub(crate) fn canonical_repo_root(repo_root: &Path) -> PathBuf {
    find_git_top_level_pure_fs(repo_root).unwrap_or_else(|| repo_root.to_path_buf())
}

pub(crate) fn checked_wt_root(repo_root: &Path) -> Result<PathBuf, B3Error> {
    if has_reparse_in_path_steps(repo_root, repo_root) {
        return Err(fail(
            "STATE_UNSAFE: repo root has symlink/reparse ancestor",
            1,
        ));
    }
    Ok(canonical_repo_root(repo_root))
}

pub(crate) fn resolve_repo_name_and_common_key_for_wt(
    wt_root: &Path,
) -> Result<(String, String), B3Error> {
    let dot_git_exists = fs::symlink_metadata(wt_root.join(".git")).is_ok();
    if let Some(common_dir) = resolve_verified_git_common_dir_pure_fs(wt_root) {
        let common_norm = canonical_key_string(&common_dir);
        let raw_name = if common_dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(".git"))
        {
            common_dir
                .parent()
                .unwrap_or(wt_root)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("repo")
        } else {
            let leaf = common_dir
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("repo");
            leaf.strip_suffix(".git")
                .or_else(|| leaf.strip_suffix(".GIT"))
                .filter(|s| !s.is_empty())
                .unwrap_or(leaf)
        };
        return Ok((clean_repo_name(raw_name), common_norm));
    }

    if dot_git_exists || is_bare_admin_boundary_pure_fs(wt_root) {
        return Err(fail(
            "STATE_UNSAFE: invalid or unsupported git repository/worktree topology",
            1,
        ));
    }

    let key = canonical_key_string(wt_root);
    let raw_name = wt_root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("repo");
    Ok((clean_repo_name(raw_name), key))
}

pub(crate) fn parse_safe_abs_dir(raw: &str, label: &str) -> Result<PathBuf, B3Error> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || has_control_chars(trimmed)
        || is_unc_or_network_path(trimmed, Path::new(trimmed))
        || !Path::new(trimmed).is_absolute()
    {
        return Err(fail(format!("STATE_CONFIG_INVALID: invalid {label}"), 1));
    }
    Ok(resolve_unresolved_path(Path::new(trimmed), "."))
}

#[cfg(test)]
thread_local! {
    static TEST_STATE_DIR_OVERRIDE: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn swap_test_state_dir_override(next: Option<PathBuf>) -> Option<PathBuf> {
    TEST_STATE_DIR_OVERRIDE.with(|cell| std::mem::replace(&mut *cell.borrow_mut(), next))
}

/// Resolves the single canonical base state directory (`B3_STATE_DIR` override or `~/.b3/state`).
pub(crate) fn resolve_base_state_dir() -> Result<PathBuf, B3Error> {
    #[cfg(test)]
    let test_override = TEST_STATE_DIR_OVERRIDE.with(|cell| cell.borrow().clone());
    #[cfg(not(test))]
    let test_override: Option<PathBuf> = None;

    let candidate = if let Some(dir) = test_override {
        parse_safe_abs_dir(&dir.to_string_lossy(), "B3_STATE_DIR")?
    } else {
        match std::env::var("B3_STATE_DIR") {
            Ok(raw) => parse_safe_abs_dir(&raw, "B3_STATE_DIR")?,
            Err(std::env::VarError::NotPresent) => {
                let mut resolved_home = None;
                for key in ["USERPROFILE", "HOME"] {
                    match std::env::var(key) {
                        Ok(raw) if !raw.trim().is_empty() => {
                            resolved_home = Some(parse_safe_abs_dir(&raw, key)?);
                            break;
                        }
                        Ok(_) | Err(std::env::VarError::NotPresent) => continue,
                        Err(_) => {
                            return Err(fail(format!("STATE_CONFIG_INVALID: non-UTF-8 {key}"), 1));
                        }
                    }
                }
                let home_dir = resolved_home.ok_or_else(|| {
                    fail(
                        "STATE_CONFIG_INVALID: unset HOME/USERPROFILE for ~/.b3/state",
                        1,
                    )
                })?;
                home_dir.join(".b3").join("state")
            }
            Err(_) => return Err(fail("STATE_CONFIG_INVALID: non-UTF-8 B3_STATE_DIR", 1)),
        }
    };
    if has_reparse_in_path_steps(&candidate, &candidate) {
        return Err(fail(
            format!(
                "STATE_UNSAFE: base state directory has symlink/reparse point: {}",
                candidate.display()
            ),
            1,
        ));
    }
    Ok(expand_windows_long_existing_prefix(&candidate))
}

pub(crate) fn state_root_from_base_for_wt(
    wt_root: &Path,
    base_state_dir: PathBuf,
) -> Result<PathBuf, B3Error> {
    let (repo_name, key_input) = resolve_repo_name_and_common_key_for_wt(wt_root)?;
    let digest = sha256_bytes_hex(key_input.as_bytes());
    let repo_key = format!("{repo_name}-{}", &digest[..16]);
    let state_root = base_state_dir.join(&repo_key);
    match fs::symlink_metadata(&state_root) {
        Ok(meta) => {
            if !meta.is_dir() || is_reparse_or_symlink_meta(&meta) {
                return Err(fail(
                    format!(
                        "STATE_UNSAFE: invalid or symlinked repo state directory: {}",
                        state_root.display()
                    ),
                    1,
                ));
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => {
            return Err(fail(
                format!(
                    "STATE_UNSAFE: cannot inspect repo state directory ({}): {e}",
                    state_root.display()
                ),
                1,
            ));
        }
    }
    Ok(state_root)
}

pub(crate) fn resolve_repo_state_root_for_wt(wt_root: &Path) -> Result<PathBuf, B3Error> {
    let base_state_dir = resolve_base_state_dir()?;
    state_root_from_base_for_wt(wt_root, base_state_dir)
}

/// Resolves the canonical per-repo state directory under `~/.b3/state/<repo-key>` (or
/// `B3_STATE_DIR`) using pure-FS verified Git identity (0 Git subprocesses).
pub fn resolve_repo_state_root(repo_root: &Path) -> Result<PathBuf, B3Error> {
    let wt_root = checked_wt_root(repo_root)?;
    resolve_repo_state_root_for_wt(&wt_root)
}

/// Resolves and validates an artifact path against the canonical state root (and product repo
/// root for `ArtifactPurpose::EvidenceSource`) through one security contract.
pub fn resolve_artifact_path(
    repo_root: &Path,
    path_arg: &str,
    purpose: ArtifactPurpose,
) -> Option<(PathBuf, String)> {
    if path_arg.is_empty()
        || has_control_chars(path_arg)
        || path_arg.starts_with(' ')
        || path_arg.starts_with('\t')
        || path_arg.ends_with(' ')
    {
        return None;
    }
    let trimmed = path_arg.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('~')
        || trimmed.contains('`')
        || trimmed.contains('*')
        || trimmed.contains('?')
    {
        return None;
    }

    let wt_root = checked_wt_root(repo_root).ok()?;
    let wt_eff = expand_windows_long_existing_prefix(&wt_root);
    let state_root = resolve_repo_state_root_for_wt(&wt_root).ok()?;

    let is_abs_or_colon = Path::new(trimmed).is_absolute() || trimmed.contains(':');
    let full = if is_abs_or_colon {
        resolve_safe_repo_write_path(&state_root, trimmed)
            .map(|(f, _)| f)
            .or_else(|| {
                (purpose == ArtifactPurpose::EvidenceSource)
                    .then(|| resolve_safe_repo_write_path(&wt_eff, trimmed).map(|(f, _)| f))
                    .flatten()
            })?
    } else {
        test_contained_repo_path(&wt_eff, trimmed)
            .map(|(f, _)| expand_windows_long_existing_prefix(&f))?
    };

    let full_slash = display_clean(&full);
    if let Some((_, sr_rel)) = resolve_safe_repo_write_path(&state_root, &full_slash) {
        if test_secret_path(&sr_rel) {
            return None;
        }
        let leaf_lower = full
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let allowed = match (classify_state_rel_path(&sr_rel), purpose) {
            (StatePathClass::NativeOwned, _) => false,
            (StatePathClass::Evidence, ArtifactPurpose::VerifyReceipt) => {
                leaf_lower.ends_with(".verify") || leaf_lower.ends_with(".receipt")
            }
            (StatePathClass::Evidence, ArtifactPurpose::ReviewLedger) => {
                leaf_lower.ends_with(".md")
            }
            (StatePathClass::Evidence, ArtifactPurpose::EvidenceManifest) => {
                leaf_lower.ends_with(".manifest")
            }
            (StatePathClass::Evidence, ArtifactPurpose::Proof) => true,
            (
                StatePathClass::AgentRunFile { .. } | StatePathClass::Evidence,
                ArtifactPurpose::VerifyLog,
            ) => leaf_lower.ends_with(".log"),
            (
                StatePathClass::AgentRunFile { .. } | StatePathClass::Evidence,
                ArtifactPurpose::ContextCache,
            ) => {
                leaf_lower.ends_with(".ctx")
                    || (leaf_lower.starts_with("context-cache") && leaf_lower.ends_with(".txt"))
            }
            (
                StatePathClass::AgentRunFile { .. } | StatePathClass::Evidence,
                ArtifactPurpose::RunArtifact | ArtifactPurpose::EvidenceSource,
            ) => true,
            (StatePathClass::AgentRunFile { .. }, _) => false,
        };
        if !allowed {
            return None;
        }
        return Some((full, full_slash));
    }

    if purpose != ArtifactPurpose::EvidenceSource {
        return None;
    }

    if let Some(base_state_dir) = state_root.parent() {
        if resolve_safe_repo_write_path(base_state_dir, &full_slash).is_some() {
            return None;
        }
    }

    let repo_rel = get_repo_relative_path(&wt_eff, &full);
    if repo_rel.is_empty()
        || Path::new(&repo_rel).is_absolute()
        || test_secret_path(&repo_rel)
        || is_protected_dot_b3_config_rel(&repo_rel)
    {
        return None;
    }
    Some((full, repo_rel))
}

/// Escapes pipe delimiters using backslash-run-before-pipe encoding so literal
/// backslashes not preceding `|` (Windows paths, UNC, regexes) remain verbatim.
pub(crate) fn escape_md_table_cell(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut bs = 0usize;
    for ch in raw.chars() {
        match ch {
            '\\' => bs += 1,
            '|' => {
                for _ in 0..(2 * bs + 1) {
                    out.push('\\');
                }
                out.push('|');
                bs = 0;
            }
            _ => {
                for _ in 0..bs {
                    out.push('\\');
                }
                bs = 0;
                out.push(ch);
            }
        }
    }
    for _ in 0..bs {
        out.push('\\');
    }
    out
}

/// Splits a Markdown table row on unescaped `|` delimiters using backslash-run-before-pipe
/// decoding: a run of `k` backslashes before `|` yields `k / 2` literal backslashes and treats
/// `|` as literal when `k` is odd (delimiter when even). Backslash runs not before `|` stay verbatim.
pub(crate) fn split_md_table_cells(trimmed: &str) -> Option<Vec<String>> {
    let after_open = trimmed.strip_prefix('|')?;
    let mut cells: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut bs = 0usize;
    let mut ended_with_unescaped_pipe = false;
    for ch in after_open.chars() {
        match ch {
            '\\' => {
                bs += 1;
                ended_with_unescaped_pipe = false;
            }
            '|' => {
                for _ in 0..(bs / 2) {
                    cur.push('\\');
                }
                if bs % 2 == 1 {
                    cur.push('|');
                    ended_with_unescaped_pipe = false;
                } else {
                    cells.push(cur.trim().to_string());
                    cur.clear();
                    ended_with_unescaped_pipe = true;
                }
                bs = 0;
            }
            _ => {
                for _ in 0..bs {
                    cur.push('\\');
                }
                bs = 0;
                cur.push(ch);
                ended_with_unescaped_pipe = false;
            }
        }
    }
    for _ in 0..bs {
        cur.push('\\');
    }
    if !(ended_with_unescaped_pipe && cur.trim().is_empty()) {
        cells.push(cur.trim().to_string());
    }
    let is_md_separator_cell = |c: &str| {
        let inner = c.strip_prefix(':').unwrap_or(c);
        let inner = inner.strip_suffix(':').unwrap_or(inner);
        !inner.is_empty() && inner.bytes().all(|b| b == b'-')
    };
    if !cells.is_empty() && cells.iter().all(|c| is_md_separator_cell(c)) {
        return None;
    }
    Some(cells)
}

pub(crate) fn run_dir_is_research_namespace(run_dir: &Path) -> bool {
    run_dir
        .parent()
        .and_then(Path::parent)
        .and_then(Path::file_name)
        .and_then(|n| n.to_str())
        .is_some_and(|ns| ns.eq_ignore_ascii_case("research-ship"))
}

pub(crate) fn empty_plan_is_malformed_or_shadowing(
    run_dir: &Path,
    is_research: bool,
    plan_name: &str,
    plan_raw: &str,
) -> bool {
    if !is_research
        && plan_name == "research-plan.md"
        && !matches!(
            fs::symlink_metadata(run_dir.join("master-plan.md")),
            Err(e) if e.kind() == ErrorKind::NotFound
        )
    {
        return true;
    }
    let mut in_work_section = false;
    let mut saw_work_heading = false;
    let mut saw_table_row = false;
    let mut saw_non_table_entry = false;
    let mut has_research_colon = false;
    for line in plan_raw.lines() {
        let t = line.trim();
        let low = t.to_ascii_lowercase();
        if low.starts_with("# research plan:") {
            has_research_colon = true;
        }
        if low.starts_with("## ") {
            in_work_section = low == "## tasks" || low == "## units";
            if in_work_section {
                saw_work_heading = true;
            }
            continue;
        }
        if !in_work_section || t.is_empty() {
            continue;
        }
        if t.starts_with('|') {
            saw_table_row = true;
        } else {
            saw_non_table_entry = true;
        }
    }
    saw_non_table_entry
        || (saw_work_heading && !saw_table_row)
        || (has_research_colon && !saw_table_row)
}

/// Loads and validates the canonical plan file (`research-plan.md` or `master-plan.md`) and
/// optional `evidence-index.md` for a run directory. Returns `Ok(None)` when no plan file exists
/// or when the file contains no task/unit sections (preserving pre-plan init and table-only stub
/// fixtures). When `mode_hint_override` is `Some`, uses that mode hint directly instead of reading
/// `progress.md` for `ResearchShip` plans.
pub(crate) fn load_validated_run_plan(
    run_dir: &Path,
    is_research: bool,
    err_prefix: &str,
    mode_hint_override: Option<&str>,
) -> Result<Option<(crate::guard::plan::CanonicalPlan, &'static str)>, B3Error> {
    let research_plan = run_dir.join("research-plan.md");
    let plan_name = if is_research {
        "research-plan.md"
    } else {
        match fs::symlink_metadata(&research_plan) {
            Ok(m) => {
                if is_reparse_or_symlink_meta(&m) || !m.is_file() {
                    return Err(fail(format!("{err_prefix}: unsafe research-plan.md"), 1));
                }
                "research-plan.md"
            }
            Err(e) if e.kind() == ErrorKind::NotFound => "master-plan.md",
            Err(e) => {
                return Err(fail(
                    format!("{err_prefix}: cannot inspect research-plan.md: {e}"),
                    1,
                ));
            }
        }
    };
    let plan_path = run_dir.join(plan_name);
    let plan_raw = match fs::symlink_metadata(&plan_path) {
        Ok(_) => read_nonlink_file_checked(&plan_path, plan_name, err_prefix)?,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(fail(
                format!("{err_prefix}: cannot inspect {plan_name}: {e}"),
                1,
            ));
        }
    };
    let ev_path = run_dir.join("evidence-index.md");
    let ev_raw = match fs::symlink_metadata(&ev_path) {
        Ok(_) => Some(read_nonlink_file_checked(
            &ev_path,
            "evidence-index.md",
            err_prefix,
        )?),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => {
            return Err(fail(
                format!("{err_prefix}: cannot inspect evidence-index.md: {e}"),
                1,
            ));
        }
    };
    let plan = parse_plan_markdown(&plan_raw, ev_raw.as_deref());
    if plan.tasks.is_empty() {
        if empty_plan_is_malformed_or_shadowing(run_dir, is_research, plan_name, &plan_raw) {
            return Err(fail(
                format!("{err_prefix}: {plan_name} has no parseable task/unit entries"),
                1,
            ));
        }
        return Ok(None);
    }
    let owned_mode;
    let mode_hint: &str = if plan.kind == PlanKind::ResearchShip {
        match mode_hint_override {
            Some(h) => h,
            None => {
                let prog_path = run_dir.join("progress.md");
                owned_mode = match fs::symlink_metadata(&prog_path) {
                    Ok(_) => {
                        let raw = read_nonlink_file_checked(&prog_path, "progress.md", err_prefix)?;
                        let parsed = parse_progress_markdown(&raw, true);
                        if parsed
                            .malformed_reasons
                            .iter()
                            .any(|r| r == "contradictory_header_mode")
                        {
                            return Err(fail(
                                format!("{err_prefix}: contradictory_header_mode in progress.md"),
                                1,
                            ));
                        }
                        parsed.mode
                    }
                    Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
                    Err(e) => {
                        return Err(fail(
                            format!("{err_prefix}: cannot inspect progress.md: {e}"),
                            1,
                        ));
                    }
                };
                owned_mode.as_str()
            }
        }
    } else {
        ""
    };
    if let Err(e) = validate_plan(&plan, mode_hint) {
        return Err(fail(
            format!("{err_prefix}: {plan_name} invalid: {}", e.message),
            1,
        ));
    }
    Ok(Some((plan, plan_name)))
}

/// Loads the validated canonical plan AND computes all task contract fingerprints once,
/// returning `(plan, plan_name, task_fps)` so callers do not re-read/re-parse the plan.
#[allow(clippy::type_complexity)]
pub(crate) fn load_live_plan_task_fps_with_plan(
    run_dir: &Path,
    is_research: bool,
) -> Result<
    Option<(
        crate::guard::plan::CanonicalPlan,
        &'static str,
        HashMap<String, String>,
    )>,
    B3Error,
> {
    let Some((plan, plan_name)) =
        load_validated_run_plan(run_dir, is_research, "STATE_OWNERSHIP", None)?
    else {
        return Ok(None);
    };
    let ctx = PlanContractContext::new(&plan);
    let mut fps = HashMap::with_capacity(plan.tasks.len());
    for task in &plan.tasks {
        let fp = ctx.compute_task_contract_fp(task)?;
        if fps.insert(task.id.clone(), fp).is_some() {
            return Err(fail(
                format!(
                    "STATE_OWNERSHIP: duplicate task id '{}' in {plan_name}",
                    task.id
                ),
                1,
            ));
        }
    }
    Ok(Some((plan, plan_name, fps)))
}

/// Loads live per-task contract fingerprints from the canonical plan (`research-plan.md` or
/// `master-plan.md`) and optional `evidence-index.md`, matching `run-check` parity while failing
/// closed on symlinks, read errors, or duplicate task IDs. Returns `Ok(None)` when no canonical
/// plan file exists or when the file contains no task/unit sections (preserving pre-plan init and
/// table-only stub fixtures).
pub(crate) fn load_live_plan_task_fps(
    run_dir: &Path,
    is_research: bool,
) -> Result<Option<HashMap<String, String>>, B3Error> {
    Ok(load_live_plan_task_fps_with_plan(run_dir, is_research)?.map(|(_, _, fps)| fps))
}

struct WorkerAssignedState {
    had_canonical_plan: bool,
    assigned: Vec<(String, BoundDispatchIdentity)>,
    dispatches: Vec<DispatchRecord>,
    parsed_prog: Option<ParsedProgress>,
    live_plan: Option<(
        crate::guard::plan::CanonicalPlan,
        &'static str,
        HashMap<String, String>,
    )>,
}

fn assigned_in_progress_identities_for_worktree_with_schema(
    run_dir: &Path,
    wt_root: &Path,
    peer_owns_target: bool,
    worker_ctx: bool,
    schema_mode: RunSchemaMode,
    repo_case_ins: bool,
) -> WorkerAssignedState {
    let empty_state = |had_canonical_plan: bool| WorkerAssignedState {
        had_canonical_plan,
        assigned: Vec::new(),
        dispatches: Vec::new(),
        parsed_prog: None,
        live_plan: None,
    };
    let wt_norm = exact_worker_root_path(&wt_root.to_string_lossy());
    let case_ins = cfg!(windows) || cfg!(target_os = "macos") || repo_case_ins;
    // Fail closed if dispatch records cannot be read; dispatch history is authoritative per task
    // so an exited/cancelled dispatch or stale progress.md row can never grant write access.
    let Ok(dispatches) = load_dispatch_records_with_schema(run_dir, schema_mode) else {
        return empty_state(false);
    };
    let is_research = run_dir_is_research_namespace(run_dir);
    let Ok(live_plan) = load_live_plan_task_fps_with_plan(run_dir, is_research) else {
        return empty_state(false);
    };
    let had_canonical_plan = live_plan.is_some();
    let fp_matches_live = |task_id: &str, fp: &str| match &live_plan {
        Some((_, _, fps)) => !fp.is_empty() && fps.get(task_id).is_some_and(|live| live == fp),
        None => true,
    };
    let prog = run_dir.join("progress.md");
    let parsed_prog = match fs::symlink_metadata(&prog) {
        Ok(_) => {
            let Ok(raw) = read_nonlink_file_checked(&prog, "progress.md", "RUN_CHECK_FAIL") else {
                return empty_state(had_canonical_plan);
            };
            if read_header_run_status(&raw).is_err() {
                return empty_state(had_canonical_plan);
            }
            Some(parse_progress_markdown(&raw, is_research))
        }
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(_) => return empty_state(had_canonical_plan),
    };
    if let Some(ref p) = parsed_prog {
        if !p.malformed_reasons.is_empty() {
            return empty_state(had_canonical_plan);
        }
    }
    let mut active_task_counts: HashMap<&str, usize> = HashMap::new();
    for rec in dispatches.iter().filter(|rec| rec.state.is_active()) {
        *active_task_counts.entry(rec.task_id.as_str()).or_insert(0) += 1;
    }
    let mut tasks_with_dispatch_history: HashSet<String> = HashSet::new();
    let mut active_dispatch_owners: HashMap<String, Option<(String, BoundDispatchIdentity)>> =
        HashMap::new();
    for rec in &dispatches {
        tasks_with_dispatch_history.insert(rec.task_id.clone());
        if !rec.state.retains_worker_write_auth() {
            continue;
        }
        if active_task_counts
            .get(rec.task_id.as_str())
            .copied()
            .unwrap_or(0)
            != 1
        {
            active_dispatch_owners.insert(rec.task_id.clone(), None);
            continue;
        }
        let candidate = if !rec.mode.is_read_only()
            && fp_matches_live(&rec.task_id, &rec.dispatch_fingerprint)
            && active_dispatch_matches_progress_ci(rec, parsed_prog.as_ref(), is_research, case_ins)
            && is_safe_abs_worker_root(&rec.worker_root)
        {
            Some((
                exact_worker_root_path(&rec.worker_root),
                BoundDispatchIdentity::Dispatch(BoundDispatchRecord::from_record(rec)),
            ))
        } else {
            None
        };
        active_dispatch_owners.insert(rec.task_id.clone(), candidate);
    }

    // Legacy fallback: only linked peer worktrees (never a subagent sharing the parent's owner
    // checkout) with zero dispatch history and a single unambiguous `progress.md` row may derive
    // write ownership from `progress.md`. Once an `AttemptAwareV2` run has recorded any dispatch
    // or allocated an attempt sequence, `LegacyProgress` fallback is disabled run-wide (SEC-02).
    let v2_has_dispatch_state = schema_mode == RunSchemaMode::AttemptAwareV2
        && (!dispatches.is_empty()
            || !matches!(
                fs::symlink_metadata(run_dir.join(".attempt-seq")),
                Err(e) if e.kind() == ErrorKind::NotFound
            ));
    let mut legacy_progress_owners: HashMap<String, Option<(String, BoundDispatchIdentity)>> =
        HashMap::new();
    if peer_owns_target && !v2_has_dispatch_state {
        if let Some(ref parsed) = parsed_prog {
            if parsed.malformed_reasons.is_empty() && !is_terminal_run_status(&parsed.run_status) {
                for row in &parsed.rows {
                    if !row.checkpoint_status().is_in_progress()
                        || DispatchMode::parse_ci(&row.mode).is_some_and(DispatchMode::is_read_only)
                        || row.impl_agent.eq_ignore_ascii_case("inline")
                        || tasks_with_dispatch_history.contains(&row.id)
                    {
                        continue;
                    }
                    if (!row.spec_fingerprint.is_empty()
                        && row.spec_fingerprint != row.dispatch_fingerprint)
                        || !fp_matches_live(&row.id, &row.dispatch_fingerprint)
                    {
                        continue;
                    }
                    let matching_at: Vec<&ParsedActiveTableRow> = parsed
                        .active_table_rows
                        .iter()
                        .filter(|e| e.work_id == row.id)
                        .collect();
                    let prog_phases: Vec<&str> = if matching_at.is_empty() {
                        vec![row.phase.as_str()]
                    } else {
                        parsed
                            .rows
                            .iter()
                            .filter(|r| {
                                r.id == row.id && r.checkpoint_status().allows_active_dispatch()
                            })
                            .map(|r| r.phase.as_str())
                            .collect()
                    };
                    if validate_task_phase_declarations(
                        None,
                        prog_phases,
                        matching_at.iter().map(|e| e.phase.as_str()),
                        is_research,
                    )
                    .is_err()
                        || !active_table_identities_consistent_ci(&matching_at, case_ins)
                    {
                        continue;
                    }
                    let allowed_legacy_reads: Vec<String> = row
                        .read_only_deps
                        .iter()
                        .chain(row.scope.iter())
                        .cloned()
                        .collect();
                    let active_table_conflict = matching_at.iter().any(|e| {
                        let ro_conflict = row.mode.eq_ignore_ascii_case("SHARED_READ_ONLY")
                            && !e.write_paths.is_empty();
                        let write_scope_conflict = !e.write_paths.is_empty()
                            && !row.scope.is_empty()
                            && !dispatch_paths_covered_by(&e.write_paths, &row.scope, case_ins);
                        let read_scope_conflict = !e.read_paths.is_empty()
                            && !allowed_legacy_reads.is_empty()
                            && !dispatch_paths_covered_by(
                                &e.read_paths,
                                &allowed_legacy_reads,
                                case_ins,
                            );
                        ro_conflict
                            || write_scope_conflict
                            || read_scope_conflict
                            || (!e.subagent_id.is_empty()
                                && !row.impl_agent.is_empty()
                                && e.subagent_id != row.impl_agent)
                            || (!e.dispatch_plan_version.is_empty()
                                && !row.dispatch_plan_version.is_empty()
                                && e.dispatch_plan_version != row.dispatch_plan_version)
                            || (!e.dispatch_fingerprint.is_empty()
                                && !row.dispatch_fingerprint.is_empty()
                                && e.dispatch_fingerprint != row.dispatch_fingerprint)
                    });
                    if active_table_conflict {
                        continue;
                    }
                    if worker_ctx
                        && (row.impl_agent.is_empty() || row.dispatch_fingerprint.is_empty())
                    {
                        continue;
                    }
                    let candidate = if is_safe_abs_worker_root(&row.worker_root) {
                        let wr_norm = exact_worker_root_path(&row.worker_root);
                        Some((
                            wr_norm.clone(),
                            BoundDispatchIdentity::LegacyProgress(BoundLegacyProgress {
                                task_id: row.id.clone(),
                                impl_agent: row.impl_agent.clone(),
                                dispatch_plan_version: row.dispatch_plan_version.clone(),
                                dispatch_fingerprint: row.dispatch_fingerprint.clone(),
                                mode_upper: row.mode.to_ascii_uppercase(),
                                worker_root_norm: wr_norm,
                                phase: row.phase.clone(),
                            }),
                        ))
                    } else {
                        None
                    };
                    legacy_progress_owners
                        .entry(row.id.clone())
                        .and_modify(|existing| {
                            let same = match (existing.as_ref(), candidate.as_ref()) {
                                (Some((a, ia)), Some((b, ib))) => {
                                    paths_equal_fs(a, b, case_ins) && ia.same_identity(ib, case_ins)
                                }
                                _ => false,
                            };
                            if !same {
                                *existing = None;
                            }
                        })
                        .or_insert(candidate);
                }
            }
        }
    }

    let mut out = Vec::new();
    for (tid, owner_opt) in active_dispatch_owners
        .into_iter()
        .chain(legacy_progress_owners)
    {
        if let Some((owner_norm, identity)) = owner_opt {
            if paths_equal_fs(&owner_norm, &wt_norm, case_ins)
                && !out.iter().any(|(x, _)| x == &tid)
            {
                out.push((tid, identity));
            }
        }
    }
    WorkerAssignedState {
        had_canonical_plan,
        assigned: out,
        dispatches,
        parsed_prog,
        live_plan,
    }
}

pub(crate) fn artifact_leaf_matches_task_id(leaf: &str, task_id: &str) -> bool {
    let leaf_b = leaf.as_bytes();
    let tid_b = task_id.as_bytes();
    !tid_b.is_empty()
        && leaf_b.len() > tid_b.len()
        && &leaf_b[..tid_b.len()] == tid_b
        && matches!(leaf_b[tid_b.len()], b'.' | b'-' | b'_')
}

/// Collects all known exact task/unit IDs registered in a run (`dispatches/`, `progress.md`,
/// and `master-plan.md`/`research-plan.md`) so artifact ownership resolves exact longest-match
/// prefixes before treating `-`, `_`, or `.` as task-local suffixes.
/// Ignores `NotFound` and fails closed on non-`NotFound` read, symlink, or size errors.
pub(crate) fn read_run_task_ids(run_dir: &Path) -> Result<Vec<String>, B3Error> {
    read_run_task_ids_with_preloaded(run_dir, None, None, None, None)
}

pub(crate) fn read_run_task_ids_with_preloaded(
    run_dir: &Path,
    dispatches_opt: Option<&[DispatchRecord]>,
    progress_opt: Option<&ParsedProgress>,
    plan_opt: Option<(&str, &crate::guard::plan::CanonicalPlan)>,
    schema_mode_opt: Option<RunSchemaMode>,
) -> Result<Vec<String>, B3Error> {
    let mut ids: Vec<String> = Vec::new();
    let mut push_id = |id: &str| {
        if !id.is_empty() && !ids.iter().any(|x| x == id) {
            ids.push(id.to_string());
        }
    };
    if let Some(dispatches) = dispatches_opt {
        for rec in dispatches {
            push_id(&rec.task_id);
        }
    } else {
        let disp_dir = run_dir.join("dispatches");
        match fs::symlink_metadata(&disp_dir) {
            Ok(meta) => {
                if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() {
                    return Err(fail("STATE_OWNERSHIP: unsafe dispatches directory", 1));
                }
                let dispatches = match schema_mode_opt {
                    Some(sm) => load_dispatch_records_with_schema(run_dir, sm)?,
                    None => load_dispatch_records(run_dir)?,
                };
                for rec in dispatches {
                    push_id(&rec.task_id);
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                return Err(fail(
                    format!("STATE_OWNERSHIP: failed inspecting dispatches directory: {e}"),
                    1,
                ));
            }
        }
    }
    let read_opt_file = |path: &Path, label: &str| -> Result<Option<String>, B3Error> {
        match fs::symlink_metadata(path) {
            Ok(_) => read_nonlink_file_checked(path, label, "STATE_OWNERSHIP").map(Some),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(fail(
                format!("STATE_OWNERSHIP: failed inspecting {label}: {e}"),
                1,
            )),
        }
    };
    if let Some(parsed) = progress_opt {
        for row in &parsed.rows {
            push_id(&row.id);
        }
    } else if let Some(raw) = read_opt_file(&run_dir.join("progress.md"), "progress.md")? {
        let parsed = parse_progress_markdown(&raw, run_dir_is_research_namespace(run_dir));
        for row in parsed.rows {
            push_id(&row.id);
        }
    }
    for plan_name in ["master-plan.md", "research-plan.md"] {
        if let Some((loaded_name, loaded_plan)) = plan_opt {
            if loaded_name == plan_name {
                for t in &loaded_plan.tasks {
                    push_id(&t.id);
                }
                continue;
            }
        }
        if let Some(raw) = read_opt_file(&run_dir.join(plan_name), plan_name)? {
            let parsed = crate::guard::plan::parse_plan_markdown(&raw, None);
            for t in parsed.tasks {
                push_id(&t.id);
            }
        }
    }
    Ok(ids)
}

pub(crate) fn artifact_leaf_matches_task_id_mode(
    leaf: &str,
    task_id: &str,
    case_insensitive: bool,
) -> bool {
    if !case_insensitive {
        return artifact_leaf_matches_task_id(leaf, task_id);
    }
    let leaf_b = leaf.as_bytes();
    let tid_b = task_id.as_bytes();
    !tid_b.is_empty()
        && leaf_b.len() > tid_b.len()
        && leaf_b[..tid_b.len()].eq_ignore_ascii_case(tid_b)
        && matches!(leaf_b[tid_b.len()], b'.' | b'-' | b'_')
}

/// Returns true only when `task_id` matches `leaf` exactly and no longer known task ID
/// (including case-variant peers on case-insensitive filesystems) owns `leaf`.
pub(crate) fn artifact_leaf_owner_match(
    leaf: &str,
    task_id: &str,
    known_ids: &[String],
    case_insensitive: bool,
) -> bool {
    if !artifact_leaf_matches_task_id(leaf, task_id) {
        return false;
    }
    let shadowed = known_ids.iter().any(|cand| {
        cand.as_str() != task_id
            && (artifact_leaf_matches_task_id_mode(leaf, cand, case_insensitive)
                && (cand.len() > task_id.len()
                    || (case_insensitive && cand.eq_ignore_ascii_case(task_id))))
    });
    !shadowed
}

pub(crate) fn is_worker_mutation_env() -> bool {
    let role = match std::env::var("B3_PR_MUTATION_ROLE") {
        Ok(v) => v.trim().to_ascii_lowercase(),
        Err(std::env::VarError::NotPresent) => String::new(),
        Err(std::env::VarError::NotUnicode(_)) => return true,
    };
    let sub = match std::env::var("B3_SUBAGENT") {
        Ok(v) => v.trim().to_ascii_lowercase(),
        Err(std::env::VarError::NotPresent) => String::new(),
        Err(std::env::VarError::NotUnicode(_)) => return true,
    };
    role == "worker" || matches!(sub.as_str(), "1" | "true")
}

pub(crate) fn ensure_parent_mutation_allowed(context_err_prefix: &str) -> Result<(), B3Error> {
    if is_worker_mutation_env() {
        return Err(fail(
            format!(
                "{context_err_prefix}: worker/subagent context cannot mutate parent-owned run/ledger state"
            ),
            1,
        ));
    }
    Ok(())
}

/// Resolves the enclosing `<ns>/runs/<run_id>` directory for a receipt or log path
/// inside `<state_root>` (including run-root and nested `evidence/` paths).
pub(crate) fn run_dir_for_artifact(repo_root: &Path, full_path: &Path) -> Option<PathBuf> {
    if let Ok(wt_root) = checked_wt_root(repo_root) {
        if let Ok(state_root) = resolve_repo_state_root_for_wt(&wt_root) {
            let full_slash = display_clean(full_path);
            if let Some((_, sr_rel)) = resolve_safe_repo_write_path(&state_root, &full_slash) {
                let mut segs = sr_rel.split('/').filter(|s| !s.is_empty());
                if let (Some(ns), Some(runs_seg), Some(run_id)) =
                    (segs.next(), segs.next(), segs.next())
                {
                    if is_ship_namespace_icase(ns)
                        && runs_seg.eq_ignore_ascii_case("runs")
                        && valid_run_id(run_id)
                    {
                        return Some(state_root.join(ns).join(runs_seg).join(run_id));
                    }
                }
            }
        }
    }
    let mut cur = full_path.parent()?;
    loop {
        let run_id_os = cur.file_name()?;
        let runs_dir = cur.parent()?;
        let ns_dir = runs_dir.parent()?;
        let runs_name = runs_dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let ns_name = ns_dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let run_id = run_id_os.to_str().unwrap_or("");
        if is_ship_namespace_icase(ns_name)
            && runs_name.eq_ignore_ascii_case("runs")
            && valid_run_id(run_id)
        {
            return Some(cur.to_path_buf());
        }
        cur = cur.parent()?;
    }
}

pub(crate) fn canonicalize_run_status(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        String::new()
    } else if is_terminal_run_status(t) {
        t.to_ascii_uppercase()
    } else {
        t.to_ascii_lowercase()
    }
}

pub(crate) fn read_header_run_status(raw: &str) -> Result<Option<String>, ()> {
    let mut found: Option<String> = None;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("## ") || trimmed.starts_with("### ") {
            break;
        }
        if let Some((k, v)) = trimmed.strip_prefix("- ").and_then(|r| r.split_once(':')) {
            if k.trim() == "run_status" {
                let val = canonicalize_run_status(v);
                if let Some(ref prev) = found {
                    if prev != &val {
                        return Err(());
                    }
                } else {
                    found = Some(val);
                }
            }
        }
    }
    Ok(found.filter(|s| !s.is_empty()))
}

pub(crate) fn read_run_status(run_dir: &Path) -> String {
    let prog = run_dir.join("progress.md");
    let Ok(raw) = read_nonlink_file_checked(&prog, "progress.md", "RUN_CHECK_FAIL") else {
        return "unknown".to_string();
    };
    match read_header_run_status(&raw) {
        Ok(Some(st)) => st,
        _ => "unknown".to_string(),
    }
}

pub(crate) fn is_terminal_run_status(status: &str) -> bool {
    matches!(
        status.trim().to_ascii_uppercase().as_str(),
        "PASS" | "COMPLETED" | "MERGED" | "ABORTED" | "CANCELLED" | "FAIL" | "FAILED" | "DONE"
    )
}

fn is_run_idle_matching<F: FnOnce(&str) -> bool>(run_dir: &Path, status_ok: F) -> bool {
    let prog = run_dir.join("progress.md");
    let Ok(raw) = read_nonlink_file_checked(&prog, "progress.md", "RUN_CHECK_FAIL") else {
        return false;
    };
    let Ok(Some(st)) = read_header_run_status(&raw) else {
        return false;
    };
    if !status_ok(&st) {
        return false;
    }
    // A run-level verification reservation survives terminal progress metadata.
    // Only a successful empty observation is safe for cleanup or idle reuse.
    if !super::verify::active_verification_claims(run_dir).is_ok_and(|claims| claims.is_empty()) {
        return false;
    }
    let is_research = run_dir_is_research_namespace(run_dir);
    let parsed = parse_progress_markdown(&raw, is_research);
    if !parsed.malformed_reasons.is_empty() {
        return false;
    }
    let Ok(dispatches) = load_dispatch_records(run_dir) else {
        return false;
    };
    collect_run_reservation_state_with_parsed(
        run_dir,
        is_research,
        &dispatches,
        Some(Some(&parsed)),
        None,
        None,
        "RUN_CHECK_FAIL",
        cfg!(any(windows, target_os = "macos")),
    )
    .is_ok_and(|state| !state.has_active_or_unreconciled_work)
}

/// Returns true when `run_dir` still has active dispatches, unreconciled progress/active-table
/// ownership, malformed/contradictory checkpoints, or unreadable/unsafe state that requires
/// retaining its owner worktree pointer and blocking cleanup even while the owner is offline.
pub(crate) fn run_requires_owner_retention(
    run_dir: &Path,
    is_research: bool,
    owner_wt_hint: Option<&str>,
) -> bool {
    match fs::symlink_metadata(run_dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => return false,
        Err(_) => return true,
        Ok(meta) if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() => return true,
        Ok(_) => {}
    }
    if !super::verify::active_verification_claims(run_dir).is_ok_and(|claims| claims.is_empty()) {
        return true;
    }
    let prog_path = run_dir.join("progress.md");
    let parsed_opt = match fs::symlink_metadata(&prog_path) {
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(_) => return true,
        Ok(_) => {
            let Ok(raw) = read_nonlink_file_checked(&prog_path, "progress.md", "RUN_CHECK_FAIL")
            else {
                return true;
            };
            if read_header_run_status(&raw).is_err() {
                return true;
            }
            let parsed = parse_progress_markdown(&raw, is_research);
            if !parsed.malformed_reasons.is_empty() {
                return true;
            }
            Some(parsed)
        }
    };
    let Ok(dispatches) = load_dispatch_records(run_dir) else {
        return true;
    };
    !collect_run_reservation_state_with_parsed(
        run_dir,
        is_research,
        &dispatches,
        Some(parsed_opt.as_ref()),
        None,
        owner_wt_hint,
        "RUN_CHECK_FAIL",
        cfg!(any(windows, target_os = "macos")),
    )
    .is_ok_and(|st| !st.has_active_or_unreconciled_work)
}

pub(crate) fn filter_safe_rel_paths(paths: &[String]) -> Vec<String> {
    paths
        .iter()
        .map(|p| normalize_path_value(p))
        .filter(|p| is_safe_dispatch_rel_path(p))
        .collect()
}

pub(crate) fn is_safe_dispatch_rel_path(p: &str) -> bool {
    let norm = p.trim();
    let trimmed = norm.trim_end_matches('/');
    norm == p
        && !norm.is_empty()
        && !trimmed.is_empty()
        && norm != "."
        && !norm.starts_with('/')
        && !norm.starts_with('~')
        && !norm.contains('\\')
        && !norm.contains("//")
        && !norm.contains('`')
        && !crate::fs::has_dotdot_segment(norm)
        && !has_control_chars(norm)
        && !norm
            .bytes()
            .any(|b| matches!(b, b';' | b'|' | b':' | b'*' | b'?' | b'\r' | b'\n'))
        && !test_secret_path(trimmed)
        && !is_protected_dot_b3_config_rel(trimmed)
        && !test_checkpoint_staging_path(trimmed, true)
        && !norm
            .split('/')
            .any(|s| s == "." || s.eq_ignore_ascii_case(".git"))
}

pub(crate) fn is_safe_dispatch_csv_path(p: &str) -> bool {
    is_safe_dispatch_rel_path(p)
        && !p.contains(',')
        && p != "none"
        && p != "[]"
        && !(p.starts_with('[') && p.ends_with(']'))
}

fn normalized_safe_dispatch_paths(paths: &[String]) -> Option<Vec<String>> {
    let mut out = Vec::with_capacity(paths.len());
    for raw in paths {
        let norm = normalize_path_value(raw);
        if !is_safe_dispatch_rel_path(&norm) {
            return None;
        }
        push_unique_str(&mut out, norm);
    }
    Some(out)
}

/// Returns true when every claimed path is safe and covered by an allowed path prefix.
/// An empty `claimed` slice represents a partial/omitted declaration and returns true.
pub(crate) fn dispatch_paths_covered_by(
    claimed: &[String],
    allowed: &[String],
    case_ins: bool,
) -> bool {
    if claimed.is_empty() {
        return true;
    }
    let Some(norm_claimed) = normalized_safe_dispatch_paths(claimed) else {
        return false;
    };
    let Some(norm_allowed) = normalized_safe_dispatch_paths(allowed) else {
        return false;
    };
    if norm_allowed.is_empty() {
        return false;
    }
    norm_claimed.iter().all(|c| {
        norm_allowed
            .iter()
            .any(|a| crate::fs::path_matches_prefix(c, a, case_ins))
    })
}

/// Returns true when two explicit path sets cover the exact same scope regardless of order,
/// duplicates, path separators, or redundant subpaths.
pub(crate) fn dispatch_paths_equivalent(a: &[String], b: &[String], case_ins: bool) -> bool {
    dispatch_paths_covered_by(a, b, case_ins) && dispatch_paths_covered_by(b, a, case_ins)
}

pub(crate) fn canonical_research_stage(raw: &str) -> Option<String> {
    let cleaned = clean_opt_cell(raw);
    let up = cleaned.to_ascii_uppercase();
    (up.len() == 1 && matches!(up.as_bytes()[0], b'A'..=b'K')).then_some(up)
}

pub(crate) fn research_stage_matches(a: &str, b: &str) -> bool {
    matches!(
        (canonical_research_stage(a), canonical_research_stage(b)),
        (Some(sa), Some(sb)) if sa == sb
    )
}

pub(crate) fn phase_values_match(a: &str, b: &str, is_research: bool) -> bool {
    if is_research {
        research_stage_matches(a, b)
    } else {
        a.trim() == b.trim()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PhaseConsistencyError {
    InvalidResearchPhase,
    ContradictoryPhase,
}

/// Validates all non-empty phase declarations for a task across its active dispatch stage,
/// relevant progress rows, and `## Active dispatch` table rows. Order-independent, ignores empty
/// declarations, checks all non-empty entries for valid research stages before reporting a
/// phase contradiction so research invalid-stage reporting is deterministic.
pub(crate) fn validate_task_phase_declarations<'a>(
    dispatch_stage: Option<&'a str>,
    progress_phases: impl IntoIterator<Item = &'a str>,
    active_table_phases: impl IntoIterator<Item = &'a str>,
    is_research: bool,
) -> Result<Option<&'a str>, PhaseConsistencyError> {
    let mut non_empty: Vec<&'a str> = Vec::new();
    if let Some(ds) = dispatch_stage {
        let t = ds.trim();
        if !t.is_empty() {
            non_empty.push(t);
        }
    }
    for p in progress_phases {
        let t = p.trim();
        if !t.is_empty() {
            non_empty.push(t);
        }
    }
    for p in active_table_phases {
        let t = p.trim();
        if !t.is_empty() {
            non_empty.push(t);
        }
    }
    if is_research {
        if dispatch_stage.is_some_and(|ds| canonical_research_stage(ds).is_none()) {
            return Err(PhaseConsistencyError::InvalidResearchPhase);
        }
        if non_empty
            .iter()
            .any(|p| canonical_research_stage(p).is_none())
        {
            return Err(PhaseConsistencyError::InvalidResearchPhase);
        }
    }
    let Some(&first) = non_empty.first() else {
        return Ok(None);
    };
    if non_empty
        .iter()
        .skip(1)
        .any(|p| !phase_values_match(first, p, is_research))
    {
        return Err(PhaseConsistencyError::ContradictoryPhase);
    }
    Ok(Some(first))
}

/// Returns true when all non-empty identity fields (`subagent_id`, `dispatch_plan_version`,
/// `dispatch_fingerprint`) and explicit `write_paths`/`read_paths` scopes agree (and are safe)
/// across all `## Active dispatch` rows for the same `work_id`. Empty cells are preserved as
/// partial declarations.
#[cfg(test)]
pub(crate) fn active_table_identities_consistent(rows: &[&ParsedActiveTableRow]) -> bool {
    active_table_identities_consistent_ci(rows, cfg!(any(windows, target_os = "macos")))
}

pub(crate) fn active_table_identities_consistent_ci(
    rows: &[&ParsedActiveTableRow],
    case_ins: bool,
) -> bool {
    let mut seen_agent: Option<&str> = None;
    let mut seen_pv: Option<&str> = None;
    let mut seen_fp: Option<&str> = None;
    let mut seen_writes: Option<&[String]> = None;
    let mut seen_reads: Option<&[String]> = None;
    for row in rows {
        if !row.subagent_id.is_empty() {
            if let Some(prev) = seen_agent {
                if prev != row.subagent_id {
                    return false;
                }
            } else {
                seen_agent = Some(row.subagent_id.as_str());
            }
        }
        if !row.dispatch_plan_version.is_empty() {
            if let Some(prev) = seen_pv {
                if prev != row.dispatch_plan_version {
                    return false;
                }
            } else {
                seen_pv = Some(row.dispatch_plan_version.as_str());
            }
        }
        if !row.dispatch_fingerprint.is_empty() {
            if let Some(prev) = seen_fp {
                if prev != row.dispatch_fingerprint {
                    return false;
                }
            } else {
                seen_fp = Some(row.dispatch_fingerprint.as_str());
            }
        }
        if !row.write_paths.is_empty() {
            if normalized_safe_dispatch_paths(&row.write_paths).is_none() {
                return false;
            }
            if let Some(prev) = seen_writes {
                if !dispatch_paths_equivalent(prev, &row.write_paths, case_ins) {
                    return false;
                }
            } else {
                seen_writes = Some(&row.write_paths);
            }
        }
        if !row.read_paths.is_empty() {
            if normalized_safe_dispatch_paths(&row.read_paths).is_none() {
                return false;
            }
            if let Some(prev) = seen_reads {
                if !dispatch_paths_equivalent(prev, &row.read_paths, case_ins) {
                    return false;
                }
            } else {
                seen_reads = Some(&row.read_paths);
            }
        }
    }
    true
}

fn worker_roots_match_if_present_ci(row_wr: &str, rec_wr: &str, case_ins: bool) -> bool {
    if row_wr.is_empty() {
        return true;
    }
    if !is_safe_abs_worker_root(row_wr) || !is_safe_abs_worker_root(rec_wr) {
        return false;
    }
    paths_equal_fs(
        &exact_worker_root_path(row_wr),
        &exact_worker_root_path(rec_wr),
        case_ins,
    )
}

pub(crate) fn progress_matches_dispatch_ci(
    row: &ParsedProgressRow,
    rec: &DispatchRecord,
    is_research: bool,
    case_ins: bool,
) -> bool {
    let phase_ok = if is_research {
        canonical_research_stage(&rec.stage).is_some()
            && (row.phase.is_empty() || research_stage_matches(&row.phase, &rec.stage))
    } else {
        row.phase.is_empty() || rec.stage.is_empty() || row.phase == rec.stage
    };
    row.id == rec.task_id
        && phase_ok
        && (row.impl_agent.is_empty() || row.impl_agent == rec.agent_id)
        && (row.dispatch_attempt_id.is_empty() || row.dispatch_attempt_id == rec.attempt_id)
        && (row.mode.is_empty() || DispatchMode::parse_ci(&row.mode) == Some(rec.mode))
        && worker_roots_match_if_present_ci(&row.worker_root, &rec.worker_root, case_ins)
        && (row.dispatch_plan_version.is_empty()
            || row.dispatch_plan_version == rec.dispatch_plan_version)
        && (row.dispatch_fingerprint.is_empty()
            || row.dispatch_fingerprint == rec.dispatch_fingerprint)
}

#[cfg(test)]
pub(crate) fn active_table_matches_dispatch(
    row: &ParsedActiveTableRow,
    rec: &DispatchRecord,
    is_research: bool,
) -> bool {
    active_table_matches_dispatch_ci(
        row,
        rec,
        is_research,
        cfg!(any(windows, target_os = "macos")),
    )
}

pub(crate) fn active_table_matches_dispatch_ci(
    row: &ParsedActiveTableRow,
    rec: &DispatchRecord,
    is_research: bool,
    case_ins: bool,
) -> bool {
    let phase_ok = if is_research {
        canonical_research_stage(&rec.stage).is_some()
            && (row.phase.is_empty() || research_stage_matches(&row.phase, &rec.stage))
    } else {
        row.phase.is_empty() || rec.stage.is_empty() || row.phase == rec.stage
    };
    let writes_ok = dispatch_paths_covered_by(&row.write_paths, &rec.write_paths, case_ins);
    let reads_ok = if row.read_paths.is_empty() {
        true
    } else {
        let allowed_reads: Vec<String> = rec
            .read_paths
            .iter()
            .chain(rec.write_paths.iter())
            .cloned()
            .collect();
        dispatch_paths_covered_by(&row.read_paths, &allowed_reads, case_ins)
    };
    row.work_id == rec.task_id
        && (row.subagent_id.is_empty() || row.subagent_id == rec.agent_id)
        && phase_ok
        && (row.dispatch_plan_version.is_empty()
            || row.dispatch_plan_version == rec.dispatch_plan_version)
        && (row.dispatch_fingerprint.is_empty()
            || row.dispatch_fingerprint == rec.dispatch_fingerprint)
        && !(rec.mode.is_read_only() && !row.write_paths.is_empty())
        && writes_ok
        && reads_ok
}

/// Validates that an active writer `DispatchRecord` is internally valid and not contradicted
/// by `progress.md` (`## Tasks` / `## Units`, `## Active dispatch`, or terminal `run_status`).
/// Preserves newly created dispatches (absent `progress.md` or pre-flush `pending` rows without
/// conflicting dispatch identity) and unaffected active workers across selective replan bumps
/// (comparing `rec.dispatch_plan_version` against task/active-table `dispatch_plan_version`,
/// never global header `plan_version`).
pub(crate) fn active_dispatch_matches_progress_ci(
    rec: &DispatchRecord,
    progress: Option<&ParsedProgress>,
    is_research: bool,
    case_ins: bool,
) -> bool {
    if !rec.state.is_active() || rec.mode.is_read_only() {
        return false;
    }
    if is_research && canonical_research_stage(&rec.stage).is_none() {
        return false;
    }
    let Some(p) = progress else {
        return true;
    };
    if !p.malformed_reasons.is_empty() || is_terminal_run_status(&p.run_status) {
        return false;
    }
    let mut row_phases: Vec<&str> = Vec::new();
    for r in p.rows.iter().filter(|r| r.id == rec.task_id) {
        if r.checkpoint_status().allows_active_dispatch() {
            if !progress_matches_dispatch_ci(r, rec, is_research, case_ins)
                || (!r.spec_fingerprint.is_empty()
                    && r.spec_fingerprint != rec.dispatch_fingerprint)
            {
                return false;
            }
            if !r.phase.is_empty() {
                row_phases.push(r.phase.as_str());
            }
        } else {
            return false;
        }
    }
    let matching_at: Vec<&ParsedActiveTableRow> = p
        .active_table_rows
        .iter()
        .filter(|e| e.work_id == rec.task_id)
        .collect();
    if !active_table_identities_consistent_ci(&matching_at, case_ins) {
        return false;
    }
    if !matching_at
        .iter()
        .all(|e| active_table_matches_dispatch_ci(e, rec, is_research, case_ins))
    {
        return false;
    }
    validate_task_phase_declarations(
        Some(rec.stage.as_str()),
        row_phases,
        matching_at.iter().map(|e| e.phase.as_str()),
        is_research,
    )
    .is_ok()
}

#[derive(Debug, Clone)]
pub(crate) struct EffectiveDispatchClaim {
    pub(crate) task_id: String,
    pub(crate) agent_id: String,
    pub(crate) mode: String,
    pub(crate) worker_root: String,
    pub(crate) write_paths: Vec<String>,
    pub(crate) read_paths: Vec<String>,
    pub(crate) from_dispatch_file: bool,
}

impl EffectiveDispatchClaim {
    pub(crate) fn from_dispatch(rec: &DispatchRecord) -> Self {
        let mut read_paths = rec.read_paths.clone();
        if let Some(snapshot) = &rec.read_snapshot {
            for path in snapshot {
                push_unique_str(&mut read_paths, path.clone());
            }
        }
        Self {
            task_id: rec.task_id.clone(),
            agent_id: rec.agent_id.clone(),
            mode: rec.mode.as_str().to_string(),
            worker_root: rec.worker_root.clone(),
            write_paths: rec.write_paths.clone(),
            read_paths,
            from_dispatch_file: true,
        }
    }
}

pub(crate) struct RunReservationState {
    pub(crate) effective_records: Vec<EffectiveDispatchClaim>,
    pub(crate) recovery_err: Option<B3Error>,
    pub(crate) has_active_or_unreconciled_work: bool,
}

pub(crate) fn active_table_has_confirmed_exit_ci<'a>(
    row: &ParsedActiveTableRow,
    dispatches: &'a [DispatchRecord],
    is_research: bool,
    case_ins: bool,
) -> Option<&'a DispatchRecord> {
    dispatches.iter().find(|rec| {
        !rec.state.is_active()
            && row.work_id == rec.task_id
            && row.subagent_id == rec.agent_id
            && row.dispatch_plan_version == rec.dispatch_plan_version
            && row.dispatch_fingerprint == rec.dispatch_fingerprint
            && active_table_matches_dispatch_ci(row, rec, is_research, case_ins)
    })
}

pub(crate) fn row_has_confirmed_exit(
    row: &ParsedProgressRow,
    progress: &ParsedProgress,
    dispatches: &[DispatchRecord],
    is_research: bool,
) -> bool {
    row_has_confirmed_exit_ci(
        row,
        progress,
        dispatches,
        is_research,
        cfg!(any(windows, target_os = "macos")),
    )
}

pub(crate) fn row_has_confirmed_exit_ci(
    row: &ParsedProgressRow,
    progress: &ParsedProgress,
    dispatches: &[DispatchRecord],
    is_research: bool,
    case_ins: bool,
) -> bool {
    dispatches.iter().any(|rec| {
        !rec.state.is_active()
            && row.id == rec.task_id
            && row.impl_agent == rec.agent_id
            && row.dispatch_plan_version == rec.dispatch_plan_version
            && row.dispatch_fingerprint == rec.dispatch_fingerprint
            && progress_matches_dispatch_ci(row, rec, is_research, case_ins)
    }) || (is_research
        && row.impl_agent.is_empty()
        && row.dispatch_plan_version.is_empty()
        && row.dispatch_fingerprint.is_empty()
        && progress.active_table_rows.iter().any(|entry| {
            entry.work_id == row.id
                && !row.phase.is_empty()
                && research_stage_matches(&entry.phase, &row.phase)
                && active_table_has_confirmed_exit_ci(entry, dispatches, is_research, case_ins)
                    .is_some_and(|rec| {
                        (row.mode.is_empty() || DispatchMode::parse_ci(&row.mode) == Some(rec.mode))
                            && worker_roots_match_if_present_ci(
                                &row.worker_root,
                                &rec.worker_root,
                                case_ins,
                            )
                    })
        }))
}

fn read_run_plan_scopes(run_dir: &Path) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    let ev_path = run_dir.join("evidence-index.md");
    let ev_raw =
        matches!(fs::symlink_metadata(&ev_path), Ok(m) if m.is_file() && !is_reparse_or_symlink_meta(&m))
            .then(|| read_nonlink_file_checked(&ev_path, "evidence-index.md", "DISPATCH_FAIL").ok())
            .flatten();
    for name in ["master-plan.md", "research-plan.md"] {
        let p = run_dir.join(name);
        if matches!(fs::symlink_metadata(&p), Ok(m) if m.is_file() && !is_reparse_or_symlink_meta(&m))
        {
            if let Ok(raw) = read_nonlink_file_checked(&p, name, "DISPATCH_FAIL") {
                let parsed = parse_plan_markdown(&raw, ev_raw.as_deref());
                // Reservation overlap checks stay strictly conservative: never drop valid tasks'
                // scopes due to a sibling validation error, and union scopes on duplicate task IDs.
                for t in parsed.tasks {
                    if !t.scope.is_empty() {
                        let entry = map.entry(t.id).or_default();
                        for s in t.scope {
                            push_unique_str(entry, s);
                        }
                    }
                }
            }
        }
    }
    map
}

fn resolve_owner_root_hint(owner_wt_hint: Option<&str>, progress: &ParsedProgress) -> String {
    if let Some(hint) = owner_wt_hint.filter(|h| is_safe_abs_worker_root(h)) {
        return exact_worker_root_path(hint);
    }
    if is_safe_abs_worker_root(&progress.product_root) {
        return exact_worker_root_path(&progress.product_root);
    }
    String::new()
}

pub(crate) fn collect_run_reservation_state(
    run_dir: &Path,
    is_research: bool,
    owner_wt_hint: Option<&str>,
    err_prefix: &str,
) -> Result<RunReservationState, B3Error> {
    let dispatches = load_dispatch_records(run_dir)?;
    collect_run_reservation_state_with_dispatches(
        run_dir,
        is_research,
        &dispatches,
        owner_wt_hint,
        err_prefix,
    )
}

pub(crate) fn collect_run_reservation_state_with_dispatches(
    run_dir: &Path,
    is_research: bool,
    dispatches: &[DispatchRecord],
    owner_wt_hint: Option<&str>,
    err_prefix: &str,
) -> Result<RunReservationState, B3Error> {
    collect_run_reservation_state_with_dispatches_ci(
        run_dir,
        is_research,
        dispatches,
        owner_wt_hint,
        err_prefix,
        cfg!(any(windows, target_os = "macos")),
    )
}

pub(crate) fn collect_run_reservation_state_with_dispatches_ci(
    run_dir: &Path,
    is_research: bool,
    dispatches: &[DispatchRecord],
    owner_wt_hint: Option<&str>,
    err_prefix: &str,
    case_ins: bool,
) -> Result<RunReservationState, B3Error> {
    collect_run_reservation_state_with_parsed(
        run_dir,
        is_research,
        dispatches,
        None,
        None,
        owner_wt_hint,
        err_prefix,
        case_ins,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn collect_run_reservation_state_with_parsed(
    run_dir: &Path,
    is_research: bool,
    dispatches: &[DispatchRecord],
    preloaded_progress: Option<Option<&ParsedProgress>>,
    preloaded_plan: Option<&CanonicalPlan>,
    owner_wt_hint: Option<&str>,
    err_prefix: &str,
    case_ins: bool,
) -> Result<RunReservationState, B3Error> {
    let mut effective_records = Vec::new();
    let mut by_task = HashMap::new();
    let mut recovery_err: Option<B3Error> = None;
    let mut has_active_dispatch = false;

    for rec in dispatches.iter().filter(|rec| rec.state.is_active()) {
        has_active_dispatch = true;
        effective_records.push(EffectiveDispatchClaim::from_dispatch(rec));
        if recovery_err.is_none() {
            if is_research && canonical_research_stage(&rec.stage).is_none() {
                recovery_err = Some(fail(
                    "DISPATCH_RECOVERY_REQUIRED: missing or invalid research stage",
                    2,
                ));
            } else if by_task.insert(rec.task_id.as_str(), rec).is_some() {
                recovery_err = Some(fail(
                    "DISPATCH_RECOVERY_REQUIRED: duplicate active dispatch records",
                    2,
                ));
            }
        }
    }

    let owned_progress;
    let progress: &ParsedProgress = match preloaded_progress {
        Some(Some(p)) => p,
        Some(None) => {
            return Ok(RunReservationState {
                has_active_or_unreconciled_work: has_active_dispatch || recovery_err.is_some(),
                effective_records,
                recovery_err,
            });
        }
        None => {
            let path = run_dir.join("progress.md");
            match fs::symlink_metadata(&path) {
                Ok(_) => {}
                Err(err) if err.kind() == ErrorKind::NotFound => {
                    return Ok(RunReservationState {
                        has_active_or_unreconciled_work: has_active_dispatch
                            || recovery_err.is_some(),
                        effective_records,
                        recovery_err,
                    });
                }
                Err(err) => {
                    return Err(fail(
                        format!("{err_prefix}: cannot inspect progress.md: {err}"),
                        1,
                    ));
                }
            }
            let raw = read_nonlink_file_checked(&path, "progress.md", err_prefix)?;
            owned_progress = parse_progress_markdown(&raw, is_research);
            &owned_progress
        }
    };
    let owner_fallback = resolve_owner_root_hint(owner_wt_hint, progress);
    let mut plan_scopes: Option<HashMap<String, Vec<String>>> = None;

    let has_malformed_row_state = progress.rows.iter().any(|r| {
        let st = r.checkpoint_status();
        matches!(st, TaskCheckpointStatus::Unknown(_))
            || IntegrationState::invalid_for_status(&st, r.integration_state().as_ref()).is_some()
    });
    if !progress.malformed_reasons.is_empty() || has_malformed_row_state {
        if recovery_err.is_none() {
            recovery_err = Some(fail("DISPATCH_RECOVERY_REQUIRED: malformed progress.md", 2));
        }
        if !owner_fallback.is_empty() {
            effective_records.push(EffectiveDispatchClaim {
                task_id: "malformed-progress".to_string(),
                agent_id: "recovery".to_string(),
                mode: "SEQUENTIAL".to_string(),
                worker_root: owner_fallback.clone(),
                write_paths: Vec::new(),
                read_paths: Vec::new(),
                from_dispatch_file: false,
            });
        }
    }

    let unresolved = |task: &str| {
        fail(
            format!("DISPATCH_RECOVERY_REQUIRED: unresolved active ownership for '{task}'"),
            2,
        )
    };
    let mut active_table_by_task: HashMap<&str, Vec<&ParsedActiveTableRow>> = HashMap::new();
    for entry in &progress.active_table_rows {
        if is_valid_task_id(&entry.work_id) {
            active_table_by_task
                .entry(entry.work_id.as_str())
                .or_default()
                .push(entry);
        }
    }
    let mut phase_checked_tasks: HashSet<&str> = HashSet::new();
    for tid in by_task
        .keys()
        .copied()
        .chain(
            progress
                .rows
                .iter()
                .filter(|r| r.checkpoint_status().is_in_progress())
                .map(|r| r.id.as_str()),
        )
        .chain(active_table_by_task.keys().copied())
    {
        if !phase_checked_tasks.insert(tid) {
            continue;
        }
        let has_active_disp = by_task.contains_key(tid);
        let at_rows = active_table_by_task
            .get(tid)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let has_at_rows = !at_rows.is_empty();
        let prog_phases = progress
            .rows
            .iter()
            .filter(|r| {
                let st = r.checkpoint_status();
                r.id == tid
                    && (st.is_in_progress()
                        || (st.allows_active_dispatch() && (has_active_disp || has_at_rows)))
            })
            .map(|r| r.phase.as_str());
        let phase_ok = validate_task_phase_declarations(
            by_task.get(tid).map(|rec| rec.stage.as_str()),
            prog_phases,
            at_rows.iter().map(|e| e.phase.as_str()),
            is_research,
        )
        .is_ok();
        let at_id_ok = active_table_identities_consistent_ci(at_rows, case_ins);
        if !phase_ok || !at_id_ok {
            if recovery_err.is_none() {
                recovery_err = Some(unresolved(tid));
            }
            if !has_active_disp && !owner_fallback.is_empty() {
                let first_at = at_rows.first().copied();
                let mut write_paths = Vec::new();
                let mut read_paths = Vec::new();
                for entry in at_rows {
                    for p in filter_safe_rel_paths(&entry.write_paths) {
                        push_unique_str(&mut write_paths, p);
                    }
                    for p in filter_safe_rel_paths(&entry.read_paths) {
                        push_unique_str(&mut read_paths, p);
                    }
                }
                effective_records.push(EffectiveDispatchClaim {
                    task_id: tid.to_string(),
                    agent_id: first_at
                        .map(|e| e.subagent_id.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("unknown")
                        .to_string(),
                    mode: "SHARED_DISJOINT_WRITES".to_string(),
                    worker_root: owner_fallback.clone(),
                    write_paths,
                    read_paths,
                    from_dispatch_file: false,
                });
            }
        }
    }

    for row in progress.rows.iter().filter(|row| {
        let st = row.checkpoint_status();
        st.is_in_progress()
            || (st.allows_active_dispatch() && by_task.contains_key(row.id.as_str()))
    }) {
        let mut row_unresolved = false;
        let is_in_progress = row.checkpoint_status().is_in_progress();
        if let Some(rec) = by_task.get(row.id.as_str()) {
            if !progress_matches_dispatch_ci(row, rec, is_research, case_ins) {
                row_unresolved = true;
            }
        } else if is_in_progress
            && !row_has_confirmed_exit_ci(row, progress, dispatches, is_research, case_ins)
        {
            row_unresolved = true;
        }
        if is_in_progress
            && is_research
            && !row.phase.is_empty()
            && canonical_research_stage(&row.phase).is_none()
        {
            row_unresolved = true;
        }
        if row_unresolved {
            if recovery_err.is_none() {
                recovery_err = Some(unresolved(&row.id));
            }
            if is_in_progress {
                let wr = if is_safe_abs_worker_root(&row.worker_root) {
                    exact_worker_root_path(&row.worker_root)
                } else {
                    owner_fallback.clone()
                };
                let delegated_worker =
                    !row.impl_agent.is_empty() && !row.impl_agent.eq_ignore_ascii_case("inline");
                let peer_worker_root = !wr.is_empty()
                    && (owner_fallback.is_empty()
                        || !paths_equal_fs(&wr, &owner_fallback, case_ins));
                if !wr.is_empty() && (delegated_worker || peer_worker_root) {
                    let mut write_paths = filter_safe_rel_paths(&row.scope);
                    let scopes_map = plan_scopes.get_or_insert_with(|| match preloaded_plan {
                        Some(plan) => {
                            let mut map: HashMap<String, Vec<String>> = HashMap::new();
                            for t in &plan.tasks {
                                let entry = map.entry(t.id.clone()).or_default();
                                for s in &t.scope {
                                    push_unique_str(entry, s.clone());
                                }
                            }
                            map
                        }
                        None => read_run_plan_scopes(run_dir),
                    });
                    if let Some(p_scopes) = scopes_map.get(&row.id) {
                        for s in filter_safe_rel_paths(p_scopes) {
                            push_unique_str(&mut write_paths, s);
                        }
                    }
                    effective_records.push(EffectiveDispatchClaim {
                        task_id: row.id.clone(),
                        agent_id: if row.impl_agent.is_empty() {
                            "unknown".to_string()
                        } else {
                            row.impl_agent.clone()
                        },
                        mode: if row.mode.is_empty() {
                            "SHARED_DISJOINT_WRITES".to_string()
                        } else {
                            row.mode.to_ascii_uppercase()
                        },
                        worker_root: wr,
                        write_paths,
                        read_paths: filter_safe_rel_paths(&row.read_only_deps),
                        from_dispatch_file: false,
                    });
                }
            }
        }
    }
    for row in &progress.active_table_rows {
        if !is_valid_task_id(&row.work_id) {
            if recovery_err.is_none() {
                recovery_err = Some(fail(
                    "DISPATCH_RECOVERY_REQUIRED: invalid active dispatch task ID",
                    2,
                ));
            }
            if !owner_fallback.is_empty() {
                effective_records.push(EffectiveDispatchClaim {
                    task_id: row.work_id.clone(),
                    agent_id: if row.subagent_id.is_empty() {
                        "unknown".to_string()
                    } else {
                        row.subagent_id.clone()
                    },
                    mode: "SHARED_DISJOINT_WRITES".to_string(),
                    worker_root: owner_fallback.clone(),
                    write_paths: filter_safe_rel_paths(&row.write_paths),
                    read_paths: filter_safe_rel_paths(&row.read_paths),
                    from_dispatch_file: false,
                });
            }
            continue;
        }
        let mut row_unresolved = false;
        if is_research && !row.phase.is_empty() && canonical_research_stage(&row.phase).is_none() {
            row_unresolved = true;
        }
        if let Some(rec) = by_task.get(row.work_id.as_str()) {
            if !active_table_matches_dispatch_ci(row, rec, is_research, case_ins) {
                row_unresolved = true;
            }
        } else if active_table_has_confirmed_exit_ci(row, dispatches, is_research, case_ins)
            .is_none()
        {
            row_unresolved = true;
        }
        if row_unresolved {
            if recovery_err.is_none() {
                recovery_err = Some(unresolved(&row.work_id));
            }
            let claim_wr = by_task
                .get(row.work_id.as_str())
                .map(|rec| rec.worker_root.as_str())
                .filter(|wr| is_safe_abs_worker_root(wr))
                .map(exact_worker_root_path)
                .unwrap_or_else(|| owner_fallback.clone());
            if !claim_wr.is_empty() {
                effective_records.push(EffectiveDispatchClaim {
                    task_id: row.work_id.clone(),
                    agent_id: if row.subagent_id.is_empty() {
                        "unknown".to_string()
                    } else {
                        row.subagent_id.clone()
                    },
                    mode: "SHARED_DISJOINT_WRITES".to_string(),
                    worker_root: claim_wr,
                    write_paths: filter_safe_rel_paths(&row.write_paths),
                    read_paths: filter_safe_rel_paths(&row.read_paths),
                    from_dispatch_file: false,
                });
            }
        }
    }
    Ok(RunReservationState {
        has_active_or_unreconciled_work: has_active_dispatch || recovery_err.is_some(),
        effective_records,
        recovery_err,
    })
}

pub(crate) fn is_run_completed_idle(run_dir: &Path) -> bool {
    is_run_idle_matching(run_dir, is_terminal_run_status)
}

pub(crate) fn is_run_pass_idle(run_dir: &Path) -> bool {
    is_run_idle_matching(run_dir, |st| st == "PASS")
}

/// Resolves the canonical `<state_root>/<ns>` lock directory for a verification artifact target
/// inside a registered run (never acquiring the repository-wide `state_root/.state.lock`).
pub(crate) fn verify_run_lock_dir(
    repo_root: &Path,
    full_path: &Path,
) -> Result<Option<PathBuf>, B3Error> {
    let wt_root = checked_wt_root(repo_root)?;
    let state_root = resolve_repo_state_root_for_wt(&wt_root)?;
    let full_slash = display_clean(full_path);
    let Some((_, sr_rel)) = resolve_safe_repo_write_path(&state_root, &full_slash) else {
        return Ok(None);
    };
    let mut segs = sr_rel.split('/').filter(|s| !s.is_empty());
    let (Some(ns), Some(runs_seg), Some(run_id)) = (segs.next(), segs.next(), segs.next()) else {
        return Ok(None);
    };
    if !is_ship_namespace_icase(ns)
        || !runs_seg.eq_ignore_ascii_case("runs")
        || !valid_run_id(run_id)
    {
        return Ok(None);
    }
    let ns_lower = ns.to_ascii_lowercase();
    if (ns != ns_lower || runs_seg != "runs") && !cfg!(any(windows, target_os = "macos")) {
        return Err(fail(
            "STATE_OWNERSHIP: non-canonical state namespace casing",
            1,
        ));
    }
    let ns_dir = state_root.join(&ns_lower);
    if is_reparse_or_symlink(&state_root) || is_reparse_or_symlink(&ns_dir) {
        return Err(fail("STATE_OWNERSHIP: unsafe worktree state directory", 1));
    }
    match fs::symlink_metadata(&ns_dir) {
        Ok(meta) if meta.is_dir() && !is_reparse_or_symlink_meta(&meta) => Ok(Some(ns_dir)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        _ => Err(fail("STATE_OWNERSHIP: unsafe worktree state directory", 1)),
    }
}

/// Structured result of authorizing verification receipt/log write targets in one run pass.
pub(crate) struct VerifyWriteAuth {
    pub lease: VerifyWriteLease,
    pub run_dir: Option<PathBuf>,
    pub schema_mode: RunSchemaMode,
    pub has_registered_tasks: bool,
    pub same_canonical_run: bool,
    #[allow(clippy::type_complexity)]
    pub live_plan: Option<(
        crate::guard::plan::CanonicalPlan,
        &'static str,
        HashMap<String, String>,
    )>,
}

fn resolve_artifact_run_tuple(
    state_root: &Path,
    full_path: &Path,
) -> Option<(PathBuf, String, String, String)> {
    let full_slash = display_clean(full_path);
    let (_, sr_rel) = resolve_safe_repo_write_path(state_root, &full_slash)?;
    let mut segs = sr_rel.split('/').filter(|s| !s.is_empty());
    let (Some(ns), Some(runs_seg), Some(run_id)) = (segs.next(), segs.next(), segs.next()) else {
        return None;
    };
    if !is_ship_namespace_icase(ns)
        || !runs_seg.eq_ignore_ascii_case("runs")
        || !valid_run_id(run_id)
    {
        return None;
    }
    Some((
        state_root.join(ns).join(runs_seg).join(run_id),
        ns.to_string(),
        runs_seg.to_string(),
        run_id.to_string(),
    ))
}

/// Authorizes a verification receipt and sibling log write target in a single pass when both
/// belong to the same canonical run, preserving identical validation and error precedence when
/// they belong to different runs or are unscoped.
#[allow(clippy::too_many_arguments)]
pub(crate) fn authorize_verify_write_targets_with_attempt(
    repo_root: &Path,
    full_receipt: &Path,
    full_log: &Path,
    task_id: Option<&str>,
    expected_attempt: Option<&DispatchAttemptId>,
    expected: Option<&VerifyWriteLease>,
    repo_case_ins: bool,
) -> Result<VerifyWriteAuth, B3Error> {
    let wt_root = checked_wt_root(repo_root)?;
    let state_root = resolve_repo_state_root_for_wt(&wt_root)?;
    let lease_case_ins = cfg!(any(windows, target_os = "macos")) || repo_case_ins;
    let rec_tup = resolve_artifact_run_tuple(&state_root, full_receipt);
    let log_tup = resolve_artifact_run_tuple(&state_root, full_log);
    let state_case_ins = cfg!(any(windows, target_os = "macos"));
    let (can_coalesce, paths_match) = match (&rec_tup, &log_tup) {
        (Some((rr, r_ns, r_runs, r_rid)), Some((lr, l_ns, l_runs, l_rid))) => {
            let exact = r_ns == l_ns && r_runs == l_runs && r_rid == l_rid;
            let same = exact
                || (state_case_ins
                    && rr
                        .to_string_lossy()
                        .eq_ignore_ascii_case(&lr.to_string_lossy()));
            (exact, same)
        }
        (None, None) => (true, true),
        _ => (false, false),
    };
    let auth = if can_coalesce {
        check_run_write_target_inner(
            &wt_root,
            full_receipt,
            Some(full_log),
            RunWriteAccess::VerifyArtifact {
                task_id,
                expected_attempt,
            },
            Some(repo_case_ins),
        )?
    } else {
        let mut r_auth = check_run_write_target_inner(
            &wt_root,
            full_receipt,
            None,
            RunWriteAccess::VerifyArtifact {
                task_id,
                expected_attempt,
            },
            Some(repo_case_ins),
        )?;
        let _l_auth = check_run_write_target_inner(
            &wt_root,
            full_log,
            None,
            RunWriteAccess::VerifyArtifact {
                task_id,
                expected_attempt,
            },
            Some(repo_case_ins),
        )?;
        r_auth.same_canonical_run = paths_match;
        r_auth
    };
    if let Some(bound) = expected {
        if !auth.lease.matches(bound, lease_case_ins) {
            return Err(fail(
                "STATE_OWNERSHIP: verification dispatch identity changed or was revoked",
                1,
            ));
        }
    }
    Ok(auth)
}

/// Authorizes a verification receipt/log write target and binds/revalidates its dispatch identity.
#[cfg(test)]
pub(crate) fn authorize_verify_write_target_with_attempt(
    repo_root: &Path,
    full_path: &Path,
    task_id: Option<&str>,
    expected_attempt: Option<&DispatchAttemptId>,
    expected: Option<&VerifyWriteLease>,
) -> Result<VerifyWriteLease, B3Error> {
    let wt_root = checked_wt_root(repo_root)?;
    let repo_case_ins = test_repo_case_insensitive(&wt_root);
    let lease_case_ins = cfg!(any(windows, target_os = "macos")) || repo_case_ins;
    let auth = check_run_write_target_inner(
        &wt_root,
        full_path,
        None,
        RunWriteAccess::VerifyArtifact {
            task_id,
            expected_attempt,
        },
        Some(repo_case_ins),
    )?;
    if let Some(bound) = expected {
        if !auth.lease.matches(bound, lease_case_ins) {
            return Err(fail(
                "STATE_OWNERSHIP: verification dispatch identity changed or was revoked",
                1,
            ));
        }
    }
    Ok(auth.lease)
}

/// Holds the lifecycle exclusion locks until a registered owner-only publication completes.
/// Acquire before local artifact or coordination locks, never after them.
pub(crate) fn acquire_owner_publication_locks(
    repo_root: &Path,
    full_path: &Path,
    prefix: &str,
) -> Result<Option<(super::runs::StateLockGuard, super::runs::StateLockGuard)>, B3Error> {
    verify_run_lock_dir(repo_root, full_path)?
        .map(|ns_dir| super::runs::acquire_repo_and_ns_locks(&ns_dir, prefix))
        .transpose()
}

/// A managed run (including historical release records) requires a current owner
/// or a proven active worker lease, never the absence of a pointer alone.
pub(crate) fn is_lifecycle_managed(run_dir: &Path) -> Result<bool, B3Error> {
    match fs::symlink_metadata(run_dir.join(".worktree-lifecycle")) {
        Ok(m) if m.is_dir() && !is_reparse_or_symlink_meta(&m) => Ok(true),
        Ok(_) => Err(fail(
            "STATE_OWNERSHIP: unsafe lifecycle record directory",
            1,
        )),
        Err(e) if e.kind() == ErrorKind::NotFound => match fs::symlink_metadata(run_dir.join(".worktree-allocation")) {
            Err(e) if e.kind()==ErrorKind::NotFound => Ok(false),
            _ => Err(fail("STATE_OWNERSHIP: allocation exists or is unreadable without managed lifecycle record",1)),
        },
        Err(e) => Err(fail(
            format!("STATE_OWNERSHIP: cannot inspect lifecycle: {e}"),
            1,
        )),
    }
}

/// Branch-aware owner mutation validation. Legacy checkpoints without a
/// branch retain their prior contract; managed runs require a saved identity
/// once progress exists. Worker leases may intentionally target other branches.
pub(crate) fn validate_saved_owner_branch(
    wt_root: &Path,
    run_dir: &Path,
    is_research: bool,
    strict: bool,
) -> Result<(), B3Error> {
    let progress = run_dir.join("progress.md");
    match fs::symlink_metadata(&progress) {
        Err(e) if e.kind() == ErrorKind::NotFound && !strict => return Ok(()),
        Err(e) => {
            return Err(fail(
                format!("STATE_OWNERSHIP: cannot inspect progress: {e}"),
                1,
            ))
        }
        Ok(_) => {}
    }
    let raw = read_nonlink_file_checked(&progress, "progress.md", "STATE_OWNERSHIP")?;
    let saved = parse_progress_markdown(&raw, is_research);
    if saved.branch.is_empty() && !strict {
        return Ok(());
    }
    if saved.branch.is_empty() || (strict && !saved.malformed_reasons.is_empty()) {
        return Err(fail(
            "STATE_OWNERSHIP: missing or malformed saved branch",
            1,
        ));
    }
    let out = crate::git::run_git(
        wt_root,
        &["symbolic-ref", "--short", "-q", "HEAD"],
        &[] as &[(&str, &str)],
        None,
    )?;
    let branch = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.exit_code != 0 || branch != saved.branch {
        return Err(fail(
            format!(
                "STATE_OWNERSHIP: branch_mismatch(expected={},actual={})",
                saved.branch,
                if branch.is_empty() {
                    "DETACHED_HEAD"
                } else {
                    &branch
                }
            ),
            2,
        ));
    }
    if strict {
        super::runs::validate_managed_allocation_progress(run_dir, &saved)?;
        let live = super::worktree::resolve_safe_worktree_identity(
            &wt_root.to_string_lossy(),
            "missing_worktree",
            "not_a_git_repo",
            true,
        )?;
        let ci = test_repo_case_insensitive(wt_root);
        let id_matches = run_dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|id| run_id_eq(id, &saved.run_id));
        if !id_matches
            || !crate::git::is_hex40(&saved.run_base_sha)
            || !is_safe_abs_worker_root(&saved.repo_common_dir)
            || !paths_equal_fs(
                &canonical_norm_path(&saved.repo_common_dir),
                &canonical_norm_path(&live.common_dir),
                ci,
            )
            || crate::git::test_git_dir_mid_operation(&live.git_dir_path).is_some()
        {
            return Err(fail(
                "STATE_OWNERSHIP: managed run identity or Git operation changed",
                2,
            ));
        }
        let a = crate::git::run_git(
            wt_root,
            &[
                "merge-base",
                "--is-ancestor",
                &saved.run_base_sha,
                &live.head,
            ],
            &[] as &[(&str, &str)],
            None,
        )?;
        if a.exit_code != 0 {
            return Err(fail(
                "STATE_OWNERSHIP: managed run base is not an ancestor of live HEAD",
                2,
            ));
        }
    }
    Ok(())
}

/// Ensures native writes target an existing run directory and obey ownership policy.
pub(crate) fn check_run_write_target(
    repo_root: &Path,
    full_path: &Path,
    access: RunWriteAccess<'_>,
) -> Result<(), B3Error> {
    if matches!(access, RunWriteAccess::OwnerOnly) {
        ensure_parent_mutation_allowed("STATE_OWNERSHIP")?;
    }
    let wt_root = checked_wt_root(repo_root)?;
    check_run_write_target_inner(&wt_root, full_path, None, access, None).map(|_| ())
}

fn check_run_write_target_inner(
    wt_root: &Path,
    full_path: &Path,
    extra_full_path: Option<&Path>,
    access: RunWriteAccess<'_>,
    case_ins_hint: Option<bool>,
) -> Result<VerifyWriteAuth, B3Error> {
    let mut cached_case_ins = case_ins_hint;
    let mut get_case_ins =
        || -> bool { *cached_case_ins.get_or_insert_with(|| test_repo_case_insensitive(wt_root)) };
    let unscoped = || VerifyWriteAuth {
        lease: VerifyWriteLease::Unscoped,
        run_dir: None,
        schema_mode: RunSchemaMode::LegacyV1,
        has_registered_tasks: false,
        same_canonical_run: true,
        live_plan: None,
    };
    let state_root = resolve_repo_state_root_for_wt(wt_root)?;
    let full_slash = display_clean(full_path);
    let Some((_, sr_rel)) = resolve_safe_repo_write_path(&state_root, &full_slash) else {
        return Ok(unscoped());
    };
    let mut segs = sr_rel.split('/').filter(|s| !s.is_empty());
    let (Some(ns), Some(runs_seg), Some(run_id)) = (segs.next(), segs.next(), segs.next()) else {
        return Ok(unscoped());
    };
    if !is_ship_namespace_icase(ns)
        || !runs_seg.eq_ignore_ascii_case("runs")
        || !valid_run_id(run_id)
    {
        return Ok(unscoped());
    }
    let run_dir = state_root.join(ns).join(runs_seg).join(run_id);
    match fs::symlink_metadata(&run_dir) {
        Ok(meta) if meta.is_dir() && !is_reparse_or_symlink_meta(&meta) => {}
        _ => {
            return Err(fail(
                format!("STATE_RUN_MISSING: run directory does not exist for '{run_id}'"),
                1,
            ));
        }
    }
    let ns_lower = ns.to_ascii_lowercase();
    if (ns != ns_lower || runs_seg != "runs") && !cfg!(any(windows, target_os = "macos")) {
        return Err(fail(
            "STATE_OWNERSHIP: non-canonical state namespace casing",
            1,
        ));
    }
    let own_key = worktree_key_for_wt(wt_root);
    let ns_dir = state_root.join(&ns_lower);
    let current_dir = ns_dir.join("current");
    let cur_file = current_dir.join(&own_key);
    if is_reparse_or_symlink(&state_root)
        || is_reparse_or_symlink(&ns_dir)
        || is_reparse_or_symlink(&current_dir)
    {
        return Err(fail("STATE_OWNERSHIP: unsafe worktree state directory", 1));
    }
    let own_cur_id = match fs::symlink_metadata(&cur_file) {
        Ok(meta) => {
            if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
                return Err(fail("STATE_OWNERSHIP: unsafe worktree current pointer", 1));
            }
            let Some(own_id) =
                read_current_run_id_for_wt(&cur_file, wt_root).filter(|id| valid_run_id(id))
            else {
                return Err(fail(
                    "STATE_OWNERSHIP: corrupt or unreadable worktree current pointer",
                    1,
                ));
            };
            Some(own_id)
        }
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => {
            return Err(fail(
                format!("STATE_OWNERSHIP: cannot inspect worktree current pointer: {e}"),
                1,
            ));
        }
    };
    let scan = scan_current_pointers(&current_dir, &own_key, wt_root, "STATE_OWNERSHIP")?;
    let peer_owns_target = scan.live_peer_ids.contains(&run_id_key(run_id));
    let worker_ctx = is_worker_mutation_env();
    let managed = is_lifecycle_managed(&run_dir)?;
    let owns_target = own_cur_id.as_ref().is_some_and(|id| run_id_eq(id, run_id));
    if let Some(own_id) = own_cur_id.as_ref() {
        if managed || is_lifecycle_managed(&ns_dir.join("runs").join(own_id))? {
            let ptr = read_current_pointer_fields(&cur_file)
                .filter(|p| {
                    run_id_eq(&p.run_id, own_id)
                        && p.worktree_root
                            .as_ref()
                            .is_some_and(|r| pointer_wt_matches(r, wt_root))
                })
                .ok_or_else(|| fail("STATE_OWNERSHIP: malformed managed current pointer", 1))?;
            if ptr.generation.is_none() {
                return Err(fail(
                    "STATE_OWNERSHIP: managed current generation missing",
                    1,
                ));
            }
            super::runs::validate_managed_owner_epoch(
                &ns_dir.join("runs").join(own_id),
                own_id,
                &ptr.token,
            )?;
        }
    }
    if managed && peer_owns_target {
        let owner_root = scan
            .live_owners
            .get(&run_id_key(run_id))
            .ok_or_else(|| fail("STATE_OWNERSHIP: managed peer owner missing", 1))?;
        let peer_ptr = current_dir.join(worktree_key_for_wt(Path::new(owner_root)));
        let peer = read_current_pointer_fields(&peer_ptr)
            .filter(|p| {
                run_id_eq(&p.run_id, run_id)
                    && p.worktree_root
                        .as_ref()
                        .is_some_and(|r| pointer_wt_matches(r, Path::new(owner_root)))
            })
            .ok_or_else(|| fail("STATE_OWNERSHIP: malformed managed peer pointer", 1))?;
        if peer.generation.is_none() {
            return Err(fail("STATE_OWNERSHIP: managed peer generation missing", 1));
        }
        super::runs::validate_managed_owner_epoch(&run_dir, run_id, &peer.token)?;
    }
    if managed && !owns_target && !peer_owns_target {
        return Err(fail(
            format!("STATE_OWNERSHIP: managed run '{run_id}' requires explicit current ownership"),
            1,
        ));
    }
    if !peer_owns_target && !worker_ctx && owns_target {
        validate_saved_owner_branch(wt_root, &run_dir, ns_lower == "research-ship", managed)?;
    }
    if let Some(ref own_id) = own_cur_id {
        if !run_id_eq(own_id, run_id) {
            let reusable_idle_worker = matches!(access, RunWriteAccess::VerifyArtifact { .. })
                && peer_owns_target
                && is_run_completed_idle(&ns_dir.join("runs").join(own_id));
            if !reusable_idle_worker {
                return Err(fail(
                    format!(
                        "STATE_OWNERSHIP: target run '{run_id}' does not match worktree active run '{own_id}'"
                    ),
                    1,
                ));
            }
        }
    }
    // A current managed run in the other namespace owns this checkout even
    // when this target is a pointerless legacy run. Genuine worker writes
    // still use the independently validated peer dispatch lease below.
    if !peer_owns_target && !worker_ctx {
        let other = if ns_lower == "ship" {
            "research-ship"
        } else {
            "ship"
        };
        let other_dir = state_root.join(other);
        let other_current = other_dir.join("current");
        if is_reparse_or_symlink(&other_dir) || is_reparse_or_symlink(&other_current) {
            return Err(fail("STATE_OWNERSHIP: unsafe other namespace directory", 1));
        }
        let other_ptr = other_current.join(&own_key);
        match fs::symlink_metadata(&other_ptr) {
            Ok(_) => {
                let p = read_current_pointer_fields(&other_ptr)
                    .filter(|p| {
                        p.worktree_root
                            .as_ref()
                            .map_or(true, |root| pointer_wt_matches(root, wt_root))
                    })
                    .ok_or_else(|| fail("STATE_OWNERSHIP: unsafe other namespace pointer", 1))?;
                if is_lifecycle_managed(&other_dir.join("runs").join(&p.run_id))? {
                    return Err(fail(
                        "STATE_OWNERSHIP: worktree has managed owner in other namespace",
                        2,
                    ));
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                return Err(fail(
                    format!("STATE_OWNERSHIP: other namespace pointer: {e}"),
                    1,
                ))
            }
        }
    }
    if peer_owns_target || worker_ctx {
        let other_ns = if ns_lower == "ship" {
            "research-ship"
        } else {
            "ship"
        };
        let other_ns_dir = state_root.join(other_ns);
        let other_cur_dir = other_ns_dir.join("current");
        if is_reparse_or_symlink(&other_ns_dir) || is_reparse_or_symlink(&other_cur_dir) {
            return Err(fail("STATE_OWNERSHIP: unsafe worktree state directory", 1));
        }
        let other_cur_file = other_cur_dir.join(&own_key);
        match fs::symlink_metadata(&other_cur_file) {
            Ok(meta) => {
                if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
                    return Err(fail("STATE_OWNERSHIP: unsafe worktree current pointer", 1));
                }
                let Some(other_own_id) = read_current_run_id_for_wt(&other_cur_file, wt_root)
                    .filter(|id| valid_run_id(id))
                else {
                    return Err(fail(
                        "STATE_OWNERSHIP: corrupt or unreadable worktree current pointer",
                        1,
                    ));
                };
                let other_run = other_ns_dir.join("runs").join(&other_own_id);
                if is_lifecycle_managed(&other_run)?
                    && !read_current_pointer_fields(&other_cur_file).is_some_and(|p| {
                        p.generation.is_some()
                            && run_id_eq(&p.run_id, &other_own_id)
                            && p.worktree_root
                                .as_ref()
                                .is_some_and(|r| pointer_wt_matches(r, wt_root))
                    })
                {
                    return Err(fail(
                        "STATE_OWNERSHIP: malformed other namespace managed owner",
                        1,
                    ));
                }
                if !is_run_completed_idle(&other_run) {
                    return Err(fail(
                        format!(
                            "STATE_OWNERSHIP: worktree actively owns live run '{other_own_id}' ({other_ns})"
                        ),
                        1,
                    ));
                }
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                return Err(fail(
                    format!("STATE_OWNERSHIP: cannot inspect worktree current pointer: {e}"),
                    1,
                ));
            }
        }
    }
    match access {
        RunWriteAccess::OwnerOnly => {
            if peer_owns_target {
                return Err(fail(
                    format!("STATE_OWNERSHIP: target run '{run_id}' is active in another worktree"),
                    1,
                ));
            }
            if own_cur_id.is_none() && scan.stale.iter().any(|s| run_id_eq(&s.run_id, run_id)) {
                return Err(fail(
                    format!("STATE_OWNERSHIP: target run '{run_id}' belongs to a missing worktree; adopt it with --set-current first"),
                    1,
                ));
            }
            Ok(VerifyWriteAuth {
                lease: VerifyWriteLease::Parent {
                    run_dir: run_dir.clone(),
                    bound_attempt: None,
                },
                run_dir: Some(run_dir),
                schema_mode: RunSchemaMode::LegacyV1,
                has_registered_tasks: false,
                same_canonical_run: true,
                live_plan: None,
            })
        }
        RunWriteAccess::VerifyArtifact {
            task_id,
            expected_attempt,
        } => {
            let schema_mode = read_run_schema_mode(&run_dir)?;
            let mut leaves: Vec<&str> = vec![full_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()];
            if let Some(extra) = extra_full_path {
                leaves.push(
                    extra
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or_default(),
                );
            }
            if peer_owns_target || worker_ctx {
                let case_ins = get_case_ins();
                let worker_state = assigned_in_progress_identities_for_worktree_with_schema(
                    &run_dir,
                    wt_root,
                    peer_owns_target,
                    worker_ctx,
                    schema_mode,
                    case_ins,
                );
                let had_canonical_plan = worker_state.had_canonical_plan;
                let assigned = worker_state.assigned;
                if assigned.is_empty() {
                    return Err(fail(
                        format!(
                            "STATE_OWNERSHIP: worktree has no in_progress task assigned in run '{run_id}'"
                        ),
                        1,
                    ));
                }
                let known_ids = read_run_task_ids_with_preloaded(
                    &run_dir,
                    Some(&worker_state.dispatches),
                    worker_state.parsed_prog.as_ref(),
                    worker_state
                        .live_plan
                        .as_ref()
                        .map(|(p, name, _)| (*name, p)),
                    Some(schema_mode),
                )?;
                let mut bound_identity_opt: Option<BoundDispatchIdentity> = None;
                for leaf in &leaves {
                    let cur_identity = match task_id {
                        Some(tid) => {
                            let Some((_, identity)) = assigned.iter().find(|(a, _)| a == tid)
                            else {
                                return Err(fail(
                                    format!(
                                        "STATE_OWNERSHIP: task '{tid}' is not assigned in_progress to this worktree in run '{run_id}'"
                                    ),
                                    1,
                                ));
                            };
                            if !artifact_leaf_owner_match(leaf, tid, &known_ids, case_ins) {
                                return Err(fail(
                                    format!(
                                        "STATE_OWNERSHIP: verification artifact '{leaf}' is outside assigned task(s) in run '{run_id}'"
                                    ),
                                    1,
                                ));
                            }
                            identity.clone()
                        }
                        None => {
                            let matching: Vec<&(String, BoundDispatchIdentity)> = assigned
                                .iter()
                                .filter(|(tid, _)| {
                                    artifact_leaf_owner_match(leaf, tid, &known_ids, case_ins)
                                })
                                .collect();
                            if matching.is_empty() {
                                return Err(fail(
                                    format!(
                                        "STATE_OWNERSHIP: verification artifact '{leaf}' is outside assigned task(s) in run '{run_id}'"
                                    ),
                                    1,
                                ));
                            }
                            if matching.len() > 1 {
                                return Err(fail(
                                    format!(
                                        "STATE_OWNERSHIP: verification artifact '{leaf}' matches multiple assigned tasks in run '{run_id}'"
                                    ),
                                    1,
                                ));
                            }
                            matching[0].1.clone()
                        }
                    };
                    if let Some(ref prev) = bound_identity_opt {
                        let lease_ci = cfg!(any(windows, target_os = "macos")) || case_ins;
                        let prev_l = VerifyWriteLease::Worker {
                            run_dir: run_dir.clone(),
                            identity: Box::new(prev.clone()),
                            had_canonical_plan,
                        };
                        let cur_l = VerifyWriteLease::Worker {
                            run_dir: run_dir.clone(),
                            identity: Box::new(cur_identity.clone()),
                            had_canonical_plan,
                        };
                        if !cur_l.matches(&prev_l, lease_ci) {
                            return Err(fail(
                                "STATE_OWNERSHIP: verification dispatch identity changed or was revoked",
                                1,
                            ));
                        }
                    } else {
                        bound_identity_opt = Some(cur_identity);
                    }
                }
                let bound_identity = bound_identity_opt.unwrap();
                if let Some(exp) = expected_attempt {
                    let matches_exp = match &bound_identity {
                        BoundDispatchIdentity::Dispatch(rec) => {
                            rec.task_id == exp.task_id && rec.attempt_seq == Some(exp.seq)
                        }
                        BoundDispatchIdentity::LegacyProgress(_) => false,
                    };
                    if !matches_exp {
                        return Err(fail(
                            format!(
                                "STATE_OWNERSHIP: expected dispatch attempt {} is not active or was superseded in run '{run_id}'",
                                exp.as_string()
                            ),
                            1,
                        ));
                    }
                } else if schema_mode == RunSchemaMode::AttemptAwareV2 {
                    // SEC-02: On a reused worker worktree in AttemptAwareV2 (multiple attempts for
                    // this task sharing the same worker_root), omitting `--attempt-id` /
                    // `B3_DISPATCH_ATTEMPT_ID` is ambiguous because a stale worker process from an
                    // earlier attempt on that checkout could otherwise bind to the newer attempt.
                    if let BoundDispatchIdentity::Dispatch(ref rec) = bound_identity {
                        let cur_wt = exact_worker_root_path(&wt_root.to_string_lossy());
                        let same_wt_attempts = worker_state
                            .dispatches
                            .iter()
                            .filter(|d| {
                                if d.task_id != rec.task_id {
                                    return false;
                                }
                                let d_wt = exact_worker_root_path(&d.worker_root);
                                if case_ins {
                                    d_wt.eq_ignore_ascii_case(&cur_wt)
                                } else {
                                    d_wt == cur_wt
                                }
                            })
                            .count();
                        if same_wt_attempts > 1 {
                            return Err(fail(
                                format!(
                                    "STATE_OWNERSHIP: multiple dispatch attempts exist for task '{}' on reused worktree in run '{run_id}'; --attempt-id or B3_DISPATCH_ATTEMPT_ID is required",
                                    rec.task_id
                                ),
                                1,
                            ));
                        }
                    }
                }
                Ok(VerifyWriteAuth {
                    lease: VerifyWriteLease::Worker {
                        run_dir: run_dir.clone(),
                        identity: Box::new(bound_identity),
                        had_canonical_plan,
                    },
                    run_dir: Some(run_dir),
                    schema_mode,
                    has_registered_tasks: !known_ids.is_empty(),
                    same_canonical_run: true,
                    live_plan: worker_state.live_plan,
                })
            } else {
                if own_cur_id.is_none() && scan.stale.iter().any(|s| run_id_eq(&s.run_id, run_id)) {
                    return Err(fail(
                        format!("STATE_OWNERSHIP: target run '{run_id}' belongs to a missing worktree; adopt it with --set-current first"),
                        1,
                    ));
                }
                let dispatches_loaded = if expected_attempt.is_some()
                    || (schema_mode == RunSchemaMode::AttemptAwareV2 && task_id.is_some())
                {
                    Some(load_dispatch_records_with_schema(&run_dir, schema_mode)?)
                } else {
                    None
                };
                let known_ids = read_run_task_ids_with_preloaded(
                    &run_dir,
                    dispatches_loaded.as_deref(),
                    None,
                    None,
                    Some(schema_mode),
                )?;
                if !known_ids.is_empty() {
                    let case_ins = get_case_ins();
                    for leaf in &leaves {
                        let leaf_owned_by_registered = known_ids
                            .iter()
                            .any(|kid| artifact_leaf_matches_task_id_mode(leaf, kid, case_ins));
                        if leaf_owned_by_registered {
                            match task_id {
                                Some(tid) => {
                                    if !artifact_leaf_owner_match(leaf, tid, &known_ids, case_ins) {
                                        return Err(fail(
                                            format!(
                                                "STATE_OWNERSHIP: verification artifact '{leaf}' belongs to another task (requested '{tid}') in run '{run_id}'"
                                            ),
                                            1,
                                        ));
                                    }
                                }
                                None => {
                                    return Err(fail(
                                        format!(
                                            "STATE_OWNERSHIP: verification artifact '{leaf}' belongs to a registered task in run '{run_id}'; --task-id is required"
                                        ),
                                        1,
                                    ));
                                }
                            }
                        }
                    }
                }
                let mut bound_attempt: Option<Box<BoundDispatchRecord>> = None;
                if let Some(exp) = expected_attempt {
                    if let Some(tid) = task_id {
                        if exp.task_id != tid {
                            return Err(fail(
                                format!(
                                    "STATE_OWNERSHIP: --attempt-id '{}' does not match --task-id '{tid}'",
                                    exp.as_string()
                                ),
                                1,
                            ));
                        }
                    }
                    let dispatches = dispatches_loaded.as_deref().unwrap_or(&[]);
                    let task_disps: Vec<&DispatchRecord> = dispatches
                        .iter()
                        .filter(|r| r.task_id == exp.task_id)
                        .collect();
                    let latest_seq = task_disps
                        .iter()
                        .filter(|r| is_usable_dispatch(r))
                        .filter_map(|r| r.attempt_seq)
                        .max();
                    let matching_exp: Vec<&DispatchRecord> = task_disps
                        .iter()
                        .copied()
                        .filter(|r| r.attempt_seq == Some(exp.seq))
                        .collect();
                    if matching_exp.len() > 1 {
                        return Err(fail(
                            format!(
                                "STATE_OWNERSHIP: duplicate dispatch records for attempt {} in run '{run_id}'",
                                exp.as_string()
                            ),
                            1,
                        ));
                    }
                    let Some(&rec) = matching_exp.first() else {
                        return Err(fail(
                            format!(
                                "STATE_OWNERSHIP: dispatch attempt {} does not exist in run '{run_id}'",
                                exp.as_string()
                            ),
                            1,
                        ));
                    };
                    if matches!(
                        rec.state.with_superseded(Some(exp.seq), latest_seq),
                        DispatchState::Superseded
                    ) {
                        return Err(fail(
                            format!(
                                "STATE_OWNERSHIP: dispatch attempt {} was superseded by newer attempt #{} in run '{run_id}'",
                                exp.as_string(),
                                latest_seq.unwrap()
                            ),
                            1,
                        ));
                    }
                    let usable = is_usable_dispatch(rec);
                    if !usable {
                        return Err(fail(
                            format!(
                                "STATE_OWNERSHIP: dispatch attempt {} exited with non-completed outcome '{}' in run '{run_id}'",
                                exp.as_string(),
                                rec.state.wire_exit_outcome()
                            ),
                            1,
                        ));
                    }
                    bound_attempt = Some(Box::new(BoundDispatchRecord::from_record(rec)));
                } else if schema_mode == RunSchemaMode::AttemptAwareV2 {
                    if let Some(tid) = task_id {
                        let dispatches = dispatches_loaded.as_deref().unwrap_or(&[]);
                        let task_disps: Vec<&DispatchRecord> =
                            dispatches.iter().filter(|r| r.task_id == tid).collect();
                        let active_disps: Vec<&DispatchRecord> = task_disps
                            .iter()
                            .copied()
                            .filter(|r| r.state.is_active())
                            .collect();
                        if active_disps.len() > 1 {
                            return Err(fail(
                                format!(
                                    "STATE_OWNERSHIP: multiple active dispatches for task '{tid}' in run '{run_id}'"
                                ),
                                1,
                            ));
                        }
                        if let Some(&active) = active_disps.first() {
                            bound_attempt =
                                Some(Box::new(BoundDispatchRecord::from_record(active)));
                        } else {
                            match select_latest_completed_dispatch(&task_disps) {
                                Ok(Some(latest)) => {
                                    bound_attempt =
                                        Some(Box::new(BoundDispatchRecord::from_record(latest)));
                                }
                                Ok(None) => {}
                                Err(code) => {
                                    return Err(fail(
                                        format!(
                                            "STATE_OWNERSHIP: {code} for task '{tid}' in run '{run_id}'"
                                        ),
                                        1,
                                    ));
                                }
                            }
                        }
                    }
                }
                Ok(VerifyWriteAuth {
                    lease: VerifyWriteLease::Parent {
                        run_dir: run_dir.clone(),
                        bound_attempt,
                    },
                    run_dir: Some(run_dir),
                    schema_mode,
                    has_registered_tasks: !known_ids.is_empty(),
                    same_canonical_run: true,
                    live_plan: None,
                })
            }
        }
    }
}

pub(crate) fn worktree_key_for_wt(wt_root: &Path) -> String {
    let norm = canonical_key_string(wt_root);
    sha256_bytes_hex(norm.as_bytes())[..12].to_string()
}

pub(crate) fn worktree_key(repo_root: &Path) -> String {
    worktree_key_for_wt(&canonical_repo_root(repo_root))
}

/// Pure-FS lookup returning the active run ID owned by `repo_root` inside `state_root`.
pub fn active_worktree_run_id_pure_fs(
    state_root: &Path,
    repo_root: &Path,
    namespace: &str,
) -> Option<String> {
    let ns_dir = state_root.join(namespace);
    let current_dir = ns_dir.join("current");
    let cur_file = current_dir.join(worktree_key(repo_root));
    if is_reparse_or_symlink(state_root)
        || is_reparse_or_symlink(&ns_dir)
        || is_reparse_or_symlink(&current_dir)
        || is_reparse_or_symlink(&cur_file)
    {
        return None;
    }
    let id = read_current_run_id_for_wt(&cur_file, &canonical_repo_root(repo_root))?;
    valid_run_id(&id).then_some(id)
}

pub(crate) fn sanitized_slug(raw_slug: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = true;
    for ch in raw_slug.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() {
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    let truncated = if trimmed.len() > 40 {
        &trimmed[..40]
    } else {
        trimmed
    };
    truncated.trim_matches('-').to_string()
}

pub(crate) fn valid_run_id(id: &str) -> bool {
    if id.is_empty() || id.contains("..") || id.contains('/') || id.contains('\\') {
        return false;
    }
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphanumeric() {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

pub(crate) fn run_id_key(id: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) {
        id.to_ascii_lowercase()
    } else {
        id.to_string()
    }
}

pub(crate) fn run_id_eq(a: &str, b: &str) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        a.eq_ignore_ascii_case(b)
    } else {
        a == b
    }
}

/// One strict parser for all current pointer consumers. The two historical
/// forms (run-id only, run-id + exact root) remain readable; generated pointers
/// carry one generation field and must also carry their root.
pub(crate) struct CurrentPointerFields {
    pub(crate) run_id: String,
    pub(crate) worktree_root: Option<String>,
    pub(crate) generation: Option<String>,
    pub(crate) token: String,
}

pub(crate) fn read_current_pointer_fields(cur_file: &Path) -> Option<CurrentPointerFields> {
    let meta = fs::symlink_metadata(cur_file).ok()?;
    if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
        return None;
    }
    let raw = read_small_nonlink_file(cur_file)?;
    let mut lines = raw.lines();
    let run_id = lines.next()?.to_string();
    if !valid_run_id(&run_id) {
        return None;
    }
    let mut root = None;
    let mut generation = None;
    for line in lines {
        if let Some(value) = line.strip_prefix("worktree_root=") {
            if root.is_some() || !is_safe_abs_worker_root(value) {
                return None;
            }
            root = Some(value.to_string());
        } else if let Some(value) = line.strip_prefix("generation=") {
            if generation.is_some() || !is_hex64_lower(value) {
                return None;
            }
            generation = Some(value.to_string());
        } else if !line.is_empty() {
            return None;
        }
    }
    if generation.is_some() && root.is_none() {
        return None;
    }
    Some(CurrentPointerFields {
        run_id,
        worktree_root: root,
        generation,
        token: sha256_bytes_hex(raw.as_bytes()),
    })
}

pub(crate) fn read_current_pointer(cur_file: &Path) -> Option<(String, Option<String>)> {
    let meta = fs::symlink_metadata(cur_file).ok()?;
    if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
        return None;
    }
    let raw = read_small_nonlink_file(cur_file)?;
    let mut lines = raw.lines();
    let run_id = lines.next()?.trim().to_string();
    if run_id.is_empty() {
        return None;
    }
    let wt_root = lines
        .find_map(|line| line.strip_prefix("worktree_root="))
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string);
    Some((run_id, wt_root))
}
pub(crate) fn read_current_run_id_file(cur_file: &Path) -> Option<String> {
    read_current_pointer(cur_file).map(|(id, _)| id)
}

pub(crate) fn pointer_wt_matches(recorded_wt: &str, wt_root: &Path) -> bool {
    let want = exact_worker_root_path(&wt_root.to_string_lossy());
    let got = exact_worker_root_path(recorded_wt);
    let case_ins = cfg!(any(windows, target_os = "macos"));
    paths_equal_fs(&got, &want, case_ins)
}

/// Reads a `current/<key>` pointer only if its recorded `worktree_root` (when present)
/// matches `wt_root` by exact path identity, preventing legacy key collisions from
/// transferring run ownership across distinct checkouts (`#06`).
pub(crate) fn read_current_run_id_for_wt(cur_file: &Path, wt_root: &Path) -> Option<String> {
    let (id, ptr_wt) = read_current_pointer(cur_file)?;
    if let Some(recorded_wt) = ptr_wt {
        if !pointer_wt_matches(&recorded_wt, wt_root) {
            return None;
        }
    }
    Some(id)
}

pub(crate) fn is_worktree_missing(wt_root: &str) -> bool {
    matches!(fs::symlink_metadata(wt_root), Err(e) if e.kind() == ErrorKind::NotFound)
}

pub(crate) struct StalePointerCandidate {
    pub(crate) pointer_path: PathBuf,
    pub(crate) run_id: String,
    pub(crate) wt_root: String,
}

pub(crate) struct CurrentPointersScan {
    pub(crate) protected: HashSet<String>,
    pub(crate) protected_exact_ids: Vec<String>,
    pub(crate) stale: Vec<StalePointerCandidate>,
    pub(crate) live_peer_ids: HashSet<String>,
    pub(crate) live_owners: HashMap<String, String>,
}

pub(crate) fn is_ignored_pointer_filename(fname: &str) -> bool {
    fname.starts_with('.') || fname.contains(".tmp.")
}

pub(crate) fn remove_stale_pointer_file(path: &Path, err_prefix: &str) -> Result<(), B3Error> {
    if let Err(e) = fs::remove_file(path) {
        if e.kind() != ErrorKind::NotFound {
            return Err(fail(
                format!("{err_prefix}: failed removing stale pointer: {e}"),
                1,
            ));
        }
    }
    Ok(())
}

pub(crate) fn scan_current_pointers(
    current_dir: &Path,
    own_key: &str,
    wt_root: &Path,
    err_prefix: &str,
) -> Result<CurrentPointersScan, B3Error> {
    let mut protected = HashSet::new();
    let mut protected_exact_ids = Vec::new();
    let mut stale = Vec::new();
    let mut live_peer_ids = HashSet::new();
    let mut live_owners = HashMap::new();
    if !current_dir.exists() {
        return Ok(CurrentPointersScan {
            protected,
            protected_exact_ids,
            stale,
            live_peer_ids,
            live_owners,
        });
    }
    let entries = fs::read_dir(current_dir).map_err(|e| {
        fail(
            format!("{err_prefix}: cannot read current directory: {e}"),
            1,
        )
    })?;
    for entry_res in entries {
        let entry = entry_res.map_err(|e| {
            fail(
                format!("{err_prefix}: error reading current directory entry: {e}"),
                1,
            )
        })?;
        let p = entry.path();
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            return Err(fail(
                format!("{err_prefix}: invalid filename in current directory"),
                1,
            ));
        };
        if is_ignored_pointer_filename(fname) {
            continue;
        }
        let meta = match fs::symlink_metadata(&p) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                return Err(fail(
                    format!("{err_prefix}: error inspecting current pointer '{fname}': {e}"),
                    1,
                ));
            }
        };
        if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
            return Err(fail(
                format!("{err_prefix}: unsafe or non-file current pointer '{fname}'"),
                1,
            ));
        }
        let Some((id, ptr_wt_root)) = read_current_pointer(&p) else {
            if !p.exists() {
                continue;
            }
            return Err(fail(
                format!("{err_prefix}: unreadable or empty current pointer '{fname}'"),
                1,
            ));
        };
        if !valid_run_id(&id) {
            return Err(fail(
                format!("{err_prefix}: corrupt current pointer '{fname}' -> '{id}'"),
                1,
            ));
        }
        let id_key = run_id_key(&id);
        let is_own_pointer = fname == own_key
            && ptr_wt_root
                .as_deref()
                .map_or(true, |recorded| pointer_wt_matches(recorded, wt_root));
        if is_own_pointer {
            if let Some(wt) = ptr_wt_root {
                live_owners.insert(id_key.clone(), wt);
            }
            if protected.insert(id_key) {
                protected_exact_ids.push(id);
            }
            continue;
        }
        if let Some(wt_root) = ptr_wt_root {
            if is_worktree_missing(&wt_root) {
                stale.push(StalePointerCandidate {
                    pointer_path: p,
                    run_id: id,
                    wt_root,
                });
                continue;
            }
            live_owners.insert(id_key.clone(), wt_root);
        }
        live_peer_ids.insert(id_key.clone());
        if protected.insert(id_key) {
            protected_exact_ids.push(id);
        }
    }
    Ok(CurrentPointersScan {
        protected,
        protected_exact_ids,
        stale,
        live_peer_ids,
        live_owners,
    })
}

pub(crate) const MAX_CHECKPOINT_BYTES: u64 = 2 * 1024 * 1024;

pub(crate) fn parse_norm_paths(raw: &str) -> Vec<String> {
    split_csv_list(raw)
        .into_iter()
        .map(|p| normalize_path_value(&p))
        .filter(|p| !p.is_empty())
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DispatchRecord {
    pub(crate) file_path: PathBuf,
    pub(crate) run_id: String,
    pub(crate) attempt_seq: Option<u64>,
    pub(crate) attempt_id: String,
    pub(crate) state: DispatchState,
    pub(crate) task_id: String,
    pub(crate) agent_id: String,
    pub(crate) dispatch_plan_version: String,
    pub(crate) dispatch_fingerprint: String,
    pub(crate) mode: DispatchMode,
    pub(crate) worker_root: String,
    pub(crate) base_sha: String,
    pub(crate) write_paths: Vec<String>,
    pub(crate) read_paths: Vec<String>,
    // None identifies legacy records that stored only the explicit --read-paths.
    pub(crate) read_snapshot: Option<Vec<String>>,
    pub(crate) stage: String,
    pub(crate) recorded_at_utc: String,
    pub(crate) exited_at_utc: String,
}

pub(crate) fn validate_nonlink_regular_file_with_limit(
    path: &Path,
    label: &str,
    err_prefix: &str,
    max_bytes: Option<u64>,
) -> Result<fs::Metadata, B3Error> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| fail(format!("{err_prefix}: cannot inspect {label}: {e}"), 1))?;
    if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
        return Err(fail(
            format!("{err_prefix}: {label} is not a safe regular file"),
            1,
        ));
    }
    if has_reparse_in_path_steps(path, path) {
        return Err(fail(
            format!("{err_prefix}: {label} has symlink/reparse ancestor"),
            1,
        ));
    }
    if let Some(cap) = max_bytes {
        if meta.len() > cap {
            return Err(fail(
                format!("{err_prefix}: {label} exceeds max size limit"),
                1,
            ));
        }
    }
    Ok(meta)
}

fn open_nonlink_file_with_limit(
    path: &Path,
    label: &str,
    err_prefix: &str,
    max_bytes: Option<u64>,
) -> Result<fs::File, B3Error> {
    let meta = validate_nonlink_regular_file_with_limit(path, label, err_prefix, max_bytes)?;
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .map_err(|e| fail(format!("{err_prefix}: failed reading {label}: {e}"), 1))?
    };
    #[cfg(not(windows))]
    let file = fs::File::open(path)
        .map_err(|e| fail(format!("{err_prefix}: failed reading {label}: {e}"), 1))?;
    let fmeta = file
        .metadata()
        .map_err(|e| fail(format!("{err_prefix}: cannot inspect {label}: {e}"), 1))?;
    if !fmeta.is_file() || is_reparse_or_symlink_meta(&fmeta) {
        return Err(fail(
            format!("{err_prefix}: {label} is not a safe regular file"),
            1,
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.dev() != fmeta.dev() || meta.ino() != fmeta.ino() {
            return Err(fail(
                format!("{err_prefix}: {label} changed across open"),
                1,
            ));
        }
    }
    #[cfg(windows)]
    {
        let _ = meta;
        if has_reparse_in_path_steps(path, path) {
            return Err(fail(
                format!("{err_prefix}: {label} has symlink/reparse ancestor"),
                1,
            ));
        }
    }
    if let Some(cap) = max_bytes {
        if fmeta.len() > cap {
            return Err(fail(
                format!("{err_prefix}: {label} exceeds max size limit"),
                1,
            ));
        }
    }
    Ok(file)
}

pub(crate) fn open_nonlink_file_checked(
    path: &Path,
    label: &str,
    err_prefix: &str,
) -> Result<fs::File, B3Error> {
    open_nonlink_file_with_limit(path, label, err_prefix, Some(MAX_CHECKPOINT_BYTES))
}

pub(crate) fn open_nonlink_file_unbounded(
    path: &Path,
    label: &str,
    err_prefix: &str,
) -> Result<fs::File, B3Error> {
    open_nonlink_file_with_limit(path, label, err_prefix, None)
}

pub(crate) fn read_nonlink_bytes_checked(
    path: &Path,
    label: &str,
    err_prefix: &str,
) -> Result<Vec<u8>, B3Error> {
    let file = open_nonlink_file_checked(path, label, err_prefix)?;
    let mut buf = Vec::new();
    std::io::Read::read_to_end(
        &mut std::io::Read::take(file, MAX_CHECKPOINT_BYTES + 1),
        &mut buf,
    )
    .map_err(|e| fail(format!("{err_prefix}: failed reading {label}: {e}"), 1))?;
    if buf.len() as u64 > MAX_CHECKPOINT_BYTES {
        return Err(fail(
            format!("{err_prefix}: {label} exceeds max size limit"),
            1,
        ));
    }
    Ok(buf)
}

pub(crate) fn read_nonlink_file_checked(
    path: &Path,
    label: &str,
    err_prefix: &str,
) -> Result<String, B3Error> {
    let buf = read_nonlink_bytes_checked(path, label, err_prefix)?;
    String::from_utf8(buf)
        .map_err(|e| fail(format!("{err_prefix}: invalid UTF-8 in {label}: {e}"), 1))
}

pub(crate) fn read_approach_header_checked(
    path: &Path,
    label: &str,
    err_prefix: &str,
) -> Result<String, B3Error> {
    let file = open_nonlink_file_checked(path, label, err_prefix)?;
    let mut reader = BufReader::new(std::io::Read::take(file, MAX_CHECKPOINT_BYTES + 1));
    let mut header = String::new();
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| fail(format!("{err_prefix}: failed reading {label}: {e}"), 1))?;
        if n == 0 {
            break;
        }
        if line.trim_start().starts_with("## ") {
            break;
        }
        if header.len() + line.len() > MAX_CHECKPOINT_BYTES as usize {
            return Err(fail(
                format!("{err_prefix}: {label} header exceeds max size limit"),
                1,
            ));
        }
        header.push_str(&line);
    }
    Ok(header)
}

/// Validates run `progress.md`, `approach/` directory, and any referenced `approach/<task>.md`
/// headers without re-reading or re-parsing canonical plan files (PR E F01).
pub(crate) fn validate_run_approach_artifacts(
    run_dir: &Path,
    is_research: bool,
    err_prefix: &str,
) -> Result<(), B3Error> {
    let prog_file = run_dir.join("progress.md");
    let prog_raw = match fs::symlink_metadata(&prog_file) {
        Ok(_) => read_nonlink_file_checked(&prog_file, "progress.md", err_prefix)?,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(fail(
                format!("{err_prefix}: failed inspecting progress.md: {e}"),
                1,
            ));
        }
    };
    let approach_dir = run_dir.join("approach");
    match fs::symlink_metadata(&approach_dir) {
        Ok(m) => {
            if is_reparse_or_symlink_meta(&m) || !m.is_dir() {
                return Err(fail(format!("{err_prefix}: unsafe approach directory"), 1));
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => {
            return Err(fail(
                format!("{err_prefix}: failed inspecting approach directory: {e}"),
                1,
            ));
        }
    }
    let parsed = parse_progress_markdown(&prog_raw, is_research);
    for row in &parsed.rows {
        if !is_valid_task_id(&row.id) {
            continue;
        }
        let app_path = approach_dir.join(format!("{}.md", row.id));
        match fs::symlink_metadata(&app_path) {
            Ok(_) => {
                let _ = read_approach_header_checked(
                    &app_path,
                    &format!("approach/{}.md", row.id),
                    err_prefix,
                )?;
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => {
                return Err(fail(
                    format!(
                        "{err_prefix}: failed inspecting approach/{}.md: {e}",
                        row.id
                    ),
                    1,
                ));
            }
        }
    }
    Ok(())
}

fn parse_dispatch_csv_paths(raw: &str) -> Vec<String> {
    let t = raw.trim();
    if t.is_empty() || t == "none" {
        return Vec::new();
    }
    t.split(',')
        .map(normalize_path_value)
        .filter(|p| !p.is_empty() && p != "none")
        .collect()
}

pub(crate) fn parse_dispatch_file(path: &Path) -> Result<DispatchRecord, B3Error> {
    let raw = read_nonlink_file_checked(path, "dispatch record", "DISPATCH_CORRUPT")?;
    let mut kv: HashMap<&str, &str> = HashMap::new();
    for line in raw.lines().filter(|l| !l.trim().is_empty()) {
        let (k, v) = line.split_once('=').ok_or_else(|| {
            fail(
                format!("DISPATCH_CORRUPT: malformed line in {}", path.display()),
                1,
            )
        })?;
        let key = k.trim();
        let val = if key == "worker_root" { v } else { v.trim() };
        if kv.insert(key, val).is_some() {
            return Err(fail(
                format!(
                    "DISPATCH_CORRUPT: duplicate key '{k}' in {}",
                    path.display()
                ),
                1,
            ));
        }
    }
    if kv.get("schema").copied() != Some("b3-dispatch-v1") {
        return Err(fail(
            format!("DISPATCH_CORRUPT: invalid schema in {}", path.display()),
            1,
        ));
    }
    let val = |k: &str| kv.get(k).copied().unwrap_or("").to_string();
    let opt = |k: &str| clean_opt_cell(kv.get(k).copied().unwrap_or(""));
    let (state_raw, task_id, agent_id) = (val("state"), val("task_id"), val("agent_id"));
    let (pv, fp, mode_raw, wr, stage) = (
        val("dispatch_plan_version"),
        val("dispatch_fingerprint"),
        val("mode"),
        val("worker_root"),
        opt("stage"),
    );
    let mode = DispatchMode::parse(&mode_raw).ok_or_else(|| {
        fail(
            format!(
                "DISPATCH_CORRUPT: missing or invalid required fields in {}",
                path.display()
            ),
            1,
        )
    })?;
    if !is_valid_task_id(&task_id)
        || !is_valid_task_id(&agent_id)
        || pv.is_empty()
        || !is_hex64_lower(&fp)
        || wr.trim().is_empty()
        || has_control_chars(&wr)
        || is_unc_or_network_path(&wr, Path::new(&wr))
        || (!stage.is_empty() && has_control_chars(&stage))
    {
        return Err(fail(
            format!(
                "DISPATCH_CORRUPT: missing or invalid required fields in {}",
                path.display()
            ),
            1,
        ));
    }
    let read_snapshot = kv
        .get("read_snapshot")
        .map(|raw| {
            parse_json_strict(raw)
                .ok()
                .and_then(|value| {
                    value
                        .as_array()?
                        .iter()
                        .map(|item| {
                            item.as_str()
                                .filter(|p| is_safe_dispatch_rel_path(p))
                                .map(str::to_owned)
                        })
                        .collect::<Option<Vec<_>>>()
                })
                .ok_or_else(|| {
                    fail(
                        format!(
                            "DISPATCH_CORRUPT: invalid read_snapshot in {}",
                            path.display()
                        ),
                        1,
                    )
                })
        })
        .transpose()?;
    let base_sha = opt("base_sha");
    let run_id = opt("run_id");
    if !run_id.is_empty() && !valid_run_id(&run_id) {
        return Err(fail(
            format!("DISPATCH_CORRUPT: invalid run_id in {}", path.display()),
            1,
        ));
    }
    let raw_attempt_seq = kv.get("attempt_seq").copied();
    let raw_attempt_id = kv.get("attempt_id").copied();
    let (attempt_seq, attempt_id) = match (raw_attempt_seq, raw_attempt_id) {
        (None, None) => (None, String::new()),
        (Some(seq_s), Some(aid_s)) => {
            let Some(seq) = parse_canonical_attempt_seq(seq_s) else {
                return Err(fail(
                    format!(
                        "DISPATCH_CORRUPT: invalid attempt_seq in {}",
                        path.display()
                    ),
                    1,
                ));
            };
            let parsed_aid = DispatchAttemptId::parse(aid_s).map_err(|_| {
                fail(
                    format!("DISPATCH_CORRUPT: invalid attempt_id in {}", path.display()),
                    1,
                )
            })?;
            if parsed_aid.task_id != task_id || parsed_aid.seq != seq {
                return Err(fail(
                    format!(
                        "DISPATCH_CORRUPT: conflicting attempt_seq/attempt_id in {}",
                        path.display()
                    ),
                    1,
                ));
            }
            (Some(seq), parsed_aid.as_string())
        }
        _ => {
            return Err(fail(
                format!(
                    "DISPATCH_CORRUPT: attempt_seq and attempt_id must appear together in {}",
                    path.display()
                ),
                1,
            ));
        }
    };
    let raw_write_paths = opt("write_paths");
    let raw_read_paths = opt("read_paths");
    let write_paths = parse_dispatch_csv_paths(&raw_write_paths);
    let read_paths = parse_dispatch_csv_paths(&raw_read_paths);
    let recorded_at_utc = val("recorded_at_utc");
    let exit_outcome = opt("exit_outcome");
    let exited_at_utc = opt("exited_at_utc");
    let state = DispatchState::parse_record_fields(&state_raw, &exit_outcome, &exited_at_utc)
        .map_err(|reason| {
            fail(
                format!("DISPATCH_CORRUPT: {reason} in {}", path.display()),
                1,
            )
        })?;
    let bad_base = !base_sha.is_empty()
        && !(base_sha.len() == 40 && base_sha.bytes().all(|b| b.is_ascii_hexdigit()));
    let bad_ts = !valid_timestamp_utc(&recorded_at_utc);
    let bracket_wrapped = |raw: &str| raw.starts_with('[') && raw.ends_with(']');
    let bad_paths = bracket_wrapped(&raw_write_paths)
        || bracket_wrapped(&raw_read_paths)
        || !write_paths.iter().all(|p| is_safe_dispatch_csv_path(p))
        || !read_paths.iter().all(|p| is_safe_dispatch_csv_path(p));
    if bad_base || bad_ts || bad_paths {
        return Err(fail(
            format!(
                "DISPATCH_CORRUPT: invalid timestamp, base_sha, or path in {}",
                path.display()
            ),
            1,
        ));
    }
    Ok(DispatchRecord {
        file_path: path.to_path_buf(),
        run_id,
        attempt_seq,
        attempt_id,
        state,
        task_id,
        agent_id,
        dispatch_plan_version: pv,
        dispatch_fingerprint: fp,
        mode,
        worker_root: wr,
        base_sha,
        write_paths,
        read_paths,
        read_snapshot,
        stage,
        recorded_at_utc,
        exited_at_utc,
    })
}

pub(crate) fn load_dispatch_records(run_dir: &Path) -> Result<Vec<DispatchRecord>, B3Error> {
    let schema_mode = read_run_schema_mode(run_dir)?;
    load_dispatch_records_with_schema(run_dir, schema_mode)
}

pub(crate) fn load_dispatch_records_with_schema(
    run_dir: &Path,
    schema_mode: RunSchemaMode,
) -> Result<Vec<DispatchRecord>, B3Error> {
    let disp_dir = run_dir.join("dispatches");
    match fs::symlink_metadata(&disp_dir) {
        Ok(m) if !is_reparse_or_symlink_meta(&m) && m.is_dir() => {}
        Ok(_) => {
            return Err(fail(
                "DISPATCH_CORRUPT: dispatches directory is unsafe or not a directory",
                1,
            ));
        }
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(fail(
                format!("DISPATCH_CORRUPT: cannot inspect dispatches directory: {e}"),
                1,
            ));
        }
    }
    let mut paths = Vec::new();
    for ent in fs::read_dir(&disp_dir).map_err(|e| fail(format!("DISPATCH_CORRUPT: {e}"), 1))? {
        let p = ent
            .map_err(|e| fail(format!("DISPATCH_CORRUPT: {e}"), 1))?
            .path();
        let Some(fname) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if fname.starts_with('.') || fname.contains(".tmp.") || !fname.ends_with(".dispatch") {
            continue;
        }
        if is_reparse_or_symlink(&p) {
            return Err(fail(
                format!("DISPATCH_CORRUPT: symlinked dispatch record '{fname}'"),
                1,
            ));
        }
        paths.push(p);
    }
    paths.sort();
    let mut records: Vec<DispatchRecord> = paths
        .iter()
        .map(|p| parse_dispatch_file(p))
        .collect::<Result<Vec<_>, _>>()?;
    if schema_mode == RunSchemaMode::AttemptAwareV2 {
        let expected_run_id = run_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let mut seen_seqs: HashSet<u64> = HashSet::new();
        for rec in &records {
            let Some(seq) = rec.attempt_seq else {
                return Err(fail(
                    format!(
                        "DISPATCH_CORRUPT: missing attempt_seq in AttemptAwareV2 dispatch {}",
                        rec.file_path.display()
                    ),
                    1,
                ));
            };
            if rec.run_id.is_empty()
                || (!expected_run_id.is_empty() && !run_id_eq(&rec.run_id, expected_run_id))
            {
                return Err(fail(
                    format!(
                        "DISPATCH_CORRUPT: missing or mismatched run_id in {}",
                        rec.file_path.display()
                    ),
                    1,
                ));
            }
            if !seen_seqs.insert(seq) {
                return Err(fail(
                    format!(
                        "DISPATCH_CORRUPT: duplicate attempt_seq {seq} in run '{expected_run_id}'"
                    ),
                    1,
                ));
            }
        }
        records.sort_by(|a, b| {
            a.attempt_seq
                .cmp(&b.attempt_seq)
                .then_with(|| a.file_path.cmp(&b.file_path))
        });
    }
    Ok(records)
}

/// Returns true when a dispatch record represents an active or completed attempt.
pub(crate) fn is_usable_dispatch(rec: &DispatchRecord) -> bool {
    rec.state.is_usable_for_proof()
}

/// Selects the latest completed dispatch record, breaking ties by monotonic `attempt_seq`
/// when all completed records carry sequences, or by UTC exit/record timestamps in LegacyV1.
pub(crate) fn select_latest_completed_dispatch<'a>(
    records: &[&'a DispatchRecord],
) -> Result<Option<&'a DispatchRecord>, &'static str> {
    let completed: Vec<&'a DispatchRecord> = records
        .iter()
        .copied()
        .filter(|r| r.state.is_completed())
        .collect();
    if completed.is_empty() {
        return Ok(None);
    }
    if completed.iter().all(|r| r.attempt_seq.is_some()) {
        return Ok(completed
            .into_iter()
            .max_by_key(|r| r.attempt_seq.unwrap_or(0)));
    }
    let exit_order = |r: &'a DispatchRecord| (r.exited_at_utc.as_str(), r.recorded_at_utc.as_str());
    let latest = completed
        .iter()
        .copied()
        .max_by_key(|r| exit_order(r))
        .expect("non-empty completed");
    if completed
        .iter()
        .filter(|r| exit_order(r) == exit_order(latest))
        .nth(1)
        .is_some()
    {
        return Err("AMBIGUOUS_COMPLETED_DISPATCH");
    }
    Ok(Some(latest))
}

/// Resolves a sibling run directory in the same or alternate ship namespace.
/// Returns `Ok(None)` strictly when the target run directory does not exist (pruned);
/// fails closed with `Err` on symlink/reparse points, non-directory entries, invalid run IDs,
/// or inspection errors. When `receipt_hint` contains `/ship/runs/<target>/` or
/// `/research-ship/runs/<target>/`, that explicit namespace is honored directly.
pub(crate) fn resolve_sibling_run_dir(
    from_run_dir: &Path,
    target_run_id: &str,
    receipt_hint: &str,
) -> Result<Option<PathBuf>, B3Error> {
    if !valid_run_id(target_run_id) {
        return Err(fail(
            format!("invalid provenance run_id '{target_run_id}'"),
            1,
        ));
    }
    let check_dir = |cand: PathBuf| -> Result<Option<PathBuf>, B3Error> {
        match fs::symlink_metadata(&cand) {
            Ok(meta) if meta.is_dir() && !is_reparse_or_symlink_meta(&meta) => Ok(Some(cand)),
            Ok(_) => Err(fail(
                format!(
                    "unsafe or non-directory provenance run path {}",
                    cand.display()
                ),
                1,
            )),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(fail(
                format!("cannot inspect provenance run path {}: {e}", cand.display()),
                1,
            )),
        }
    };
    let same_runs_dir = from_run_dir
        .parent()
        .ok_or_else(|| fail("invalid run directory hierarchy", 1))?;
    let ns_dir = same_runs_dir
        .parent()
        .ok_or_else(|| fail("invalid namespace directory hierarchy", 1))?;
    let state_root = ns_dir
        .parent()
        .ok_or_else(|| fail("invalid state root hierarchy", 1))?;
    let hint_norm = receipt_hint.replace('\\', "/");
    let hint_segs: Vec<&str> = hint_norm.split('/').filter(|s| !s.is_empty()).collect();
    let explicit_ns = hint_segs.windows(3).find_map(|w| {
        if is_ship_namespace_icase(w[0])
            && w[1].eq_ignore_ascii_case("runs")
            && run_id_eq(w[2], target_run_id)
        {
            Some(w[0].to_ascii_lowercase())
        } else {
            None
        }
    });
    if let Some(ns) = explicit_ns {
        return check_dir(state_root.join(ns).join("runs").join(target_run_id));
    }
    if let Some(dir) = check_dir(same_runs_dir.join(target_run_id))? {
        return Ok(Some(dir));
    }
    let Some(ns_name) = ns_dir.file_name().and_then(|n| n.to_str()) else {
        return Ok(None);
    };
    let other_ns = if ns_name.eq_ignore_ascii_case("ship") {
        "research-ship"
    } else if ns_name.eq_ignore_ascii_case("research-ship") {
        "ship"
    } else {
        return Ok(None);
    };
    check_dir(state_root.join(other_ns).join("runs").join(target_run_id))
}

/// Extracts a valid run_id from a `(ship|research-ship)/runs/<run_id>/...` receipt hint path.
pub(crate) fn infer_run_id_from_receipt_hint(receipt_hint: &str) -> Option<String> {
    let hint_norm = receipt_hint.replace('\\', "/");
    let segs: Vec<&str> = hint_norm.split('/').filter(|s| !s.is_empty()).collect();
    segs.windows(3).find_map(|w| {
        if is_ship_namespace_icase(w[0]) && w[1].eq_ignore_ascii_case("runs") && valid_run_id(w[2])
        {
            Some(w[2].to_string())
        } else {
            None
        }
    })
}

/// Checks whether any peer run under `runs_dir` contains a dispatch record matching
/// `(task_id, agent_id)` (and `attempt_seq` if specified). Fails closed (`Ok(true)`) if
/// `runs_dir` or any peer run's dispatch records cannot be safely inspected.
pub(crate) fn has_cross_run_dispatch_collision(
    runs_dir: &Path,
    current_run_id: &str,
    task_id: &str,
    agent_id: &str,
    attempt_seq: Option<u64>,
) -> Result<bool, B3Error> {
    match fs::symlink_metadata(runs_dir) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(_) => return Ok(true),
        Ok(meta) if is_reparse_or_symlink_meta(&meta) || !meta.is_dir() => return Ok(true),
        Ok(_) => {}
    }
    let Ok(entries) = fs::read_dir(runs_dir) else {
        return Ok(true);
    };
    for ent in entries {
        let Ok(ent) = ent else {
            return Ok(true);
        };
        let peer_dir = ent.path();
        let Some(name) = peer_dir.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !valid_run_id(name) || run_id_eq(name, current_run_id) {
            continue;
        }
        let Ok(pm) = fs::symlink_metadata(&peer_dir) else {
            return Ok(true);
        };
        if is_reparse_or_symlink_meta(&pm) {
            return Ok(true);
        }
        if !pm.is_dir() {
            continue;
        }
        match fs::symlink_metadata(peer_dir.join("dispatches")) {
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(_) => return Ok(true),
            Ok(dm) if is_reparse_or_symlink_meta(&dm) || !dm.is_dir() => return Ok(true),
            Ok(_) => {}
        }
        let Ok(recs) = load_dispatch_records(&peer_dir) else {
            return Ok(true);
        };
        if recs.iter().any(|r| {
            r.task_id == task_id
                && r.agent_id == agent_id
                && attempt_seq.map_or(true, |seq| r.attempt_seq == Some(seq))
        }) {
            return Ok(true);
        }
    }
    Ok(false)
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ParsedProgressRow {
    pub(crate) id: String,
    pub(crate) status: String,
    pub(crate) phase: String,
    pub(crate) mode: String,
    pub(crate) worker_root: String,
    pub(crate) base_sha: String,
    pub(crate) scope: Vec<String>,
    pub(crate) commit_shas: Vec<String>,
    pub(crate) verification: String,
    pub(crate) review: String,
    // None is reserved for progress tables that predate the integration column.
    pub(crate) integration: Option<String>,
    pub(crate) readiness: String,
    pub(crate) plan_version: String,
    pub(crate) spec_fingerprint: String,
    pub(crate) evidence_refs: Vec<String>,
    pub(crate) impl_agent: String,
    pub(crate) dispatch_attempt_id: String,
    pub(crate) dispatch_plan_version: String,
    pub(crate) dispatch_fingerprint: String,
    pub(crate) watched_paths: Vec<String>,
    pub(crate) read_only_deps: Vec<String>,
    pub(crate) approach_at_sha: String,
}

impl ParsedProgressRow {
    pub(crate) fn checkpoint_status(&self) -> TaskCheckpointStatus {
        TaskCheckpointStatus::parse(&self.status)
    }

    pub(crate) fn integration_state(&self) -> Option<IntegrationState> {
        self.integration
            .as_deref()
            .map(IntegrationState::parse_cell)
    }

    pub(crate) fn review_verdict(&self) -> TaskReviewVerdict {
        TaskReviewVerdict::parse(&self.review)
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ParsedActiveTableRow {
    pub(crate) work_id: String,
    pub(crate) phase: String,
    pub(crate) subagent_id: String,
    pub(crate) dispatch_plan_version: String,
    pub(crate) dispatch_fingerprint: String,
    pub(crate) read_paths: Vec<String>,
    pub(crate) write_paths: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ParsedProgress {
    pub(crate) is_research: bool,
    pub(crate) run_id: String,
    pub(crate) mode: String,
    pub(crate) b3_home: String,
    pub(crate) product_root: String,
    pub(crate) repo_common_dir: String,
    pub(crate) branch: String,
    pub(crate) plan_id: String,
    pub(crate) plan_version: String,
    pub(crate) run_base_sha: String,
    pub(crate) baseline_status: String,
    pub(crate) initial_dirty_paths: Vec<String>,
    pub(crate) pr_number: String,
    pub(crate) merge_status: String,
    pub(crate) last_wave: String,
    pub(crate) run_status: String,
    pub(crate) invocation_inherit: bool,
    pub(crate) rows: Vec<ParsedProgressRow>,
    pub(crate) active_table_rows: Vec<ParsedActiveTableRow>,
    pub(crate) blockers: Vec<String>,
    pub(crate) malformed_reasons: Vec<String>,
    pub(crate) approach_seen_keys: HashMap<(String, String), String>,
}

pub(crate) fn clean_opt_cell(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() || t == "none" || t == "[]" {
        String::new()
    } else {
        t.to_string()
    }
}

fn apply_approach_bullet(row: &mut ParsedProgressRow, key: &str, raw_val: &str) {
    let val = clean_opt_cell(raw_val);
    match key.trim() {
        "readiness" if !val.is_empty() => row.readiness = val.to_ascii_lowercase(),
        "plan_version" if !val.is_empty() => row.plan_version = val,
        "approach_at_sha" if !val.is_empty() => row.approach_at_sha = val,
        "task_spec_fingerprint" if !val.is_empty() => row.spec_fingerprint = val,
        "dispatch_attempt_id" | "attempt_id" if !val.is_empty() => row.dispatch_attempt_id = val,
        "watched_paths" => row.watched_paths = parse_norm_paths(&val),
        "read_only_deps" => row.read_only_deps = parse_norm_paths(&val),
        _ => {}
    }
}

/// Applies one `- key: value` bullet to an approach row while detecting conflicts against
/// `seen_keys`. On conflict, scalar fields are cleared fail-closed while `watched_paths` and
/// `read_only_deps` are **unioned** so read dependencies are never silently lost.
pub(crate) fn apply_approach_bullet_checked(
    row: &mut ParsedProgressRow,
    key: &str,
    raw_val: &str,
    seen_keys: &mut HashMap<(String, String), String>,
    malformed_reasons: &mut Vec<String>,
) {
    let canon_key = match key.trim() {
        "attempt_id" => "dispatch_attempt_id",
        other => other,
    };
    if !matches!(
        canon_key,
        "readiness"
            | "plan_version"
            | "approach_at_sha"
            | "task_spec_fingerprint"
            | "dispatch_attempt_id"
            | "watched_paths"
            | "read_only_deps"
    ) {
        return;
    }
    let clean_v = clean_opt_cell(raw_val);
    let is_path_list = matches!(canon_key, "watched_paths" | "read_only_deps");
    let parsed_paths = is_path_list.then(|| parse_norm_paths(&clean_v));
    let canon_val = match canon_key {
        "readiness" => clean_v.to_ascii_lowercase(),
        "watched_paths" | "read_only_deps" => {
            let mut sorted = parsed_paths.clone().unwrap_or_default();
            sorted.sort();
            sorted.join(",")
        }
        _ => clean_v,
    };
    let map_key = (row.id.clone(), canon_key.to_string());
    let tag = format!("contradictory_approach_{}_{canon_key}", row.id);
    let union_paths = |row: &mut ParsedProgressRow, paths: Vec<String>| {
        let target = if canon_key == "watched_paths" {
            &mut row.watched_paths
        } else {
            &mut row.read_only_deps
        };
        for p in paths {
            push_unique_str(target, p);
        }
    };
    if let Some(prev) = seen_keys.get(&map_key) {
        if prev != &canon_val {
            push_unique_str(malformed_reasons, tag);
            if is_path_list {
                union_paths(row, parsed_paths.unwrap_or_default());
            } else {
                match canon_key {
                    "readiness" => row.readiness.clear(),
                    "plan_version" => row.plan_version.clear(),
                    "approach_at_sha" => row.approach_at_sha.clear(),
                    "task_spec_fingerprint" => row.spec_fingerprint.clear(),
                    "dispatch_attempt_id" => row.dispatch_attempt_id.clear(),
                    _ => {}
                }
            }
            return;
        }
    } else {
        seen_keys.insert(map_key, canon_val);
    }
    if malformed_reasons.iter().any(|r| r == &tag) {
        if is_path_list {
            union_paths(row, parsed_paths.unwrap_or_default());
        }
        return;
    }
    apply_approach_bullet(row, key, raw_val);
}

pub(crate) fn parse_progress_markdown(raw: &str, expected_research: bool) -> ParsedProgress {
    let mut out = ParsedProgress {
        is_research: expected_research,
        ..Default::default()
    };
    let mut section = String::new();
    let mut cur_approach_id = String::new();
    let mut table_cols: Vec<String> = Vec::new();
    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut seen_headers: HashMap<String, String> = HashMap::new();

    for raw_line in raw.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("# Research Ship Progress") {
            if section.is_empty() {
                out.is_research = true;
            }
            continue;
        }
        if let Some(h2) = trimmed.strip_prefix("## ") {
            section = h2.trim().to_ascii_lowercase();
            table_cols.clear();
            cur_approach_id.clear();
            continue;
        }
        if let Some(h3) = trimmed.strip_prefix("### ") {
            if section.is_empty() {
                // Close header parsing on any heading (matching read_header_run_status).
                section = "__header_closed__".to_string();
            } else if section == "approach" {
                cur_approach_id = h3.trim().to_string();
                if !cur_approach_id.is_empty() && !out.rows.iter().any(|r| r.id == cur_approach_id)
                {
                    out.rows.push(ParsedProgressRow {
                        id: cur_approach_id.clone(),
                        ..Default::default()
                    });
                }
            }
            continue;
        }

        if section.is_empty() {
            if let Some((k, v)) = trimmed.strip_prefix("- ").and_then(|r| r.split_once(':')) {
                let key = k.trim();
                let val = v.trim();
                let tag = format!("contradictory_header_{key}");
                let mut check_header = |canon_val: &str, ci: bool| -> bool {
                    if let Some(prev) = seen_headers.get(key) {
                        let same = if ci {
                            prev.eq_ignore_ascii_case(canon_val)
                        } else {
                            prev == canon_val
                        };
                        if !same {
                            push_unique_str(&mut out.malformed_reasons, tag.clone());
                            return false;
                        }
                        return !out.malformed_reasons.iter().any(|r| r == &tag);
                    }
                    seen_headers.insert(key.to_string(), canon_val.to_string());
                    true
                };
                let mut set_header = |slot: &mut String, canon: String| {
                    if check_header(&canon, false) {
                        *slot = canon;
                    } else {
                        slot.clear();
                    }
                };
                match key {
                    "run_id" => set_header(&mut out.run_id, val.to_string()),
                    "mode" => set_header(&mut out.mode, val.to_string()),
                    "b3_home" => set_header(&mut out.b3_home, val.to_string()),
                    "product_root" => set_header(&mut out.product_root, val.to_string()),
                    "repo_common_dir" => set_header(&mut out.repo_common_dir, val.to_string()),
                    "branch" => set_header(&mut out.branch, val.to_string()),
                    "plan_id" => set_header(&mut out.plan_id, val.to_string()),
                    "plan_version" => set_header(&mut out.plan_version, val.to_string()),
                    "run_base_sha" => set_header(&mut out.run_base_sha, val.to_string()),
                    "baseline_status" => set_header(&mut out.baseline_status, val.to_string()),
                    "initial_dirty_paths" => {
                        let parsed = parse_norm_paths(val);
                        let mut sorted = parsed.clone();
                        sorted.sort();
                        let canon = sorted.join(",");
                        if check_header(&canon, false) {
                            out.initial_dirty_paths = parsed;
                        } else {
                            out.initial_dirty_paths.clear();
                        }
                    }
                    "pr_number" => set_header(&mut out.pr_number, val.to_string()),
                    "merge_status" => set_header(&mut out.merge_status, val.to_string()),
                    "last_wave" => set_header(&mut out.last_wave, val.to_string()),
                    "run_status" => set_header(&mut out.run_status, canonicalize_run_status(val)),
                    "invocation_inherit" => {
                        let parsed = matches!(
                            val.to_ascii_lowercase().as_str(),
                            "true" | "1" | "yes" | "inherit"
                        );
                        let canon = if val.is_empty() {
                            ""
                        } else if parsed {
                            "true"
                        } else {
                            "false"
                        };
                        out.invocation_inherit = check_header(canon, true) && parsed;
                    }
                    _ => {}
                }
            }
            continue;
        }

        if section == "blockers" {
            if let Some(rest) = trimmed.strip_prefix("- ") {
                let b = rest.trim();
                if !b.is_empty() && !b.eq_ignore_ascii_case("none") {
                    out.blockers.push(b.to_string());
                }
            }
            continue;
        }

        if section == "approach" && !cur_approach_id.is_empty() {
            if let Some((k, v)) = trimmed.strip_prefix("- ").and_then(|r| r.split_once(':')) {
                if let Some(row) = out.rows.iter_mut().find(|r| r.id == cur_approach_id) {
                    apply_approach_bullet_checked(
                        row,
                        k,
                        v,
                        &mut out.approach_seen_keys,
                        &mut out.malformed_reasons,
                    );
                }
            }
            continue;
        }

        if trimmed.starts_with('|')
            && matches!(section.as_str(), "tasks" | "units" | "active dispatch")
        {
            let Some(cells) = split_md_table_cells(trimmed) else {
                continue;
            };
            if table_cols.is_empty() {
                table_cols = cells.iter().map(|c| c.to_ascii_lowercase()).collect();
                continue;
            }
            if cells.len() != table_cols.len() {
                out.malformed_reasons.push(format!(
                    "malformed_table_row_columns(section={section},expected={},got={})",
                    table_cols.len(),
                    cells.len()
                ));
                continue;
            }
            let col = |name: &str| -> String {
                table_cols
                    .iter()
                    .position(|c| c == name)
                    .and_then(|idx| cells.get(idx))
                    .map(|s| clean_opt_cell(s))
                    .unwrap_or_default()
            };
            let first_non_empty = |a: &str, b: &str| {
                let va = col(a);
                if va.is_empty() {
                    col(b)
                } else {
                    va
                }
            };
            let identity = |name: &str| -> String {
                table_cols
                    .iter()
                    .position(|c| c == name)
                    .and_then(|idx| cells.get(idx))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default()
            };
            if section == "active dispatch" {
                let wid = identity("work_id");
                if wid.is_empty() {
                    out.malformed_reasons
                        .push("malformed_active_dispatch_empty_work_id".to_string());
                    continue;
                }
                out.active_table_rows.push(ParsedActiveTableRow {
                    work_id: wid,
                    phase: col("phase"),
                    subagent_id: col("subagent_id"),
                    dispatch_plan_version: col("dispatch_plan_version"),
                    dispatch_fingerprint: col("dispatch_fingerprint"),
                    read_paths: parse_norm_paths(&col("read_paths")),
                    write_paths: parse_norm_paths(&col("write_paths")),
                });
                continue;
            }
            let id = identity("id");
            if id.is_empty() || !is_valid_task_id(&id) {
                out.malformed_reasons
                    .push(format!("malformed_task_id('{id}')"));
                continue;
            }
            if !seen_ids.insert(id.clone()) {
                out.malformed_reasons
                    .push(format!("duplicate_progress_row({id})"));
                continue;
            }
            let parsed_row = ParsedProgressRow {
                id,
                status: col("status").to_ascii_lowercase(),
                phase: col("phase"),
                mode: first_non_empty("exec_mode", "mode"),
                worker_root: col("worker_root"),
                base_sha: first_non_empty("base_sha", "task_base"),
                scope: parse_norm_paths(&col("scope")),
                commit_shas: split_csv_list(&first_non_empty("commit_shas", "commit")),
                verification: col("verification"),
                review: col("review"),
                integration: table_cols
                    .iter()
                    .position(|c| c == "integration")
                    .map(|idx| cells[idx].to_ascii_lowercase()),
                readiness: col("readiness").to_ascii_lowercase(),
                plan_version: String::new(),
                spec_fingerprint: first_non_empty("unit_spec_fingerprint", "task_spec_fingerprint"),
                evidence_refs: split_csv_list(&col("evidence_refs")),
                impl_agent: col("impl_agent"),
                dispatch_attempt_id: first_non_empty("dispatch_attempt_id", "attempt_id"),
                dispatch_plan_version: col("dispatch_plan_version"),
                dispatch_fingerprint: col("dispatch_fingerprint"),
                watched_paths: Vec::new(),
                read_only_deps: Vec::new(),
                approach_at_sha: String::new(),
            };
            if let Some(existing) = out.rows.iter_mut().find(|r| r.id == parsed_row.id) {
                existing.status = parsed_row.status;
                existing.phase = parsed_row.phase;
                existing.mode = parsed_row.mode;
                existing.worker_root = parsed_row.worker_root;
                existing.base_sha = parsed_row.base_sha;
                existing.scope = parsed_row.scope;
                existing.commit_shas = parsed_row.commit_shas;
                existing.verification = parsed_row.verification;
                existing.review = parsed_row.review;
                existing.integration = parsed_row.integration;
                if !parsed_row.readiness.is_empty() {
                    existing.readiness = parsed_row.readiness;
                }
                if !parsed_row.spec_fingerprint.is_empty() {
                    existing.spec_fingerprint = parsed_row.spec_fingerprint;
                }
                existing.evidence_refs = parsed_row.evidence_refs;
                existing.impl_agent = parsed_row.impl_agent;
                if !parsed_row.dispatch_attempt_id.is_empty() {
                    existing.dispatch_attempt_id = parsed_row.dispatch_attempt_id;
                }
                existing.dispatch_plan_version = parsed_row.dispatch_plan_version;
                existing.dispatch_fingerprint = parsed_row.dispatch_fingerprint;
            } else {
                out.rows.push(parsed_row);
            }
        }
    }
    out
}

pub(crate) fn is_control_or_network_path(raw: &str) -> bool {
    has_control_chars(raw) || is_unc_or_network_path(raw, Path::new(raw))
}

#[cfg(test)]
mod progress_identity_tests {
    use super::parse_progress_markdown;

    #[test]
    fn literal_none_is_a_task_and_active_work_id() {
        let raw = "# Progress\n## Tasks\n| id | status | impl_agent |\n|---|---|---|\n| none | in_progress | none |\n## Active dispatch\n| work_id | phase | subagent_id |\n|---|---|---|\n| none | none | agent |\n";
        let parsed = parse_progress_markdown(raw, false);
        assert!(
            parsed.malformed_reasons.is_empty(),
            "{:?}",
            parsed.malformed_reasons
        );
        assert_eq!(parsed.rows[0].id, "none");
        assert_eq!(parsed.rows[0].impl_agent, "");
        assert_eq!(parsed.active_table_rows[0].work_id, "none");
        assert_eq!(parsed.active_table_rows[0].phase, "");
    }

    #[test]
    fn parse_dispatch_file_preserves_trailing_whitespace_in_worker_root() {
        let tmp = crate::guard::test_support::TempDirGuard::new("dispatch-wr-space");
        let path = tmp.join("T001__a1.dispatch");
        let fp = "a".repeat(64);
        let body = format!(
            "schema=b3-dispatch-v1\nstate= active \ntask_id=T001\nagent_id=a1\ndispatch_plan_version=1\ndispatch_fingerprint={fp}\nmode=SHARED_DISJOINT_WRITES\nworker_root=/tmp/case \r\nbase_sha=none\nwrite_paths=src/a.rs\nread_paths=none\nstage=execution\nrecorded_at_utc=2026-12-01T00:00:00Z\nexit_outcome=none\nexited_at_utc=none\n"
        );
        std::fs::write(&path, body).unwrap();
        let rec = super::parse_dispatch_file(&path).unwrap();
        assert!(rec.state.is_active());
        assert_eq!(rec.worker_root, "/tmp/case ");

        let ws_path = tmp.join("T002__a1.dispatch");
        let ws_body = format!(
            "schema=b3-dispatch-v1\nstate=active\ntask_id=T002\nagent_id=a1\ndispatch_plan_version=1\ndispatch_fingerprint={fp}\nmode=SHARED_DISJOINT_WRITES\nworker_root=   \nbase_sha=none\nwrite_paths=src/a.rs\nread_paths=none\nstage=execution\nrecorded_at_utc=2026-12-01T00:00:00Z\nexit_outcome=none\nexited_at_utc=none\n"
        );
        std::fs::write(&ws_path, ws_body).unwrap();
        assert!(super::parse_dispatch_file(&ws_path).is_err());

        let cr_path = tmp.join("T003__a1.dispatch");
        let cr_body = format!(
            "schema=b3-dispatch-v1\nstate=active\ntask_id=T003\nagent_id=a1\ndispatch_plan_version=1\ndispatch_fingerprint={fp}\nmode=SHARED_DISJOINT_WRITES\nworker_root=/tmp/case \r\r\nbase_sha=none\nwrite_paths=src/a.rs\nread_paths=none\nstage=execution\nrecorded_at_utc=2026-12-01T00:00:00Z\nexit_outcome=none\nexited_at_utc=none\n"
        );
        std::fs::write(&cr_path, cr_body).unwrap();
        assert!(super::parse_dispatch_file(&cr_path).is_err());
    }

    #[test]
    fn exact_worker_root_path_and_safe_abs_preserve_exact_bytes() {
        let plain = super::exact_worker_root_path("/tmp/case");
        let trailing = super::exact_worker_root_path("/tmp/case ");
        assert_ne!(plain, trailing);
        assert!(trailing.ends_with("case "), "got '{trailing}'");
        #[cfg(not(windows))]
        {
            assert_eq!(super::exact_worker_root_path("/"), "/");
            assert_eq!(super::exact_worker_root_path("///"), "/");
        }
        #[cfg(windows)]
        {
            assert!(
                super::exact_worker_root_path("/").ends_with(":/"),
                "got '{}'",
                super::exact_worker_root_path("/")
            );
            assert_eq!(super::exact_worker_root_path("Z:///"), "Z:/");
            assert_eq!(super::exact_worker_root_path("Z:/"), "Z:/");
            assert_eq!(super::exact_worker_root_path("//?/"), "");
            assert_eq!(super::exact_worker_root_path(r"\\?\"), "");
            assert_eq!(
                super::exact_worker_root_path("//?/Z:/b3_nonexistent_test/case "),
                "Z:/b3_nonexistent_test/case "
            );
            assert_eq!(
                super::exact_worker_root_path(r"\\?\Z:\b3_nonexistent_test\case "),
                "Z:/b3_nonexistent_test/case "
            );
        }
        #[cfg(not(windows))]
        assert_eq!(
            super::exact_worker_root_path("/tmp/dir\\name "),
            "/tmp/dir\\name "
        );

        assert!(!super::is_safe_abs_worker_root(""));
        assert!(!super::is_safe_abs_worker_root("   "));
        assert!(!super::is_safe_abs_worker_root(" /tmp/case"));
        assert!(!super::is_safe_abs_worker_root("/tmp/case\t"));
        assert!(!super::is_safe_abs_worker_root("/tmp/case\r"));
    }

    #[test]
    fn read_current_pointer_preserves_trailing_whitespace() {
        let tmp = crate::guard::test_support::TempDirGuard::new("cur-ptr-ws");
        let ptr = tmp.join("current");
        std::fs::write(&ptr, "20261201-test\nworktree_root=/tmp/case \n").unwrap();
        let (run_id, wt_root) = super::read_current_pointer(&ptr).unwrap();
        assert_eq!(run_id, "20261201-test");
        assert_eq!(wt_root.as_deref(), Some("/tmp/case "));

        let ws_ptr = tmp.join("current-ws");
        std::fs::write(&ws_ptr, "20261201-test\nworktree_root=   \n").unwrap();
        let (_, wt_empty) = super::read_current_pointer(&ws_ptr).unwrap();
        assert_eq!(wt_empty, None);

        // Distinct worktree keys for trailing-space siblings and mismatched worktree_root guard.
        assert_ne!(
            super::worktree_key_for_wt(std::path::Path::new("/tmp/case")),
            super::worktree_key_for_wt(std::path::Path::new("/tmp/case "))
        );
        #[cfg(not(windows))]
        assert_ne!(
            super::worktree_key_for_wt(std::path::Path::new("/tmp/slash/leaf")),
            super::worktree_key_for_wt(std::path::Path::new(r"/tmp/slash\leaf"))
        );
        assert_eq!(
            super::read_current_run_id_for_wt(&ptr, std::path::Path::new("/tmp/case")),
            None,
            "mismatched worktree_root in pointer must not be claimed by sibling"
        );
        assert_eq!(
            super::read_current_run_id_for_wt(&ptr, std::path::Path::new("/tmp/case ")).as_deref(),
            Some("20261201-test")
        );
    }

    #[test]
    fn pr102_r4_phase_and_active_table_identity_validation() {
        use super::{
            active_table_identities_consistent, validate_task_phase_declarations,
            ParsedActiveTableRow, PhaseConsistencyError,
        };

        // Ship: missing, empty, duplicate consistent, conflicting, reordered, interspersed empty.
        assert_eq!(
            validate_task_phase_declarations(Some(""), [], [], false),
            Ok(None)
        );
        assert_eq!(
            validate_task_phase_declarations(Some(""), [], ["execution", "execution"], false),
            Ok(Some("execution"))
        );
        assert_eq!(
            validate_task_phase_declarations(
                Some(""),
                [],
                ["", "execution", "", "execution"],
                false
            ),
            Ok(Some("execution"))
        );
        assert_eq!(
            validate_task_phase_declarations(Some(""), [], ["execution", "review"], false),
            Err(PhaseConsistencyError::ContradictoryPhase)
        );
        assert_eq!(
            validate_task_phase_declarations(Some(""), [], ["review", "execution"], false),
            Err(PhaseConsistencyError::ContradictoryPhase)
        );
        assert_eq!(
            validate_task_phase_declarations(Some(""), ["execution"], ["", "review", ""], false),
            Err(PhaseConsistencyError::ContradictoryPhase)
        );

        // Research: valid case-insensitive matching, invalid stage wins regardless of order, conflict.
        assert_eq!(
            validate_task_phase_declarations(Some("c"), ["C"], ["", "c"], true),
            Ok(Some("c"))
        );
        assert_eq!(
            validate_task_phase_declarations(Some("C"), [], ["C", "G"], true),
            Err(PhaseConsistencyError::ContradictoryPhase)
        );
        assert_eq!(
            validate_task_phase_declarations(Some("C"), [], ["C", "Z"], true),
            Err(PhaseConsistencyError::InvalidResearchPhase)
        );
        assert_eq!(
            validate_task_phase_declarations(Some("C"), [], ["Z", "G"], true),
            Err(PhaseConsistencyError::InvalidResearchPhase)
        );
        assert_eq!(
            validate_task_phase_declarations(Some(""), [], ["C"], true),
            Err(PhaseConsistencyError::InvalidResearchPhase)
        );

        // Active table identity consistency (order-independent, ignores empty cells).
        let mk = |agent: &str, pv: &str, fp: &str| ParsedActiveTableRow {
            work_id: "T001".to_string(),
            phase: "execution".to_string(),
            subagent_id: agent.to_string(),
            dispatch_plan_version: pv.to_string(),
            dispatch_fingerprint: fp.to_string(),
            read_paths: Vec::new(),
            write_paths: Vec::new(),
        };
        let r1 = mk("w1", "1", &"a".repeat(64));
        let r_empty = mk("", "", "");
        let r_same = mk("w1", "1", &"a".repeat(64));
        let r_diff_agent = mk("w2", "1", &"a".repeat(64));
        let r_diff_pv = mk("w1", "2", &"a".repeat(64));
        let r_diff_fp = mk("w1", "1", &"b".repeat(64));
        assert!(active_table_identities_consistent(&[
            &r_empty, &r1, &r_same
        ]));
        assert!(!active_table_identities_consistent(&[&r1, &r_diff_agent]));
        assert!(!active_table_identities_consistent(&[&r_diff_pv, &r1]));
        assert!(!active_table_identities_consistent(&[
            &r1, &r_empty, &r_diff_fp
        ]));
    }

    #[test]
    fn pr102_r4_authorize_verify_write_target_binds_and_revalidates_leases() {
        use super::{
            authorize_verify_write_target_with_attempt, resolve_repo_state_root, worktree_key,
        };
        use crate::guard::test_support::{git_ok, init_test_repo, TempDirGuard};
        use std::fs;

        let (owner, _state) = init_test_repo("r4-lease-auth");
        fs::write(owner.join("a.rs"), "pub fn a() {}\n").unwrap();
        git_ok(&owner, &["add", "a.rs"]);
        git_ok(&owner, &["commit", "-m", "seed"]);
        let base = git_ok(&owner, &["rev-parse", "HEAD"]);
        let peer_parent = TempDirGuard::new("r4-lease-peer");
        let peer = peer_parent.path.join("peer");
        let peer_s = peer.to_string_lossy().into_owned();
        git_ok(&owner, &["worktree", "add", "-b", "feat/peer", &peer_s]);

        let state_root = resolve_repo_state_root(&owner).unwrap();
        let ns_dir = state_root.join("ship");
        let run_id = "20261221-0000-r4lease";
        let run_dir = ns_dir.join("runs").join(run_id);
        let disp_dir = run_dir.join("dispatches");
        let ev_dir = run_dir.join("evidence");
        fs::create_dir_all(ns_dir.join("current")).unwrap();
        fs::create_dir_all(&disp_dir).unwrap();
        fs::create_dir_all(&ev_dir).unwrap();
        let owner_norm = super::exact_worker_root_path(&owner.to_string_lossy());
        let peer_norm = super::exact_worker_root_path(&peer.to_string_lossy());
        fs::write(
            ns_dir.join("current").join(worktree_key(&owner)),
            format!("{run_id}\nworktree_root={owner_norm}\n"),
        )
        .unwrap();

        let fp1 = "a".repeat(64);
        let fp2 = "b".repeat(64);
        let receipt = ev_dir.join("T001.verify");
        let write_disp = |name: &str, state: &str, agent: &str, pv: &str, fp: &str| {
            let (exit_out, exited_ts) = if state == "exited" {
                ("completed", "2026-12-21T00:00:01Z")
            } else {
                ("none", "none")
            };
            fs::write(
                disp_dir.join(name),
                format!(
                    "schema=b3-dispatch-v1\nstate={state}\ntask_id=T001\nagent_id={agent}\ndispatch_plan_version={pv}\ndispatch_fingerprint={fp}\nmode=SHARED_DISJOINT_WRITES\nworker_root={peer_norm}\nbase_sha={base}\nwrite_paths=a.rs\nread_paths=none\nstage=execution\nrecorded_at_utc=2026-12-21T00:00:00Z\nexit_outcome={exit_out}\nexited_at_utc={exited_ts}\n"
                ),
            )
            .unwrap();
        };

        // Bind lease for peer worker w1.
        write_disp("t001__w1.dispatch", "active", "w1", "1", &fp1);
        let lease_w1 =
            authorize_verify_write_target_with_attempt(&peer, &receipt, Some("T001"), None, None)
                .expect("bind w1");
        // Valid unchanged revalidation succeeds.
        assert!(authorize_verify_write_target_with_attempt(
            &peer,
            &receipt,
            Some("T001"),
            None,
            Some(&lease_w1)
        )
        .is_ok());

        // Identical-fingerprint reassignment (w1 -> w2) fails bound revalidation.
        write_disp("t001__w1.dispatch", "exited", "w1", "1", &fp1);
        write_disp("t001__w2.dispatch", "active", "w2", "1", &fp1);
        assert!(
            authorize_verify_write_target_with_attempt(
                &peer,
                &receipt,
                Some("T001"),
                None,
                Some(&lease_w1)
            )
            .is_err(),
            "same-fp worker reassignment must fail bound lease"
        );

        // Bind w2, then changed-fingerprint reassignment (w2 -> w3) fails bound revalidation.
        let lease_w2 =
            authorize_verify_write_target_with_attempt(&peer, &receipt, Some("T001"), None, None)
                .expect("bind w2");
        write_disp("t001__w2.dispatch", "exited", "w2", "1", &fp1);
        write_disp("t001__w3.dispatch", "active", "w3", "2", &fp2);
        assert!(
            authorize_verify_write_target_with_attempt(
                &peer,
                &receipt,
                Some("T001"),
                None,
                Some(&lease_w2)
            )
            .is_err(),
            "changed-fp worker reassignment must fail bound lease"
        );

        // Parent lease cannot be revalidated as peer lease.
        let parent_lease =
            authorize_verify_write_target_with_attempt(&owner, &receipt, Some("T001"), None, None)
                .expect("parent");
        assert!(
            authorize_verify_write_target_with_attempt(
                &peer,
                &receipt,
                Some("T001"),
                None,
                Some(&parent_lease)
            )
            .is_err(),
            "parent->peer lease transition must fail"
        );

        // Legacy progress fallback (no dispatch history for T002) rejects reassignment.
        let t2_receipt = ev_dir.join("T002.verify");
        let write_legacy = |agent: &str, fp: &str| {
            fs::write(
                run_dir.join("progress.md"),
                format!(
                    "# Progress\n- run_id: {run_id}\n- run_status: IN_PROGRESS\n\n## Tasks\n| id | status | phase | mode | worker_root | task_base | scope | commit | verification | review | integration | task_spec_fingerprint | evidence_refs | impl_agent | dispatch_plan_version | dispatch_fingerprint |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n| T002 | in_progress | execution | SHARED_DISJOINT_WRITES | {peer_norm} | {base} | a.rs | none | pending | pending | pending | {fp} | none | {agent} | 1 | {fp} |\n"
                ),
            )
            .unwrap();
        };
        write_legacy("lw1", &fp1);
        let legacy_lease = authorize_verify_write_target_with_attempt(
            &peer,
            &t2_receipt,
            Some("T002"),
            None,
            None,
        )
        .expect("legacy bind lw1");
        assert!(authorize_verify_write_target_with_attempt(
            &peer,
            &t2_receipt,
            Some("T002"),
            None,
            Some(&legacy_lease)
        )
        .is_ok());
        write_legacy("lw2", &fp1);
        assert!(
            authorize_verify_write_target_with_attempt(
                &peer,
                &t2_receipt,
                Some("T002"),
                None,
                Some(&legacy_lease)
            )
            .is_err(),
            "legacy progress reassignment with identical fp must fail bound lease"
        );
    }

    #[test]
    fn pr102_r5_dispatch_paths_and_live_plan_fps() {
        use super::{
            active_table_identities_consistent, active_table_matches_dispatch,
            dispatch_paths_covered_by, dispatch_paths_equivalent, load_live_plan_task_fps,
            DispatchRecord, ParsedActiveTableRow,
        };
        use crate::guard::test_support::TempDirGuard;
        use std::fs;

        let s = |v: &str| v.to_string();
        assert!(dispatch_paths_covered_by(&[], &[], false));
        assert!(dispatch_paths_covered_by(
            &[s("src/a.rs")],
            &[s("src")],
            false
        ));
        assert!(!dispatch_paths_covered_by(
            &[s("src/ab.rs")],
            &[s("src/a.rs")],
            false
        ));
        assert!(!dispatch_paths_covered_by(
            &[s("../escape.rs")],
            &[s("src")],
            false
        ));
        assert!(!dispatch_paths_covered_by(
            &[s(".git/config")],
            &[s(".git/config")],
            false
        ));
        assert!(dispatch_paths_equivalent(
            &[s("src/b.rs"), s("src/a.rs")],
            &[s("src/a.rs"), s("src/b.rs"), s("src/a.rs")],
            false
        ));
        assert!(dispatch_paths_equivalent(
            &[s("src"), s("src/a.rs")],
            &[s("src")],
            false
        ));
        assert!(!dispatch_paths_equivalent(
            &[s("src")],
            &[s("src/a.rs")],
            false
        ));

        let mk_row = |reads: Vec<&str>, writes: Vec<&str>| ParsedActiveTableRow {
            work_id: s("T001"),
            phase: s("execution"),
            subagent_id: s("w1"),
            dispatch_plan_version: s("1"),
            dispatch_fingerprint: "a".repeat(64),
            read_paths: reads.into_iter().map(s).collect(),
            write_paths: writes.into_iter().map(s).collect(),
        };
        let r_normal = mk_row(vec!["src/r.rs"], vec!["src/a.rs", "src/b.rs"]);
        let r_reordered = mk_row(vec!["src/r.rs"], vec!["src/b.rs", "src/a.rs"]);
        let r_partial = mk_row(vec![], vec![]);
        let r_extra_write = mk_row(vec!["src/r.rs"], vec!["src/a.rs", "src/b.rs", "src/c.rs"]);
        let r_unsafe = mk_row(vec![], vec!["../escape.rs"]);
        assert!(active_table_identities_consistent(&[
            &r_normal,
            &r_partial,
            &r_reordered
        ]));
        assert!(!active_table_identities_consistent(&[
            &r_normal,
            &r_extra_write
        ]));
        assert!(!active_table_identities_consistent(&[&r_unsafe]));

        let rec = DispatchRecord {
            file_path: std::path::PathBuf::from("t001__w1.dispatch"),
            run_id: String::new(),
            attempt_seq: None,
            attempt_id: String::new(),
            state: super::DispatchState::Active,
            task_id: s("T001"),
            agent_id: s("w1"),
            dispatch_plan_version: s("1"),
            dispatch_fingerprint: "a".repeat(64),
            mode: super::DispatchMode::SharedDisjointWrites,
            worker_root: s("/tmp/wt"),
            base_sha: "0".repeat(40),
            write_paths: vec![s("src")],
            read_paths: vec![s("docs")],
            read_snapshot: None,
            stage: s("execution"),
            recorded_at_utc: s("2026-12-21T00:00:00Z"),
            exited_at_utc: s("none"),
        };
        assert!(active_table_matches_dispatch(
            &mk_row(vec!["docs/x.md", "src/a.rs"], vec!["src/a.rs"]),
            &rec,
            false
        ));
        assert!(!active_table_matches_dispatch(
            &mk_row(vec!["other/x.md"], vec!["src/a.rs"]),
            &rec,
            false
        ));
        assert!(!active_table_matches_dispatch(
            &mk_row(vec![], vec!["other/a.rs"]),
            &rec,
            false
        ));

        assert_eq!(
            super::EffectiveDispatchClaim::from_dispatch(&rec).read_paths,
            ["docs"]
        );
        let mut snapshot_record = rec.clone();
        snapshot_record.read_snapshot = Some(vec![s("docs"), s("inputs/edition.md")]);
        assert_eq!(
            super::EffectiveDispatchClaim::from_dispatch(&snapshot_record).read_paths,
            ["docs", "inputs/edition.md"]
        );

        let tmp = TempDirGuard::new("r5-live-fps");
        assert!(load_live_plan_task_fps(&tmp.path, false).unwrap().is_none());
        fs::write(
            tmp.path.join("master-plan.md"),
            "# Plan\n| id | title |\n|---|---|\n",
        )
        .unwrap();
        assert!(load_live_plan_task_fps(&tmp.path, false).unwrap().is_none());

        let rplan = "# Research Plan\n- plan_id: r5\n- version: 1\n\n## Claims\n- CLM1: claim\n\n## Units\n### U001\n- question: unit 1\n- stage: C\n- required_sources: S001\n- owned_files: docs/u1.md\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n\n### U002\n- question: unit 2\n- stage: C\n- owned_files: docs/u2.md\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n";
        fs::write(tmp.path.join("research-plan.md"), rplan).unwrap();
        fs::write(
            tmp.path.join("evidence-index.md"),
            "# Evidence Index\n\n## Sources\n| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |\n|---|---|---|---|---|\n| S001 | ref1 | src/s1.md | m1 | sha256 |\n",
        )
        .unwrap();
        let fps1 = load_live_plan_task_fps(&tmp.path, true).unwrap().unwrap();
        fs::write(
            tmp.path.join("evidence-index.md"),
            "# Evidence Index\n\n## Sources\n| source_id | exact_ref_and_edition | local_path | manifest_ref | freshness_conditions |\n|---|---|---|---|---|\n| S001 | ref2 | src/s1.md | m2 | sha256 |\n",
        )
        .unwrap();
        let fps2 = load_live_plan_task_fps(&tmp.path, true).unwrap().unwrap();
        assert_ne!(fps1.get("U001"), fps2.get("U001"));
        assert_eq!(fps1.get("U002"), fps2.get("U002"));

        // Duplicate task IDs fail closed.
        fs::write(
            tmp.path.join("research-plan.md"),
            format!("{rplan}\n### U001\n- title: dup\n- stage: C\n- scope: docs/u3.md\n- acceptance: ok\n- verification: echo ok\n"),
        )
        .unwrap();
        assert!(load_live_plan_task_fps(&tmp.path, true).is_err());

        // Review F2: case-insensitive checkpoint rejection and interior/trailing '.' rejection.
        assert!(!dispatch_paths_covered_by(
            &[s(".B3/ship/runs/r1/progress.md")],
            &[s("src")],
            false
        ));
        assert!(!dispatch_paths_covered_by(
            &[s(".b3/SHIP/state")],
            &[s("src")],
            false
        ));
        assert!(!dispatch_paths_covered_by(
            &[s("src/./a.rs")],
            &[s("src")],
            false
        ));
        assert!(!dispatch_paths_covered_by(
            &[s(".b3/./config.toml")],
            &[s("src")],
            false
        ));

        // Review F3: case_ins threading matches repo core.ignorecase semantics.
        let r_upper = mk_row(vec![], vec!["src/Foo.rs"]);
        let r_lower = mk_row(vec![], vec!["src/foo.rs"]);
        assert!(super::active_table_identities_consistent_ci(
            &[&r_upper, &r_lower],
            true
        ));
        assert!(!super::active_table_identities_consistent_ci(
            &[&r_upper, &r_lower],
            false
        ));
        let mut rec_case = rec.clone();
        rec_case.write_paths = vec![s("src/Foo.rs")];
        assert!(super::active_table_matches_dispatch_ci(
            &r_lower, &rec_case, false, true
        ));
        assert!(!super::active_table_matches_dispatch_ci(
            &r_lower, &rec_case, false, false
        ));

        // Review F4: stub research-plan.md shadowing master-plan.md in a ship run fails closed,
        // and malformed ## Tasks entries fail closed, while table-only stub remains Ok(None).
        let f4_dir = TempDirGuard::new("r5-f4-plan");
        fs::write(
            f4_dir.path.join("master-plan.md"),
            "# Master Plan\n\n## Tasks\n### T001\n- scope: src/a.rs\n- acceptance: ok\n- verification: echo ok\n",
        )
        .unwrap();
        fs::write(f4_dir.path.join("research-plan.md"), "# Empty\n").unwrap();
        assert!(load_live_plan_task_fps(&f4_dir.path, false).is_err());
        fs::remove_file(f4_dir.path.join("research-plan.md")).unwrap();
        fs::write(
            f4_dir.path.join("master-plan.md"),
            "# Master Plan\n\n## Tasks\n#### T001\n- scope: src/a.rs\n",
        )
        .unwrap();
        assert!(load_live_plan_task_fps(&f4_dir.path, false).is_err());
        fs::write(
            f4_dir.path.join("master-plan.md"),
            "# Master Plan\n\n## Tasks\n| id | title |\n|---|---|\n| T001 | ok |\n",
        )
        .unwrap();
        assert!(load_live_plan_task_fps(&f4_dir.path, false)
            .unwrap()
            .is_none());
    }

    #[test]
    fn sec3_parse_dispatch_file_rejects_corrupt_metadata_and_paths() {
        use crate::guard::test_support::TempDirGuard;
        use std::fs;
        let dir = TempDirGuard::new("sec3-disp-corrupt");
        let fp = "a".repeat(64);
        let good_sha = "b".repeat(40);
        let mk = |name: &str, body: &str| {
            let p = dir.path.join(name);
            fs::write(&p, body).unwrap();
            p
        };
        let base_fields = |extra: &str| {
            format!(
                "schema=b3-dispatch-v1\nstate=exited\ntask_id=T001\nagent_id=w1\n\
                 dispatch_plan_version=1\ndispatch_fingerprint={fp}\n\
                 mode=SHARED_DISJOINT_WRITES\nworker_root=/repo\n{extra}"
            )
        };
        assert!(super::parse_dispatch_file(&mk(
            "ok.dispatch",
            &base_fields(&format!(
                "base_sha={good_sha}\nwrite_paths=src/a.rs\nread_paths=src/b.rs\n\
                 recorded_at_utc=2026-01-01T00:00:00Z\nexit_outcome=completed\n\
                 exited_at_utc=2026-01-01T00:00:01Z\n"
            )),
        ))
        .is_ok());
        for (name, extra) in [
            (
                "bad_exit_ts.dispatch",
                "recorded_at_utc=2026-01-01T00:00:00Z\nexit_outcome=completed\nexited_at_utc=z\n",
            ),
            (
                "missing_exit_ts.dispatch",
                "recorded_at_utc=2026-01-01T00:00:00Z\nexit_outcome=completed\n",
            ),
            (
                "bad_rec_ts.dispatch",
                "recorded_at_utc=2026-99-01T00:00:00Z\nexited_at_utc=2026-01-01T00:00:01Z\n",
            ),
            (
                "bad_base.dispatch",
                "base_sha=nothex\nrecorded_at_utc=2026-01-01T00:00:00Z\nexited_at_utc=2026-01-01T00:00:01Z\n",
            ),
            (
                "bad_write.dispatch",
                "write_paths=../escape.rs\nrecorded_at_utc=2026-01-01T00:00:00Z\nexited_at_utc=2026-01-01T00:00:01Z\n",
            ),
            (
                "bad_read.dispatch",
                "read_paths=README:ads\nrecorded_at_utc=2026-01-01T00:00:00Z\nexited_at_utc=2026-01-01T00:00:01Z\n",
            ),
        ] {
            let err = super::parse_dispatch_file(&mk(name, &base_fields(extra))).unwrap_err();
            assert!(
                err.message.contains("DISPATCH_CORRUPT"),
                "{name}: {}",
                err.message
            );
        }
    }

    #[test]
    fn v293_prc_paths_typed_state_matrix() {
        use super::{
            DispatchExitOutcome, DispatchMode, DispatchState, IntegrationState,
            TaskCheckpointStatus, TaskReviewVerdict, TaskState,
        };

        // DispatchMode parsing & isolated check
        for (raw, expected) in [
            (
                "SHARED_DISJOINT_WRITES",
                Some(DispatchMode::SharedDisjointWrites),
            ),
            ("shared_read_only", Some(DispatchMode::SharedReadOnly)),
            ("ISOLATED_WRITES", Some(DispatchMode::IsolatedWrites)),
            ("bogus", None),
        ] {
            assert_eq!(DispatchMode::parse_ci(raw), expected, "mode={raw}");
        }
        assert!(DispatchMode::IsolatedWrites.is_isolated());
        assert!(!DispatchMode::SharedDisjointWrites.is_isolated());

        // DispatchState field parsing + invalid combinations
        assert_eq!(
            DispatchState::parse_record_fields("active", "", ""),
            Ok(DispatchState::Active)
        );
        assert!(DispatchState::parse_record_fields("active", "completed", "").is_err());
        assert!(DispatchState::parse_record_fields("active", "", "2026-01-01T00:00:00Z").is_err());
        assert!(DispatchState::parse_record_fields("exited", "completed", "").is_err());
        assert!(
            DispatchState::parse_record_fields("exited", "bogus", "2026-01-01T00:00:00Z").is_err()
        );
        assert!(DispatchState::parse_record_fields("unknown", "", "").is_err());
        for (wire, st) in [
            ("completed", DispatchState::Completed),
            ("failed", DispatchState::Failed),
            ("cancelled", DispatchState::Cancelled),
            ("rejected", DispatchState::Rejected),
        ] {
            let parsed =
                DispatchState::parse_record_fields("exited", wire, "2026-01-01T00:00:00Z").unwrap();
            assert_eq!(parsed, st);
            assert_eq!(st.wire_state(), "exited");
            assert_eq!(st.wire_exit_outcome(), wire);
        }

        // Exit transitions, supersession, write auth, and parent lease compatibility
        for outcome in [
            DispatchExitOutcome::Completed,
            DispatchExitOutcome::Failed,
            DispatchExitOutcome::Cancelled,
            DispatchExitOutcome::Rejected,
        ] {
            let next = DispatchState::Active.transition_exit(outcome).unwrap();
            assert!(!next.retains_worker_write_auth());
            assert_eq!(
                next.transition_exit(outcome),
                Err("DISPATCH_ALREADY_EXITED")
            );
        }
        assert!(DispatchState::Active.retains_worker_write_auth());
        assert!(DispatchState::Completed.is_usable_for_reuse_source());
        assert!(!DispatchState::Cancelled.is_usable_for_reuse_source());
        assert_eq!(
            DispatchState::Completed.with_superseded(Some(1), Some(2)),
            DispatchState::Superseded
        );
        assert_eq!(
            DispatchState::Active.with_superseded(Some(2), Some(2)),
            DispatchState::Active
        );
        assert!(DispatchState::parent_lease_compatible(
            DispatchState::Active,
            DispatchState::Completed
        ));
        assert!(!DispatchState::parent_lease_compatible(
            DispatchState::Active,
            DispatchState::Cancelled
        ));
        assert!(!DispatchState::parent_lease_compatible(
            DispatchState::Cancelled,
            DispatchState::Cancelled
        ));

        // TaskCheckpointStatus, IntegrationState, TaskReviewVerdict, TaskState
        for (raw, expected_ts, admits, needs_att, blocker) in [
            ("pending", TaskState::Pending, true, false, None),
            ("incomplete", TaskState::Incomplete, true, false, None),
            ("in_progress", TaskState::Running, true, false, None),
            ("verified", TaskState::Verified, true, false, None),
            ("completed", TaskState::Integrated, true, false, None),
            (
                "blocked",
                TaskState::Blocked,
                false,
                false,
                Some("CHECKPOINT_BLOCKED"),
            ),
            (
                "failed",
                TaskState::Failed,
                false,
                true,
                Some("CHECKPOINT_FAILED"),
            ),
            (
                "typo_done",
                TaskState::Failed,
                false,
                true,
                Some("CHECKPOINT_FAILED"),
            ),
            (
                "paused",
                TaskState::Failed,
                false,
                true,
                Some("CHECKPOINT_FAILED"),
            ),
        ] {
            let st = TaskCheckpointStatus::parse(raw);
            let ts = TaskState::from_checkpoint(&st, None);
            assert_eq!(ts, expected_ts, "status={raw}");
            assert_eq!(ts.admits_new_dispatch(), admits, "admits={raw}");
            assert_eq!(ts.needs_attention(), needs_att, "needs_att={raw}");
            assert_eq!(ts.checkpoint_blocker(), blocker, "blocker={raw}");
        }
        assert!(TaskCheckpointStatus::parse("incomplete").allows_active_dispatch());
        assert!(!TaskCheckpointStatus::parse("incomplete").allows_output_integration());
        assert!(!TaskCheckpointStatus::parse("incomplete").requires_review_evidence());
        let blank_int = IntegrationState::parse_cell("");
        let bogus_int = IntegrationState::parse_cell("bogus_int");
        assert_eq!(
            IntegrationState::invalid_for_status(&TaskCheckpointStatus::Pending, Some(&blank_int)),
            None
        );
        assert_eq!(
            IntegrationState::invalid_for_status(
                &TaskCheckpointStatus::Incomplete,
                Some(&blank_int)
            ),
            None
        );
        assert_eq!(
            IntegrationState::invalid_for_status(
                &TaskCheckpointStatus::Completed,
                Some(&blank_int)
            ),
            Some("")
        );
        assert_eq!(
            IntegrationState::invalid_for_status(&TaskCheckpointStatus::Pending, Some(&bogus_int)),
            Some("bogus_int")
        );
        assert_eq!(
            TaskState::from_checkpoint(&TaskCheckpointStatus::Pending, Some(&bogus_int)),
            TaskState::Failed
        );
        assert_eq!(
            TaskState::from_checkpoint(&TaskCheckpointStatus::Completed, Some(&blank_int)),
            TaskState::Failed
        );
        for (st, int_opt, exp_contra, exp_ts) in [
            (
                TaskCheckpointStatus::Incomplete,
                Some(IntegrationState::Integrated),
                true,
                TaskState::Failed,
            ),
            (
                TaskCheckpointStatus::Pending,
                Some(IntegrationState::OutputReady),
                true,
                TaskState::Failed,
            ),
            (
                TaskCheckpointStatus::InProgress,
                Some(IntegrationState::Integrated),
                true,
                TaskState::Failed,
            ),
            (
                TaskCheckpointStatus::Verified,
                Some(IntegrationState::Integrated),
                true,
                TaskState::Failed,
            ),
            (
                TaskCheckpointStatus::Blocked,
                Some(IntegrationState::OutputReady),
                true,
                TaskState::Blocked,
            ),
            (
                TaskCheckpointStatus::Incomplete,
                Some(IntegrationState::Pending),
                false,
                TaskState::Incomplete,
            ),
            (
                TaskCheckpointStatus::InProgress,
                Some(IntegrationState::OutputReady),
                false,
                TaskState::Running,
            ),
            (
                TaskCheckpointStatus::Verified,
                Some(IntegrationState::OutputReady),
                false,
                TaskState::OutputReady,
            ),
            (
                TaskCheckpointStatus::Completed,
                None,
                false,
                TaskState::Integrated,
            ),
        ] {
            assert_eq!(
                IntegrationState::is_contradictory_for_status(&st, int_opt.as_ref()),
                exp_contra,
                "contra st={st:?} int={int_opt:?}"
            );
            assert_eq!(
                TaskState::from_checkpoint(&st, int_opt.as_ref()),
                exp_ts,
                "ts st={st:?} int={int_opt:?}"
            );
        }
        assert!(matches!(
            TaskCheckpointStatus::parse("typo"),
            TaskCheckpointStatus::Unknown(_)
        ));
        assert!(TaskReviewVerdict::parse("PASS(SINGLE_AGENT_LIMIT)").is_single_agent_limit());
        assert!(!TaskReviewVerdict::parse("PASS").is_single_agent_limit());
        assert_eq!(
            TaskState::from_checkpoint_and_proof(
                &TaskCheckpointStatus::Completed,
                Some(&IntegrationState::OutputReady),
                true
            ),
            TaskState::Invalidated
        );
        assert!(TaskState::OutputReady
            .unlocks_dependents_in_mode(Some(DispatchMode::SharedDisjointWrites)));
        assert!(
            !TaskState::OutputReady.unlocks_dependents_in_mode(Some(DispatchMode::IsolatedWrites))
        );
        assert!(
            TaskState::Integrated.unlocks_dependents_in_mode(Some(DispatchMode::IsolatedWrites))
        );
    }

    #[test]
    fn v293_prd_md_table_cell_roundtrip_and_progress_duplicates() {
        use super::{escape_md_table_cell, read_header_run_status, split_md_table_cells};
        for raw in [
            "",
            "plain",
            "a | b",
            r"src\foo.rs",
            r"a\|b",
            r"a\\|b",
            "trail\\",
            r"\\server\share",
            r"C:\\Users\\dev\\file",
            r"regex \\d+\\s+",
            "日本語 | emoji",
            "|leading",
            "trailing|",
        ] {
            let row = format!("| {} | {} |", escape_md_table_cell(raw), "ok");
            let parsed = split_md_table_cells(&row).expect("non-separator row");
            assert_eq!(parsed.len(), 2, "raw={raw:?} row={row:?}");
            assert_eq!(parsed[0], raw, "raw={raw:?} row={row:?}");
            assert_eq!(parsed[1], "ok");
        }
        // F04: exact backslash-run-before-pipe encoding (non-pipe backslashes untouched).
        assert_eq!(
            escape_md_table_cell(r"src\foo.rs | bar"),
            r"src\foo.rs \| bar"
        );
        assert_eq!(escape_md_table_cell(r"a\|b"), r"a\\\|b");
        assert_eq!(escape_md_table_cell(r"\\server\share"), r"\\server\share");
        // Legacy unescaped consecutive backslashes (not before `|`) are preserved verbatim.
        for legacy_raw in [
            r"src\foo.rs",
            r"\\server\share",
            r"C:\\Users\\dev\\file",
            r"regex \\d+\\s+",
            "trail\\",
        ] {
            let legacy = split_md_table_cells(&format!("| {legacy_raw} | ok |")).unwrap();
            assert_eq!(legacy[0], legacy_raw, "legacy verbatim={legacy_raw:?}");
        }
        assert!(split_md_table_cells("| --- | :---: |").is_none());
        assert!(split_md_table_cells("| --- | :--- | ---: | :---: |").is_none());
        assert!(split_md_table_cells("| - | :- | -: | :-: |").is_none());
        for (bad_sep, exp_cells) in [
            ("| : | : |", vec![":", ":"]),
            ("| :: | :: |", vec!["::", "::"]),
            ("| -:- | -:- |", vec!["-:-", "-:-"]),
            ("| ::--- | ---:: |", vec!["::---", "---::"]),
        ] {
            let got = split_md_table_cells(bad_sep)
                .unwrap_or_else(|| panic!("invalid separator '{bad_sep}' must not return None"));
            assert_eq!(got, exp_cells, "bad_sep={bad_sep:?}");
        }

        // Empty-override duplicate run_status conflicts in both parsers.
        let dup_empty = "# Progress\n- run_status: PASS\n- run_status:\n\n## Tasks\n";
        assert!(read_header_run_status(dup_empty).is_err());
        let p = parse_progress_markdown(dup_empty, false);
        assert!(p
            .malformed_reasons
            .iter()
            .any(|r| r == "contradictory_header_run_status"));
        assert!(p.run_status.is_empty());

        // F07: mixed-case PASS/pass and pass/PASS canonicalize to identical "PASS" in both parsers.
        for status_lines in [
            "- run_status: PASS\n- run_status: pass\n",
            "- run_status: pass\n- run_status: PASS\n",
        ] {
            let doc = format!("# Progress\n{status_lines}");
            assert_eq!(
                read_header_run_status(&doc),
                Ok(Some("PASS".to_string())),
                "{status_lines:?}"
            );
            let parsed = parse_progress_markdown(&doc, false);
            assert!(parsed.malformed_reasons.is_empty(), "{status_lines:?}");
            assert_eq!(parsed.run_status, "PASS", "{status_lines:?}");
        }

        // Duplicate conflicting approach bullet flags malformed and clears scalar field.
        let dup_app =
            "# Progress\n## Approach\n### T001\n- readiness: READY\n- readiness: BLOCKED\n";
        let pa = parse_progress_markdown(dup_app, false);
        assert!(pa
            .malformed_reasons
            .iter()
            .any(|r| r == "contradictory_approach_T001_readiness"));
        assert!(pa.rows[0].readiness.is_empty());

        // Identical duplicates stay clean (including reordered approach path lists).
        let same = "# Progress\n- run_status: PASS\n- run_status: pass\n- initial_dirty_paths: [src/b.rs, src/a.rs]\n- initial_dirty_paths: [src/a.rs, src/b.rs]\n## Approach\n### T001\n- watched_paths: [src/b.rs, src/a.rs]\n- watched_paths: [src/a.rs, src/b.rs]\n";
        assert_eq!(read_header_run_status(same), Ok(Some("PASS".to_string())));
        assert!(parse_progress_markdown(same, false)
            .malformed_reasons
            .is_empty());

        // read_run_plan_scopes stays conservative on sibling validation errors, duplicate task IDs,
        // and valid research-ship plans referencing evidence-index.md claims.
        let rd = crate::guard::test_support::TempDirGuard::new("prd-plan-scopes");
        std::fs::write(
            rd.path.join("master-plan.md"),
            "# P\n- plan_id: p\n- version: 1\n## Tasks\n\
             ### T001\n- depends_on: []\n- scope: src/a.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n\
             ### T001\n- depends_on: []\n- scope: src/a2.rs\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n\
             ### T002\n- scope: src/b.rs\n",
        )
        .unwrap();
        let scopes = super::read_run_plan_scopes(&rd.path);
        assert_eq!(
            scopes.get("T001").unwrap(),
            &vec!["src/a.rs".to_string(), "src/a2.rs".to_string()]
        );
        assert_eq!(scopes.get("T002").unwrap(), &vec!["src/b.rs".to_string()]);
        std::fs::remove_file(rd.path.join("master-plan.md")).unwrap();
        std::fs::write(
            rd.path.join("research-plan.md"),
            "# Research Plan: R\n- plan_id: r\n- version: 1\n## Units\n\
             ### U001\n- depends_on: []\n- claims: CLM-1\n- owned_files: docs/u1.md\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n\
             ### U002\n- depends_on: [CLM-1@C:output_ready]\n- owned_files: docs/u2.md\n- acceptance_criteria:\n  - AC1: ok\n- verification: echo ok\n",
        )
        .unwrap();
        std::fs::write(
            rd.path.join("evidence-index.md"),
            "## Claims\n| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |\n|---|---|---|---|---|---|---|---|\n| CLM-1 | U001 | primary | S1 | [] | ok | AGREED | low |\n",
        )
        .unwrap();
        let rscopes = super::read_run_plan_scopes(&rd.path);
        assert_eq!(
            rscopes.get("U001").unwrap(),
            &vec!["docs/u1.md".to_string()]
        );
        assert_eq!(
            rscopes.get("U002").unwrap(),
            &vec!["docs/u2.md".to_string()]
        );
    }
}
