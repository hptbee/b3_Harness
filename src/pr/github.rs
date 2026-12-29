use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::error::{fail, B3Error};
use crate::fs::{is_reparse_or_symlink_meta, sha256_bytes_hex};
use crate::git::run_git;
use crate::json::{parse_json_strict, JsonValue};
use crate::pr::{PrGithubAction, PrGithubFlags};

pub(crate) type ResolveProofArtifactFn = fn(&Path, &str) -> Option<String>;
pub(crate) type VerifyCheckFn = fn(&Path, &str, &str, &str, &str) -> Result<(String, i32), B3Error>;

/// Guard callbacks injected by `crate::lib` so `pr::github` remains decoupled.
#[derive(Clone, Copy)]
pub(crate) struct PrGuardOps {
    pub resolve_proof_artifact: ResolveProofArtifactFn,
    pub verify_check: VerifyCheckFn,
}
use crate::pr::gh_exec::{
    exec_gh, needs_bash_for_gh, resolve_bash_binary, resolve_gh_binary, validate_pr_number,
    validate_repo_slug,
};
use crate::pr::state::{
    append_state_record, append_state_records, assert_mutation_owner_allowed,
    get_unresolved_pending_records, pr_emit, pr_fail, read_safe_input_file, read_state_records,
    resolve_canonical_state_path, resolve_git_context, unique_hex_token, validate_raw_path_syntax,
    validate_safe_path, with_state_lock, PrExit, EXIT_BLOCKED, EXIT_ERROR, EXIT_OK, MAX_FILE_BYTES,
};

const MAX_BODY_CHARS: usize = 65_536;
const DEFAULT_MAX_PAGES: u64 = 20;
const MAX_ALLOWED_PAGES: u64 = 100;

const UNTRUSTED_START: &str = "BEGIN_UNTRUSTED_PR_DATA";
const UNTRUSTED_END: &str = "END_UNTRUSTED_PR_DATA";

fn truncate_chars(s: &str, max_chars: usize) -> String {
    s.chars().take(max_chars).collect()
}

fn replace_ascii_case_insensitive(input: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() || input.len() < needle.len() {
        return input.to_string();
    }
    let in_bytes = input.as_bytes();
    let n_bytes = needle.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < in_bytes.len() {
        if i + n_bytes.len() <= in_bytes.len()
            && in_bytes[i..i + n_bytes.len()].eq_ignore_ascii_case(n_bytes)
        {
            out.push_str(replacement);
            i += n_bytes.len();
        } else {
            let ch = input[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

pub(crate) fn sanitize_untrusted_text(val: &str) -> String {
    let cleaned = crate::fs::strip_unsafe_control_chars(val);
    let step1 = replace_ascii_case_insensitive(
        &cleaned,
        "BEGIN_UNTRUSTED_PR_DATA",
        "BEGIN-UNTRUSTED-PR-DATA-ESCAPED",
    );
    replace_ascii_case_insensitive(
        &step1,
        "END_UNTRUSTED_PR_DATA",
        "END-UNTRUSTED-PR-DATA-ESCAPED",
    )
}

fn sanitize_untrusted_url(val: &str) -> String {
    let single_line: String = val
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '\t'))
        .collect();
    sanitize_untrusted_text(single_line.trim())
        .trim()
        .to_string()
}

fn frame_untrusted_text(val: &str) -> String {
    format!(
        "{UNTRUSTED_START}\n{}\n{UNTRUSTED_END}",
        sanitize_untrusted_text(val)
    )
}

fn normalize_text(s: &str) -> String {
    s.replace("\r\n", "\n").trim().to_string()
}

fn scan_b3_markers(s: &str) -> Vec<(usize, usize, String, String)> {
    let mut hits = Vec::new();
    let bytes = s.as_bytes();
    let mut pos = 0usize;
    while let Some(rel_start) = s[pos..].find("<!--") {
        let start = pos + rel_start;
        let mut p = start + 4;
        while p < bytes.len() && bytes[p].is_ascii_whitespace() {
            p += 1;
        }
        if bytes[p..].starts_with(b"pr-key:") {
            p += b"pr-key:".len();
        } else {
            pos = start + 4;
            continue;
        }
        let key_start = p;
        while p < bytes.len()
            && p - key_start < 80
            && (bytes[p].is_ascii_alphanumeric() || matches!(bytes[p], b'.' | b'_' | b':' | b'-'))
        {
            p += 1;
        }
        let key_len = p - key_start;
        if key_len < 4 {
            pos = start + 4;
            continue;
        }
        let key = s[key_start..p].to_string();
        let mut op_hash = String::new();
        if bytes[p..].starts_with(b";op=") {
            let op_start = p + 4;
            if op_start + 16 > bytes.len()
                || !bytes[op_start..op_start + 16]
                    .iter()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            {
                pos = start + 4;
                continue;
            }
            op_hash = s[op_start..op_start + 16].to_string();
            p = op_start + 16;
        }
        while p < bytes.len() && bytes[p].is_ascii_whitespace() {
            p += 1;
        }
        if !bytes[p..].starts_with(b"-->") {
            pos = start + 4;
            continue;
        }
        let end = p + 3;
        hits.push((start, end, key, op_hash));
        pos = end;
    }
    hits
}

fn strip_markers(s: &str) -> String {
    let mut cur = s.to_string();
    loop {
        let hits = scan_b3_markers(&cur);
        if hits.is_empty() {
            break;
        }
        let mut stripped = String::with_capacity(cur.len());
        let mut cursor = 0usize;
        for (start, end, _, _) in hits {
            if start > cursor {
                stripped.push_str(&cur[cursor..start]);
            }
            cursor = end;
        }
        if cursor < cur.len() {
            stripped.push_str(&cur[cursor..]);
        }
        if stripped.len() >= cur.len() {
            break;
        }
        cur = stripped;
    }
    normalize_text(&cur)
}

fn append_marker(body: &str, marker: &str) -> String {
    let cleaned = strip_markers(body);
    if cleaned.is_empty() {
        marker.to_string()
    } else {
        format!("{cleaned}\n\n{marker}")
    }
}

fn sha256_utf8_hex(s: &str) -> String {
    sha256_bytes_hex(s.as_bytes())
}

fn err_simple(status: &str, message: impl Into<String>) -> PrExit {
    pr_fail(status, message, EXIT_ERROR, Vec::new())
}

fn err_blocked_before_write(
    status: &str,
    message: impl Into<String>,
    mut extra: Vec<(String, JsonValue)>,
) -> PrExit {
    let mut base = vec![
        (
            "outcome".to_string(),
            JsonValue::str("blocked_before_write"),
        ),
        ("mutated".to_string(), JsonValue::Bool(false)),
    ];
    base.append(&mut extra);
    pr_fail(status, message, EXIT_BLOCKED, base)
}

#[derive(Debug, Clone)]
struct RepoSlug {
    owner: String,
    name: String,
    full: String,
}

fn validate_repo_flag(raw: Option<&str>) -> Result<RepoSlug, PrExit> {
    let val = raw.unwrap_or("");
    match validate_repo_slug(val) {
        Ok((owner, name, full)) => Ok(RepoSlug { owner, name, full }),
        Err("invalid_repo_segments") => {
            Err(err_simple("PR_INVALID_ARGS", "Invalid --repo segments"))
        }
        Err(_) => Err(err_simple(
            "PR_INVALID_ARGS",
            "Invalid --repo (expected owner/repo)",
        )),
    }
}

fn validate_pr_flag(raw: Option<&str>) -> Result<u64, PrExit> {
    let val = raw.unwrap_or("");
    validate_pr_number(val).map(|(n, _)| n).map_err(|_| {
        err_simple(
            "PR_INVALID_ARGS",
            "Invalid --pr (expected positive integer)",
        )
    })
}

fn validate_sha_flag(raw: Option<&str>, flag_name: &str) -> Result<String, PrExit> {
    let s = raw.unwrap_or("");
    if s.len() != 40 || crate::fs::has_control_chars(s) || !s.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            format!("Invalid {flag_name} (expected 40-hex commit SHA)"),
        ));
    }
    Ok(s.to_ascii_lowercase())
}

fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && !crate::fs::has_control_chars(id)
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'=' | b'-'))
}

fn validate_id_flag(raw: Option<&str>, flag_name: &str) -> Result<String, PrExit> {
    let id = raw.unwrap_or("");
    if !is_valid_id(id) {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            format!("Invalid {flag_name}"),
        ));
    }
    Ok(id.to_string())
}

fn validate_key_flag(raw: Option<&str>) -> Result<String, PrExit> {
    let Some(key) = raw else {
        return Ok(String::new());
    };
    if !(4..=80).contains(&key.len())
        || crate::fs::has_control_chars(key)
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
    {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            "Invalid --idempotency-key (expected 4-80 chars of [A-Za-z0-9._:-])",
        ));
    }
    Ok(key.to_string())
}

fn validate_max_pages_flag(raw: Option<&str>) -> Result<u64, PrExit> {
    let Some(val) = raw else {
        return Ok(DEFAULT_MAX_PAGES);
    };
    let (num, _) = validate_pr_number(val)
        .map_err(|_| err_simple("PR_INVALID_ARGS", "Invalid --max-pages"))?;
    if !(1..=MAX_ALLOWED_PAGES).contains(&num) {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            format!("--max-pages must be between 1 and {MAX_ALLOWED_PAGES}"),
        ));
    }
    Ok(num)
}

fn validate_rel_path(p: &str, label: &str) -> Result<String, PrExit> {
    if p.is_empty()
        || crate::fs::has_control_chars(p)
        || p.starts_with('/')
        || p.contains('\\')
        || p.split('/').any(|seg| seg == "..")
    {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            format!("Invalid relative path in {label}"),
        ));
    }
    Ok(p.to_string())
}

fn is_safe_gh_arg(a: &str) -> bool {
    !a.is_empty()
        && a.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(b, b'_' | b'.' | b'/' | b':' | b'?' | b'=' | b'&' | b'-')
        })
}

enum GhResponse {
    NotFound,
    Data(Option<JsonValue>),
}

fn invoke_gh(
    args: &[String],
    stdin_str: Option<&str>,
    allow_not_found: bool,
) -> Result<GhResponse, PrExit> {
    for a in args {
        if !is_safe_gh_arg(a) {
            return Err(err_simple(
                "PR_INVALID_ARGS",
                format!("Unsafe gh argument rejected: {a}"),
            ));
        }
    }
    let env_gh = std::env::var("B3_GH_BIN").unwrap_or_default();
    if !env_gh.is_empty() && (crate::fs::has_control_chars(&env_gh) || env_gh.contains('"')) {
        return Err(err_simple(
            "PR_API_ERROR",
            "Unsafe path for gh CLI rejected",
        ));
    }
    let Some(gh_bin) = resolve_gh_binary("") else {
        return Err(err_simple("PR_API_ERROR", "gh CLI not found in PATH"));
    };
    let bash_bin = if needs_bash_for_gh(&gh_bin) {
        resolve_bash_binary("")
    } else {
        None
    };
    let res = exec_gh(
        args,
        &gh_bin,
        bash_bin.as_deref(),
        stdin_str.map(str::as_bytes),
        Some(60_000),
    );
    if !res.ok {
        let msg = match res.reason {
            "unsafe_gh_path" => "Unsafe path for gh CLI rejected".to_string(),
            "unsafe_gh_arg" => {
                return Err(err_simple("PR_INVALID_ARGS", "Unsafe gh argument rejected"));
            }
            "timeout" => "gh CLI timed out".to_string(),
            other => format!("Failed to invoke gh: {other}"),
        };
        return Err(err_simple("PR_API_ERROR", msg));
    }
    let stdout = res.stdout.trim();
    let stderr = res.stderr.trim();
    if res.status != Some(0) {
        let combined = format!("{stderr}\n{stdout}");
        if allow_not_found && crate::pr::verify::contains_http_status(&combined, "404") {
            return Ok(GhResponse::NotFound);
        }
        let code_disp = res
            .status
            .map_or_else(|| "null".to_string(), |c| c.to_string());
        let snippet_src = if !stderr.is_empty() { stderr } else { stdout };
        let snippet = truncate_chars(&sanitize_untrusted_text(snippet_src), 300);
        return Err(err_simple(
            "PR_API_ERROR",
            format!("gh api failed (exit {code_disp}): {snippet}"),
        ));
    }
    if stdout.is_empty() {
        return Ok(GhResponse::Data(None));
    }
    let parsed = parse_json_strict(stdout)
        .map_err(|_| err_simple("PR_API_ERROR", "gh api returned non-JSON output"))?;
    Ok(GhResponse::Data(Some(parsed)))
}

fn gh_graphql(query: &str, variables: JsonValue) -> Result<JsonValue, PrExit> {
    let payload = JsonValue::Object(vec![
        ("query".to_string(), JsonValue::str(query)),
        ("variables".to_string(), variables),
    ])
    .to_json_string();
    let args = vec![
        "api".to_string(),
        "graphql".to_string(),
        "--input".to_string(),
        "-".to_string(),
    ];
    let resp = invoke_gh(&args, Some(&payload), false)?;
    let GhResponse::Data(Some(data)) = resp else {
        return Err(err_simple("PR_API_ERROR", "Empty GraphQL response"));
    };
    if !data.is_object() {
        return Err(err_simple("PR_API_ERROR", "Empty GraphQL response"));
    }
    if let Some(errs) = data.get("errors").and_then(JsonValue::as_array) {
        if !errs.is_empty() {
            let joined: Vec<String> = errs
                .iter()
                .map(|e| {
                    e.get("message")
                        .and_then(JsonValue::as_str)
                        .unwrap_or("GraphQL error")
                        .to_string()
                })
                .collect();
            let snippet = truncate_chars(&sanitize_untrusted_text(&joined.join("; ")), 300);
            return Err(err_simple(
                "PR_API_ERROR",
                format!("GraphQL error: {snippet}"),
            ));
        }
    }
    let Some(inner) = data.get("data") else {
        return Err(err_simple(
            "PR_API_ERROR",
            "Missing data in GraphQL response",
        ));
    };
    if matches!(inner, JsonValue::Null) {
        return Err(err_simple(
            "PR_API_ERROR",
            "Missing data in GraphQL response",
        ));
    }
    Ok(inner.clone())
}

fn gh_rest_get(endpoint: &str, allow_not_found: bool) -> Result<GhResponse, PrExit> {
    let args = vec!["api".to_string(), endpoint.to_string()];
    invoke_gh(&args, None, allow_not_found)
}

fn gh_rest_post(endpoint: &str, body_obj: &JsonValue) -> Result<Option<JsonValue>, PrExit> {
    let args = vec![
        "api".to_string(),
        endpoint.to_string(),
        "--method".to_string(),
        "POST".to_string(),
        "--input".to_string(),
        "-".to_string(),
    ];
    match invoke_gh(&args, Some(&body_obj.to_json_string()), false)? {
        GhResponse::NotFound => Ok(None),
        GhResponse::Data(v) => Ok(v),
    }
}

fn fetch_rest_paginated(endpoint_base: &str, max_pages: u64) -> Result<Vec<JsonValue>, PrExit> {
    let mut items = Vec::new();
    let sep = if endpoint_base.contains('?') {
        '&'
    } else {
        '?'
    };
    for page in 1..=max_pages {
        let ep = format!("{endpoint_base}{sep}per_page=100&page={page}");
        let GhResponse::Data(Some(data)) = gh_rest_get(&ep, false)? else {
            return Err(err_simple(
                "PR_API_ERROR",
                format!("Expected array from {endpoint_base}"),
            ));
        };
        let Some(arr) = data.as_array() else {
            return Err(err_simple(
                "PR_API_ERROR",
                format!("Expected array from {endpoint_base}"),
            ));
        };
        let count = arr.len();
        items.extend(arr.iter().cloned());
        if count < 100 {
            return Ok(items);
        }
    }
    Err(err_blocked_before_write(
        "PR_PAGINATION_INCOMPLETE",
        format!("Pagination reached --max-pages ({max_pages}) on {endpoint_base}"),
        Vec::new(),
    ))
}

/// Get a commit has a separate default 300-file threshold; explicit per_page
/// supports at most 100 and GitHub exposes at most 3000 changed files in total.
/// We need positive evidence of every requested path, not the entire diff.
/// Validate each observed page before accepting that evidence and never infer
/// omitted paths from a short, empty, inconsistent or capped response.
fn verify_remote_commit_paths(
    repo_full: &str,
    fix_commit: &str,
    paths: &[String],
    max_pages: u64,
) -> Result<(), PrExit> {
    const FILES_PER_PAGE: usize = 100;
    const MAX_COMMIT_PAGES: u64 = 30;
    let incomplete = |reason: &str| {
        err_blocked_before_write(
            "PR_VERIFY_REQUIRED",
            format!("Remote fix commit {fix_commit} has incomplete or inconsistent file evidence: {reason}"),
            Vec::new(),
        )
    };
    let mut filenames = BTreeSet::new();
    let mut touched = BTreeSet::new();
    for page in 1..=max_pages.min(MAX_COMMIT_PAGES) {
        let endpoint =
            format!("repos/{repo_full}/commits/{fix_commit}?per_page={FILES_PER_PAGE}&page={page}");
        let GhResponse::Data(Some(data)) = gh_rest_get(&endpoint, true)? else {
            break;
        };
        if data.get("sha").and_then(JsonValue::as_str) != Some(fix_commit) {
            return Err(incomplete("commit SHA mismatch"));
        }
        let Some(files) = data.get("files").and_then(JsonValue::as_array) else {
            return Err(incomplete("missing or invalid files array"));
        };
        if files.len() > FILES_PER_PAGE {
            return Err(incomplete("oversized page"));
        }
        for file in files {
            let Some(name) = file
                .get("filename")
                .and_then(JsonValue::as_str)
                .filter(|s| !s.is_empty())
            else {
                return Err(incomplete("missing or invalid filename"));
            };
            // A current filename is unique across the commit's paginated diff.
            // Previous names can overlap current names (e.g. rename chains).
            if !filenames.insert(name.to_string()) {
                return Err(incomplete("duplicate filename across file records"));
            }
            // GitHub's diff-entry schema requires status. Unchanged entries
            // are valid records but are not evidence that a path changed.
            let status = file.get("status").and_then(JsonValue::as_str);
            match status {
                Some(
                    "added" | "removed" | "modified" | "renamed" | "copied" | "changed"
                    | "unchanged",
                ) => {}
                _ => return Err(incomplete("missing or invalid change status")),
            }
            match (status, file.get("previous_filename")) {
                (Some("renamed"), None) => {
                    return Err(incomplete("renamed record lacks previous_filename"));
                }
                (Some("renamed" | "copied"), Some(previous)) => {
                    let Some(previous) = previous.as_str().filter(|s| !s.is_empty() && *s != name)
                    else {
                        return Err(incomplete("invalid previous_filename"));
                    };
                    // A copy changes its destination, not its source.
                    if status == Some("renamed") {
                        touched.insert(previous.to_string());
                    }
                }
                (_, Some(_)) => {
                    return Err(incomplete(
                        "previous_filename without rename or copy status",
                    ))
                }
                (_, None) => {}
            }
            if status != Some("unchanged") {
                touched.insert(name.to_string());
            }
        }
        if paths.iter().all(|p| touched.contains(p)) {
            return Ok(());
        }
        if files.len() < FILES_PER_PAGE {
            break;
        }
    }
    Err(err_blocked_before_write(
        "PR_VERIFY_REQUIRED",
        format!(
            "Could not verify that remote fix commit {fix_commit} modifies all required paths ({})",
            paths.join(", ")
        ),
        Vec::new(),
    ))
}

#[derive(Debug, Clone)]
struct PrHeader {
    viewer: String,
    state: String,
    head_sha: String,
}

fn fetch_pr_header(owner: &str, repo: &str, pr_number: u64) -> Result<PrHeader, PrExit> {
    let query = "query($owner: String!, $repo: String!, $pr: Int!) {
    viewer { login }
    repository(owner: $owner, name: $repo) { pullRequest(number: $pr) { number state headRefOid } }
  }";
    let vars = JsonValue::obj(vec![
        ("owner".to_string(), JsonValue::str(owner)),
        ("repo".to_string(), JsonValue::str(repo)),
        ("pr".to_string(), JsonValue::num_u64(pr_number)),
    ]);
    let data = gh_graphql(query, vars)?;
    parse_pr_header(&data, owner, repo, pr_number)
}

fn parse_pr_header(
    data: &JsonValue,
    owner: &str,
    repo: &str,
    pr_number: u64,
) -> Result<PrHeader, PrExit> {
    let viewer = data
        .get("viewer")
        .and_then(|v| v.get("login"))
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .to_string();
    let pr = data
        .get("repository")
        .and_then(|r| r.get("pullRequest"))
        .filter(|v| !matches!(v, JsonValue::Null));
    let Some(pr_val) = pr else {
        return Err(err_simple(
            "PR_TARGET_MISMATCH",
            format!("Pull request {owner}/{repo}#{pr_number} not found"),
        ));
    };
    if viewer.is_empty() {
        return Err(err_simple(
            "PR_API_ERROR",
            "Unable to resolve authenticated viewer.login",
        ));
    }
    let state = pr_val
        .get("state")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .to_string();
    let head_sha = pr_val
        .get("headRefOid")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    Ok(PrHeader {
        viewer,
        state,
        head_sha,
    })
}

fn read_feedback_snapshot<'a>(
    pr: Option<&'a JsonValue>,
    expected: Option<(&str, &str)>,
) -> Result<(&'a str, &'a str), PrExit> {
    let head = pr
        .and_then(|p| p.get("headRefOid"))
        .and_then(JsonValue::as_str)
        .unwrap_or("");
    let state = pr
        .and_then(|p| p.get("state"))
        .and_then(JsonValue::as_str)
        .unwrap_or("");
    check_feedback_snapshot((head, state), expected)?;
    Ok((head, state))
}

fn check_feedback_snapshot(
    (head, state): (&str, &str),
    expected: Option<(&str, &str)>,
) -> Result<(), PrExit> {
    let valid_head = head.len() == 40 && head.bytes().all(|byte| byte.is_ascii_hexdigit());
    if !valid_head || !matches!(state, "OPEN" | "CLOSED" | "MERGED") {
        return Err(err_simple(
            "PR_API_ERROR",
            "Missing or invalid remote PR HEAD or state",
        ));
    }
    if let Some((expected_head, expected_state)) = expected {
        if !head.eq_ignore_ascii_case(expected_head) {
            return Err(err_blocked_before_write(
                "PR_STALE_HEAD",
                "Remote PR HEAD changed during feedback discovery; re-fetch affected inputs",
                vec![
                    ("remote_head".to_string(), JsonValue::str(head)),
                    ("expected_head".to_string(), JsonValue::str(expected_head)),
                ],
            ));
        }
        if state != expected_state {
            return Err(err_simple(
                "PR_STALE_STATE",
                "Remote PR state changed during feedback discovery; re-fetch affected inputs",
            ));
        }
    }
    Ok(())
}

fn recheck_feedback_snapshot(
    repo: &RepoSlug,
    pr_number: u64,
    expected: (&str, &str),
) -> Result<(), PrExit> {
    let header = fetch_pr_header(&repo.owner, &repo.name, pr_number)?;
    check_feedback_snapshot((&header.head_sha, &header.state), Some(expected))
}

