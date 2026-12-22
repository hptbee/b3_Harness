use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use crate::fs::{
    expand_windows_long_existing_prefix, has_control_chars, is_hex64_lower, is_unc_or_network_path,
    normalize_path_value, paths_equal_fs, sha256_bytes_hex, sort_ordinal,
    strip_unsafe_control_chars, strip_windows_verbatim_prefix, test_safe_repo_path_segments,
};
use crate::json::{parse_json_strict, JsonValue};

/// Maximum bytes read from an in-band structured test results stream or temp file (16 MiB).
pub(crate) const MAX_TEST_RESULTS_BYTES: usize = 16 * 1024 * 1024;
/// Maximum allowed suite nesting depth in structured test events (prevents OOM DoS).
const MAX_TEST_NESTING: usize = 64;
/// Maximum UTF-8 byte length for any single text field in a required-case selector or record.
const MAX_CASE_TEXT_BYTES: usize = 512;
/// Maximum structured test records retained from a single stream (bounds memory growth).
const MAX_TEST_RECORDS: usize = 20_000;
/// Maximum distinct per-file suite stacks tracked simultaneously (bounds memory growth).
const MAX_SUITE_STACKS: usize = 4_096;

/// Supported structured test result formats. Plain stdout guessing is intentionally unsupported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestResultsFormat {
    NodeTestEvents,
    B3TestResultsV1,
}

impl TestResultsFormat {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "node-test-events" => Some(Self::NodeTestEvents),
            "b3-test-results-v1" => Some(Self::B3TestResultsV1),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::NodeTestEvents => "node-test-events",
            Self::B3TestResultsV1 => "b3-test-results-v1",
        }
    }
}

/// Unambiguous identity of an explicitly required test case.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RequiredTestCase {
    pub file: String,
    pub suite: Vec<String>,
    pub case: String,
    pub params: Option<String>,
    pub shard: Option<String>,
    pub attempt: Option<u32>,
}

fn validate_repo_rel_file(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || has_control_chars(trimmed)
        || is_unc_or_network_path(trimmed, Path::new(trimmed))
    {
        return Err("invalid file path".to_string());
    }
    if trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || trimmed.starts_with('~')
        || (trimmed.len() >= 2
            && trimmed.as_bytes()[0].is_ascii_alphabetic()
            && trimmed.as_bytes()[1] == b':')
    {
        return Err(format!("file must be repo-relative, got '{trimmed}'"));
    }
    let norm = normalize_path_value(trimmed);
    if norm.is_empty() || norm == "." || !test_safe_repo_path_segments(&norm, true) {
        return Err(format!("unsafe repo-relative file '{trimmed}'"));
    }
    Ok(norm)
}

fn validate_non_empty_text(raw: &str, field: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_CASE_TEXT_BYTES || has_control_chars(trimmed) {
        return Err(format!("invalid {field}"));
    }
    Ok(trimmed.to_string())
}

impl RequiredTestCase {
    /// Parses either compact KV syntax (`file=...|suite=A::B|case=...[|params=...][|shard=...][|attempt=1]`)
    /// or a strict JSON object (`{"file":"...","suite":[...],"case":"..."}`).
    pub fn parse(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || has_control_chars(trimmed) {
            return Err("empty or control-char required case spec".to_string());
        }
        if trimmed.starts_with('{') {
            let val = parse_json_strict(trimmed).map_err(|e| format!("invalid JSON spec: {e}"))?;
            return Self::from_json_value(&val);
        }

        let mut file: Option<String> = None;
        let mut suite: Option<Vec<String>> = None;
        let mut case: Option<String> = None;
        let mut params: Option<String> = None;
        let mut shard: Option<String> = None;
        let mut attempt: Option<u32> = None;

        for part in trimmed.split('|') {
            let p = part.trim();
            if p.is_empty() {
                return Err("empty segment in required case spec".to_string());
            }
            let Some((k, v)) = p.split_once('=') else {
                return Err(format!("expected key=value segment, got '{p}'"));
            };
            let key = k.trim();
            let val = v.trim();
            match key {
                "file" => {
                    if file.is_some() {
                        return Err("duplicate 'file' key".to_string());
                    }
                    file = Some(validate_repo_rel_file(val)?);
                }
                "suite" => {
                    if suite.is_some() {
                        return Err("duplicate 'suite' key".to_string());
                    }
                    let mut segs = Vec::new();
                    if !val.is_empty() {
                        for s in val.split("::") {
                            segs.push(validate_non_empty_text(s, "suite")?);
                            if segs.len() > MAX_TEST_NESTING {
                                return Err("suite exceeds maximum nesting depth".to_string());
                            }
                        }
                    }
                    suite = Some(segs);
                }
                "case" => {
                    if case.is_some() {
                        return Err("duplicate 'case' key".to_string());
                    }
                    case = Some(validate_non_empty_text(val, "case")?);
                }
                "params" => {
                    if params.is_some() {
                        return Err("duplicate 'params' key".to_string());
                    }
                    params = Some(validate_non_empty_text(val, "params")?);
                }
                "shard" => {
                    if shard.is_some() {
                        return Err("duplicate 'shard' key".to_string());
                    }
                    shard = Some(validate_non_empty_text(val, "shard")?);
                }
                "attempt" => {
                    if attempt.is_some() {
                        return Err("duplicate 'attempt' key".to_string());
                    }
                    let n = val
                        .parse::<u32>()
                        .map_err(|_| format!("invalid attempt '{val}'"))?;
                    if n == 0 {
                        return Err("attempt must be >= 1".to_string());
                    }
                    attempt = Some(n);
                }
                other => return Err(format!("unknown required case key '{other}'")),
            }
        }

        let file = file.ok_or_else(|| "missing required 'file' field".to_string())?;
        let case = case.ok_or_else(|| "missing required 'case' field".to_string())?;
        Ok(Self {
            file,
            suite: suite.unwrap_or_default(),
            case,
            params,
            shard,
            attempt,
        })
    }

    pub fn from_json_value(val: &JsonValue) -> Result<Self, String> {
        let JsonValue::Object(entries) = val else {
            return Err("required case JSON must be an object".to_string());
        };
        let mut seen = HashSet::new();
        for (k, _) in entries {
            if !matches!(
                k.as_str(),
                "file" | "suite" | "case" | "params" | "shard" | "attempt"
            ) {
                return Err(format!("unknown required case JSON key '{k}'"));
            }
            if !seen.insert(k.as_str()) {
                return Err(format!("duplicate required case JSON key '{k}'"));
            }
        }
        let file_raw = val
            .get("file")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| "missing string 'file'".to_string())?;
        let case_raw = val
            .get("case")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| "missing string 'case'".to_string())?;
        let file = validate_repo_rel_file(file_raw)?;
        let case = validate_non_empty_text(case_raw, "case")?;

        let suite = match val.get("suite") {
            None | Some(JsonValue::Null) => Vec::new(),
            Some(JsonValue::String(s)) => {
                if s.trim().is_empty() {
                    Vec::new()
                } else {
                    vec![validate_non_empty_text(s, "suite")?]
                }
            }
            Some(JsonValue::Array(arr)) => {
                if arr.len() > MAX_TEST_NESTING {
                    return Err("suite exceeds maximum nesting depth".to_string());
                }
                let mut out = Vec::with_capacity(arr.len());
                for item in arr {
                    let s = item
                        .as_str()
                        .ok_or_else(|| "suite array elements must be strings".to_string())?;
                    out.push(validate_non_empty_text(s, "suite")?);
                }
                out
            }
            Some(_) => return Err("suite must be string or array of strings".to_string()),
        };

        let params = match val.get("params") {
            None | Some(JsonValue::Null) => None,
            Some(JsonValue::String(s)) => Some(validate_non_empty_text(s, "params")?),
            Some(_) => return Err("params must be string".to_string()),
        };
        let shard = match val.get("shard") {
            None | Some(JsonValue::Null) => None,
            Some(JsonValue::String(s)) => Some(validate_non_empty_text(s, "shard")?),
            Some(_) => return Err("shard must be string".to_string()),
        };
        let attempt = match val.get("attempt") {
            None | Some(JsonValue::Null) => None,
            Some(v) => {
                let n = v
                    .as_i64()
                    .and_then(|i| u32::try_from(i).ok())
                    .filter(|&n| n >= 1)
                    .ok_or_else(|| "attempt must be positive integer".to_string())?;
                Some(n)
            }
        };

        Ok(Self {
            file,
            suite,
            case,
            params,
            shard,
            attempt,
        })
    }

    pub fn to_json_value(&self) -> JsonValue {
        let mut entries = vec![("file".to_string(), JsonValue::str(&self.file))];
        if !self.suite.is_empty() {
            entries.push((
                "suite".to_string(),
                JsonValue::Array(self.suite.iter().map(JsonValue::str).collect()),
            ));
        }
        entries.push(("case".to_string(), JsonValue::str(&self.case)));
        if let Some(ref p) = self.params {
            entries.push(("params".to_string(), JsonValue::str(p)));
        }
        if let Some(ref s) = self.shard {
            entries.push(("shard".to_string(), JsonValue::str(s)));
        }
        if let Some(a) = self.attempt {
            entries.push(("attempt".to_string(), JsonValue::num_u64(u64::from(a))));
        }
        JsonValue::Object(entries)
    }

    pub fn canonical_id(&self) -> String {
        self.to_json_value().to_json_string()
    }

    pub fn display_compact(&self) -> String {
        let mut parts = vec![format!("file={}", self.file)];
        if !self.suite.is_empty() {
            parts.push(format!("suite={}", self.suite.join("::")));
        }
        parts.push(format!("case={}", self.case));
        if let Some(ref p) = self.params {
            parts.push(format!("params={p}"));
        }
        if let Some(ref s) = self.shard {
            parts.push(format!("shard={s}"));
        }
        if let Some(a) = self.attempt {
            parts.push(format!("attempt={a}"));
        }
        parts.join("|")
    }

    /// Returns a lossless round-trippable CLI selector: uses compact KV when safe, or canonical
    /// JSON when any field contains `|` or `::` delimiters.
    pub fn cli_selector(&self) -> String {
        let needs_json = self.file.contains('|')
            || self.suite.iter().any(|s| {
                s.contains('|') || s.contains("::") || s.starts_with(':') || s.ends_with(':')
            })
            || self.case.contains('|')
            || self.params.as_deref().is_some_and(|p| p.contains('|'))
            || self.shard.as_deref().is_some_and(|s| s.contains('|'));
        if needs_json {
            self.canonical_id()
        } else {
            self.display_compact()
        }
    }

    /// Returns a lossless selector safe inside single-quoted shell hints and `;`-delimited lists.
    /// Uses JSON `\uXXXX` escapes when `;`, `'`, PowerShell Unicode single-quote terminators,
    /// or shell-sensitive characters appear.
    pub fn cli_selector_hint_safe(&self) -> String {
        let compact = self.cli_selector();
        let has_unsafe = compact.starts_with('{')
            || compact.chars().any(|c| {
                matches!(
                    c,
                    ';' | '\''
                        | '"'
                        | '$'
                        | '`'
                        | '\\'
                        | '\u{2018}'
                        | '\u{2019}'
                        | '\u{201A}'
                        | '\u{201B}'
                )
            });
        if !has_unsafe {
            compact
        } else {
            self.canonical_id()
                .replace(';', "\\u003b")
                .replace('\'', "\\u0027")
                .replace('\u{2018}', "\\u2018")
                .replace('\u{2019}', "\\u2019")
                .replace('\u{201A}', "\\u201a")
                .replace('\u{201B}', "\\u201b")
        }
    }
}

