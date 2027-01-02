use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::fs::{
    expand_windows_long_existing_prefix, has_control_chars, is_reparse_or_symlink_meta,
    is_unc_or_network_path, normalize_path_value, paths_equal_fs, resolve_safe_repo_write_path,
    strip_unsafe_control_chars,
};
use crate::guard::evidence::ManifestInspection;
use crate::guard::paths::{
    artifact_leaf_owner_match, display_clean, filter_safe_rel_paths, read_run_task_ids,
    ParsedProgress, ParsedProgressRow,
};
use crate::guard::plan::{CanonicalPlan, InvalidationReport, PlanKind, PlanTask};
use crate::guard::push_unique_str;
use crate::guard::worktree::{format_worktree_health_report, WorktreeHealthReport};
use crate::json::JsonValue;

/// Per-inspection, in-memory index of `<run_dir>/evidence` and lazily read parent directories.
/// Eliminates repeated `fs::read_dir` calls across tasks during `run-check` and packet generation
/// without introducing persistent state or cross-run caching.
#[derive(Debug, Default)]
pub(crate) struct EvidenceDirIndex {
    dir_entries: HashMap<PathBuf, std::collections::HashSet<String>>,
    ev_exact: HashMap<String, PathBuf>,
    ev_files: Vec<(String, PathBuf)>,
    ev_incomplete: bool,
    known_ids: Vec<String>,
    case_insensitive: bool,
}

impl EvidenceDirIndex {
    pub(crate) fn for_run_dir(run_dir: &Path) -> Self {
        let case_insensitive = cfg!(any(windows, target_os = "macos"))
            || crate::git::test_repo_case_insensitive(run_dir);
        match read_run_task_ids(run_dir) {
            Ok(ids) => Self::from_known_ids(run_dir, ids, case_insensitive),
            Err(_) => Self {
                case_insensitive,
                ev_incomplete: true,
                ..Self::default()
            },
        }
    }

    pub(crate) fn from_known_ids(
        run_dir: &Path,
        known_ids: Vec<String>,
        case_insensitive: bool,
    ) -> Self {
        let mut idx = Self {
            known_ids,
            case_insensitive: cfg!(any(windows, target_os = "macos")) || case_insensitive,
            ..Self::default()
        };
        let ev_dir = run_dir.join("evidence");
        let ev_ok = fs::symlink_metadata(&ev_dir)
            .is_ok_and(|m| !is_reparse_or_symlink_meta(&m) && m.is_dir());
        if ev_ok {
            match fs::read_dir(&ev_dir) {
                Ok(rd) => {
                    let mut names = std::collections::HashSet::new();
                    let mut incomplete = false;
                    for ent_res in rd {
                        let Ok(ent) = ent_res else {
                            incomplete = true;
                            break;
                        };
                        let p = ent.path();
                        if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                            let name_s = name.to_string();
                            names.insert(name_s.clone());
                            let name_low = name_s.to_ascii_lowercase();
                            if (name_low.ends_with(".verify") || name_low.ends_with(".receipt"))
                                && fs::symlink_metadata(&p)
                                    .is_ok_and(|m| !is_reparse_or_symlink_meta(&m) && m.is_file())
                            {
                                idx.ev_exact.insert(name_s.clone(), p.clone());
                                idx.ev_files.push((name_s, p));
                            }
                        }
                    }
                    if incomplete {
                        idx.ev_incomplete = true;
                        idx.ev_exact.clear();
                        idx.ev_files.clear();
                    } else {
                        idx.ev_files.sort_by(|a, b| a.1.cmp(&b.1));
                        idx.dir_entries.insert(ev_dir, names);
                    }
                }
                Err(_) => {
                    idx.ev_incomplete = true;
                }
            }
        }
        idx
    }

    fn path_matches_exact_case(&mut self, run_dir: &Path, full: &Path) -> bool {
        let canon_run = expand_windows_long_existing_prefix(run_dir);
        let mut cur = full;
        loop {
            let (Some(parent), Some(target)) =
                (cur.parent(), cur.file_name().and_then(|n| n.to_str()))
            else {
                return false;
            };
            let entries = match self.dir_entries.get(parent) {
                Some(cached) => cached,
                None => {
                    let Ok(rd) = fs::read_dir(parent) else {
                        return false;
                    };
                    let mut set = std::collections::HashSet::new();
                    for ent_res in rd {
                        let Ok(ent) = ent_res else {
                            return false;
                        };
                        if let Ok(name) = ent.file_name().into_string() {
                            set.insert(name);
                        }
                    }
                    self.dir_entries.entry(parent.to_path_buf()).or_insert(set)
                }
            };
            if !entries.contains(target) {
                return false;
            }
            if parent == run_dir || expand_windows_long_existing_prefix(parent) == canon_run {
                return true;
            }
            cur = parent;
        }
    }

    pub(crate) fn find_task_receipt_candidate(
        &mut self,
        run_dir: &Path,
        row: Option<&ParsedProgressRow>,
        tid: &str,
    ) -> Option<PathBuf> {
        if let Some(r) = row {
            for cand in std::iter::once(r.verification.as_str())
                .chain(r.evidence_refs.iter().map(String::as_str))
            {
                let t = cand.trim();
                let t_low = t.to_ascii_lowercase();
                if (t_low.ends_with(".verify") || t_low.ends_with(".receipt"))
                    && !has_control_chars(t)
                    && !is_unc_or_network_path(t, Path::new(t))
                {
                    if let Some((full, _)) = resolve_safe_repo_write_path(run_dir, t) {
                        if fs::symlink_metadata(&full)
                            .is_ok_and(|m| !is_reparse_or_symlink_meta(&m) && m.is_file())
                            && self.path_matches_exact_case(run_dir, &full)
                        {
                            return Some(full);
                        }
                    }
                }
            }
        }
        if self.ev_incomplete {
            return None;
        }
        // Exact on-disk filename lookup prevents case-insensitive FS matches (e.g. `t1.verify` for `T1`)
        // and prioritizes `{tid}.verify`, then `{tid}.receipt`, ahead of suffix/prefix fallback.
        for exact_name in [format!("{tid}.verify"), format!("{tid}.receipt")] {
            if let Some(p) = self.ev_exact.get(&exact_name) {
                return Some(p.clone());
            }
        }
        // Check exact `{tid}` stem with ASCII case-insensitive extension before prefix/suffix
        // fallback so `T2.VERIFY` is not shadowed by `T2-a.verify` (`'-'` < `'.'`).
        for ext in [".verify", ".receipt"] {
            if let Some((_, p)) = self.ev_files.iter().find(|(name, _)| {
                name.len().checked_sub(ext.len()).is_some_and(|pos| {
                    name.get(..pos) == Some(tid)
                        && name.get(pos..).is_some_and(|s| s.eq_ignore_ascii_case(ext))
                })
            }) {
                return Some(p.clone());
            }
        }
        self.ev_files
            .iter()
            .find(|(name, _)| {
                artifact_leaf_owner_match(name, tid, &self.known_ids, self.case_insensitive)
            })
            .map(|(_, p)| p.clone())
    }
}

pub(crate) fn is_absent_source_token(raw: &str) -> bool {
    let t = raw.trim();
    t.is_empty()
        || t.eq_ignore_ascii_case("none")
        || t.eq_ignore_ascii_case("n/a")
        || t.eq_ignore_ascii_case("na")
        || t == "-"
}

pub(crate) fn collect_required_sources(plan: &CanonicalPlan, task: &PlanTask) -> Vec<String> {
    let mut out = Vec::new();
    for s in &task.sources {
        let t = s.trim();
        if !is_absent_source_token(t) {
            push_unique_str(&mut out, t.to_string());
        }
    }
    for cl in &plan.claims {
        if cl.unit == task.id || task.claims.contains(&cl.claim_id) {
            let sid = cl.source_id.trim();
            if !is_absent_source_token(sid) {
                push_unique_str(&mut out, sid.to_string());
            }
        }
    }
    out
}

pub(crate) fn resolve_research_source_manifest(
    plan: &CanonicalPlan,
    run_dir: &Path,
    sid: &str,
) -> Option<String> {
    let src = plan.sources.iter().find(|s| s.source_id == sid)?;
    let mr = src.manifest_ref.trim();
    if mr.is_empty()
        || mr.eq_ignore_ascii_case("none")
        || mr.eq_ignore_ascii_case("tbd")
        || has_control_chars(mr)
        || is_unc_or_network_path(mr, Path::new(mr))
    {
        return None;
    }
    let (full, _) = if Path::new(mr).is_absolute() {
        resolve_safe_repo_write_path(run_dir, mr)?
    } else {
        let j_str = display_clean(&run_dir.join(mr));
        resolve_safe_repo_write_path(run_dir, &j_str)?
    };
    Some(display_clean(&full))
}

pub(crate) fn or_none(raw: &str) -> &str {
    if raw.is_empty() {
        "none"
    } else {
        raw
    }
}

pub(crate) fn join_or_none(v: &[String]) -> String {
    if v.is_empty() {
        "none".to_string()
    } else {
        sanitize_line_val(&v.join(","))
    }
}

pub(crate) fn json_obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
    JsonValue::obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

pub(crate) fn json_arr(items: &[String]) -> JsonValue {
    JsonValue::Array(items.iter().map(JsonValue::str).collect())
}

fn json_str_map(map: &BTreeMap<String, String>) -> JsonValue {
    json_obj(
        map.iter()
            .map(|(k, v)| (k.as_str(), JsonValue::str(v)))
            .collect(),
    )
}

/// Options for `b3 guard run-check`.
#[derive(Debug, Clone, Default)]
pub struct RunCheckOptions<'a> {
    pub repo_root: &'a str,
    pub namespace: &'a str,
    pub run_id: &'a str,
    pub baseline_plan_path: &'a str,
    pub baseline_evidence_index_path: &'a str,
    pub changed_tasks_csv: &'a str,
    pub changed_reqs_csv: &'a str,
    pub changed_contracts_csv: &'a str,
    pub changed_sources_csv: &'a str,
    pub changed_claims_csv: &'a str,
    pub changed_paths_csv: &'a str,
    pub host_workers: &'a str,
    pub accept_result: &'a str,
    pub packet: &'a str,
    pub include_worktrees: bool,
    pub include_logs: bool,
    pub resume_packet: bool,
    pub ignore_dirty_paths: &'a str,
    pub format: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HostWorkerState {
    Running,
    Exited,
    Failed,
    Unavailable,
}

impl HostWorkerState {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Running => "HOST_RUNNING",
            Self::Exited => "HOST_EXITED",
            Self::Failed => "HOST_FAILED",
            Self::Unavailable => "HOST_STATUS_UNAVAILABLE",
        }
    }
}

pub(crate) fn sanitize_line_val(raw: &str) -> String {
    strip_unsafe_control_chars(raw)
        .replace(['\r', '\n'], " ")
        .trim()
        .to_string()
}