fn assert_open_and_fresh_head(header: &PrHeader, expected_head: &str) -> Result<(), PrExit> {
    if header.state != "OPEN" {
        return Err(err_blocked_before_write(
            "PR_NOT_OPEN",
            format!("Pull request state is {}; expected OPEN", header.state),
            vec![("state".to_string(), JsonValue::str(&header.state))],
        ));
    }
    if header.head_sha != expected_head {
        return Err(err_blocked_before_write(
            "PR_STALE_HEAD",
            format!(
                "Remote PR HEAD ({}) does not match expected ({expected_head})",
                header.head_sha
            ),
            vec![
                ("remote_head".to_string(), JsonValue::str(&header.head_sha)),
                ("expected_head".to_string(), JsonValue::str(expected_head)),
            ],
        ));
    }
    Ok(())
}

#[derive(Debug, Clone)]
struct ThreadComment {
    id: String,
    author: Option<String>,
    body: Option<String>,
    updated_at: Option<String>,
}

impl ThreadComment {
    fn from_json(comment: &JsonValue, include_body: bool) -> Self {
        Self {
            id: comment
                .get("id")
                .and_then(JsonValue::to_text_string)
                .unwrap_or_default(),
            author: comment
                .get("author")
                .and_then(|a| a.get("login"))
                .and_then(JsonValue::as_str)
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string),
            body: if include_body {
                comment
                    .get("body")
                    .and_then(JsonValue::as_str)
                    .map(str::to_string)
            } else {
                None
            },
            updated_at: comment
                .get("updatedAt")
                .and_then(JsonValue::as_str)
                .map(str::to_string),
        }
    }
}

#[derive(Debug, Clone)]
struct ReviewThread {
    id: String,
    is_resolved: bool,
    is_outdated: bool,
    path: String,
    line: Option<i64>,
    total_count: i64,
    has_more_nested_comments: bool,
    comments: Vec<ThreadComment>,
}

fn paginate_nested_thread_comments(
    thread_id: &str,
    initial_conn: Option<&JsonValue>,
    max_pages: u64,
    snapshot: Option<(&str, &str)>,
) -> Result<Vec<JsonValue>, PrExit> {
    let (pr_fields, edit_field) = if snapshot.is_some() {
        ("id pullRequest { headRefOid state }", "updatedAt")
    } else {
        ("", "")
    };
    let query = format!(
        "query($threadId: ID!, $cursor: String) {{
    node(id: $threadId) {{ ... on PullRequestReviewThread {{ {pr_fields} comments(first: 100, after: $cursor) {{ pageInfo {{ hasNextPage endCursor }} nodes {{ id author {{ login }} body {edit_field} }} }} }} }}
  }}"
    );
    if snapshot.is_some()
        && initial_conn
            .and_then(|c| c.get("nodes"))
            .and_then(JsonValue::as_array)
            .is_none()
    {
        return Err(err_simple(
            "PR_API_ERROR",
            format!("Missing comments for thread {thread_id}"),
        ));
    }
    let mut comments: Vec<JsonValue> = initial_conn
        .and_then(|c| c.get("nodes"))
        .and_then(JsonValue::as_array)
        .map(|s| s.to_vec())
        .unwrap_or_default();
    let initial_has_next = initial_conn
        .and_then(|c| c.get("pageInfo"))
        .and_then(|p| p.get("hasNextPage"))
        .and_then(JsonValue::as_bool);
    if snapshot.is_some() && initial_has_next.is_none() {
        return Err(err_simple(
            "PR_API_ERROR",
            format!("Missing comment pagination for thread {thread_id}"),
        ));
    }
    let mut has_next = initial_has_next.unwrap_or(false);
    let mut end_cursor = initial_conn
        .and_then(|c| c.get("pageInfo"))
        .and_then(|p| p.get("endCursor"))
        .and_then(JsonValue::as_str)
        .map(str::to_string);

    let strict_total = if snapshot.is_some() {
        Some(
            initial_conn
                .and_then(|c| c.get("totalCount"))
                .and_then(JsonValue::as_i64)
                .and_then(|count| usize::try_from(count).ok())
                .ok_or_else(|| {
                    err_simple(
                        "PR_API_ERROR",
                        format!("Missing or invalid comment count for thread {thread_id}"),
                    )
                })?,
        )
    } else {
        None
    };
    let mut seen_cursors = BTreeSet::new();
    let mut page = 1u64;
    loop {
        if let Some(total) = strict_total {
            if comments.len() > total || has_next != (comments.len() < total) {
                return Err(err_simple(
                    "PR_API_ERROR",
                    format!("Incomplete comments for thread {thread_id}"),
                ));
            }
        }
        if !has_next {
            break;
        }
        if page >= max_pages {
            return Err(err_blocked_before_write(
                "PR_PAGINATION_INCOMPLETE",
                format!(
                    "Nested comment pagination reached --max-pages ({max_pages}) on thread {thread_id}"
                ),
                Vec::new(),
            ));
        }
        let Some(cursor) = end_cursor
            .as_deref()
            .filter(|cursor| !cursor.trim().is_empty())
        else {
            return Err(err_simple(
                "PR_API_ERROR",
                format!("Missing pagination cursor for thread {thread_id}"),
            ));
        };
        if snapshot.is_some() && !seen_cursors.insert(cursor.to_string()) {
            return Err(err_simple(
                "PR_API_ERROR",
                format!("Repeated pagination cursor for thread {thread_id}"),
            ));
        }
        let vars = JsonValue::obj(vec![
            ("threadId".to_string(), JsonValue::str(thread_id)),
            ("cursor".to_string(), JsonValue::str(cursor)),
        ]);
        let data = gh_graphql(&query, vars)?;
        let node = data.get("node");
        if snapshot.is_some() {
            if node.and_then(|n| n.get("id")).and_then(JsonValue::as_str) != Some(thread_id) {
                return Err(err_simple(
                    "PR_API_ERROR",
                    format!("Nested comment page did not identify thread {thread_id}"),
                ));
            }
            read_feedback_snapshot(node.and_then(|n| n.get("pullRequest")), snapshot)?;
        }
        let n_conn = node.and_then(|n| n.get("comments")).ok_or_else(|| {
            err_simple(
                "PR_API_ERROR",
                format!("Unexpected nested comment response for thread {thread_id}"),
            )
        })?;
        let Some(nodes) = n_conn.get("nodes").and_then(JsonValue::as_array) else {
            return Err(err_simple(
                "PR_API_ERROR",
                format!("Unexpected nested comment response for thread {thread_id}"),
            ));
        };
        if snapshot.is_some() && nodes.is_empty() {
            return Err(err_simple(
                "PR_API_ERROR",
                format!("Empty nested comment page for thread {thread_id}"),
            ));
        }
        comments.extend(nodes.iter().cloned());
        let next_page = n_conn
            .get("pageInfo")
            .and_then(|p| p.get("hasNextPage"))
            .and_then(JsonValue::as_bool);
        if snapshot.is_some() && next_page.is_none() {
            return Err(err_simple(
                "PR_API_ERROR",
                format!("Missing comment pagination for thread {thread_id}"),
            ));
        }
        has_next = next_page.unwrap_or(false);
        end_cursor = n_conn
            .get("pageInfo")
            .and_then(|p| p.get("endCursor"))
            .and_then(JsonValue::as_str)
            .map(str::to_string);
        page += 1;
    }
    if snapshot.is_some() {
        let mut seen = BTreeSet::new();
        if !comments.iter().all(|c| {
            c.get("body").and_then(JsonValue::as_str).is_some()
                && c.get("id")
                    .and_then(JsonValue::as_str)
                    .is_some_and(|id| !id.trim().is_empty() && seen.insert(id))
        }) {
            return Err(err_simple(
                "PR_API_ERROR",
                format!("Incomplete comments for thread {thread_id}"),
            ));
        }
    }
    Ok(comments)
}

fn fetch_single_review_thread(
    repo_full: &str,
    pr_number: u64,
    thread_id: &str,
    max_pages: u64,
    include_comments: bool,
    snapshot: Option<(&str, &str)>,
) -> Result<Option<ReviewThread>, PrExit> {
    let c_block = if include_comments {
        "comments(first: 100) { totalCount pageInfo { hasNextPage endCursor } nodes { id author { login } body } }"
    } else {
        "comments(first: 1) { totalCount }"
    };
    let snapshot_fields = if snapshot.is_some() {
        "headRefOid state"
    } else {
        ""
    };
    let query = format!(
        "query($threadId: ID!) {{
    node(id: $threadId) {{
      ... on PullRequestReviewThread {{
        id isResolved isOutdated path line originalLine
        pullRequest {{ number repository {{ nameWithOwner }} {snapshot_fields} }}
        {c_block}
      }}
    }}
  }}"
    );
    let vars = JsonValue::obj(vec![("threadId".to_string(), JsonValue::str(thread_id))]);
    let data = gh_graphql(&query, vars)?;
    let Some(node) = data.get("node") else {
        return Ok(None);
    };
    parse_review_thread_node(
        repo_full,
        pr_number,
        thread_id,
        node,
        max_pages,
        include_comments,
        snapshot,
    )
}

fn parse_review_thread_node(
    repo_full: &str,
    pr_number: u64,
    thread_id: &str,
    node: &JsonValue,
    max_pages: u64,
    include_comments: bool,
    snapshot: Option<(&str, &str)>,
) -> Result<Option<ReviewThread>, PrExit> {
    let node_id = node
        .get("id")
        .and_then(JsonValue::as_str)
        .map(str::to_string);
    let Some(node_id) = node_id.filter(|id| !id.trim().is_empty()) else {
        return Ok(None);
    };
    if node_id != thread_id {
        return Err(err_simple(
            "PR_TARGET_MISMATCH",
            format!("Expected review thread {thread_id}, received {node_id}"),
        ));
    }
    let owner_repo = node
        .get("pullRequest")
        .and_then(|pr| pr.get("repository"))
        .and_then(|r| r.get("nameWithOwner"))
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let node_pr = node
        .get("pullRequest")
        .and_then(|pr| pr.get("number"))
        .and_then(JsonValue::as_i64)
        .unwrap_or(0);
    if owner_repo.is_empty()
        || owner_repo != repo_full.to_ascii_lowercase()
        || node_pr != pr_number as i64
    {
        let repo_disp = if owner_repo.is_empty() {
            "unknown"
        } else {
            &owner_repo
        };
        return Err(err_simple(
            "PR_TARGET_MISMATCH",
            format!("Review thread {thread_id} belongs to {repo_disp}#{node_pr}, not {repo_full}#{pr_number}"),
        ));
    }
    if snapshot.is_some() {
        read_feedback_snapshot(node.get("pullRequest"), snapshot)?;
    }
    let raw_comments = if include_comments {
        paginate_nested_thread_comments(thread_id, node.get("comments"), max_pages, snapshot)?
    } else {
        Vec::new()
    };
    let total_count = node
        .get("comments")
        .and_then(|c| c.get("totalCount"))
        .and_then(JsonValue::as_i64)
        .unwrap_or(raw_comments.len() as i64);
    let line = node
        .get("line")
        .and_then(JsonValue::as_i64)
        .or_else(|| node.get("originalLine").and_then(JsonValue::as_i64));
    let comments = raw_comments
        .iter()
        .map(|c| ThreadComment::from_json(c, true))
        .collect();
    let Some(is_resolved) = node.get("isResolved").and_then(JsonValue::as_bool) else {
        return Err(err_simple(
            "PR_API_ERROR",
            format!("Missing or invalid resolution state for review thread {thread_id}"),
        ));
    };
    Ok(Some(ReviewThread {
        id: node_id,
        is_resolved,
        is_outdated: node
            .get("isOutdated")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false),
        path: node
            .get("path")
            .and_then(JsonValue::as_str)
            .unwrap_or("")
            .to_string(),
        line,
        total_count,
        has_more_nested_comments: false,
        comments,
    }))
}

#[derive(Debug, Clone)]
struct PrMeta {
    number: u64,
    state: String,
    head_sha: String,
    title: String,
    base_ref_name: String,
    head_ref_name: String,
    body: Option<String>,
}

fn fetch_all_review_threads(
    owner: &str,
    repo: &str,
    pr_number: u64,
    max_pages: u64,
    include_bodies: bool,
    include_resolved: bool,
) -> Result<(String, PrMeta, Vec<ReviewThread>), PrExit> {
    let fields = if include_bodies {
        "id author { login } body updatedAt"
    } else {
        "id author { login } updatedAt"
    };
    let pr_body_field = if include_bodies { "body" } else { "" };
    let query = format!(
        "query($owner: String!, $repo: String!, $pr: Int!, $cursor: String) {{
    viewer {{ login }}
    repository(owner: $owner, name: $repo) {{
      pullRequest(number: $pr) {{
        number state headRefOid title baseRefName headRefName {pr_body_field}
        reviewThreads(first: 100, after: $cursor) {{
          totalCount
          pageInfo {{ hasNextPage endCursor }}
          nodes {{
            id isResolved isOutdated path line originalLine
            comments(first: 100) {{ totalCount pageInfo {{ hasNextPage endCursor }} nodes {{ {fields} }} }}
          }}
        }}
      }}
    }}
  }}"
    );
    let mut cursor: Option<String> = None;
    let mut viewer = String::new();
    let mut pr_meta: Option<PrMeta> = None;
    let mut threads = Vec::new();
    let mut seen_thread_ids = BTreeSet::new();
    let mut seen_cursors = BTreeSet::new();
    let mut expected_total = None;

    for _page in 1..=max_pages {
        let cursor_val = match &cursor {
            Some(c) => JsonValue::str(c),
            None => JsonValue::Null,
        };
        let vars = JsonValue::obj(vec![
            ("owner".to_string(), JsonValue::str(owner)),
            ("repo".to_string(), JsonValue::str(repo)),
            ("pr".to_string(), JsonValue::num_u64(pr_number)),
            ("cursor".to_string(), cursor_val),
        ]);
        let data = gh_graphql(&query, vars)?;
        if viewer.is_empty() {
            if let Some(v) = data
                .get("viewer")
                .and_then(|vw| vw.get("login"))
                .and_then(JsonValue::as_str)
            {
                viewer = v.to_string();
            }
        }
        let pr = data
            .get("repository")
            .and_then(|r| r.get("pullRequest"))
            .filter(|v| !matches!(v, JsonValue::Null));
        let Some(pr_val) = pr else {
            return Err(err_simple(
                "PR_TARGET_MISMATCH",
                format!("Pull request {owner}/{repo}#{pr_number} not found"),
            ));
        };
        let snapshot = read_feedback_snapshot(
            Some(pr_val),
            pr_meta
                .as_ref()
                .map(|meta| (meta.head_sha.as_str(), meta.state.as_str())),
        )?;
        if pr_meta.is_none() {
            pr_meta = Some(PrMeta {
                number: pr_val
                    .get("number")
                    .and_then(JsonValue::as_i64)
                    .map(|n| n.max(0) as u64)
                    .unwrap_or(pr_number),
                state: snapshot.1.to_string(),
                head_sha: snapshot.0.to_ascii_lowercase(),
                title: pr_val
                    .get("title")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("")
                    .to_string(),
                base_ref_name: pr_val
                    .get("baseRefName")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("")
                    .to_string(),
                head_ref_name: pr_val
                    .get("headRefName")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("")
                    .to_string(),
                body: if include_bodies {
                    Some(
                        pr_val
                            .get("body")
                            .and_then(JsonValue::as_str)
                            .unwrap_or("")
                            .to_string(),
                    )
                } else {
                    None
                },
            });
        }
        let rt = pr_val
            .get("reviewThreads")
            .ok_or_else(|| err_simple("PR_API_ERROR", "Missing reviewThreads in response"))?;
        let nodes = rt
            .get("nodes")
            .and_then(JsonValue::as_array)
            .ok_or_else(|| err_simple("PR_API_ERROR", "Missing review thread nodes in response"))?;
        let total = rt
            .get("totalCount")
            .and_then(JsonValue::as_i64)
            .and_then(|count| usize::try_from(count).ok())
            .ok_or_else(|| err_simple("PR_API_ERROR", "Invalid review thread totalCount"))?;
        if expected_total
            .replace(total)
            .is_some_and(|expected| expected != total)
        {
            return Err(err_simple(
                "PR_API_ERROR",
                "Review thread totalCount changed during pagination",
            ));
        }
        let page_info = rt.get("pageInfo");
        let has_next = page_info
            .and_then(|p| p.get("hasNextPage"))
            .and_then(JsonValue::as_bool)
            .ok_or_else(|| {
                err_simple(
                    "PR_API_ERROR",
                    "Missing review thread pagination in response",
                )
            })?;
        let fetched = threads.len() + nodes.len();
        // Count all provider threads, including resolved ones omitted from the output.
        if (has_next && (nodes.is_empty() || fetched >= total)) || (!has_next && fetched != total) {
            return Err(err_simple(
                "PR_API_ERROR",
                "Review thread pagination does not match totalCount",
            ));
        }
        if has_next {
            let next = page_info
                .and_then(|p| p.get("endCursor"))
                .and_then(JsonValue::as_str)
                .filter(|cursor| !cursor.trim().is_empty())
                .ok_or_else(|| {
                    err_simple("PR_API_ERROR", "Missing review thread pagination cursor")
                })?;
            if !seen_cursors.insert(next.to_string()) {
                return Err(err_simple(
                    "PR_API_ERROR",
                    "Repeated review thread pagination cursor",
                ));
            }
            cursor = Some(next.to_string());
        }
        for t in nodes {
            let tid = t
                .get("id")
                .and_then(JsonValue::as_str)
                .filter(|id| !id.trim().is_empty())
                .ok_or_else(|| err_simple("PR_API_ERROR", "Missing review thread ID"))?;
            if !seen_thread_ids.insert(tid.to_string()) {
                return Err(err_simple("PR_API_ERROR", "Duplicate review thread ID"));
            }
            let is_resolved = t
                .get("isResolved")
                .and_then(JsonValue::as_bool)
                .ok_or_else(|| {
                    err_simple("PR_API_ERROR", "Missing review thread resolution state")
                })?;
            let cc = t.get("comments");
            let total_count = cc
                .and_then(|c| c.get("totalCount"))
                .and_then(JsonValue::as_i64);
            let has_next = cc
                .and_then(|c| c.get("pageInfo"))
                .and_then(|p| p.get("hasNextPage"))
                .and_then(JsonValue::as_bool);
            let comments: Vec<ThreadComment> = if is_resolved && !include_resolved {
                Vec::new()
            } else if include_bodies {
                paginate_nested_thread_comments(tid, cc, max_pages, Some(snapshot))?
                    .iter()
                    .map(|c| ThreadComment::from_json(c, true))
                    .collect()
            } else {
                let invalid = || {
                    err_simple(
                        "PR_API_ERROR",
                        format!("Incomplete comment metadata for thread {tid}"),
                    )
                };
                let nodes = cc
                    .and_then(|c| c.get("nodes"))
                    .and_then(JsonValue::as_array)
                    .ok_or_else(invalid)?;
                let count = nodes.len() as i64;
                let valid_count = match has_next {
                    Some(true) => count > 0 && total_count.is_some_and(|total| count < total),
                    Some(false) => total_count == Some(count),
                    None => false,
                };
                let mut ids = BTreeSet::new();
                if !valid_count
                    || !nodes.iter().all(|node| {
                        node.get("id")
                            .and_then(JsonValue::as_str)
                            .is_some_and(|id| !id.trim().is_empty() && ids.insert(id))
                    })
                {
                    return Err(invalid());
                }
                nodes
                    .iter()
                    .map(|c| ThreadComment::from_json(c, false))
                    .collect()
            };
            let line = t
                .get("line")
                .and_then(JsonValue::as_i64)
                .or_else(|| t.get("originalLine").and_then(JsonValue::as_i64));
            threads.push(ReviewThread {
                id: tid.to_string(),
                is_resolved,
                is_outdated: t
                    .get("isOutdated")
                    .and_then(JsonValue::as_bool)
                    .unwrap_or(false),
                path: t
                    .get("path")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("")
                    .to_string(),
                line,
                total_count: total_count.unwrap_or(comments.len() as i64),
                has_more_nested_comments: has_next == Some(true) && !include_bodies,
                comments,
            });
        }
        if !has_next {
            let meta = pr_meta.ok_or_else(|| {
                err_simple("PR_API_ERROR", "Missing pullRequest metadata in response")
            })?;
            return Ok((viewer, meta, threads));
        }
    }

    Err(err_blocked_before_write(
        "PR_PAGINATION_INCOMPLETE",
        format!("Review thread pagination reached --max-pages ({max_pages})"),
        Vec::new(),
    ))
}

#[derive(Debug, Clone)]
struct OpIdentity {
    key: String,
    op_hash: String,
    marker: String,
}

#[allow(clippy::too_many_arguments)]
fn compute_operation_identity(
    repo_full: &str,
    pr: u64,
    actor: &str,
    op: &str,
    target_kind: &str,
    target_id: &str,
    reviewed_sha: &str,
    mode: &str,
    event: &str,
    normalized_payload: &str,
    explicit_key: &str,
) -> OpIdentity {
    let payload_sha = sha256_utf8_hex(&normalize_text(normalized_payload));
    let canonical = JsonValue::obj(vec![
        (
            "repo".to_string(),
            JsonValue::str(repo_full.to_ascii_lowercase()),
        ),
        ("pr".to_string(), JsonValue::num_u64(pr)),
        (
            "actor".to_string(),
            JsonValue::str(actor.to_ascii_lowercase()),
        ),
        ("op".to_string(), JsonValue::str(op)),
        ("target_kind".to_string(), JsonValue::str(target_kind)),
        ("target_id".to_string(), JsonValue::str(target_id)),
        (
            "reviewed_sha".to_string(),
            JsonValue::str(reviewed_sha.to_ascii_lowercase()),
        ),
        ("mode".to_string(), JsonValue::str(mode)),
        ("event".to_string(), JsonValue::str(event)),
        ("payload_sha256".to_string(), JsonValue::str(payload_sha)),
    ])
    .to_json_string();
    let op_hash = sha256_utf8_hex(&canonical)[..16].to_string();
    let key = if explicit_key.is_empty() {
        format!("auto-{op_hash}")
    } else {
        explicit_key.to_string()
    };
    let marker = format!("<!-- pr-key:{key};op={op_hash} -->");
    OpIdentity {
        key,
        op_hash,
        marker,
    }
}

#[derive(Debug, Clone)]
struct InlineCommentSpec {
    path: String,
    line: i64,
    side: String,
    body: String,
}

impl InlineCommentSpec {
    fn to_json(&self) -> JsonValue {
        JsonValue::obj(vec![
            ("path".to_string(), JsonValue::str(&self.path)),
            ("line".to_string(), JsonValue::num_i64(self.line)),
            ("side".to_string(), JsonValue::str(&self.side)),
            ("body".to_string(), JsonValue::str(&self.body)),
        ])
    }
}

fn issue_url_matches_pr(issue_url: &str, repo_full: &str, pr: u64) -> bool {
    let suffix = format!("/repos/{}/issues/{pr}", repo_full.to_ascii_lowercase());
    issue_url.to_ascii_lowercase().ends_with(&suffix)
}