pub fn parse_required_cases(raw_specs: &[String]) -> Result<Vec<RequiredTestCase>, String> {
    let mut parsed = Vec::with_capacity(raw_specs.len());
    for raw in raw_specs {
        parsed.push(RequiredTestCase::parse(raw)?);
    }
    Ok(dedup_sorted_cases(parsed))
}

pub fn dedup_sorted_cases(cases: Vec<RequiredTestCase>) -> Vec<RequiredTestCase> {
    let mut by_id: BTreeMap<String, RequiredTestCase> = BTreeMap::new();
    for c in cases {
        by_id.insert(c.canonical_id(), c);
    }
    by_id.into_values().collect()
}

pub fn encode_proven_cases_field(cases: &[RequiredTestCase]) -> String {
    let sorted = dedup_sorted_cases(cases.to_vec());
    JsonValue::Array(sorted.iter().map(RequiredTestCase::to_json_value).collect()).to_json_string()
}

pub fn hash_proven_cases(cases: &[RequiredTestCase]) -> String {
    let ids = sort_ordinal(cases.iter().map(RequiredTestCase::canonical_id), false);
    let mut deduped = ids;
    deduped.dedup();
    let mut buf = String::from("b3-proven-cases-v1\n");
    for id in &deduped {
        buf.push_str(&format!("{}:{}\n", id.len(), id));
    }
    sha256_bytes_hex(buf.as_bytes())
}

pub fn parse_and_verify_proven_cases_field(
    raw_cases: &str,
    expected_sha256: &str,
) -> Result<Vec<RequiredTestCase>, String> {
    if !is_hex64_lower(expected_sha256) {
        return Err("invalid proven_cases_sha256".to_string());
    }
    let val =
        parse_json_strict(raw_cases).map_err(|e| format!("invalid proven_cases JSON: {e}"))?;
    let JsonValue::Array(items) = val else {
        return Err("proven_cases must be a JSON array".to_string());
    };
    let mut out = Vec::with_capacity(items.len());
    for item in &items {
        out.push(RequiredTestCase::from_json_value(item)?);
    }
    let sorted = dedup_sorted_cases(out);
    if hash_proven_cases(&sorted) != expected_sha256 {
        return Err("proven_cases_sha256 mismatch".to_string());
    }
    Ok(sorted)
}

pub fn receipt_proves_all_required_cases(
    proven: &[RequiredTestCase],
    required: &[RequiredTestCase],
) -> Result<(), Vec<String>> {
    let proven_ids: HashSet<String> = proven.iter().map(RequiredTestCase::canonical_id).collect();
    let mut missing = Vec::new();
    for req in required {
        if !proven_ids.contains(&req.canonical_id()) {
            missing.push(req.display_compact());
        }
    }
    if missing.is_empty() {
        Ok(())
    } else {
        Err(missing)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseOutcome {
    Passed,
    Failed,
    Skipped,
    Todo,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructuredTestRecord {
    pub file: Option<String>,
    pub suite: Vec<String>,
    pub case: String,
    pub outcome: CaseOutcome,
    pub synthetic_file_pass: bool,
    pub params: Option<String>,
    pub shard: Option<String>,
    pub attempt: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct StructuredTestReport {
    pub runner: String,
    pub complete: bool,
    pub incomplete_reason: Option<String>,
    pub suite_failed: bool,
    pub total_real_tests: usize,
    pub records: Vec<StructuredTestRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RequiredCaseProofOutcome {
    Proven {
        runner: String,
        proven_cases: Vec<RequiredTestCase>,
    },
    Unproven {
        reason: String,
    },
    SuiteFailed {
        reason: String,
    },
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Strictly percent-decodes a `file:///` URL path component to UTF-8, rejecting malformed `%`,
/// control bytes (`<0x20`, `0x7f`), encoded separators (`/`/`\`), encoded colon (`:`), and
/// encoded dot (`.`).
fn percent_decode_file_url_path(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_val(bytes[i + 1])?;
            let lo = hex_val(bytes[i + 2])?;
            let decoded = (hi << 4) | lo;
            if decoded < 0x20 || decoded == 0x7f || matches!(decoded, b'/' | b'\\' | b':' | b'.') {
                return None;
            }
            out.push(decoded);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let text = String::from_utf8(out).ok()?;
    if has_control_chars(&text) {
        return None;
    }
    Some(text)
}

/// Canonicalizes the deepest existing ancestor of `path` (handling Windows 8.3 short paths,
/// macOS `/var` <-> `/private/var` & `/tmp` <-> `/private/tmp`, and Unix symlinked parent roots)
/// and re-attaches any remaining non-existent tail components.
fn normalize_abs_event_path(path: &Path) -> String {
    let expanded = expand_windows_long_existing_prefix(path);
    let mut cur = expanded.as_path();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let resolved = loop {
        if let Ok(canon) = std::fs::canonicalize(cur) {
            let mut out = canon;
            for seg in tail.into_iter().rev() {
                out.push(seg);
            }
            break out;
        }
        let Some(parent) = cur.parent() else {
            break expanded;
        };
        if let Some(name) = cur.file_name() {
            tail.push(name.to_os_string());
        } else {
            break expanded;
        }
        if parent == cur {
            break expanded;
        }
        cur = parent;
    };
    let stripped = strip_windows_verbatim_prefix(&resolved.to_string_lossy());
    let norm = normalize_path_value(&stripped);
    #[cfg(target_os = "macos")]
    {
        crate::fs::collapse_macos_private_prefix(&norm)
    }
    #[cfg(not(target_os = "macos"))]
    {
        norm
    }
}

fn normalize_event_file(repo_root: &Path, raw_file: &str) -> Option<String> {
    let trimmed = raw_file.trim();
    if trimmed.is_empty() || has_control_chars(trimmed) {
        return None;
    }
    let stripped_owned: String;
    let stripped: &str = if trimmed
        .as_bytes()
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case(b"file://"))
    {
        // Only local `file:///` URLs are permitted; reject remote/UNC `file://host/...` URLs.
        let after_scheme = &trimmed[7..];
        if !after_scheme.starts_with('/') {
            return None;
        }
        let decoded = percent_decode_file_url_path(after_scheme)?;
        // Windows `file:///C:/repo/...` -> `C:/repo/...`; reject drive-relative `file:///C:rel`.
        let b = decoded.as_bytes();
        if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
            if b.get(3) != Some(&b'/') {
                return None;
            }
            stripped_owned = decoded[1..].to_string();
        } else {
            stripped_owned = decoded;
        }
        &stripped_owned
    } else {
        trimmed
    };
    if is_unc_or_network_path(stripped, Path::new(stripped)) {
        return None;
    }
    // Reject Windows drive-relative paths like `C:rel/a.test` (missing separator after `:`).
    let sb = stripped.as_bytes();
    if sb.len() >= 2
        && sb[0].is_ascii_alphabetic()
        && sb[1] == b':'
        && !matches!(sb.get(2), Some(b'/' | b'\\'))
    {
        return None;
    }

    let candidate = Path::new(stripped);
    let case_ins = cfg!(any(windows, target_os = "macos"));

    if candidate.is_absolute()
        || stripped.starts_with('/')
        || stripped.starts_with('\\')
        || (stripped.len() >= 2
            && stripped.as_bytes()[0].is_ascii_alphabetic()
            && stripped.as_bytes()[1] == b':')
    {
        let root_norm = normalize_abs_event_path(repo_root);
        let file_norm = normalize_abs_event_path(candidate);

        let root_prefix = format!("{}/", root_norm.trim_end_matches('/'));
        let rel = if case_ins {
            if file_norm.len() > root_prefix.len()
                && file_norm.is_char_boundary(root_prefix.len())
                && file_norm
                    .as_bytes()
                    .get(..root_prefix.len())
                    .is_some_and(|p| p.eq_ignore_ascii_case(root_prefix.as_bytes()))
            {
                &file_norm[root_prefix.len()..]
            } else {
                return None;
            }
        } else {
            file_norm.strip_prefix(&root_prefix)?
        };
        return validate_repo_rel_file(rel).ok();
    }

    validate_repo_rel_file(stripped).ok()
}

fn is_file_name_match(name: &str, raw_file: &str, rel_file: Option<&str>) -> bool {
    let name_norm = normalize_path_value(name.trim());
    let raw_norm = normalize_path_value(raw_file.trim());
    let case_ins = cfg!(any(windows, target_os = "macos"));
    if paths_equal_fs(&name_norm, &raw_norm, case_ins) {
        return true;
    }
    if let Some(rel) = rel_file {
        if paths_equal_fs(&name_norm, rel, case_ins) {
            return true;
        }
        if let Some(base) = rel.rsplit('/').next() {
            if paths_equal_fs(&name_norm, base, case_ins) {
                return true;
            }
        }
    }
    if let Some(base) = raw_norm.rsplit('/').next() {
        if paths_equal_fs(&name_norm, base, case_ins) {
            return true;
        }
    }
    false
}

fn parse_opt_truthy_flag(val: Option<&JsonValue>) -> Result<bool, &'static str> {
    match val {
        None | Some(JsonValue::Null) => Ok(false),
        Some(JsonValue::Bool(b)) => Ok(*b),
        // R2-2: Node.js `node:test` emits `"skip": ""` / `"todo": ""` when calling
        // `t.skip('')` or `t.todo('')`, so any string directive marks the test skipped/TODO.
        Some(JsonValue::String(_)) => Ok(true),
        Some(_) => Err("malformed_event_field"),
    }
}

#[derive(Debug, Clone, Copy)]
struct NodeSummaryCounts {
    tests: u64,
    passed: Option<u64>,
    failed: Option<u64>,
    cancelled: Option<u64>,
    skipped: Option<u64>,
    todo: Option<u64>,
}

fn parse_opt_u64_strict(val: Option<&JsonValue>) -> Result<Option<u64>, &'static str> {
    match val {
        None | Some(JsonValue::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .and_then(|n| u64::try_from(n).ok())
            .map(Some)
            .ok_or("malformed_event_field"),
    }
}

fn parse_opt_bool_strict(val: Option<&JsonValue>, default: bool) -> Result<bool, &'static str> {
    match val {
        None | Some(JsonValue::Null) => Ok(default),
        Some(JsonValue::Bool(b)) => Ok(*b),
        Some(_) => Err("malformed_event_field"),
    }
}

fn parse_opt_attempt_strict(val: Option<&JsonValue>) -> Result<Option<u32>, &'static str> {
    match val {
        None | Some(JsonValue::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n >= 1)
            .map(Some)
            .ok_or("malformed_event_field"),
    }
}

fn parse_node_nesting_strict(val: Option<&JsonValue>) -> Result<usize, &'static str> {
    let raw = match val {
        None | Some(JsonValue::Null) => 0,
        Some(v) => v.as_i64().ok_or("malformed_event_field")?,
    };
    usize::try_from(raw)
        .ok()
        .filter(|&n| n <= MAX_TEST_NESTING)
        .ok_or("excessive_test_nesting")
}

