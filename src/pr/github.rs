use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use crate::error::{fail, B3Error};
use crate::fs::{is_reparse_or_symlink_meta, sha256_bytes_hex};
use crate::git::run_git;
use crate::json::{parse_json, JsonValue};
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
        if allow_not_found
            && (combined.contains("404") || combined.to_ascii_lowercase().contains("not found"))
        {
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
    let parsed = parse_json(stdout)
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

fn gh_rest_mutate(
    method: &str,
    endpoint: &str,
    body_obj: &JsonValue,
) -> Result<Option<JsonValue>, PrExit> {
    let args = vec![
        "api".to_string(),
        endpoint.to_string(),
        "--method".to_string(),
        method.to_string(),
        "--input".to_string(),
        "-".to_string(),
    ];
    match invoke_gh(&args, Some(&body_obj.to_json_string()), false)? {
        GhResponse::NotFound => Ok(None),
        GhResponse::Data(v) => Ok(v),
    }
}

fn gh_rest_post(endpoint: &str, body_obj: &JsonValue) -> Result<Option<JsonValue>, PrExit> {
    gh_rest_mutate("POST", endpoint, body_obj)
}

fn gh_rest_patch(endpoint: &str, body_obj: &JsonValue) -> Result<Option<JsonValue>, PrExit> {
    gh_rest_mutate("PATCH", endpoint, body_obj)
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

#[derive(Debug, Clone)]
struct PrHeader {
    viewer: String,
    state: String,
    head_sha: String,
    base_sha: String,
    title: Option<String>,
    body: Option<String>,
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

fn fetch_pr_header_with_body(owner: &str, repo: &str, pr_number: u64) -> Result<PrHeader, PrExit> {
    let query = "query($owner: String!, $repo: String!, $pr: Int!) {
    viewer { login }
    repository(owner: $owner, name: $repo) { pullRequest(number: $pr) { number state headRefOid baseRefOid title body } }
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
    let base_sha = pr_val
        .get("baseRefOid")
        .and_then(JsonValue::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let title = pr_val
        .get("title")
        .and_then(JsonValue::as_str)
        .map(ToString::to_string);
    let body = pr_val
        .get("body")
        .and_then(JsonValue::as_str)
        .map(ToString::to_string);
    Ok(PrHeader {
        viewer,
        state,
        head_sha,
        base_sha,
        title,
        body,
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
    author: String,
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
                .filter(|s| !s.is_empty())
                .unwrap_or("unknown")
                .to_string(),
            body: include_body.then(|| {
                comment
                    .get("body")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("")
                    .to_string()
            }),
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

    let mut page = 1u64;
    while has_next {
        if page >= max_pages {
            return Err(err_blocked_before_write(
                "PR_PAGINATION_INCOMPLETE",
                format!(
                    "Nested comment pagination reached --max-pages ({max_pages}) on thread {thread_id}"
                ),
                Vec::new(),
            ));
        }
        let Some(cursor) = end_cursor.as_deref().filter(|cursor| !cursor.is_empty()) else {
            return Err(err_simple(
                "PR_API_ERROR",
                format!("Missing pagination cursor for thread {thread_id}"),
            ));
        };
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
        let total = initial_conn
            .and_then(|c| c.get("totalCount"))
            .and_then(JsonValue::as_i64);
        let mut seen = BTreeSet::new();
        if total != Some(comments.len() as i64)
            || !comments.iter().all(|c| {
                c.get("body").and_then(JsonValue::as_str).is_some()
                    && c.get("id")
                        .and_then(JsonValue::as_str)
                        .is_some_and(|id| !id.trim().is_empty() && seen.insert(id))
            })
        {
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
) -> Result<Option<ReviewThread>, PrExit> {
    let c_block = if include_comments {
        "comments(first: 100) { totalCount pageInfo { hasNextPage endCursor } nodes { id author { login } body } }"
    } else {
        "comments(first: 1) { totalCount }"
    };
    let query = format!(
        "query($threadId: ID!) {{
    node(id: $threadId) {{
      ... on PullRequestReviewThread {{
        id isResolved isOutdated path line originalLine
        pullRequest {{ number repository {{ nameWithOwner }} }}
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
        None,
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
    let Some(node_id) = node.get("id").and_then(JsonValue::to_text_string) else {
        return Ok(None);
    };
    if node_id.is_empty() {
        return Ok(None);
    }
    if snapshot.is_some() && node_id != thread_id {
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
    Ok(Some(ReviewThread {
        id: node_id,
        is_resolved: node
            .get("isResolved")
            .and_then(JsonValue::as_bool)
            .unwrap_or(false),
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
    base_sha: String,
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
        number state headRefOid baseRefOid title baseRefName headRefName {pr_body_field}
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
                base_sha: pr_val
                    .get("baseRefOid")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("")
                    .to_ascii_lowercase(),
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
    finding_id: Option<String>,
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

fn verify_inline_comments_match(expected: &[InlineCommentSpec], remote: &[JsonValue]) -> bool {
    if expected.is_empty() {
        return true;
    }
    if remote.len() != expected.len() {
        return false;
    }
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
                ic.side.clone(),
                normalize_text(&ic.body),
            )
        })
        .collect();
    returned_keys.sort();
    expected_keys.sort();
    returned_keys == expected_keys
}

fn verify_pull_body(
    owner: &str,
    repo: &str,
    pr_number: u64,
    expected_body_sha256: &str,
    expected_title: Option<&str>,
) -> Result<VerifyRemoteOutcome, PrExit> {
    let header = fetch_pr_header_with_body(owner, repo, pr_number)?;
    let remote_norm = normalize_text(header.body.as_deref().unwrap_or(""));
    let body_ok = sha256_utf8_hex(&remote_norm) == expected_body_sha256;
    let title_ok = match expected_title {
        Some(t) => header.title.as_deref().map(str::trim) == Some(t.trim()),
        None => true,
    };
    let ok = body_ok && title_ok;
    let reason = if ok {
        "verified".to_string()
    } else if !body_ok {
        "pr_body_mismatch".to_string()
    } else {
        "pr_title_mismatch".to_string()
    };
    Ok(VerifyRemoteOutcome {
        found: true,
        ok,
        is_resolved: false,
        post_state: header.state,
        post_head: header.head_sha,
        reason,
    })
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
    is_resolved: bool,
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
                    is_resolved: false,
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
            let t_id = t
                .and_then(|tv| tv.get("id"))
                .and_then(JsonValue::to_text_string)
                .unwrap_or_default();
            let c_body = c.get("body").and_then(JsonValue::as_str).unwrap_or("");
            let ok = cid == spec.created_id
                && c_author == actor_lower
                && c_pr == spec.pr as i64
                && t.is_some()
                && t_id == spec.thread_id
                && (t_owner.is_empty() || t_owner == spec.repo.to_ascii_lowercase())
                && body_matches(c_body);
            Ok(VerifyRemoteOutcome {
                found: true,
                ok,
                is_resolved: false,
                post_state,
                post_head,
                reason: if ok {
                    "verified".to_string()
                } else {
                    "content_or_target_mismatch".to_string()
                },
            })
        }
        "issue_comment" => {
            let v_res = gh_rest_get(
                &format!("repos/{}/issues/comments/{}", spec.repo, spec.created_id),
                true,
            )?;
            let GhResponse::Data(Some(c)) = v_res else {
                return Ok(VerifyRemoteOutcome {
                    found: false,
                    ok: false,
                    is_resolved: false,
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
                && issue_url.ends_with(&format!("/issues/{}", spec.pr))
                && body_matches(c_body);
            Ok(VerifyRemoteOutcome {
                found: true,
                ok,
                is_resolved: false,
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
                    is_resolved: false,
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
                is_resolved: false,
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
                    is_resolved: false,
                    post_state,
                    post_head,
                    reason: "thread_not_found".to_string(),
                });
            };
            let t_id = t
                .get("id")
                .and_then(JsonValue::to_text_string)
                .unwrap_or_default();
            let is_resolved = t
                .get("isResolved")
                .and_then(JsonValue::as_bool)
                .unwrap_or(false);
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
            let ok = t_id == spec.thread_id
                && is_resolved
                && t_owner == spec.repo.to_ascii_lowercase()
                && t_pr == spec.pr as i64;
            Ok(VerifyRemoteOutcome {
                found: true,
                ok,
                is_resolved,
                post_state,
                post_head,
                reason: if ok {
                    "verified".to_string()
                } else {
                    "thread_not_resolved_or_mismatch".to_string()
                },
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
    kind: String,
    author: String,
    body: String,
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
    let actor_lower = viewer_login.to_ascii_lowercase();
    for item in items {
        if item.author.to_ascii_lowercase() != actor_lower {
            continue;
        }
        for (_, _, found_key, found_op) in scan_b3_markers(&item.body) {
            let key_match = found_key == identity.key;
            let op_match = !found_op.is_empty() && found_op == identity.op_hash;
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
    let ev = parse_json(&raw).map_err(|_| {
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
        let _ = append_state_record(state_path, fin_rec, false);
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
        if seen.insert(c.author.clone()) {
            out.push(JsonValue::str(frame_untrusted_text(&c.author)));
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
            JsonValue::str(frame_untrusted_text(&c.author)),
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
        ("base_sha".to_string(), JsonValue::str(&pr_meta.base_sha)),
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
        let raw_pr_body = pr_meta.body.as_deref().unwrap_or("");
        pr_entries.push((
            "body".to_string(),
            JsonValue::str(frame_untrusted_text(raw_pr_body)),
        ));
        pr_entries.push((
            "body_sha256".to_string(),
            JsonValue::str(sha256_utf8_hex(&normalize_text(raw_pr_body))),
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
                finding_id: None,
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
        let mut outcomes = Vec::with_capacity(pending.len());
        let mut state_updates: Vec<Vec<(String, JsonValue)>> = Vec::new();
        let mut has_uncertain = false;
        let mut threads_cache: HashMap<String, Option<ReviewThread>> = HashMap::new();
        let mut issue_comments_cache: Option<Vec<JsonValue>> = None;
        let mut pull_reviews_cache: Option<Vec<JsonValue>> = None;

        let classify_found =
            |v: &VerifyRemoteOutcome, reviewed_sha: &str, label: &str| -> (String, String) {
                if !v.ok {
                    return ("UNCERTAIN".to_string(), v.reason.clone());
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
            let actor = rec
                .get("actor")
                .and_then(JsonValue::as_str)
                .filter(|s| !s.is_empty())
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
            let mut resolved_id = rec.get("created_id").and_then(JsonValue::to_text_string);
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
                } else if !v.is_resolved && rec_status == "PENDING" {
                    outcome = "CONFIRMED_ABSENCE".to_string();
                    detail = "thread_still_unresolved".to_string();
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
                if resolved_id.is_none() && !marker.is_empty() {
                    if kind == "review_thread_reply" {
                        if !threads_cache.contains_key(&target_id) {
                            let fetched = fetch_single_review_thread(
                                &repo.full, pr_number, &target_id, max_pages, true,
                            )?;
                            threads_cache.insert(target_id.clone(), fetched);
                        }
                        if let Some(Some(th)) = threads_cache.get(&target_id) {
                            if let Some(hit) = th.comments.iter().find(|c| {
                                c.author.eq_ignore_ascii_case(&actor)
                                    && c.body.as_deref().unwrap_or("").contains(&marker)
                            }) {
                                resolved_id = Some(hit.id.clone());
                            }
                        }
                    } else if kind == "issue_comment" {
                        if issue_comments_cache.is_none() {
                            issue_comments_cache = Some(fetch_rest_paginated(
                                &format!("repos/{}/issues/{pr_number}/comments", repo.full),
                                max_pages,
                            )?);
                        }
                        let comments = issue_comments_cache.as_deref().unwrap_or(&[]);
                        if let Some(hit) = comments.iter().find(|c| {
                            c.get("user")
                                .and_then(|u| u.get("login"))
                                .and_then(JsonValue::as_str)
                                .unwrap_or("")
                                .eq_ignore_ascii_case(&actor)
                                && c.get("body")
                                    .and_then(JsonValue::as_str)
                                    .unwrap_or("")
                                    .contains(&marker)
                        }) {
                            resolved_id = hit.get("id").and_then(JsonValue::to_text_string);
                        }
                    } else {
                        if pull_reviews_cache.is_none() {
                            pull_reviews_cache = Some(fetch_rest_paginated(
                                &format!("repos/{}/pulls/{pr_number}/reviews", repo.full),
                                max_pages,
                            )?);
                        }
                        let reviews = pull_reviews_cache.as_deref().unwrap_or(&[]);
                        if let Some(hit) = reviews.iter().find(|r| {
                            r.get("user")
                                .and_then(|u| u.get("login"))
                                .and_then(JsonValue::as_str)
                                .unwrap_or("")
                                .eq_ignore_ascii_case(&actor)
                                && r.get("body")
                                    .and_then(JsonValue::as_str)
                                    .unwrap_or("")
                                    .contains(&marker)
                        }) {
                            resolved_id = hit.get("id").and_then(JsonValue::to_text_string);
                        }
                    }
                }

                if let Some(cid) = resolved_id.as_deref() {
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
                        viewer: &actor,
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
                } else if rec_status == "PENDING" && !marker.is_empty() {
                    outcome = "CONFIRMED_ABSENCE".to_string();
                    detail = format!("no_matching_{kind}_found");
                } else {
                    outcome = "UNCERTAIN".to_string();
                    detail = "missing_identity_for_reconciliation".to_string();
                }
            } else if action == "describe" {
                let target_sha = rec
                    .get("body_sha256")
                    .and_then(JsonValue::as_str)
                    .unwrap_or("");
                let exp_title = rec.get("title").and_then(JsonValue::as_str);
                if target_sha.is_empty() {
                    outcome = "UNCERTAIN".to_string();
                    detail = "missing_body_sha256_for_reconciliation".to_string();
                } else {
                    let v = verify_pull_body(
                        &repo.owner,
                        &repo.name,
                        pr_number,
                        target_sha,
                        exp_title,
                    )?;
                    if v.ok {
                        (outcome, detail) = classify_found(&v, &reviewed_sha, "describe");
                    } else if rec_status == "PENDING" {
                        outcome = "CONFIRMED_ABSENCE".to_string();
                        detail = "remote_body_does_not_match_pending_describe".to_string();
                    } else {
                        outcome = "UNCERTAIN".to_string();
                        detail = v.reason;
                    }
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

fn discover_repo_pr_template(repo_root: &Path) -> Option<(String, String)> {
    let read_safe_tpl = |rel: &str| -> Option<(String, String)> {
        let mut cur = repo_root.to_path_buf();
        let parts: Vec<&str> = rel.split('/').collect();
        for (idx, part) in parts.iter().enumerate() {
            cur.push(part);
            let meta = std::fs::symlink_metadata(&cur).ok()?;
            if is_reparse_or_symlink_meta(&meta) {
                return None;
            }
            if idx + 1 < parts.len() && !meta.is_dir() {
                return None;
            }
        }
        let full_str = cur.to_str()?;
        let content = read_safe_input_file(full_str, "repo_pr_template", MAX_FILE_BYTES).ok()?;
        let norm = normalize_text(&content);
        if norm.trim().is_empty() {
            None
        } else {
            Some((rel.to_string(), norm))
        }
    };

    for rel in [
        ".github/pull_request_template.md",
        ".github/PULL_REQUEST_TEMPLATE.md",
        "docs/pull_request_template.md",
        "pull_request_template.md",
        "PULL_REQUEST_TEMPLATE.md",
    ] {
        if let Some(hit) = read_safe_tpl(rel) {
            return Some(hit);
        }
    }

    let dir = repo_root.join(".github/PULL_REQUEST_TEMPLATE");
    let gh_meta = std::fs::symlink_metadata(repo_root.join(".github")).ok()?;
    let dir_meta = std::fs::symlink_metadata(&dir).ok()?;
    if is_reparse_or_symlink_meta(&gh_meta)
        || is_reparse_or_symlink_meta(&dir_meta)
        || !dir_meta.is_dir()
    {
        return None;
    }
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .ok()?
        .filter_map(|ent| ent.ok())
        .filter_map(|ent| {
            let name = ent.file_name().into_string().ok()?;
            if name.to_ascii_lowercase().ends_with(".md") {
                Some(name)
            } else {
                None
            }
        })
        .collect();
    names.sort();
    for name in names {
        if let Some(hit) = read_safe_tpl(&format!(".github/PULL_REQUEST_TEMPLATE/{name}")) {
            return Some(hit);
        }
    }
    None
}

fn split_markdown_h2_sections(markdown: &str) -> (String, Vec<(String, String)>) {
    let norm = normalize_text(markdown);
    let mut preamble_lines: Vec<&str> = Vec::new();
    let mut sections: Vec<(String, Vec<&str>)> = Vec::new();
    let mut active_fence: Option<(char, usize)> = None;

    for line in norm.lines() {
        let trimmed_start = line.trim_start();
        if let Some(fc) = trimmed_start
            .chars()
            .next()
            .filter(|&c| c == '`' || c == '~')
        {
            let count = trimmed_start.chars().take_while(|&c| c == fc).count();
            if count >= 3 {
                match active_fence {
                    Some((open_ch, open_len)) if open_ch == fc && count >= open_len => {
                        active_fence = None;
                    }
                    None => active_fence = Some((fc, count)),
                    _ => {}
                }
            }
        }
        if active_fence.is_none() {
            if let Some(heading) = line.strip_prefix("## ") {
                if !heading.starts_with('#') {
                    sections.push((heading.trim().to_string(), Vec::new()));
                    continue;
                }
            }
        }
        if let Some((_, body_lines)) = sections.last_mut() {
            body_lines.push(line);
        } else {
            preamble_lines.push(line);
        }
    }

    let trim_block = |lines: Vec<&str>| lines.join("\n").trim().to_string();
    (
        trim_block(preamble_lines),
        sections
            .into_iter()
            .map(|(h, b)| (h, trim_block(b)))
            .collect(),
    )
}

fn has_substantive_markdown(body: &str) -> bool {
    let mut rest = body;
    let mut stripped = String::new();
    while let Some(start) = rest.find("<!--") {
        stripped.push_str(&rest[..start]);
        if let Some(end) = rest[start + 4..].find("-->") {
            rest = &rest[start + 4 + end + 3..];
        } else {
            rest = "";
            break;
        }
    }
    stripped.push_str(rest);
    !stripped.trim().is_empty()
}

fn is_managed_pr_section(heading: &str) -> bool {
    matches!(
        heading.trim().to_ascii_lowercase().as_str(),
        "summary"
            | "changes"
            | "verification"
            | "risks & limitations"
            | "risks & compatibility"
            | "related issues"
    )
}

fn reconcile_pr_description(
    existing_body: &str,
    incoming_body: &str,
    repo_template: Option<&str>,
) -> (String, Vec<String>) {
    let (ex_pre, ex_secs) = split_markdown_h2_sections(existing_body);
    let (in_pre, in_secs) = split_markdown_h2_sections(incoming_body);

    let mut out_parts: Vec<String> = Vec::new();
    let eff_pre = if has_substantive_markdown(&in_pre) {
        in_pre
    } else if has_substantive_markdown(&ex_pre) {
        ex_pre
    } else {
        String::new()
    };
    if !eff_pre.is_empty() {
        out_parts.push(eff_pre);
    }

    let mut present_keys: BTreeSet<String> = BTreeSet::new();
    for (heading, body) in in_secs {
        if heading.is_empty() || !has_substantive_markdown(&body) {
            continue;
        }
        present_keys.insert(heading.to_ascii_lowercase());
        out_parts.push(format!("## {heading}\n\n{body}"));
    }

    let mut preserved_custom = Vec::new();
    for (heading, body) in ex_secs {
        if heading.is_empty() || is_managed_pr_section(&heading) || !has_substantive_markdown(&body)
        {
            continue;
        }
        let key = heading.to_ascii_lowercase();
        if present_keys.insert(key) {
            preserved_custom.push(heading.clone());
            out_parts.push(format!("## {heading}\n\n{body}"));
        }
    }

    if existing_body.trim().is_empty() {
        if let Some(tpl) = repo_template {
            let (_, tpl_secs) = split_markdown_h2_sections(tpl);
            for (heading, body) in tpl_secs {
                if heading.is_empty()
                    || is_managed_pr_section(&heading)
                    || !has_substantive_markdown(&body)
                {
                    continue;
                }
                let key = heading.to_ascii_lowercase();
                if present_keys.insert(key) {
                    preserved_custom.push(heading.clone());
                    out_parts.push(format!("## {heading}\n\n{body}"));
                }
            }
        }
    }

    (out_parts.join("\n\n"), preserved_custom)
}

struct DescribePrep {
    base_sha: String,
    initial_body_sha256: String,
    final_body: String,
    target_body_sha256: String,
    preserved_custom_sections: Vec<String>,
    repo_template_path: Option<String>,
    identity: OpIdentity,
}

fn handle_describe(flags: &PrGithubFlags) -> Result<PrExit, PrExit> {
    let repo = validate_repo_flag(flags.str_opt("repo"))?;
    let pr_number = validate_pr_flag(flags.str_opt("pr"))?;
    let expected_head = validate_sha_flag(flags.str_opt("expected-head"), "--expected-head")?;
    let expected_body_sha = match flags.str_opt("expected-body-sha256") {
        Some(raw) => {
            let norm = raw.trim().to_ascii_lowercase();
            if !crate::fs::is_hex64_lower(&norm) {
                return Err(err_simple(
                    "PR_INVALID_ARGS",
                    "Invalid --expected-body-sha256 (expected 64-char hex)",
                ));
            }
            Some(norm)
        }
        None => None,
    };
    let verified_head = match flags.str_opt("verified-head") {
        Some(raw) => Some(validate_sha_flag(Some(raw), "--verified-head")?),
        None => None,
    };
    let title_opt = match flags.str_opt("title") {
        Some(raw) => {
            let t = raw.trim();
            if t.is_empty() || crate::fs::has_control_chars(t) || t.chars().count() > 256 {
                return Err(err_simple(
                    "PR_INVALID_ARGS",
                    "Invalid --title (must be 1..=256 chars with no control characters)",
                ));
            }
            Some(t.to_string())
        }
        None => None,
    };
    let body_file = flags.str_opt("body-file").unwrap_or("");
    let incoming_norm = normalize_text(&read_safe_input_file(
        body_file,
        "--body-file",
        MAX_FILE_BYTES,
    )?);
    if incoming_norm.trim().is_empty() {
        return Err(err_simple("PR_INVALID_ARGS", "--body-file is empty"));
    }
    let preserve_human = flags.bool_flag("preserve-human-sections");
    let explicit_key = validate_key_flag(flags.str_opt("idempotency-key"))?;
    let is_draft = flags.bool_flag("draft");
    let auth_write = flags.bool_flag("authorize-write");
    if is_draft && auth_write {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            "--draft cannot be combined with --authorize-write",
        ));
    }
    if let Some(vh) = verified_head.as_deref() {
        if vh != expected_head {
            return Err(err_blocked_before_write(
                "PR_STALE_VERIFICATION",
                format!(
                    "Verification receipt HEAD ({vh}) does not match current --expected-head ({expected_head}); refresh verification before updating PR description"
                ),
                vec![
                    ("verified_head".to_string(), JsonValue::str(vh)),
                    ("expected_head".to_string(), JsonValue::str(&expected_head)),
                ],
            ));
        }
    }

    let repo_tpl = flags
        .str_opt("repo-root")
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .and_then(|dir| discover_repo_pr_template(&dir));

    if is_draft {
        let (draft_body, preserved) = if preserve_human {
            reconcile_pr_description(
                "",
                &incoming_norm,
                repo_tpl.as_ref().map(|(_, c)| c.as_str()),
            )
        } else {
            (incoming_norm.clone(), Vec::new())
        };
        if draft_body.chars().count() > MAX_BODY_CHARS {
            return Err(err_simple(
                "PR_FILE_GUARD",
                format!("PR description exceeds {MAX_BODY_CHARS} chars"),
            ));
        }
        let body_sha = sha256_utf8_hex(&draft_body);
        let op_payload = JsonValue::obj(vec![
            ("body_sha256".to_string(), JsonValue::str(&body_sha)),
            (
                "title".to_string(),
                title_opt.as_deref().map_or(JsonValue::Null, JsonValue::str),
            ),
        ])
        .to_json_string();
        let id_obj = compute_operation_identity(
            &repo.full,
            pr_number,
            "draft",
            "describe",
            "pr",
            &pr_number.to_string(),
            &expected_head,
            if preserve_human {
                "reconcile"
            } else {
                "replace"
            },
            "",
            &op_payload,
            &explicit_key,
        );
        return Ok(pr_emit(
            JsonValue::obj(vec![
                ("status".to_string(), JsonValue::str("PR_DRAFT_OK")),
                ("action".to_string(), JsonValue::str("describe")),
                ("mutated".to_string(), JsonValue::Bool(false)),
                ("repo".to_string(), JsonValue::str(&repo.full)),
                ("pr".to_string(), JsonValue::num_u64(pr_number)),
                ("expected_head".to_string(), JsonValue::str(&expected_head)),
                (
                    "preserve_human_sections".to_string(),
                    JsonValue::Bool(preserve_human),
                ),
                (
                    "repo_template_path".to_string(),
                    repo_tpl
                        .as_ref()
                        .map_or(JsonValue::Null, |(p, _)| JsonValue::str(p)),
                ),
                (
                    "preserved_custom_sections".to_string(),
                    JsonValue::Array(
                        preserved
                            .iter()
                            .map(|h| JsonValue::str(sanitize_untrusted_text(h)))
                            .collect(),
                    ),
                ),
                ("body_sha256".to_string(), JsonValue::str(&body_sha)),
                ("idempotency_key".to_string(), JsonValue::str(&id_obj.key)),
                (
                    "operation_hash".to_string(),
                    JsonValue::str(&id_obj.op_hash),
                ),
                (
                    "body_preview".to_string(),
                    JsonValue::str(sanitize_untrusted_text(&draft_body)),
                ),
            ]),
            EXIT_OK,
        ));
    }

    if !auth_write {
        return Err(err_blocked_before_write(
            "PR_AUTH_REQUIRED",
            "Explicit --authorize-write is required to update a PR description (or use --draft)",
            Vec::new(),
        ));
    }

    let git_ctx = resolve_git_context(flags.str_opt("repo-root"))?;
    assert_mutation_owner_allowed(&git_ctx, "describe", flags.str_opt("repo-root"))?;
    let state_path = resolve_canonical_state_path(&git_ctx.git_common_dir, &repo.full, pr_number)?;
    let repo_tpl = discover_repo_pr_template(&git_ctx.repo_root);
    let expected_initial_cell: RefCell<Option<String>> = RefCell::new(None);

    execute_guarded_mutation(
        &state_path,
        &repo,
        pr_number,
        &expected_head,
        "describe",
        1,
        |_header| {
            let full_header = fetch_pr_header_with_body(&repo.owner, &repo.name, pr_number)?;
            assert_open_and_fresh_head(&full_header, &expected_head)?;
            let remote_norm = normalize_text(full_header.body.as_deref().unwrap_or(""));
            let current_sha = sha256_utf8_hex(&remote_norm);

            let (final_body, preserved_custom) = if preserve_human {
                reconcile_pr_description(
                    &remote_norm,
                    &incoming_norm,
                    repo_tpl.as_ref().map(|(_, c)| c.as_str()),
                )
            } else {
                (incoming_norm.clone(), Vec::new())
            };
            if final_body.chars().count() > MAX_BODY_CHARS {
                return Err(err_simple(
                    "PR_FILE_GUARD",
                    format!("PR description exceeds {MAX_BODY_CHARS} chars"),
                ));
            }
            let target_sha = sha256_utf8_hex(&final_body);
            let op_payload = JsonValue::obj(vec![
                ("body_sha256".to_string(), JsonValue::str(&target_sha)),
                (
                    "title".to_string(),
                    title_opt.as_deref().map_or(JsonValue::Null, JsonValue::str),
                ),
            ])
            .to_json_string();
            let identity = compute_operation_identity(
                &repo.full,
                pr_number,
                &full_header.viewer,
                "describe",
                "pr",
                &pr_number.to_string(),
                &expected_head,
                if preserve_human {
                    "reconcile"
                } else {
                    "replace"
                },
                "",
                &op_payload,
                &explicit_key,
            );

            let title_matches = match title_opt.as_deref() {
                Some(t) => full_header.title.as_deref().map(str::trim) == Some(t.trim()),
                None => true,
            };
            let prior_records = read_state_records(&state_path)?;
            let reconciled_ok_ops: BTreeSet<&str> = prior_records
                .iter()
                .filter(|r| {
                    r.get("action").and_then(JsonValue::as_str) == Some("reconcile")
                        && r.get("status").and_then(JsonValue::as_str)
                            == Some("RECONCILED_CONFIRMED")
                })
                .filter_map(|r| r.get("op_id").and_then(JsonValue::as_str))
                .collect();
            let already_applied_by_us = prior_records.iter().any(|r| {
                let st = r.get("status").and_then(JsonValue::as_str).unwrap_or("");
                let op_id = r.get("op_id").and_then(JsonValue::as_str).unwrap_or("");
                r.get("action").and_then(JsonValue::as_str) == Some("describe")
                    && (st == "PR_DESCRIBE_OK"
                        || (!op_id.is_empty() && reconciled_ok_ops.contains(op_id)))
                    && r.get("op_hash").and_then(JsonValue::as_str)
                        == Some(identity.op_hash.as_str())
                    && r.get("body_sha256").and_then(JsonValue::as_str)
                        == Some(current_sha.as_str())
            });
            let cas_matches = match expected_body_sha.as_deref() {
                Some(exp) => exp == current_sha,
                None => remote_norm.trim().is_empty(),
            };

            if current_sha == target_sha && title_matches && (cas_matches || already_applied_by_us)
            {
                return Ok(PrepareResult::EarlyEmit {
                    payload: JsonValue::obj(vec![
                        ("status".to_string(), JsonValue::str("PR_IDEMPOTENT_SKIP")),
                        ("action".to_string(), JsonValue::str("describe")),
                        ("mutated".to_string(), JsonValue::Bool(false)),
                        ("repo".to_string(), JsonValue::str(&repo.full)),
                        ("pr".to_string(), JsonValue::num_u64(pr_number)),
                        ("body_sha256".to_string(), JsonValue::str(&target_sha)),
                        ("idempotency_key".to_string(), JsonValue::str(&identity.key)),
                        (
                            "operation_hash".to_string(),
                            JsonValue::str(&identity.op_hash),
                        ),
                    ]),
                    audit_record: None,
                });
            }

            if !cas_matches && !already_applied_by_us {
                let reason = if expected_body_sha.is_some() {
                    format!(
                        "Remote PR description changed concurrently (expected sha256={}, remote sha256={current_sha}); re-fetch and reconcile before updating",
                        expected_body_sha.as_deref().unwrap_or("")
                    )
                } else {
                    "Existing non-empty PR description requires --expected-body-sha256 (from `b3 pr fetch --include-bodies`) to prevent concurrent overwrite".to_string()
                };
                return Err(err_blocked_before_write(
                    "PR_CONCURRENT_BODY_MODIFIED",
                    reason,
                    vec![
                        (
                            "current_body_sha256".to_string(),
                            JsonValue::str(&current_sha),
                        ),
                        ("expected_head".to_string(), JsonValue::str(&expected_head)),
                    ],
                ));
            }

            *expected_initial_cell.borrow_mut() = Some(current_sha.clone());
            let mut pending_meta = vec![
                ("target_kind".to_string(), JsonValue::str("pull_body")),
                (
                    "target_id".to_string(),
                    JsonValue::str(pr_number.to_string()),
                ),
                ("key".to_string(), JsonValue::str(&identity.key)),
                ("op_hash".to_string(), JsonValue::str(&identity.op_hash)),
                ("body_sha256".to_string(), JsonValue::str(&target_sha)),
                (
                    "previous_body_sha256".to_string(),
                    JsonValue::str(&current_sha),
                ),
            ];
            if let Some(t) = title_opt.as_deref() {
                pending_meta.push(("title".to_string(), JsonValue::str(t)));
            }
            Ok(PrepareResult::Proceed {
                pending_meta,
                extra_ids: Vec::new(),
                state: DescribePrep {
                    base_sha: full_header.base_sha,
                    initial_body_sha256: current_sha,
                    final_body,
                    target_body_sha256: target_sha,
                    preserved_custom_sections: preserved_custom,
                    repo_template_path: repo_tpl.as_ref().map(|(p, _)| p.clone()),
                    identity,
                },
            })
        },
        || {
            if let Some(exp_initial) = expected_initial_cell.borrow().as_deref() {
                let latest = fetch_pr_header_with_body(&repo.owner, &repo.name, pr_number)?;
                assert_open_and_fresh_head(&latest, &expected_head)?;
                let latest_sha =
                    sha256_utf8_hex(&normalize_text(latest.body.as_deref().unwrap_or("")));
                if latest_sha != exp_initial {
                    return Err(err_blocked_before_write(
                        "PR_CONCURRENT_BODY_MODIFIED",
                        format!(
                            "Remote PR description changed between prepare and PATCH (expected sha256={exp_initial}, current sha256={latest_sha})"
                        ),
                        vec![("current_body_sha256".to_string(), JsonValue::str(&latest_sha))],
                    ));
                }
            }
            Ok(())
        },
        |prep, _header| {
            let mut fields = vec![("body".to_string(), JsonValue::str(&prep.final_body))];
            if let Some(t) = title_opt.as_deref() {
                fields.push(("title".to_string(), JsonValue::str(t)));
            }
            let payload = JsonValue::Object(fields);
            let _ = gh_rest_patch(&format!("repos/{}/pulls/{pr_number}", repo.full), &payload)?;
            Ok(MutationResult {
                created_id: Some(pr_number.to_string()),
                require_id: false,
            })
        },
        |prep, _header, _created_id, _pages| {
            verify_pull_body(
                &repo.owner,
                &repo.name,
                pr_number,
                &prep.target_body_sha256,
                title_opt.as_deref(),
            )
        },
        |prep, _header, _created_id, v_res| {
            let mut out = vec![
                ("status".to_string(), JsonValue::str("PR_DESCRIBE_OK")),
                ("action".to_string(), JsonValue::str("describe")),
                ("mutated".to_string(), JsonValue::Bool(true)),
                ("repo".to_string(), JsonValue::str(&repo.full)),
                ("pr".to_string(), JsonValue::num_u64(pr_number)),
                ("base_sha".to_string(), JsonValue::str(&prep.base_sha)),
                (
                    "previous_body_sha256".to_string(),
                    JsonValue::str(&prep.initial_body_sha256),
                ),
                (
                    "body_sha256".to_string(),
                    JsonValue::str(&prep.target_body_sha256),
                ),
                (
                    "preserve_human_sections".to_string(),
                    JsonValue::Bool(preserve_human),
                ),
                (
                    "repo_template_path".to_string(),
                    prep.repo_template_path
                        .as_deref()
                        .map_or(JsonValue::Null, JsonValue::str),
                ),
                (
                    "preserved_custom_sections".to_string(),
                    JsonValue::Array(
                        prep.preserved_custom_sections
                            .iter()
                            .map(|h| JsonValue::str(sanitize_untrusted_text(h)))
                            .collect(),
                    ),
                ),
                (
                    "idempotency_key".to_string(),
                    JsonValue::str(&prep.identity.key),
                ),
                (
                    "operation_hash".to_string(),
                    JsonValue::str(&prep.identity.op_hash),
                ),
                ("verified_remote".to_string(), JsonValue::Bool(true)),
                (
                    "verified_head".to_string(),
                    JsonValue::str(&v_res.post_head),
                ),
            ];
            if let Some(vh) = verified_head.as_deref() {
                out.push(("checked_verified_head".to_string(), JsonValue::str(vh)));
            }
            JsonValue::Object(out)
        },
    )
}

fn contains_commit_sha_token(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i].is_ascii_hexdigit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_hexdigit() {
                i += 1;
            }
            let len = i - start;
            let left_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
            let right_ok = i == bytes.len() || !bytes[i].is_ascii_alphanumeric();
            if left_ok && right_ok && (7..=40).contains(&len) {
                return true;
            }
        } else {
            i += 1;
        }
    }
    false
}

fn validate_optional_reply_status(
    raw_status: Option<&str>,
    raw_body: &str,
) -> Result<Option<(&'static str, bool)>, PrExit> {
    let Some(raw) = raw_status else {
        return Ok(None);
    };
    let canonical = match raw.trim().to_ascii_lowercase().as_str() {
        "fixed" => ("fixed", true),
        "partially-fixed" => ("partially-fixed", false),
        "already-addressed" => ("already-addressed", true),
        "disagreed" => ("disagreed", false),
        "deferred" => ("deferred", false),
        "needs-clarification" => ("needs-clarification", false),
        other => {
            return Err(err_simple(
                "PR_INVALID_ARGS",
                format!(
                    "Invalid --status '{other}' (expected fixed|partially-fixed|already-addressed|disagreed|deferred|needs-clarification)"
                ),
            ));
        }
    };
    if canonical.0 == "fixed" && !contains_commit_sha_token(raw_body) {
        return Err(err_simple(
            "PR_INVALID_ARGS",
            "Reply with --status fixed must cite a commit SHA (7..=40 hex chars)",
        ));
    }
    Ok(Some(canonical))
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
    let reply_status = validate_optional_reply_status(flags.str_opt("status"), &raw_body)?;
    let reply_mode_str = reply_status.map_or("", |(s, _)| s);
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
            reply_mode_str,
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
        let mut draft_entries = vec![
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
        ];
        if let Some((st, elig)) = reply_status {
            draft_entries.push(("reply_status".to_string(), JsonValue::str(st)));
            draft_entries.push(("eligible_for_resolve".to_string(), JsonValue::Bool(elig)));
        }
        return Ok(pr_emit(JsonValue::Object(draft_entries), EXIT_OK));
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
            let scan_items: Vec<IdemCandidate> = if target_kind == "review_thread" {
                let Some(thread) =
                    fetch_single_review_thread(&repo.full, pr_number, &target_id, max_pages, true)?
                else {
                    return Err(err_simple(
                        "PR_TARGET_MISMATCH",
                        format!(
                            "Review thread {target_id} does not belong to {}#{pr_number}",
                            repo.full
                        ),
                    ));
                };
                thread
                    .comments
                    .into_iter()
                    .map(|c| IdemCandidate {
                        id: c.id,
                        kind: "review_thread_reply".to_string(),
                        author: c.author,
                        body: c.body.unwrap_or_default(),
                    })
                    .collect()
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
                if tid_str != target_id || !issue_url.ends_with(&format!("/issues/{pr_number}")) {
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
                let raw_list = fetch_rest_paginated(
                    &format!("repos/{}/issues/{pr_number}/comments", repo.full),
                    max_pages,
                )?;
                raw_list
                    .iter()
                    .map(|c| IdemCandidate {
                        id: c
                            .get("id")
                            .and_then(JsonValue::to_text_string)
                            .unwrap_or_default(),
                        kind: "issue_comment".to_string(),
                        author: c
                            .get("user")
                            .and_then(|u| u.get("login"))
                            .and_then(JsonValue::as_str)
                            .unwrap_or("")
                            .to_string(),
                        body: c
                            .get("body")
                            .and_then(JsonValue::as_str)
                            .unwrap_or("")
                            .to_string(),
                    })
                    .collect()
            };

            let identity = compute_operation_identity(
                &repo.full,
                pr_number,
                &header.viewer,
                "reply",
                target_kind,
                &target_id,
                &expected_head,
                reply_mode_str,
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
            if let Some((st, elig)) = reply_status {
                entries.push(("reply_status".to_string(), JsonValue::str(st)));
                entries.push(("eligible_for_resolve".to_string(), JsonValue::Bool(elig)));
            }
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
            let thread =
                fetch_single_review_thread(&repo.full, pr_number, &thread_id, max_pages, false)?;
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
                    if iurl.ends_with(&format!("/issues/{pr_number}")) {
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

            let commit_res =
                gh_rest_get(&format!("repos/{}/commits/{fix_commit}", repo.full), true)?;
            let mut touched = BTreeSet::new();
            let commit_found = match commit_res {
                GhResponse::Data(Some(d)) => {
                    if let Some(files) = d.get("files").and_then(JsonValue::as_array) {
                        for f in files {
                            if let Some(fnm) = f.get("filename").and_then(JsonValue::as_str) {
                                touched.insert(fnm.to_string());
                            }
                            if let Some(pnm) =
                                f.get("previous_filename").and_then(JsonValue::as_str)
                            {
                                touched.insert(pnm.to_string());
                            }
                        }
                    }
                    true
                }
                _ => false,
            };
            if !commit_found || !paths_to_verify.iter().all(|p| touched.contains(p)) {
                return Err(err_blocked_before_write(
                    "PR_VERIFY_REQUIRED",
                    format!(
                        "Remote fix commit {fix_commit} does not modify all verified paths ({})",
                        paths_to_verify.join(", ")
                    ),
                    Vec::new(),
                ));
            }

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

fn is_valid_finding_id(fid: &str) -> bool {
    !fid.is_empty()
        && fid.len() <= 40
        && fid
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn extract_open_finding_ids(threads: &[ReviewThread], viewer: &str) -> BTreeSet<String> {
    let mut open = BTreeSet::new();
    for th in threads {
        if th.is_resolved {
            continue;
        }
        // Only the thread root comment authored by the authenticated reviewer may establish
        // an active finding ID; untrusted author replies or third-party threads cannot suppress findings.
        let Some(root) = th.comments.first() else {
            continue;
        };
        if !root.author.eq_ignore_ascii_case(viewer) {
            continue;
        }
        let Some(body) = root.body.as_deref() else {
            continue;
        };
        let mut rest = body;
        while let Some(idx) = rest.find("**[") {
            let after = &rest[idx + 3..];
            if let Some(sep) = after.find(" · ") {
                let cand = after[..sep].trim();
                let after_sep = &after[sep + " · ".len()..];
                let valid_closure = ["CRITICAL] — ", "HIGH] — ", "MEDIUM] — ", "LOW] — "]
                    .iter()
                    .any(|p| after_sep.starts_with(p));
                if is_valid_finding_id(cand) && valid_closure {
                    open.insert(cand.to_string());
                }
                rest = after_sep;
            } else {
                rest = after;
            }
        }
    }
    open
}

fn parse_and_validate_inline_json(
    inline_json_path: &str,
    allow_empty: bool,
) -> Result<Vec<InlineCommentSpec>, PrExit> {
    let raw = read_safe_input_file(inline_json_path, "--inline-json", MAX_FILE_BYTES)?;
    let parsed = parse_json(&raw)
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
    let mut seen_fids = BTreeSet::new();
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
        let finding_id = match item
            .get("finding_id")
            .or_else(|| item.get("id"))
            .filter(|v| !matches!(v, JsonValue::Null))
        {
            Some(v) => {
                let raw_fid = v.as_str().unwrap_or("").trim();
                if !is_valid_finding_id(raw_fid) {
                    return Err(err_simple(
                        "PR_INVALID_ARGS",
                        format!(
                            "Inline finding[{idx}] has invalid finding_id (expected 1..=40 chars in [A-Za-z0-9._-])"
                        ),
                    ));
                }
                if !seen_fids.insert(raw_fid.to_string()) {
                    return Err(err_simple(
                        "PR_INVALID_ARGS",
                        format!("Duplicate finding_id '{raw_fid}' in --inline-json"),
                    ));
                }
                Some(raw_fid.to_string())
            }
            None => None,
        };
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
        let impact = item
            .get("impact")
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
        let header = match &finding_id {
            Some(fid) => format!("**[{fid} · {severity}] — {title}**"),
            None => format!("**[{severity}] — {title}**"),
        };
        let formatted = if impact.is_empty() {
            format!("{header}\n\n{body}\n\n**Suggested fix:** {fix}")
        } else {
            format!("{header}\n\n{body}\n\n**Impact:** {impact}\n\n**Suggested fix:** {fix}")
        };
        if formatted.chars().count() > MAX_BODY_CHARS {
            return Err(err_simple(
                "PR_FILE_GUARD",
                format!("Inline finding[{idx}] exceeds {MAX_BODY_CHARS} chars"),
            ));
        }
        specs.push(InlineCommentSpec {
            finding_id,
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
    finding_id: Option<String>,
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
    let norm_summary = normalize_text(summary_body);
    for ic in inline_items {
        let norm_inline = normalize_text(&ic.body);
        let dup_header = ic
            .finding_id
            .as_ref()
            .and_then(|_| norm_inline.lines().next())
            .is_some_and(|hdr| !hdr.is_empty() && norm_summary.contains(hdr));
        if norm_summary.contains(&norm_inline) || dup_header {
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
    skipped_existing_fids: Vec<String>,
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
                            finding_id: ic.finding_id.clone(),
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
                                finding_id: ic.finding_id.clone(),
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
                            finding_id: ic.finding_id.clone(),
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

            let mut skipped_existing_fids: Vec<String> = Vec::new();
            if inline_comments.iter().any(|ic| ic.finding_id.is_some()) {
                let (_, _, threads) = fetch_all_review_threads(
                    &repo.owner,
                    &repo.name,
                    pr_number,
                    max_pages,
                    true,
                    false,
                )?;
                let open_fids = extract_open_finding_ids(&threads, &header.viewer);
                if !open_fids.is_empty() {
                    anchorable_inline.retain(|ic| {
                        if let Some(fid) = ic.finding_id.as_deref() {
                            if open_fids.contains(fid) {
                                skipped_existing_fids.push(fid.to_string());
                                return false;
                            }
                        }
                        true
                    });
                    unanchorable_findings.retain(|uf| {
                        if let Some(fid) = uf.finding_id.as_deref() {
                            if open_fids.contains(fid) {
                                skipped_existing_fids.push(fid.to_string());
                                return false;
                            }
                        }
                        true
                    });
                }
            }
            let skipped_fids_json: Vec<JsonValue> =
                skipped_existing_fids.iter().map(JsonValue::str).collect();

            if requested_mode == "inline"
                && anchorable_inline.is_empty()
                && unanchorable_findings.is_empty()
                && !skipped_existing_fids.is_empty()
            {
                return Ok(PrepareResult::EarlyEmit {
                    payload: JsonValue::obj(vec![
                        ("status".to_string(), JsonValue::str("PR_IDEMPOTENT_SKIP")),
                        ("action".to_string(), JsonValue::str("comment")),
                        ("mutated".to_string(), JsonValue::Bool(false)),
                        ("mode".to_string(), JsonValue::str(requested_mode)),
                        ("requested_mode".to_string(), JsonValue::str(requested_mode)),
                        ("effective_mode".to_string(), JsonValue::str("inline")),
                        (
                            "eligible_findings".to_string(),
                            JsonValue::num_u64(eligible_findings),
                        ),
                        ("posted_inline_count".to_string(), JsonValue::num_u64(0)),
                        (
                            "unanchorable_findings".to_string(),
                            JsonValue::Array(Vec::new()),
                        ),
                        (
                            "skipped_existing_finding_ids".to_string(),
                            JsonValue::Array(skipped_fids_json),
                        ),
                        ("failures".to_string(), JsonValue::Array(Vec::new())),
                    ]),
                    audit_record: None,
                });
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

            let raw_issue = if transport == "issue_comment" || !explicit_key.is_empty() {
                fetch_rest_paginated(
                    &format!("repos/{}/issues/{pr_number}/comments", repo.full),
                    max_pages,
                )?
            } else {
                Vec::new()
            };
            let raw_reviews = if transport == "pull_review" || !explicit_key.is_empty() {
                fetch_rest_paginated(
                    &format!("repos/{}/pulls/{pr_number}/reviews", repo.full),
                    max_pages,
                )?
            } else {
                Vec::new()
            };
            let mut candidates = Vec::with_capacity(raw_issue.len() + raw_reviews.len());
            for c in &raw_issue {
                candidates.push(IdemCandidate {
                    id: c
                        .get("id")
                        .and_then(JsonValue::to_text_string)
                        .unwrap_or_default(),
                    kind: "issue_comment".to_string(),
                    author: c
                        .get("user")
                        .and_then(|u| u.get("login"))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("")
                        .to_string(),
                    body: c
                        .get("body")
                        .and_then(JsonValue::as_str)
                        .unwrap_or("")
                        .to_string(),
                });
            }
            for r in &raw_reviews {
                candidates.push(IdemCandidate {
                    id: r
                        .get("id")
                        .and_then(JsonValue::to_text_string)
                        .unwrap_or_default(),
                    kind: "pull_review".to_string(),
                    author: r
                        .get("user")
                        .and_then(|u| u.get("login"))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("")
                        .to_string(),
                    body: r
                        .get("body")
                        .and_then(JsonValue::as_str)
                        .unwrap_or("")
                        .to_string(),
                });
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
                            is_resolved: false,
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
                        (
                            "skipped_existing_finding_ids".to_string(),
                            JsonValue::Array(skipped_fids_json.clone()),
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
                            skipped_existing_fids,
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
            let skipped_fids_json: Vec<JsonValue> = prep
                .skipped_existing_fids
                .iter()
                .map(JsonValue::str)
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
                (
                    "skipped_existing_finding_ids".to_string(),
                    JsonValue::Array(skipped_fids_json),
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

/// Entrypoint for `b3 pr <fetch|reconcile|describe|reply|resolve|comment>`.
/// Always returns structured single-line JSON on stdout (even on errors) and exit code 0/1/2.
pub(crate) fn run(
    action: PrGithubAction,
    flags: &PrGithubFlags,
    ops: &PrGuardOps,
) -> Result<(String, i32), B3Error> {
    let outcome = match action {
        PrGithubAction::Fetch => handle_fetch(flags),
        PrGithubAction::Reconcile => handle_reconcile(flags),
        PrGithubAction::Describe => handle_describe(flags),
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
    fn reconcile_pr_description_handles_fences_custom_sections_and_omits_empty() {
        let existing = "\
Reviewer context: please check rollout flags first.

## Summary

Old initial summary mentioning experimental cache.

## Changes

- Added experimental cache layer (later reverted).

## Rollout Notes

Run migration script before toggling feature flag `enable_v2`.

## Checklist

- [x] Human-verified migration dry run

## Related Issues

<!-- none -->
";
        let incoming = "\
## Summary

Cumulative delivery combining PR communication lifecycle and token cache bug fix.

## Changes

- **Feature:** Unified PR description reconciliation and update comments.
- **Bug Fix:** Fixed token cache expiry off-by-one (root cause: `<=` comparison; added regression test).
- **Refactor:** Consolidated REST mutation helpers without changing public API.

```markdown
## Summary
This fenced heading inside an example must never be parsed as a section boundary.
```

## Verification

- `cargo test`: 370 passed, 0 failed at HEAD `d444444` (PR-wide).

## Related Issues

<!-- empty placeholder should be omitted -->
";
        let (reconciled, preserved) = super::reconcile_pr_description(existing, incoming, None);
        assert_eq!(
            preserved,
            vec!["Rollout Notes".to_string(), "Checklist".to_string()]
        );
        assert!(
            reconciled.contains("## Checklist\n\n- [x] Human-verified migration dry run"),
            "human checklist must be preserved when incoming omits it:\n{reconciled}"
        );
        assert!(
            reconciled.contains("Reviewer context: please check rollout flags first."),
            "human preamble must be preserved:\n{reconciled}"
        );
        assert!(
            reconciled.contains("## Rollout Notes\n\nRun migration script"),
            "human custom section must be preserved:\n{reconciled}"
        );
        assert!(
            !reconciled.contains("later reverted"),
            "reverted/superseded claim must be replaced:\n{reconciled}"
        );
        assert!(
            !reconciled.contains("## Related Issues"),
            "comment-only empty sections must be omitted:\n{reconciled}"
        );
        assert!(
            reconciled.contains("This fenced heading inside an example"),
            "fenced code block content must stay intact:\n{reconciled}"
        );
    }

    #[test]
    fn discover_repo_pr_template_respects_priority_and_rejects_symlinks() {
        let td = std::env::temp_dir().join(format!("b3-pr-tpl-{}", std::process::id()));
        let _ = fs::remove_dir_all(&td);
        let gh_dir = td.join(".github");
        let docs_dir = td.join("docs");
        fs::create_dir_all(&gh_dir).unwrap();
        fs::create_dir_all(&docs_dir).unwrap();

        fs::write(
            docs_dir.join("pull_request_template.md"),
            "## Summary\nDocs\n",
        )
        .unwrap();
        let (rel1, _) = super::discover_repo_pr_template(&td).expect("docs template");
        assert_eq!(rel1, "docs/pull_request_template.md");

        fs::write(
            gh_dir.join("pull_request_template.md"),
            "## Summary\nGitHub\n",
        )
        .unwrap();
        let (rel2, _) = super::discover_repo_pr_template(&td).expect(".github template wins");
        assert_eq!(rel2, ".github/pull_request_template.md");

        #[cfg(unix)]
        {
            fs::remove_file(gh_dir.join("pull_request_template.md")).unwrap();
            std::os::unix::fs::symlink(
                docs_dir.join("pull_request_template.md"),
                gh_dir.join("pull_request_template.md"),
            )
            .unwrap();
            let (rel3, _) = super::discover_repo_pr_template(&td).expect("symlink skipped to docs");
            assert_eq!(rel3, "docs/pull_request_template.md");
        }
        let _ = fs::remove_dir_all(&td);
    }

    #[test]
    fn inline_comment_finding_id_multiset_and_header_duplication_checks() {
        let td = std::env::temp_dir().join(format!("b3-pr-inl-{}", std::process::id()));
        let _ = fs::remove_dir_all(&td);
        fs::create_dir_all(&td).unwrap();

        let with_fid = td.join("with_fid.json");
        fs::write(
            &with_fid,
            r#"[
              {"status":"CONFIRMED","finding_id":"R001","severity":"HIGH","path":"src/a.rs","line":10,"side":"RIGHT","title":"Missing lock","body":"State file read without lock.","impact":"Concurrent writers can race.","suggested_fix":"Wrap read in with_state_lock."},
              {"status":"CONFIRMED","severity":"LOW","path":"src/a.rs","line":20,"title":"Legacy no id","body":"Minor cleanup.","suggested_fix":"Remove dead local."}
            ]"#,
        )
        .unwrap();
        let specs = super::parse_and_validate_inline_json(with_fid.to_str().unwrap(), false)
            .expect("valid inline json");
        assert_eq!(specs.len(), 2);
        assert_eq!(specs[0].finding_id.as_deref(), Some("R001"));
        assert!(specs[0].body.contains("**[R001 · HIGH] — Missing lock**"));
        assert!(specs[0]
            .body
            .contains("**Impact:** Concurrent writers can race."));
        assert_eq!(specs[1].finding_id, None);
        assert!(specs[1].body.contains("**[LOW] — Legacy no id**"));

        // Summary repeating the R001 finding header must fail deduplication check.
        let dup_hdr_err = super::check_no_inline_body_duplication(
            "## Review Summary\n\n**[R001 · HIGH] — Missing lock**\n",
            &specs,
        )
        .unwrap_err();
        assert_eq!(dup_hdr_err.code, 1);

        // Duplicate finding_id inside one payload rejected.
        let dup_fid = td.join("dup_fid.json");
        fs::write(
            &dup_fid,
            r#"[
              {"status":"CONFIRMED","finding_id":"R001","severity":"HIGH","path":"src/a.rs","line":10,"title":"One","body":"b1","suggested_fix":"f1"},
              {"status":"CONFIRMED","finding_id":"R001","severity":"MEDIUM","path":"src/a.rs","line":12,"title":"Two","body":"b2","suggested_fix":"f2"}
            ]"#,
        )
        .unwrap();
        assert!(super::parse_and_validate_inline_json(dup_fid.to_str().unwrap(), false).is_err());

        // Multiset verification ([A,B] vs [A,A], [A,A] vs [A,B], [A,A,B] vs [A,B,B], [A,A,B] vs [B,A,A]).
        let mk_spec = |body: &str| super::InlineCommentSpec {
            finding_id: None,
            path: "src/a.rs".to_string(),
            line: 10,
            side: "RIGHT".to_string(),
            body: body.to_string(),
        };
        let mk_rc = |body: &str| {
            super::JsonValue::obj(vec![
                ("path".into(), super::JsonValue::str("src/a.rs")),
                ("line".into(), super::JsonValue::num_u64(10)),
                ("side".into(), super::JsonValue::str("RIGHT")),
                ("body".into(), super::JsonValue::str(body)),
            ])
        };
        let a = mk_spec("Issue A");
        let b = mk_spec("Issue B");
        assert!(!super::verify_inline_comments_match(
            &[a.clone(), b.clone()],
            &[mk_rc("Issue A"), mk_rc("Issue A")]
        ));
        assert!(!super::verify_inline_comments_match(
            &[a.clone(), a.clone()],
            &[mk_rc("Issue A"), mk_rc("Issue B")]
        ));
        assert!(!super::verify_inline_comments_match(
            &[a.clone(), a.clone(), b.clone()],
            &[mk_rc("Issue A"), mk_rc("Issue B"), mk_rc("Issue B")]
        ));
        assert!(super::verify_inline_comments_match(
            &[a.clone(), a, b],
            &[mk_rc("Issue B"), mk_rc("Issue A"), mk_rc("Issue A")]
        ));

        let _ = fs::remove_dir_all(&td);
    }
}