fn verify_inline_comments_match(expected: &[InlineCommentSpec], remote: &[JsonValue]) -> bool {
    if expected.is_empty() {
        return true;
    }
    if remote.len() != expected.len() {
        return false;
    }
    // F04/E9: Compare sorted structured `(path, line, side, body)` tuples (multiset) so
    // duplicate inline comments keep exact multiplicity without `:` delimiter collisions.
    let mut returned_keys: Vec<(String, i64, String, String)> = remote
        .iter()
        .map(|rc| {
            let p = rc
                .get("path")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_string();
            let line = rc
                .get("line")
                .and_then(JsonValue::as_i64)
                .filter(|&n| n != 0)
                .or_else(|| rc.get("original_line").and_then(JsonValue::as_i64))
                .unwrap_or(0);
            let side = rc
                .get("side")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_ascii_uppercase();
            let body = normalize_text(rc.get("body").and_then(JsonValue::as_str).unwrap_or(""));
            (p, line, side, body)
        })
        .collect();
    let mut expected_keys: Vec<(String, i64, String, String)> = expected
        .iter()
        .map(|ic| {
            (
                ic.path.clone(),
                ic.line,
                ic.side.to_ascii_uppercase(),
                normalize_text(&ic.body),
            )
        })
        .collect();
    returned_keys.sort();
    expected_keys.sort();
    returned_keys == expected_keys
}

struct VerifyRemoteSpec<'a> {
    kind: &'a str,
    repo: &'a str,
    pr: u64,
    viewer: &'a str,
    created_id: &'a str,
    thread_id: &'a str,
    expected_head: &'a str,
    expected_body: Option<&'a str>,
    expected_body_sha256: &'a str,
    marker: &'a str,
    event: &'a str,
    expected_inline: &'a [InlineCommentSpec],
    need_post_header: bool,
}

struct VerifyRemoteOutcome {
    found: bool,
    ok: bool,
    resolution: Option<bool>,
    post_state: String,
    post_head: String,
    reason: String,
}

fn event_to_review_state(event: &str) -> &'static str {
    match event {
        "COMMENT" => "COMMENTED",
        "APPROVE" => "APPROVED",
        "REQUEST_CHANGES" => "CHANGES_REQUESTED",
        _ => "",
    }
}

fn verify_remote_object(
    spec: &VerifyRemoteSpec<'_>,
    max_pages: u64,
) -> Result<VerifyRemoteOutcome, PrExit> {
    let actor_lower = spec.viewer.to_ascii_lowercase();
    let body_matches = |remote_body: &str| -> bool {
        if !spec.marker.is_empty() && !remote_body.contains(spec.marker) {
            return false;
        }
        let stripped = strip_markers(remote_body);
        if let Some(exp) = spec.expected_body {
            if stripped != strip_markers(exp) {
                return false;
            }
        }
        spec.expected_body_sha256.is_empty()
            || sha256_utf8_hex(&stripped) == spec.expected_body_sha256
    };
    let (owner, name) = spec.repo.split_once('/').unwrap_or(("", ""));

    match spec.kind {
        "review_thread_reply" => {
            let q = "query($owner: String!, $repo: String!, $pr: Int!, $threadId: ID!, $commentId: ID!) {
      repository(owner: $owner, name: $repo) { pullRequest(number: $pr) { state headRefOid } }
      thread: node(id: $threadId) { ... on PullRequestReviewThread { id isResolved pullRequest { number repository { nameWithOwner } } } }
      comment: node(id: $commentId) { ... on PullRequestReviewComment { id author { login } body pullRequest { number } } }
    }";
            let vars = JsonValue::obj(vec![
                ("owner".to_string(), JsonValue::str(owner)),
                ("repo".to_string(), JsonValue::str(name)),
                ("pr".to_string(), JsonValue::num_u64(spec.pr)),
                ("threadId".to_string(), JsonValue::str(spec.thread_id)),
                ("commentId".to_string(), JsonValue::str(spec.created_id)),
            ]);
            let d = gh_graphql(q, vars)?;
            let post_state = d
                .get("repository")
                .and_then(|r| r.get("pullRequest"))
                .and_then(|p| p.get("state"))
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_string();
            let post_head = d
                .get("repository")
                .and_then(|r| r.get("pullRequest"))
                .and_then(|p| p.get("headRefOid"))
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let Some(c) = d.get("comment").filter(|v| !matches!(v, JsonValue::Null)) else {
                return Ok(VerifyRemoteOutcome {
                    found: false,
                    ok: false,
                    resolution: None,
                    post_state,
                    post_head,
                    reason: "comment_not_found".to_string(),
                });
            };
            let t = d.get("thread").filter(|v| !matches!(v, JsonValue::Null));
            let t_owner = t
                .and_then(|tv| tv.get("pullRequest"))
                .and_then(|p| p.get("repository"))
                .and_then(|r| r.get("nameWithOwner"))
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let cid = c
                .get("id")
                .and_then(JsonValue::to_text_string)
                .unwrap_or_default();
            let c_author = c
                .get("author")
                .and_then(|a| a.get("login"))
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let c_pr = c
                .get("pullRequest")
                .and_then(|p| p.get("number"))
                .and_then(JsonValue::as_i64)
                .unwrap_or(0);
            let t_id = t.and_then(|tv| tv.get("id")).and_then(JsonValue::as_str);
            let t_pr = t
                .and_then(|tv| tv.get("pullRequest"))
                .and_then(|p| p.get("number"))
                .and_then(JsonValue::as_i64);
            let c_body = c.get("body").and_then(JsonValue::as_str).unwrap_or("");
            let matches_object = cid == spec.created_id
                && c_author == actor_lower
                && c_pr == spec.pr as i64
                && t_id == Some(spec.thread_id)
                && t_pr == Some(spec.pr as i64)
                && t_owner == spec.repo.to_ascii_lowercase()
                && body_matches(c_body);
            let valid_snapshot = check_feedback_snapshot((&post_head, &post_state), None).is_ok();
            let (in_thread, reason) = if !matches_object {
                (false, "content_or_target_mismatch")
            } else if !valid_snapshot {
                (false, "invalid_remote_pr_head_or_state")
            } else {
                let owned = fetch_single_review_thread(
                    spec.repo,
                    spec.pr,
                    spec.thread_id,
                    max_pages,
                    true,
                    Some((&post_head, &post_state)),
                )?;
                match owned
                    .as_ref()
                    .and_then(|th| th.comments.iter().find(|cm| cm.id == spec.created_id))
                {
                    None => (false, "comment_not_in_thread"),
                    Some(cm) => {
                        let th_author = cm
                            .author
                            .as_deref()
                            .map(str::to_ascii_lowercase)
                            .unwrap_or_default();
                        let th_body = cm.body.as_deref();
                        if th_author.is_empty() || th_author != actor_lower || th_author != c_author
                        {
                            (false, "inconsistent_thread_comment_actor")
                        } else if !th_body.is_some_and(|b| b == c_body && body_matches(b)) {
                            (false, "inconsistent_thread_comment_body")
                        } else {
                            (true, "verified")
                        }
                    }
                }
            };
            Ok(VerifyRemoteOutcome {
                found: true,
                ok: matches_object && valid_snapshot && in_thread,
                resolution: None,
                post_state,
                post_head,
                reason: reason.to_string(),
            })
        }
        "issue_comment" => {
            if !is_valid_id(spec.created_id) {
                return Ok(VerifyRemoteOutcome {
                    found: false,
                    ok: false,
                    resolution: None,
                    post_state: String::new(),
                    post_head: String::new(),
                    reason: "invalid_created_id".to_string(),
                });
            }
            let v_res = gh_rest_get(
                &format!("repos/{}/issues/comments/{}", spec.repo, spec.created_id),
                true,
            )?;
            let GhResponse::Data(Some(c)) = v_res else {
                return Ok(VerifyRemoteOutcome {
                    found: false,
                    ok: false,
                    resolution: None,
                    post_state: String::new(),
                    post_head: String::new(),
                    reason: "comment_not_found".to_string(),
                });
            };
            let (post_state, post_head) = if spec.need_post_header {
                let post_header = fetch_pr_header(owner, name, spec.pr)?;
                (post_header.state, post_header.head_sha)
            } else {
                (String::new(), String::new())
            };
            let cid = c
                .get("id")
                .and_then(JsonValue::to_text_string)
                .unwrap_or_default();
            let user_login = c
                .get("user")
                .and_then(|u| u.get("login"))
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let issue_url = c.get("issue_url").and_then(JsonValue::as_str).unwrap_or("");
            let c_body = c.get("body").and_then(JsonValue::as_str).unwrap_or("");
            let ok = cid == spec.created_id
                && user_login == actor_lower
                && issue_url_matches_pr(issue_url, spec.repo, spec.pr)
                && body_matches(c_body);
            Ok(VerifyRemoteOutcome {
                found: true,
                ok,
                resolution: None,
                post_state,
                post_head,
                reason: if ok {
                    "verified".to_string()
                } else {
                    "content_or_target_mismatch".to_string()
                },
            })
        }
        "pull_review" => {
            if !is_valid_id(spec.created_id) {
                return Ok(VerifyRemoteOutcome {
                    found: false,
                    ok: false,
                    resolution: None,
                    post_state: String::new(),
                    post_head: String::new(),
                    reason: "invalid_created_id".to_string(),
                });
            }
            let v_res = gh_rest_get(
                &format!(
                    "repos/{}/pulls/{}/reviews/{}",
                    spec.repo, spec.pr, spec.created_id
                ),
                true,
            )?;
            let GhResponse::Data(Some(r)) = v_res else {
                return Ok(VerifyRemoteOutcome {
                    found: false,
                    ok: false,
                    resolution: None,
                    post_state: String::new(),
                    post_head: String::new(),
                    reason: "review_not_found".to_string(),
                });
            };
            let (post_state, post_head) = if spec.need_post_header {
                let post_header = fetch_pr_header(owner, name, spec.pr)?;
                (post_header.state, post_header.head_sha)
            } else {
                (String::new(), String::new())
            };
            let rev_state = r
                .get("state")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_ascii_uppercase();
            let state_ok = rev_state != "DISMISSED"
                && (rev_state == event_to_review_state(spec.event) || rev_state == spec.event);
            let commit_ok = r
                .get("commit_id")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .eq_ignore_ascii_case(spec.expected_head);
            let rev_comments = if !spec.expected_inline.is_empty() {
                fetch_rest_paginated(
                    &format!(
                        "repos/{}/pulls/{}/reviews/{}/comments",
                        spec.repo, spec.pr, spec.created_id
                    ),
                    max_pages,
                )?
            } else {
                Vec::new()
            };
            let inline_ok = verify_inline_comments_match(spec.expected_inline, &rev_comments);
            let rid = r
                .get("id")
                .and_then(JsonValue::to_text_string)
                .unwrap_or_default();
            let user_login = r
                .get("user")
                .and_then(|u| u.get("login"))
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let r_body = r.get("body").and_then(JsonValue::as_str).unwrap_or("");
            let ok = rid == spec.created_id
                && user_login == actor_lower
                && state_ok
                && commit_ok
                && body_matches(r_body)
                && inline_ok;
            let reason = if ok {
                "verified".to_string()
            } else {
                format!(
                    "review_mismatch(state={rev_state},commitOk={commit_ok},inlineOk={inline_ok})"
                )
            };
            Ok(VerifyRemoteOutcome {
                found: true,
                ok,
                resolution: None,
                post_state,
                post_head,
                reason,
            })
        }
        "resolve_thread" => {
            let q = "query($owner: String!, $repo: String!, $pr: Int!, $threadId: ID!) {
      repository(owner: $owner, name: $repo) { pullRequest(number: $pr) { state headRefOid } }
      node(id: $threadId) { ... on PullRequestReviewThread { id isResolved pullRequest { number repository { nameWithOwner } } } }
    }";
            let vars = JsonValue::obj(vec![
                ("owner".to_string(), JsonValue::str(owner)),
                ("repo".to_string(), JsonValue::str(name)),
                ("pr".to_string(), JsonValue::num_u64(spec.pr)),
                ("threadId".to_string(), JsonValue::str(spec.thread_id)),
            ]);
            let d = gh_graphql(q, vars)?;
            let post_state = d
                .get("repository")
                .and_then(|r| r.get("pullRequest"))
                .and_then(|p| p.get("state"))
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_string();
            let post_head = d
                .get("repository")
                .and_then(|r| r.get("pullRequest"))
                .and_then(|p| p.get("headRefOid"))
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let Some(t) = d.get("node").filter(|v| !matches!(v, JsonValue::Null)) else {
                return Ok(VerifyRemoteOutcome {
                    found: false,
                    ok: false,
                    resolution: None,
                    post_state,
                    post_head,
                    reason: "thread_not_found".to_string(),
                });
            };
            let t_id = t
                .get("id")
                .and_then(JsonValue::as_str)
                .filter(|id| !id.trim().is_empty());
            let t_owner = t
                .get("pullRequest")
                .and_then(|p| p.get("repository"))
                .and_then(|r| r.get("nameWithOwner"))
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            let t_pr = t
                .get("pullRequest")
                .and_then(|p| p.get("number"))
                .and_then(JsonValue::as_i64)
                .unwrap_or(0);
            let owned_thread = t_id == Some(spec.thread_id)
                && t_owner == spec.repo.to_ascii_lowercase()
                && t_pr == spec.pr as i64;
            let valid_snapshot = check_feedback_snapshot((&post_head, &post_state), None).is_ok();
            let resolution = if owned_thread && valid_snapshot {
                t.get("isResolved").and_then(JsonValue::as_bool)
            } else {
                None
            };
            Ok(VerifyRemoteOutcome {
                found: true,
                ok: resolution == Some(true),
                resolution,
                post_state,
                post_head,
                reason: match resolution {
                    Some(true) => "verified",
                    Some(false) => "thread_not_resolved",
                    None if !owned_thread => "thread_target_mismatch",
                    None if !valid_snapshot => "invalid_remote_pr_head_or_state",
                    None => "missing_or_invalid_thread_resolution",
                }
                .to_string(),
            })
        }
        other => Err(err_simple(
            "PR_API_ERROR",
            format!("Unknown verification kind: {other}"),
        )),
    }
}

struct IdemCandidate {
    id: String,
    kind: &'static str,
    author: Option<String>,
    body: String,
}

fn thread_idem_candidates(thread: ReviewThread) -> Result<Vec<IdemCandidate>, PrExit> {
    thread
        .comments
        .into_iter()
        .map(|comment| {
            let body = comment.body.ok_or_else(|| {
                err_simple(
                    "PR_API_ERROR",
                    format!("Missing or invalid comment body for thread {}", thread.id),
                )
            })?;
            Ok(IdemCandidate {
                id: comment.id,
                kind: "review_thread_reply",
                author: comment.author,
                body,
            })
        })
        .collect()
}

fn fetch_rest_idem_candidates(
    endpoint: &str,
    kind: &'static str,
    max_pages: u64,
) -> Result<Vec<IdemCandidate>, PrExit> {
    let mut seen_ids = BTreeSet::new();
    fetch_rest_paginated(endpoint, max_pages)?
        .iter()
        .map(|item| {
            let incomplete = || {
                err_simple(
                    "PR_API_ERROR",
                    format!("Incomplete or invalid marker scan on {endpoint}"),
                )
            };
            let id = match item.get("id") {
                Some(JsonValue::Number(id) | JsonValue::String(id)) => id.parse::<u64>().ok(),
                _ => None,
            }
            .filter(|id| *id > 0 && seen_ids.insert(*id))
            .ok_or_else(incomplete)?;
            let body = item
                .get("body")
                .and_then(JsonValue::as_str)
                .ok_or_else(incomplete)?;
            let author = item
                .get("user")
                .and_then(|user| user.get("login"))
                .and_then(JsonValue::as_str)
                .filter(|login| !login.trim().is_empty())
                .map(str::to_string);
            Ok(IdemCandidate {
                id: id.to_string(),
                kind,
                author,
                body: body.to_string(),
            })
        })
        .collect()
}

fn find_reconciliation_candidate(
    items: &[IdemCandidate],
    actor: &str,
    marker: &str,
) -> Result<Option<String>, &'static str> {
    let mut unknown_author = false;
    for item in items.iter().filter(|item| item.body.contains(marker)) {
        match item.author.as_deref() {
            Some(author) if author.eq_ignore_ascii_case(actor) => {
                return Ok(Some(item.id.clone()));
            }
            None => unknown_author = true,
            Some(_) => {}
        }
    }
    if unknown_author {
        return Err("marker_with_unknown_author");
    }
    Ok(None)
}

enum IdemStatus {
    None,
    Collision { existing_id: String },
    RemoteMismatch { existing_id: String, reason: String },
    Match { existing_id: String },
}

fn check_idempotency_with_revalidation<F>(
    items: &[IdemCandidate],
    viewer_login: &str,
    identity: &OpIdentity,
    mut revalidate: F,
) -> Result<IdemStatus, PrExit>
where
    F: FnMut(&IdemCandidate, &str) -> Result<VerifyRemoteOutcome, PrExit>,
{
    let mut unknown_marker_author = false;
    for item in items {
        if item
            .author
            .as_deref()
            .is_some_and(|author| !author.eq_ignore_ascii_case(viewer_login))
        {
            continue;
        }
        for (_, _, found_key, found_op) in scan_b3_markers(&item.body) {
            let key_match = found_key == identity.key;
            let op_match = !found_op.is_empty() && found_op == identity.op_hash;
            if item.author.is_none() {
                unknown_marker_author |= key_match || op_match;
                continue;
            }
            if key_match && (found_op.is_empty() || !op_match) {
                return Ok(IdemStatus::Collision {
                    existing_id: item.id.clone(),
                });
            }
            if key_match || op_match {
                let check = revalidate(item, &identity.marker)?;
                if check.ok {
                    return Ok(IdemStatus::Match {
                        existing_id: item.id.clone(),
                    });
                }
                let reason = if check.reason.is_empty() {
                    "remote_object_modified".to_string()
                } else {
                    check.reason
                };
                return Ok(IdemStatus::RemoteMismatch {
                    existing_id: item.id.clone(),
                    reason,
                });
            }
        }
    }
    if unknown_marker_author {
        return Err(err_simple(
            "PR_API_ERROR",
            "Cannot exclude an existing operation because a matching marker has an unknown author",
        ));
    }
    Ok(IdemStatus::None)
}

fn parse_hunk_header(line: &str) -> Option<(i64, i64, i64, i64)> {
    let rest = line.strip_prefix("@@ -")?;
    let space1 = rest.find(' ')?;
    let left_part = &rest[..space1];
    let after_left = rest[space1 + 1..].strip_prefix('+')?;
    let space2 = after_left.find(" @@")?;
    let right_part = &after_left[..space2];

    let parse_span = |part: &str| -> Option<(i64, i64)> {
        if let Some((a, b)) = part.split_once(',') {
            if a.is_empty()
                || b.is_empty()
                || !a.bytes().all(|c| c.is_ascii_digit())
                || !b.bytes().all(|c| c.is_ascii_digit())
            {
                return None;
            }
            Some((a.parse().ok()?, b.parse().ok()?))
        } else {
            if part.is_empty() || !part.bytes().all(|c| c.is_ascii_digit()) {
                return None;
            }
            Some((part.parse().ok()?, 1))
        }
    };
    let (l_start, l_count) = parse_span(left_part)?;
    let (r_start, r_count) = parse_span(right_part)?;
    Some((l_start, l_count, r_start, r_count))
}

struct DiffAnchors {
    right_lines: BTreeSet<i64>,
    left_lines: BTreeSet<i64>,
}

fn parse_unified_diff_anchors(patch: Option<&str>) -> Result<DiffAnchors, &'static str> {
    let Some(raw) = patch else {
        return Err("missing_or_empty_patch");
    };
    if raw.trim().is_empty() {
        return Err("missing_or_empty_patch");
    }
    let mut lines: Vec<&str> = raw
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    if matches!(lines.last(), Some(&"")) {
        lines.pop();
    }
    let mut right_lines = BTreeSet::new();
    let mut left_lines = BTreeSet::new();
    let mut saw_hunk = false;
    let mut in_hunk = false;
    let mut left_line = 0i64;
    let mut right_line = 0i64;
    let mut exp_left = 0i64;
    let mut exp_right = 0i64;
    let mut seen_left = 0i64;
    let mut seen_right = 0i64;

    for raw_line in lines {
        if let Some((ls, el, rs, er)) = parse_hunk_header(raw_line) {
            if in_hunk && (seen_left != exp_left || seen_right != exp_right) {
                return Err("truncated_or_count_mismatch");
            }
            saw_hunk = true;
            in_hunk = true;
            left_line = ls;
            exp_left = el;
            right_line = rs;
            exp_right = er;
            seen_left = 0;
            seen_right = 0;
            continue;
        }
        if !in_hunk {
            const PREAMBLES: &[&str] = &[
                "diff --git ",
                "index ",
                "--- ",
                "+++ ",
                "new file",
                "deleted file",
                "old mode",
                "new mode",
                "rename ",
                "similarity ",
            ];
            if PREAMBLES.iter().any(|p| raw_line.starts_with(p)) {
                continue;
            }
            return Err("malformed_diff_preamble");
        }
        if raw_line.starts_with('+') {
            right_lines.insert(right_line);
            right_line += 1;
            seen_right += 1;
        } else if raw_line.starts_with('-') {
            left_lines.insert(left_line);
            left_line += 1;
            seen_left += 1;
        } else if raw_line.starts_with(' ') {
            left_lines.insert(left_line);
            right_lines.insert(right_line);
            left_line += 1;
            right_line += 1;
            seen_left += 1;
            seen_right += 1;
        } else if raw_line.starts_with("\\ No newline at end of file") {
            continue;
        } else {
            return Err("malformed_hunk_line");
        }
        if seen_left > exp_left || seen_right > exp_right {
            return Err("hunk_line_count_overflow");
        }
    }
    if !saw_hunk || (in_hunk && (seen_left != exp_left || seen_right != exp_right)) {
        return Err("truncated_or_count_mismatch");
    }
    Ok(DiffAnchors {
        right_lines,
        left_lines,
    })
}

fn is_b3_checkpoint_path(p: &str) -> bool {
    crate::fs::test_checkpoint_path(&p.to_ascii_lowercase())
}