fn incomplete_node_report(reason: &str, suite_failed: bool) -> StructuredTestReport {
    StructuredTestReport {
        runner: "node-test-events".to_string(),
        complete: false,
        incomplete_reason: Some(reason.to_string()),
        suite_failed,
        total_real_tests: 0,
        records: Vec::new(),
    }
}

/// Parses Node.js native `node:test` JSONL event streams (`test:start`, `test:pass`,
/// `test:fail`, `test:summary`, etc.). Rejects malformed/truncated streams without guessing.
pub fn parse_node_test_events(repo_root: &Path, raw: &str) -> StructuredTestReport {
    let mut records = Vec::new();
    let mut raw_files: Vec<String> = Vec::new();
    let mut summary_keys: Vec<String> = Vec::new();
    let mut meta_pos: Vec<(usize, Option<i64>, Option<i64>)> = Vec::new();
    let mut suite_stacks: HashMap<String, Vec<String>> = HashMap::new();
    let mut file_summary_tests: HashMap<String, u64> = HashMap::new();
    let mut root_summary_counts: Option<NodeSummaryCounts> = None;
    let mut saw_terminal_summary = false;
    let mut suite_failed = false;
    let mut non_empty_lines = 0usize;
    let mut stored_text_bytes = 0usize;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        non_empty_lines += 1;
        let Ok(ev) = parse_json_strict(line) else {
            return incomplete_node_report("malformed_event_line", suite_failed);
        };
        let Some(ev_type) = ev.get("type").and_then(JsonValue::as_str) else {
            return incomplete_node_report("missing_event_type", suite_failed);
        };
        if !ev_type.starts_with("test:") {
            return incomplete_node_report("unexpected_event_type", suite_failed);
        }
        let Some(data) = ev.get("data").filter(|d| d.is_object()) else {
            return incomplete_node_report("missing_event_data", suite_failed);
        };

        let raw_file = match data.get("file") {
            None | Some(JsonValue::Null) => "",
            Some(JsonValue::String(s)) => s.as_str(),
            Some(_) => return incomplete_node_report("malformed_event_field", suite_failed),
        };
        let rel_file = if raw_file.is_empty() {
            None
        } else {
            normalize_event_file(repo_root, raw_file)
        };
        let raw_entry_file = match data.get("entryFile") {
            None | Some(JsonValue::Null) => "",
            Some(JsonValue::String(s)) => s.as_str(),
            Some(_) => return incomplete_node_report("malformed_event_field", suite_failed),
        };
        let stack_key = rel_file
            .clone()
            .unwrap_or_else(|| normalize_path_value(raw_file));
        // R3-1: Reconcile suite stacks and per-file `test:summary` counts by `entryFile` when
        // present, while preserving `rel_file` (from `data.file`) for required-case identity.
        let summary_key = if !raw_entry_file.is_empty() {
            normalize_event_file(repo_root, raw_entry_file)
                .unwrap_or_else(|| normalize_path_value(raw_entry_file))
        } else {
            stack_key.clone()
        };

        match ev_type {
            "test:start" => {
                saw_terminal_summary = false;
                root_summary_counts = None;
                let nesting = match parse_node_nesting_strict(data.get("nesting")) {
                    Ok(n) => n,
                    Err(reason) => return incomplete_node_report(reason, suite_failed),
                };
                let name = match data.get("name") {
                    None | Some(JsonValue::Null) => String::new(),
                    Some(JsonValue::String(s)) => {
                        if s.len() > MAX_CASE_TEXT_BYTES {
                            return incomplete_node_report(
                                "excessive_case_name_length",
                                suite_failed,
                            );
                        }
                        s.clone()
                    }
                    Some(_) => {
                        return incomplete_node_report("malformed_event_field", suite_failed)
                    }
                };
                if !suite_stacks.contains_key(&summary_key)
                    && suite_stacks.len() >= MAX_SUITE_STACKS
                {
                    return incomplete_node_report("results_stack_limit_exceeded", suite_failed);
                }
                stored_text_bytes = stored_text_bytes.saturating_add(name.len());
                if stored_text_bytes > MAX_TEST_RESULTS_BYTES {
                    return incomplete_node_report("results_memory_limit_exceeded", suite_failed);
                }
                let stack = suite_stacks.entry(summary_key).or_default();
                if stack.len() > nesting {
                    stack.truncate(nesting);
                }
                while stack.len() < nesting {
                    stack.push(String::new());
                }
                stack.push(name);
            }
            "test:pass" | "test:fail" => {
                saw_terminal_summary = false;
                root_summary_counts = None;
                let nesting = match parse_node_nesting_strict(data.get("nesting")) {
                    Ok(n) => n,
                    Err(reason) => return incomplete_node_report(reason, suite_failed),
                };
                let name = match data.get("name") {
                    None | Some(JsonValue::Null) => String::new(),
                    Some(JsonValue::String(s)) => {
                        if s.len() > MAX_CASE_TEXT_BYTES {
                            return incomplete_node_report(
                                "excessive_case_name_length",
                                suite_failed,
                            );
                        }
                        s.clone()
                    }
                    Some(_) => {
                        return incomplete_node_report("malformed_event_field", suite_failed)
                    }
                };
                let details_type = data
                    .get("details")
                    .and_then(|d| d.get("type"))
                    .and_then(JsonValue::as_str)
                    .unwrap_or("");
                let is_fail = ev_type == "test:fail";
                let is_todo = match parse_opt_truthy_flag(data.get("todo")) {
                    Ok(v) => v,
                    Err(reason) => return incomplete_node_report(reason, suite_failed),
                };
                let is_skip = match parse_opt_truthy_flag(data.get("skip")) {
                    Ok(v) => v,
                    Err(reason) => return incomplete_node_report(reason, suite_failed),
                };
                let failure_type = if is_fail {
                    data.get("details")
                        .and_then(|d| d.get("error"))
                        .and_then(|e| e.get("failureType"))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("")
                } else {
                    ""
                };
                let is_cancelled = is_fail
                    && (failure_type == "cancelledByParent" || failure_type == "testCancelled");

                if details_type == "suite" {
                    if is_fail && (is_cancelled || (!is_todo && !is_skip)) {
                        suite_failed = true;
                    }
                    if let Some(stack) = suite_stacks.get_mut(&summary_key) {
                        if stack.len() > nesting {
                            stack.truncate(nesting);
                        }
                    }
                    continue;
                }
                if records.len() >= MAX_TEST_RECORDS {
                    return incomplete_node_report("results_record_limit_exceeded", suite_failed);
                }

                let suite: Vec<String> = suite_stacks
                    .get(&summary_key)
                    .map(|s| s.iter().take(nesting).cloned().collect())
                    .unwrap_or_default();
                let suite_bytes: usize = suite.iter().map(String::len).sum();
                stored_text_bytes = stored_text_bytes
                    .saturating_add(name.len())
                    .saturating_add(suite_bytes);
                if stored_text_bytes > MAX_TEST_RESULTS_BYTES {
                    return incomplete_node_report("results_memory_limit_exceeded", suite_failed);
                }
                if let Some(stack) = suite_stacks.get_mut(&summary_key) {
                    if stack.len() > nesting {
                        stack.truncate(nesting);
                    }
                }

                // R1-2: Node directives (`todo`, `skip`) take priority over `test:fail`/`test:pass`
                // except on cancellation; an unrelated expected-TODO failure does not fail the suite,
                // while a TODO or skipped target itself is always rejected as unproven.
                let outcome = if is_cancelled {
                    suite_failed = true;
                    CaseOutcome::Cancelled
                } else if is_todo {
                    CaseOutcome::Todo
                } else if is_skip {
                    CaseOutcome::Skipped
                } else if is_fail {
                    suite_failed = true;
                    CaseOutcome::Failed
                } else {
                    CaseOutcome::Passed
                };

                let params = match data.get("params") {
                    None | Some(JsonValue::Null) => None,
                    Some(JsonValue::String(s)) if s.trim().is_empty() => None,
                    Some(JsonValue::String(s)) => {
                        let Ok(v) = validate_non_empty_text(s, "params") else {
                            return incomplete_node_report("malformed_event_field", suite_failed);
                        };
                        Some(v)
                    }
                    Some(_) => {
                        return incomplete_node_report("malformed_event_field", suite_failed)
                    }
                };
                let shard = match data.get("shard") {
                    None | Some(JsonValue::Null) => None,
                    Some(JsonValue::String(s)) if s.trim().is_empty() => None,
                    Some(JsonValue::String(s)) => {
                        let Ok(v) = validate_non_empty_text(s, "shard") else {
                            return incomplete_node_report("malformed_event_field", suite_failed);
                        };
                        Some(v)
                    }
                    Some(_) => {
                        return incomplete_node_report("malformed_event_field", suite_failed)
                    }
                };
                let attempt = match parse_opt_attempt_strict(data.get("attempt")) {
                    Ok(a) => a,
                    Err(reason) => return incomplete_node_report(reason, suite_failed),
                };

                let line_no = data.get("line").and_then(JsonValue::as_i64);
                let col_no = data.get("column").and_then(JsonValue::as_i64);

                records.push(StructuredTestRecord {
                    file: rel_file,
                    suite,
                    case: name,
                    outcome,
                    synthetic_file_pass: false,
                    params,
                    shard,
                    attempt,
                });
                raw_files.push(raw_file.to_string());
                summary_keys.push(summary_key);
                meta_pos.push((nesting, line_no, col_no));
            }
            "test:summary" => {
                // R1-3: Require a structurally valid `test:summary` with explicit boolean `success`
                // and `counts` object containing non-negative integer `tests` (reject empty `{}`).
                let Some(success) = data.get("success").and_then(JsonValue::as_bool) else {
                    return incomplete_node_report("malformed_summary_event", suite_failed);
                };
                let Some(counts) = data.get("counts").filter(|c| c.is_object()) else {
                    return incomplete_node_report("malformed_summary_event", suite_failed);
                };
                let Some(tests_raw) = counts
                    .get("tests")
                    .and_then(JsonValue::as_i64)
                    .and_then(|n| u64::try_from(n).ok())
                else {
                    return incomplete_node_report("malformed_summary_event", suite_failed);
                };
                let passed_opt = match parse_opt_u64_strict(counts.get("passed")) {
                    Ok(n) => n,
                    Err(reason) => return incomplete_node_report(reason, suite_failed),
                };
                let skipped_opt = match parse_opt_u64_strict(counts.get("skipped")) {
                    Ok(n) => n,
                    Err(reason) => return incomplete_node_report(reason, suite_failed),
                };
                let todo_opt = match parse_opt_u64_strict(counts.get("todo")) {
                    Ok(n) => n,
                    Err(reason) => return incomplete_node_report(reason, suite_failed),
                };
                let failed_opt = match parse_opt_u64_strict(counts.get("failed")) {
                    Ok(n) => n,
                    Err(reason) => return incomplete_node_report(reason, suite_failed),
                };
                let cancelled_opt = match parse_opt_u64_strict(counts.get("cancelled")) {
                    Ok(n) => n,
                    Err(reason) => return incomplete_node_report(reason, suite_failed),
                };
                let failed = failed_opt.unwrap_or(0);
                let cancelled = cancelled_opt.unwrap_or(0);
                if !success || failed > 0 || cancelled > 0 {
                    suite_failed = true;
                }
                if raw_file.is_empty() && raw_entry_file.is_empty() {
                    saw_terminal_summary = true;
                    root_summary_counts = Some(NodeSummaryCounts {
                        tests: tests_raw,
                        passed: passed_opt,
                        failed: failed_opt,
                        cancelled: cancelled_opt,
                        skipped: skipped_opt,
                        todo: todo_opt,
                    });
                } else {
                    saw_terminal_summary = false;
                    root_summary_counts = None;
                    if !file_summary_tests.contains_key(&summary_key)
                        && file_summary_tests.len() >= MAX_SUITE_STACKS
                    {
                        return incomplete_node_report(
                            "results_stack_limit_exceeded",
                            suite_failed,
                        );
                    }
                    file_summary_tests.insert(summary_key, tests_raw);
                }
            }
            _ => {}
        }
    }

    if non_empty_lines == 0 {
        return StructuredTestReport {
            runner: "node-test-events".to_string(),
            complete: false,
            incomplete_reason: Some("empty_results_stream".to_string()),
            suite_failed,
            total_real_tests: 0,
            records: Vec::new(),
        };
    }

    // Identify Node synthetic file passes (empty files or `--test-name-pattern` with 0 matches).
    // Never classify a failed/skipped/TODO or non-file-named record as synthetic.
    for (idx, rec) in records.iter_mut().enumerate() {
        let (nesting, line_no, col_no) = meta_pos[idx];
        let raw_file = &raw_files[idx];
        let key = &summary_keys[idx];
        if nesting == 0 && rec.outcome == CaseOutcome::Passed {
            let file_count = file_summary_tests.get(key).copied();
            let looks_like_file = is_file_name_match(&rec.case, raw_file, rec.file.as_deref());
            if looks_like_file
                && (file_count == Some(0)
                    || (file_count.is_none() && line_no == Some(1) && col_no == Some(1)))
            {
                rec.synthetic_file_pass = true;
            }
        }
    }

    let total_real_tests = records.iter().filter(|r| !r.synthetic_file_pass).count();
    let total_synth_passes = records.iter().filter(|r| r.synthetic_file_pass).count();
    let mut complete = saw_terminal_summary;
    let mut incomplete_reason =
        (!saw_terminal_summary).then(|| "incomplete_test_report".to_string());

    // R2-3: Cross-check root and per-file `test:summary` counts against observed real leaf test
    // records while preserving valid multi-file runs, suites, and synthetic 0-test file passes.
    if complete && !suite_failed {
        let Some(rc) = root_summary_counts else {
            return StructuredTestReport {
                runner: "node-test-events".to_string(),
                complete: false,
                incomplete_reason: Some("incomplete_test_report".to_string()),
                suite_failed,
                total_real_tests,
                records,
            };
        };
        let n_real = total_real_tests as u64;
        let n_synth = total_synth_passes as u64;
        let obs_real_passed = records
            .iter()
            .filter(|r| !r.synthetic_file_pass && r.outcome == CaseOutcome::Passed)
            .count() as u64;
        let obs_failed = records
            .iter()
            .filter(|r| !r.synthetic_file_pass && r.outcome == CaseOutcome::Failed)
            .count() as u64;
        let obs_cancelled = records
            .iter()
            .filter(|r| !r.synthetic_file_pass && r.outcome == CaseOutcome::Cancelled)
            .count() as u64;
        let obs_skipped = records
            .iter()
            .filter(|r| !r.synthetic_file_pass && r.outcome == CaseOutcome::Skipped)
            .count() as u64;
        let obs_todo = records
            .iter()
            .filter(|r| !r.synthetic_file_pass && r.outcome == CaseOutcome::Todo)
            .count() as u64;

        let total_matches = rc.tests == n_real || rc.tests == n_real.saturating_add(n_synth);
        let includes_synth = n_synth > 0 && rc.tests == n_real.saturating_add(n_synth);
        let expected_passed =
            obs_real_passed.saturating_add(if includes_synth { n_synth } else { 0 });
        let counts_ok = total_matches
            && rc.passed.map_or(true, |p| p == expected_passed)
            && rc.failed.map_or(true, |f| f == obs_failed)
            && rc.cancelled.map_or(true, |c| c == obs_cancelled)
            && rc.skipped.map_or(true, |s| s == obs_skipped)
            && rc.todo.map_or(true, |td| td == obs_todo);

        let mut per_file_counts: HashMap<String, u64> = HashMap::new();
        for (idx, r) in records.iter().enumerate() {
            if !r.synthetic_file_pass {
                *per_file_counts
                    .entry(summary_keys[idx].clone())
                    .or_insert(0) += 1;
            }
        }
        let per_file_ok = file_summary_tests
            .iter()
            .all(|(k, &ft)| per_file_counts.get(k).copied().unwrap_or(0) == ft);

        if !counts_ok || !per_file_ok {
            complete = false;
            incomplete_reason = Some("contradictory_summary_counts".to_string());
        }
    }

    StructuredTestReport {
        runner: "node-test-events".to_string(),
        complete,
        incomplete_reason,
        suite_failed,
        total_real_tests,
        records,
    }
}

