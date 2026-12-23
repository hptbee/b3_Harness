use std::collections::{btree_map::Entry, BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

use crate::error::{fail, B3Error};
use crate::fs::{
    has_control_chars, is_reparse_or_symlink_meta, is_unc_or_network_path, normalize_path_value,
    normalize_repo_root, resolve_safe_repo_write_path, sort_ordinal, split_csv_list,
    strip_unsafe_control_chars, test_path_match,
};
use crate::guard::fingerprint::{hash_contract, ContractFingerprintInput};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanKind {
    Ship,
    ResearchShip,
}

impl PlanKind {
    pub fn as_str(self) -> &'static str {
        match self {
            PlanKind::Ship => "ship",
            PlanKind::ResearchShip => "research-ship",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepEdge {
    pub target_id: String,
    pub required_stage: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlanTask {
    pub id: String,
    pub question: String,
    pub current_knowledge: String,
    pub scope: Vec<String>,
    pub watched_paths: Vec<String>,
    pub depends_on: Vec<DepEdge>,
    pub(crate) depends_on_explicit_empty: bool,
    pub raw_depends_on_errors: Vec<String>,
    pub order_after: Vec<String>,
    pub reqs: Vec<String>,
    pub interfaces: Vec<String>,
    pub(crate) interfaces_explicit_empty: bool,
    pub consumed_outputs: Vec<String>,
    pub(crate) consumed_outputs_normalized: bool,
    pub acceptance_criteria: Vec<String>,
    pub verification: String,
    pub required_cases: Vec<String>,
    pub claims: Vec<String>,
    pub sources: Vec<String>,
    pub evidence_conditions: Vec<String>,
    pub implication: String,
    pub duration_ms: Option<u64>,
    pub malformed_fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlanClaim {
    pub claim_id: String,
    pub unit: String,
    pub class: String,
    pub source_id: String,
    pub source_loc: String,
    pub depends_on_claims: Vec<String>,
    pub conditions: Vec<String>,
    pub dispute_status: String,
    pub uncertainty: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PlanSource {
    pub source_id: String,
    pub ref_and_edition: String,
    pub local_path: String,
    pub manifest_ref: String,
    pub freshness_conditions: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalPlan {
    pub kind: PlanKind,
    pub plan_id: String,
    pub version: String,
    pub scope_section: Vec<String>,
    pub exclusions_section: Vec<String>,
    pub canonical_checks: String,
    pub reqs_registry: BTreeMap<String, String>,
    pub invariants_registry: BTreeMap<String, String>,
    pub shared_contracts: BTreeMap<String, String>,
    duplicate_registry_id: Option<(String, &'static str)>,
    pub(crate) plan_malformed_fields: Vec<String>,
    pub unindexed_reqs: Vec<String>,
    pub unindexed_invariants: Vec<String>,
    pub unindexed_contracts: Vec<String>,
    pub decisions: Vec<String>,
    pub plan_fingerprint: String,
    pub whole_plan_fingerprint: String,
    pub declared_risk: String,
    pub declared_size: String,
    pub research_questions: Vec<String>,
    pub tasks: Vec<PlanTask>,
    pub claims: Vec<PlanClaim>,
    pub sources: Vec<PlanSource>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskGraphInfo {
    pub id: String,
    pub fingerprint: String,
    pub prereqs_direct: Vec<String>,
    pub prereqs_transitive: Vec<String>,
    pub dependents_direct: Vec<String>,
    pub dependents_transitive: Vec<String>,
    pub unlock_count: usize,
    pub status: &'static str,
    pub reason: String,
    pub on_critical_path: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidationItem {
    pub id: String,
    pub kind: &'static str,
    pub stage: &'static str,
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub struct PlanCheckOptions<'a> {
    pub plan_path: &'a str,
    pub evidence_index_path: &'a str,
    pub baseline_plan_path: &'a str,
    pub baseline_evidence_index_path: &'a str,
    pub verified_outputs_csv: &'a str,
    pub active_tasks_csv: &'a str,
    pub completed_tasks_csv: &'a str,
    pub changed_tasks_csv: &'a str,
    pub changed_reqs_csv: &'a str,
    pub changed_contracts_csv: &'a str,
    pub changed_sources_csv: &'a str,
    pub changed_claims_csv: &'a str,
    pub changed_paths_csv: &'a str,
    pub mode: &'a str,
    pub repo_root: &'a str,
}

fn plan_err(code: &str, entity: &str, detail: &str) -> B3Error {
    fail(format!("PLAN_INVALID: {code}:{entity}:{detail}"), 1)
}

fn is_valid_id(raw: &str) -> bool {
    !raw.is_empty()
        && raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn is_tbd_placeholder(raw: &str) -> bool {
    let t = raw.trim();
    if t.is_empty() {
        return false;
    }
    if t.chars().all(|c| c == '?') {
        return true;
    }
    let lower = t.to_ascii_lowercase();
    for kw in ["tbd", "todo", "fixme", "tba"] {
        if let Some(rest) = lower.strip_prefix(kw) {
            // "Todo" can name a product feature or directory. Require an
            // explicit marker in that case instead of treating prose as a stub.
            if rest.is_empty()
                || rest.trim_start().starts_with([':', '(', '['])
                || (kw != "todo" && rest.starts_with(char::is_whitespace))
            {
                return true;
            }
        }
    }
    // Single angle-bracket placeholder like `<fill later>`, `<behavior>`, or `<if >=M/>=MEDIUM>` — exclude nested generics (`<Vec<Item>>`) and HTML tags (`<span>`).
    if let Some(inner) = t.strip_prefix('<').and_then(|s| s.strip_suffix('>')) {
        if !inner.is_empty()
            && !inner.contains('<')
            && (!inner.contains('>') || inner.contains(">="))
            && !inner.starts_with('/')
            && !inner.eq_ignore_ascii_case("span")
            && !inner.eq_ignore_ascii_case("div")
            && !inner.eq_ignore_ascii_case("br")
            && !inner.eq_ignore_ascii_case("hr")
        {
            return true;
        }
    }
    false
}

fn is_path_placeholder(raw: &str) -> bool {
    let t = raw.trim();
    if is_tbd_placeholder(t) {
        return true;
    }
    // Reject angle-bracket placeholder segments inside paths (e.g. `src/<file>.ts`) while
    // allowing real directory names such as `todo/src/app.ts` or `todo-client/src/view.ts`.
    t.split(['/', '\\']).any(|seg| {
        seg.find('<')
            .zip(seg.rfind('>'))
            .is_some_and(|(a, b)| a < b && is_tbd_placeholder(&seg[a..=b]))
    })
}

fn is_criterion_label(label: &str) -> bool {
    let lower = label.trim().to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "failure/nfr" | "failure" | "failure-mode" | "failure_mode"
    ) {
        return true;
    }
    for prefix in ["ac", "nfr"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if rest
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
            {
                return true;
            }
        }
    }
    false
}

fn is_ac_placeholder(raw: &str) -> bool {
    let t = raw.trim();
    if t.is_empty() {
        return true;
    }
    if let Some((lhs, rhs)) = t.split_once(':') {
        if is_criterion_label(lhs) {
            let payload = rhs.trim();
            return payload.is_empty() || is_tbd_placeholder(payload);
        }
    }
    is_tbd_placeholder(t)
}

pub(crate) fn is_safe_plan_rel_path(p: &str) -> bool {
    let norm = p.trim();
    !norm.is_empty()
        && norm != "."
        && !norm.starts_with('/')
        && !norm.starts_with('~')
        && !crate::fs::has_dotdot_segment(&norm.replace('\\', "/"))
        && !norm.contains("//")
        && !has_control_chars(norm)
        && !norm
            .bytes()
            .any(|b| matches!(b, b';' | b'=' | b'|' | b':' | b'*' | b'?' | b'\r' | b'\n'))
}

pub(crate) fn task_id_list(raw: &str) -> Vec<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw == "none" {
        return Vec::new();
    }
    let contents = if (raw.starts_with('[') && raw.ends_with(']'))
        || (raw.starts_with('(') && raw.ends_with(')'))
    {
        &raw[1..raw.len() - 1]
    } else {
        raw
    };
    contents
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

fn outer_pair_wraps_whole(s: &str, open: char, close: char) -> bool {
    let mut chars = s.char_indices();
    if chars.next().map(|(_, c)| c) != Some(open) || !s.ends_with(close) || s.len() < 2 {
        return false;
    }
    let mut depth = 1usize;
    let last_idx = s.len() - close.len_utf8();
    for (idx, c) in chars {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return idx == last_idx;
            }
        }
    }
    false
}

fn split_top_level_csv(raw: &str, stop_at_semicolon: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut angle = 0usize;
    let mut in_backticks = false;
    let bytes = raw.as_bytes();
    let mut end = raw.len();
    for (idx, ch) in raw.char_indices() {
        if ch == '`' {
            if in_backticks {
                in_backticks = false;
            } else if raw[idx + 1..].contains('`') {
                in_backticks = true;
            }
            continue;
        }
        if in_backticks {
            continue;
        }
        let prev = idx.checked_sub(1).map(|p| bytes[p] as char);
        let next = raw[idx + ch.len_utf8()..].chars().next();
        match ch {
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            '{' => brace += 1,
            '}' => brace = brace.saturating_sub(1),
            '<' if !matches!(prev, Some('-' | '='))
                && next != Some('=')
                && raw[idx + 1..].contains('>') =>
            {
                angle += 1;
            }
            '>' if angle > 0 && !matches!(prev, Some('-' | '=')) => {
                angle -= 1;
            }
            ';' if stop_at_semicolon && paren == 0 && bracket == 0 && brace == 0 && angle == 0 => {
                end = idx;
                break;
            }
            ',' if paren == 0 && bracket == 0 && brace == 0 && angle == 0 => {
                let part = raw[start..idx].trim();
                if !part.is_empty() {
                    out.push(part.to_string());
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = raw[start..end].trim();
    if !tail.is_empty() {
        out.push(tail.to_string());
    }
    out
}

pub(crate) fn split_structured_contract_items(raw: &str) -> Vec<String> {
    let mut trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "[]" || trimmed.eq_ignore_ascii_case("none") {
        return Vec::new();
    }
    if outer_pair_wraps_whole(trimmed, '[', ']') {
        trimmed = trimmed[1..trimmed.len() - 1].trim();
        if trimmed.is_empty() || trimmed == "[]" || trimmed.eq_ignore_ascii_case("none") {
            return Vec::new();
        }
    }
    split_top_level_csv(trimmed, true)
}

fn strip_csv_items_raw(raw: &str) -> Vec<String> {
    let mut trimmed = raw.trim();
    if outer_pair_wraps_whole(trimmed, '[', ']') || outer_pair_wraps_whole(trimmed, '(', ')') {
        trimmed = &trimmed[1..trimmed.len() - 1];
    }
    let t = trimmed.trim();
    if t.is_empty() || t == "[]" || t.eq_ignore_ascii_case("none") {
        return Vec::new();
    }
    split_top_level_csv(t, false)
}

fn parse_dep_item(raw: &str) -> Result<DepEdge, String> {
    let t = raw.trim();
    if t.is_empty() || is_tbd_placeholder(t) {
        return Err(format!("malformed dependency '{t}'"));
    }
    let split = t
        .split_once('@')
        .or_else(|| t.split_once(':'))
        .or_else(|| t.strip_suffix(')').and_then(|s| s.split_once('(')));
    let (tid, st) = match split {
        Some((l, r)) => {
            let st_t = r.trim();
            if st_t.is_empty() {
                return Err(format!("malformed dependency '{t}'"));
            }
            (l.trim(), Some(st_t.to_string()))
        }
        None => (t, None),
    };
    if !is_valid_id(tid) {
        return Err(format!("malformed dependency '{t}'"));
    }
    Ok(DepEdge {
        target_id: tid.to_string(),
        required_stage: st,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Availability {
    None,
    OutputReady,
    Integrated,
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct QualifiedState {
    stage_mask: u16,
    availability: Availability,
}

fn stage_bit(c: char) -> u16 {
    1u16 << (c as u8 - b'C')
}

fn parse_research_stage_char(raw: &str) -> Option<char> {
    let t = raw.trim();
    if t.len() == 1 {
        let c = t.as_bytes()[0].to_ascii_uppercase();
        if (b'C'..=b'K').contains(&c) {
            return Some(c as char);
        }
    }
    None
}

/// Canonicalizes a Research Ship unit output stage (`C..=K`), distinct from
/// campaign-level lifecycle phases (`A`, `B`). Single source of truth shared with `runs.rs`.
pub(crate) fn canonical_research_output_stage(raw: &str) -> Option<String> {
    parse_research_stage_char(raw).map(|c| c.to_string())
}

fn parse_stage_mask(raw: &str) -> u16 {
    let t = raw.trim();
    if let Some((start_s, end_s)) = t.split_once("..") {
        let (Some(a), Some(b)) = (
            parse_research_stage_char(start_s),
            parse_research_stage_char(end_s),
        ) else {
            return 0;
        };
        if a > b {
            return 0;
        }
        return (a..=b).fold(0u16, |acc, c| acc | stage_bit(c));
    }
    let mut mask = 0u16;
    for part in t.split('+') {
        let Some(c) = parse_research_stage_char(part) else {
            return 0;
        };
        mask |= stage_bit(c);
    }
    mask
}

fn format_stage_mask(mask: u16) -> Option<String> {
    if mask == 0 {
        return None;
    }
    let parts: Vec<String> = ('C'..='K')
        .filter(|&c| (mask & stage_bit(c)) != 0)
        .map(|c| c.to_string())
        .collect();
    (!parts.is_empty()).then(|| parts.join("+"))
}

fn parse_availability(raw: &str) -> Option<Availability> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "output_ready" => Some(Availability::OutputReady),
        "integrated" => Some(Availability::Integrated),
        "verified_unavailable" => Some(Availability::Unavailable),
        _ => None,
    }
}

fn parse_qualified_state(kind: PlanKind, raw: &str) -> Option<QualifiedState> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    if let Some(av) = parse_availability(t) {
        return Some(QualifiedState {
            stage_mask: 0,
            availability: av,
        });
    }
    if kind == PlanKind::Ship {
        return None;
    }
    if let Some((st_part, av_part)) = t.split_once(':') {
        let mask = parse_stage_mask(st_part);
        let av = parse_availability(av_part)?;
        return (mask != 0).then_some(QualifiedState {
            stage_mask: mask,
            availability: av,
        });
    }
    let mask = parse_stage_mask(t);
    (mask != 0).then_some(QualifiedState {
        stage_mask: mask,
        availability: Availability::None,
    })
}

fn canonical_stage_token(kind: PlanKind, raw: &str) -> Option<String> {
    let qs = parse_qualified_state(kind, raw)?;
    let av_str = match qs.availability {
        Availability::None => None,
        Availability::OutputReady => Some("output_ready"),
        Availability::Integrated => Some("integrated"),
        Availability::Unavailable => Some("verified_unavailable"),
    };
    match (format_stage_mask(qs.stage_mask), av_str) {
        (Some(s), Some(a)) => Some(format!("{s}:{a}")),
        (Some(s), None) => Some(s),
        (None, Some(a)) => Some(a.to_string()),
        (None, None) => None,
    }
}

fn is_source_id(raw: &str) -> bool {
    let t = raw.trim();
    t.starts_with('S') && t.len() > 1 && t[1..].bytes().all(|b| b.is_ascii_digit())
}

pub(crate) fn is_unresolved_marker(raw: &str) -> bool {
    let t = raw.trim();
    t.is_empty()
        || is_path_placeholder(t)
        || t.eq_ignore_ascii_case("none")
        || t.eq_ignore_ascii_case("pending")
        || t.eq_ignore_ascii_case("unresolved")
        || t.eq_ignore_ascii_case("search")
}

fn is_unresolved_source_record(src: &PlanSource) -> bool {
    is_unresolved_marker(&src.local_path) || is_unresolved_marker(&src.manifest_ref)
}

fn push_checked_paths(
    dest: &mut Vec<String>,
    malformed: &mut Vec<String>,
    field: &str,
    val: &str,
    flag_empty_tbd: bool,
) {
    if flag_empty_tbd && is_path_placeholder(val) {
        malformed.push(field.to_string());
        return;
    }
    for p in strip_csv_items_raw(val) {
        let p = strip_outer_backticks(&p);
        if is_path_placeholder(p) {
            malformed.push(field.to_string());
        } else {
            let norm = normalize_path_value(p);
            if !norm.is_empty() && !dest.contains(&norm) {
                dest.push(norm);
            }
        }
    }
}

fn parse_registry_bullet(line: &str) -> Option<(String, String)> {
    let body = line.trim().strip_prefix("- ")?.trim();
    let (id_part, rest) = body.split_once(':')?;
    let id = id_part.trim();
    if !is_valid_id(id) {
        return None;
    }
    Some((id.to_string(), rest.trim().to_string()))
}

fn insert_registry_entry(
    registry: &mut BTreeMap<String, String>,
    id: String,
    body: String,
    kind: &'static str,
    duplicate: &mut Option<(String, &'static str)>,
) -> bool {
    match registry.entry(id) {
        Entry::Vacant(entry) => {
            entry.insert(body);
            true
        }
        Entry::Occupied(entry) => {
            duplicate.get_or_insert_with(|| (entry.key().clone(), kind));
            false
        }
    }
}

fn is_bullet_key(trimmed: &str, key: &str) -> Option<String> {
    let body = trimmed.strip_prefix("- ")?;
    let (lhs, rhs) = body.split_once(':')?;
    if lhs.trim().eq_ignore_ascii_case(key) {
        Some(rhs.trim().to_string())
    } else {
        None
    }
}

fn push_unindexed_line(dest: &mut Vec<String>, trim: &str) {
    if trim.is_empty() || trim.starts_with('|') && trim.contains("---") {
        return;
    }
    let clean = trim.strip_prefix("- ").unwrap_or(trim).trim();
    if !clean.is_empty() && !clean.eq_ignore_ascii_case("none") {
        dest.push(clean.to_string());
    }
}

fn push_consumed_raw_entry(dest: &mut Vec<String>, raw: &str) {
    let t = raw.trim();
    if !t.is_empty() && !t.eq_ignore_ascii_case("none") && t != "[]" {
        dest.push(t.to_string());
    }
}

/// Splits an inline `required_cases:` value on top-level `;` while respecting JSON `{...}` nesting
/// and double-quoted strings with backslash escapes.
fn split_required_cases_semicolons(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut brace_depth = 0usize;
    let mut in_quotes = false;
    let mut escaped = false;
    let mut start = 0usize;
    for (idx, c) in s.char_indices() {
        if in_quotes {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                in_quotes = false;
            }
            continue;
        }
        match c {
            '"' if brace_depth > 0 => in_quotes = true,
            '{' => brace_depth += 1,
            '}' => brace_depth = brace_depth.saturating_sub(1),
            ';' if brace_depth == 0 => {
                parts.push(&s[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    parts.push(&s[start..]);
    parts
}

fn split_top_level_semicolons(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut angle = 0usize;
    let mut in_backticks = false;
    let mut commentary = false;
    let mut start = 0usize;
    let bytes = s.as_bytes();
    let last_angle_close = s.rfind('>');
    for (idx, c) in s.char_indices() {
        if c == '`' {
            if in_backticks {
                in_backticks = false;
            } else if s[idx + 1..].contains('`') {
                in_backticks = true;
            }
            continue;
        }
        if in_backticks {
            continue;
        }
        let prev_byte = idx.checked_sub(1).map(|p| bytes[p] as char);
        let next_ch = s[idx + c.len_utf8()..].chars().next();
        match c {
            '(' => paren += 1,
            ')' => paren = paren.saturating_sub(1),
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            '—' | '–' if paren == 0 && bracket == 0 && angle == 0 => commentary = true,
            '-' if paren == 0
                && bracket == 0
                && angle == 0
                && prev_byte.is_some_and(|prev| prev.is_ascii_whitespace())
                && next_ch.is_some_and(char::is_whitespace) =>
            {
                commentary = true;
            }
            '<' if paren == 0
                && bracket == 0
                && !commentary
                && !matches!(prev_byte, Some('-' | '='))
                && next_ch != Some('=')
                && !(prev_byte.is_some_and(|prev| prev.is_ascii_whitespace())
                    && next_ch.is_some_and(char::is_whitespace))
                && last_angle_close.is_some_and(|close| close > idx) =>
            {
                angle += 1;
            }
            '>' if paren == 0
                && bracket == 0
                && angle > 0
                && !matches!(prev_byte, Some('-' | '=')) =>
            {
                angle -= 1;
            }
            ';' if paren == 0 && bracket == 0 && angle == 0 => {
                let piece = s[start..idx].trim();
                if !piece.is_empty() {
                    parts.push(piece);
                }
                start = idx + c.len_utf8();
                commentary = false;
            }
            _ => {}
        }
    }
    let tail = s[start..].trim();
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn push_interface_entry(task: &mut PlanTask, raw: &str) {
    let vtrim = raw.trim();
    if vtrim.is_empty() {
        return;
    }
    let semi_parts = split_top_level_semicolons(vtrim);
    if semi_parts.len() > 1
        && semi_parts
            .iter()
            .all(|s| split_interface_directive(s).is_some())
    {
        for part in semi_parts {
            task.interfaces.push(part.to_string());
            if let Some((false, c_body)) = split_interface_directive(part) {
                push_consumed_raw_entry(&mut task.consumed_outputs, c_body);
            }
        }
        return;
    }
    task.interfaces.push(vtrim.to_string());
    if let Some((false, c_body)) = split_interface_directive(vtrim) {
        push_consumed_raw_entry(&mut task.consumed_outputs, c_body);
    }
}

/// Parses a Ship `master-plan.md` or Research Ship `research-plan.md` along with optional `evidence-index.md`.
pub fn parse_plan_markdown(plan_md: &str, evidence_md: Option<&str>) -> CanonicalPlan {
    let mut is_research = plan_md
        .lines()
        .any(|l| l.trim_start().starts_with("# Research Plan:"));

    let whole_plan_fingerprint =
        crate::guard::fingerprint::compute_whole_plan_fingerprint(plan_md, evidence_md);
    let plan_fingerprint = whole_plan_fingerprint[..16].to_string();
    let mut plan_id = String::new();
    let mut version = String::new();
    let mut scope_section = Vec::new();
    let mut exclusions_section = Vec::new();
    let mut canonical_checks = String::new();
    let mut reqs_registry = BTreeMap::new();
    let mut invariants_registry = BTreeMap::new();
    let mut shared_contracts = BTreeMap::new();
    let mut duplicate_registry_id = None;
    let mut plan_malformed_fields: Vec<String> = Vec::new();
    let mut seen_header_fields: BTreeMap<&'static str, String> = BTreeMap::new();
    let mut seen_task_keys: BTreeMap<&'static str, String> = BTreeMap::new();
    let mut unindexed_reqs = Vec::new();
    let mut unindexed_invariants = Vec::new();
    let mut unindexed_contracts = Vec::new();
    let mut decisions = Vec::new();
    let mut research_questions = Vec::new();
    let mut declared_risk = String::new();
    let mut declared_size = String::new();
    let mut tasks: Vec<PlanTask> = Vec::new();

    #[derive(Copy, Clone, PartialEq, Eq)]
    enum Section {
        Header,
        SizeCheck,
        Scope,
        Exclusions,
        TechnicalContext,
        OriginalReqs,
        Invariants,
        SharedContracts,
        Decisions,
        ResearchQuestions,
        Tasks,
        Other,
    }

    #[derive(Copy, Clone, PartialEq, Eq)]
    enum NestedTarget {
        None,
        AcceptanceCriteria,
        Interfaces,
        ConsumedOutputs,
        EvidenceConditions,
        RequiredCases,
    }

    let mut section = Section::Header;
    let mut cur_task: Option<PlanTask> = None;
    let mut cur_contract: Option<(String, bool)> = None;
    let mut nested = NestedTarget::None;

    for raw_line in plan_md.lines() {
        let trim_end = raw_line.trim_end();
        let trim = trim_end.trim();
        let indent = raw_line.len() - raw_line.trim_start_matches(' ').len();

        if let Some(h_raw) = trim.strip_prefix("## ") {
            if let Some(t) = cur_task.take() {
                tasks.push(t);
            }
            cur_contract = None;
            nested = NestedTarget::None;
            let h = h_raw.trim().to_ascii_lowercase();
            section = if h == "scope" {
                Section::Scope
            } else if h.starts_with("size and split") || h == "size" {
                Section::SizeCheck
            } else if h == "exclusions" {
                Section::Exclusions
            } else if h.starts_with("technical context") {
                Section::TechnicalContext
            } else if h.starts_with("original requirements") || h == "requirements" {
                Section::OriginalReqs
            } else if h.starts_with("invariants") {
                Section::Invariants
            } else if h.starts_with("shared contracts") {
                Section::SharedContracts
            } else if h.starts_with("decisions")
                || h.starts_with("accepted decisions")
                || h.starts_with("plan changes")
            {
                Section::Decisions
            } else if h.starts_with("research question") || h == "questions" {
                is_research = true;
                Section::ResearchQuestions
            } else if h.starts_with("tasks") || h.starts_with("units") {
                if h.starts_with("units") {
                    is_research = true;
                }
                Section::Tasks
            } else {
                Section::Other
            };
            continue;
        }

        if let Some(h3_raw) = trim.strip_prefix("### ") {
            if section == Section::SharedContracts {
                let id = h3_raw.trim().to_string();
                let inserted = insert_registry_entry(
                    &mut shared_contracts,
                    id.clone(),
                    String::new(),
                    "shared contract",
                    &mut duplicate_registry_id,
                );
                cur_contract = Some((id, inserted));
                continue;
            }
            let tid_peek = h3_raw
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches(':');
            let looks_like_unit = tid_peek.starts_with('U')
                && tid_peek.len() > 1
                && tid_peek[1..].bytes().all(|b| b.is_ascii_digit());
            let in_preamble_section = matches!(
                section,
                Section::Header
                    | Section::Scope
                    | Section::Exclusions
                    | Section::TechnicalContext
                    | Section::OriginalReqs
                    | Section::Invariants
                    | Section::ResearchQuestions
            );
            if section == Section::Tasks
                || (in_preamble_section && (is_research || looks_like_unit))
            {
                if let Some(t) = cur_task.take() {
                    tasks.push(t);
                }
                cur_contract = None;
                nested = NestedTarget::None;
                section = Section::Tasks;
                let tid = tid_peek.to_string();
                if looks_like_unit {
                    is_research = true;
                }
                cur_task = Some(PlanTask {
                    id: tid,
                    ..Default::default()
                });
                seen_task_keys.clear();
                continue;
            }
            continue;
        }

        let record_unique_header = |seen: &mut BTreeMap<&'static str, String>,
                                    malformed: &mut Vec<String>,
                                    slot: &mut String,
                                    key: &'static str,
                                    canon_val: String| {
            if let Some(prev) = seen.get(key) {
                if prev != &canon_val {
                    let msg = format!("conflicting plan field '{key}'");
                    if !malformed.iter().any(|m| m == &msg) {
                        malformed.push(msg);
                    }
                    slot.clear();
                }
            } else {
                seen.insert(key, canon_val.clone());
                *slot = canon_val;
            }
        };

        match section {
            Section::Header | Section::SizeCheck => {
                if let Some(rk) = is_bullet_key(trim, "risk") {
                    record_unique_header(
                        &mut seen_header_fields,
                        &mut plan_malformed_fields,
                        &mut declared_risk,
                        "risk",
                        rk.trim().to_ascii_uppercase(),
                    );
                } else if let Some(sz) = is_bullet_key(trim, "estimate") {
                    record_unique_header(
                        &mut seen_header_fields,
                        &mut plan_malformed_fields,
                        &mut declared_size,
                        "estimate",
                        normalize_declared_size(&sz),
                    );
                } else if section == Section::Header {
                    if let Some(pid) = is_bullet_key(trim, "plan_id") {
                        record_unique_header(
                            &mut seen_header_fields,
                            &mut plan_malformed_fields,
                            &mut plan_id,
                            "plan_id",
                            pid,
                        );
                    } else if let Some(v) = is_bullet_key(trim, "version") {
                        record_unique_header(
                            &mut seen_header_fields,
                            &mut plan_malformed_fields,
                            &mut version,
                            "version",
                            v,
                        );
                    } else if let Some(cc) = is_bullet_key(trim, "canonical_checks") {
                        record_unique_header(
                            &mut seen_header_fields,
                            &mut plan_malformed_fields,
                            &mut canonical_checks,
                            "canonical_checks",
                            cc,
                        );
                    }
                }
                continue;
            }
            Section::Scope => {
                push_unindexed_line(&mut scope_section, trim);
                continue;
            }
            Section::Exclusions => {
                push_unindexed_line(&mut exclusions_section, trim);
                continue;
            }
            Section::TechnicalContext => {
                if let Some(cc) = is_bullet_key(trim, "canonical_checks") {
                    record_unique_header(
                        &mut seen_header_fields,
                        &mut plan_malformed_fields,
                        &mut canonical_checks,
                        "canonical_checks",
                        cc,
                    );
                }
                continue;
            }
            Section::OriginalReqs => {
                if let Some((id, txt)) = parse_registry_bullet(trim) {
                    insert_registry_entry(
                        &mut reqs_registry,
                        id,
                        txt,
                        "requirement",
                        &mut duplicate_registry_id,
                    );
                } else {
                    push_unindexed_line(&mut unindexed_reqs, trim);
                }
                continue;
            }
            Section::Invariants => {
                if let Some((id, txt)) = parse_registry_bullet(trim) {
                    insert_registry_entry(
                        &mut invariants_registry,
                        id,
                        txt,
                        "invariant",
                        &mut duplicate_registry_id,
                    );
                } else {
                    push_unindexed_line(&mut unindexed_invariants, trim);
                }
                continue;
            }
            Section::SharedContracts => {
                if cur_contract.is_none() {
                    if let Some((id, txt)) = parse_registry_bullet(trim) {
                        insert_registry_entry(
                            &mut shared_contracts,
                            id,
                            txt,
                            "shared contract",
                            &mut duplicate_registry_id,
                        );
                        continue;
                    }
                    push_unindexed_line(&mut unindexed_contracts, trim);
                    continue;
                }
                if let Some((cname, true)) = &cur_contract {
                    if !trim.is_empty() {
                        let entry = shared_contracts
                            .get_mut(cname)
                            .expect("contract heading registered before its body");
                        if !entry.is_empty() {
                            entry.push('\n');
                        }
                        entry.push_str(trim);
                    }
                }
                continue;
            }
            Section::Decisions => {
                push_unindexed_line(&mut decisions, trim);
                continue;
            }
            Section::ResearchQuestions => {
                push_unindexed_line(&mut research_questions, trim);
                continue;
            }
            Section::Other => {
                let low = trim.to_ascii_lowercase();
                if low.starts_with("ruling:") || low.starts_with("- ruling:") {
                    push_unindexed_line(&mut decisions, trim);
                }
                continue;
            }
            Section::Tasks => {}
        }

        let Some(task) = cur_task.as_mut() else {
            continue;
        };

        if indent >= 2 && trim.starts_with("- ") {
            let item = trim[2..].trim();
            if !item.is_empty() {
                match nested {
                    NestedTarget::AcceptanceCriteria => {
                        task.acceptance_criteria.push(item.to_string());
                    }
                    NestedTarget::Interfaces => {
                        if task.interfaces_explicit_empty {
                            task.malformed_fields
                                .push("contradictory interfaces".to_string());
                        } else {
                            push_interface_entry(task, item);
                        }
                    }
                    NestedTarget::ConsumedOutputs => {
                        push_consumed_raw_entry(&mut task.consumed_outputs, item);
                    }
                    NestedTarget::EvidenceConditions => {
                        task.evidence_conditions.push(item.to_string());
                    }
                    NestedTarget::RequiredCases => {
                        match crate::guard::test_proof::RequiredTestCase::parse(item) {
                            Ok(parsed) => task.required_cases.push(parsed.cli_selector()),
                            Err(e) => task
                                .malformed_fields
                                .push(format!("required_cases:{item}({e})")),
                        }
                    }
                    NestedTarget::None => {}
                }
            }
            continue;
        }

        if !trim.starts_with("- ") {
            continue;
        }
        nested = NestedTarget::None;

        let record_unique_task = |seen: &mut BTreeMap<&'static str, String>,
                                  malformed: &mut Vec<String>,
                                  key: &'static str,
                                  val: &str|
         -> bool {
            if let Some(prev) = seen.get(key) {
                let msg = format!("conflicting task field '{key}'");
                if prev != val {
                    if !malformed.iter().any(|m| m == &msg) {
                        malformed.push(msg);
                    }
                    return false;
                }
                return !malformed.iter().any(|m| m == &msg);
            }
            seen.insert(key, val.to_string());
            true
        };
        let set_unique_task = |seen: &mut BTreeMap<&'static str, String>,
                               malformed: &mut Vec<String>,
                               slot: &mut String,
                               key: &'static str,
                               val: String| {
            if record_unique_task(seen, malformed, key, &val) {
                *slot = val;
            } else {
                slot.clear();
            }
        };

        if let Some(val) =
            is_bullet_key(trim, "scope").or_else(|| is_bullet_key(trim, "owned_files"))
        {
            push_checked_paths(
                &mut task.scope,
                &mut task.malformed_fields,
                "scope",
                &val,
                true,
            );
        } else if let Some(val) = is_bullet_key(trim, "read_paths")
            .or_else(|| is_bullet_key(trim, "watched_paths"))
            .or_else(|| is_bullet_key(trim, "read_only_deps"))
        {
            push_checked_paths(
                &mut task.watched_paths,
                &mut task.malformed_fields,
                "watched_paths",
                &val,
                false,
            );
        } else if let Some(val) = is_bullet_key(trim, "depends_on") {
            let trimmed_v = val.trim();
            if is_tbd_placeholder(trimmed_v) {
                if task.depends_on_explicit_empty {
                    task.raw_depends_on_errors
                        .push("contradictory depends_on".to_string());
                } else {
                    task.raw_depends_on_errors
                        .push(format!("malformed dependency '{trimmed_v}'"));
                }
            } else if trimmed_v == "none" || trimmed_v == "[]" || trimmed_v == "()" {
                task.depends_on_explicit_empty = true;
                if !task.depends_on.is_empty() {
                    task.raw_depends_on_errors
                        .push("contradictory depends_on".to_string());
                }
            } else {
                let items = task_id_list(trimmed_v);
                if !items.is_empty() && task.depends_on_explicit_empty {
                    task.raw_depends_on_errors
                        .push("contradictory depends_on".to_string());
                }
                for item in items {
                    match parse_dep_item(&item) {
                        Ok(edge) => {
                            if !task.depends_on.iter().any(|e| e == &edge) {
                                task.depends_on.push(edge);
                            }
                        }
                        Err(e) => task.raw_depends_on_errors.push(e),
                    }
                }
            }
        } else if let Some(val) = is_bullet_key(trim, "order_after") {
            for item in task_id_list(&val) {
                if !is_valid_id(&item) || is_tbd_placeholder(&item) {
                    task.malformed_fields.push(format!("order_after:{item}"));
                } else if !task.order_after.contains(&item) {
                    task.order_after.push(item);
                }
            }
        } else if let Some(val) =
            is_bullet_key(trim, "reqs").or_else(|| is_bullet_key(trim, "requirements"))
        {
            if is_tbd_placeholder(&val) {
                task.malformed_fields.push("reqs".to_string());
            } else {
                for r in split_csv_list(&val) {
                    if is_tbd_placeholder(&r) {
                        task.malformed_fields.push("reqs".to_string());
                    } else if !r.is_empty() && !task.reqs.contains(&r) {
                        task.reqs.push(r);
                    }
                }
            }
        } else if let Some(val) = is_bullet_key(trim, "claims") {
            is_research = true;
            for c in split_csv_list(&val) {
                if !c.is_empty() && !task.claims.contains(&c) {
                    task.claims.push(c);
                }
            }
        } else if let Some(val) =
            is_bullet_key(trim, "required_sources").or_else(|| is_bullet_key(trim, "sources"))
        {
            is_research = true;
            for s in strip_csv_items_raw(&val) {
                if !s.is_empty() && !task.sources.contains(&s) {
                    task.sources.push(s);
                }
            }
        } else if let Some(val) = is_bullet_key(trim, "question") {
            is_research = true;
            set_unique_task(
                &mut seen_task_keys,
                &mut task.malformed_fields,
                &mut task.question,
                "question",
                val,
            );
        } else if let Some(val) = is_bullet_key(trim, "current_knowledge") {
            is_research = true;
            set_unique_task(
                &mut seen_task_keys,
                &mut task.malformed_fields,
                &mut task.current_knowledge,
                "current_knowledge",
                val,
            );
        } else if let Some(val) = is_bullet_key(trim, "interfaces") {
            let vtrim = val.trim();
            if vtrim.eq_ignore_ascii_case("none") || vtrim == "[]" {
                task.interfaces_explicit_empty = true;
                if !task.interfaces.is_empty() {
                    task.malformed_fields
                        .push("contradictory interfaces".to_string());
                }
            } else if !vtrim.is_empty() {
                if task.interfaces_explicit_empty {
                    task.malformed_fields
                        .push("contradictory interfaces".to_string());
                } else {
                    push_interface_entry(task, vtrim);
                }
            }
            nested = NestedTarget::Interfaces;
        } else if let Some(val) = is_bullet_key(trim, "consumed_outputs") {
            push_consumed_raw_entry(&mut task.consumed_outputs, &val);
            nested = NestedTarget::ConsumedOutputs;
        } else if let Some(val) =
            is_bullet_key(trim, "evidence_conditions").or_else(|| is_bullet_key(trim, "conditions"))
        {
            if !val.is_empty() && !val.eq_ignore_ascii_case("none") && val != "[]" {
                for item in strip_csv_items_raw(&val) {
                    task.evidence_conditions.push(item);
                }
            }
            nested = NestedTarget::EvidenceConditions;
        } else if let Some(val) = is_bullet_key(trim, "acceptance_criteria") {
            if !val.is_empty() {
                for piece in val.split(';') {
                    let pt = piece.trim();
                    if !pt.is_empty() {
                        task.acceptance_criteria.push(pt.to_string());
                    }
                }
            }
            nested = NestedTarget::AcceptanceCriteria;
        } else if let Some(val) = is_bullet_key(trim, "verification") {
            set_unique_task(
                &mut seen_task_keys,
                &mut task.malformed_fields,
                &mut task.verification,
                "verification",
                val,
            );
        } else if let Some(val) = is_bullet_key(trim, "required_cases") {
            let vtrim = val.trim();
            if !vtrim.is_empty() && !vtrim.eq_ignore_ascii_case("none") && vtrim != "[]" {
                for pt in split_required_cases_semicolons(vtrim) {
                    let pt = pt.trim();
                    if pt.is_empty() {
                        continue;
                    }
                    match crate::guard::test_proof::RequiredTestCase::parse(pt) {
                        Ok(parsed) => task.required_cases.push(parsed.cli_selector()),
                        Err(e) => task
                            .malformed_fields
                            .push(format!("required_cases:{pt}({e})")),
                    }
                }
            }
            nested = NestedTarget::RequiredCases;
        } else if let Some(val) = is_bullet_key(trim, "implication") {
            is_research = true;
            set_unique_task(
                &mut seen_task_keys,
                &mut task.malformed_fields,
                &mut task.implication,
                "implication",
                val,
            );
        } else if let Some(val) = is_bullet_key(trim, "duration_ms") {
            let dv = val.trim();
            if record_unique_task(
                &mut seen_task_keys,
                &mut task.malformed_fields,
                "duration_ms",
                dv,
            ) {
                match dv.parse::<u64>() {
                    Ok(ms) if ms > 0 => task.duration_ms = Some(ms),
                    _ => task.malformed_fields.push(format!("duration_ms:{val}")),
                }
            } else {
                task.duration_ms = None;
            }
        }
    }

    if let Some(t) = cur_task.take() {
        tasks.push(t);
    }

    let declared_ids: std::collections::HashSet<String> =
        tasks.iter().map(|t| t.id.clone()).collect();
    let declared_id_refs: std::collections::HashSet<&str> =
        declared_ids.iter().map(String::as_str).collect();
    let owned_all: Vec<String> = tasks
        .iter()
        .flat_map(|t| t.scope.iter().map(|s| normalize_path_value(s)))
        .collect();
    for task in &mut tasks {
        let raw_entries = std::mem::take(&mut task.consumed_outputs);
        let mut normalized_consumed = Vec::new();
        let mut all_ok = true;
        for raw in raw_entries {
            match parse_structured_contract_items_with_context(
                &raw,
                Some(&declared_id_refs),
                Some(&owned_all),
                true,
            ) {
                Ok((toks, _)) => {
                    for tok in toks {
                        normalized_consumed.push(tok);
                    }
                }
                Err(_) => {
                    all_ok = false;
                    normalized_consumed.push(raw);
                }
            }
        }
        task.consumed_outputs = normalized_consumed;
        task.consumed_outputs_normalized = all_ok;
    }

    let (sources, claims, ev_errors) = match evidence_md {
        Some(em) => parse_evidence_index_checked(em),
        None => (Vec::new(), Vec::new(), Vec::new()),
    };
    plan_malformed_fields.extend(ev_errors);
    if !claims.is_empty() || !sources.is_empty() {
        is_research = true;
    }

    CanonicalPlan {
        kind: if is_research {
            PlanKind::ResearchShip
        } else {
            PlanKind::Ship
        },
        plan_id,
        version,
        scope_section,
        exclusions_section,
        canonical_checks,
        reqs_registry,
        invariants_registry,
        shared_contracts,
        duplicate_registry_id,
        plan_malformed_fields,
        unindexed_reqs,
        unindexed_invariants,
        unindexed_contracts,
        decisions,
        plan_fingerprint,
        whole_plan_fingerprint,
        declared_risk,
        declared_size,
        research_questions,
        tasks,
        claims,
        sources,
    }
}

/// Parses optional `evidence-index.md` `Sources` and `Claims` tables.
pub fn parse_evidence_index(md: &str) -> (Vec<PlanSource>, Vec<PlanClaim>) {
    let (sources, claims, _errs) = parse_evidence_index_checked(md);
    (sources, claims)
}

/// Parses `evidence-index.md` strictly against canonical Sources and Claims schemas,
/// returning schema/width diagnostics for fail-closed validation.
pub(crate) fn parse_evidence_index_checked(
    md: &str,
) -> (Vec<PlanSource>, Vec<PlanClaim>, Vec<String>) {
    #[derive(Copy, Clone, PartialEq, Eq)]
    enum EvTable {
        None,
        ExpectSep { kind: EvKind, cols: usize },
        Sources(usize),
        Claims(usize),
        Invalid,
    }
    #[derive(Copy, Clone, PartialEq, Eq)]
    enum EvKind {
        Sources,
        Claims,
    }
    let mut sources = Vec::new();
    let mut claims = Vec::new();
    let mut errors = Vec::new();
    let mut state = EvTable::None;
    let flush_expect_sep = |st: &mut EvTable, errs: &mut Vec<String>| {
        if let EvTable::ExpectSep { cols: exp, .. } = *st {
            errs.push(format!(
                "missing separator row after evidence-index header ({exp} cols)"
            ));
        }
        *st = EvTable::None;
    };

    for raw in md.lines() {
        let trim = raw.trim();
        if trim.is_empty() || trim.starts_with('#') {
            flush_expect_sep(&mut state, &mut errors);
            continue;
        }
        let row_line: std::borrow::Cow<'_, str> = if trim.starts_with('|') {
            std::borrow::Cow::Borrowed(trim)
        } else if (!matches!(state, EvTable::None | EvTable::Invalid) && trim.contains('|'))
            || (matches!(state, EvTable::None)
                && trim.split_once('|').is_some_and(|(first, _)| {
                    matches!(
                        first.trim().to_ascii_lowercase().as_str(),
                        "source_id" | "claim_id"
                    )
                }))
        {
            errors.push("malformed evidence-index table row missing leading '|'".to_string());
            std::borrow::Cow::Owned(format!("|{trim}"))
        } else {
            flush_expect_sep(&mut state, &mut errors);
            continue;
        };
        let Some(cols) = crate::guard::paths::split_md_table_cells(&row_line) else {
            let sep_cols = row_line.trim_matches('|').split('|').count();
            state = match state {
                EvTable::ExpectSep { kind, cols } => {
                    if sep_cols != cols {
                        errors.push(format!(
                            "malformed evidence-index separator width (expected {cols}, got {sep_cols})"
                        ));
                        EvTable::Invalid
                    } else if kind == EvKind::Sources {
                        EvTable::Sources(cols)
                    } else {
                        EvTable::Claims(cols)
                    }
                }
                EvTable::Sources(cols) if sep_cols == cols => EvTable::Sources(cols),
                EvTable::Claims(cols) if sep_cols == cols => EvTable::Claims(cols),
                EvTable::Invalid => EvTable::Invalid,
                _ => {
                    errors.push("unexpected evidence-index table separator row".to_string());
                    EvTable::Invalid
                }
            };
            continue;
        };
        match state {
            EvTable::None => {
                let low: Vec<String> = cols.iter().map(|c| c.to_ascii_lowercase()).collect();
                let is_sources = low.len() == 5
                    && low[0] == "source_id"
                    && matches!(
                        low[1].as_str(),
                        "exact_ref_and_edition" | "ref_and_edition" | "ref"
                    )
                    && low[2] == "local_path"
                    && low[3] == "manifest_ref"
                    && matches!(low[4].as_str(), "freshness_conditions" | "freshness");
                let is_claims = (low.len() == 7 || low.len() == 8)
                    && low[0] == "claim_id"
                    && low[1] == "unit"
                    && low[2] == "class"
                    && low[3] == "source_id_and_location"
                    && low[4] == "depends_on_claims"
                    && low[5] == "conditions"
                    && low[6] == "dispute_status"
                    && (low.len() == 7 || low[7] == "uncertainty");
                if is_sources {
                    state = EvTable::ExpectSep {
                        kind: EvKind::Sources,
                        cols: low.len(),
                    };
                } else if is_claims {
                    state = EvTable::ExpectSep {
                        kind: EvKind::Claims,
                        cols: low.len(),
                    };
                } else {
                    errors.push(format!(
                        "unsupported evidence-index table schema: {}",
                        cols.join(" | ")
                    ));
                    state = EvTable::Invalid;
                }
            }
            EvTable::ExpectSep { kind, cols: exp } => {
                errors.push(format!(
                    "missing separator row after evidence-index header ({exp} cols)"
                ));
                state = if kind == EvKind::Sources {
                    EvTable::Sources(exp)
                } else {
                    EvTable::Claims(exp)
                };
                if cols.len() != exp || cols[0].is_empty() {
                    errors.push(format!(
                        "malformed evidence-index row width (expected {exp}, got {})",
                        cols.len()
                    ));
                }
            }
            EvTable::Sources(exp) => {
                if cols.len() != exp || cols[0].is_empty() {
                    errors.push(format!(
                        "malformed evidence-index source row width (expected {exp}, got {})",
                        cols.len()
                    ));
                    continue;
                }
                sources.push(PlanSource {
                    source_id: cols[0].clone(),
                    ref_and_edition: cols[1].clone(),
                    local_path: normalize_path_value(&cols[2]),
                    manifest_ref: cols[3].clone(),
                    freshness_conditions: cols[4].clone(),
                });
            }
            EvTable::Claims(exp) => {
                if cols.len() != exp || cols[0].is_empty() {
                    errors.push(format!(
                        "malformed evidence-index claim row width (expected {exp}, got {})",
                        cols.len()
                    ));
                    continue;
                }
                let src_ref = cols[3].clone();
                let src_id = src_ref
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches(',')
                    .to_string();
                let deps = strip_csv_items_raw(&cols[4]);
                let conds = strip_csv_items_raw(&cols[5]);
                claims.push(PlanClaim {
                    claim_id: cols[0].clone(),
                    unit: cols[1].clone(),
                    class: cols[2].clone(),
                    source_id: src_id,
                    source_loc: src_ref,
                    depends_on_claims: deps,
                    conditions: conds,
                    dispute_status: cols[6].clone(),
                    uncertainty: cols.get(7).cloned().unwrap_or_default(),
                });
            }
            EvTable::Invalid => {}
        }
    }
    flush_expect_sep(&mut state, &mut errors);
    (sources, claims, errors)
}

pub(crate) fn producer_supports_stage(mode_hint: &str, producer_imp: &str, stage: char) -> bool {
    let non_impl = mode_hint.trim().eq_ignore_ascii_case("research-only")
        || matches!(
            producer_imp.trim().to_ascii_lowercase().as_str(),
            "research-only"
                | "internal-only"
                | "doc"
                | "research-doc"
                | "knowledge"
                | "structured-knowledge"
                | "withheld"
                | "blocked"
        );
    !non_impl || !matches!(stage, 'G' | 'I' | 'J' | 'K')
}

fn tshirt_size_rank(s: &str) -> Option<u8> {
    match s {
        "XS" => Some(1),
        "S" => Some(2),
        "M" => Some(3),
        "L" => Some(4),
        "XL" => Some(5),
        "XXL" => Some(6),
        _ => None,
    }
}

fn normalize_declared_size(raw: &str) -> String {
    raw.split('(')
        .next()
        .unwrap_or(raw)
        .trim()
        .to_ascii_uppercase()
}

/// Validates plan structure, unique identities, DAG integrity, stages, and declared references.
pub fn validate_plan(plan: &CanonicalPlan, mode_hint: &str) -> Result<(), B3Error> {
    if let Some(mf) = plan.plan_malformed_fields.first() {
        return Err(plan_err("MALFORMED_FIELD", "plan", mf));
    }
    if !plan.declared_risk.is_empty()
        && crate::guard::scope::risk_tier_rank(&plan.declared_risk).is_none()
    {
        return Err(plan_err(
            "MALFORMED_FIELD",
            "plan",
            &format!("invalid declared risk '{}'", plan.declared_risk),
        ));
    }
    if !plan.declared_size.is_empty() && tshirt_size_rank(&plan.declared_size).is_none() {
        return Err(plan_err(
            "MALFORMED_FIELD",
            "plan",
            &format!("invalid declared estimate '{}'", plan.declared_size),
        ));
    }
    if let Some((id, kind)) = &plan.duplicate_registry_id {
        return Err(plan_err(
            "DUPLICATE_ID",
            id,
            &format!("duplicate {kind} id"),
        ));
    }
    if plan.tasks.is_empty() {
        return Err(plan_err(
            "MISSING_FIELD",
            "plan",
            "no tasks or units declared",
        ));
    }

    let mut seen_tasks = BTreeSet::new();
    for t in &plan.tasks {
        if t.id.is_empty() || !is_valid_id(&t.id) {
            return Err(plan_err("MALFORMED_FIELD", &t.id, "invalid task/unit id"));
        }
        if !seen_tasks.insert(t.id.clone()) {
            return Err(plan_err("DUPLICATE_ID", &t.id, "duplicate task/unit id"));
        }
    }

    let mut seen_claims = BTreeSet::new();
    for c in &plan.claims {
        if !is_valid_id(&c.claim_id) {
            return Err(plan_err("MALFORMED_FIELD", &c.claim_id, "invalid claim_id"));
        }
        if !seen_claims.insert(c.claim_id.clone()) {
            return Err(plan_err("DUPLICATE_ID", &c.claim_id, "duplicate claim_id"));
        }
        if seen_tasks.contains(&c.claim_id) {
            return Err(plan_err(
                "DUPLICATE_ID",
                &c.claim_id,
                "claim_id collides with task/unit id",
            ));
        }
    }

    let mut seen_sources = BTreeSet::new();
    for s in &plan.sources {
        if !is_valid_id(&s.source_id) {
            return Err(plan_err(
                "MALFORMED_FIELD",
                &s.source_id,
                "invalid source_id",
            ));
        }
        if !seen_sources.insert(s.source_id.clone()) {
            return Err(plan_err(
                "DUPLICATE_ID",
                &s.source_id,
                "duplicate source_id",
            ));
        }
    }

    let has_req_reg = !plan.reqs_registry.is_empty() || !plan.invariants_registry.is_empty();
    let claim_unit_map: BTreeMap<&str, &str> = plan
        .claims
        .iter()
        .map(|c| (c.claim_id.as_str(), c.unit.as_str()))
        .collect();
    let mut seen_task_claims: BTreeMap<&str, &str> = BTreeMap::new();

    for t in &plan.tasks {
        if let Some(mf) = t.malformed_fields.first() {
            return Err(plan_err("MALFORMED_FIELD", &t.id, mf));
        }
        if let Some(dep_err) = t.raw_depends_on_errors.first() {
            return Err(plan_err("MALFORMED_FIELD", &t.id, dep_err));
        }
        for p in &t.scope {
            if p.contains(',') {
                return Err(plan_err(
                    "MALFORMED_FIELD",
                    &t.id,
                    &format!("unsupported comma in scope path '{p}'"),
                ));
            }
            if !is_safe_plan_rel_path(p) {
                return Err(plan_err(
                    "MALFORMED_FIELD",
                    &t.id,
                    &format!("invalid scope path '{p}'"),
                ));
            }
        }
        for p in &t.watched_paths {
            if p.contains(',') {
                return Err(plan_err(
                    "MALFORMED_FIELD",
                    &t.id,
                    &format!("unsupported comma in watched path '{p}'"),
                ));
            }
            if !is_safe_plan_rel_path(p) {
                return Err(plan_err(
                    "MALFORMED_FIELD",
                    &t.id,
                    &format!("invalid watched path '{p}'"),
                ));
            }
        }
        if t.scope.is_empty() && (plan.kind == PlanKind::Ship || t.claims.is_empty()) {
            return Err(plan_err(
                "MISSING_FIELD",
                &t.id,
                "missing scope/owned_files",
            ));
        }
        if t.acceptance_criteria.is_empty()
            || t.acceptance_criteria.iter().any(|ac| is_ac_placeholder(ac))
        {
            return Err(plan_err(
                "MISSING_FIELD",
                &t.id,
                "missing or placeholder acceptance_criteria",
            ));
        }
        if t.verification.trim().is_empty() || is_tbd_placeholder(&t.verification) {
            return Err(plan_err(
                "MISSING_FIELD",
                &t.id,
                "missing or placeholder verification contract",
            ));
        }

        if has_req_reg {
            for r in &t.reqs {
                let is_declared = plan.reqs_registry.contains_key(r)
                    || plan.invariants_registry.contains_key(r)
                    || plan.shared_contracts.contains_key(r);
                if !is_declared {
                    return Err(plan_err(
                        "DANGLING_REF",
                        &t.id,
                        &format!("undeclared ref '{r}'"),
                    ));
                }
            }
        }

        for cid in &t.claims {
            if !seen_claims.is_empty() && !seen_claims.contains(cid) {
                return Err(plan_err(
                    "DANGLING_REF",
                    &t.id,
                    &format!("undeclared claim '{cid}'"),
                ));
            }
            if let Some(&owner) = claim_unit_map.get(cid.as_str()) {
                if !owner.is_empty() && owner != t.id {
                    return Err(plan_err(
                        "DUPLICATE_ID",
                        cid,
                        &format!(
                            "claim '{cid}' owned by '{owner}' cannot also be declared on '{}'",
                            t.id
                        ),
                    ));
                }
            }
            if let Some(prev_unit) = seen_task_claims.insert(cid.as_str(), t.id.as_str()) {
                if prev_unit != t.id {
                    return Err(plan_err(
                        "DUPLICATE_ID",
                        cid,
                        &format!(
                            "claim '{cid}' claimed by multiple units: '{prev_unit}' and '{}'",
                            t.id
                        ),
                    ));
                }
            }
        }

        if !seen_sources.is_empty() {
            for sid in &t.sources {
                if is_source_id(sid) && !seen_sources.contains(sid) {
                    return Err(plan_err(
                        "DANGLING_REF",
                        &t.id,
                        &format!("undeclared source '{sid}'"),
                    ));
                }
            }
        }

        let mut hard_targets = BTreeSet::new();
        for edge in &t.depends_on {
            if edge.target_id == t.id {
                return Err(plan_err(
                    "SELF_DEPENDENCY",
                    &t.id,
                    "task cannot depend on itself",
                ));
            }
            if claim_unit_map.get(edge.target_id.as_str()) == Some(&t.id.as_str()) {
                return Err(plan_err(
                    "SELF_DEPENDENCY",
                    &t.id,
                    &format!(
                        "unit cannot depend on self-owned claim '{}'",
                        edge.target_id
                    ),
                ));
            }
            let known_target = seen_tasks.contains(&edge.target_id)
                || (plan.kind == PlanKind::ResearchShip && seen_claims.contains(&edge.target_id));
            if !known_target {
                return Err(plan_err(
                    "MISSING_DEPENDENCY",
                    &t.id,
                    &format!("unknown prerequisite '{}'", edge.target_id),
                ));
            }
            if !hard_targets.insert(edge.target_id.clone()) {
                return Err(plan_err(
                    "CONTRADICTORY_DEPENDENCY",
                    &t.id,
                    &format!("duplicate dependency edge on '{}'", edge.target_id),
                ));
            }
            if let Some(st) = edge.required_stage.as_deref() {
                let Some(qs) = parse_qualified_state(plan.kind, st) else {
                    return Err(plan_err(
                        "INVALID_STAGE",
                        &t.id,
                        &format!("invalid {} output stage '{st}'", plan.kind.as_str()),
                    ));
                };
                if qs.availability == Availability::Unavailable {
                    return Err(plan_err(
                        "INVALID_STAGE",
                        &t.id,
                        &format!("invalid prerequisite output state '{st}'"),
                    ));
                }
                if plan.kind == PlanKind::ResearchShip {
                    if qs.stage_mask == 0 {
                        return Err(plan_err(
                            "INVALID_STAGE",
                            &t.id,
                            &format!("research prerequisite '{st}' requires explicit stage C..K"),
                        ));
                    }
                    let target_unit = claim_unit_map
                        .get(edge.target_id.as_str())
                        .copied()
                        .filter(|u| !u.is_empty())
                        .unwrap_or(edge.target_id.as_str());
                    let producer_imp = plan
                        .tasks
                        .iter()
                        .find(|cand| cand.id == target_unit)
                        .map(|cand| cand.implication.as_str())
                        .unwrap_or("");
                    for idx in 0..9u8 {
                        let stage_c = (b'C' + idx) as char;
                        if (qs.stage_mask & stage_bit(stage_c)) != 0
                            && !producer_supports_stage(mode_hint, producer_imp, stage_c)
                        {
                            return Err(plan_err(
                                "CONTRADICTORY_DEPENDENCY",
                                &t.id,
                                &format!(
                                    "stage {stage_c} prerequisite on '{}' is unsupported by research-only producer",
                                    edge.target_id
                                ),
                            ));
                        }
                    }
                }
            } else if plan.kind == PlanKind::ResearchShip {
                return Err(plan_err(
                    "INVALID_STAGE",
                    &t.id,
                    &format!(
                        "research prerequisite '{}' requires explicit stage C..K",
                        edge.target_id
                    ),
                ));
            }
        }

        for ord in &t.order_after {
            if ord == &t.id {
                return Err(plan_err(
                    "SELF_DEPENDENCY",
                    &t.id,
                    "order_after cannot reference self",
                ));
            }
            if !seen_tasks.contains(ord) {
                return Err(plan_err(
                    "MISSING_DEPENDENCY",
                    &t.id,
                    &format!("unknown order_after target '{ord}'"),
                ));
            }
            if hard_targets.contains(ord) {
                return Err(plan_err(
                    "CONTRADICTORY_DEPENDENCY",
                    &t.id,
                    &format!("'{ord}' listed in both depends_on and order_after"),
                ));
            }
        }
    }

    for c in &plan.claims {
        if c.unit.trim().is_empty() {
            return Err(plan_err(
                "MISSING_FIELD",
                &c.claim_id,
                "claim missing owning unit",
            ));
        }
        if !seen_tasks.contains(&c.unit) {
            return Err(plan_err(
                "DANGLING_REF",
                &c.claim_id,
                &format!("undeclared claim unit '{}'", c.unit),
            ));
        }
        if !seen_sources.is_empty()
            && is_source_id(&c.source_id)
            && !seen_sources.contains(&c.source_id)
        {
            return Err(plan_err(
                "DANGLING_REF",
                &c.claim_id,
                &format!("undeclared claim source '{}'", c.source_id),
            ));
        }
        for dep in &c.depends_on_claims {
            if dep == &c.claim_id {
                return Err(plan_err(
                    "SELF_DEPENDENCY",
                    &c.claim_id,
                    "claim cannot depend on itself",
                ));
            }
            if !seen_claims.contains(dep) {
                return Err(plan_err(
                    "MISSING_DEPENDENCY",
                    &c.claim_id,
                    &format!("unknown claim prerequisite '{dep}'"),
                ));
            }
        }
    }

    // Cycle check over directed task graph (`depends_on` + `order_after`) and claim graph
    detect_cycles_in_tasks(&plan.tasks, &plan.claims)?;
    validate_plan_traceability_and_contracts(plan)?;
    Ok(())
}

pub(crate) fn split_interface_directive(raw: &str) -> Option<(bool, &str)> {
    let t = raw.trim();
    if let Some((lhs, rhs)) = t.split_once(':') {
        let key = lhs.trim();
        if key.eq_ignore_ascii_case("produces") {
            return Some((true, rhs.trim()));
        }
        if key.eq_ignore_ascii_case("consumes") {
            return Some((false, rhs.trim()));
        }
    }
    None
}

pub(crate) fn collapse_task_ref_colon_ws(
    raw: &str,
    extra_ids: Option<&std::collections::HashSet<&str>>,
) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(pos) = rest.find(": ") {
        let prefix = &rest[..pos];
        let tok_start = prefix
            .char_indices()
            .rfind(|(_, c)| c.is_whitespace() || matches!(c, ',' | '[' | ']' | '(' | ')' | ';'))
            .map(|(i, c)| i + c.len_utf8())
            .unwrap_or(0);
        let lhs = &prefix[tok_start..];
        let is_ref = is_task_ref_like(lhs) || extra_ids.is_some_and(|s| s.contains(lhs));
        out.push_str(prefix);
        out.push(':');
        if is_ref {
            rest = rest[pos + 2..].trim_start();
        } else {
            out.push(' ');
            rest = &rest[pos + 2..];
        }
    }
    out.push_str(rest);
    out
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')
}

fn text_mentions_contract(text: &str, cid: &str) -> bool {
    if cid.is_empty() {
        return false;
    }
    let hay = text.as_bytes();
    for (start, _) in text.match_indices(cid) {
        let end = start + cid.len();
        let left_ok = start == 0 || !is_ident_char(hay[start - 1]);
        let right_ok = end == hay.len() || !is_ident_char(hay[end]);
        if left_ok && right_ok {
            return true;
        }
    }
    false
}

fn is_task_ref_like(id: &str) -> bool {
    id.len() >= 2
        && (id.starts_with('T') || id.starts_with('U'))
        && id[1..].chars().all(|c| c.is_ascii_digit())
}

fn matching_close_idx(s: &str, open_idx: usize, open: char, close: char) -> Option<usize> {
    let mut depth = 0usize;
    for (idx, c) in s[open_idx..].char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return Some(open_idx + idx);
            }
        }
    }
    None
}

fn strip_item_commentary(raw: &str, stop_at_dash: impl Fn(&str, &str) -> bool) -> &str {
    let t = raw.trim();
    if t.is_empty() {
        return "";
    }
    let bytes = t.as_bytes();
    let mut angle = 0usize;
    let mut prev_ch: Option<char> = None;
    for (idx, c) in t.char_indices() {
        let prev_byte = idx.checked_sub(1).map(|p| bytes[p] as char);
        let next_ch = t[idx + c.len_utf8()..].chars().next();
        match c {
            '<' if !matches!(prev_byte, Some('-' | '=')) && next_ch != Some('=') => {
                angle += 1;
            }
            '>' if angle > 0 && !matches!(prev_byte, Some('-' | '=')) => {
                angle -= 1;
            }
            '(' if angle == 0 => {
                let ws_before = prev_ch.is_some_and(char::is_whitespace);
                let close_opt = matching_close_idx(t, idx, '(', ')');
                if ws_before {
                    if !matches!(close_opt, Some(ci) if !t[ci + 1..].trim().is_empty()) {
                        return t[..idx].trim();
                    }
                } else if idx > 0 && !t[..idx].contains(['/', '\\']) {
                    let tail_is_path = close_opt.is_some_and(|ci| {
                        let after = t[ci + 1..].trim();
                        !after.is_empty()
                            && (after.contains('/') || after.contains('\\') || after.contains('.'))
                    });
                    if !tail_is_path {
                        return t[..idx].trim();
                    }
                }
            }
            '[' if angle == 0 => {
                if prev_ch.is_some_and(char::is_whitespace) {
                    let close_opt = matching_close_idx(t, idx, '[', ']');
                    if !matches!(close_opt, Some(ci) if !t[ci + 1..].trim().is_empty()) {
                        return t[..idx].trim();
                    }
                }
            }
            '—' | '–'
                if angle == 0
                    && stop_at_dash(t[..idx].trim(), t[idx + c.len_utf8()..].trim_start()) =>
            {
                return t[..idx].trim();
            }
            '-' if angle == 0
                && prev_ch.is_some_and(char::is_whitespace)
                && next_ch.is_some_and(char::is_whitespace)
                && stop_at_dash(t[..idx].trim(), t[idx + 1..].trim_start()) =>
            {
                return t[..idx].trim();
            }
            _ => {}
        }
        prev_ch = Some(c);
    }
    t
}

fn has_top_level_whitespace(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut angle = 0usize;
    for (idx, c) in s.char_indices() {
        let prev = idx.checked_sub(1).map(|p| bytes[p] as char);
        let next = s[idx + c.len_utf8()..].chars().next();
        if c == '<' && !matches!(prev, Some('-' | '=')) && next != Some('=') {
            angle += 1;
        } else if c == '>' && angle > 0 && !matches!(prev, Some('-' | '=')) {
            angle -= 1;
        } else if angle == 0 && c.is_whitespace() {
            return true;
        }
    }
    false
}

fn split_optional_task_ref_prefix<'a>(
    core: &'a str,
    declared_ids: Option<&std::collections::HashSet<&str>>,
) -> (Option<&'a str>, &'a str) {
    if let Some((lhs, rhs)) = core.split_once(':') {
        let l = lhs.trim();
        let known = is_task_ref_like(l) || declared_ids.is_some_and(|ids| ids.contains(l));
        if known {
            return (Some(l), rhs.trim());
        }
    }
    (None, core.trim())
}

pub(crate) fn is_valid_spaced_fs_path(subject: &str, owned_paths: Option<&[String]>) -> bool {
    let s = subject.trim();
    if s.is_empty() || s.starts_with(['/', '\\']) || s.contains(['<', '>', '"']) {
        return false;
    }
    let norm = normalize_path_value(s);
    if norm.is_empty() || !is_safe_plan_rel_path(&norm) {
        return false;
    }
    if let Some(owned) = owned_paths {
        if owned.iter().any(|o| o.eq_ignore_ascii_case(&norm)) {
            return true;
        }
    }
    let last_seg = norm.rsplit('/').next().unwrap_or(&norm);
    let last_words: Vec<&str> = last_seg.split_whitespace().collect();
    if last_words.len() > 1 {
        for w in &last_words[..last_words.len() - 1] {
            if let Some((_, ext)) = w.rsplit_once('.') {
                if !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphabetic()) {
                    return false;
                }
            }
        }
    }
    let all_words: Vec<&str> = norm.split_whitespace().collect();
    if let Some(first_word) = all_words.first() {
        if !first_word.contains('/') {
            let low = first_word.to_ascii_lowercase();
            if matches!(
                low.as_str(),
                "replaces"
                    | "replaced"
                    | "see"
                    | "from"
                    | "uses"
                    | "using"
                    | "in"
                    | "via"
                    | "with"
                    | "for"
                    | "and"
                    | "or"
                    | "retired"
                    | "deprecated"
                    | "legacy"
                    | "note"
                    | "notes"
                    | "existing"
                    | "prior"
                    | "updated"
                    | "produces"
                    | "consumes"
            ) {
                return false;
            }
        }
    }
    if norm.contains('/') {
        return true;
    }
    all_words.len() <= 4
        && last_seg.rsplit_once('.').is_some_and(|(stem, ext)| {
            !stem.trim().is_empty()
                && (1..=12).contains(&ext.len())
                && ext.bytes().all(|b| b.is_ascii_alphanumeric())
        })
}

fn strip_outer_backticks(s: &str) -> &str {
    let t = s.trim();
    t.strip_prefix('`')
        .and_then(|rest| rest.strip_suffix('`'))
        .map(str::trim)
        .filter(|inner| !inner.is_empty())
        .unwrap_or(t)
}

fn extract_leading_backtick_literal(s: &str) -> Option<(&str, &str)> {
    let rest = s.trim_start().strip_prefix('`')?;
    let end = rest.find('`')?;
    Some((rest[..end].trim(), &rest[end + 1..]))
}

fn trailing_starts_commentary(rest: &str) -> bool {
    let t = rest.trim_start();
    if t.is_empty() {
        return true;
    }
    let has_ws = rest.starts_with(char::is_whitespace);
    t.starts_with(['\u{2013}', '\u{2014}'])
        || (has_ws
            && (t.starts_with(['(', '['])
                || t.strip_prefix('-')
                    .is_some_and(|after| after.starts_with(char::is_whitespace))))
}

fn has_file_suffix(s: &str) -> bool {
    s.rsplit_once('.').is_some_and(|(_, ext)| {
        (1..=12).contains(&ext.len())
            && ext.bytes().any(|b| b.is_ascii_alphabetic())
            && ext.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

fn is_commentary_dash_segment(note: &str) -> bool {
    let seg = next_dash_segment(note);
    if seg.contains(['/', '\\']) {
        return true;
    }
    if let Some((_, ext)) = seg.rsplit_once('.') {
        let valid_ext = (1..=12).contains(&ext.len())
            && ext.bytes().any(|b| b.is_ascii_alphabetic())
            && ext.bytes().all(|b| b.is_ascii_alphanumeric());
        if !valid_ext {
            return true;
        }
    }
    let mut words = seg.split_whitespace();
    if let Some(first) = words.next() {
        if words.next().is_some() && first.bytes().next().is_some_and(|b| b.is_ascii_lowercase()) {
            return true;
        }
    }
    false
}

fn next_dash_segment(note: &str) -> &str {
    let t = note.trim_start();
    let mut end = t.len();
    let mut prev: Option<char> = None;
    for (i, c) in t.char_indices() {
        let next = t[i + c.len_utf8()..].chars().next();
        if matches!(c, '\u{2013}' | '\u{2014}')
            || (c == '-'
                && prev.is_some_and(char::is_whitespace)
                && next.is_some_and(char::is_whitespace))
            || (matches!(c, '(' | '[') && prev.is_some_and(char::is_whitespace))
        {
            end = i;
            break;
        }
        prev = Some(c);
    }
    t[..end].trim()
}

enum BacktickParse {
    Matched(Option<String>),
    NotBacktick,
}

fn parse_backtick_contract_item(
    it: &str,
    declared_ids: Option<&std::collections::HashSet<&str>>,
    reject_placeholders: bool,
) -> Result<BacktickParse, String> {
    let (mut bt_pfx, bt_subject) = split_optional_task_ref_prefix(it, declared_ids);
    let Some((mut literal, trailing)) = extract_leading_backtick_literal(bt_subject) else {
        return Ok(BacktickParse::NotBacktick);
    };
    if bt_pfx.is_none() {
        let (inner_pfx, inner_body) = split_optional_task_ref_prefix(literal, declared_ids);
        if inner_pfx.is_some() {
            bt_pfx = inner_pfx;
            literal = inner_body;
        }
    }
    if literal.is_empty()
        || (reject_placeholders && (is_tbd_placeholder(literal) || is_path_placeholder(literal)))
    {
        return if reject_placeholders {
            Err("empty or placeholder interface contract".to_string())
        } else {
            Ok(BacktickParse::Matched(None))
        };
    }
    if !trailing_starts_commentary(trailing)
        && (trailing.contains(['`', '/', '\\', ':']) || !trailing.trim().is_empty())
    {
        return if reject_placeholders {
            Err("empty or placeholder interface contract".to_string())
        } else {
            Ok(BacktickParse::Matched(None))
        };
    }
    let needs_path_check = literal.contains(['/', '\\', ':', ';', '.', '~', '<', '>', '"'])
        || literal.chars().any(char::is_whitespace)
        || has_control_chars(literal);
    let emitted_body = if needs_path_check {
        let norm_lit = normalize_path_value(literal);
        if norm_lit.is_empty()
            || literal.starts_with(['/', '\\'])
            || literal.contains(['<', '>', '"'])
            || !is_safe_plan_rel_path(&norm_lit)
        {
            return if reject_placeholders {
                Err("empty or placeholder interface contract".to_string())
            } else {
                Ok(BacktickParse::Matched(None))
            };
        }
        norm_lit
    } else {
        literal.to_string()
    };
    let emitted = match bt_pfx {
        Some(p) => format!("{p}:{emitted_body}"),
        None => emitted_body,
    };
    if !emitted.eq_ignore_ascii_case("none") && emitted != "[]" {
        Ok(BacktickParse::Matched(Some(emitted)))
    } else {
        Ok(BacktickParse::Matched(None))
    }
}

fn resolve_dashed_contract_core<'a>(
    it: &'a str,
    declared_ids: Option<&std::collections::HashSet<&str>>,
    owned_paths: Option<&[String]>,
) -> &'a str {
    let stripped = strip_item_commentary(it, |_, _| true);
    let (_, full_subject) = split_optional_task_ref_prefix(it, declared_ids);
    let (_, stripped_subject) = split_optional_task_ref_prefix(stripped, declared_ids);
    let dash_was_stripped = it
        .strip_prefix(stripped)
        .is_some_and(|tail| tail.trim_start().starts_with(['-', '\u{2013}', '\u{2014}']));
    if !dash_was_stripped {
        return stripped;
    }
    let is_owned = |s: &str| {
        owned_paths.is_some_and(|paths| {
            let normalized = normalize_path_value(s);
            paths
                .iter()
                .any(|path| path.eq_ignore_ascii_case(&normalized))
        })
    };
    if is_owned(full_subject) && is_valid_spaced_fs_path(full_subject, owned_paths) {
        return it;
    }
    // Keep dashes inside a single filename segment; stop once a file
    // suffix is complete or the next dash segment is commentary.
    let candidate = strip_item_commentary(it, |prefix, note| {
        let (_, subject) = split_optional_task_ref_prefix(prefix, declared_ids);
        has_file_suffix(subject) || is_commentary_dash_segment(note)
    });
    let (_, subject) = split_optional_task_ref_prefix(candidate, declared_ids);
    if is_valid_spaced_fs_path(subject, owned_paths)
        && (is_owned(subject)
            || (stripped_subject.contains(['/', '\\'])
                && !has_file_suffix(stripped_subject)
                && has_file_suffix(subject)))
    {
        candidate
    } else {
        stripped
    }
}

pub(crate) fn parse_structured_contract_items_with_context(
    rhs: &str,
    declared_ids: Option<&std::collections::HashSet<&str>>,
    owned_paths: Option<&[String]>,
    reject_placeholders: bool,
) -> Result<(Vec<String>, bool), String> {
    let mut tokens = Vec::new();
    let mut saw_explicit_none = false;
    let norm = collapse_task_ref_colon_ws(rhs.trim(), declared_ids);
    for (idx, item) in split_structured_contract_items(&norm)
        .into_iter()
        .enumerate()
    {
        let it = item.trim();
        if it.is_empty() || it.eq_ignore_ascii_case("none") || it == "[]" {
            if it.eq_ignore_ascii_case("none") || it == "[]" {
                saw_explicit_none = true;
            }
            continue;
        }
        match parse_backtick_contract_item(it, declared_ids, reject_placeholders)? {
            BacktickParse::Matched(Some(tok)) => {
                tokens.push(tok);
                continue;
            }
            BacktickParse::Matched(None) => continue,
            BacktickParse::NotBacktick => {}
        }
        let core = resolve_dashed_contract_core(it, declared_ids, owned_paths);
        if core.is_empty() {
            if reject_placeholders && idx == 0 && is_tbd_placeholder(it) {
                return Err("empty or placeholder interface contract".to_string());
            }
            continue;
        }
        if core.eq_ignore_ascii_case("none") || core == "[]" {
            saw_explicit_none = true;
            continue;
        }
        let (task_pfx, subject) = split_optional_task_ref_prefix(core, declared_ids);
        if !has_top_level_whitespace(subject) {
            if reject_placeholders
                && (is_tbd_placeholder(core)
                    || is_tbd_placeholder(subject)
                    || is_path_placeholder(subject))
            {
                return Err("empty or placeholder interface contract".to_string());
            }
            let emitted = match task_pfx {
                Some(p) => format!("{p}:{subject}"),
                None => core.to_string(),
            };
            if !emitted.is_empty() && !emitted.eq_ignore_ascii_case("none") && emitted != "[]" {
                tokens.push(emitted);
            }
        } else if is_valid_spaced_fs_path(subject, owned_paths) {
            if reject_placeholders && is_path_placeholder(subject) {
                return Err("empty or placeholder interface contract".to_string());
            }
            let emitted = match task_pfx {
                Some(p) => format!("{p}:{}", subject.trim()),
                None => subject.trim().to_string(),
            };
            tokens.push(emitted);
        } else {
            let first_word = core.split_whitespace().next().unwrap_or(core);
            if reject_placeholders && (is_tbd_placeholder(core) || is_tbd_placeholder(first_word)) {
                return Err("empty or placeholder interface contract".to_string());
            }
            continue;
        }
    }
    Ok((tokens, saw_explicit_none))
}

fn plan_declared_ids_and_owned(
    plan: &CanonicalPlan,
) -> (std::collections::HashSet<&str>, Vec<String>) {
    let declared_ids: std::collections::HashSet<&str> =
        plan.tasks.iter().map(|t| t.id.as_str()).collect();
    let owned_all: Vec<String> = plan
        .tasks
        .iter()
        .flat_map(|t| t.scope.iter().map(|s| normalize_path_value(s)))
        .collect();
    (declared_ids, owned_all)
}

fn contract_tokens_in_rhs(
    rhs: &str,
    declared_ids: Option<&std::collections::HashSet<&str>>,
    owned_paths: Option<&[String]>,
) -> Vec<String> {
    parse_structured_contract_items_with_context(rhs, declared_ids, owned_paths, false)
        .map(|(toks, _)| toks)
        .unwrap_or_default()
}

pub(crate) fn task_declared_produced_tokens_with_context(
    task: &PlanTask,
    declared_ids: &std::collections::HashSet<&str>,
    owned_all: &[String],
) -> Vec<String> {
    let mut out = Vec::new();
    for iface in &task.interfaces {
        if let Some((true, rhs)) = split_interface_directive(iface) {
            for tok in contract_tokens_in_rhs(rhs, Some(declared_ids), Some(owned_all)) {
                if !out.contains(&tok) {
                    out.push(tok);
                }
            }
        }
    }
    out
}

fn produced_token_matches(
    declared_tok: &str,
    artifact: &str,
    declared_ids: Option<&std::collections::HashSet<&str>>,
) -> bool {
    declared_tok == artifact
        || declared_tok.eq_ignore_ascii_case(artifact)
        || declared_tok.split_once(':').is_some_and(|(lhs, rhs)| {
            let l = lhs.trim();
            (is_task_ref_like(l) || declared_ids.is_some_and(|ids| ids.contains(l))) && {
                let r = rhs.trim();
                r == artifact || r.eq_ignore_ascii_case(artifact)
            }
        })
}

fn interface_mentions_contract_structured(
    iface: &str,
    cid: &str,
    declared_ids: Option<&std::collections::HashSet<&str>>,
    owned_paths: Option<&[String]>,
) -> bool {
    if let Some((_, rhs)) = split_interface_directive(iface) {
        contract_tokens_in_rhs(rhs, declared_ids, owned_paths)
            .into_iter()
            .any(|tok| produced_token_matches(&tok, cid, declared_ids))
    } else {
        text_mentions_contract(iface, cid)
    }
}

fn consumed_output_mentions_contract_structured(
    raw_co: &str,
    cid: &str,
    already_normalized: bool,
    declared_ids: Option<&std::collections::HashSet<&str>>,
    owned_paths: Option<&[String]>,
) -> bool {
    if already_normalized {
        return produced_token_matches(raw_co.trim(), cid, declared_ids);
    }
    contract_tokens_in_rhs(raw_co, declared_ids, owned_paths)
        .into_iter()
        .any(|tok| produced_token_matches(&tok, cid, declared_ids))
}

fn validate_plan_traceability_and_contracts(plan: &CanonicalPlan) -> Result<(), B3Error> {
    // 1. Reject empty or placeholder registries, canonical checks, unindexed entries, and interface directives.
    if !plan.canonical_checks.trim().is_empty() && is_tbd_placeholder(&plan.canonical_checks) {
        return Err(plan_err(
            "MISSING_FIELD",
            "plan",
            "placeholder canonical_checks",
        ));
    }
    for (id, body) in &plan.reqs_registry {
        if body.trim().is_empty() || is_tbd_placeholder(body) {
            return Err(plan_err(
                "MISSING_FIELD",
                id,
                "empty or placeholder requirement",
            ));
        }
    }
    for (id, body) in &plan.invariants_registry {
        if body.trim().is_empty() || is_tbd_placeholder(body) {
            return Err(plan_err(
                "MISSING_FIELD",
                id,
                "empty or placeholder invariant",
            ));
        }
    }
    for (id, body) in &plan.shared_contracts {
        if body.trim().is_empty() || is_tbd_placeholder(body) {
            return Err(plan_err(
                "MISSING_FIELD",
                id,
                "empty or placeholder shared contract",
            ));
        }
    }
    for (label, list) in [
        ("requirement", &plan.unindexed_reqs),
        ("invariant", &plan.unindexed_invariants),
        ("shared contract", &plan.unindexed_contracts),
    ] {
        if list.iter().any(|entry| is_tbd_placeholder(entry)) {
            return Err(plan_err(
                "MISSING_FIELD",
                "plan",
                &format!("placeholder {label}"),
            ));
        }
    }

    #[derive(Debug, Clone)]
    enum DeclaredProduces {
        Undeclared,
        ExplicitNone,
        Items(Vec<String>),
    }
    #[derive(Debug, Clone)]
    struct ConsumedRef {
        token: String,
        from_interfaces: bool,
    }
    let push_consumed = |dest: &mut Vec<ConsumedRef>, tok: &str, from_interfaces: bool| {
        if let Some(existing) = dest.iter_mut().find(|c| c.token == tok) {
            existing.from_interfaces |= from_interfaces;
        } else {
            dest.push(ConsumedRef {
                token: tok.to_string(),
                from_interfaces,
            });
        }
    };

    let (declared_ids, owned_all) = plan_declared_ids_and_owned(plan);
    let mut produces_by_task: BTreeMap<&str, DeclaredProduces> = BTreeMap::new();
    let mut consumes_by_task: BTreeMap<&str, Vec<ConsumedRef>> = BTreeMap::new();
    for t in &plan.tasks {
        if !t.question.trim().is_empty() && is_tbd_placeholder(&t.question) {
            return Err(plan_err(
                "MISSING_FIELD",
                &t.id,
                "placeholder research question",
            ));
        }
        if !t.current_knowledge.trim().is_empty() && is_tbd_placeholder(&t.current_knowledge) {
            return Err(plan_err(
                "MISSING_FIELD",
                &t.id,
                "placeholder current_knowledge",
            ));
        }
        if !t.implication.trim().is_empty() && is_tbd_placeholder(&t.implication) {
            return Err(plan_err("MISSING_FIELD", &t.id, "placeholder implication"));
        }
        let mut prod_items = Vec::new();
        let mut prod_explicit_none = t.interfaces_explicit_empty;
        let mut saw_produces_directive = false;
        let mut cons = Vec::new();
        for iface in &t.interfaces {
            let trimmed = iface.trim();
            if is_tbd_placeholder(trimmed) {
                return Err(plan_err(
                    "MISSING_FIELD",
                    &t.id,
                    "placeholder interface contract",
                ));
            }
            if let Some((is_prod, rhs)) = split_interface_directive(trimmed) {
                if is_prod {
                    saw_produces_directive = true;
                }
                if rhs.is_empty() || is_tbd_placeholder(rhs) {
                    return Err(plan_err(
                        "MISSING_FIELD",
                        &t.id,
                        "empty or placeholder interface contract",
                    ));
                }
                if rhs.eq_ignore_ascii_case("none") || rhs == "[]" {
                    if is_prod {
                        prod_explicit_none = true;
                    }
                    continue;
                }
                let (toks, saw_none) = parse_structured_contract_items_with_context(
                    rhs,
                    Some(&declared_ids),
                    Some(&owned_all),
                    true,
                )
                .map_err(|msg| plan_err("MISSING_FIELD", &t.id, &msg))?;
                if is_prod && saw_none {
                    prod_explicit_none = true;
                }
                for tok in toks {
                    if is_prod {
                        prod_items.push(tok);
                    } else {
                        push_consumed(&mut cons, &tok, true);
                    }
                }
            }
        }
        for raw_co in &t.consumed_outputs {
            let trimmed = raw_co.trim();
            if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") || trimmed == "[]" {
                continue;
            }
            if t.consumed_outputs_normalized {
                let (_, subject) = split_optional_task_ref_prefix(trimmed, Some(&declared_ids));
                if is_tbd_placeholder(trimmed)
                    || is_tbd_placeholder(subject)
                    || is_path_placeholder(subject)
                {
                    return Err(plan_err(
                        "MISSING_FIELD",
                        &t.id,
                        "placeholder consumed_outputs entry",
                    ));
                }
                push_consumed(&mut cons, trimmed, false);
                continue;
            }
            let (toks, _) = parse_structured_contract_items_with_context(
                trimmed,
                Some(&declared_ids),
                Some(&owned_all),
                true,
            )
            .map_err(|_| plan_err("MISSING_FIELD", &t.id, "placeholder consumed_outputs entry"))?;
            for tok in toks {
                push_consumed(&mut cons, &tok, false);
            }
        }
        let declared_prod = if !prod_items.is_empty() {
            DeclaredProduces::Items(prod_items)
        } else if prod_explicit_none {
            DeclaredProduces::ExplicitNone
        } else if saw_produces_directive {
            DeclaredProduces::Items(Vec::new())
        } else {
            DeclaredProduces::Undeclared
        };
        produces_by_task.insert(t.id.as_str(), declared_prod);
        consumes_by_task.insert(t.id.as_str(), cons);
    }

    // The workflow's normalized size and risk determine strictness even with no mappings.
    let strict_traceability = tshirt_size_rank(&plan.declared_size).is_some_and(|rank| rank >= 3)
        || crate::guard::scope::risk_tier_rank(&plan.declared_risk).is_some_and(|rank| rank >= 2);
    let any_task_maps_reqs = plan.tasks.iter().any(|t| !t.reqs.is_empty());
    if strict_traceability || any_task_maps_reqs {
        for req_id in plan.reqs_registry.keys() {
            if !plan.tasks.iter().any(|t| t.reqs.contains(req_id)) {
                return Err(plan_err(
                    "UNMAPPED_REQUIREMENT",
                    "plan",
                    &format!("requirement '{req_id}' is not mapped to any task"),
                ));
            }
        }
    }

    let any_task_maps_invs = plan.tasks.iter().any(|t| {
        t.reqs
            .iter()
            .any(|r| plan.invariants_registry.contains_key(r))
    });
    if strict_traceability || any_task_maps_invs {
        for inv_id in plan.invariants_registry.keys() {
            if !plan.tasks.iter().any(|t| t.reqs.contains(inv_id)) {
                return Err(plan_err(
                    "UNMAPPED_INVARIANT",
                    "plan",
                    &format!("invariant '{inv_id}' is not mapped to any task"),
                ));
            }
        }
    }

    // Shared symmetric helper: structured `Produces:` matches parsed tokens only (never parenthetical prose).
    // Free-form `- interfaces: ApiV1` fallback applies only to shared contracts when no structured `Produces:` exists.
    let task_produces_contract = |cand: &PlanTask, cid: &str| -> bool {
        let explicit = produces_by_task.get(cand.id.as_str()).is_some_and(|dp| {
            matches!(dp, DeclaredProduces::Items(list) if list.iter().any(|p| produced_token_matches(p, cid, Some(&declared_ids))))
        });
        let free_shared = plan.shared_contracts.contains_key(cid)
            && matches!(
                produces_by_task.get(cand.id.as_str()),
                Some(DeclaredProduces::Undeclared)
            )
            && cand.interfaces.iter().any(|iface| {
                split_interface_directive(iface).is_none() && text_mentions_contract(iface, cid)
            });
        explicit || free_shared
    };

    // 4. Shared contract references must not be orphaned (ignore parenthetical comments in structured directives).
    for cid in plan.shared_contracts.keys() {
        let referenced = plan.tasks.iter().any(|t| {
            t.reqs.contains(cid)
                || task_produces_contract(t, cid)
                || consumes_by_task
                    .get(t.id.as_str())
                    .into_iter()
                    .flatten()
                    .any(|cref| {
                        let art = cref
                            .token
                            .split_once(':')
                            .map(|(_, r)| r.trim())
                            .unwrap_or(cref.token.as_str());
                        produced_token_matches(art, cid, Some(&declared_ids))
                    })
                || t.interfaces.iter().any(|iface| {
                    split_interface_directive(iface).is_none() && text_mentions_contract(iface, cid)
                })
        });
        if !referenced {
            return Err(plan_err(
                "UNMAPPED_CONTRACT",
                "plan",
                &format!("shared contract '{cid}' is not referenced by any task"),
            ));
        }
    }

    // 5. Build transitive hard `depends_on` reachability (excluding `order_after`-only edges).
    let task_ids: BTreeSet<&str> = plan.tasks.iter().map(|t| t.id.as_str()).collect();
    let claim_unit: BTreeMap<&str, &str> = plan
        .claims
        .iter()
        .map(|c| (c.claim_id.as_str(), c.unit.as_str()))
        .collect();
    let mut claims_by_unit: BTreeMap<&str, Vec<&PlanClaim>> = BTreeMap::new();
    for c in &plan.claims {
        if !c.unit.is_empty() {
            claims_by_unit.entry(c.unit.as_str()).or_default().push(c);
        }
    }
    let claim_by_id: BTreeMap<&str, &PlanClaim> = plan
        .claims
        .iter()
        .map(|c| (c.claim_id.as_str(), c))
        .collect();
    let mut hard_prereqs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for t in &plan.tasks {
        let mut deps = Vec::new();
        for edge in &t.depends_on {
            let target = claim_unit
                .get(edge.target_id.as_str())
                .copied()
                .filter(|u| !u.is_empty())
                .unwrap_or(edge.target_id.as_str());
            if task_ids.contains(target) && target != t.id.as_str() && !deps.contains(&target) {
                deps.push(target);
            }
        }
        let mut unit_claims: Vec<&PlanClaim> = claims_by_unit
            .get(t.id.as_str())
            .cloned()
            .unwrap_or_default();
        for cid in &t.claims {
            if let Some(&c) = claim_by_id.get(cid.as_str()) {
                if c.unit != t.id {
                    unit_claims.push(c);
                }
            }
        }
        for c in unit_claims {
            for dc in &c.depends_on_claims {
                if let Some(&u) = claim_unit.get(dc.as_str()) {
                    if task_ids.contains(u) && u != t.id.as_str() && !deps.contains(&u) {
                        deps.push(u);
                    }
                }
            }
        }
        hard_prereqs.insert(t.id.as_str(), deps);
    }

    let mut hard_reach_by_task: std::collections::HashMap<&str, BTreeSet<&str>> =
        std::collections::HashMap::with_capacity(plan.tasks.len());
    for t in &plan.tasks {
        let mut seen = BTreeSet::new();
        let mut queue = VecDeque::new();
        if let Some(direct) = hard_prereqs.get(t.id.as_str()) {
            for &p in direct {
                if seen.insert(p) {
                    queue.push_back(p);
                }
            }
        }
        while let Some(cur) = queue.pop_front() {
            if let Some(direct) = hard_prereqs.get(cur) {
                for &p in direct {
                    if seen.insert(p) {
                        queue.push_back(p);
                    }
                }
            }
        }
        hard_reach_by_task.insert(t.id.as_str(), seen);
    }
    let empty_reach: BTreeSet<&str> = BTreeSet::new();

    // 6. Validate structured `Consumes:` and `consumed_outputs` references against producers and `depends_on` edges.
    for t in &plan.tasks {
        let reach = hard_reach_by_task
            .get(t.id.as_str())
            .unwrap_or(&empty_reach);
        for cref in consumes_by_task.get(t.id.as_str()).into_iter().flatten() {
            let tok = cref.token.as_str();
            if let Some((up_id, artifact)) = tok.split_once(':') {
                let up_id = up_id.trim();
                let artifact = artifact.trim();
                if task_ids.contains(up_id) {
                    if artifact.is_empty() {
                        return Err(plan_err(
                            "INCOMPATIBLE_CONTRACT_EDGE",
                            &t.id,
                            &format!("consumed reference '{tok}' is missing artifact name"),
                        ));
                    }
                    if up_id == t.id {
                        return Err(plan_err(
                            "SELF_DEPENDENCY",
                            &t.id,
                            "task cannot consume its own output",
                        ));
                    }
                    if !reach.contains(up_id) {
                        return Err(plan_err(
                            "INCOMPATIBLE_CONTRACT_EDGE",
                            &t.id,
                            &format!("consumes output from '{up_id}' without depends_on edge"),
                        ));
                    }
                    match produces_by_task.get(up_id) {
                        Some(DeclaredProduces::ExplicitNone) => {
                            return Err(plan_err(
                                "INCOMPATIBLE_CONTRACT_EDGE",
                                &t.id,
                                &format!(
                                    "prerequisite '{up_id}' explicitly declares no output for '{artifact}'"
                                ),
                            ));
                        }
                        Some(DeclaredProduces::Items(up_prod))
                            if !up_prod.iter().any(|p| {
                                produced_token_matches(p, artifact, Some(&declared_ids))
                            }) =>
                        {
                            return Err(plan_err(
                                "INCOMPATIBLE_CONTRACT_EDGE",
                                &t.id,
                                &format!("prerequisite '{up_id}' does not produce '{artifact}'"),
                            ));
                        }
                        _ => {}
                    }
                    continue;
                }
                if cref.from_interfaces
                    && is_task_ref_like(up_id)
                    && !plan.shared_contracts.contains_key(up_id)
                {
                    return Err(plan_err(
                        "MISSING_PRODUCER",
                        &t.id,
                        &format!("consumed reference '{tok}' names unknown producer '{up_id}'"),
                    ));
                }
            }

            let is_known_contract = plan.shared_contracts.contains_key(tok)
                || produces_by_task.values().any(|dp| {
                    matches!(dp, DeclaredProduces::Items(list) if list.iter().any(|p| produced_token_matches(p, tok, Some(&declared_ids))))
                });
            if !is_known_contract {
                continue;
            }
            let producers: Vec<&str> = plan
                .tasks
                .iter()
                .filter(|cand| cand.id != t.id && task_produces_contract(cand, tok))
                .map(|cand| cand.id.as_str())
                .collect();
            if producers.is_empty() {
                return Err(plan_err(
                    "MISSING_PRODUCER",
                    &t.id,
                    &format!("consumed contract '{tok}' has no producer task"),
                ));
            }
            if !producers.iter().any(|p| reach.contains(p)) {
                return Err(plan_err(
                    "INCOMPATIBLE_CONTRACT_EDGE",
                    &t.id,
                    &format!("consumes contract '{tok}' without depends_on path from producer"),
                ));
            }
        }
    }

    // 7. In multi-task plans, shared contracts explicitly produced via `Produces:` must have a consumer
    // bound specifically to that `(producer_id, cid)` pair via hard `depends_on` (symmetric with Step 6).
    if plan.tasks.len() > 1 {
        for cid in plan.shared_contracts.keys() {
            let explicit_producers: Vec<&str> = plan
                .tasks
                .iter()
                .filter(|t| {
                    produces_by_task.get(t.id.as_str()).is_some_and(
                        |dp| matches!(dp, DeclaredProduces::Items(list) if list.iter().any(|p| produced_token_matches(p, cid, Some(&declared_ids)))),
                    )
                })
                .map(|t| t.id.as_str())
                .collect();
            if explicit_producers.is_empty() {
                continue;
            }
            for &producer_id in &explicit_producers {
                let has_consumer = plan.tasks.iter().any(|other| {
                    if other.id == producer_id {
                        return false;
                    }
                    let reach_other = hard_reach_by_task
                        .get(other.id.as_str())
                        .unwrap_or(&empty_reach);
                    if !reach_other.contains(producer_id) {
                        return false;
                    }
                    let by_consumed = consumes_by_task
                        .get(other.id.as_str())
                        .into_iter()
                        .flatten()
                        .any(|cref| {
                            if let Some((up_id, art)) = cref.token.split_once(':') {
                                up_id.trim() == producer_id
                                    && produced_token_matches(art.trim(), cid, Some(&declared_ids))
                            } else {
                                produced_token_matches(&cref.token, cid, Some(&declared_ids))
                            }
                        });
                    let by_free_iface = other.interfaces.iter().any(|iface| {
                        split_interface_directive(iface).is_none()
                            && text_mentions_contract(iface, cid)
                    });
                    let by_req = other.reqs.contains(cid);
                    by_consumed || by_free_iface || by_req
                });
                if !has_consumer {
                    return Err(plan_err(
                        "MISSING_CONSUMER",
                        producer_id,
                        &format!("shared contract '{cid}' is produced without any consumer task"),
                    ));
                }
            }
        }
    }

    Ok(())
}

fn find_cycle_path(nodes: &[String], edges: &BTreeMap<String, Vec<String>>) -> Option<Vec<String>> {
    let mut state: BTreeMap<String, u8> = BTreeMap::new(); // 0=unvisited, 1=visiting, 2=done
    let mut stack: Vec<String> = Vec::new();

    fn dfs(
        u: &str,
        edges: &BTreeMap<String, Vec<String>>,
        state: &mut BTreeMap<String, u8>,
        stack: &mut Vec<String>,
    ) -> Option<Vec<String>> {
        state.insert(u.to_string(), 1);
        stack.push(u.to_string());
        if let Some(nexts) = edges.get(u) {
            for v in nexts {
                match state.get(v).copied().unwrap_or(0) {
                    1 => {
                        if let Some(pos) = stack.iter().position(|x| x == v) {
                            let mut cyc = stack[pos..].to_vec();
                            cyc.push(v.clone());
                            return Some(cyc);
                        }
                    }
                    0 => {
                        if let Some(cyc) = dfs(v, edges, state, stack) {
                            return Some(cyc);
                        }
                    }
                    _ => {}
                }
            }
        }
        stack.pop();
        state.insert(u.to_string(), 2);
        None
    }

    for n in nodes {
        if state.get(n).copied().unwrap_or(0) == 0 {
            if let Some(cyc) = dfs(n, edges, &mut state, &mut stack) {
                return Some(cyc);
            }
        }
    }
    None
}

fn detect_cycles_in_tasks(tasks: &[PlanTask], claims: &[PlanClaim]) -> Result<(), B3Error> {
    let claim_unit: BTreeMap<&str, &str> = claims
        .iter()
        .map(|c| (c.claim_id.as_str(), c.unit.as_str()))
        .collect();

    let mut nodes: Vec<String> = tasks.iter().map(|t| t.id.clone()).collect();
    nodes.extend(claims.iter().map(|c| c.claim_id.clone()));
    nodes = sort_ordinal(nodes, false);

    // Unified directed graph (prerequisite -> dependent) covering task, claim, and mixed claim/unit edges.
    let mut adj: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for c in claims {
        if !c.unit.is_empty() {
            adj.entry(c.unit.clone())
                .or_default()
                .push(c.claim_id.clone());
        }
        for dep in &c.depends_on_claims {
            adj.entry(dep.clone()).or_default().push(c.claim_id.clone());
            if !c.unit.is_empty() && claim_unit.get(dep.as_str()) != Some(&c.unit.as_str()) {
                adj.entry(dep.clone()).or_default().push(c.unit.clone());
            }
        }
    }
    for t in tasks {
        for d in &t.depends_on {
            adj.entry(d.target_id.clone())
                .or_default()
                .push(t.id.clone());
        }
        for ord in &t.order_after {
            adj.entry(ord.clone()).or_default().push(t.id.clone());
        }
    }
    for v in adj.values_mut() {
        *v = sort_ordinal(std::mem::take(v), false);
    }
    if let Some(cyc) = find_cycle_path(&nodes, &adj) {
        return Err(plan_err("DEPENDENCY_CYCLE", &cyc[0], &cyc.join("->")));
    }
    Ok(())
}

fn task_resolved_claim_ids<'a>(plan: &'a CanonicalPlan, task: &'a PlanTask) -> Vec<String> {
    let mut ids = task.claims.clone();
    for c in &plan.claims {
        if c.unit == task.id && !ids.contains(&c.claim_id) {
            ids.push(c.claim_id.clone());
        }
    }
    sort_ordinal(ids, false)
}

/// Precomputed plan-wide indices reused across per-task contract fingerprinting,
/// consumed-path resolution, unresolved-source checks, and DAG evaluation so callers
/// avoid $O(V^2 \cdot P)$ / $O(V^3 \cdot P)$ repeated scans of `CanonicalPlan`.
pub(crate) struct PlanContractContext<'a> {
    pub plan: &'a CanonicalPlan,
    pub declared_ids: std::collections::HashSet<&'a str>,
    pub owned_all: Vec<String>,
    pub logical_contracts: std::collections::HashSet<String>,
    claim_map: BTreeMap<&'a str, &'a PlanClaim>,
    claims_by_unit: BTreeMap<&'a str, Vec<&'a PlanClaim>>,
    source_map: BTreeMap<&'a str, &'a PlanSource>,
    global_reqs: Vec<String>,
}

impl<'a> PlanContractContext<'a> {
    pub(crate) fn new(plan: &'a CanonicalPlan) -> Self {
        let (declared_ids, owned_all) = plan_declared_ids_and_owned(plan);
        let claim_map: BTreeMap<&'a str, &'a PlanClaim> = plan
            .claims
            .iter()
            .map(|c| (c.claim_id.as_str(), c))
            .collect();
        let mut claims_by_unit: BTreeMap<&'a str, Vec<&'a PlanClaim>> = BTreeMap::new();
        for c in &plan.claims {
            if !c.unit.is_empty() {
                claims_by_unit.entry(c.unit.as_str()).or_default().push(c);
            }
        }
        for t in &plan.tasks {
            for cid in &t.claims {
                if let Some(&c) = claim_map.get(cid.as_str()) {
                    if c.unit != t.id {
                        let list = claims_by_unit.entry(t.id.as_str()).or_default();
                        if !list.iter().any(|existing| existing.claim_id == c.claim_id) {
                            list.push(c);
                        }
                    }
                }
            }
        }
        let source_map: BTreeMap<&'a str, &'a PlanSource> = plan
            .sources
            .iter()
            .map(|s| (s.source_id.as_str(), s))
            .collect();
        let mut global_reqs = Vec::with_capacity(
            plan.invariants_registry.len()
                + plan.unindexed_invariants.len()
                + plan.research_questions.len(),
        );
        for (id, txt) in &plan.invariants_registry {
            global_reqs.push(format!("global_inv:{id}:{txt}"));
        }
        for txt in &plan.unindexed_invariants {
            global_reqs.push(format!("global_inv_unindexed:{txt}"));
        }
        for rq in &plan.research_questions {
            global_reqs.push(format!("plan_question:{rq}"));
        }
        let mut logical_contracts: std::collections::HashSet<String> = plan
            .shared_contracts
            .keys()
            .map(|k| k.to_ascii_lowercase())
            .collect();
        for t in &plan.tasks {
            for tok in task_declared_produced_tokens_with_context(t, &declared_ids, &owned_all) {
                let bare = tok
                    .split_once(':')
                    .filter(|(lhs, _)| declared_ids.contains(*lhs) || is_task_ref_like(lhs))
                    .map(|(_, rhs)| rhs)
                    .unwrap_or(&tok);
                if !bare.contains('/') && !bare.contains('\\') && !bare.contains('.') {
                    logical_contracts.insert(bare.to_ascii_lowercase());
                }
            }
        }
        Self {
            plan,
            declared_ids,
            owned_all,
            logical_contracts,
            claim_map,
            claims_by_unit,
            source_map,
            global_reqs,
        }
    }

    pub(crate) fn claims_for_unit(&self, task_id: &str) -> &[&'a PlanClaim] {
        self.claims_by_unit
            .get(task_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub(crate) fn task_resolved_claim_ids(&self, task: &PlanTask) -> Vec<String> {
        let mut ids: Vec<String> = task.claims.clone();
        for c in self.claims_for_unit(&task.id) {
            if !ids.contains(&c.claim_id) {
                ids.push(c.claim_id.clone());
            }
        }
        sort_ordinal(ids, false)
    }

    pub(crate) fn resolve_task_claim_details(
        &self,
        task: &PlanTask,
    ) -> (Vec<String>, BTreeSet<String>, Vec<String>) {
        let mut claims = Vec::new();
        let mut source_ids: BTreeSet<String> = task.sources.iter().cloned().collect();
        let mut conditions: Vec<String> = task.evidence_conditions.clone();

        for cid in self.task_resolved_claim_ids(task) {
            if let Some(cl) = self.claim_map.get(cid.as_str()) {
                let deps_c = sort_ordinal(cl.depends_on_claims.clone(), false).join(",");
                let conds_c = sort_ordinal(cl.conditions.clone(), false).join(",");
                claims.push(format!(
                    "{}|{}|{}|{}|{}|[{}]|[{}]",
                    cl.claim_id,
                    cl.class,
                    cl.source_loc,
                    cl.dispute_status,
                    cl.uncertainty,
                    deps_c,
                    conds_c
                ));
                if !cl.source_id.is_empty() {
                    source_ids.insert(cl.source_id.clone());
                }
                conditions.extend(cl.conditions.iter().cloned());
            } else {
                claims.push(cid);
            }
        }
        (
            sort_ordinal(claims, false),
            source_ids,
            sort_ordinal(conditions, false),
        )
    }

    pub(crate) fn resolve_task_source_records(&self, source_ids: &BTreeSet<String>) -> Vec<String> {
        let mut sources = Vec::new();
        for sid in source_ids {
            if let Some(src) = self.source_map.get(sid.as_str()) {
                sources.push(format!(
                    "{}|{}|{}|{}|{}",
                    src.source_id,
                    src.ref_and_edition,
                    src.local_path,
                    src.manifest_ref,
                    src.freshness_conditions
                ));
            } else {
                sources.push(sid.clone());
            }
        }
        sort_ordinal(sources, false)
    }

    pub(crate) fn task_unresolved_sources(&self, task: &PlanTask) -> Vec<String> {
        let mut candidates = task.sources.clone();
        for cl in self.claims_for_unit(&task.id) {
            if !cl.source_id.trim().is_empty()
                && !cl.source_id.eq_ignore_ascii_case("none")
                && !candidates.contains(&cl.source_id)
            {
                candidates.push(cl.source_id.clone());
            }
        }
        let mut out = Vec::new();
        for sid in candidates {
            let trim = sid.trim();
            if trim.is_empty() {
                continue;
            }
            if !is_source_id(trim) {
                out.push(trim.to_string());
            } else if let Some(rec) = self.source_map.get(trim) {
                if is_unresolved_source_record(rec) {
                    out.push(trim.to_string());
                }
            } else if self.plan.sources.is_empty() {
                out.push(trim.to_string());
            }
        }
        out
    }

    pub(crate) fn compute_task_contract_fp(&self, task: &PlanTask) -> Result<String, B3Error> {
        let plan = self.plan;
        let deps: Vec<String> = task
            .depends_on
            .iter()
            .map(|d| match &d.required_stage {
                Some(st) => {
                    let norm = canonical_stage_token(plan.kind, st).unwrap_or_else(|| st.clone());
                    format!("{}@{norm}", d.target_id)
                }
                None => d.target_id.clone(),
            })
            .collect();

        let mut reqs = Vec::with_capacity(task.reqs.len() + self.global_reqs.len() + 2);
        for r in &task.reqs {
            if let Some(txt) = plan.reqs_registry.get(r) {
                reqs.push(format!("{r}:{txt}"));
            } else if let Some(txt) = plan.invariants_registry.get(r) {
                reqs.push(format!("{r}:{txt}"));
            } else {
                reqs.push(r.clone());
            }
        }
        reqs.extend(self.global_reqs.iter().cloned());
        if !task.question.trim().is_empty() {
            reqs.push(format!("unit_question:{}", task.question.trim()));
        }
        if !task.current_knowledge.trim().is_empty() {
            reqs.push(format!(
                "current_knowledge:{}",
                task.current_knowledge.trim()
            ));
        }

        let mut interfaces = Vec::with_capacity(task.interfaces.len() + 2);
        let mut saw_explicit_empty_prod = task.interfaces_explicit_empty;
        let mut saw_real_prod = false;
        for raw_iface in &task.interfaces {
            if let Some((is_prod, rhs)) = split_interface_directive(raw_iface) {
                let items = split_structured_contract_items(rhs);
                let is_empty_sentinel = rhs.eq_ignore_ascii_case("none")
                    || rhs == "[]"
                    || (!items.is_empty()
                        && items
                            .iter()
                            .all(|it| it.trim().eq_ignore_ascii_case("none") || it.trim() == "[]"));
                if is_prod {
                    if is_empty_sentinel {
                        saw_explicit_empty_prod = true;
                        continue;
                    }
                    saw_real_prod = true;
                } else if is_empty_sentinel {
                    interfaces.push("Consumes: none".to_string());
                    continue;
                }
            }
            interfaces.push(raw_iface.clone());
        }
        if saw_explicit_empty_prod && !saw_real_prod {
            interfaces.push("Produces: none".to_string());
        }
        if !task.implication.trim().is_empty() {
            interfaces.push(format!("implication:{}", task.implication.trim()));
        }
        for (cname, cbody) in &plan.shared_contracts {
            let referenced = task.reqs.contains(cname)
                || task.interfaces.iter().any(|i| {
                    interface_mentions_contract_structured(
                        i,
                        cname,
                        Some(&self.declared_ids),
                        Some(&self.owned_all),
                    )
                })
                || task.consumed_outputs.iter().any(|o| {
                    consumed_output_mentions_contract_structured(
                        o,
                        cname,
                        task.consumed_outputs_normalized,
                        Some(&self.declared_ids),
                        Some(&self.owned_all),
                    )
                });
            if referenced {
                interfaces.push(format!("{cname}:{cbody}"));
            }
        }

        let (claims, source_ids, conditions) = self.resolve_task_claim_details(task);
        let sources = self.resolve_task_source_records(&source_ids);

        let input = ContractFingerprintInput {
            depends_on: deps,
            scope: task.scope.clone(),
            acceptance_criteria: task.acceptance_criteria.clone(),
            reqs,
            interfaces,
            consumed_outputs: task.consumed_outputs.clone(),
            watched_paths: task.watched_paths.clone(),
            claims,
            sources,
            evidence_conditions: conditions,
            verification: vec![task.verification.clone()],
            required_cases: task.required_cases.clone(),
        };
        hash_contract(&input)
    }

    pub(crate) fn compute_all_task_contract_fps(
        &self,
    ) -> Result<BTreeMap<String, String>, B3Error> {
        let mut out = BTreeMap::new();
        for task in &self.plan.tasks {
            out.insert(task.id.clone(), self.compute_task_contract_fp(task)?);
        }
        Ok(out)
    }
}

/// Computes the deterministic canonical SHA-256 contract fingerprint for a single plan task/unit.
pub fn compute_task_contract_fp(plan: &CanonicalPlan, task: &PlanTask) -> Result<String, B3Error> {
    PlanContractContext::new(plan).compute_task_contract_fp(task)
}

#[derive(Debug, Clone, Default)]
pub(crate) struct VerifiedOutputRecord {
    ship_avail: Option<Availability>,
    stage_avail: [Option<Availability>; 9],
    raw_entries: Vec<String>,
}

impl VerifiedOutputRecord {
    fn insert(&mut self, tid: &str, raw_state: &str, qs: QualifiedState) -> Result<(), B3Error> {
        if qs.stage_mask == 0 {
            if self.ship_avail.is_some() || !self.raw_entries.is_empty() {
                return Err(fail(
                    format!("PLAN_CHECK_FAIL: duplicate --verified-outputs entry for '{tid}'"),
                    1,
                ));
            }
            self.ship_avail = Some(qs.availability);
            self.raw_entries.push(raw_state.to_string());
            return Ok(());
        }
        if self.ship_avail.is_some() {
            return Err(fail(
                format!("PLAN_CHECK_FAIL: duplicate --verified-outputs entry for '{tid}'"),
                1,
            ));
        }
        for (idx, slot) in self.stage_avail.iter_mut().enumerate() {
            if (qs.stage_mask & (1u16 << idx)) != 0 {
                if slot.is_some() {
                    let st_char = (b'C' + idx as u8) as char;
                    return Err(fail(
                        format!(
                            "PLAN_CHECK_FAIL: duplicate --verified-outputs entry for '{tid}' stage '{st_char}'"
                        ),
                        1,
                    ));
                }
                *slot = Some(qs.availability);
            }
        }
        self.raw_entries.push(raw_state.to_string());
        Ok(())
    }

    fn is_unavailable(&self, kind: PlanKind, required: Option<&str>) -> bool {
        if self.ship_avail == Some(Availability::Unavailable) {
            return true;
        }
        if kind != PlanKind::ResearchShip {
            return false;
        }
        if let Some(req_raw) = required {
            if let Some(req) = parse_qualified_state(kind, req_raw) {
                if req.stage_mask != 0 {
                    return (0..9).any(|idx| {
                        (req.stage_mask & (1u16 << idx)) != 0
                            && self.stage_avail[idx] == Some(Availability::Unavailable)
                    });
                }
            }
        }
        self.stage_avail.iter().any(Option::is_some)
            && (0..9)
                .all(|idx| self.stage_avail[idx].map_or(true, |av| av == Availability::Unavailable))
    }

    fn satisfies(&self, kind: PlanKind, required: Option<&str>) -> bool {
        if kind == PlanKind::Ship {
            let Some(h_av) = self.ship_avail else {
                return false;
            };
            if !matches!(h_av, Availability::OutputReady | Availability::Integrated) {
                return false;
            }
            return match required {
                None => true,
                Some(req_raw) => {
                    let Some(req) = parse_qualified_state(kind, req_raw) else {
                        return false;
                    };
                    let need_av = if req.availability == Availability::None {
                        Availability::OutputReady
                    } else {
                        req.availability
                    };
                    availability_satisfies(h_av, need_av)
                }
            };
        }

        // ResearchShip requires explicit per-stage entries; never infer proof or availability across stages.
        match required {
            None => self
                .stage_avail
                .iter()
                .flatten()
                .copied()
                .any(|av| matches!(av, Availability::OutputReady | Availability::Integrated)),
            Some(req_raw) => {
                let Some(req) = parse_qualified_state(kind, req_raw) else {
                    return false;
                };
                let need_av = if req.availability == Availability::None {
                    Availability::OutputReady
                } else {
                    req.availability
                };
                if req.stage_mask == 0 {
                    return self
                        .stage_avail
                        .iter()
                        .flatten()
                        .copied()
                        .any(|av| availability_satisfies(av, need_av));
                }
                (0..9).all(|idx| {
                    if (req.stage_mask & (1u16 << idx)) == 0 {
                        return true;
                    }
                    self.stage_avail[idx].is_some_and(|av| availability_satisfies(av, need_av))
                })
            }
        }
    }

    fn describe(&self) -> String {
        self.raw_entries.join(",")
    }
}

pub(crate) fn parse_verified_outputs_csv(
    csv: &str,
    kind: PlanKind,
) -> Result<BTreeMap<String, VerifiedOutputRecord>, B3Error> {
    let mut out: BTreeMap<String, VerifiedOutputRecord> = BTreeMap::new();
    for raw in split_csv_list(csv) {
        let Some((id_part, st_part)) = raw.split_once('=') else {
            return Err(fail(
                format!(
                    "PLAN_CHECK_FAIL: invalid --verified-outputs entry '{raw}' (expected ID=STATE)"
                ),
                1,
            ));
        };
        let tid = id_part.trim();
        let st = st_part.trim();
        if !is_valid_id(tid) || st.is_empty() {
            return Err(fail(
                format!("PLAN_CHECK_FAIL: invalid --verified-outputs entry '{raw}'"),
                1,
            ));
        }
        let Some(qs) = parse_qualified_state(kind, st) else {
            return Err(fail(
                format!("PLAN_CHECK_FAIL: unknown verified output state '{st}' for '{tid}'"),
                1,
            ));
        };
        out.entry(tid.to_string())
            .or_default()
            .insert(tid, st, qs)?;
    }
    Ok(out)
}

fn availability_satisfies(have: Availability, need: Availability) -> bool {
    match (have, need) {
        (Availability::Unavailable, _) | (_, Availability::Unavailable) => false,
        (_, Availability::None) => true,
        (Availability::Integrated, Availability::Integrated | Availability::OutputReady) => true,
        (Availability::OutputReady, Availability::OutputReady) => true,
        _ => false,
    }
}

fn collect_reachable(starts: &[String], edges: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    let mut visited = BTreeSet::new();
    let mut q = VecDeque::new();
    for s in starts {
        if visited.insert(s.clone()) {
            q.push_back(s.clone());
        }
    }
    while let Some(u) = q.pop_front() {
        if let Some(nexts) = edges.get(&u) {
            for v in nexts {
                if visited.insert(v.clone()) {
                    q.push_back(v.clone());
                }
            }
        }
    }
    sort_ordinal(visited, false)
}

pub struct GraphComputation {
    pub tasks: Vec<TaskGraphInfo>,
    pub critical_path: Vec<String>,
    pub critical_path_metric: &'static str,
    pub eligible_ids: Vec<String>,
}

/// Immutable plan topology & static scheduling metadata built once per `CanonicalPlan` so
/// repeated eligibility probes (e.g. wave-by-wave fixed-point revocation) execute in $O(V + E)$
/// without rebuilding DAG edges, transitive closures, Kahn's topological sort, critical path, or
/// SHA-256 contract fingerprints.
pub(crate) struct PreparedPlanGraph<'a> {
    plan: &'a CanonicalPlan,
    ids: Vec<String>,
    task_map: BTreeMap<&'a str, &'a PlanTask>,
    claim_to_unit: BTreeMap<String, String>,
    prereq_edges: BTreeMap<String, Vec<String>>,
    dep_edges: BTreeMap<String, Vec<String>>,
    trans_prereqs: BTreeMap<String, Vec<String>>,
    trans_deps: BTreeMap<String, Vec<String>>,
    critical_path: Vec<String>,
    critical_path_metric: &'static str,
    cp_set: BTreeSet<String>,
    unresolved_sources_by_task: BTreeMap<String, Vec<String>>,
    check_edges_by_task: BTreeMap<String, Vec<DepEdge>>,
}

impl<'a> PreparedPlanGraph<'a> {
    pub(crate) fn build(
        plan: &'a CanonicalPlan,
        ctx: &PlanContractContext<'a>,
    ) -> Result<Self, B3Error> {
        let claim_to_unit: BTreeMap<String, String> = plan
            .claims
            .iter()
            .map(|c| (c.claim_id.clone(), c.unit.clone()))
            .collect();

        let mut prereq_edges: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut dep_edges: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut task_map: BTreeMap<&'a str, &'a PlanTask> = BTreeMap::new();

        for t in &plan.tasks {
            task_map.insert(t.id.as_str(), t);
            let mut all_p = Vec::new();
            for d in &t.depends_on {
                if let Some(u) = claim_to_unit.get(&d.target_id) {
                    if !u.is_empty() && u != &t.id && !all_p.contains(u) {
                        all_p.push(u.clone());
                    }
                } else if !all_p.contains(&d.target_id) {
                    all_p.push(d.target_id.clone());
                }
            }
            for c in ctx.claims_for_unit(&t.id) {
                for dep in &c.depends_on_claims {
                    if let Some(u) = claim_to_unit.get(dep) {
                        if !u.is_empty() && u != &t.id && !all_p.contains(u) {
                            all_p.push(u.clone());
                        }
                    }
                }
            }
            for o in &t.order_after {
                if !all_p.contains(o) {
                    all_p.push(o.clone());
                }
            }
            all_p = sort_ordinal(all_p, false);
            for p in &all_p {
                dep_edges.entry(p.clone()).or_default().push(t.id.clone());
            }
            prereq_edges.insert(t.id.clone(), all_p);
        }
        for deps in dep_edges.values_mut() {
            *deps = sort_ordinal(std::mem::take(deps), false);
        }

        let mut ids: Vec<String> = plan.tasks.iter().map(|t| t.id.clone()).collect();
        ids = sort_ordinal(ids, false);

        let mut trans_prereqs: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut trans_deps: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for id in &ids {
            let dp = prereq_edges.get(id).map(Vec::as_slice).unwrap_or(&[]);
            trans_prereqs.insert(id.clone(), collect_reachable(dp, &prereq_edges));
            let dd = dep_edges.get(id).map(Vec::as_slice).unwrap_or(&[]);
            trans_deps.insert(id.clone(), collect_reachable(dd, &dep_edges));
        }

        // Grounded duration weights if all tasks specify `duration_ms`, else unit hop counts.
        let use_durations = plan.tasks.iter().all(|t| t.duration_ms.is_some());
        let weight_of = |id: &str| -> u64 {
            if use_durations {
                task_map[id].duration_ms.unwrap_or(1)
            } else {
                1
            }
        };

        // Topological order via Kahn's algorithm
        let mut indeg: BTreeMap<String, usize> = BTreeMap::new();
        for id in &ids {
            indeg.insert(id.clone(), prereq_edges.get(id).map(Vec::len).unwrap_or(0));
        }
        let mut ready_kahn: BTreeSet<String> = indeg
            .iter()
            .filter(|(_, &deg)| deg == 0)
            .map(|(k, _)| k.clone())
            .collect();
        let mut topo = Vec::with_capacity(ids.len());
        while let Some(u) = ready_kahn.pop_first() {
            topo.push(u.clone());
            if let Some(nexts) = dep_edges.get(&u) {
                for v in nexts {
                    if let Some(d) = indeg.get_mut(v) {
                        *d = d.saturating_sub(1);
                        if *d == 0 {
                            ready_kahn.insert(v.clone());
                        }
                    }
                }
            }
        }

        if topo.len() != ids.len() {
            return Err(plan_err(
                "DEPENDENCY_CYCLE",
                ids.first().map(String::as_str).unwrap_or("plan"),
                "cycle detected in dependency graph",
            ));
        }

        let mut best_dist: BTreeMap<String, u64> = BTreeMap::new();
        let mut prev_on_cp: BTreeMap<String, Option<String>> = BTreeMap::new();
        for id in &topo {
            let w = weight_of(id);
            let mut max_p: Option<(u64, String)> = None;
            for p in prereq_edges.get(id).into_iter().flatten() {
                let pd = best_dist[p];
                let cand_better = match &max_p {
                    None => true,
                    Some((cur_d, cur_p)) => pd > *cur_d || (pd == *cur_d && p < cur_p),
                };
                if cand_better {
                    max_p = Some((pd, p.clone()));
                }
            }
            match max_p {
                Some((pd, pp)) => {
                    let distance = pd.checked_add(w).ok_or_else(|| {
                        plan_err(
                            "DURATION_OVERFLOW",
                            id,
                            "critical path duration exceeds u64::MAX milliseconds",
                        )
                    })?;
                    best_dist.insert(id.clone(), distance);
                    prev_on_cp.insert(id.clone(), Some(pp));
                }
                None => {
                    best_dist.insert(id.clone(), w);
                    prev_on_cp.insert(id.clone(), None);
                }
            }
        }

        let sink = ids
            .iter()
            .max_by(|a, b| {
                let da = best_dist.get(*a).copied().unwrap_or(0);
                let db = best_dist.get(*b).copied().unwrap_or(0);
                let ua = trans_deps.get(*a).map(Vec::len).unwrap_or(0);
                let ub = trans_deps.get(*b).map(Vec::len).unwrap_or(0);
                da.cmp(&db).then_with(|| ua.cmp(&ub)).then_with(|| b.cmp(a))
            })
            .cloned();
        let mut critical_path = Vec::new();
        let mut cur_cp = sink;
        while let Some(node) = cur_cp {
            critical_path.push(node.clone());
            cur_cp = prev_on_cp.get(&node).and_then(|o| o.clone());
        }
        critical_path.reverse();
        let cp_set: BTreeSet<String> = critical_path.iter().cloned().collect();

        let mut unresolved_sources_by_task = BTreeMap::new();
        let mut check_edges_by_task = BTreeMap::new();
        for id in &ids {
            let t = task_map[id.as_str()];
            let unres = if plan.kind == PlanKind::ResearchShip {
                ctx.task_unresolved_sources(t)
            } else {
                Vec::new()
            };
            let mut check_edges = t.depends_on.clone();
            // Enforce cross-unit claim dependencies once source discovery is resolved (preserve Stage C discovery).
            if plan.kind == PlanKind::ResearchShip && unres.is_empty() {
                let mut claim_deps = Vec::new();
                for c in ctx.claims_for_unit(&t.id) {
                    for dep in &c.depends_on_claims {
                        if claim_to_unit.get(dep).map(String::as_str) != Some(t.id.as_str())
                            && !check_edges.iter().any(|e| {
                                &e.target_id == dep && e.required_stage.as_deref() == Some("E")
                            })
                            && !claim_deps.contains(dep)
                        {
                            claim_deps.push(dep.clone());
                        }
                    }
                }
                for dep in sort_ordinal(claim_deps, false) {
                    check_edges.push(DepEdge {
                        target_id: dep,
                        required_stage: Some("E".to_string()),
                    });
                }
            }
            unresolved_sources_by_task.insert(id.clone(), unres);
            check_edges_by_task.insert(id.clone(), check_edges);
        }

        Ok(Self {
            plan,
            ids,
            task_map,
            claim_to_unit,
            prereq_edges,
            dep_edges,
            trans_prereqs,
            trans_deps,
            critical_path,
            critical_path_metric: if use_durations { "duration_ms" } else { "hops" },
            cp_set,
            unresolved_sources_by_task,
            check_edges_by_task,
        })
    }

    pub(crate) fn ids(&self) -> &[String] {
        &self.ids
    }

    pub(crate) fn evaluate_task_status(
        &self,
        id: &str,
        verified_outputs: &BTreeMap<String, VerifiedOutputRecord>,
        active_set: &BTreeSet<&str>,
        completed_set: &BTreeSet<&str>,
    ) -> (&'static str, String) {
        if active_set.contains(id) {
            return ("active", "ACTIVE_WORKER".to_string());
        }
        if completed_set.contains(id) {
            return ("completed", "COMPLETED".to_string());
        }
        let t = self.task_map[id];
        let unres = self
            .unresolved_sources_by_task
            .get(id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let check_edges = self
            .check_edges_by_task
            .get(id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let mut blocked_reason: Option<String> = None;
        for edge in check_edges {
            let is_claim_dep = self.claim_to_unit.contains_key(&edge.target_id);
            let out_key = &edge.target_id;
            let parent_unit = self
                .claim_to_unit
                .get(&edge.target_id)
                .filter(|u| !u.is_empty())
                .map(String::as_str)
                .unwrap_or(&edge.target_id);

            // Never substitute unit-level output for claim-specific proof.
            match verified_outputs.get(out_key.as_str()) {
                None => {
                    if is_claim_dep
                        && (completed_set.contains(parent_unit)
                            || verified_outputs.contains_key(parent_unit))
                    {
                        blocked_reason =
                            Some(format!("PREREQ_CLAIM_UNVERIFIED({})", edge.target_id));
                    } else if completed_set.contains(parent_unit)
                        || completed_set.contains(out_key.as_str())
                    {
                        blocked_reason =
                            Some(format!("PREREQ_OUTPUT_UNAVAILABLE({})", edge.target_id));
                    } else {
                        blocked_reason = Some(format!("WAITING_PREREQ({})", edge.target_id));
                    }
                    break;
                }
                Some(rec) if rec.is_unavailable(self.plan.kind, edge.required_stage.as_deref()) => {
                    blocked_reason = Some(format!("PREREQ_OUTPUT_UNAVAILABLE({})", edge.target_id));
                    break;
                }
                Some(rec) => {
                    if self.plan.kind == PlanKind::ResearchShip {
                        let req_mask = edge
                            .required_stage
                            .as_deref()
                            .and_then(|s| parse_qualified_state(self.plan.kind, s))
                            .map(|qs| qs.stage_mask)
                            .unwrap_or(0);
                        if req_mask == 0 || (req_mask & !stage_bit('C')) != 0 {
                            let parent_unres = self
                                .unresolved_sources_by_task
                                .get(parent_unit)
                                .map(Vec::as_slice)
                                .unwrap_or(&[]);
                            if !parent_unres.is_empty() {
                                blocked_reason =
                                    Some(format!("PREREQ_SOURCE_UNRESOLVED({})", edge.target_id));
                                break;
                            }
                        }
                    }
                    if !rec.satisfies(self.plan.kind, edge.required_stage.as_deref()) {
                        let req_disp = edge.required_stage.as_deref().unwrap_or("verified");
                        blocked_reason = Some(format!(
                            "PREREQ_STAGE_UNMET({}:have={},need={req_disp})",
                            edge.target_id,
                            rec.describe()
                        ));
                        break;
                    }
                }
            }
        }
        if blocked_reason.is_none() {
            for ord in &t.order_after {
                let ord_done = completed_set.contains(ord.as_str())
                    || verified_outputs
                        .get(ord)
                        .is_some_and(|r| r.satisfies(self.plan.kind, None));
                if !ord_done {
                    blocked_reason = Some(format!("WAITING_ORDER({ord})"));
                    break;
                }
            }
        }
        match blocked_reason {
            Some(r) => ("blocked", r),
            None => {
                if unres.is_empty() {
                    ("eligible", "READY".to_string())
                } else {
                    (
                        "eligible",
                        format!("READY_STAGE_C(unresolved_sources={})", unres.join(",")),
                    )
                }
            }
        }
    }

    pub(crate) fn evaluate_into_graph(
        &self,
        task_fps: &BTreeMap<String, String>,
        verified_outputs: &BTreeMap<String, VerifiedOutputRecord>,
        active_set: &BTreeSet<&str>,
        completed_set: &BTreeSet<&str>,
    ) -> GraphComputation {
        let mut infos = Vec::with_capacity(self.ids.len());
        for id in &self.ids {
            let fp = task_fps.get(id).cloned().unwrap_or_default();
            let direct_p = self.prereq_edges.get(id).cloned().unwrap_or_default();
            let trans_p = self.trans_prereqs.get(id).cloned().unwrap_or_default();
            let direct_d = self.dep_edges.get(id).cloned().unwrap_or_default();
            let trans_d = self.trans_deps.get(id).cloned().unwrap_or_default();
            let unlocks = trans_d.len();
            let (status, reason) =
                self.evaluate_task_status(id, verified_outputs, active_set, completed_set);
            infos.push(TaskGraphInfo {
                id: id.clone(),
                fingerprint: fp,
                prereqs_direct: direct_p,
                prereqs_transitive: trans_p,
                dependents_direct: direct_d,
                dependents_transitive: trans_d,
                unlock_count: unlocks,
                status,
                reason,
                on_critical_path: self.cp_set.contains(id),
            });
        }
        let mut eligible: Vec<&TaskGraphInfo> =
            infos.iter().filter(|i| i.status == "eligible").collect();
        eligible.sort_by(|a, b| {
            b.on_critical_path
                .cmp(&a.on_critical_path)
                .then_with(|| b.unlock_count.cmp(&a.unlock_count))
                .then_with(|| a.id.cmp(&b.id))
        });
        let eligible_ids = eligible.into_iter().map(|i| i.id.clone()).collect();
        GraphComputation {
            tasks: infos,
            critical_path: self.critical_path.clone(),
            critical_path_metric: self.critical_path_metric,
            eligible_ids,
        }
    }
}

/// Computes prerequisites, dependents, unlock counts, critical path, and dependency eligibility.
pub fn compute_graph(
    plan: &CanonicalPlan,
    verified_outputs_csv: &str,
    active_tasks_csv: &str,
    completed_tasks_csv: &str,
) -> Result<GraphComputation, B3Error> {
    let verified_outputs = parse_verified_outputs_csv(verified_outputs_csv, plan.kind)?;
    let active_owned = task_id_list(active_tasks_csv);
    let completed_owned = task_id_list(completed_tasks_csv);
    let active_set: BTreeSet<&str> = active_owned.iter().map(String::as_str).collect();
    let completed_set: BTreeSet<&str> = completed_owned.iter().map(String::as_str).collect();
    let ctx = PlanContractContext::new(plan);
    let prepared = PreparedPlanGraph::build(plan, &ctx)?;
    let task_fps = ctx.compute_all_task_contract_fps()?;
    Ok(prepared.evaluate_into_graph(&task_fps, &verified_outputs, &active_set, &completed_set))
}

pub struct InvalidationReport {
    pub items: Vec<InvalidationItem>,
    pub added: Vec<String>,
    pub unaffected: Vec<String>,
    pub widened_reason: Option<String>,
}

fn paths_overlap(a: &str, b: &str) -> bool {
    let na = normalize_path_value(a).trim_end_matches('/').to_string();
    let nb = normalize_path_value(b).trim_end_matches('/').to_string();
    if na.is_empty() || nb.is_empty() {
        return false;
    }
    if test_path_match(&na, std::slice::from_ref(&nb))
        || test_path_match(&nb, std::slice::from_ref(&na))
    {
        return true;
    }
    if cfg!(windows) {
        let la = na.to_ascii_lowercase();
        let lb = nb.to_ascii_lowercase();
        return test_path_match(&la, std::slice::from_ref(&lb))
            || test_path_match(&lb, std::slice::from_ref(&la));
    }
    false
}

fn inv_stage_rank(stage: &str) -> u8 {
    match stage {
        "C" => 0,
        "D" => 1,
        "E" => 2,
        "F" => 3,
        "G" => 4,
        _ => 5,
    }
}

/// Computes selective invalidation closure over baseline diffs, explicit changes,
/// claim dependencies, and hard task dependencies (`depends_on`), excluding `order_after`.
pub fn compute_invalidation(
    plan: &CanonicalPlan,
    graph: &GraphComputation,
    baseline: Option<&CanonicalPlan>,
    opts: &PlanCheckOptions<'_>,
) -> Result<InvalidationReport, B3Error> {
    let all_ids: Vec<String> = graph.tasks.iter().map(|t| t.id.clone()).collect();
    let fp_by_id: BTreeMap<&str, &str> = graph
        .tasks
        .iter()
        .map(|g| (g.id.as_str(), g.fingerprint.as_str()))
        .collect();
    compute_invalidation_with_fps(plan, &all_ids, &fp_by_id, baseline, opts)
}

/// Same as [`compute_invalidation`] reusing caller-computed task contract fingerprints and
/// sorted task IDs without requiring a throwaway `GraphComputation`.
pub(crate) fn compute_invalidation_with_fps(
    plan: &CanonicalPlan,
    all_ids: &[String],
    fp_by_id: &BTreeMap<&str, &str>,
    baseline: Option<&CanonicalPlan>,
    opts: &PlanCheckOptions<'_>,
) -> Result<InvalidationReport, B3Error> {
    let has_seeds = baseline.is_some()
        || !opts.changed_tasks_csv.trim().is_empty()
        || !opts.changed_reqs_csv.trim().is_empty()
        || !opts.changed_contracts_csv.trim().is_empty()
        || !opts.changed_sources_csv.trim().is_empty()
        || !opts.changed_claims_csv.trim().is_empty()
        || !opts.changed_paths_csv.trim().is_empty();

    if !has_seeds {
        return Ok(InvalidationReport {
            items: Vec::new(),
            added: Vec::new(),
            unaffected: all_ids.to_vec(),
            widened_reason: None,
        });
    }

    let task_by_id: BTreeMap<&str, &PlanTask> =
        plan.tasks.iter().map(|t| (t.id.as_str(), t)).collect();
    let claim_map: BTreeMap<&str, &PlanClaim> = plan
        .claims
        .iter()
        .map(|c| (c.claim_id.as_str(), c))
        .collect();

    let default_exec_stage: &'static str = if plan.kind == PlanKind::ResearchShip {
        "G"
    } else {
        "execution"
    };
    let global_stage: &'static str = if plan.kind == PlanKind::ResearchShip {
        "C"
    } else {
        "execution"
    };

    let mut direct_seeds: BTreeMap<String, (String, &'static str)> = BTreeMap::new();
    let mut seed_claims: BTreeMap<String, &'static str> = BTreeMap::new();
    let mut widen_reasons: Vec<String> = Vec::new();

    let record_task_seed = |seeds: &mut BTreeMap<String, (String, &'static str)>,
                            id: &str,
                            reason: String,
                            stage: &'static str| {
        let entry = seeds
            .entry(id.to_string())
            .or_insert_with(|| (reason.clone(), stage));
        if !entry.0.contains(&reason) {
            entry.0.push(';');
            entry.0.push_str(&reason);
        }
        if inv_stage_rank(stage) < inv_stage_rank(entry.1) {
            entry.1 = stage;
        }
    };

    let record_claim_seed =
        |cseeds: &mut BTreeMap<String, &'static str>, cid: &str, stage: &'static str| {
            let entry = cseeds.entry(cid.to_string()).or_insert(stage);
            if inv_stage_rank(stage) < inv_stage_rank(entry) {
                *entry = stage;
            }
        };

    let seed_claim = |seeds: &mut BTreeMap<String, (String, &'static str)>,
                      cseeds: &mut BTreeMap<String, &'static str>,
                      widen: &mut Vec<String>,
                      cl_id: &str,
                      reason: String,
                      stage: &'static str|
     -> bool {
        if let Some(cl) = claim_map.get(cl_id) {
            record_claim_seed(cseeds, cl_id, stage);
            if !cl.unit.is_empty() && task_by_id.contains_key(cl.unit.as_str()) {
                record_task_seed(seeds, &cl.unit, reason, stage);
            } else {
                widen.push(format!("claim '{cl_id}' lacks owning unit"));
            }
            return true;
        }
        false
    };

    let seed_source = |seeds: &mut BTreeMap<String, (String, &'static str)>,
                       cseeds: &mut BTreeMap<String, &'static str>,
                       src_id: &str,
                       reason: &str|
     -> bool {
        let mut matched = false;
        for cl in &plan.claims {
            if cl.source_id == src_id {
                matched = true;
                record_claim_seed(cseeds, &cl.claim_id, "C");
                if !cl.unit.is_empty() && task_by_id.contains_key(cl.unit.as_str()) {
                    record_task_seed(seeds, &cl.unit, reason.to_string(), "C");
                }
            }
        }
        for t in &plan.tasks {
            if t.sources.iter().any(|s| s == src_id) {
                matched = true;
                record_task_seed(seeds, &t.id, reason.to_string(), "C");
            }
        }
        matched
    };

    let seed_req_hits =
        |seeds: &mut BTreeMap<String, (String, &'static str)>, rk: &str, reason: String| -> bool {
            if plan.invariants_registry.contains_key(rk) {
                for id in all_ids {
                    record_task_seed(seeds, id, reason.clone(), global_stage);
                }
                return true;
            }
            let mut matched = false;
            for t in &plan.tasks {
                if t.reqs.iter().any(|r| r == rk) {
                    matched = true;
                    record_task_seed(seeds, &t.id, reason.clone(), default_exec_stage);
                }
            }
            matched
        };

    let (declared_ids, owned_all) = plan_declared_ids_and_owned(plan);
    let seed_contract_hits =
        |seeds: &mut BTreeMap<String, (String, &'static str)>, ck: &str, reason: String| -> bool {
            let mut matched = false;
            for t in &plan.tasks {
                if t.reqs.iter().any(|r| r == ck)
                    || t.interfaces.iter().any(|i| {
                        interface_mentions_contract_structured(
                            i,
                            ck,
                            Some(&declared_ids),
                            Some(&owned_all),
                        )
                    })
                    || t.consumed_outputs.iter().any(|o| {
                        consumed_output_mentions_contract_structured(
                            o,
                            ck,
                            t.consumed_outputs_normalized,
                            Some(&declared_ids),
                            Some(&owned_all),
                        )
                    })
                {
                    matched = true;
                    record_task_seed(seeds, &t.id, reason.clone(), default_exec_stage);
                }
            }
            matched
        };

    let mut added_set: BTreeSet<String> = BTreeSet::new();
    if let Some(base) = baseline {
        let base_src_map: BTreeMap<&str, &PlanSource> = base
            .sources
            .iter()
            .map(|s| (s.source_id.as_str(), s))
            .collect();
        let cur_src_map: BTreeMap<&str, &PlanSource> = plan
            .sources
            .iter()
            .map(|s| (s.source_id.as_str(), s))
            .collect();
        for (sid, bsrc) in &base_src_map {
            if cur_src_map.get(sid) != Some(bsrc)
                && !seed_source(
                    &mut direct_seeds,
                    &mut seed_claims,
                    sid,
                    &format!("BASELINE_SOURCE_CHANGED({sid})"),
                )
            {
                widen_reasons.push(format!("unmapped baseline source '{sid}'"));
            }
        }

        let base_claim_map: BTreeMap<&str, &PlanClaim> = base
            .claims
            .iter()
            .map(|c| (c.claim_id.as_str(), c))
            .collect();
        for (cid, bcl) in &base_claim_map {
            if claim_map.get(cid) != Some(bcl)
                && !seed_claim(
                    &mut direct_seeds,
                    &mut seed_claims,
                    &mut widen_reasons,
                    cid,
                    format!("BASELINE_CLAIM_CHANGED({cid})"),
                    "D",
                )
            {
                if !bcl.unit.is_empty() && task_by_id.contains_key(bcl.unit.as_str()) {
                    record_task_seed(
                        &mut direct_seeds,
                        &bcl.unit,
                        format!("BASELINE_CLAIM_REMOVED({cid})"),
                        "D",
                    );
                    record_claim_seed(&mut seed_claims, cid, "D");
                } else {
                    widen_reasons.push(format!("unmapped removed claim '{cid}'"));
                }
            }
        }

        let mut req_keys: BTreeSet<&str> = base.reqs_registry.keys().map(String::as_str).collect();
        req_keys.extend(plan.reqs_registry.keys().map(String::as_str));
        for rk in req_keys {
            if base.reqs_registry.get(rk) != plan.reqs_registry.get(rk)
                && !seed_req_hits(&mut direct_seeds, rk, format!("BASELINE_REQ_CHANGED({rk})"))
            {
                widen_reasons.push(format!("unmapped changed requirement '{rk}'"));
            }
        }
        if base.scope_section != plan.scope_section {
            widen_reasons.push("plan Scope section changed".to_string());
        }
        if base.exclusions_section != plan.exclusions_section {
            widen_reasons.push("plan Exclusions section changed".to_string());
        }
        if base.canonical_checks != plan.canonical_checks {
            widen_reasons.push("plan canonical_checks changed".to_string());
        }
        if base.unindexed_reqs != plan.unindexed_reqs {
            widen_reasons.push("unmapped material requirements changed".to_string());
        }

        if base.invariants_registry != plan.invariants_registry
            || base.unindexed_invariants != plan.unindexed_invariants
        {
            for id in all_ids {
                record_task_seed(
                    &mut direct_seeds,
                    id,
                    "GLOBAL_INVARIANT_CHANGED".to_string(),
                    global_stage,
                );
            }
        }
        if base.research_questions != plan.research_questions {
            for id in all_ids {
                record_task_seed(
                    &mut direct_seeds,
                    id,
                    "RESEARCH_QUESTION_CHANGED".to_string(),
                    global_stage,
                );
            }
        }

        let mut contract_keys: BTreeSet<&str> =
            base.shared_contracts.keys().map(String::as_str).collect();
        contract_keys.extend(plan.shared_contracts.keys().map(String::as_str));
        for ck in contract_keys {
            if base.shared_contracts.get(ck) != plan.shared_contracts.get(ck)
                && !seed_contract_hits(
                    &mut direct_seeds,
                    ck,
                    format!("BASELINE_CONTRACT_CHANGED({ck})"),
                )
            {
                widen_reasons.push(format!("unmapped changed contract '{ck}'"));
            }
        }
        if base.unindexed_contracts != plan.unindexed_contracts {
            widen_reasons.push("unmapped shared contracts changed".to_string());
        }

        let base_map: BTreeMap<&str, &PlanTask> =
            base.tasks.iter().map(|t| (t.id.as_str(), t)).collect();
        let base_ctx = PlanContractContext::new(base);
        let cur_ctx = (plan.kind == PlanKind::ResearchShip).then(|| PlanContractContext::new(plan));
        for t in &plan.tasks {
            let Some(bt) = base_map.get(t.id.as_str()) else {
                added_set.insert(t.id.clone());
                continue;
            };
            if base_ctx.compute_task_contract_fp(bt)? != fp_by_id[t.id.as_str()] {
                let stage = if let Some(ref c_ctx) = cur_ctx {
                    let (cur_claims, cur_sids, _) = c_ctx.resolve_task_claim_details(t);
                    let (base_claims, base_sids, _) = base_ctx.resolve_task_claim_details(bt);
                    if c_ctx.resolve_task_source_records(&cur_sids)
                        != base_ctx.resolve_task_source_records(&base_sids)
                        || t.question != bt.question
                        || t.current_knowledge != bt.current_knowledge
                    {
                        "C"
                    } else if cur_claims != base_claims
                        || t.evidence_conditions != bt.evidence_conditions
                    {
                        "D"
                    } else {
                        "G"
                    }
                } else {
                    "execution"
                };
                record_task_seed(
                    &mut direct_seeds,
                    &t.id,
                    "CONTRACT_CHANGED".to_string(),
                    stage,
                );
            }
        }
    }

    for tid in task_id_list(opts.changed_tasks_csv) {
        if task_by_id.contains_key(tid.as_str()) {
            record_task_seed(
                &mut direct_seeds,
                &tid,
                format!("CHANGED_TASK({tid})"),
                default_exec_stage,
            );
        } else {
            widen_reasons.push(format!("unmapped changed task '{tid}'"));
        }
    }
    for req_id in split_csv_list(opts.changed_reqs_csv) {
        if !seed_req_hits(&mut direct_seeds, &req_id, format!("CHANGED_REQ({req_id})")) {
            widen_reasons.push(format!("unmapped changed req '{req_id}'"));
        }
    }
    for cid in split_csv_list(opts.changed_contracts_csv) {
        if !seed_contract_hits(&mut direct_seeds, &cid, format!("CHANGED_CONTRACT({cid})")) {
            widen_reasons.push(format!("unmapped changed contract '{cid}'"));
        }
    }
    for cl_id in split_csv_list(opts.changed_claims_csv) {
        if !seed_claim(
            &mut direct_seeds,
            &mut seed_claims,
            &mut widen_reasons,
            &cl_id,
            format!("CHANGED_CLAIM({cl_id})"),
            "D",
        ) {
            widen_reasons.push(format!("unmapped changed claim '{cl_id}'"));
        }
    }
    for src_id in split_csv_list(opts.changed_sources_csv) {
        if !seed_source(
            &mut direct_seeds,
            &mut seed_claims,
            &src_id,
            &format!("CHANGED_SOURCE({src_id})"),
        ) {
            widen_reasons.push(format!("unmapped changed source '{src_id}'"));
        }
    }

    let chg_paths: Vec<String> = split_csv_list(opts.changed_paths_csv)
        .into_iter()
        .map(|p| normalize_path_value(&p))
        .filter(|p| !p.is_empty())
        .collect();
    for p in &chg_paths {
        if !is_safe_plan_rel_path(p) || is_unc_or_network_path(p, Path::new(p)) {
            return Err(fail(
                format!("PLAN_CHECK_FAIL: invalid --changed-paths entry '{p}'"),
                1,
            ));
        }
    }
    for cp in &chg_paths {
        let mut matched_cp = false;
        for s in &plan.sources {
            if !s.local_path.is_empty()
                && paths_overlap(&s.local_path, cp)
                && seed_source(
                    &mut direct_seeds,
                    &mut seed_claims,
                    &s.source_id,
                    &format!("CHANGED_SOURCE_PATH({})", s.local_path),
                )
            {
                matched_cp = true;
            }
        }
        for t in &plan.tasks {
            if t.scope.iter().any(|p| paths_overlap(p, cp))
                || t.watched_paths.iter().any(|p| paths_overlap(p, cp))
            {
                matched_cp = true;
                record_task_seed(
                    &mut direct_seeds,
                    &t.id,
                    "CHANGED_PATH".to_string(),
                    default_exec_stage,
                );
            }
        }
        if !matched_cp {
            widen_reasons.push(format!("unmapped changed path '{cp}'"));
        }
    }

    let widened_reason = if !widen_reasons.is_empty() {
        let why = format!("CONSERVATIVE_WIDEN({})", widen_reasons.join("; "));
        for id in all_ids {
            record_task_seed(&mut direct_seeds, id, why.clone(), global_stage);
        }
        Some(why)
    } else {
        None
    };

    let mut claims_of_task: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for t in &plan.tasks {
        claims_of_task.insert(t.id.clone(), task_resolved_claim_ids(plan, t));
    }

    let mut hard_dependents: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for t in &plan.tasks {
        for d in &t.depends_on {
            if task_by_id.contains_key(d.target_id.as_str()) {
                hard_dependents
                    .entry(d.target_id.clone())
                    .or_default()
                    .push(t.id.clone());
            } else if let Some(cl) = claim_map.get(d.target_id.as_str()) {
                if !cl.unit.is_empty() && cl.unit != t.id {
                    hard_dependents
                        .entry(cl.unit.clone())
                        .or_default()
                        .push(t.id.clone());
                }
            }
        }
    }

    #[derive(Clone)]
    enum PropNode {
        Task(String),
        Claim(String),
    }

    let mut invalid_map: BTreeMap<String, InvalidationItem> = BTreeMap::new();
    let mut claim_best: BTreeMap<String, u8> = BTreeMap::new();
    let mut q: VecDeque<(PropNode, usize)> = VecDeque::new();

    let enqueue_claim = |c: String,
                         stage: &str,
                         depth: usize,
                         cb: &mut BTreeMap<String, u8>,
                         q: &mut VecDeque<(PropNode, usize)>| {
        let r = inv_stage_rank(stage);
        if cb.get(&c).map_or(true, |&prev| r < prev) {
            cb.insert(c.clone(), r);
            q.push_back((PropNode::Claim(c), depth));
        }
    };

    let relax_task = |imap: &mut BTreeMap<String, InvalidationItem>,
                      cb: &mut BTreeMap<String, u8>,
                      q: &mut VecDeque<(PropNode, usize)>,
                      id: String,
                      kind: &'static str,
                      stage: &'static str,
                      reason: String,
                      depth: usize| {
        let mut changed = false;
        match imap.get_mut(&id) {
            Some(existing) => {
                if inv_stage_rank(stage) < inv_stage_rank(existing.stage) {
                    existing.stage = stage;
                    changed = true;
                }
                if !existing.reason.contains(&reason) {
                    existing.reason.push(';');
                    existing.reason.push_str(&reason);
                }
            }
            None => {
                imap.insert(
                    id.clone(),
                    InvalidationItem {
                        id: id.clone(),
                        kind,
                        stage,
                        reason,
                    },
                );
                changed = true;
            }
        }
        if changed {
            q.push_back((PropNode::Task(id.clone()), depth));
            if let Some(owned) = claims_of_task.get(&id) {
                for cid in owned {
                    enqueue_claim(cid.clone(), stage, depth, cb, q);
                }
            }
        }
    };

    for (c, st) in &seed_claims {
        enqueue_claim(c.clone(), st, 0, &mut claim_best, &mut q);
    }
    for (id, (reason, stage)) in direct_seeds {
        relax_task(
            &mut invalid_map,
            &mut claim_best,
            &mut q,
            id,
            "direct",
            stage,
            reason,
            0,
        );
    }

    let dep_stage: &'static str = if plan.kind == PlanKind::ResearchShip {
        "D"
    } else {
        "execution"
    };

    let mut claim_dependents: BTreeMap<&str, Vec<&PlanClaim>> = BTreeMap::new();
    for dep_c in &plan.claims {
        for upstream in &dep_c.depends_on_claims {
            claim_dependents
                .entry(upstream.as_str())
                .or_default()
                .push(dep_c);
        }
    }
    let mut tasks_depending_on_claim: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for t in &plan.tasks {
        for d in &t.depends_on {
            if claim_map.contains_key(d.target_id.as_str()) {
                let list = tasks_depending_on_claim
                    .entry(d.target_id.as_str())
                    .or_default();
                if !list.contains(&t.id.as_str()) {
                    list.push(t.id.as_str());
                }
            }
        }
    }
    for deps in hard_dependents.values_mut() {
        *deps = sort_ordinal(std::mem::take(deps), false);
    }

    while let Some((node, depth)) = q.pop_front() {
        let next_depth = depth + 1;
        let next_kind = if depth == 0 { "consumer" } else { "transitive" };
        match node {
            PropNode::Claim(c) => {
                if let Some(dep_claims) = claim_dependents.get(c.as_str()) {
                    for dep_c in dep_claims {
                        enqueue_claim(
                            dep_c.claim_id.clone(),
                            dep_stage,
                            next_depth,
                            &mut claim_best,
                            &mut q,
                        );
                        if !dep_c.unit.is_empty() && task_by_id.contains_key(dep_c.unit.as_str()) {
                            relax_task(
                                &mut invalid_map,
                                &mut claim_best,
                                &mut q,
                                dep_c.unit.clone(),
                                next_kind,
                                dep_stage,
                                format!("UPSTREAM_CLAIM_INVALIDATED({c})"),
                                next_depth,
                            );
                        }
                    }
                }
                if let Some(dep_tasks) = tasks_depending_on_claim.get(c.as_str()) {
                    for &tid in dep_tasks {
                        relax_task(
                            &mut invalid_map,
                            &mut claim_best,
                            &mut q,
                            tid.to_string(),
                            next_kind,
                            dep_stage,
                            format!("UPSTREAM_CLAIM_INVALIDATED({c})"),
                            next_depth,
                        );
                    }
                }
            }
            PropNode::Task(u) => {
                if let Some(deps) = hard_dependents.get(&u) {
                    for v in deps {
                        relax_task(
                            &mut invalid_map,
                            &mut claim_best,
                            &mut q,
                            v.clone(),
                            next_kind,
                            dep_stage,
                            format!("UPSTREAM_INVALIDATED({u})"),
                            next_depth,
                        );
                    }
                }
            }
        }
    }

    let items: Vec<InvalidationItem> = invalid_map.into_values().collect();
    let invalid_ids: BTreeSet<String> = items.iter().map(|i| i.id.clone()).collect();
    let added: Vec<String> = sort_ordinal(added_set.iter().cloned(), false);
    let unaffected: Vec<String> = all_ids
        .iter()
        .filter(|id| !invalid_ids.contains(*id) && !added_set.contains(*id))
        .cloned()
        .collect();

    Ok(InvalidationReport {
        items,
        added,
        unaffected,
        widened_reason,
    })
}

fn read_checked_file(repo_root: &Path, raw: &str, label: &str) -> Result<String, B3Error> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(fail(format!("PLAN_CHECK_FAIL: missing {label}"), 1));
    }
    if has_control_chars(trimmed) || is_unc_or_network_path(trimmed, Path::new(trimmed)) {
        return Err(fail(
            format!("PLAN_CHECK_FAIL: unsafe {label} '{trimmed}'"),
            1,
        ));
    }
    let resolved = resolve_safe_repo_write_path(repo_root, trimmed)
        .map(|(f, _)| f)
        .or_else(|| {
            crate::guard::paths::resolve_repo_state_root(repo_root)
                .ok()
                .and_then(|sr| resolve_safe_repo_write_path(&sr, trimmed).map(|(f, _)| f))
        })
        .ok_or_else(|| {
            fail(
                format!("PLAN_CHECK_FAIL: unsafe or uncontained {label} '{trimmed}'"),
                1,
            )
        })?;
    let meta = std::fs::symlink_metadata(&resolved).map_err(|e| {
        fail(
            format!(
                "PLAN_CHECK_FAIL: failed reading {label} '{}': {e}",
                resolved.display()
            ),
            1,
        )
    })?;
    if is_reparse_or_symlink_meta(&meta) || !meta.is_file() {
        return Err(fail(
            format!("PLAN_CHECK_FAIL: unsafe or non-file {label} '{trimmed}'"),
            1,
        ));
    }
    std::fs::read_to_string(&resolved).map_err(|e| {
        fail(
            format!(
                "PLAN_CHECK_FAIL: failed reading {label} '{}': {e}",
                resolved.display()
            ),
            1,
        )
    })
}

/// Validates a Ship or Research Ship plan and computes DAG readiness, critical path,
/// effective contract fingerprints, and selective invalidation closure.
pub fn run(opts: &PlanCheckOptions<'_>) -> Result<(String, i32), B3Error> {
    if opts.plan_path.trim().is_empty() {
        return Err(fail("PLAN_CHECK_FAIL: missing --plan-path", 1));
    }
    let repo_root = normalize_repo_root(opts.repo_root)?;
    let plan_text = read_checked_file(&repo_root, opts.plan_path, "--plan-path")?;
    let ev_text = if !opts.evidence_index_path.trim().is_empty() {
        Some(read_checked_file(
            &repo_root,
            opts.evidence_index_path,
            "--evidence-index",
        )?)
    } else {
        None
    };

    let plan = parse_plan_markdown(&plan_text, ev_text.as_deref());
    validate_plan(&plan, opts.mode)?;

    let baseline = if !opts.baseline_plan_path.trim().is_empty() {
        let bp_text = read_checked_file(&repo_root, opts.baseline_plan_path, "--baseline-plan")?;
        let be_text = if !opts.baseline_evidence_index_path.trim().is_empty() {
            Some(read_checked_file(
                &repo_root,
                opts.baseline_evidence_index_path,
                "--baseline-evidence-index",
            )?)
        } else {
            None
        };
        let bp = parse_plan_markdown(&bp_text, be_text.as_deref());
        validate_plan(&bp, opts.mode)?;
        Some(bp)
    } else {
        None
    };

    let graph = compute_graph(
        &plan,
        opts.verified_outputs_csv,
        opts.active_tasks_csv,
        opts.completed_tasks_csv,
    )?;
    let inv = compute_invalidation(&plan, &graph, baseline.as_ref(), opts)?;

    let invalid_stage_by_id: BTreeMap<&str, &str> =
        inv.items.iter().map(|i| (i.id.as_str(), i.stage)).collect();
    let actionable_eligible: Vec<&String> = graph
        .eligible_ids
        .iter()
        .filter(|id| !invalid_stage_by_id.contains_key(id.as_str()))
        .collect();

    let mut out = Vec::new();
    let eligible_disp = if actionable_eligible.is_empty() {
        "none".to_string()
    } else {
        actionable_eligible
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join(",")
    };
    let cp_disp = if graph.critical_path.is_empty() {
        "none".to_string()
    } else {
        graph.critical_path.join("->")
    };
    let clean_ver = strip_unsafe_control_chars(&plan.version).replace(['\r', '\n'], " ");
    let ver_disp = if clean_ver.trim().is_empty() {
        "none".to_string()
    } else {
        clean_ver.trim().to_string()
    };

    out.push(format!(
        "PLAN_OK: kind={} version={} tasks={} eligible={} invalidated={}",
        plan.kind.as_str(),
        ver_disp,
        graph.tasks.len(),
        actionable_eligible.len(),
        inv.items.len()
    ));
    out.push(format!("eligible={eligible_disp}"));
    out.push(format!(
        "critical_path={cp_disp} metric={}",
        graph.critical_path_metric
    ));
    if !inv.added.is_empty() {
        out.push(format!("added={}", inv.added.join(",")));
    }
    if let Some(ref w) = inv.widened_reason {
        out.push(format!("widened_reason={w}"));
    }

    for g in &graph.tasks {
        let p_dir = if g.prereqs_direct.is_empty() {
            "none".to_string()
        } else {
            g.prereqs_direct.join(",")
        };
        let (status, reason_owned);
        let reason = if g.status == "eligible" {
            if let Some(&st) = invalid_stage_by_id.get(g.id.as_str()) {
                status = "invalidated";
                reason_owned = format!("INVALIDATED(stage={st})");
                reason_owned.as_str()
            } else {
                status = g.status;
                g.reason.as_str()
            }
        } else {
            status = g.status;
            g.reason.as_str()
        };
        out.push(format!(
            "task|{}|fp={}|prereqs={}|unlocks={}|cp={}|status={}|reason={}",
            g.id, g.fingerprint, p_dir, g.unlock_count, g.on_critical_path, status, reason
        ));
    }

    for item in &inv.items {
        out.push(format!(
            "invalidated|{}|kind={}|stage={}|reason={}",
            item.id, item.kind, item.stage, item.reason
        ));
    }
    let unaf_disp = if inv.unaffected.is_empty() {
        "none".to_string()
    } else {
        inv.unaffected.join(",")
    };
    out.push(format!("unaffected={unaf_disp}"));

    Ok((out.join("\n"), 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIP_DIAMOND: &str = r#"# Ship Diamond
- version: 1

## Original requirements
- REQ1: Core parser
- REQ2: Feature A
- REQ3: Feature B
- REQ4: Integration

## Invariants
- INV1: No global state mutation

## Shared contracts
- ApiV1: returns Result<i32>

## Tasks
### T001
- depends_on: []
- scope: src/core.rs
- reqs: REQ1, INV1
- interfaces: ApiV1
- acceptance_criteria:
  - AC1: core compiles
- verification: cargo test core

### T002
- depends_on: [T001@integrated]
- scope: src/a.rs
- reqs: REQ2
- interfaces: ApiV1
- acceptance_criteria:
  - AC1: feature a passes
- verification: cargo test a

### T003
- depends_on: [T001@output_ready]
- scope: src/b.rs
- reqs: REQ3
- acceptance_criteria:
  - AC1: feature b passes
- verification: cargo test b

### T004
- depends_on: [T002@integrated, T003@integrated]
- scope: src/int.rs
- reqs: REQ4
- acceptance_criteria:
  - AC1: integration passes
- verification: cargo test int
"#;

    #[test]
    fn diamond_graph_unlocks_critical_path_and_stage_readiness() {
        let plan = parse_plan_markdown(SHIP_DIAMOND, None);
        validate_plan(&plan, "").unwrap();

        let g0 = compute_graph(&plan, "", "", "").unwrap();
        assert_eq!(g0.eligible_ids, vec!["T001"]);
        assert_eq!(g0.critical_path.len(), 3);
        let t1 = g0.tasks.iter().find(|t| t.id == "T001").unwrap();
        assert_eq!(t1.unlock_count, 3);
        assert_eq!(t1.dependents_transitive, vec!["T002", "T003", "T004"]);

        // Completed T001 WITHOUT verified_outputs must stay blocked as PREREQ_OUTPUT_UNAVAILABLE
        let g_unver = compute_graph(&plan, "", "", "T001").unwrap();
        assert!(g_unver.eligible_ids.is_empty());
        let t2_u = g_unver.tasks.iter().find(|t| t.id == "T002").unwrap();
        assert!(
            t2_u.reason.contains("PREREQ_OUTPUT_UNAVAILABLE(T001)"),
            "{}",
            t2_u.reason
        );

        // T001=output_ready unlocks T003 (@output_ready), keeps T002 (@integrated) in PREREQ_STAGE_UNMET
        let g_or = compute_graph(&plan, "T001=output_ready", "T001", "").unwrap();
        assert_eq!(g_or.eligible_ids, vec!["T003"]);
        let t2_or = g_or.tasks.iter().find(|t| t.id == "T002").unwrap();
        assert!(t2_or
            .reason
            .contains("PREREQ_STAGE_UNMET(T001:have=output_ready,need=integrated)"));

        // T001=verified_unavailable keeps both blocked
        let g_vu = compute_graph(&plan, "T001=verified_unavailable", "", "T001").unwrap();
        assert!(g_vu.eligible_ids.is_empty());

        // T001=integrated unlocks both T002 and T003
        let g_int = compute_graph(&plan, "T001=integrated", "", "T001").unwrap();
        assert_eq!(g_int.eligible_ids, vec!["T002", "T003"]);
    }

    #[test]
    fn validation_rejects_cycles_duplicates_dangling_and_bad_stages() {
        let cyc = r#"# Bad Cycle
- version: 1
## Tasks
### T001
- depends_on: [T002]
- scope: src/a.rs
- acceptance_criteria:
  - AC1: a
- verification: cargo test
### T002
- depends_on: [T001]
- scope: src/b.rs
- acceptance_criteria:
  - AC1: b
- verification: cargo test
"#;
        let p_cyc = parse_plan_markdown(cyc, None);
        let err = validate_plan(&p_cyc, "").unwrap_err().message;
        assert!(err.contains("DEPENDENCY_CYCLE"), "{err}");

        let dup = cyc.replace("### T002", "### T001");
        let err_dup = validate_plan(&parse_plan_markdown(&dup, None), "")
            .unwrap_err()
            .message;
        assert!(err_dup.contains("DUPLICATE_ID"), "{err_dup}");

        let bad_stage = r#"# Research Plan: Bad Stage
- version: 1
## Units
### U001
- depends_on: []
- claims: C001
- owned_files: docs/a.md
- implication: research-only
- acceptance_criteria:
  - AC1: verified
- verification: manual check
### U002
- depends_on: [U001@G]
- claims: C002
- owned_files: docs/b.md
- implication: research-only
- acceptance_criteria:
  - AC1: synthesized
- verification: manual check
"#;
        let err_st = validate_plan(&parse_plan_markdown(bad_stage, None), "research-only")
            .unwrap_err()
            .message;
        assert!(err_st.contains("CONTRADICTORY_DEPENDENCY"), "{err_st}");
    }

    #[test]
    fn selective_invalidation_ignores_order_after_and_plan_version() {
        let v1 = SHIP_DIAMOND;
        let v2_bump = SHIP_DIAMOND.replace("- version: 1", "- version: 2");
        let p1 = parse_plan_markdown(v1, None);
        let p2 = parse_plan_markdown(&v2_bump, None);
        let g2 = compute_graph(&p2, "", "", "").unwrap();
        let opts = PlanCheckOptions::default();
        let inv_bump = compute_invalidation(&p2, &g2, Some(&p1), &opts).unwrap();
        assert!(
            inv_bump.items.is_empty(),
            "version bump alone must not invalidate tasks"
        );
        assert_eq!(inv_bump.unaffected, vec!["T001", "T002", "T003", "T004"]);

        // Transitive invalidation from T002 affects T002 and T004, leaving T001 & T003 untouched
        let opts_t2 = PlanCheckOptions {
            changed_tasks_csv: "T002",
            ..Default::default()
        };
        let inv_t2 = compute_invalidation(&p2, &g2, None, &opts_t2).unwrap();
        let inv_ids: Vec<&str> = inv_t2.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(inv_ids, vec!["T002", "T004"]);
        assert_eq!(inv_t2.unaffected, vec!["T001", "T003"]);
    }
}
#[cfg(test)]
mod task_identity_list_tests {
    use super::{
        compute_graph, compute_invalidation, parse_plan_markdown, parse_verified_outputs_csv,
        task_id_list, validate_plan, PlanCheckOptions, PlanContractContext, PreparedPlanGraph,
    };
    use std::collections::BTreeSet;

    #[test]
    fn explicit_none_task_is_preserved_in_task_lists() {
        assert!(task_id_list("none").is_empty());
        assert!(task_id_list("[]").is_empty());
        assert!(task_id_list("()").is_empty());
        assert_eq!(task_id_list("[none]"), vec!["none"]);
        assert_eq!(task_id_list("NONE"), vec!["NONE"]);
        assert_eq!(task_id_list("None"), vec!["None"]);
        assert_eq!(task_id_list("[NONE]"), vec!["NONE"]);
        assert_eq!(task_id_list("[None]"), vec!["None"]);
        assert_eq!(task_id_list("T001,none"), vec!["T001", "none"]);
        assert_eq!(
            task_id_list("T001,NONE,None,none"),
            vec!["T001", "NONE", "None", "none"]
        );
        assert_eq!(task_id_list("(T001,T002)"), vec!["T001", "T002"]);
        assert_eq!(task_id_list("[[T001]]"), vec!["[T001]"]);
        assert_eq!(task_id_list("[T001"), vec!["[T001"]);
    }

    #[test]
    fn case_sensitive_none_ids_work_in_graph_and_invalidation() {
        let plan_md = r#"# Plan
- plan_id: test-none-case
- version: 1

## Tasks
### NONE
- depends_on: none
- scope: src/upper.rs
- acceptance_criteria:
  - AC1: upper
- verification: echo ok

### None
- depends_on: []
- scope: src/title.rs
- acceptance_criteria:
  - AC1: title
- verification: echo ok

### none
- depends_on: ()
- scope: src/lower.rs
- acceptance_criteria:
  - AC1: lower
- verification: echo ok

### T002
- depends_on: NONE
- scope: src/t2.rs
- acceptance_criteria:
  - AC1: t2
- verification: echo ok

### T003
- depends_on: None
- scope: src/t3.rs
- acceptance_criteria:
  - AC1: t3
- verification: echo ok

### T004
- depends_on: [none]
- scope: src/t4.rs
- acceptance_criteria:
  - AC1: t4
- verification: echo ok
"#;
        let plan = parse_plan_markdown(plan_md, None);
        let t_upper = plan.tasks.iter().find(|t| t.id == "NONE").unwrap();
        assert!(t_upper.depends_on.is_empty());
        let t_title = plan.tasks.iter().find(|t| t.id == "None").unwrap();
        assert!(t_title.depends_on.is_empty());
        let t_lower = plan.tasks.iter().find(|t| t.id == "none").unwrap();
        assert!(t_lower.depends_on.is_empty());
        let t2 = plan.tasks.iter().find(|t| t.id == "T002").unwrap();
        assert_eq!(t2.depends_on.len(), 1);
        assert_eq!(t2.depends_on[0].target_id, "NONE");
        let t3 = plan.tasks.iter().find(|t| t.id == "T003").unwrap();
        assert_eq!(t3.depends_on.len(), 1);
        assert_eq!(t3.depends_on[0].target_id, "None");
        let t4 = plan.tasks.iter().find(|t| t.id == "T004").unwrap();
        assert_eq!(t4.depends_on.len(), 1);
        assert_eq!(t4.depends_on[0].target_id, "none");

        // Active & completed lists distinguish NONE, None, [none], and bare none.
        let g_active = compute_graph(&plan, "", "NONE,None,none", "none").unwrap();
        for (id, expected) in [("NONE", "active"), ("None", "active"), ("none", "active")] {
            let info = g_active.tasks.iter().find(|t| t.id == id).unwrap();
            assert_eq!(info.status, expected, "task {id}");
        }
        let g_single_active = compute_graph(&plan, "", "[none]", "none").unwrap();
        assert_eq!(
            g_single_active
                .tasks
                .iter()
                .find(|t| t.id == "none")
                .unwrap()
                .status,
            "active"
        );
        let g_single_done = compute_graph(&plan, "", "none", "[none]").unwrap();
        assert_eq!(
            g_single_done
                .tasks
                .iter()
                .find(|t| t.id == "none")
                .unwrap()
                .status,
            "completed"
        );
        let g_done = compute_graph(&plan, "", "none", "NONE,None,none").unwrap();
        for id in ["NONE", "None", "none"] {
            let info = g_done.tasks.iter().find(|t| t.id == id).unwrap();
            assert_eq!(info.status, "completed", "task {id}");
        }

        // Changed tasks trigger transitive invalidation for each case variant.
        for (changed_csv, expected_direct, expected_dep) in [
            ("NONE", "NONE", "T002"),
            ("None", "None", "T003"),
            ("[none]", "none", "T004"),
        ] {
            let opts = PlanCheckOptions {
                changed_tasks_csv: changed_csv,
                ..Default::default()
            };
            let inv = compute_invalidation(&plan, &g_done, None, &opts).unwrap();
            let ids: Vec<&str> = inv.items.iter().map(|i| i.id.as_str()).collect();
            assert!(
                ids.contains(&expected_direct) && ids.contains(&expected_dep),
                "changed={changed_csv} got={ids:?}"
            );
            assert!(
                !inv.unaffected.iter().any(|u| u == expected_dep),
                "changed={changed_csv} unaffected={:?}",
                inv.unaffected
            );
        }

        // Bare lowercase none remains empty sentinel.
        let opts_empty = PlanCheckOptions {
            changed_tasks_csv: "none",
            ..Default::default()
        };
        let inv_empty = compute_invalidation(&plan, &g_done, None, &opts_empty).unwrap();
        assert!(inv_empty.items.is_empty(), "{:?}", inv_empty.items);
    }

    #[test]
    fn v293_pre_prepared_plan_graph_ground_truth_ship_and_research_revocation() {
        // Part 1: Ship diamond (T001 -> T002, T001+T002 -> T003) + order_after (T003 after T004)
        // verified against explicit independent ground-truth outputs (not self-referential).
        let ship_md = concat!(
            "# Diamond + OrderAfter\n- plan_id: dia-ord\n- version: 1\n\n## Tasks\n",
            "### T001\n- depends_on: []\n- scope: src/a.rs\n- acceptance_criteria:\n  - AC1: a\n- verification: echo ok\n\n",
            "### T002\n- depends_on: [T001@integrated]\n- scope: src/b.rs\n- acceptance_criteria:\n  - AC1: b\n- verification: echo ok\n\n",
            "### T003\n- depends_on: [T002@integrated, T001@integrated]\n- order_after: [T004]\n- scope: src/c.rs\n- acceptance_criteria:\n  - AC1: c\n- verification: echo ok\n\n",
            "### T004\n- depends_on: []\n- scope: src/d.rs\n- acceptance_criteria:\n  - AC1: d\n- verification: echo ok\n",
        );
        let ship_plan = parse_plan_markdown(ship_md, None);
        validate_plan(&ship_plan, "").unwrap();
        let ship_ctx = PlanContractContext::new(&ship_plan);
        let ship_prep = PreparedPlanGraph::build(&ship_plan, &ship_ctx).unwrap();
        let ship_fps = ship_ctx.compute_all_task_contract_fps().unwrap();

        type ShipCase<'a> = (
            &'a str,
            &'a str,
            &'a str,
            Vec<&'a str>,
            Vec<(&'a str, &'a str, &'a str)>,
        );
        let ship_cases: Vec<ShipCase<'_>> = vec![
            (
                "",
                "",
                "",
                vec!["T001", "T004"],
                vec![
                    ("T001", "eligible", "READY"),
                    ("T002", "blocked", "WAITING_PREREQ(T001)"),
                    ("T003", "blocked", "WAITING_PREREQ(T002)"),
                    ("T004", "eligible", "READY"),
                ],
            ),
            (
                "T001=integrated",
                "",
                "T001",
                vec!["T002", "T004"],
                vec![
                    ("T001", "completed", "COMPLETED"),
                    ("T002", "eligible", "READY"),
                    ("T003", "blocked", "WAITING_PREREQ(T002)"),
                    ("T004", "eligible", "READY"),
                ],
            ),
            (
                "T001=integrated,T002=integrated",
                "",
                "T001,T002",
                vec!["T004"],
                vec![
                    ("T001", "completed", "COMPLETED"),
                    ("T002", "completed", "COMPLETED"),
                    ("T003", "blocked", "WAITING_ORDER(T004)"),
                    ("T004", "eligible", "READY"),
                ],
            ),
            (
                "T001=integrated,T002=integrated,T004=integrated",
                "",
                "T001,T002,T004",
                vec!["T003"],
                vec![
                    ("T001", "completed", "COMPLETED"),
                    ("T002", "completed", "COMPLETED"),
                    ("T003", "eligible", "READY"),
                    ("T004", "completed", "COMPLETED"),
                ],
            ),
            (
                "T001=integrated,T002=integrated,T004=integrated",
                "T003",
                "T001,T002,T004",
                vec![],
                vec![
                    ("T001", "completed", "COMPLETED"),
                    ("T002", "completed", "COMPLETED"),
                    ("T003", "active", "ACTIVE_WORKER"),
                    ("T004", "completed", "COMPLETED"),
                ],
            ),
        ];
        for (v_csv, act_csv, comp_csv, exp_elig, exp_rows) in ship_cases {
            let v_map = parse_verified_outputs_csv(v_csv, ship_plan.kind).unwrap();
            let act_owned = task_id_list(act_csv);
            let comp_owned = task_id_list(comp_csv);
            let act_set: BTreeSet<&str> = act_owned.iter().map(String::as_str).collect();
            let comp_set: BTreeSet<&str> = comp_owned.iter().map(String::as_str).collect();
            let g = ship_prep.evaluate_into_graph(&ship_fps, &v_map, &act_set, &comp_set);
            assert_eq!(g.critical_path, vec!["T001", "T002", "T003"]);
            assert_eq!(g.eligible_ids, exp_elig, "v={v_csv} act={act_csv}");
            let got_rows: Vec<(&str, &str, &str)> = g
                .tasks
                .iter()
                .map(|t| (t.id.as_str(), t.status, t.reason.as_str()))
                .collect();
            assert_eq!(got_rows, exp_rows, "v={v_csv} act={act_csv}");
            let unlock_and_cp: Vec<(&str, usize, bool)> = g
                .tasks
                .iter()
                .map(|t| (t.id.as_str(), t.unlock_count, t.on_critical_path))
                .collect();
            assert_eq!(
                unlock_and_cp,
                vec![
                    ("T001", 2, true),
                    ("T002", 1, true),
                    ("T003", 0, true),
                    ("T004", 1, false),
                ]
            );
            // Also verify public `compute_graph` wrapper returns the exact same ground truth.
            let g_pub = compute_graph(&ship_plan, v_csv, act_csv, comp_csv).unwrap();
            assert_eq!(g_pub.eligible_ids, exp_elig);
            assert_eq!(g_pub.critical_path, vec!["T001", "T002", "T003"]);
        }

        // Part 2: ResearchShip stage-qualified deps (U001@C, U002@E), claim-level proofs (C001@D),
        // unavailable claim output (C002), order_after (U002 after U004), and wave-by-wave
        // transitive revocation preserving independent U004 and never revoking on WAITING_ORDER.
        let research_md = concat!(
            "# Research Plan: Graph Ground Truth\n- plan_id: res-gt\n- version: 1\n\n",
            "## Units\n",
            "### U001\n- depends_on: []\n- scope: research/u1.md\n- claims: [C001]\n- sources: [S001]\n- acceptance_criteria:\n  - AC1: u1\n- verification: echo ok\n\n",
            "### U002\n- depends_on: [U001@C]\n- order_after: [U004]\n- scope: research/u2.md\n- sources: [S001]\n- acceptance_criteria:\n  - AC1: u2\n- verification: echo ok\n\n",
            "### U003\n- depends_on: [C001@D, U002@E]\n- scope: research/u3.md\n- sources: [S001]\n- acceptance_criteria:\n  - AC1: u3\n- verification: echo ok\n\n",
            "### U004\n- depends_on: []\n- scope: research/u4.md\n- claims: [C002]\n- sources: [S001]\n- acceptance_criteria:\n  - AC1: u4\n- verification: echo ok\n\n",
            "### U005\n- depends_on: [C002@D]\n- scope: research/u5.md\n- sources: [S001]\n- acceptance_criteria:\n  - AC1: u5\n- verification: echo ok\n",
        );
        let ev_md = concat!(
            "# Evidence Index\n\n## Sources\n",
            "| source_id | ref_and_edition | local_path | manifest_ref | freshness_conditions |\n",
            "|---|---|---|---|---|\n",
            "| S001 | Spec v1 | docs/spec.md | evidence/s001.manifest | unchanged |\n\n",
            "## Claims\n",
            "| claim_id | unit | class | source_id_and_location | depends_on_claims | conditions | dispute_status | uncertainty |\n",
            "|---|---|---|---|---|---|---|---|\n",
            "| C001 | U001 | normative | S001 sec1 | [] | [] | none | low |\n",
            "| C002 | U004 | normative | S001 sec2 | [] | [] | WITHHELD | high |\n",
        );
        let res_plan = parse_plan_markdown(research_md, Some(ev_md));
        validate_plan(&res_plan, "research-only").unwrap();
        let res_ctx = PlanContractContext::new(&res_plan);
        let res_prep = PreparedPlanGraph::build(&res_plan, &res_ctx).unwrap();
        let res_fps = res_ctx.compute_all_task_contract_fps().unwrap();

        let empty: BTreeSet<&str> = BTreeSet::new();
        // Stage C satisfied on U001 -> U002 moves past prereq to WAITING_ORDER(U004);
        // U003 stays PREREQ_CLAIM_UNVERIFIED(C001) (unit output never substitutes for claim proof).
        let v_u1_c = parse_verified_outputs_csv("U001=C:integrated", res_plan.kind).unwrap();
        let g_c = res_prep.evaluate_into_graph(&res_fps, &v_u1_c, &empty, &empty);
        assert_eq!(g_c.critical_path, vec!["U001", "U002", "U003"]);
        assert_eq!(g_c.eligible_ids, vec!["U001", "U004"]);
        assert_eq!(
            g_c.tasks
                .iter()
                .map(|t| (t.id.as_str(), t.status, t.reason.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("U001", "eligible", "READY"),
                ("U002", "blocked", "WAITING_ORDER(U004)"),
                ("U003", "blocked", "PREREQ_CLAIM_UNVERIFIED(C001)"),
                ("U004", "eligible", "READY"),
                ("U005", "blocked", "WAITING_PREREQ(C002)"),
            ]
        );

        // Stage bitmask precision: U001=D:integrated without C keeps U002 in PREREQ_STAGE_UNMET.
        let v_d_only =
            parse_verified_outputs_csv("U001=D:integrated,U004=E:integrated", res_plan.kind)
                .unwrap();
        assert_eq!(
            res_prep.evaluate_task_status("U002", &v_d_only, &empty, &empty),
            (
                "blocked",
                "PREREQ_STAGE_UNMET(U001:have=D:integrated,need=C)".to_string()
            )
        );

        // Once U001 has C+D:integrated and U004 completes stage E, U002 unblocks from WAITING_ORDER;
        // C001@D satisfies claim dep so U003 waits specifically on U002; C002=verified_unavailable keeps U005 blocked.
        let stage2_csv =
            "U001=C+D:integrated,C001=D:integrated,U004=E:integrated,C002=verified_unavailable";
        let v_stage2 = parse_verified_outputs_csv(stage2_csv, res_plan.kind).unwrap();
        let comp2: BTreeSet<&str> = ["U001", "U004"].into_iter().collect();
        let g_s2 = res_prep.evaluate_into_graph(&res_fps, &v_stage2, &empty, &comp2);
        assert_eq!(g_s2.eligible_ids, vec!["U002"]);
        assert_eq!(
            g_s2.tasks
                .iter()
                .map(|t| (t.id.as_str(), t.status, t.reason.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("U001", "completed", "COMPLETED"),
                ("U002", "eligible", "READY"),
                ("U003", "blocked", "WAITING_PREREQ(U002)"),
                ("U004", "completed", "COMPLETED"),
                ("U005", "blocked", "PREREQ_OUTPUT_UNAVAILABLE(C002)"),
            ]
        );
        let g_s2_pub = compute_graph(&res_plan, stage2_csv, "", "U001,U004").unwrap();
        assert_eq!(g_s2_pub.eligible_ids, vec!["U002"]);

        // Once U002 reaches E:integrated, U003 becomes eligible.
        let v_stage3 = parse_verified_outputs_csv(
            "U001=C+D:integrated,C001=D:integrated,U002=E:integrated,U004=E:integrated",
            res_plan.kind,
        )
        .unwrap();
        let comp3: BTreeSet<&str> = ["U001", "U002", "U004"].into_iter().collect();
        let g_s3 = res_prep.evaluate_into_graph(&res_fps, &v_stage3, &empty, &comp3);
        assert_eq!(g_s3.eligible_ids, vec!["U003"]);

        // Dropping U004 alone produces WAITING_ORDER(U004) on U002, which MUST NOT trigger revocation.
        let mut v_rev = parse_verified_outputs_csv(
            "U001=C+D:integrated,C001=D:integrated,U002=E:integrated,U003=E:integrated",
            res_plan.kind,
        )
        .unwrap();
        let (u2_st, u2_rsn) = res_prep.evaluate_task_status("U002", &v_rev, &empty, &empty);
        assert_eq!(u2_st, "blocked");
        assert_eq!(u2_rsn, "WAITING_ORDER(U004)");

        // Wave-by-wave transitive revocation when U001 proof is dropped while C001, U002, U003, U004
        // remain: Wave 1 revokes U002 (WAITING_PREREQ(U001)), Wave 2 revokes U003 (WAITING_PREREQ(U002)),
        // and independent U004 survives untouched.
        v_rev = parse_verified_outputs_csv(
            "C001=D:integrated,U002=E:integrated,U003=E:integrated,U004=E:integrated",
            res_plan.kind,
        )
        .unwrap();
        let mut revoked: Vec<Vec<(String, String)>> = Vec::new();
        loop {
            let mut wave = Vec::new();
            for tid in res_prep.ids() {
                if !v_rev.contains_key(tid.as_str()) {
                    continue;
                }
                let (st, rsn) = res_prep.evaluate_task_status(tid, &v_rev, &empty, &empty);
                if st == "blocked" && !rsn.starts_with("WAITING_ORDER(") {
                    wave.push((tid.clone(), rsn));
                }
            }
            if wave.is_empty() {
                break;
            }
            for (tid, _) in &wave {
                v_rev.remove(tid.as_str());
            }
            revoked.push(wave);
        }
        assert_eq!(
            revoked,
            vec![
                vec![("U002".to_string(), "WAITING_PREREQ(U001)".to_string())],
                vec![("U003".to_string(), "WAITING_PREREQ(U002)".to_string())],
            ]
        );
        assert!(
            v_rev.contains_key("U004"),
            "independent U004 must survive transitive revocation of U001 -> U002 -> U003"
        );
    }
}