fn assert_clean_index_and_working_tree(repo_root: &Path) -> Result<(), PrExit> {
    let no_env: [(&str, &str); 0] = [];
    let st_res = run_git(
        repo_root,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
        &no_env,
        None,
    )
    .map_err(|_| {
        err_blocked_before_write(
            "PR_VERIFY_REQUIRED",
            format!(
                "Unable to inspect working tree cleanliness in {} for exact-commit verification",
                repo_root.display()
            ),
            Vec::new(),
        )
    })?;
    if st_res.exit_code != 0 {
        return Err(err_blocked_before_write(
            "PR_VERIFY_REQUIRED",
            format!(
                "Unable to inspect working tree cleanliness in {} for exact-commit verification",
                repo_root.display()
            ),
            Vec::new(),
        ));
    }
    let mut dirty = Vec::new();
    let tokens: Vec<&[u8]> = st_res.stdout.split(|&b| b == 0).collect();
    let mut i = 0usize;
    while i < tokens.len() {
        let entry_bytes = tokens[i];
        i += 1;
        if entry_bytes.is_empty() {
            continue;
        }
        let Ok(entry) = std::str::from_utf8(entry_bytes) else {
            return Err(err_blocked_before_write(
                "PR_VERIFY_REQUIRED",
                "Malformed git status output during exact-commit verification",
                Vec::new(),
            ));
        };
        if entry.chars().count() < 4 {
            return Err(err_blocked_before_write(
                "PR_VERIFY_REQUIRED",
                "Malformed git status output during exact-commit verification",
                Vec::new(),
            ));
        }
        let xy = &entry[..2];
        let mut rel = entry[3..].replace('\\', "/");
        while let Some(stripped) = rel.strip_prefix("./") {
            rel = stripped.to_string();
        }
        let mut orig = String::new();
        if (xy.contains('R') || xy.contains('C')) && i < tokens.len() {
            orig = String::from_utf8_lossy(tokens[i]).replace('\\', "/");
            while let Some(stripped) = orig.strip_prefix("./") {
                orig = stripped.to_string();
            }
            i += 1;
        }
        if !rel.is_empty() && !is_b3_checkpoint_path(&rel) {
            dirty.push(rel);
        } else if !orig.is_empty() && !is_b3_checkpoint_path(&orig) {
            dirty.push(orig);
        }
    }
    if !dirty.is_empty() {
        let preview_parts: Vec<String> = dirty
            .iter()
            .take(5)
            .map(|p| sanitize_untrusted_text(p))
            .collect();
        let mut preview = preview_parts.join(", ");
        if dirty.len() > 5 {
            preview.push_str(&format!(" (+{} more)", dirty.len() - 5));
        }
        let dirty_vals: Vec<JsonValue> = dirty.iter().take(20).map(JsonValue::str).collect();
        return Err(err_blocked_before_write(
            "PR_VERIFY_REQUIRED",
            format!("Uncommitted or untracked working-tree/index changes absent from PR HEAD ({preview})"),
            vec![("dirty_paths".to_string(), JsonValue::Array(dirty_vals))],
        ));
    }
    Ok(())
}

fn assert_inside_dot_b3(
    repo_root: &Path,
    receipt_full_path: &Path,
    ops: &PrGuardOps,
) -> Result<String, PrExit> {
    let receipt_s = receipt_full_path.to_string_lossy();
    let Some(resolved_rel) = (ops.resolve_proof_artifact)(repo_root, &receipt_s) else {
        return Err(err_blocked_before_write(
            "PR_VERIFY_REQUIRED",
            "Verification receipt must reside inside canonical state evidence location (~/.b3/state/<repo-key>/<ns>/runs/<id>/evidence/)"
                .to_string(),
            Vec::new(),
        ));
    };
    Ok(resolved_rel)
}

fn assert_local_head_matches_expected(repo_root: &Path, expected_head: &str) -> Result<(), PrExit> {
    let no_env: [(&str, &str); 0] = [];
    let exp_ref = format!("{expected_head}^{{commit}}");
    let rev_res = run_git(
        repo_root,
        &["rev-parse", "--quiet", &exp_ref, "HEAD^{commit}"],
        &no_env,
        None,
    );
    let local_head = match rev_res {
        Ok(res) if res.exit_code == 0 => {
            let txt = String::from_utf8_lossy(&res.stdout);
            let mut lines = txt.lines().map(str::trim).filter(|s| !s.is_empty());
            match (lines.next(), lines.next(), lines.next()) {
                (Some(exp), Some(loc), None)
                    if crate::git::is_hex40(exp) && crate::git::is_hex40(loc) =>
                {
                    loc.to_ascii_lowercase()
                }
                _ => {
                    return Err(err_blocked_before_write(
                        "PR_VERIFY_REQUIRED",
                        format!(
                            "Unable to verify local Git HEAD or remote commit {expected_head} in {}",
                            repo_root.display()
                        ),
                        Vec::new(),
                    ));
                }
            }
        }
        _ => {
            return Err(err_blocked_before_write(
                "PR_VERIFY_REQUIRED",
                format!(
                    "Unable to verify local Git HEAD or remote commit {expected_head} in {}",
                    repo_root.display()
                ),
                Vec::new(),
            ));
        }
    };
    if local_head != expected_head {
        return Err(err_blocked_before_write(
            "PR_VERIFY_REQUIRED",
            format!(
                "Local repository HEAD ({local_head}) does not match expected remote PR HEAD ({expected_head})"
            ),
            Vec::new(),
        ));
    }
    Ok(())
}

fn hash_safe_receipt(receipt_full_path: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(receipt_full_path).ok()?;
    if is_reparse_or_symlink_meta(&meta) || !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let bytes = std::fs::read(receipt_full_path).ok()?;
    Some(sha256_bytes_hex(&bytes))
}

fn run_canonical_verify_check(
    repo_root: &Path,
    receipt_full_path: &Path,
    expected_head: &str,
    expected_cmd: &str,
    required_paths: &[String],
    ops: &PrGuardOps,
) -> Result<String, PrExit> {
    assert_local_head_matches_expected(repo_root, expected_head)?;

    let rel_receipt = assert_inside_dot_b3(repo_root, receipt_full_path, ops)?;
    let req_csv = required_paths.join(",");
    let vc_res = (ops.verify_check)(
        repo_root,
        &rel_receipt,
        expected_cmd,
        &req_csv,
        expected_head,
    );
    let msg = match vc_res {
        Ok((out, 0)) if out.contains("VERIFY_VALID:") => out,
        Ok((out, code)) => {
            let snippet = truncate_chars(&sanitize_untrusted_text(out.trim()), 260);
            return Err(err_blocked_before_write(
                "PR_VERIFY_REQUIRED",
                format!("Canonical b3 guard verify-check failed (exit {code}): {snippet}"),
                Vec::new(),
            ));
        }
        Err(e) => {
            let snippet = truncate_chars(&sanitize_untrusted_text(e.message.trim()), 260);
            return Err(err_blocked_before_write(
                "PR_VERIFY_REQUIRED",
                format!(
                    "Canonical b3 guard verify-check failed (exit {}): {snippet}",
                    e.code
                ),
                Vec::new(),
            ));
        }
    };

    assert_clean_index_and_working_tree(repo_root)?;
    Ok(msg.lines().next().unwrap_or("").to_string())
}

struct ResolveEvidence {
    basis: String,
    primary_thread_id: String,
    target_path: String,
    fixed_paths: Vec<String>,
    checked_command: String,
    receipt_full_path: PathBuf,
}

#[allow(clippy::too_many_arguments)]
fn parse_resolve_evidence(
    evidence_path: &str,
    repo_root: &Path,
    repo_full: &str,
    pr_number: u64,
    expected_head: &str,
    thread_id: &str,
    fix_commit: &str,
    ops: &PrGuardOps,
) -> Result<ResolveEvidence, PrExit> {
    let raw = read_safe_input_file(evidence_path, "--evidence-file", MAX_FILE_BYTES)?;
    let ev = parse_json_strict(&raw).map_err(|_| {
        err_blocked_before_write(
            "PR_VERIFY_REQUIRED",
            "--evidence-file is not valid JSON",
            Vec::new(),
        )
    })?;
    let blocked = |msg: String| err_blocked_before_write("PR_VERIFY_REQUIRED", msg, Vec::new());
    if !ev.is_object()
        || ev.get("schema").and_then(JsonValue::as_str) != Some("b3-pr-verify-evidence-v1")
    {
        return Err(blocked(
            "Evidence schema must be b3-pr-verify-evidence-v1".to_string(),
        ));
    }
    let ev_repo = ev.get("repo").and_then(JsonValue::as_str).unwrap_or("");
    if !ev_repo.eq_ignore_ascii_case(repo_full) {
        return Err(blocked(format!(
            "Evidence repo ({ev_repo}) does not match {repo_full}"
        )));
    }
    let ev_pr = ev.get("pr").and_then(JsonValue::as_i64).unwrap_or(-1);
    if ev_pr != pr_number as i64 {
        return Err(blocked(format!(
            "Evidence PR ({}) does not match #{pr_number}",
            ev.get("pr")
                .and_then(JsonValue::to_text_string)
                .unwrap_or_else(|| "undefined".to_string())
        )));
    }
    let ev_head = ev.get("head_sha").and_then(JsonValue::as_str).unwrap_or("");
    if !ev_head.eq_ignore_ascii_case(expected_head) {
        return Err(blocked(format!(
            "Evidence head_sha ({ev_head}) does not match expected HEAD ({expected_head})"
        )));
    }
    let ev_tid = ev
        .get("thread_id")
        .and_then(JsonValue::to_text_string)
        .unwrap_or_default();
    if ev_tid != thread_id {
        return Err(blocked(format!(
            "Evidence thread_id ({ev_tid}) does not match {thread_id}"
        )));
    }
    let ev_fix = ev
        .get("fix_commit")
        .and_then(JsonValue::as_str)
        .unwrap_or("");
    if !ev_fix.eq_ignore_ascii_case(fix_commit) {
        return Err(blocked(format!(
            "Evidence fix_commit ({ev_fix}) does not match {fix_commit}"
        )));
    }
    let basis = ev
        .get("resolution_basis")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .to_string();
    if !matches!(
        basis.as_str(),
        "CONFIRMED_FIXED" | "ALREADY_FIXED" | "DUPLICATE_FIXED"
    ) {
        return Err(blocked(format!(
            "Invalid evidence resolution_basis ({basis})"
        )));
    }
    let primary_thread_id = if basis == "DUPLICATE_FIXED" {
        ev.get("primary_thread_id")
            .and_then(JsonValue::as_str)
            .unwrap_or("")
            .to_string()
    } else {
        String::new()
    };
    if basis == "DUPLICATE_FIXED"
        && (!is_valid_id(&primary_thread_id) || primary_thread_id == thread_id)
    {
        return Err(blocked(
            "DUPLICATE_FIXED requires a distinct valid primary_thread_id".to_string(),
        ));
    }
    let target_raw = ev
        .get("target_path")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .trim();
    let target_path = validate_rel_path(target_raw, "evidence.target_path")?;
    let mut fixed_paths = Vec::new();
    if let Some(arr) = ev.get("fixed_paths").and_then(JsonValue::as_array) {
        for (i, item) in arr.iter().enumerate() {
            let p_str = item.as_str().unwrap_or("").trim();
            fixed_paths.push(validate_rel_path(
                p_str,
                &format!("evidence.fixed_paths[{i}]"),
            )?);
        }
    }
    let checked_command = ev
        .get("checked_command")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let summary = ev
        .get("summary")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .trim();
    if checked_command.is_empty() || summary.trim().is_empty() {
        return Err(blocked(
            "Evidence requires non-empty checked_command and summary".to_string(),
        ));
    }
    let receipt_rel = ev
        .get("verify_receipt_path")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .trim();
    if receipt_rel.is_empty() {
        return Err(blocked("Evidence requires verify_receipt_path".to_string()));
    }
    validate_raw_path_syntax(receipt_rel, "verify_receipt_path", true)?;
    let receipt_cand = if Path::new(receipt_rel).is_absolute() {
        crate::fs::resolve_unresolved_path(repo_root, receipt_rel)
    } else {
        repo_root.join(receipt_rel)
    };
    let receipt_full_path = validate_safe_path(
        &receipt_cand.to_string_lossy(),
        "verify_receipt_path",
        false,
        true,
        Some(MAX_FILE_BYTES),
    )?;
    assert_inside_dot_b3(repo_root, &receipt_full_path, ops)?;
    Ok(ResolveEvidence {
        basis,
        primary_thread_id,
        target_path,
        fixed_paths,
        checked_command,
        receipt_full_path,
    })
}

enum PrepareResult<T> {
    EarlyEmit {
        payload: JsonValue,
        audit_record: Option<Vec<(String, JsonValue)>>,
    },
    Proceed {
        state: T,
        pending_meta: Vec<(String, JsonValue)>,
        extra_ids: Vec<(String, JsonValue)>,
    },
}

struct MutationResult {
    created_id: Option<String>,
    require_id: bool,
}

#[allow(clippy::too_many_arguments)]
fn execute_guarded_mutation<T, P, B, M, V, S>(
    state_path: &Path,
    repo: &RepoSlug,
    pr_number: u64,
    expected_head: &str,
    action: &str,
    max_pages: u64,
    prepare: P,
    before_mutate: B,
    mutate: M,
    verify_remote_fn: V,
    on_success_payload: S,
) -> Result<PrExit, PrExit>
where
    P: FnOnce(&PrHeader) -> Result<PrepareResult<T>, PrExit>,
    B: FnOnce() -> Result<(), PrExit>,
    M: FnOnce(&T, &PrHeader) -> Result<MutationResult, PrExit>,
    V: FnOnce(&T, &PrHeader, &str, u64) -> Result<VerifyRemoteOutcome, PrExit>,
    S: FnOnce(&T, &PrHeader, Option<&str>, &VerifyRemoteOutcome) -> JsonValue,
{
    with_state_lock(state_path, action, || {
        let records = read_state_records(state_path)?;
        let pending = get_unresolved_pending_records(&records, &repo.full, pr_number);
        if !pending.is_empty() {
            let statuses: Vec<&str> = pending
                .iter()
                .map(|r| r.get("status").and_then(JsonValue::as_str).unwrap_or(""))
                .collect();
            return Err(err_blocked_before_write(
                "PR_RECONCILIATION_REQUIRED",
                format!(
                    "Unresolved prior operation(s) ({}) on {}#{pr_number} require reconciliation via reconcile subcommand",
                    statuses.join(", "),
                    repo.full
                ),
                vec![("pending_records".to_string(), JsonValue::Array(pending))],
            ));
        }

        let header = fetch_pr_header(&repo.owner, &repo.name, pr_number)?;
        assert_open_and_fresh_head(&header, expected_head)?;

        let prep = match prepare(&header)? {
            PrepareResult::EarlyEmit {
                payload,
                audit_record,
            } => {
                if let Some(rec) = audit_record {
                    let _ = append_state_record(state_path, rec, false);
                }
                return Ok(pr_emit(payload, EXIT_OK));
            }
            PrepareResult::Proceed {
                state,
                pending_meta,
                extra_ids,
            } => (state, pending_meta, extra_ids),
        };
        let (prep_state, pending_meta, extra_ids) = prep;

        let recheck_header = fetch_pr_header(&repo.owner, &repo.name, pr_number)?;
        assert_open_and_fresh_head(&recheck_header, expected_head)?;
        before_mutate()?;

        let op_id = format!("{action}-{}", unique_hex_token(8));
        let mut base_pending: Vec<(String, JsonValue)> = vec![
            ("op_id".to_string(), JsonValue::str(&op_id)),
            ("action".to_string(), JsonValue::str(action)),
            ("status".to_string(), JsonValue::str("PENDING")),
            ("repo".to_string(), JsonValue::str(&repo.full)),
            ("pr".to_string(), JsonValue::num_u64(pr_number)),
            ("actor".to_string(), JsonValue::str(&header.viewer)),
            ("reviewed_sha".to_string(), JsonValue::str(expected_head)),
        ];
        base_pending.extend(pending_meta);
        append_state_record(state_path, base_pending.clone(), true)?;

        let record_unverified =
            |created_id: Option<&str>, rec_detail: &str, err_msg: String| -> PrExit {
                let mut rec = with_replaced_status(&base_pending, "PR_POST_WRITE_UNVERIFIED");
                rec.push(("reconciliation_required".to_string(), JsonValue::Bool(true)));
                if !rec_detail.is_empty() && rec_detail != "missing_created_id"
                    || created_id.is_some()
                {
                    rec.push((
                        "created_id".to_string(),
                        created_id.map_or(JsonValue::Null, JsonValue::str),
                    ));
                }
                rec.push(("detail".to_string(), JsonValue::str(rec_detail)));
                let _ = append_state_record(state_path, rec, false);

                let mut extra = vec![
                    ("outcome".to_string(), JsonValue::str("mutated_unverified")),
                    ("mutated".to_string(), JsonValue::Bool(true)),
                    ("reconciliation_required".to_string(), JsonValue::Bool(true)),
                    ("op_id".to_string(), JsonValue::str(&op_id)),
                ];
                if let Some(cid) = created_id {
                    extra.push(("created_id".to_string(), JsonValue::str(cid)));
                }
                extra.extend(extra_ids.clone());
                pr_fail("PR_POST_WRITE_UNVERIFIED", err_msg, EXIT_ERROR, extra)
            };

        let mut_res = match mutate(&prep_state, &header) {
            Ok(mr) => mr,
            Err(err) => {
                if is_post_write_status(&err) {
                    return Err(err);
                }
                let reason = format_exit_reason(&err);
                return Err(record_unverified(
                    None,
                    &reason,
                    format!(
                        "Post-write step interrupted ({reason}); run reconcile before retrying"
                    ),
                ));
            }
        };
        let created_id = mut_res.created_id.filter(|s| !s.is_empty());
        if mut_res.require_id && created_id.is_none() {
            return Err(record_unverified(
                None,
                "missing_created_id",
                format!("{action} did not return a created object ID"),
            ));
        }

        let cid_str = created_id.as_deref().unwrap_or("");
        let v_res = match verify_remote_fn(&prep_state, &header, cid_str, max_pages) {
            Ok(vr) => vr,
            Err(err) => {
                if is_post_write_status(&err) {
                    return Err(err);
                }
                let reason = format_exit_reason(&err);
                return Err(record_unverified(
                    created_id.as_deref(),
                    &reason,
                    format!(
                        "Post-write step interrupted ({reason}); run reconcile before retrying"
                    ),
                ));
            }
        };

        if !v_res.ok {
            return Err(record_unverified(
                created_id.as_deref(),
                &v_res.reason,
                format!("Remote verification failed for {action} ({})", v_res.reason),
            ));
        }

        if v_res.post_head != expected_head || v_res.post_state != "OPEN" {
            let mut rec = with_replaced_status(&base_pending, "PR_POST_WRITE_HEAD_MOVED");
            rec.push(("reconciliation_required".to_string(), JsonValue::Bool(true)));
            rec.push((
                "created_id".to_string(),
                created_id
                    .as_deref()
                    .map_or(JsonValue::Null, JsonValue::str),
            ));
            rec.push(("remote_head".to_string(), JsonValue::str(&v_res.post_head)));
            rec.push((
                "remote_state".to_string(),
                JsonValue::str(&v_res.post_state),
            ));
            let _ = append_state_record(state_path, rec, false);
            let mut extra = vec![
                ("outcome".to_string(), JsonValue::str("mutated_but_stale")),
                ("mutated".to_string(), JsonValue::Bool(true)),
                ("reconciliation_required".to_string(), JsonValue::Bool(true)),
                ("op_id".to_string(), JsonValue::str(&op_id)),
            ];
            if let Some(cid) = created_id.as_deref() {
                extra.push(("created_id".to_string(), JsonValue::str(cid)));
            }
            extra.extend(extra_ids);
            extra.push(("expected_head".to_string(), JsonValue::str(expected_head)));
            extra.push(("remote_head".to_string(), JsonValue::str(&v_res.post_head)));
            extra.push((
                "remote_state".to_string(),
                JsonValue::str(&v_res.post_state),
            ));
            return Err(pr_fail(
                "PR_POST_WRITE_HEAD_MOVED",
                format!(
                    "PR state/HEAD changed concurrently after {action} (state={}, head={expected_head} -> {})",
                    v_res.post_state, v_res.post_head
                ),
                EXIT_BLOCKED,
                extra,
            ));
        }

        let final_payload = on_success_payload(&prep_state, &header, created_id.as_deref(), &v_res);
        let final_status = final_payload
            .get("status")
            .and_then(JsonValue::as_str)
            .unwrap_or("OK");
        let mut fin_rec = with_replaced_status(&base_pending, final_status);
        fin_rec.push((
            "reconciliation_required".to_string(),
            JsonValue::Bool(false),
        ));
        fin_rec.push((
            "created_id".to_string(),
            created_id
                .as_deref()
                .map_or(JsonValue::Null, JsonValue::str),
        ));
        fin_rec.push(("head_sha".to_string(), JsonValue::str(&v_res.post_head)));
        if let Err(err) = append_state_record(state_path, fin_rec, true) {
            let mut extra = vec![
                ("remote_result".to_string(), final_payload),
                ("mutated".to_string(), JsonValue::Bool(true)),
                ("verified_remote".to_string(), JsonValue::Bool(true)),
                ("journal_persisted".to_string(), JsonValue::Bool(false)),
                ("reconciliation_required".to_string(), JsonValue::Bool(true)),
                ("op_id".to_string(), JsonValue::str(&op_id)),
            ];
            if let Some(cid) = created_id.as_deref() {
                extra.push(("created_id".to_string(), JsonValue::str(cid)));
            }
            extra.extend(extra_ids);
            let cause = err
                .payload
                .get("error")
                .and_then(JsonValue::as_str)
                .unwrap_or("Failed to persist canonical state");
            return Err(pr_fail(
                "PR_FILE_GUARD",
                format!("Remote {action} verified but the journal update failed ({cause}); run reconcile before retrying"),
                EXIT_ERROR,
                extra,
            ));
        }
        Ok(pr_emit(final_payload, EXIT_OK))
    })
}

fn with_replaced_status(base: &[(String, JsonValue)], status: &str) -> Vec<(String, JsonValue)> {
    base.iter()
        .map(|(k, v)| {
            if k == "status" {
                (k.clone(), JsonValue::str(status))
            } else {
                (k.clone(), v.clone())
            }
        })
        .collect()
}

fn is_post_write_status(err: &PrExit) -> bool {
    matches!(
        err.payload.get("status").and_then(JsonValue::as_str),
        Some("PR_POST_WRITE_UNVERIFIED" | "PR_POST_WRITE_HEAD_MOVED")
    )
}

fn format_exit_reason(err: &PrExit) -> String {
    let st = err
        .payload
        .get("status")
        .and_then(JsonValue::as_str)
        .unwrap_or("");
    let msg = err
        .payload
        .get("error")
        .and_then(JsonValue::as_str)
        .unwrap_or("");
    format!("{st}: {msg}")
}

fn unique_ordered_authors(comments: &[ThreadComment]) -> Vec<JsonValue> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for c in comments {
        let author = c.author.as_deref().unwrap_or("unknown");
        if seen.insert(author) {
            out.push(JsonValue::str(frame_untrusted_text(author)));
        }
    }
    out
}

fn append_comment_version(
    entries: &mut Vec<(String, JsonValue)>,
    updated_at: Option<&str>,
    body: Option<&str>,
) {
    entries.push((
        "updated_at".to_string(),
        updated_at.map_or(JsonValue::Null, |value| {
            JsonValue::str(sanitize_untrusted_text(value))
        }),
    ));
    if let Some(body) = body {
        entries.push((
            "body".to_string(),
            JsonValue::str(frame_untrusted_text(body)),
        ));
        entries.push((
            "body_sha256".to_string(),
            JsonValue::str(sha256_utf8_hex(body)),
        ));
    }
}

fn review_comment_to_json(c: &ThreadComment) -> JsonValue {
    let mut entries = vec![("id".to_string(), JsonValue::str(&c.id))];
    if c.body.is_some() {
        entries.push((
            "author".to_string(),
            JsonValue::str(frame_untrusted_text(
                c.author.as_deref().unwrap_or("unknown"),
            )),
        ));
    }
    append_comment_version(&mut entries, c.updated_at.as_deref(), c.body.as_deref());
    JsonValue::Object(entries)
}