fn parse_outcome_str(raw: &str) -> Option<CaseOutcome> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "pass" | "passed" => Some(CaseOutcome::Passed),
        "fail" | "failed" => Some(CaseOutcome::Failed),
        "skip" | "skipped" => Some(CaseOutcome::Skipped),
        "todo" => Some(CaseOutcome::Todo),
        "cancel" | "cancelled" | "canceled" => Some(CaseOutcome::Cancelled),
        _ => None,
    }
}

fn parse_b3_case_obj(repo_root: &Path, obj: &JsonValue) -> Result<StructuredTestRecord, String> {
    let raw_file = obj
        .get("file")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| "case missing string 'file'".to_string())?;
    let case_name = validate_non_empty_text(
        obj.get("case")
            .and_then(JsonValue::as_str)
            .ok_or_else(|| "case missing string 'case'".to_string())?,
        "case",
    )?;
    let status_raw = obj
        .get("status")
        .and_then(JsonValue::as_str)
        .ok_or_else(|| "case missing string 'status'".to_string())?;
    let outcome = parse_outcome_str(status_raw)
        .ok_or_else(|| format!("invalid case status '{status_raw}'"))?;
    let suite = match obj.get("suite") {
        None | Some(JsonValue::Null) => Vec::new(),
        Some(JsonValue::String(s)) if s.trim().is_empty() => Vec::new(),
        Some(JsonValue::String(s)) => vec![validate_non_empty_text(s, "suite")?],
        Some(JsonValue::Array(arr)) => {
            if arr.len() > MAX_TEST_NESTING {
                return Err("suite exceeds maximum nesting depth".to_string());
            }
            let mut out = Vec::with_capacity(arr.len());
            for item in arr {
                let s = item
                    .as_str()
                    .ok_or_else(|| "suite element must be string".to_string())?;
                out.push(validate_non_empty_text(s, "suite")?);
            }
            out
        }
        Some(_) => return Err("suite must be string or array".to_string()),
    };
    let synthetic = parse_opt_bool_strict(obj.get("synthetic"), false)
        .map_err(|_| "synthetic must be boolean".to_string())?;
    let params = match obj.get("params") {
        None | Some(JsonValue::Null) => None,
        Some(JsonValue::String(s)) if s.trim().is_empty() => None,
        Some(JsonValue::String(s)) => Some(validate_non_empty_text(s, "params")?),
        Some(_) => return Err("params must be string".to_string()),
    };
    let shard = match obj.get("shard") {
        None | Some(JsonValue::Null) => None,
        Some(JsonValue::String(s)) if s.trim().is_empty() => None,
        Some(JsonValue::String(s)) => Some(validate_non_empty_text(s, "shard")?),
        Some(_) => return Err("shard must be string".to_string()),
    };
    let attempt = parse_opt_attempt_strict(obj.get("attempt"))
        .map_err(|_| "attempt must be positive integer".to_string())?;

    Ok(StructuredTestRecord {
        file: normalize_event_file(repo_root, raw_file),
        suite,
        case: case_name.trim().to_string(),
        outcome,
        synthetic_file_pass: synthetic,
        params,
        shard,
        attempt,
    })
}