pub(crate) fn sanitize_compact_field(raw: &str) -> String {
    sanitize_line_val(raw).replace(['|', '\t'], " ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReservationClassification {
    ActiveValid,
    UnaffectedActiveAcrossBump,
    AwaitingHostExitRecord,
    HostFailedAwaitingExit,
    StaleActiveWriter,
    ProgressActiveNoDispatchFile,
    StaleProgressActiveWriter,
    ActiveTableReservation,
}

impl ReservationClassification {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ActiveValid => "ACTIVE_VALID",
            Self::UnaffectedActiveAcrossBump => "UNAFFECTED_ACTIVE_ACROSS_BUMP",
            Self::AwaitingHostExitRecord => "AWAITING_HOST_EXIT_RECORD",
            Self::HostFailedAwaitingExit => "HOST_FAILED_AWAITING_EXIT",
            Self::StaleActiveWriter => "STALE_ACTIVE_WRITER",
            Self::ProgressActiveNoDispatchFile => "PROGRESS_ACTIVE_NO_DISPATCH_FILE",
            Self::StaleProgressActiveWriter => "STALE_PROGRESS_ACTIVE_WRITER",
            Self::ActiveTableReservation => "ACTIVE_TABLE_RESERVATION",
        }
    }

    pub(crate) fn is_authorized_active(self) -> bool {
        matches!(self, Self::ActiveValid | Self::UnaffectedActiveAcrossBump)
    }

    pub(crate) fn is_unhealthy(self) -> bool {
        matches!(
            self,
            Self::HostFailedAwaitingExit
                | Self::StaleActiveWriter
                | Self::StaleProgressActiveWriter
                | Self::ProgressActiveNoDispatchFile
        )
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ReservationSummary {
    pub(crate) task_id: String,
    pub(crate) agent_id: String,
    pub(crate) attempt_seq: Option<u64>,
    pub(crate) attempt_id: String,
    pub(crate) mode: String,
    pub(crate) worker_root: String,
    pub(crate) dispatch_plan_version: String,
    pub(crate) dispatch_fingerprint: String,
    pub(crate) host_state: HostWorkerState,
    pub(crate) classification: ReservationClassification,
    pub(crate) write_paths: Vec<String>,
    pub(crate) read_paths: Vec<String>,
    pub(crate) dispatch_read_paths: Vec<String>,
    pub(crate) from_dispatch_file: bool,
}

impl ReservationSummary {
    pub(crate) fn is_authorized_active(&self) -> bool {
        self.from_dispatch_file && self.classification.is_authorized_active()
    }
}

pub(crate) fn claim_ids_for_units(
    plan: &CanonicalPlan,
    unit_ids: &HashSet<&str>,
) -> HashSet<String> {
    let mut out = HashSet::new();
    for t in &plan.tasks {
        if unit_ids.contains(t.id.as_str()) {
            out.extend(t.claims.iter().cloned());
        }
    }
    for c in &plan.claims {
        if unit_ids.contains(c.unit.as_str()) {
            out.insert(c.claim_id.clone());
        }
    }
    out
}

pub(crate) fn build_claim_to_unit_map(plan: &CanonicalPlan) -> HashMap<&str, &str> {
    let mut map = HashMap::new();
    for t in &plan.tasks {
        for cid in &t.claims {
            if !cid.is_empty() {
                map.insert(cid.as_str(), t.id.as_str());
            }
        }
    }
    for c in &plan.claims {
        if !c.unit.is_empty() {
            map.insert(c.claim_id.as_str(), c.unit.as_str());
        }
    }
    map
}

pub(crate) fn collect_direct_prereq_units(
    plan: &CanonicalPlan,
    task: &PlanTask,
    claim_to_unit: &HashMap<&str, &str>,
) -> Vec<String> {
    let mut out = Vec::new();
    for edge in &task.depends_on {
        let u = claim_to_unit
            .get(edge.target_id.as_str())
            .copied()
            .unwrap_or(edge.target_id.as_str());
        if !u.is_empty() && u != task.id {
            push_unique_str(&mut out, u.to_string());
        }
    }
    for cl in &plan.claims {
        if cl.unit == task.id || task.claims.contains(&cl.claim_id) {
            for dep_cid in &cl.depends_on_claims {
                if let Some(&u) = claim_to_unit.get(dep_cid.as_str()) {
                    if !u.is_empty() && u != task.id {
                        push_unique_str(&mut out, u.to_string());
                    }
                }
            }
        }
    }
    out
}

pub(crate) fn collect_packet_task_closure(plan: &CanonicalPlan, root_id: &str) -> HashSet<String> {
    let claim_to_unit = build_claim_to_unit_map(plan);
    let mut visited = HashSet::new();
    let mut stack = vec![root_id.to_string()];
    while let Some(tid) = stack.pop() {
        if !visited.insert(tid.clone()) {
            continue;
        }
        if let Some(task) = plan.tasks.iter().find(|t| t.id == tid) {
            stack.extend(collect_direct_prereq_units(plan, task, &claim_to_unit));
            for oa in &task.order_after {
                stack.push(oa.clone());
            }
        }
    }
    visited
}

pub(crate) fn proven_output_status<'a>(proven: &'a [String], task_id: &str) -> Option<&'a str> {
    let prefix = format!("{task_id}=");
    for entry in proven {
        if let Some(rhs) = entry.strip_prefix(&prefix) {
            return Some(rhs.rsplit(':').next().unwrap_or(rhs));
        }
    }
    None
}

pub(crate) fn join_reservation_paths(reservations: &[ReservationSummary], writes: bool) -> String {
    let parts: Vec<String> = reservations
        .iter()
        .filter_map(|r| {
            if writes {
                let spec = if r.write_paths.is_empty() {
                    "none".to_string()
                } else {
                    r.write_paths.join(",")
                };
                Some(format!("{}={spec}", r.task_id))
            } else if r.read_paths.is_empty() {
                None
            } else {
                Some(format!("{}={}", r.task_id, r.read_paths.join(",")))
            }
        })
        .collect();
    if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join(";")
    }
}

#[derive(Default)]
pub(crate) struct EvidenceSets {
    pub(crate) valid: Vec<String>,
    pub(crate) stale: Vec<String>,
    pub(crate) missing: Vec<String>,
    pub(crate) failed: Vec<String>,
    pub(crate) unproven: Vec<String>,
    pub(crate) log_excerpts: BTreeMap<String, String>,
    pub(crate) manifest_results: BTreeMap<String, ManifestInspection>,
    pub(crate) source_status: BTreeMap<String, String>,
    pub(crate) manifest_counts: (usize, usize, usize),
}

pub(crate) struct DagReconcileOutcome {
    pub(crate) inv: InvalidationReport,
    pub(crate) affected_transitive_deps: Vec<String>,
    pub(crate) eligible_candidates: Vec<String>,
    pub(crate) blocked_tasks: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum IntegrationPrereq {
    Integrate { task_id: String, sha: String },
    MarkIntegrated { task_id: String },
    CommitShared { task_id: String },
}

impl IntegrationPrereq {
    pub(crate) fn task_id(&self) -> &str {
        match self {
            Self::Integrate { task_id, .. }
            | Self::MarkIntegrated { task_id }
            | Self::CommitShared { task_id } => task_id.as_str(),
        }
    }