fn review_thread_to_json(t: &ReviewThread, use_total_count: bool) -> JsonValue {
    let comment_count = if use_total_count {
        JsonValue::num_i64(t.total_count)
    } else {
        JsonValue::num_u64(t.comments.len() as u64)
    };
    let mut entries = vec![
        ("id".to_string(), JsonValue::str(&t.id)),
        ("target_kind".to_string(), JsonValue::str("review_thread")),
        ("is_resolved".to_string(), JsonValue::Bool(t.is_resolved)),
        ("is_outdated".to_string(), JsonValue::Bool(t.is_outdated)),
        (
            "path".to_string(),
            JsonValue::str(frame_untrusted_text(&t.path)),
        ),
        (
            "line".to_string(),
            t.line.map_or(JsonValue::Null, JsonValue::num_i64),
        ),
        ("comment_count".to_string(), comment_count),
        (
            "authors".to_string(),
            JsonValue::Array(unique_ordered_authors(&t.comments)),
        ),
    ];
    entries.push((
        "comments".to_string(),
        JsonValue::Array(t.comments.iter().map(review_comment_to_json).collect()),
    ));
    if t.has_more_nested_comments {
        entries.push(("nested_comments_omitted".to_string(), JsonValue::Bool(true)));
    }
    JsonValue::Object(entries)
}

fn fetch_selected_feedback(
    repo: &RepoSlug,
    pr_number: u64,
    selected_ids: &[String],
    max_pages: u64,
    comments_only: bool,
) -> Result<(PrHeader, Vec<JsonValue>), PrExit> {
    let fragment = if comments_only {
        "... on PullRequestReviewComment {
            id author { login } body updatedAt
            pullRequest { number headRefOid state repository { nameWithOwner } }
        }"
    } else {
        "... on PullRequestReviewThread {
            id isResolved isOutdated path line originalLine
            pullRequest { number headRefOid state repository { nameWithOwner } }
            comments(first: 100) {
                totalCount pageInfo { hasNextPage endCursor } nodes { id author { login } body updatedAt }
            }
        }"
    };
    let query = format!("query($owner: String!, $repo: String!, $pr: Int!, $ids: [ID!]!) {{
        viewer {{ login }}
        repository(owner: $owner, name: $repo) {{ pullRequest(number: $pr) {{ number state headRefOid }} }}
        nodes(ids: $ids) {{ {fragment} }}
    }}");
    let mut header: Option<PrHeader> = None;
    let mut feedback = Vec::with_capacity(selected_ids.len());
    // Keep each request below the provider's node budget and bound response size.
    for ids in selected_ids.chunks(10) {
        let vars = JsonValue::obj(vec![
            ("owner".to_string(), JsonValue::str(&repo.owner)),
            ("repo".to_string(), JsonValue::str(&repo.name)),
            ("pr".to_string(), JsonValue::num_u64(pr_number)),
            (
                "ids".to_string(),
                JsonValue::Array(ids.iter().map(JsonValue::str).collect()),
            ),
        ]);
        let data = gh_graphql(&query, vars)?;
        let current = parse_pr_header(&data, &repo.owner, &repo.name, pr_number)?;
        let snapshot = (&*current.head_sha, &*current.state);
        check_feedback_snapshot(snapshot, header.as_ref().map(|h| (&*h.head_sha, &*h.state)))?;
        let nodes = data
            .get("nodes")
            .and_then(JsonValue::as_array)
            .filter(|nodes| nodes.len() == ids.len())
            .ok_or_else(|| err_simple("PR_API_ERROR", "Incomplete targeted feedback response"))?;
        for (id, node) in ids.iter().zip(nodes) {
            if comments_only {
                let pr = node.get("pullRequest");
                let owner_repo = pr
                    .and_then(|p| p.get("repository"))
                    .and_then(|r| r.get("nameWithOwner"))
                    .and_then(JsonValue::as_str);
                if node.get("id").and_then(JsonValue::as_str) != Some(id)
                    || pr.and_then(|p| p.get("number")).and_then(JsonValue::as_i64)
                        != Some(pr_number as i64)
                    || !owner_repo.is_some_and(|owner| owner.eq_ignore_ascii_case(&repo.full))
                {
                    return Err(err_simple(
                        "PR_TARGET_MISMATCH",
                        format!(
                            "Review comment {id} does not belong to {}#{pr_number}",
                            repo.full
                        ),
                    ));
                }
                read_feedback_snapshot(pr, Some(snapshot))?;
                if node.get("body").and_then(JsonValue::as_str).is_none() {
                    return Err(err_simple(
                        "PR_API_ERROR",
                        "Missing targeted review comment body",
                    ));
                }
                feedback.push(review_comment_to_json(&ThreadComment::from_json(
                    node, true,
                )));
                continue;
            }
            let Some(thread) = parse_review_thread_node(
                &repo.full,
                pr_number,
                id,
                node,
                max_pages,
                true,
                Some(snapshot),
            )?
            else {
                return Err(err_simple(
                    "PR_TARGET_MISMATCH",
                    format!(
                        "Review thread {id} does not belong to {}#{pr_number}",
                        repo.full
                    ),
                ));
            };
            feedback.push(review_thread_to_json(&thread, false));
        }
        header.get_or_insert(current);
    }
    let header = header.ok_or_else(|| err_simple("PR_INVALID_ARGS", "No feedback IDs supplied"))?;
    Ok((header, feedback))
}

fn handle_fetch(flags: &PrGithubFlags) -> Result<PrExit, PrExit> {
    let repo = validate_repo_flag(flags.str_opt("repo"))?;
    let pr_number = validate_pr_flag(flags.str_opt("pr"))?;
    let max_pages = validate_max_pages_flag(flags.str_opt("max-pages"))?;
    let include_resolved = flags.bool_flag("include-resolved");
    let include_bodies = flags.bool_flag("include-bodies");
    let mut selected_ids = Vec::new();
    let comments_only = flags.str_opt("comment-id").is_some();
    if comments_only && flags.str_opt("thread-id").is_some() {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            "Choose --thread-id or --comment-id",
        ));
    }
    let id_flag = if comments_only {
        "comment-id"
    } else {
        "thread-id"
    };
    if let Some(raw_ids) = flags.str_opt(id_flag) {
        let flag_name = format!("--{id_flag}");
        for part in raw_ids.split(',') {
            let trimmed = part.trim();
            if !trimmed.is_empty() {
                selected_ids.push(validate_id_flag(Some(trimmed), &flag_name)?);
            }
        }
    }

    if comments_only && selected_ids.is_empty() {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            "No review comment IDs supplied",
        ));
    }
    if !selected_ids.is_empty() {
        if selected_ids.len() > 50 {
            return Err(err_simple(
                "PR_INVALID_ARGS",
                format!("At most 50 --{id_flag} values allowed"),
            ));
        }
        let mut seen = BTreeSet::new();
        selected_ids.retain(|id| seen.insert(id.clone()));
        let (header, feedback) =
            fetch_selected_feedback(&repo, pr_number, &selected_ids, max_pages, comments_only)?;
        recheck_feedback_snapshot(&repo, pr_number, (&header.head_sha, &header.state))?;
        let (mode, count, key) = if comments_only {
            (
                "targeted_comments",
                "returned_review_comments",
                "review_comments",
            )
        } else {
            (
                "targeted_threads",
                "returned_review_threads",
                "review_threads",
            )
        };
        let payload = JsonValue::obj(vec![
            ("status".to_string(), JsonValue::str("PR_FETCH_OK")),
            ("retrieval_mode".to_string(), JsonValue::str(mode)),
            ("repo".to_string(), JsonValue::str(&repo.full)),
            ("pr".to_string(), JsonValue::num_u64(pr_number)),
            ("viewer".to_string(), JsonValue::str(&header.viewer)),
            ("untrusted_data_framed".to_string(), JsonValue::Bool(true)),
            (
                "pull_request".to_string(),
                JsonValue::obj(vec![
                    ("number".to_string(), JsonValue::num_u64(pr_number)),
                    ("state".to_string(), JsonValue::str(&header.state)),
                    ("head_sha".to_string(), JsonValue::str(&header.head_sha)),
                ]),
            ),
            (
                "counts".to_string(),
                JsonValue::obj(vec![
                    (count.to_string(), JsonValue::num_u64(feedback.len() as u64)),
                    ("general_comments".to_string(), JsonValue::num_u64(0)),
                ]),
            ),
            (key.to_string(), JsonValue::Array(feedback)),
            ("general_comments".to_string(), JsonValue::Array(Vec::new())),
        ]);
        return Ok(pr_emit(payload, EXIT_OK));
    }

    let (viewer, pr_meta, threads) = fetch_all_review_threads(
        &repo.owner,
        &repo.name,
        pr_number,
        max_pages,
        include_bodies,
        include_resolved,
    )?;
    let raw_gen = fetch_rest_paginated(
        &format!("repos/{}/issues/{pr_number}/comments", repo.full),
        max_pages,
    )?;
    recheck_feedback_snapshot(&repo, pr_number, (&pr_meta.head_sha, &pr_meta.state))?;
    let visible: Vec<&ReviewThread> = if include_resolved {
        threads.iter().collect()
    } else {
        threads.iter().filter(|t| !t.is_resolved).collect()
    };
    let review_threads: Vec<JsonValue> = visible
        .iter()
        .map(|t| review_thread_to_json(t, true))
        .collect();

    let general_comments: Vec<JsonValue> = raw_gen
        .iter()
        .map(|c| {
            let cid = c
                .get("id")
                .and_then(JsonValue::to_text_string)
                .unwrap_or_default();
            let html_url = c
                .get("html_url")
                .and_then(JsonValue::as_str)
                .map(sanitize_untrusted_url)
                .filter(|s| !s.is_empty())
                .map_or(JsonValue::Null, JsonValue::str);
            let author = c
                .get("user")
                .and_then(|u| u.get("login"))
                .and_then(JsonValue::as_str)
                .filter(|s| !s.is_empty())
                .unwrap_or("unknown");
            let mut entries = vec![
                ("id".to_string(), JsonValue::str(cid)),
                ("target_kind".to_string(), JsonValue::str("general_comment")),
                ("resolvable".to_string(), JsonValue::Bool(false)),
                ("html_url".to_string(), html_url),
                (
                    "author".to_string(),
                    JsonValue::str(frame_untrusted_text(author)),
                ),
            ];
            append_comment_version(
                &mut entries,
                c.get("updated_at").and_then(JsonValue::as_str),
                include_bodies.then(|| c.get("body").and_then(JsonValue::as_str).unwrap_or("")),
            );
            JsonValue::Object(entries)
        })
        .collect();

    let mut pr_entries = vec![
        ("number".to_string(), JsonValue::num_u64(pr_meta.number)),
        ("state".to_string(), JsonValue::str(&pr_meta.state)),
        ("head_sha".to_string(), JsonValue::str(&pr_meta.head_sha)),
        (
            "title".to_string(),
            JsonValue::str(frame_untrusted_text(&pr_meta.title)),
        ),
        (
            "base_ref".to_string(),
            JsonValue::str(frame_untrusted_text(&pr_meta.base_ref_name)),
        ),
        (
            "head_ref".to_string(),
            JsonValue::str(frame_untrusted_text(&pr_meta.head_ref_name)),
        ),
    ];
    if include_bodies {
        pr_entries.push((
            "body".to_string(),
            JsonValue::str(frame_untrusted_text(pr_meta.body.as_deref().unwrap_or(""))),
        ));
    }

    let retrieval_mode = if include_bodies {
        "full_with_bodies"
    } else {
        "metadata_first"
    };
    let payload = JsonValue::obj(vec![
        ("status".to_string(), JsonValue::str("PR_FETCH_OK")),
        ("retrieval_mode".to_string(), JsonValue::str(retrieval_mode)),
        ("repo".to_string(), JsonValue::str(&repo.full)),
        ("pr".to_string(), JsonValue::num_u64(pr_number)),
        ("viewer".to_string(), JsonValue::str(&viewer)),
        ("untrusted_data_framed".to_string(), JsonValue::Bool(true)),
        (
            "include_resolved".to_string(),
            JsonValue::Bool(include_resolved),
        ),
        (
            "include_bodies".to_string(),
            JsonValue::Bool(include_bodies),
        ),
        ("pull_request".to_string(), JsonValue::Object(pr_entries)),
        (
            "counts".to_string(),
            JsonValue::obj(vec![
                (
                    "total_review_threads".to_string(),
                    JsonValue::num_u64(threads.len() as u64),
                ),
                (
                    "returned_review_threads".to_string(),
                    JsonValue::num_u64(review_threads.len() as u64),
                ),
                (
                    "general_comments".to_string(),
                    JsonValue::num_u64(general_comments.len() as u64),
                ),
            ]),
        ),
        (
            "review_threads".to_string(),
            JsonValue::Array(review_threads),
        ),
        (
            "general_comments".to_string(),
            JsonValue::Array(general_comments),
        ),
    ]);
    Ok(pr_emit(payload, EXIT_OK))
}

fn parse_expected_inline_from_record(rec: &JsonValue) -> Vec<InlineCommentSpec> {
    let Some(arr) = rec.get("expected_inline").and_then(JsonValue::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let path = item.get("path").and_then(JsonValue::as_str)?.to_string();
            let line = item.get("line").and_then(JsonValue::as_i64)?;
            let side = item
                .get("side")
                .and_then(JsonValue::as_str)
                .unwrap_or("RIGHT")
                .to_string();
            let body = item
                .get("body")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_string();
            Some(InlineCommentSpec {
                path,
                line,
                side,
                body,
            })
        })
        .collect()
}

fn handle_reconcile(flags: &PrGithubFlags) -> Result<PrExit, PrExit> {
    let repo = validate_repo_flag(flags.str_opt("repo"))?;
    let pr_number = validate_pr_flag(flags.str_opt("pr"))?;
    let max_pages = validate_max_pages_flag(flags.str_opt("max-pages"))?;
    let git_ctx = resolve_git_context(flags.str_opt("repo-root"))?;
    assert_mutation_owner_allowed(&git_ctx, "reconcile", flags.str_opt("repo-root"))?;
    let state_path = resolve_canonical_state_path(&git_ctx.git_common_dir, &repo.full, pr_number)?;

    with_state_lock(&state_path, "reconcile", || {
        let records = read_state_records(&state_path)?;
        let pending = get_unresolved_pending_records(&records, &repo.full, pr_number);
        if pending.is_empty() {
            return Ok(pr_emit(
                JsonValue::obj(vec![
                    ("status".to_string(), JsonValue::str("PR_RECONCILE_OK")),
                    ("repo".to_string(), JsonValue::str(&repo.full)),
                    ("pr".to_string(), JsonValue::num_u64(pr_number)),
                    ("reconciled_count".to_string(), JsonValue::num_u64(0)),
                    ("outcomes".to_string(), JsonValue::Array(Vec::new())),
                ]),
                EXIT_OK,
            ));
        }

        let header = fetch_pr_header(&repo.owner, &repo.name, pr_number)?;
        let snapshot = (&*header.head_sha, &*header.state);
        check_feedback_snapshot(snapshot, None)?;
        let mut outcomes = Vec::with_capacity(pending.len());
        let mut state_updates: Vec<Vec<(String, JsonValue)>> = Vec::new();
        let mut has_uncertain = false;
        let mut threads_cache: HashMap<String, Option<Vec<IdemCandidate>>> = HashMap::new();
        let mut issue_comments_cache = None;
        let mut pull_reviews_cache = None;
        let mut has_rest_absence = false;

        let classify_found =
            |v: &VerifyRemoteOutcome, reviewed_sha: &str, label: &str| -> (String, String) {
                if !v.ok {
                    return ("UNCERTAIN".to_string(), v.reason.clone());
                }
                if check_feedback_snapshot((&v.post_head, &v.post_state), None).is_err() {
                    return (
                        "UNCERTAIN".to_string(),
                        "invalid_verifier_snapshot".to_string(),
                    );
                }
                if v.post_head == reviewed_sha && v.post_state == "OPEN" {
                    return ("CONFIRMED_SUCCESS".to_string(), format!("verified_{label}"));
                }
                (
                    "STALE_MUTATION".to_string(),
                    format!(
                        "{label}_on_moved_or_nonopen_pr({},{})",
                        v.post_state, v.post_head
                    ),
                )
            };

        for rec in &pending {
            let op_id = rec
                .get("op_id")
                .and_then(JsonValue::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("__missing_op_unknown")
                .to_string();
            let action = rec
                .get("action")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_string();
            let rec_status = rec.get("status").and_then(JsonValue::as_str).unwrap_or("");
            let reviewed_sha = rec
                .get("reviewed_sha")
                .and_then(JsonValue::as_str)
                .unwrap_or("")
                .to_string();
            let persisted_actor = rec.get("actor").and_then(JsonValue::as_str);
            let actor = persisted_actor
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&header.viewer)
                .to_string();
            let key = rec.get("key").and_then(JsonValue::as_str).unwrap_or("");
            let op_hash = rec.get("op_hash").and_then(JsonValue::as_str).unwrap_or("");
            let marker = if !key.is_empty() && !op_hash.is_empty() {
                format!("<!-- pr-key:{key};op={op_hash} -->")
            } else {
                String::new()
            };
            let target_id = rec
                .get("target_id")
                .and_then(JsonValue::to_text_string)
                .unwrap_or_default();
            let target_kind = rec
                .get("target_kind")
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            let transport = rec
                .get("transport")
                .and_then(JsonValue::as_str)
                .unwrap_or("");
            let recorded_created_id = rec
                .get("created_id")
                .and_then(JsonValue::to_text_string)
                .filter(|s| !s.is_empty());
            let mut resolved_id = recorded_created_id.clone();
            let mut outcome = "UNCERTAIN".to_string();
            let mut detail = "unverifiable_record".to_string();

            if action == "resolve" && !target_id.is_empty() {
                let spec = VerifyRemoteSpec {
                    kind: "resolve_thread",
                    repo: &repo.full,
                    pr: pr_number,
                    viewer: &actor,
                    created_id: "",
                    thread_id: &target_id,
                    expected_head: "",
                    expected_body: None,
                    expected_body_sha256: "",
                    marker: "",
                    event: "",
                    expected_inline: &[],
                    need_post_header: true,
                };
                let v = verify_remote_object(&spec, max_pages)?;
                if !v.found {
                    outcome = "UNCERTAIN".to_string();
                    detail = "thread_not_found".to_string();
                } else if v.ok {
                    (outcome, detail) = classify_found(&v, &reviewed_sha, "resolve");
                } else if v.resolution == Some(false)
                    && (rec_status == "PENDING" || rec_status == "PR_POST_WRITE_UNVERIFIED")
                {
                    if !v.post_head.eq_ignore_ascii_case(&header.head_sha)
                        || v.post_state != header.state
                    {
                        outcome = "UNCERTAIN".to_string();
                        detail = "stale_verifier_snapshot".to_string();
                    } else {
                        outcome = "CONFIRMED_ABSENCE".to_string();
                        detail = "thread_still_unresolved".to_string();
                    }
                } else {
                    outcome = "UNCERTAIN".to_string();
                    detail = v.reason;
                }
            } else if (action == "reply" && target_kind == "review_thread" && !target_id.is_empty())
                || (action == "reply" && target_kind == "general_comment")
                || (action == "comment"
                    && (transport == "issue_comment" || transport == "pull_review"))
            {
                let kind = if target_kind == "review_thread" {
                    "review_thread_reply"
                } else if transport == "pull_review" {
                    "pull_review"
                } else {
                    "issue_comment"
                };
                let mut absence_blocker = None;
                if resolved_id.is_none() && !marker.is_empty() {
                    if let Some(original_actor) = persisted_actor.filter(|s| !s.trim().is_empty()) {
                        let candidates = if kind == "review_thread_reply" {
                            if let std::collections::hash_map::Entry::Vacant(entry) =
                                threads_cache.entry(target_id.clone())
                            {
                                let thread = fetch_single_review_thread(
                                    &repo.full,
                                    pr_number,
                                    &target_id,
                                    max_pages,
                                    true,
                                    Some(snapshot),
                                )?;
                                entry.insert(thread.map(thread_idem_candidates).transpose()?);
                            }
                            threads_cache.get(&target_id).and_then(Option::as_deref)
                        } else {
                            let (cache, endpoint) = if kind == "issue_comment" {
                                (
                                    &mut issue_comments_cache,
                                    format!("repos/{}/issues/{pr_number}/comments", repo.full),
                                )
                            } else {
                                (
                                    &mut pull_reviews_cache,
                                    format!("repos/{}/pulls/{pr_number}/reviews", repo.full),
                                )
                            };
                            if cache.is_none() {
                                *cache =
                                    Some(fetch_rest_idem_candidates(&endpoint, kind, max_pages)?);
                            }
                            cache.as_deref()
                        };
                        match candidates {
                            Some(items) => {
                                match find_reconciliation_candidate(items, original_actor, &marker)
                                {
                                    Ok(id) => resolved_id = id,
                                    Err(reason) => absence_blocker = Some(reason),
                                }
                            }
                            None => absence_blocker = Some("missing_or_unidentified_thread"),
                        };
                    } else {
                        absence_blocker = Some("missing_original_actor");
                    }
                }

                if let Some(cid) = resolved_id.as_deref() {
                    if !is_valid_id(cid) {
                        outcome = "UNCERTAIN".to_string();
                        detail = "invalid_recorded_created_id".to_string();
                    } else if let Some(original_actor) =
                        persisted_actor.filter(|s| !s.trim().is_empty())
                    {
                        let body_sha = rec
                            .get("body_sha256")
                            .and_then(JsonValue::as_str)
                            .unwrap_or("");
                        let ev = rec.get("event").and_then(JsonValue::as_str).unwrap_or("");
                        let exp_inline = parse_expected_inline_from_record(rec);
                        let spec = VerifyRemoteSpec {
                            kind,
                            repo: &repo.full,
                            pr: pr_number,
                            viewer: original_actor,
                            created_id: cid,
                            thread_id: &target_id,
                            expected_head: &reviewed_sha,
                            expected_body: None,
                            expected_body_sha256: body_sha,
                            marker: &marker,
                            event: ev,
                            expected_inline: &exp_inline,
                            need_post_header: true,
                        };
                        let v = verify_remote_object(&spec, max_pages)?;
                        if !v.found {
                            outcome = "UNCERTAIN".to_string();
                            detail = "recorded_id_missing_remotely".to_string();
                        } else {
                            (outcome, detail) = classify_found(&v, &reviewed_sha, kind);
                        }
                    } else {
                        outcome = "UNCERTAIN".to_string();
                        detail = "missing_original_actor".to_string();
                    }
                } else if let Some(reason) = absence_blocker {
                    detail = reason.to_string();
                } else if (rec_status == "PENDING"
                    || (rec_status == "PR_POST_WRITE_UNVERIFIED" && recorded_created_id.is_none()))
                    && !marker.is_empty()
                {
                    // E1: Unblock PR_POST_WRITE_UNVERIFIED records with null created_id when
                    // remote scan confirms the operation never materialized (non-null created_id
                    // that vanished remains UNCERTAIN above).
                    outcome = "CONFIRMED_ABSENCE".to_string();
                    detail = format!("no_matching_{kind}_found");
                    has_rest_absence |= kind != "review_thread_reply";
                } else {
                    outcome = "UNCERTAIN".to_string();
                    detail = "missing_identity_for_reconciliation".to_string();
                }
            }

            let created_id_json = resolved_id
                .as_deref()
                .map_or(JsonValue::Null, JsonValue::str);
            outcomes.push(JsonValue::obj(vec![
                ("op_id".to_string(), JsonValue::str(&op_id)),
                ("action".to_string(), JsonValue::str(&action)),
                ("outcome".to_string(), JsonValue::str(&outcome)),
                ("detail".to_string(), JsonValue::str(&detail)),
                ("created_id".to_string(), created_id_json.clone()),
                ("reviewed_sha".to_string(), JsonValue::str(&reviewed_sha)),
                ("remote_head".to_string(), JsonValue::str(&header.head_sha)),
                ("remote_state".to_string(), JsonValue::str(&header.state)),
            ]));

            if outcome == "CONFIRMED_SUCCESS" {
                state_updates.push(vec![
                    ("op_id".to_string(), JsonValue::str(&op_id)),
                    ("action".to_string(), JsonValue::str("reconcile")),
                    ("status".to_string(), JsonValue::str("RECONCILED_CONFIRMED")),
                    ("repo".to_string(), JsonValue::str(&repo.full)),
                    ("pr".to_string(), JsonValue::num_u64(pr_number)),
                    ("created_id".to_string(), created_id_json),
                    ("remote_head".to_string(), JsonValue::str(&header.head_sha)),
                ]);
            } else if outcome == "CONFIRMED_ABSENCE" {
                state_updates.push(vec![
                    ("op_id".to_string(), JsonValue::str(&op_id)),
                    ("action".to_string(), JsonValue::str("reconcile")),
                    ("status".to_string(), JsonValue::str("RECONCILED_ABSENT")),
                    ("repo".to_string(), JsonValue::str(&repo.full)),
                    ("pr".to_string(), JsonValue::num_u64(pr_number)),
                    ("remote_head".to_string(), JsonValue::str(&header.head_sha)),
                ]);
            } else if outcome == "STALE_MUTATION" {
                state_updates.push(vec![
                    ("op_id".to_string(), JsonValue::str(&op_id)),
                    ("action".to_string(), JsonValue::str("reconcile")),
                    ("status".to_string(), JsonValue::str("RECONCILED_STALE")),
                    ("repo".to_string(), JsonValue::str(&repo.full)),
                    ("pr".to_string(), JsonValue::num_u64(pr_number)),
                    ("created_id".to_string(), created_id_json),
                    ("reviewed_sha".to_string(), JsonValue::str(&reviewed_sha)),
                    ("remote_head".to_string(), JsonValue::str(&header.head_sha)),
                ]);
            } else {
                has_uncertain = true;
            }
        }

        if has_rest_absence {
            recheck_feedback_snapshot(&repo, pr_number, snapshot)?;
        }
        append_state_records(&state_path, state_updates, true)?;

        if has_uncertain {
            return Err(pr_fail(
                "PR_RECONCILIATION_UNCERTAIN",
                "One or more pending operations could not be safely reconciled; dependent writes remain blocked",
                EXIT_BLOCKED,
                vec![
                    ("repo".to_string(), JsonValue::str(&repo.full)),
                    ("pr".to_string(), JsonValue::num_u64(pr_number)),
                    ("remote_head".to_string(), JsonValue::str(&header.head_sha)),
                    ("outcomes".to_string(), JsonValue::Array(outcomes)),
                ],
            ));
        }

        Ok(pr_emit(
            JsonValue::obj(vec![
                ("status".to_string(), JsonValue::str("PR_RECONCILE_OK")),
                ("repo".to_string(), JsonValue::str(&repo.full)),
                ("pr".to_string(), JsonValue::num_u64(pr_number)),
                ("remote_head".to_string(), JsonValue::str(&header.head_sha)),
                (
                    "reconciled_count".to_string(),
                    JsonValue::num_u64(outcomes.len() as u64),
                ),
                ("outcomes".to_string(), JsonValue::Array(outcomes)),
            ]),
            EXIT_OK,
        ))
    })
}