/// Parses portable runner-neutral `b3-test-results-v1` JSON document or NDJSON stream.
pub fn parse_b3_test_results_v1(repo_root: &Path, raw: &str) -> StructuredTestReport {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return StructuredTestReport {
            runner: "b3-test-results-v1".to_string(),
            complete: false,
            incomplete_reason: Some("empty_results_stream".to_string()),
            suite_failed: false,
            total_real_tests: 0,
            records: Vec::new(),
        };
    }

    // Try single JSON document first if it parses cleanly as one object with `"cases"`.
    if let Ok(doc) = parse_json_strict(trimmed) {
        if doc.is_object() && doc.get("cases").is_some() {
            if doc.get("schema").and_then(JsonValue::as_str) != Some("b3-test-results-v1") {
                return StructuredTestReport {
                    runner: "b3-test-results-v1".to_string(),
                    complete: false,
                    incomplete_reason: Some("invalid_results_schema".to_string()),
                    suite_failed: false,
                    total_real_tests: 0,
                    records: Vec::new(),
                };
            }
            let runner = match doc.get("runner") {
                None | Some(JsonValue::Null) => "b3-test-results-v1".to_string(),
                Some(JsonValue::String(s)) => {
                    let clean = strip_unsafe_control_chars(s).trim().to_string();
                    if clean.len() > MAX_CASE_TEXT_BYTES {
                        return StructuredTestReport {
                            runner: "b3-test-results-v1".to_string(),
                            complete: false,
                            incomplete_reason: Some("invalid_runner_name".to_string()),
                            suite_failed: false,
                            total_real_tests: 0,
                            records: Vec::new(),
                        };
                    }
                    if clean.is_empty() {
                        "b3-test-results-v1".to_string()
                    } else {
                        clean
                    }
                }
                Some(_) => {
                    return StructuredTestReport {
                        runner: "b3-test-results-v1".to_string(),
                        complete: false,
                        incomplete_reason: Some("invalid_runner_name".to_string()),
                        suite_failed: false,
                        total_real_tests: 0,
                        records: Vec::new(),
                    };
                }
            };
            let Ok(complete) = parse_opt_bool_strict(doc.get("complete"), false) else {
                return StructuredTestReport {
                    runner,
                    complete: false,
                    incomplete_reason: Some("malformed_event_field".to_string()),
                    suite_failed: false,
                    total_real_tests: 0,
                    records: Vec::new(),
                };
            };
            let Ok(mut suite_failed) = parse_opt_bool_strict(doc.get("suite_failed"), false) else {
                return StructuredTestReport {
                    runner,
                    complete: false,
                    incomplete_reason: Some("malformed_event_field".to_string()),
                    suite_failed: false,
                    total_real_tests: 0,
                    records: Vec::new(),
                };
            };
            let Some(cases_arr) = doc.get("cases").and_then(JsonValue::as_array) else {
                return StructuredTestReport {
                    runner,
                    complete: false,
                    incomplete_reason: Some("malformed_cases_array".to_string()),
                    suite_failed,
                    total_real_tests: 0,
                    records: Vec::new(),
                };
            };
            if cases_arr.len() > MAX_TEST_RECORDS {
                return StructuredTestReport {
                    runner,
                    complete: false,
                    incomplete_reason: Some("results_record_limit_exceeded".to_string()),
                    suite_failed,
                    total_real_tests: 0,
                    records: Vec::new(),
                };
            }
            let mut records = Vec::with_capacity(cases_arr.len());
            for c in cases_arr {
                match parse_b3_case_obj(repo_root, c) {
                    Ok(rec) => {
                        if matches!(rec.outcome, CaseOutcome::Failed | CaseOutcome::Cancelled) {
                            suite_failed = true;
                        }
                        records.push(rec);
                    }
                    Err(_) => {
                        return StructuredTestReport {
                            runner,
                            complete: false,
                            incomplete_reason: Some("malformed_case_record".to_string()),
                            suite_failed,
                            total_real_tests: 0,
                            records: Vec::new(),
                        };
                    }
                }
            }
            let total_real_tests = records.iter().filter(|r| !r.synthetic_file_pass).count();
            return StructuredTestReport {
                runner,
                complete,
                incomplete_reason: (!complete).then(|| "incomplete_test_report".to_string()),
                suite_failed,
                total_real_tests,
                records,
            };
        }
    }

    // Otherwise parse as NDJSON (`event: "case"` and terminal `event: "summary"`).
    let mut runner = "b3-test-results-v1".to_string();
    let mut records = Vec::new();
    let mut suite_failed = false;
    let mut saw_complete_summary = false;

    for raw_line in raw.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(ev) = parse_json_strict(line) else {
            return StructuredTestReport {
                runner,
                complete: false,
                incomplete_reason: Some("malformed_event_line".to_string()),
                suite_failed,
                total_real_tests: 0,
                records: Vec::new(),
            };
        };
        if ev.get("schema").and_then(JsonValue::as_str) != Some("b3-test-results-v1") {
            return StructuredTestReport {
                runner,
                complete: false,
                incomplete_reason: Some("invalid_results_schema".to_string()),
                suite_failed,
                total_real_tests: 0,
                records: Vec::new(),
            };
        }
        match ev.get("event").and_then(JsonValue::as_str) {
            Some("case") => match parse_b3_case_obj(repo_root, &ev) {
                Ok(rec) => {
                    saw_complete_summary = false;
                    if records.len() >= MAX_TEST_RECORDS {
                        return StructuredTestReport {
                            runner,
                            complete: false,
                            incomplete_reason: Some("results_record_limit_exceeded".to_string()),
                            suite_failed,
                            total_real_tests: 0,
                            records: Vec::new(),
                        };
                    }
                    if matches!(rec.outcome, CaseOutcome::Failed | CaseOutcome::Cancelled) {
                        suite_failed = true;
                    }
                    records.push(rec);
                }
                Err(_) => {
                    return StructuredTestReport {
                        runner,
                        complete: false,
                        incomplete_reason: Some("malformed_case_record".to_string()),
                        suite_failed,
                        total_real_tests: 0,
                        records: Vec::new(),
                    };
                }
            },
            Some("summary") => {
                match ev.get("runner") {
                    None | Some(JsonValue::Null) => {}
                    Some(JsonValue::String(r)) => {
                        let clean_r = strip_unsafe_control_chars(r).trim().to_string();
                        if clean_r.len() > MAX_CASE_TEXT_BYTES {
                            return StructuredTestReport {
                                runner,
                                complete: false,
                                incomplete_reason: Some("invalid_runner_name".to_string()),
                                suite_failed,
                                total_real_tests: 0,
                                records: Vec::new(),
                            };
                        }
                        if !clean_r.is_empty() {
                            runner = clean_r;
                        }
                    }
                    Some(_) => {
                        return StructuredTestReport {
                            runner,
                            complete: false,
                            incomplete_reason: Some("invalid_runner_name".to_string()),
                            suite_failed,
                            total_real_tests: 0,
                            records: Vec::new(),
                        };
                    }
                }
                let Ok(sf) = parse_opt_bool_strict(ev.get("suite_failed"), false) else {
                    return StructuredTestReport {
                        runner,
                        complete: false,
                        incomplete_reason: Some("malformed_event_field".to_string()),
                        suite_failed,
                        total_real_tests: 0,
                        records: Vec::new(),
                    };
                };
                if sf {
                    suite_failed = true;
                }
                let Ok(comp) = parse_opt_bool_strict(ev.get("complete"), false) else {
                    return StructuredTestReport {
                        runner,
                        complete: false,
                        incomplete_reason: Some("malformed_event_field".to_string()),
                        suite_failed,
                        total_real_tests: 0,
                        records: Vec::new(),
                    };
                };
                saw_complete_summary = comp;
            }
            _ => {
                return StructuredTestReport {
                    runner,
                    complete: false,
                    incomplete_reason: Some("unexpected_event_type".to_string()),
                    suite_failed,
                    total_real_tests: 0,
                    records: Vec::new(),
                };
            }
        }
    }

    let total_real_tests = records.iter().filter(|r| !r.synthetic_file_pass).count();
    StructuredTestReport {
        runner,
        complete: saw_complete_summary,
        incomplete_reason: (!saw_complete_summary).then(|| "incomplete_test_report".to_string()),
        suite_failed,
        total_real_tests,
        records,
    }
}