    pub(crate) fn as_wire_string(&self) -> String {
        match self {
            Self::Integrate { task_id, sha } => format!("integrate:{task_id}:{sha}"),
            Self::MarkIntegrated { task_id } => format!("mark_integrated:{task_id}"),
            Self::CommitShared { task_id } => format!("commit_shared:{task_id}"),
        }
    }
}

pub(crate) struct TaskProofOutcome {
    pub(crate) task_fps: BTreeMap<String, String>,
    pub(crate) changed_task_ids: BTreeSet<String>,
    pub(crate) valid_completed_work: Vec<String>,
    pub(crate) stale_or_unproven_work: Vec<String>,
    pub(crate) proven_verified_outputs: Vec<String>,
    pub(crate) unintegrated_tasks: Vec<String>,
    pub(crate) integration_prereqs: Vec<IntegrationPrereq>,
    pub(crate) uncommitted_shared_outputs: BTreeMap<String, Vec<String>>,
    pub(crate) next_checks: Vec<String>,
}

impl TaskProofOutcome {
    pub(crate) fn prune_tasks(&mut self, task_ids: &HashSet<&str>) {
        if task_ids.is_empty() {
            return;
        }
        self.valid_completed_work
            .retain(|id| !task_ids.contains(id.as_str()));
        self.proven_verified_outputs.retain(|entry| {
            let tid = entry.split('=').next().unwrap_or("");
            !task_ids.contains(tid)
        });
        self.unintegrated_tasks
            .retain(|id| !task_ids.contains(id.as_str()));
        self.integration_prereqs
            .retain(|prereq| !task_ids.contains(prereq.task_id()));
        self.uncommitted_shared_outputs
            .retain(|id, _| !task_ids.contains(id.as_str()));
    }
}

pub(crate) struct RunState {
    pub(crate) wt_root: PathBuf,
    pub(crate) run_dir: PathBuf,
    pub(crate) run_id: String,
    pub(crate) live_head: String,
    pub(crate) case_insensitive: bool,
    pub(crate) snapshot_stable: bool,
    pub(crate) ownership_status: String,
    pub(crate) can_adopt: bool,
    pub(crate) plan: CanonicalPlan,
    pub(crate) progress: ParsedProgress,
    pub(crate) reservations: Vec<ReservationSummary>,
    pub(crate) proofs: TaskProofOutcome,
    pub(crate) dag: DagReconcileOutcome,
    pub(crate) ev: EvidenceSets,
    pub(crate) historical_artifacts: Vec<String>,
    pub(crate) identity_blockers: Vec<String>,
    pub(crate) malformed_reasons: Vec<String>,
    pub(crate) open_findings: Vec<String>,
    pub(crate) wt_report: WorktreeHealthReport,
    pub(crate) has_unexpected_primary_dirty: bool,
    pub(crate) accept_decision: Option<Result<(), String>>,
    pub(crate) research_state: &'static str,
    pub(crate) engineering_state: &'static str,
    pub(crate) editorial_authority_state: &'static str,
    pub(crate) release_state: &'static str,
    pub(crate) merge_state: String,
    pub(crate) header_tag: &'static str,
    pub(crate) exit_code: i32,
}

fn render_blocked_tasks_json(blocked: &[(String, String)]) -> JsonValue {
    JsonValue::Array(
        blocked
            .iter()
            .map(|(id, r)| {
                json_obj(vec![
                    ("id", JsonValue::str(id)),
                    ("reason", JsonValue::str(r)),
                ])
            })
            .collect(),
    )
}

fn render_reservation_json(r: &ReservationSummary, include_paths: bool) -> JsonValue {
    let s = |v: &str| JsonValue::str(v);
    let mut fields = vec![
        ("task_id", s(&r.task_id)),
        ("agent_id", s(&r.agent_id)),
        ("mode", s(&r.mode)),
        ("worker_root", s(&r.worker_root)),
        ("dispatch_plan_version", s(&r.dispatch_plan_version)),
        ("dispatch_fingerprint", s(&r.dispatch_fingerprint)),
        ("host_status", s(r.host_state.as_str())),
        ("classification", s(r.classification.as_str())),
    ];
    if let Some(seq) = r.attempt_seq {
        fields.push(("attempt_seq", JsonValue::num_u64(seq)));
        if !r.attempt_id.is_empty() {
            fields.push(("attempt_id", s(&r.attempt_id)));
        }
    }
    if include_paths {
        fields.push(("write_paths", json_arr(&r.write_paths)));
        fields.push(("read_paths", json_arr(&r.read_paths)));
    }
    json_obj(fields)
}

pub(crate) fn render_run_report(
    st: &RunState,
    opts: &RunCheckOptions<'_>,
    fmt: &str,
) -> (String, i32) {
    let active_specs = join_reservation_paths(&st.reservations, true);
    let active_reads = join_reservation_paths(&st.reservations, false);
    if fmt.eq_ignore_ascii_case("json") {
        let s = |v: &str| JsonValue::str(v);
        let b = JsonValue::Bool;
        let mut root_fields = vec![
            ("status", s(st.header_tag)),
            ("run_id", s(&st.run_id)),
            ("namespace", s(st.plan.kind.as_str())),
            ("plan_version", s(&st.plan.version)),
            ("live_head", s(&st.live_head)),
            ("snapshot_stable", b(st.snapshot_stable)),
            ("ownership_status", s(&st.ownership_status)),
            ("can_adopt", b(st.can_adopt)),
            (
                "governance",
                json_obj(vec![
                    ("research", s(st.research_state)),
                    ("engineering", s(st.engineering_state)),
                    ("editorial_authority", s(st.editorial_authority_state)),
                    ("release", s(st.release_state)),
                    ("merge", s(&st.merge_state)),
                    ("runtime", s("NOT_VERIFIED")),
                    ("deployment", s("NOT_VERIFIED")),
                ]),
            ),
            (
                "valid_completed_work",
                json_arr(&st.proofs.valid_completed_work),
            ),
            (
                "stale_or_unproven_work",
                json_arr(&st.proofs.stale_or_unproven_work),
            ),
            (
                "affected_transitive_deps",
                json_arr(&st.dag.affected_transitive_deps),
            ),
            ("eligible_candidates", json_arr(&st.dag.eligible_candidates)),
            (
                "blocked_tasks",
                render_blocked_tasks_json(&st.dag.blocked_tasks),
            ),
            (
                "active_reservations",
                JsonValue::Array(
                    st.reservations
                        .iter()
                        .map(|r| render_reservation_json(r, false))
                        .collect(),
                ),
            ),
            ("active_specs", JsonValue::String(active_specs)),
            ("active_reads", JsonValue::String(active_reads)),
            (
                "evidence",
                json_obj(vec![
                    ("valid", json_arr(&st.ev.valid)),
                    ("stale", json_arr(&st.ev.stale)),
                    ("missing", json_arr(&st.ev.missing)),
                    ("failed", json_arr(&st.ev.failed)),
                    ("unproven", json_arr(&st.ev.unproven)),
                ]),
            ),
            ("historical_artifacts", json_arr(&st.historical_artifacts)),
            (
                "integration_prereqs",
                json_arr(
                    &st.proofs
                        .integration_prereqs
                        .iter()
                        .map(IntegrationPrereq::as_wire_string)
                        .collect::<Vec<_>>(),
                ),
            ),
            ("next_checks", json_arr(&st.proofs.next_checks)),
            ("identity_blockers", json_arr(&st.identity_blockers)),
            ("malformed_reasons", json_arr(&st.malformed_reasons)),
            ("progress_blockers", json_arr(&st.progress.blockers)),
            (
                "open_findings",
                json_obj(vec![
                    ("count", JsonValue::num_u64(st.open_findings.len() as u64)),
                    ("summaries", json_arr(&st.open_findings)),
                ]),
            ),
            (
                "worktrees",
                JsonValue::Array(
                    st.wt_report
                        .entries
                        .iter()
                        .map(|w| {
                            json_obj(vec![
                                ("root", s(&w.root)),
                                ("class", s(w.class.as_str())),
                                ("cleanup_candidate", b(w.cleanup_candidate)),
                                ("is_dirty", b(w.is_dirty)),
                                ("integrated_into_parent", b(w.integrated_into_parent)),
                                ("owners", json_arr(&w.owner_tasks)),
                                ("reasons", json_arr(&w.reasons)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ];
        if let Some(ref dec) = st.accept_decision {
            let v = match dec {
                Ok(()) => "RESULT_ACCEPT".to_string(),
                Err(r) => format!("RESULT_REJECT:{r}"),
            };
            root_fields.push(("result_acceptance", JsonValue::String(v)));
        }
        if opts.include_logs && !st.ev.log_excerpts.is_empty() {
            root_fields.push(("log_excerpts", json_str_map(&st.ev.log_excerpts)));
        }
        return (json_obj(root_fields).to_json_string(), st.exit_code);
    }

    let mut lines = vec![
        format!(
            "{}: run={} ns={} plan_v={} head={} ownership={} can_adopt={} snapshot_stable={}",
            st.header_tag,
            sanitize_line_val(&st.run_id),
            st.plan.kind.as_str(),
            sanitize_line_val(&st.plan.version),
            sanitize_line_val(&st.live_head),
            sanitize_line_val(&st.ownership_status),
            st.can_adopt,
            st.snapshot_stable
        ),
        format!(
            "states=research:{}|engineering:{}|editorial:{}|release:{}|merge:{}|runtime:NOT_VERIFIED|deployment:NOT_VERIFIED",
            st.research_state,
            st.engineering_state,
            st.editorial_authority_state,
            st.release_state,
            sanitize_line_val(&st.merge_state)
        ),
        format!("valid_completed={}", join_or_none(&st.proofs.valid_completed_work)),
        format!(
            "stale_or_unproven={}",
            join_or_none(&st.proofs.stale_or_unproven_work)
        ),
        format!(
            "affected_transitive={}",
            join_or_none(&st.dag.affected_transitive_deps)
        ),
        format!("eligible={}", join_or_none(&st.dag.eligible_candidates)),
        format!("active_specs={}", sanitize_line_val(&active_specs)),
        format!("active_reads={}", sanitize_line_val(&active_reads)),
        format!(
            "integration_prereqs={}",
            join_or_none(
                &st.proofs
                    .integration_prereqs
                    .iter()
                    .map(IntegrationPrereq::as_wire_string)
                    .collect::<Vec<_>>()
            )
        ),
        format!(
            "evidence=valid:{}|stale:{}|missing:{}|failed:{}|unproven:{}|historical:{}",
            st.ev.valid.len(),
            st.ev.stale.len(),
            st.ev.missing.len(),
            st.ev.failed.len(),
            st.ev.unproven.len(),
            st.historical_artifacts.len()
        ),
    ];
    for (tag, vals) in [
        ("evidence_stale", &st.ev.stale),
        ("evidence_missing", &st.ev.missing),
        ("evidence_failed", &st.ev.failed),
        ("evidence_unproven", &st.ev.unproven),
    ] {
        if !vals.is_empty() {
            lines.push(format!("{tag}={}", sanitize_line_val(&vals.join(";"))));
        }
    }
    if opts.include_logs {
        for (tid, exc) in &st.ev.log_excerpts {
            lines.push(format!(
                "log_excerpt|{}|{}",
                sanitize_line_val(tid),
                strip_unsafe_control_chars(exc)
                    .replace('\r', "")
                    .replace('\n', "\\n")
            ));
        }
    }
    for (tid, reason) in &st.dag.blocked_tasks {
        lines.push(format!(
            "blocked|{}|reason={}",
            sanitize_line_val(tid),
            sanitize_line_val(reason)
        ));
    }
    for res in &st.reservations {
        let mut line = format!(
            "reservation|{}|agent={}|mode={}|v={}|fp={}|host={}|class={}",
            sanitize_line_val(&res.task_id),
            sanitize_line_val(&res.agent_id),
            sanitize_line_val(&res.mode),
            sanitize_line_val(&res.dispatch_plan_version),
            sanitize_line_val(&res.dispatch_fingerprint),
            sanitize_line_val(res.host_state.as_str()),
            sanitize_line_val(res.classification.as_str())
        );
        if let Some(seq) = res.attempt_seq {
            line.push_str(&format!(
                "|attempt_seq={seq}|attempt_id={}",
                sanitize_line_val(&res.attempt_id)
            ));
        }
        lines.push(line);
    }
    if let Some(ref dec) = st.accept_decision {
        lines.push(match dec {
            Ok(()) => "result_acceptance=RESULT_ACCEPT".to_string(),
            Err(r) => format!("result_acceptance=RESULT_REJECT:{}", sanitize_line_val(r)),
        });
    }
    for (tag, vals) in [
        ("identity_blockers", &st.identity_blockers),
        ("malformed", &st.malformed_reasons),
        ("progress_blockers", &st.progress.blockers),
        ("next_checks", &st.proofs.next_checks),
    ] {
        if !vals.is_empty() {
            lines.push(format!("{tag}={}", sanitize_line_val(&vals.join(";"))));
        }
    }
    if !st.open_findings.is_empty() {
        lines.push(format!("open_findings={}", st.open_findings.len()));
    }
    lines.push(format!(
        "worktree_health=active_owned:{}|completed_integrated:{}|dirty_or_unintegrated:{}|orphaned_or_missing:{}|cleanup_candidates:{}",
        st.wt_report.active_owned_count,
        st.wt_report.completed_integrated_count,
        st.wt_report.dirty_or_unintegrated_count,
        st.wt_report.orphaned_or_missing_count,
        st.wt_report.cleanup_candidate_count
    ));
    if opts.include_worktrees {
        let (wt_out, _) = format_worktree_health_report(&st.wt_report, "compact");
        lines.extend(wt_out.lines().skip(1).map(str::to_string));
    }
    (lines.join("\n"), st.exit_code)
}

pub(crate) fn is_scoped_ref_token(s: &str) -> bool {
    s.contains(':')
}

fn is_canonical_unit_id(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    matches!(first, 'T' | 'U') && {
        let mut saw_digit = false;
        for c in chars {
            if !c.is_ascii_digit() {
                return false;
            }
            saw_digit = true;
        }
        saw_digit
    }
}

/// Classifies and extracts filesystem paths from `task.consumed_outputs`, unifying context packet
/// resolution and runtime freshness checks:
/// - Preserves unit-scoped file refs (`T001:src/api.ts` -> `src/api.ts`) and owned bare filenames
///   (`T001:Makefile` -> `Makefile`).
/// - Skips pure logical contract tokens (`U001:api_v1`, or unqualified `ApiV1` matching a declared
///   shared contract or produced non-path token) and prose commentary (`prior wave summary notes`,
///   text inside parentheses like `(v2, replaces src/other.rs)`).
/// - Forwards plain paths (`src/order_schema.rs`) and unsafe/ADS/drive strings (`README:ads`)
///   intact so callers validate or fail closed on them.
pub(crate) fn collect_task_consumed_fs_paths_with_context(
    ctx: &crate::guard::plan::PlanContractContext<'_>,
    task: &PlanTask,
) -> Vec<String> {
    let is_owned_bare = |name: &str| {
        ctx.owned_all
            .iter()
            .any(|o| !o.contains('/') && o.eq_ignore_ascii_case(name))
    };
    let mut out = Vec::new();
    let push_tok = |out: &mut Vec<String>, tok: &str| {
        if let Some(p) = extract_consumed_output_fs_path(
            tok,
            &ctx.declared_ids,
            &ctx.logical_contracts,
            &is_owned_bare,
        ) {
            push_unique_str(out, p);
        }
    };
    let mut push_entry = |raw_co: &str, already_normalized: bool| {
        if already_normalized {
            push_tok(&mut out, raw_co);
            return;
        }
        if let Ok((toks, _)) = crate::guard::plan::parse_structured_contract_items_with_context(
            raw_co,
            Some(&ctx.declared_ids),
            Some(&ctx.owned_all),
            false,
        ) {
            for tok in toks {
                push_tok(&mut out, &tok);
            }
        }
    };
    for iface in &task.interfaces {
        if let Some((false, rhs)) = crate::guard::plan::split_interface_directive(iface) {
            push_entry(rhs, false);
        }
    }
    for raw_co in &task.consumed_outputs {
        push_entry(raw_co, task.consumed_outputs_normalized);
    }
    out
}

pub(crate) fn collect_task_consumed_fs_paths(plan: &CanonicalPlan, task: &PlanTask) -> Vec<String> {
    let ctx = crate::guard::plan::PlanContractContext::new(plan);
    collect_task_consumed_fs_paths_with_context(&ctx, task)
}

fn extract_consumed_output_fs_path(
    raw: &str,
    declared_ids: &HashSet<&str>,
    logical_contracts: &HashSet<String>,
    is_owned_bare: &dyn Fn(&str) -> bool,
) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("none") || t == "[]" {
        return None;
    }
    if let Some((lhs, rhs)) = t.split_once(':') {
        let known_unit = declared_ids.contains(lhs) || is_canonical_unit_id(lhs);
        if known_unit && !rhs.is_empty() && !rhs.contains(':') && !rhs.contains('$') {
            if is_owned_bare(rhs) {
                return Some(rhs.to_string());
            }
            if rhs.contains('/') || rhs.contains('\\') || rhs.contains('.') {
                return Some(rhs.to_string());
            }
            let is_ident = rhs
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
            if is_ident {
                return None;
            }
        }
        return Some(t.to_string());
    }
    let is_ident = !t.contains('/')
        && !t.contains('\\')
        && !t.contains('.')
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if is_ident && logical_contracts.contains(&t.to_ascii_lowercase()) && !is_owned_bare(t) {
        return None;
    }
    Some(t.to_string())
}

fn validate_worker_root_containment(
    st: &RunState,
    unit_id: &str,
    raw: &str,
) -> Result<PathBuf, String> {
    let t = raw;
    if has_control_chars(t) || is_unc_or_network_path(t, Path::new(t)) {
        return Err(format!(
            "CONTEXT_UNSAFE_WORKER_ROOT({unit_id}: unsafe worker_root '{t}')"
        ));
    }
    let p = Path::new(t);
    if !p.is_absolute() {
        let rel_norm = if cfg!(windows) {
            std::borrow::Cow::Owned(t.replace('\\', "/"))
        } else {
            std::borrow::Cow::Borrowed(t)
        };
        if rel_norm.split('/').any(|s| s == "..") {
            return Err(format!(
                "CONTEXT_UNSAFE_WORKER_ROOT({unit_id}: relative traversal in worker_root '{t}')"
            ));
        }
    }
    if crate::fs::has_reparse_in_path_steps(&st.wt_root, p) {
        return Err(format!(
            "CONTEXT_UNSAFE_WORKER_ROOT({unit_id}: symlink/reparse worker_root '{t}')"
        ));
    }
    let resolved_raw = if p.is_absolute() {
        p.to_path_buf()
    } else {
        st.wt_root.join(p)
    };
    let canon_worker = crate::context::safe_canonical_dir(&resolved_raw)
        .map_err(|e| format!("CONTEXT_UNSAFE_WORKER_ROOT({unit_id}: {})", e.message))?;
    let canon_primary = crate::context::safe_canonical_dir(&st.wt_root)
        .map_err(|e| format!("CONTEXT_UNSAFE_WORKER_ROOT({unit_id}: {})", e.message))?;
    let exact_cmp_key = |p: &Path| -> String {
        let s = crate::guard::paths::exact_worker_root_path(&p.to_string_lossy());
        if cfg!(windows) || cfg!(target_os = "macos") {
            s.to_ascii_lowercase()
        } else {
            s
        }
    };
    if exact_cmp_key(&canon_worker) == exact_cmp_key(&canon_primary) {
        return Ok(canon_worker);
    }
    let Some(primary_common) = crate::git::resolve_verified_git_common_dir_pure_fs(&canon_primary)
    else {
        return Err(format!(
            "CONTEXT_UNSAFE_WORKER_ROOT({unit_id}: cannot verify primary repo common_dir)"
        ));
    };
    let Some((worker_git_dir, worker_common)) =
        crate::git::resolve_verified_git_dirs_pure_fs(&canon_worker)
    else {
        return Err(format!(
            "CONTEXT_UNSAFE_WORKER_ROOT({unit_id}: worker_root '{t}' is not a verified Git worktree)"
        ));
    };
    if exact_cmp_key(&worker_git_dir) == exact_cmp_key(&canon_worker) {
        return Err(format!(
            "CONTEXT_UNSAFE_WORKER_ROOT({unit_id}: worker_root '{t}' cannot be a bare Git directory)"
        ));
    }
    if exact_cmp_key(&worker_common) != exact_cmp_key(&primary_common) {
        return Err(format!(
            "CONTEXT_UNSAFE_WORKER_ROOT({unit_id}: worker_root '{t}' belongs to a different repository)"
        ));
    }
    Ok(canon_worker)
}

fn resolve_effective_worker_root(
    st: &RunState,
    unit_id: &str,
    active_res: Option<&ReservationSummary>,
    row_opt: Option<&ParsedProgressRow>,
) -> Result<PathBuf, String> {
    fn pick_nonempty(raw: &str) -> Option<&str> {
        let t = raw.trim();
        (!t.is_empty() && !t.eq_ignore_ascii_case("none") && t != "-").then_some(raw)
    }
    if let Some(res) = active_res {
        if let Some(raw) = pick_nonempty(&res.worker_root) {
            return validate_worker_root_containment(st, unit_id, raw);
        }
    }
    if let Some(row) = row_opt {
        if row.status.eq_ignore_ascii_case("in_progress") {
            if let Some(raw) = pick_nonempty(&row.worker_root) {
                return validate_worker_root_containment(st, unit_id, raw);
            }
        }
    }
    crate::context::safe_canonical_dir(&st.wt_root)
        .map_err(|e| format!("CONTEXT_UNSAFE_WORKER_ROOT({unit_id}: {})", e.message))
}

#[derive(Default)]
struct UnitContext {
    eff_root: Option<PathBuf>,
    local_instructions: Vec<crate::context::ResolvedInstruction>,
    suggested_skills: Vec<String>,
    errors: Vec<String>,
}

fn push_non_empty_paths<'a>(out: &mut Vec<String>, paths: impl IntoIterator<Item = &'a str>) {
    for p in paths {
        let t = p.trim();
        if !t.is_empty() && !t.eq_ignore_ascii_case("none") {
            push_unique_str(out, t.to_string());
        }
    }
}

/// Unified fail-closed hierarchical context resolver shared by both `--packet` and `--resume-packet`.
/// Respects verified same-repo worker roots (isolated worktrees), immutable dispatch write/read
/// scopes, plan scope/watched/consumed outputs, and discovered `row.read_only_deps`.
fn resolve_task_context_unified(st: &RunState, task: &PlanTask) -> UnitContext {
    let plan_ctx = crate::guard::plan::PlanContractContext::new(&st.plan);
    let mut ctx_cache = crate::context::ContextResolutionCache::default();
    resolve_task_context_unified_cached(st, task, &plan_ctx, &mut ctx_cache)
}

fn resolve_task_context_unified_cached(
    st: &RunState,
    task: &PlanTask,
    plan_ctx: &crate::guard::plan::PlanContractContext<'_>,
    ctx_cache: &mut crate::context::ContextResolutionCache,
) -> UnitContext {
    let row_opt = st.progress.rows.iter().find(|r| r.id == task.id);
    let active_res = st
        .reservations
        .iter()
        .find(|r| r.task_id == task.id && r.from_dispatch_file);
    let eff_root = match resolve_effective_worker_root(st, &task.id, active_res, row_opt) {
        Ok(r) => r,
        Err(e) => {
            return UnitContext {
                errors: vec![e],
                ..Default::default()
            };
        }
    };

    let mut writable: Vec<String> = Vec::new();
    push_non_empty_paths(
        &mut writable,
        task.scope
            .iter()
            .chain(active_res.into_iter().flat_map(|r| r.write_paths.iter()))
            .map(String::as_str),
    );

    let mut read_only: Vec<String> = Vec::new();
    let row_ro: Vec<String> = row_opt
        .map(|r| filter_safe_rel_paths(&r.read_only_deps))
        .unwrap_or_default();
    // Filesystem-only inputs (`watched_paths`, `row_ro`, `active_res.read_paths`) are passed
    // directly without colon skipping so NTFS ADS (`README:ads`, `AGENTS:$DATA`) fail closed.
    push_non_empty_paths(
        &mut read_only,
        task.watched_paths
            .iter()
            .chain(row_ro.iter())
            .chain(active_res.into_iter().flat_map(|r| r.read_paths.iter()))
            .map(String::as_str),
    );
    for p in collect_task_consumed_fs_paths_with_context(plan_ctx, task) {
        push_unique_str(&mut read_only, p);
    }

    resolve_context_for_unit_cached(&task.id, eff_root, &writable, &read_only, ctx_cache)
}

fn resolve_context_for_unit_cached(
    unit_id: &str,
    eff_root: PathBuf,
    writable: &[String],
    read_only: &[String],
    ctx_cache: &mut crate::context::ContextResolutionCache,
) -> UnitContext {
    match crate::context::resolve_context_paths_cached(
        &eff_root,
        writable,
        read_only,
        crate::context::ContextHost::Auto,
        ctx_cache,
    ) {
        Ok(res) => {
            let mut errors = Vec::new();
            if !res.rejected_paths.is_empty() {
                errors.push(format!(
                    "CONTEXT_REJECTED_PATHS({unit_id}: {})",
                    res.rejected_paths.join(",")
                ));
            }
            if !res.instruction_errors.is_empty() {
                errors.push(format!(
                    "CONTEXT_INSTRUCTION_ERROR({unit_id}: {})",
                    res.instruction_errors.join(";")
                ));
            }
            UnitContext {
                eff_root: Some(eff_root),
                local_instructions: res.local_instructions,
                suggested_skills: res.suggested_skills,
                errors,
            }
        }
        Err(e) => UnitContext {
            eff_root: Some(eff_root),
            errors: vec![format!(
                "CONTEXT_RESOLUTION_FAILED({unit_id}: {})",
                e.message
            )],
            ..Default::default()
        },
    }
}

/// F11: Collects resume-packet local instructions across focused tasks/reservations without
/// merging instructions from different worktrees solely by relative path. Single-worktree runs
/// deduplicate into `<path>:<scope>`; multi-worktree runs emit task-scoped `<task_id>:<path>:<scope>`.
fn collect_resume_local_instructions(st: &RunState) -> (Vec<String>, Vec<String>) {
    let focus_ids: HashSet<&str> = st
        .reservations
        .iter()
        .map(|r| r.task_id.as_str())
        .chain(st.dag.eligible_candidates.iter().map(String::as_str))
        .chain(st.dag.blocked_tasks.iter().map(|(tid, _)| tid.as_str()))
        .chain(
            st.progress
                .rows
                .iter()
                .filter(|t| {
                    matches!(
                        t.checkpoint_status(),
                        super::paths::TaskCheckpointStatus::InProgress
                            | super::paths::TaskCheckpointStatus::Incomplete
                            | super::paths::TaskCheckpointStatus::Blocked
                            | super::paths::TaskCheckpointStatus::Failed
                    )
                })
                .map(|t| t.id.as_str()),
        )
        .collect();
    let mut resolved_task_ids: HashSet<&str> = HashSet::new();
    let mut distinct_roots: BTreeSet<String> = BTreeSet::new();
    let mut per_unit: Vec<(String, Vec<crate::context::ResolvedInstruction>)> = Vec::new();
    let mut context_blockers: Vec<String> = Vec::new();

    let mut record = |unit_id: &str, ctx: UnitContext| {
        if let Some(root) = ctx.eff_root {
            let s = crate::guard::paths::exact_worker_root_path(&root.to_string_lossy());
            let key = if cfg!(windows) || cfg!(target_os = "macos") {
                s.to_ascii_lowercase()
            } else {
                s
            };
            distinct_roots.insert(key);
        }
        for e in ctx.errors {
            push_unique_str(&mut context_blockers, e);
        }
        if !ctx.local_instructions.is_empty() {
            per_unit.push((unit_id.to_string(), ctx.local_instructions));
        }
    };

    let plan_ctx = crate::guard::plan::PlanContractContext::new(&st.plan);
    let mut ctx_cache = crate::context::ContextResolutionCache::default();
    for task in &st.plan.tasks {
        if focus_ids.contains(task.id.as_str()) {
            resolved_task_ids.insert(task.id.as_str());
            record(
                &task.id,
                resolve_task_context_unified_cached(st, task, &plan_ctx, &mut ctx_cache),
            );
        }
    }
    for res in &st.reservations {
        if res.from_dispatch_file && !resolved_task_ids.contains(res.task_id.as_str()) {
            let ctx = match resolve_effective_worker_root(st, &res.task_id, Some(res), None) {
                Ok(eff_root) => resolve_context_for_unit_cached(
                    &res.task_id,
                    eff_root,
                    &res.write_paths,
                    &res.read_paths,
                    &mut ctx_cache,
                ),
                Err(e) => UnitContext {
                    errors: vec![e],
                    ..Default::default()
                },
            };
            record(&res.task_id, ctx);
        }
    }

    let multi_wt = distinct_roots.len() > 1;
    let mut merged: BTreeMap<(Option<String>, usize, String), (String, &'static str)> =
        BTreeMap::new();
    for (unit_id, instrs) in per_unit {
        let scope_key = multi_wt.then_some(unit_id);
        for i in instrs {
            let path_key = if st.case_insensitive {
                i.path.to_ascii_lowercase()
            } else {
                i.path.clone()
            };
            let ent = merged
                .entry((scope_key.clone(), i.depth, path_key))
                .or_insert_with(|| (i.path, i.scope));
            if i.scope == "writable" {
                ent.1 = "writable";
            }
        }
    }
    let local_instructions = merged
        .into_iter()
        .map(|((uid, _, _), (path, scope))| match uid {
            Some(id) => format!("{id}:{path}:{scope}"),
            None => format!("{path}:{scope}"),
        })
        .collect();

    (local_instructions, context_blockers)
}

pub(crate) fn canonical_read_only_entry(raw: &str) -> String {
    let t = raw.trim();
    if is_scoped_ref_token(t) {
        t.to_string()
    } else {
        normalize_path_value(t)
    }
}

pub(crate) fn push_unique_read_only(
    out: &mut Vec<String>,
    candidate: &str,
    case_insensitive: bool,
) {
    let canon = canonical_read_only_entry(candidate);
    if canon.is_empty() {
        return;
    }
    let is_dup = out.iter().any(|existing| {
        if is_scoped_ref_token(existing) || is_scoped_ref_token(&canon) {
            existing == &canon
        } else {
            paths_equal_fs(existing, &canon, case_insensitive)
        }
    });
    if !is_dup {
        out.push(canon);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PacketBudgetMeta<'a> {
    pub(crate) mode: &'a str,
    pub(crate) bytes: usize,
    pub(crate) max_bytes: usize,
    pub(crate) status: &'a str,
    pub(crate) omitted_optional: usize,
    pub(crate) action_hint: &'a str,
}

impl<'a> PacketBudgetMeta<'a> {
    fn to_json(self) -> JsonValue {
        let s = JsonValue::str;
        json_obj(vec![
            ("mode", s(self.mode)),
            ("bytes", JsonValue::num_u64(self.bytes as u64)),
            ("max_bytes", JsonValue::num_u64(self.max_bytes as u64)),
            ("status", s(self.status)),
            (
                "omitted_optional",
                JsonValue::num_u64(self.omitted_optional as u64),
            ),
            ("action_hint", s(self.action_hint)),
            ("runtime_tokens", s("UNKNOWN")),
        ])
    }

    fn to_compact_line(self) -> String {
        if !self.action_hint.is_empty() && self.action_hint != "none" {
            format!(
                "packet_budget=mode:{}|bytes:{}|max:{}|status:{}|omitted_optional:{}|hint:{}|telemetry:UNKNOWN",
                self.mode,
                self.bytes,
                self.max_bytes,
                self.status,
                self.omitted_optional,
                sanitize_compact_field(self.action_hint)
            )
        } else {
            format!(
                "packet_budget=mode:{}|bytes:{}|max:{}|status:{}|omitted_optional:{}|telemetry:UNKNOWN",
                self.mode, self.bytes, self.max_bytes, self.status, self.omitted_optional
            )
        }
    }
}

fn combined_registry_map(
    reg: &BTreeMap<String, String>,
    unindexed: &[String],
    prefix: &str,
) -> BTreeMap<String, String> {
    let mut out = reg.clone();
    for (idx, item) in unindexed.iter().enumerate() {
        let trimmed = item.trim();
        if !trimmed.is_empty() {
            out.insert(format!("{prefix}{}", idx + 1), trimmed.to_string());
        }
    }
    out
}

fn truncate_summary_item(raw: &str, max_bytes: usize, suffix: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() <= max_bytes {
        return trimmed.to_string();
    }
    let mut end = max_bytes.min(trimmed.len());
    while end > 0 && !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{}", trimmed[..end].trim_end(), suffix)
}

fn task_verify_receipt_status(st: &RunState, task_id: &str) -> &'static str {
    let prefix = format!("{task_id}:");
    if st.ev.valid.iter().any(|v| v.starts_with(&prefix)) {
        "valid"
    } else if st.ev.failed.iter().any(|v| v.starts_with(&prefix)) {
        "failed"
    } else if st.ev.stale.iter().any(|v| v.starts_with(&prefix)) {
        "stale"
    } else if st.ev.missing.iter().any(|v| v.starts_with(&prefix)) {
        "missing"
    } else if st.ev.unproven.iter().any(|v| v.starts_with(&prefix)) {
        "unproven"
    } else {
        "none"
    }
}

pub(crate) fn build_trimmed_list(items: &[String], omitted: usize) -> Vec<String> {
    if omitted == 0 {
        return items.to_vec();
    }
    let keep = items.len().saturating_sub(omitted);
    let mut out = items[..keep].to_vec();
    out.push(format!("(+{omitted} omitted; see refs)"));
    out
}

fn decimal_digits(mut n: usize) -> usize {
    let mut digits = 1usize;
    while n >= 10 {
        n /= 10;
        digits += 1;
    }
    digits
}

pub(crate) fn render_packet_with_measured_bytes<F>(render: F) -> (String, usize)
where
    F: Fn(usize) -> String,
{
    let probe = 1000usize;
    let first = render(probe);
    let actual = first.len();
    if actual == probe {
        return (first, actual);
    }
    // Single-occurrence algebraic fixed-point jump (`base + digits(cand) == cand`):
    // converges in 2 renders even across power-of-10 boundaries (999/1000, 9999/10000).
    let base = actual.saturating_sub(decimal_digits(probe));
    let mut bytes = (1usize..=20)
        .map(|d| (d, base + d))
        .find(|&(d, cand)| decimal_digits(cand) == d)
        .map_or(actual, |(_, cand)| cand);
    for _ in 0..2 {
        let out = render(bytes);
        let len = out.len();
        if len == bytes {
            return (out, len);
        }
        bytes = len;
    }
    let out = render(bytes);
    let len = out.len();
    (out, len)
}

pub(crate) fn render_adaptive_packet<const N: usize, F>(
    ctx_cfg: &crate::config::ContextConfig,
    lengths: [usize; N],
    exit_code: i32,
    render_variant: F,
) -> (String, i32)
where
    F: Fn([usize; N], &str, &str, usize, &str) -> (String, usize),
{
    if ctx_cfg.mode == crate::config::ContextMode::Native {
        let (out, _) = render_variant([0; N], "native", "native_unbounded", 0, "none");
        return (out, exit_code);
    }

    let (untrimmed, untrimmed_bytes) =
        render_variant([0; N], "adaptive", "within_budget", 0, "none");
    if untrimmed_bytes <= ctx_cfg.packet_max_bytes {
        return (untrimmed, exit_code);
    }

    let mut omitted = [0usize; N];
    let mut cur_bytes = untrimmed_bytes;
    for idx in 0..N {
        let len = lengths[idx];
        if len == 0 {
            continue;
        }
        let mut full_try = omitted;
        full_try[idx] = len;
        let total_full: usize = full_try.iter().sum();
        let (full_out, full_bytes) =
            render_variant(full_try, "adaptive", "trimmed_optional", total_full, "none");
        if full_bytes > ctx_cfg.packet_max_bytes {
            if full_bytes < cur_bytes {
                omitted[idx] = len;
                cur_bytes = full_bytes;
            }
            continue;
        }
        let mut lo = 1usize;
        let mut hi = len;
        let mut best_out = full_out;
        while lo <= hi {
            let mid = lo + (hi - lo) / 2;
            let mut probe = omitted;
            probe[idx] = mid;
            let total_probe: usize = probe.iter().sum();
            let (out, bytes) =
                render_variant(probe, "adaptive", "trimmed_optional", total_probe, "none");
            if bytes <= ctx_cfg.packet_max_bytes {
                best_out = out;
                if mid == 1 {
                    break;
                }
                hi = mid - 1;
            } else {
                lo = mid + 1;
            }
        }
        return (best_out, exit_code);
    }

    let total_omitted: usize = omitted.iter().sum();
    let (expanded, _) = render_variant(
        omitted,
        "adaptive",
        "expanded_required",
        total_omitted,
        "expand_or_decompose",
    );
    (expanded, exit_code)
}

pub(crate) fn plan_file_display(st: &RunState) -> String {
    display_clean(&st.run_dir.join(if st.plan.kind == PlanKind::ResearchShip {
        "research-plan.md"
    } else {
        "master-plan.md"
    }))
}

pub(crate) fn render_context_packet(
    st: &RunState,
    ev_index: &mut EvidenceDirIndex,
    pkt_id: &str,
    opts: &RunCheckOptions<'_>,
    fmt: &str,
) -> (String, i32) {
    let ctx_cfg = crate::config::resolve_config(Some(&st.wt_root), None, &[])
        .config
        .context;
    let task = st
        .plan
        .tasks
        .iter()
        .find(|t| t.id == pkt_id)
        .expect("verified pkt_id");
    let contract_fp = st
        .proofs
        .task_fps
        .get(&task.id)
        .map(String::as_str)
        .unwrap_or("");
    let row_opt = st.progress.rows.iter().find(|r| r.id == task.id);
    let active_res = st
        .reservations
        .iter()
        .find(|r| r.task_id == task.id && r.from_dispatch_file);
    let own_authorized_dispatch = active_res.is_some_and(ReservationSummary::is_authorized_active);

    // F06 + F08: Inherit all applicable blockers; allow own authorized active dispatch without masking peers/stale dispatches.
    let mut blocker_parts: Vec<String> = Vec::new();
    if !st.snapshot_stable {
        blocker_parts.push("CONCURRENT_STATE_CHANGE".to_string());
    }
    for b in &st.identity_blockers {
        if b != "CONCURRENT_STATE_CHANGE" {
            push_unique_str(&mut blocker_parts, b.clone());
        }
    }
    for b in &st.progress.blockers {
        push_unique_str(&mut blocker_parts, b.clone());
    }
    for m in &st.malformed_reasons {
        push_unique_str(&mut blocker_parts, m.clone());
    }
    for (id, task_blk) in &st.dag.blocked_tasks {
        if id == &task.id
            && !(own_authorized_dispatch && task_blk.starts_with("ACTIVE_WRITER_RESERVATION("))
        {
            push_unique_str(&mut blocker_parts, task_blk.clone());
        }
    }

    // F04: Canonical task scope strictly from plan (never expand with stale row.scope);
    // surface active immutable dispatch write/read scope separately.
    let owned_paths = task.scope.clone();
    let case_ins = st.case_insensitive;
    let in_owned = |p: &str| {
        let norm_p = canonical_read_only_entry(p);
        if is_scoped_ref_token(&norm_p) {
            false
        } else {
            owned_paths
                .iter()
                .any(|o| paths_equal_fs(&normalize_path_value(o), &norm_p, case_ins))
        }
    };
    let mut read_only_paths: Vec<String> = Vec::new();
    for p in task
        .watched_paths
        .iter()
        .chain(task.consumed_outputs.iter())
        .map(String::as_str)
        .filter(|p| !in_owned(p))
    {
        push_unique_read_only(&mut read_only_paths, p, case_ins);
    }
    if let Some(r) = row_opt {
        for ro in filter_safe_rel_paths(&r.read_only_deps) {
            if !in_owned(&ro) {
                push_unique_read_only(&mut read_only_paths, &ro, case_ins);
            }
        }
    }

    let claim_to_unit = build_claim_to_unit_map(&st.plan);
    let mut prereq_outputs: Vec<String> = Vec::new();
    for pid in collect_direct_prereq_units(&st.plan, task, &claim_to_unit) {
        let eff_int =
            proven_output_status(&st.proofs.proven_verified_outputs, &pid).unwrap_or("pending");
        let prow = st.progress.rows.iter().find(|r| r.id == pid);
        let rcpt = if eff_int == "pending" {
            "none".to_string()
        } else {
            ev_index
                .find_task_receipt_candidate(&st.run_dir, prow, &pid)
                .map(|p| display_clean(&p))
                .unwrap_or_else(|| "none".to_string())
        };
        push_unique_str(&mut prereq_outputs, format!("{pid}:{eff_int}:{rcpt}"));
    }

    let mut claim_refs: Vec<String> = Vec::new();
    for c in st
        .plan
        .claims
        .iter()
        .filter(|c| c.unit == task.id || task.claims.contains(&c.claim_id))
    {
        push_unique_str(
            &mut claim_refs,
            format!(
                "{}:{}:{}:{}",
                c.claim_id.trim(),
                c.source_id.trim(),
                c.source_loc.trim(),
                c.dispute_status.trim()
            ),
        );
    }

    let mut source_refs: Vec<String> = Vec::new();
    for sid in collect_required_sources(&st.plan, task) {
        let entry = if let Some(mp) = resolve_research_source_manifest(&st.plan, &st.run_dir, &sid)
        {
            let st_label = st
                .ev
                .manifest_results
                .get(&mp)
                .map(|m| m.status)
                .unwrap_or_else(|| {
                    st.ev
                        .source_status
                        .get(&sid)
                        .map(String::as_str)
                        .unwrap_or("UNKNOWN")
                });
            format!("{sid}:{st_label}:{mp}")
        } else {
            let st_label = st
                .ev
                .source_status
                .get(&sid)
                .map(String::as_str)
                .unwrap_or("UNINDEXED");
            format!("{sid}:{st_label}")
        };
        push_unique_str(&mut source_refs, entry);
    }

    let plan_ref = plan_file_display(st);
    let prog_ref = display_clean(&st.run_dir.join("progress.md"));
    let app_file = st.run_dir.join("approach").join(format!("{}.md", task.id));
    let app_ref = if app_file.is_file() {
        display_clean(&app_file)
    } else {
        "inline".to_string()
    };
    let rcpt_ref = ev_index
        .find_task_receipt_candidate(&st.run_dir, row_opt, &task.id)
        .map(|p| display_clean(&p))
        .unwrap_or_else(|| {
            display_clean(
                &st.run_dir
                    .join("evidence")
                    .join(format!("{}.verify", task.id)),
            )
        });
    let objective = if !task.question.is_empty() {
        task.question.clone()
    } else if !task.reqs.is_empty() {
        let resolved: Vec<String> = task
            .reqs
            .iter()
            .map(|id| match st.plan.reqs_registry.get(id) {
                Some(txt) if !txt.is_empty() => format!("{id}: {txt}"),
                _ => id.clone(),
            })
            .collect();
        resolved.join(" ; ")
    } else {
        task.id.clone()
    };
    let invariants_map = combined_registry_map(
        &st.plan.invariants_registry,
        &st.plan.unindexed_invariants,
        "INV_U",
    );
    let verify_receipt_status = task_verify_receipt_status(st, &task.id);
    let format_dispatch = |r: &ReservationSummary, compact: bool| {
        let f = |s: &str| {
            if compact {
                sanitize_compact_field(s)
            } else {
                s.to_string()
            }
        };
        let mut desc = format!(
            "agent={}|mode={}|v={}|fp={}|root={}|host={}",
            f(&r.agent_id),
            f(&r.mode),
            f(&r.dispatch_plan_version),
            f(&r.dispatch_fingerprint),
            f(&r.worker_root),
            f(r.host_state.as_str())
        );
        if let Some(seq) = r.attempt_seq {
            desc.push_str(&format!(
                "|attempt_seq={seq}|attempt_id={}",
                f(&r.attempt_id)
            ));
        }
        desc
    };
    let (dispatch_desc, compact_dispatch_desc, active_write_paths, active_read_paths) =
        match active_res {
            Some(r) => (
                format_dispatch(r, false),
                format_dispatch(r, true),
                r.write_paths.clone(),
                r.dispatch_read_paths.clone(),
            ),
            None => (
                "none".to_string(),
                "none".to_string(),
                Vec::new(),
                Vec::new(),
            ),
        };
    let unit_ctx = resolve_task_context_unified(st, task);
    for cerr in unit_ctx.errors {
        push_unique_str(&mut blocker_parts, cerr);
    }
    let blocked_reason = (!blocker_parts.is_empty()).then(|| blocker_parts.join(";"));
    let local_instructions: Vec<String> = unit_ctx
        .local_instructions
        .iter()
        .map(|i| format!("{}:{}", i.path, i.scope))
        .collect();
    let suggested_skills = unit_ctx.suggested_skills;
    let exit_code = if blocked_reason.is_some() { 2 } else { 0 };
    let is_json = fmt.eq_ignore_ascii_case("json");

    let render_variant = |omitted: [usize; 1],
                          mode: &str,
                          status: &str,
                          omitted_optional: usize,
                          action_hint: &str|
     -> (String, usize) {
        let skills_out = build_trimmed_list(&suggested_skills, omitted[0]);
        render_packet_with_measured_bytes(|measured_bytes| {
            let budget = PacketBudgetMeta {
                mode,
                bytes: measured_bytes,
                max_bytes: ctx_cfg.packet_max_bytes,
                status,
                omitted_optional,
                action_hint,
            };
            if is_json {
                let s = |v: &str| JsonValue::str(v);
                let b = JsonValue::Bool;
                let mut fields = vec![
                    (
                        "status",
                        s(if exit_code == 0 {
                            "PACKET_OK"
                        } else {
                            "PACKET_BLOCKED"
                        }),
                    ),
                    ("run_id", s(&st.run_id)),
                    ("task_id", s(&task.id)),
                ];
                if let Some(r) = active_res {
                    if let Some(seq) = r.attempt_seq {
                        fields.push(("attempt_seq", JsonValue::num_u64(seq)));
                        fields.push(("attempt_id", s(&r.attempt_id)));
                    }
                }
                fields.extend(vec![
                    ("plan_version", s(&st.plan.version)),
                    ("contract_fingerprint", s(contract_fp)),
                    ("snapshot_stable", b(st.snapshot_stable)),
                    ("ownership_status", s(&st.ownership_status)),
                    ("can_adopt", b(st.can_adopt)),
                    ("objective", s(&objective)),
                    ("invariants", json_str_map(&invariants_map)),
                    ("acceptance_criteria", json_arr(&task.acceptance_criteria)),
                    ("owned_paths", json_arr(&owned_paths)),
                    ("read_only_paths", json_arr(&read_only_paths)),
                    ("local_instructions", json_arr(&local_instructions)),
                    ("suggested_skills", json_arr(&skills_out)),
                    ("active_dispatch_write_paths", json_arr(&active_write_paths)),
                    ("active_dispatch_read_paths", json_arr(&active_read_paths)),
                    ("required_dependency_outputs", json_arr(&prereq_outputs)),
                    ("claim_refs", json_arr(&claim_refs)),
                    ("source_refs", json_arr(&source_refs)),
                    ("verification_cmd", s(&task.verification)),
                    ("verify_receipt_status", s(verify_receipt_status)),
                    ("required_cases", json_arr(&task.required_cases)),
                    ("dispatch", s(&dispatch_desc)),
                    (
                        "constraints",
                        s("owned_write_only;no_nested_agents;references_only"),
                    ),
                    ("blocker", s(blocked_reason.as_deref().unwrap_or("none"))),
                    (
                        "artifact_refs",
                        json_obj(vec![
                            ("plan", s(&plan_ref)),
                            ("progress", s(&prog_ref)),
                            ("approach", s(&app_ref)),
                            ("verify_receipt", s(&rcpt_ref)),
                        ]),
                    ),
                    ("ignore_dirty_paths", s(opts.ignore_dirty_paths)),
                    ("packet_budget", budget.to_json()),
                ]);
                json_obj(fields).to_json_string()
            } else {
                let mut hdr_line = format!(
                    "PACKET_{}: run={} task={} plan_v={} fp={} ownership={} snapshot_stable={} can_adopt={}",
                    if exit_code == 0 { "OK" } else { "BLOCKED" },
                    sanitize_line_val(&st.run_id),
                    sanitize_line_val(&task.id),
                    sanitize_line_val(&st.plan.version),
                    sanitize_line_val(contract_fp),
                    sanitize_line_val(&st.ownership_status),
                    st.snapshot_stable,
                    st.can_adopt
                );
                if let Some(r) = active_res {
                    if let Some(seq) = r.attempt_seq {
                        hdr_line.push_str(&format!(
                            " attempt_seq={seq} attempt_id={}",
                            sanitize_line_val(&r.attempt_id)
                        ));
                    }
                }
                let mut lines = vec![
                    hdr_line,
                    format!("objective={}", sanitize_line_val(&objective)),
                    format!(
                        "acs={}",
                        sanitize_line_val(&task.acceptance_criteria.join(" ; "))
                    ),
                ];
                if !invariants_map.is_empty() {
                    lines.push(format!(
                        "invariants={}",
                        format_registry_compact(&invariants_map)
                    ));
                }
                for (tag, items) in [
                    ("owned_paths", &owned_paths),
                    ("read_only_paths", &read_only_paths),
                    ("local_instructions", &local_instructions),
                    ("suggested_skills", &skills_out),
                    ("active_dispatch_writes", &active_write_paths),
                    ("active_dispatch_reads", &active_read_paths),
                    ("prereq_outputs", &prereq_outputs),
                    ("source_refs", &source_refs),
                    ("claim_refs", &claim_refs),
                ] {
                    lines.push(format!("{tag}={}", join_or_none(items)));
                }
                lines.extend([format!(
                    "verify_cmd={} | receipt_status={verify_receipt_status}",
                    sanitize_line_val(&task.verification)
                )]);
                if !task.required_cases.is_empty() {
                    lines.push(format!(
                        "required_cases={}",
                        sanitize_line_val(&task.required_cases.join(" ; "))
                    ));
                }
                lines.extend([
                    format!("dispatch={compact_dispatch_desc}"),
                    "constraints=owned_write_only;no_nested_agents;references_only".to_string(),
                    format!(
                        "blocker={}",
                        sanitize_line_val(blocked_reason.as_deref().unwrap_or("none"))
                    ),
                    format!(
                        "refs=plan:{}|progress:{}|approach:{}|receipt:{}",
                        sanitize_compact_field(&plan_ref),
                        sanitize_compact_field(&prog_ref),
                        sanitize_compact_field(&app_ref),
                        sanitize_compact_field(&rcpt_ref)
                    ),
                ]);
                if !opts.ignore_dirty_paths.trim().is_empty() {
                    lines.push(format!(
                        "ignore_dirty_paths={}",
                        sanitize_line_val(opts.ignore_dirty_paths)
                    ));
                }
                lines.push(budget.to_compact_line());
                lines.join("\n")
            }
        })
    };

    // Mandatory contract refs & local_instructions stay intact; optional advisory suggested_skills trim first.
    render_adaptive_packet(
        &ctx_cfg,
        [suggested_skills.len()],
        exit_code,
        render_variant,
    )
}

pub(crate) fn format_registry_compact(reg: &BTreeMap<String, String>) -> String {
    if reg.is_empty() {
        return "none".to_string();
    }
    reg.iter()
        .map(|(k, v)| format!("{}: {}", sanitize_line_val(k), sanitize_line_val(v)))
        .collect::<Vec<_>>()
        .join(" ; ")
}

pub(crate) fn is_unhealthy_reservation(r: &ReservationSummary) -> bool {
    !r.from_dispatch_file || r.classification.is_unhealthy()
}

pub(crate) fn has_attention_dag_task(st: &RunState) -> bool {
    st.dag.blocked_tasks.iter().any(|(_, reason)| {
        reason == "CHECKPOINT_BLOCKED"
            || reason == "CHECKPOINT_FAILED"
            || reason == "CLAIM_DISPUTED_OR_WITHHELD"
            || reason.starts_with("INVALIDATED_NEEDS_RESET(")
    })
}

fn is_run_level_worktree_blocker_entry(
    st: &RunState,
    w: &super::worktree::WorktreeHealthEntry,
) -> bool {
    w.mid_operation.is_some()
        || w.reasons.iter().any(|r| {
            matches!(
                r.as_str(),
                "unsafe_reparse_root"
                    | "repo_mismatch"
                    | "invalid_git_worktree"
                    | "status_check_failed"
            )
        })
        || (w.class == super::worktree::WorktreeHealthClass::OrphanedOrMissing
            && (w.owner_tasks.is_empty()
                || w.reasons.iter().any(|r| {
                    r == "active_dispatch"
                        || r == "active_pointer"
                        || r == "prunable"
                        || r.starts_with("prunable(")
                        || r.starts_with("unintegrated")
                })
                || !w
                    .owner_tasks
                    .iter()
                    .all(|tid| st.proofs.valid_completed_work.contains(tid))))
}

fn is_worktree_attention_entry(st: &RunState, w: &super::worktree::WorktreeHealthEntry) -> bool {
    is_run_level_worktree_blocker_entry(st, w)
        || w.class == super::worktree::WorktreeHealthClass::DirtyOrUnintegrated
        || (w.is_primary && st.has_unexpected_primary_dirty)
}

pub(crate) fn has_run_level_worktree_blocker(st: &RunState) -> bool {
    st.wt_report
        .entries
        .iter()
        .any(|w| is_run_level_worktree_blocker_entry(st, w))
}

pub(crate) fn has_non_integration_dirty_wt_attention(st: &RunState) -> bool {
    st.has_unexpected_primary_dirty
        || st.wt_report.entries.iter().any(|w| {
            w.class == super::worktree::WorktreeHealthClass::DirtyOrUnintegrated
                && !w.is_primary
                && (w.mid_operation.is_some()
                    || w.is_dirty
                    || w.owner_tasks.is_empty()
                    || !w
                        .owner_tasks
                        .iter()
                        .all(|tid| st.proofs.unintegrated_tasks.contains(tid)))
        })
}

pub(crate) fn compute_available_slots(st: &RunState, max_concurrency: usize) -> usize {
    if st.reservations.iter().any(|r| r.mode == "SEQUENTIAL") {
        0
    } else {
        max_concurrency.max(1).saturating_sub(st.reservations.len())
    }
}

pub(crate) fn compute_verified_dirty_paths(st: &RunState) -> String {
    let mut paths: Vec<String> = Vec::new();
    for scope_paths in st.proofs.uncommitted_shared_outputs.values() {
        for norm in scope_paths {
            if !norm.is_empty()
                && !paths
                    .iter()
                    .any(|existing| paths_equal_fs(existing, norm, st.case_insensitive))
            {
                paths.push(norm.clone());
            }
        }
    }
    if paths.is_empty() {
        "none".to_string()
    } else {
        paths.join(",")
    }
}

pub(crate) fn is_claim_unproven_entry(entry: &str) -> bool {
    entry
        .split_once(':')
        .is_some_and(|(_, rest)| rest.starts_with("claim:"))
}

pub(crate) fn compute_resume_next_action(st: &RunState, available_slots: usize) -> String {
    // 1. Run-level & unhealthy-dispatch blockers halt new dispatch.
    if !st.snapshot_stable
        || !st.identity_blockers.is_empty()
        || !st.malformed_reasons.is_empty()
        || !st.progress.blockers.is_empty()
        || has_run_level_worktree_blocker(st)
        || st.has_unexpected_primary_dirty
        || st.reservations.iter().any(is_unhealthy_reservation)
    {
        return "resolve_blockers".to_string();
    }
    // 2. Evidence drift/failures must be reconciled before fresh dispatch.
    if !st.ev.stale.is_empty()
        || !st.ev.missing.is_empty()
        || !st.ev.failed.is_empty()
        || st.ev.unproven.iter().any(|e| !is_claim_unproven_entry(e))
    {
        return "reconcile_evidence".to_string();
    }
    // 3. Plan/contract invalidations and unproven task state require reset before dispatch.
    if !st.dag.inv.items.is_empty() || !st.proofs.stale_or_unproven_work.is_empty() {
        return "resolve_blockers".to_string();
    }
    // 4. Continuous scheduling: independent/dependency-ready eligible tasks and healthy active
    //    workers proceed without stalling behind AWAITING_INTEGRATION or isolated task blockers.
    if !st.dag.eligible_candidates.is_empty() && available_slots > 0 {
        return "check_wave_dispatch".to_string();
    }
    if !st.reservations.is_empty() {
        return "wait_or_accept_active_workers".to_string();
    }
    // 5. Residual unproven claims, pending integration, task blockers, findings, or finalization.
    if !st.ev.unproven.is_empty() {
        return "reconcile_evidence".to_string();
    }
    if !st.proofs.integration_prereqs.is_empty()
        || st.wt_report.dirty_or_unintegrated_count > 0
        || has_attention_dag_task(st)
        || st
            .dag
            .blocked_tasks
            .iter()
            .any(|(_, r)| r == "AWAITING_INTEGRATION")
    {
        return "resolve_blockers".to_string();
    }
    if !st.plan.tasks.is_empty() && st.proofs.valid_completed_work.len() == st.plan.tasks.len() {
        if st.release_state == "CANDIDATE_READY" && st.open_findings.is_empty() {
            return "completed".to_string();
        }
        if !st.open_findings.is_empty() {
            return "resolve_blockers".to_string();
        }
        return "finalize".to_string();
    }
    "resolve_blockers".to_string()
}

pub(crate) struct ResumePacketView<'a> {
    pub(crate) st: &'a RunState,
    pub(crate) resume_tag: &'a str,
    pub(crate) plan_id: &'a str,
    pub(crate) wt_root_disp: String,
    pub(crate) requirements_map: BTreeMap<String, String>,
    pub(crate) invariants_map: BTreeMap<String, String>,
    pub(crate) remaining_criteria: Vec<String>,
    pub(crate) remaining_tasks: Vec<String>,
    pub(crate) worktree_attention: Vec<String>,
    pub(crate) active_specs: String,
    pub(crate) active_reads: String,
    pub(crate) verified_dirty_paths: String,
    pub(crate) local_instructions: Vec<String>,
    pub(crate) context_blockers: Vec<String>,
    pub(crate) available_slots: usize,
    pub(crate) next_action: String,
    pub(crate) plan_ref: String,
    pub(crate) prog_ref: String,
    pub(crate) findings_ref: String,
    pub(crate) ev_dir_ref: String,
    pub(crate) logs_dir_ref: String,
}

pub(crate) fn render_resume_packet_json(
    v: &ResumePacketView<'_>,
    finding_sums: &[String],
    ev_att: &[String],
    comp_ids: &[String],
    log_entries: &[(String, String)],
    omitted_logs: usize,
    budget: PacketBudgetMeta<'_>,
) -> String {
    let st = v.st;
    let s = JsonValue::str;
    let b = JsonValue::Bool;
    let mut fields = vec![
        ("status", s(v.resume_tag)),
        ("run_id", s(&st.run_id)),
        ("namespace", s(st.plan.kind.as_str())),
        ("plan_id", s(v.plan_id)),
        ("plan_version", s(&st.plan.version)),
        ("plan_fingerprint", s(&st.plan.plan_fingerprint)),
        ("wt_root", s(&v.wt_root_disp)),
        ("branch", s(&st.progress.branch)),
        ("live_head", s(&st.live_head)),
        ("run_base_sha", s(&st.progress.run_base_sha)),
        ("ownership_status", s(&st.ownership_status)),
        ("can_adopt", b(st.can_adopt)),
        ("snapshot_stable", b(st.snapshot_stable)),
        ("invocation_inherit", b(st.progress.invocation_inherit)),
        ("requirements", json_str_map(&v.requirements_map)),
        ("invariants", json_str_map(&v.invariants_map)),
        ("decisions", json_arr(&st.plan.decisions)),
        ("remaining_criteria", json_arr(&v.remaining_criteria)),
        (
            "blockers",
            json_obj(vec![
                ("identity_blockers", json_arr(&st.identity_blockers)),
                ("malformed_reasons", json_arr(&st.malformed_reasons)),
                ("progress_blockers", json_arr(&st.progress.blockers)),
                ("context_blockers", json_arr(&v.context_blockers)),
                ("unproven_work", json_arr(&st.proofs.stale_or_unproven_work)),
                ("worktree_attention", json_arr(&v.worktree_attention)),
                (
                    "blocked_tasks",
                    render_blocked_tasks_json(&st.dag.blocked_tasks),
                ),
            ]),
        ),
        (
            "active_workers",
            JsonValue::Array(
                st.reservations
                    .iter()
                    .map(|r| render_reservation_json(r, true))
                    .collect(),
            ),
        ),
        ("eligible", json_arr(&st.dag.eligible_candidates)),
        ("active_specs", s(&v.active_specs)),
        ("active_reads", s(&v.active_reads)),
        ("verified_dirty_paths", s(&v.verified_dirty_paths)),
        ("local_instructions", json_arr(&v.local_instructions)),
        (
            "available_slots",
            JsonValue::num_u64(v.available_slots as u64),
        ),
        ("next_action", s(&v.next_action)),
        (
            "completed",
            json_obj(vec![
                (
                    "completed_count",
                    JsonValue::num_u64(st.proofs.valid_completed_work.len() as u64),
                ),
                ("completed_ids", json_arr(comp_ids)),
            ]),
        ),
        (
            "open_findings",
            json_obj(vec![
                ("count", JsonValue::num_u64(st.open_findings.len() as u64)),
                ("summaries", json_arr(finding_sums)),
            ]),
        ),
        ("verified_receipts", json_arr(&st.ev.valid)),
        ("evidence_attention", json_arr(ev_att)),
        (
            "artifact_refs",
            json_obj(vec![
                ("plan", s(&v.plan_ref)),
                ("progress", s(&v.prog_ref)),
                ("findings", s(&v.findings_ref)),
                ("evidence_dir", s(&v.ev_dir_ref)),
                ("logs_dir", s(&v.logs_dir_ref)),
            ]),
        ),
        ("handover_branch", s(&st.progress.branch)),
        ("handover_head", s(&st.live_head)),
        ("handover_completed_tasks", json_arr(comp_ids)),
        ("handover_remaining_tasks", json_arr(&v.remaining_tasks)),
        ("handover_auth_boundary", s("no_host_approval_transfer")),
    ];
    if !log_entries.is_empty() || omitted_logs > 0 {
        let mut log_map: BTreeMap<String, String> = log_entries.iter().cloned().collect();
        if omitted_logs > 0 {
            log_map.insert(
                "_omitted".to_string(),
                format!("(+{omitted_logs} omitted; see logs_dir)"),
            );
        }
        fields.push(("log_excerpts", json_str_map(&log_map)));
    }
    fields.push(("packet_budget", budget.to_json()));
    json_obj(fields).to_json_string()
}

pub(crate) fn render_resume_packet_compact(
    v: &ResumePacketView<'_>,
    finding_sums: &[String],
    ev_att: &[String],
    comp_ids: &[String],
    log_entries: &[(String, String)],
    omitted_logs: usize,
    budget: PacketBudgetMeta<'_>,
) -> String {
    let st = v.st;
    let mut lines = vec![
        format!(
            "{}: run={} ns={} plan_id={} plan_v={} plan_fp={} wt={} branch={} head={} run_base_sha={} ownership={} can_adopt={} snapshot_stable={}{}",
            v.resume_tag,
            sanitize_line_val(&st.run_id),
            st.plan.kind.as_str(),
            sanitize_line_val(v.plan_id),
            sanitize_line_val(&st.plan.version),
            sanitize_line_val(&st.plan.plan_fingerprint),
            sanitize_line_val(&v.wt_root_disp),
            sanitize_line_val(&st.progress.branch),
            sanitize_line_val(&st.live_head),
            sanitize_line_val(&st.progress.run_base_sha),
            sanitize_line_val(&st.ownership_status),
            st.can_adopt,
            st.snapshot_stable,
            if st.progress.invocation_inherit {
                " invocation_inherit=true"
            } else {
                ""
            }
        ),
        format!(
            "requirements={}",
            format_registry_compact(&v.requirements_map)
        ),
        format!("invariants={}", format_registry_compact(&v.invariants_map)),
    ];
    if !st.plan.decisions.is_empty() {
        lines.push(format!(
            "decisions={}",
            sanitize_line_val(&st.plan.decisions.join(" ; "))
        ));
    }
    if !v.remaining_criteria.is_empty() {
        lines.push(format!(
            "remaining_criteria={}",
            sanitize_line_val(&v.remaining_criteria.join(" ; "))
        ));
    }
    if st.identity_blockers.is_empty()
        && st.malformed_reasons.is_empty()
        && st.progress.blockers.is_empty()
        && st.dag.blocked_tasks.is_empty()
        && v.context_blockers.is_empty()
        && st.proofs.stale_or_unproven_work.is_empty()
        && v.worktree_attention.is_empty()
    {
        lines.push("blockers=none".to_string());
    } else {
        for (tag, vals) in [
            ("identity_blockers", &st.identity_blockers),
            ("malformed_reasons", &st.malformed_reasons),
            ("progress_blockers", &st.progress.blockers),
            ("context_blockers", &v.context_blockers),
            ("unproven_work", &st.proofs.stale_or_unproven_work),
            ("worktree_attention", &v.worktree_attention),
        ] {
            if !vals.is_empty() {
                lines.push(format!("{tag}={}", sanitize_line_val(&vals.join(";"))));
            }
        }
        for (tid, reason) in &st.dag.blocked_tasks {
            lines.push(format!(
                "blocked|{}|reason={}",
                sanitize_compact_field(tid),
                sanitize_compact_field(reason)
            ));
        }
    }
    if st.reservations.is_empty() {
        lines.push("active_workers=none".to_string());
    } else {
        for res in &st.reservations {
            let mut line = format!(
                "active_worker|{}|agent={}|mode={}|root={}|v={}|fp={}|host={}|class={}|writes={}|reads={}",
                sanitize_compact_field(&res.task_id),
                sanitize_compact_field(&res.agent_id),
                sanitize_compact_field(&res.mode),
                sanitize_compact_field(&res.worker_root),
                sanitize_compact_field(&res.dispatch_plan_version),
                sanitize_compact_field(&res.dispatch_fingerprint),
                sanitize_compact_field(res.host_state.as_str()),
                sanitize_compact_field(res.classification.as_str()),
                sanitize_compact_field(&join_or_none(&res.write_paths)),
                sanitize_compact_field(&join_or_none(&res.read_paths))
            );
            if let Some(seq) = res.attempt_seq {
                line.push_str(&format!(
                    "|attempt_seq={seq}|attempt_id={}",
                    sanitize_compact_field(&res.attempt_id)
                ));
            }
            lines.push(line);
        }
    }
    lines.extend([
        format!("eligible={}", join_or_none(&st.dag.eligible_candidates)),
        format!("active_specs={}", sanitize_line_val(&v.active_specs)),
        format!("active_reads={}", sanitize_line_val(&v.active_reads)),
        format!(
            "verified_dirty_paths={}",
            sanitize_line_val(&v.verified_dirty_paths)
        ),
        format!("local_instructions={}", join_or_none(&v.local_instructions)),
        format!("available_slots={}", v.available_slots),
        format!("next_action={}", sanitize_line_val(&v.next_action)),
        format!(
            "completed=count:{}|ids:{}",
            st.proofs.valid_completed_work.len(),
            join_or_none(comp_ids)
        ),
        format!(
            "open_findings=count:{}|summaries:{}",
            st.open_findings.len(),
            if finding_sums.is_empty() {
                "none".to_string()
            } else {
                sanitize_compact_field(&finding_sums.join(" ; "))
            }
        ),
        format!("verified_receipts={}", join_or_none(&st.ev.valid)),
        format!(
            "evidence_attention={}",
            if ev_att.is_empty() {
                "none".to_string()
            } else {
                sanitize_line_val(&ev_att.join(" ; "))
            }
        ),
        format!(
            "refs=plan:{}|progress:{}|findings:{}|evidence_dir:{}|logs_dir:{}",
            sanitize_compact_field(&v.plan_ref),
            sanitize_compact_field(&v.prog_ref),
            sanitize_compact_field(&v.findings_ref),
            sanitize_compact_field(&v.ev_dir_ref),
            sanitize_compact_field(&v.logs_dir_ref)
        ),
        format!(
            "handover_branch={} handover_head={} handover_completed_tasks={} handover_remaining_tasks={} handover_auth_boundary=no_host_approval_transfer",
            sanitize_compact_field(&st.progress.branch)
                .replace(|c: char| c.is_whitespace() || c == '=', "_"),
            sanitize_compact_field(&st.live_head)
                .replace(|c: char| c.is_whitespace() || c == '=', "_"),
            join_or_none(comp_ids),
            join_or_none(&v.remaining_tasks)
        ),
    ]);
    for (tid, exc) in log_entries {
        lines.push(format!(
            "log_excerpt|{}|{}",
            sanitize_compact_field(tid),
            sanitize_line_val(exc)
        ));
    }
    if omitted_logs > 0 {
        lines.push(format!(
            "log_excerpt|_omitted|(+{omitted_logs} omitted; see logs_dir)"
        ));
    }
    lines.push(budget.to_compact_line());
    lines.join("\n")
}

pub(crate) fn render_resume_packet(
    st: &RunState,
    fmt: &str,
    ctx_cfg: &crate::config::ContextConfig,
    max_concurrency: usize,
) -> (String, i32) {
    let available_slots = compute_available_slots(st, max_concurrency);
    let next_action = compute_resume_next_action(st, available_slots);
    let has_unhealthy_res = st.reservations.iter().any(is_unhealthy_reservation);
    let mut ev_attention: Vec<String> = Vec::with_capacity(
        st.ev.stale.len() + st.ev.missing.len() + st.ev.failed.len() + st.ev.unproven.len(),
    );
    for (tag, items) in [
        ("stale", &st.ev.stale),
        ("missing", &st.ev.missing),
        ("failed", &st.ev.failed),
        ("unproven", &st.ev.unproven),
    ] {
        for x in items {
            ev_attention.push(format!("{tag}:{x}"));
        }
    }
    let (resume_tag, eff_exit) = if !st.snapshot_stable
        || !st.identity_blockers.is_empty()
        || !st.malformed_reasons.is_empty()
        || st.ownership_status == "owned_by_live_peer_worktree"
    {
        ("RESUME_BLOCKED", 2)
    } else if !ev_attention.is_empty()
        || !st.proofs.stale_or_unproven_work.is_empty()
        || !st.dag.inv.items.is_empty()
        || has_unhealthy_res
        || next_action == "resolve_blockers"
        || !st.progress.blockers.is_empty()
        || has_run_level_worktree_blocker(st)
        || has_non_integration_dirty_wt_attention(st)
        || has_attention_dag_task(st)
    {
        ("RESUME_ATTENTION", 2)
    } else {
        ("RESUME_OK", 0)
    };
    let plan_id = if !st.plan.plan_id.trim().is_empty() {
        st.plan.plan_id.trim()
    } else {
        st.progress.plan_id.trim()
    };
    let (local_instructions, context_blockers) = collect_resume_local_instructions(st);
    let (resume_tag, eff_exit, next_action) = if !context_blockers.is_empty() {
        ("RESUME_BLOCKED", 2, "resolve_blockers".to_string())
    } else {
        (resume_tag, eff_exit, next_action)
    };

    let completed_set: HashSet<&str> = st
        .proofs
        .valid_completed_work
        .iter()
        .map(String::as_str)
        .collect();
    let remaining_tasks: Vec<String> = st
        .plan
        .tasks
        .iter()
        .filter(|t| !completed_set.contains(t.id.as_str()))
        .map(|t| t.id.clone())
        .collect();
    let remaining_criteria: Vec<String> = st
        .plan
        .tasks
        .iter()
        .filter(|t| !completed_set.contains(t.id.as_str()) && !t.acceptance_criteria.is_empty())
        .map(|t| {
            format!(
                "{}: {}",
                t.id,
                truncate_summary_item(&t.acceptance_criteria.join("; "), 180, "... (see plan)")
            )
        })
        .collect();
    let worktree_attention: Vec<String> = st
        .wt_report
        .entries
        .iter()
        .filter(|w| is_worktree_attention_entry(st, w))
        .map(|w| {
            let reason = if w.reasons.is_empty() {
                "dirty".to_string()
            } else {
                w.reasons.join(",")
            };
            format!("{}:{}({})", w.root, w.class.as_str(), reason)
        })
        .collect();
    let bounded_findings: Vec<String> = st
        .open_findings
        .iter()
        .map(|f| truncate_summary_item(f, 200, "... (see findings.md)"))
        .collect();

    let view = ResumePacketView {
        st,
        resume_tag,
        plan_id,
        wt_root_disp: display_clean(&st.wt_root),
        requirements_map: combined_registry_map(
            &st.plan.reqs_registry,
            &st.plan.unindexed_reqs,
            "REQ_U",
        ),
        invariants_map: combined_registry_map(
            &st.plan.invariants_registry,
            &st.plan.unindexed_invariants,
            "INV_U",
        ),
        remaining_criteria,
        remaining_tasks,
        worktree_attention,
        active_specs: join_reservation_paths(&st.reservations, true),
        active_reads: join_reservation_paths(&st.reservations, false),
        verified_dirty_paths: compute_verified_dirty_paths(st),
        local_instructions,
        context_blockers,
        available_slots,
        next_action,
        plan_ref: plan_file_display(st),
        prog_ref: display_clean(&st.run_dir.join("progress.md")),
        findings_ref: display_clean(&st.run_dir.join("findings.md")),
        ev_dir_ref: display_clean(&st.run_dir.join("evidence")),
        logs_dir_ref: display_clean(&st.run_dir.join("logs")),
    };
    let is_json = fmt.eq_ignore_ascii_case("json");

    let all_logs: Vec<(String, String)> = st
        .ev
        .log_excerpts
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let render_variant = |omitted: [usize; 4],
                          mode: &str,
                          status: &str,
                          omitted_optional: usize,
                          action_hint: &str|
     -> (String, usize) {
        let keep_logs = all_logs.len().saturating_sub(omitted[0]);
        let log_slice = &all_logs[..keep_logs];
        let comp_ids = build_trimmed_list(&st.proofs.valid_completed_work, omitted[1]);
        let ev_att = build_trimmed_list(&ev_attention, omitted[2]);
        let finding_sums = build_trimmed_list(&bounded_findings, omitted[3]);

        render_packet_with_measured_bytes(|measured_bytes| {
            let budget = PacketBudgetMeta {
                mode,
                bytes: measured_bytes,
                max_bytes: ctx_cfg.packet_max_bytes,
                status,
                omitted_optional,
                action_hint,
            };
            if is_json {
                render_resume_packet_json(
                    &view,
                    &finding_sums,
                    &ev_att,
                    &comp_ids,
                    log_slice,
                    omitted[0],
                    budget,
                )
            } else {
                render_resume_packet_compact(
                    &view,
                    &finding_sums,
                    &ev_att,
                    &comp_ids,
                    log_slice,
                    omitted[0],
                    budget,
                )
            }
        })
    };

    // v2.7 priority order: trim optional log_excerpts FIRST -> completed_ids -> evidence_attention -> open_findings LAST.
    render_adaptive_packet(
        ctx_cfg,
        [
            all_logs.len(),
            st.proofs.valid_completed_work.len(),
            ev_attention.len(),
            bounded_findings.len(),
        ],
        eff_exit,
        render_variant,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guard::test_support::init_test_repo;

    #[test]
    fn f14_exact_receipt_lookup_precedence() {
        let (dir_guard, _state) = init_test_repo("f14-receipt-precedence");
        let run_dir = dir_guard.path.join("run");
        let ev_dir = run_dir.join("evidence");
        fs::create_dir_all(&ev_dir).unwrap();

        let p_prefix = ev_dir.join("T1-a.verify");
        let p_exact_rcpt = ev_dir.join("T1.receipt");
        let p_exact_ver = ev_dir.join("T1.verify");
        let p_explicit = ev_dir.join("custom.receipt");

        // 1. T1.receipt alongside T1-a.verify (`'-'` < `'.'` in ASCII) MUST prefer T1.receipt.
        fs::write(&p_prefix, "prefix\n").unwrap();
        fs::write(&p_exact_rcpt, "exact-receipt\n").unwrap();
        let mut idx = EvidenceDirIndex::for_run_dir(&run_dir);
        assert_eq!(
            idx.find_task_receipt_candidate(&run_dir, None, "T1"),
            Some(p_exact_rcpt.clone()),
            "exact T1.receipt must win over prefix fallback T1-a.verify"
        );

        // 2. Adding exact T1.verify beats both T1.receipt and T1-a.verify.
        fs::write(&p_exact_ver, "exact-verify\n").unwrap();
        let mut idx = EvidenceDirIndex::for_run_dir(&run_dir);
        assert_eq!(
            idx.find_task_receipt_candidate(&run_dir, None, "T1"),
            Some(p_exact_ver.clone()),
            "exact T1.verify must win over T1.receipt and T1-a.verify"
        );

        // 3. Valid explicit reference has highest priority over exact T1.verify.
        fs::write(&p_explicit, "explicit\n").unwrap();
        let mut idx = EvidenceDirIndex::for_run_dir(&run_dir);
        let row = ParsedProgressRow {
            id: "T1".to_string(),
            verification: "evidence/custom.receipt".to_string(),
            ..Default::default()
        };
        assert_eq!(
            idx.find_task_receipt_candidate(&run_dir, Some(&row), "T1"),
            Some(expand_windows_long_existing_prefix(&p_explicit)),
            "valid explicit reference must win over exact T1.verify"
        );

        // 4. Case-sensitive identity: only lowercase t1.* present -> lookup for "T1" returns None.
        let run_ci = dir_guard.path.join("run_ci");
        let ev_ci = run_ci.join("evidence");
        fs::create_dir_all(&ev_ci).unwrap();
        fs::write(ev_ci.join("t1.receipt"), "lower-receipt\n").unwrap();
        fs::write(ev_ci.join("t1-a.verify"), "lower-prefix\n").unwrap();
        let mut idx_ci = EvidenceDirIndex::for_run_dir(&run_ci);
        assert_eq!(
            idx_ci.find_task_receipt_candidate(&run_ci, None, "T1"),
            None
        );
        assert_eq!(
            idx_ci.find_task_receipt_candidate(&run_ci, None, "t1"),
            Some(ev_ci.join("t1.receipt"))
        );
    }

    #[test]
    fn sr04_sr08_case_insensitive_receipt_extension_and_exact_case_parent_match() {
        let (dir_guard, _state) = init_test_repo("sr04-sr08-packets");
        let run_dir = dir_guard.path.join("run");
        let ev_dir = run_dir.join("evidence");
        fs::create_dir_all(&ev_dir).unwrap();

        let upper_rcpt = ev_dir.join("T2.VERIFY");
        fs::write(&upper_rcpt, "upper-ext\n").unwrap();
        let mut idx = EvidenceDirIndex::for_run_dir(&run_dir);
        assert_eq!(
            idx.find_task_receipt_candidate(&run_dir, None, "T2"),
            Some(upper_rcpt.clone()),
            "SR-08: uppercase .VERIFY extension must be indexed and discoverable"
        );
        assert!(
            idx.path_matches_exact_case(&run_dir, &upper_rcpt),
            "SR-04: canonical parent matching must succeed for valid receipt path"
        );
        assert!(
            !idx.path_matches_exact_case(&run_dir, &ev_dir.join("t2.verify")),
            "SR-04: filename case mismatch must still fail exact-case match"
        );
    }

    #[test]
    fn v293_pre_measured_bytes_converges_across_power_of_10_boundaries() {
        use std::cell::Cell;
        for pad in [0usize, 85, 90, 91, 988, 989, 990, 9987, 9988, 9990] {
            let calls = Cell::new(0usize);
            let filler = "x".repeat(pad);
            let (out, len) = render_packet_with_measured_bytes(|b| {
                calls.set(calls.get() + 1);
                format!("bytes={b};{filler}\n")
            });
            assert_eq!(out.len(), len);
            assert!(out.starts_with(&format!("bytes={len};")));
            assert!(
                calls.get() <= 2,
                "pad={pad} took {} renders instead of <= 2",
                calls.get()
            );
        }
    }
}