fn format_general_reply_with_ref(
    raw_body: &str,
    target_id: &str,
    html_url: Option<&str>,
) -> String {
    let clean = normalize_text(raw_body);
    let url_present = html_url.is_some_and(|u| !u.is_empty() && clean.contains(u));
    if url_present || clean.contains(&format!("#issuecomment-{target_id}")) {
        return clean;
    }
    let ref_line = match html_url {
        Some(u)
            if u.get(..7)
                .is_some_and(|p| p.eq_ignore_ascii_case("http://"))
                || u.get(..8)
                    .is_some_and(|p| p.eq_ignore_ascii_case("https://")) =>
        {
            format!("> Replying to [comment #{target_id}]({u})")
        }
        _ => format!("> Replying to comment #{target_id} (#issuecomment-{target_id})"),
    };
    format!("{ref_line}\n\n{clean}")
}

struct ReplyPrep {
    base_body: String,
    final_body: String,
    identity: OpIdentity,
    target_url: Option<String>,
}

fn handle_reply(flags: &PrGithubFlags) -> Result<PrExit, PrExit> {
    let repo = validate_repo_flag(flags.str_opt("repo"))?;
    let pr_number = validate_pr_flag(flags.str_opt("pr"))?;
    let expected_head = validate_sha_flag(flags.str_opt("expected-head"), "--expected-head")?;
    let target_kind = flags.str_opt("target-kind").unwrap_or("");
    if !matches!(target_kind, "review_thread" | "general_comment") {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            "Invalid --target-kind (expected review_thread|general_comment)",
        ));
    }
    let target_id = validate_id_flag(flags.str_opt("target-id"), "--target-id")?;
    let body_file = flags.str_opt("body-file").unwrap_or("");
    let raw_body = read_safe_input_file(body_file, "--body-file", MAX_FILE_BYTES)?;
    if raw_body.trim().is_empty() {
        return Err(err_simple("PR_INVALID_ARGS", "--body-file is empty"));
    }
    let explicit_key = validate_key_flag(flags.str_opt("idempotency-key"))?;
    let max_pages = validate_max_pages_flag(flags.str_opt("max-pages"))?;
    let is_draft = flags.bool_flag("draft");
    let auth_write = flags.bool_flag("authorize-write");
    if is_draft && auth_write {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            "--draft cannot be combined with --authorize-write",
        ));
    }

    if is_draft {
        let preview_base = if target_kind == "general_comment" {
            format_general_reply_with_ref(&raw_body, &target_id, None)
        } else {
            normalize_text(&raw_body)
        };
        let id_obj = compute_operation_identity(
            &repo.full,
            pr_number,
            "draft",
            "reply",
            target_kind,
            &target_id,
            &expected_head,
            "",
            "",
            &preview_base,
            &explicit_key,
        );
        let preview = append_marker(&preview_base, &id_obj.marker);
        if preview.chars().count() > MAX_BODY_CHARS {
            return Err(err_simple(
                "PR_FILE_GUARD",
                format!("Reply body exceeds {MAX_BODY_CHARS} chars"),
            ));
        }
        return Ok(pr_emit(
            JsonValue::obj(vec![
                ("status".to_string(), JsonValue::str("PR_DRAFT_OK")),
                ("action".to_string(), JsonValue::str("reply")),
                ("mutated".to_string(), JsonValue::Bool(false)),
                ("repo".to_string(), JsonValue::str(&repo.full)),
                ("pr".to_string(), JsonValue::num_u64(pr_number)),
                ("expected_head".to_string(), JsonValue::str(&expected_head)),
                ("target_kind".to_string(), JsonValue::str(target_kind)),
                ("target_id".to_string(), JsonValue::str(&target_id)),
                ("idempotency_key".to_string(), JsonValue::str(&id_obj.key)),
                (
                    "operation_hash".to_string(),
                    JsonValue::str(&id_obj.op_hash),
                ),
                ("body_preview".to_string(), JsonValue::str(preview)),
            ]),
            EXIT_OK,
        ));
    }

    if !auth_write {
        return Err(err_blocked_before_write(
            "PR_AUTH_REQUIRED",
            "Explicit --authorize-write is required to post a PR reply (or use --draft)",
            Vec::new(),
        ));
    }

    let git_ctx = resolve_git_context(flags.str_opt("repo-root"))?;
    assert_mutation_owner_allowed(&git_ctx, "reply", flags.str_opt("repo-root"))?;
    let state_path = resolve_canonical_state_path(&git_ctx.git_common_dir, &repo.full, pr_number)?;

    execute_guarded_mutation(
        &state_path,
        &repo,
        pr_number,
        &expected_head,
        "reply",
        max_pages,
        |header| {
            let mut target_url: Option<String> = None;
            let mut base_body = normalize_text(&raw_body);
            let scan_items = if target_kind == "review_thread" {
                let Some(thread) = fetch_single_review_thread(
                    &repo.full,
                    pr_number,
                    &target_id,
                    max_pages,
                    true,
                    Some((&header.head_sha, &header.state)),
                )?
                else {
                    return Err(err_simple(
                        "PR_TARGET_MISMATCH",
                        format!(
                            "Review thread {target_id} does not belong to {}#{pr_number}",
                            repo.full
                        ),
                    ));
                };
                thread_idem_candidates(thread)?
            } else {
                let t_res = gh_rest_get(
                    &format!("repos/{}/issues/comments/{target_id}", repo.full),
                    true,
                )?;
                let GhResponse::Data(Some(t_data)) = t_res else {
                    return Err(err_simple(
                        "PR_TARGET_MISMATCH",
                        format!(
                            "General PR comment {target_id} does not belong to {}#{pr_number}",
                            repo.full
                        ),
                    ));
                };
                let tid_str = t_data
                    .get("id")
                    .and_then(JsonValue::to_text_string)
                    .unwrap_or_default();
                let issue_url = t_data
                    .get("issue_url")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("");
                if tid_str != target_id || !issue_url_matches_pr(issue_url, &repo.full, pr_number) {
                    return Err(err_simple(
                        "PR_TARGET_MISMATCH",
                        format!(
                            "General PR comment {target_id} does not belong to {}#{pr_number}",
                            repo.full
                        ),
                    ));
                }
                target_url = t_data
                    .get("html_url")
                    .and_then(JsonValue::as_str)
                    .map(sanitize_untrusted_url)
                    .filter(|s| !s.is_empty());
                base_body =
                    format_general_reply_with_ref(&raw_body, &target_id, target_url.as_deref());
                fetch_rest_idem_candidates(
                    &format!("repos/{}/issues/{pr_number}/comments", repo.full),
                    "issue_comment",
                    max_pages,
                )?
            };

            let identity = compute_operation_identity(
                &repo.full,
                pr_number,
                &header.viewer,
                "reply",
                target_kind,
                &target_id,
                &expected_head,
                "",
                "",
                &base_body,
                &explicit_key,
            );
            let final_body = append_marker(&base_body, &identity.marker);
            if final_body.chars().count() > MAX_BODY_CHARS {
                return Err(err_simple(
                    "PR_FILE_GUARD",
                    format!("Reply body exceeds {MAX_BODY_CHARS} chars"),
                ));
            }

            let v_kind = if target_kind == "review_thread" {
                "review_thread_reply"
            } else {
                "issue_comment"
            };
            let v_tid = if target_kind == "review_thread" {
                target_id.as_str()
            } else {
                ""
            };
            let idem = check_idempotency_with_revalidation(
                &scan_items,
                &header.viewer,
                &identity,
                |cand, exp_marker| {
                    let spec = VerifyRemoteSpec {
                        kind: v_kind,
                        repo: &repo.full,
                        pr: pr_number,
                        viewer: &header.viewer,
                        created_id: &cand.id,
                        thread_id: v_tid,
                        expected_head: "",
                        expected_body: Some(&base_body),
                        expected_body_sha256: "",
                        marker: exp_marker,
                        event: "",
                        expected_inline: &[],
                        need_post_header: false,
                    };
                    verify_remote_object(&spec, max_pages)
                },
            )?;

            match idem {
                IdemStatus::Collision { existing_id } => Err(err_blocked_before_write(
                    "PR_KEY_COLLISION",
                    format!(
                        "Idempotency key {} already used for a different operation ({existing_id})",
                        identity.key
                    ),
                    vec![
                        ("existing_comment_id".to_string(), JsonValue::str(existing_id)),
                        ("key".to_string(), JsonValue::str(&identity.key)),
                    ],
                )),
                IdemStatus::RemoteMismatch {
                    existing_id,
                    reason,
                } => Err(err_blocked_before_write(
                    "PR_REMOTE_STATE_MISMATCH",
                    format!(
                        "Existing remote comment {existing_id} with marker {} does not match expected content/target ({reason})",
                        identity.key
                    ),
                    vec![
                        ("existing_comment_id".to_string(), JsonValue::str(existing_id)),
                        ("key".to_string(), JsonValue::str(&identity.key)),
                    ],
                )),
                IdemStatus::Match { existing_id } => Ok(PrepareResult::EarlyEmit {
                    payload: JsonValue::obj(vec![
                        ("status".to_string(), JsonValue::str("PR_IDEMPOTENT_SKIP")),
                        ("action".to_string(), JsonValue::str("reply")),
                        ("mutated".to_string(), JsonValue::Bool(false)),
                        ("target_kind".to_string(), JsonValue::str(target_kind)),
                        ("target_id".to_string(), JsonValue::str(&target_id)),
                        ("key".to_string(), JsonValue::str(&identity.key)),
                        (
                            "operation_hash".to_string(),
                            JsonValue::str(&identity.op_hash),
                        ),
                        (
                            "existing_comment_id".to_string(),
                            JsonValue::str(&existing_id),
                        ),
                    ]),
                    audit_record: Some(vec![
                        (
                            "op_id".to_string(),
                            JsonValue::str(format!("skip-{}", identity.op_hash)),
                        ),
                        ("action".to_string(), JsonValue::str("reply")),
                        ("status".to_string(), JsonValue::str("PR_IDEMPOTENT_SKIP")),
                        ("repo".to_string(), JsonValue::str(&repo.full)),
                        ("pr".to_string(), JsonValue::num_u64(pr_number)),
                        ("target_kind".to_string(), JsonValue::str(target_kind)),
                        ("target_id".to_string(), JsonValue::str(&target_id)),
                        ("key".to_string(), JsonValue::str(&identity.key)),
                        ("op_hash".to_string(), JsonValue::str(&identity.op_hash)),
                        ("comment_id".to_string(), JsonValue::str(existing_id)),
                    ]),
                }),
                IdemStatus::None => {
                    let body_sha = sha256_utf8_hex(&strip_markers(&base_body));
                    Ok(PrepareResult::Proceed {
                        pending_meta: vec![
                            ("target_kind".to_string(), JsonValue::str(target_kind)),
                            ("target_id".to_string(), JsonValue::str(&target_id)),
                            ("key".to_string(), JsonValue::str(&identity.key)),
                            ("op_hash".to_string(), JsonValue::str(&identity.op_hash)),
                            ("body_sha256".to_string(), JsonValue::str(body_sha)),
                        ],
                        extra_ids: vec![("target_id".to_string(), JsonValue::str(&target_id))],
                        state: ReplyPrep {
                            base_body,
                            final_body,
                            identity,
                            target_url,
                        },
                    })
                }
            }
        },
        || Ok(()),
        |prep, _header| {
            if target_kind == "review_thread" {
                let m = "mutation($threadId: ID!, $body: String!) { addPullRequestReviewThreadReply(input: { pullRequestReviewThreadId: $threadId, body: $body }) { comment { id url } } }";
                let vars = JsonValue::obj(vec![
                    ("threadId".to_string(), JsonValue::str(&target_id)),
                    ("body".to_string(), JsonValue::str(&prep.final_body)),
                ]);
                let res = gh_graphql(m, vars)?;
                let cid = res
                    .get("addPullRequestReviewThreadReply")
                    .and_then(|a| a.get("comment"))
                    .and_then(|c| c.get("id"))
                    .and_then(JsonValue::to_text_string);
                Ok(MutationResult {
                    created_id: cid,
                    require_id: true,
                })
            } else {
                let body =
                    JsonValue::obj(vec![("body".to_string(), JsonValue::str(&prep.final_body))]);
                let res = gh_rest_post(
                    &format!("repos/{}/issues/{pr_number}/comments", repo.full),
                    &body,
                )?;
                let cid = res
                    .as_ref()
                    .and_then(|v| v.get("id"))
                    .and_then(JsonValue::to_text_string);
                Ok(MutationResult {
                    created_id: cid,
                    require_id: true,
                })
            }
        },
        |prep, header, created_id, pages| {
            let spec = VerifyRemoteSpec {
                kind: if target_kind == "review_thread" {
                    "review_thread_reply"
                } else {
                    "issue_comment"
                },
                repo: &repo.full,
                pr: pr_number,
                viewer: &header.viewer,
                created_id,
                thread_id: if target_kind == "review_thread" {
                    target_id.as_str()
                } else {
                    ""
                },
                expected_head: "",
                expected_body: Some(&prep.base_body),
                expected_body_sha256: "",
                marker: &prep.identity.marker,
                event: "",
                expected_inline: &[],
                need_post_header: true,
            };
            verify_remote_object(&spec, pages)
        },
        |prep, _header, created_id, v_res| {
            let mut entries = vec![
                ("status".to_string(), JsonValue::str("PR_REPLY_OK")),
                ("action".to_string(), JsonValue::str("reply")),
                ("mutated".to_string(), JsonValue::Bool(true)),
                ("repo".to_string(), JsonValue::str(&repo.full)),
                ("pr".to_string(), JsonValue::num_u64(pr_number)),
                ("target_kind".to_string(), JsonValue::str(target_kind)),
                ("target_id".to_string(), JsonValue::str(&target_id)),
            ];
            if let Some(u) = prep.target_url.as_deref() {
                entries.push(("referenced_url".to_string(), JsonValue::str(u)));
            }
            entries.push((
                "comment_id".to_string(),
                JsonValue::str(created_id.unwrap_or("")),
            ));
            entries.push((
                "idempotency_key".to_string(),
                JsonValue::str(&prep.identity.key),
            ));
            entries.push((
                "operation_hash".to_string(),
                JsonValue::str(&prep.identity.op_hash),
            ));
            entries.push(("verified_remote".to_string(), JsonValue::Bool(true)));
            entries.push((
                "verified_head".to_string(),
                JsonValue::str(&v_res.post_head),
            ));
            JsonValue::Object(entries)
        },
    )
}