pub fn parse_structured_results(
    format: TestResultsFormat,
    repo_root: &Path,
    raw: &str,
) -> StructuredTestReport {
    match format {
        TestResultsFormat::NodeTestEvents => parse_node_test_events(repo_root, raw),
        TestResultsFormat::B3TestResultsV1 => parse_b3_test_results_v1(repo_root, raw),
    }
}

fn record_matches_required(rec: &StructuredTestRecord, req: &RequiredTestCase) -> bool {
    if rec.synthetic_file_pass {
        return false;
    }
    if rec.file.as_deref() != Some(req.file.as_str()) {
        return false;
    }
    if rec.suite != req.suite || rec.case != req.case {
        return false;
    }
    if let Some(ref p) = req.params {
        if rec.params.as_deref() != Some(p.as_str()) {
            return false;
        }
    }
    if let Some(ref s) = req.shard {
        if rec.shard.as_deref() != Some(s.as_str()) {
            return false;
        }
    }
    if let Some(a) = req.attempt {
        if rec.attempt != Some(a) {
            return false;
        }
    }
    true
}

/// Evaluates whether a structured test report unambiguously proves every required test case.
pub fn evaluate_required_cases(
    required: &[RequiredTestCase],
    report: &StructuredTestReport,
    cmd_exit: i32,
) -> RequiredCaseProofOutcome {
    if cmd_exit != 0 || report.suite_failed {
        return RequiredCaseProofOutcome::SuiteFailed {
            reason: if cmd_exit != 0 {
                format!("failing_required_suite(exit={cmd_exit})")
            } else {
                "failing_required_suite".to_string()
            },
        };
    }
    if !report.complete {
        return RequiredCaseProofOutcome::Unproven {
            reason: report
                .incomplete_reason
                .clone()
                .unwrap_or_else(|| "incomplete_test_report".to_string()),
        };
    }
    if report.total_real_tests == 0 {
        let has_synth = report.records.iter().any(|r| r.synthetic_file_pass);
        return RequiredCaseProofOutcome::Unproven {
            reason: if has_synth {
                "synthetic_file_pass".to_string()
            } else {
                "empty_selection".to_string()
            },
        };
    }

    let mut proven = Vec::with_capacity(required.len());
    for req in required {
        let matches: Vec<&StructuredTestRecord> = report
            .records
            .iter()
            .filter(|r| record_matches_required(r, req))
            .collect();
        match matches.len() {
            0 => {
                let synth_file = report
                    .records
                    .iter()
                    .any(|r| r.synthetic_file_pass && r.file.as_deref() == Some(req.file.as_str()));
                let same_file_same_case_diff_suite = report.records.iter().any(|r| {
                    !r.synthetic_file_pass
                        && r.file.as_deref() == Some(req.file.as_str())
                        && r.case == req.case
                        && r.suite != req.suite
                });
                let diff_file_same_case = report.records.iter().any(|r| {
                    !r.synthetic_file_pass
                        && r.file.as_deref() != Some(req.file.as_str())
                        && r.case == req.case
                });
                let has_green_sibling = report
                    .records
                    .iter()
                    .any(|r| !r.synthetic_file_pass && r.outcome == CaseOutcome::Passed);
                let reason = if synth_file {
                    "synthetic_file_pass"
                } else if same_file_same_case_diff_suite {
                    "wrong_suite"
                } else if diff_file_same_case {
                    "wrong_file"
                } else if has_green_sibling {
                    "target_not_executed_green_sibling"
                } else {
                    "target_not_executed"
                };
                return RequiredCaseProofOutcome::Unproven {
                    reason: format!("{reason}({})", req.display_compact()),
                };
            }
            1 => match matches[0].outcome {
                CaseOutcome::Passed => proven.push(req.clone()),
                CaseOutcome::Skipped => {
                    return RequiredCaseProofOutcome::Unproven {
                        reason: format!("target_skipped({})", req.display_compact()),
                    };
                }
                CaseOutcome::Todo => {
                    return RequiredCaseProofOutcome::Unproven {
                        reason: format!("target_todo({})", req.display_compact()),
                    };
                }
                CaseOutcome::Failed | CaseOutcome::Cancelled => {
                    return RequiredCaseProofOutcome::SuiteFailed {
                        reason: format!("target_failed({})", req.display_compact()),
                    };
                }
            },
            _ => {
                return RequiredCaseProofOutcome::Unproven {
                    reason: format!("ambiguous_duplicate_target({})", req.display_compact()),
                };
            }
        }
    }

    RequiredCaseProofOutcome::Proven {
        runner: report.runner.clone(),
        proven_cases: dedup_sorted_cases(proven),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fake_root() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(r"C:\repo")
        } else {
            PathBuf::from("/repo")
        }
    }

    fn abs_file(rel: &str) -> String {
        if cfg!(windows) {
            format!(r"C:\repo\{}", rel.replace('/', r"\"))
        } else {
            format!("/repo/{rel}")
        }
    }

    #[test]
    fn required_case_parse_kv_and_json_roundtrip_and_rejects_unsafe() {
        let kv = RequiredTestCase::parse(
            "file=tests/ui.test.mjs|suite=Selector::Race|case=ignores stale response|params=mode=fast|shard=1/2|attempt=1",
        )
        .unwrap();
        let js = RequiredTestCase::parse(
            r#"{"file":"tests/ui.test.mjs","suite":["Selector","Race"],"case":"ignores stale response","params":"mode=fast","shard":"1/2","attempt":1}"#,
        )
        .unwrap();
        assert_eq!(kv, js);
        assert_eq!(kv.canonical_id(), js.canonical_id());

        let enc = encode_proven_cases_field(std::slice::from_ref(&kv));
        let sha = hash_proven_cases(std::slice::from_ref(&kv));
        let round = parse_and_verify_proven_cases_field(&enc, &sha).unwrap();
        assert_eq!(round, vec![kv]);

        assert!(RequiredTestCase::parse("file=../escape.js|case=x").is_err());
        assert!(RequiredTestCase::parse("file=/abs/a.js|case=x").is_err());
        assert!(RequiredTestCase::parse("file=C:\\abs\\a.js|case=x").is_err());
        assert!(RequiredTestCase::parse("file=tests/a.js").is_err());
        assert!(RequiredTestCase::parse("case=only_case").is_err());
        assert!(RequiredTestCase::parse("file=tests/a.js|case=x|attempt=0").is_err());
    }

    #[test]
    fn node_test_events_rejects_all_negative_controls_and_allows_unrelated_skip() {
        let root = fake_root();
        let req = RequiredTestCase::parse("file=tests/a.test.js|suite=S1::S2|case=target").unwrap();
        let f_a = abs_file("tests/a.test.js");
        let f_b = abs_file("tests/b.test.js");

        // 1. Proven target alongside unrelated skipped sibling -> PROVEN.
        let ok_stream = format!(
            concat!(
                "{{\"type\":\"test:start\",\"data\":{{\"nesting\":0,\"name\":\"S1\",\"line\":3,\"column\":1,\"file\":{fa}}}}}\n",
                "{{\"type\":\"test:start\",\"data\":{{\"nesting\":1,\"name\":\"S2\",\"line\":4,\"column\":3,\"file\":{fa}}}}}\n",
                "{{\"type\":\"test:start\",\"data\":{{\"nesting\":2,\"name\":\"target\",\"line\":5,\"column\":5,\"file\":{fa}}}}}\n",
                "{{\"type\":\"test:pass\",\"data\":{{\"nesting\":2,\"name\":\"target\",\"details\":{{\"type\":\"test\"}},\"line\":5,\"column\":5,\"file\":{fa}}}}}\n",
                "{{\"type\":\"test:start\",\"data\":{{\"nesting\":2,\"name\":\"unrelated skip\",\"line\":6,\"column\":5,\"file\":{fa}}}}}\n",
                "{{\"type\":\"test:pass\",\"data\":{{\"nesting\":2,\"name\":\"unrelated skip\",\"details\":{{\"type\":\"test\"}},\"skip\":true,\"line\":6,\"column\":5,\"file\":{fa}}}}}\n",
                "{{\"type\":\"test:summary\",\"data\":{{\"success\":true,\"counts\":{{\"tests\":2,\"failed\":0,\"passed\":1,\"skipped\":1,\"todo\":0,\"cancelled\":0}},\"file\":{fa}}}}}\n",
                "{{\"type\":\"test:summary\",\"data\":{{\"success\":true,\"counts\":{{\"tests\":2,\"failed\":0,\"passed\":1,\"skipped\":1,\"todo\":0,\"cancelled\":0}}}}}}\n"
            ),
            fa = JsonValue::str(&f_a).to_json_string()
        );
        let rep = parse_node_test_events(&root, &ok_stream);
        assert!(matches!(
            evaluate_required_cases(std::slice::from_ref(&req), &rep, 0),
            RequiredCaseProofOutcome::Proven { .. }
        ));

        // 2. Empty selection with synthetic file pass -> UNPROVEN(synthetic_file_pass).
        let synth_stream = format!(
            concat!(
                "{{\"type\":\"test:summary\",\"data\":{{\"success\":true,\"counts\":{{\"tests\":0,\"failed\":0,\"passed\":0}},\"file\":{fa}}}}}\n",
                "{{\"type\":\"test:start\",\"data\":{{\"nesting\":0,\"name\":\"a.test.js\",\"line\":1,\"column\":1,\"file\":{fa}}}}}\n",
                "{{\"type\":\"test:pass\",\"data\":{{\"nesting\":0,\"name\":\"a.test.js\",\"details\":{{\"type\":\"test\"}},\"line\":1,\"column\":1,\"file\":{fa}}}}}\n",
                "{{\"type\":\"test:summary\",\"data\":{{\"success\":true,\"counts\":{{\"tests\":1,\"failed\":0,\"passed\":1}}}}}}\n"
            ),
            fa = JsonValue::str(&f_a).to_json_string()
        );
        let rep = parse_node_test_events(&root, &synth_stream);
        assert!(matches!(
            evaluate_required_cases(std::slice::from_ref(&req), &rep, 0),
            RequiredCaseProofOutcome::Unproven { ref reason } if reason.contains("synthetic_file_pass")
        ));

        // 3. Skipped target -> UNPROVEN(target_skipped).
        let skip_stream = ok_stream
            .replace(
                r#""name":"target","details":{"type":"test"},"line":5"#,
                r#""name":"target","details":{"type":"test"},"skip":true,"line":5"#,
            )
            .replace(r#""passed":1,"skipped":1"#, r#""passed":0,"skipped":2"#);
        let rep = parse_node_test_events(&root, &skip_stream);
        assert!(matches!(
            evaluate_required_cases(std::slice::from_ref(&req), &rep, 0),
            RequiredCaseProofOutcome::Unproven { ref reason } if reason.contains("target_skipped")
        ));

        // 4. TODO target -> UNPROVEN(target_todo).
        let todo_stream = ok_stream
            .replace(
                r#""name":"target","details":{"type":"test"},"line":5"#,
                r#""name":"target","details":{"type":"test"},"todo":"later","line":5"#,
            )
            .replace(
                r#""passed":1,"skipped":1,"todo":0"#,
                r#""passed":0,"skipped":1,"todo":1"#,
            );
        let rep = parse_node_test_events(&root, &todo_stream);
        assert!(matches!(
            evaluate_required_cases(std::slice::from_ref(&req), &rep, 0),
            RequiredCaseProofOutcome::Unproven { ref reason } if reason.contains("target_todo")
        ));

        // 5. Wrong file -> UNPROVEN(wrong_file).
        let wrong_file = ok_stream.replace(
            &JsonValue::str(&f_a).to_json_string(),
            &JsonValue::str(&f_b).to_json_string(),
        );
        let rep = parse_node_test_events(&root, &wrong_file);
        assert!(matches!(
            evaluate_required_cases(std::slice::from_ref(&req), &rep, 0),
            RequiredCaseProofOutcome::Unproven { ref reason } if reason.contains("wrong_file")
        ));

        // 6. Wrong suite -> UNPROVEN(wrong_suite).
        let wrong_suite = ok_stream.replace(r#""name":"S2""#, r#""name":"S_OTHER""#);
        let rep = parse_node_test_events(&root, &wrong_suite);
        assert!(matches!(
            evaluate_required_cases(std::slice::from_ref(&req), &rep, 0),
            RequiredCaseProofOutcome::Unproven { ref reason } if reason.contains("wrong_suite")
        ));

        // 7. Ambiguous duplicates -> UNPROVEN(ambiguous_duplicate_target).
        let dup_stream = ok_stream
            .replace(
                r#""name":"unrelated skip","details":{"type":"test"},"skip":true,"line":6"#,
                r#""name":"target","details":{"type":"test"},"line":6"#,
            )
            .replace(r#""passed":1,"skipped":1"#, r#""passed":2,"skipped":0"#);
        let rep = parse_node_test_events(&root, &dup_stream);
        assert!(matches!(
            evaluate_required_cases(std::slice::from_ref(&req), &rep, 0),
            RequiredCaseProofOutcome::Unproven { ref reason } if reason.contains("ambiguous_duplicate_target")
        ));

        // 8. Incomplete/truncated report -> UNPROVEN(incomplete_test_report).
        let truncated: String = ok_stream.lines().take(5).collect::<Vec<_>>().join("\n");
        let rep = parse_node_test_events(&root, &truncated);
        assert!(matches!(
            evaluate_required_cases(std::slice::from_ref(&req), &rep, 0),
            RequiredCaseProofOutcome::Unproven { ref reason } if reason.contains("incomplete_test_report")
        ));

        // 9. Failing required suite when target passes -> SuiteFailed.
        assert!(matches!(
            evaluate_required_cases(&[req], &parse_node_test_events(&root, &ok_stream), 1),
            RequiredCaseProofOutcome::SuiteFailed { .. }
        ));
    }

    #[test]
    fn sec_and_review_regressions_urls_utf8_nesting_segments_ndjson_and_hints() {
        // SEC-08: safe repo-relative segment enforcement
        for bad in [
            "file=tests/./a.test.js|case=x",
            "file=tests/a.test.js.|case=x",
            "file=tests/a.test.js:ads|case=x",
            "file=.git/hooks/pre.js|case=x",
        ] {
            assert!(
                RequiredTestCase::parse(bad).is_err(),
                "expected rejection for {bad}"
            );
        }

        // SEC-02 + F2: Unix & Windows file:/// URL handling; remote file://host and external file:/// rejected
        let unix_root = Path::new("/repo");
        assert_eq!(
            normalize_event_file(unix_root, "file:///repo/tests/a.js"),
            Some("tests/a.js".to_string())
        );
        assert_eq!(normalize_event_file(unix_root, "file:///tests/a.js"), None);
        assert_eq!(
            normalize_event_file(unix_root, "file://evilhost/tests/a.js"),
            None
        );
        assert_eq!(
            normalize_event_file(unix_root, "file:///repo/%2e%2e/etc/passwd"),
            None
        );
        if cfg!(windows) {
            assert_eq!(
                normalize_event_file(Path::new(r"C:\repo"), "file:///C:/repo/tests/a.js"),
                Some("tests/a.js".to_string())
            );
        }

        // SEC-06: multi-byte UTF-8 straddling root_prefix.len() must never panic
        let utf8_path = if cfg!(windows) {
            "C:/ééééééééé/tests/a.js"
        } else {
            "/ééééééééé/tests/a.js"
        };
        assert_eq!(normalize_event_file(&fake_root(), utf8_path), None);

        // SEC-03: excessive nesting fails closed without OOM
        let dos_line = r#"{"type":"test:start","data":{"nesting":1000000000,"name":"boom","file":"tests/a.js"}}"#;
        let rep_dos = parse_node_test_events(&fake_root(), dos_line);
        assert!(!rep_dos.complete);
        assert_eq!(
            rep_dos.incomplete_reason.as_deref(),
            Some("excessive_test_nesting")
        );

        // F6: NDJSON trailing summary with complete:false resets complete flag
        let ndjson_incomplete = concat!(
            r#"{"schema":"b3-test-results-v1","event":"case","file":"tests/a.js","case":"c1","status":"pass"}"#,
            "\n",
            r#"{"schema":"b3-test-results-v1","event":"summary","complete":true,"suite_failed":false}"#,
            "\n",
            r#"{"schema":"b3-test-results-v1","event":"summary","complete":false,"suite_failed":false}"#,
            "\n"
        );
        let rep_nd = parse_b3_test_results_v1(&fake_root(), ndjson_incomplete);
        assert!(
            !rep_nd.complete,
            "trailing complete:false must reset summary completeness"
        );

        // SEC-05 + F5: lossless shell-safe hint round-trips special chars without raw `;` or `'`
        let tricky = RequiredTestCase::parse(
            r#"{"file":"tests/a.js","suite":["A::B","C|D"],"case":"x; $(whoami) 'quoted' \"dq\""}"#,
        )
        .unwrap();
        let hint = tricky.cli_selector_hint_safe();
        assert!(!hint.contains(';'), "hint must not contain raw ';': {hint}");
        assert!(
            !hint.contains('\''),
            "hint must not contain raw single quote: {hint}"
        );
        assert_eq!(RequiredTestCase::parse(&hint).unwrap(), tricky);

        // SEC-02 + R2-2: percent-decoding spaces & UTF-8 in file:/// URLs; reject bad escapes & drive-relative
        let spaced_root = Path::new("/my repo");
        assert_eq!(
            normalize_event_file(spaced_root, "file:///my%20repo/tests/a%20b.test.mjs"),
            Some("tests/a b.test.mjs".to_string())
        );
        assert_eq!(
            normalize_event_file(unix_root, "file:///repo/tests/caf%C3%A9.test.mjs"),
            Some("tests/café.test.mjs".to_string())
        );
        // R3-1: multi-byte UTF-8 char straddling byte index 7 must never panic on file:// check
        assert_eq!(
            normalize_event_file(unix_root, "tests/é.test.mjs"),
            Some("tests/é.test.mjs".to_string())
        );
        for bad_url in [
            "file:///repo/tests/a%2",
            "file:///repo/tests/a%0a.js",
            "file:///repo/tests/a%7f.js",
            "file:///repo/tests/a%3a.js",
            "file:///C:rel/a.js",
            "C:rel/a.js",
        ] {
            assert_eq!(
                normalize_event_file(unix_root, bad_url),
                None,
                "expected rejection for {bad_url}"
            );
        }

        // SEC-05: PowerShell Unicode single-quote terminators escaped in hints
        let smart_q = RequiredTestCase::parse(
            "{\"file\":\"tests/a.js\",\"case\":\"smart \u{2018}quote\u{2019} \u{201A} \u{201B}\"}",
        )
        .unwrap();
        let smart_hint = smart_q.cli_selector_hint_safe();
        assert!(
            !smart_hint.contains('\u{2018}')
                && !smart_hint.contains('\u{2019}')
                && !smart_hint.contains('\u{201A}')
                && !smart_hint.contains('\u{201B}'),
            "PowerShell smart quotes must be escaped: {smart_hint}"
        );
        assert_eq!(RequiredTestCase::parse(&smart_hint).unwrap(), smart_q);

        // SEC-06: text length and suite depth caps enforced in selectors and reports
        let huge_case = "a".repeat(MAX_CASE_TEXT_BYTES + 1);
        assert!(RequiredTestCase::parse(&format!("file=tests/a.js|case={huge_case}")).is_err());
        let deep_suite = vec!["s"; MAX_TEST_NESTING + 1].join("::");
        assert!(
            RequiredTestCase::parse(&format!("file=tests/a.js|suite={deep_suite}|case=x")).is_err()
        );

        // R2-4: NDJSON case arriving AFTER summary(complete:true) invalidates summary completeness
        let ndjson_trailing_case = concat!(
            r#"{"schema":"b3-test-results-v1","event":"case","file":"tests/a.js","case":"c1","status":"pass"}"#,
            "\n",
            r#"{"schema":"b3-test-results-v1","event":"summary","complete":true,"suite_failed":false}"#,
            "\n",
            r#"{"schema":"b3-test-results-v1","event":"case","file":"tests/a.js","case":"c2","status":"pass"}"#,
            "\n"
        );
        let rep_trail = parse_b3_test_results_v1(&fake_root(), ndjson_trailing_case);
        assert!(
            !rep_trail.complete,
            "trailing case after summary(complete:true) must invalidate completeness"
        );

        // CL-F1: cli_selector() preserves suite segments starting/ending with ':' and '|' in file
        let colon_suite = RequiredTestCase::parse(
            r#"{"file":"tests/a.js","suite":["HTTP:","GET",":v2"],"case":"ok"}"#,
        )
        .unwrap();
        let colon_sel = colon_suite.cli_selector();
        assert!(
            colon_sel.starts_with('{'),
            "leading/trailing ':' in suite must serialize as JSON: {colon_sel}"
        );
        assert_eq!(RequiredTestCase::parse(&colon_sel).unwrap(), colon_suite);

        // CL-F3 + SEC-03: node-test-events resets terminal summary on trailing events & rejects bad field types
        let node_trailing = concat!(
            r#"{"type":"test:start","data":{"name":"c1","nesting":0,"file":"tests/a.js"}}"#,
            "\n",
            r#"{"type":"test:pass","data":{"name":"c1","nesting":0,"file":"tests/a.js"}}"#,
            "\n",
            r#"{"type":"test:summary","data":{"success":true,"counts":{"tests":1,"failed":0,"cancelled":0}}}"#,
            "\n",
            r#"{"type":"test:pass","data":{"name":"c2","nesting":0,"file":"tests/a.js"}}"#,
            "\n"
        );
        assert!(
            !parse_node_test_events(&fake_root(), node_trailing).complete,
            "trailing node:test event after root summary must invalidate completeness"
        );
        let node_bad_file = r#"{"type":"test:summary","data":{"file":123,"success":true}}"#;
        assert_eq!(
            parse_node_test_events(&fake_root(), node_bad_file)
                .incomplete_reason
                .as_deref(),
            Some("malformed_event_field")
        );
        let node_bad_skip = concat!(
            r#"{"type":"test:pass","data":{"name":"c1","nesting":0,"file":"tests/a.js","skip":1}}"#,
            "\n",
            r#"{"type":"test:summary","data":{"success":true}}"#
        );
        assert_eq!(
            parse_node_test_events(&fake_root(), node_bad_skip)
                .incomplete_reason
                .as_deref(),
            Some("malformed_event_field")
        );
        let b3_bad_syn = r#"{"schema":"b3-test-results-v1","complete":true,"cases":[{"file":"tests/a.js","case":"c1","status":"pass","synthetic":"yes"}]}"#;
        assert!(!parse_b3_test_results_v1(&fake_root(), b3_bad_syn).complete);
        let huge_runner = "r".repeat(MAX_CASE_TEXT_BYTES + 1);
        let b3_huge_runner = format!(
            r#"{{"schema":"b3-test-results-v1","runner":"{huge_runner}","complete":true,"cases":[]}}"#
        );
        assert_eq!(
            parse_b3_test_results_v1(&fake_root(), &b3_huge_runner)
                .incomplete_reason
                .as_deref(),
            Some("invalid_runner_name")
        );

        // SEC-01: oversized case name in node:test events fails closed instead of unbounded allocation
        let huge_name = "x".repeat(MAX_CASE_TEXT_BYTES + 1);
        let node_huge_name = format!(
            r#"{{"type":"test:start","data":{{"name":"{huge_name}","nesting":0,"file":"tests/a.js"}}}}"#
        );
        assert_eq!(
            parse_node_test_events(&fake_root(), &node_huge_name)
                .incomplete_reason
                .as_deref(),
            Some("excessive_case_name_length")
        );

        // F1 + CL-F2: macOS /private/var alias and Unix symlinked parent root normalize cleanly
        assert_eq!(
            crate::fs::collapse_macos_private_prefix("/private/var/folders/x/repo/tests/a.js"),
            "/var/folders/x/repo/tests/a.js"
        );
        #[cfg(unix)]
        {
            let tmp = crate::guard::test_support::TempDirGuard::new("v292-sym-root");
            let real_repo = tmp.path.join("real-repo");
            let tests_dir = real_repo.join("tests");
            std::fs::create_dir_all(&tests_dir).unwrap();
            let real_file = tests_dir.join("a.test.mjs");
            std::fs::write(&real_file, "").unwrap();
            let link_repo = tmp.path.join("link-repo");
            std::os::unix::fs::symlink(&real_repo, &link_repo).unwrap();
            assert_eq!(
                normalize_event_file(&link_repo, &real_file.to_string_lossy()),
                Some("tests/a.test.mjs".to_string())
            );
        }
    }

    #[test]
    fn v292_r3_1_reconciles_per_file_summary_by_entry_file_preserving_source_file() {
        let root = fake_root();
        let entry = abs_file("tests/entry.test.mjs");
        let helper = abs_file("tests/helper.mjs");
        let stream = format!(
            concat!(
                "{{\"type\":\"test:start\",\"data\":{{\"nesting\":0,\"name\":\"Outer\",\"file\":{entry},\"entryFile\":{entry}}}}}\n",
                "{{\"type\":\"test:start\",\"data\":{{\"nesting\":1,\"name\":\"helper_case\",\"file\":{helper},\"entryFile\":{entry}}}}}\n",
                "{{\"type\":\"test:pass\",\"data\":{{\"nesting\":1,\"name\":\"helper_case\",\"details\":{{\"type\":\"test\"}},\"file\":{helper},\"entryFile\":{entry}}}}}\n",
                "{{\"type\":\"test:pass\",\"data\":{{\"nesting\":0,\"name\":\"Outer\",\"details\":{{\"type\":\"suite\"}},\"file\":{entry},\"entryFile\":{entry}}}}}\n",
                "{{\"type\":\"test:summary\",\"data\":{{\"success\":true,\"counts\":{{\"tests\":1,\"failed\":0,\"passed\":1,\"skipped\":0,\"todo\":0,\"cancelled\":0}},\"file\":{entry}}}}}\n",
                "{{\"type\":\"test:summary\",\"data\":{{\"success\":true,\"counts\":{{\"tests\":1,\"failed\":0,\"passed\":1,\"skipped\":0,\"todo\":0,\"cancelled\":0}}}}}}\n"
            ),
            entry = JsonValue::str(&entry).to_json_string(),
            helper = JsonValue::str(&helper).to_json_string(),
        );
        let rep = parse_node_test_events(&root, &stream);
        assert!(
            rep.complete,
            "unexpected incomplete: {:?}",
            rep.incomplete_reason
        );
        assert_eq!(rep.total_real_tests, 1);

        let helper_req =
            RequiredTestCase::parse("file=tests/helper.mjs|suite=Outer|case=helper_case").unwrap();
        assert!(matches!(
            evaluate_required_cases(std::slice::from_ref(&helper_req), &rep, 0),
            RequiredCaseProofOutcome::Proven { .. }
        ));

        let entry_req =
            RequiredTestCase::parse("file=tests/entry.test.mjs|suite=Outer|case=helper_case")
                .unwrap();
        assert!(matches!(
            evaluate_required_cases(std::slice::from_ref(&entry_req), &rep, 0),
            RequiredCaseProofOutcome::Unproven { ref reason } if reason.contains("wrong_file")
        ));

        for bad_count in [0, 2] {
            let bad = stream.replace(
                &format!(
                    r#""counts":{{"tests":1,"failed":0,"passed":1,"skipped":0,"todo":0,"cancelled":0}},"file":{}"#,
                    JsonValue::str(&entry).to_json_string()
                ),
                &format!(
                    r#""counts":{{"tests":{bad_count},"failed":0,"passed":{bad_count},"skipped":0,"todo":0,"cancelled":0}},"file":{}"#,
                    JsonValue::str(&entry).to_json_string()
                ),
            );
            let bad_rep = parse_node_test_events(&root, &bad);
            assert!(!bad_rep.complete);
            assert_eq!(
                bad_rep.incomplete_reason.as_deref(),
                Some("contradictory_summary_counts")
            );
        }

        let bad_entry = r#"{"type":"test:start","data":{"nesting":0,"name":"x","file":"tests/helper.mjs","entryFile":123}}"#;
        assert_eq!(
            parse_node_test_events(&root, bad_entry)
                .incomplete_reason
                .as_deref(),
            Some("malformed_event_field")
        );
    }
}