fn handle_resolve(flags: &PrGithubFlags, ops: &PrGuardOps) -> Result<PrExit, PrExit> {
    let repo = validate_repo_flag(flags.str_opt("repo"))?;
    let pr_number = validate_pr_flag(flags.str_opt("pr"))?;
    let expected_head = validate_sha_flag(flags.str_opt("expected-head"), "--expected-head")?;
    let thread_id = validate_id_flag(flags.str_opt("thread-id"), "--thread-id")?;
    let fix_commit = validate_sha_flag(flags.str_opt("fix-commit"), "--fix-commit")?;
    let max_pages = validate_max_pages_flag(flags.str_opt("max-pages"))?;
    let is_draft = flags.bool_flag("draft");
    let auth_resolve = flags.bool_flag("authorize-resolve");

    if is_draft && auth_resolve {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            "--draft cannot be combined with --authorize-resolve",
        ));
    }
    if thread_id.bytes().all(|b| b.is_ascii_digit()) || thread_id.starts_with("IC_") {
        return Err(err_simple(
            "PR_NOT_RESOLVABLE",
            format!("General PR comments ({thread_id}) cannot be resolved as review threads"),
        ));
    }

    let git_ctx = resolve_git_context(flags.str_opt("repo-root"))?;
    if !is_draft {
        if !auth_resolve {
            return Err(err_blocked_before_write(
                "PR_AUTH_REQUIRED",
                "Explicit --authorize-resolve is required to resolve a review thread (or use --draft)",
                Vec::new(),
            ));
        }
        assert_mutation_owner_allowed(&git_ctx, "resolve", flags.str_opt("repo-root"))?;
    }
    let Some(evidence_file) = flags.str_opt("evidence-file") else {
        return Err(err_blocked_before_write(
            "PR_VERIFY_REQUIRED",
            "--evidence-file (bound to repo, PR, HEAD, thread, fix commit, and canonical b3-verify-v1 receipt) is required",
            Vec::new(),
        ));
    };

    let evidence = parse_resolve_evidence(
        evidence_file,
        &git_ctx.repo_root,
        &repo.full,
        pr_number,
        &expected_head,
        &thread_id,
        &fix_commit,
        ops,
    )?;
    let mut paths_to_verify = Vec::new();
    let mut seen_paths = BTreeSet::new();
    for p in std::iter::once(&evidence.target_path).chain(evidence.fixed_paths.iter()) {
        if seen_paths.insert(p.clone()) {
            paths_to_verify.push(p.clone());
        }
    }
    let initial_receipt_digest = hash_safe_receipt(&evidence.receipt_full_path).unwrap_or_default();
    let guard_message = RefCell::new(run_canonical_verify_check(
        &git_ctx.repo_root,
        &evidence.receipt_full_path,
        &expected_head,
        &evidence.checked_command,
        &paths_to_verify,
        ops,
    )?);

    if is_draft {
        return Ok(pr_emit(
            JsonValue::obj(vec![
                ("status".to_string(), JsonValue::str("PR_DRAFT_OK")),
                ("action".to_string(), JsonValue::str("resolve")),
                ("mutated".to_string(), JsonValue::Bool(false)),
                ("repo".to_string(), JsonValue::str(&repo.full)),
                ("pr".to_string(), JsonValue::num_u64(pr_number)),
                ("expected_head".to_string(), JsonValue::str(&expected_head)),
                ("thread_id".to_string(), JsonValue::str(&thread_id)),
                ("fix_commit".to_string(), JsonValue::str(&fix_commit)),
                (
                    "evidence_basis".to_string(),
                    JsonValue::str(&evidence.basis),
                ),
                (
                    "target_path".to_string(),
                    JsonValue::str(&evidence.target_path),
                ),
                (
                    "verify_check".to_string(),
                    JsonValue::str(guard_message.borrow().as_str()),
                ),
                ("committed_tree_verified".to_string(), JsonValue::Bool(true)),
            ]),
            EXIT_OK,
        ));
    }

    let state_path = resolve_canonical_state_path(&git_ctx.git_common_dir, &repo.full, pr_number)?;

    execute_guarded_mutation(
        &state_path,
        &repo,
        pr_number,
        &expected_head,
        "resolve",
        max_pages,
        |header| {
            let thread = fetch_single_review_thread(
                &repo.full, pr_number, &thread_id, max_pages, false, None,
            )?;
            let Some(th) = thread else {
                let gen = gh_rest_get(
                    &format!("repos/{}/issues/comments/{thread_id}", repo.full),
                    true,
                )?;
                if let GhResponse::Data(Some(gd)) = gen {
                    let iurl = gd
                        .get("issue_url")
                        .and_then(JsonValue::as_str)
                        .unwrap_or("");
                    if issue_url_matches_pr(iurl, &repo.full, pr_number) {
                        return Err(err_simple(
                            "PR_NOT_RESOLVABLE",
                            format!(
                                "Target {thread_id} is a general PR comment and cannot be resolved"
                            ),
                        ));
                    }
                }
                return Err(err_simple(
                    "PR_TARGET_MISMATCH",
                    format!(
                        "Review thread {thread_id} does not belong to {}#{pr_number}",
                        repo.full
                    ),
                ));
            };
            if th.path.is_empty() || evidence.target_path != th.path {
                let th_disp = if th.path.is_empty() {
                    "missing"
                } else {
                    &th.path
                };
                return Err(err_blocked_before_write(
                    "PR_VERIFY_REQUIRED",
                    format!(
                        "Evidence target_path ({}) does not match thread path ({th_disp})",
                        evidence.target_path
                    ),
                    Vec::new(),
                ));
            }
            if evidence.basis == "DUPLICATE_FIXED" {
                let primary = fetch_single_review_thread(
                    &repo.full,
                    pr_number,
                    &evidence.primary_thread_id,
                    max_pages,
                    false,
                    None,
                )?;
                if !primary.as_ref().is_some_and(|p| p.is_resolved) {
                    return Err(err_blocked_before_write(
                        "PR_VERIFY_REQUIRED",
                        format!(
                            "DUPLICATE_FIXED primary_thread_id ({}) must exist on {}#{pr_number} and be resolved first",
                            evidence.primary_thread_id, repo.full
                        ),
                        Vec::new(),
                    ));
                }
            }

            let cmp = gh_rest_get(
                &format!(
                    "repos/{}/compare/{fix_commit}...{}",
                    repo.full, header.head_sha
                ),
                true,
            )?;
            let (cmp_ok, cmp_status, behind_by) = match cmp {
                GhResponse::Data(Some(d)) => {
                    let st = d
                        .get("status")
                        .and_then(JsonValue::as_str)
                        .unwrap_or("")
                        .to_string();
                    let bb = d.get("behind_by").and_then(JsonValue::as_i64).unwrap_or(-1);
                    (true, st, bb)
                }
                _ => (false, String::new(), -1),
            };
            if !cmp_ok || !(cmp_status == "identical" || (cmp_status == "ahead" && behind_by == 0))
            {
                return Err(err_blocked_before_write(
                    "PR_FIX_NOT_REMOTE",
                    format!(
                        "Fix commit {fix_commit} is not reachable in remote PR HEAD {}",
                        header.head_sha
                    ),
                    Vec::new(),
                ));
            }

            verify_remote_commit_paths(&repo.full, &fix_commit, &paths_to_verify, max_pages)?;

            if th.is_resolved {
                return Ok(PrepareResult::EarlyEmit {
                    payload: JsonValue::obj(vec![
                        ("status".to_string(), JsonValue::str("PR_ALREADY_RESOLVED")),
                        ("action".to_string(), JsonValue::str("resolve")),
                        ("mutated".to_string(), JsonValue::Bool(false)),
                        ("thread_id".to_string(), JsonValue::str(&thread_id)),
                        (
                            "verified_head".to_string(),
                            JsonValue::str(&header.head_sha),
                        ),
                    ]),
                    audit_record: Some(vec![
                        (
                            "op_id".to_string(),
                            JsonValue::str(format!("resolved-{thread_id}")),
                        ),
                        ("action".to_string(), JsonValue::str("resolve")),
                        ("status".to_string(), JsonValue::str("PR_ALREADY_RESOLVED")),
                        ("repo".to_string(), JsonValue::str(&repo.full)),
                        ("pr".to_string(), JsonValue::num_u64(pr_number)),
                        ("target_id".to_string(), JsonValue::str(&thread_id)),
                        ("fix_commit".to_string(), JsonValue::str(&fix_commit)),
                    ]),
                });
            }

            Ok(PrepareResult::Proceed {
                state: (),
                extra_ids: vec![("thread_id".to_string(), JsonValue::str(&thread_id))],
                pending_meta: vec![
                    ("target_id".to_string(), JsonValue::str(&thread_id)),
                    ("fix_commit".to_string(), JsonValue::str(&fix_commit)),
                ],
            })
        },
        || {
            let current_digest = hash_safe_receipt(&evidence.receipt_full_path);
            if current_digest.as_deref() == Some(initial_receipt_digest.as_str()) {
                assert_local_head_matches_expected(&git_ctx.repo_root, &expected_head)?;
                assert_clean_index_and_working_tree(&git_ctx.repo_root)?;
            } else {
                let refreshed = run_canonical_verify_check(
                    &git_ctx.repo_root,
                    &evidence.receipt_full_path,
                    &expected_head,
                    &evidence.checked_command,
                    &paths_to_verify,
                    ops,
                )?;
                *guard_message.borrow_mut() = refreshed;
            }
            Ok(())
        },
        |_prep, _header| {
            let m = "mutation($threadId: ID!) { resolveReviewThread(input: { threadId: $threadId }) { thread { id isResolved } } }";
            let vars = JsonValue::obj(vec![("threadId".to_string(), JsonValue::str(&thread_id))]);
            let res = gh_graphql(m, vars)?;
            let is_res = res
                .get("resolveReviewThread")
                .and_then(|r| r.get("thread"))
                .and_then(|t| t.get("isResolved"))
                .and_then(JsonValue::as_bool)
                .unwrap_or(false);
            if !is_res {
                return Err(err_simple(
                    "PR_API_ERROR",
                    "resolveReviewThread did not confirm isResolved=true",
                ));
            }
            Ok(MutationResult {
                created_id: Some(thread_id.clone()),
                require_id: false,
            })
        },
        |_prep, header, _created_id, pages| {
            let spec = VerifyRemoteSpec {
                kind: "resolve_thread",
                repo: &repo.full,
                pr: pr_number,
                viewer: &header.viewer,
                created_id: "",
                thread_id: &thread_id,
                expected_head: "",
                expected_body: None,
                expected_body_sha256: "",
                marker: "",
                event: "",
                expected_inline: &[],
                need_post_header: true,
            };
            verify_remote_object(&spec, pages)
        },
        |_prep, _header, _created_id, v_res| {
            JsonValue::obj(vec![
                ("status".to_string(), JsonValue::str("PR_RESOLVE_OK")),
                ("action".to_string(), JsonValue::str("resolve")),
                ("mutated".to_string(), JsonValue::Bool(true)),
                ("repo".to_string(), JsonValue::str(&repo.full)),
                ("pr".to_string(), JsonValue::num_u64(pr_number)),
                ("thread_id".to_string(), JsonValue::str(&thread_id)),
                ("fix_commit".to_string(), JsonValue::str(&fix_commit)),
                ("is_resolved".to_string(), JsonValue::Bool(true)),
                (
                    "verify_check".to_string(),
                    JsonValue::str(guard_message.borrow().as_str()),
                ),
                ("committed_tree_verified".to_string(), JsonValue::Bool(true)),
                ("verified_remote".to_string(), JsonValue::Bool(true)),
                (
                    "verified_head".to_string(),
                    JsonValue::str(&v_res.post_head),
                ),
            ])
        },
    )
}

fn parse_and_validate_inline_json(
    inline_json_path: &str,
    allow_empty: bool,
) -> Result<Vec<InlineCommentSpec>, PrExit> {
    let raw = read_safe_input_file(inline_json_path, "--inline-json", MAX_FILE_BYTES)?;
    let parsed = parse_json_strict(&raw)
        .map_err(|_| err_simple("PR_INVALID_ARGS", "--inline-json is not valid JSON"))?;
    let Some(arr) = parsed.as_array() else {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            if allow_empty {
                "--inline-json must be a JSON array"
            } else {
                "--inline-json must be a non-empty JSON array"
            },
        ));
    };
    if arr.is_empty() {
        if allow_empty {
            return Ok(Vec::new());
        }
        return Err(err_simple(
            "PR_INVALID_ARGS",
            "--inline-json must be a non-empty JSON array",
        ));
    }
    let mut specs = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        if !item.is_object() {
            return Err(err_simple(
                "PR_INVALID_ARGS",
                format!("Inline finding[{idx}] must be an object"),
            ));
        }
        if item.get("status").and_then(JsonValue::as_str) != Some("CONFIRMED") {
            return Err(err_simple(
                "PR_INVALID_ARGS",
                format!("Inline finding[{idx}] rejected: status must be CONFIRMED"),
            ));
        }
        let severity = item
            .get("severity")
            .and_then(JsonValue::as_str)
            .unwrap_or("");
        if !matches!(severity, "CRITICAL" | "HIGH" | "MEDIUM" | "LOW") {
            return Err(err_simple(
                "PR_INVALID_ARGS",
                format!("Inline finding[{idx}] rejected: invalid severity"),
            ));
        }
        let p_raw = item.get("path").and_then(JsonValue::as_str).unwrap_or("");
        let p = validate_rel_path(p_raw, &format!("Inline finding[{idx}].path"))?;
        let line = match item.get("line").and_then(JsonValue::as_i64) {
            Some(n) if n >= 1 => n,
            _ => {
                return Err(err_simple(
                    "PR_INVALID_ARGS",
                    format!("Inline finding[{idx}] must have positive integer line"),
                ));
            }
        };
        let side = match item.get("side") {
            Some(v) if !matches!(v, JsonValue::Null) => v.to_text_string().unwrap_or_default(),
            _ => "RIGHT".to_string(),
        };
        if !matches!(side.as_str(), "RIGHT" | "LEFT") {
            return Err(err_simple(
                "PR_INVALID_ARGS",
                format!("Inline finding[{idx}] has invalid side (expected RIGHT|LEFT)"),
            ));
        }
        let title = item
            .get("title")
            .and_then(JsonValue::as_str)
            .unwrap_or("")
            .trim();
        let body = item
            .get("body")
            .and_then(JsonValue::as_str)
            .unwrap_or("")
            .trim();
        let fix = item
            .get("suggested_fix")
            .and_then(JsonValue::as_str)
            .unwrap_or("")
            .trim();
        if title.is_empty() || body.is_empty() || fix.is_empty() {
            return Err(err_simple(
                "PR_INVALID_ARGS",
                format!("Inline finding[{idx}] requires non-empty title, body, and suggested_fix"),
            ));
        }
        let formatted = format!("**[{severity}] — {title}**\n\n{body}\n\n**Suggested fix:** {fix}");
        if formatted.chars().count() > MAX_BODY_CHARS {
            return Err(err_simple(
                "PR_FILE_GUARD",
                format!("Inline finding[{idx}] exceeds {MAX_BODY_CHARS} chars"),
            ));
        }
        specs.push(InlineCommentSpec {
            path: p,
            line,
            side,
            body: formatted,
        });
    }
    Ok(specs)
}

#[derive(Debug, Clone)]
struct UnanchorableFinding {
    path: String,
    line: i64,
    side: String,
    reason_code: &'static str,
    reason: String,
    body: String,
}

impl UnanchorableFinding {
    fn to_json(&self) -> JsonValue {
        JsonValue::obj(vec![
            ("path".to_string(), JsonValue::str(&self.path)),
            ("line".to_string(), JsonValue::num_i64(self.line)),
            ("side".to_string(), JsonValue::str(&self.side)),
            ("reason_code".to_string(), JsonValue::str(self.reason_code)),
            ("reason".to_string(), JsonValue::str(&self.reason)),
        ])
    }

    fn to_failure_json(&self) -> JsonValue {
        JsonValue::obj(vec![
            ("code".to_string(), JsonValue::str(self.reason_code)),
            ("message".to_string(), JsonValue::str(&self.reason)),
            ("path".to_string(), JsonValue::str(&self.path)),
            ("line".to_string(), JsonValue::num_i64(self.line)),
            ("side".to_string(), JsonValue::str(&self.side)),
        ])
    }
}

fn format_unanchorable_summary_section(items: &[UnanchorableFinding]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let mut out = String::from("\n\n### Unanchorable Confirmed Findings\n");
    for item in items {
        out.push_str(&format!(
            "\n- `{}:{} ({})` — *{}* ({})\n\n{}\n",
            item.path, item.line, item.side, item.reason_code, item.reason, item.body
        ));
    }
    out.trim_end().to_string()
}

fn check_no_inline_body_duplication(
    summary_body: &str,
    inline_items: &[InlineCommentSpec],
) -> Result<(), PrExit> {
    if summary_body.is_empty() || inline_items.is_empty() {
        return Ok(());
    }
    for ic in inline_items {
        let norm_inline = normalize_text(&ic.body);
        if summary_body.contains(&norm_inline) {
            return Err(err_simple(
                "PR_INVALID_ARGS",
                format!(
                    "Summary body must not duplicate full inline finding body for {}:{} ({})",
                    ic.path, ic.line, ic.side
                ),
            ));
        }
    }
    Ok(())
}

struct CommentPrep {
    effective_mode: &'static str,
    effective_summary: String,
    final_body: String,
    anchorable_inline: Vec<InlineCommentSpec>,
    unanchorable_findings: Vec<UnanchorableFinding>,
    identity: OpIdentity,
}

fn handle_comment(flags: &PrGithubFlags) -> Result<PrExit, PrExit> {
    let repo = validate_repo_flag(flags.str_opt("repo"))?;
    let pr_number = validate_pr_flag(flags.str_opt("pr"))?;
    let expected_head = validate_sha_flag(flags.str_opt("expected-head"), "--expected-head")?;
    let requested_mode = flags.str_opt("mode").unwrap_or("both");
    if !matches!(requested_mode, "summary" | "inline" | "both") {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            "Invalid --mode (expected summary|inline|both)",
        ));
    }
    let event = flags.str_opt("event").unwrap_or("COMMENT");
    if !matches!(event, "COMMENT" | "APPROVE" | "REQUEST_CHANGES") {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            "Invalid --event (expected COMMENT|APPROVE|REQUEST_CHANGES)",
        ));
    }
    let auth_review_event = flags.str_opt("authorize-review-event");
    if let Some(are) = auth_review_event {
        if !matches!(are, "APPROVE" | "REQUEST_CHANGES") {
            return Err(err_simple(
                "PR_INVALID_ARGS",
                "Invalid --authorize-review-event",
            ));
        }
        if event == "COMMENT" {
            return Err(err_simple(
                "PR_INVALID_ARGS",
                "--authorize-review-event cannot be set when --event is COMMENT",
            ));
        }
    }
    let explicit_key = validate_key_flag(flags.str_opt("idempotency-key"))?;
    let max_pages = validate_max_pages_flag(flags.str_opt("max-pages"))?;
    let is_draft = flags.bool_flag("draft");
    let auth_write = flags.bool_flag("authorize-write");
    if is_draft && (auth_write || auth_review_event.is_some()) {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            "--draft cannot be combined with --authorize-write or --authorize-review-event",
        ));
    }

    let summary_body = if requested_mode == "summary" || requested_mode == "both" {
        let Some(sum_file) = flags.str_opt("summary-file") else {
            return Err(err_simple(
                "PR_INVALID_ARGS",
                format!("--summary-file is required for --mode {requested_mode}"),
            ));
        };
        let norm = normalize_text(&read_safe_input_file(
            sum_file,
            "--summary-file",
            MAX_FILE_BYTES,
        )?);
        if norm.is_empty() {
            return Err(err_simple("PR_INVALID_ARGS", "--summary-file is empty"));
        }
        norm
    } else if flags.str_opt("summary-file").is_some() {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            "--summary-file is not allowed with --mode inline",
        ));
    } else {
        String::new()
    };

    let inline_comments = if requested_mode == "inline" {
        let Some(inl_file) = flags.str_opt("inline-json") else {
            return Err(err_simple(
                "PR_INVALID_ARGS",
                "--inline-json is required for --mode inline",
            ));
        };
        parse_and_validate_inline_json(inl_file, false)?
    } else if requested_mode == "both" {
        let Some(inl_file) = flags.str_opt("inline-json") else {
            return Err(err_simple(
                "PR_INVALID_ARGS",
                "--inline-json is required for --mode both (pass a JSON file containing [] for intentional summary-only)",
            ));
        };
        parse_and_validate_inline_json(inl_file, true)?
    } else if flags.str_opt("inline-json").is_some() {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            "--inline-json is not allowed with --mode summary",
        ));
    } else {
        Vec::new()
    };

    let eligible_findings = inline_comments.len() as u64;

    if is_draft {
        if requested_mode == "both" {
            check_no_inline_body_duplication(&summary_body, &inline_comments)?;
        }
        let effective_mode = if requested_mode == "both" && inline_comments.is_empty() {
            "summary"
        } else {
            requested_mode
        };
        let effective_mode_provisional = !inline_comments.is_empty();
        let draft_unanchorable = if inline_comments.is_empty() {
            JsonValue::Array(Vec::new())
        } else {
            JsonValue::Null
        };
        let inline_json_items: Vec<JsonValue> = inline_comments
            .iter()
            .map(InlineCommentSpec::to_json)
            .collect();
        let canonical_payload = JsonValue::obj(vec![
            ("summary".to_string(), JsonValue::str(&summary_body)),
            (
                "inline".to_string(),
                JsonValue::Array(inline_json_items.clone()),
            ),
        ])
        .to_json_string();
        let id_obj = compute_operation_identity(
            &repo.full,
            pr_number,
            "draft",
            "comment",
            "pr",
            &pr_number.to_string(),
            &expected_head,
            requested_mode,
            event,
            &canonical_payload,
            &explicit_key,
        );
        let preview = append_marker(&summary_body, &id_obj.marker);
        if preview.chars().count() > MAX_BODY_CHARS {
            return Err(err_simple(
                "PR_FILE_GUARD",
                format!("Summary body exceeds {MAX_BODY_CHARS} chars"),
            ));
        }
        return Ok(pr_emit(
            JsonValue::obj(vec![
                ("status".to_string(), JsonValue::str("PR_DRAFT_OK")),
                ("action".to_string(), JsonValue::str("comment")),
                ("mutated".to_string(), JsonValue::Bool(false)),
                ("provisional".to_string(), JsonValue::Bool(true)),
                ("anchors_validated".to_string(), JsonValue::Bool(false)),
                ("repo".to_string(), JsonValue::str(&repo.full)),
                ("pr".to_string(), JsonValue::num_u64(pr_number)),
                ("expected_head".to_string(), JsonValue::str(&expected_head)),
                ("mode".to_string(), JsonValue::str(requested_mode)),
                ("requested_mode".to_string(), JsonValue::str(requested_mode)),
                ("effective_mode".to_string(), JsonValue::str(effective_mode)),
                (
                    "effective_mode_provisional".to_string(),
                    JsonValue::Bool(effective_mode_provisional),
                ),
                ("event".to_string(), JsonValue::str(event)),
                ("idempotency_key".to_string(), JsonValue::str(&id_obj.key)),
                (
                    "operation_hash".to_string(),
                    JsonValue::str(&id_obj.op_hash),
                ),
                ("summary_preview".to_string(), JsonValue::str(preview)),
                (
                    "eligible_findings".to_string(),
                    JsonValue::num_u64(eligible_findings),
                ),
                (
                    "inline_count".to_string(),
                    JsonValue::num_u64(inline_comments.len() as u64),
                ),
                ("posted_inline_count".to_string(), JsonValue::num_u64(0)),
                ("unanchorable_findings".to_string(), draft_unanchorable),
                ("failures".to_string(), JsonValue::Array(Vec::new())),
                (
                    "inline_preview".to_string(),
                    JsonValue::Array(inline_json_items),
                ),
            ]),
            EXIT_OK,
        ));
    }

    if !auth_write {
        return Err(err_blocked_before_write(
            "PR_AUTH_REQUIRED",
            "Explicit --authorize-write is required to publish PR comments (or use --draft)",
            Vec::new(),
        ));
    }
    if event != "COMMENT" && auth_review_event != Some(event) {
        return Err(err_blocked_before_write(
            "PR_EVENT_UNAUTHORIZED",
            format!("Review event {event} requires matching --authorize-review-event {event}"),
            Vec::new(),
        ));
    }

    let transport = if requested_mode == "summary" && event == "COMMENT" {
        "issue_comment"
    } else {
        "pull_review"
    };
    let git_ctx = resolve_git_context(flags.str_opt("repo-root"))?;
    assert_mutation_owner_allowed(&git_ctx, "comment", flags.str_opt("repo-root"))?;
    let state_path = resolve_canonical_state_path(&git_ctx.git_common_dir, &repo.full, pr_number)?;

    execute_guarded_mutation(
        &state_path,
        &repo,
        pr_number,
        &expected_head,
        "comment",
        max_pages,
        |header| {
            let mut anchorable_inline: Vec<InlineCommentSpec> = Vec::new();
            let mut unanchorable_findings: Vec<UnanchorableFinding> = Vec::new();

            if !inline_comments.is_empty() {
                let pr_files = fetch_rest_paginated(
                    &format!("repos/{}/pulls/{pr_number}/files", repo.full),
                    max_pages,
                )?;
                if pr_files.len() >= 3000 {
                    return Err(err_simple(
                        "PR_PAGINATION_TRUNCATED",
                        format!(
                            "PR {}#{pr_number} changed files reached GitHub's 3,000-file API limit; inline anchor verification is incomplete",
                            repo.full
                        ),
                    ));
                }
                let mut file_map: HashMap<String, &JsonValue> = HashMap::new();
                for f in &pr_files {
                    if let Some(name) = f.get("filename").and_then(JsonValue::as_str) {
                        if !name.is_empty() {
                            file_map.insert(name.to_string(), f);
                        }
                    }
                }
                let mut anchors_cache: HashMap<&str, Result<DiffAnchors, &'static str>> =
                    HashMap::new();
                for ic in &inline_comments {
                    let Some(f_obj) = file_map.get(&ic.path) else {
                        unanchorable_findings.push(UnanchorableFinding {
                            path: ic.path.clone(),
                            line: ic.line,
                            side: ic.side.clone(),
                            reason_code: "PR_TARGET_MISMATCH",
                            reason: format!(
                                "Inline path {} is not in PR {}#{pr_number} changed files",
                                ic.path, repo.full
                            ),
                            body: ic.body.clone(),
                        });
                        continue;
                    };
                    let parsed = anchors_cache.entry(ic.path.as_str()).or_insert_with(|| {
                        parse_unified_diff_anchors(f_obj.get("patch").and_then(JsonValue::as_str))
                    });
                    let anchors = match parsed {
                        Ok(a) => a,
                        Err(reason) => {
                            unanchorable_findings.push(UnanchorableFinding {
                                path: ic.path.clone(),
                                line: ic.line,
                                side: ic.side.clone(),
                                reason_code: "PR_DIFF_UNAVAILABLE",
                                reason: format!(
                                    "Diff patch for {} cannot be validated ({reason}); cannot anchor {}:{} ({})",
                                    ic.path, ic.path, ic.line, ic.side
                                ),
                                body: ic.body.clone(),
                            });
                            continue;
                        }
                    };
                    let valid_set = if ic.side == "LEFT" {
                        &anchors.left_lines
                    } else {
                        &anchors.right_lines
                    };
                    if !valid_set.contains(&ic.line) {
                        unanchorable_findings.push(UnanchorableFinding {
                            path: ic.path.clone(),
                            line: ic.line,
                            side: ic.side.clone(),
                            reason_code: "PR_INVALID_ANCHOR",
                            reason: format!(
                                "Inline anchor {}:{} ({}) is not present in PR diff hunks",
                                ic.path, ic.line, ic.side
                            ),
                            body: ic.body.clone(),
                        });
                        continue;
                    }
                    anchorable_inline.push(ic.clone());
                }
            }

            if requested_mode == "inline" && !unanchorable_findings.is_empty() {
                let first = &unanchorable_findings[0];
                let unanch_json: Vec<JsonValue> = unanchorable_findings
                    .iter()
                    .map(UnanchorableFinding::to_json)
                    .collect();
                let failures_json: Vec<JsonValue> = unanchorable_findings
                    .iter()
                    .map(UnanchorableFinding::to_failure_json)
                    .collect();
                let mut fail_err = err_blocked_before_write(
                    first.reason_code,
                    first.reason.clone(),
                    vec![
                        ("requested_mode".to_string(), JsonValue::str("inline")),
                        ("effective_mode".to_string(), JsonValue::str("inline")),
                        (
                            "eligible_findings".to_string(),
                            JsonValue::num_u64(eligible_findings),
                        ),
                        ("posted_inline_count".to_string(), JsonValue::num_u64(0)),
                        (
                            "unanchorable_findings".to_string(),
                            JsonValue::Array(unanch_json),
                        ),
                        ("failures".to_string(), JsonValue::Array(failures_json)),
                    ],
                );
                if matches!(
                    first.reason_code,
                    "PR_INVALID_ANCHOR" | "PR_TARGET_MISMATCH"
                ) {
                    fail_err.code = EXIT_ERROR;
                }
                return Err(fail_err);
            }

            if requested_mode == "both" {
                check_no_inline_body_duplication(&summary_body, &anchorable_inline)?;
            }

            let effective_summary = if requested_mode == "both" && !unanchorable_findings.is_empty()
            {
                format!(
                    "{}{}",
                    summary_body,
                    format_unanchorable_summary_section(&unanchorable_findings)
                )
            } else {
                summary_body.clone()
            };

            let effective_mode: &'static str = if requested_mode == "both" {
                if anchorable_inline.is_empty() {
                    "summary"
                } else {
                    "both"
                }
            } else if requested_mode == "inline" {
                "inline"
            } else {
                "summary"
            };

            let anchorable_json_items: Vec<JsonValue> = anchorable_inline
                .iter()
                .map(InlineCommentSpec::to_json)
                .collect();
            let unanchorable_json_items: Vec<JsonValue> = unanchorable_findings
                .iter()
                .map(UnanchorableFinding::to_json)
                .collect();
            let canonical_payload = JsonValue::obj(vec![
                ("summary".to_string(), JsonValue::str(&effective_summary)),
                (
                    "inline".to_string(),
                    JsonValue::Array(anchorable_json_items.clone()),
                ),
            ])
            .to_json_string();

            let pr_id_str = pr_number.to_string();
            let identity = compute_operation_identity(
                &repo.full,
                pr_number,
                &header.viewer,
                "comment",
                "pr",
                &pr_id_str,
                &expected_head,
                requested_mode,
                event,
                &canonical_payload,
                &explicit_key,
            );
            let final_body = append_marker(&effective_summary, &identity.marker);
            if final_body.chars().count() > MAX_BODY_CHARS {
                return Err(err_simple(
                    "PR_FILE_GUARD",
                    format!("Summary body exceeds {MAX_BODY_CHARS} chars"),
                ));
            }

            let mut candidates = Vec::new();
            if transport == "issue_comment" || !explicit_key.is_empty() {
                candidates.extend(fetch_rest_idem_candidates(
                    &format!("repos/{}/issues/{pr_number}/comments", repo.full),
                    "issue_comment",
                    max_pages,
                )?);
            }
            if transport == "pull_review" || !explicit_key.is_empty() {
                candidates.extend(fetch_rest_idem_candidates(
                    &format!("repos/{}/pulls/{pr_number}/reviews", repo.full),
                    "pull_review",
                    max_pages,
                )?);
            }

            let idem = check_idempotency_with_revalidation(
                &candidates,
                &header.viewer,
                &identity,
                |cand, exp_marker| {
                    if cand.kind != transport {
                        return Ok(VerifyRemoteOutcome {
                            found: true,
                            ok: false,
                            resolution: None,
                            post_state: String::new(),
                            post_head: String::new(),
                            reason: format!("transport_mismatch({}!={transport})", cand.kind),
                        });
                    }
                    let spec = VerifyRemoteSpec {
                        kind: transport,
                        repo: &repo.full,
                        pr: pr_number,
                        viewer: &header.viewer,
                        created_id: &cand.id,
                        thread_id: "",
                        expected_head: &expected_head,
                        expected_body: Some(&effective_summary),
                        expected_body_sha256: "",
                        marker: exp_marker,
                        event,
                        expected_inline: &anchorable_inline,
                        need_post_header: false,
                    };
                    verify_remote_object(&spec, max_pages)
                },
            )?;

            match idem {
                IdemStatus::Collision { existing_id } => Err(err_blocked_before_write(
                    "PR_KEY_COLLISION",
                    format!(
                        "Idempotency key {} already used for a different comment/review ({existing_id})",
                        identity.key
                    ),
                    vec![
                        ("existing_id".to_string(), JsonValue::str(existing_id)),
                        ("key".to_string(), JsonValue::str(&identity.key)),
                    ],
                )),
                IdemStatus::RemoteMismatch {
                    existing_id,
                    reason,
                } => Err(err_blocked_before_write(
                    "PR_REMOTE_STATE_MISMATCH",
                    format!(
                        "Existing remote {transport} {existing_id} with marker {} is inconsistent ({reason})",
                        identity.key
                    ),
                    vec![
                        ("existing_id".to_string(), JsonValue::str(existing_id)),
                        ("key".to_string(), JsonValue::str(&identity.key)),
                    ],
                )),
                IdemStatus::Match { existing_id } => Ok(PrepareResult::EarlyEmit {
                    payload: JsonValue::obj(vec![
                        ("status".to_string(), JsonValue::str("PR_IDEMPOTENT_SKIP")),
                        ("action".to_string(), JsonValue::str("comment")),
                        ("mutated".to_string(), JsonValue::Bool(false)),
                        ("mode".to_string(), JsonValue::str(requested_mode)),
                        (
                            "requested_mode".to_string(),
                            JsonValue::str(requested_mode),
                        ),
                        (
                            "effective_mode".to_string(),
                            JsonValue::str(effective_mode),
                        ),
                        (
                            "eligible_findings".to_string(),
                            JsonValue::num_u64(eligible_findings),
                        ),
                        ("posted_inline_count".to_string(), JsonValue::num_u64(0)),
                        (
                            "unanchorable_findings".to_string(),
                            JsonValue::Array(unanchorable_json_items),
                        ),
                        ("failures".to_string(), JsonValue::Array(Vec::new())),
                        ("key".to_string(), JsonValue::str(&identity.key)),
                        (
                            "operation_hash".to_string(),
                            JsonValue::str(&identity.op_hash),
                        ),
                        ("existing_id".to_string(), JsonValue::str(&existing_id)),
                    ]),
                    audit_record: Some(vec![
                        (
                            "op_id".to_string(),
                            JsonValue::str(format!("skip-{}", identity.op_hash)),
                        ),
                        ("action".to_string(), JsonValue::str("comment")),
                        ("status".to_string(), JsonValue::str("PR_IDEMPOTENT_SKIP")),
                        ("repo".to_string(), JsonValue::str(&repo.full)),
                        ("pr".to_string(), JsonValue::num_u64(pr_number)),
                        ("mode".to_string(), JsonValue::str(requested_mode)),
                        (
                            "effective_mode".to_string(),
                            JsonValue::str(effective_mode),
                        ),
                        ("key".to_string(), JsonValue::str(&identity.key)),
                        ("op_hash".to_string(), JsonValue::str(&identity.op_hash)),
                        ("existing_id".to_string(), JsonValue::str(existing_id)),
                    ]),
                }),
                IdemStatus::None => {
                    let body_sha = sha256_utf8_hex(&strip_markers(&effective_summary));
                    Ok(PrepareResult::Proceed {
                        pending_meta: vec![
                            ("mode".to_string(), JsonValue::str(requested_mode)),
                            (
                                "effective_mode".to_string(),
                                JsonValue::str(effective_mode),
                            ),
                            ("event".to_string(), JsonValue::str(event)),
                            ("transport".to_string(), JsonValue::str(transport)),
                            ("key".to_string(), JsonValue::str(&identity.key)),
                            ("op_hash".to_string(), JsonValue::str(&identity.op_hash)),
                            ("body_sha256".to_string(), JsonValue::str(body_sha)),
                            (
                                "expected_inline".to_string(),
                                JsonValue::Array(anchorable_json_items),
                            ),
                        ],
                        extra_ids: Vec::new(),
                        state: CommentPrep {
                            effective_mode,
                            effective_summary,
                            final_body,
                            anchorable_inline,
                            unanchorable_findings,
                            identity,
                        },
                    })
                }
            }
        },
        || Ok(()),
        |prep, _header| {
            if transport == "issue_comment" {
                let payload =
                    JsonValue::obj(vec![("body".to_string(), JsonValue::str(&prep.final_body))]);
                let res = gh_rest_post(
                    &format!("repos/{}/issues/{pr_number}/comments", repo.full),
                    &payload,
                )?;
                let cid = res
                    .as_ref()
                    .and_then(|v| v.get("id"))
                    .and_then(JsonValue::to_text_string);
                Ok(MutationResult {
                    created_id: cid,
                    require_id: true,
                })
            } else {
                let mut entries = vec![
                    ("commit_id".to_string(), JsonValue::str(&expected_head)),
                    ("event".to_string(), JsonValue::str(event)),
                    ("body".to_string(), JsonValue::str(&prep.final_body)),
                ];
                if !prep.anchorable_inline.is_empty() {
                    entries.push((
                        "comments".to_string(),
                        JsonValue::Array(
                            prep.anchorable_inline
                                .iter()
                                .map(InlineCommentSpec::to_json)
                                .collect(),
                        ),
                    ));
                }
                let payload = JsonValue::Object(entries);
                let res = gh_rest_post(
                    &format!("repos/{}/pulls/{pr_number}/reviews", repo.full),
                    &payload,
                )?;
                let cid = res
                    .as_ref()
                    .and_then(|v| v.get("id"))
                    .and_then(JsonValue::to_text_string);
                Ok(MutationResult {
                    created_id: cid,
                    require_id: true,
                })
            }
        },
        |prep, header, created_id, pages| {
            let spec = VerifyRemoteSpec {
                kind: transport,
                repo: &repo.full,
                pr: pr_number,
                viewer: &header.viewer,
                created_id,
                thread_id: "",
                expected_head: &expected_head,
                expected_body: Some(&prep.effective_summary),
                expected_body_sha256: "",
                marker: &prep.identity.marker,
                event,
                expected_inline: &prep.anchorable_inline,
                need_post_header: true,
            };
            verify_remote_object(&spec, pages)
        },
        |prep, _header, created_id, v_res| {
            let posted_inline = prep.anchorable_inline.len() as u64;
            let unanch_json: Vec<JsonValue> = prep
                .unanchorable_findings
                .iter()
                .map(UnanchorableFinding::to_json)
                .collect();
            JsonValue::obj(vec![
                ("status".to_string(), JsonValue::str("PR_COMMENT_OK")),
                ("action".to_string(), JsonValue::str("comment")),
                ("mutated".to_string(), JsonValue::Bool(true)),
                ("provisional".to_string(), JsonValue::Bool(false)),
                ("anchors_validated".to_string(), JsonValue::Bool(true)),
                ("repo".to_string(), JsonValue::str(&repo.full)),
                ("pr".to_string(), JsonValue::num_u64(pr_number)),
                ("mode".to_string(), JsonValue::str(requested_mode)),
                ("requested_mode".to_string(), JsonValue::str(requested_mode)),
                (
                    "effective_mode".to_string(),
                    JsonValue::str(prep.effective_mode),
                ),
                ("event".to_string(), JsonValue::str(event)),
                ("transport".to_string(), JsonValue::str(transport)),
                (
                    "created_id".to_string(),
                    JsonValue::str(created_id.unwrap_or("")),
                ),
                (
                    "idempotency_key".to_string(),
                    JsonValue::str(&prep.identity.key),
                ),
                (
                    "operation_hash".to_string(),
                    JsonValue::str(&prep.identity.op_hash),
                ),
                (
                    "eligible_findings".to_string(),
                    JsonValue::num_u64(eligible_findings),
                ),
                (
                    "inline_count".to_string(),
                    JsonValue::num_u64(posted_inline),
                ),
                (
                    "posted_inline_count".to_string(),
                    JsonValue::num_u64(posted_inline),
                ),
                (
                    "unanchorable_findings".to_string(),
                    JsonValue::Array(unanch_json),
                ),
                ("failures".to_string(), JsonValue::Array(Vec::new())),
                ("verified_remote".to_string(), JsonValue::Bool(true)),
                (
                    "verified_head".to_string(),
                    JsonValue::str(&v_res.post_head),
                ),
            ])
        },
    )
}

/// Entrypoint for `b3 pr <fetch|reconcile|reply|resolve|comment>`.
/// Always returns structured single-line JSON on stdout (even on errors) and exit code 0/1/2.
pub(crate) fn run(
    action: PrGithubAction,
    flags: &PrGithubFlags,
    ops: &PrGuardOps,
) -> Result<(String, i32), B3Error> {
    let outcome = match action {
        PrGithubAction::Fetch => handle_fetch(flags),
        PrGithubAction::Reconcile => handle_reconcile(flags),
        PrGithubAction::Reply => handle_reply(flags),
        PrGithubAction::Resolve => handle_resolve(flags, ops),
        PrGithubAction::Comment => handle_comment(flags),
    };

    match outcome {
        Ok(ex) => Ok((ex.payload.to_json_string(), ex.code)),
        Err(ex) => Err(fail(ex.payload.to_json_string(), ex.code)),
    }
}

#[cfg(test)]
mod r004_tests {
    use super::{assert_inside_dot_b3, PrGuardOps};
    use std::fs;
    use std::path::{Path, PathBuf};

    fn test_guard_ops() -> PrGuardOps {
        fn resolve_proof(repo_root: &Path, receipt_path: &str) -> Option<String> {
            crate::guard::paths::resolve_artifact_path(
                repo_root,
                receipt_path,
                crate::guard::paths::ArtifactPurpose::Proof,
            )
            .map(|(_, rel)| rel)
        }
        fn check_verify_receipt(
            repo_root: &Path,
            rel_receipt: &str,
            expected_cmd: &str,
            req_csv: &str,
            expected_head: &str,
        ) -> Result<(String, i32), crate::error::B3Error> {
            let repo_root_str = repo_root.to_string_lossy();
            crate::guard::verify::verify_check(
                &repo_root_str,
                rel_receipt,
                expected_cmd,
                req_csv,
                "",
                expected_head,
                true,
            )
        }
        PrGuardOps {
            resolve_proof_artifact: resolve_proof,
            verify_check: check_verify_receipt,
        }
    }

    struct StateTestGuard {
        prev_dir: Option<PathBuf>,
        tmp: PathBuf,
    }

    impl Drop for StateTestGuard {
        fn drop(&mut self) {
            crate::guard::paths::swap_test_state_dir_override(self.prev_dir.take());
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }

    #[test]
    fn assert_inside_dot_b3_accepts_canonical_state_receipt_and_rejects_legacy_repo_path() {
        let tmp = std::env::temp_dir().join(format!("b3-r004-pr-state-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let repo = tmp.join("repo");
        let state_dir = tmp.join("state");
        fs::create_dir_all(repo.join(".git/objects")).unwrap();
        fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::create_dir_all(&state_dir).unwrap();

        let _state_guard = StateTestGuard {
            prev_dir: crate::guard::paths::swap_test_state_dir_override(Some(state_dir)),
            tmp: tmp.clone(),
        };

        let sr = crate::guard::paths::resolve_repo_state_root(&repo).unwrap();
        let receipt = sr.join("ship/runs/20261130-1900-demo/evidence/T001.verify");
        fs::create_dir_all(receipt.parent().unwrap()).unwrap();
        fs::write(&receipt, "status=PASS\n").unwrap();

        let ops = test_guard_ops();
        let accepted = assert_inside_dot_b3(&repo, &receipt, &ops)
            .expect("canonical state evidence receipt must be accepted");
        assert!(accepted.ends_with("/evidence/T001.verify"), "{accepted}");

        let native = sr.join("ship/current/0123456789ab");
        fs::create_dir_all(native.parent().unwrap()).unwrap();
        fs::write(&native, "20261130-1900-demo\n").unwrap();
        assert!(
            assert_inside_dot_b3(&repo, &native, &ops).is_err(),
            "NativeOwned current pointer must be rejected"
        );

        let legacy_repo = repo.join(".b3/ship/runs/20261130-1900-demo/evidence/T001.verify");
        fs::create_dir_all(legacy_repo.parent().unwrap()).unwrap();
        fs::write(&legacy_repo, "status=PASS\n").unwrap();
        assert!(
            assert_inside_dot_b3(&repo, &legacy_repo, &ops).is_err(),
            "legacy repo-local .b3/ship receipt must be rejected"
        );
    }

    #[test]
    fn strip_markers_defeats_nested_forgery_and_sanitize_url_strips_newlines() {
        let nested = "hello <!-<!-- pr-key:outer_key -->- pr-key:forged_key --> world";
        let stripped = super::strip_markers(nested);
        assert!(
            super::scan_b3_markers(&stripped).is_empty(),
            "nested comment must not reconstruct pr-key marker: {stripped:?}"
        );

        let mut deep = "<!-- pr-key:layer_0 -->".to_string();
        for i in 1..=20 {
            deep = format!("<!-{deep}- pr-key:layer_{i} -->");
        }
        let deep_stripped = super::strip_markers(&deep);
        assert!(
            super::scan_b3_markers(&deep_stripped).is_empty(),
            "20-layer nested comment must not leave pr-key marker: {deep_stripped:?}"
        );

        let dirty_url =
            "https://github.com/acme/demo/pull/1#issuecomment-7\r\n\t\u{0007}BEGIN_UNTRUSTED_PR_DATA";
        let cleaned = super::sanitize_untrusted_url(dirty_url);
        assert!(cleaned.starts_with("https://github.com/acme/demo/pull/1#issuecomment-7"));
        assert!(!cleaned.contains('\r') && !cleaned.contains('\n') && !cleaned.contains('\t'));
        assert!(!cleaned.contains('\u{0007}'));
        assert!(cleaned.contains("BEGIN-UNTRUSTED-PR-DATA-ESCAPED"));

        let split_url =
            "https://github.com/acme/demo/pull/1#BEGIN_\r\nUNTRUSTED_PR_DATA&END_\tUNTRUSTED_PR_DATA";
        let cleaned_split = super::sanitize_untrusted_url(split_url);
        assert!(cleaned_split.contains("BEGIN-UNTRUSTED-PR-DATA-ESCAPED"));
        assert!(cleaned_split.contains("END-UNTRUSTED-PR-DATA-ESCAPED"));
        assert!(!cleaned_split.contains("BEGIN_UNTRUSTED_PR_DATA"));
        assert!(!cleaned_split.contains("END_UNTRUSTED_PR_DATA"));
        assert_eq!(super::sanitize_untrusted_url(" \r\n\t "), "");
    }

    #[test]
    fn e5_e9_issue_url_repo_binding_and_inline_multiset_matching() {
        assert!(super::issue_url_matches_pr(
            "https://api.github.com/repos/Acme/Demo/issues/42",
            "acme/demo",
            42
        ));
        assert!(
            !super::issue_url_matches_pr(
                "https://api.github.com/repos/evil/other/issues/42",
                "acme/demo",
                42
            ),
            "E5: cross-repo issue_url must not match"
        );
        assert!(
            !super::issue_url_matches_pr(
                "https://api.github.com/repos/acme/demo/issues/420",
                "acme/demo",
                42
            ),
            "E5: wrong PR number must not match"
        );

        let dup = super::InlineCommentSpec {
            path: "src/a.rs".to_string(),
            line: 10,
            side: "RIGHT".to_string(),
            body: "Check null".to_string(),
        };
        let other = super::InlineCommentSpec {
            path: "src/a.rs".to_string(),
            line: 10,
            side: "RIGHT".to_string(),
            body: "Check bounds".to_string(),
        };
        let mk_rc = |body: &str| {
            super::JsonValue::obj(vec![
                ("path".into(), super::JsonValue::str("src/a.rs")),
                ("line".into(), super::JsonValue::num_u64(10)),
                ("side".into(), super::JsonValue::str("RIGHT")),
                ("body".into(), super::JsonValue::str(body)),
            ])
        };
        // Same length, different multisets -> MUST fail in both directions!
        assert!(
            !super::verify_inline_comments_match(
                &[dup.clone(), other.clone()],
                &[mk_rc("Check null"), mk_rc("Check null")],
            ),
            "E9: [A,B] expected vs [A,A] remote must return false"
        );
        assert!(
            !super::verify_inline_comments_match(
                &[dup.clone(), dup.clone()],
                &[mk_rc("Check null"), mk_rc("Check bounds")],
            ),
            "E9: [A,A] expected vs [A,B] remote must return false"
        );
        assert!(
            !super::verify_inline_comments_match(
                &[dup.clone(), dup.clone(), other.clone()],
                &[
                    mk_rc("Check null"),
                    mk_rc("Check bounds"),
                    mk_rc("Check bounds")
                ],
            ),
            "E9: [A,A,B] expected vs [A,B,B] remote must return false"
        );
        assert!(
            super::verify_inline_comments_match(
                &[dup.clone(), dup, other],
                &[
                    mk_rc("Check bounds"),
                    mk_rc("Check null"),
                    mk_rc("Check null")
                ],
            ),
            "E9: [A,A,B] expected vs [B,A,A] remote permutation must return true"
        );
    }

    #[test]
    fn f04_inline_comment_identity_avoids_delimiter_collisions() {
        let exp = super::InlineCommentSpec {
            path: "src/a.rs:10:RIGHT".to_string(),
            line: 20,
            side: "LEFT".to_string(),
            body: "msg".to_string(),
        };
        let bogus_remote = super::JsonValue::obj(vec![
            ("path".into(), super::JsonValue::str("src/a.rs")),
            ("line".into(), super::JsonValue::num_u64(10)),
            ("side".into(), super::JsonValue::str("RIGHT")),
            ("body".into(), super::JsonValue::str("20:LEFT:msg")),
        ]);
        assert!(
            !super::verify_inline_comments_match(std::slice::from_ref(&exp), &[bogus_remote]),
            "F04: structured tuple identity must prevent ':' delimiter collisions"
        );

        let mixed_case_expected = super::InlineCommentSpec {
            path: "src/a.rs".to_string(),
            line: 10,
            side: "right".to_string(),
            body: "Line one\r\nLine two  ".to_string(),
        };
        let fallback_remote = super::JsonValue::obj(vec![
            ("path".into(), super::JsonValue::str("src/a.rs")),
            ("line".into(), super::JsonValue::num_u64(0)),
            ("original_line".into(), super::JsonValue::num_u64(10)),
            ("side".into(), super::JsonValue::str("right")),
            ("body".into(), super::JsonValue::str("Line one\nLine two")),
        ]);
        assert!(
            super::verify_inline_comments_match(&[mixed_case_expected], &[fallback_remote]),
            "F04: must preserve original_line fallback, side normalization, and body normalization"
        );
    }
}
